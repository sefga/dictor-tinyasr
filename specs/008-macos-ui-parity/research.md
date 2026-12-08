# Phase 0 Research: Полное визуальное единство и проверка сборки macOS UI

**Feature**: `008-macos-ui-parity` | **Date**: 2026-12-08

## 1. Кастомные кнопки и селектор микрофона в `objc2-app-kit 0.3`

- **Decision**: Использовать кастомные подклассы `NSView` (`DictorButtonView`, `DictorSelectorView`, `DictorBadgeView`, `DictorTextBoxBgView`) поверх `NSBezierPath`, `NSColor::colorWithSRGBRed_green_blue_alpha`, `NSTrackingArea` (`MouseEnteredAndExited | ActiveAlways | InVisibleRect`) и `NSMenu::popUpContextMenu_withEvent_forView`.
- **Rationale**: Системные `NSButton` (`NSBezelStyle::Push`) и `NSPopUpButton` на macOS не позволяют достичь единой мятно-изумрудной палитры, аккуратной `GhostDanger` подсветки «Выход» и плоских скруглённых капсул. При этом `NSMenu::popUpContextMenu_withEvent_forView` оставляет нативное всплывающее меню macOS для длинных списков микрофонов.
- **Alternatives considered**:
  - *Перекрашивать системный `NSButton` через `bezelColor`*: не даёт одинакового вида для `Secondary` / `Subtle` / `GhostDanger` и всё равно ограничивается системной формой.

## 2. Живое переключение светлой/тёмной темы и фокус при открытии

- **Decision**: Переопределить `viewDidChangeEffectiveAppearance` в корневом `DictorDropView`, вызывая `super`, обновляя `style_window_chrome` (`setTitlebarAppearsTransparent: true` + `setBackgroundColor`) и помечая все дочерние представления через `mark_subtree_needs_display`. В `SettingsWindow::show` и `ImportWindow::show` вызывать `sync_dock_visibility(true, mtm)`, `makeKeyAndOrderFront(None)`, `orderFrontRegardless()` и `NSApplication::sharedApplication(mtm).activate()`.
- **Rationale**: `windowDidBecomeKey` срабатывает только при активации окна; `viewDidChangeEffectiveAppearance` обновляет открытое окно мгновенно даже в фоне при смене темы в Системных настройках.

## 3. Проверка компиляции и упаковки на реальном macOS Apple Silicon

- **Decision**: Проверить итоговый код через GitHub Actions workflow [ci.yml](file:///c:/Desk/Проекты/_В%20работе/локальный%20wisper/.github/workflows/ci.yml) на раннере `macos-15` (`cargo check --all-targets --locked`, `cargo clippy --no-deps --all-targets --locked -- -D warnings`, `cargo test --release --locked`, `scripts/build-macos-app.sh --target aarch64-apple-darwin --package`, `lipo`, `otool -L`).
- **Rationale**: На локальной Windows-машине отсутствуют кэшированные macOS-крейты (`objc2-cloud-kit`) и macOS AppKit SDK. Только реальный `macos-15` раннер гарантирует 100% валидность всех `objc2-app-kit` типов, селекторов, `clippy -D warnings` и `otool -L`.
