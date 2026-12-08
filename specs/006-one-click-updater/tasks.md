---

description: "Actionable task list for 006-one-click-updater implementation"
---

# Tasks: Обновление Диктора в один клик (`006-one-click-updater`)

**Input**: Design documents from `/specs/006-one-click-updater/`
**Prerequisites**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/updater-contract.md](contracts/updater-contract.md)

**Tests**: Юнит- и интеграционные тесты включены в ядро задач для выполнения требований `Constitution V` и [quickstart.md](quickstart.md).

**Organization**: Задачи сгруппированы по пользовательским историям (US1 P1, US2 P2, US3 P3) с общими этапами Setup и Foundational в начале.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Можно выполнять параллельно (разные файлы, без зависимостей от незавершённых задач)
- **[Story]**: Принадлежность к User Story (`US1`, `US2`, `US3`) — только для фаз пользовательских историй
- В каждой задаче указаны точные пути к файлам

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Подключение системных Win32-возможностей в `Cargo.toml` и регистрация модуля `update`

- [X] T001 Добавить встроенные Win32-фичи `Win32_Networking_WinHttp`, `Win32_Security_Cryptography`, `Win32_Storage_FileSystem` в `[target.'cfg(target_os = "windows")'.dependencies.windows]` без изменения `Cargo.lock` в `Cargo.toml`
- [X] T002 Экспортировать `pub mod update;` в `src/lib.rs` и создать каркас `src/update/mod.rs`, `src/update/transport.rs`, `src/update/apply.rs`

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Базовые типы версионирования, конфигурации, нативного HTTP/SHA-256 транспорта и фонового воркера, от которых зависят все истории

**⚠️ CRITICAL**: Ни одна задача US1–US3 не должна стартовать до завершения Phase 2

- [X] T003 [P] Расширить `UserConfig` полями `auto_check_updates: bool` (default `true`) и `last_update_check_unix_ms: u64` (default `0`) с сохранением через `sanitized()` и тестом миграции старого `config.json` в `src/storage/config.rs`
- [X] T004 [P] Реализовать `SemVer`, `ReleaseTarget`, `StagedUpdate`, `UpdateStatus`, `UpdateUiEvent`, `UpdateCommand`, `UpdateCliMode`, `parse_semver`, `parse_release_tag_from_url`, `parse_sha256sums`, `is_check_due` (интервал 24ч) и их юнит-тесты в `src/update/mod.rs`
- [X] T005 Implement OS-native HTTP/SHA-256 транспорт (`resolve_latest_release_tag` через redirect `releases/latest`, `download_text`, `download_file_with_progress` с `AtomicBool` отменой, `compute_file_sha256` на `WinHTTP`+`BCrypt` для Windows и `curl`+`shasum` для macOS, а также `open_url_in_browser`) + тест `BCrypt` SHA-256 в `src/update/transport.rs`
- [X] T006 Реализовать `UpdateHandle::spawn` на выделенном потоке `tinyasr-updater` (команды `CheckLatest`, `DownloadAndVerify` со строгой проверкой `SHA256SUMS.txt`, распаковкой `ditto -xk` + `codesign --verify` на macOS, `CancelDownload`, `Shutdown`) в `src/update/mod.rs` и `src/update/apply.rs`

**Checkpoint**: Ядро проверки версии, загрузки, SHA-256 валидации и фонового воркера готово и покрыто модульными тестами.

---

## Phase 3: User Story 1 - Обновление в один клик из трея и настроек (Priority: P1) 🎯 MVP

**Goal**: Пользователь в каталоге с правами записи видит доступное обновление в трее/меню-баре и настройках, нажимает один раз, видит прогресс, а приложение само скачивает, проверяет, подменяет текущую копию по прежнему пути и перезапускается без потери настроек.

**Independent Test**: Запуск `--apply-update` + `--cleanup-update` на тестовом бинарнике заменяет целевой файл под прежним именем, удаляет временный staging и `.bak`, а UI корректно отражает состояния `Available` → `Downloading` → `Applying`.

### Implementation for User Story 1

- [X] T007 [P] [US1] Добавить вариант статусной иконки с тихой точкой обновления (`render_status_rgba(..., update_badge: bool)`) для трея Windows и меню-бара macOS в `src/ui/icon.rs`
- [X] T008 [P] [US1] Добавить `TrayAction::TriggerUpdate`, верхний пункт меню обновления, отображение статуса/прогресса, подсказку трея и одноразовый `NIF_INFO` balloon на Windows в `src/ui/windows/tray.rs`
- [X] T009 [P] [US1] Добавить `TrayAction::TriggerUpdate`, верхний пункт меню обновления, иконку с индикатором и подсказку в меню-баре macOS в `src/ui/macos/tray.rs`
- [X] T010 [P] [US1] Добавить в окно настроек Windows блок версии (`CARGO_PKG_VERSION`), строку статуса, прогресс-бар загрузки, кнопки `Проверить обновления` / `Обновить до vX.Y.Z` / `Что нового` и новые варианты `SettingsAction` (`CheckUpdates`, `InstallUpdate`, `OpenReleaseNotes`) в `src/ui/windows/settings.rs`
- [X] T011 [P] [US1] Добавить аналогичный блок версии, статуса, прогресс-бара, кнопок проверки/обновления/«Что нового» и `SettingsAction` в окно настроек macOS в `src/ui/macos/settings.rs`
- [X] T012 [US1] Реализовать self-trampoline (`launch_apply_trampoline`, `run_apply_update_mode`, `run_cleanup_update_mode`) с ожиданием PID, переименованием на том же томе через `.bak` (Windows и macOS `Dictor.app`), логированием в `app.log` и поддержкой переименованного `.exe` в `src/update/apply.rs`
- [X] T013 [US1] Подключить обработку CLI `--apply-update` и `--cleanup-update` строго до `acquire_or_notify_existing()` и `AsrEngine::load_embedded()` в `src/main.rs`
- [X] T014 [US1] Интегрировать `UpdateHandle`, `TrayAction::TriggerUpdate`, `SettingsAction::{CheckUpdates, InstallUpdate, OpenReleaseNotes}`, синхронизацию трея/настроек и запуск обновления в `src/app/coordinator.rs`

**Checkpoint**: Основной сценарий обновления в 1 клик работает сквозным образом на обеих платформах (в каталоге с правами записи).

---

## Phase 4: User Story 2 - Управляемая автопроверка обновлений (Priority: P2)

**Goal**: Приложение автоматически проверяет наличие нового стабильного релиза при старте и раз в 24 часа только при включённом тумблере, сохраняя 0 фоновых сетевых обращений при его выключении.

**Independent Test**: Юнит-тест `is_check_due` и логика координатора подтверждают отсутствие авто-команд `CheckLatest` при `auto_check_updates == false` и тихое игнорирование сетевых ошибок при `manual == false`.

### Implementation for User Story 2

- [X] T015 [P] [US2] Добавить чекбокс «Автоматически проверять обновления» (`auto_check_updates`) в окно настроек Windows в `src/ui/windows/settings.rs`
- [X] T016 [P] [US2] Добавить чекбокс «Автоматически проверять обновления» (`auto_check_updates`) в окно настроек macOS в `src/ui/macos/settings.rs`
- [X] T017 [US2] Реализовать планирование фоновой проверки при `on_startup()`, периодическую проверку 24ч в `on_ui_tick()`, сохранение `last_update_check_unix_ms` при успехе, тихую обработку ошибок фоновой проверки и повторный ресинк автозапуска при смене пути в `src/app/coordinator.rs`

**Checkpoint**: Автопроверка 24ч и строгий режим нулевых фоновых запросов при выключенном тумблере работают и управляются из UI.

---

## Phase 5: User Story 3 - Защита активной работы, особые пути и откат (Priority: P3)

**Goal**: Активная диктовка и импорт аудио не прерываются при обновлении; защищённые папки Windows (UAC / Загрузки) и `.dmg`/AppTranslocation/TCC на macOS обрабатываются корректно; сбой запуска откатывает `.bak`.

**Independent Test**: Тесты подтверждают удержание `pending_apply` до завершения диктовки/импорта, отклонение битого `SHA256SUMS`, и успешный автоматический откат `.bak` при провале старта новой версии.

### Implementation for User Story 3

- [X] T018 [US3] Реализовать в `AppCoordinator` удержание `pending_apply: Option<StagedUpdate>` в состоянии `WaitingForIdle` до `self.state == DictationState::Idle && self.import_cancel.is_none()` (триггеры в `DownloadReady`, `end_session()`, `FileFinished`) и защиту от дублирующего клика во время загрузки в `src/app/coordinator.rs`
- [X] T019 [P] [US3] Реализовать проверку прав записи в каталог `target_exe`, UAC-эскалацию (`ShellExecuteExW` с `"runas"`), fallback сохранения проверенного `.exe` в `FOLDERID_Downloads` с открытием в Проводнике и цикл ретраев при блокировке файла антивирусом в `src/update/apply.rs` и `src/update/transport.rs`
- [X] T020 [P] [US3] Реализовать на macOS определение `.dmg`/`AppTranslocation` (`is_macos_readonly_or_translocated`), нативный диалог предложения установки в `/Applications/Dictor.app`, fallback сохранения в `~/Downloads` + `open -R`, сброс Accessibility TCC (`tccutil reset Accessibility com.tinyasr.dictor`) при смене ad-hoc `CDHash` и автообновление `LaunchAgent` при переносе пути в `src/update/apply.rs`
- [X] T021 [US3] Реализовать автоматический откат `.bak` → `target_path` при провале запуска обновлённого бинарника в `run_apply_update_mode` (`src/update/apply.rs`)
- [X] T022 [US3] Написать интеграционный тест в `tests/update_smoke.rs`, проверяющий CLI-цикл `--apply-update` + `--cleanup-update` на временных бинарниках (успешная замена, удаление `.bak` и staging, и откат `.bak` при неуспешном запуске)

**Checkpoint**: Все граничные сценарии (защита диктовки/импорта, UAC/Загрузки, macOS DMG/TCC, откат `.bak`) защищены и протестированы.

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Итоговая верификация, кросс-проверка, контроль размера бинарника и соответствие Scope Lock

- [ ] T023 [P] Проверить `cargo check --target x86_64-apple-darwin --locked --offline` (кросс-компиляция macOS UI/update-кода) — *на Windows-машине заблокировано отсутствием `objc2-cloud-kit v0.3.2` в локальном offline-кэше Cargo; требует проверки в macOS-окружении / CI `build-macos`*
- [X] T024 Выполнить полный набор проверок качества и сборки на Windows (`cargo check --all-targets --locked --offline`, `cargo clippy --no-deps --all-targets --locked --offline -- -D warnings`, `cargo test --release --locked --offline`, `cargo build --release --locked --offline`), сверить прирост размера `target/release/dictor.exe` против критерия `SC-005` и убедиться в отсутствии лишних изменений в `Cargo.lock`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Phase 1 (Setup)**: Без зависимостей — старт немедленно.
- **Phase 2 (Foundational)**: Зависит от Phase 1 — БЛОКИРУЕТ все US1–US3.
- **Phase 3 (US1, P1)**: Зависит от Phase 2 (MVP).
- **Phase 4 (US2, P2)**: Зависит от Phase 2 и UI/координатора из Phase 3 (совместно используют `settings.rs` и `coordinator.rs`).
- **Phase 5 (US3, P3)**: Зависит от Phase 2 и базового trampoline из US1 (`apply.rs`, `coordinator.rs`).
- **Phase 6 (Polish)**: Зависит от завершения Phases 3–5.

### Parallel Opportunities

- В Phase 2: `T003` (`src/storage/config.rs`) и `T004` (`src/update/mod.rs`) можно выполнять параллельно.
- В Phase 3: `T007` (`icon.rs`), `T008` (`windows/tray.rs`), `T009` (`macos/tray.rs`), `T010` (`windows/settings.rs`), `T011` (`macos/settings.rs`) независимы по файлам и выполняются параллельно до интеграции в `T014` (`coordinator.rs`).
- В Phase 5: платформенные ветки `T019` (Windows UAC/Downloads) и `T020` (macOS DMG/Translocation/TCC) логически независимы, но обе редактируют `src/update/apply.rs`, поэтому внутри файла выполняются последовательно либо в одной сессии правки.

---

## Implementation Strategy

### MVP First (User Story 1)
1. Завершить Setup + Foundational (`T001`–`T006`).
2. Реализовать US1 (`T007`–`T014`) — полноценное 1-клик обновление с проверкой SHA-256 и self-trampoline.
3. Расширить автопроверкой 24ч (`T015`–`T017`) и устойчивостью к edge-cases + откатом (`T018`–`T022`).
4. Прогнать `quickstart.md` верификацию и `speckit-converge` (`T023`–`T024`).
