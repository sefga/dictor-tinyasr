// Как в history.rs: управляем порядком ответов ASR без тестовых методов в AppCore.
include!("../src/lib.rs");

mod first_use {
    use super::*;
    use std::{collections::BTreeMap, fs, path::Path, sync::mpsc, thread, time::Duration};

    struct Directory(PathBuf);

    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "dictor-first-use-{}-{:?}-{}",
                std::process::id(),
                thread::current().id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut result = BTreeMap::new();
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                result.extend(files(&path));
            } else {
                result.insert(path.clone(), fs::read(path).unwrap());
            }
        }
        result
    }

    fn send(core: &mut AppCore, kind: &str, payload: Value) -> Value {
        let event = json!({
            "v":1, "gen":core.generation, "seq":core.seq.unwrap_or(0)+1, "kind":kind,
            "id":core.id().map(|id| id.to_string()), "payload":payload
        });
        serde_json::from_str(&handle_dispatch(core, &event.to_string())).unwrap()
    }

    fn settle(core: &mut AppCore) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let reply = send(core, "Poll", json!({}));
            assert_eq!(reply["effects"], json!([]));
            if reply["pending"] == false {
                return reply;
            }
            assert!(Instant::now() < deadline, "{reply}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn boot(dir: &Directory) -> AppCore {
        let mut core = AppCore::new();
        send(&mut core, "Boot", json!({"gen":7,"rootDir":dir.0}));
        settle(&mut core);
        send(
            &mut core,
            "Capabilities",
            json!({"micPerm":true,"activityVisible":true}),
        );
        send(
            &mut core,
            "Settings",
            json!({"backupAudio":true,"autoCopy":true}),
        );
        let settings = &settle(&mut core)["settings"];
        assert_eq!(settings["autoCopy"], true);
        assert_eq!(settings["backupAudio"], true);
        core
    }

    #[test]
    fn trial_and_both_private_modes_leave_no_trace_or_automatic_copy() {
        let dir = Directory::new();
        let mut core = boot(&dir);
        send(&mut core, "Prepare", json!({}));
        assert_eq!(settle(&mut core)["state"], "Ready");
        let before = files(&dir.0);
        for (down, exit) in [
            (json!({"trial":true}), "DismissResult"),
            (json!({"privateMode":true}), "Hide"),
            (json!({}), "DismissResult"),
        ] {
            if down == json!({}) {
                send(&mut core, "PrivateOnce", json!({}));
            }
            let start = send(&mut core, "Down", down.clone());
            assert_eq!(start["recording"]["privateMode"], true);
            assert_eq!(start["effects"][0]["kind"], "RequestCapture");
            let id = core.id().unwrap();
            let recording = send(
                &mut core,
                "CaptureReady",
                json!({"rate":16000,"source":"mic"}),
            );
            assert_eq!(recording["state"], "Recording");
            assert_eq!(handle_pcm(&core, id, &[12; 640]), 0);
            assert_eq!(files(&dir.0), before);
            assert_eq!(
                send(&mut core, "Stop", json!({}))["effects"][0]["kind"],
                "ReleaseMic"
            );
            // Перехватываем ответ до Close: быстрый поток может ответить в том же dispatch.
            let (tx, rx) = mpsc::channel();
            let original = std::mem::replace(&mut core.speech.as_mut().unwrap().outcomes, rx);
            let closing = send(&mut core, "CaptureClosed", json!({}));
            assert_eq!(closing["effects"], json!([]));
            let Outcome::Done(done, mut text, ms) =
                original.recv_timeout(Duration::from_secs(30)).unwrap()
            else {
                panic!("Не получен итог ASR")
            };
            assert_eq!((done, ms), (id, 40));
            text.committed = "Только в памяти".into();
            text.has_speech = true;
            tx.send(Outcome::Done(id, text, ms)).unwrap();
            let result = settle(&mut core);
            core.speech.as_mut().unwrap().outcomes = original;
            assert_eq!(result["state"], "Result");
            assert_eq!(result["recording"]["saveStatus"], "SkippedPrivate");
            assert_eq!(result["recording"]["fullText"], "Только в памяти");
            assert_eq!(result["recording"]["copyStatus"], "None");
            assert_eq!(result["memory"]["phraseCount"], 0);
            assert!(result["memory"]["draft"].is_null());
            assert_eq!(result["memory"]["totalAudioBytes"], 0);
            assert_eq!(files(&dir.0), before);

            if down["trial"] != true {
                let copy = send(&mut core, "Copy", json!({}));
                let token = copy["recording"]["copyToken"].as_str().unwrap();
                assert!(token.starts_with(&format!("7-{id}-")));
                assert_eq!(
                    copy["effects"],
                    json!([{
                        "kind":"CopyText", "id":id.to_string(), "token":token,
                        "text":"Только в памяти", "sensitive":true
                    }])
                );
                assert_eq!(copy["pending"], true);
                let denied = send(&mut core, "EffectResult", json!({"token":token,"ok":false}));
                assert_eq!(denied["recording"]["copyStatus"], "Failed");
                assert_eq!(denied["effects"], json!([]));
                assert_eq!(denied["pending"], false);
            }
            let closed = send(&mut core, exit, json!({}));
            assert_eq!(closed["state"], "Ready");
            assert!(closed["id"].is_null());
            assert_eq!(closed["recording"]["privateMode"], false);
            assert_eq!(closed["recording"]["fullText"], "");
            assert_eq!(closed["recording"]["preview"], "");
            assert_eq!(closed["effects"], json!([]));
            assert_eq!(files(&dir.0), before);
        }
    }

    #[test]
    fn empty_normal_session_does_not_publish_a_phrase_or_audio() {
        let dir = Directory::new();
        let mut core = boot(&dir);
        send(&mut core, "Prepare", json!({}));
        assert_eq!(settle(&mut core)["state"], "Ready");
        let down = send(&mut core, "Down", json!({}));
        assert_eq!(down["recording"]["privateMode"], false);
        send(
            &mut core,
            "CaptureReady",
            json!({"rate":44100,"source":"mic"}),
        );
        assert_eq!(handle_pcm(&core, core.id().unwrap(), &[0; 117]), 0);
        send(&mut core, "Stop", json!({}));
        send(&mut core, "CaptureClosed", json!({}));
        let reply = settle(&mut core);
        assert_eq!(reply["state"], "Error");
        assert_eq!(
            reply["recording"]["errorMessage"],
            "E08: речь не распознана"
        );
        assert_eq!(reply["memory"]["phraseCount"], 0);
        assert!(reply["memory"]["draft"].is_null());
        assert_eq!(reply["memory"]["totalAudioBytes"], 0);
        assert!(
            !files(&dir.0)
                .keys()
                .any(|p| p.extension().is_some_and(|ext| ext == "pcm"))
        );
    }

    #[test]
    fn cancelled_or_failed_preparation_never_requests_capture() {
        let (tx, rx) = mpsc::channel();
        let mut speech = Speech::spawn().unwrap();
        // В этом сценарии все ответы Prepare приходят из управляемого канала.
        speech.send(Command::Shutdown);
        speech.outcomes = rx;
        let mut core = AppCore {
            speech: Some(speech),
            ..AppCore::new()
        };
        send(
            &mut core,
            "Capabilities",
            json!({"micPerm":true,"activityVisible":true}),
        );
        let start = send(&mut core, "Down", json!({"trial":true}));
        assert_eq!(start["state"], "Preparing");
        assert_eq!(start["effects"], json!([]));
        assert_eq!(start["pending"], true);
        let first = core.prepare_attempt;
        let cancelled = send(&mut core, "Cancel", json!({}));
        assert_eq!(cancelled["pending"], false);
        tx.send(Outcome::Prepared(first, Ok(()))).unwrap();
        assert_eq!(settle(&mut core)["modelState"], "Cold");
        send(&mut core, "Prepare", json!({}));
        let second = core.prepare_attempt;
        assert_ne!(first, second);
        tx.send(Outcome::Prepared(first, Ok(()))).unwrap();
        let late = send(&mut core, "Poll", json!({}));
        assert_eq!(late["state"], "Preparing");
        assert_eq!(late["pending"], true);
        assert_eq!(late["effects"], json!([]));
        tx.send(Outcome::Prepared(second, Err("Модель недоступна".into())))
            .unwrap();
        let error = settle(&mut core);
        assert_eq!(error["modelState"], "Error");
        assert_eq!(error["modelError"], "Модель недоступна");
        let retry = send(&mut core, "Down", json!({"trial":true}));
        assert_eq!(retry["state"], "Preparing");
        assert_eq!(retry["effects"], json!([]));
        tx.send(Outcome::Prepared(core.prepare_attempt, Ok(())))
            .unwrap();
        let ready = settle(&mut core);
        assert_eq!(ready["state"], "Ready");
        assert!(ready["id"].is_null());
    }
}
