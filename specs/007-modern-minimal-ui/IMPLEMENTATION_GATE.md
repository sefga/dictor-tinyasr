# Implementation Gate & Scope Manifest: `007-modern-minimal-ui`

**Дата**: 2026-12-08  
**Спецификация**: [spec.md](spec.md) | **План**: [plan.md](plan.md) | **Задачи**: [tasks.md](tasks.md)

## 1. Краткая суть задачи и требования (`FR-001` – `FR-012`)

- **FR-001**: Единая адаптивная палитра (`Light` / `Dark`, автоопределение из ОС и живое переключение) + мятно-изумрудный акцент.
- **FR-002**: Компактный карточный вид и адаптированный заголовок с поддержкой нативной глубины (`dwmapi.dll` на Win11 / `NSVisualEffectView` на macOS) с мягким фоллбэком.
- **FR-003 – FR-007**: Окно Настроек (`460×544` логических px) в 3 карточки («Диктовка» с кейкапами и сегментными переключателями, «Микрофон» с капсулой-селектором + `TrackPopupMenu` и плавным VU-метром, «Система и обновления» с тумблерами и встроенной строкой версии) + сохранение `Drag & Drop`, `SettingsAction` и кнопок футера.
- **FR-008**: Окно Распознавания файла (`590×456` логических px) в 2 карточки: пунктирная drop-зона с подсветкой, сегментами языка и тонким прогресс-баром сверху; бесшовный нативный `EDIT` / `NSTextView` и «Копировать» / «Сохранить TXT…» снизу.
- **FR-009**: Полировка оверлея-капсулы (`OverlayWaveState` с плавным `lerp`, внутренний верхний блик, улучшенные отступы) без перехвата фокуса (`WS_EX_NOACTIVATE` / `NonactivatingPanel`).
- **FR-010 – FR-012**: Отклик hover/disabled, `0%` фонового CPU в простое, **0 новых зависимостей** (`Cargo.toml` и `Cargo.lock` не меняются), полностью русский интерфейс (и сохранение статусов Accessibility на macOS).

## 2. Scope Lock (`allowedFiles`)

Разрешено изменять/создавать **только** следующие файлы:
- `src/ui/mod.rs`
- `src/ui/theme.rs` (новый)
- `src/ui/windows/mod.rs`
- `src/ui/windows/canvas.rs` (новый)
- `src/ui/windows/overlay.rs`
- `src/ui/windows/settings.rs`
- `src/ui/windows/import.rs`
- `src/ui/macos/widgets.rs`
- `src/ui/macos/overlay.rs`
- `src/ui/macos/settings.rs`
- `src/ui/macos/import.rs`
- `specs/007-modern-minimal-ui/**`
- `.specify/state.json`

## 3. Задачи реализации (`T001` – `T019`)

- **Phase 1 (Setup)**: `T001` (`src/ui/theme.rs`), `T002` (`src/ui/mod.rs`), `T003` (unit-тесты `theme.rs`).
- **Phase 2 (Foundational)**: `T004`–`T005` (`src/ui/windows/canvas.rs`), `T006` (`src/ui/windows/mod.rs`), `T007` (`src/ui/macos/widgets.rs`).
- **Phase 3 (US1 — Settings)**: `T008`–`T009` (`src/ui/windows/settings.rs`), `T010` (`src/ui/macos/settings.rs`).
- **Phase 4 (US2 — Import)**: `T011`–`T012` (`src/ui/windows/import.rs`), `T013` (`src/ui/macos/import.rs`).
- **Phase 5 (US3 — Overlay)**: `T014` (`src/ui/windows/overlay.rs`), `T015` (`src/ui/macos/overlay.rs`).
- **Phase 6 (Verification)**: `T016`–`T019` (проверки сборки, clippy, тестов, размера бинарника и quickstart).

## 4. Статус проверки перед реализацией (`Analyze` & `Checklists`)

- **Analyze (`spec.md` ↔ `plan.md` ↔ `tasks.md` ↔ `constitution.md`)**: 0 критических проблем, 100% покрытие `FR-001`–`FR-012`, нарушений Конституции нет.
- **Checklists**:
  - `checklists/requirements.md`: 16 / 16 (PASS)
  - `checklists/ux.md`: 0 / 11 (пользовательский ревью-чеклист качества требований из `/speckit-checklist`; требует подтверждения на продолжение реализации или правки требований).

## 5. План верификации

- `git diff -- Cargo.toml Cargo.lock` (должно быть пусто)
- `cargo check --all-targets --locked --offline`
- `cargo clippy --no-deps --all-targets --locked --offline -- -D warnings`
- `cargo test --release --locked --offline`
- `cargo build --release --locked --offline` (базовый размер `dist/dictor.exe` = `39 042 048` байт; бюджет прироста `<= +256 KiB`)
- `dumpbin /dependents target\release\dictor.exe` (при наличии в среде)
- Заметка по macOS: на Windows-хосте отсутствуют закэшированные macOS-крейты (`objc2-cloud-kit` и т.п. для `--offline`), поэтому компиляция macOS-модулей будет проверена по синтаксису/контрактам локально, а финальная сборка и `clippy` для macOS — через CI `macos-15` (или при наличии сети/macOS).
