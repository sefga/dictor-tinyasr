package app.dictor.local;

import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Общая программная панель Dictor: одна реализация для плавающей кнопки (BubbleService) и видимого
 * экрана (MainActivity). Вся логика состояний, памяти и настроек — в Rust; здесь только отображение
 * снимка Native и отправка команд kind/id/payload.
 *
 * <p>Доступность (FR-12): цели не меньше 48 dp, у каждой кнопки есть contentDescription, текст не
 * помечается как live-region (TalkBack сам не читает содержимое), всё доступно без удержания и
 * перетаскивания. Стоп/Отмена в записи стоят вне ScrollView и видны без прокрутки.
 */
public class Panel extends LinearLayout {
    /** Хост решает платформенные вещи: secure-окно и включение кнопки. */
    public interface Host {
        default void onSecureNeeded(boolean need) {}

        default void onBubbleToggle(boolean on) {}
        default void onHide() {}
        default void onMicPermissionNeeded(boolean privateMode, String lang) {}
    }

    private static final int BG = 0xF2FFFFFF;
    private static final int TEXT = 0xFF111111;
    private static final int MUTED = 0xFF555555;
    private static final int DANGER = 0xFFB3261E;

    private final int dp48;

    private Host host = new Host() {};
    private boolean floating, compact;
    private Native.Gesture gesture;
    private Runnable confirmed;
    private final LinearLayout head, idleRow, confirmBox;
    private final ScrollView memoryScroll, settingsScroll, idleScroll;
    private final TextView confirmText;
    private final Button openRecorder;
    private int availableWidth, availableHeight;
    private String requestedDraftId = "";
    private String memoryRetryKind = "refresh", memoryRetryId = "";
    private boolean memoryMutationRequested;
    private Boolean requestedPrivateOnce;
    private View confirmationPrevious;
    private boolean draftDeferred; // «Позже» для черновика: скрыть, но не трогать данные
    private String openedShownId = ""; // локально показанный Open, чтобы закрыть без команды Rust
    private String lastMemSig = "";
    private JSONObject last;
    private int micPointerId = -1;

    private final TextView statusView;
    private final Button dragHandle;
    private final Button langRu, langEn;
    private final LinearLayout idleBox, recBox, resultBox, memBox, setBox;
    private final Button micButton, privateButton, idleMemoryButton, idleSettingsButton;
    private final TextView idleHint;
    private final TextView timerView, warnView, previewView;
    private final Button stopButton, cancelButton, hideButton, modelActionButton;
    private final LinearLayout memoryFooter;
    private final ScrollView resultScroll, previewScroll, confirmationScroll;
    private final TextView resultTextView, saveStatusView, copyStatusView, resultMsgView;
    private final Button copyButton, retrySaveButton, dismissButton, deleteResultButton;
    private final TextView resultWarnView;
    private boolean syncingSettings;
    private final TextView memInfoView, memErrorView, draftHintView;
    private final LinearLayout draftBox, openedBox, memItemsBox, oldAudioBox;
    private final TextView draftTextView, openedTextView;
    private final Button draftSaveButton, draftDeleteButton, draftLaterButton, draftPlayButton, draftOpenButton;
    private final Button openedCopyButton, openedPlayButton;
    private final Button clearMemoryButton, deleteOldAudioButton, memBackButton, openedDeleteButton;
    private final Button retryMemoryButton, retryCheckpointButton;
    private final Button sideLeftButton, sideRightButton;
    private final SeekBar sizeBar, alphaBar;
    private final TextView sizeValueView, alphaValueView, autoCopyWarnView;
    private final CheckBox vibrateBox, autoCopyBox, backupBox, bubbleBox;
    private final Button setBackButton;

    private final Native.StateListener listener = this::render;

    public Panel(Context ctx) {
        super(ctx);
        dp48 = dp(48);
        setOrientation(VERTICAL);
        setBackground(round(BG, 16));
        int pad = dp(12);
        setPadding(pad, pad, pad, pad);
        setMinimumWidth(dp(300));

        // --- Шапка: статус, ручка перемещения (только плавающий режим), язык.
        head = row();
        statusView = text("", 16, TEXT);
        statusView.setContentDescription("Состояние Dictor");
        head.addView(statusView, new LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        dragHandle = btn("⋮⋮ Переместить", "Зона перемещения плавающей кнопки. Перетаскивание не начинает запись");
        dragHandle.setVisibility(GONE);
        head.addView(dragHandle);
        langRu = btn("RU", "Русский язык распознавания");
        langEn = btn("EN", "Английский язык распознавания");
        head.addView(langRu);
        head.addView(langEn);
        addView(head);

        // --- Покой.
        idleBox = box();
        micButton = btn("Микрофон",
                "Начать диктовку. В плавающем режиме удерживайте или нажмите дважды; на экране — явный старт и стоп");
        micButton.setTextSize(20);
        micButton.setMinHeight(dp(64));
        idleBox.addView(micButton);
        idleRow = row();
        idleMemoryButton = btn("Память", "Открыть память: последние фразы и черновик");
        idleSettingsButton = btn("Настройки", "Открыть настройки и меню");
        idleRow.addView(idleMemoryButton, new LayoutParams(0, dp48, 1f));
        idleRow.addView(idleSettingsButton, new LayoutParams(0, dp48, 1f));
        idleBox.addView(idleRow);
        privateButton = btn("Приватно один раз", "Разовая приватная диктовка без сохранения, звука и автокопирования");
        idleBox.addView(privateButton);
        idleHint = text("", 14, MUTED);
        idleHint.setContentDescription("Подсказка о готовности модели и правах");
        idleBox.addView(idleHint);
        modelActionButton = btn("Повторить", "Управление подготовкой модели");
        idleBox.addView(modelActionButton);
        openRecorder = btn("Открыть Dictor", "Открыть видимый экран диктовки");
        idleBox.addView(openRecorder);
        openRecorder.setVisibility(GONE);
        idleScroll = scrollBox();
        idleScroll.addView(idleBox);
        addView(idleScroll);

        // --- Запись: текст прокручивается отдельно, Стоп/Отмена всегда видны.
        recBox = box();
        timerView = text("00:00", 22, TEXT);
        timerView.setContentDescription("Таймер записи");
        recBox.addView(timerView);
        warnView = text("", 15, DANGER);
        warnView.setVisibility(GONE);
        warnView.setContentDescription("Предупреждение о приближении лимита записи");

        previewScroll = scrollBox();
        previewView = text("", 17, TEXT);
        previewView.setContentDescription("Предпросмотр распознанного текста");
        LinearLayout previewBody = box();
        previewBody.addView(warnView);
        previewBody.addView(previewView);
        previewScroll.addView(previewBody);
        stopButton = btn("Стоп", "Остановить запись");
        cancelButton = btn("Отмена", "Отменить диктовку и удалить текущие текст и звук");
        LinearLayout recRow = row();
        recRow.setMinimumWidth(dp(144));
        recRow.addView(stopButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        recRow.addView(cancelButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        hideButton = btn("Скрыть", "Прервать запись и скрыть панель");
        recRow.addView(hideButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        recBox.addView(recRow);
        retryCheckpointButton = btn("Повторить сохранение черновика", "Повторить сохранение текущего черновика");
        recBox.addView(retryCheckpointButton);
        recBox.addView(previewScroll, new LayoutParams(LayoutParams.MATCH_PARENT, dp(140)));
        addView(recBox);

        // --- Результат: статусы сохранения и копирования раздельно.
        resultBox = box();
        resultScroll = scrollBox();
        LinearLayout resultBody = box();
        resultTextView = text("", 17, TEXT);
        resultTextView.setContentDescription("Результат диктовки");
        resultBody.addView(resultTextView);
        resultScroll.addView(resultBody);
        resultBox.addView(resultScroll, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(150)));
        saveStatusView = text("", 15, TEXT);
        copyStatusView = text("", 15, TEXT);
        resultMsgView = text("", 14, MUTED);
        resultWarnView = text("", 14, DANGER);
        resultWarnView.setVisibility(GONE);
        TextView resultHintView = text("Удерживайте поле и выберите «Вставить»", 14, MUTED);
        resultHintView.setContentDescription("Подсказка вставки в поле другого приложения");
        resultBody.addView(saveStatusView);
        resultBody.addView(copyStatusView);
        resultBody.addView(resultHintView);
        resultBody.addView(resultMsgView);
        resultBody.addView(resultWarnView);
        copyButton = btn("Копировать", "Скопировать результат в системный буфер. Вставку выполняет человек");
        retrySaveButton = btn("Повторить сохранение", "Повторить сохранение того же результата без автокопирования");
        dismissButton = btn("Закрыть", "Закрыть результат и вернуться в покой");
        deleteResultButton = btn("Удалить", "Удалить зафиксированный результат из памяти");
        LinearLayout resultActions = row();
        resultActions.addView(copyButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        resultActions.addView(dismissButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        resultActions.addView(deleteResultButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        resultBox.addView(resultActions);
        resultBox.addView(retrySaveButton);
        addView(resultBox);

        // --- Память.
        memBox = box();
        memBox.addView(text("Память", 19, TEXT));
        memInfoView = text("", 14, MUTED);
        memBox.addView(memInfoView);
        memErrorView = text("", 14, DANGER);
        memErrorView.setVisibility(GONE);
        memBox.addView(memErrorView);
        retryMemoryButton = btn("Повторить операцию", "Повторить неудачную операцию с памятью");
        memBox.addView(retryMemoryButton);
        draftBox = box();
        draftBox.addView(text("Не завершено", 16, TEXT));
        draftHintView = text("Восстанавливать нечего", 14, MUTED);
        draftBox.addView(draftHintView);
        draftTextView = text("", 15, TEXT);
        ScrollView draftScroll = scrollBox();
        draftScroll.addView(draftTextView);
        draftBox.addView(draftScroll, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(90)));
        draftSaveButton = btn("Сохранить как фразу", "Сохранить черновик как обычную фразу");
        draftOpenButton = btn("Открыть черновик полностью", "Показать полный текст черновика");
        draftPlayButton = btn("Слушать звук черновика", "Прослушать звук черновика, даже если текста ещё нет");
        draftDeleteButton = btn("Удалить черновик", "Удалить черновик без изменения памяти и буфера");
        draftLaterButton = btn("Позже", "Отложить выбор по черновику и сохранить его");
        draftBox.addView(draftOpenButton);
        draftBox.addView(draftSaveButton);
        draftBox.addView(draftPlayButton);

        draftBox.addView(draftLaterButton);
        memBox.addView(draftBox);
        openedBox = box();
        openedBox.addView(text("Фраза", 16, TEXT));
        ScrollView openedScroll = scrollBox();
        openedTextView = text("", 15, TEXT);
        openedScroll.addView(openedTextView);
        openedBox.addView(openedScroll, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(110)));
        openedCopyButton = btn("Копировать фразу", "Скопировать открытую фразу в системный буфер");
        openedPlayButton = btn("Слушать", "Прослушать звук открытой фразы");

        openedBox.addView(openedPlayButton);
        memBox.addView(openedBox);
        oldAudioBox = box();
        oldAudioBox.addView(
                text("Резерв звука выключен. Прежний звук можно удалить отдельно, текст фраз сохранится.", 14, MUTED));
        deleteOldAudioButton = btn("Удалить прежний звук", "Удалить прежние звуковые записи, сохранив текст фраз");
        oldAudioBox.addView(deleteOldAudioButton);
        memBox.addView(oldAudioBox);
        memItemsBox = box();
        memBox.addView(memItemsBox);
        clearMemoryButton = btn("Очистить всю память", "Удалить все фразы, черновик и звук после подтверждения");
        memBackButton = btn("Назад", "Закрыть память и вернуться");
        memoryFooter = row();
        draftDeleteButton.setText("Удалить");
        openedCopyButton.setText("Копировать");
        openedDeleteButton = btn("Удалить", "Удалить открытую фразу и её звук");
        memoryFooter.addView(openedCopyButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        memoryFooter.addView(openedDeleteButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        memoryFooter.addView(draftDeleteButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        clearMemoryButton.setText("Очистить");
        memoryFooter.addView(clearMemoryButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        memoryFooter.addView(memBackButton, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        memoryScroll = scrollBox();
        memoryScroll.addView(memBox);
        addView(memoryScroll, new LayoutParams(LayoutParams.MATCH_PARENT, dp(300)));
        addView(memoryFooter);

        // --- Настройки.
        setBox = box();
        setBox.addView(text("Настройки", 19, TEXT));
        setBox.addView(text("Сторона кнопки (без перетаскивания):", 14, MUTED));
        LinearLayout sideRow = row();
        sideLeftButton = btn("Слева", "Привязать кнопку к левому краю");
        sideRightButton = btn("Справа", "Привязать кнопку к правому краю");
        sideRow.addView(sideLeftButton, new LayoutParams(0, dp48, 1f));
        sideRow.addView(sideRightButton, new LayoutParams(0, dp48, 1f));
        setBox.addView(sideRow);
        sizeValueView = text("Размер кнопки", 14, MUTED);
        sizeBar = seek(70, 150); // Rust Settings.size — масштаб 0.7..1.5, ползунок в процентах
        alphaValueView = text("Прозрачность покоя", 14, MUTED);
        alphaBar = seek(25, 100); // Rust Settings.alpha — доля 0.25..1.0
        setBox.addView(sizeValueView);
        setBox.addView(sizeBar);
        setBox.addView(alphaValueView);
        setBox.addView(alphaBar);
        vibrateBox = check("Вибрация при старте записи", "Вибрация только после фактического начала захвата");
        autoCopyBox = check("Автокопировать после стопа",
                "Автоматически копировать только сохранённый обычный результат явной остановки");
        autoCopyWarnView = text("ВНИМАНИЕ: автокопирование перезапишет системный буфер. Текст могут видеть приложения "
                        + "с доступом к буферу; внешние копии не контролируются Dictor.",
                14, DANGER);
        autoCopyWarnView.setVisibility(GONE);
        backupBox = check("Резерв звука (до 10 фраз и черновик)",
                "Сохранять звук фраз на устройстве для прослушивания. Без него звук не пишется на диск");
        bubbleBox = check("Плавающая кнопка поверх приложений",
                "Показывать плавающую кнопку и запасное управление записью в уведомлении");
        setBox.addView(vibrateBox);
        setBox.addView(autoCopyBox);
        setBox.addView(autoCopyWarnView);
        setBox.addView(backupBox);
        setBox.addView(bubbleBox);
        setBackButton = btn("Назад", "Закрыть настройки и вернуться");
        setBox.addView(setBackButton);
        settingsScroll = scrollBox();
        settingsScroll.addView(setBox);
        addView(settingsScroll, new LayoutParams(LayoutParams.MATCH_PARENT, dp(320)));
        confirmBox = box();
        confirmText = text("", 15, TEXT);
        confirmationScroll = scrollBox();
        confirmationScroll.addView(confirmText);
        confirmBox.addView(confirmationScroll, new LayoutParams(LayoutParams.MATCH_PARENT, dp(120)));
        LinearLayout decisions = row();
        Button proceed = btn("Продолжить", "Подтвердить действие");
        Button cancel = btn("Отмена", "Закрыть подтверждение");
        decisions.addView(proceed, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        decisions.addView(cancel, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f));
        confirmBox.addView(decisions);
        addView(confirmBox, 1);
        proceed.setOnClickListener(v -> {
            Runnable action = confirmed;
            closeConfirmation();
            if (action != null) action.run();
        });
        cancel.setOnClickListener(v -> closeConfirmation());
        hideSubViews();

        wire();
        showOnly(idleBox);
        JSONObject cur = Native.getLastState();
        if (cur != null) render(cur);
    }

    // ---------- публичная настройка под хост ----------

    public void setHost(Host h) {
        if (h != null) host = h;
    }

    /** Плавающий режим: видна отдельная ручка перемещения, включаются жесты удержания. */
    public void setFloating(boolean on) {
        floating = on;
        dragHandle.setVisibility(on ? VISIBLE : GONE);
        notifySecure();
    }

    public boolean isFloating() { return floating; }

    public Button getDragHandle() { return dragHandle; }

    public void setPrivateOnce(boolean on) {
        requestedPrivateOnce = on;
        send("PrivateOnce", "", Native.json("privateMode", on));
    }

    public boolean isPrivateOnce() {
        return requestedPrivateOnce != null ? requestedPrivateOnce
                : last != null && last.optBoolean("privateOnce", false);
    }

    /** Очистка локальных копий чувствительного текста (выход из приватного режима). */
    public void clearSensitiveLocal() {
        confirmed = null;
        confirmationPrevious = null;
        confirmBox.setVisibility(GONE);
        previewView.setText("");
        resultTextView.setText("");
        draftTextView.setText("");
        openedTextView.setText("");
        confirmText.setText("");
        openedShownId = "";
        lastMemSig = "";
        requestedPrivateOnce = null;
        last = null;
    }

    public boolean isSecureNeeded() {
        if (isPrivateOnce()) return true;
        if (memoryScroll.getVisibility() == VISIBLE || confirmed != null) return true;
        JSONObject r = last == null ? null : last.optJSONObject("recording");
        if (r != null && r.optBoolean("privateMode")) return true;
        String st = stateName();
        return st.equals("Starting") || st.equals("Recording") || st.equals("Finishing") || st.equals("Result")
                || st.equals("Unsaved");
    }

    private void notifySecure() {
        try {
            host.onSecureNeeded(isSecureNeeded());
        } catch (Exception ignored) {
        }
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        Native.addListener(listener);
        refresh();
    }

    @Override
    protected void onDetachedFromWindow() {
        Native.removeListener(listener);
        super.onDetachedFromWindow();
    }

    private boolean micTouch(MotionEvent event) {
        if (!floating) return false;
        if (compact && gesture == null && !Native.screenHint().isEmpty()) return false;
        int pointer = event.getPointerId(event.getActionIndex());
        long time = event.getEventTime();
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                micPointerId = pointer;
                micDown(time);
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                if (pointer == micPointerId) endGesture("Up", time);
                break;
            case MotionEvent.ACTION_CANCEL:
                endGesture("GestureLost", time);
                break;
            default:
                break;
        }
        return true;
    }

    private void endGesture(String kind, long time) {
        if (gesture != null) gesture.end(kind, time);
        gesture = null;
        micPointerId = -1;
    }

    public void startFromScreen() {
        if (!Native.hasMicPermission(getContext())) { host.onMicPermissionNeeded(isPrivateOnce(), currentLang()); return; }
        Native.down(false, Native.json("source", "screen"), null);
    }
    public void startFromScreen(boolean privateMode, String lang) {
        if (!Native.hasMicPermission(getContext())) { host.onMicPermissionNeeded(privateMode, lang); return; }
        if (lang != null && !lang.isEmpty() && !lang.equalsIgnoreCase(currentLang())) sendSettings(Native.json("lang", lang));
        setPrivateOnce(privateMode);
        Native.down(false, Native.json("source", "screen", "privateMode", privateMode), null);
    }
    public static boolean isResult(JSONObject state) { return state != null && ("Result".equals(state.optString("state")) || "Unsaved".equals(state.optString("state"))); }
    private String currentLang() {
        JSONObject settings = last == null ? null : last.optJSONObject("settings");
        return settings == null ? "ru" : settings.optString("lang", "ru");
    }
    public void setAvailableSize(int width, int height) {
        if (width == availableWidth && height == availableHeight) return;
        availableWidth = width; availableHeight = height;
        setMinimumWidth(Math.min(width, compact ? dp48 : dp(300)));
        resizeScroll(memoryScroll, Math.max(dp48, Math.min(dp(300), height - dp(200))));
        resizeScroll(settingsScroll, Math.max(dp48, height - dp(80)));
        resizeScroll(resultScroll, Math.max(dp48, Math.min(dp(150), height - dp(200))));
        resizeScroll(previewScroll, Math.max(dp48, Math.min(dp(140), height - dp(160))));
        resizeScroll(confirmationScroll, Math.max(dp48, Math.min(dp(120), height - dp(120))));
    }
    private void resizeScroll(ScrollView view, int height) {
        ViewGroup.LayoutParams params = view.getLayoutParams();
        if (params.height != height) { params.height = height; view.setLayoutParams(params); }
    }
    @Override protected void onMeasure(int widthSpec, int heightSpec) {
        int maxHeight = MeasureSpec.getSize(heightSpec);
        if (maxHeight > 0 && MeasureSpec.getMode(heightSpec) != MeasureSpec.UNSPECIFIED) {
            float scale = Math.max(1f, getResources().getConfiguration().fontScale);
            int reserved = dp((int) (120 + 70 * scale));
            resizeScroll(memoryScroll, Math.max(dp48, Math.min(dp(300), maxHeight - reserved)));
            resizeScroll(resultScroll, Math.max(dp48, Math.min(dp(150), maxHeight - reserved)));
            resizeScroll(previewScroll, Math.max(dp48, Math.min(dp(140), maxHeight - reserved)));
            resizeScroll(confirmationScroll, Math.max(dp48, Math.min(dp(120), maxHeight - dp((int)(70 * scale)))));
        }
        if (floating && availableWidth > 0) widthSpec = MeasureSpec.makeMeasureSpec(availableWidth, MeasureSpec.AT_MOST);
        if (floating && availableHeight > 0) heightSpec = MeasureSpec.makeMeasureSpec(availableHeight, MeasureSpec.AT_MOST);
        super.onMeasure(widthSpec, heightSpec);
    }
    public Button getMicButton() { return micButton; }
    public void micDown(long time) {
        if (!Native.hasMicPermission(getContext())) { host.onMicPermissionNeeded(isPrivateOnce(), currentLang()); return; }
        gesture = new Native.Gesture(time);
        Native.down(true, Native.json("source", "bubble", "privateMode", isPrivateOnce(), "tsMs", gesture.stamp(time)), gesture);
    }
    public void micUp(long time) { endGesture("Up", time); }
    public void gestureLost() { endGesture("GestureLost", SystemClock.uptimeMillis()); }
    public void interrupt() { Native.finish(sessionId(), "Interrupted"); }


    public void startPrivateTrial() {
        setPrivateOnce(true);
        Native.down(false, Native.json("source", "screen", "privateMode", true, "trial", true), null);
    }

    void setCompact(boolean on) {
        compact = on;
        int pad = on ? 0 : dp(12);
        setPadding(pad, pad, pad, pad);
        setMinimumWidth(availableWidth > 0 ? Math.min(availableWidth, on ? dp48 : dp(300)) : on ? dp48 : dp(300));
        if (on) hideSubViews();
        refresh();
    }

    public void showMemory() {
        if (isBusyRecording()) return;
        draftDeferred = false;
        lastMemSig = "";
        requestedDraftId = "";
        showOnly(memoryScroll);
        send("Memory", "", null);
        refresh();
    }

    public void showSettings() {
        if (isBusyRecording()) return;
        syncSettingsUI();
        showOnly(settingsScroll);
        notifySecure();
    }

    private void hideSubViews() {
        memoryScroll.setVisibility(GONE);
        memoryFooter.setVisibility(GONE);
        settingsScroll.setVisibility(GONE);
        confirmBox.setVisibility(GONE);
        confirmed = null;
    }

    public void closeSubViews() {
        hideSubViews();
        if (Native.getLastState() == null) {
            showOnly(idleBox);
            notifySecure();
        } else
            refresh();
    }

    public void refresh() { render(Native.getLastState()); }

    private void send(String kind, String id, JSONObject payload) {
        switch (kind) {
            case "SaveDraft": memoryRetryKind = "saveDraft"; memoryMutationRequested = true; break;
            case "Delete": memoryRetryKind = "delete"; memoryMutationRequested = true; break;
            case "Clear": memoryRetryKind = "clear"; memoryMutationRequested = true; break;
            case "AudioDelete": memoryRetryKind = "audioDelete"; memoryMutationRequested = true; break;
            case "Memory":
                if (!memoryMutationRequested) {
                    memoryRetryKind = "refresh";
                    memoryRetryId = "";
                }
                Native.send(kind, id, payload);
                return;
            default: Native.send(kind, id, payload); return;
        }
        memoryRetryId = id;
        Native.send(kind, id, payload);
    }

    public void sendSettings(JSONObject overrides) {
        JSONObject settings = last == null ? null : last.optJSONObject("settings");
        JSONObject changes = new JSONObject();
        java.util.Iterator<String> keys = overrides.keys();
        while (keys.hasNext()) {
            String key = keys.next(); Object value = overrides.opt(key), old = settings == null ? null : settings.opt(key);
            boolean equal = value instanceof Number && old instanceof Number ? Double.compare(((Number)value).doubleValue(), ((Number)old).doubleValue()) == 0 : value != null && value.equals(old);
            if (!equal) try { changes.put(key, value); } catch (org.json.JSONException ignored) {}
        }
        if (changes.length() > 0) send("Settings", "", changes);
    }

    public void persistPosition(String side, double relY) { sendSettings(Native.json("side", side, "relY", relY)); }

    private void wire() {
        micButton.setOnTouchListener((view, event) -> micTouch(event));
        micButton.setOnClickListener(v -> {
            if (!floating)
                startFromScreen();
            else if (compact && !Native.screenHint().isEmpty())
                Native.showRecorder();
            else {
                if (!Native.hasMicPermission(getContext())) { host.onMicPermissionNeeded(isPrivateOnce(), currentLang()); return; }
                long time = SystemClock.uptimeMillis();
                Native.Gesture tap = new Native.Gesture(time);
                Native.down(true, Native.json("source", "bubble", "privateMode", isPrivateOnce(), "tsMs", tap.stamp(time)),
                        tap);
                tap.end("Up", time);
            }
        });
        openRecorder.setOnClickListener(v -> Native.showRecorder());

        idleMemoryButton.setOnClickListener(v -> showMemory());
        idleSettingsButton.setOnClickListener(v -> showSettings());
        privateButton.setOnClickListener(v -> setPrivateOnce(!isPrivateOnce()));
        modelActionButton.setOnClickListener(v -> send("Preparing".equals(last == null ? "" : last.optString("modelState")) ? "Cancel" : "Prepare", "", null));
        langRu.setOnClickListener(v -> sendSettings(Native.json("lang", "ru")));
        langEn.setOnClickListener(v -> sendSettings(Native.json("lang", "en")));

        stopButton.setOnClickListener(v -> Native.finish(sessionId(), "Stop"));
        cancelButton.setOnClickListener(v -> {
            memoryRetryKind = "cancel";
            memoryRetryId = sessionId();
            memoryMutationRequested = true;
            Native.finish(sessionId(), "Cancel");
        });
        hideButton.setOnClickListener(v -> { Native.finish(sessionId(), "Hide"); host.onHide(); });

        copyButton.setOnClickListener(v -> {
            String id = sessionId();
            if (recordingPrivate())
                warnBeforeCopy(() -> doCopy(id));
            else
                doCopy(id);
        });
        retrySaveButton.setOnClickListener(v -> send("Retry", sessionId(), null));
        retryCheckpointButton.setOnClickListener(v -> send("Retry", sessionId(), null));
        retryMemoryButton.setOnClickListener(v -> send("Retry", memoryRetryId,
                Native.json("retryKind", memoryRetryKind)));
        dismissButton.setOnClickListener(v -> {
            if (stateName().equals("Unsaved")) {
                confirm("Закрыть несохранённый результат?",
                        "Результат не сохранён. Закрытие удалит доступный сейчас текст и звук сессии. Продолжить?",
                        this::doDismiss);
            } else {
                doDismiss();
            }
        });
        deleteResultButton.setOnClickListener(v -> {
            String id = sessionId();
            confirm("Удалить результат?", "Фраза будет удалена из памяти.", () -> send("Delete", id, null));
        });

        memBackButton.setOnClickListener(v -> {
            stopPlaying();
            openedShownId = "";
            closeSubViews();
        });
        setBackButton.setOnClickListener(v -> closeSubViews());
        clearMemoryButton.setOnClickListener(v -> confirmClearMemory());
        deleteOldAudioButton.setOnClickListener(v -> send("AudioDelete", "", null));
        draftSaveButton.setOnClickListener(v -> send("SaveDraft", draftId(), null));
        draftDeleteButton.setOnClickListener(v -> {
            String id = draftId();
            confirm("Удалить черновик?", "Черновик «Не завершено» будет удалён. Память и буфер не изменятся.",
                    () -> send("Delete", id, null));
        });
        draftLaterButton.setOnClickListener(v -> {
            draftDeferred = true;
            closeSubViews();
        });
        draftOpenButton.setOnClickListener(v -> {
            String id = draftId();
            if (!id.isEmpty()) {
                openedShownId = "";
                requestedDraftId = id;
                send("Open", id, null);
            }
        });
        draftPlayButton.setOnClickListener(v -> togglePlay(draftId()));
        openedCopyButton.setOnClickListener(v -> doCopy(openedShownId));
        openedDeleteButton.setOnClickListener(v -> {
            String id = openedShownId;
            confirm("Удалить фразу?", "Фраза и связанный звук будут удалены из памяти Dictor.", () -> send("Delete", id, null));
        });
        openedPlayButton.setOnClickListener(v -> togglePlay(openedShownId));

        sideLeftButton.setOnClickListener(v -> sendSettings(Native.json("side", "left")));
        sideRightButton.setOnClickListener(v -> sendSettings(Native.json("side", "right")));
        sizeBar.setOnSeekBarChangeListener(
                seekListener(() -> sendSettings(Native.json("size", (sizeBar.getProgress() + 70) / 100.0))));
        alphaBar.setContentDescription("Прозрачность покоя");
        sizeBar.setContentDescription("Размер кнопки");
        alphaBar.setOnSeekBarChangeListener(
                seekListener(() -> sendSettings(Native.json("alpha", (alphaBar.getProgress() + 25) / 100.0))));
        vibrateBox.setOnCheckedChangeListener((b, on) -> {
            if (!syncingSettings) sendSettings(Native.json("vibrate", on));
        });
        autoCopyBox.setOnCheckedChangeListener((b, on) -> {
            autoCopyWarnView.setVisibility(on ? VISIBLE : GONE);
            if (!syncingSettings) sendSettings(Native.json("autoCopy", on));
        });
        backupBox.setOnCheckedChangeListener((b, on) -> {
            if (!syncingSettings) sendSettings(Native.json("backupAudio", on));
        });
        bubbleBox.setOnCheckedChangeListener((b, on) -> {
            if (syncingSettings) return;
            if (!on) sendSettings(Native.json("bubbleEnabled", false));
            host.onBubbleToggle(on);
        });
    }

    private void doCopy(String id) {
        if (!id.isEmpty()) send("Copy", id, null);
    }

    private void doDismiss() {
        send("DismissResult", sessionId(), Native.json("force", stateName().equals("Unsaved")));
        if (recordingPrivate()) clearSensitiveLocal();
        hideSubViews();
        showOnly(idleBox);
    }

    private void togglePlay(String id) {
        if (!id.isEmpty()) send(Native.playingId().equals(id) ? "PlayerStopped" : "Play", id, null);
    }

    private void stopPlaying() {
        String id = Native.playingId();
        if (!id.isEmpty()) send("PlayerStopped", id, null);
    }

    private void confirmClearMemory() {
        JSONObject m = last == null ? null : last.optJSONObject("memory");
        if (m == null) return;
        JSONArray items = m.optJSONArray("items");
        int count = items == null ? 0 : items.length();
        long bytes = m.optLong("totalAudioBytes", 0);
        boolean hasDraft = m.has("draft") && !m.isNull("draft");
        String msg = "Будет удалено фраз: " + count + ", черновик: " + (hasDraft ? "есть" : "нет")
                + ", объём звука: " + mb(bytes) + "."
                + "\nСистемный буфер и настройки не изменятся.";
        confirm("Очистить всю память?", msg, () -> {
            stopPlaying();
            send("Clear", "", null);
        });
    }

    private void warnBeforeCopy(Runnable then) {
        confirm("Приватная диктовка",
                "Текст не сохранён в Dictor. После копирования он попадёт в системный буфер, откуда его могут "
                        + "прочитать другие приложения. Продолжить?",
                then);
    }

    private void confirm(String title, String message, Runnable action) {
        confirmationPrevious = memoryScroll.getVisibility() == VISIBLE ? memoryScroll : resultBox.getVisibility() == VISIBLE ? resultBox : idleBox;
        showOnly(null); head.setVisibility(GONE);
        confirmed = action;
        confirmText.setText(title + "\n" + message);
        confirmBox.setVisibility(VISIBLE);
        notifySecure();
    }

    private void closeConfirmation() {
        confirmed = null;
        confirmBox.setVisibility(GONE);
        if (confirmationPrevious != null) { showOnly(confirmationPrevious); confirmationPrevious = null; head.setVisibility(compact && !isBusyRecording() ? GONE : VISIBLE); }
        notifySecure();
    }

    // ---------- рендер снимка ----------

    public void render(JSONObject s) {
        if (s == null) {
            clearSensitiveLocal();
            hideSubViews();
            showOnly(idleBox);
            notifySecure();
            return;
        }
        JSONObject incoming = s.optJSONObject("recording");
        if (requestedPrivateOnce != null && s.optBoolean("privateOnce", false) == requestedPrivateOnce)
            requestedPrivateOnce = null;
        if (floating && incoming != null && incoming.optBoolean("privateMode")
                && "screen".equals(incoming.optString("source"))) {
            clearSensitiveLocal();
            hideSubViews();
            showOnly(idleBox);
            notifySecure();
            return;
        }
        boolean prevWasPrivate = recordingPrivate();
        boolean incomingPrivate = incoming != null && incoming.optBoolean("privateMode", false);
        if (prevWasPrivate && !incomingPrivate) {
            clearSensitiveLocal();
            hideSubViews();
        }
        last = s;
        String st = s.optString("state", "Cold");
        JSONObject settings = s.optJSONObject("settings");
        JSONObject rec = s.optJSONObject("recording");
        JSONObject mem = s.optJSONObject("memory");

        boolean subOpen = memoryScroll.getVisibility() == VISIBLE || settingsScroll.getVisibility() == VISIBLE;
        boolean recording = Native.busy(s);
        boolean result = st.equals("Result") || st.equals("Unsaved");
        retryCheckpointButton.setVisibility(rec != null && rec.optBoolean("checkpointFailed")
                && "Recording".equals(st) ? VISIBLE : GONE);

        if (confirmed != null) { notifySecure(); return; }
        if (compact && !recording && !result)
            showOnly(idleBox);
        else if (recording) {
            hideSubViews();
            showOnly(recBox);
        } else if (!subOpen)
            showOnly(result ? resultBox : idleBox);
        head.setVisibility(compact && !recording ? GONE : VISIBLE);
        langRu.setVisibility(compact ? GONE : VISIBLE);
        langEn.setVisibility(compact ? GONE : VISIBLE);
        dragHandle.setVisibility(floating && !compact ? VISIBLE : GONE);
        idleRow.setVisibility(compact || recording ? GONE : VISIBLE);
        privateButton.setVisibility(compact || recording ? GONE : VISIBLE);
        idleHint.setVisibility(compact || recording ? GONE : VISIBLE);
        boolean fallback = floating && !Native.screenHint().isEmpty();
        openRecorder.setVisibility(fallback && !compact && !recording ? VISIBLE : GONE);
        String micLabel = recording ? "Стоп" : "Микрофон";
        if (compact) micLabel = fallback ? "Dictor" : recording ? "Стоп" : "🎙";
        if (!micLabel.contentEquals(micButton.getText())) micButton.setText(micLabel);
        if (compact && micButton.getLayoutParams().width != dp48) {
            micButton.setMinHeight(dp48);
            micButton.setLayoutParams(new LayoutParams(dp48, dp48));
        } else if (!compact && micButton.getLayoutParams().width != LayoutParams.MATCH_PARENT) {
            micButton.setMinHeight(dp(64));
            micButton.setLayoutParams(new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT));
        }

        // Шапка и статус.
        String lang = settings == null ? "ru" : settings.optString("lang", "ru");
        if (rec != null && rec.has("lang")) lang = rec.optString("lang", lang);
        langRu.setEnabled(!recording && !result);
        langEn.setEnabled(!recording && !result);
        langRu.setAlpha(lang.equalsIgnoreCase("en") ? 0.5f : 1f);
        langEn.setAlpha(lang.equalsIgnoreCase("en") ? 1f : 0.5f);
        statusView.setText(recording ? recStatus(rec, st)
                        : result     ? (st.equals("Unsaved") ? "Не сохранено" : "Готово")
                        : s.optString("modelState", "").equals("Error")     ? "Модель недоступна"
                        : s.optString("modelState", "").equals("Preparing") ? "Подготовка модели…"
                        : s.optString("modelState", "").equals("Ready")     ? "Готов к диктовке"
                                                                            : "Dictor");

        // Прозрачность именно покоя; во время записи не полупрозрачно.
        setAlpha(floating && !recording && !result && settings != null ? (float) settings.optDouble("alpha", 1.0) : 1f);
        if (!compact && settings != null) {
            double scale = settings.optDouble("size", 1.0);
            micButton.setTextSize((float) Math.max(16, 20 * scale));
            micButton.setMinHeight(dp((int) Math.max(56, 64 * scale)));
        }

        if (recording && rec != null) {
            long elapsed = rec.optLong("elapsedMs", 0);
            long warnLimit = rec.optLong("warnLimit", 870000L);
            if (warnLimit <= 0) warnLimit = 870000L;
            timerView.setText(fmtTime(elapsed));
            boolean warn = elapsed >= warnLimit;
            warnView.setVisibility(warn ? VISIBLE : GONE);
            if (warn) {
                long left = Math.max(0, 900000L - elapsed);
                warnView.setText("Осталось " + fmtTime(left)
                        + " до лимита 15 минут. Запись остановится, результат можно будет скопировать вручную.");
            }
            String src = captureSourceName(rec.optString("captureSource", ""));
            previewView.setText("Источник: " + src + "\n" + rec.optString("preview") + (rec.optBoolean("checkpointFailed") ? "\nВосстановление не гарантировано" : ""));
            timerView.setContentDescription("Идёт запись, прошло " + fmtTime(elapsed) + ". Источник: " + src);
            stopButton.setEnabled(!st.equals("Finishing"));
            cancelButton.setEnabled(true);
        }

        if (result) {
            renderResult(rec, st);
        }

        syncPrivateButton();
        String model = s.optString("modelState", "");
        modelActionButton.setVisibility(!recording && !result && ("Preparing".equals(model) || "Error".equals(model)) ? VISIBLE : GONE);
        modelActionButton.setText("Preparing".equals(model) ? "Отменить подготовку" : "Повторить");

        // Подсказка покоя: готовность, ошибки, приватность.
        if (!recording && !result) {
            StringBuilder h = new StringBuilder();
            String ms = s.optString("modelState", "");
            if (ms.equals("Error")) {
                h.append("Модель повреждена или не загрузилась. ").append(s.optString("modelError", ""));
                h.append(" Установите исправный пакет поверх этого, данные не очищайте. Память доступна.");
            } else if (ms.equals("Cold") || ms.equals("Preparing") || ms.equals("Unloaded")) {
                h.append("Модель готовится в фоне. Микрофон включится только после готовности.");
            } else if (ms.equals("Ready")) {
                h.append("Говорите после фактического начала записи: кнопка покажет «Говорите» и включит таймер.");
            }
            String e = s.optString("modelError", "");
            if (ms.equals("Ready") && e.length() > 0) h.append(" ").append(e);
            if (rec != null) {
                String em = rec.optString("errorMessage", "");
                if (em.length() > 0) h.append(" ").append(em);
                String sm = rec.optString("statusMessage", "");
                if (sm.length() > 0) h.append(" ").append(sm);
                if (rec.optBoolean("needDraftChoice", false)) {
                    h.append(" Есть черновик «Не завершено»: откройте «Память» и сохраните, удалите или отложите его — "
                            + "обычная запись начнется после этого. Приватная доступна сразу.");
                }
            }
            if (!Native.screenHint().isEmpty()) h.append(" ").append(Native.screenHint());
            idleHint.setText(h.toString());
        }

        if (mem != null && memoryScroll.getVisibility() == VISIBLE) renderMemory(mem);
        if (settingsScroll.getVisibility() == VISIBLE) syncSettingsUI();

        // Выход из приватного результата в покой — стереть локальные копии.
        notifySecure();
    }

    private void renderResult(JSONObject rec, String st) {
        if (rec == null) rec = new JSONObject();
        String full = rec.optString("fullText", rec.optString("preview", ""));
        resultTextView.setText(full);
        String save = rec.optString("saveStatus", "None");
        String copy = rec.optString("copyStatus", "None");
        boolean priv = rec.optBoolean("privateMode", false);
        saveStatusView.setText("Сохранение: " + saveStatusText(save, priv));
        copyStatusView.setText("Копирование: " + copyStatusText(copy));
        String msg = rec.optString("statusMessage", "");
        String err = rec.optString("errorMessage", "");
        resultMsgView.setText((err.length() > 0 ? err : msg) + (rec.optBoolean("checkpointFailed") && !msg.contains("Восстановление не гарантировано") ? "\nВосстановление не гарантировано" : ""));
        resultMsgView.setTextColor(err.length() > 0 ? DANGER : MUTED);
        // Подсказка штатной вставки — всегда у результата (US1 п.5).
        resultWarnView.setVisibility(priv ? VISIBLE : GONE);
        if (priv)
            resultWarnView.setText("Приватно: текст только на экране и в буфере после копирования. Закрытие очистит "
                    + "временный результат Dictor; внешние копии не контролируются.");
        copyButton.setText("Копировать");
        retrySaveButton.setVisibility(
                (save.equals("Failed") || rec.optBoolean("canRetrySave", false)) ? VISIBLE : GONE);
        // После фиксации «Отмена» заменяется удалением.
        boolean fixed = st.equals("Result") && !save.equals("Pending") && !save.equals("Failed");
        deleteResultButton.setVisibility(fixed ? VISIBLE : GONE);
        dismissButton.setText("Назад");
    }

    private void renderMemory(JSONObject mem) {
        String playingId = Native.playingId();
        String sig = mem.toString() + "|" + playingId + "|" + openedShownId + "|" + draftDeferred;
        if (sig.equals(lastMemSig)) return;
        lastMemSig = sig;

        JSONArray items = mem.optJSONArray("items");
        long bytes = mem.optLong("totalAudioBytes", 0);
        int count = items == null ? 0 : Math.min(items.length(), 10);
        memInfoView.setText("Последние фразы: " + count + " из 10. Звук: " + mb(bytes)
                + (mem.has("phraseCount") ? ". Записей в индексе: " + mem.optInt("phraseCount", count) : ""));
        JSONObject rec = last == null ? null : last.optJSONObject("recording");
        String operationError = rec == null ? "" : rec.optString("errorMessage", "");
        boolean hasErr = mem.optBoolean("hasError", false)
                || memoryMutationRequested && !operationError.isEmpty();
        memErrorView.setVisibility(hasErr ? VISIBLE : GONE);
        retryMemoryButton.setVisibility(hasErr ? VISIBLE : GONE);
        if (hasErr) memErrorView.setText(!operationError.isEmpty() ? operationError
                : mem.optString("errorMessage", "Ошибка памяти. Читаемые фразы сохранены."));

        JSONObject draft = mem.optJSONObject("draft");
        boolean hasDraft = draft != null;
        draftBox.setVisibility(hasDraft && !draftDeferred ? VISIBLE : GONE);
        if (!hasDraft) {
            draftHintView.setText("Восстанавливать нечего");
        } else {
            String draftKey = draft.optString("id", "");
            JSONObject openedDraft = mem.optJSONObject("opened");
            boolean fullDraft = openedDraft != null && draftKey.equals(openedDraft.optString("id", ""));
            draftOpenButton.setVisibility(draft.optInt("textLen", 0) > 120 && !fullDraft ? VISIBLE : GONE);
            if (draft.optInt("textLen", 0) > 120 && !fullDraft && !draftKey.equals(requestedDraftId)) { requestedDraftId = draftKey; send("Open", draftKey, null); }
            String dt = fullDraft ? openedDraft.optString("text", "") : draft.optString("preview");
            draftHintView.setText((draft.optBoolean("preliminary") ? "Предварительный конец. " : "") + ("partial".equals(draft.optString("audio")) ? "Неполный звук. " : ""));
            boolean audioOnly = dt.length() == 0;
            draftTextView.setText(audioOnly ? "Есть только звук без текста. Можно прослушать или удалить." : dt);
            draftSaveButton.setVisibility(audioOnly ? GONE : VISIBLE);
            boolean dAudio = hasAudio(draft);
            draftPlayButton.setVisibility(dAudio ? VISIBLE : GONE);
            if (dAudio) {
                draftPlayButton.setText(
                        playingId.equals(draft.optString("id", "")) ? "Стоп" : "Слушать звук черновика");
            }
        }

        JSONObject opened = mem.optJSONObject("opened");
        boolean showOpened = opened != null && !openedShownId.isEmpty() && openedShownId.equals(opened.optString("id", ""));
        openedBox.setVisibility(showOpened ? VISIBLE : GONE);
        openedCopyButton.setVisibility(showOpened ? VISIBLE : GONE);
        openedDeleteButton.setVisibility(showOpened ? VISIBLE : GONE);
        draftDeleteButton.setVisibility(hasDraft && !draftDeferred && !showOpened ? VISIBLE : GONE);
        clearMemoryButton.setVisibility(!showOpened && !(hasDraft && !draftDeferred) ? VISIBLE : GONE);
        if (showOpened) {
            openedTextView.setText((opened.optBoolean("preliminary") ? "Предварительный конец\n" : "") + ("partial".equals(opened.optString("audio")) ? "Неполный звук\n" : "") + opened.optString("text", ""));
            openedPlayButton.setText(playingId.equals(opened.optString("id", "")) ? "Стоп" : "Слушать");
            openedPlayButton.setVisibility(hasAudio(opened) ? VISIBLE : GONE);
        }

        oldAudioBox.setVisibility(mem.optBoolean("offerDeleteOldAudio", false) ? VISIBLE : GONE);

        memItemsBox.removeAllViews();
        if (items != null) {
            for (int i = 0; i < items.length() && i < 10; i++) {
                JSONObject it = items.optJSONObject(i);
                if (it == null) continue;
                memItemsBox.addView(itemView(it));
            }
        }
        if (count == 0) {
            memItemsBox.addView(text("Фраз пока нет. После обычной диктовки здесь появятся 10 последних.", 14, MUTED));
        }
    }

    private View itemView(final JSONObject it) {
        String playingId = Native.playingId();
        LinearLayout col = box();
        String id = it.optString("id", "");
        String when = "";
        long ts = it.optLong("createdUtcMs", 0);
        if (ts > 0) when = new SimpleDateFormat("dd.MM HH:mm", Locale.getDefault()).format(new Date(ts));
        boolean audio = hasAudio(it) && !it.optBoolean("corrupt", false);
        StringBuilder line = new StringBuilder();
        if (when.length() > 0) line.append(when).append(" · ");
        line.append(it.optString("lang", "").toUpperCase(Locale.ROOT));
        if (audio) line.append("partial".equals(it.optString("audio")) ? " · неполный звук" : " · есть звук");
        if (it.optBoolean("preliminary")) line.append(" · предварительный конец");
        if (it.optBoolean("corrupt", false)) line.append(" · повреждён файл");
        TextView t = text(line.toString() + "\n" + it.optString("preview", ""), 15, TEXT);
        t.setContentDescription("Фраза " + line + ". " + it.optString("preview", ""));
        col.addView(t);
        LinearLayout r1 = row();
        Button open = btn("Открыть", "Открыть фразу полностью");
        Button copy = btn("Копировать", "Скопировать эту фразу в системный буфер");
        r1.addView(open, new LayoutParams(0, dp48, 1f));
        r1.addView(copy, new LayoutParams(0, dp48, 1f));
        if (audio) {
            Button play = btn(playingId.equals(id) ? "Стоп" : "Слушать", "Прослушать звук фразы");
            play.setOnClickListener(v -> togglePlay(id));
            r1.addView(play, new LayoutParams(0, dp48, 1f));
        }
        col.addView(r1);
        LinearLayout r2 = row();
        if (audio) {
            Button delAudio = btn("Удалить звук", "Удалить только звук этой фразы, текст сохранить");
            delAudio.setOnClickListener(v -> send("AudioDelete", id, null));
            r2.addView(delAudio, new LayoutParams(0, dp48, 1f));
        }
        Button del = btn("Удалить фразу", "Удалить эту фразу и её звук после подтверждения");
        del.setOnClickListener(v
                -> confirm("Удалить фразу?", "Фраза и связанный звук будут удалены из памяти Dictor.",
                        () -> send("Delete", id, null)));
        r2.addView(del, new LayoutParams(0, dp48, 1f));
        col.addView(r2);
        open.setOnClickListener(v -> {
            openedShownId = id;
            send("Open", id, null);
        });
        copy.setOnClickListener(v -> doCopy(id));
        return col;
    }

    private static String captureSourceName(String source) {
        switch (source.toLowerCase(Locale.ROOT)) {
            case "15": case "builtin_mic": return "Микрофон телефона";
            case "default": return "Источник не определён";
            case "3": case "wired_headset": return "Проводная гарнитура";
            case "7": case "bluetooth_sco": case "26": case "bluetooth": return "Bluetooth-гарнитура";
            case "11": case "12": case "22": case "usb": return "USB-микрофон";
            case "": return "Определяется";
            default: return "Другой источник звука (" + source + ")";
        }
    }
    private static boolean hasAudio(JSONObject entry) {
        String status = entry.optString("audio");
        return "partial".equals(status) || "complete".equals(status);
    }

    private void syncSettingsUI() {
        syncingSettings = true;
        try {
            syncSettingsUIInner();
        } finally {
            syncingSettings = false;
        }
    }

    private void syncSettingsUIInner() {
        JSONObject s = last == null ? null : last.optJSONObject("settings");
        if (s == null) return;
        boolean left = "left".equals(s.optString("side"));
        sideLeftButton.setAlpha(left ? 1f : 0.5f);
        sideRightButton.setAlpha(left ? 0.5f : 1f);
        if (!sizeBar.isPressed()) sizeBar.setProgress((int) Math.round(s.optDouble("size", 1.0) * 100) - 70);
        if (!alphaBar.isPressed()) alphaBar.setProgress((int) Math.round(s.optDouble("alpha", 1.0) * 100) - 25);
        vibrateBox.setChecked(s.optBoolean("vibrate"));
        boolean ac = s.optBoolean("autoCopy", false);
        autoCopyBox.setChecked(ac);
        autoCopyWarnView.setVisibility(ac ? VISIBLE : GONE);
        backupBox.setChecked(s.optBoolean("backupAudio"));
        bubbleBox.setChecked(BubbleService.isRunning());
    }

    // ---------- мелкие помощники ----------

    private void showOnly(View v) {
        idleScroll.setVisibility(v == idleBox ? VISIBLE : GONE);
        recBox.setVisibility(v == recBox ? VISIBLE : GONE);
        resultBox.setVisibility(v == resultBox ? VISIBLE : GONE);
        memoryScroll.setVisibility(v == memoryScroll ? VISIBLE : GONE);
        memoryFooter.setVisibility(v == memoryScroll ? VISIBLE : GONE);
        settingsScroll.setVisibility(v == settingsScroll ? VISIBLE : GONE);
    }

    private void syncPrivateButton() {
        privateButton.setText(isPrivateOnce() ? "Приватно один раз: ВКЛ (следующая диктовка)" : "Приватно один раз");
        privateButton.setAlpha(isPrivateOnce() ? 1f : 0.75f);
    }

    private boolean isBusyRecording() { return Native.busy(last); }

    private String stateName() { return last == null ? "" : last.optString("state", ""); }

    private String sessionId() { return last == null ? "" : last.optString("id", ""); }

    private boolean recordingPrivate() { return Native.isPrivate(last); }

    private String draftId() {
        JSONObject memory = last == null ? null : last.optJSONObject("memory");
        JSONObject draft = memory == null ? null : memory.optJSONObject("draft");
        return draft == null ? "" : draft.optString("id", "");
    }

    private String recStatus(JSONObject rec, String st) {
        if (st.equals("Starting")) return "Подготовка записи…";
        if (st.equals("Finishing")) return "Завершение…";
        String em = rec == null ? "" : rec.optString("errorMessage", "");
        if (em.length() > 0) return em;
        String sm = rec == null ? "" : rec.optString("statusMessage", "");
        return sm.length() > 0 ? sm : "Говорите";
    }

    private String saveStatusText(String s, boolean priv) {
        switch (s) {
            case "Saved":
                return "Сохранено";
            case "Failed":
                return "Не сохранено — можно повторить или скопировать";
            case "Pending":
                return "Сохраняется…";
            case "SkippedPrivate":
                return "Не сохраняется (приватно)";
            default:
                return priv ? "Не сохраняется (приватно)" : "—";
        }
    }

    private String copyStatusText(String s) {
        switch (s) {
            case "Copied":
                return "Скопировано — вставьте вручную. Удерживайте поле и выберите «Вставить»";
            case "Failed":
                return "Не удалось скопировать — буфер не изменён, можно повторить";
            case "Pending":
                return "Копируется…";
            case "Blocked":
                return "Копирование заблокировано (экран/сеанс не активны)";
            default:
                return "Не копировалось. До копирования буфер не изменён";
        }
    }

    private static String fmtTime(long ms) {
        long sec = Math.max(0, ms / 1000);
        return String.format(Locale.ROOT, "%02d:%02d", sec / 60, sec % 60);
    }

    private static String mb(long bytes) {
        if (bytes <= 0) return "0 МиБ";
        return String.format(Locale.getDefault(), "%.1f МиБ", bytes / 1048576.0);
    }

    // Фабрики вьюх: все цели >= 48dp, у кнопок есть contentDescription.
    private Button btn(String text, String desc) {
        Button b = new Button(getContext());
        b.setText(text);
        b.setContentDescription(desc);
        b.setTextSize(15);
        b.setMinHeight(dp48);
        b.setMinWidth(dp48);
        b.setAllCaps(false);
        return b;
    }

    private TextView text(String value, int sp, int color) {
        TextView t = new TextView(getContext());
        t.setText(value);
        t.setTextSize(sp);
        t.setTextColor(color);
        t.setPadding(dp(4), dp(4), dp(4), dp(4));
        // Намеренно без liveRegion: TalkBack не должен сам читать содержимое (FR-12).
        t.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_NONE);
        t.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        return t;
    }

    private CheckBox check(String text, String desc) {
        CheckBox c = new CheckBox(getContext());
        c.setText(text);
        c.setContentDescription(desc);
        c.setTextSize(15);
        c.setMinHeight(dp48);
        c.setMinWidth(dp48);
        c.setTextColor(TEXT);
        return c;
    }

    private SeekBar seek(int min, int max) {
        SeekBar s = new SeekBar(getContext());
        s.setMax(max - min);
        s.setProgress((max - min) / 2);
        s.setMinimumHeight(dp48);
        s.setContentDescription("Ползунок");
        return s;
    }

    // Слушатель ползунков настроек: подпись обновляется сразу, значение уходит в Rust по
    // отпускании.
    private android.widget.SeekBar.OnSeekBarChangeListener seekListener(Runnable onStop) {
        return new SeekBar.OnSeekBarChangeListener() {
            private boolean tracking;

            @Override
            public void onProgressChanged(SeekBar sb, int p, boolean fromUser) {
                if (sb == sizeBar) sizeValueView.setText("Размер кнопки: " + (p + 70) + "%");
                if (sb == alphaBar) alphaValueView.setText("Прозрачность покоя: " + (p + 25) + "%");
                if (fromUser && !tracking) onStop.run();
            }

            @Override
            public void onStartTrackingTouch(SeekBar sb) {
                tracking = true;
            }

            @Override
            public void onStopTrackingTouch(SeekBar sb) {
                tracking = false;
                onStop.run();
            }
        };
    }

    private LinearLayout box() {
        LinearLayout l = new LinearLayout(getContext());
        l.setOrientation(VERTICAL);
        return l;
    }

    private LinearLayout row() {
        LinearLayout l = new LinearLayout(getContext());
        l.setOrientation(HORIZONTAL);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    private ScrollView scrollBox() {
        ScrollView s = new ScrollView(getContext());
        s.setFillViewport(true);
        return s;
    }

    private GradientDrawable round(int color, int radiusDp) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(dp(radiusDp));
        g.setStroke(dp(1), 0x33000000);
        return g;
    }

    private int dp(int v) { return (int) (v * getResources().getDisplayMetrics().density + 0.5f); }
}
