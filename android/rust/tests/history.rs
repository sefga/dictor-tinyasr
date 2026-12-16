// Подменяем результат распознавания в той же сборке, не добавляя тестовый API в AppCore.
include!("../src/lib.rs");

mod history {
    use super::*;
    use crate::memory::{AudioStatus, Index, PublishPoint};
    use std::{
        fs, io,
        path::Path,
        sync::{
            Mutex,
            atomic::{AtomicU64, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };

    const GENERATION: u64 = 7;
    const TIMEOUT: Duration = Duration::from_secs(10);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(0);
            loop {
                let path = std::env::temp_dir().join(format!(
                    "dictor-history-{}-{}",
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

    fn index(root: &Path) -> Index {
        serde_json::from_slice(&fs::read(root.join("index.json")).unwrap()).unwrap()
    }

    fn pcm(root: &Path, id: i64) -> PathBuf {
        root.join("audio").join(format!("{id}.pcm"))
    }

    fn worker_events(memory: &MemoryHandle) -> Vec<MemoryEvent> {
        let deadline = Instant::now() + TIMEOUT;
        let mut events = Vec::new();
        while memory.has_pending() {
            events.extend(memory.drain_events());
            assert!(Instant::now() < deadline, "Писатель памяти не завершился");
            thread::sleep(Duration::from_millis(1));
        }
        events
    }

    fn start(memory: &MemoryHandle, text: &str) -> i64 {
        let id = memory.allocate_id();
        memory.reserve_draft(GENERATION, id, Lang::Ru, 100, true);
        memory.push_audio_pcm16(id, vec![123, -456]);
        memory.write_checkpoint(GENERATION, id, Lang::Ru, text.into(), true, 20, 100);
        assert!(worker_events(memory).iter().any(|event| matches!(
            event, MemoryEvent::CheckpointSaved { id: saved, ok: true, .. } if *saved == id
        )));
        id
    }

    fn insert(memory: &MemoryHandle, text: &str) -> i64 {
        let id = start(memory, text);
        memory.finalize_session(GENERATION, id, Lang::Ru, text.into(), 30, 100);
        assert!(worker_events(memory).iter().any(|event| matches!(
            event, MemoryEvent::Finalized { id: saved, ok: true, summary, .. }
                if *saved == id && summary.items[0].audio == AudioStatus::Complete
        )));
        id
    }

    fn fill(memory: &MemoryHandle, count: usize) {
        for number in 1..=count {
            insert(memory, &format!("Фраза {number}"));
        }
    }

    fn dispatch(core: &mut AppCore, kind: &str, id: Option<i64>, payload: Value) -> Value {
        let request = json!({
            "v": 1, "kind": kind, "gen": core.generation, "seq": core.seq.unwrap_or(0) + 1,
            "id": id.map(|id| id.to_string()), "payload": payload,
        });
        serde_json::from_str(&handle_dispatch(core, &request.to_string())).unwrap()
    }

    fn copy_count(reply: &Value) -> usize {
        reply["effects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|effect| effect["kind"] == "CopyText")
            .count()
    }

    fn settle(core: &mut AppCore) -> (Value, usize) {
        let deadline = Instant::now() + TIMEOUT;
        let mut copies = 0;
        loop {
            let reply = dispatch(core, "Poll", None, json!({}));
            copies += copy_count(&reply);
            if !core.memory.as_ref().unwrap().has_pending() {
                return (reply, copies);
            }
            assert!(Instant::now() < deadline, "{reply}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn core(memory: &Arc<MemoryHandle>, id: i64) -> AppCore {
        AppCore {
            generation: Some(Generation::Number(GENERATION)),
            memory: Some(memory.clone()),
            model: State::Ready,
            state: State::Recording,
            session: Some(Session {
                id,
                generation: GENERATION,
                created_utc_ms: 100,
                auto_copy: true,
                backup_audio: true,
                shown: "Итоговый текст".into(),
                ..Session::default()
            }),
            ..AppCore::default()
        }
    }

    fn stop_and_decode(core: &mut AppCore, id: i64) {
        let stop = dispatch(core, "Stop", Some(id), json!({}));
        assert_eq!(stop["state"], "Finishing");
        assert_eq!(stop["effects"][0]["kind"], "ReleaseMic");
        assert_eq!(copy_count(&stop), 0);
        core.session.as_mut().unwrap().decoded = true;
        core.publish();
    }

    #[test]
    fn eleven_inserts_evict_only_the_oldest_phrase_and_its_audio() {
        let root = TestDir::new();
        let memory = MemoryHandle::spawn(root.0.clone());
        worker_events(&memory);
        fill(&memory, 10);
        assert!(pcm(&root.0, 1).is_file());
        assert_eq!(insert(&memory, "Фраза 11"), 11);
        let expected: Vec<_> = (2..=11).rev().collect();
        assert_eq!(index(&root.0).phrases, expected);
        assert!(!root.0.join("entries/1.json").exists());
        assert!(!pcm(&root.0, 1).exists());
        for id in expected {
            assert_eq!(fs::read(pcm(&root.0, id)).unwrap(), [123, 0, 56, 254]);
        }
    }

    #[test]
    fn identical_text_is_kept_per_session_but_finalizing_same_id_is_idempotent() {
        let root = TestDir::new();
        let memory = MemoryHandle::spawn(root.0.clone());
        worker_events(&memory);
        let first = insert(&memory, "Одна и та же фраза");
        let second = insert(&memory, "Одна и та же фраза");
        let saved = index(&root.0);
        assert_eq!(saved.phrases, [second, first]);
        memory.finalize_session(GENERATION, second, Lang::Ru, "Другой текст".into(), 40, 200);
        memory.retry_pending(memory::RetryKind::Session(second));
        for id in [first, second] {
            memory.open_entry(id);
        }
        let opened: Vec<_> = worker_events(&memory)
            .into_iter()
            .filter_map(|event| match event {
                MemoryEvent::Opened(result) => Some(result.unwrap()),
                _ => None,
            })
            .collect();
        assert_eq!(
            opened.iter().map(|entry| entry.id).collect::<Vec<_>>(),
            [first, second]
        );
        assert!(
            opened
                .iter()
                .all(|entry| entry.text == "Одна и та же фраза")
        );
        assert_eq!(index(&root.0), saved);
    }

    #[test]
    fn failed_final_keeps_tenth_phrase_and_retry_uses_same_id_without_copying() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        fill(&memory, 10);
        let id = start(&memory, "Черновик");
        let saved = index(&root.0);
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ записи индекса"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        stop_and_decode(&mut core, id);
        let (failed, copies) = settle(&mut core);
        assert_eq!(failed["state"], "Unsaved");
        assert_eq!(failed["recording"]["saveStatus"], "Failed");
        assert_eq!(failed["recording"]["canRetrySave"], true);
        assert_eq!(failed["recording"]["errorMessage"], "Отказ записи индекса");
        assert_eq!(failed["recording"]["fullText"], "Итоговый текст");
        assert_eq!(copies, 0);
        assert_eq!(index(&root.0), saved);
        assert!(pcm(&root.0, 1).is_file());
        assert_eq!(
            copy_count(&dispatch(&mut core, "Stop", Some(id), json!({}))),
            0
        );

        memory.clear_test_hook();
        for _ in 0..2 {
            assert_eq!(
                copy_count(&dispatch(&mut core, "Retry", Some(id), json!({}))),
                0
            );
            let (result, copies) = settle(&mut core);
            assert_eq!(result["state"], "Result");
            assert_eq!(result["id"], id.to_string());
            assert_eq!(result["recording"]["saveStatus"], "Saved");
            assert_eq!(copies, 0);
            let retried = index(&root.0);
            assert_eq!(retried.revision, saved.revision + 1);
            assert_eq!(retried.phrases, (2..=11).rev().collect::<Vec<_>>());
            assert_eq!(retried.draft, None);
        }
        assert!(!pcm(&root.0, 1).exists());
    }

    #[test]
    fn dismissing_unsaved_result_preserves_the_recoverable_draft() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        let id = start(&memory, "Черновик");
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ записи индекса"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        stop_and_decode(&mut core, id);
        assert_eq!(settle(&mut core).0["state"], "Unsaved");
        memory.clear_test_hook();
        dispatch(&mut core, "DismissResult", Some(id), json!({"force":true}));
        settle(&mut core);
        dispatch(&mut core, "SaveDraft", Some(id), json!({}));
        settle(&mut core);
        let saved = index(&root.0);
        assert_eq!(saved.draft, None);
        assert!(saved.phrases.contains(&id));
    }

    #[test]
    fn retry_after_unrelated_history_change_preserves_both_operations() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        fill(&memory, 2);
        let id = start(&memory, "Черновик");
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ записи индекса"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        stop_and_decode(&mut core, id);
        assert_eq!(settle(&mut core).0["state"], "Unsaved");
        memory.clear_test_hook();
        dispatch(&mut core, "Delete", Some(1), json!({}));
        settle(&mut core);
        dispatch(&mut core, "Retry", Some(id), json!({}));
        let (result, _) = settle(&mut core);
        assert_eq!(result["state"], "Result", "{result}");
        let saved = index(&root.0);
        assert!(!saved.phrases.contains(&1));
        assert!(saved.phrases.contains(&id));
    }

    #[test]
    fn retry_after_target_deletion_does_not_leave_finishing() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        let id = start(&memory, "Черновик");
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ записи индекса"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        stop_and_decode(&mut core, id);
        assert_eq!(settle(&mut core).0["state"], "Unsaved");
        memory.clear_test_hook();
        dispatch(&mut core, "Delete", Some(id), json!({}));
        settle(&mut core);
        dispatch(&mut core, "Retry", Some(id), json!({}));
        let (result, _) = settle(&mut core);
        assert_ne!(result["state"], "Finishing", "{result}");
        assert!(!index(&root.0).phrases.contains(&id));
    }

    #[test]
    fn failed_deletion_exposes_retry_to_a_new_view_until_success() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        fill(&memory, 1);
        let mut core = core(&memory, 1);
        core.state = State::Ready;
        core.session = None;
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ удаления"));
            }
            Ok(())
        });
        dispatch(&mut core, "Delete", Some(1), json!({}));
        let failed = settle(&mut core).0;
        assert_eq!(failed["memory"]["pendingRetry"]["kind"], "delete");
        assert_eq!(failed["memory"]["pendingRetry"]["id"], "1");
        let fresh_view = dispatch(&mut core, "Memory", None, json!({}));
        assert_eq!(fresh_view["memory"]["pendingRetry"]["kind"], "delete");
        settle(&mut core);
        memory.clear_test_hook();
        dispatch(&mut core, "Retry", Some(1), json!({"retryKind":"delete"}));
        let retried = settle(&mut core).0;
        assert!(retried["memory"]["pendingRetry"].is_null(), "{retried}");
        assert!(!index(&root.0).phrases.contains(&1));
    }

    #[test]
    fn failed_draft_promotion_can_be_retried_while_result_is_unsaved() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        let id = start(&memory, "Черновик");
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Нет места"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        stop_and_decode(&mut core, id);
        assert_eq!(settle(&mut core).0["state"], "Unsaved");
        dispatch(&mut core, "SaveDraft", Some(id), json!({}));
        let failed = settle(&mut core).0;
        assert_eq!(
            failed["memory"]["pendingRetry"]["kind"], "saveDraft",
            "{failed}"
        );
        memory.clear_test_hook();
        dispatch(
            &mut core,
            "Retry",
            Some(id),
            json!({"retryKind":"saveDraft"}),
        );
        settle(&mut core);
        assert!(index(&root.0).phrases.contains(&id));
    }

    #[test]
    fn failed_checkpoint_can_be_retried_and_acknowledged() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        let id = start(&memory, "Старый черновик");
        let mut core = core(&memory, id);
        core.speech = Some(Speech::spawn().unwrap());
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Нет места"));
            }
            Ok(())
        });
        dispatch(&mut core, "Poll", None, json!({}));
        let failed = settle(&mut core).0;
        assert_eq!(failed["recording"]["checkpointFailed"], true, "{failed}");
        memory.clear_test_hook();
        dispatch(&mut core, "Retry", Some(id), json!({}));
        let saved = settle(&mut core).0;
        assert_eq!(saved["recording"]["checkpointFailed"], false, "{saved}");
        assert_eq!(core.session.as_ref().unwrap().saved.0, "Итоговый текст");
    }

    #[test]
    fn retry_failed_delete_after_an_unrelated_delete() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        fill(&memory, 2);
        let mut core = core(&memory, 1);
        core.state = State::Ready;
        core.session = None;
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ удаления"));
            }
            Ok(())
        });
        dispatch(&mut core, "Delete", Some(1), json!({}));
        assert_eq!(settle(&mut core).0["memory"]["pendingRetry"]["id"], "1");
        memory.clear_test_hook();
        dispatch(&mut core, "Delete", Some(2), json!({}));
        let after_other = settle(&mut core).0;
        assert_eq!(
            after_other["memory"]["pendingRetry"]["id"], "1",
            "{after_other}"
        );
        dispatch(&mut core, "Retry", Some(1), json!({"retryKind":"delete"}));
        let result = settle(&mut core).0;
        assert!(result["memory"]["pendingRetry"].is_null(), "{result}");
        assert!(index(&root.0).phrases.is_empty());
    }

    #[test]
    fn retry_clear_does_not_delete_new_history_after_confirmation() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        fill(&memory, 1);
        let mut core = core(&memory, 1);
        core.state = State::Ready;
        core.session = None;
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ очистки"));
            }
            Ok(())
        });
        dispatch(&mut core, "Clear", None, json!({}));
        assert_eq!(
            settle(&mut core).0["memory"]["pendingRetry"]["kind"],
            "clear"
        );
        memory.clear_test_hook();
        insert(&memory, "Новая фраза");
        dispatch(&mut core, "Retry", None, json!({"retryKind":"clear"}));
        let result = settle(&mut core).0;
        assert!(
            result["memory"]["hasError"].as_bool().unwrap_or(false),
            "{result}"
        );
        assert_eq!(index(&root.0).phrases.len(), 2);
    }

    #[test]
    fn intent_and_repeated_stop_are_ordered_around_index_replacement() {
        for point in [
            PublishPoint::BeforeIndexReplace,
            PublishPoint::AfterIndexReplace,
        ] {
            for command in ["Cancel", "Interrupted", "Lock", "Stop"] {
                let root = TestDir::new();
                let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
                worker_events(&memory);
                fill(&memory, 10);
                let id = start(&memory, "Черновик");
                let saved = index(&root.0);
                let (reached, reached_rx) = mpsc::sync_channel(0);
                let (resume, resume_rx) = mpsc::channel();
                let resume_rx = Mutex::new(resume_rx);
                memory.set_test_hook(move |current| {
                    if current == point && reached.send(()).is_ok() {
                        resume_rx
                            .lock()
                            .unwrap()
                            .recv_timeout(TIMEOUT)
                            .map_err(io::Error::other)?;
                    }
                    Ok(())
                });
                let mut core = core(&memory, id);
                stop_and_decode(&mut core, id);
                reached_rx.recv_timeout(TIMEOUT).unwrap();
                let before_replace = point == PublishPoint::BeforeIndexReplace;
                let at_barrier = index(&root.0);
                assert_eq!(
                    at_barrier.revision,
                    saved.revision + u64::from(!before_replace)
                );
                assert_eq!(at_barrier.phrases.contains(&id), !before_replace);
                assert_eq!(at_barrier.draft, before_replace.then_some(id));
                assert!(pcm(&root.0, 1).is_file());
                let competing = dispatch(&mut core, command, Some(id), json!({}));
                assert_eq!(copy_count(&competing), 0, "{point:?}/{command}");
                memory.clear_test_hook();
                drop(reached_rx);
                resume.send(()).unwrap();

                let (reply, copies) = settle(&mut core);
                let actual = index(&root.0);
                let committed = !before_replace || command == "Stop";
                assert_eq!(actual.revision, saved.revision + 1);
                assert_eq!(
                    actual.phrases,
                    if committed {
                        (2..=11).rev().collect::<Vec<_>>()
                    } else {
                        saved.phrases
                    }
                );
                let interrupted_draft = before_replace && matches!(command, "Interrupted" | "Lock");
                assert_eq!(actual.draft, interrupted_draft.then_some(id));
                assert_eq!(pcm(&root.0, id).is_file(), committed || interrupted_draft);
                assert_eq!(pcm(&root.0, 1).exists(), !committed);
                if command == "Lock" {
                    assert_eq!(reply["recording"]["fullText"], "");
                    assert_eq!(reply["memory"]["items"], json!([]));
                    assert_eq!(reply["memory"]["draft"], Value::Null);
                }
                if committed {
                    assert_eq!(reply["state"], "Result");
                    assert_eq!(core.session.as_ref().unwrap().shown, "Итоговый текст");
                    if command != "Lock" {
                        assert_eq!(reply["recording"]["fullText"], "Итоговый текст");
                    }
                } else if interrupted_draft {
                    let draft = core.summary.as_ref().unwrap().draft.as_ref().unwrap();
                    assert_eq!(draft.preview, "Итоговый текст");
                    assert_eq!(draft.audio, AudioStatus::Partial);
                } else {
                    assert_eq!(reply["state"], "Ready");
                    assert!(!root.0.join("entries").join(format!("{id}.json")).exists());
                }

                // Повторный Stop не выпускает вторую команду копирования.
                assert_eq!(
                    copies,
                    usize::from(command == "Stop"),
                    "{point:?}/{command}"
                );
                if command == "Stop" {
                    let token = reply["recording"]["copyToken"].as_str().unwrap();
                    dispatch(
                        &mut core,
                        "EffectResult",
                        Some(id),
                        json!({"token": token, "ok": true}),
                    );
                    assert_eq!(
                        copy_count(&dispatch(&mut core, "Stop", Some(id), json!({}))),
                        0
                    );
                    assert_eq!(settle(&mut core).1, 0);
                    assert_eq!(index(&root.0), actual);
                }
            }
        }
    }

    #[test]
    fn failed_cancel_warns_that_draft_may_remain_and_does_not_copy() {
        let root = TestDir::new();
        let memory = Arc::new(MemoryHandle::spawn(root.0.clone()));
        worker_events(&memory);
        let id = start(&memory, "Черновик");
        let saved = index(&root.0);
        memory.set_test_hook(|point| {
            if point == PublishPoint::BeforeIndexReplace {
                return Err(io::Error::other("Отказ удаления"));
            }
            Ok(())
        });
        let mut core = core(&memory, id);
        core.state = State::Finishing;
        core.session.as_mut().unwrap().decoded = true;
        assert_eq!(
            copy_count(&dispatch(&mut core, "Cancel", Some(id), json!({}))),
            0
        );
        let (reply, copies) = settle(&mut core);
        assert_eq!(reply["state"], "Error");
        assert_eq!(reply["memory"]["hasError"], true);
        assert_eq!(
            reply["recording"]["errorMessage"],
            "Не удалось подтвердить отмену; черновик мог сохраниться: Отказ удаления"
        );
        assert_eq!(reply["memory"]["draft"]["preview"], "Черновик");
        assert_eq!(copies, 0);
        assert_eq!(index(&root.0), saved);
        assert!(pcm(&root.0, id).is_file());
    }
}
