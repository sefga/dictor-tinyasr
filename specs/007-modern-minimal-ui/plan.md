# Implementation Plan: Современный минималистичный интерфейс Диктора (Windows и macOS)

**Branch**: `007-modern-minimal-ui` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/007-modern-minimal-ui/spec.md`

## Summary

Перерабатываем визуальный слой Диктора (окно Настроек, окно Распознавания файла и плавающий Оверлей) на Windows и macOS в единой компактной карточной дизайн-системе с автоматической адаптацией к светлой/тёмной теме ОС и мятно-изумрудным акцентом — строго на чистом Rust и встроенных системных API (`Direct2D` + `DirectWrite` + динамический `dwmapi.dll` на Windows; `AppKit` + `NSVisualEffectView` + `NSSwitch` + `NSSegmentedControl` + `CALayer` на macOS), без добавления внешних GUI-крейтов и без изменения бизнес-логики в `AppCoordinator`.

## Technical Context

**Language/Version**: Rust (`edition = 2024`, rustc `1.97.1`)

**Primary Dependencies**: Существующие зависимости [Cargo.toml](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/Cargo.toml) без новых крейтов: `windows = "0.61"` (Windows: `Direct2D`, `DirectWrite`, `Gdi`, `Registry`, `LibraryLoader`, `UI_Controls`, `UI_HiDpi`, `UI_WindowsAndMessaging`) и `objc2` / `objc2-app-kit` / `objc2-core-graphics` / `objc2-foundation` (macOS).

**Storage**: Без изменений (`UserConfig`, `HistoryStore` не меняются; настройки темы берутся напрямую из ОС).

**Testing**: `cargo test --release --locked --offline`, `cargo clippy --no-deps --all-targets --locked -- -D warnings`, модульные тесты геометрии/контрастности/интерполяции и существующие UI-тесты в `src/ui/windows/import.rs`.

**Target Platform**: Windows 10/11 (`x86_64-pc-windows-msvc`, `+crt-static`) и macOS Apple Silicon (`aarch64-apple-darwin`, `Dictor.app`).

**Project Type**: Native desktop application (`src/ui/` + общие модели темы).

**Performance Goals**: `0%` фонового CPU в покое (отрисовка только по событиям ОС, наведению, переключению тумблера или во время активного теста микрофона / показа оверлея на существующем тике 33 мс).

**Constraints**: Прирост размера `dictor.exe` `<= +256 KiB`; 0 сторонних DLL/dylib; 100% сохранение публичных интерфейсов `SettingsWindow`, `ImportWindow`, `OverlayWindow` для `AppCoordinator`; полный русский UI.

**Scale/Scope**: 3 визуальных окна (`Settings`, `Import`, `Overlay`) на 2 платформах (`Windows`, `macOS`). Трей-меню и системные иконки трея ([tray.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/windows/tray.rs), [icon.rs](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/src/ui/icon.rs)) не меняются.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Автономный нативный бандл/бинарник без внешних зависимостей**: **PASS** — используются только системные API Win32/Direct2D/DirectWrite/dwmapi (через `LoadLibraryW`/`GetProcAddress`) и AppKit/CoreGraphics. Новых крейтов или runtime-библиотек не добавляется.
- **II. 100% локальная приватность и точность исходного вывода**: **PASS** — сетевой код и распознавание речи не затрагиваются.
- **III. Неинтрузивный UX уровня Wispr Flow**: **PASS** — оверлей сохраняет `WS_EX_NOACTIVATE` / `NonactivatingPanel`, отсутствие перехвата фокуса и работу `Esc`.
- **IV. Переносимость и чистота рабочей папки**: **PASS** — новые файлы настроек/кэша на диск не пишутся; сохраняется `+crt-static` и `PerMonitorV2`.
- **V. Строгая дисциплина границ и фактологическая верификация**: **PASS** — изменения ограничены `src/ui/`, без правок координатора/ASR/updater; добавляются unit-тесты на палитру, хит-тест геометрии, сглаживание и проверяется релизная сборка.

## Project Structure

### Documentation (this feature)

```text
specs/007-modern-minimal-ui/
├── spec.md                       # Функциональная спецификация и Clarifications
├── plan.md                       # Настоящий план реализации
├── research.md                   # Phase 0 исследование системных API (D2D, DWM, AppKit)
├── data-model.md                 # Токены ThemePalette, геометрия карточек, OverlayWaveState
├── quickstart.md                 # Команды и чеклист верификации
├── contracts/
│   └── ui-theme-contract.md      # Контракты SettingsWindow/ImportWindow/OverlayWindow и theme.rs
└── checklists/
    ├── requirements.md           # Чеклист качества спецификации
    └── ux.md                     # Чеклист качества UX-требований (генерируется в /speckit-checklist)
```

### Source Code (repository root)

```text
src/ui/
├── mod.rs                        # Экспорт модуля theme (+ существующие реэкспорты)
├── theme.rs                      # [NEW] ThemeMode, ThemePalette, Rgba, hotkey_keycaps, OverlayWaveState, smooth_level + unit tests
├── windows/
│   ├── mod.rs                    # Подключение canvas (+ существующие модули и WM_APP_*)
│   ├── canvas.rs                 # [NEW] Лёгкие D2D/DWrite примитивы (карточки, кейкапы, сегменты, тумблеры, капсулы, иконки, DWM titlebar, тема из реестра)
│   ├── overlay.rs                # Плавная lerp-волна, внутренний блик, улучшенные отступы
│   ├── settings.rs               # Direct2D карточный UI (Диктовка / Микрофон / Система), TrackPopupMenu, клавиатура, таймер только при анимации
│   └── import.rs                 # Direct2D двухблочная drop-зона + нативный бесшовный EDIT + кнопки Копировать/Сохранить
└── macos/
    ├── widgets.rs                # Стилизованные карточки (CALayer), NSVisualEffectView, NSSwitch, NSSegmentedControl, кейкапы, VU-метр, пунктирный DropView
    ├── overlay.rs                # Плавная lerp-волна, внутренний блик, улучшенные отступы
    ├── settings.rs               # Карточная компоновка на AppKit с авто-темой и компактной строкой обновлений
    └── import.rs                 # Двухкарточный AppKit макет с акцентной drop-зоной и чистым NSTextView
```

**Structure Decision**: Выносим общие токены и математику UI в чистый платформенно-независимый модуль `src/ui/theme.rs`, а общий Direct2D/DWM инструментарий Windows — в `src/ui/windows/canvas.rs` (чтобы избежать дублирования кода между `windows/settings.rs` и `windows/import.rs`). На macOS переиспользуем и расширяем существующий `src/ui/macos/widgets.rs`. Вся внешняя логика (`src/app/coordinator.rs`, `src/hotkey/`, `src/audio/`, `src/asr/`, `src/update/`, `src/ui/icon.rs`, `src/ui/*/tray.rs`, `Cargo.toml`, `Cargo.lock`) остаётся полностью неизменной.

## Design Decisions & Traceability

1. **FR-001, FR-011** → `ThemeMode` / `ThemePalette` + `detect_system_theme()` (`RegGetValueW` на Win / `effectiveAppearance` на macOS) + динамический вызов `dwmapi.dll` (`DwmSetWindowAttribute`) → `src/ui/theme.rs`, `src/ui/windows/canvas.rs`, `src/ui/macos/widgets.rs` → verify: контрастные unit-тесты в `theme.rs`, `cargo clippy`, ручной тест Light/Dark и `WM_SETTINGCHANGE`.
2. **FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-010** → Карточная компоновка `460×544`, кейкапы `hotkey_keycaps`, сегменты `TriggerMode`/`LanguageMode`, капсула-селектор микрофона + `TrackPopupMenu`, векторный VU-метр, тумблеры, компактная строка версии + `IsDialogMessageW`-совместимая клавиатура и экономичный таймер (`0%` idle CPU) → `src/ui/windows/settings.rs`, `src/ui/macos/settings.rs` → verify: unit-тесты hit-test и layout в `settings.rs`, `cargo test`, ручной smoke тест.
3. **FR-008, FR-010, FR-012** → Двухкарточный экран Импорта с подсвечиваемой при наведении drop-зоной, сегментами языка, тонким прогресс-баром, бесшовным нативным `EDIT` / `NSTextView` и кнопками «Копировать» / «Сохранить TXT…» → `src/ui/windows/import.rs`, `src/ui/macos/import.rs` → verify: существующие тесты `WM_DROPFILES` + `save_txt` + новые hit-test/state тесты, ручной smoke тест.
4. **FR-009** → Шлифовка оверлея через `OverlayWaveState` (`lerp`), 1px внутренний блик, улучшенные отступы без изменения контракта и `WS_EX_NOACTIVATE` → `src/ui/windows/overlay.rs`, `src/ui/macos/overlay.rs` → verify: unit-тесты `OverlayWaveState` и визуальный smoke тест диктовки.

## Post-Design Constitution Check

Повторная проверка после Phase 1 (`data-model.md`, `contracts/ui-theme-contract.md`):
- Нарушений Конституции нет. `Complexity Tracking` не требуется.
- `Cargo.toml` и `Cargo.lock` не требуют изменений.
- Границы изменений строго локализованы в `src/ui/`.
