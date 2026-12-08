# Tasks: Полное визуальное единство и подтверждённая сборка UI для macOS

**Input**: Design documents from `/specs/008-macos-ui-parity/`
**Prerequisites**: `plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/macos-ui-contract.md`

**Format**: `- [ ] [TaskID] [P?] [Story?] Description with exact file path`

---

## Phase 1: Foundational (Custom Controls & Live Appearance in `widgets.rs`)

**Purpose**: Обеспечить базовые кастомные виджеты AppKit и мгновенное обновление темы без добавления зависимостей (FR-001, FR-005, FR-007).

- [X] T001 Реализовать `MacButtonStyle`, `MacIconKind`, `draw_mac_icon` и `DictorButtonView` (с `NSTrackingArea`, `mouseEntered`/`mouseExited`/`mouseDown`/`mouseUp`, проверкой границ и отключённого состояния) в `src/ui/macos/widgets.rs` (FR-001, FR-007).
- [X] T002 Реализовать `DictorSelectorView`, `DictorBadgeView`, `DictorTextBoxBgView`, hover-отклик на `DictorSegmentedView`/`DictorSwitchView` и `viewDidChangeEffectiveAppearance` в `DictorDropView` в `src/ui/macos/widgets.rs` (FR-002, FR-003, FR-004, FR-005).

---

## Phase 2: User Story 1 - Окно Настроек на Mac в едином стиле (Priority: P1) 🎯 MVP

**Goal**: Перевести все кнопки и селектор микрофона в окне Настроек macOS на кастомные виджеты с логотипом-волной и разрывом цикла ссылок.

- [X] T003 [US1] Перевести кнопки (`btn_ax_open`, `btn_hotkey`, `btn_mic_test`, `btn_update`, `btn_release_notes`, `btn_import`, `btn_exit`, `btn_minimize`) и `DictorBadgeView` в `src/ui/macos/settings.rs` на `DictorButtonView` и кастомную шапку (FR-001, FR-003, SC-001).
- [X] T004 [US1] Заменить `NSPopUpButton` микрофона на `DictorSelectorView` + динамическое `NSMenu` (`build_mic_menu`, `onSelectMic:`), обеспечить вывод на передний план (`orderFrontRegardless` + `activate`) и сброс `state_slot` в `Drop` в `src/ui/macos/settings.rs` (FR-002, FR-006, SC-001, SC-002).

---

## Phase 3: User Story 2 - Окно Импорта и активация окон на Mac (Priority: P2)

**Goal**: Перевести кнопки и текстовую область окна Импорта на единый стиль с подложкой, иконками, подсветкой drop-зоны и корректным выводом на передний план.

- [X] T005 [US2] Заменить кнопки (`choose_btn`, `cancel_btn`, `copy_btn`, `save_btn`) на `DictorButtonView` с иконками `Copy`/`Save` и обернуть `NSScrollView`/`NSTextView` в `DictorTextBoxBgView` в `src/ui/macos/import.rs` (FR-001, FR-004, SC-001).
- [X] T006 [US2] Обеспечить подсветку `DictorDropZoneView` при перетаскивании файла по всему окну и вывод на передний план (`orderFrontRegardless` + `activate`) в `src/ui/macos/import.rs` (FR-004, FR-006, SC-002).

---

## Phase 4: User Story 3 - Подтверждённая сборка на реальном macOS CI и Windows-верификация (Priority: P3)

**Goal**: Провести реальную компиляцию, `clippy -D warnings`, тесты и упаковку `Dictor.app` на раннере `macos-15` в GitHub Actions, устранить любые замечания компилятора и подтвердить чистоту Windows.

- [X] T007 Проверить локально на Windows `git diff -- Cargo.toml Cargo.lock`, `cargo check --all-targets --locked --offline`, `cargo clippy --no-deps --all-targets --locked --offline -- -D warnings` и `cargo test --release --locked --offline` (FR-007, SC-004).
- [X] T008 [US3] Зафиксировать изменения UI и спецификаций в `git` и отправить в `origin/master`, запустив CI workflow `.github/workflows/ci.yml` (FR-008, SC-003).
- [X] T009 [US3] Проконтролировать выполнение `macos-15` и `windows-latest` в GitHub Actions (`gh run watch`), при наличии ошибок/предупреждений в `src/ui/macos/*` исправить их, повторно проверить и довести оба job до `success` (включая `build-macos-app.sh`, `lipo`, `otool -L`) (FR-008, SC-003).
- [X] T010 Провести `speckit-converge` и заполнить доказательства `verificationEvidence` в `.specify/state.json` (SC-001..SC-004).
