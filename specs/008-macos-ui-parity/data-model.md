# Data Model: macOS Custom UI Controls

**Feature**: `008-macos-ui-parity` | **Date**: 2026-12-08

## 1. `MacButtonStyle` и `DictorButtonView` (`src/ui/macos/widgets.rs`)
- `MacButtonStyle`: `Primary`, `Secondary`, `Subtle`, `GhostDanger`.
- `MacIconKind`: `Wave`, `Mic`, `ChevronDown`, `AudioFile`, `Copy`, `Save`.
- Поля `ButtonViewIvars`: `title: RefCell<String>`, `style: Cell<MacButtonStyle>`, `icon: Cell<Option<MacIconKind>>`, `enabled: Cell<bool>`, `hovered: Cell<bool>`, `pressed: Cell<bool>`, `on_click: VoidCallback`.

## 2. `DictorSelectorView` (`src/ui/macos/widgets.rs`)
- Поля `SelectorViewIvars`: `title: RefCell<String>`, `hovered: Cell<bool>`, `on_press: SelectorCallback`.
- Отрисовывает капсулу с иконкой микрофона, усечением текста (`NSLineBreakMode::ByTruncatingTail`) и шевроном; при клике вызывает `on_press(self, event)` для показа нативного `NSMenu`.

## 3. Прочие визуальные контейнеры
- `DictorBadgeView`: `32×32` акцентная иконка волны в шапке Настроек.
- `DictorTextBoxBgView`: скруглённый контейнер `subtle_bg` + `1px` `border` вокруг `NSScrollView`/`NSTextView` в Импорте.
- `DictorDropView`: корневой `NSView` с `NSDraggingDestination` (`draggingEntered`, `draggingExited`, `performDragOperation`) и `viewDidChangeEffectiveAppearance`.
