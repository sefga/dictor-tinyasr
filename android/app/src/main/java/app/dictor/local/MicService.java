package app.dictor.local;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.*;
import android.service.notification.StatusBarNotification;

public final class MicService extends Service {
    static final String CHANNEL = "dictor_mic";
    private static final int NOTIF = 4211;
    private static final String START = "START", STOP = "Stop", CANCEL = "Cancel", LOST = "LOST";
    private static final Handler UI = new Handler(Looper.getMainLooper());
    private static volatile MicService foreground;
    private Native.Capture session;
    private long deadline;
    private int lastStartId;
    private boolean confirmed;

    private final Runnable watch = new Runnable() {
        @Override
        public void run() {
            Native.Capture c = session;
            if (c == null) return;
            if (Native.micAttempt(c.gen, c.id, c.attempt) != c) {
                stopSelfResult(lastStartId);
                return;
            }
            if (!Native.canDirectMic(MicService.this)) {
                fail("notification");
                return;
            }
            if (notificationVisible(MicService.this, c)) {
                if (!confirmed) {
                    confirmed = true;
                    Native.micReady(c);
                }
            } else if (confirmed || SystemClock.elapsedRealtime() >= deadline) {
                fail("notification");
                return;
            }
            UI.removeCallbacks(this);
            UI.postDelayed(this, 150);
        }
    };

    private final BroadcastReceiver changes = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            watch.run();
        }
    };

    static void ensureChannel(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) return;
        NotificationChannel channel = new NotificationChannel(CHANNEL, "Диктовка", NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        channel.setSound(null, null);
        channel.enableVibration(false);
        channel.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE);
        manager.createNotificationChannel(channel);
    }

    static boolean start(Context context, Native.Capture capture) {
        try {
            return Native.canDirectMic(context)
                    && context.startForegroundService(intent(context, START, capture)) != null;
        } catch (RuntimeException e) {
            return false;
        }
    }

    static void finish(Native.Capture capture) {
        UI.post(() -> {
            MicService service = foreground;
            if (service != null && service.session == capture) service.stopSelfResult(service.lastStartId);
        });
    }

    static boolean isRunning() { return foreground != null; }

    @Override
    public void onCreate() {
        super.onCreate();
        Native.init(this);
        IntentFilter filter = new IntentFilter(NotificationManager.ACTION_APP_BLOCK_STATE_CHANGED);
        filter.addAction(NotificationManager.ACTION_NOTIFICATION_CHANNEL_BLOCK_STATE_CHANGED);
        Native.registerReceiver(this, changes, filter);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        lastStartId = startId;
        String action = intent == null ? "" : intent.getAction();
        Native.Capture c = intent == null ? null
                                          : Native.micAttempt(intent.getLongExtra("gen", 0),
                                                    intent.getStringExtra("id"), intent.getLongExtra("attempt", 0));
        if (!START.equals(action)) {
            if (c != null && c == session) {
                if (STOP.equals(action) || CANCEL.equals(action))
                    Native.micAction(c, action);
                else if (LOST.equals(action))
                    fail("notification_removed");
            } else if (session == null)
                stopSelf(startId);
            return START_NOT_STICKY;
        }
        if (c == null) {
            if (session == null) {
                // A cancelled attempt may still have a startForegroundService delivery in flight.
                try {
                    promote(baseNotification().setContentText("Запись завершена").build());
                } catch (RuntimeException ignored) {
                }
                stopSelfResult(startId);
            }
            return START_NOT_STICKY;
        }
        if (c == session) return START_NOT_STICKY;
        session = c;
        confirmed = false;
        try {
            promote(notification(c));
            foreground = this;
            deadline = SystemClock.elapsedRealtime() + 1000;
            watch.run();
        } catch (RuntimeException e) {
            fail("foreground");
        }
        return START_NOT_STICKY;
    }

    static boolean notificationVisible(Context context, Native.Capture c) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) return false;
        try {
            for (StatusBarNotification active : manager.getActiveNotifications()) {
                Bundle extras = active.getNotification().extras;
                if (active.getId() == NOTIF && active.getTag() == null && extras != null
                        && extras.getLong("gen") == c.gen && extras.getLong("attempt") == c.attempt
                        && c.id.equals(extras.getString("id")))
                    return true;
            }
        } catch (RuntimeException ignored) {
        }
        return false;
    }

    private void fail(String reason) {
        if (session != null) Native.micLost(session, reason);
        stopSelfResult(lastStartId);
    }

    private void promote(Notification notification) {
        if (Build.VERSION.SDK_INT >= 30) {
            startForeground(NOTIF, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE);
        } else
            startForeground(NOTIF, notification);
    }

    private Notification.Builder baseNotification() {
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
                                               .setSmallIcon(android.R.drawable.ic_btn_speak_now)
                                               .setContentTitle("Диктовка")
                                               .setOngoing(true)
                                               .setOnlyAlertOnce(true)
                                               .setShowWhen(false)
                                               .setCategory(Notification.CATEGORY_SERVICE)
                                               .setVisibility(Notification.VISIBILITY_PRIVATE);
        if (Build.VERSION.SDK_INT >= 31)
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return builder;
    }

    private Notification notification(Native.Capture c) {
        return baseNotification()
                .setContentText("Управление записью")
                .setExtras(identity(c))
                .setDeleteIntent(action(LOST, c))
                .addAction(new Notification.Action
                                   .Builder(Icon.createWithResource(this, android.R.drawable.ic_media_pause), "Стоп",
                                           action(STOP, c))
                                   .build())
                .addAction(
                        new Notification.Action
                                .Builder(Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel),
                                        "Отмена", action(CANCEL, c))
                                .build())
                .build();
    }

    private PendingIntent action(String action, Native.Capture c) {
        return PendingIntent.getService(
                this, 0, intent(this, action, c), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private static Intent intent(Context context, String action, Native.Capture c) {
        return new Intent(context, MicService.class)
                .setAction(action)
                .setData(Uri.parse("dictor://mic/" + c.gen + "/" + c.id + "/" + c.attempt + "/" + action))
                .putExtras(identity(c));
    }

    private static Bundle identity(Native.Capture c) {
        Bundle extras = new Bundle();
        extras.putLong("gen", c.gen);
        extras.putString("id", c.id);
        extras.putLong("attempt", c.attempt);
        return extras;
    }

    @Override
    public void onDestroy() {
        UI.removeCallbacks(watch);
        unregisterReceiver(changes);
        if (session != null) Native.micLost(session, "service_destroy");
        if (foreground == this) foreground = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
