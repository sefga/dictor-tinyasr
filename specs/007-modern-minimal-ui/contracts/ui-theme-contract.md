# UI & Coordinator Contract

**Feature**: `007-modern-minimal-ui` | **Date**: 2026-12-08

## 1. Сохранность публичного контракта для `AppCoordinator`

Редизайн **НЕ меняет** сигнатуры методов и каналы действий, которыми пользуется [coordinator.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/app/coordinator.rs) и [ui/mod.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/mod.rs):

### `SettingsWindow` & `SettingsAction`
- `SettingsAction`: `ConfigUpdated(UserConfig)`, `ToggleMicTest(bool)`, `MinimizedToTray`, `ExitRequested`, `OpenImport`, `DroppedAudio(Result<PathBuf, String>)`, `CheckUpdates`, `InstallUpdate`, `OpenReleaseNotes`.
- Методы:
  - `create(...) -> Result<Self, String>`
  - `hwnd(&self) -> HWND` (Windows) / `is_visible(&self) -> bool` (macOS)
  - `show(&self, config: &UserConfig)`
  - `hide(&self)`
  - `set_mic_level(&self, level: f32)`
  - `set_mic_test_stopped(&self)`
  - `set_update_status(&self, status: &UpdateStatus)`
  - `poll_hotkey_capture(&self, rx: &mut Option<Receiver<(u32, bool)>>)`
  - `refresh_accessibility_status(&self)` (macOS)

### `ImportWindow` & `ImportAction`
- `ImportAction`: `Choose`, `Drop(Result<PathBuf, String>)`, `Cancel`, `Copy`, `Save` (+ `VisibilityChanged` на macOS).
- Методы:
  - `create(...) -> Result<Self, String>`
  - `hwnd(&self) -> HWND` (Windows) / `is_visible(&self) -> bool` (macOS)
  - `show(&self, language: LanguageMode)`
  - `language(&self) -> LanguageMode`
  - `set_busy(&mut self, busy: bool)`
  - `report(&self, text: &str)`
  - `progress(&self, percent: u32)`
  - `finish(&mut self, result: Result<Option<String>, String>)`
  - `choose(&self) -> Result<Option<PathBuf>, String>`
  - `copy(&self) -> Result<(), String>`
  - `save(&self) -> Result<bool, String>`

### `OverlayWindow`, `OverlayModel`, `OverlayPhase`
- Контракт полностью сохраняется (`create`, `update(OverlayModel)`, `hide`).
- На Windows и macOS сохраняются `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST` и `NonactivatingPanel | ignoresMouseEvents = true`.

## 2. Контракт общего UI-модуля `src/ui/theme.rs`
- `ThemePalette::for_mode(mode: ThemeMode) -> ThemePalette`
- `detect_system_theme() -> ThemeMode` (Windows: чтение реестра; macOS: `NSApp.effectiveAppearance`; другие ОС в тестах: `ThemeMode::Light`).
- `hotkey_keycaps(binding: &HotkeyBinding) -> Vec<String>` — непустой вектор для валидной комбинации, fallback `["Не задано"]`.
- `OverlayWaveState::step(&mut self, level_rms: f32)` — плавная интерполяция значений `[0.10, 1.0]`.
- `smooth_level(current: f32, target: f32) -> f32` — затухающее сглаживание `[0.0, 1.0]`.

## 3. Контракт поведения на Windows (`WM_DROPFILES`, `IsDialogMessageW`, `Theme`)
- `ImportWindow` по-прежнему обрабатывает `WM_DROPFILES` напрямую на своём `HWND` (существующий unit-тест `import_window_routes_a_windows_file_drop_to_the_import_queue` в [windows/import.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/windows/import.rs#L471) обязан проходить без модификации логики теста).
- `SettingsWindow` также продолжает принимать `WM_DROPFILES` на всём окне.
- При смене системной темы (`WM_SETTINGCHANGE`) окна перерисовываются с актуальной `ThemePalette` и переустанавливают DWM-атрибуты заголовка.
