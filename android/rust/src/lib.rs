#[path = "../../../src/asr/assets.rs"]
pub mod assets;
#[path = "../../../src/asr/engine.rs"]
pub mod engine;
#[path = "../../../src/asr/formatting.rs"]
#[allow(dead_code)]
pub mod formatting;
#[path = "../../../src/audio/resample.rs"]
#[allow(dead_code)]
pub mod resample;

pub mod asr {
    pub use crate::{assets, engine, formatting};
}
pub mod audio {
    pub use crate::resample;
}

pub mod bridge;
pub mod memory;
pub mod speech;

pub use bridge::{handle_dispatch, handle_pcm};

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use bridge::{Generation, Kind, Payload};
use memory::{
    IntentState, Lang, MemoryEvent, MemoryHandle, MemorySummary, OpenedEntry, RetryKind, Settings,
};
use speech::{Command, Outcome, Speech, Transcript};

const WARN_MS: u64 = 870_000;
const LIMIT_MS: u64 = 900_000;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize)]
enum State {
    #[default]
    Cold,
    Preparing,
    Ready,
    Starting,
    Recording,
    Finishing,
    Result,
    Unsaved,
    Error,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    #[serde(alias = "overlay")]
    Bubble,
    #[default]
    #[serde(alias = "activity")]
    Screen,
}

#[derive(Clone, Copy, Default, PartialOrd, Ord, PartialEq, Eq)]
enum End {
    #[default]
    Stop,
    Limit,
    Interrupt,
    Cancel,
}

#[derive(Default)]
struct Session {
    id: i64,
    generation: u64,
    source: Source,
    down_ts_ms: u64,
    started_ts_ms: u64,
    created_utc_ms: u64,
    lang: Lang,
    private_mode: bool,
    trial_mode: bool,
    backup_audio: bool,
    auto_copy: bool,
    sample_rate: u32,
    capture_source: String,
    toggled: bool,
    transcript: Transcript,
    shown: String,
    saved: (String, bool),
    checkpoint_pending: Option<(String, bool)>,
    checkpoint_failed: bool,
    checkpoint_retry: bool,
    checkpoint_ms: u64,
    elapsed_ms: u64,
    end: End,
    release_ms: u64,
    closed: bool,
    decoded: bool,
    discard: bool,
}

impl Session {
    fn ram_only(&self) -> bool {
        self.private_mode || self.trial_mode
    }
}

#[derive(Serialize)]
struct Effect {
    kind: &'static str,
    token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(flatten)]
    details: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Capabilities {
    mic_perm: bool,
    overlay_perm: bool,
    notif_perm: bool,
    channel_enabled: bool,
    can_direct_mic: bool,
    overlay_visible: bool,
    activity_visible: bool,
    secure_window: bool,
    locked: bool,
}

impl Capabilities {
    fn direct(&self) -> bool {
        self.overlay_perm && self.notif_perm && self.channel_enabled && self.can_direct_mic
    }

    fn allows(&self, source: Source, starting: bool) -> bool {
        self.mic_perm
            && !self.locked
            && match source {
                Source::Bubble => {
                    self.direct()
                        && (!starting
                            || self.overlay_visible
                                && (!self.secure_window || self.activity_visible))
                }
                Source::Screen => self.activity_visible,
            }
    }
}

#[derive(Default)]
pub struct AppCore {
    generation: Option<Generation>,
    seq: Option<u64>,
    effect_seq: u64,
    clock: Option<(u64, Instant)>,
    now: u64,
    state: State,
    model: State,
    prepare_attempt: u64,
    model_error: String,
    error: String,
    status: &'static str,
    caps: Capabilities,
    settings: Settings,
    memory: Option<Arc<MemoryHandle>>,
    summary: Option<MemorySummary>,
    opened: Option<OpenedEntry>,
    speech: Option<Speech>,
    trim_pending: bool,
    session: Option<Session>,
    private_once: bool,
    playing: Option<i64>,
    after_player: Option<(Kind, Option<i64>)>,
    effects: Vec<Effect>,
    copy_token: Option<String>,
    copy_request: Option<i64>,
    copy_status: &'static str,
}

impl AppCore {
    pub fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<i64> {
        self.session.as_ref().map(|session| session.id)
    }

    fn busy(&self) -> bool {
        matches!(
            self.state,
            State::Starting | State::Recording | State::Finishing
        )
    }

    fn effect(&mut self, kind: &'static str, id: Option<i64>, details: Value) -> String {
        self.effect_seq += 1;
        let prefix = self
            .generation
            .as_ref()
            .map_or_else(|| "0".into(), Generation::token_prefix);
        let token = format!("{prefix}-{}-{}", id.unwrap_or(0), self.effect_seq);
        self.effects.push(Effect {
            kind,
            token: token.clone(),
            id: id.map(|id| id.to_string()),
            details,
        });
        token
    }

    fn release(&mut self, id: i64) {
        self.effect("ReleaseMic", Some(id), json!({}));
    }

    fn revoke_copy(&mut self) {
        self.effects.retain(|effect| effect.kind != "CopyText");
        if self.copy_token.take().is_some() || self.copy_request.is_some() {
            self.copy_status = "Blocked";
        }
        self.copy_request = None;
    }

    fn copy(&mut self, id: Option<i64>) {
        if self.caps.locked || self.copy_token.is_some() {
            return;
        }
        let text = match (&self.session, &self.opened) {
            (Some(s), _)
                if id == Some(s.id) && matches!(self.state, State::Result | State::Unsaved) =>
            {
                &s.shown
            }
            (_, Some(entry)) if id == Some(entry.id) => &entry.text,
            _ => {
                if let (Some(id), Some(memory)) = (id, &self.memory)
                    && !self.busy()
                    && self.copy_request.is_none()
                {
                    self.copy_request = Some(id);
                    self.copy_status = "Pending";
                    memory.open_entry(id);
                }
                return;
            }
        };
        if !text.trim().is_empty() {
            self.copy_token =
                Some(self.effect("CopyText", id, json!({"text":text,"sensitive":true})));
            self.copy_status = "Pending";
        }
    }

    fn prepare(&mut self) {
        if matches!(self.model, State::Ready | State::Preparing) {
            return;
        }
        if self.speech.is_none() {
            self.speech = Speech::spawn().ok();
        }
        if let Some(speech) = &self.speech {
            self.model = State::Preparing;
            self.model_error.clear();
            if self.session.is_none() {
                self.state = State::Preparing;
            }
            self.prepare_attempt += 1;
            speech.send(Command::Prepare(self.prepare_attempt));
        } else {
            self.model = State::Error;
            self.state = State::Error;
            self.model_error = "Не удалось запустить распознавание".into();
        }
    }

    fn trim(&mut self) {
        self.prepare_attempt += 1;
        if let Some(speech) = &self.speech {
            speech.send(Command::Trim);
        }
        self.trim_pending = false;
        self.model = State::Cold;
        if matches!(self.state, State::Ready | State::Preparing) {
            self.state = State::Cold;
        }
    }

    fn down(&mut self, id: Option<i64>, p: &Payload) {
        if self.busy() {
            if let Some(s) = &self.session
                && id == Some(s.id)
                && s.toggled
                && p.source == Some(s.source)
            {
                self.end(End::Stop, "");
            }
            return;
        }
        if p.private_mode == Some(true) {
            self.private_once = true;
        }
        if self.model != State::Ready {
            self.prepare();
            return;
        }
        if self.state == State::Unsaved || id.is_some() && id != self.id() {
            return;
        }
        let source = p.source.unwrap_or(Source::Screen);
        if !self.caps.allows(source, true) {
            if source == Source::Bubble && !self.caps.locked {
                self.effect("ShowRecorder", None, json!({"mode":"screen", "privateOnce":self.private_once, "privateMode":self.private_once}));
            } else {
                self.error = "Микрофон недоступен".into();
            }
            return;
        }
        let private_mode = self.private_once;
        let trial_mode = p.trial.unwrap_or(false);
        let ram_only = private_mode || trial_mode;
        if !ram_only {
            let Some(summary) = &self.summary else { return };
            if summary.draft.is_some() {
                self.status = "Сначала решите, что сделать с черновиком";
                return;
            }
        }
        self.stop_player();
        self.revoke_copy();
        let id = if ram_only {
            i64::MAX - self.effect_seq as i64
        } else {
            self.memory
                .as_ref()
                .map_or(0, |memory| memory.allocate_id())
        };
        if id <= 0 {
            self.error = "Не удалось выделить номер записи".into();
            return;
        }
        self.private_once = false;
        self.error.clear();
        self.status = "";
        self.copy_status = "None";
        self.state = State::Starting;
        self.session = Some(Session {
            id,
            generation: self
                .generation
                .as_ref()
                .and_then(Generation::number)
                .unwrap_or(0),
            source,
            down_ts_ms: p.ts_ms.unwrap_or(self.now),
            created_utc_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            lang: p.lang.unwrap_or(self.settings.lang),
            private_mode,
            trial_mode,
            backup_audio: !ram_only && self.settings.backup_audio,
            auto_copy: !ram_only && self.settings.auto_copy,
            ..Session::default()
        });
        self.effect("RequestCapture", Some(id), json!({"mode":source}));
    }

    fn capture_ready(&mut self, id: i64, rate: u32, source: &str) {
        if self.id() != Some(id) || self.state != State::Starting {
            if self.id() != Some(id) || self.state != State::Recording {
                self.release(id);
            }
            return;
        }
        let s = self.session.as_mut().unwrap();
        s.sample_rate = rate;
        s.capture_source = source.into();
        s.started_ts_ms = self.now;
        let memory = self.memory.as_ref().filter(|_| !s.ram_only());
        if let Some(memory) = memory {
            memory.reserve_draft(s.generation, s.id, s.lang, s.created_utc_ms, s.backup_audio);
        }
        self.speech.as_ref().unwrap().send(Command::Start(
            id,
            rate,
            s.lang,
            memory.filter(|_| s.backup_audio).cloned(),
        ));
        self.state = State::Recording;
        if self.settings.vibrate {
            self.effect("Vibrate", Some(id), json!({}));
        }
    }

    fn end(&mut self, mut reason: End, message: &str) {
        if reason >= End::Interrupt {
            self.revoke_copy();
        }
        let Some(s) = &mut self.session else { return };
        if self.state == State::Starting {
            let id = s.id;
            self.session = None;
            self.state = if message.is_empty() {
                self.model
            } else {
                State::Error
            };
            self.error = message.into();
            self.release(id);
            return;
        }
        if self.state == State::Recording {
            s.elapsed_ms = self.now.saturating_sub(s.started_ts_ms);
            if reason == End::Stop && s.elapsed_ms >= LIMIT_MS {
                reason = End::Limit;
            }
        }
        if self.state == State::Unsaved && reason == End::Interrupt {
            s.auto_copy = false;
            return;
        }
        if !matches!(
            self.state,
            State::Recording | State::Finishing | State::Unsaved
        ) || self.state != State::Recording && reason <= s.end
        {
            return;
        }
        s.end = reason;
        if reason == End::Cancel || !message.is_empty() {
            self.error = message.into();
        }
        if !s.ram_only() && reason >= End::Interrupt {
            let intent = if reason == End::Cancel {
                IntentState::Cancelled
            } else {
                IntentState::Interrupted
            };
            self.memory
                .as_ref()
                .unwrap()
                .set_intent(s.generation, s.id, intent);
        }
        if s.decoded {
            self.publish();
        } else if self.state == State::Recording {
            let id = s.id;
            s.release_ms = self.now;
            self.state = State::Finishing;
            self.release(id);
        }
    }

    fn close(&mut self, id: i64) {
        if self.state == State::Recording {
            self.end(End::Interrupt, "E04: захват неожиданно остановлен");
        }
        if let Some(s) = &mut self.session
            && s.id == id
            && self.state == State::Finishing
            && !s.closed
        {
            s.closed = true;
            if let Some(speech) = &self.speech {
                speech.send(if s.end == End::Cancel || s.discard {
                    Command::Abort(id)
                } else {
                    Command::Close(id)
                });
            }
        }
    }

    fn publish(&mut self) {
        let s = self.session.as_ref().unwrap();
        let empty = s.shown.trim().is_empty();
        if empty && s.end < End::Interrupt && self.error.is_empty() {
            self.error = "E08: речь не распознана".into();
        }
        if s.ram_only() {
            let result = !empty && s.end < End::Interrupt && !s.discard;
            self.state = if result {
                State::Result
            } else if s.end == End::Cancel {
                self.model
            } else {
                State::Error
            };
            if !result {
                self.session = None;
            }
        } else {
            let memory = self.memory.as_ref().unwrap();
            self.state = State::Finishing;
            if s.end == End::Cancel
                || empty && !(s.backup_audio && s.transcript.has_speech) && s.end < End::Interrupt
            {
                memory.cancel_session(s.generation, s.id);
            } else if s.end == End::Interrupt || empty {
                memory.interrupt_session(
                    s.generation,
                    s.id,
                    s.lang,
                    s.shown.clone(),
                    s.end == End::Interrupt || s.transcript.preliminary(),
                    s.elapsed_ms,
                    s.created_utc_ms,
                );
            } else {
                memory.finalize_session(
                    s.generation,
                    s.id,
                    s.lang,
                    s.shown.clone(),
                    s.elapsed_ms,
                    s.created_utc_ms,
                );
            }
        }
    }

    fn update_clock(&mut self, stamp: Option<u64>) {
        let (base, time) = *self.clock.get_or_insert_with(|| (0, Instant::now()));
        let estimated = base.saturating_add(time.elapsed().as_millis() as u64);
        if let Some(stamp) = stamp.filter(|stamp| *stamp >= self.now) {
            self.clock = Some((stamp, Instant::now()));
        }
        self.now = self.now.max(stamp.unwrap_or(estimated));
    }

    fn tick(&mut self) {
        if let Some(s) = &mut self.session {
            if self.state == State::Recording {
                s.elapsed_ms = self.now.saturating_sub(s.started_ts_ms);
                if s.elapsed_ms >= WARN_MS && self.status.is_empty() {
                    self.status = "До остановки записи осталось 30 секунд или меньше";
                }
            }
            if matches!(self.state, State::Recording | State::Finishing)
                && s.end < End::Interrupt
                && self
                    .speech
                    .as_ref()
                    .is_some_and(|speech| speech.overloaded(s.id))
            {
                self.end(End::Interrupt, "E12: очередь звука переполнена");
            } else if self.state == State::Recording && s.elapsed_ms >= LIMIT_MS {
                self.end(End::Limit, "");
            } else if self.state == State::Starting
                && self.now.saturating_sub(s.down_ts_ms) >= 3_000
            {
                self.end(End::Interrupt, "E03: начало захвата не подтверждено");
            }
        }
        if let Some(s) = &self.session
            && self.state == State::Finishing
            && !s.closed
            && self.now.saturating_sub(s.release_ms) >= 2_000
        {
            let id = s.id;
            self.end(End::Interrupt, "E04: остановка микрофона не подтверждена");
            self.close(id);
        }
        let Some(speech) = &self.speech else { return };
        let preview = speech.peek();
        let outcomes: Vec<_> = speech.outcomes.try_iter().collect();
        if let Some((id, text)) = preview
            && let Some(s) = &mut self.session
            && s.id == id
            && !s.discard
            && s.end != End::Cancel
        {
            s.shown = text.text();
            s.transcript = text;
        }
        if let Some(s) = &mut self.session
            && !s.ram_only()
            && !s.decoded
            && s.end < End::Interrupt
            && !s.shown.trim().is_empty()
        {
            let preliminary = s.transcript.preliminary();
            if s.checkpoint_pending.is_none()
                && (s.saved.0 != s.shown || s.saved.1 != preliminary)
                && (s.checkpoint_retry
                    || s.saved.0.is_empty() && !s.checkpoint_failed
                    || self.now.saturating_sub(s.checkpoint_ms) >= 1_500)
            {
                s.checkpoint_pending = Some((s.shown.clone(), preliminary));
                s.checkpoint_retry = false;
                s.checkpoint_ms = self.now;
                self.memory.as_ref().unwrap().write_checkpoint(
                    s.generation,
                    s.id,
                    s.lang,
                    s.shown.clone(),
                    preliminary,
                    s.elapsed_ms,
                    s.created_utc_ms,
                );
            }
        }
        for outcome in outcomes {
            match outcome {
                Outcome::Prepared(attempt, ready)
                    if self.model == State::Preparing && attempt == self.prepare_attempt =>
                {
                    self.model = if ready.is_ok() {
                        State::Ready
                    } else {
                        State::Error
                    };
                    self.model_error = ready.err().unwrap_or_default();
                    if self.state == State::Preparing {
                        self.state = self.model;
                    }
                }
                Outcome::Done(id, text, ms)
                    if self.id() == Some(id) && self.state == State::Finishing =>
                {
                    let s = self.session.as_mut().unwrap();
                    s.decoded = true;
                    s.elapsed_ms = ms;
                    if !s.discard && s.end != End::Cancel {
                        s.shown = text.text();
                        s.transcript = text;
                    }
                    self.publish();
                }
                Outcome::Fault => {
                    self.speech = None;
                    self.model = State::Error;
                    self.model_error = "Поток распознавания остановлен".into();
                    if self.busy() && self.session.as_ref().is_some_and(|s| !s.decoded) {
                        self.end(End::Interrupt, "E12: распознавание прервано");
                        if let Some(s) = &mut self.session {
                            s.closed = true;
                            s.decoded = true;
                            self.publish();
                        }
                    } else if self.state == State::Preparing {
                        self.state = State::Error;
                    }
                }
                _ => {}
            }
        }
    }

    fn read_memory(&mut self) {
        let Some(memory) = &self.memory else { return };
        for event in memory.drain_events() {
            match event {
                MemoryEvent::Booted { settings, summary } => {
                    self.settings = settings;
                    self.summary = Some(summary);
                }
                MemoryEvent::Summary(summary) => self.summary = Some(summary),
                MemoryEvent::CheckpointSaved { id, ok, error: _ } => {
                    if let Some(s) = &mut self.session
                        && s.id == id
                    {
                        if let Some(sent) = s.checkpoint_pending.take()
                            && ok
                        {
                            s.saved = sent;
                        }
                        s.checkpoint_failed = !ok;
                    }
                }
                MemoryEvent::Opened(result) => match result {
                    Ok(opened) if !self.caps.locked => {
                        let id = opened.id;
                        self.opened = Some(opened);
                        if self.copy_request == Some(id) {
                            self.copy_request = None;
                            self.copy_status = "None";
                            self.copy(Some(id));
                        }
                    }
                    Err(error) => {
                        if self.copy_request.take().is_some() {
                            self.copy_status = "Failed";
                        }
                        self.error = error;
                    }
                    _ => {}
                },
                MemoryEvent::Finalized {
                    id,
                    ok,
                    error,
                    summary,
                } => {
                    self.summary = Some(summary);
                    if self.id() != Some(id) || self.state != State::Finishing {
                        continue;
                    }
                    let s = self.session.as_ref().unwrap();
                    if ok {
                        self.state = State::Result;
                        if s.auto_copy && s.end == End::Stop {
                            self.copy(Some(id));
                        }
                    } else if s.end < End::Interrupt {
                        self.state = State::Unsaved;
                        self.error = error.unwrap_or_else(|| "Не удалось сохранить фразу".into());
                    }
                }
                MemoryEvent::CancelCompleted {
                    id,
                    ok,
                    error,
                    summary,
                } => {
                    self.summary = Some(summary);
                    self.draft_completed(id, ok, error);
                }
                MemoryEvent::DraftAction {
                    id,
                    ok,
                    error,
                    summary,
                } => {
                    self.summary = Some(summary);
                    if !self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.id == id && s.end == End::Cancel)
                    {
                        self.draft_completed(id, ok, error);
                    }
                }
                MemoryEvent::Mutated { ok, error, summary } => {
                    if ok {
                        self.opened = None;
                        if self.state == State::Result
                            && self.session.as_ref().is_some_and(|s| {
                                !s.ram_only() && !summary.items.iter().any(|entry| entry.id == s.id)
                            })
                        {
                            self.dismiss();
                        }
                    }
                    self.summary = Some(summary);
                    if let Some(error) = error {
                        self.error = error;
                    }
                }
                MemoryEvent::SettingsSaved {
                    error: Some(error), ..
                } => self.error = error,
                MemoryEvent::AudioOverload { id } if self.id() == Some(id) => {
                    self.status = "Резервный звук неполный"
                }
                _ => {}
            }
        }
    }

    fn draft_completed(&mut self, id: i64, ok: bool, error: Option<String>) {
        if self.id() == Some(id) && self.state == State::Finishing {
            if !ok && self.session.as_ref().is_some_and(|s| s.end != End::Cancel) {
                self.session.as_mut().unwrap().auto_copy = false;
                self.state = State::Unsaved;
                self.error = error.unwrap_or_else(|| "Не удалось сохранить черновик".into());
                return;
            } else {
                self.session = None;
                self.state = if ok && self.error.is_empty() {
                    self.model
                } else {
                    State::Error
                };
            }
        }
        if let Some(error) = error {
            self.error = error;
        }
    }

    fn stop_player(&mut self) {
        if let Some(id) = self.playing {
            self.effect("StopPlayer", Some(id), json!({}));
        }
    }

    fn dismiss(&mut self) {
        self.revoke_copy();
        if !self.busy() {
            if let Some(s) = &self.session
                && self.state == State::Unsaved
                && let Some(memory) = &self.memory
            {
                memory.discard_retry(s.generation, s.id);
            }
            self.session = None;
            self.state = self.model;
            self.error.clear();
            self.status = "";
        }
    }

    fn hide(&mut self, locked: bool, reason: &str) {
        self.caps.locked |= locked;
        self.opened = None;
        self.stop_player();
        let private = self.session.as_ref().is_some_and(Session::ram_only);
        if private && let Some(s) = &mut self.session {
            s.discard = true;
            s.shown.clear();
            s.transcript = Transcript::default();
        }
        if private && !self.busy() {
            self.dismiss();
        }
        self.end(End::Interrupt, reason);
    }

    fn memory_action(&mut self, kind: Kind, id: Option<i64>) {
        use Kind::*;
        if self.caps.locked
            || self.busy()
                && matches!(
                    kind,
                    SaveDraft | Retry | Delete | Clear | AudioDelete | Play
                )
        {
            return;
        }
        if id.is_some()
            && id == self.id()
            && self.session.as_ref().is_some_and(Session::ram_only)
            && matches!(kind, Open | SaveDraft | Retry | Delete | AudioDelete | Play)
        {
            if matches!(kind, Delete) {
                self.dismiss();
            }
            return;
        }
        let Some(memory) = &self.memory else { return };
        if self.playing.is_some() && matches!(kind, Delete | Clear | AudioDelete | Play) {
            self.after_player = Some((kind, id));
            self.stop_player();
            return;
        }
        match (kind, id) {
            (Memory, _) => memory.refresh_memory(),
            (Open, Some(id)) => {
                self.opened = None;
                memory.open_entry(id);
            }
            (SaveDraft, id)
                if id.is_none()
                    || id
                        == self
                            .summary
                            .as_ref()
                            .and_then(|s| s.draft.as_ref())
                            .map(|d| d.id) =>
            {
                memory.save_draft_as_phrase()
            }
            (Retry, id) if self.state == State::Unsaved && (id.is_none() || id == self.id()) => {
                self.error.clear();
                self.session.as_mut().unwrap().auto_copy = false;
                self.state = State::Finishing;
                memory.retry_pending(RetryKind::Session(self.id().unwrap()));
            }
            (Retry, _) => {}
            (Delete, Some(id)) => {
                memory.delete_entry(id);
                self.revoke_copy();
            }
            (Clear, _) => {
                memory.clear_all();
                self.revoke_copy();
            }
            (AudioDelete, _) => memory.delete_audio(id),
            (Play, Some(id)) => {
                if let Some(path) = memory.resolve_audio_path(id) {
                    self.playing = Some(id);
                    self.effect("PlayPcm", Some(id), json!({"path":path}));
                }
            }
            _ => {}
        }
    }

    fn input(&self) -> Option<&Arc<speech::Input>> {
        self.speech.as_ref().map(|speech| &speech.input)
    }

    fn apply(&mut self, kind: Kind, id: Option<i64>, p: Payload) {
        use Kind::*;
        self.update_clock(p.ts_ms);
        let urgent = matches!(
            kind,
            Cancel | Capabilities | GestureLost | Hide | Lock | Interrupted | RouteLost
        );
        // Намерение отмены должно попасть к писателю до обработки запоздавшего результата.
        if !urgent {
            self.read_memory();
        }
        let current = id.is_some() && id == self.id();
        if matches!(kind, Cancel) {
            self.private_once = false;
        }
        match kind {
            Boot if self.memory.is_none() => {
                self.generation = p.generation;
                self.memory = Some(Arc::new(MemoryHandle::spawn(PathBuf::from(
                    p.root_dir.unwrap(),
                ))));
            }
            Prepare => self.prepare(),
            Trim => {
                if self.busy() {
                    if let Some(speech) = &self.speech {
                        speech.throttle();
                    }
                    self.trim_pending = true;
                    if p.critical.unwrap_or(false) {
                        self.end(End::Interrupt, "E12: нехватка ресурсов");
                    }
                } else {
                    self.trim();
                }
            }
            Capabilities => {
                self.caps = p.caps;
                if self.caps.locked {
                    self.hide(true, "E04: экран заблокирован");
                } else if self.busy()
                    && self
                        .session
                        .as_ref()
                        .is_some_and(|s| !self.caps.allows(s.source, self.state == State::Starting))
                {
                    self.hide(false, "E03: управление записью недоступно");
                }
            }
            Down => self.down(id, &p),
            Up if current && matches!(self.state, State::Starting | State::Recording) => {
                let s = self.session.as_mut().unwrap();
                if !s.toggled {
                    let held = p.ts_ms.map_or_else(
                        || {
                            p.elapsed_ms
                                .unwrap_or(self.now.saturating_sub(s.down_ts_ms))
                        },
                        |ts| ts.saturating_sub(s.down_ts_ms),
                    );
                    if held < 300 {
                        s.toggled = true;
                    } else {
                        self.end(End::Stop, "");
                    }
                }
            }
            Stop if current => self.end(End::Stop, ""),
            Cancel if current => self.end(End::Cancel, ""),
            Cancel if id.is_none() && self.state == State::Preparing => self.trim(),
            GestureLost if current && self.session.as_ref().is_some_and(|s| !s.toggled) => {
                self.hide(false, "E02: жест удержания прерван")
            }
            Hide if !p.collapsed.unwrap_or(false) => self.hide(false, "E02: панель скрыта"),
            Lock => self.hide(true, "E04: экран заблокирован"),
            Interrupted if p.reason.as_deref() == Some("lock") => {
                self.hide(true, "E04: экран заблокирован")
            }
            Interrupted if current && p.reason.as_deref() == Some("overflow") => {
                self.end(End::Interrupt, "E12: очередь звука переполнена")
            }
            RouteLost if current => self.hide(false, "E04: источник звука потерян"),
            Interrupted if current => self.hide(false, "E04: захват прерван системой"),
            CaptureFailed if current => {
                if self.state == State::Starting
                    && self.session.as_ref().is_some_and(|session| {
                        session.source == Source::Bubble && session.private_mode && !session.trial_mode
                    })
                {
                    self.private_once = true;
                }
                self.end(End::Interrupt, "E03: не удалось открыть микрофон")
            }
            CaptureReady => self.capture_ready(
                id.unwrap(),
                p.rate.unwrap(),
                p.capture_source.as_deref().unwrap_or(""),
            ),
            CaptureClosed if current => self.close(id.unwrap()),
            PlayerStopped if id.is_some() && id == self.playing && p.ok.is_none() => {
                self.stop_player()
            }
            PlayerStopped if id.is_some() && id == self.playing => {
                self.playing = None;
                if let Some((kind, id)) = self.after_player.take() {
                    if p.ok == Some(true) {
                        self.memory_action(kind, id);
                    } else {
                        self.error = "Не удалось остановить воспроизведение".into();
                    }
                }
            }
            Settings if self.summary.is_some() => {
                if let Some(settings) = p.settings(&self.settings) {
                    self.memory.as_ref().unwrap().save_settings(settings);
                    self.settings = settings;
                }
            }
            PrivateOnce if !self.busy() => self.private_once = p.private_mode.unwrap_or(true),
            Copy => self.copy(id),
            EffectResult if self.copy_token.is_some() && self.copy_token == p.token => {
                self.copy_token = None;
                self.copy_status = if p.ok.unwrap_or(false) {
                    "Copied"
                } else {
                    "Failed"
                };
            }
            DismissResult if current || id.is_none() => {
                if self.state == State::Unsaved && !p.force.unwrap_or(false) {
                    self.status = "Несохранённый текст будет потерян. Подтвердите закрытие";
                } else {
                    self.dismiss();
                }
            }
            Retry if self.state == State::Recording && (current || id.is_none()) => {
                if let Some(s) = &mut self.session {
                    s.checkpoint_retry = true;
                }
            }
            Retry if !self.busy() && self.state == State::Unsaved => {
                if p.retry_kind.as_deref().is_none_or(|kind| kind == "session") {
                    self.memory_action(kind, id);
                }
            }
            Retry if !self.busy() && !self.caps.locked => {
                let retry = match (p.retry_kind.as_deref(), id) {
                    (Some("saveDraft"), Some(id)) => Some(RetryKind::SaveDraft(id)),
                    (Some("delete"), Some(id)) => Some(RetryKind::Delete(id)),
                    (Some("clear"), None) => Some(RetryKind::Clear),
                    (Some("cancel"), Some(id)) => Some(RetryKind::Cancel(id)),
                    (Some("audioDelete"), id) => Some(RetryKind::AudioDelete(id)),
                    (Some("session") | None, Some(id)) => Some(RetryKind::Session(id)),
                    (Some("refresh") | None, None) => Some(RetryKind::Refresh),
                    _ => None,
                };
                if let (Some(memory), Some(retry)) = (&self.memory, retry) {
                    memory.retry_pending(retry);
                }
            }
            Memory | Open | SaveDraft | Delete | Clear | AudioDelete | Play => {
                self.memory_action(kind, id)
            }
            _ => {}
        }
        self.tick();
        if urgent {
            self.read_memory();
        }
        if self.trim_pending && !self.busy() {
            self.trim();
        }
    }

    fn snapshot(&self, seq: u64, effects: Vec<Effect>) -> Value {
        let s = self.session.as_ref();
        let text = s
            .filter(|s| {
                !self.caps.locked
                    && !s.discard
                    && (self.state == State::Result || s.end != End::Cancel)
            })
            .map_or("", |s| s.shown.as_str());
        let mut memory = self
            .summary
            .as_ref()
            .map_or_else(|| json!(MemorySummary::default()), |summary| json!(summary));
        memory["opened"] = if self.caps.locked {
            Value::Null
        } else {
            json!(self.opened)
        };
        if self.caps.locked {
            memory["items"] = json!([]);
            memory["draft"] = Value::Null;
        }
        let pending = self.busy()
            || self.model == State::Preparing
            || self.copy_token.is_some()
            || self.after_player.is_some()
            || self.memory.as_ref().is_some_and(|m| m.has_pending());
        let preview_start = text
            .char_indices()
            .rev()
            .nth(359)
            .map_or(0, |(index, _)| index);
        let full_text = if matches!(self.state, State::Result | State::Unsaved) {
            text
        } else {
            ""
        };
        let mut snapshot = json!({
            "v":1, "seq":seq, "gen":self.generation, "pending":pending,
            "privateOnce":self.private_once,
            "state":self.state, "modelState":self.model, "modelError":self.model_error,
            "recording":{
                "source":s.map(|s| s.source), "privateMode":s.map_or(self.private_once, Session::ram_only),
                "lang":s.map_or(self.settings.lang, |s| s.lang), "elapsedMs":s.map_or(0, |s| s.elapsed_ms),
                "warnLimit":WARN_MS, "sampleRate":s.map_or(0, |s| s.sample_rate),
                "captureSource":s.map_or("", |s| &s.capture_source),
                "preview":&text[preview_start..], "fullText":full_text,
                "hasSpeech":!self.caps.locked && s.is_some_and(|s| s.transcript.has_speech),
                "saveStatus":match self.state {
                    State::Unsaved => "Failed",
                    State::Result if s.is_some_and(Session::ram_only) => "SkippedPrivate",
                    State::Result => "Saved",
                    State::Finishing if s.is_some_and(|s| s.decoded) => "Pending",
                    _ => "None",
                },
                "copyStatus":if self.copy_status.is_empty() { "None" } else { self.copy_status },
                "copyToken":self.copy_token,
                "checkpointFailed":s.is_some_and(|s| s.checkpoint_failed),
                "statusMessage":if s.is_some_and(|s| s.checkpoint_failed) { "Восстановление не гарантировано" } else { self.status }, "errorMessage":self.error, "canRetrySave":self.state == State::Unsaved,
                "needDraftChoice":!self.busy() && !self.private_once && memory["draft"].is_object(),
            },
            "settings":self.settings, "memory":memory, "effects":effects,
        });
        if let Some(id) = self.id() {
            snapshot["id"] = json!(id.to_string());
        }
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> AppCore {
        AppCore {
            generation: Some(Generation::Number(5)),
            state: State::Ready,
            model: State::Ready,
            caps: Capabilities {
                mic_perm: true,
                activity_visible: true,
                ..Capabilities::default()
            },
            ..AppCore::default()
        }
    }

    fn dispatch(core: &mut AppCore, kind: &str, id: Option<&str>, payload: Value) -> Value {
        let mut event = json!({"v":1,"kind":kind,"gen":core.generation,"seq":core.seq.unwrap_or(0) + 1,"payload":payload});
        if let Some(id) = id {
            event["id"] = json!(id);
        }
        serde_json::from_str(&handle_dispatch(core, &event.to_string())).unwrap()
    }

    #[test]
    fn gesture_boundary_and_late_capture_release() {
        for (held, expected) in [(299, "Starting"), (300, "Ready")] {
            let mut core = ready();
            let down = dispatch(
                &mut core,
                "Down",
                None,
                json!({"tsMs":1000,"source":"screen","trial":true}),
            );
            let id = down["id"].as_str();
            assert_eq!(down["effects"][0]["kind"], "RequestCapture");
            let up = dispatch(&mut core, "Up", id, json!({"tsMs":1000 + held}));
            assert_eq!(up["state"], expected);
            if held == 299 {
                let stop = dispatch(
                    &mut core,
                    "Down",
                    id,
                    json!({"tsMs":1300,"source":"screen"}),
                );
                assert_eq!(stop["state"], "Ready");
            }
            let late = dispatch(
                &mut core,
                "CaptureReady",
                id,
                json!({"rate":16000,"source":"mic"}),
            );
            assert_eq!(late["state"], "Ready");
            assert_eq!(late["effects"][0]["kind"], "ReleaseMic");
            assert_eq!(late["effects"][0]["id"], down["id"]);
        }
    }

    #[test]
    fn invalid_envelope_does_not_cancel_pending_start() {
        let mut core = ready();
        dispatch(
            &mut core,
            "Down",
            None,
            json!({"source":"screen","trial":true}),
        );
        let reply = handle_dispatch(&mut core, r#"{"v":2,"kind":"Cancel","seq":2,"id":"-1"}"#);
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["state"], "Starting");
        assert_eq!(reply["pending"], true);
        assert_eq!(core.seq, Some(1));
    }

    #[test]
    fn limit_takes_precedence_over_explicit_stop() {
        let mut core = ready();
        let down = dispatch(&mut core, "Down", None, json!({"tsMs":100,"trial":true}));
        core.state = State::Recording;
        core.session.as_mut().unwrap().started_ts_ms = 200;
        let before = dispatch(&mut core, "Poll", None, json!({"tsMs":870_200}));
        assert_eq!(before["recording"]["warnLimit"], 870_000);
        assert_eq!(before["recording"]["elapsedMs"], 870_000);
        let stopped = dispatch(
            &mut core,
            "Stop",
            down["id"].as_str(),
            json!({"tsMs":900_200}),
        );
        assert_eq!(stopped["state"], "Finishing");
        assert!(core.session.as_ref().unwrap().end == End::Limit);
    }

    #[test]
    fn lock_revokes_private_copy_and_clears_the_result() {
        let mut core = ready();
        let down = dispatch(
            &mut core,
            "Down",
            None,
            json!({"source":"screen","privateMode":true}),
        );
        let id = down["id"].as_str();
        core.state = State::Result;
        core.session.as_mut().unwrap().shown = "Секрет".into();
        let copy = dispatch(&mut core, "Copy", id, json!({}));
        let token = copy["effects"][0]["token"].as_str().unwrap();
        assert!(token.starts_with(&format!("5-{}-", id.unwrap())));
        let lock = dispatch(&mut core, "Lock", None, json!({}));
        assert_eq!(lock["recording"]["fullText"], "");
        assert_eq!(lock["pending"], false);
        let late = dispatch(
            &mut core,
            "EffectResult",
            id,
            json!({"token":token,"ok":true}),
        );
        assert_ne!(late["recording"]["copyStatus"], "Copied");
        assert!(core.session.is_none());
    }

    #[test]
    fn real_worker_prepares_and_finishes_a_private_pcm_stream() {
        let mut core = ready();
        core.state = State::Cold;
        core.model = State::Cold;
        dispatch(&mut core, "Prepare", None, json!({}));
        let wait_for = |core: &mut AppCore, expected| {
            let deadline = Instant::now() + std::time::Duration::from_secs(10);
            while core.state != expected {
                let result = dispatch(core, "Poll", None, json!({}));
                assert!(Instant::now() < deadline, "{result}");
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        wait_for(&mut core, State::Ready);
        let down = dispatch(&mut core, "Down", None, json!({"trial":true}));
        let id = down["id"].as_str().unwrap();
        let ready = dispatch(
            &mut core,
            "CaptureReady",
            Some(id),
            json!({"rate":44100,"source":"mic"}),
        );
        assert_eq!(ready["state"], "Recording");
        assert_eq!(handle_pcm(&core, id.parse().unwrap(), &[0; 117]), 0);
        let stop = dispatch(&mut core, "Stop", Some(id), json!({}));
        assert_eq!(stop["effects"][0]["kind"], "ReleaseMic");
        dispatch(&mut core, "CaptureClosed", Some(id), json!({}));
        wait_for(&mut core, State::Error);
        assert_eq!(core.error, "E08: речь не распознана");
        assert!(core.session.is_none());
    }

    #[test]
    fn copy_waits_for_index_publication_and_cancel_can_preempt_it() {
        use std::{
            fs,
            sync::{Mutex, mpsc},
            thread,
            time::Duration,
        };

        fn poll_until(core: &mut AppCore, done: impl Fn(&Value) -> bool) -> Value {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let reply = dispatch(core, "Poll", None, json!({}));
                if done(&reply) {
                    return reply;
                }
                assert!(Instant::now() < deadline, "{reply}");
                thread::sleep(Duration::from_millis(5));
            }
        }

        for cancel in [false, true] {
            let root = std::env::temp_dir().join(format!(
                "dictor-publication-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let mut core = ready();
            let memory = Arc::new(MemoryHandle::spawn(root.clone()));
            core.memory = Some(memory.clone());
            poll_until(&mut core, |reply| reply["pending"] == false);
            core.settings.auto_copy = true;
            let down = dispatch(&mut core, "Down", None, json!({}));
            let id = core.id().unwrap();
            memory.set_intent(5, id, IntentState::Active);
            let (entered, at_index) = mpsc::channel();
            let (resume, gate) = mpsc::channel();
            let gate = Mutex::new(gate);
            memory.set_test_hook(move |point| {
                if point == memory::PublishPoint::BeforeIndexReplace {
                    entered.send(()).unwrap();
                    gate.lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                }
                Ok(())
            });
            let session = core.session.as_mut().unwrap();
            session.shown = "Фраза".into();
            session.closed = true;
            session.decoded = true;
            core.publish();
            at_index.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(
                dispatch(&mut core, "Poll", None, json!({}))["effects"],
                json!([])
            );
            memory.clear_test_hook();
            if cancel {
                dispatch(&mut core, "Cancel", down["id"].as_str(), json!({}));
            }
            resume.send(()).unwrap();
            if cancel {
                let reply = poll_until(&mut core, |reply| reply["pending"] == false);
                assert_eq!(reply["memory"]["phraseCount"], 0);
                assert_eq!(reply["effects"], json!([]));
            } else {
                let reply = poll_until(&mut core, |reply| reply["state"] == "Result");
                assert_eq!(reply["memory"]["phraseCount"], 1);
                assert_eq!(reply["effects"][0]["kind"], "CopyText");
                assert_eq!(reply["recording"]["saveStatus"], "Saved");
            }
            fs::remove_dir_all(root).unwrap();
        }
    }
}
