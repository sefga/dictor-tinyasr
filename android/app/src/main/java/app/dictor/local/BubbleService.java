package app.dictor.local;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.os.Build;
import android.os.IBinder;
import android.util.DisplayMetrics;
import android.view.*;
import org.json.JSONObject;

public final class BubbleService extends Service {
    private static final String CHANNEL = "dictor_bubble";
    private static final int NOTIF = 1001;
    private static boolean running;
    private WindowManager windows;
    private WindowManager.LayoutParams params;
    private Panel panel;
    private boolean promoted, added, compact, dragging;
    private final Rect area = new Rect();
    private String side;
    private double relY = 0.45;
    private final Runnable layout = () -> place(false);
    private final ViewTreeObserver.OnGlobalLayoutListener globalLayout = () -> place(false);
    private final Native.StateListener position = state -> {
        if (state == null) return;
        JSONObject settings = state.optJSONObject("settings");
        String nextSide = settings == null ? "right" : settings.optString("side", "right");
        double nextY = settings == null ? 0.45 : settings.optDouble("relY", 0.45);
        if (nextSide.equals(side) && nextY == relY) return;
        side = nextSide;
        relY = nextY;
        area.setEmpty();
        place(false);
    };
    private final BroadcastReceiver unlocked = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            area.setEmpty();
            if (panel != null) panel.post(layout);
        }
    };

    static boolean isRunning() { return running; }

    @Override
    public void onCreate() {
        super.onCreate();
        Native.init(this);
        windows = getSystemService(WindowManager.class);
        NotificationManager manager = getSystemService(NotificationManager.class);
        NotificationChannel channel =
                new NotificationChannel(CHANNEL, "Dictor — плавающая кнопка", NotificationManager.IMPORTANCE_LOW);
        channel.setDescription("Кнопка диктовки поверх приложений. Текст диктовки в уведомлении не показывается.");
        channel.setShowBadge(false);
        try {
            manager.createNotificationChannel(channel);
            Notification notification = notification();
            if (Build.VERSION.SDK_INT >= 34) {
                startForeground(NOTIF, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
            } else
                startForeground(NOTIF, notification);
            Native.registerReceiver(this, unlocked, new IntentFilter(Intent.ACTION_USER_PRESENT));
            promoted = true;
        } catch (RuntimeException e) {
            stopSelf();
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        if (!promoted || !Native.hasOverlayPermission(this)) {
            stopSelf();
            return START_NOT_STICKY;
        }
        if (!added) attach();
        return START_NOT_STICKY;
    }

    private void attach() {
        panel = new Panel(this);
        panel.setFloating(true);
        params = new WindowManager.LayoutParams(WindowManager.LayoutParams.WRAP_CONTENT,
                WindowManager.LayoutParams.WRAP_CONTENT, WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
                PixelFormat.TRANSLUCENT);
        params.gravity = Gravity.TOP | Gravity.LEFT;
        if (Build.VERSION.SDK_INT < 30) params.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE;
        if (Build.VERSION.SDK_INT >= 30) params.setFitInsetsTypes(0);
        panel.setHost(new Panel.Host() {
            @Override
            public void onSecureNeeded(boolean need) {
                int next = need ? params.flags | WindowManager.LayoutParams.FLAG_SECURE
                                : params.flags & ~WindowManager.LayoutParams.FLAG_SECURE;
                if (next != params.flags) {
                    params.flags = next;
                    update();
                }
            }

            @Override
            public void onBubbleToggle(boolean on) {
                if (!on) stopSelf();
            }

            @Override
            public void onHide() {
                panel.setVisibility(View.GONE);
                stopSelf();
            }

            @Override
            public void onMicPermissionNeeded(boolean privateMode, String lang) {
                android.widget.Toast.makeText(BubbleService.this,
                        "Разрешите микрофон в приложении Dictor", android.widget.Toast.LENGTH_LONG).show();
                try {
                    Intent open = new Intent(BubbleService.this, MainActivity.class)
                            .setAction("app.dictor.local.START_SCREEN")
                            .putExtra("privateMode", privateMode)
                            .putExtra("lang", lang)
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
                    startActivity(open);
                } catch (RuntimeException ignored) {}
            }
        });
        installDrag();
        panel.setOnApplyWindowInsetsListener((view, insets) -> {
            panel.removeCallbacks(layout);
            panel.post(layout);
            return view.onApplyWindowInsets(insets);
        });
        panel.getViewTreeObserver().addOnGlobalLayoutListener(globalLayout);
        try {
            windows.addView(panel, params);
            added = true;
            running = true;
            Native.setOverlayVisible(true);
            Native.addListener(position);
            JSONObject state = Native.getLastState();
            if (state != null) position.onState(state);
            panel.post(layout);
        } catch (RuntimeException e) {
            stopSelf();
        }
    }

    private void place(boolean snap) {
        if (!added || panel.getMeasuredWidth() == 0) return;
        if (!promoted || !Native.hasOverlayPermission(this)) {
            stopSelf();
            return;
        }
        Rect visible = visibleArea();
        int x = params.x, y = params.y;
        int width = panel.getMeasuredWidth(), height = panel.getMeasuredHeight();
        if (visible.width() < dp(144) || visible.height() < dp(160)) {
            Native.interruptHost(true, "overlay_space");
            stopSelf();
            return;
        }
        panel.setAvailableSize(visible.width(), visible.height());
        boolean nextCompact = visible.width() < dp(300) || visible.height() < dp(300);
        if (nextCompact != compact) {
            compact = nextCompact;
            panel.setCompact(compact);
        }
        int maxX = Math.max(visible.left, visible.right - width);
        int maxY = Math.max(visible.top, visible.bottom - height);
        if (!dragging && !area.equals(visible)) {
            params.x = "left".equals(side) ? visible.left : maxX;
            params.y = visible.top + (int) Math.round(relY * (maxY - visible.top));
        }
        if (snap) params.x = params.x + width / 2 < visible.centerX() ? visible.left : maxX;
        params.x = Math.max(visible.left, Math.min(maxX, params.x));
        params.y = Math.max(visible.top, Math.min(maxY, params.y));
        area.set(visible);
        if (params.x != x || params.y != y || dragging) update();
    }

    private Rect visibleArea() {
        Rect result;
        WindowInsets root = panel.getRootWindowInsets();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowMetrics metrics = windows.getCurrentWindowMetrics();
            result = new Rect(metrics.getBounds());
            int types = WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime();
            Insets insets = metrics.getWindowInsets().getInsets(types);
            if (root != null) insets = Insets.max(insets, root.getInsets(types));
            result.set(result.left + insets.left, result.top + insets.top,
                    result.right - insets.right, result.bottom - insets.bottom);
        } else {
            DisplayMetrics metrics = new DisplayMetrics();
            windows.getDefaultDisplay().getRealMetrics(metrics);
            result = new Rect(0, 0, metrics.widthPixels, metrics.heightPixels);
            if (root != null) {
                result.set(result.left + root.getSystemWindowInsetLeft(), result.top + root.getSystemWindowInsetTop(),
                        result.right - root.getSystemWindowInsetRight(),
                        result.bottom - root.getSystemWindowInsetBottom());
            }
        }
        Rect frame = new Rect();
        panel.getWindowVisibleDisplayFrame(frame);
        if (!frame.isEmpty() && !result.intersect(frame)) result.setEmpty();
        return result;
    }

    private void installDrag() {
        float[] origin = new float[4];
        panel.getDragHandle().setOnTouchListener((view, event) -> {
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    dragging = true;
                    origin[0] = event.getRawX();
                    origin[1] = event.getRawY();
                    origin[2] = params.x;
                    origin[3] = params.y;
                    return true;
                case MotionEvent.ACTION_MOVE:
                    params.x = Math.round(origin[2] + event.getRawX() - origin[0]);
                    params.y = Math.round(origin[3] + event.getRawY() - origin[1]);
                    place(false);
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    place(true);
                    dragging = false;
                    String side = params.x + panel.getWidth() / 2 < area.centerX() ? "left" : "right";
                    int travel = Math.max(1, area.height() - panel.getHeight());
                    panel.persistPosition(side, Math.min(1.0, (params.y - area.top) / (double) travel));
                    return true;
                default:
                    return true;
            }
        });
    }

    private void update() {
        if (added) {
            try {
                windows.updateViewLayout(panel, params);
            } catch (RuntimeException e) {
                stopSelf();
            }
        }
    }

    private Notification notification() {
        PendingIntent open = PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP),
                PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_btn_speak_now)
                .setContentTitle("Dictor")
                .setContentText("Плавающая кнопка готова. Запись в ожидании выключена.")
                .setContentIntent(open)
                .setOngoing(true)
                .setShowWhen(false)
                .build();
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        area.setEmpty();
        if (panel != null) panel.post(layout);
    }

    @Override
    public void onDestroy() {
        running = false;
        if (promoted) unregisterReceiver(unlocked);
        Native.removeListener(position);
        if (added) {
            Native.setOverlayVisible(false);
            Native.interruptHost(true, "overlay_closed");
            panel.clearSensitiveLocal();
            panel.removeCallbacks(layout);
            panel.getViewTreeObserver().removeOnGlobalLayoutListener(globalLayout);
            try {
                windows.removeView(panel);
            } catch (RuntimeException ignored) {
            }
            added = false;
        }
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    private int dp(int value) { return Math.round(value * getResources().getDisplayMetrics().density); }
}
