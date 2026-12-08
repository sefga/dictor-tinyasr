# Tasks: Современный минималистичный интерфейс Диктора (Windows и macOS)

**Input**: Design documents from `/specs/007-modern-minimal-ui/`
**Prerequisites**: `plan.md`, `spec.md`, `research.md`, `data-model.md`, `contracts/ui-theme-contract.md`

**Format**: `- [ ] [TaskID] [P?] [Story?] Description with exact file path`

---

## Phase 1: Setup (Shared UI Tokens & Exports)

**Purpose**: Создать общий платформенно-независимый модуль темы, геометрии и плавной математики в чистом Rust без новых зависимостей (FR-001, FR-011).

- [X] T001 Создать модуль `ThemeMode`, `ThemePalette`, `Rgba`, `SettingsLayoutMetrics`, `ImportLayoutMetrics`, `OverlayWaveState`, `hotkey_keycaps`, `smooth_level` и функции контраста в `src/ui/theme.rs` (FR-001, FR-004, FR-009, SC-001).
- [X] T002 Подключить `pub mod theme;` в `src/ui/mod.rs` с сохранением всех существующих реэкспортов (FR-001, FR-011).
- [X] T003 [P] Добавить модульные тесты в `src/ui/theme.rs` на контрастность WCAG обеих тем, `hotkey_keycaps`, `OverlayWaveState::step` (границы `[0.10, 1.0]` и плавный спад) и `smooth_level` (SC-001, SC-005).

**Checkpoint**: `cargo test --lib ui::theme` компилируется и проходит на обеих ОС.

---

## Phase 2: Foundational (Platform Rendering Primitives)

**Purpose**: Сформировать переиспользуемые примитивы отрисовки и системной адаптации темы для Windows (`Direct2D` + `DirectWrite` + динамический `dwmapi.dll`) и macOS (`AppKit` + `CALayer` + `NSVisualEffectView`), чтобы окна Настроек и Импорта не дублировали код.

**⚠️ CRITICAL**: Все задачи User Stories опираются на эти примитивы.

- [X] T004 Создать модуль `src/ui/windows/canvas.rs` с чтением системной темы `AppsUseLightTheme` из реестра (`detect_windows_theme`), динамическим применением DWM-атрибутов заголовка/скруглений/Mica (`apply_dwm_window_theme`), созданием `ID2D1HwndRenderTarget` с обработкой `D2DERR_RECREATE_TARGET`, типографикой `DirectWrite` (включая ellipsis trimming) и базовыми хелперами `RectF` / `hit_test` / `D2D1_COLOR_F` (FR-001, FR-002, FR-011).
- [X] T005 Расширить `src/ui/windows/canvas.rs` примитивами современного UI: карточка с `1px` обводкой, кейкапы, сегментный переключатель (`draw_segmented`), тумблер-пилюля (`draw_switch`), кнопка с hover/disabled/primary/ghost/subtle вариантами, капсула селектора с шевроном, векторный VU-метр и простые векторные микро-иконки (`IconKind`: микрофон, аудиофайл, копирование, галочка, шеврон, обновление) (FR-003, FR-004, FR-005, FR-006, FR-010, FR-011).
- [X] T006 [P] Подключить `pub mod canvas;` в `src/ui/windows/mod.rs` с сохранением констант `WM_APP_*` (FR-002).
- [X] T007 [P] Расширить `src/ui/macos/widgets.rs` компонентами с авто-адаптацией к `effectiveAppearance`: `add_visual_effect_backdrop`, карточка `DictorCardView` (`CALayer` с `cornerRadius` и рамкой темы), `add_switch` (`NSSwitch`), `add_segmented` (`NSSegmentedControl`), `DictorKeycapsView`, `DictorMicMeterView`, стилизация `DictorDropView` пунктирной рамкой с подсветкой при drag-hover и обновление цветов при `viewDidChangeEffectiveAppearance` (FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-008, FR-010).

**Checkpoint**: Базовые примитивы в `src/ui/windows/canvas.rs` и `src/ui/macos/widgets.rs` готовы; проект собирается без ошибок.

---

## Phase 3: User Story 1 - Цельное и компактное окно Настроек с адаптацией под тему ОС (Priority: P1) 🎯 MVP

**Goal**: Перевести окно Настроек на Windows и macOS на компактный единый карточный макет (`460×544` логических px) с кейкапами, сегментами, капсулой микрофона, сглаженным VU-метром, тумблерами и компактной строкой обновлений при `0%` CPU в покое.

**Independent Test**: Запуск окна Настроек (и модульные тесты layout/hit-test); проверка смены темы на лету (`WM_SETTINGCHANGE` / `NSAppearance`), захвата хоткея, переключения режима/языка/микрофона/тумблеров, теста микрофона, блока обновлений и сохранения перетаскивания аудиофайла.

### Implementation for User Story 1

- [X] T008 [US1] Переписать `src/ui/windows/settings.rs` на `ID2D1HwndRenderTarget` + примитивы из `canvas.rs`: компактная шапка (логотип-волна + подсказка хоткея), 3 карточки («Диктовка» с кейкапами и сегментами режима/языка, «Микрофон» с капсулой выбора и `TrackPopupMenu` + векторный VU-метр, «Система и обновления» с 4 тумблерами и компактной строкой версии/прогресса/кнопок) и футер («Распознать аудио…», «Выход», акцентная «Свернуть») с сохранением `SettingsAction`, `WM_DROPFILES` и всех публичных методов (FR-001..FR-007, FR-010, FR-012, SC-002).
- [X] T009 [US1] Реализовать в `src/ui/windows/settings.rs` экономный рендер (hover через `WM_MOUSEMOVE` + `TrackMouseEvent`, таймер анимации `33 мс` активен только при тесте микрофона или затухании перехода тумблера), реакцию на `WM_SETTINGCHANGE` / `WM_DPICHANGED`, клавиатурную навигацию (`Tab`, `Space`/`Enter`, `ArrowLeft`/`ArrowRight`) и unit-тесты hit-test / layout / обрезки и скролла (FR-001, FR-010, SC-004, SC-005).
- [X] T010 [P] [US1] Обновить `src/ui/macos/settings.rs` на карточную AppKit-компоновку (через `widgets.rs`): `NSVisualEffectView` + прозрачная шапка окна, компактный адаптивный баннер прав `Accessibility` (показывается при отсутствии прав), 3 карточки с `DictorKeycapsView`, `NSSegmentedControl`, `NSPopUpButton` микрофона, `DictorMicMeterView`, 4 `NSSwitch`, компактная строка обновлений и футер действий с сохранением `SettingsAction` и Drag & Drop (FR-001..FR-007, FR-010, FR-012, SC-002).

**Checkpoint**: User Story 1 полностью функциональна; окно Настроек компактное, адаптивное и проходит unit-тесты.

---

## Phase 4: User Story 2 - Современное окно распознавания аудиофайлов с визуальной drop-зоной (Priority: P2)

**Goal**: Перевести окно Импорта аудиофайлов на двухкарточную структуру: акцентная drop-зона с пунктирной рамкой, сегментным выбором языка и тонким прогрессом сверху; чистая нативная карточка результата с кнопками «Копировать» и «Сохранить TXT…» снизу.

**Independent Test**: Открыть окно Импорта, проверить перетаскивание файла (включая тест `import_window_routes_a_windows_file_drop_to_the_import_queue`), выбор файла/языка, прогресс, отмену, выделение текста и сохранение в `.txt` (`save_txt_preserves_an_existing_file`).

### Implementation for User Story 2

- [X] T011 [US2] Обновить `src/ui/windows/import.rs` на `ID2D1HwndRenderTarget` + двухкарточную компоновку из `canvas.rs` (`590×456`): верхняя карточка с пунктирной drop-зоной, кнопкой «Выбрать файл…», сегментным переключателем языка (`Авто | RU | EN`), кнопкой «Отменить», тонким векторным прогресс-баром и статусом; нижняя карточка с дочерним `EDIT` без уродливой рамки `WS_BORDER` (стилизованным через `WM_CTLCOLORSTATIC` / `WM_CTLCOLOREDIT` под светлую/тёмную тему) и кнопками «Копировать» / «Сохранить TXT…», сохранив `ImportAction`, `WM_DROPFILES`, `WM_SETTINGCHANGE`, `WM_DPICHANGED` и существующие тесты (FR-001, FR-002, FR-008, FR-010, FR-012).
- [X] T012 [US2] Добавить в `src/ui/windows/import.rs` unit-тесты для проверки геометрического расчёта и hit-test интерактивных зон двухкарточного окна Импорта (проверяя переключение языка и состояние `set_busy`) без нарушения существующих тестов `WM_DROPFILES` и `save_txt` (FR-008, SC-005).
- [X] T013 [P] [US2] Обновить `src/ui/macos/import.rs` на двухкарточный AppKit макет: `NSVisualEffectView` + прозрачная шапка, верхняя карточка с подсвечиваемой пунктирной drop-зоной (`DictorDropView`), кнопкой «Выбрать файл…», сегментами языка (`NSSegmentedControl`), кнопкой «Отменить» и тонким прогресс-баром; нижняя карточка со скроллируемым `NSTextView` без жёсткой рамки и кнопками «Копировать» / «Сохранить TXT…» (FR-001, FR-002, FR-008, FR-010, FR-012).

**Checkpoint**: User Story 2 работает на обеих ОС и сохраняет весь существующий функционал распознавания файлов.

---

## Phase 5: User Story 3 - Отшлифованная плавающая панель-капсула (Overlay) (Priority: P3)

**Goal**: Улучшить визуальную плавность и чистоту капсулы оверлея (интерполяция волны через `OverlayWaveState`, тонкий верхний внутренний блик, улучшенные отступы текста), сохранив привычную форму, размеры, `WS_EX_NOACTIVATE` и `NonactivatingPanel`.

**Independent Test**: Проверить фазы `Starting`, `Listening` (с текстом и без текста), `Finalizing`, `Notice`, `Error` и убедиться, что волна сглажена, фокус не перехватывается, а палитра контрастна.

### Implementation for User Story 3

- [X] T014 [P] [US3] Обновить `src/ui/windows/overlay.rs` для использования `OverlayWaveState` из `theme.rs` (плавная lerp-интерполяция столбиков вместо дискретного сдвига), добавить деликатный внутренний `1px` верхний блик на контуре капсулы и сбалансировать отступы текста/подсказки с сохранением `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST` (FR-009, FR-011).
- [X] T015 [P] [US3] Обновить `src/ui/macos/overlay.rs` для использования `OverlayWaveState` из `theme.rs`, добавить деликатный внутренний верхний блик через `NSBezierPath` и выровнять отступы текста симметрично с Windows-версией, сохранив `NonactivatingPanel` и `ignoresMouseEvents` (FR-009, FR-011).

**Checkpoint**: Все 3 пользовательские истории (Settings, Import, Overlay) полностью реализованы в единой визуальной системе.

---

## Phase 6: Polish & Cross-Cutting Verification

**Purpose**: Сквозная проверка чистоты кода, отсутствия внешних зависимостей, прироста размера бинарника и соответствия всем `SC-001..SC-005`.

- [X] T016 Проверить `git diff -- Cargo.toml Cargo.lock` (подтвердить 0 новых зависимостей) и выполнить `cargo check --all-targets --locked --offline` и `cargo clippy --no-deps --all-targets --locked --offline -- -D warnings` (FR-011, SC-005).
- [X] T017 Запустить полный набор тестов `cargo test --release --locked --offline` и убедиться в прохождении всех существующих и новых UI-тестов (SC-005).
- [X] T018 Собрать релизный бинарник `cargo build --release --locked --offline`, замерить итоговый размер `target/release/dictor.exe` (прирост `<= +256 KiB` относительно `dist/dictor.exe` / базовой сборки) и проверить системные DLL через `dumpbin /dependents` (при наличии в окружении) (FR-011, SC-003).
- [X] T019 Провести сверку по `specs/007-modern-minimal-ui/quickstart.md` и задокументировать фактические статусы всех критериев `SC-001..SC-005`.

---

## Dependencies & Execution Order

- **Phase 1 (`T001`–`T003`)** → без зависимостей, старт немедленно.
- **Phase 2 (`T004`–`T007`)** → зависит от `T001`, `T002`; Windows-часть (`T004`–`T006`) и macOS-часть (`T007`) выполняются независимо.
- **Phase 3 (`T008`–`T010`)** → зависит от `T004`–`T007` (US1 — MVP).
- **Phase 4 (`T011`–`T013`)** → зависит от `T004`–`T007` (может идти параллельно с Phase 3 или сразу после).
- **Phase 5 (`T014`–`T015`)** → зависит от `T001`–`T002`.
- **Phase 6 (`T016`–`T019`)** → выполняется после завершения всех фаз 1–5.
