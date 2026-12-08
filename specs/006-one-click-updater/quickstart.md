# Quickstart & Verification Guide: Обновление Диктора в один клик (`006-one-click-updater`)

## 1. Статические проверки и сборка (Windows)

```powershell
cargo check --all-targets --locked --offline
cargo clippy --no-deps --all-targets --locked --offline -- -D warnings
cargo test --release --locked --offline
cargo build --release --locked --offline
```

## 2. Кросс-проверка macOS-модулей

```powershell
cargo check --target x86_64-apple-darwin --locked --offline
```
*(На машине macOS дополнительно выполняется: `cargo clippy --no-deps --all-targets --locked -- -D warnings`, `cargo test --release --locked`, `bash scripts/build-macos-app.sh --package` и проверка `otool -L`.)*

## 3. Юнит- и интеграционные проверки без сети (обязательные)

1. **SemVer и редирект:** парсинг `v0.3.0`, игнорирование пререлизов (`v0.3.0-rc1`), извлечение тега из `.../releases/tag/v0.3.0` и проверка `is_newer`.
2. **Парсер `SHA256SUMS.txt`:** разбор `sha256sum`-строк для `dictor.exe` и `Dictor-macos-arm64.zip`, отклонение некорректной длины/hex или отсутствующего файла.
3. **Интервал 24ч и отключение автопроверки:** при `auto_check_updates = false` `is_check_due(...) == false` всегда; при `true` — `true` только спустя `>= 86_400_000` мс.
4. **Миграция `UserConfig`:** старый `config.json` без новых полей десериализуется с `auto_check_updates = true`, `last_update_check_unix_ms = 0`.
5. **SHA-256 файла на Windows (`BCrypt`):** совпадение вычисленного дайджеста тестового файла с эталонным SHA-256.
6. **Self-trampoline и откат во временном каталоге:**
   - Проверка `--apply-update` + `--cleanup-update` на временной копии dummy-процесса/тестового бинарника (подмена с переименованием в `.bak`, очистка `.bak` и `staging_dir` при `--cleanup-update`, откат из `.bak` при ошибке запуска нового файла).
   - Проверка сохранения произвольного имени исполняемого файла.
7. **Отложенное применение при активной работе:** подтверждение логики, что при активном состоянии диктовки или импорта обновление переходит в `WaitingForIdle` и применяется только после завершения обеих операций.
