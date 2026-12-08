use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Mutex;

use crossbeam_channel::{Sender, unbounded};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Gdi::{BeginPaint, ClientToScreen, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB};
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, KillTimer, MF_CHECKED, MF_STRING,
    MF_UNCHECKED, RegisterClassExW, SW_HIDE, SW_SHOW, SWP_NOMOVE, SWP_NOZORDER,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenu, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_CREATE,
    WM_DPICHANGED, WM_DROPFILES, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WS_CAPTION, WS_EX_CONTROLPARENT, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};
use windows::core::PCWSTR;

use super::canvas::{
    ButtonStyle, CanvasResources, IconKind, RectF, apply_dwm_window_theme, brush, d2d_color,
    detect_windows_theme, draw_button, draw_card, draw_icon, draw_keycaps, draw_progress_bar,
    draw_segmented, draw_selector, draw_switch, draw_text, draw_vu_meter, request_mouse_leave,
    scaled_window_size, segmented_rects, wide_null,
};
use crate::audio::capture::{AudioInputDeviceInfo, list_input_devices};
use crate::hotkey::binding::{HotkeyBinding, ModifierKey, TriggerMode, VK_ESCAPE, is_modifier_vk};
use crate::hotkey::win32_hook::Win32KeyboardHook;
use crate::storage::config::{LanguageMode, UserConfig};
use crate::ui::theme::{
    SettingsLayoutMetrics, ThemePalette, hotkey_keycaps, language_segment_label, smooth_level,
    trigger_mode_segment_label,
};
use crate::update::UpdateStatus;

const SETTINGS_CLASS: &str = "TinyASRDesktopSettingsWnd";
const TIMER_ANIM_ID: usize = 77;

pub static HOTKEY_CAPTURE_RX: Mutex<Option<crossbeam_channel::Receiver<(u32, bool)>>> =
    Mutex::new(None);

#[derive(Clone, Debug)]
pub enum SettingsAction {
    ConfigUpdated(UserConfig),
    ToggleMicTest(bool),
    MinimizedToTray,
    ExitRequested,
    OpenImport,
    DroppedAudio(Result<std::path::PathBuf, String>),
    CheckUpdates,
    InstallUpdate,
    OpenReleaseNotes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlId {
    HotkeyBtn,
    ModeSeg(usize),
    LangSeg(usize),
    MicSelector,
    MicTestBtn,
    SwitchLive,
    SwitchSound,
    SwitchAutostart,
    SwitchAutoUpdates,
    UpdateBtn,
    ReleaseNotesBtn,
    ImportBtn,
    ExitBtn,
    MinimizeBtn,
}

#[derive(Clone, Copy, Debug)]
struct SettingsLayout {
    header_badge: RectF,
    header_title: RectF,
    header_sub: RectF,
    card_dictation: RectF,
    keycaps_max_right: f32,
    keycaps_start_x: f32,
    keycaps_cy: f32,
    btn_hotkey: RectF,
    seg_mode: RectF,
    seg_lang: RectF,
    card_mic: RectF,
    mic_selector: RectF,
    vu_meter: RectF,
    btn_mic_test: RectF,
    card_system: RectF,
    switch_rows: [RectF; 4],
    switches: [RectF; 4],
    divider_y: f32,
    update_status: RectF,
    update_progress: RectF,
    btn_update: RectF,
    btn_release_notes: RectF,
    btn_import: RectF,
    btn_exit: RectF,
    btn_minimize: RectF,
}

fn compute_settings_layout() -> SettingsLayout {
    let w = SettingsLayoutMetrics::WIDTH;
    let pad = SettingsLayoutMetrics::PAD_X;
    let cw = w - pad * 2.0; // 428.0
    let inner_x = pad + 12.0;
    let inner_w = cw - 24.0; // 404.0

    SettingsLayout {
        header_badge: RectF::xywh(pad, 14.0, 32.0, 32.0),
        header_title: RectF::xywh(pad + 42.0, 11.0, cw - 42.0, 20.0),
        header_sub: RectF::xywh(pad + 42.0, 31.0, cw - 42.0, 16.0),

        card_dictation: RectF::xywh(pad, 58.0, cw, 148.0),
        keycaps_start_x: inner_x + 74.0,
        keycaps_cy: 102.0,
        keycaps_max_right: inner_x + inner_w - 104.0,
        btn_hotkey: RectF::xywh(inner_x + inner_w - 98.0, 88.0, 98.0, 28.0),
        seg_mode: RectF::xywh(inner_x + 74.0, 124.0, inner_w - 74.0, 30.0),
        seg_lang: RectF::xywh(inner_x + 74.0, 162.0, inner_w - 74.0, 30.0),

        card_mic: RectF::xywh(pad, 216.0, cw, 98.0),
        mic_selector: RectF::xywh(inner_x, 244.0, inner_w, 30.0),
        vu_meter: RectF::xywh(inner_x + 62.0, 287.0, inner_w - 166.0, 10.0),
        btn_mic_test: RectF::xywh(inner_x + inner_w - 96.0, 280.0, 96.0, 26.0),

        card_system: RectF::xywh(pad, 324.0, cw, 166.0),
        switch_rows: [
            RectF::xywh(inner_x, 354.0, inner_w, 25.0),
            RectF::xywh(inner_x, 379.0, inner_w, 25.0),
            RectF::xywh(inner_x, 404.0, inner_w, 25.0),
            RectF::xywh(inner_x, 429.0, inner_w, 25.0),
        ],
        switches: [
            RectF::xywh(inner_x + inner_w - 38.0, 356.5, 38.0, 20.0),
            RectF::xywh(inner_x + inner_w - 38.0, 381.5, 38.0, 20.0),
            RectF::xywh(inner_x + inner_w - 38.0, 406.5, 38.0, 20.0),
            RectF::xywh(inner_x + inner_w - 38.0, 431.5, 38.0, 20.0),
        ],
        divider_y: 458.0,
        update_status: RectF::xywh(inner_x, 463.0, 224.0, 20.0),
        update_progress: RectF::xywh(inner_x, 483.0, 224.0, 3.5),
        btn_update: RectF::xywh(inner_x + inner_w - 172.0, 462.0, 90.0, 22.0),
        btn_release_notes: RectF::xywh(inner_x + inner_w - 78.0, 462.0, 78.0, 22.0),

        btn_import: RectF::xywh(pad, 498.0, 168.0, 32.0),
        btn_exit: RectF::xywh(w - pad - 208.0, 498.0, 92.0, 32.0),
        btn_minimize: RectF::xywh(w - pad - 108.0, 498.0, 108.0, 32.0),
    }
}

fn hit_test_layout(layout: &SettingsLayout, x: f32, y: f32) -> Option<ControlId> {
    if layout.btn_hotkey.contains(x, y) {
        return Some(ControlId::HotkeyBtn);
    }
    for (idx, seg) in segmented_rects(layout.seg_mode, 3).into_iter().enumerate() {
        if seg.contains(x, y) {
            return Some(ControlId::ModeSeg(idx));
        }
    }
    for (idx, seg) in segmented_rects(layout.seg_lang, 3).into_iter().enumerate() {
        if seg.contains(x, y) {
            return Some(ControlId::LangSeg(idx));
        }
    }
    if layout.mic_selector.contains(x, y) {
        return Some(ControlId::MicSelector);
    }
    if layout.btn_mic_test.contains(x, y) {
        return Some(ControlId::MicTestBtn);
    }
    let switch_ids = [
        ControlId::SwitchLive,
        ControlId::SwitchSound,
        ControlId::SwitchAutostart,
        ControlId::SwitchAutoUpdates,
    ];
    for (row, id) in layout.switch_rows.iter().zip(switch_ids) {
        if row.contains(x, y) {
            return Some(id);
        }
    }
    if layout.btn_update.contains(x, y) {
        return Some(ControlId::UpdateBtn);
    }
    if layout.btn_release_notes.contains(x, y) {
        return Some(ControlId::ReleaseNotesBtn);
    }
    if layout.btn_import.contains(x, y) {
        return Some(ControlId::ImportBtn);
    }
    if layout.btn_exit.contains(x, y) {
        return Some(ControlId::ExitBtn);
    }
    if layout.btn_minimize.contains(x, y) {
        return Some(ControlId::MinimizeBtn);
    }
    None
}

const FOCUS_ORDER: [ControlId; 12] = [
    ControlId::HotkeyBtn,
    ControlId::ModeSeg(0),
    ControlId::LangSeg(0),
    ControlId::MicSelector,
    ControlId::MicTestBtn,
    ControlId::SwitchLive,
    ControlId::SwitchSound,
    ControlId::SwitchAutostart,
    ControlId::SwitchAutoUpdates,
    ControlId::UpdateBtn,
    ControlId::ImportBtn,
    ControlId::MinimizeBtn,
];

pub struct SettingsWindow {
    hwnd: HWND,
    state: Rc<RefCell<SettingsState>>,
}

struct SettingsState {
    hwnd: HWND,
    dpi: u32,
    palette: ThemePalette,
    res: CanvasResources,
    rt: Option<ID2D1HwndRenderTarget>,
    layout: SettingsLayout,

    config: UserConfig,
    devices: Vec<AudioInputDeviceInfo>,
    mic_testing: bool,
    mic_level_smooth: f32,
    capturing_hotkey: bool,
    capture_held_mods: BTreeSet<ModifierKey>,
    capture_peak_mods: BTreeSet<ModifierKey>,
    capture_any_key_down: bool,
    update_status: UpdateStatus,
    action_tx: Sender<SettingsAction>,

    hovered: Option<ControlId>,
    pressed: Option<ControlId>,
    focused: Option<ControlId>,
    tracking_mouse: bool,
    switch_anim: [f32; 4],
    anim_timer_active: bool,
}

impl SettingsState {
    fn switch_targets(&self) -> [f32; 4] {
        [
            if self.config.show_live_text { 1.0 } else { 0.0 },
            if self.config.sound_cues { 1.0 } else { 0.0 },
            if self.config.autostart { 1.0 } else { 0.0 },
            if self.config.auto_check_updates { 1.0 } else { 0.0 },
        ]
    }

    fn needs_animation(&self) -> bool {
        if self.mic_testing && self.mic_level_smooth > 0.005 {
            return true;
        }
        let targets = self.switch_targets();
        self.switch_anim
            .iter()
            .zip(targets)
            .any(|(cur, tgt)| (cur - tgt).abs() > 0.01)
    }

    fn sync_anim_timer(&mut self) {
        let need = self.mic_testing || self.needs_animation();
        if need && !self.anim_timer_active && !self.hwnd.0.is_null() {
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_ANIM_ID, 33, None);
            }
            self.anim_timer_active = true;
        } else if !need && self.anim_timer_active && !self.hwnd.0.is_null() {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM_ID);
            }
            self.anim_timer_active = false;
        }
    }

    fn invalidate(&self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    fn selected_mic_label(&self) -> String {
        if let Some(id) = self.config.input_device_id.as_deref()
            && let Some(dev) = self.devices.iter().find(|d| d.id == id)
        {
            return dev.name.clone();
        }
        "Системный по умолчанию".to_string()
    }

    fn update_btn_info(&self) -> (String, bool) {
        match &self.update_status {
            UpdateStatus::Available(target) => (format!("Обновить {}", target.tag), true),
            UpdateStatus::Checking { .. } => ("Проверка…".to_string(), false),
            UpdateStatus::Downloading { .. } => ("Загрузка…".to_string(), false),
            UpdateStatus::WaitingForIdle(_) => ("Ожидание…".to_string(), false),
            UpdateStatus::Applying { .. } => ("Перезапуск…".to_string(), false),
            _ => ("Проверить".to_string(), true),
        }
    }

    fn refresh_theme(&mut self) {
        self.palette = ThemePalette::for_mode(detect_windows_theme());
        apply_dwm_window_theme(self.hwnd, &self.palette);
        self.invalidate();
    }
}

impl SettingsWindow {
    pub fn create(
        initial_config: UserConfig,
        action_tx: Sender<SettingsAction>,
    ) -> Result<Self, String> {
        unsafe {
            let hinst = GetModuleHandleW(None)
                .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
            let class_w = wide_null(SETTINGS_CLASS);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_wnd_proc),
                hInstance: hinst.into(),
                hIcon: crate::ui::icon::app_icon(hinst.into()),
                lpszClassName: PCWSTR(class_w.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);
    let _ = WM_SIZE;

            let res = CanvasResources::new()?;
            let palette = ThemePalette::for_mode(detect_windows_theme());
            let switch_anim = [
                if initial_config.show_live_text { 1.0 } else { 0.0 },
                if initial_config.sound_cues { 1.0 } else { 0.0 },
                if initial_config.autostart { 1.0 } else { 0.0 },
                if initial_config.auto_check_updates { 1.0 } else { 0.0 },
            ];

            let state = Rc::new(RefCell::new(SettingsState {
                hwnd: HWND::default(),
                dpi: 96,
                palette,
                res,
                rt: None,
                layout: compute_settings_layout(),
                config: initial_config,
                devices: list_input_devices(),
                mic_testing: false,
                mic_level_smooth: 0.0,
                capturing_hotkey: false,
                capture_held_mods: BTreeSet::new(),
                capture_peak_mods: BTreeSet::new(),
                capture_any_key_down: false,
                update_status: UpdateStatus::Idle,
                action_tx,
                hovered: None,
                pressed: None,
                focused: None,
                tracking_mouse: false,
                switch_anim,
                anim_timer_active: false,
            }));

            let title = wide_null("Диктор — Настройки");
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let ex_style = WS_EX_CONTROLPARENT;
            let raw_ptr = Rc::into_raw(state.clone());
            let hwnd = CreateWindowExW(
                ex_style,
                PCWSTR(class_w.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                220,
                140,
                480,
                580,
                None,
                None,
                Some(hinst.into()),
                Some(raw_ptr as *const _),
            )
            .map_err(|e| {
                let _ = Rc::from_raw(raw_ptr);
                format!("CreateWindowExW settings failed: {e}")
            })?;

            Ok(Self { hwnd, state })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn show(&self, config: &UserConfig) {
        {
            let mut st = self.state.borrow_mut();
            st.config = config.clone();
            st.devices = list_input_devices();
            st.switch_anim = st.switch_targets();
            st.refresh_theme();
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn hide(&self) {
        self.stop_capture_and_test();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn set_mic_level(&self, level: f32) {
        let mut st = self.state.borrow_mut();
        if st.mic_testing {
            st.mic_level_smooth = smooth_level(st.mic_level_smooth, level);
            st.invalidate();
        }
    }

    pub fn set_mic_test_stopped(&self) {
        let mut st = self.state.borrow_mut();
        st.mic_testing = false;
        st.mic_level_smooth = 0.0;
        st.sync_anim_timer();
        st.invalidate();
    }

    pub fn set_update_status(&self, status: &UpdateStatus) {
        let mut st = self.state.borrow_mut();
        st.update_status = status.clone();
        st.invalidate();
    }

    fn stop_capture_and_test(&self) {
        let mut st = self.state.borrow_mut();
        if st.capturing_hotkey {
            st.capturing_hotkey = false;
            Win32KeyboardHook::set_capture_channel(None);
            let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = None);
        }
        if st.mic_testing {
            st.mic_testing = false;
            st.mic_level_smooth = 0.0;
            let _ = st.action_tx.send(SettingsAction::ToggleMicTest(false));
        }
        st.sync_anim_timer();
        st.invalidate();
    }

    /// Проверяет очередь захвата новой горячей клавиши (вызывается по тику таймера в UI-потоке).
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
                st.invalidate();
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
                            let _ = st
                                .action_tx
                                .send(SettingsAction::ConfigUpdated(st.config.clone()));
                        }
                        st.capturing_hotkey = false;
                        st.invalidate();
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
                    let _ = st
                        .action_tx
                        .send(SettingsAction::ConfigUpdated(st.config.clone()));
                }
                st.capturing_hotkey = false;
                st.invalidate();
                finished = true;
                break;
            }
        }
        if finished {
            Win32KeyboardHook::set_capture_channel(None);
            *rx = None;
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn show_mic_popup_menu(st: &mut SettingsState) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let def_w = wide_null("Системный по умолчанию");
        let def_flag = if st.config.input_device_id.is_none() {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(menu, def_flag, 1, PCWSTR(def_w.as_ptr()));
        for (idx, dev) in st.devices.iter().enumerate() {
            let w = wide_null(&dev.name);
            let checked = st.config.input_device_id.as_deref() == Some(dev.id.as_str());
            let flag = if checked {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let _ = AppendMenuW(menu, flag, idx + 2, PCWSTR(w.as_ptr()));
        }

        let scale = st.dpi.max(96) as f32 / 96.0;
        let mut pt = POINT {
            x: (st.layout.mic_selector.left * scale).round() as i32,
            y: ((st.layout.mic_selector.bottom + 4.0) * scale).round() as i32,
        };
        let _ = ClientToScreen(st.hwnd, &mut pt);
        let _ = SetForegroundWindow(st.hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            Some(0),
            st.hwnd,
            None,
        );
        let _ = DestroyMenu(menu);

        if cmd.0 == 1 {
            st.config.input_device_id = None;
            let _ = st
                .action_tx
                .send(SettingsAction::ConfigUpdated(st.config.clone()));
            st.invalidate();
        } else if cmd.0 >= 2 {
            let idx = (cmd.0 - 2) as usize;
            if let Some(dev) = st.devices.get(idx) {
                st.config.input_device_id = Some(dev.id.clone());
                let _ = st
                    .action_tx
                    .send(SettingsAction::ConfigUpdated(st.config.clone()));
                st.invalidate();
            }
        }
    }
}

fn activate_control(st: &mut SettingsState, id: ControlId) {
    match id {
        ControlId::HotkeyBtn => {
            if !st.capturing_hotkey {
                st.capturing_hotkey = true;
                st.capture_held_mods.clear();
                st.capture_peak_mods.clear();
                st.capture_any_key_down = false;
                let (tx, rx) = unbounded();
                Win32KeyboardHook::set_capture_channel(Some(tx));
                let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = Some(rx));
            } else {
                st.capturing_hotkey = false;
                Win32KeyboardHook::set_capture_channel(None);
                let _ = HOTKEY_CAPTURE_RX.lock().map(|mut g| *g = None);
            }
            st.invalidate();
        }
        ControlId::ModeSeg(idx) => {
            if let Some(&mode) = TriggerMode::all().get(idx)
                && st.config.trigger_mode != mode
            {
                st.config.trigger_mode = mode;
                let _ = st
                    .action_tx
                    .send(SettingsAction::ConfigUpdated(st.config.clone()));
                st.invalidate();
            }
        }
        ControlId::LangSeg(idx) => {
            if let Some(&lang) = LanguageMode::all().get(idx)
                && st.config.language_mode != lang
            {
                st.config.language_mode = lang;
                let _ = st
                    .action_tx
                    .send(SettingsAction::ConfigUpdated(st.config.clone()));
                st.invalidate();
            }
        }
        ControlId::MicSelector => {
            show_mic_popup_menu(st);
        }
        ControlId::MicTestBtn => {
            st.mic_testing = !st.mic_testing;
            if !st.mic_testing {
                st.mic_level_smooth = 0.0;
            }
            let _ = st
                .action_tx
                .send(SettingsAction::ToggleMicTest(st.mic_testing));
            st.sync_anim_timer();
            st.invalidate();
        }
        ControlId::SwitchLive => {
            st.config.show_live_text = !st.config.show_live_text;
            let _ = st
                .action_tx
                .send(SettingsAction::ConfigUpdated(st.config.clone()));
            st.sync_anim_timer();
            st.invalidate();
        }
        ControlId::SwitchSound => {
            st.config.sound_cues = !st.config.sound_cues;
            let _ = st
                .action_tx
                .send(SettingsAction::ConfigUpdated(st.config.clone()));
            st.sync_anim_timer();
            st.invalidate();
        }
        ControlId::SwitchAutostart => {
            st.config.autostart = !st.config.autostart;
            let _ = st
                .action_tx
                .send(SettingsAction::ConfigUpdated(st.config.clone()));
            st.sync_anim_timer();
            st.invalidate();
        }
        ControlId::SwitchAutoUpdates => {
            st.config.auto_check_updates = !st.config.auto_check_updates;
            let _ = st
                .action_tx
                .send(SettingsAction::ConfigUpdated(st.config.clone()));
            st.sync_anim_timer();
            st.invalidate();
        }
        ControlId::UpdateBtn => {
            let (_, enabled) = st.update_btn_info();
            if enabled {
                let act = if st.update_status.available_target().is_some() {
                    SettingsAction::InstallUpdate
                } else {
                    SettingsAction::CheckUpdates
                };
                let _ = st.action_tx.send(act);
            }
        }
        ControlId::ReleaseNotesBtn => {
            let _ = st.action_tx.send(SettingsAction::OpenReleaseNotes);
        }
        ControlId::ImportBtn => {
            let _ = st.action_tx.send(SettingsAction::OpenImport);
        }
        ControlId::ExitBtn => {
            let _ = st.action_tx.send(SettingsAction::ExitRequested);
        }
        ControlId::MinimizeBtn => {
            let _ = st.action_tx.send(SettingsAction::MinimizedToTray);
        }
    }
}

fn paint_settings(st: &mut SettingsState) {
    if st.rt.is_none() {
        let Ok(rt) = st.res.create_hwnd_target(st.hwnd, st.dpi as f32) else {
            return;
        };
        st.rt = Some(rt);
    }
    let Some(rt) = st.rt.as_ref() else {
        return;
    };

    let p = st.palette;
    let l = st.layout;
    let res = &st.res;

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&d2d_color(p.window_bg)));

        // Шапка
        if let Some(badge_bg) = brush(rt, p.accent_soft) {
            rt.FillRoundedRectangle(&l.header_badge.rounded(9.0), &badge_bg);
        }
        draw_icon(
            rt,
            res,
            IconKind::Wave,
            (l.header_badge.left + l.header_badge.right) * 0.5,
            (l.header_badge.top + l.header_badge.bottom) * 0.5,
            16.0,
            p.accent,
        );
        draw_text(rt, "Диктор", &res.fmt_title, l.header_title, p.text_primary);
        let sub = if st.config.first_run_completed {
            format!(
                "Автономная диктовка • Нажмите {} в поле ввода",
                st.config.hotkey.display_label()
            )
        } else {
            format!(
                "Зажмите {} или нажмите коротко для свободных рук",
                st.config.hotkey.display_label()
            )
        };
        draw_text(rt, &sub, &res.fmt_caption, l.header_sub, p.text_secondary);

        // Карточка 1: Диктовка
        draw_card(rt, l.card_dictation, SettingsLayoutMetrics::CARD_RADIUS, &p);
        let sec1 = RectF::xywh(l.card_dictation.left + 12.0, l.card_dictation.top + 8.0, 200.0, 16.0);
        draw_text(rt, "ДИКТОВКА", &res.fmt_section, sec1, p.text_secondary);

        draw_text(
            rt,
            "Клавиша",
            &res.fmt_body,
            RectF::xywh(l.card_dictation.left + 12.0, l.btn_hotkey.top, 70.0, l.btn_hotkey.height()),
            p.text_secondary,
        );
        let caps = hotkey_keycaps(&st.config.hotkey);
        draw_keycaps(
            rt,
            res,
            RectF::xywh(
                l.keycaps_start_x,
                l.keycaps_cy - 14.0,
                (l.keycaps_max_right - l.keycaps_start_x).max(60.0),
                28.0,
            ),
            &caps,
            st.capturing_hotkey,
            &p,
        );
        draw_button(
            rt,
            res,
            l.btn_hotkey,
            if st.capturing_hotkey { "Отмена (Esc)" } else { "Изменить…" },
            ButtonStyle::Secondary,
            st.hovered == Some(ControlId::HotkeyBtn),
            st.focused == Some(ControlId::HotkeyBtn),
            false,
            None,
            &p,
        );

        draw_text(
            rt,
            "Режим",
            &res.fmt_body,
            RectF::xywh(l.card_dictation.left + 12.0, l.seg_mode.top, 70.0, l.seg_mode.height()),
            p.text_secondary,
        );
        let mode_labels = [
            trigger_mode_segment_label(TriggerMode::Hybrid),
            trigger_mode_segment_label(TriggerMode::PushToTalk),
            trigger_mode_segment_label(TriggerMode::Toggle),
        ];
        let mode_idx = TriggerMode::all()
            .iter()
            .position(|&m| m == st.config.trigger_mode)
            .unwrap_or(0);
        let hovered_mode = match st.hovered {
            Some(ControlId::ModeSeg(i)) => Some(i),
            _ => None,
        };
        draw_segmented(
            rt,
            res,
            l.seg_mode,
            &mode_labels,
            mode_idx,
            hovered_mode,
            matches!(st.focused, Some(ControlId::ModeSeg(_))),
            false,
            &p,
        );

        draw_text(
            rt,
            "Язык",
            &res.fmt_body,
            RectF::xywh(l.card_dictation.left + 12.0, l.seg_lang.top, 70.0, l.seg_lang.height()),
            p.text_secondary,
        );
        let lang_labels = [
            language_segment_label(LanguageMode::Auto),
            language_segment_label(LanguageMode::Ru),
            language_segment_label(LanguageMode::En),
        ];
        let lang_idx = LanguageMode::all()
            .iter()
            .position(|&lang| lang == st.config.language_mode)
            .unwrap_or(0);
        let hovered_lang = match st.hovered {
            Some(ControlId::LangSeg(i)) => Some(i),
            _ => None,
        };
        draw_segmented(
            rt,
            res,
            l.seg_lang,
            &lang_labels,
            lang_idx,
            hovered_lang,
            matches!(st.focused, Some(ControlId::LangSeg(_))),
            false,
            &p,
        );

        // Карточка 2: Микрофон
        draw_card(rt, l.card_mic, SettingsLayoutMetrics::CARD_RADIUS, &p);
        let sec2 = RectF::xywh(l.card_mic.left + 12.0, l.card_mic.top + 8.0, 200.0, 16.0);
        draw_text(rt, "МИКРОФОН", &res.fmt_section, sec2, p.text_secondary);

        let mic_name = st.selected_mic_label();
        draw_selector(
            rt,
            res,
            l.mic_selector,
            &mic_name,
            st.hovered == Some(ControlId::MicSelector),
            st.focused == Some(ControlId::MicSelector),
            &p,
        );

        draw_text(
            rt,
            "Сигнал",
            &res.fmt_body,
            RectF::xywh(l.card_mic.left + 12.0, l.btn_mic_test.top, 58.0, l.btn_mic_test.height()),
            p.text_secondary,
        );
        draw_vu_meter(rt, l.vu_meter, st.mic_level_smooth, st.mic_testing, &p);
        draw_button(
            rt,
            res,
            l.btn_mic_test,
            if st.mic_testing { "Стоп" } else { "Проверить" },
            if st.mic_testing {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Secondary
            },
            st.hovered == Some(ControlId::MicTestBtn),
            st.focused == Some(ControlId::MicTestBtn),
            false,
            None,
            &p,
        );

        // Карточка 3: Система и обновления
        draw_card(rt, l.card_system, SettingsLayoutMetrics::CARD_RADIUS, &p);
        let sec3 = RectF::xywh(l.card_system.left + 12.0, l.card_system.top + 8.0, 240.0, 16.0);
        draw_text(rt, "СИСТЕМА И ОБНОВЛЕНИЯ", &res.fmt_section, sec3, p.text_secondary);

        let switch_labels = [
            "Живой текст на плавающей панели",
            "Звуковой сигнал начала и конца записи",
            "Запускать вместе с Windows",
            "Автоматически проверять обновления",
        ];
        let switch_ids = [
            ControlId::SwitchLive,
            ControlId::SwitchSound,
            ControlId::SwitchAutostart,
            ControlId::SwitchAutoUpdates,
        ];
        for i in 0..4 {
            let row = l.switch_rows[i];
            let label_r = RectF {
                left: row.left,
                top: row.top,
                right: l.switches[i].left - 10.0,
                bottom: row.bottom,
            };
            let hovered = st.hovered == Some(switch_ids[i]);
            let focused = st.focused == Some(switch_ids[i]);
            draw_text(
                rt,
                switch_labels[i],
                &res.fmt_body,
                label_r,
                p.text_primary,
            );
            draw_switch(rt, l.switches[i], st.switch_anim[i], hovered, focused, &p);
        }

        if let Some(div_b) = brush(rt, p.border) {
            let div_r = RectF::xywh(
                l.card_system.left + 12.0,
                l.divider_y,
                l.card_system.width() - 24.0,
                1.0,
            );
            rt.FillRectangle(&div_r.to_d2d(), &div_b);
        }

        let status_txt = st.update_status.settings_status_text();
        let status_col = match &st.update_status {
            UpdateStatus::Available(_) => p.accent,
            UpdateStatus::Error { .. } => p.danger,
            _ => p.text_secondary,
        };
        draw_text(rt, &status_txt, &res.fmt_caption, l.update_status, status_col);
        if let Some(pct) = st.update_status.download_percent() {
            draw_progress_bar(rt, l.update_progress, pct, &p);
        }

        let (upd_label, upd_enabled) = st.update_btn_info();
        let upd_style = if st.update_status.available_target().is_some() {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Subtle
        };
        draw_button(
            rt,
            res,
            l.btn_update,
            &upd_label,
            upd_style,
            st.hovered == Some(ControlId::UpdateBtn),
            st.focused == Some(ControlId::UpdateBtn),
            !upd_enabled,
            None,
            &p,
        );
        draw_button(
            rt,
            res,
            l.btn_release_notes,
            "Что нового",
            ButtonStyle::Subtle,
            st.hovered == Some(ControlId::ReleaseNotesBtn),
            st.focused == Some(ControlId::ReleaseNotesBtn),
            false,
            None,
            &p,
        );

        // Футер
        draw_button(
            rt,
            res,
            l.btn_import,
            "Распознать аудио…",
            ButtonStyle::Secondary,
            st.hovered == Some(ControlId::ImportBtn),
            st.focused == Some(ControlId::ImportBtn),
            false,
            Some(IconKind::AudioFile),
            &p,
        );
        draw_button(
            rt,
            res,
            l.btn_exit,
            "Выход",
            ButtonStyle::GhostDanger,
            st.hovered == Some(ControlId::ExitBtn),
            st.focused == Some(ControlId::ExitBtn),
            false,
            None,
            &p,
        );
        draw_button(
            rt,
            res,
            l.btn_minimize,
            "Свернуть",
            ButtonStyle::Primary,
            st.hovered == Some(ControlId::MinimizeBtn),
            st.focused == Some(ControlId::MinimizeBtn),
            false,
            None,
            &p,
        );

        let hr = rt.EndDraw(None, None);
        if hr == Err(D2DERR_RECREATE_TARGET.into()) {
            st.rt = None;
        }
    }
}

fn dip_coords(lparam: LPARAM, dpi: u32) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let scale = dpi.max(96) as f32 / 96.0;
    (x_px / scale, y_px / scale)
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                let state_ptr = cs.lpCreateParams as *const RefCell<SettingsState>;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

                let dpi = GetDpiForWindow(hwnd).max(96);
                let state_rc = Rc::from_raw(state_ptr);
                let state_clone = state_rc.clone();
                let _ = Rc::into_raw(state_rc);

                {
                    let mut st = state_clone.borrow_mut();
                    st.hwnd = hwnd;
                    st.dpi = dpi;
                    apply_dwm_window_theme(hwnd, &st.palette);
                    DragAcceptFiles(hwnd, true);
                }

                let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
                let (win_w, win_h) = scaled_window_size(
                    SettingsLayoutMetrics::WIDTH,
                    SettingsLayoutMetrics::HEIGHT,
                    style,
                    WS_EX_CONTROLPARENT,
                    dpi,
                );
                let _ = SetWindowPos(hwnd, None, 0, 0, win_w, win_h, SWP_NOMOVE | SWP_NOZORDER);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(hwnd, &mut ps);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    paint_settings(&mut rc.borrow_mut());
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_SIZE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let st = rc.borrow();
                    let w = (lparam.0 & 0xFFFF) as u32;
                    let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                    if let Some(rt) = st.rt.as_ref()
                        && w > 0
                        && h > 0
                    {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w,
                            height: h,
                        });
                    }
                    st.invalidate();
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    let new_dpi = (wparam.0 & 0xFFFF) as u32;
                    st.dpi = new_dpi.max(96);
                    if let Some(rt) = st.rt.as_ref() {
                        rt.SetDpi(st.dpi as f32, st.dpi as f32);
                    }
                    st.invalidate();
                }
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    rc.borrow_mut().refresh_theme();
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    if !st.tracking_mouse {
                        request_mouse_leave(hwnd);
                        st.tracking_mouse = true;
                    }
                    let (x, y) = dip_coords(lparam, st.dpi);
                    let next = hit_test_layout(&st.layout, x, y);
                    if next != st.hovered {
                        st.hovered = next;
                        st.invalidate();
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    st.tracking_mouse = false;
                    if st.hovered.is_some() || st.pressed.is_some() {
                        st.hovered = None;
                        st.pressed = None;
                        st.invalidate();
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    let (x, y) = dip_coords(lparam, st.dpi);
                    st.pressed = hit_test_layout(&st.layout, x, y);
                    st.focused = st.pressed;
                    st.invalidate();
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    let (x, y) = dip_coords(lparam, st.dpi);
                    let released = hit_test_layout(&st.layout, x, y);
                    let pressed = st.pressed.take();
                    if let (Some(p_id), Some(r_id)) = (pressed, released)
                        && p_id == r_id
                    {
                        activate_control(&mut st, r_id);
                    }
                    st.invalidate();
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    let vk = wparam.0 as u16;
                    if vk == VK_TAB.0 {
                        let shift = (GetKeyState(VK_SHIFT.0 as i32) & (0x8000u16 as i16)) != 0;
                        let cur = st
                            .focused
                            .and_then(|f| FOCUS_ORDER.iter().position(|x| std::mem::discriminant(x) == std::mem::discriminant(&f)));
                        let next_idx = match (cur, shift) {
                            (None, false) => 0,
                            (None, true) => FOCUS_ORDER.len() - 1,
                            (Some(i), false) => (i + 1) % FOCUS_ORDER.len(),
                            (Some(0), true) => FOCUS_ORDER.len() - 1,
                            (Some(i), true) => i - 1,
                        };
                        st.focused = Some(FOCUS_ORDER[next_idx]);
                        st.invalidate();
                        return LRESULT(0);
                    } else if vk == VK_SPACE.0 || vk == VK_RETURN.0 {
                        if let Some(fid) = st.focused {
                            activate_control(&mut st, fid);
                            return LRESULT(0);
                        }
                    } else if vk == VK_LEFT.0 || vk == VK_RIGHT.0 {
                        let delta: isize = if vk == VK_RIGHT.0 { 1 } else { -1 };
                        match st.focused {
                            Some(ControlId::ModeSeg(_)) => {
                                let cur = TriggerMode::all()
                                    .iter()
                                    .position(|&m| m == st.config.trigger_mode)
                                    .unwrap_or(0) as isize;
                                let next = (cur + delta).rem_euclid(3) as usize;
                                activate_control(&mut st, ControlId::ModeSeg(next));
                                return LRESULT(0);
                            }
                            Some(ControlId::LangSeg(_)) => {
                                let cur = LanguageMode::all()
                                    .iter()
                                    .position(|&l| l == st.config.language_mode)
                                    .unwrap_or(0) as isize;
                                let next = (cur + delta).rem_euclid(3) as usize;
                                activate_control(&mut st, ControlId::LangSeg(next));
                                return LRESULT(0);
                            }
                            _ => {}
                        }
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_TIMER if wparam.0 == TIMER_ANIM_ID => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(rc) = ptr.as_ref() {
                    let mut st = rc.borrow_mut();
                    let targets = st.switch_targets();
                    for (cur, tgt) in st.switch_anim.iter_mut().zip(targets) {
                        *cur += (tgt - *cur) * 0.36;
                        if (*cur - tgt).abs() < 0.01 {
                            *cur = tgt;
                        }
                    }
                    if !st.mic_testing && st.mic_level_smooth > 0.0 {
                        st.mic_level_smooth = smooth_level(st.mic_level_smooth, 0.0);
                        if st.mic_level_smooth < 0.005 {
                            st.mic_level_smooth = 0.0;
                        }
                    }
                    st.sync_anim_timer();
                    st.invalidate();
                }
                LRESULT(0)
            }
            WM_DROPFILES => {
                let path = super::import::dropped_file(wparam);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(state) = ptr.as_ref() {
                    let _ = state
                        .borrow()
                        .action_tx
                        .send(SettingsAction::DroppedAudio(path));
                }
                LRESULT(0)
            }
            WM_ACTIVATE if (wparam.0 & 0xFFFF) == WA_INACTIVE as usize => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if let Some(state) = ptr.as_ref()
                    && let Ok(mut state) = state.try_borrow_mut()
                    && state.capturing_hotkey
                {
                    state.capturing_hotkey = false;
                    Win32KeyboardHook::set_capture_channel(None);
                    let _ = HOTKEY_CAPTURE_RX
                        .lock()
                        .map(|mut receiver| *receiver = None);
                    state.invalidate();
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if !ptr.is_null() {
                    let st = (&*ptr).borrow();
                    let _ = st.action_tx.send(SettingsAction::MinimizedToTray);
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SettingsState>;
                if !ptr.is_null() {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    let rc = Rc::from_raw(ptr);
                    if rc.borrow().anim_timer_active {
                        let _ = KillTimer(Some(hwnd), TIMER_ANIM_ID);
                    }
                    drop(rc);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_layout_fits_compact_bounds_and_hit_tests_cleanly() {
        let l = compute_settings_layout();
        assert!(l.card_system.bottom < SettingsLayoutMetrics::HEIGHT);
        assert!(l.btn_minimize.bottom <= SettingsLayoutMetrics::HEIGHT - 10.0);
        assert!(l.card_dictation.bottom < l.card_mic.top);
        assert!(l.card_mic.bottom < l.card_system.top);
        assert!(l.card_system.bottom < l.btn_minimize.top);

        let hk_cx = (l.btn_hotkey.left + l.btn_hotkey.right) * 0.5;
        let hk_cy = (l.btn_hotkey.top + l.btn_hotkey.bottom) * 0.5;
        assert_eq!(hit_test_layout(&l, hk_cx, hk_cy), Some(ControlId::HotkeyBtn));

        let mode_segs = segmented_rects(l.seg_mode, 3);
        assert_eq!(
            hit_test_layout(&l, (mode_segs[1].left + mode_segs[1].right) * 0.5, (mode_segs[1].top + mode_segs[1].bottom) * 0.5),
            Some(ControlId::ModeSeg(1))
        );

        let sw_row = l.switch_rows[2];
        assert_eq!(
            hit_test_layout(&l, sw_row.left + 10.0, (sw_row.top + sw_row.bottom) * 0.5),
            Some(ControlId::SwitchAutostart)
        );
        assert_eq!(hit_test_layout(&l, 1.0, 1.0), None);
    }
}
