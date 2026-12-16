package app.dictor.local;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import android.Manifest;
import android.accessibilityservice.AccessibilityService;
import android.app.Activity;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.Button;
import android.widget.TextView;

import androidx.test.platform.app.InstrumentationRegistry;

import org.json.JSONObject;
import org.junit.Test;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * T023 · Первый запуск (US1): онбординг, 48 dp, отсутствие сети/IME/специальных
 * возможностей, отказ в микрофоне (временный и постоянный), переход в системные
 * настройки и возврат без цикла запросов, сохранение контрольного буфера до
 * явного копирования (FR-04, FR-11).
 */
public class FirstUseTest {

    private static final String CONTROL_CLIP = "КОНТРОЛЬ-БУФЕРА-DICTOR-7F3A";

    private static final long BOOT_WAIT_MS = 10_000L;
    private static final long FOREGROUND_WAIT_MS = 6_000L;

    private interface StatePredicate {
        boolean test(JSONObject state);
    }

    @Test
    public void onboardingIsLocalExplainsTenPhrasesAndTargetsAre48dp() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();

        boolean originalOnboarding = waitBootedAndReadOnboarding(app);
        Boolean originalBubbleEnabled = readBubbleEnabled();
        boolean originalBubbleRunning = BubbleService.isRunning();
        Activity activity = null;
        try {
            assertTrue("Не удалось показать онбординг (сброс onboardingDone)",
                    writeSetting(app, "onboardingDone", false));
            // #21: ситуация «разрешение поверх окон выдано, но служба остановлена»
            // создаётся явно, а не зависит от того, что было включено до теста:
            // останавливаем службу и запрещаем автоперезапуск settings-флагом,
            // иначе render() MainActivity сам поднял бы службу обратно.
            if (Native.hasOverlayPermission(app)) {
                app.stopService(new Intent(app, BubbleService.class));
                assertTrue("BubbleService не остановилась перед тестом состояния кнопки",
                        waitForBubbleStopped(3000));
                if (originalBubbleEnabled == null || originalBubbleEnabled) {
                    assertTrue("Не удалось временно выключить bubbleEnabled",
                            writeSetting(app, "bubbleEnabled", false));
                }
            }
            activity = launchMain(inst);

            View root = activity.getWindow().getDecorView();
            TextView intro = waitForShownTextViewContaining(root,
                    "Dictor распознаёт речь", 5000);
            assertNotNull("Нет текста онбординга первого запуска", intro);
            String text = intro.getText().toString().toLowerCase();
            assertTrue("Онбординг должен объяснять локальность/отсутствие сети: " + text,
                    text.contains("на телефоне") || text.contains("локально"));
            assertTrue("Онбординг должен упоминать отсутствие сети: " + text,
                    text.contains("без сети"));
            assertTrue("Онбординг должен объяснять хранение 10 фраз: " + text,
                    text.contains("10"));
            assertTrue("Онбординг должен упоминать вытеснение одиннадцатой: " + text,
                    text.contains("одиннадцат") && text.contains("самую старую"));

            View onboardingBox = (View) intro.getParent();
            Button tryButton = findButtonByText(onboardingBox, "Попробовать");
            assertNotNull("Нет кнопки «Попробовать» в онбординге", tryButton);
            assertTrue(tryButton.isShown());

            Button enableButton = findButtonByDescContaining(onboardingBox, "Включить плавающую кнопку");
            assertNotNull("Нет кнопки включения плавающей кнопки в онбординге", enableButton);
            assertTrue(enableButton.isShown());
            // #21: состояние кнопки определяется фактической работой BubbleService,
            // а не самим разрешением показа поверх окон.
            boolean bubbleRunning = BubbleService.isRunning();
            if (bubbleRunning) {
                assertTrue("Служба работает, но кнопка не показывает включённое состояние: "
                                + enableButton.getText(),
                        enableButton.getText().toString().startsWith("Кнопка включена"));
            } else {
                assertEquals("Служба остановлена, но кнопка показывает включённое состояние",
                        "Включить кнопку", enableButton.getText().toString());
            }
            if (Native.hasOverlayPermission(activity) && !bubbleRunning) {
                // Разрешение выдано, служба остановлена: кнопка не должна считаться
                // включённой и должна оставаться доступной для явного включения.
                assertEquals("Overlay разрешён, служба остановлена, но текст кнопки неверен",
                        "Включить кнопку", enableButton.getText().toString());
                assertTrue("Overlay разрешён, служба остановлена, но кнопка включения недоступна",
                        enableButton.isEnabled());
            }

            Button memoryButton = findButtonByDescContaining(onboardingBox, "Открыть память");
            assertNotNull("Нет кнопки «Память» в онбординге", memoryButton);
            assertTrue(memoryButton.isShown());

            assert48dpTargets(root, activity);
        } finally {
            if (originalBubbleRunning && Native.hasOverlayPermission(app) && !BubbleService.isRunning()) {
                try {
                    app.startForegroundService(new Intent(app, BubbleService.class));
                    waitForBubbleRunning(3000);
                } catch (RuntimeException ignored) {}
            }
            closeMain(inst, activity);
            restoreOnboarding(app, originalOnboarding);
            if (originalBubbleEnabled != null) {
                writeSetting(app, "bubbleEnabled", originalBubbleEnabled);
            }
            Native.refreshCapabilities();
            syncBridge(inst);
        }
    }

    @Test
    public void packageHasNoInternetImeOrAccessibility() throws Exception {
        Context app = appContext();
        PackageManager pm = app.getPackageManager();
        String pkg = app.getPackageName();
        PackageInfo info = pm.getPackageInfo(pkg,
                PackageManager.GET_PERMISSIONS | PackageManager.GET_SERVICES);
        if (info.requestedPermissions != null) {
            for (String p : info.requestedPermissions) {
                assertFalse("Запрещено разрешение сети: " + p,
                        Manifest.permission.INTERNET.equals(p));
                assertFalse("Запрещено разрешение IME: " + p,
                        "android.permission.BIND_INPUT_METHOD".equals(p));
                assertFalse("Запрещено разрешение специальных возможностей: " + p,
                        "android.permission.BIND_ACCESSIBILITY_SERVICE".equals(p));
            }
        }
        if (info.services != null) {
            for (ServiceInfo service : info.services) {
                assertFalse("Служба объявляет BIND_INPUT_METHOD: " + service.name,
                        "android.permission.BIND_INPUT_METHOD".equals(service.permission));
                assertFalse("Служба объявляет BIND_ACCESSIBILITY_SERVICE: " + service.name,
                        "android.permission.BIND_ACCESSIBILITY_SERVICE".equals(service.permission));
            }
        }
        assertNoServiceForAction(pm, pkg, "android.view.InputMethod");
        assertNoServiceForAction(pm, pkg, "android.accessibilityservice.AccessibilityService");
    }

    @Test
    public void permissionDenialShowsExplanationSettingsAndNoRequestLoop() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        SharedPreferences prefs = app.getSharedPreferences("dictor_ui", Context.MODE_PRIVATE);
        boolean hasOriginalNeedsSettings = prefs.contains("mic_needs_settings");
        boolean originalNeedsSettings = prefs.getBoolean("mic_needs_settings", false);
        boolean originalOnboarding = waitBootedAndReadOnboarding(app);
        Activity activity = null;
        try {
            // Состояние после уже заданного однажды вопроса: повторный отказ не открывает диалог заново.
            prefs.edit().putBoolean("mic_needs_settings", true).commit();
            assertTrue("Не удалось показать онбординг",
                    writeSetting(app, "onboardingDone", false));
            Native.setFaultInject(true, false);
            activity = launchMain(inst);

            final Activity a = activity;
            // Временный отказ: результат системного запроса разрешения.
            runOnMain(inst, () -> invoke(a, "onRequestPermissionsResult",
                    new Class<?>[]{int.class, String[].class, int[].class},
                    41, new String[]{Manifest.permission.RECORD_AUDIO},
                    new int[]{PackageManager.PERMISSION_DENIED}));
            inst.waitForIdleSync();

            View root = a.getWindow().getDecorView();
            View hintView = findShownViewByDesc(root, "Пояснение о правах и потерянных функциях при отказе");
            assertNotNull("Нет пояснения об отказе в правах", hintView);
            final TextView hint = (TextView) hintView;
            String deniedHint = hint.getText().toString();
            assertTrue("Временный отказ должен объяснять потерю пробы и диктовки: " + deniedHint,
                    deniedHint.contains("Без микрофона") && deniedHint.contains("Память"));
            if (!Native.hasMicPermission(a)) {
                assertNotNull("После временного отказа должна быть доступна кнопка настроек",
                        findShownButtonByText(root, "Открыть настройки телефона"));
            }

            // Постоянный отказ: повторная попытка не запускает системный запрос,
            // а ведёт в настройки приложения.
            runOnMain(inst, () -> invoke(a, "requestMicOnce", new Class<?>[]{int.class}, 1));
            runOnMain(inst, () -> invoke(a, "requestMicOnce", new Class<?>[]{int.class}, 1));
            inst.waitForIdleSync();
            String permanentHint = hint.getText().toString();
            assertTrue("Постоянный отказ должен вести в настройки телефона: " + permanentHint,
                    permanentHint.contains("Микрофон запрещён") && permanentHint.contains("настройках"));

            Button settingsButton = findShownButtonByText(root, "Открыть настройки телефона");
            assertNotNull("При постоянном отказе нет кнопки перехода в настройки", settingsButton);
            assertNotNull(settingsButton.getContentDescription());
            assertFalse(settingsButton.getContentDescription().toString().trim().isEmpty());
            assertNoPermissionDialogForeground(inst, app.getPackageName());

            // Переход в системные настройки.
            final Button settings = settingsButton;
            runOnMain(inst, () -> settings.performClick());
            String settingsPackage = waitForOtherForegroundPackage(inst, app.getPackageName(), 5000);
            if (settingsPackage == null) {
                // На случай если кнопка была скрыта из-за уже выданного в системе права —
                // проверяем сам системный переход напрямую.
                runOnMain(inst, () -> invokeNoArg(a, "openAppSettings"));
                settingsPackage = waitForOtherForegroundPackage(inst, app.getPackageName(), 5000);
            }
            assertNotNull("Переход в системные настройки не открылся", settingsPackage);

            // Возврат без цикла: один «Назад», затем приложение остаётся на переднем плане.
            for (int attempt = 0; attempt < 2; attempt++) {
                if (waitForForegroundPackage(inst, app.getPackageName(), 800)) break;
                UiAutomation ui = inst.getUiAutomation();
                if (ui != null) ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK);
                if (waitForForegroundPackage(inst, app.getPackageName(), 1500)) break;
                try {
                    inst.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
                } catch (Exception ignored) {}
                if (waitForForegroundPackage(inst, app.getPackageName(), 3000)) break;
            }
            assertTrue("После возврата из настроек MainActivity не на переднем плане",
                    waitForForegroundPackage(inst, app.getPackageName(), 3000));
            inst.waitForIdleSync();
            SystemClock.sleep(600);
            inst.waitForIdleSync();
            assertTrue("Цикл повторного открытия настроек после возврата",
                    waitForForegroundPackage(inst, app.getPackageName(), 1500));

            if (!Native.hasMicPermission(a)) {
                assertTrue("Кнопка настроек должна оставаться доступной после возврата",
                        settings.isShown());
            }

            // Моделируем возврат из настроек показа поверх окон с отказом.
            if (!Native.hasOverlayPermission(a)) {
                runOnMain(inst, () -> invoke(a, "onActivityResult",
                        new Class<?>[]{int.class, int.class, Intent.class}, 42, 0, null));
                inst.waitForIdleSync();
                String overlayHint = hint.getText().toString();
                assertTrue("Отказ в показе поверх окон должен объяснять потерю кнопки: " + overlayHint,
                        overlayHint.contains("поверх окон") && overlayHint.contains("память"));
                SystemClock.sleep(300);
                inst.waitForIdleSync();
                assertTrue("Автоматический повторный запрос/переход после отказа поверх окон",
                        waitForForegroundPackage(inst, app.getPackageName(), 1500));
            }
        } finally {
            Native.setFaultInject(false, false);
            resetNativeSession();
            syncBridge(inst);
            closeMain(inst, activity);
            if (hasOriginalNeedsSettings) {
                prefs.edit().putBoolean("mic_needs_settings", originalNeedsSettings).commit();
            } else {
                prefs.edit().remove("mic_needs_settings").commit();
            }
            restoreOnboarding(app, originalOnboarding);
            Native.refreshCapabilities();
            syncBridge(inst);
        }
    }

    @Test
    public void clipboardControlSurvivesLaunchTrialAndMemoryUntilExplicitCopy() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        ClipboardManager clipboard = (ClipboardManager) app.getSystemService(Context.CLIPBOARD_SERVICE);
        assertNotNull(clipboard);

        boolean hadClip = clipboard.hasPrimaryClip();
        ClipData originalClip = hadClip ? clipboard.getPrimaryClip() : null;
        CharSequence originalText = clipText(originalClip);

        boolean originalOnboarding = waitBootedAndReadOnboarding(app);
        Activity activity = null;
        try {
            writeSetting(app, "onboardingDone", false);
            Native.setFaultInject(true, false);
            activity = launchMain(inst);

            // Даём окну фокус и кладём контрольное значение в системный буфер.
            setClipboardOnMain(inst, clipboard, ClipData.newPlainText("dictor-test-control", CONTROL_CLIP));
            assertEquals("Контрольный буфер не установился", CONTROL_CLIP, clipboardText(clipboard));

            resetNativeSession();
            syncBridge(inst);
            View root = activity.getWindow().getDecorView();
            Button memoryButton = findShownButtonByDescContaining(root, "Открыть память");
            assertNotNull(memoryButton);
            Panel panel = findPanel(root);
            assertNotNull("Панель Dictor не найдена", panel);
            final Panel p = panel;

            // Открытие памяти и возврат не копируют текст.
            runOnMain(inst, () -> memoryButton.performClick());
            inst.waitForIdleSync();
            SystemClock.sleep(150);
            assertEquals("Буфер изменён открытием памяти",
                    CONTROL_CLIP, clipboardText(clipboard));
            runOnMain(inst, p::closeSubViews);
            inst.waitForIdleSync();

            // Запуск пробы без окна поверх и без автокопирования.
            sendCapabilities(true);
            syncBridge(inst);
            runOnMain(inst, p::startPrivateTrial);
            syncBridge(inst);
            SystemClock.sleep(300);
            assertFalse("Проба не должна включать плавающую кнопку", p.isFloating());
            assertEquals("Буфер изменён запуском пробы без копирования",
                    CONTROL_CLIP, clipboardText(clipboard));

            // Явная команда Copy без зафиксированного результата не должна ничего копировать:
            // Rust не выдаёт CopyText, а Native не пишет буфер вне единственного исполнителя.
            Native.send("Copy", Long.toString(Long.MAX_VALUE), null);
            syncBridge(inst);
            SystemClock.sleep(200);
            assertEquals("Буфер изменён до явного нажатия копирования с результатом",
                    CONTROL_CLIP, clipboardText(clipboard));

            resetNativeSession();
            runOnMain(inst, () -> {
                p.setPrivateOnce(false);
                p.closeSubViews();
            });
            syncBridge(inst);
            assertEquals("Буфер изменён при закрытии панели",
                    CONTROL_CLIP, clipboardText(clipboard));
        } finally {
            Native.setFaultInject(false, false);
            resetNativeSession();
            syncBridge(inst);
            restoreClipboard(clipboard, originalClip, originalText);
            closeMain(inst, activity);
            restoreOnboarding(app, originalOnboarding);
            Native.refreshCapabilities();
            syncBridge(inst);
        }
    }

    // ---------- запуск/завершение Activity и поиск по дереву ----------

    private static Context appContext() {
        return InstrumentationRegistry.getInstrumentation().getTargetContext().getApplicationContext();
    }

    private static Activity launchMain(Instrumentation inst) {
        Intent intent = new Intent(inst.getTargetContext(), MainActivity.class);
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        Activity activity = inst.startActivitySync(intent);
        inst.waitForIdleSync();
        long end = SystemClock.uptimeMillis() + 3000;
        if (activity != null) {
            while (!activity.hasWindowFocus() && SystemClock.uptimeMillis() < end) {
                SystemClock.sleep(50);
            }
        }
        SystemClock.sleep(120);
        inst.waitForIdleSync();
        return activity;
    }

    private static void closeMain(Instrumentation inst, Activity activity) {
        if (activity != null && !activity.isFinishing()) {
            inst.runOnMainSync(activity::finish);
            inst.waitForIdleSync();
        }
    }

    private static void runOnMain(Instrumentation inst, Runnable action) {
        inst.runOnMainSync(action);
    }

    private static List<View> allViews(View root) {
        List<View> out = new ArrayList<>();
        collectViews(root, out);
        return out;
    }

    private static void collectViews(View view, List<View> out) {
        out.add(view);
        if (view instanceof ViewGroup) {
            ViewGroup group = (ViewGroup) view;
            for (int i = 0; i < group.getChildCount(); i++) {
                collectViews(group.getChildAt(i), out);
            }
        }
    }

    private static TextView findShownTextViewContaining(View root, String needle) {
        for (View v : allViews(root)) {
            if (!(v instanceof TextView) || !v.isShown()) continue;
            String value = ((TextView) v).getText().toString();
            if (value.contains(needle)) return (TextView) v;
        }
        return null;
    }

    private static TextView waitForShownTextViewContaining(View root, String needle, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        TextView found = null;
        while (SystemClock.uptimeMillis() < end) {
            found = findShownTextViewContaining(root, needle);
            if (found != null) return found;
            SystemClock.sleep(80);
        }
        return found;
    }

    private static View findShownViewByDesc(View root, String desc) {
        for (View v : allViews(root)) {
            if (!v.isShown()) continue;
            CharSequence d = v.getContentDescription();
            if (d != null && desc.equals(d.toString())) return v;
        }
        return null;
    }

    private static Button findButtonByText(View root, String text) {
        for (View v : allViews(root)) {
            if (!(v instanceof Button) || !v.isShown()) continue;
            Button b = (Button) v;
            if (text.equals(b.getText().toString())) return b;
        }
        return null;
    }

    private static Button findShownButtonByText(View root, String text) {
        return findButtonByText(root, text);
    }

    private static Button findButtonByDescContaining(View root, String needle) {
        for (View v : allViews(root)) {
            if (!(v instanceof Button) || !v.isShown()) continue;
            CharSequence d = v.getContentDescription();
            if (d != null && d.toString().contains(needle)) return (Button) v;
        }
        return null;
    }

    private static Button findShownButtonByDescContaining(View root, String needle) {
        return findButtonByDescContaining(root, needle);
    }

    private static Panel findPanel(View root) {
        for (View v : allViews(root)) {
            if (v instanceof Panel) return (Panel) v;
        }
        return null;
    }

    private static void assert48dpTargets(View root, Context context) {
        int min = (int) (48 * context.getResources().getDisplayMetrics().density + 0.5f);
        for (View v : allViews(root)) {
            if (!v.isShown() || !(v instanceof Button)) continue;
            String label = v.getContentDescription() != null
                    ? v.getContentDescription().toString() : ((Button) v).getText().toString();
            assertTrue("Цель меньше 48 dp по высоте: " + label + " (" + v.getMinimumHeight() + ")",
                    v.getMinimumHeight() >= min);
            assertTrue("Цель меньше 48 dp по ширине: " + label + " (" + v.getMinimumWidth() + ")",
                    v.getMinimumWidth() >= min);
            if (v.getMeasuredHeight() > 0) {
                assertTrue("Фактическая высота цели меньше 48 dp: " + label,
                        v.getMeasuredHeight() >= min);
            }
            if (v.getMeasuredWidth() > 0) {
                assertTrue("Фактическая ширина цели меньше 48 dp: " + label,
                        v.getMeasuredWidth() >= min);
            }
            CharSequence desc = v.getContentDescription();
            assertTrue("У цели нет contentDescription: " + label,
                    desc != null && desc.toString().trim().length() > 0);
        }
    }

    // ---------- онбординг и настройки Rust ----------

    private static boolean waitBootedAndReadOnboarding(Context app) {
        Native.init(app);
        File settings = new File(app.getNoBackupFilesDir(), "settings.json");
        Boolean diskValue = readDiskBoolean(settings, "onboardingDone");
        long end = SystemClock.uptimeMillis() + BOOT_WAIT_MS;
        JSONObject lastSettings = null;
        while (SystemClock.uptimeMillis() < end) {
            // Poll заставляет Rust забрать событие Booted из воркера памяти.
            Native.send("Poll", null, null);
            JSONObject s = Native.getLastState();
            JSONObject st = s == null ? null : s.optJSONObject("settings");
            if (st != null && st.has("onboardingDone")) {
                lastSettings = st;
                boolean current = st.optBoolean("onboardingDone", false);
                if (diskValue == null) {
                    // Файла настроек ещё нет — значение по умолчанию уже корректно.
                    SystemClock.sleep(120);
                    Native.send("Poll", null, null);
                    JSONObject s2 = Native.getLastState();
                    JSONObject st2 = s2 == null ? null : s2.optJSONObject("settings");
                    return st2 != null && st2.has("onboardingDone")
                            && st2.optBoolean("onboardingDone", false);
                }
                if (current == diskValue) return current;
            }
            SystemClock.sleep(80);
        }
        return lastSettings != null && lastSettings.optBoolean("onboardingDone", false);
    }

    private static boolean writeSetting(Context app, String key, Object value) {
        long end = SystemClock.uptimeMillis() + 5000;
        while (SystemClock.uptimeMillis() < end) {
            Native.send("Settings", "", Native.json(key, value));
            SystemClock.sleep(100);
            JSONObject state = Native.getLastState();
            JSONObject settings = state == null ? null : state.optJSONObject("settings");
            if (settings != null && value.equals(settings.opt(key))) {
                File file = new File(app.getNoBackupFilesDir(), "settings.json");
                if (!(value instanceof Boolean) || value.equals(readDiskBoolean(file, key))) return true;
            }
        }
        return false;
    }

    private static Boolean readDiskBoolean(File file, String key) {
        if (file == null || !file.isFile()) return null;
        try (FileInputStream in = new FileInputStream(file)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[2048];
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            String text = out.toString("UTF-8");
            Matcher m = Pattern.compile("\"" + Pattern.quote(key) + "\"\\s*:\\s*(true|false)")
                    .matcher(text);
            if (m.find()) return Boolean.parseBoolean(m.group(1));
        } catch (Exception ignored) {}
        return null;
    }

    private static Boolean readBubbleEnabled() {
        JSONObject s = Native.getLastState();
        JSONObject st = s == null ? null : s.optJSONObject("settings");
        return st != null && st.has("bubbleEnabled") ? st.optBoolean("bubbleEnabled") : null;
    }

    private static boolean waitForBubbleStopped(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            if (!BubbleService.isRunning()) return true;
            SystemClock.sleep(50);
        }
        return !BubbleService.isRunning();
    }

    private static boolean waitForBubbleRunning(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            if (BubbleService.isRunning()) return true;
            SystemClock.sleep(50);
        }
        return BubbleService.isRunning();
    }

    private static void syncBridge(Instrumentation inst) {
        try {
            Field f = Native.class.getDeclaredField("work");
            f.setAccessible(true);
            Handler work = (Handler) f.get(null);
            assertNotNull("Очередь dictor-bridge не инициализирована", work);
            CountDownLatch workLatch = new CountDownLatch(1);
            assertTrue("Не удалось поставить задачу в dictor-bridge", work.post(workLatch::countDown));
            assertTrue("Истекло ожидание dictor-bridge", workLatch.await(5, TimeUnit.SECONDS));
            CountDownLatch uiLatch = new CountDownLatch(1);
            assertTrue("Не удалось поставить задачу в UI", new Handler(Looper.getMainLooper()).post(uiLatch::countDown));
            assertTrue("Истекло ожидание UI", uiLatch.await(5, TimeUnit.SECONDS));
        } catch (Exception error) { throw new AssertionError("Ошибка синхронизации теста", error); }
        inst.waitForIdleSync();
    }

    private static void restoreOnboarding(Context app, boolean done) {
        try {
            JSONObject s = Native.getLastState();
            JSONObject st = s == null ? null : s.optJSONObject("settings");
            if (st != null && st.optBoolean("onboardingDone", !done) == done) {
                File settings = new File(app.getNoBackupFilesDir(), "settings.json");
                Boolean disk = readDiskBoolean(settings, "onboardingDone");
                if (disk != null && disk == done) return;
            }
            writeSetting(app, "onboardingDone", done);
        } catch (RuntimeException ignored) {}
    }

    private static void sendCapabilities(boolean micPerm) {
        try {
            JSONObject caps = new JSONObject();
            caps.put("micPerm", micPerm);
            caps.put("overlayPerm", false);
            caps.put("notifPerm", false);
            caps.put("channelEnabled", true);
            caps.put("canDirectMic", false);
            caps.put("locked", false);
            caps.put("overlayVisible", false);
            caps.put("activityVisible", true);
            caps.put("secureWindow", false);
            Native.send("Capabilities", null, caps);
        } catch (Exception ignored) {}
    }

    private static void resetNativeSession() {
        try {
            JSONObject s = Native.getLastState();
            String state = s == null ? "" : s.optString("state", "");
            String id = s == null ? "" : s.optString("id", "");
            if (("Starting".equals(state) || "Recording".equals(state) || "Finishing".equals(state))
                    && !id.isEmpty()) {
                Native.send("Cancel", id, new JSONObject());
            }
            Native.send("DismissResult", "", new JSONObject());
            JSONObject p = new JSONObject();
            p.put("privateMode", false);
            Native.send("PrivateOnce", "", p);
        } catch (Exception ignored) {}
    }

    // ---------- системные настройки и передний план ----------

    private static String currentForegroundPackage(Instrumentation inst) {
        try {
            UiAutomation ui = inst.getUiAutomation();
            AccessibilityNodeInfo root = ui.getRootInActiveWindow();
            if (root == null) return null;
            CharSequence pkg = root.getPackageName();
            return pkg == null ? null : pkg.toString();
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static boolean waitForForegroundPackage(Instrumentation inst, String expected, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            if (expected.equals(currentForegroundPackage(inst))) return true;
            SystemClock.sleep(80);
        }
        return false;
    }

    private static String waitForOtherForegroundPackage(Instrumentation inst, String own, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            String pkg = currentForegroundPackage(inst);
            if (pkg != null && !own.equals(pkg)) return pkg;
            SystemClock.sleep(80);
        }
        return null;
    }

    private static void assertNoPermissionDialogForeground(Instrumentation inst, String own) {
        String pkg = currentForegroundPackage(inst);
        if (pkg != null) {
            assertFalse("Открыт системный диалог разрешений: " + pkg,
                    pkg.contains("permissioncontroller"));
            assertTrue("Ожидался экран Dictor, а на переднем плане " + pkg, own.equals(pkg));
        }
    }

    // ---------- буфер обмена ----------

    private static void setClipboardOnMain(Instrumentation inst, ClipboardManager cm, ClipData clip) {
        inst.runOnMainSync(() -> cm.setPrimaryClip(clip));
    }

    private static String clipboardText(ClipboardManager cm) {
        if (!cm.hasPrimaryClip()) return null;
        return textOf(cm.getPrimaryClip());
    }

    private static String textOf(ClipData clip) {
        CharSequence text = clipText(clip);
        return text == null ? null : text.toString();
    }

    private static CharSequence clipText(ClipData clip) {
        if (clip == null || clip.getItemCount() <= 0) return null;
        return clip.getItemAt(0).getText();
    }

    private static void restoreClipboard(ClipboardManager cm, ClipData original, CharSequence originalText) {
        try {
            if (original != null) {
                if (originalText != null) {
                    cm.setPrimaryClip(ClipData.newPlainText("dictor-restore", originalText));
                } else {
                    cm.setPrimaryClip(original);
                }
            } else if (Build.VERSION.SDK_INT >= 28) {
                cm.clearPrimaryClip();
            } else {
                cm.setPrimaryClip(ClipData.newPlainText("", ""));
            }
        } catch (RuntimeException ignored) {}
    }

    // ---------- рефлексия обработчиков Activity (без системных диалогов) ----------

    private static void invoke(Activity activity, String name, Class<?>[] types, Object... args) {
        try {
            Method m = MainActivity.class.getDeclaredMethod(name, types);
            m.setAccessible(true);
            m.invoke(activity, args);
        } catch (Exception e) {
            throw new AssertionError("Не удалось вызвать " + name, e);
        }
    }

    private static void invokeNoArg(Activity activity, String name) {
        try {
            Method m = MainActivity.class.getDeclaredMethod(name);
            m.setAccessible(true);
            m.invoke(activity);
        } catch (Exception e) {
            throw new AssertionError("Не удалось вызвать " + name, e);
        }
    }

    // ---------- манифест ----------

    private static void assertNoServiceForAction(PackageManager pm, String pkg, String action) {
        List<ResolveInfo> services = pm.queryIntentServices(new Intent(action), 0);
        if (services == null) return;
        for (ResolveInfo info : services) {
            if (info != null && info.serviceInfo != null) {
                assertFalse("Пакет объявляет службу " + action + ": " + info.serviceInfo.name,
                        pkg.equals(info.serviceInfo.packageName));
            }
        }
    }

    private static void put(JSONObject o, String key, Object value) {
        try {
            o.put(key, value);
        } catch (Exception ignored) {}
    }
}
