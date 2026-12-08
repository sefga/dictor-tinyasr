# Phase 0 Research: Механизм обновления в один клик (`006-one-click-updater`)

## 1. Определение последней стабильной версии без квотируемых API

- **Decision:** Проверять `https://github.com/sefga/dictor-tinyasr/releases/latest` с отключённой авто-переадресацией на первом шаге (или `HEAD`/`GET` с чтением финального URL / заголовка `Location`) и парсить стабильный тег строго вида `vMAJOR.MINOR.PATCH` (`parse_semver`).
- **Rationale:** GitHub REST API (`api.github.com`) ограничен 60 неаутентифицированными запросами в час на IP-адрес, что часто приводит к `403 rate limit` в корпоративных и мобильных сетях. Редирект веб-маршрута `releases/latest` отдает HTTP `302` с `Location: .../releases/tag/vX.Y.Z` без API-квот и без скачивания HTML-страницы. Пререлизы с суффиксом (`-alpha`, `-beta`, `-rc`) отбрасываются парсером, а сравнение с `env!("CARGO_PKG_VERSION")` исключает даунгрейды.
- **Alternatives considered:**
  - `api.github.com/repos/.../releases/latest` — отклонён из-за лимита 60 req/hr.
  - Добавление `latest.json` в CI (`release.yml`) — отклонено пользователем в пользу минимализма без правок release workflow.

## 2. Нативный транспорт и проверка SHA-256 без новых Cargo-крейтов

- **Decision:**
  - **Windows:** использовать `Win32_Networking_WinHttp` (`WinHttpOpen` с `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`, `WinHttpConnect`, `WinHttpOpenRequest`, `WinHttpSendRequest`, `WinHttpReceiveResponse`, `WinHttpReadData`, `WinHttpQueryHeaders`) и `Win32_Security_Cryptography` (`BCryptOpenAlgorithmProvider(BCRYPT_SHA256_ALGORITHM)`, `BCryptCreateHash`, `BCryptHashData`, `BCryptFinishHash`) из уже присутствующего в `Cargo.lock` крейта `windows = "0.61.3"`.
  - **macOS:** использовать штатные системные утилиты `/usr/bin/curl` (поддержка TLS, системного прокси, прогресса/отмены, без добавления карантина `com.apple.quarantine`), `/usr/bin/shasum -a 256` и `/usr/bin/ditto -xk`.
- **Rationale:** Подключение `Win32_Networking_WinHttp`, `Win32_Security_Cryptography`, `Win32_Storage_FileSystem` и `Win32_UI_Shell` в `Cargo.toml` активирует модули уже кэшированного крейта `windows-0.61.3` — `Cargo.lock` не меняется, офлайн-сборка (`--locked --offline`) сохраняется, к бинарнику добавляются только тонкие Win32/CLI-вызовы, а системные прокси и доверенные корневые сертификаты работают автоматически.
- **Alternatives considered:**
  - `ureq` + `rustls` + `sha2` — отклонено: добавляет десятки транзитивных крейтов в `Cargo.lock`, увеличивает размер бинарника на ~1–2 МиБ, требует обновления `THIRD_PARTY_LICENSES.md` и не использует системный прокси Windows из коробки.

## 3. Атомарная замена без `.bat`/`.ps1`/`.sh` сценариев (Self-trampoline)

- **Decision:** Загруженный и проверенный по `SHA256SUMS.txt` исполняемый файл сам выполняет подмену через служебные аргументы CLI до захвата `SingleInstanceGuard`:
  1. Основной процесс запускает `<staged_new_exe> --apply-update --pid <old_pid> --target <target_path> --staging <staging_dir> [--elevated]` и немедленно завершается (`request_exit()`), освобождая файловый дескриптор (Windows) и `SingleInstanceGuard` (мьютекс / lock+sock).
  2. На **Windows** в `--apply-update`: ожидание завершения `<old_pid>` через `OpenProcess(PROCESS_SYNCHRONIZE)` + `WaitForSingleObject`; копирование нового `.exe` во временный файл **в той же директории**, что и `<target_path>` (чтобы избежать ошибки `EXDEV` при разных дисках `%TEMP%` и `target`); переименование `<target_path>` → `<target_path>.bak` (с серией ретраев до 5 сек при блокировке антивирусом) и атомарное переименование временного `.exe` → `<target_path>`.
  3. На **macOS** в `--apply-update`: проверка `codesign --verify --deep --strict` на распакованном `Dictor.app`, ожидание завершения `<old_pid>` через `kill(pid, 0)`, сверка `CDHash` (`codesign -dvvv`), переименование `target_bundle` → `.Dictor.app.bak.<pid>` и перенос/копирование `staged_app` → `target_bundle`; при смене `CDHash` у ad-hoc подписи вызывается `tccutil reset Accessibility com.tinyasr.dictor` (по контракту `specs/005`), при смене пути сбрасывается/перезаписывается `LaunchAgent` через `build_launch_agent_plist`, если `autostart == true`.
  4. Далее `--apply-update` запускает обновлённое приложение с `--cleanup-update --bak <bak_path> --staging <staging_dir> --pid <helper_pid>`. Если старт обновлённого бинарника не удался (или процесс упал на этапе запуска до снятия флага), `--apply-update` восстанавливает `<bak_path>` обратно на `<target_path>`.
- **Rationale:** Отказ от `.bat`/`.cmd`/`.ps1` исключает ложные срабатывания Windows Defender / PowerShell ExecutionPolicy; self-trampoline сохраняет точное имя файла пользователя (`current_exe()`) и совместимость с [autostart.rs](../../src/storage/autostart.rs).
- **Alternatives considered:**
  - Генерация временного PowerShell/batch-скрипта — отклонена из-за антивирусных эвристик, кодировок кириллических путей и проблем с UAC.

## 4. Обработка ограничений прав записи и read-only носителей

- **Decision:**
  - Перед стартом `--apply-update` на Windows проверяется возможность создания временного файла в директории `target_exe`. Если директория защищена (например, `Program Files`), вызывается `ShellExecuteExW` с глаголом `runas` для запуска `staged_new_exe --apply-update ... --elevated`. При отмене UAC (`ERROR_CANCELLED`) или отказе запуска проверенный файл сохраняется в `FOLDERID_Downloads` (`SHGetKnownFolderPath`) и открывается в Проводнике (`explorer.exe /select,<path>`).
  - На macOS при обнаружении пути `/Volumes/...` или `AppTranslocation` пользователю через нативный `NSAlert` предлагается скопировать/установить новую `Dictor.app` в `/Applications/Dictor.app` (или сохранить архив в `~/Downloads`). Если каталог назначения недоступен для записи, архив/приложение сохраняется в `~/Downloads` и выделяется в Finder (`open -R <path>`).
- **Rationale:** Сохраняет принцип «без установки» для обычных папок и при этом не ломается в защищённых или read-only путях.

## 5. Защита активной диктовки и импорта аудиофайлов

- **Decision:** `AppCoordinator` отслеживает готовность к применению обновления (`pending_apply: Option<StagedUpdate>`). Пока `self.state != DictationState::Idle` или `self.import_cancel.is_some()`, перезапуск не вызывается, а UI получает статус `UpdateStatus::WaitingForIdle`. Как только оба состояния переходят в простой (`end_session()` и `AsrUiEvent::FileFinished`), координатор запускает сохранённое применение обновления.
- **Rationale:** Исключает потерю диктуемой речи и обрыв длительной фоновой расшифровки.
