package app.dictor.local;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.media.*;
import android.os.*;
import android.os.Process;
import android.provider.Settings;
import java.io.*;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

public final class Native {
    static { System.loadLibrary("dictor_android"); }

    private static native String dispatch(String eventJson);

    private static native int pcm(long id, short[] samples, int count);

    public interface StateListener {
        void onState(JSONObject state);
    }

    private static final Handler UI = new Handler(Looper.getMainLooper());
    private static final List<StateListener> LISTENERS = new CopyOnWriteArrayList<>();
    private static final long GEN = Math.max(1, UUID.randomUUID().getMostSignificantBits() & Long.MAX_VALUE);
    private static final Object MIC = new Object(), COPY = new Object();
    private static final Runnable POLL = () -> runSafely(() -> exchange("Poll", "", null));
    private static Context app;
    private static Handler work;
    private static AudioManager audio;
    private static long seq, lastSeq, attempt;
    private static volatile long screenEpoch, bubbleEpoch;
    private static volatile boolean activityVisible, overlayVisible, screenOff;
    private static volatile boolean autoBlocked, faultBefore, faultDuring;
    private static volatile JSONObject lastState;
    private static volatile Capture capture;
    private static volatile Capture closingCapture;
    private static volatile Playback player;
    private static volatile String screenHint = "";
    private static String copyBlockedId = "", dismissedPrivateId = "";
    private static int revocations;
    private static boolean hideScreenPrivate, hideBubblePrivate, hideAllPrivate, trimRequested;
    private static short[] syntheticCapture;

    public static synchronized void init(Context context) {
        if (work != null) return;
        app = context.getApplicationContext();
        audio = app.getSystemService(AudioManager.class);
        HandlerThread thread = new HandlerThread("dictor-bridge");
        thread.start();
        work = new Handler(thread.getLooper());
        enqueue(() -> {
            MicService.ensureChannel(app);
            exchange("Boot", "", json("rootDir", app.getNoBackupFilesDir().getAbsolutePath(), "gen", GEN));
            exchange("Prepare", "", null);
        });
        IntentFilter filter = new IntentFilter(Intent.ACTION_SCREEN_OFF);
        filter.addAction(Intent.ACTION_USER_PRESENT);
        registerReceiver(app, new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                screenOff = Intent.ACTION_SCREEN_OFF.equals(intent.getAction());
                if (screenOff) emergencyStopCapture("lock");
                refreshCapabilities();
            }
        }, filter);
        app.registerComponentCallbacks(new ComponentCallbacks2() {
            @Override
            public void onConfigurationChanged(Configuration config) {}

            @Override
            public void onLowMemory() { requestTrim(true); }

            @Override
            public void onTrimMemory(int level) {
                if (level >= TRIM_MEMORY_BACKGROUND || level == TRIM_MEMORY_RUNNING_CRITICAL)
                    requestTrim(level == TRIM_MEMORY_RUNNING_CRITICAL || level >= TRIM_MEMORY_COMPLETE);
            }
        });
        if (Build.VERSION.SDK_INT >= 29) {
            PowerManager power = app.getSystemService(PowerManager.class);
            if (power != null) power.addThermalStatusListener(status -> {
                if (status >= PowerManager.THERMAL_STATUS_SEVERE) requestTrim(status >= PowerManager.THERMAL_STATUS_CRITICAL);
            });
        }
    }

    private static void requestTrim(boolean critical) {
        if (critical) emergencyStopCapture("resource_pressure");
        enqueue(() -> {
            if (lastState != null && busy(lastState)) {
                trimRequested = false;
                exchange("Trim", "", json("critical", critical));
            } else {
                trimRequested = true;
                trimWhenIdle();
            }
        });
    }

    private static void trimWhenIdle() {
        if (!trimRequested || lastState == null || busy(lastState) || capture != null || player != null) return;
        trimRequested = false;
        exchange("Trim", "", null);
    }

    static void registerReceiver(Context context, BroadcastReceiver receiver, IntentFilter filter) {
        if (Build.VERSION.SDK_INT >= 33)
            context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED);
        else
            context.registerReceiver(receiver, filter);
    }

    public static void addListener(StateListener listener) { LISTENERS.add(listener); }

    public static void removeListener(StateListener listener) { LISTENERS.remove(listener); }

    public static JSONObject getLastState() { return lastState; }

    static String screenHint() { return screenHint; }

    public static void send(String kind, String id, JSONObject payload) {
        Runnable command = () -> exchange(kind, id, payload);
        switch (kind) {
            case "Copy":
                enqueue(() -> copyExplicitly(id, payload));
                break;
            case "Cancel":
                revokeWhile(() -> {
                    JSONObject state = exchange(kind, id, payload);
                    if ("".equals(id) && state != null && !busy(state)
                            && "Preparing".equals(state.optString("modelState"))) exchange("Trim", "", null);
                });
                break;
            case "DismissResult":
                synchronized (COPY) {
                    JSONObject state = lastState;
                    if (isPrivateSession(state) && (id == null || id.isEmpty() || id.equals(state.optString("id"))))
                        hidePrivateResult(state.optString("id"));
                }
                revokeWhile(command);
                break;
            case "Delete":
            case "Clear":
            case "GestureLost":
                revokeWhile(command);
                break;
            default:
                enqueue(command);
        }
    }

    private static void enqueue(Runnable task) { work.post(() -> runSafely(task)); }

    private static void runSafely(Runnable task) {
        try {
            task.run();
        } catch (RuntimeException | LinkageError e) {
            bridgeFailed();
        }
    }

    private static void revokeWhile(Runnable task) {
        synchronized (COPY) {
            revocations++;
        }
        enqueue(() -> {
            try {
                task.run();
            } finally {
                synchronized (COPY) {
                    revocations--;
                }
            }
        });
    }

    private static JSONObject exchange(String kind, String id, JSONObject payload) {
        return exchange(kind, id, payload, -1);
    }

    private static JSONObject exchange(String kind, String id, JSONObject payload, long epoch) {
        JSONObject reply;
        long sent = ++seq;
        try {
            JSONObject envelope = json("v", 1, "gen", GEN, "seq", sent, "kind", kind, "tsMs",
                    payload == null ? SystemClock.elapsedRealtime()
                                    : payload.optLong("tsMs", SystemClock.elapsedRealtime()));
            if (id != null && !id.isEmpty()) envelope.put("id", id);
            if (payload != null) envelope.put("payload", payload);
            String raw = dispatch(envelope.toString());
            if (raw == null || raw.isEmpty()) throw new JSONException("Пустой ответ");
            reply = new JSONObject(raw);
            if (integer(reply, "v") != 1 || integer(reply, "gen") != GEN || integer(reply, "seq") != sent
                    || sent <= lastSeq || !(reply.opt("state") instanceof String)
                    || !(reply.opt("pending") instanceof Boolean) || reply.optJSONObject("recording") == null
                    || reply.optJSONArray("effects") == null) {
                throw new JSONException("Некорректный ответ");
            }
        } catch (JSONException | RuntimeException | LinkageError e) {
            work.removeCallbacks(POLL);
            bridgeFailed();
            return null;
        }
        lastSeq = sent;
        JSONArray effects = reply.optJSONArray("effects");
        reply.remove("effects");
        synchronized (COPY) {
            if (!hidden(reply)) lastState = reply;
        }
        UI.post(() -> {
            synchronized (COPY) {
                if (hidden(reply) || isPrivateSession(reply)
                        && (lastState == null || !reply.optString("id").equals(lastState.optString("id")))) return;
            }
            for (StateListener listener : LISTENERS) listener.onState(reply);
        });
        work.removeCallbacks(POLL);
        if (reply.optBoolean("pending")) work.postDelayed(POLL, 50);
        for (int i = 0; i < effects.length(); i++) {
            JSONObject e = effects.optJSONObject(i);
            if (e != null) apply(e, reply, epoch);
        }
        trimWhenIdle();
        return reply;
    }

    private static long integer(JSONObject o, String key) {
        Object value = o.opt(key);
        return value instanceof Integer || value instanceof Long ? ((Number) value).longValue() : -1;
    }

    private static String field(JSONObject effect, String key) {
        JSONObject source = effect.isNull(key) ? effect.optJSONObject("payload") : effect;
        return source == null || source.isNull(key) ? "" : source.optString(key);
    }

    private static void apply(JSONObject e, JSONObject reply, long epoch) {
        String id = field(e, "id");
        switch (e.optString("kind")) {
            case "CopyText":
                copyText(e, id, reply);
                break;
            case "RequestCapture":
                requestCapture(id, "bubble".equals(field(e, "mode")), epoch);
                break;
            case "ReleaseMic":
                stopCapture(findCapture(id), null, "released");
                break;
            case "ShowRecorder":
                offerScreen();
                UI.post(Native::showRecorder);
                break;
            case "PlayPcm":
                play(id, field(e, "path"));
                break;
            case "StopPlayer":
                Playback p = player;
                if (p != null && p.id.equals(id)) stopPlayer(p, false, true);
                break;
            case "Vibrate":
                Capture c = findCapture(id);
                Vibrator v = app.getSystemService(Vibrator.class);
                if (c != null && v != null && v.hasVibrator()) {
                    quiet(() -> v.vibrate(VibrationEffect.createOneShot(30, VibrationEffect.DEFAULT_AMPLITUDE)));
                }
                break;
            default:
                break;
        }
    }

    private static void copyText(JSONObject effect, String id, JSONObject reply) {
        String token = field(effect, "token"), text = field(effect, "text");
        boolean ok = false;
        synchronized (COPY) {
            JSONObject state = lastState;
            JSONObject rec = state == null ? null : state.optJSONObject("recording");
            String origin = field(effect, "gen");
            if (state == reply && integer(reply, "gen") == GEN
                    && (origin.isEmpty() || Long.toString(GEN).equals(origin)) && revocations == 0 && capture == null
                    && !busy(state) && rec != null && !id.equals(copyBlockedId)
                    && token.equals(rec.optString("copyToken")) && !token.isEmpty()
                    && "Pending".equals(rec.optString("copyStatus")) && !text.trim().isEmpty() && !locked()) {
                try {
                    ClipData clip = ClipData.newPlainText("Dictor", text);
                    PersistableBundle extras = new PersistableBundle();
                    extras.putBoolean(Build.VERSION.SDK_INT >= 33 ? ClipDescription.EXTRA_IS_SENSITIVE
                                                                  : "android.content.extra.IS_SENSITIVE",
                            true);
                    clip.getDescription().setExtras(extras);
                    app.getSystemService(ClipboardManager.class).setPrimaryClip(clip);
                    ok = true;
                } catch (RuntimeException ignored) {
                }
            }
        }
        send("EffectResult", id, json("token", token, "ok", ok));
    }

    private static void copyExplicitly(String id, JSONObject payload) {
        String oldToken = "";
        synchronized (COPY) {
            if (id.equals(copyBlockedId)) {
                JSONObject state = lastState;
                JSONObject rec = state == null ? null : state.optJSONObject("recording");
                if (rec != null && "Pending".equals(rec.optString("copyStatus")))
                    oldToken = rec.optString("copyToken");
                copyBlockedId = "";
            }
        }
        if (!oldToken.isEmpty()) exchange("EffectResult", id, json("token", oldToken, "ok", false));
        exchange("Copy", id, payload);
    }

    public static boolean hasMicPermission(Context c) {
        return c.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    public static boolean hasOverlayPermission(Context c) { return Settings.canDrawOverlays(c); }

    public static boolean hasNotifPermission(Context c) {
        NotificationManager manager = c.getSystemService(NotificationManager.class);
        return manager != null && manager.areNotificationsEnabled()
                && (Build.VERSION.SDK_INT < 33
                        || c.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                                == PackageManager.PERMISSION_GRANTED);
    }

    private static boolean channelEnabled(Context c) {
        NotificationManager manager = c.getSystemService(NotificationManager.class);
        NotificationChannel channel = manager == null ? null : manager.getNotificationChannel(MicService.CHANNEL);
        return channel != null && channel.getImportance() != NotificationManager.IMPORTANCE_NONE;
    }

    static boolean canDirectMic(Context c) {
        return hasMicPermission(c) && hasOverlayPermission(c) && hasNotifPermission(c) && channelEnabled(c);
    }

    private static boolean locked() {
        KeyguardManager keyguard = app.getSystemService(KeyguardManager.class);
        return screenOff || keyguard == null || keyguard.isKeyguardLocked();
    }

    static void setActivityVisible(boolean visible) {
        activityVisible = visible;
        refreshCapabilities();
    }

    static void setOverlayVisible(boolean visible) {
        overlayVisible = visible;
        refreshCapabilities();
    }

    static void refreshCapabilities() { enqueue(Native::capabilities); }

    private static void capabilities() {
        boolean mic = hasMicPermission(app), overlay = hasOverlayPermission(app);
        boolean notif = hasNotifPermission(app), channel = channelEnabled(app);
        exchange("Capabilities", "",
                json("micPerm", mic, "overlayPerm", overlay, "notifPerm", notif, "channelEnabled", channel,
                        "canDirectMic", mic && overlay && notif && channel, "locked", locked(), "overlayVisible",
                        overlayVisible, "activityVisible", activityVisible, "secureWindow", false));
    }

    static boolean busy(JSONObject state) {
        String name = state == null ? "" : state.optString("state");
        return "Starting".equals(name) || "Recording".equals(name) || "Finishing".equals(name);
    }

    static boolean isPrivate(JSONObject state) {
        JSONObject rec = state == null ? null : state.optJSONObject("recording");
        return rec != null && rec.optBoolean("privateMode");
    }

    static boolean privateOnce(JSONObject state) {
        return state != null && state.optBoolean("privateOnce", state.optString("id").isEmpty() && isPrivate(state));
    }

    private static boolean isPrivateSession(JSONObject state) {
        return isPrivate(state) && !state.optString("id").isEmpty();
    }

    static void down(boolean bubble, JSONObject payload, Gesture gesture) {
        long epoch = bubble ? bubbleEpoch : screenEpoch;
        revokeWhile(() -> {
            synchronized (MIC) {
                if (epoch != (bubble ? bubbleEpoch : screenEpoch)) return;
                autoBlocked = false;
            }
            synchronized (COPY) {
                hideAllPrivate = false;
                if (bubble)
                    hideBubblePrivate = false;
                else
                    hideScreenPrivate = false;
            }
            screenHint = "";
            capabilities();
            if (epoch != (bubble ? bubbleEpoch : screenEpoch)) return;
            JSONObject state = exchange("Down", stateId(), payload, epoch);
            if (gesture != null && busy(state)) gesture.id = state.optString("id");
        });
    }

    static final class Gesture {
        private final long downTime, clockOffset;
        private String id = "";

        Gesture(long downTime) {
            this.downTime = downTime;
            // MotionEvent uses uptime. Rust uses one time base for both gestures and Poll.
            clockOffset = SystemClock.elapsedRealtime() - SystemClock.uptimeMillis();
        }

        long stamp(long eventTime) { return eventTime + clockOffset; }

        void end(String kind, long time) {
            Runnable event = () -> {
                if (!id.isEmpty())
                    exchange(kind, id, json("tsMs", stamp(time), "elapsedMs", Math.max(0, time - downTime)));
            };
            if ("GestureLost".equals(kind))
                revokeWhile(event);
            else
                enqueue(event);
        }
    }

    private static String stateId() {
        JSONObject state = lastState;
        return state == null ? "" : state.optString("id");
    }

    static void finish(String id, String kind) {
        if (!stopCapture(findCapture(id), kind, kind)) send(kind, id, null);
    }

    static void leaveScreen(boolean changingConfiguration) {
        if (changingConfiguration) return;
        activityVisible = false;
        interruptHost(false, "activity_stop");
    }

    static void interruptHost(boolean bubble, String reason) {
        interruptHost(bubble, reason, false);
    }

    static void hideOverlay() { interruptHost(true, "overlay_hidden", true); }

    private static void interruptHost(boolean bubble, String reason, boolean hide) {
        synchronized (COPY) {
            if (bubble)
                hideBubblePrivate = true;
            else
                hideScreenPrivate = true;
            clearHiddenState();
        }
        Capture c;
        synchronized (MIC) {
            if (bubble)
                bubbleEpoch++;
            else
                screenEpoch++;
            c = capture;
        }
        boolean stopped = c != null && c.bubble == bubble && stopCapture(c, "Interrupted", reason);
        revokeWhile(() -> {
            // The owner may have changed while a Down or final PCM submission was in flight.
            JSONObject state = exchange("Poll", "", null);
            if (state == null) return;
            JSONObject rec = state.optJSONObject("recording");
            String id = state.optString("id");
            boolean owned = rec != null && (bubble ? "bubble" : "screen").equals(rec.optString("source"));
            if (hide && (id.isEmpty() || owned) || owned && busy(state) && isPrivateSession(state)) {
                exchange("Hide", "", json("reason", reason));
            } else if (!stopped && owned && busy(state)) {
                exchange("Interrupted", id, json("reason", reason));
            }
            if (owned && isPrivateSession(state)) exchange("DismissResult", id, null);
        });
        refreshCapabilities();
    }

    private static boolean hidden(JSONObject state) {
        if (!isPrivateSession(state)) return false;
        boolean bubble = "bubble".equals(state.optJSONObject("recording").optString("source"));
        return hideAllPrivate || dismissedPrivateId.equals(state.optString("id"))
                || (bubble ? hideBubblePrivate : hideScreenPrivate);
    }

    // Called with COPY held so that an in-flight CopyText also observes the revocation.
    private static void hidePrivateResult(String id) {
        dismissedPrivateId = id;
        clearHiddenState();
    }

    private static void clearHiddenState() {
        if (hidden(lastState)) {
            lastState = null;
            UI.post(Native::publishLatest);
        }
    }

    public static void emergencyStopCapture(String reason) {
        boolean lock = "lock".equals(reason);
        if (lock) synchronized (COPY) {
            hideAllPrivate = true;
            clearHiddenState();
        }
        interruptAll(lock ? "Lock" : "Interrupted", reason);
    }

    private static void interruptAll(String kind, String reason) {
        Capture c;
        synchronized (MIC) {
            autoBlocked = true;
            screenEpoch++;
            bubbleEpoch++;
            c = capture;
        }
        if (!stopCapture(c, kind, reason)) {
            String id = stateId();
            revokeWhile(() -> exchange(kind, id, json("reason", reason)));
        }
    }

    private static void bridgeFailed() {
        Capture c = capture;
        if (c != null) {
            if (c.bubble) offerScreen();
            stopCapture(c, "Interrupted", "bridge");
        }
        Playback p = player;
        if (p != null) stopPlayer(p, false, false);
    }

    public static void setFaultInject(boolean before, boolean during) {
        faultBefore = before;
        faultDuring = during;
    }

    // One capture only. Passing null clears a fixture that has not been used yet.
    static void setSyntheticCaptureForTest(short[] samples) {
        synchronized (MIC) {
            syntheticCapture = samples == null ? null : samples.clone();
        }
    }

    static boolean isCapturing() { return capture != null || closingCapture != null; }

    static final class Capture {
        final long gen = GEN, attempt;
        final String id;
        final boolean bubble;
        final CountDownLatch ready = new CountDownLatch(1), stoppedLocally = new CountDownLatch(1);
        volatile AudioRecord record;
        volatile boolean accepted, foreground;
        volatile int route = -1;
        AudioFocusRequest focus;
        boolean audioOwned, stopComplete;
        boolean stopped, released;
        short[] synthetic;
        String endEvent, endReason;

        Capture(String id, boolean bubble, long attempt) {
            this.id = id;
            this.bubble = bubble;
            this.attempt = attempt;
        }
    }

    private static Capture findCapture(String id) {
        Capture c = capture;
        return c != null && c.id.equals(id) ? c : null;
    }

    static Capture micAttempt(long gen, String id, long attempt) {
        Capture c = findCapture(id);
        return c != null && c.bubble && c.gen == gen && c.attempt == attempt ? c : null;
    }

    private static void requestCapture(String id, boolean bubble, long epoch) {
        if (id.isEmpty()) return;
        Capture c = new Capture(id, bubble, ++attempt);
        synchronized (MIC) {
            if (!autoBlocked && capture == null && closingCapture == null && epoch == (bubble ? bubbleEpoch : screenEpoch)) {
                c.synthetic = syntheticCapture;
                syntheticCapture = null;
                capture = c;
            }
        }
        if (capture != c) {
            send("CaptureFailed", id, json("reason", "blocked"));
        } else if (faultBefore || !captureAllowed(c)) {
            captureFailed(c, "denied");
        } else if (!bubble) {
            openCapture(c);
        } else if (!MicService.start(app, c)) {
            captureFailed(c, "service");
        } else {
            UI.postDelayed(() -> {
                if (!c.foreground) captureFailed(c, "notification");
            }, 2000);
        }
    }

    static void micReady(Capture c) {
        if (capture != c || c.foreground) return;
        c.foreground = true;
        enqueue(() -> openCapture(c));
    }

    static void micLost(Capture c, String reason) {
        if (capture != c) return;
        if (!c.accepted)
            captureFailed(c, reason);
        else if (stopCapture(c, "Interrupted", reason))
            offerScreen();
    }

    static void micAction(Capture c, String kind) { stopCapture(c, kind, kind); }

    private static void captureFailed(Capture c, String reason) {
        if (capture == c && c.bubble) offerScreen();
        stopCapture(c, "CaptureFailed", reason);
    }

    private static void offerScreen() {
        screenHint = "Прямая запись недоступна. Откройте Dictor и запустите запись с экрана.";
        UI.post(Native::publishLatest);
    }

    private static void publishLatest() {
        JSONObject state = lastState;
        for (StateListener listener : LISTENERS) listener.onState(state);
    }

    static void showRecorder() {
        quiet(()
                        -> app.startActivity(
                                new Intent(app, MainActivity.class)
                                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP)));
    }

    private static boolean captureAllowed(Capture c) {
        return !locked() && hasMicPermission(app) && (c.bubble ? overlayVisible && canDirectMic(app) : activityVisible);
    }

    private static void openCapture(Capture c) {
        synchronized (MIC) {
            if (capture != c || c.audioOwned) return;
            c.audioOwned = true;
        }
        boolean started = false;
        try {
            if (!captureAllowed(c) || c.bubble && (!c.foreground || !MicService.notificationVisible(app, c))) {
                captureFailed(c, "controls");
                return;
            }
            if (c.synthetic != null) {
                started = openSyntheticCapture(c);
                return;
            }
            c.focus = focus(AudioAttributes.USAGE_VOICE_COMMUNICATION, () -> stopCapture(c, "Interrupted", "focus"));
            if (c.focus != null) {
                for (int rate : new int[] {16000, 48000, 44100}) {
                    int min = AudioRecord.getMinBufferSize(
                            rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
                    if (min <= 0) continue;
                    for (int source :
                            new int[] {MediaRecorder.AudioSource.VOICE_RECOGNITION, MediaRecorder.AudioSource.MIC}) {
                        if (capture != c) return;
                        if (openRecorder(c, rate, min, source)) {
                            started = true;
                            return;
                        }
                    }
                }
            }
            captureFailed(c, "init");
        } finally {
            if (!started) audioClosed(c);
        }
    }

    private static boolean openSyntheticCapture(Capture c) {
        if (capture != c) return false;
        c.accepted = captureReady(c, 16000, "default");
        if (!c.accepted) {
            captureFailed(c, "synthetic");
            return false;
        }
        new Thread(() -> {
            try {
                long id = Long.parseLong(c.id);
                short[] block = new short[640];
                for (int offset = 0; offset < c.synthetic.length && capture == c; offset += block.length) {
                    int count = Math.min(block.length, c.synthetic.length - offset);
                    System.arraycopy(c.synthetic, offset, block, 0, count);
                    if (!submitPcm(c, id, block, count) || c.stoppedLocally.await(40, TimeUnit.MILLISECONDS)) return;
                }
                c.stoppedLocally.await();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            } finally {
                c.synthetic = null;
                stopCapture(c, "Interrupted", "synthetic");
                audioClosed(c);
            }
        }, "dictor-test-pcm").start();
        return true;
    }

    private static boolean openRecorder(Capture c, int rate, int min, int source) {
        AudioRecord rec;
        try {
            rec = new AudioRecord(source, rate, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
                    Math.max(min, rate / 25 * 8));
        } catch (SecurityException e) {
            captureFailed(c, "permission");
            return false;
        } catch (RuntimeException e) {
            return false;
        }

        AudioRouting.OnRoutingChangedListener routing = device -> checkRoute(c, rec);
        AudioManager.AudioRecordingCallback silencing =
                Build.VERSION.SDK_INT < 29 ? null : new AudioManager.AudioRecordingCallback() {
                    @Override
                    public void onRecordingConfigChanged(List<AudioRecordingConfiguration> configs) {
                        synchronized (c) {
                            if (capture != c || c.record != rec) return;
                            for (AudioRecordingConfiguration config : configs) {
                                if (config.isClientSilenced()) stopCapture(c, "Interrupted", "silenced");
                            }
                        }
                    }
                };
        boolean reading = false;
        try {
            if (rec.getState() != AudioRecord.STATE_INITIALIZED) return false;
            if (Build.VERSION.SDK_INT >= 29) rec.registerAudioRecordingCallback(UI::post, silencing);
            rec.addOnRoutingChangedListener(routing, UI);
            synchronized (c) {
                if (c.stopped || capture != c) return false;
                c.released = false;
                c.record = rec;
                if (!captureAllowed(c) || c.bubble && !MicService.notificationVisible(app, c)) {
                    captureFailed(c, "controls");
                    return false;
                }
                if (!c.stopped && !c.released && capture == c)
                    rec.startRecording();
                else
                    return false;
                if (rec.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) return false;
            }
            if (Build.VERSION.SDK_INT >= 29) {
                AudioRecordingConfiguration configuration = rec.getActiveRecordingConfiguration();
                if (configuration != null && configuration.isClientSilenced()) {
                    captureFailed(c, "silenced");
                    return false;
                }
            }
            AudioDeviceInfo route = rec.getRoutedDevice();
            if (route != null) c.route = route.getId();
            new Thread(() -> {
                try {
                    read(c, rec, rate);
                } finally {
                    stopCapture(c, "Interrupted", "read");
                    releaseRecorder(c, rec, routing, silencing);
                    audioClosed(c);
                }
            }, "dictor-pcm").start();
            reading = true;
            return true;
        } catch (SecurityException e) {
            captureFailed(c, "permission");
            return false;
        } catch (RuntimeException e) {
            return false;
        } finally {
            if (!reading) releaseRecorder(c, rec, routing, silencing);
        }
    }

    private static void releaseRecorder(Capture c, AudioRecord rec, AudioRouting.OnRoutingChangedListener routing,
            AudioManager.AudioRecordingCallback silencing) {
        synchronized (c) {
            quiet(rec::stop, () -> rec.removeOnRoutingChangedListener(routing));
            if (Build.VERSION.SDK_INT >= 29) quiet(() -> rec.unregisterAudioRecordingCallback(silencing));
            try {
                rec.release();
                if (c.record == rec) {
                    c.record = null;
                    c.released = true;
                }
            } catch (RuntimeException ignored) {
                // Keep the recorder marked as owned if Android did not confirm release.
            }
        }
    }

    private static void audioClosed(Capture c) {
        abandon(c.focus);
        synchronized (MIC) {
            if (c.record == null) {
                c.audioOwned = false;
                if (closingCapture == c) closingCapture = null;
                if (c.stopComplete) reportCaptureClosed(c);
            }
        }
    }

    private static void checkRoute(Capture c, AudioRecord rec) {
        if (capture != c || c.record != rec) return;
        try {
            AudioDeviceInfo route = rec.getRoutedDevice();
            if (route != null && (c.route < 0 || c.route == route.getId())) {
                c.route = route.getId();
                return;
            }
            if (c.route < 0 && !c.accepted) return;
        } catch (RuntimeException ignored) {
        }
        stopCapture(c, "RouteLost", "route");
    }

    private static void read(Capture c, AudioRecord rec, int rate) {
        try {
            quiet(() -> Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO));
            short[] buffer = new short[rate / 25];
            long id = Long.parseLong(c.id);
            while (capture == c) {
                int n = rec.read(buffer, 0, buffer.length);
                if (capture != c) break;
                if (n < 0 || faultDuring) {
                    stopCapture(c, "Interrupted", faultDuring ? "injected" : "read");
                    break;
                }
                if (n == 0) continue;
                if (!c.accepted) {
                    if (Build.VERSION.SDK_INT >= 29) {
                        AudioRecordingConfiguration config = rec.getActiveRecordingConfiguration();
                        if (config != null && config.isClientSilenced()) {
                            stopCapture(c, "Interrupted", "silenced");
                            break;
                        }
                    }
                    AudioDeviceInfo route = rec.getRoutedDevice();
                    if (route != null && c.route < 0) c.route = route.getId();
                    enqueue(() -> {
                        try {
                            if (capture != c) return;
                            c.accepted = captureReady(c, rate, route == null ? "default" : Integer.toString(route.getType()));
                        } finally {
                            c.ready.countDown();
                        }
                    });
                    c.ready.await();
                    if (!c.accepted || capture != c) break;
                }
                if (!submitPcm(c, id, buffer, n)) break;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (RuntimeException | LinkageError ignored) {
        }
    }

    private static boolean captureReady(Capture c, int rate, String source) {
        JSONObject state = exchange("CaptureReady", c.id, json("rate", rate, "source", source));
        return state != null && "Recording".equals(state.optString("state")) && c.id.equals(state.optString("id"));
    }

    private static boolean submitPcm(Capture c, long id, short[] buffer, int count) {
        if (capture != c) return false;
        if (faultDuring) {
            stopCapture(c, "Interrupted", "injected");
            return false;
        }
        int result = pcm(id, buffer, count);
        if (result == 0) return true;
        stopCapture(c, "Interrupted", result == 2 ? "overflow" : "pcm");
        return false;
    }

    private static boolean stopCapture(Capture c, String event, String reason) {
        if (c == null) return false;
        synchronized (c) {
            synchronized (MIC) {
                if (capture != c) return false;
                synchronized (COPY) {
                    if (event != null && !"Stop".equals(event)) copyBlockedId = c.id;
                    capture = null;
                    if (c.audioOwned) closingCapture = c;
                }
            }
            c.stopped = true;
            c.endEvent = event;
            c.endReason = reason;
            AudioRecord record = c.record;
            if (record != null && !c.released) quiet(record::stop);
        }
        c.stoppedLocally.countDown();
        c.ready.countDown();
        if (c.bubble) MicService.finish(c);
        synchronized (MIC) {
            c.stopComplete = true;
            if (!c.audioOwned) reportCaptureClosed(c);
        }
        return true;
    }

    private static void reportCaptureClosed(Capture c) {
        // CaptureClosed follows both the final PCM submission and release of the device.
        enqueue(() -> {
            if (c.endEvent != null) exchange(c.endEvent, c.id, json("reason", c.endReason));
            exchange("CaptureClosed", c.id, null);
        });
    }

    static String playingId() {
        Playback p = player;
        return p == null ? "" : p.id;
    }

    private static final class Playback {
        final String id;
        final AudioTrack track;
        final DataInputStream input;
        final byte[] bytes = new byte[3200];
        AudioFocusRequest focus;
        long remaining, written, head, progress = SystemClock.elapsedRealtime();
        int offset, size;

        Playback(String id, AudioTrack track, File file) throws IOException {
            this.id = id;
            this.track = track;
            remaining = file.length();
            if (remaining <= 0 || remaining % 2 != 0) throw new IOException("Некорректный PCM");
            input = new DataInputStream(new FileInputStream(file));
        }
    }

    private static void play(String id, String path) {
        Playback old = player;
        if (old != null) stopPlayer(old, false, true);
        AudioTrack track = null;
        Playback next = null;
        try {
            if (capture != null || locked() || path.isEmpty()) throw new IOException();
            File root = app.getNoBackupFilesDir().getCanonicalFile();
            File file = new File(path);
            if (!file.isAbsolute()) file = new File(root, path);
            file = file.getCanonicalFile();
            if (!file.getPath().startsWith(root.getPath() + File.separator) || !file.isFile()) throw new IOException();
            int min = AudioTrack.getMinBufferSize(16000, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
            track = new AudioTrack.Builder()
                            .setAudioAttributes(
                                    new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
                            .setAudioFormat(new AudioFormat.Builder()
                                                    .setSampleRate(16000)
                                                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                                                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                                                    .build())
                            .setTransferMode(AudioTrack.MODE_STREAM)
                            .setBufferSizeInBytes(Math.max(min, 12800))
                            .build();
            if (track.getState() != AudioTrack.STATE_INITIALIZED) throw new IOException();
            Playback p = new Playback(id, track, file);
            next = p;
            player = p;
            p.focus = focus(AudioAttributes.USAGE_MEDIA, () -> enqueue(() -> stopPlayer(p, false, true)));
            if (p.focus == null) throw new IOException();
            track.play();
            UI.post(Native::publishLatest);
            pump(p);
        } catch (IOException | RuntimeException e) {
            if (next != null)
                stopPlayer(next, false, false);
            else {
                if (track != null) quiet(track::release);
                send("PlayerStopped", id, json("ok", false));
            }
        }
    }

    private static void pump(Playback p) {
        if (player != p) return;
        try {
            if (p.offset == p.size && p.remaining > 0) {
                p.size = (int) Math.min(p.bytes.length, p.remaining);
                p.input.readFully(p.bytes, 0, p.size);
                p.offset = 0;
                p.remaining -= p.size;
            }
            if (p.offset < p.size) {
                int n = p.track.write(p.bytes, p.offset, p.size - p.offset, AudioTrack.WRITE_NON_BLOCKING);
                if (n < 0 || n % 2 != 0 || n > p.size - p.offset) throw new IOException();
                p.offset += n;
                p.written += n / 2;
            }
            long head = Integer.toUnsignedLong(p.track.getPlaybackHeadPosition());
            if (p.remaining == 0 && p.offset == p.size && head >= p.written) {
                stopPlayer(p, true, true);
                return;
            }
            long now = SystemClock.elapsedRealtime();
            if (head != p.head)
                p.progress = now;
            else if (now - p.progress > 2000)
                throw new IOException();
            p.head = head;
            work.postDelayed(() -> pump(p), 10);
        } catch (IOException | RuntimeException e) {
            stopPlayer(p, false, false);
        }
    }

    private static void stopPlayer(Playback p, boolean drained, boolean ok) {
        if (player != p) return;
        player = null;
        try {
            if (!drained) {
                p.track.pause();
                p.track.flush();
            }
            p.track.stop();
        } catch (RuntimeException e) {
            ok = false;
        }
        quiet(p.track::release);
        try {
            p.input.close();
        } catch (IOException ignored) {
        }
        abandon(p.focus);
        send("PlayerStopped", p.id, json("ok", ok));
    }

    private static AudioFocusRequest focus(int usage, Runnable lost) {
        AudioFocusRequest request = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                                            .setAudioAttributes(new AudioAttributes.Builder().setUsage(usage).build())
                                            .setWillPauseWhenDucked(true)
                                            .setOnAudioFocusChangeListener(
                                                    change
                                                    -> {
                                                        if (change < 0) lost.run();
                                                    },
                                                    UI)
                                            .build();
        return audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED ? request : null;
    }

    private static void abandon(AudioFocusRequest focus) {
        if (focus != null) quiet(() -> audio.abandonAudioFocusRequest(focus));
    }

    static JSONObject json(Object... fields) {
        JSONObject result = new JSONObject();
        try {
            for (int i = 0; i < fields.length; i += 2) result.put((String) fields[i], fields[i + 1]);
        } catch (JSONException e) {
            throw new IllegalArgumentException(e);
        }
        return result;
    }

    private static void quiet(Runnable... actions) {
        for (Runnable action : actions) try {
                action.run();
            } catch (RuntimeException ignored) {
            }
    }
}
