use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

use tinyasr::{Event, Options, Word};

use crate::{
    engine::AsrEngine,
    formatting::{append_words, compose_with_prefix},
    memory::{Lang, MemoryHandle},
    resample::Resampler16k,
};

pub const MAX_BLOCK: usize = 1920;

#[derive(Clone, Default)]
pub struct Transcript {
    pub committed: String,
    pub open: Vec<Word>,
    pub tail: Vec<Word>,
    pub has_speech: bool,
    has_committed: bool,
}

impl Transcript {
    fn apply(&mut self, events: Vec<Event>) -> bool {
        let mut changed = false;
        for event in events {
            match event {
                Event::Commit(words) => {
                    append_words(&mut self.committed, &mut self.has_committed, &words);
                    self.open.clear();
                    self.tail.clear();
                }
                Event::Partial { open, tail } => {
                    self.open = open;
                    self.tail = tail;
                }
                Event::Eou { .. } => self.has_speech = true,
                _ => continue,
            }
            self.has_speech |= self.has_committed || !self.open.is_empty() || !self.tail.is_empty();
            changed = true;
        }
        changed
    }

    pub fn text(&self) -> String {
        compose_with_prefix(&self.committed, self.has_committed, &self.open, &self.tail)
    }

    pub fn preliminary(&self) -> bool {
        !self.open.is_empty() || !self.tail.is_empty()
    }
}

const QUEUE_CAPACITY: usize = 25;
// One block can be in Decode and one in read even when the queue is full.
const SLOT_COUNT: usize = QUEUE_CAPACITY + 2;

struct SlotPool {
    free: Mutex<Receiver<Vec<i16>>>,
    recycle: SyncSender<Vec<i16>>,
}

impl SlotPool {
    fn new() -> Self {
        let (recycle, free) = mpsc::sync_channel(SLOT_COUNT);
        for _ in 0..SLOT_COUNT {
            recycle.try_send(Vec::with_capacity(MAX_BLOCK)).unwrap();
        }
        Self {
            free: Mutex::new(free),
            recycle,
        }
    }

    fn take(&self, count: usize) -> Option<Slot> {
        let mut samples = self.free.try_lock().ok()?.try_recv().ok()?;
        samples.resize(count, 0);
        Some(Slot {
            samples,
            recycle: self.recycle.clone(),
        })
    }
}

struct Slot {
    samples: Vec<i16>,
    recycle: SyncSender<Vec<i16>>,
}

// Also recycle failed reads, rejected sends, stale blocks and abort drains.
impl Drop for Slot {
    fn drop(&mut self) {
        let mut samples = std::mem::take(&mut self.samples);
        samples.clear();
        let _ = self.recycle.try_send(samples);
    }
}

type Block = (i64, Instant, Slot);
type Preview = Mutex<Option<(i64, Transcript)>>;

pub struct Input {
    pcm: SyncSender<Block>,
    pool: SlotPool,
    thread: Thread,
    id: AtomicI64,
    overload: AtomicI64,
    slow_preview: Arc<AtomicBool>,
}

impl Input {
    pub fn pcm(&self, id: i64, count: usize, read: impl FnOnce(&mut [i16]) -> bool) -> i32 {
        if id <= 0 || !(1..=MAX_BLOCK).contains(&count) {
            return 3;
        }
        if self.id.load(Relaxed) != id {
            return 1;
        }
        if self.overload.load(Relaxed) == id {
            return 2;
        }
        let Some(mut slot) = self.pool.take(count) else {
            self.overload.store(id, Relaxed);
            return 2;
        };
        if !read(&mut slot.samples) {
            return 3;
        }
        match self.pcm.try_send((id, Instant::now(), slot)) {
            Ok(()) => {
                self.thread.unpark();
                0
            }
            Err(TrySendError::Full(_)) => {
                self.overload.store(id, Relaxed);
                2
            }
            Err(TrySendError::Disconnected(_)) => 3,
        }
    }
}

pub enum Command {
    Prepare(u64),
    Trim,
    Start(i64, u32, Lang, Option<Arc<MemoryHandle>>),
    Close(i64),
    Abort(i64),
    Shutdown,
}

impl Drop for Speech {
    fn drop(&mut self) {
        self.send(Command::Shutdown);
    }
}

pub enum Outcome {
    Prepared(u64, Result<(), String>),
    Done(i64, Transcript, u64),
    Fault,
}

pub struct Speech {
    pub input: Arc<Input>,
    pub outcomes: Receiver<Outcome>,
    commands: Sender<Command>,
    preview: Arc<Preview>,
}

impl Speech {
    pub fn spawn() -> std::io::Result<Self> {
        let (commands, control) = mpsc::channel();
        let (pcm, audio) = mpsc::sync_channel(QUEUE_CAPACITY);
        let (result, outcomes) = mpsc::channel();
        let preview = Arc::new(Mutex::new(None));
        let output = preview.clone();
        let slow_preview = Arc::new(AtomicBool::new(false));
        let pressure = slow_preview.clone();
        let thread = thread::Builder::new()
            .name("dictor-asr".into())
            .spawn(move || {
                if catch_unwind(AssertUnwindSafe(|| {
                    work(control, audio, &result, &output, &pressure)
                }))
                .is_err()
                {
                    let _ = result.send(Outcome::Fault);
                }
            })?;
        let input = Arc::new(Input {
            pcm,
            pool: SlotPool::new(),
            thread: thread.thread().clone(),
            id: AtomicI64::new(0),
            overload: AtomicI64::new(0),
            slow_preview,
        });
        Ok(Self {
            input,
            outcomes,
            commands,
            preview,
        })
    }

    pub fn send(&self, command: Command) {
        match &command {
            Command::Start(id, ..) => {
                self.input.overload.store(0, Relaxed);
                self.input.slow_preview.store(false, Relaxed);
                self.input.id.store(*id, Relaxed);
            }
            Command::Close(id) | Command::Abort(id) => {
                let _ = self.input.id.compare_exchange(*id, 0, Relaxed, Relaxed);
            }
            _ => {}
        }
        let _ = self.commands.send(command);
        self.input.thread.unpark();
    }

    pub fn peek(&self) -> Option<(i64, Transcript)> {
        self.preview.lock().ok()?.take()
    }

    pub fn overloaded(&self, id: i64) -> bool {
        self.input.overload.load(Relaxed) == id
    }

    pub fn throttle(&self) {
        self.input.slow_preview.store(true, Relaxed);
    }
}

fn work(
    control: Receiver<Command>,
    audio: Receiver<Block>,
    result: &Sender<Outcome>,
    preview: &Preview,
    pressure: &AtomicBool,
) {
    let mut engine = None;
    while let Ok(command) = control.recv() {
        match command {
            Command::Prepare(attempt) => {
                let ready = if engine.is_some() {
                    Ok(())
                } else {
                    AsrEngine::load_embedded().map(|loaded| engine = Some(loaded))
                };
                let _ = result.send(Outcome::Prepared(attempt, ready));
            }
            Command::Trim => engine = None,
            Command::Shutdown => return,
            Command::Start(id, rate, lang, memory) => {
                let Some(engine) = &engine else {
                    let _ = result.send(Outcome::Fault);
                    return;
                };
                let context = Decode {
                    control: &control,
                    audio: &audio,
                    preview,
                    pressure,
                };
                if let Some((text, ms)) = context.run(id, rate, lang, memory.as_deref(), engine) {
                    let _ = result.send(Outcome::Done(id, text, ms));
                }
            }
            _ => {}
        }
    }
}

struct Decode<'a> {
    control: &'a Receiver<Command>,
    audio: &'a Receiver<Block>,
    preview: &'a Preview,
    pressure: &'a AtomicBool,
}

impl Decode<'_> {
    fn run(
        self,
        id: i64,
        rate: u32,
        lang: Lang,
        memory: Option<&MemoryHandle>,
        engine: &AsrEngine,
    ) -> Option<(Transcript, u64)> {
        let start = Instant::now();
        let lang = match lang {
            Lang::Ru => "ru",
            Lang::En => "en",
        };
        let mut asr = tinyasr::Session::new(
            engine.models(),
            &[lang],
            Options {
                start_lang: lang.into(),
                clock: Some(Box::new(move || start.elapsed().as_secs_f64())),
                low_cpu: engine.cpu_profile().low_cpu,
                ..Options::default()
            },
        );
        let mut resampler = Resampler16k::new(rate);
        let mut text = Transcript::default();
        let mut duration = 0;
        let mut closing = false;
        let mut dirty = false;
        let mut last_preview = None::<Instant>;
        let mut push = |samples: &[f32]| {
            if let Some(memory) = memory.filter(|_| !samples.is_empty()) {
                memory.push_audio_pcm16(
                    id,
                    samples
                        .iter()
                        .map(|&s| (s * 32768.0).round() as i16)
                        .collect(),
                );
            }
            duration += samples.len() as u64;
            asr.push(samples)
        };
        loop {
            match self.control.try_recv() {
                Ok(Command::Close(other)) if other == id => closing = true,
                Ok(Command::Abort(other)) if other == id => {
                    while self.audio.try_recv().is_ok() {}
                    *self.preview.lock().unwrap() = None;
                    return Some((Transcript::default(), 0));
                }
                Ok(Command::Shutdown) => return None,
                Err(TryRecvError::Disconnected) => return None,
                _ => {}
            }
            let waited = match self.audio.try_recv() {
                Ok((other, captured, slot)) => {
                    if other == id {
                        if captured.elapsed() >= Duration::from_millis(400) {
                            self.pressure.store(true, Relaxed);
                        }
                        let pcm: Vec<_> = slot
                            .samples
                            .iter()
                            .map(|&s| f32::from(s) / 32768.0)
                            .collect();
                        dirty |= text.apply(push(&resampler.push(&pcm, 1).0));
                    }
                    false
                }
                Err(_) if closing => break,
                Err(_) => true,
            };
            let interval =
                Duration::from_millis(if self.pressure.load(Relaxed) { 300 } else { 50 });
            if dirty && last_preview.is_none_or(|last| last.elapsed() >= interval) {
                *self.preview.lock().unwrap() = Some((id, text.clone()));
                last_preview = Some(Instant::now());
                dirty = false;
            }
            if waited {
                if dirty {
                    thread::park_timeout(interval);
                } else {
                    thread::park();
                }
            }
        }
        text.apply(push(&resampler.finish()));
        text.apply(asr.finish());
        *self.preview.lock().unwrap() = None;
        Some((text, duration / 16))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingress() -> (Input, Receiver<Block>) {
        let (pcm, audio) = mpsc::sync_channel(QUEUE_CAPACITY);
        let input = Input {
            pcm,
            pool: SlotPool::new(),
            thread: thread::current(),
            id: AtomicI64::new(8),
            overload: AtomicI64::new(0),
            slow_preview: Arc::new(AtomicBool::new(false)),
        };
        (input, audio)
    }

    #[test]
    fn ingress_reuses_zeroed_slots_across_block_sizes_and_failed_reads() {
        let (input, audio) = ingress();
        let mut first = None;
        for i in 0..=SLOT_COUNT {
            let count = if i == 0 { 1 } else { MAX_BLOCK };
            let accept = i % 2 == 0;
            let status = input.pcm(8, count, |samples| {
                assert_eq!(samples.len(), count);
                assert!(samples.iter().all(|&s| s == 0));
                if i == 0 {
                    first = Some(samples.as_ptr());
                } else if i == SLOT_COUNT {
                    assert_eq!(Some(samples.as_ptr()), first);
                }
                samples.fill(42);
                accept
            });
            if accept {
                assert_eq!(status, 0);
                let (_, _, slot) = audio.try_recv().unwrap();
                assert_eq!(slot.samples.len(), count);
                assert!(slot.samples.iter().all(|&s| s == 42));
            } else {
                assert_eq!(status, 3);
            }
        }
    }

    #[test]
    fn ingress_limits_the_queue_and_rejects_stale_and_invalid_blocks() {
        let (input, audio) = ingress();
        assert_eq!(input.pcm(7, 1, |_| unreachable!()), 1);
        assert_eq!(input.pcm(8, MAX_BLOCK + 1, |_| unreachable!()), 3);
        assert_eq!(input.pcm(8, 1, |_| true), 0);
        let _decoding = audio.try_recv().unwrap();
        for value in 0..25 {
            assert_eq!(
                input.pcm(8, 1, |slot| {
                    slot[0] = value;
                    true
                }),
                0
            );
        }
        assert_eq!(input.pcm(8, 1, |_| false), 3);
        assert_eq!(input.pcm(8, 1, |_| true), 2);
        assert_eq!(
            audio
                .try_iter()
                .map(|(_, _, slot)| slot.samples[0])
                .collect::<Vec<_>>(),
            (0..25).collect::<Vec<_>>()
        );
        assert_eq!(input.pcm(8, 1, |_| unreachable!()), 2);
    }

    #[test]
    fn commit_preserves_full_text_and_replaces_provisional_words() {
        let word = |text: String| Word {
            text,
            start: 0.0,
            end: 0.0,
            join: false,
        };
        let mut text = Transcript::default();
        text.apply(vec![Event::Partial {
            open: vec![word("черновик".into())],
            tail: vec![],
        }]);
        let committed = "диктовка ".repeat(100);
        text.apply(vec![
            Event::Commit(vec![word(committed.clone())]),
            Event::Eou { at: 1.0, p: 0.9 },
        ]);
        assert_eq!(text.text(), committed);
        assert!(!text.preliminary());
    }
}
