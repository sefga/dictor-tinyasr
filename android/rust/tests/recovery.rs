use dictor_android::memory::{
    AudioStatus, Index, Lang, MemoryEvent, MemoryHandle, MemorySummary, OpenedEntry, PublishPoint,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

const GENERATION: u64 = 3;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "dictor-recovery-{}-{}",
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
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut events = Vec::new();
    while memory.has_pending() {
        events.extend(memory.drain_events());
        assert!(Instant::now() < deadline, "Писатель памяти не завершился");
        thread::sleep(Duration::from_millis(1));
    }
    events
}

fn boot(root: &Path) -> (MemoryHandle, MemorySummary) {
    let memory = MemoryHandle::spawn(root.to_path_buf());
    let summary = events(&memory)
        .into_iter()
        .find_map(|event| match event {
            MemoryEvent::Booted { summary, .. } => Some(summary),
            _ => None,
        })
        .expect("Писатель не сообщил о загрузке");
    (memory, summary)
}

fn index(root: &Path) -> Index {
    serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap()
}

fn entry(root: &Path, id: i64) -> PathBuf {
    root.join("entries").join(format!("{id}.json"))
}

fn audio(root: &Path, id: i64) -> PathBuf {
    root.join("audio").join(format!("{id}.pcm"))
}

fn start(memory: &MemoryHandle, created: u64, backup: bool) -> i64 {
    let id = memory.allocate_id();
    assert!(id > 0);
    memory.reserve_draft(GENERATION, id, Lang::Ru, created, backup);
    id
}

fn insert(memory: &MemoryHandle, text: &str, created: u64, backup: bool) -> i64 {
    let id = start(memory, created, backup);
    if backup {
        memory.push_audio_pcm16(id, vec![23, -15]);
        events(memory);
    }
    memory.finalize_session(GENERATION, id, Lang::Ru, text.into(), 42, created);
    assert!(events(memory).iter().any(|event| matches!(
        event, MemoryEvent::Finalized { id: saved, ok: true, .. } if *saved == id
    )));
    id
}

fn open(memory: &MemoryHandle, id: i64) -> Result<OpenedEntry, String> {
    memory.open_entry(id);
    events(memory)
        .into_iter()
        .find_map(|event| match event {
            MemoryEvent::Opened(result) => Some(result),
            _ => None,
        })
        .expect("Писатель не ответил на Open")
}

#[test]
fn crash_at_each_publication_boundary_recovers_index_and_entries() {
    const TEST: &str = "crash_at_each_publication_boundary_recovers_index_and_entries";
    const CRASH_POINT: &str = "DICTOR_RECOVERY_TEST_POINT";
    const CRASH_ROOT: &str = "DICTOR_RECOVERY_TEST_ROOT";
    const EXIT_CODE: i32 = 73;
    const POINTS: [PublishPoint; 5] = [
        PublishPoint::BeforeEntry,
        PublishPoint::AfterEntry,
        PublishPoint::BeforeIndexReplace,
        PublishPoint::AfterIndexReplace,
        PublishPoint::BeforeCleanup,
    ];

    if let Some(mode) = std::env::var_os(CRASH_POINT) {
        let mode = mode.to_str().unwrap();
        let root = PathBuf::from(std::env::var_os(CRASH_ROOT).unwrap());
        let first = mode == "first";
        let point = if first {
            PublishPoint::BeforeEntry
        } else {
            POINTS[mode.parse::<usize>().unwrap()]
        };
        let (memory, summary) = boot(&root);
        assert!(!summary.has_error);
        let id = start(&memory, 123, !first);
        if !first {
            memory.push_audio_pcm16(id, vec![1, -2]);
            memory.write_checkpoint(
                GENERATION,
                id,
                Lang::Ru,
                "Контрольный текст".into(),
                true,
                30,
                123,
            );
            assert!(events(&memory).iter().any(|event| matches!(
                event, MemoryEvent::CheckpointSaved { id: saved, ok: true, .. } if *saved == id
            )));
        } else {
            events(&memory);
        }
        // Остановка процесса здесь не даёт писателю разобрать ошибку или дочистить журнал.
        memory.set_test_hook(move |current| {
            if current == point {
                std::process::exit(EXIT_CODE);
            }
            Ok(())
        });
        memory.finalize_session(GENERATION, id, Lang::Ru, "Готовый текст".into(), 42, 123);
        events(&memory);
        panic!("Писатель не дошёл до точки {point:?}");
    }

    for mode in ["first", "0", "1", "2", "3", "4"] {
        let root = TestDir::new();
        let (memory, summary) = boot(&root.0);
        assert!(!summary.has_error);
        let first = mode == "first";
        let old_id = (!first).then(|| insert(&memory, "Старая фраза", 321, true));
        let baseline = index(&root.0);
        let new_id = baseline.next_id;
        drop(memory);
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(CRASH_ROOT, &root.0)
            .env(CRASH_POINT, mode)
            .output()
            .unwrap();
        assert_eq!(
            child.status.code(),
            Some(EXIT_CODE),
            "{mode}: {} {}",
            String::from_utf8_lossy(&child.stdout),
            String::from_utf8_lossy(&child.stderr)
        );

        let committed = matches!(mode, "3" | "4");
        let has_draft = !first && !committed;
        let expected_ids: Vec<_> = committed
            .then_some(new_id)
            .into_iter()
            .chain(old_id)
            .collect();
        let disk_index = index(&root.0);
        assert_eq!(
            disk_index.revision,
            baseline.revision + if first { 1 } else { 2 } + u64::from(committed),
            "{mode}"
        );
        assert_eq!(disk_index.phrases, expected_ids, "{mode}");
        assert_eq!(disk_index.draft, has_draft.then_some(new_id), "{mode}");
        assert_eq!(
            root.0.join("entry-stage.json").exists(),
            !matches!(mode, "first" | "0")
        );

        for _ in 0..2 {
            let (reopened, recovered) = boot(&root.0);
            assert!(
                !recovered.has_error,
                "{mode}: {:?}",
                recovered.error_message
            );
            assert_eq!(
                recovered
                    .items
                    .iter()
                    .map(|item| item.id)
                    .collect::<Vec<_>>(),
                expected_ids
            );
            assert_eq!(
                recovered.draft.as_ref().map(|draft| draft.id),
                has_draft.then_some(new_id)
            );
            if let Some(old_id) = old_id {
                assert_eq!(open(&reopened, old_id).unwrap().text, "Старая фраза");
                assert_eq!(fs::read(audio(&root.0, old_id)).unwrap(), [23, 0, 241, 255]);
            }
            if first {
                assert!(open(&reopened, new_id).is_err());
                assert!(!entry(&root.0, new_id).exists());
                assert!(!audio(&root.0, new_id).exists());
            } else {
                let opened = open(&reopened, new_id).unwrap();
                assert_eq!(opened.is_draft, has_draft);
                assert_eq!(
                    opened.text,
                    if committed {
                        "Готовый текст"
                    } else {
                        "Контрольный текст"
                    }
                );
                assert_eq!(opened.preliminary, has_draft);
                assert_eq!(
                    opened.audio,
                    if committed {
                        AudioStatus::Complete
                    } else {
                        AudioStatus::Partial
                    }
                );
                assert_eq!(fs::read(audio(&root.0, new_id)).unwrap(), [1, 0, 254, 255]);
            }
            assert_eq!(index(&root.0), disk_index);
            assert!(!root.0.join("entry-stage.json").exists());
            assert!(fs::read_dir(&root.0).unwrap().all(|file| {
                !file
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".dictor-tmp-")
            }));
        }
    }
}

#[test]
fn error_after_index_replacement_confirms_commit_without_a_duplicate() {
    let root = TestDir::new();
    let (memory, _) = boot(&root.0);
    let id = start(&memory, 1, false);
    events(&memory);
    let before = index(&root.0);
    memory.set_test_hook(|point| {
        if point == PublishPoint::AfterIndexReplace {
            return Err(io::Error::other("Не подтверждена запись после замены"));
        }
        Ok(())
    });
    memory.finalize_session(GENERATION, id, Lang::Ru, "Первая версия".into(), 42, 1);
    let finalized = events(&memory);
    assert!(
        finalized.iter().any(|event| matches!(
            event, MemoryEvent::Finalized { id: saved, ok: true, error: None, .. } if *saved == id
        )),
        "{finalized:?}"
    );
    let committed = index(&root.0);
    assert_eq!(committed.revision, before.revision + 1);
    assert_eq!(committed.phrases, [id]);
    memory.clear_test_hook();
    memory.retry_pending(dictor_android::memory::RetryKind::Session(id));
    memory.finalize_session(GENERATION, id, Lang::Ru, "Запоздалый дубль".into(), 50, 1);
    events(&memory);
    drop(memory);

    let (memory, recovered) = boot(&root.0);
    assert!(!recovered.has_error);
    assert_eq!(recovered.phrase_count, 1);
    assert_eq!(open(&memory, id).unwrap().text, "Первая версия");
    assert_eq!(index(&root.0), committed);
}

#[test]
fn clock_jumps_do_not_change_publication_order() {
    let root = TestDir::new();
    let (memory, _) = boot(&root.0);
    let mut revision = index(&root.0).revision;
    let mut expected = Vec::new();
    for created in [1_700_000_000_000, 100, 2_000_000_000_000, 200] {
        let id = insert(&memory, "Фраза", created, false);
        expected.insert(0, (id, created));
        let saved = index(&root.0);
        assert!(saved.revision > revision);
        assert_eq!(
            saved.phrases,
            expected.iter().map(|&(id, _)| id).collect::<Vec<_>>()
        );
        revision = saved.revision;
    }
    drop(memory);
    let (_, recovered) = boot(&root.0);
    assert_eq!(
        recovered
            .items
            .iter()
            .map(|item| (item.id, item.created_utc_ms))
            .collect::<Vec<_>>(),
        expected
    );
    assert_eq!(index(&root.0).revision, revision);
}

#[test]
fn reopening_a_deferred_draft_and_saving_it_reuses_its_id() {
    let root = TestDir::new();
    let (memory, _) = boot(&root.0);
    let old_id = insert(&memory, "Старая фраза", 9, false);
    let id = start(&memory, 100, true);
    memory.push_audio_pcm16(id, vec![51]);
    memory.write_checkpoint(
        GENERATION,
        id,
        Lang::En,
        "Deferred draft".into(),
        true,
        42,
        100,
    );
    events(&memory);
    let deferred = index(&root.0);
    drop(memory);

    let (memory, recovered) = boot(&root.0);
    assert_eq!(recovered.draft.unwrap().id, id);
    assert_eq!(recovered.phrase_count, 1);
    for _ in 0..2 {
        let opened = open(&memory, id).unwrap();
        assert!(opened.is_draft);
        assert_eq!(opened.text, "Deferred draft");
        assert_eq!(index(&root.0), deferred);
    }
    memory.save_draft_as_phrase();
    let saved = events(&memory);
    assert!(
        saved.iter().any(|event| matches!(
            event, MemoryEvent::DraftAction { id: promoted, ok: true, .. } if *promoted == id
        )),
        "{saved:?}"
    );
    let promoted = index(&root.0);
    assert_eq!(promoted.revision, deferred.revision + 1);
    assert_eq!(promoted.next_id, deferred.next_id);
    assert_eq!(promoted.phrases, [id, old_id]);
    assert_eq!(promoted.draft, None);
    for _ in 0..2 {
        memory.save_draft_as_phrase();
        events(&memory);
        let opened = open(&memory, id).unwrap();
        assert!(!opened.is_draft);
        assert!(opened.preliminary);
        assert_eq!(opened.lang, Lang::En);
        assert_eq!(opened.text, "Deferred draft");
        assert_eq!(opened.audio, AudioStatus::Partial);
        assert_eq!(index(&root.0), promoted);
    }
    assert_eq!(fs::read(audio(&root.0, id)).unwrap(), [51, 0]);
}

#[test]
fn corrupt_entry_does_not_hide_healthy_phrases() {
    let root = TestDir::new();
    let (memory, _) = boot(&root.0);
    let first = insert(&memory, "Первая", 1, false);
    let damaged = insert(&memory, "Повреждённая", 2, false);
    let last = insert(&memory, "Последняя", 3, false);
    let saved = index(&root.0);
    drop(memory);
    fs::write(entry(&root.0, damaged), b"{").unwrap();

    let (memory, recovered) = boot(&root.0);
    assert!(recovered.has_error);
    assert_eq!(
        recovered
            .items
            .iter()
            .map(|item| (item.id, item.corrupt))
            .collect::<Vec<_>>(),
        [(last, false), (damaged, true), (first, false)]
    );
    assert!(open(&memory, damaged).is_err());
    assert_eq!(open(&memory, first).unwrap().text, "Первая");
    assert_eq!(open(&memory, last).unwrap().text, "Последняя");
    assert_eq!(index(&root.0), saved);
    assert_eq!(fs::read(entry(&root.0, damaged)).unwrap(), b"{");
}

fn assert_index_refused(index_bytes: impl FnOnce(Index) -> Vec<u8>) {
    let root = TestDir::new();
    let (memory, _) = boot(&root.0);
    let id = insert(&memory, "Исходная фраза", 1, true);
    let original = index(&root.0);
    drop(memory);
    fs::write(root.0.join("index.json"), index_bytes(original)).unwrap();
    let orphan = audio(&root.0, 100);
    fs::write(&orphan, [1, 2, 3]).unwrap();
    let temp = root.0.join(".dictor-tmp-test");
    fs::write(&temp, b"pending").unwrap();
    let paths = [
        root.0.join("index.json"),
        entry(&root.0, id),
        audio(&root.0, id),
        orphan,
        temp,
    ];
    let before = paths.each_ref().map(|path| fs::read(path).unwrap());

    let (memory, unusable) = boot(&root.0);
    assert!(unusable.has_error);
    assert!(unusable.error_message.is_some());
    assert_eq!(memory.allocate_id(), 0);
    assert!(open(&memory, id).is_err());
    memory.retry_pending(dictor_android::memory::RetryKind::Session(id));
    memory.clear_all();
    let refused = events(&memory);
    assert!(
        refused.iter().any(|event| matches!(
            event,
            MemoryEvent::Mutated {
                ok: false,
                error: Some(_),
                ..
            }
        )),
        "{refused:?}"
    );
    assert_eq!(paths.map(|path| fs::read(path).unwrap()), before);
}

#[test]
fn unreadable_or_future_index_is_not_replaced_and_disables_cleanup() {
    assert_index_refused(|_| b"{".to_vec());
    assert_index_refused(|mut index| {
        index.version = 2;
        serde_json::to_vec(&index).unwrap()
    });
}

#[test]
fn unsupported_legacy_version_leaves_migration_inputs_untouched() {
    assert_index_refused(|mut index| {
        // Версия 1 пока не умеет преобразовывать более старые индексы.
        index.version = 0;
        serde_json::to_vec(&index).unwrap()
    });
}

#[test]
fn full_disk_or_write_denial_keeps_checkpoint_and_can_retry_same_id() {
    for kind in [io::ErrorKind::StorageFull, io::ErrorKind::PermissionDenied] {
        let root = TestDir::new();
        let (memory, _) = boot(&root.0);
        let old_id = insert(&memory, "Старая фраза", 99, false);
        let id = start(&memory, 100, false);
        memory.write_checkpoint(GENERATION, id, Lang::Ru, "Черновик".into(), true, 15, 100);
        events(&memory);
        let checkpoint = index(&root.0);
        memory.set_test_hook(move |point| match point {
            PublishPoint::BeforeEntry => Err(io::Error::new(kind, "Диск недоступен для записи")),
            _ => Ok(()),
        });
        memory.finalize_session(GENERATION, id, Lang::Ru, "Готовая фраза".into(), 30, 100);
        let failed = events(&memory);
        assert!(
            failed.iter().any(|event| matches!(
                event, MemoryEvent::Finalized { id: failed, ok: false, error: Some(error), summary }
                    if *failed == id && error == "Диск недоступен для записи" && summary.has_error
            )),
            "{failed:?}"
        );
        assert_eq!(index(&root.0), checkpoint);
        assert_eq!(open(&memory, id).unwrap().text, "Черновик");
        assert_eq!(open(&memory, old_id).unwrap().text, "Старая фраза");

        memory.clear_test_hook();
        memory.retry_pending(dictor_android::memory::RetryKind::Session(id));
        let retried = events(&memory);
        assert!(
            retried.iter().any(|event| matches!(
                event, MemoryEvent::Finalized { id: saved, ok: true, .. } if *saved == id
            )),
            "{retried:?}"
        );
        let saved = index(&root.0);
        assert_eq!(saved.revision, checkpoint.revision + 1);
        assert_eq!(saved.phrases, [id, old_id]);
        assert_eq!(saved.draft, None);
        assert_eq!(open(&memory, id).unwrap().text, "Готовая фраза");
    }
}
