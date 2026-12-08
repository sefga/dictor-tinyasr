use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crossbeam_channel::{Sender, unbounded};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSColor, NSControlStateValueOff, NSControlStateValueOn,
    NSMenu, NSMenuItem, NSTextField, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{NSNotification, NSObject, NSObjectProtocol, NSString};

use crate::audio::capture::{AudioInputDeviceInfo, list_input_devices};
use crate::hotkey::binding::{HotkeyBinding, ModifierKey, TriggerMode, VK_ESCAPE, is_modifier_vk};
use crate::hotkey::macos_tap::{MacosEventTap, open_accessibility_settings};
use crate::storage::config::{LanguageMode, UserConfig};
use crate::ui::macos::widgets::{
    DictorBadgeView, DictorButtonView, DictorCardView, DictorDropView, DictorKeycapsView,
    DictorMeterView, DictorProgressView, DictorSegmentedView, DictorSelectorView, DictorSwitchView,
    MacButtonStyle, MacIconKind, add_label, add_styled_label, current_palette, rect,
    style_window_chrome,
};
use crate::ui::theme::{
    SettingsLayoutMetrics, hotkey_keycaps, language_segment_label, smooth_level,
    trigger_mode_segment_label,
};
use crate::update::UpdateStatus;

pub static HOTKEY_CAPTURE_RX: Mutex<Option<crossbeam_channel::Receiver<(u32, bool)>>> =
    Mutex::new(None);

#[derive(Clone, Debug)]
pub enum SettingsAction {
    ConfigUpdated(UserConfig),
    ToggleMicTest(bool),
    MinimizedToTray,
    ExitRequested,
    OpenImport,
    DroppedAudio(Result<PathBuf, String>),
    CheckUpdates,
    InstallUpdate,
    OpenReleaseNotes,
}

struct SettingsState {
    config: UserConfig,
    devices: Vec<AudioInputDeviceInfo>,
    mic_testing: bool,
    mic_level_smooth: f32,
    capturing_hotkey: bool,
    capture_held_mods: BTreeSet<ModifierKey>,
    capture_peak_mods: BTreeSet<ModifierKey>,
    capture_any_key_down: bool,
    last_ax_trusted: Option<bool>,
    last_ax_open_at: Option<Instant>,
    update_status: UpdateStatus,
    action_tx: Sender<SettingsAction>,
    wake: crate::ui::macos::WakeHandle,
    mtm: MainThreadMarker,

    window: Retained<NSWindow>,
    lbl_banner: Retained<NSTextField>,
    lbl_ax_status: Retained<NSTextField>,
    btn_ax_open: Retained<DictorButtonView>,
    keycaps_view: Retained<DictorKeycapsView>,
    btn_hotkey: Retained<DictorButtonView>,
    seg_mode: Retained<DictorSegmentedView>,
    seg_lang: Retained<DictorSegmentedView>,
    sel_mic: Retained<DictorSelectorView>,
    meter_mic: Retained<DictorMeterView>,
    btn_mic_test: Retained<DictorButtonView>,
    sw_live: Retained<DictorSwitchView>,
    sw_sound: Retained<DictorSwitchView>,
    sw_autostart: Retained<DictorSwitchView>,
    sw_auto_updates: Retained<DictorSwitchView>,
    lbl_update_status: Retained<NSTextField>,
    progress_update: Retained<DictorProgressView>,
    btn_update: Retained<DictorButtonView>,
    btn_release_notes: Retained<DictorButtonView>,
}

struct SettingsTargetIvars {
    state: RefCell<Option<Rc<RefCell<SettingsState>>>>,
}

type SharedSettingsState = Rc<RefCell<Option<Rc<RefCell<SettingsState>>>>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = SettingsTargetIvars]
    struct SettingsTarget;

    unsafe impl NSObjectProtocol for SettingsTarget {}

    unsafe impl NSWindowDelegate for SettingsTarget {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> bool {
            if let Some(st_rc) = self.ivars().state.borrow().as_ref() {
                let st = st_rc.borrow();
                let _ = st.action_tx.send(SettingsAction::MinimizedToTray);
                st.wake.post();
            }
            false
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn window_did_become_key(&self, _notification: &NSNotification) {
            let _ = MacosEventTap::refresh_trust();
            if let Some(st_rc) = self.ivars().state.borrow().as_ref()
                && let Ok(mut st) = st_rc.try_borrow_mut()
            {
                let palette = current_palette(st.mtm);
                style_window_chrome(&st.window, &palette);
                sync_ax_status(&mut st);
            }
        }

        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            if let Some(st_rc) = self.ivars().state.borrow().as_ref()
                && let Ok(mut st) = st_rc.try_borrow_mut()
                && st.capturing_hotkey
            {
                st.capturing_hotkey = false;
                MacosEventTap::set_capture_channel(None);
                let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = None);
                reset_hotkey_labels(&st);
            }
        }
    }

    impl SettingsTarget {
        #[unsafe(method(onSelectMic:))]
        fn on_select_mic(&self, sender: &NSMenuItem) {
            let Some(st_rc) = self.ivars().state.borrow().as_ref().cloned() else {
                return;
            };
            let mut st = st_rc.borrow_mut();
            let tag = sender.tag();
            st.config.input_device_id = if tag <= 0 {
                None
            } else {
                st.devices.get((tag - 1) as usize).map(|d| d.id.clone())
            };
            let mic_label = selected_mic_label(&st);
            st.sel_mic.set_title(&mic_label);
            emit_config_update(&st);
        }
    }
);

impl SettingsTarget {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SettingsTargetIvars {
            state: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }
}

pub struct SettingsWindow {
    window: Retained<NSWindow>,
    _target: Retained<SettingsTarget>,
    state: Rc<RefCell<SettingsState>>,
    state_slot: SharedSettingsState,
    mtm: MainThreadMarker,
}

impl SettingsWindow {
    pub fn create(
        initial_config: UserConfig,
        action_tx: Sender<SettingsAction>,
        wake: crate::ui::macos::WakeHandle,
        mtm: MainThreadMarker,
    ) -> Result<Self, String> {
        let w = SettingsLayoutMetrics::WIDTH as f64; // 460
        let h = 560.0_f64;
        let pad = SettingsLayoutMetrics::PAD_X as f64;
        let cw = w - pad * 2.0; // 428
        let r_card = SettingsLayoutMetrics::CARD_RADIUS as f64;

        let style =
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0.0, 0.0, w, h),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setTitle(&NSString::from_str("Диктор — Настройки"));
        unsafe { window.setReleasedWhenClosed(false) };
        window.center();
        style_window_chrome(&window, &current_palette(mtm));

        let target = SettingsTarget::new(mtm);
        window.setDelegate(Some(ProtocolObject::from_ref(&*target)));

        let drop_tx = action_tx.clone();
        let drop_wake = wake;
        let content = DictorDropView::new(
            rect(0.0, 0.0, w, h),
            Some(Box::new(move |res| {
                let _ = drop_tx.send(SettingsAction::DroppedAudio(res));
                drop_wake.post();
            })),
            mtm,
        );
        window.setContentView(Some(&content));

        let state_slot: SharedSettingsState = Rc::new(RefCell::new(None));

        // Шапка с логотипом-волной и адаптивным статусом Accessibility
        let badge = DictorBadgeView::new(rect(pad, 12.0, 32.0, 32.0), mtm);
        content.addSubview(&badge);
        add_styled_label(&content, "Диктор", rect(pad + 42.0, 9.0, 200.0, 20.0), 15.5, true, false, false, mtm);
        let lbl_banner = add_styled_label(&content, "", rect(pad + 42.0, 29.0, cw - 42.0, 16.0), 11.5, false, true, false, mtm);

        let lbl_ax_status = add_styled_label(&content, "", rect(pad, 50.0, 290.0, 26.0), 11.0, false, true, true, mtm);
        let slot_ax = state_slot.clone();
        let btn_ax_open = DictorButtonView::new(
            rect(pad + cw - 134.0, 49.0, 134.0, 26.0),
            "Настроить доступ…",
            MacButtonStyle::Secondary,
            None,
            Box::new(move || {
                let now = Instant::now();
                let mut should_open = true;
                if let Some(st_rc) = slot_ax.borrow().as_ref()
                    && let Ok(mut st) = st_rc.try_borrow_mut()
                {
                    if let Some(prev) = st.last_ax_open_at
                        && now.duration_since(prev) < Duration::from_millis(1500)
                    {
                        should_open = false;
                    } else {
                        st.last_ax_open_at = Some(now);
                    }
                }
                if should_open {
                    open_accessibility_settings();
                }
            }),
            mtm,
        );
        content.addSubview(&btn_ax_open);

        // Карточка 1: Диктовка
        let card1 = DictorCardView::new(rect(pad, 82.0, cw, 142.0), r_card, mtm);
        content.addSubview(&card1);
        add_styled_label(&card1, "ДИКТОВКА", rect(12.0, 8.0, 200.0, 16.0), 11.0, true, true, false, mtm);

        add_styled_label(&card1, "Клавиша", rect(12.0, 32.0, 68.0, 24.0), 13.0, false, true, false, mtm);
        let keycaps_view = DictorKeycapsView::new(
            rect(86.0, 29.0, 224.0, 28.0),
            hotkey_keycaps(&initial_config.hotkey),
            mtm,
        );
        card1.addSubview(&keycaps_view);

        let slot_hk = state_slot.clone();
        let btn_hotkey = DictorButtonView::new(
            rect(cw - 110.0, 29.0, 98.0, 28.0),
            "Изменить…",
            MacButtonStyle::Secondary,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_hk.borrow().as_ref() {
                    let mut st = st_rc.borrow_mut();
                    if !st.capturing_hotkey {
                        st.capturing_hotkey = true;
                        st.capture_held_mods.clear();
                        st.capture_peak_mods.clear();
                        st.capture_any_key_down = false;
                        let (tx, rx) = unbounded();
                        MacosEventTap::set_capture_channel(Some(tx));
                        let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = Some(rx));
                        st.btn_hotkey.set_title("Отмена (Esc)");
                        st.keycaps_view.set_caps(Vec::new(), true);
                    } else {
                        st.capturing_hotkey = false;
                        MacosEventTap::set_capture_channel(None);
                        let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = None);
                        reset_hotkey_labels(&st);
                    }
                }
            }),
            mtm,
        );
        card1.addSubview(&btn_hotkey);

        add_styled_label(&card1, "Режим", rect(12.0, 67.0, 68.0, 24.0), 13.0, false, true, false, mtm);
        let slot_mode = state_slot.clone();
        let mode_labels = TriggerMode::all()
            .into_iter()
            .map(|m| trigger_mode_segment_label(m).to_string())
            .collect();
        let seg_mode = DictorSegmentedView::new(
            rect(86.0, 64.0, cw - 98.0, 30.0),
            mode_labels,
            0,
            Box::new(move |idx| {
                if let Some(rc) = slot_mode.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    if let Some(&mode) = TriggerMode::all().get(idx) {
                        st.config.trigger_mode = mode;
                        emit_config_update(&st);
                    }
                }
            }),
            mtm,
        );
        card1.addSubview(&seg_mode);

        add_styled_label(&card1, "Язык", rect(12.0, 103.0, 68.0, 24.0), 13.0, false, true, false, mtm);
        let slot_lang = state_slot.clone();
        let lang_labels = LanguageMode::all()
            .into_iter()
            .map(|l| language_segment_label(l).to_string())
            .collect();
        let seg_lang = DictorSegmentedView::new(
            rect(86.0, 100.0, cw - 98.0, 30.0),
            lang_labels,
            0,
            Box::new(move |idx| {
                if let Some(rc) = slot_lang.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    if let Some(&lang) = LanguageMode::all().get(idx) {
                        st.config.language_mode = lang;
                        emit_config_update(&st);
                    }
                }
            }),
            mtm,
        );
        card1.addSubview(&seg_lang);

        // Карточка 2: Микрофон
        let card2 = DictorCardView::new(rect(pad, 234.0, cw, 96.0), r_card, mtm);
        content.addSubview(&card2);
        add_styled_label(&card2, "МИКРОФОН", rect(12.0, 8.0, 200.0, 16.0), 11.0, true, true, false, mtm);

        let slot_mic = state_slot.clone();
        let target_mic = target.clone();
        let sel_mic = DictorSelectorView::new(
            rect(12.0, 28.0, cw - 24.0, 30.0),
            "Системный по умолчанию",
            Box::new(move |view, event| {
                if let Some(st_rc) = slot_mic.borrow().as_ref() {
                    let st = st_rc.borrow();
                    let menu = build_mic_menu(&st, &target_mic, st.mtm);
                    NSMenu::popUpContextMenu_withEvent_forView(&menu, event, view);
                }
            }),
            mtm,
        );
        card2.addSubview(&sel_mic);

        add_styled_label(&card2, "Сигнал", rect(12.0, 64.0, 56.0, 22.0), 13.0, false, true, false, mtm);
        let meter_mic = DictorMeterView::new(rect(72.0, 70.0, cw - 186.0, 10.0), mtm);
        card2.addSubview(&meter_mic);

        let slot_test = state_slot.clone();
        let btn_mic_test = DictorButtonView::new(
            rect(cw - 108.0, 62.0, 96.0, 26.0),
            "Проверить",
            MacButtonStyle::Secondary,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_test.borrow().as_ref() {
                    let mut st = st_rc.borrow_mut();
                    st.mic_testing = !st.mic_testing;
                    st.btn_mic_test.set_title(if st.mic_testing { "Стоп" } else { "Проверить" });
                    st.btn_mic_test.set_style(if st.mic_testing {
                        MacButtonStyle::Primary
                    } else {
                        MacButtonStyle::Secondary
                    });
                    if !st.mic_testing {
                        st.mic_level_smooth = 0.0;
                        st.meter_mic.set_level(0.0, false);
                    }
                    let _ = st.action_tx.send(SettingsAction::ToggleMicTest(st.mic_testing));
                    st.wake.post();
                }
            }),
            mtm,
        );
        card2.addSubview(&btn_mic_test);

        // Карточка 3: Система и обновления
        let card3 = DictorCardView::new(rect(pad, 340.0, cw, 166.0), r_card, mtm);
        content.addSubview(&card3);
        add_styled_label(&card3, "СИСТЕМА И ОБНОВЛЕНИЯ", rect(12.0, 8.0, 240.0, 16.0), 11.0, true, true, false, mtm);

        let make_switch = |y: f64, label: &str, on: bool, cb: Box<dyn Fn(bool)>| -> Retained<DictorSwitchView> {
            add_label(&card3, label, rect(12.0, y + 1.0, cw - 70.0, 20.0), false, mtm);
            let sw = DictorSwitchView::new(rect(cw - 50.0, y, 38.0, 20.0), on, cb, mtm);
            card3.addSubview(&sw);
            sw
        };

        let slot1 = state_slot.clone();
        let sw_live = make_switch(
            29.0,
            "Живой текст на плавающей панели",
            initial_config.show_live_text,
            Box::new(move |on| {
                if let Some(rc) = slot1.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    st.config.show_live_text = on;
                    emit_config_update(&st);
                }
            }),
        );
        let slot2 = state_slot.clone();
        let sw_sound = make_switch(
            54.0,
            "Звуковой сигнал начала и конца записи",
            initial_config.sound_cues,
            Box::new(move |on| {
                if let Some(rc) = slot2.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    st.config.sound_cues = on;
                    emit_config_update(&st);
                }
            }),
        );
        let slot3 = state_slot.clone();
        let sw_autostart = make_switch(
            79.0,
            "Запускать при входе в систему (LaunchAgent)",
            initial_config.autostart,
            Box::new(move |on| {
                if let Some(rc) = slot3.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    st.config.autostart = on;
                    emit_config_update(&st);
                }
            }),
        );
        let slot4 = state_slot.clone();
        let sw_auto_updates = make_switch(
            104.0,
            "Автоматически проверять обновления",
            initial_config.auto_check_updates,
            Box::new(move |on| {
                if let Some(rc) = slot4.borrow().as_ref() {
                    let mut st = rc.borrow_mut();
                    st.config.auto_check_updates = on;
                    emit_config_update(&st);
                }
            }),
        );

        let lbl_update_status = add_styled_label(&card3, "", rect(12.0, 134.0, 224.0, 18.0), 11.5, false, true, false, mtm);
        let progress_update = DictorProgressView::new(rect(12.0, 155.0, 224.0, 4.0), mtm);
        progress_update.setHidden(true);
        card3.addSubview(&progress_update);

        let slot_upd = state_slot.clone();
        let btn_update = DictorButtonView::new(
            rect(cw - 184.0, 132.0, 90.0, 22.0),
            "Проверить",
            MacButtonStyle::Subtle,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_upd.borrow().as_ref() {
                    let st = st_rc.borrow();
                    if !st.update_status.is_busy() {
                        let act = if st.update_status.available_target().is_some() {
                            SettingsAction::InstallUpdate
                        } else {
                            SettingsAction::CheckUpdates
                        };
                        let _ = st.action_tx.send(act);
                        st.wake.post();
                    }
                }
            }),
            mtm,
        );
        card3.addSubview(&btn_update);

        let slot_rn = state_slot.clone();
        let btn_release_notes = DictorButtonView::new(
            rect(cw - 90.0, 132.0, 78.0, 22.0),
            "Что нового",
            MacButtonStyle::Subtle,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_rn.borrow().as_ref() {
                    let st = st_rc.borrow();
                    let _ = st.action_tx.send(SettingsAction::OpenReleaseNotes);
                    st.wake.post();
                }
            }),
            mtm,
        );
        card3.addSubview(&btn_release_notes);

        // Футер
        let slot_imp = state_slot.clone();
        let btn_import = DictorButtonView::new(
            rect(pad, 516.0, 168.0, 32.0),
            "Распознать аудио…",
            MacButtonStyle::Secondary,
            Some(MacIconKind::AudioFile),
            Box::new(move || {
                if let Some(st_rc) = slot_imp.borrow().as_ref() {
                    let st = st_rc.borrow();
                    let _ = st.action_tx.send(SettingsAction::OpenImport);
                    st.wake.post();
                }
            }),
            mtm,
        );
        content.addSubview(&btn_import);

        let slot_exit = state_slot.clone();
        let btn_exit = DictorButtonView::new(
            rect(w - pad - 208.0, 516.0, 92.0, 32.0),
            "Выход",
            MacButtonStyle::GhostDanger,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_exit.borrow().as_ref() {
                    let st = st_rc.borrow();
                    let _ = st.action_tx.send(SettingsAction::ExitRequested);
                    st.wake.post();
                }
            }),
            mtm,
        );
        content.addSubview(&btn_exit);

        let slot_min = state_slot.clone();
        let btn_minimize = DictorButtonView::new(
            rect(w - pad - 108.0, 516.0, 108.0, 32.0),
            "Скрыть",
            MacButtonStyle::Primary,
            None,
            Box::new(move || {
                if let Some(st_rc) = slot_min.borrow().as_ref() {
                    let st = st_rc.borrow();
                    let _ = st.action_tx.send(SettingsAction::MinimizedToTray);
                    st.wake.post();
                }
            }),
            mtm,
        );
        content.addSubview(&btn_minimize);

        let state = Rc::new(RefCell::new(SettingsState {
            config: initial_config,
            devices: list_input_devices(),
            mic_testing: false,
            mic_level_smooth: 0.0,
            capturing_hotkey: false,
            capture_held_mods: BTreeSet::new(),
            capture_peak_mods: BTreeSet::new(),
            capture_any_key_down: false,
            last_ax_trusted: None,
            last_ax_open_at: None,
            update_status: UpdateStatus::Idle,
            action_tx,
            wake,
            mtm,
            window: window.clone(),
            lbl_banner,
            lbl_ax_status,
            btn_ax_open,
            keycaps_view,
            btn_hotkey,
            seg_mode,
            seg_lang,
            sel_mic,
            meter_mic,
            btn_mic_test,
            sw_live,
            sw_sound,
            sw_autostart,
            sw_auto_updates,
            lbl_update_status,
            progress_update,
            btn_update,
            btn_release_notes,
        }));
        *state_slot.borrow_mut() = Some(state.clone());
        *target.ivars().state.borrow_mut() = Some(state.clone());
        {
            let mut st = state.borrow_mut();
            sync_controls_from_state(&mut st);
        }

        Ok(Self {
            window,
            _target: target,
            state,
            state_slot,
            mtm,
        })
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    pub fn show(&self, config: &UserConfig) {
        let _ = MacosEventTap::refresh_trust();
        style_window_chrome(&self.window, &current_palette(self.mtm));
        {
            let mut st = self.state.borrow_mut();
            st.config = config.clone();
            st.devices = list_input_devices();
            sync_controls_from_state(&mut st);
        }
        crate::ui::macos::sync_dock_visibility(true, self.mtm);
        self.window.makeKeyAndOrderFront(None);
        self.window.orderFrontRegardless();
        NSApplication::sharedApplication(self.mtm).activate();
    }

    pub fn hide(&self) {
        self.stop_capture_and_test();
        self.window.orderOut(None);
    }

    pub fn refresh_accessibility_status(&self) {
        if let Ok(mut st) = self.state.try_borrow_mut() {
            sync_ax_status(&mut st);
        }
    }

    pub fn set_mic_level(&self, level: f32) {
        let mut st = self.state.borrow_mut();
        if st.mic_testing {
            st.mic_level_smooth = smooth_level(st.mic_level_smooth, level);
            st.meter_mic.set_level(st.mic_level_smooth, true);
        }
    }

    pub fn set_mic_test_stopped(&self) {
        let mut st = self.state.borrow_mut();
        st.mic_testing = false;
        st.mic_level_smooth = 0.0;
        st.btn_mic_test.set_title("Проверить");
        st.btn_mic_test.set_style(MacButtonStyle::Secondary);
        st.meter_mic.set_level(0.0, false);
    }

    pub fn set_update_status(&self, status: &UpdateStatus) {
        let mut st = self.state.borrow_mut();
        st.update_status = status.clone();
        sync_update_controls(&st);
    }

    fn stop_capture_and_test(&self) {
        let mut st = self.state.borrow_mut();
        if st.capturing_hotkey {
            st.capturing_hotkey = false;
            MacosEventTap::set_capture_channel(None);
            let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = None);
            reset_hotkey_labels(&st);
        }
        if st.mic_testing {
            st.mic_testing = false;
            st.mic_level_smooth = 0.0;
            let _ = st.action_tx.send(SettingsAction::ToggleMicTest(false));
            st.btn_mic_test.set_title("Проверить");
            st.btn_mic_test.set_style(MacButtonStyle::Secondary);
            st.meter_mic.set_level(0.0, false);
        }
    }

    pub fn poll_hotkey_capture(&self, rx: &mut Option<crossbeam_channel::Receiver<(u32, bool)>>) {
        let Some(receiver) = rx.as_ref() else {
            return;
        };
        let mut finished = false;
        while let Ok((vk, is_down)) = receiver.try_recv() {
            let mut st = self.state.borrow_mut();
            if !st.capturing_hotkey {
                finished = true;
                break;
            }
            if is_down && vk == VK_ESCAPE {
                st.capturing_hotkey = false;
                reset_hotkey_labels(&st);
                finished = true;
                break;
            }
            if let Some(m) = ModifierKey::from_vk(vk) {
                if is_down {
                    st.capture_held_mods.insert(m);
                    st.capture_peak_mods.insert(m);
                    st.capture_any_key_down = true;
                } else {
                    st.capture_held_mods.remove(&m);
                    if st.capture_held_mods.is_empty() && st.capture_any_key_down {
                        let new_binding = HotkeyBinding {
                            modifiers: st.capture_peak_mods.iter().copied().collect(),
                            key: None,
                        }
                        .normalized();
                        if new_binding.is_valid() {
                            st.config.hotkey = new_binding;
                            emit_config_update(&st);
                        }
                        st.capturing_hotkey = false;
                        reset_hotkey_labels(&st);
                        finished = true;
                        break;
                    }
                }
            } else if is_down && !is_modifier_vk(vk) {
                let new_binding = HotkeyBinding {
                    modifiers: st.capture_held_mods.iter().copied().collect(),
                    key: Some(vk),
                }
                .normalized();
                if new_binding.is_valid() {
                    st.config.hotkey = new_binding;
                    emit_config_update(&st);
                }
                st.capturing_hotkey = false;
                reset_hotkey_labels(&st);
                finished = true;
                break;
            }
        }
        if finished {
            MacosEventTap::set_capture_channel(None);
            *rx = None;
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        *self.state_slot.borrow_mut() = None;
        self.window.setDelegate(None);
        self.window.orderOut(None);
    }
}

fn build_mic_menu(
    st: &SettingsState,
    target: &SettingsTarget,
    mtm: MainThreadMarker,
) -> Retained<NSMenu> {
    let menu = NSMenu::new(mtm);
    let make_item = |title: &str, tag: isize, checked: bool| -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(onSelectMic:)),
                &NSString::from_str(""),
            )
        };
        item.setTag(tag);
        item.setState(if checked {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        unsafe {
            item.setTarget(Some(target as &AnyObject));
        }
        item
    };

    let def_item = make_item("Системный по умолчанию", 0, st.config.input_device_id.is_none());
    menu.addItem(&def_item);
    for (i, dev) in st.devices.iter().enumerate() {
        let checked = st.config.input_device_id.as_deref() == Some(dev.id.as_str());
        let item = make_item(&dev.name, (i + 1) as isize, checked);
        menu.addItem(&item);
    }
    menu
}

fn selected_mic_label(st: &SettingsState) -> String {
    if let Some(id) = st.config.input_device_id.as_deref()
        && let Some(dev) = st.devices.iter().find(|d| d.id == id)
    {
        return dev.name.clone();
    }
    "Системный по умолчанию".to_string()
}

fn emit_config_update(st: &SettingsState) {
    let _ = st
        .action_tx
        .send(SettingsAction::ConfigUpdated(st.config.clone()));
    st.wake.post();
}

fn reset_hotkey_labels(st: &SettingsState) {
    st.btn_hotkey.set_title("Изменить…");
    st.keycaps_view
        .set_caps(hotkey_keycaps(&st.config.hotkey), false);
}

fn sync_ax_status(st: &mut SettingsState) {
    let trusted = MacosEventTap::is_trusted_cached();
    if st.last_ax_trusted == Some(trusted) {
        return;
    }
    st.last_ax_trusted = Some(trusted);
    if trusted {
        st.lbl_ax_status.setStringValue(&NSString::from_str(
            "Универсальный доступ активен — глобальная диктовка работает.",
        ));
        st.lbl_ax_status
            .setTextColor(Some(&NSColor::systemGreenColor()));
        st.btn_ax_open.setHidden(true);
    } else {
        st.lbl_ax_status.setStringValue(&NSString::from_str(
            "Нужен «Универсальный доступ». Если уже включён — выкл./вкл. в настройках.",
        ));
        st.lbl_ax_status
            .setTextColor(Some(&NSColor::systemOrangeColor()));
        st.btn_ax_open.setHidden(false);
    }
}

fn sync_controls_from_state(st: &mut SettingsState) {
    let banner_text = if st.config.first_run_completed {
        format!(
            "Автономная диктовка • Нажмите {} в любом поле ввода",
            st.config.hotkey.display_label()
        )
    } else {
        format!(
            "Зажмите {} или нажмите коротко для свободных рук",
            st.config.hotkey.display_label()
        )
    };
    st.lbl_banner
        .setStringValue(&NSString::from_str(&banner_text));
    st.keycaps_view
        .set_caps(hotkey_keycaps(&st.config.hotkey), st.capturing_hotkey);

    sync_ax_status(st);

    let mode_idx = TriggerMode::all()
        .iter()
        .position(|&m| m == st.config.trigger_mode)
        .unwrap_or(0);
    st.seg_mode.set_selected(mode_idx);

    st.sel_mic.set_title(&selected_mic_label(st));

    let lang_idx = LanguageMode::all()
        .iter()
        .position(|&l| l == st.config.language_mode)
        .unwrap_or(0);
    st.seg_lang.set_selected(lang_idx);

    st.sw_live.set_checked(st.config.show_live_text);
    st.sw_sound.set_checked(st.config.sound_cues);
    st.sw_autostart.set_checked(st.config.autostart);
    st.sw_auto_updates.set_checked(st.config.auto_check_updates);
    sync_update_controls(st);
}

fn sync_update_controls(st: &SettingsState) {
    st.lbl_update_status
        .setStringValue(&NSString::from_str(&st.update_status.settings_status_text()));
    if let Some(pct) = st.update_status.download_percent() {
        st.progress_update.setHidden(false);
        st.progress_update.set_percent(pct);
    } else {
        st.progress_update.setHidden(true);
        st.progress_update.set_percent(0);
    }
    let (btn_text, btn_enabled) = match &st.update_status {
        UpdateStatus::Available(target) => (format!("Обновить {}", target.tag), true),
        UpdateStatus::Checking { .. } => ("Проверка…".to_string(), false),
        UpdateStatus::Downloading { .. } => ("Загрузка…".to_string(), false),
        UpdateStatus::WaitingForIdle(_) => ("Ожидание…".to_string(), false),
        UpdateStatus::Applying { .. } => ("Перезапуск…".to_string(), false),
        _ => ("Проверить".to_string(), true),
    };
    st.btn_update.set_title(&btn_text);
    st.btn_update.set_enabled(btn_enabled);
    st.btn_update.set_style(if st.update_status.available_target().is_some() {
        MacButtonStyle::Primary
    } else {
        MacButtonStyle::Subtle
    });
    let _ = &st.btn_release_notes;
}
