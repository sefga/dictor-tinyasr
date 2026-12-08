# macOS UI Contract

**Feature**: `008-macos-ui-parity` | **Date**: 2026-12-08

## 1. Контракт с `AppCoordinator`
Все публичные структуры и методы (`SettingsWindow`, `SettingsAction`, `ImportWindow`, `ImportAction`, `OverlayWindow`, `OverlayModel`, `OverlayPhase`, `HOTKEY_CAPTURE_RX`) в `src/ui/macos/` сохраняют точные сигнатуры без изменений в `src/app/coordinator.rs`.

## 2. Контракт управления памятью (Reference Cycles)
- `SettingsWindow::drop` сбрасывает `state_slot` (`*self.state_slot.borrow_mut() = None`) и очищает делегата окна, разрывая цикл ссылок между `NSView`-коллбэками и `SettingsState`.
- `DictorButtonView::mouseUp` проверяет попадание курсора внутрь `self.bounds()` перед вызовом `on_click`.
- Отключённая кнопка (`enabled = false`) игнорирует `mouseDown` / `mouseUp` и рисуется приглушённым стилем.

## 3. Контракт CI (`macos-15`)
- `cargo check --all-targets --locked` → `0` ошибок.
- `cargo clippy --no-deps --all-targets --locked -- -D warnings` → `0` предупреждений.
- `cargo test --release --locked` → все тесты проходят.
- `otool -L dist/Dictor.app/Contents/MacOS/dictor` → только `/System/Library/` и `/usr/lib/`.
