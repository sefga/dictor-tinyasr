// Подставляем ответы ASR, сохраняя реальные переходы моста и запись на диск.
include!("../src/lib.rs");

mod interruptions {
    use super::*;
    use crate::memory::PublishPoint;
    use std::{
        fs, io,
        path::Path,
        process,
        sync::{
            Mutex,
            atomic::{AtomicU64, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };

    const MODES: [bool; 2] = [false, true];
    const DRAFT: &str = "Контрольный текст";
    const FINAL: &str = "Итоговый текст";
    const OLD: &str = "Прежняя фраза";
    const START: u64 = 1_100;
    const TIMEOUT: Duration = Duration::from_secs(10);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "dictor-interruptions-{}-{}",
                process::id(),
                NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Recorder {
        core: AppCore,
        outcomes: mpsc::Sender<Outcome>,
        ts: u64,
    }

    impl Recorder {
        fn boot(root: &Path, generation: u64) -> Self {
            let (outcomes, receiver) = mpsc::channel();
            let mut speech = Speech::spawn().unwrap();
            speech.outcomes = receiver;
            let core = AppCore {
                speech: Some(speech),
                ..AppCore::new()
            };
            let mut recorder = Self {
                core,
                outcomes,
                ts: 1,
            };
            no_effects(&recorder.send("Boot", None, json!({"rootDir": root, "gen": generation})));
            let idle = recorder.wait_for(|reply| reply["pending"] == false);
            assert_eq!(idle["state"], "Cold");
            assert!(idle.get("id").is_none());
            no_effects(&idle);
            recorder
        }

        fn enable_recording(&mut self) {
            no_effects(&self.send("Capabilities", None, capabilities()));
            no_effects(&self.send(
                "Settings",
                None,
                json!({"autoCopy": true, "backupAudio": true}),
            ));
            self.core.state = State::Ready;
            self.core.model = State::Ready;
        }

        fn send(&mut self, kind: &str, id: Option<i64>, payload: Value) -> Value {
            let event = json!({
                "v": 1, "kind": kind, "gen": self.core.generation, "seq": self.core.seq.unwrap_or(0) + 1,
                "id": id.map(|id| id.to_string()), "tsMs": self.ts, "payload": payload
            });
            self.dispatch(event)
        }

        fn dispatch(&mut self, event: Value) -> Value {
            serde_json::from_str(&handle_dispatch(&mut self.core, &event.to_string())).unwrap()
        }

        fn memory(&self) -> &MemoryHandle {
            self.core.memory.as_deref().unwrap()
        }

        fn wait_for(&mut self, done: impl Fn(&Value) -> bool) -> Value {
            let deadline = Instant::now() + TIMEOUT;
            loop {
                let reply = self.send("Poll", None, json!({}));
                if done(&reply) {
                    return reply;
                }
                no_effects(&reply);
                assert!(Instant::now() < deadline, "Состояние не наступило: {reply}");
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn settled(&mut self) -> Value {
            self.wait_for(|reply| reply["pending"] == false)
        }

        fn seed_history(&mut self) -> i64 {
            let generation = self.core.generation.as_ref().unwrap().number().unwrap();
            let id = self.memory().allocate_id();
            self.memory()
                .reserve_draft(generation, id, Lang::Ru, 100, false);
            self.memory()
                .finalize_session(generation, id, Lang::Ru, OLD.into(), 30, 100);
            let reply = self.settled();
            assert_eq!(reply["memory"]["phraseCount"], 1);
            assert_eq!(reply["memory"]["items"][0]["preview"], OLD);
            no_effects(&reply);
            id
        }

        fn down(&mut self, private: bool, source: &str) -> i64 {
            self.ts = 1_000;
            let reply = self.send(
                "Down",
                None,
                json!({"privateMode": private, "source": source}),
            );
            assert_eq!(reply["state"], "Starting", "{reply}");
            assert_eq!(reply["recording"]["privateMode"], private);
            let id = reply["id"].as_str().unwrap().parse().unwrap();
            only_effect(&reply, "RequestCapture", id);
            id
        }

        fn start(&mut self, private: bool, source: &str) -> i64 {
            let id = self.down(private, source);
            self.ts = START;
            let reply = self.send(
                "CaptureReady",
                Some(id),
                json!({"rate": 16000, "source": "mic"}),
            );
            assert_eq!(reply["state"], "Recording", "{reply}");
            no_effects(&reply);
            id
        }

        fn checkpoint(&mut self, id: i64, private: bool) {
            let session = self.core.session.as_mut().unwrap();
            session.shown = DRAFT.into();
            session.transcript = transcript(DRAFT);
            if !private {
                self.memory().push_audio_pcm16(id, vec![123, -456]);
            }
            let poll = self.send("Poll", None, json!({}));
            no_effects(&poll);
            let reply = if private {
                poll
            } else {
                // CheckpointSaved подтверждает запись, но снимок списка обновляет Memory.
                no_effects(&self.send("Memory", None, json!({})));
                self.wait_for(|reply| reply["memory"]["draft"]["preview"] == DRAFT)
            };
            assert_eq!(reply["recording"]["preview"], DRAFT);
            assert_eq!(reply["memory"]["draft"].is_null(), private);
            no_effects(&reply);
        }

        fn finish(&mut self, id: i64, text: &str) {
            no_effects(&self.send("CaptureClosed", Some(id), json!({})));
            assert_eq!(handle_pcm(&self.core, id, &[0]), 1);
            self.outcomes
                .send(Outcome::Done(id, transcript(text), 50))
                .unwrap();
        }

        fn result(&mut self) -> Value {
            self.wait_for(|reply| reply["state"] == "Result")
        }
    }

    fn capabilities() -> Value {
        json!({
            "micPerm": true, "activityVisible": true, "overlayPerm": true,
            "notifPerm": true, "channelEnabled": true, "canDirectMic": true, "overlayVisible": true
        })
    }

    fn transcript(text: &str) -> Transcript {
        let mut transcript = Transcript::default();
        transcript.committed = text.into();
        transcript.has_speech = !text.trim().is_empty();
        transcript
    }

    fn no_effects(reply: &Value) {
        assert_eq!(reply["effects"], json!([]), "{reply}");
    }

    fn only_effect<'a>(reply: &'a Value, kind: &str, id: i64) -> &'a Value {
        assert_eq!(reply["effects"].as_array().unwrap().len(), 1, "{reply}");
        let effect = &reply["effects"][0];
        assert_eq!(effect["kind"], kind, "{reply}");
        assert_eq!(effect["id"], id.to_string(), "{reply}");
        effect
    }

    fn releasing(reply: &Value, id: i64) {
        assert_eq!(reply["state"], "Finishing", "{reply}");
        assert_eq!(reply["recording"]["fullText"], "");
        only_effect(reply, "ReleaseMic", id);
    }

    fn assert_interrupted(reply: &Value, id: i64, private: bool, error: &str) {
        assert!(
            reply["recording"]["errorMessage"]
                .as_str()
                .unwrap()
                .starts_with(error),
            "{reply}"
        );
        assert_eq!(reply["recording"]["fullText"], "");
        assert_eq!(reply["memory"]["phraseCount"], 0);
        if private {
            assert_eq!(reply["state"], "Error");
            assert_eq!(reply["recording"]["preview"], "");
            assert!(reply["memory"]["draft"].is_null());
        } else {
            assert_eq!(reply["memory"]["draft"]["id"], id.to_string());
            assert_eq!(reply["memory"]["draft"]["preview"], FINAL);
            assert_eq!(reply["memory"]["draft"]["preliminary"], true);
        }
        no_effects(reply);
    }

    #[test]
    fn e01_e04_and_e12_control_visibility_and_system_interruptions() {
        let mut secure = capabilities();
        secure["secureWindow"] = json!(true);
        secure["overlayVisible"] = json!(false);
        let mut no_notification = secure.clone();
        no_notification["channelEnabled"] = json!(false);
        let mut left_screen = capabilities();
        left_screen["activityVisible"] = json!(false);

        let cases = [
            (
                "E01: свёрнуто",
                "bubble",
                Some(("Hide", json!({"collapsed": true}))),
                "Capabilities",
                no_notification.clone(),
                "E03:",
            ),
            (
                "E02: скрыто",
                "bubble",
                None,
                "Hide",
                json!({"collapsed": false}),
                "E02:",
            ),
            (
                "E02: жест потерян",
                "bubble",
                None,
                "GestureLost",
                json!({}),
                "E02:",
            ),
            (
                "E03: защищённое окно",
                "bubble",
                Some(("Capabilities", secure)),
                "Capabilities",
                no_notification,
                "E03:",
            ),
            (
                "E03: уход с экрана",
                "screen",
                None,
                "Capabilities",
                left_screen,
                "E03:",
            ),
            ("E04: блокировка", "screen", None, "Lock", json!({}), "E04:"),
            (
                "E04: звонок",
                "screen",
                None,
                "Interrupted",
                json!({"reason": "call"}),
                "E04:",
            ),
            (
                "E04: потеря источника",
                "screen",
                None,
                "RouteLost",
                json!({}),
                "E04:",
            ),
            (
                "E12: переполнение PCM",
                "screen",
                None,
                "Interrupted",
                json!({"reason": "overflow"}),
                "E12:",
            ),
            (
                "E12: давление памяти",
                "screen",
                Some(("Trim", json!({"critical": false}))),
                "Trim",
                json!({"critical": true}),
                "E12:",
            ),
        ];

        for (case, source, keep, kind, payload, error) in cases {
            for private in MODES {
                let root = TestDir::new();
                let mut recorder = Recorder::boot(&root.0, 1);
                recorder.enable_recording();
                let id = recorder.start(private, source);
                recorder.checkpoint(id, private);
                if let Some((kind, payload)) = &keep {
                    let continues = recorder.send(kind, Some(id), payload.clone());
                    assert_eq!(
                        continues["state"], "Recording",
                        "{case}/{private}: {continues}"
                    );
                    assert_eq!(continues["recording"]["preview"], DRAFT);
                    no_effects(&continues);
                }

                let stopped = recorder.send(kind, Some(id), payload.clone());
                releasing(&stopped, id);
                if kind == "Lock" {
                    assert_eq!(stopped["recording"]["preview"], "");
                    assert!(stopped["memory"]["draft"].is_null());
                }
                no_effects(&recorder.send("Stop", Some(id), json!({})));
                recorder.finish(id, FINAL);
                let finished = recorder.settled();
                no_effects(&finished);
                let restored = recorder.send("Capabilities", None, capabilities());
                assert_interrupted(&restored, id, private, error);
                assert_eq!(restored["recording"]["copyStatus"], "None");
            }
        }
    }

    #[test]
    fn e05_cancel_before_capture_or_before_commit_clears_current_recording() {
        for private in MODES {
            for stage in ["Starting", "Recording", "Finishing"] {
                let root = TestDir::new();
                let mut recorder = Recorder::boot(&root.0, 1);
                let previous = recorder.seed_history();
                recorder.enable_recording();
                let id = if stage == "Starting" {
                    recorder.down(private, "screen")
                } else {
                    let id = recorder.start(private, "screen");
                    recorder.checkpoint(id, private);
                    if stage == "Finishing" {
                        releasing(&recorder.send("Stop", Some(id), json!({})), id);
                    }
                    id
                };

                let cancelled = recorder.send("Cancel", Some(id), json!({}));
                assert_eq!(cancelled["recording"]["preview"], "");
                assert_eq!(cancelled["recording"]["fullText"], "");
                match stage {
                    "Starting" => {
                        only_effect(&cancelled, "ReleaseMic", id);
                        let late = recorder.send("CaptureReady", Some(id), json!({"rate": 16000}));
                        only_effect(&late, "ReleaseMic", id);
                        assert_eq!(late["state"], "Ready");
                    }
                    "Recording" => releasing(&cancelled, id),
                    _ => no_effects(&cancelled),
                }
                if stage != "Starting" {
                    recorder.finish(id, FINAL);
                }
                let result = recorder.settled();
                assert_eq!(result["state"], "Ready");
                assert!(result.get("id").is_none());
                assert!(result["memory"]["draft"].is_null());
                assert_eq!(result["memory"]["phraseCount"], 1);
                assert_eq!(result["memory"]["items"][0]["id"], previous.to_string());
                assert!(!root.0.join("entries").join(format!("{id}.json")).exists());
                assert!(!root.0.join("audio").join(format!("{id}.pcm")).exists());
                no_effects(&result);
            }
        }
    }

    #[test]
    fn e06_e08_stop_releases_before_finish_and_empty_or_repeated_stop_never_duplicates() {
        for private in MODES {
            for (text, at_limit) in [(FINAL, false), (" \t", false), (FINAL, true)] {
                let root = TestDir::new();
                let mut recorder = Recorder::boot(&root.0, 1);
                recorder.enable_recording();
                let id = recorder.start(private, "screen");
                if at_limit {
                    recorder.ts = START + 899_999;
                    let before = recorder.send("Poll", None, json!({}));
                    assert_eq!(before["state"], "Recording");
                    no_effects(&before);
                    recorder.ts = START + 900_000;
                    releasing(&recorder.send("Poll", None, json!({})), id);
                } else {
                    releasing(&recorder.send("Stop", Some(id), json!({})), id);
                }

                let repeated = recorder.send("Stop", Some(id), json!({}));
                assert_eq!(repeated["state"], "Finishing");
                assert_eq!(repeated["memory"]["phraseCount"], 0);
                no_effects(&repeated);
                recorder.finish(id, text);
                let empty = text.trim().is_empty();
                let result = if empty {
                    recorder.settled()
                } else {
                    recorder.result()
                };
                assert_eq!(
                    result["memory"]["phraseCount"],
                    usize::from(!empty && !private)
                );
                assert!(result["memory"]["draft"].is_null());
                if empty {
                    assert_eq!(result["state"], "Error");
                    assert_eq!(
                        result["recording"]["errorMessage"],
                        "E08: речь не распознана"
                    );
                    assert_eq!(result["recording"]["fullText"], "");
                } else {
                    assert_eq!(result["recording"]["fullText"], FINAL);
                    assert_eq!(
                        result["recording"]["saveStatus"],
                        if private { "SkippedPrivate" } else { "Saved" }
                    );
                    assert_eq!(result["recording"]["errorMessage"], "");
                }
                if !empty && !private && !at_limit {
                    let token = &only_effect(&result, "CopyText", id)["token"];
                    no_effects(&recorder.send(
                        "EffectResult",
                        Some(id),
                        json!({"token": token, "ok": true}),
                    ));
                } else {
                    no_effects(&result);
                }
                no_effects(&recorder.send("Stop", Some(id), json!({})));
                no_effects(&recorder.settled());
            }
        }
    }

    #[test]
    fn same_timestamp_orders_cancel_interrupt_limit_and_stop_before_finishing() {
        let cases: &[(&[&str], End)] = &[
            (&["Stop"], End::Limit),
            (&["Stop", "Interrupted"], End::Interrupt),
            (&["Interrupted", "Stop"], End::Interrupt),
            (&["Stop", "Interrupted", "Cancel"], End::Cancel),
            (&["Cancel", "Interrupted", "Stop"], End::Cancel),
        ];
        for private in MODES {
            for (commands, expected) in cases {
                let root = TestDir::new();
                let mut recorder = Recorder::boot(&root.0, 1);
                recorder.enable_recording();
                let id = recorder.start(private, "screen");
                recorder.checkpoint(id, private);
                recorder.ts = START + 900_000;
                for (index, command) in commands.iter().enumerate() {
                    let reply = recorder.send(command, Some(id), json!({}));
                    if index == 0 {
                        releasing(&reply, id);
                    } else {
                        no_effects(&reply);
                    }
                }
                assert!(
                    recorder.core.session.as_ref().unwrap().end == *expected,
                    "{commands:?}/{private}"
                );
                recorder.finish(id, FINAL);
                let result = recorder.settled();
                match expected {
                    End::Limit => {
                        assert_eq!(result["state"], "Result");
                        assert_eq!(result["recording"]["fullText"], FINAL);
                        assert_eq!(result["memory"]["phraseCount"], usize::from(!private));
                    }
                    End::Interrupt => assert_interrupted(&result, id, private, "E04:"),
                    End::Cancel => {
                        assert_eq!(result["state"], "Ready");
                        assert_eq!(result["recording"]["fullText"], "");
                        assert_eq!(result["memory"]["phraseCount"], 0);
                        assert!(result["memory"]["draft"].is_null());
                    }
                    End::Stop => unreachable!(),
                }
                no_effects(&result);
            }
        }
    }

    #[test]
    fn e09_lock_on_either_side_of_durable_index_publication_never_copies() {
        for point in [
            PublishPoint::BeforeIndexReplace,
            PublishPoint::AfterIndexReplace,
        ] {
            let root = TestDir::new();
            let mut recorder = Recorder::boot(&root.0, 1);
            recorder.enable_recording();
            let id = recorder.start(false, "screen");
            recorder.checkpoint(id, false);
            let (at_gate, reached) = mpsc::channel();
            let (resume, gate) = mpsc::channel();
            let gate = Mutex::new(gate);
            recorder.memory().set_test_hook(move |current| {
                if current == point {
                    at_gate.send(()).map_err(io::Error::other)?;
                    gate.lock()
                        .unwrap()
                        .recv_timeout(TIMEOUT)
                        .map_err(io::Error::other)?;
                }
                Ok(())
            });
            releasing(&recorder.send("Stop", Some(id), json!({})), id);
            recorder.finish(id, FINAL);
            no_effects(&recorder.send("Poll", None, json!({})));
            reached.recv_timeout(TIMEOUT).unwrap();

            let lock = recorder.send("Lock", None, json!({}));
            assert_eq!(lock["recording"]["preview"], "");
            assert_eq!(lock["recording"]["fullText"], "");
            assert_eq!(lock["memory"]["items"], json!([]));
            assert!(lock["memory"]["draft"].is_null());
            no_effects(&lock);
            recorder.memory().clear_test_hook();
            resume.send(()).unwrap();
            no_effects(&recorder.settled());
            let unlocked = recorder.send("Capabilities", None, capabilities());
            if point == PublishPoint::BeforeIndexReplace {
                assert_interrupted(&unlocked, id, false, "E04:");
            } else {
                assert_eq!(unlocked["state"], "Result");
                assert_eq!(unlocked["memory"]["items"][0]["id"], id.to_string());
                assert_eq!(unlocked["recording"]["fullText"], FINAL);
                no_effects(&unlocked);
            }
        }
    }

    #[test]
    fn e09_lock_during_private_finishing_discards_text_even_if_asr_finishes_late() {
        let root = TestDir::new();
        let mut recorder = Recorder::boot(&root.0, 1);
        recorder.enable_recording();
        let id = recorder.start(true, "screen");
        recorder.checkpoint(id, true);
        releasing(&recorder.send("Stop", Some(id), json!({})), id);
        let lock = recorder.send("Lock", None, json!({}));
        assert_eq!(lock["state"], "Finishing");
        assert_eq!(lock["recording"]["preview"], "");
        no_effects(&lock);
        recorder.finish(id, FINAL);
        assert_interrupted(&recorder.settled(), id, true, "E04:");
        let unlocked = recorder.send("Capabilities", None, capabilities());
        assert_interrupted(&unlocked, id, true, "E04:");
    }

    #[test]
    fn e09_lock_after_result_revokes_copy_and_keeps_only_the_durable_phrase() {
        for private in MODES {
            let root = TestDir::new();
            let mut recorder = Recorder::boot(&root.0, 1);
            recorder.enable_recording();
            let id = recorder.start(private, "screen");
            releasing(&recorder.send("Stop", Some(id), json!({})), id);
            recorder.finish(id, FINAL);
            let result = recorder.result();
            let copy = if private {
                no_effects(&result);
                recorder.send("Copy", Some(id), json!({}))
            } else {
                result
            };
            let token = &only_effect(&copy, "CopyText", id)["token"];

            let locked = recorder.send("Lock", None, json!({}));
            assert_eq!(locked["recording"]["fullText"], "");
            assert_eq!(locked["recording"]["copyStatus"], "Blocked");
            assert!(locked["recording"]["copyToken"].is_null());
            assert_eq!(locked["memory"]["items"], json!([]));
            no_effects(&locked);
            let late = recorder.send(
                "EffectResult",
                Some(id),
                json!({"token": token, "ok": true}),
            );
            assert_eq!(late["recording"]["copyStatus"], "Blocked");
            no_effects(&late);

            let unlocked = recorder.send("Capabilities", None, capabilities());
            assert_eq!(
                unlocked["recording"]["fullText"],
                if private { "" } else { FINAL }
            );
            assert_eq!(unlocked["memory"]["phraseCount"], usize::from(!private));
            assert_eq!(unlocked["recording"]["copyStatus"], "Blocked");
            no_effects(&unlocked);
        }
    }

    #[test]
    fn e09_published_final_rejects_cancel_can_be_deleted_and_late_effects_are_harmless() {
        for private in MODES {
            let root = TestDir::new();
            let mut recorder = Recorder::boot(&root.0, 1);
            recorder.enable_recording();
            let id = recorder.start(private, "screen");
            releasing(&recorder.send("Stop", Some(id), json!({})), id);
            recorder.finish(id, FINAL);
            let result = recorder.result();
            let copy = if private {
                no_effects(&result);
                recorder.send("Copy", Some(id), json!({}))
            } else {
                result
            };
            let token = &only_effect(&copy, "CopyText", id)["token"];
            let ack = recorder.send(
                "EffectResult",
                Some(id),
                json!({"token": token, "ok": true}),
            );
            assert_eq!(ack["recording"]["copyStatus"], "Copied");
            no_effects(&ack);

            let cancel = recorder.send("Cancel", Some(id), json!({}));
            assert_eq!(cancel["state"], "Result");
            assert_eq!(cancel["recording"]["fullText"], FINAL);
            assert_eq!(cancel["memory"]["phraseCount"], usize::from(!private));
            no_effects(&cancel);
            no_effects(&recorder.send("Delete", Some(id), json!({})));
            let deleted = recorder.settled();
            assert_eq!(deleted["state"], "Ready");
            assert_eq!(deleted["recording"]["fullText"], "");
            assert_eq!(deleted["memory"]["phraseCount"], 0);
            no_effects(&deleted);

            let next = recorder.down(private, "screen");
            assert_ne!(next, id);
            for (kind, payload) in [
                ("EffectResult", json!({"token": token, "ok": false})),
                ("CaptureClosed", json!({})),
                ("Stop", json!({})),
            ] {
                let late = recorder.send(kind, Some(id), payload);
                assert_eq!(late["id"], next.to_string());
                assert_eq!(late["state"], "Starting");
                assert_eq!(late["recording"]["copyStatus"], "None");
                no_effects(&late);
            }
            let late = recorder.send("CaptureReady", Some(id), json!({"rate": 16000}));
            assert_eq!(late["id"], next.to_string());
            assert_eq!(late["state"], "Starting");
            only_effect(&late, "ReleaseMic", id);

            let ready = recorder.send("CaptureReady", Some(next), json!({"rate": 16000}));
            assert_eq!(ready["state"], "Recording");
            no_effects(&ready);
            releasing(&recorder.send("Stop", Some(next), json!({})), next);
            no_effects(&recorder.send("CaptureClosed", Some(next), json!({})));
            recorder
                .outcomes
                .send(Outcome::Done(id, transcript(FINAL), 50))
                .unwrap();
            let stale_asr = recorder.send("Poll", None, json!({}));
            assert_eq!(stale_asr["state"], "Finishing");
            assert_eq!(stale_asr["recording"]["preview"], "");
            no_effects(&stale_asr);
            recorder
                .outcomes
                .send(Outcome::Done(next, Transcript::default(), 0))
                .unwrap();
            let empty = recorder.settled();
            assert_eq!(empty["state"], "Error");
            assert_eq!(empty["memory"]["phraseCount"], 0);
            no_effects(&empty);
        }
    }

    #[test]
    fn e11_disk_failure_keeps_old_history_and_retries_the_same_id_only_for_normal_mode() {
        for private in MODES {
            let root = TestDir::new();
            let mut recorder = Recorder::boot(&root.0, 1);
            let previous = recorder.seed_history();
            recorder.enable_recording();
            let id = recorder.start(private, "screen");
            recorder.checkpoint(id, private);
            let attempts = Arc::new(AtomicU64::new(0));
            let failed_writes = attempts.clone();
            recorder.memory().set_test_hook(move |point| {
                if point == PublishPoint::BeforeIndexReplace {
                    failed_writes.fetch_add(1, Ordering::Relaxed);
                    return Err(io::Error::new(
                        io::ErrorKind::StorageFull,
                        "Нет места для индекса",
                    ));
                }
                Ok(())
            });
            releasing(&recorder.send("Stop", Some(id), json!({})), id);
            recorder.finish(id, FINAL);
            let result = recorder.settled();
            assert_eq!(result["id"], id.to_string());
            assert_eq!(result["recording"]["fullText"], FINAL);
            assert_eq!(result["memory"]["phraseCount"], 1);
            assert_eq!(result["memory"]["items"][0]["id"], previous.to_string());
            no_effects(&result);
            if private {
                assert_eq!(result["state"], "Result");
                assert_eq!(result["recording"]["saveStatus"], "SkippedPrivate");
                assert_eq!(result["recording"]["canRetrySave"], false);
                assert_eq!(attempts.load(Ordering::Relaxed), 0);
                assert!(result["memory"]["draft"].is_null());
            } else {
                assert_eq!(result["state"], "Unsaved");
                assert_eq!(result["recording"]["saveStatus"], "Failed");
                assert_eq!(result["recording"]["errorMessage"], "Нет места для индекса");
                assert_eq!(result["recording"]["canRetrySave"], true);
                assert_eq!(attempts.load(Ordering::Relaxed), 1);
                assert_eq!(result["memory"]["draft"]["id"], id.to_string());
                let copy = recorder.send("Copy", Some(id), json!({}));
                let manual = only_effect(&copy, "CopyText", id);
                assert_eq!(manual["text"], FINAL);
                no_effects(&recorder.send(
                    "EffectResult",
                    Some(id),
                    json!({"token": manual["token"], "ok": true}),
                ));

                recorder.memory().clear_test_hook();
                for _ in 0..2 {
                    no_effects(&recorder.send("Retry", Some(id), json!({})));
                    let saved = recorder.settled();
                    assert_eq!(saved["state"], "Result");
                    assert_eq!(saved["id"], id.to_string());
                    assert_eq!(saved["recording"]["saveStatus"], "Saved");
                    assert_eq!(saved["memory"]["phraseCount"], 2);
                    assert_eq!(saved["memory"]["items"][0]["id"], id.to_string());
                    assert_eq!(saved["memory"]["items"][1]["id"], previous.to_string());
                    assert!(saved["memory"]["draft"].is_null());
                    no_effects(&saved);
                }
            }
        }
    }

    #[test]
    fn e10_process_restart_recovers_only_durable_data_without_replaying_copy() {
        const SCENARIO: &str = "DICTOR_INTERRUPTION_RESTART_CASE";
        const ROOT: &str = "DICTOR_INTERRUPTION_RESTART_ROOT";
        const EXIT: i32 = 74;
        if let Ok(case) = std::env::var(SCENARIO) {
            let root = PathBuf::from(std::env::var_os(ROOT).unwrap());
            let private = case.starts_with("private");
            let mut recorder = Recorder::boot(&root, 1);
            recorder.seed_history();
            recorder.enable_recording();
            let id = recorder.start(private, "screen");
            recorder.checkpoint(id, private);
            if case.ends_with("result") {
                releasing(&recorder.send("Stop", Some(id), json!({})), id);
                recorder.finish(id, FINAL);
                let result = recorder.result();
                let copy = if private {
                    recorder.send("Copy", Some(id), json!({}))
                } else {
                    result
                };
                only_effect(&copy, "CopyText", id);
                assert_eq!(copy["recording"]["copyStatus"], "Pending");
            }
            process::exit(EXIT);
        }

        for (case, count, draft) in [
            ("normal-checkpoint", 1, true),
            ("private-checkpoint", 1, false),
            ("normal-result", 2, false),
            ("private-result", 1, false),
        ] {
            let root = TestDir::new();
            let child = process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "interruptions::e10_process_restart_recovers_only_durable_data_without_replaying_copy"])
                .env(SCENARIO, case)
                .env(ROOT, &root.0)
                .output()
                .unwrap();
            assert_eq!(
                child.status.code(),
                Some(EXIT),
                "{case}: {}",
                String::from_utf8_lossy(&child.stdout)
            );
            let mut restarted = Recorder::boot(&root.0, 2);
            let recovered = restarted.send("Capabilities", None, capabilities());
            assert_eq!(recovered["state"], "Cold");
            assert!(recovered.get("id").is_none());
            assert_eq!(recovered["memory"]["phraseCount"], count, "{case}");
            assert_eq!(recovered["memory"]["items"][count - 1]["preview"], OLD);
            assert_eq!(recovered["memory"]["draft"].is_object(), draft);
            if draft {
                assert_eq!(recovered["memory"]["draft"]["preview"], DRAFT);
            }
            if count == 2 {
                assert_eq!(recovered["memory"]["items"][0]["preview"], FINAL);
            }
            assert_eq!(recovered["recording"]["copyStatus"], "None");
            assert!(recovered["recording"]["copyToken"].is_null());
            no_effects(&recovered);
            assert_eq!(handle_pcm(&restarted.core, 2, &[0]), 1);

            let stale = restarted.dispatch(json!({
                "v": 1, "kind": "CaptureReady", "seq": 100, "gen": 1, "id": "2",
                "payload": {"rate": 16000}
            }));
            assert_eq!(stale["state"], "Cold");
            no_effects(&stale);
        }
    }

    #[test]
    fn e13_closing_before_update_keeps_history_and_does_not_restart_capture() {
        for private in MODES {
            let root = TestDir::new();
            let mut recorder = Recorder::boot(&root.0, 1);
            let previous = recorder.seed_history();
            recorder.enable_recording();
            let id = recorder.start(private, "screen");
            recorder.checkpoint(id, private);
            releasing(
                &recorder.send("Hide", None, json!({"collapsed": false})),
                id,
            );
            recorder.finish(id, FINAL);
            let closed = recorder.settled();
            assert_eq!(closed["memory"]["phraseCount"], 1);
            assert_eq!(closed["memory"]["items"][0]["id"], previous.to_string());
            assert_eq!(closed["memory"]["draft"].is_null(), private);
            no_effects(&closed);
            drop(recorder);

            let mut updated = Recorder::boot(&root.0, 2);
            let idle = updated.send("Capabilities", None, capabilities());
            assert_eq!(idle["state"], "Cold");
            assert!(idle.get("id").is_none());
            assert_eq!(idle["memory"]["phraseCount"], 1);
            assert_eq!(idle["memory"]["draft"].is_null(), private);
            assert_eq!(idle["recording"]["copyStatus"], "None");
            assert_eq!(handle_pcm(&updated.core, id, &[0]), 1);
            no_effects(&idle);
            no_effects(&updated.send("Open", Some(previous), json!({})));
            let opened = updated.settled();
            assert_eq!(opened["memory"]["opened"]["text"], OLD);
            no_effects(&opened);
        }
    }
}
