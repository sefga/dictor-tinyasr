use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};

pub const MAX_PHRASES: usize = 10;
pub const MAX_AUDIO_FILE_BYTES: u64 = 28_800_000;
pub const MAX_TOTAL_AUDIO_BYTES: u64 = 320 * 1024 * 1024;
const VERSION: u32 = 1;
const AUDIO_QUEUE: usize = 25;
const TEMP_PREFIX: &str = ".dictor-tmp-";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Ru,
    En,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    #[default]
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioStatus {
    #[default]
    None,
    Partial,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    pub lang: Lang,
    pub side: Side,
    pub rel_y: f32,
    pub size: f32,
    pub alpha: f32,
    pub vibrate: bool,
    pub auto_copy: bool,
    pub backup_audio: bool,
    pub onboarding_done: bool,
    pub bubble_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            lang: Lang::Ru,
            side: Side::Right,
            rel_y: 0.45,
            size: 1.0,
            alpha: 0.85,
            vibrate: false,
            auto_copy: false,
            backup_audio: false,
            onboarding_done: false,
            bubble_enabled: false,
        }
    }
}

impl Settings {
    fn valid(&self) -> bool {
        self.version == VERSION
            && (0.0..=1.0).contains(&self.rel_y)
            && (0.7..=1.5).contains(&self.size)
            && (0.25..=1.0).contains(&self.alpha)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
    pub version: u32,
    pub revision: u64,
    pub next_id: i64,
    pub phrases: Vec<i64>,
    pub draft: Option<i64>,
}

impl Index {
    fn ids(&self) -> impl Iterator<Item = i64> + '_ {
        self.phrases.iter().copied().chain(self.draft)
    }

    fn valid(&self) -> bool {
        self.version == VERSION
            && self.next_id > 0
            && self.phrases.len() <= MAX_PHRASES
            && self.ids().enumerate().all(|(pos, id)| {
                id > 0 && id < self.next_id && !self.ids().take(pos).any(|other| other == id)
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: i64,
    pub version: u32,
    pub created_utc_ms: u64,
    pub lang: Lang,
    pub text: String,
    pub preliminary: bool,
    pub duration_ms: u64,
    pub audio: AudioStatus,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryMeta {
    #[serde(serialize_with = "serialize_id")]
    pub id: i64,
    pub created_utc_ms: u64,
    pub lang: Lang,
    pub preview: String,
    pub text_len: usize,
    pub preliminary: bool,
    pub duration_ms: u64,
    pub audio: AudioStatus,
    pub corrupt: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedEntry {
    #[serde(serialize_with = "serialize_id")]
    pub id: i64,
    pub text: String,
    pub is_draft: bool,
    pub lang: Lang,
    pub preliminary: bool,
    pub duration_ms: u64,
    pub audio: AudioStatus,
    pub audio_path: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySummary {
    pub items: Vec<EntryMeta>,
    pub draft: Option<EntryMeta>,
    pub opened: Option<OpenedEntry>,
    pub total_audio_bytes: u64,
    pub phrase_count: usize,
    pub has_error: bool,
    pub error_message: Option<String>,
    pub offer_delete_old_audio: bool,
    pub pending_retry: Option<PendingRetry>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PendingRetry {
    pub kind: &'static str,
    pub id: Option<String>,
}

fn serialize_id<S: serde::Serializer>(id: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryKind {
    Session(i64),
    SaveDraft(i64),
    Delete(i64),
    Clear,
    Cancel(i64),
    AudioDelete(Option<i64>),
    Refresh,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntentState {
    Active,
    Finalized,
    Interrupted,
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum MemoryEvent {
    Booted {
        settings: Settings,
        summary: MemorySummary,
    },
    Summary(MemorySummary),
    Opened(Result<OpenedEntry, String>),
    CheckpointSaved {
        id: i64,
        ok: bool,
        error: Option<String>,
    },
    Finalized {
        id: i64,
        ok: bool,
        error: Option<String>,
        summary: MemorySummary,
    },
    DraftAction {
        id: i64,
        ok: bool,
        error: Option<String>,
        summary: MemorySummary,
    },
    CancelCompleted {
        id: i64,
        ok: bool,
        error: Option<String>,
        summary: MemorySummary,
    },
    Mutated {
        ok: bool,
        error: Option<String>,
        summary: MemorySummary,
    },
    SettingsSaved {
        ok: bool,
        error: Option<String>,
    },
    AudioOverload {
        id: i64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishPoint {
    BeforeEntry,
    AfterEntry,
    BeforeIndexReplace,
    AfterIndexReplace,
    BeforeCleanup,
}

type TestHook = Arc<dyn Fn(PublishPoint) -> io::Result<()> + Send + Sync>;
type Job = Box<dyn FnOnce(&mut Store) + Send>;
type SessionKey = (u64, i64);

#[derive(Clone, Copy)]
struct Intent {
    key: SessionKey,
    state: IntentState,
    published: bool,
    backup: bool,
    audio_lost: bool,
}

#[derive(Default)]
struct Shared {
    current: Option<Intent>,
    revision: u64,
    first_id: i64,
    next_id: i64,
    pending: usize,
    audio_blocks: usize,
    audio_samples: usize,
    playable: Vec<i64>,
    events: Vec<MemoryEvent>,
    hook: Option<TestHook>,
}

pub struct MemoryHandle {
    root: PathBuf,
    shared: Arc<Mutex<Shared>>,
    jobs: mpsc::Sender<Job>,
}

impl MemoryHandle {
    pub fn spawn(root: PathBuf) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            pending: 1,
            ..Shared::default()
        }));
        let (jobs, receiver) = mpsc::channel::<Job>();
        let mut store = Store::new(root.clone(), Arc::clone(&shared));
        let started = std::thread::Builder::new()
            .name("dictor-memory".into())
            .spawn(move || {
                store.boot();
                lock(&store.shared).pending -= 1;
                for job in receiver {
                    job(&mut store);
                    lock(&store.shared).pending -= 1;
                }
            });
        if let Err(error) = started {
            let mut state = lock(&shared);
            state.pending = 0;
            state.events.push(MemoryEvent::Booted {
                settings: Settings::default(),
                summary: MemorySummary {
                    has_error: true,
                    error_message: Some(error.to_string()),
                    ..MemorySummary::default()
                },
            });
        }
        Self { root, shared, jobs }
    }

    pub fn set_test_hook(
        &self,
        hook: impl Fn(PublishPoint) -> io::Result<()> + Send + Sync + 'static,
    ) {
        lock(&self.shared).hook = Some(Arc::new(hook));
    }

    pub fn clear_test_hook(&self) {
        lock(&self.shared).hook = None;
    }

    fn enqueue(&self, state: &mut Shared, job: Job) -> bool {
        state.pending += 1;
        if self.jobs.send(job).is_err() {
            state.pending -= 1;
            return false;
        }
        true
    }

    fn send(&self, job: impl FnOnce(&mut Store) + Send + 'static) {
        self.enqueue(&mut lock(&self.shared), Box::new(job));
    }

    pub fn set_intent(&self, generation: u64, id: i64, intent: IntentState) {
        if id <= 0 {
            return;
        }
        let mut shared = lock(&self.shared);
        let key = (generation, id);
        if let Some(current) = shared.current.as_mut() {
            if current.key == key {
                if !current.published {
                    current.state = current.state.max(intent);
                }
                return;
            }
            if generation != current.key.0 || id <= current.key.1 {
                return;
            }
        }
        if intent == IntentState::Active && id >= shared.first_id {
            shared.current = Some(Intent {
                key,
                state: intent,
                published: false,
                backup: false,
                audio_lost: false,
            });
        }
    }

    pub fn allocate_id(&self) -> i64 {
        let mut shared = lock(&self.shared);
        let id = shared.next_id;
        match id.checked_add(1) {
            Some(next) if id > 0 => {
                shared.next_id = next;
                id
            }
            _ => 0,
        }
    }

    pub fn save_settings(&self, settings: Settings) {
        self.send(move |store| {
            let error = failure(if settings.valid() {
                store.backup_enabled = settings.backup_audio;
                write_json(&store.root.join("settings.json"), &settings)
            } else {
                Err(invalid("Недопустимые настройки"))
            });
            store.emit(MemoryEvent::SettingsSaved {
                ok: error.is_none(),
                error,
            });
            let summary = store.summary();
            store.emit(MemoryEvent::Summary(summary));
        });
    }

    pub fn reserve_draft(
        &self,
        generation: u64,
        id: i64,
        lang: Lang,
        created_utc_ms: u64,
        backup_audio: bool,
    ) {
        self.set_intent(generation, id, IntentState::Active);
        let mut shared = lock(&self.shared);
        if let Some(intent) = shared
            .current
            .as_mut()
            .filter(|i| i.key == (generation, id) && i.state == IntentState::Active)
        {
            intent.backup = backup_audio && !intent.audio_lost;
        }
        let entry = new_entry(id, lang, String::new(), false, 0, created_utc_ms);
        self.enqueue(
            &mut shared,
            Box::new(move |store| {
                store.write_session((generation, id), WriteKind::Reserve(backup_audio), entry);
            }),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn write_checkpoint(
        &self,
        generation: u64,
        id: i64,
        lang: Lang,
        text: String,
        preliminary: bool,
        duration_ms: u64,
        created_utc_ms: u64,
    ) {
        let entry = new_entry(id, lang, text, preliminary, duration_ms, created_utc_ms);
        self.send(move |store| store.write_session((generation, id), WriteKind::Checkpoint, entry));
    }

    pub fn finalize_session(
        &self,
        generation: u64,
        id: i64,
        lang: Lang,
        text: String,
        duration_ms: u64,
        created_utc_ms: u64,
    ) {
        if text.trim().is_empty() {
            self.interrupt_session(
                generation,
                id,
                lang,
                text,
                false,
                duration_ms,
                created_utc_ms,
            );
            return;
        }
        self.set_intent(generation, id, IntentState::Finalized);
        let entry = new_entry(id, lang, text, false, duration_ms, created_utc_ms);
        self.send(move |store| store.write_session((generation, id), WriteKind::Final, entry));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn interrupt_session(
        &self,
        generation: u64,
        id: i64,
        lang: Lang,
        text: String,
        preliminary: bool,
        duration_ms: u64,
        created_utc_ms: u64,
    ) {
        self.set_intent(generation, id, IntentState::Interrupted);
        let entry = new_entry(id, lang, text, preliminary, duration_ms, created_utc_ms);
        self.send(move |store| store.write_session((generation, id), WriteKind::Interrupt, entry));
    }

    pub fn cancel_session(&self, generation: u64, id: i64) {
        self.set_intent(generation, id, IntentState::Cancelled);
        self.send(move |store| store.remove(Removal::Cancel((generation, id))));
    }

    pub fn push_audio_pcm16(&self, id: i64, samples: Vec<i16>) {
        if samples.is_empty() {
            return;
        }
        let mut shared = lock(&self.shared);
        let allowed = shared.current.is_some_and(|i| {
            i.key.1 == id
                && i.backup
                && !i.audio_lost
                && matches!(i.state, IntentState::Active | IntentState::Interrupted)
        });
        if !allowed {
            return;
        }
        let count = samples.len();
        if shared.audio_blocks >= AUDIO_QUEUE
            || count > MAX_AUDIO_FILE_BYTES as usize / 2 - shared.audio_samples
        {
            audio_overload(&mut shared, id);
            return;
        }
        shared.audio_blocks += 1;
        shared.audio_samples += count;
        if !self.enqueue(
            &mut shared,
            Box::new(move |store| {
                store.append_audio(id, &samples);
                let mut shared = lock(&store.shared);
                shared.audio_blocks -= 1;
                shared.audio_samples -= count;
            }),
        ) {
            shared.audio_blocks -= 1;
            shared.audio_samples -= count;
            audio_overload(&mut shared, id);
        }
    }

    pub fn refresh_memory(&self) {
        self.send(|store| {
            let summary = store.summary();
            store.emit(MemoryEvent::Summary(summary));
        });
    }

    pub fn open_entry(&self, id: i64) {
        self.send(move |store| {
            let result = store.opened_entry(id).map_err(|error| error.to_string());
            store.emit(MemoryEvent::Opened(result));
        });
    }

    pub fn save_draft_as_phrase(&self) {
        self.send(|store| store.promote());
    }

    pub fn retry_pending(&self, kind: RetryKind) {
        let mut shared = lock(&self.shared);
        let revision = shared.revision;
        self.enqueue(
            &mut shared,
            Box::new(move |store| store.retry(kind, revision)),
        );
    }

    pub fn discard_retry(&self, generation: u64, id: i64) {
        // Revoke a queued final write while preserving the already published draft.
        self.set_intent(generation, id, IntentState::Interrupted);
        self.send(move |store| {
            if store
                .retry_session
                .as_ref()
                .is_some_and(|(key, _, _, _)| *key == (generation, id))
            {
                store.retry_session = None;
            }
        });
    }

    pub fn delete_entry(&self, id: i64) {
        self.remove(Removal::Entry(id));
    }

    pub fn clear_all(&self) {
        self.remove(Removal::All);
    }

    pub fn delete_audio(&self, id: Option<i64>) {
        self.remove(Removal::Audio(id));
    }

    fn remove(&self, removal: Removal) {
        let mut shared = lock(&self.shared);
        shared.playable.retain(|id| !removal.targets(*id));
        if let Some(intent) = shared.current.as_mut().filter(|i| removal.targets(i.key.1)) {
            intent.backup = false;
            if !intent.published && !matches!(removal, Removal::Audio(_)) {
                intent.state = IntentState::Cancelled;
            }
        }
        self.enqueue(&mut shared, Box::new(move |store| store.remove(removal)));
    }

    pub fn resolve_audio_path(&self, id: i64) -> Option<PathBuf> {
        if !lock(&self.shared).playable.contains(&id) {
            return None;
        }
        record_path(&self.root, id, true).ok()
    }

    pub fn has_pending(&self) -> bool {
        let shared = lock(&self.shared);
        shared.pending != 0 || !shared.events.is_empty()
    }

    pub fn drain_events(&self) -> Vec<MemoryEvent> {
        std::mem::take(&mut lock(&self.shared).events)
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn audio_overload(shared: &mut Shared, id: i64) {
    if let Some(intent) = shared
        .current
        .as_mut()
        .filter(|i| i.key.1 == id && !i.audio_lost)
    {
        intent.audio_lost = true;
        shared.events.push(MemoryEvent::AudioOverload { id });
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

fn revoked() -> io::Error {
    io::Error::new(ErrorKind::Interrupted, "Намерение сеанса изменилось")
}

fn failure(result: io::Result<()>) -> Option<String> {
    result.err().map(|error| error.to_string())
}

fn record_path(root: &Path, id: i64, audio: bool) -> io::Result<PathBuf> {
    if id <= 0 {
        return Err(invalid("Недопустимый идентификатор записи"));
    }
    let (dir, ext) = if audio {
        ("audio", "pcm")
    } else {
        ("entries", "json")
    };
    Ok(root.join(dir).join(format!("{id}.{ext}")))
}

#[cfg(unix)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

#[cfg(windows)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let handle = OpenOptions::new()
        .read(true)
        .custom_flags(0x0200_0000)
        .open(dir)?;
    // Windows открывает каталог с FILE_FLAG_BACKUP_SEMANTICS, но не гарантирует FlushFileBuffers для него.
    match handle.sync_all() {
        Err(error) if matches!(error.raw_os_error(), Some(1 | 5 | 6 | 50)) => Ok(()),
        result => result,
    }
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish_with(path, bytes, |from, to| fs::rename(from, to))
}

fn publish_with(
    path: &Path,
    bytes: &[u8],
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    static TEMP_ID: AtomicU64 = AtomicU64::new(0);
    let dir = parent(path);
    let (temp, mut file) = loop {
        let seq = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!("{TEMP_PREFIX}{}-{seq}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let prepared = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = prepared
        .and_then(|()| replace(&temp, path))
        .and_then(|()| sync_dir(dir));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    serde_json::from_slice(&fs::read(path)?).map_err(|_| invalid("Повреждён файл памяти"))
}

fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    publish(path, &serde_json::to_vec(value)?)
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => (),
    };
    sync_dir(parent(path))
}

fn numbered_file(name: &str, extension: &str) -> Option<i64> {
    let (stem, ext) = name.rsplit_once('.')?;
    let id: i64 = stem.parse().ok()?;
    (ext == extension && id > 0 && stem == id.to_string()).then_some(id)
}

fn new_entry(
    id: i64,
    lang: Lang,
    text: String,
    preliminary: bool,
    duration_ms: u64,
    created_utc_ms: u64,
) -> Entry {
    Entry {
        id,
        version: VERSION,
        created_utc_ms,
        lang,
        text,
        preliminary,
        duration_ms,
        audio: AudioStatus::None,
    }
}

// Пока индекс не заменён, журнал не меняет ни предыдущий черновик, ни доступность звука.
#[derive(Default, Serialize, Deserialize)]
struct Stage {
    revision: u64,
    entry: Option<Entry>,
    remove_audio: Vec<i64>,
}

#[derive(Clone, Copy)]
enum WriteKind {
    Reserve(bool),
    Checkpoint,
    Final,
    Interrupt,
}

impl WriteKind {
    fn permission(self) -> fn(IntentState) -> bool {
        match self {
            Self::Reserve(_) | Self::Checkpoint => |state| state != IntentState::Cancelled,
            Self::Final => |state| state == IntentState::Finalized,
            Self::Interrupt => |state| state == IntentState::Interrupted,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Removal {
    Cancel(SessionKey),
    Entry(i64),
    All,
    Audio(Option<i64>),
}

impl Removal {
    fn targets(self, id: i64) -> bool {
        match self {
            Self::Cancel((_, target)) | Self::Entry(target) | Self::Audio(Some(target)) => {
                id == target
            }
            Self::All | Self::Audio(None) => true,
        }
    }
}

type Guard = (SessionKey, fn(IntentState) -> bool);

struct Store {
    root: PathBuf,
    shared: Arc<Mutex<Shared>>,
    index: Option<Index>,
    stage: Option<Stage>,
    issue: Option<String>,
    backup_enabled: bool,
    audio_failed: Option<i64>,
    retry_session: Option<(SessionKey, WriteKind, Entry, u64)>,
    retry_removal: Option<(Removal, u64)>,
    retry_promote: Option<(i64, u64)>,
}

impl Store {
    fn new(root: PathBuf, shared: Arc<Mutex<Shared>>) -> Self {
        Self {
            root,
            shared,
            index: None,
            stage: None,
            issue: None,
            backup_enabled: false,
            audio_failed: None,
            retry_session: None,
            retry_removal: None,
            retry_promote: None,
        }
    }

    fn emit(&self, event: MemoryEvent) {
        lock(&self.shared).events.push(event);
    }

    fn hook(&self, point: PublishPoint) -> io::Result<()> {
        let hook = lock(&self.shared).hook.clone();
        hook.map_or(Ok(()), |callback| callback(point))
    }

    fn read_index(&self) -> io::Result<Index> {
        let index: Index = read_json(&self.root.join("index.json"))?;
        if !index.valid() {
            return Err(invalid("Повреждён или несовместим индекс памяти"));
        }
        Ok(index)
    }

    fn index(&self) -> io::Result<&Index> {
        self.index
            .as_ref()
            .ok_or_else(|| invalid("Индекс памяти недоступен; восстановите его и повторите"))
    }

    fn boot(&mut self) {
        let settings = read_json::<Settings>(&self.root.join("settings.json"))
            .ok()
            .filter(Settings::valid)
            .unwrap_or_default();
        self.backup_enabled = settings.backup_audio;
        self.issue = failure(self.recover());
        let summary = self.summary();
        self.emit(MemoryEvent::Booted { settings, summary });
    }

    fn recover(&mut self) -> io::Result<()> {
        self.index = None;
        self.stage = None;
        fs::create_dir_all(&self.root)?;
        for dir in ["entries", "audio"] {
            let path = self.root.join(dir);
            fs::create_dir_all(&path)?;
            if !fs::symlink_metadata(path)?.is_dir() {
                return Err(invalid("Недопустимый каталог памяти"));
            }
        }
        let index = match self.read_index() {
            Ok(index) => index,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                for (dir, ext) in [("entries", "json"), ("audio", "pcm")] {
                    for file in fs::read_dir(self.root.join(dir))? {
                        if numbered_file(&file?.file_name().to_string_lossy(), ext).is_some() {
                            return Err(invalid("Индекс памяти отсутствует, файлы сохранены"));
                        }
                    }
                }
                let index = Index {
                    version: VERSION,
                    revision: 0,
                    next_id: 1,
                    phrases: vec![],
                    draft: None,
                };
                write_json(&self.root.join("index.json"), &index)?;
                index
            }
            Err(error) => return Err(error),
        };
        self.install(index);
        self.load_stage()?;
        self.clean()?;
        self.repair_audio()?;
        if let Some(id) = self.index()?.draft
            && self
                .entry(id, true)
                .is_ok_and(|entry| entry.text.trim().is_empty())
            && self.audio_len(id)? == 0
        {
            let mut index = self.index()?.clone();
            index.draft = None;
            self.commit(index, Stage::default(), None)?;
        }
        Ok(())
    }

    fn install(&mut self, index: Index) {
        let mut shared = lock(&self.shared);
        if shared.first_id == 0 {
            shared.first_id = index.next_id;
        }
        shared.revision = index.revision;
        shared.next_id = shared.next_id.max(index.next_id);
        if let Some(intent) = shared.current.as_mut() {
            intent.published |= index.phrases.contains(&intent.key.1);
        }
        self.index = Some(index);
    }

    fn stage_path(&self) -> PathBuf {
        self.root.join("entry-stage.json")
    }

    fn load_stage(&mut self) -> io::Result<()> {
        self.stage = match read_json::<Stage>(&self.stage_path()) {
            Ok(stage) => Some(stage),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        Ok(())
    }

    fn committed_stage(&self) -> Option<&Stage> {
        self.stage.as_ref().filter(|stage| {
            self.index
                .as_ref()
                .is_some_and(|i| i.revision == stage.revision)
        })
    }

    fn clean(&mut self) -> io::Result<()> {
        let index = self.index()?;
        sync_dir(&self.root)?;
        if let Some(stage) = self.committed_stage() {
            if let Some(entry) = &stage.entry {
                if !index.ids().any(|id| id == entry.id) || entry.version != VERSION {
                    return Err(invalid("Журнал записи не соответствует индексу"));
                }
                write_json(&record_path(&self.root, entry.id, false)?, entry)?;
            }
            for &id in &stage.remove_audio {
                remove_file(&record_path(&self.root, id, true)?)?;
                if index.ids().any(|linked| linked == id)
                    && let Ok(mut entry) = self.entry(id, index.draft == Some(id))
                {
                    entry.audio = AudioStatus::None;
                    write_json(&record_path(&self.root, id, false)?, &entry)?;
                }
            }
        }
        if self.stage.is_some() {
            remove_file(&self.stage_path())?;
            self.stage = None;
        }
        let index = self.index()?;
        for (dir, ext) in [("", ""), ("entries", "json"), ("audio", "pcm")] {
            for file in fs::read_dir(self.root.join(dir))? {
                let file = file?;
                let name = file.file_name();
                let name = name.to_string_lossy();
                if name.starts_with(TEMP_PREFIX)
                    || numbered_file(&name, ext)
                        .is_some_and(|id| !index.ids().any(|keep| keep == id))
                {
                    remove_file(&file.path())?;
                }
            }
        }
        Ok(())
    }

    fn commit(
        &mut self,
        mut next: Index,
        mut stage: Stage,
        guard: Option<Guard>,
    ) -> io::Result<()> {
        let old = self.index()?.clone();
        self.load_stage()?;
        if self.stage.is_some() {
            if self.read_index()? != old {
                self.index = None;
                return Err(invalid("Индекс памяти изменился"));
            }
            self.clean()?;
        }
        next.revision = old
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Ревизии индекса исчерпаны"))?;
        if !next.valid() {
            return Err(invalid("Недопустимое обновление индекса"));
        }
        if stage.entry.is_some() || !stage.remove_audio.is_empty() {
            self.hook(PublishPoint::BeforeEntry)?;
            stage.revision = next.revision;
            write_json(&self.stage_path(), &stage)?;
            self.stage = Some(stage);
            self.hook(PublishPoint::AfterEntry)?;
        }
        let result = publish_with(
            &self.root.join("index.json"),
            &serde_json::to_vec(&next)?,
            |from, to| {
                self.hook(PublishPoint::BeforeIndexReplace)?;
                if self.read_index()? != old {
                    return Err(invalid("Индекс памяти изменился"));
                }
                let mut shared = lock(&self.shared);
                if shared.revision != old.revision
                    || guard.is_some_and(|(key, allows)| {
                        !shared.current.is_some_and(|intent| {
                            intent.key == key && !intent.published && allows(intent.state)
                        })
                    })
                {
                    return Err(revoked());
                }
                fs::rename(from, to)?;
                shared.revision = next.revision;
                if let Some(intent) = shared.current.as_mut() {
                    intent.published |= next.phrases.contains(&intent.key.1);
                }
                drop(shared);
                self.hook(PublishPoint::AfterIndexReplace)
            },
        );
        if let Err(error) = result {
            match self.read_index() {
                Ok(actual) if actual == next => {
                    self.install(actual);
                    sync_dir(&self.root)?;
                }
                Ok(actual) if actual == old => return Err(error),
                _ => {
                    self.index = None;
                    return Err(invalid("Не удалось подтвердить состояние индекса памяти"));
                }
            }
        } else {
            self.install(next);
        }
        self.issue = failure(
            self.hook(PublishPoint::BeforeCleanup)
                .and_then(|()| self.clean()),
        );
        Ok(())
    }

    fn session_write(
        &mut self,
        key: SessionKey,
        kind: WriteKind,
        mut entry: Entry,
    ) -> io::Result<()> {
        let allows = kind.permission();
        let intent = lock(&self.shared)
            .current
            .filter(|i| i.key == key && !i.published && allows(i.state));
        let Some(intent) = intent else {
            return Err(revoked());
        };
        let mut index = self.index()?.clone();
        if index.draft.is_some_and(|id| id != entry.id) {
            return Err(invalid("Сначала сохраните или удалите предыдущий черновик"));
        }
        if index.phrases.contains(&entry.id) {
            return Err(revoked());
        }
        index.next_id = index.next_id.max(
            entry
                .id
                .checked_add(1)
                .ok_or_else(|| invalid("Идентификаторы исчерпаны"))?,
        );
        let has_audio = self.audio_len(entry.id).unwrap_or(0) != 0;
        let mut stage = Stage::default();
        if matches!(kind, WriteKind::Final) {
            add_phrase(&mut index, entry.id);
            entry.audio = if has_audio && !intent.audio_lost {
                AudioStatus::Complete
            } else {
                partial_audio(has_audio)
            };
            stage.entry = Some(entry);
        } else if !entry.text.trim().is_empty()
            || matches!(kind, WriteKind::Reserve(true)) && index.draft.is_none()
        {
            index.draft = Some(entry.id);
            entry.audio = partial_audio(has_audio);
            stage.entry = Some(entry);
        } else if matches!(kind, WriteKind::Interrupt)
            && !has_audio
            && self
                .entry(entry.id, true)
                .is_ok_and(|previous| previous.text.trim().is_empty())
        {
            index.draft = None;
        }
        if matches!(kind, WriteKind::Checkpoint) && stage.entry.is_none() {
            return Err(revoked());
        }
        if stage.entry.is_none() && index == *self.index()? {
            return Ok(());
        }
        self.commit(index, stage, Some((key, allows)))
    }

    fn write_session(&mut self, key: SessionKey, kind: WriteKind, entry: Entry) {
        let terminal = matches!(kind, WriteKind::Final | WriteKind::Interrupt);
        let retrying = terminal
            && self
                .retry_session
                .as_ref()
                .is_some_and(|(pending, _, _, _)| *pending == key);
        if retrying && self.index.is_none() {
            self.issue = failure(self.recover());
        }
        let id = entry.id;
        let result = if retrying
            && matches!(kind, WriteKind::Final)
            && self
                .index
                .as_ref()
                .is_some_and(|index| index.phrases.contains(&id))
        {
            sync_dir(&self.root).inspect(|()| {
                self.issue = failure(self.clean());
            })
        } else {
            self.session_write(key, kind, entry.clone())
        };
        if result
            .as_ref()
            .is_err_and(|error| error.kind() == ErrorKind::Interrupted)
        {
            if retrying {
                self.retry_session = None;
            }
            return;
        }
        let error = failure(result);
        if terminal {
            self.retry_session = error
                .as_ref()
                .map(|_| (key, kind, entry, lock(&self.shared).revision));
        }
        if matches!(kind, WriteKind::Checkpoint) {
            if let Some(error) = &error {
                self.issue = Some(error.clone());
            }
            self.emit(MemoryEvent::CheckpointSaved {
                id,
                ok: error.is_none(),
                error,
            });
            return;
        }
        if error.is_none() && matches!(kind, WriteKind::Reserve(_)) {
            return;
        }
        if let Some(error) = &error {
            self.issue = Some(error.clone());
        }
        let ok = error.is_none();
        let summary = self.summary();
        let event = match kind {
            WriteKind::Final => MemoryEvent::Finalized {
                id,
                ok,
                error,
                summary,
            },
            WriteKind::Interrupt => MemoryEvent::DraftAction {
                id,
                ok,
                error,
                summary,
            },
            _ => MemoryEvent::Summary(summary),
        };
        self.emit(event);
    }

    fn promote(&mut self) {
        let id = self
            .index
            .as_ref()
            .and_then(|index| index.draft)
            .unwrap_or(0);
        self.promote_id(id);
    }

    fn promote_id(&mut self, id: i64) {
        let result = (|| {
            let mut index = self.index()?.clone();
            if index.phrases.contains(&id) {
                return sync_dir(&self.root);
            }
            if index.draft != Some(id) {
                return Err(invalid("Черновик не найден"));
            }
            let mut entry = self.entry(id, true)?;
            let current = lock(&self.shared)
                .current
                .filter(|intent| intent.key.1 == id);
            if entry.text.trim().is_empty() {
                return Err(invalid("В черновике нет текста для сохранения"));
            }
            if current.is_some_and(|intent| intent.state == IntentState::Active) {
                return Err(invalid("Сеанс ещё не завершён"));
            }
            let guard: Option<Guard> =
                current.map(|intent| (intent.key, allow_draft as fn(IntentState) -> bool));
            add_phrase(&mut index, id);
            entry.audio = partial_audio(self.audio_len(id).unwrap_or(0) != 0);
            self.commit(
                index,
                Stage {
                    entry: Some(entry),
                    ..Stage::default()
                },
                guard,
            )
        })();
        let error = failure(result);
        self.retry_promote =
            (id > 0 && error.is_some()).then_some((id, lock(&self.shared).revision));
        let summary = self.summary();
        self.emit(MemoryEvent::DraftAction {
            id,
            ok: error.is_none(),
            error,
            summary,
        });
    }

    fn remove(&mut self, removal: Removal) {
        if let Removal::Cancel(key) = removal {
            let current = lock(&self.shared).current;
            if !current.is_some_and(|intent| {
                intent.key == key && !intent.published && intent.state == IntentState::Cancelled
            }) {
                return;
            }
        }
        if !matches!(removal, Removal::Audio(_)) {
            if self
                .retry_session
                .as_ref()
                .is_some_and(|(_, _, entry, _)| removal.targets(entry.id))
            {
                self.retry_session = None;
            }
            self.retry_promote = self.retry_promote.filter(|(id, _)| !removal.targets(*id));
        }
        let result = (|| {
            let mut next = self.index()?.clone();
            let mut stage = Stage::default();
            let guard: Option<Guard> = match removal {
                Removal::Cancel(key) => {
                    if next.draft == Some(key.1) {
                        next.draft = None;
                    }
                    Some((key, |state| state == IntentState::Cancelled))
                }
                Removal::Entry(id) | Removal::Audio(Some(id)) if id <= 0 => {
                    return Err(invalid("Недопустимый идентификатор записи"));
                }
                Removal::Audio(_) => {
                    stage.remove_audio = next.ids().filter(|id| removal.targets(*id)).collect();
                    if next.draft.is_some_and(|id| {
                        removal.targets(id)
                            && self
                                .entry(id, true)
                                .is_ok_and(|entry| entry.text.trim().is_empty())
                    }) {
                        next.draft = None;
                    }
                    None
                }
                _ => {
                    next.phrases.retain(|id| !removal.targets(*id));
                    next.draft = next.draft.filter(|id| !removal.targets(*id));
                    None
                }
            };
            self.commit(next, stage, guard)?;
            if let Some(issue) = &self.issue {
                return Err(io::Error::other(issue.clone()));
            }
            Ok(())
        })();
        let error = failure(result).map(|error| {
            if matches!(removal, Removal::Cancel(_)) {
                format!("Не удалось подтвердить отмену; черновик мог сохраниться: {error}")
            } else {
                error
            }
        });
        if error.is_some() {
            self.retry_removal = Some((removal, lock(&self.shared).revision));
        } else if self
            .retry_removal
            .is_some_and(|(pending, _)| pending == removal)
        {
            self.retry_removal = None;
        }
        if let Some(error) = &error {
            self.issue = Some(error.clone());
        }
        let ok = error.is_none();
        let summary = self.summary();
        self.emit(match removal {
            Removal::Cancel((_, id)) => MemoryEvent::CancelCompleted {
                id,
                ok,
                error,
                summary,
            },
            _ => MemoryEvent::Mutated { ok, error, summary },
        });
    }

    fn retry(&mut self, kind: RetryKind, revision: u64) {
        if self.read_index().ok().as_ref() != self.index.as_ref() || self.index.is_none() {
            self.issue = failure(self.recover());
        } else {
            self.issue = failure(
                self.load_stage()
                    .and_then(|()| self.clean())
                    .and_then(|()| self.repair_audio()),
            );
        }
        if let RetryKind::Session(id) = kind {
            let retry = self
                .retry_session
                .clone()
                .filter(|(key, _, _, _)| key.1 == id);
            if let Some((key, write, entry, expected)) = retry {
                let can_rebase = self.index.as_ref().is_some_and(|index| {
                    index.revision == revision
                        && index.draft == Some(id)
                        && !index.phrases.contains(&id)
                });
                if expected == revision || can_rebase {
                    self.retry_session = Some((key, write, entry.clone(), revision));
                    self.write_session(key, write, entry);
                    return;
                }
            }
            let summary = self.summary();
            self.emit(MemoryEvent::Finalized {
                id,
                ok: false,
                error: Some("Повтор недоступен: память изменилась или запись удалена".into()),
                summary,
            });
            return;
        }
        if self
            .index
            .as_ref()
            .is_some_and(|index| index.revision == revision)
        {
            match kind {
                RetryKind::Session(_) => unreachable!(),
                RetryKind::SaveDraft(id) => {
                    if self.retry_promote.is_some_and(|(target, _)| target == id)
                        && self
                            .index
                            .as_ref()
                            .is_some_and(|index| index.draft == Some(id))
                    {
                        self.promote_id(id);
                    }
                }
                _ => {
                    if let Some((removal, expected)) = self.retry_removal
                        && match (kind, removal) {
                            (RetryKind::Delete(id), Removal::Entry(target))
                            | (RetryKind::Cancel(id), Removal::Cancel((_, target))) => id == target,
                            (RetryKind::Clear, Removal::All) => true,
                            (RetryKind::AudioDelete(id), Removal::Audio(target)) => id == target,
                            _ => false,
                        }
                    {
                        let target_unchanged =
                            self.index.as_ref().is_some_and(|index| match removal {
                                Removal::Entry(id) => {
                                    index.phrases.contains(&id) || index.draft == Some(id)
                                }
                                Removal::Cancel((_, id)) => index.draft == Some(id),
                                Removal::Audio(Some(id)) => index.phrases.contains(&id),
                                Removal::All | Removal::Audio(None) => false,
                            });
                        if expected == revision || target_unchanged {
                            self.retry_removal = None;
                            self.remove(removal);
                        } else {
                            self.retry_removal = None;
                            self.issue = Some(
                                "Память изменилась. Проверьте данные и повторите действие.".into(),
                            );
                        }
                    }
                }
            }
        }
        let summary = self.summary();
        self.emit(MemoryEvent::Summary(summary));
    }
}

fn allow_draft(state: IntentState) -> bool {
    matches!(state, IntentState::Interrupted | IntentState::Finalized)
}

fn add_phrase(index: &mut Index, id: i64) {
    index.draft = None;
    index.phrases.insert(0, id);
    index.phrases.truncate(MAX_PHRASES);
}

fn partial_audio(has_audio: bool) -> AudioStatus {
    if has_audio {
        AudioStatus::Partial
    } else {
        AudioStatus::None
    }
}

impl Store {
    fn audio_len(&self, id: i64) -> io::Result<u64> {
        if self
            .committed_stage()
            .is_some_and(|stage| stage.remove_audio.contains(&id))
        {
            return Ok(0);
        }
        match fs::symlink_metadata(record_path(&self.root, id, true)?) {
            Ok(meta) if meta.is_file() && meta.len() % 2 == 0 => Ok(meta.len()),
            Ok(_) => Err(invalid("Недопустимый файл аудио")),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    fn audio_total(&self) -> io::Result<u64> {
        fs::read_dir(self.root.join("audio"))?.try_fold(0u64, |total, file| {
            let meta = fs::symlink_metadata(file?.path())?;
            Ok(total.saturating_add(if meta.is_file() { meta.len() } else { 0 }))
        })
    }

    fn repair_audio(&mut self) -> io::Result<()> {
        for id in self.index()?.ids() {
            let path = record_path(&self.root, id, true)?;
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_file() => {
                    let usable = (meta.len() & !1).min(MAX_AUDIO_FILE_BYTES);
                    if usable != meta.len() {
                        let file = OpenOptions::new().write(true).open(path)?;
                        file.set_len(usable)?;
                        file.sync_all()?;
                        if let Ok(mut entry) = self.entry(id, self.index()?.draft == Some(id)) {
                            entry.audio = partial_audio(usable > 0);
                            write_json(&record_path(&self.root, id, false)?, &entry)?;
                        }
                    }
                }
                Ok(_) => return Err(invalid("Недопустимый файл аудио")),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn append_audio(&mut self, id: i64, samples: &[i16]) {
        if self.audio_failed == Some(id)
            || !lock(&self.shared)
                .current
                .is_some_and(|i| i.key.1 == id && i.backup && i.state != IntentState::Cancelled)
        {
            return;
        }
        let result = (|| {
            if self.index()?.draft != Some(id) {
                return Err(invalid("Черновик для резервного звука не сохранён"));
            }
            let len = self.audio_len(id)?;
            let available = MAX_AUDIO_FILE_BYTES
                .saturating_sub(len)
                .min(MAX_TOTAL_AUDIO_BYTES.saturating_sub(self.audio_total()?));
            let count = samples.len().min((available / 2) as usize);
            if count > 0 {
                let path = record_path(&self.root, id, true)?;
                let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
                let bytes: Vec<_> = samples[..count]
                    .iter()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                file.write_all(&bytes)?;
                file.sync_data()?;
                if len == 0 {
                    sync_dir(parent(&path))?;
                }
            }
            if count != samples.len() {
                return Err(io::Error::other("Лимит резервного звука исчерпан"));
            }
            Ok(())
        })();
        if result.is_err() {
            self.audio_failed = Some(id);
            audio_overload(&mut lock(&self.shared), id);
            if let Err(error) = self.repair_audio() {
                self.issue = Some(error.to_string());
            }
        }
    }

    fn entry(&self, id: i64, is_draft: bool) -> io::Result<Entry> {
        let path = record_path(&self.root, id, false)?;
        let entry: Entry = match self
            .committed_stage()
            .and_then(|stage| stage.entry.as_ref())
            .filter(|entry| entry.id == id)
        {
            Some(entry) => entry.clone(),
            None => read_json(&path)?,
        };
        if entry.id != id || entry.version != VERSION || !is_draft && entry.text.trim().is_empty() {
            return Err(invalid("Повреждена запись памяти"));
        }
        Ok(entry)
    }

    fn audio_status(&self, id: i64, is_draft: bool, declared: AudioStatus) -> AudioStatus {
        let has_audio = self
            .audio_len(id)
            .is_ok_and(|len| len > 0 && len <= MAX_AUDIO_FILE_BYTES);
        if has_audio && !is_draft && declared == AudioStatus::Complete {
            AudioStatus::Complete
        } else {
            partial_audio(has_audio)
        }
    }

    fn opened_entry(&self, id: i64) -> io::Result<OpenedEntry> {
        let index = self.index()?;
        let is_draft = index.draft == Some(id);
        if !is_draft && !index.phrases.contains(&id) {
            return Err(invalid("Запись не найдена"));
        }
        let entry = self.entry(id, is_draft)?;
        let audio = self.audio_status(id, is_draft, entry.audio);
        let audio_path = if audio == AudioStatus::None {
            None
        } else {
            Some(
                record_path(&self.root, id, true)?
                    .to_string_lossy()
                    .into_owned(),
            )
        };
        Ok(OpenedEntry {
            id,
            text: entry.text,
            is_draft,
            lang: entry.lang,
            preliminary: entry.preliminary,
            duration_ms: entry.duration_ms,
            audio,
            audio_path,
        })
    }

    fn meta(&self, id: i64, draft: bool) -> EntryMeta {
        let entry = self.entry(id, draft);
        let corrupt = entry.is_err();
        let entry = entry.unwrap_or_else(|_| new_entry(id, Lang::Ru, String::new(), false, 0, 0));
        EntryMeta {
            id,
            created_utc_ms: entry.created_utc_ms,
            lang: entry.lang,
            preliminary: entry.preliminary,
            preview: entry.text.chars().take(120).collect(),
            text_len: entry.text.chars().count(),
            duration_ms: entry.duration_ms,
            audio: self.audio_status(id, draft, entry.audio),
            corrupt,
        }
    }

    fn summary(&self) -> MemorySummary {
        let mut summary = MemorySummary {
            error_message: self.issue.clone(),
            ..MemorySummary::default()
        };
        summary.pending_retry = self
            .retry_removal
            .map(|(removal, _)| {
                let (kind, id) = match removal {
                    Removal::Cancel((_, id)) => ("cancel", Some(id)),
                    Removal::Entry(id) => ("delete", Some(id)),
                    Removal::All => ("clear", None),
                    Removal::Audio(id) => ("audioDelete", id),
                };
                PendingRetry {
                    kind,
                    id: id.map(|value| value.to_string()),
                }
            })
            .or_else(|| {
                self.retry_promote.map(|(id, _)| PendingRetry {
                    kind: "saveDraft",
                    id: Some(id.to_string()),
                })
            });
        if summary.pending_retry.is_none() && summary.error_message.is_some() {
            summary.pending_retry = Some(PendingRetry {
                kind: "refresh",
                id: None,
            });
        }
        let mut playable = Vec::new();
        if let Some(index) = &self.index {
            summary.items = index
                .phrases
                .iter()
                .map(|&id| self.meta(id, false))
                .collect();
            summary.draft = index.draft.map(|id| self.meta(id, true)).filter(|meta| {
                meta.corrupt || meta.text_len > 0 || meta.audio != AudioStatus::None
            });
            summary.phrase_count = summary.items.len();
            match self.audio_total() {
                Ok(total) => summary.total_audio_bytes = total,
                Err(error) if summary.error_message.is_none() => {
                    summary.error_message = Some(error.to_string())
                }
                Err(_) => (),
            }
            for meta in summary.items.iter().chain(summary.draft.iter()) {
                if !meta.corrupt && meta.audio != AudioStatus::None {
                    playable.push(meta.id);
                }
                if meta.corrupt && summary.error_message.is_none() {
                    summary.error_message = Some("Некоторые записи памяти повреждены".into());
                }
            }
        }
        let mut shared = lock(&self.shared);
        shared.playable = playable;
        summary.has_error = summary.error_message.is_some();
        summary.offer_delete_old_audio = summary.total_audio_bytes > 0
            && (!self.backup_enabled
                || summary.total_audio_bytes >= MAX_TOTAL_AUDIO_BYTES
                || shared.current.is_some_and(|intent| intent.audio_lost));
        summary
    }
}
