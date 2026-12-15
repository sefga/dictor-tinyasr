use dictor_android::{
    AppCore, handle_dispatch,
    memory::{AudioStatus, Lang, MemoryEvent, MemoryHandle, MemorySummary, PublishPoint, Settings},
};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const GENERATION: u64 = 2;
const TIMEOUT: Duration = Duration::from_secs(10);
const FILE_LIMIT: u64 = 28_800_000;
const TOTAL_LIMIT: u64 = 320 * 1024 * 1024;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "dictor-audio-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("{error}"),
            }
        }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn events(memory: &MemoryHandle) -> Vec<MemoryEvent> {
    let deadline = Instant::now() + TIMEOUT;
    let mut events = Vec::new();
    while memory.has_pending() {
        events.extend(memory.drain_events());
        assert!(Instant::now() < deadline, "Писатель памяти не завершился");
        thread::sleep(Duration::from_millis(1));
    }
    events
}

fn boot(root: &Path) -> (MemoryHandle, Settings, MemorySummary) {
    let memory = MemoryHandle::spawn(root.to_path_buf());
    let (settings, summary) = events(&memory)
        .into_iter()
        .find_map(|event| match event {
            MemoryEvent::Booted { settings, summary } => Some((settings, summary)),
            _ => None,
        })
        .expect("Писатель не сообщил о загрузке");
    assert!(!summary.has_error, "{:?}", summary.error_message);
    (memory, settings, summary)
}

fn pcm(root: &Path, id: i64) -> PathBuf {
    root.join("audio").join(format!("{id}.pcm"))
}

fn start(memory: &MemoryHandle, backup: bool) -> i64 {
    let id = memory.allocate_id();
    assert!(id > 0);
    memory.reserve_draft(GENERATION, id, Lang::Ru, 100, backup);
    events(memory);
    id
}

fn assert_overload(memory: &MemoryHandle, id: i64) {
    let overload = events(memory)
        .into_iter()
        .filter_map(|event| match event {
            MemoryEvent::AudioOverload { id } => Some(id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(overload, [id]);
}

fn finish(memory: &MemoryHandle, id: i64, status: AudioStatus) -> MemorySummary {
    memory.finalize_session(GENERATION, id, Lang::Ru, "Текст сохранён".into(), 30, 100);
    let summary = events(memory)
        .into_iter()
        .find_map(|event| match event {
            MemoryEvent::Finalized {
                id: saved,
                ok,
                error,
                summary,
            } if saved == id => {
                assert!(ok, "{error:?}");
                Some(summary)
            }
            _ => None,
        })
        .expect("Писатель не ответил на финализацию");
    assert_eq!(summary.items[0].id, id);
    assert_eq!(summary.items[0].preview, "Текст сохранён");
    assert_eq!(summary.items[0].audio, status);
    assert_eq!(summary.draft.as_ref().map(|draft| draft.id), None);
    summary
}

fn with_audio(memory: &MemoryHandle) -> i64 {
    let id = start(memory, true);
    memory.push_audio_pcm16(id, vec![0x1234, -2]);
    events(memory);
    id
}

#[test]
fn disabled_backup_never_creates_pcm() {
    let root = TestDir::new();
    let (memory, settings, _) = boot(&root.0);
    assert!(!settings.backup_audio);
    let id = start(&memory, settings.backup_audio);
    memory.push_audio_pcm16(id, vec![23; 128]);
    memory.write_checkpoint(GENERATION, id, Lang::Ru, "Черновик".into(), true, 15, 100);
    events(&memory);
    assert_eq!(fs::read_dir(root.0.join("audio")).unwrap().count(), 0);
    let saved = finish(&memory, id, AudioStatus::None);
    assert_eq!(saved.total_audio_bytes, 0);
    assert_eq!(memory.resolve_audio_path(id), None);
    assert_eq!(fs::read_dir(root.0.join("audio")).unwrap().count(), 0);
}

#[test]
fn audio_write_failure_keeps_usable_fragment_and_saves_final_text() {
    let root = TestDir::new();
    let (memory, _, _) = boot(&root.0);
    let id = with_audio(&memory);
    let path = pcm(&root.0, id);
    let fragment = root.0.join("fragment");
    fs::rename(&path, &fragment).unwrap();
    fs::create_dir(&path).unwrap();
    memory.push_audio_pcm16(id, vec![17]);
    assert_overload(&memory, id);
    fs::remove_dir(&path).unwrap();
    fs::rename(fragment, &path).unwrap();
    memory.push_audio_pcm16(id, vec![18]);
    events(&memory);
    assert_eq!(fs::read(&path).unwrap(), [0x34, 0x12, 0xfe, 0xff]);
    let saved = finish(&memory, id, AudioStatus::Partial);
    assert_eq!(saved.total_audio_bytes, 4);
    assert_eq!(memory.resolve_audio_path(id), Some(path));
}

#[test]
fn queue_overflow_marks_audio_partial_without_losing_text() {
    let root = TestDir::new();
    let (memory, _, _) = boot(&root.0);
    let id = with_audio(&memory);
    let (reached, ready) = mpsc::sync_channel(0);
    let (resume, parked) = mpsc::channel();
    let parked = Mutex::new(parked);
    memory.set_test_hook(move |point| {
        if point == PublishPoint::BeforeIndexReplace && reached.send(()).is_ok() {
            parked
                .lock()
                .unwrap()
                .recv_timeout(TIMEOUT)
                .map_err(io::Error::other)?;
        }
        Ok(())
    });
    memory.write_checkpoint(GENERATION, id, Lang::Ru, "Черновик".into(), true, 15, 100);
    ready.recv_timeout(TIMEOUT).unwrap();
    for _ in 0..100 {
        memory.push_audio_pcm16(id, vec![123]);
    }
    memory.clear_test_hook();
    drop(ready);
    resume.send(()).unwrap();
    assert_overload(&memory, id);
    assert_eq!(
        finish(&memory, id, AudioStatus::Partial).total_audio_bytes,
        4 + 25 * 2
    );
}

#[test]
fn recovery_trims_an_odd_pcm_tail_and_downgrades_complete_audio() {
    let root = TestDir::new();
    let (memory, _, _) = boot(&root.0);
    let id = with_audio(&memory);
    finish(&memory, id, AudioStatus::Complete);
    drop(memory);
    let path = pcm(&root.0, id);
    {
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&[0x9a]).unwrap();
        file.sync_all().unwrap();
    }
    assert_eq!(fs::metadata(&path).unwrap().len(), 5);
    let (memory, _, recovered) = boot(&root.0);
    assert_eq!(recovered.phrase_count, 1);
    assert_eq!(recovered.items[0].audio, AudioStatus::Partial);
    assert_eq!(recovered.items[0].preview, "Текст сохранён");
    assert_eq!(recovered.total_audio_bytes, 4);
    assert_eq!(fs::read(&path).unwrap(), [0x34, 0x12, 0xfe, 0xff]);
    assert_eq!(memory.resolve_audio_path(id), Some(path));
}

#[test]
fn audio_only_draft_recovers_without_creating_an_empty_phrase() {
    let root = TestDir::new();
    let (memory, _, _) = boot(&root.0);
    let id = with_audio(&memory);
    // Процесс завершился после записи звука, но до первого сохранения текста.
    drop(memory);
    let (memory, _, recovered) = boot(&root.0);
    assert!(recovered.items.is_empty());
    let draft = recovered.draft.unwrap();
    assert_eq!(draft.id, id);
    assert_eq!(draft.text_len, 0);
    assert_eq!(draft.audio, AudioStatus::Partial);
    assert_eq!(memory.resolve_audio_path(id), Some(pcm(&root.0, id)));
    memory.open_entry(id);
    let opened = events(&memory);
    assert!(
        opened.iter().any(|event| matches!(
            event, MemoryEvent::Opened(Ok(entry)) if entry.id == id && entry.is_draft
                && entry.text.is_empty() && entry.audio_path.is_some()
        )),
        "{opened:?}"
    );
    memory.save_draft_as_phrase();
    let refused = events(&memory);
    assert!(refused.iter().any(|event| matches!(
        event, MemoryEvent::DraftAction { id: draft, ok: false, error: Some(_), summary }
            if *draft == id && summary.items.is_empty() && summary.draft.as_ref().unwrap().id == id
    )), "{refused:?}");
    assert!(pcm(&root.0, id).is_file());
    memory.delete_audio(Some(id));
    let deleted = events(&memory);
    assert!(deleted.iter().any(|event| matches!(
        event, MemoryEvent::Mutated { ok: true, summary, .. }
            if summary.items.is_empty() && summary.draft.is_none() && summary.total_audio_bytes == 0
    )), "{deleted:?}");
    assert!(!pcm(&root.0, id).exists());
    assert_eq!(memory.resolve_audio_path(id), None);
}

fn set_len(path: &Path, size: u64) {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .unwrap()
        .set_len(size)
        .unwrap();
}

fn last_sample(path: &Path) -> [u8; 2] {
    let mut file = File::open(path).unwrap();
    file.seek(SeekFrom::End(-2)).unwrap();
    let mut sample = [0; 2];
    file.read_exact(&mut sample).unwrap();
    sample
}

#[test]
fn per_file_limit_accepts_only_whole_samples_up_to_28_800_000_bytes() {
    let root = TestDir::new();
    let (memory, _, _) = boot(&root.0);
    let id = with_audio(&memory);
    let path = pcm(&root.0, id);
    set_len(&path, FILE_LIMIT - 2);
    memory.push_audio_pcm16(id, vec![0x123, 0x456]);
    assert_overload(&memory, id);
    let saved = finish(&memory, id, AudioStatus::Partial);
    assert_eq!(fs::metadata(&path).unwrap().len(), FILE_LIMIT);
    assert_eq!(saved.total_audio_bytes, FILE_LIMIT);
    assert_eq!(last_sample(&path), [0x23, 0x01]);
}

#[test]
fn total_limit_counts_temporary_audio_without_deleting_other_phrases() {
    let root = TestDir::new();
    let (memory, settings, _) = boot(&root.0);
    memory.save_settings(Settings {
        backup_audio: true,
        ..settings
    });
    events(&memory);
    let mut ids = Vec::new();
    for _ in 0..10 {
        let id = with_audio(&memory);
        finish(&memory, id, AudioStatus::Complete);
        set_len(&pcm(&root.0, id), FILE_LIMIT);
        ids.push(id);
    }
    let id = with_audio(&memory);
    let path = pcm(&root.0, id);
    let temp = root.0.join("audio/.dictor-tmp-quota");
    // Из оставшегося места ровно два байта свободны после учёта временного файла.
    let temp_len = TOTAL_LIMIT - 10 * FILE_LIMIT - 4 - 2;
    set_len(&temp, temp_len);
    memory.push_audio_pcm16(id, vec![-42, 55]);
    assert_overload(&memory, id);
    let actual = fs::read_dir(root.0.join("audio"))
        .unwrap()
        .map(|file| file.unwrap().metadata().unwrap().len())
        .sum::<u64>();
    assert_eq!(actual, TOTAL_LIMIT);
    assert_eq!(fs::metadata(&path).unwrap().len(), 6);
    assert_eq!(last_sample(&path), (-42i16).to_le_bytes());
    for id in ids {
        assert_eq!(fs::metadata(pcm(&root.0, id)).unwrap().len(), FILE_LIMIT);
    }
    memory.refresh_memory();
    let summary = events(&memory);
    assert!(
        summary.iter().any(|event| matches!(
            event, MemoryEvent::Summary(summary) if summary.phrase_count == 10
                && summary.total_audio_bytes == TOTAL_LIMIT && summary.offer_delete_old_audio
        )),
        "{summary:?}"
    );
    memory.delete_audio(None);
    let deleted = events(&memory);
    assert!(
        deleted.iter().any(|event| matches!(
            event, MemoryEvent::Mutated { ok: true, summary, .. }
                if summary.phrase_count == 10 && summary.total_audio_bytes == 0
        )),
        "{deleted:?}"
    );
    assert_eq!(fs::read_dir(root.0.join("audio")).unwrap().count(), 0);
}

#[test]
fn audio_delete_and_clear_wait_for_player_to_stop() {
    for action in ["AudioDelete", "Clear"] {
        let root = TestDir::new();
        let (memory, _, _) = boot(&root.0);
        let first = with_audio(&memory);
        finish(&memory, first, AudioStatus::Complete);
        let second = with_audio(&memory);
        finish(&memory, second, AudioStatus::Complete);
        drop(memory);

        let mut core = AppCore::new();
        let mut seq = 0;
        let mut dispatch = |kind: &str, id: Option<i64>, payload: Value| {
            seq += 1;
            let request = json!({
                "v": 1, "gen": GENERATION, "seq": seq, "kind": kind, "id": id.map(|id| id.to_string()), "payload": payload,
            });
            serde_json::from_str::<Value>(&handle_dispatch(&mut core, &request.to_string()))
                .unwrap()
        };
        let wait = |reply: Value, dispatch: &mut dyn FnMut(&str, Option<i64>, Value) -> Value| {
            let deadline = Instant::now() + TIMEOUT;
            let mut reply = reply;
            while reply["pending"] == true {
                assert!(Instant::now() < deadline, "{reply}");
                thread::sleep(Duration::from_millis(1));
                reply = dispatch("Poll", None, json!({}));
            }
            reply
        };
        let booted = dispatch("Boot", None, json!({"rootDir": root.0, "gen": GENERATION}));
        assert_eq!(wait(booted, &mut dispatch)["memory"]["phraseCount"], 2);
        let play = dispatch("Play", Some(first), json!({}));
        assert_eq!(play["effects"][0]["kind"], "PlayPcm");
        assert_eq!(
            play["effects"][0]["path"],
            pcm(&root.0, first).to_string_lossy().as_ref()
        );
        let id = (action == "AudioDelete").then_some(first);
        let stop = dispatch(action, id, json!({}));
        assert_eq!(stop["effects"][0]["kind"], "StopPlayer");
        assert_eq!(stop["effects"][0]["id"], first.to_string());
        assert!(pcm(&root.0, first).is_file());

        let failed = dispatch("PlayerStopped", Some(first), json!({"ok": false}));
        assert_eq!(failed["memory"]["phraseCount"], 2);
        assert_eq!(
            failed["recording"]["errorMessage"],
            "Не удалось остановить воспроизведение"
        );
        assert!(pcm(&root.0, first).is_file());

        let play = dispatch("Play", Some(first), json!({}));
        assert_eq!(play["effects"][0]["kind"], "PlayPcm");
        let stop = dispatch(action, id, json!({}));
        assert_eq!(stop["effects"][0]["kind"], "StopPlayer");
        let stopped = dispatch("PlayerStopped", Some(first), json!({"ok": true}));
        let done = wait(stopped, &mut dispatch);
        assert_eq!(done["memory"]["hasError"], false);
        assert!(!pcm(&root.0, first).exists());
        if action == "AudioDelete" {
            assert_eq!(done["memory"]["phraseCount"], 2);
            assert_eq!(done["memory"]["totalAudioBytes"], 4);
            assert!(pcm(&root.0, second).is_file());
            let open = dispatch("Open", Some(first), json!({}));
            let opened = wait(open, &mut dispatch);
            assert_eq!(opened["memory"]["opened"]["text"], "Текст сохранён");
            assert_eq!(opened["memory"]["opened"]["audio"], "none");
        } else {
            assert_eq!(done["memory"]["phraseCount"], 0);
            assert_eq!(done["memory"]["totalAudioBytes"], 0);
            assert_eq!(fs::read_dir(root.0.join("audio")).unwrap().count(), 0);
        }
        assert_eq!(
            dispatch("Play", Some(first), json!({}))["effects"],
            json!([])
        );
    }
}
