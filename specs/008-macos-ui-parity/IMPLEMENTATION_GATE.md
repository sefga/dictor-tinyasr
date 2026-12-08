# Implementation Gate & Scope Manifest: `008-macos-ui-parity`

**Дата**: 2026-12-08  
**Спецификация**: [spec.md](spec.md) | **План**: [plan.md](plan.md) | **Задачи**: [tasks.md](tasks.md)

## 1. Краткая суть задачи и требования (`FR-001` – `FR-008`)

- **FR-001**: Кастомные векторные кнопки `DictorButtonView` на macOS (`Primary`, `Secondary`, `Subtle`, `GhostDanger`, hover/pressed/disabled, микро-иконки `MacIconKind`) вместо разнородных системных `NSButton`.
- **FR-002**: Капсула селектора микрофона `DictorSelectorView` с иконкой, усечением названия и нативным `NSMenu` по клику вместо `NSPopUpButton`.
- **FR-003**: Логотип-волна `DictorBadgeView` в шапке Настроек и компактный блок прав `Accessibility`.
- **FR-004**: Подложка `DictorTextBoxBgView` вокруг текстовой области в Импорте и подсветка пунктирной `DictorDropZoneView` при перетаскивании файла.
- **FR-005**: Мгновенное обновление палитры при смене темы macOS через `viewDidChangeEffectiveAppearance`.
- **FR-006**: Тихий запуск в строке меню при обычном старте (с показом Настроек при 1-м старте, нехватке прав или повторном запуске) и гарантированный вывод окна на передний план (`orderFrontRegardless` + `activate`).
- **FR-007 – FR-008**: Ноль новых зависимостей (`Cargo.toml`/`Cargo.lock` не меняются) и подтверждённая сборка на реальном раннере `macos-15` в GitHub Actions.

## 2. Scope Lock (`allowedFiles`)

- `src/ui/macos/widgets.rs`
- `src/ui/macos/settings.rs`
- `src/ui/macos/import.rs`
- `src/ui/macos/overlay.rs`
- `specs/008-macos-ui-parity/**`
- `.specify/state.json`

*(Неотмеченные правки пользователя по Gatekeeper в `README.md`, `.github/workflows/release.yml`, `scripts/build-macos-app.sh`, `assets/macos/README-MACOS.txt` не перезаписываются и сохраняются как есть.)*

## 3. Задачи (`T001` – `T010`)

- **Phase 1**: `T001`–`T002` (`src/ui/macos/widgets.rs`)
- **Phase 2**: `T003`–`T004` (`src/ui/macos/settings.rs`)
- **Phase 3**: `T005`–`T006` (`src/ui/macos/import.rs`)
- **Phase 4**: `T007` (Windows checks), `T008`–`T009` (git push + `macos-15` CI проверка и исправление любых ошибок сборки), `T010` (`converge` и `verificationEvidence`).

## 4. Статус перед Human Gate

- **Analyze**: 0 критических расхождений между `spec.md`, `plan.md`, `tasks.md` и Конституцией.
- **Checklists**: `checklists/requirements.md` — `16/16` (PASS); `checklists/ux.md` — `0/5` (пользовательский ревью-чеклист качества требований).
- **Действие с GitHub**: для выполнения `T008`–`T009` потребуется `git commit` и `git push` в `origin/master` (запуск `.github/workflows/ci.yml` на `macos-15`).
