# Contract: Внутренний интерфейс подсистемы обновления (`src/update/` ↔ `AppCoordinator` ↔ `UI`)

## 1. Фоновый воркер `UpdateHandle` (`src/update/mod.rs`)

- **Запуск:** `UpdateHandle::spawn(on_event: Box<dyn Fn(UpdateUiEvent) + Send + Sync>)` создаёт один фоновый поток `tinyasr-updater` (в покое спит на `crossbeam_channel::Receiver::recv()`).
- **Команды (`UpdateCommand`):**
  - `CheckLatest { manual: bool }`
  - `DownloadAndVerify(ReleaseTarget)`
  - `CancelDownload`
  - `Shutdown`
- **События (`UpdateUiEvent`):**
  - `CheckFinished { manual: bool, checked_at_unix_ms: u64, result: Result<Option<ReleaseTarget>, String> }`
  - `DownloadProgress { version: String, received_bytes: u64, total_bytes: Option<u64> }`
  - `DownloadReady(Result<StagedUpdate, String>)`

Инвариант: воркер **не** изменяет `target_path` и **не** останавливает приложение напрямую — этим управляет `AppCoordinator` только в состоянии простоя (`self.state == DictationState::Idle && self.import_cancel.is_none()`).

## 2. Интеграция с `AppCoordinator` (`src/app/coordinator.rs`)

- **Старт (`on_startup`):** если `is_check_due(config.auto_check_updates, config.last_update_check_unix_ms, unix_time_ms())`, отправляет `UpdateCommand::CheckLatest { manual: false }` (без блокировки старта UI/ASR).
- **Тик 24ч (`on_ui_tick`):** проверяет elapsed (или периодическую метку `last_update_check_unix_ms` при включённом `auto_check_updates`), чтобы при круглосуточной работе в фоне проверка выполнялась не чаще 1 раза в 24 часа.
- **Синхронизация UI:** метод `sync_update_ui()` обновляет:
  - `self.tray.set_update_state(...)` (пункт меню, бейдж на иконке, подсказка и однократный тихий `NIF_INFO` balloon на Windows для новой версии),
  - `self.settings.set_update_status(...)` (текст статуса, прогресс-бар 0..100%, кнопка `Проверить` / `Обновить до vX.Y.Z`, видимость кнопки `Что нового`).
- **Применение (`try_apply_pending_update`):** вызывается из `DownloadReady(Ok(staged))`, `end_session()` и `AsrUiEvent::FileFinished`. Выполняет замену только если `self.state == DictationState::Idle && self.import_cancel.is_none()`. Перед запуском `launch_apply_trampoline` останавливает горячий перехват и микрофон.

## 3. UI-контракты (`TrayController` и `SettingsWindow`)

### `TrayAction` (Windows и macOS)
- Новый вариант `TrayAction::TriggerUpdate`:
  - Если статус `Available(target)` — запускает загрузку в один клик (`DownloadAndVerify`).
  - Если загрузка уже идёт / ожидает простоя — открывает окно настроек с текущим статусом.
- В меню трея/меню-бара при наличии обновления (или активной загрузке) добавляется верхний пункт до `Настройки…`:
  - `Доступно обновление vX.Y.Z — Обновить` (в состоянии `Available`)
  - `Загрузка обновления vX.Y.Z (N%)…` (в состоянии `Downloading`)
  - `Обновление vX.Y.Z готово — ожидание завершения…` (в состоянии `WaitingForIdle`)

### `SettingsAction` (Windows и macOS)
- Новые варианты:
  - `CheckUpdates` — ручная проверка обновлений.
  - `InstallUpdate` — старт обновления до найденного `ReleaseTarget`.
  - `OpenReleaseNotes` — открытие `release_page_url` в системном браузере (`ShellExecuteW` / `open`).
- Поле `auto_check_updates: bool` в `UserConfig` синхронизируется через существующий `SettingsAction::ConfigUpdated(UserConfig)`.

## 4. CLI-контракт `main.rs`

1. `dictor` (без флагов обновления) → нормальный запуск `acquire_or_notify_existing()`.
2. `dictor --apply-update --pid <u32> --target <path> --staged <path> --staging <dir> [--elevated] [--autostart]` → выполняется до `acquire_or_notify_existing()` и `AsrEngine::load_embedded()`, не требует загрузки нейросети, завершается после запуска нового процесса или отката.
3. `dictor --cleanup-update --helper-pid <u32> --bak <path> --staging <dir> [--updated-version <tag>]` → выполняется в начале `main()` нового бинарника: очищает резервную копию и временный каталог, логирует успешное обновление, затем продолжает штатный запуск `dictor`!
