use dictor_android::{AppCore, handle_dispatch};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

struct Recorder {
    core: AppCore,
    seq: u64,
    root: PathBuf,
}

impl Recorder {
    fn ready() -> Self {
        static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "dictor-gestures-{}-{}",
            std::process::id(),
            NEXT_ROOT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let mut recorder = Self {
            core: AppCore::new(),
            seq: 0,
            root,
        };
        recorder.send("Boot", None, 1, json!({"rootDir": recorder.root, "gen": 1}));
        recorder.send("Prepare", None, 1, json!({}));
        recorder.send(
            "Capabilities",
            None,
            1,
            json!({
                "micPerm": true, "overlayPerm": true, "notifPerm": true, "channelEnabled": true,
                "canDirectMic": true, "overlayVisible": true
            }),
        );
        recorder.wait(1, "Ready");
        recorder
    }

    fn send(&mut self, kind: &str, id: Option<&str>, ts: u64, payload: Value) -> Value {
        self.seq += 1;
        let event = json!({
            "v": 1, "gen": 1, "seq": self.seq, "id": id, "kind": kind, "tsMs": ts, "payload": payload
        });
        serde_json::from_str(&handle_dispatch(&mut self.core, &event.to_string())).unwrap()
    }

    fn wait(&mut self, ts: u64, state: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let reply = self.send("Poll", None, ts, json!({}));
            assert_no_effects(&reply);
            if reply["state"] == state && reply["pending"] == false {
                return reply;
            }
            assert!(Instant::now() < deadline, "Ожидалось {state}: {reply}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn down(&mut self, ts: u64) -> String {
        let reply = self.send(
            "Down",
            None,
            ts,
            json!({"source": "bubble", "privateMode": true}),
        );
        let id = reply["id"].as_str().unwrap();
        assert_eq!(reply["state"], "Starting", "{reply}");
        assert_effect(&reply, "RequestCapture", id);
        id.into()
    }

    fn capture_ready(&mut self, id: &str, ts: u64) -> Value {
        self.send(
            "CaptureReady",
            Some(id),
            ts,
            json!({"rate": 16000, "source": "mic"}),
        )
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.core));
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn private_mode_survives_failed_bubble_capture_until_screen_retry() {
    let mut recorder = Recorder::ready();
    let id = recorder.down(100);
    let failed = recorder.send("CaptureFailed", Some(&id), 110, json!({}));
    assert_eq!(
        failed["privateOnce"], true,
        "private selection lost: {failed}"
    );
    recorder.send(
        "Capabilities",
        None,
        120,
        json!({"micPerm": true, "activityVisible": true}),
    );
    let retry = recorder.send("Down", None, 130, json!({"source": "screen"}));
    assert_eq!(retry["state"], "Starting", "{retry}");
    assert_eq!(retry["recording"]["privateMode"], true, "{retry}");
}

#[test]
fn private_mode_survives_failed_screen_start_and_stale_cancel() {
    let mut recorder = Recorder::ready();
    recorder.send(
        "Capabilities",
        None,
        20,
        json!({"micPerm":true,"activityVisible":true}),
    );
    recorder.send("PrivateOnce", None, 21, json!({"privateMode":true}));
    let start = recorder.send("Down", None, 22, json!({"source":"screen"}));
    let id = start["id"].as_str().unwrap().to_owned();
    let stale = recorder.send("Cancel", Some("999"), 23, json!({}));
    assert_eq!(stale["privateOnce"], true, "{stale}");
    let failed = recorder.send("CaptureFailed", Some(&id), 24, json!({}));
    assert_eq!(failed["privateOnce"], true, "{failed}");
    let retry = recorder.send("Down", None, 25, json!({"source":"screen"}));
    assert_eq!(retry["recording"]["privateMode"], true, "{retry}");
}

#[test]
fn private_mode_survives_start_timeout() {
    let mut recorder = Recorder::ready();
    let id = recorder.down(100);
    let timed_out = recorder.send("Poll", Some(&id), 3101, json!({}));
    assert_eq!(timed_out["privateOnce"], true, "{timed_out}");
}

fn assert_effect(reply: &Value, kind: &str, id: &str) {
    assert_eq!(reply["effects"].as_array().unwrap().len(), 1, "{reply}");
    assert_eq!(reply["effects"][0]["kind"], kind, "{reply}");
    assert_eq!(reply["effects"][0]["id"], id, "{reply}");
}

fn assert_no_effects(reply: &Value) {
    assert_eq!(reply["effects"], json!([]), "{reply}");
}

#[test]
fn release_at_299_ms_toggles_while_300_ms_stops_on_up() {
    let mut recorder = Recorder::ready();
    for (down_at, held) in [(1_000, 299), (2_000, 300)] {
        let id = recorder.down(down_at);
        let ready = recorder.capture_ready(&id, down_at + 10);
        assert_eq!(ready["state"], "Recording");
        assert_no_effects(&ready);

        let up = recorder.send("Up", Some(&id), down_at + held, json!({}));
        if held == 299 {
            assert_eq!(up["state"], "Recording");
            assert_no_effects(&up);
            let stop = recorder.send(
                "Down",
                Some(&id),
                down_at + 300,
                json!({"source": "bubble"}),
            );
            assert_eq!(stop["state"], "Finishing");
            assert_effect(&stop, "ReleaseMic", &id);
        } else {
            assert_eq!(up["state"], "Finishing");
            assert_effect(&up, "ReleaseMic", &id);
        }
        recorder.send("CaptureClosed", Some(&id), down_at + 301, json!({}));
        recorder.wait(down_at + 302, "Error");
    }
}

#[test]
fn quick_double_tap_stops_on_second_down_and_ignores_second_up() {
    let mut recorder = Recorder::ready();
    let id = recorder.down(1_000);
    let up = recorder.send("Up", Some(&id), 1_035, json!({}));
    assert_eq!(up["state"], "Starting");
    assert_no_effects(&up);

    let stop = recorder.send("Down", Some(&id), 1_070, json!({"source": "bubble"}));
    assert_eq!(stop["state"], "Ready");
    assert_effect(&stop, "ReleaseMic", &id);
    let up = recorder.send("Up", Some(&id), 1_105, json!({}));
    assert_eq!(up["state"], "Ready");
    assert_no_effects(&up);
    let late = recorder.capture_ready(&id, 1_110);
    assert_eq!(late["state"], "Ready");
    assert_effect(&late, "ReleaseMic", &id);
}

#[test]
fn extra_press_during_hold_does_not_take_control_of_the_session() {
    let mut recorder = Recorder::ready();
    let id = recorder.down(1_000);
    assert_eq!(recorder.capture_ready(&id, 1_010)["state"], "Recording");
    // Java фильтрует второй палец; на границе Rust проверяем лишнее нажатие и чужой Up.
    let extra = recorder.send("Down", Some(&id), 1_050, json!({"source": "bubble"}));
    assert_eq!(extra["state"], "Recording");
    assert_eq!(extra["id"], id);
    assert_no_effects(&extra);
    let stray_up = recorder.send("Up", Some("1"), 1_300, json!({}));
    assert_eq!(stray_up["state"], "Recording");
    assert_no_effects(&stray_up);
    let owner_up = recorder.send("Up", Some(&id), 1_301, json!({}));
    assert_eq!(owner_up["state"], "Finishing");
    assert_effect(&owner_up, "ReleaseMic", &id);
    assert_no_effects(&recorder.send("CaptureClosed", Some(&id), 1_302, json!({})));
    recorder.wait(1_303, "Error");
}

#[test]
fn early_release_of_hold_or_lost_gesture_cancels_start_and_releases_late_capture() {
    let mut recorder = Recorder::ready();
    for (case, expected_state) in [("Up", "Ready"), ("GestureLost", "Error")] {
        let at = if case == "Up" { 1_000 } else { 2_000 };
        let id = recorder.down(at);
        let cancelled = recorder.send(case, Some(&id), at + 300, json!({}));
        assert_eq!(cancelled["state"], expected_state, "{case}: {cancelled}");
        assert!(cancelled.get("id").is_none(), "{case}: {cancelled}");
        assert_effect(&cancelled, "ReleaseMic", &id);
        assert_no_effects(&recorder.send("Stop", Some(&id), at + 301, json!({})));
        let late = recorder.capture_ready(&id, at + 302);
        assert_eq!(late["state"], expected_state, "{case}: {late}");
        assert_effect(&late, "ReleaseMic", &id);
    }
}

#[test]
fn placement_changes_do_not_capture_and_gesture_loss_releases_only_once() {
    let mut recorder = Recorder::ready();
    let moved = recorder.send(
        "Settings",
        None,
        1_000,
        json!({"side": "left", "relY": 0.75}),
    );
    assert_eq!(moved["settings"]["side"], "left");
    assert_eq!(moved["settings"]["relY"], 0.75);
    assert_eq!(moved["state"], "Ready");
    assert_no_effects(&moved);

    let id = recorder.down(1_100);
    assert_eq!(recorder.capture_ready(&id, 1_110)["state"], "Recording");
    let moved = recorder.send(
        "Settings",
        None,
        1_120,
        json!({"side": "right", "relY": 0.25}),
    );
    assert_eq!(moved["settings"]["side"], "right");
    assert_eq!(moved["settings"]["relY"], 0.25);
    assert_eq!(moved["state"], "Recording");
    assert_eq!(moved["id"], id);
    assert_no_effects(&moved);

    let interrupted = recorder.send("GestureLost", Some(&id), 1_130, json!({}));
    assert_eq!(interrupted["state"], "Finishing");
    assert_effect(&interrupted, "ReleaseMic", &id);
    for (at, event) in [(1_140, "GestureLost"), (1_150, "Stop"), (1_160, "Up")] {
        let repeated = recorder.send(event, Some(&id), at, json!({}));
        assert_eq!(repeated["state"], "Finishing");
        assert_no_effects(&repeated);
    }
    recorder.send("CaptureClosed", Some(&id), 1_170, json!({}));
    let result = recorder.wait(1_180, "Error");
    assert!(
        result["recording"]["errorMessage"]
            .as_str()
            .unwrap()
            .starts_with("E02:")
    );
}
