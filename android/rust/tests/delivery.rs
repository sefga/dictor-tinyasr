// Как в history.rs, подаём результат ASR без тестового API в рабочем ядре.
include!("../src/lib.rs");

mod delivery {
    use super::*;
    use std::{
        fs,
        sync::{
            atomic::{AtomicU64, Ordering},
            mpsc,
        },
        thread,
        time::Duration,
    };

    const TEXT: &str = "Готовая фраза";
    const START: u64 = 1_100;

    struct Recorder {
        core: AppCore,
        root: PathBuf,
        outcomes: Option<mpsc::Sender<Outcome>>,
        ts: u64,
    }

    impl Recorder {
        fn boot(real_asr: bool, auto_copy: bool) -> Self {
            static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "dictor-delivery-{}-{}",
                std::process::id(),
                NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let mut recorder = Self {
                core: AppCore::new(),
                root,
                outcomes: None,
                ts: 1,
            };
            recorder.send("Boot", None, json!({"rootDir": recorder.root, "gen": 1}));
            recorder.send(
                "Capabilities",
                None,
                json!({"micPerm": true, "activityVisible": true}),
            );
            if real_asr {
                recorder.send("Prepare", None, json!({}));
            } else {
                let (outcomes, receiver) = mpsc::channel();
                let mut speech = Speech::spawn().unwrap();
                speech.outcomes = receiver;
                recorder.outcomes = Some(outcomes);
                recorder.core.speech = Some(speech);
                recorder.core.model = State::Ready;
                recorder.core.state = State::Ready;
            }
            let booted = recorder.wait_for(|reply| reply["pending"] == false);
            assert_eq!(booted["state"], "Ready");
            no_effects(&booted);
            let settings = recorder.send(
                "Settings",
                None,
                json!({"autoCopy": auto_copy, "lang": "ru"}),
            );
            assert_eq!(settings["settings"]["autoCopy"], auto_copy);
            recorder
        }

        fn send(&mut self, kind: &str, id: Option<i64>, payload: Value) -> Value {
            let event = json!({
                "v": 1, "kind": kind, "gen": self.core.generation, "seq": self.core.seq.unwrap_or(0) + 1,
                "id": id.map(|id| id.to_string()), "tsMs": self.ts, "payload": payload
            });
            serde_json::from_str(&handle_dispatch(&mut self.core, &event.to_string())).unwrap()
        }

        fn wait_for(&mut self, done: impl Fn(&Value) -> bool) -> Value {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let reply = self.send("Poll", None, json!({}));
                if done(&reply) {
                    return reply;
                }
                no_effects(&reply);
                assert!(Instant::now() < deadline, "{reply}");
                thread::sleep(Duration::from_millis(1));
            }
        }

        fn start(&mut self) -> i64 {
            self.ts = 1_000;
            let down = self.send("Down", None, json!({}));
            assert_eq!(down["state"], "Starting", "{down}");
            let id = down["id"].as_str().unwrap().parse::<i64>().unwrap();
            effect(&down, "RequestCapture", id);
            self.ts = START;
            let ready = self.send(
                "CaptureReady",
                Some(id),
                json!({"rate": 16000, "source": "mic"}),
            );
            assert_eq!(ready["state"], "Recording");
            no_effects(&ready);
            id
        }

        fn stop(&mut self, id: i64) {
            let stop = self.send("Stop", Some(id), json!({}));
            assert_eq!(stop["state"], "Finishing");
            effect(&stop, "ReleaseMic", id);
        }

        fn finish_text(&mut self, id: i64, ms: u64) -> Value {
            no_effects(&self.send("CaptureClosed", Some(id), json!({})));
            let mut transcript = Transcript::default();
            transcript.committed = TEXT.into();
            transcript.has_speech = true;
            self.outcomes
                .as_ref()
                .unwrap()
                .send(Outcome::Done(id, transcript, ms))
                .unwrap();
            let result = self.wait_for(|reply| reply["state"] == "Result");
            assert_eq!(result["recording"]["saveStatus"], "Saved");
            assert_eq!(result["recording"]["fullText"], TEXT);
            assert_eq!(result["memory"]["phraseCount"], 1);
            result
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            drop(std::mem::take(&mut self.core));
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn effect<'a>(reply: &'a Value, kind: &str, id: i64) -> &'a Value {
        assert_eq!(reply["effects"].as_array().unwrap().len(), 1, "{reply}");
        let effect = &reply["effects"][0];
        assert_eq!(effect["kind"], kind, "{reply}");
        assert_eq!(effect["id"], id.to_string(), "{reply}");
        effect
    }

    fn no_effects(reply: &Value) {
        assert_eq!(reply["effects"], json!([]), "{reply}");
    }

    #[test]
    fn lock_blocks_copy_before_dispatch_and_revokes_an_issued_token() {
        for auto_copy in [false, true] {
            let mut recorder = Recorder::boot(false, auto_copy);
            let id = recorder.start();
            recorder.stop(id);
            let result = recorder.finish_text(id, 50);
            let token = if auto_copy {
                effect(&result, "CopyText", id)["token"].as_str()
            } else {
                no_effects(&result);
                // Запрос текста из памяти уже ожидает ответа, а CopyText ещё не выдан.
                no_effects(&recorder.send("DismissResult", Some(id), json!({})));
                let pending = recorder.send("Copy", Some(id), json!({}));
                assert_eq!(pending["recording"]["copyStatus"], "Pending");
                assert!(pending["recording"]["copyToken"].is_null());
                no_effects(&pending);
                None
            };
            let locked = recorder.send("Lock", None, json!({}));
            assert_eq!(locked["recording"]["copyStatus"], "Blocked");
            assert!(locked["recording"]["copyToken"].is_null());
            assert_eq!(locked["recording"]["fullText"], "");
            no_effects(&locked);
            no_effects(&recorder.send("Copy", Some(id), json!({})));
            if let Some(token) = token {
                let late = recorder.send(
                    "EffectResult",
                    Some(id),
                    json!({"token": token, "ok": true}),
                );
                assert_eq!(late["recording"]["copyStatus"], "Blocked");
                no_effects(&late);
            }
            let settled = recorder.wait_for(|reply| reply["pending"] == false);
            assert_eq!(settled["recording"]["copyStatus"], "Blocked");
            no_effects(&settled);
        }
    }

    #[test]
    fn copy_acknowledgement_requires_current_token_and_failure_has_no_auto_retry() {
        let mut recorder = Recorder::boot(false, true);
        let id = recorder.start();
        recorder.stop(id);
        let result = recorder.finish_text(id, 50);
        let automatic = effect(&result, "CopyText", id);
        assert_eq!(automatic["text"], TEXT);
        assert_eq!(automatic["sensitive"], true);
        let first = automatic["token"].as_str().unwrap();

        for (token, ok, expected) in [
            ("wrong-token", true, "Pending"),
            (first, false, "Failed"),
            (first, true, "Failed"),
        ] {
            let reply = recorder.send("EffectResult", Some(id), json!({"token": token, "ok": ok}));
            assert_eq!(reply["recording"]["copyStatus"], expected);
            assert_eq!(reply["recording"]["saveStatus"], "Saved");
            no_effects(&reply);
        }
        for kind in ["Stop", "Poll"] {
            let reply = recorder.send(kind, Some(id), json!({}));
            assert_eq!(reply["recording"]["copyStatus"], "Failed");
            no_effects(&reply);
        }

        let manual = recorder.send("Copy", Some(id), json!({}));
        let second = effect(&manual, "CopyText", id)["token"].as_str().unwrap();
        assert_ne!(first, second);
        for (token, ok, expected) in [
            (first, true, "Pending"),
            (second, true, "Copied"),
            (second, false, "Copied"),
        ] {
            let reply = recorder.send("EffectResult", Some(id), json!({"token": token, "ok": ok}));
            assert_eq!(reply["recording"]["copyStatus"], expected);
            no_effects(&reply);
        }
    }

    #[test]
    fn changing_language_in_settings_does_not_change_active_or_saved_language() {
        let mut recorder = Recorder::boot(false, false);
        let id = recorder.start();
        let change = recorder.send("Settings", None, json!({"lang": "en"}));
        assert_eq!(change["settings"]["lang"], "en");
        assert_eq!(change["recording"]["lang"], "ru");
        assert_eq!(change["state"], "Recording");
        no_effects(&change);

        recorder.stop(id);
        let result = recorder.finish_text(id, 50);
        assert_eq!(result["recording"]["lang"], "ru");
        assert_eq!(result["memory"]["items"][0]["lang"], "ru");
        no_effects(&result);
        let next = recorder.send("Down", None, json!({"privateMode": true}));
        assert_eq!(next["state"], "Starting");
        assert_eq!(next["recording"]["lang"], "en");
    }

    #[test]
    fn silent_pcm_does_not_create_or_copy_a_phrase() {
        let mut recorder = Recorder::boot(true, true);
        let id = recorder.start();
        assert_eq!(handle_pcm(&recorder.core, id, &[0; 640]), 0);
        recorder.ts += 40;
        recorder.stop(id);
        let closed = recorder.send("CaptureClosed", Some(id), json!({}));
        no_effects(&closed);
        let result = recorder.wait_for(|reply| reply["pending"] == false);
        assert_eq!(result["state"], "Error");
        assert_eq!(
            result["recording"]["errorMessage"],
            "E08: речь не распознана"
        );
        assert_eq!(result["recording"]["fullText"], "");
        assert_eq!(result["recording"]["copyStatus"], "None");
        assert_eq!(result["memory"]["phraseCount"], 0);
        assert!(result["memory"]["draft"].is_null());
        no_effects(&result);
    }

    #[test]
    fn monotonic_clock_warns_at_870_seconds_and_limits_at_900_without_auto_copy() {
        let mut recorder = Recorder::boot(false, true);
        let id = recorder.start();
        for (elapsed, warned) in [(869_999, false), (870_000, true), (899_999, true)] {
            recorder.ts = START + elapsed;
            let reply = recorder.send("Poll", None, json!({}));
            assert_eq!(reply["state"], "Recording");
            assert_eq!(reply["recording"]["warnLimit"], 870_000);
            assert_eq!(reply["recording"]["elapsedMs"], elapsed);
            assert_eq!(
                reply["recording"]["statusMessage"],
                if warned {
                    "До остановки записи осталось 30 секунд или меньше"
                } else {
                    ""
                }
            );
            no_effects(&reply);
        }
        recorder.ts = START + 900_000;
        let limited = recorder.send("Poll", None, json!({}));
        assert_eq!(limited["state"], "Finishing");
        assert_eq!(limited["recording"]["elapsedMs"], 900_000);
        effect(&limited, "ReleaseMic", id);
        let result = recorder.finish_text(id, 900_000);
        assert_eq!(result["recording"]["copyStatus"], "None");
        no_effects(&result);
        effect(&recorder.send("Copy", Some(id), json!({})), "CopyText", id);
    }
}
