package app.dictor.local;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertSame;
import static org.junit.Assert.assertTrue;

import android.Manifest;
import android.app.Activity;
import android.app.Instrumentation;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.UiAutomation;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.service.notification.StatusBarNotification;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.TextView;

import androidx.test.platform.app.InstrumentationRegistry;

import org.json.JSONObject;
import org.junit.Test;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * T045 · Безопасная остановка и приватность (US4): FLAG_SECURE на окне
 * MainActivity для памяти/приватной диктовки/пробы, отсутствие запрещённых
 * разрешений и служб, отсутствие следов приватной пробы в noBackupFilesDir,
 * кэшах и уведомлениях, аварийный отказ T018 без микрофона и немедленная
 * локальная остановка без автоповтора (FR-08, FR-09, FR-11, SC-15).
 */
public class PrivacyTest {

    private static final String PRIVATE_PHRASE = "ПРИВАТНАЯ-ПРОБА-DICTOR-7F3A9C";
    private static final String MIC_CHANNEL = "dictor_mic";
    private static final String BUBBLE_CHANNEL = "dictor_bubble";

    private static final long MODEL_WAIT_MS = 45_000L;

    @Test
    public void mainActivityWindowIsSecureForMemoryPrivateAndTrial() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        Native.init(app);
        JSONObject ready = waitForModelReady(MODEL_WAIT_MS);
        assertEquals("Модель не готова для проверки FLAG_SECURE",
                "Ready", ready == null ? "" : ready.optString("modelState", ""));

        PermissionGuard guard = new PermissionGuard(app);
        Activity activity = null;
        try {
            activity = launchMain(inst);
            waitForSettled(MODEL_WAIT_MS);
            syncBridge(inst);
            View root = activity.getWindow().getDecorView();
            Panel panel = findPanel(root);
            assertNotNull("Панель Dictor не найдена", panel);

            resetNativeSession(inst);
            waitNotBusy(2000);
            inst.runOnMainSync(() -> {
                panel.setPrivateOnce(false);
                panel.closeSubViews();
            });
            syncBridge(inst);
            inst.runOnMainSync(panel::refresh);
            inst.waitForIdleSync();
            assertEquals("В покое окно не должно быть защищено",
                    0, secureFlags(activity));

            // Память: снимки недавних приложений и скриншоты запрещены.
            inst.runOnMainSync(panel::showMemory);
            syncBridge(inst);
            assertTrue("FLAG_SECURE не выставлен на окне памяти",
                    panel.isSecureNeeded() && secureFlags(activity) != 0);

            inst.runOnMainSync(panel::closeSubViews);
            syncBridge(inst);
            assertEquals("FLAG_SECURE не снят после закрытия памяти",
                    0, secureFlags(activity));

            // Разовая приватная диктовка: флаг ставится до старта записи.
            inst.runOnMainSync(() -> panel.setPrivateOnce(true));
            syncBridge(inst);
            assertTrue("FLAG_SECURE не выставлен для приватной диктовки",
                    panel.isPrivateOnce() && panel.isSecureNeeded() && secureFlags(activity) != 0);
            inst.runOnMainSync(() -> panel.setPrivateOnce(false));
            syncBridge(inst);
            assertEquals("FLAG_SECURE не снят после отключения приватного режима",
                    0, secureFlags(activity));

            // Приватная проба (PrivateOnce + trial): реальный старт и защищённое окно
            // на всё время активного приватного режима после старта.
            Native.setFaultInject(false, false);
            sendCapabilities(true, guard, inst);
            Native.setActivityVisible(true);
            resetNativeSession(inst);
            waitNotBusy(2000);
            Native.setSyntheticCaptureForTest(syntheticTonePcm(5));
            inst.runOnMainSync(panel::startPrivateTrial);
            assertTrue("Приватная проба не дошла до активного захвата",
                    waitForActiveCapture(8000));
            syncBridge(inst);
            JSONObject active = Native.getLastState();
            assertTrue("Проба должна идти в реальном приватном режиме после старта: " + active,
                    Native.isPrivate(active));
            assertTrue("FLAG_SECURE не выставлен для приватной пробы",
                    panel.isSecureNeeded() && secureFlags(activity) != 0);
        } finally {
            Native.setFaultInject(false, false);
            Native.setSyntheticCaptureForTest(null);
            resetNativeSession(inst);
            waitForCaptureStopped(3000);
            waitNotBusy(3000);
            if (activity != null) {
                final Activity a = activity;
                inst.runOnMainSync(() -> {
                    Panel p = findPanel(a.getWindow().getDecorView());
                    if (p != null) {
                        p.setPrivateOnce(false);
                        p.closeSubViews();
                        p.refresh();
                    }
                });
                syncBridge(inst);
            }
            closeMain(inst, activity);
            restoreCapabilities(inst, guard);
        }
    }

    @Test
    public void packageDeclaresNoForbiddenPermissionsOrServices() throws Exception {
        Context app = appContext();
        PackageManager pm = app.getPackageManager();
        String pkg = app.getPackageName();
        PackageInfo info = pm.getPackageInfo(pkg,
                PackageManager.GET_PERMISSIONS | PackageManager.GET_SERVICES);

        String[] forbidden = {
                Manifest.permission.INTERNET,
                "android.permission.READ_PHONE_STATE",
                "android.permission.WRITE_EXTERNAL_STORAGE",
                "android.permission.READ_EXTERNAL_STORAGE",
                "android.permission.BIND_ACCESSIBILITY_SERVICE",
                "android.permission.BIND_INPUT_METHOD"
        };
        if (info.requestedPermissions != null) {
            for (String actual : info.requestedPermissions) {
                for (String bad : forbidden) {
                    assertFalse("Запрещённое разрешение в пакете: " + actual,
                            bad.equals(actual));
                }
            }
        }
        if (info.services != null) {
            for (ServiceInfo service : info.services) {
                assertFalse("Служба с BIND_ACCESSIBILITY_SERVICE: " + service.name,
                        "android.permission.BIND_ACCESSIBILITY_SERVICE".equals(service.permission));
                assertFalse("Служба с BIND_INPUT_METHOD: " + service.name,
                        "android.permission.BIND_INPUT_METHOD".equals(service.permission));
            }
        }
        assertNoServiceForAction(pm, pkg, "android.view.InputMethod");
        assertNoServiceForAction(pm, pkg, "android.accessibilityservice.AccessibilityService");

        ApplicationInfo ai = app.getApplicationInfo();
        assertFalse("Резервное копирование приложения включено (allowBackup)",
                (ai.flags & ApplicationInfo.FLAG_ALLOW_BACKUP) != 0);
    }

    @Test
    public void privateTrialLeavesNoTraceInStorageOrNotifications() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        Native.init(app);
        JSONObject ready = waitForModelReady(MODEL_WAIT_MS);
        assertEquals("Модель не готова для проверки приватной пробы",
                "Ready", ready == null ? "" : ready.optString("modelState", ""));

        ClipboardManager clipboard =
                (ClipboardManager) app.getSystemService(Context.CLIPBOARD_SERVICE);
        assertNotNull(clipboard);
        boolean hadClip = clipboard.hasPrimaryClip();
        ClipData originalClip = hadClip ? clipboard.getPrimaryClip() : null;
        CharSequence originalText = clipText(originalClip);

        PermissionGuard guard = new PermissionGuard(app);
        Activity activity = null;
        try {
            activity = launchMain(inst);
            waitForSettled(MODEL_WAIT_MS);
            syncBridge(inst);

            // Приватная фраза присутствует в системе (буфер) до пробы, но не должна
            // попасть в файлы, кэши, уведомления или журнал.
            setClipboardOnMain(inst, clipboard,
                    ClipData.newPlainText("dictor-test-private", PRIVATE_PHRASE));
            assertEquals("Не удалось установить приватную фразу в буфер",
                    PRIVATE_PHRASE, clipboardText(clipboard));

            File noBackup = app.getNoBackupFilesDir();
            File cache = app.getCacheDir();
            File codeCache = app.getCodeCacheDir();
            File sharedPrefs = new File(app.getApplicationInfo().dataDir, "shared_prefs");

            Map<String, String> beforeNoBackup = snapshot(noBackup);
            Map<String, String> beforeCache = snapshot(cache);
            Map<String, String> beforeCodeCache = snapshot(codeCache);

            Panel panel = findPanel(activity.getWindow().getDecorView());
            assertNotNull("Панель Dictor не найдена", panel);

            // Реальный приватный сеанс на реальной русской речи PCM (speech_ru.pcm)
            // без искусственной подмены текста в UI: распознавание доходит до Result,
            // текст реально отображается в resultTextView и очищается обычным закрытием.
            Native.setFaultInject(false, false);
            sendCapabilities(true, guard, inst);
            Native.setActivityVisible(true);
            resetNativeSession(inst);
            waitNotBusy(2000);
            TextView resultView = panelTextView(panel, "resultTextView");
            short[] speechPcm = loadTestSpeechPcm(inst);
            long pcmDurationMs = (speechPcm.length * 1000L) / 16000L;

            Native.setSyntheticCaptureForTest(speechPcm);
            inst.runOnMainSync(panel::startPrivateTrial);
            assertTrue("Приватная проба на реальной речи PCM не дошла до активного захвата",
                    waitForActiveCapture(8000));
            syncBridge(inst);
            JSONObject trialActive = Native.getLastState();
            assertTrue("Проба должна идти в реальном приватном (RAM-only) режиме после старта: "
                            + trialActive,
                    Native.isPrivate(trialActive));
            assertTrue("Не дождались подачи всей речи PCM в приватной пробе",
                    waitForRecordingElapsed(pcmDurationMs + 700L, 15_000L));

            Button stopButton = findShownButtonByText(panel, "Стоп");
            assertNotNull("Кнопка «Стоп» должна быть видна во время приватной пробы", stopButton);
            inst.runOnMainSync(stopButton::performClick);
            JSONObject trialState = waitForResultOrError(30_000L);
            assertNotNull("Приватная проба на реальной речи PCM не завершилась", trialState);
            assertEquals("Приватная проба с реальной речью должна завершиться Result: " + trialState,
                    "Result", trialState.optString("state", ""));
            assertFalse("Приватная проба осталась активной после Stop", isBusy(trialState));
            assertFalse("Захват пробы не освобождён после Stop", Native.isCapturing());
            JSONObject trialRec = trialState.optJSONObject("recording");
            assertNotNull("Нет объекта recording в результате приватной пробы", trialRec);
            assertTrue("Приватный результат должен быть RAM-only (SkippedPrivate): " + trialRec,
                    trialRec.optBoolean("privateMode")
                            && "SkippedPrivate".equals(trialRec.optString("saveStatus", "")));
            String sessionText = trialRec.optString("fullText", "");
            assertFalse("Реальная речь PCM должна распознаться в непустой текст",
                    sessionText.trim().isEmpty());
            syncBridge(inst);
            assertEquals("Распознанный текст должен отобразиться в UI без искусственного setText",
                    sessionText, resultView.getText().toString());

            // Обычное закрытие результата через кнопку UI («Назад» / Закрыть результат):
            // само приложение должно отправить DismissResult и очистить UI/память.
            Button dismissButton = findShownButtonByDescContaining(panel, "Закрыть результат");
            assertNotNull("Не найдена кнопка обычного закрытия приватного результата", dismissButton);
            inst.runOnMainSync(dismissButton::performClick);
            syncBridge(inst);
            assertLastStateWithoutPhrase(PRIVATE_PHRASE, sessionText);
            assertNoPhraseInViews(activity.getWindow().getDecorView(), PRIVATE_PHRASE);
            assertNoPhraseInViews(activity.getWindow().getDecorView(), sessionText);
            assertFalse("FLAG_SECURE не снят после обычного закрытия приватного результата",
                    panel.isSecureNeeded() || secureFlags(activity) != 0);

            // Приватная диктовка (PrivateOnce) на реальной речи PCM:
            // включение приватного режима, проверка реального privateMode после старта,
            // блокировка во время активного захвата без ручной очистки UI.
            Native.setSyntheticCaptureForTest(speechPcm);
            waitNotBusy(2000);
            inst.runOnMainSync(() -> panel.setPrivateOnce(true));
            syncBridge(inst);
            assertTrue("PrivateOnce не включился перед стартом диктовки", panel.isPrivateOnce());
            inst.runOnMainSync(panel::startFromScreen);
            assertTrue("Приватная диктовка на реальной речи PCM не дошла до активного захвата",
                    waitForActiveCapture(8000));
            syncBridge(inst);
            JSONObject dictActive = Native.getLastState();
            assertTrue("Диктовка должна идти в реальном приватном (RAM-only) режиме после старта: "
                            + dictActive,
                    Native.isPrivate(dictActive));
            assertTrue("Приватная диктовка на speech_ru.pcm не удержала активный захват",
                    waitForRecordingElapsed(2200L, 10_000L));
            JSONObject dictBeforeLock = Native.getLastState();
            JSONObject dictBeforeRec = dictBeforeLock == null ? null : dictBeforeLock.optJSONObject("recording");
            String dictPreview = dictBeforeRec == null ? "" : dictBeforeRec.optString("preview", "");

            Native.emergencyStopCapture("lock");
            assertTrue("Захват приватной диктовки не освобождён после блокировки",
                    waitForCaptureStopped(3000));
            syncBridge(inst);
            waitNotBusy(3000);
            assertFalse("Захват продолжил работу после блокировки", Native.isCapturing());

            assertLastStateWithoutPhrase(PRIVATE_PHRASE, sessionText);
            if (!dictPreview.trim().isEmpty()) {
                assertLastStateWithoutPhrase(PRIVATE_PHRASE, dictPreview);
            }
            assertNoPhraseInViews(activity.getWindow().getDecorView(), PRIVATE_PHRASE);
            assertNoPhraseInViews(activity.getWindow().getDecorView(), sessionText);
            if (!dictPreview.trim().isEmpty()) {
                assertNoPhraseInViews(activity.getWindow().getDecorView(), dictPreview);
            }

            // Проверяем диск, кэши, уведомления и журнал после обычного закрытия и блокировки.
            Native.setFaultInject(false, false);
            Native.setSyntheticCaptureForTest(null);
            syncBridge(inst);

            // Буфер не перезаписан приватным результатом: там остаётся только
            // контрольная фраза, установленная самим тестом до сеансов.
            assertEquals("Приложение перезаписало буфер приватным результатом",
                    PRIVATE_PHRASE, clipboardText(clipboard));

            Map<String, String> afterNoBackup = snapshot(noBackup);
            assertEquals("Приватная проба/диктовка изменила noBackupFilesDir",
                    beforeNoBackup, afterNoBackup);
            assertNoForbiddenNewFiles(beforeCache, snapshot(cache));
            assertNoForbiddenNewFiles(beforeCodeCache, snapshot(codeCache));

            assertNoPhrase(noBackup, PRIVATE_PHRASE);
            assertNoPhrase(cache, PRIVATE_PHRASE);
            assertNoPhrase(codeCache, PRIVATE_PHRASE);
            assertNoPhrase(sharedPrefs, PRIVATE_PHRASE);
            assertNoPhrase(noBackup, sessionText);
            assertNoPhrase(cache, sessionText);
            assertNoPhrase(codeCache, sessionText);
            assertNoPhrase(sharedPrefs, sessionText);

            assertNotificationsClean(app, PRIVATE_PHRASE);
            assertNotificationsClean(app, sessionText);
            assertLogcatClean(inst, PRIVATE_PHRASE);
            if (sessionText.trim().length() >= 4) {
                assertLogcatClean(inst, sessionText);
            }
        } finally {
            Native.setFaultInject(false, false);
            Native.setSyntheticCaptureForTest(null);
            setStaticBoolean(Native.class, "autoBlocked", false);
            resetNativeSession(inst);
            waitForCaptureStopped(3000);
            waitNotBusy(3000);
            restoreClipboard(clipboard, originalClip, originalText);
            closeMain(inst, activity);
            restoreCapabilities(inst, guard);
        }
    }

    @Test
    public void faultInjectionFailsWithoutMicrophone() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        Native.init(app);
        JSONObject ready = waitForModelReady(MODEL_WAIT_MS);
        assertEquals("Модель не готова для проверки T018",
                "Ready", ready == null ? "" : ready.optString("modelState", ""));

        PermissionGuard guard = new PermissionGuard(app);
        Activity activity = null;
        try {
            activity = launchMain(inst);
            waitForSettled(MODEL_WAIT_MS);
            syncBridge(inst);
            Panel panel = findPanel(activity.getWindow().getDecorView());
            assertNotNull("Панель Dictor не найдена", panel);

            Native.setFaultInject(true, false);
            sendCapabilities(true, guard, inst);
            Native.setActivityVisible(true);
            resetNativeSession(inst);
            waitNotBusy(2000);

            long startFault = SystemClock.uptimeMillis();
            inst.runOnMainSync(panel::startPrivateTrial);
            inst.waitForIdleSync();
            JSONObject afterFault = waitForState("Error", 3000);
            long faultElapsed = SystemClock.uptimeMillis() - startFault;
            assertNotNull(afterFault);
            assertFalse("После искусственного отказа захват продолжился",
                    isBusy(afterFault));
            assertEquals("Искусственный отказ до захвата должен завершить сессию ошибкой",
                    "Error", afterFault.optString("state", ""));
            // #20: в snapshot() Rust поле errorMessage лежит внутри recording,
            // а не на верхнем уровне снимка.
            JSONObject recording = afterFault.optJSONObject("recording");
            assertNotNull("В снимке состояния нет объекта recording", recording);
            String message = recording.optString("errorMessage", "");
            assertTrue("Ожидалась ошибка захвата E03: " + message,
                    message.contains("E03") || message.contains("микрофон")
                            || message.contains("запис"));
            assertFalse("MicService не должен работать без захвата", isMicServiceRunning());
            assertTrue("Отказ до захвата занял слишком долго: " + faultElapsed + " мс",
                    faultElapsed <= 5000);

            // Автоповтора нет: состояние и сервис остаются спокойными.
            SystemClock.sleep(700);
            JSONObject later = Native.getLastState();
            assertNotNull(later);
            assertEquals("После искусственного отказа состояние изменилось само",
                    "Error", later.optString("state", ""));
            assertFalse("MicService сам перезапустился", isMicServiceRunning());
        } finally {
            Native.setFaultInject(false, false);
            resetNativeSession(inst);
            closeMain(inst, activity);
            restoreCapabilities(inst, guard);
        }
    }

    @Test
    public void emergencyStopIsImmediateAndDoesNotAutoRestart() throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        Context app = appContext();
        Native.init(app);
        JSONObject ready = waitForModelReady(MODEL_WAIT_MS);
        assertEquals("Модель не готова для проверки активной аварийной остановки",
                "Ready", ready == null ? "" : ready.optString("modelState", ""));

        PermissionGuard guard = new PermissionGuard(app);
        Activity activity = null;
        try {
            activity = launchMain(inst);
            waitForSettled(MODEL_WAIT_MS);
            syncBridge(inst);
            // Аварийная остановка проверяется на реальном активном захвате AudioRecord
            // через MicService по пути плавающей кнопки (без setSyntheticCaptureForTest).
            Native.setFaultInject(false, false);
            Native.setSyntheticCaptureForTest(null);
            sendCapabilities(true, guard, inst);
            grantOverlayAndMicChannel(app, guard, inst);
            resetNativeSession(inst);
            waitNotBusy(2000);
            setStaticBoolean(Native.class, "autoBlocked", false);
            Native.setOverlayVisible(true);
            syncBridge(inst);

            Native.down(true, Native.json("source", "bubble", "privateMode", true), null);
            assertTrue("Активный захват плавающей кнопки не начался на реальном AudioRecord",
                    waitForActiveCapture(8000));
            Native.Capture active = captureNow();
            assertNotNull("Нет активного захвата перед аварийной остановкой", active);
            assertNotNull("Ожидался реальный AudioRecord, а не синтетический захват", active.record);
            assertFalse("AudioRecord не должен быть освобождён до остановки",
                    isCaptureReleased(active));
            assertTrue("MicService не запустился при активном захвате кнопки",
                    isMicServiceRunning());
            assertSame("micAttempt с чужим поколением ошибочно нашёл захват",
                    null, Native.micAttempt(active.gen + 1, active.id, active.attempt));
            assertSame("micAttempt с чужим attempt ошибочно нашёл захват",
                    null, Native.micAttempt(active.gen, active.id, active.attempt + 1));

            // Устаревшие действия уведомления с чужим attempt/поколением отклоняются:
            // MicService не находит такую попытку и не останавливает текущий захват.
            sendStaleMicAction(app, active.gen + 1, active.id, active.attempt, "Stop");
            SystemClock.sleep(350);
            assertTrue("Захват остановлен устаревшим действием уведомления (чужое поколение)",
                    Native.isCapturing());
            assertSame("Захват после устаревшего Stop подменён", active, captureNow());
            assertNotNull("AudioRecord освобождён после устаревшего Stop", active.record);
            assertFalse("AudioRecord помечен освобождённым после устаревшего Stop",
                    isCaptureReleased(active));
            sendStaleMicAction(app, active.gen, active.id, active.attempt + 1, "Cancel");
            SystemClock.sleep(350);
            assertTrue("Захват остановлен устаревшим действием уведомления (чужой attempt)",
                    Native.isCapturing());
            assertSame("Захват после устаревшего Cancel подменён", active, captureNow());
            assertNotNull("AudioRecord освобождён после устаревшего Cancel", active.record);
            assertTrue("MicService остановлен устаревшим действием уведомления",
                    isMicServiceRunning());

            // Аварийная остановка реального AudioRecord: полное освобождение
            // (record == null, released == true, audioOwned == false) ≤ 500 мс.
            long startEmergency = SystemClock.uptimeMillis();
            Native.emergencyStopCapture("test");
            boolean releasedInTime = waitForCaptureReleased(active, 500);
            long emergencyElapsed = SystemClock.uptimeMillis() - startEmergency;
            assertTrue("Реальный AudioRecord не освобождён за 500 мс: прошло "
                            + emergencyElapsed + " мс, isCapturing=" + Native.isCapturing()
                            + ", released=" + isCaptureReleased(active),
                    releasedInTime && emergencyElapsed <= 500);
            assertFalse("Захват остался активным после аварийной остановки",
                    Native.isCapturing());
            assertNull("Поле AudioRecord не обнулено после аварийной остановки", active.record);
            assertTrue("Автоповтор не заблокирован после аварийной остановки",
                    staticBoolean(Native.class, "autoBlocked"));
            assertTrue("MicService не остановлен после аварийной остановки",
                    waitForMicServiceStopped(3000));

            // Посторонние команды и ожидание не снимают запрет и не запускают захват.
            Native.refreshCapabilities();
            syncBridge(inst);
            SystemClock.sleep(700);
            assertTrue("Запрет автоповтора снят без явного действия человека",
                    staticBoolean(Native.class, "autoBlocked"));
            assertFalse("Захват возобновился сам", Native.isCapturing());
            JSONObject later = Native.getLastState();
            assertNotNull(later);
            assertFalse("После аварийной остановки сессия сама возобновилась: " + later,
                    isBusy(later));
            assertFalse("MicService сам перезапустился", isMicServiceRunning());

            // Потеря канала уведомлений во время активного реального захвата: MicService.watch
            // замечает недоступность прямого микрофона и прерывает захват, не оставляя его висеть.
            setStaticBoolean(Native.class, "autoBlocked", false);
            Native.setSyntheticCaptureForTest(null);
            Native.down(true, Native.json("source", "bubble", "privateMode", true), null);
            assertTrue("Второй активный захват не начался на реальном AudioRecord",
                    waitForActiveCapture(8000));
            Native.Capture second = captureNow();
            assertNotNull("Нет второго активного захвата AudioRecord", second);
            assertNotNull("Во втором захвате ожидался реальный AudioRecord", second.record);
            assertTrue("MicService не запустился при втором захвате", isMicServiceRunning());
            NotificationManager manager =
                    (NotificationManager) app.getSystemService(Context.NOTIFICATION_SERVICE);
            assertNotNull(manager);
            manager.deleteNotificationChannel(MicService.CHANNEL);
            assertTrue("Реальный AudioRecord не освобождён после потери канала уведомлений",
                    waitForCaptureReleased(second, 500));
            assertTrue("MicService не остановлен после потери канала",
                    waitForMicServiceStopped(3000));
            // Канал пересоздаётся для остальных тестов тем же кодом, что использует приложение.
            MicService.ensureChannel(app);
            assertNotNull("Канал MicService не пересоздан после потери",
                    manager.getNotificationChannel(MicService.CHANNEL));

            syncBridge(inst);
            SystemClock.sleep(700);
            assertFalse("Захват возобновился сам после потери канала", Native.isCapturing());
            JSONObject settled = Native.getLastState();
            assertFalse("Сессия сама возобновилась после потери канала: " + settled,
                    isBusy(settled));
            assertFalse("MicService сам перезапустился после потери канала",
                    isMicServiceRunning());
        } finally {
            Native.setFaultInject(false, false);
            Native.setSyntheticCaptureForTest(null);
            Native.setOverlayVisible(false);
            MicService.ensureChannel(app);
            setStaticBoolean(Native.class, "autoBlocked", false);
            resetNativeSession(inst);
            waitForCaptureStopped(3000);
            waitNotBusy(3000);
            closeMain(inst, activity);
            restoreCapabilities(inst, guard);
        }
    }

    // ---------- запуск/поиск/состояние ----------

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

    private static Panel findPanel(View root) {
        for (View v : allViews(root)) {
            if (v instanceof Panel) return (Panel) v;
        }
        return null;
    }

    private static Button findShownButtonByText(View root, String text) {
        for (View v : allViews(root)) {
            if (!(v instanceof Button) || !v.isShown()) continue;
            Button b = (Button) v;
            if (text.equals(b.getText().toString())) return b;
        }
        return null;
    }

    private static Button findShownButtonByDescContaining(View root, String needle) {
        for (View v : allViews(root)) {
            if (!(v instanceof Button) || !v.isShown()) continue;
            CharSequence d = v.getContentDescription();
            if (d != null && d.toString().contains(needle)) return (Button) v;
        }
        return null;
    }

    private static int secureFlags(Activity activity) {
        return activity.getWindow().getAttributes().flags & WindowManager.LayoutParams.FLAG_SECURE;
    }

    // ---------- состояние Native/Rust ----------

    private static boolean isBusy(JSONObject state) {
        if (state == null) return false;
        String st = state.optString("state", "");
        return "Starting".equals(st) || "Recording".equals(st) || "Finishing".equals(st);
    }

    private static boolean isBusyNow() {
        return isBusy(Native.getLastState());
    }

    private static void waitNotBusy(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end && isBusyNow()) {
            SystemClock.sleep(50);
        }
    }

    private static JSONObject waitForIdleOrError(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        JSONObject last = Native.getLastState();
        while (SystemClock.uptimeMillis() < end) {
            last = Native.getLastState();
            if (last != null && !isBusy(last)) return last;
            SystemClock.sleep(50);
        }
        return last;
    }

    private static JSONObject waitForModelReady(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        JSONObject last = Native.getLastState();
        while (SystemClock.uptimeMillis() < end) {
            last = Native.getLastState();
            if (last != null) {
                String ms = last.optString("modelState", "");
                if ("Ready".equals(ms) || "Error".equals(ms)) return last;
            }
            SystemClock.sleep(100);
        }
        return last;
    }

    private static void waitForSettled(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            JSONObject s = Native.getLastState();
            if (s != null) {
                String ms = s.optString("modelState", "");
                if (!s.optBoolean("pending", false)
                        && !"Cold".equals(ms) && !"Preparing".equals(ms)) {
                    return;
                }
            }
            SystemClock.sleep(100);
        }
    }

    private static JSONObject waitForState(String expected, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        JSONObject state;
        do {
            state = Native.getLastState();
            if (state != null && expected.equals(state.optString("state"))) return state;
            SystemClock.sleep(50);
        } while (SystemClock.uptimeMillis() < end);
        return state;
    }

    private static JSONObject waitForResultOrError(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        JSONObject state;
        do {
            state = Native.getLastState();
            if (state != null) {
                String name = state.optString("state", "");
                if ("Result".equals(name) || "Error".equals(name)) return state;
            }
            SystemClock.sleep(100);
        } while (SystemClock.uptimeMillis() < end);
        return state;
    }

    // Активный захват: устройство открыто, а состояние — Recording.
    private static boolean waitForActiveCapture(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            JSONObject s = Native.getLastState();
            if (Native.isCapturing() && s != null && "Recording".equals(s.optString("state", ""))) {
                return true;
            }
            SystemClock.sleep(50);
        }
        return false;
    }

    private static boolean waitForRecordingElapsed(long targetElapsedMs, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            JSONObject s = Native.getLastState();
            JSONObject rec = s == null ? null : s.optJSONObject("recording");
            if (rec != null && rec.optLong("elapsedMs", 0) >= targetElapsedMs) {
                return true;
            }
            if (!Native.isCapturing()) return false;
            SystemClock.sleep(50);
        }
        return false;
    }

    private static boolean isCaptureReleased(Native.Capture c) {
        if (c == null) return true;
        try {
            boolean released;
            synchronized (c) {
                Field fRel = Native.Capture.class.getDeclaredField("released");
                fRel.setAccessible(true);
                released = fRel.getBoolean(c) && c.record == null;
            }
            Field fMic = Native.class.getDeclaredField("MIC");
            fMic.setAccessible(true);
            Object micLock = fMic.get(null);
            boolean audioOwned;
            synchronized (micLock) {
                Field fOwned = Native.Capture.class.getDeclaredField("audioOwned");
                fOwned.setAccessible(true);
                audioOwned = fOwned.getBoolean(c);
            }
            return released && !audioOwned;
        } catch (Exception e) {
            return false;
        }
    }

    private static boolean waitForCaptureReleased(Native.Capture c, long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() <= end) {
            if (!Native.isCapturing() && isCaptureReleased(c)) return true;
            SystemClock.sleep(5);
        }
        return !Native.isCapturing() && isCaptureReleased(c);
    }

    private static short[] loadTestSpeechPcm(Instrumentation inst) throws IOException {
        try (InputStream in = inst.getContext().getAssets().open("speech_ru.pcm")) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            byte[] bytes = out.toByteArray();
            assertTrue("speech_ru.pcm пустой или нечётной длины",
                    bytes.length >= 3200 && bytes.length % 2 == 0);
            short[] samples = new short[bytes.length / 2];
            for (int i = 0; i < samples.length; i++) {
                int lo = bytes[2 * i] & 0xFF;
                int hi = bytes[2 * i + 1];
                samples[i] = (short) ((hi << 8) | lo);
            }
            return samples;
        }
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

    private static boolean waitForCaptureStopped(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            if (!Native.isCapturing()) return true;
            SystemClock.sleep(25);
        }
        return !Native.isCapturing();
    }

    private static boolean waitForMicServiceStopped(long timeoutMs) {
        long end = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < end) {
            if (!isMicServiceRunning()) return true;
            SystemClock.sleep(50);
        }
        return !isMicServiceRunning();
    }

    private static Native.Capture captureNow() throws Exception {
        Field f = Native.class.getDeclaredField("capture");
        f.setAccessible(true);
        return (Native.Capture) f.get(null);
    }

    // Тон 440 Гц на 16 кГц: синтетический PCM для Native.setSyntheticCaptureForTest.
    // Поток синтетического захвата подаёт блоки по 640 сэмплов с паузой ~40 мс,
    // поэтому такой буфер держит захват активным примерно столько секунд, сколько заказано.
    private static short[] syntheticTonePcm(int seconds) {
        short[] samples = new short[16000 * seconds];
        for (int i = 0; i < samples.length; i++) {
            samples[i] = (short) (8000 * Math.sin(2 * Math.PI * 440 * i / 16000.0));
        }
        return samples;
    }

    private static TextView panelTextView(Panel panel, String fieldName) throws Exception {
        Field f = Panel.class.getDeclaredField(fieldName);
        f.setAccessible(true);
        return (TextView) f.get(panel);
    }

    private static void assertLastStateWithoutPhrase(String phrase, String sessionText)
            throws Exception {
        long end = SystemClock.uptimeMillis() + 5000;
        JSONObject s;
        do {
            Native.send("Poll", "", new JSONObject());
            SystemClock.sleep(120);
            s = Native.getLastState();
        } while (SystemClock.uptimeMillis() < end && s != null
                && (s.toString().contains(phrase)
                        || !sessionText.isEmpty() && s.toString().contains(sessionText)));
        if (s != null) {
            assertFalse("Приватная фраза осталась в Native.getLastState() после выхода",
                    s.toString().contains(phrase));
            if (!sessionText.isEmpty()) {
                assertFalse("Текст приватного сеанса остался в Native.getLastState() после выхода",
                        s.toString().contains(sessionText));
            }
        }
    }

    private static void assertNoPhraseInViews(View root, String phrase) {
        for (View v : allViews(root)) {
            if (v instanceof TextView) {
                String text = ((TextView) v).getText().toString();
                assertFalse("Приватная фраза осталась в TextView после выхода: " + text,
                        text.contains(phrase));
            }
        }
    }

    // Действие уведомления MicService с чужими gen/attempt: такой intent не должен
    // находить текущую попытку (Native.micAttempt возвращает null) и останавливать захват.
    private static void sendStaleMicAction(Context app, long gen, String id, long attempt,
                                           String action) {
        Intent intent = new Intent(app, MicService.class);
        intent.setAction(action);
        intent.putExtra("gen", gen);
        intent.putExtra("id", id);
        intent.putExtra("attempt", attempt);
        app.startService(intent);
    }

    private static String executeShellOutput(String command) throws Exception {
        Instrumentation inst = InstrumentationRegistry.getInstrumentation();
        ParcelFileDescriptor fd = inst.getUiAutomation().executeShellCommand(command);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        try (InputStream result = new ParcelFileDescriptor.AutoCloseInputStream(fd)) {
            byte[] buffer = new byte[1024];
            int n;
            while ((n = result.read(buffer)) != -1) out.write(buffer, 0, n);
        }
        return out.toString(StandardCharsets.UTF_8.name());
    }

    private static void executeShellQuiet(String command) throws Exception {
        executeShellOutput(command);
    }

    private static String readAppOpMode(String target, String op, boolean uidScope) throws Exception {
        String output = executeShellOutput("appops get " + target + " " + op);
        String needle = op + ":";
        for (String rawLine : output.split("\\r?\\n")) {
            String line = rawLine.trim();
            if (line.isEmpty()) continue;
            if (!uidScope && line.toLowerCase(Locale.ROOT).startsWith("uid mode:")) continue;
            int idx = line.indexOf(needle);
            if (idx < 0) continue;
            String rest = line.substring(idx + needle.length()).trim();
            if (rest.isEmpty()) continue;
            String mode = rest.split("[;\\s,]+")[0].toLowerCase(Locale.ROOT);
            if ("allow".equals(mode) || "ignore".equals(mode) || "deny".equals(mode)
                    || "errored".equals(mode) || "default".equals(mode)
                    || "foreground".equals(mode)) {
                return mode;
            }
        }
        return "default";
    }

    private static final class PermissionGuard {
        final String pkg;
        final int uid;
        boolean micCaptured, origMicGranted;
        String origMicUidOp, origMicPkgOp;
        boolean notifCaptured, origNotifGranted;
        String origNotifUidOp, origNotifPkgOp;
        boolean overlayCaptured;
        String origOverlayUidOp, origOverlayPkgOp;

        PermissionGuard(Context app) {
            this.pkg = app.getPackageName();
            this.uid = app.getApplicationInfo().uid;
        }

        void ensureMic(Context app) throws Exception {
            if (!micCaptured) {
                origMicGranted = Native.hasMicPermission(app);
                origMicUidOp = readAppOpMode("--uid " + uid, "RECORD_AUDIO", true);
                origMicPkgOp = readAppOpMode(pkg, "RECORD_AUDIO", false);
                micCaptured = true;
            }
            if (!Native.hasMicPermission(app)) {
                executeShellQuiet("pm grant " + pkg + " " + Manifest.permission.RECORD_AUDIO);
            }
        }

        void ensureNotif(Context app) throws Exception {
            if (Build.VERSION.SDK_INT < 33) return;
            if (!notifCaptured) {
                origNotifGranted = app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                        == PackageManager.PERMISSION_GRANTED;
                origNotifUidOp = readAppOpMode("--uid " + uid, "POST_NOTIFICATIONS", true);
                origNotifPkgOp = readAppOpMode(pkg, "POST_NOTIFICATIONS", false);
                notifCaptured = true;
            }
            if (!Native.hasNotifPermission(app)) {
                executeShellQuiet("pm grant " + pkg + " " + Manifest.permission.POST_NOTIFICATIONS);
            }
        }

        void ensureOverlay(Context app) throws Exception {
            if (!overlayCaptured) {
                origOverlayUidOp = readAppOpMode("--uid " + uid, "SYSTEM_ALERT_WINDOW", true);
                origOverlayPkgOp = readAppOpMode(pkg, "SYSTEM_ALERT_WINDOW", false);
                overlayCaptured = true;
            }
            if (!Native.hasOverlayPermission(app)) {
                executeShellQuiet("appops set --uid " + uid + " SYSTEM_ALERT_WINDOW allow");
                executeShellQuiet("appops set " + pkg + " SYSTEM_ALERT_WINDOW allow");
            }
        }

        void restore(Context app) {
            try {
                if (overlayCaptured) {
                    executeShellQuiet("appops set --uid " + uid + " SYSTEM_ALERT_WINDOW " + origOverlayUidOp);
                    executeShellQuiet("appops set " + pkg + " SYSTEM_ALERT_WINDOW " + origOverlayPkgOp);
                }
            } catch (Exception ignored) {}
            try {
                if (notifCaptured && Build.VERSION.SDK_INT >= 33) {
                    executeShellQuiet("appops set --uid " + uid + " POST_NOTIFICATIONS " + origNotifUidOp);
                    executeShellQuiet("appops set " + pkg + " POST_NOTIFICATIONS " + origNotifPkgOp);
                    if (!origNotifGranted && app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                            == PackageManager.PERMISSION_GRANTED) {
                        executeShellQuiet("pm revoke " + pkg + " " + Manifest.permission.POST_NOTIFICATIONS);
                    }
                }
            } catch (Exception ignored) {}
            try {
                if (micCaptured) {
                    executeShellQuiet("appops set --uid " + uid + " RECORD_AUDIO " + origMicUidOp);
                    executeShellQuiet("appops set " + pkg + " RECORD_AUDIO " + origMicPkgOp);
                    if (!origMicGranted && Native.hasMicPermission(app)) {
                        executeShellQuiet("pm revoke " + pkg + " " + Manifest.permission.RECORD_AUDIO);
                    }
                }
            } catch (Exception ignored) {}
        }
    }

    // Для пути плавающей кнопки нужны overlay, уведомления и живой канал MicService:
    // без них Native.canDirectMic ложен и прямой захват честно откажет.
    private static void grantOverlayAndMicChannel(Context app, PermissionGuard guard, Instrumentation inst)
            throws Exception {
        guard.ensureNotif(app);
        guard.ensureOverlay(app);
        NotificationManager manager =
                (NotificationManager) app.getSystemService(Context.NOTIFICATION_SERVICE);
        assertNotNull(manager);
        // Свежий канал с IMPORTANCE_LOW, даже если прежний был удалён пользователем/тестом.
        manager.deleteNotificationChannel(MicService.CHANNEL);
        MicService.ensureChannel(app);
        Native.refreshCapabilities();
        syncBridge(inst);
        assertTrue("Прямой микрофон недоступен: mic=" + Native.hasMicPermission(app)
                        + " overlay=" + Native.hasOverlayPermission(app)
                        + " notif=" + Native.hasNotifPermission(app)
                        + " channel=" + (manager.getNotificationChannel(MicService.CHANNEL) != null),
                Native.canDirectMic(app));
    }

    private static CharSequence clipText(ClipData clip) {
        return clip == null || clip.getItemCount() == 0 ? null : clip.getItemAt(0).getText();
    }

    private static String clipboardText(ClipboardManager clipboard) {
        CharSequence text = clipText(clipboard.getPrimaryClip());
        return text == null ? null : text.toString();
    }

    private static void setClipboardOnMain(Instrumentation inst, ClipboardManager clipboard, ClipData clip) {
        inst.runOnMainSync(() -> clipboard.setPrimaryClip(clip));
    }

    private static void restoreClipboard(ClipboardManager clipboard, ClipData original, CharSequence text) {
        InstrumentationRegistry.getInstrumentation().runOnMainSync(() -> {
            if (original != null) clipboard.setPrimaryClip(original);
            else if (android.os.Build.VERSION.SDK_INT >= 28) clipboard.clearPrimaryClip();
            else clipboard.setPrimaryClip(ClipData.newPlainText("", text == null ? "" : text));
        });
    }

    private static void assertLogcatClean(Instrumentation inst, String phrase) throws IOException {
        ParcelFileDescriptor fd = inst.getUiAutomation().executeShellCommand("logcat -d");
        try (BufferedReader log = new BufferedReader(new InputStreamReader(
                new ParcelFileDescriptor.AutoCloseInputStream(fd), StandardCharsets.UTF_8))) {
            String line;
            while ((line = log.readLine()) != null) {
                assertFalse("Тестовая приватная фраза попала в системный журнал", line.contains(phrase));
            }
        }
    }

    private static void sendCapabilities(boolean micPerm, PermissionGuard guard, Instrumentation inst)
            throws Exception {
        Context app = appContext();
        if (micPerm) {
            guard.ensureMic(app);
            assertTrue("Тесту требуется разрешение на микрофон", Native.hasMicPermission(app));
        }
        Native.refreshCapabilities();
        syncBridge(inst);
    }

    private static void restoreCapabilities(Instrumentation inst, PermissionGuard guard) {
        if (guard != null) guard.restore(appContext());
        Native.refreshCapabilities();
        syncBridge(inst);
    }

    private static void resetNativeSession(Instrumentation inst) {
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
            syncBridge(inst);
        } catch (Exception ignored) {}
    }

    private static boolean isMicServiceRunning() {
        try {
            Class<?> c = Class.forName("app.dictor.local.MicService");
            Method m = c.getDeclaredMethod("isRunning");
            m.setAccessible(true);
            Object result = m.invoke(null);
            return result instanceof Boolean && (Boolean) result;
        } catch (Exception e) {
            return false;
        }
    }

    private static boolean staticBoolean(Class<?> cls, String name) throws Exception {
        Field f = cls.getDeclaredField(name);
        f.setAccessible(true);
        return f.getBoolean(null);
    }

    private static void setStaticBoolean(Class<?> cls, String name, boolean value) {
        try {
            Field f = cls.getDeclaredField(name);
            f.setAccessible(true);
            f.setBoolean(null, value);
        } catch (Exception ignored) {}
    }

    // ---------- хранилище и кэши ----------

    private static Map<String, String> snapshot(File root) throws Exception {
        Map<String, String> out = new TreeMap<>();
        if (root != null && root.exists()) {
            collectFileHashes(root, "", out);
        }
        return out;
    }

    private static void collectFileHashes(File file, String prefix, Map<String, String> out)
            throws Exception {
        if (file.isDirectory()) {
            File[] children = file.listFiles();
            if (children == null) return;
            for (File child : children) {
                String rel = prefix.isEmpty() ? child.getName() : prefix + "/" + child.getName();
                collectFileHashes(child, rel, out);
            }
        } else if (file.isFile()) {
            out.put(prefix, file.length() + ":" + sha256(file));
        }
    }

    private static String sha256(File file) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] buffer = new byte[8192];
        try (InputStream in = new FileInputStream(file)) {
            int n;
            while ((n = in.read(buffer)) > 0) digest.update(buffer, 0, n);
        }
        byte[] hash = digest.digest();
        StringBuilder sb = new StringBuilder(hash.length * 2);
        for (byte b : hash) sb.append(String.format("%02x", b));
        return sb.toString();
    }

    private static void assertNoForbiddenNewFiles(Map<String, String> before,
                                                  Map<String, String> after) {
        for (Map.Entry<String, String> e : after.entrySet()) {
            if (isIndexOrPcm(e.getKey())) {
                assertEquals("В кэше появился/изменился индексный или .pcm файл: " + e.getKey(),
                        before.get(e.getKey()), e.getValue());
            }
        }
    }

    private static boolean isIndexOrPcm(String relativePath) {
        String name = relativePath;
        int slash = Math.max(name.lastIndexOf('/'), name.lastIndexOf('\\'));
        if (slash >= 0) name = name.substring(slash + 1);
        String lower = name.toLowerCase();
        return lower.endsWith(".pcm") || lower.contains("index") || lower.contains("entry");
    }

    private static void assertNoPhrase(File dir, String phrase) throws Exception {
        if (dir == null || !dir.exists()) return;
        byte[] needle = phrase.getBytes(StandardCharsets.UTF_8);
        assertNoPhraseIn(dir, needle);
    }

    private static void assertNoPhraseIn(File file, byte[] needle) throws Exception {
        if (file.isDirectory()) {
            File[] children = file.listFiles();
            if (children == null) return;
            for (File child : children) assertNoPhraseIn(child, needle);
        } else if (file.isFile()) {
            assertFalse("Тестовая приватная фраза найдена в файле: " + file.getAbsolutePath(),
                    containsBytes(file, needle));
        }
    }

    private static boolean containsBytes(File file, byte[] needle) throws IOException {
        if (needle.length == 0) return true;
        byte[] buf = new byte[8192];
        byte[] tail = new byte[0];
        try (InputStream in = new FileInputStream(file)) {
            int n;
            while ((n = in.read(buf)) > 0) {
                byte[] window = new byte[tail.length + n];
                System.arraycopy(tail, 0, window, 0, tail.length);
                System.arraycopy(buf, 0, window, tail.length, n);
                if (indexOf(window, needle) >= 0) return true;
                int keep = Math.min(needle.length - 1, window.length);
                tail = new byte[keep];
                System.arraycopy(window, window.length - keep, tail, 0, keep);
            }
        }
        return false;
    }

    private static int indexOf(byte[] data, byte[] pattern) {
        outer:
        for (int i = 0; i <= data.length - pattern.length; i++) {
            for (int j = 0; j < pattern.length; j++) {
                if (data[i + j] != pattern[j]) continue outer;
            }
            return i;
        }
        return -1;
    }

    // ---------- уведомления ----------

    private static void assertNotificationsClean(Context app, String phrase) {
        NotificationManager nm =
                (NotificationManager) app.getSystemService(Context.NOTIFICATION_SERVICE);
        assertNotNull(nm);
        List<NotificationChannel> channels = nm.getNotificationChannels();
        boolean sawMic = false;
        if (channels != null) {
            for (NotificationChannel ch : channels) {
                String name = ch.getName() == null ? "" : ch.getName().toString();
                CharSequence desc = ch.getDescription();
                String description = desc == null ? "" : desc.toString();
                assertFalse("Приватная фраза в названии канала " + ch.getId(),
                        name.contains(phrase));
                assertFalse("Приватная фраза в описании канала " + ch.getId(),
                        description.contains(phrase));
                if (MIC_CHANNEL.equals(ch.getId())) {
                    sawMic = true;
                    assertEquals("Канал MicService должен скрывать текст на экране блокировки",
                            Notification.VISIBILITY_PRIVATE, ch.getLockscreenVisibility());
                }
                if (BUBBLE_CHANNEL.equals(ch.getId())) {
                    assertFalse("Канал плавающей кнопки не должен содержать приватный текст",
                            name.contains(phrase) || description.contains(phrase));
                }
            }
        }
        assertTrue("Канал MicService (dictor_mic) не создан", sawMic);

        StatusBarNotification[] active = nm.getActiveNotifications();
        if (active != null) {
            for (StatusBarNotification sbn : active) {
                if (sbn == null || sbn.getNotification() == null) continue;
                assertNotificationClean(sbn.getNotification(), phrase);
            }
        }
    }

    private static void assertNotificationClean(Notification n, String phrase) {
        if (n == null) return;
        if (n.tickerText != null) {
            assertFalse("Приватная фраза в tickerText уведомления",
                    n.tickerText.toString().contains(phrase));
        }
        Bundle extras = n.extras;
        if (extras == null) return;
        checkText(extras.getCharSequence(Notification.EXTRA_TITLE), phrase, "title");
        checkText(extras.getCharSequence(Notification.EXTRA_TEXT), phrase, "text");
        checkText(extras.getCharSequence(Notification.EXTRA_BIG_TEXT), phrase, "bigText");
        checkText(extras.getCharSequence(Notification.EXTRA_SUB_TEXT), phrase, "subText");
        checkText(extras.getCharSequence(Notification.EXTRA_SUMMARY_TEXT), phrase, "summaryText");
        CharSequence[] lines = extras.getCharSequenceArray(Notification.EXTRA_TEXT_LINES);
        if (lines != null) {
            for (CharSequence line : lines) checkText(line, phrase, "textLines");
        }
    }

    private static void checkText(CharSequence value, String phrase, String field) {
        if (value == null) return;
        assertFalse("Приватная фраза в уведомлении (" + field + ")",
                value.toString().contains(phrase));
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
}
