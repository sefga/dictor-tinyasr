// Доступ к писателю нужен для остановки перед атомарной заменой индекса.
include!("../src/lib.rs");

mod contract {
    use super::*;
    use crate::memory::PublishPoint;
    use std::{
        fs, io,
        sync::{Mutex, mpsc},
        thread,
        time::Duration,
    };

    const TIMEOUT: Duration = Duration::from_secs(10);

    fn dispatch(core: &mut AppCore, event: Value) -> Value {
        serde_json::from_str(&handle_dispatch(core, &event.to_string())).unwrap()
    }

    fn send(core: &mut AppCore, kind: &str, id: Option<i64>, payload: Value) -> Value {
        let event = json!({
            "v":1, "seq":core.seq.unwrap_or(0)+1, "kind":kind, "gen":7,
            "id":id.map(|id| id.to_string()), "payload":payload
        });
        dispatch(core, event)
    }

    fn ready() -> AppCore {
        AppCore {
            generation: Some(Generation::Number(7)),
            model: State::Ready,
            state: State::Ready,
            caps: Capabilities {
                mic_perm: true,
                activity_visible: true,
                ..Default::default()
            },
            ..AppCore::new()
        }
    }

    #[test]
    fn rejected_envelopes_do_not_consume_sequence_or_mutate_the_session() {
        let mut core = ready();
        let down = send(&mut core, "Down", None, json!({"trial":true}));
        let valid = json!({"v":1,"seq":2,"gen":7,"kind":"Cancel","id":down["id"]});
        for (field, value) in [
            ("v", json!(0)),
            ("v", json!(2)),
            ("kind", json!("Unknown")),
            ("id", json!(1)),
            ("id", json!("")),
            ("id", json!("0")),
            ("id", json!("-1")),
            ("id", json!("1.0")),
            ("id", json!("9223372036854775808")),
            ("payload", json!({"reason":"я".repeat(8192)})),
        ] {
            let mut bad = valid.clone();
            bad[field] = value;
            let reply = dispatch(&mut core, bad);
            assert_eq!(reply["seq"], 1);
            assert_eq!(reply["id"], down["id"]);
            assert_eq!(reply["state"], "Starting");
            assert_eq!(reply["recording"]["errorMessage"], "Некорректное событие");
            assert_eq!(reply["effects"], json!([]));
        }
        let cancel = dispatch(&mut core, valid);
        assert_eq!(cancel["effects"][0]["kind"], "ReleaseMic");
        assert_eq!(cancel["pending"], false);
    }

    #[test]
    fn duplicate_sequence_and_old_generation_neither_act_nor_replay_effects() {
        let mut core = ready();
        let event = json!({"v":1,"seq":5,"gen":7,"kind":"Down","payload":{"trial":true}});
        let down = dispatch(&mut core, event.clone());
        assert_eq!(down["effects"][0]["kind"], "RequestCapture");
        for bad in [
            event,
            json!({"v":1,"seq":5,"gen":7,"kind":"Cancel","id":down["id"]}),
            json!({"v":1,"seq":4,"gen":7,"kind":"Cancel","id":down["id"]}),
            json!({"v":1,"seq":99,"kind":"Cancel","id":down["id"]}),
            json!({"v":1,"seq":99,"gen":6,"kind":"Cancel","id":down["id"]}),
        ] {
            let reply = dispatch(&mut core, bad);
            assert_eq!(reply["state"], "Starting");
            assert_eq!(reply["id"], down["id"]);
            assert_eq!(reply["effects"], json!([]));
        }
        let cancel = json!({"v":1,"seq":6,"gen":7,"kind":"Cancel","id":down["id"]});
        assert_eq!(
            dispatch(&mut core, cancel.clone())["effects"][0]["kind"],
            "ReleaseMic"
        );
        assert_eq!(dispatch(&mut core, cancel)["effects"], json!([]));
        assert_eq!(send(&mut core, "Poll", None, json!({}))["pending"], false);
    }

    #[test]
    fn repeated_boot_and_payload_only_generation_do_not_consume_sequence() {
        let mut core = ready();
        let root = std::env::temp_dir();
        let boot =
            json!({"v":1,"seq":999,"gen":7,"kind":"Boot","payload":{"rootDir":root,"gen":7}});
        dispatch(&mut core, boot);
        dispatch(
            &mut core,
            json!({"v":1,"seq":998,"kind":"Poll","payload":{"gen":7}}),
        );
        let valid = dispatch(
            &mut core,
            json!({"v":1,"seq":1,"gen":7,"kind":"Down","payload":{"trial":true}}),
        );
        assert_eq!(valid["state"], "Starting", "{valid}");
    }

    #[test]
    fn pcm_validates_before_reading_and_latches_overflow_on_block_26() {
        let mut core = ready();
        assert_eq!(handle_pcm(&core, 0, &[1]), 3);
        assert_eq!(handle_pcm(&core, -1, &[1]), 3);
        assert_eq!(handle_pcm(&core, 8, &[]), 3);
        assert_eq!(handle_pcm(&core, 8, &[0; 1921]), 3);
        assert_eq!(handle_pcm(&core, 8, &[0; 1920]), 1);
        let worker = Speech::spawn().unwrap();
        // До конца Prepare поток не читает PCM, а Start уже выставил активный id.
        worker.send(Command::Prepare(1));
        worker.send(Command::Start(8, 16000, Lang::Ru, None));
        core.speech = Some(worker);
        let input = core.input().unwrap();
        for count in [0, 1921, (-1_i32) as usize] {
            assert_eq!(input.pcm(8, count, |_| unreachable!()), 3);
        }
        assert_eq!(input.pcm(8, 1, |_| false), 3);
        assert_eq!(handle_pcm(&core, 7, &[1]), 1);
        for _ in 0..25 {
            assert_eq!(handle_pcm(&core, 8, &[1; 1920]), 0);
        }
        assert_eq!(handle_pcm(&core, 8, &[1]), 2);
        assert_eq!(input.pcm(8, 1, |_| unreachable!()), 2);
        assert!(core.speech.as_ref().unwrap().overloaded(8));
    }

    #[test]
    fn worker_fault_releases_mic_and_terminates_without_android() {
        let mut core = ready();
        // Запуск без подготовленной модели даёт тот же Outcome::Fault, что и panic.
        core.speech = Some(Speech::spawn().unwrap());
        send(&mut core, "Down", None, json!({"trial":true}));
        let id = core.id();
        let mut reply = send(&mut core, "CaptureReady", id, json!({"rate":16000}));
        let deadline = Instant::now() + TIMEOUT;
        while reply["pending"] == true {
            assert!(Instant::now() < deadline, "{reply}");
            thread::sleep(Duration::from_millis(2));
            reply = send(&mut core, "Poll", None, json!({}));
        }
        assert_eq!(reply["modelState"], "Error");
        assert_eq!(
            reply["recording"]["errorMessage"],
            "E12: распознавание прервано"
        );
        assert_eq!(reply["effects"][0]["kind"], "ReleaseMic");
        assert_eq!(reply["effects"][0]["id"], id.unwrap().to_string());
        assert_eq!(
            send(&mut core, "Poll", None, json!({}))["effects"],
            json!([])
        );
    }

    fn wait(core: &mut AppCore, done: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let reply = send(core, "Poll", None, json!({}));
            if done(&reply) {
                return reply;
            }
            assert_eq!(reply["pending"], true, "{reply}");
            assert_eq!(reply["effects"], json!([]));
            assert!(Instant::now() < deadline, "{reply}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    // Отпускаем писателя только после проверки снимка скрытой панели.
    fn block_index(memory: &MemoryHandle, fail: bool) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered, stopped) = mpsc::channel();
        let (resume, rx) = mpsc::channel();
        let rx = Mutex::new(rx);
        memory.set_test_hook(move |point| {
            if point == PublishPoint::BeforeIndexReplace {
                entered.send(()).unwrap();
                rx.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
                if fail {
                    return Err(io::Error::other("Индекс недоступен"));
                }
            }
            Ok(())
        });
        (stopped, resume)
    }

    fn hide_while_blocked(core: &mut AppCore, gate: (mpsc::Receiver<()>, mpsc::Sender<()>)) {
        gate.0.recv_timeout(TIMEOUT).unwrap();
        let collapsed = core.state == State::Finishing;
        for kind in ["Hide", "Poll"] {
            let reply = send(core, kind, None, json!({"collapsed":collapsed}));
            assert_eq!(reply["pending"], true);
            assert_eq!(reply["effects"], json!([]));
        }
        core.memory.as_ref().unwrap().clear_test_hook();
        gate.1.send(()).unwrap();
    }

    #[test]
    fn pending_covers_hidden_save_retry_open_delete_and_last_copy_ack() {
        for fail in [false, true] {
            let root = std::env::temp_dir().join(format!(
                "dictor-bridge-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let mut core = ready();
            let memory = Arc::new(MemoryHandle::spawn(root.clone()));
            core.memory = Some(memory.clone());
            wait(&mut core, |r| r["pending"] == false);
            core.settings.auto_copy = true;
            send(&mut core, "Down", None, json!({}));
            let id = core.id().unwrap();
            memory.set_intent(7, id, IntentState::Active);
            let gate = block_index(&memory, fail);
            let session = core.session.as_mut().unwrap();
            session.closed = true;
            session.decoded = true;
            session.shown = "Фраза".into();
            core.publish();
            hide_while_blocked(&mut core, gate);
            if fail {
                for fail_retry in [true, false] {
                    let failed = wait(&mut core, |r| r["state"] == "Unsaved");
                    assert_eq!(failed["recording"]["errorMessage"], "Индекс недоступен");
                    assert_eq!(failed["effects"], json!([]));
                    assert_eq!(failed["memory"]["phraseCount"], 0);
                    let gate = block_index(&memory, fail_retry);
                    assert_eq!(
                        send(&mut core, "Retry", Some(id), json!({}))["pending"],
                        true
                    );
                    hide_while_blocked(&mut core, gate);
                }
            }
            let saved = wait(&mut core, |r| r["state"] == "Result");
            assert_eq!(saved["memory"]["phraseCount"], 1);
            let copy = if fail {
                assert_eq!(saved["effects"], json!([]));
                send(&mut core, "Copy", Some(id), json!({}))
            } else {
                saved
            };
            let token = copy["effects"][0]["token"].as_str().unwrap();
            assert_eq!(copy["effects"][0]["kind"], "CopyText");
            assert_eq!(copy["pending"], true);
            for kind in ["Poll", "EffectResult"] {
                let reply = send(&mut core, kind, Some(id), json!({"token":"old","ok":true}));
                assert_eq!(reply["pending"], true);
                assert_eq!(reply["effects"], json!([]));
            }
            let ack = send(
                &mut core,
                "EffectResult",
                Some(id),
                json!({"token":token,"ok":!fail}),
            );
            assert_eq!(
                ack["recording"]["copyStatus"],
                if fail { "Failed" } else { "Copied" }
            );
            assert_eq!(ack["pending"], false);
            assert_eq!(ack["effects"], json!([]));
            send(&mut core, "DismissResult", Some(id), json!({}));

            let target = if fail { id + 1 } else { id };
            let open = send(&mut core, "Open", Some(target), json!({}));
            assert_eq!(open["pending"], true);
            let hidden = send(&mut core, "Hide", None, json!({}));
            let opened = if hidden["pending"] == true {
                wait(&mut core, |r| r["pending"] == false)
            } else {
                hidden
            };
            if fail {
                assert!(opened["memory"]["opened"].is_null());
                assert_ne!(opened["recording"]["errorMessage"], "");
            } else {
                assert_eq!(opened["memory"]["opened"]["text"], "Фраза");
                assert_eq!(
                    opened["memory"]["opened"]["id"].as_str(),
                    Some(id.to_string().as_str())
                );
            }
            let gate = block_index(&memory, fail);
            assert_eq!(
                send(&mut core, "Delete", Some(id), json!({}))["pending"],
                true
            );
            hide_while_blocked(&mut core, gate);
            let deleted = wait(&mut core, |r| r["pending"] == false);
            assert_eq!(deleted["memory"]["phraseCount"], u8::from(fail));
            if fail {
                assert_eq!(deleted["recording"]["errorMessage"], "Индекс недоступен");
            }
            assert_eq!(send(&mut core, "Poll", None, json!({}))["pending"], false);
            fs::remove_dir_all(root).unwrap();
        }
    }
}
