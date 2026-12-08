# Data Model: Механизм обновления в один клик (`006-one-click-updater`)

## 1. Конфигурация пользователя (`src/storage/config.rs`)

Расширение существующей структуры `UserConfig` (с `#[serde(default)]`, обеспечивающим обратную совместимость со старыми `config.json`):

| Поле | Тип | Значение по умолчанию | Назначение и валидация |
| :--- | :--- | :--- | :--- |
| `auto_check_updates` | `bool` | `true` | Разрешает/запрещает фоновую проверку обновлений при старте и каждые 24 часа (`FR-002`, `FR-003`). |
| `last_update_check_unix_ms` | `u64` | `0` | Unix-время (мс) последней успешной проверки; сохраняется в `config.json` для интервала 24ч (`86_400_000` мс). |

## 2. Сущности подсистемы обновлений (`src/update/mod.rs`)

### `SemVer`
- `major: u32`, `minor: u32`, `patch: u32`
- Реализует `Ord`, `PartialOrd`, `Eq`, `PartialEq`, `Display`.
- `parse_semver(raw: &str) -> Option<SemVer>`: принимает `0.2.0` или `v0.2.0`; отклоняет пререлизы (`0.3.0-rc1`, `v0.3.0-beta`) и нечисловые компоненты.

### `ReleaseTarget`
- `tag: String` — точный тег релиза (например, `"v0.3.0"`).
- `version: SemVer` — разобранная тройка версии.
- `release_page_url: String` — `https://github.com/sefga/dictor-tinyasr/releases/tag/{tag}`.
- `asset_name: String` — `"dictor.exe"` (Windows) или `"Dictor-macos-arm64.zip"` (macOS).
- `asset_url: String` — `https://github.com/sefga/dictor-tinyasr/releases/download/{tag}/{asset_name}`.
- `checksums_url: String` — `https://github.com/sefga/dictor-tinyasr/releases/download/{tag}/SHA256SUMS.txt`.
- `expected_sha256: Option<String>` — 64 hex-символа из `SHA256SUMS.txt` (заполняется до/после проверки файла сумм).

### `StagedUpdate`
- `version: SemVer`
- `tag: String`
- `staging_dir: PathBuf`
- `artifact_path: PathBuf` — скачанный `dictor.exe` или `Dictor-macos-arm64.zip`.
- `staged_app_path: PathBuf` — путь к готовому исполняемому файлу (Windows) или распакованному `Dictor.app` (macOS).
- `target_path: PathBuf` — целевой путь замены (`current_exe()` на Windows, `Dictor.app` или `/Applications/Dictor.app` на macOS).

### `UpdateStatus` (состояние для координатора и UI)
- `Idle` — проверка ещё не запускалась / сброшено.
- `Checking { manual: bool }` — выполняется запрос к `releases/latest`.
- `UpToDate { current_version: String }` — установлена актуальная версия.
- `Available(ReleaseTarget)` — обнаружена более новая стабильная версия.
- `Downloading { version: String, received_bytes: u64, total_bytes: Option<u64> }` — идёт загрузка артефакта и проверка SHA-256.
- `WaitingForIdle(ReleaseTarget)` — обновление скачано и проверено, ожидание завершения диктовки или импорта аудио.
- `Applying { version: String }` — запущен шаг замены и перезапуска.
- `SavedToDownloads { version: String, path: PathBuf }` — загрузка/проверка выполнена, но запись в исходную папку невозможна или UAC отменён; файл сохранён в Загрузки.
- `Error { message: String, manual: bool }` — ошибка сети, контрольной суммы или применения обновления.

### `UpdateCliMode` (флаги запуска `dictor` в `src/main.rs`)
- `Normal` — обычный запуск приложения.
- `ApplyUpdate { pid: u32, target: PathBuf, staged: PathBuf, staging_dir: PathBuf, elevated: bool, autostart_enabled: bool }` — режим trampoline-процесса замены.
- `CleanupUpdate { helper_pid: u32, bak_path: PathBuf, staging_dir: PathBuf, updated_version: Option<String> }` — режим финализации в новом экземпляре после перезапуска.

## 3. Переходы состояний (State Transitions)

1. `Idle` → `Checking { manual }` при автопроверке (если `auto_check_updates && now - last_update_check_unix_ms >= 24h`) или по кнопке «Проверить обновления».
2. `Checking` → `UpToDate` (если удалённая версия `<=` текущей), либо `Available(target)` (если `>`), либо `Error` (при ошибке сети).
3. `Available(target)` → `Downloading` при клике «Обновить» (в трее или в настройках).
4. `Downloading` → `WaitingForIdle` (при активной диктовке/импорте) или сразу `Applying` (при простое). При ошибке скачивания/SHA-256 → `Error`.
5. `WaitingForIdle` → `Applying` сразу после перехода диктовки в `Idle` и сброса `import_cancel`.
6. `Applying` → запуск `--apply-update` + выход приложения, либо (при отсутствии прав/отмене UAC) `SavedToDownloads`.
