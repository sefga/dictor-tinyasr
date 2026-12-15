package app.dictor.local;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import org.json.JSONObject;

public final class MainActivity extends Activity {
    private static final int REQ_MIC = 41, REQ_OVERLAY = 42, REQ_NOTIF = 43;
    private static final int NONE = 0, TRIAL = 1, ENABLE_BUBBLE = 2, SCREEN = 3;
    private static final String ACTION_START_SCREEN = "app.dictor.local.START_SCREEN";
    private static final String EXTRA_PRIVATE = "privateMode", EXTRA_LANG = "lang";

    private Panel panel;
    private LinearLayout onboardingBox;
    private ScrollView introductionScroll;
    private TextView permHintView, modelBannerView;
    private Button tryButton, enableButton, settingsButton, retryPrepareButton;
    private boolean micNeedsSettings, notifAsked, resumed, secure, restoring, bubbleStarting;
    private boolean overlayRequest, settingsHint, onboardingRequested, bubbleSaveRequested;
    private int pendingMic, resumeMicAction;
    private boolean pendingPrivate;
    private String pendingLang = "ru";
    private final Native.StateListener listener = this::render;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Native.init(this);
        micNeedsSettings = getSharedPreferences("dictor_ui", MODE_PRIVATE).getBoolean("mic_needs_settings", false);
        if (saved != null) {
            pendingMic = saved.getInt("pendingMic");
            resumeMicAction = saved.getInt("resumeMicAction");
            pendingPrivate = saved.getBoolean("pendingPrivate");
            pendingLang = saved.getString("pendingLang", "ru");
            notifAsked = saved.getBoolean("notifAsked");
            overlayRequest = saved.getBoolean("overlayRequest");
            bubbleStarting = saved.getBoolean("bubbleStarting");
            onboardingRequested = saved.getBoolean("onboardingRequested");
            bubbleSaveRequested = saved.getBoolean("bubbleSaveRequested");
        }

        LinearLayout root = column();
        int pad = dp(12);
        root.setPadding(pad, pad, pad, pad);
        LinearLayout introduction = column();
        introductionScroll = new ScrollView(this);
        introductionScroll.addView(introduction);
        root.addView(introductionScroll, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 0.3f));
        onboardingBox = column();
        onboardingBox.addView(text("Dictor распознаёт речь прямо на телефоне, без сети и регистрации.\n"
                        + "Последние 10 обычных фраз сохраняются локально: одиннадцатая заменяет самую старую вместе с "
                        + "её звуком (если резерв звука включён).\n"
                        + "Проба — приватная: внутри Dictor, без плавающей кнопки и без автокопирования; после выхода "
                        + "текст пробы исчезнет.",
                16));
        tryButton = button(
                "Попробовать", "Попробовать диктовку внутри приложения. Нужен только микрофон", this::startTrial);
        enableButton = button("Включить кнопку",
                "Включить плавающую кнопку поверх приложений и запасное управление в уведомлении", this::ensureBubble);
        onboardingBox.addView(tryButton);
        onboardingBox.addView(enableButton);
        onboardingBox.addView(button("Память", "Открыть память: последние фразы и черновик", () -> {
            finishOnboarding();
            panel.showMemory();
        }));
        introduction.addView(onboardingBox);

        permHintView = text("", 14);
        permHintView.setContentDescription("Пояснение о правах и потерянных функциях при отказе");
        introduction.addView(permHintView);
        settingsButton = button("Открыть настройки телефона", "Открыть настройки приложения для постоянного разрешения",
                this::openAppSettings);
        introduction.addView(settingsButton);
        modelBannerView = text("", 15);
        modelBannerView.setContentDescription("Ошибка модели и рекомендация обновления пакета");
        introduction.addView(modelBannerView);
        retryPrepareButton = button("Повторить подготовку модели", "Повторно подготовить модель без сброса данных",
                () -> Native.send("Prepare", "", null));
        introduction.addView(retryPrepareButton);

        panel = new Panel(this);
        panel.setHost(new Panel.Host() {
            @Override
            public void onSecureNeeded(boolean need) {
                setSecure(need);
            }

            @Override
            public void onBubbleToggle(boolean on) {
                if (on)
                    ensureBubble();
                else {
                    restoring = true;
                    bubbleStarting = false;
                    stopService(new Intent(MainActivity.this, BubbleService.class));
                }
            }

            @Override
            public void onMicPermissionNeeded(boolean privateMode, String lang) {
                handleRecorderAction(new Intent(ACTION_START_SCREEN)
                        .putExtra(EXTRA_PRIVATE, privateMode).putExtra(EXTRA_LANG, lang));
            }

            @Override
            public void onHide() {
                finish();
            }
        });
        root.addView(panel, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 0.7f));
        setContentView(root);
        panel.refresh();
        render(Native.getLastState());
    }

    @Override
    protected void onStart() {
        super.onStart();
        Native.addListener(listener);
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        setSecure(panel.isSecureNeeded());
        Native.setActivityVisible(true);
        panel.refresh();
        render(Native.getLastState());
        resumeMicRequest();
    }

    @Override
    protected void onStop() {
        resumed = false;
        Native.removeListener(listener);
        boolean changing = isChangingConfigurations();
        Native.leaveScreen(changing);
        if (!changing) {
            panel.clearSensitiveLocal();
        }
        super.onStop();
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putInt("pendingMic", pendingMic);
        out.putInt("resumeMicAction", resumeMicAction);
        out.putBoolean("pendingPrivate", pendingPrivate);
        out.putString("pendingLang", pendingLang);
        out.putBoolean("notifAsked", notifAsked);
        out.putBoolean("overlayRequest", overlayRequest);
        out.putBoolean("bubbleStarting", bubbleStarting);
        out.putBoolean("onboardingRequested", onboardingRequested);
        out.putBoolean("bubbleSaveRequested", bubbleSaveRequested);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        boolean granted = results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED;
        Native.refreshCapabilities();
        if (code == REQ_MIC) {
            int action = pendingMic;
            pendingMic = NONE;
            micNeedsSettings = !granted && results.length > 0
                    && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO);
            getSharedPreferences("dictor_ui", MODE_PRIVATE).edit()
                    .putBoolean("mic_needs_settings", micNeedsSettings).apply();
            if (!granted) {
                hint("Без микрофона проба и диктовка недоступны. Кнопку поверх окон включить тоже нельзя — для записи "
                                + "нужен микрофон. Память при этом открывается.",
                        micNeedsSettings);
            } else {
                resumeMicAction = action;
                resumeMicRequest();
            }
        } else if (code == REQ_NOTIF) {
            ensureOverlay();
        }
        render(Native.getLastState());
    }

    // Only the panel in this activity sends a recorder action. The exported launcher
    // does not process microphone actions from incoming intents.
    private void handleRecorderAction(Intent intent) {
        if (!ACTION_START_SCREEN.equals(intent.getAction()) || pendingMic != NONE || resumeMicAction != NONE) return;
        pendingPrivate = intent.getBooleanExtra(EXTRA_PRIVATE, false);
        pendingLang = intent.getStringExtra(EXTRA_LANG);
        if (Native.hasMicPermission(this))
            panel.startFromScreen(pendingPrivate, pendingLang);
        else
            requestMicOnce(SCREEN);
    }

    private void resumeMicRequest() {
        if (!resumed || resumeMicAction == NONE) return;
        int action = resumeMicAction;
        resumeMicAction = NONE;
        if (!Native.hasMicPermission(this)) {
            hint("Разрешите доступ к микрофону, чтобы начать диктовку.", micNeedsSettings);
            return;
        }
        hint("", false);
        switch (action) {
            case SCREEN -> panel.startFromScreen(pendingPrivate, pendingLang);
            case TRIAL -> startTrial();
            case ENABLE_BUBBLE -> ensureBubble();
        }
    }

    private void startTrial() {
        if (!Native.hasMicPermission(this)) {
            requestMicOnce(TRIAL);
            return;
        }
        hint("", false);
        finishOnboarding();
        panel.startPrivateTrial();
    }

    private void requestMicOnce(int action) {
        if (pendingMic != NONE || resumeMicAction != NONE) return;
        if (micNeedsSettings && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO)) {
            hint("Микрофон запрещён. Включите его в настройках телефона — кнопка ниже открывает их напрямую.", true);
            return;
        }
        pendingMic = action;
        requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQ_MIC);
    }

    private void ensureBubble() {
        restoring = true;
        if (BubbleService.isRunning() || bubbleStarting || overlayRequest) return;
        if (!Native.hasMicPermission(this)) {
            requestMicOnce(ENABLE_BUBBLE);
        } else if (Build.VERSION.SDK_INT >= 33 && !Native.hasNotifPermission(this) && !notifAsked) {
            notifAsked = true;
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, REQ_NOTIF);
        } else
            ensureOverlay();
    }

    private void ensureOverlay() {
        if (Native.hasOverlayPermission(this)) {
            startBubbleService(true);
            return;
        }
        hint("Нужен показ поверх приложений для плавающей кнопки и запасное управление записью в уведомлении. После "
                        + "системных настроек Dictor проверит право и включит доступный вариант.",
                false);
        overlayRequest = true;
        try {
            startActivityForResult(
                    new Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:" + getPackageName())),
                    REQ_OVERLAY);
        } catch (RuntimeException e) {
            overlayRequest = false;
            hint("Не удалось открыть настройки поверх окон. Откройте Dictor из списка приложений и нажмите «Включить "
                            + "кнопку» ещё раз.",
                    true);
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code != REQ_OVERLAY) return;
        overlayRequest = false;
        Native.refreshCapabilities();
        if (Native.hasOverlayPermission(this))
            startBubbleService(true);
        else
            hint("Показ поверх окон не разрешён. Плавающая кнопка недоступна, но диктовка с этого экрана и память "
                            + "работают.",
                    true);
        render(Native.getLastState());
    }

    private void startBubbleService(boolean explicit) {
        restoring = true;
        if (explicit) bubbleStarting = true;
        try {
            startForegroundService(new Intent(this, BubbleService.class));
            if (explicit)
                panel.postDelayed(() -> {
                    if (!bubbleStarting || isDestroyed()) return;
                    bubbleStarting = false;
                    hint("Системе не удалось показать кнопку сейчас. Диктовка с видимого экрана Dictor по-прежнему "
                                    + "доступна. Повторите «Включить кнопку» позже.",
                            true);
                    render(Native.getLastState());
                }, 2000);
        } catch (RuntimeException e) {
            bubbleStarting = false;
            hint("Системе не удалось показать кнопку сейчас. Диктовка с видимого экрана Dictor по-прежнему доступна. "
                            + "Повторите «Включить кнопку» позже.",
                    true);
        }
    }

    private void openAppSettings() {
        try {
            startActivity(
                    new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + getPackageName())));
        } catch (RuntimeException ignored) {
        }
    }

    private void setSecure(boolean need) {
        if (secure == need || !resumed && !need) return;
        secure = need;
        if (need)
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        else
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    private void finishOnboarding() {
        JSONObject state = Native.getLastState();
        JSONObject settings = state == null ? null : state.optJSONObject("settings");
        if (settings == null || !settings.optBoolean("onboardingDone")) {
            onboardingRequested = true;
            Native.send("Settings", "", Native.json("onboardingDone", true));
        }
    }

    private void render(JSONObject state) {
        JSONObject settings = state == null ? null : state.optJSONObject("settings");
        boolean running = BubbleService.isRunning(), busy = Native.busy(state);
        if (running && bubbleStarting) {
            bubbleStarting = false;
            onboardingRequested = true;
            bubbleSaveRequested = true;
            Native.send("Settings", "", Native.json("onboardingDone", true, "bubbleEnabled", true));
            hint(Native.hasNotifPermission(this)
                            ? ""
                            : "Без уведомлений прямая запись недоступна. Записывайте с видимого экрана Dictor.",
                    false);
        }
        if ((onboardingRequested || bubbleSaveRequested) && settings != null && !state.optBoolean("pending")) {
            JSONObject changes = Native.json();
            if (onboardingRequested && !settings.optBoolean("onboardingDone"))
                changes = Native.json("onboardingDone", true);
            if (bubbleSaveRequested && !settings.optBoolean("bubbleEnabled")) {
                changes = changes.length() == 0 ? Native.json("bubbleEnabled", true)
                                                : Native.json("onboardingDone", true, "bubbleEnabled", true);
            }
            onboardingRequested = bubbleSaveRequested = false;
            if (changes.length() > 0) Native.send("Settings", "", changes);
        }
        if (resumed && !restoring && !running && !overlayRequest && settings != null
                && settings.optBoolean("bubbleEnabled") && Native.hasMicPermission(this)
                && Native.hasOverlayPermission(this))
            startBubbleService(false);
        boolean canShowIntroduction = !busy && !Panel.isResult(state);
        onboardingBox.setVisibility(canShowIntroduction && (settings == null || !settings.optBoolean("onboardingDone"))
                && !onboardingRequested ? View.VISIBLE : View.GONE);
        tryButton.setEnabled(state != null);
        enableButton.setText(running ? "Кнопка включена — открыть Dictor снова не нужно" : "Включить кнопку");
        enableButton.setEnabled(!running && !bubbleStarting && !overlayRequest);
        permHintView.setVisibility(canShowIntroduction && permHintView.length() > 0 ? View.VISIBLE : View.GONE);
        settingsButton.setVisibility(
                canShowIntroduction && (settingsHint || !Native.hasMicPermission(this) && micNeedsSettings)
                        ? View.VISIBLE : View.GONE);
        boolean modelError = canShowIntroduction && state != null && "Error".equals(state.optString("modelState"));
        modelBannerView.setVisibility(modelError ? View.VISIBLE : View.GONE);
        retryPrepareButton.setVisibility(modelError ? View.VISIBLE : View.GONE);
        if (modelError) {
            String message = state.optString("modelError");
            modelBannerView.setText("Модель не загрузилась" + (message.isEmpty() ? "" : ": " + message)
                    + (". Запись недоступна, но память открывается ниже. Установите исправный пакет поверх этого — "
                            + "данные, история и настройки сохранятся."));
        }
        updateIntroductionVisibility();
    }

    private void hint(String text, boolean showSettings) {
        settingsHint = showSettings;
        permHintView.setText(text);
        if (panel != null) render(Native.getLastState());
    }

    private void updateIntroductionVisibility() {
        boolean visible = onboardingBox.getVisibility() == View.VISIBLE || permHintView.getVisibility() == View.VISIBLE
                || settingsButton.getVisibility() == View.VISIBLE || modelBannerView.getVisibility() == View.VISIBLE;
        introductionScroll.setVisibility(visible ? View.VISIBLE : View.GONE);
    }

    private LinearLayout column() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    private TextView text(String value, int sp) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(sp);
        view.setTextColor(0xFF111111);
        int pad = dp(6);
        view.setPadding(pad, pad, pad, pad);
        return view;
    }

    private Button button(String label, String description, Runnable action) {
        Button button = new Button(this);
        button.setText(label);
        button.setContentDescription(description);
        button.setOnClickListener(view -> action.run());
        button.setTextSize(16);
        button.setAllCaps(false);
        button.setMinHeight(dp(48));
        button.setMinWidth(dp(48));
        return button;
    }

    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }
}
