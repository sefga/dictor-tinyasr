# Implementation Plan: Обновление Диктора в один клик (`006-one-click-updater`)

**Branch**: `006-one-click-updater` | **Date**: 2026-12-07 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/006-one-click-updater/spec.md`

## Summary

Реализовать кроссплатформенный (Windows x64 + macOS Apple Silicon) механизм самообновления в один клик для переносимого приложения без установщика. Подсистема `src/update/` проверяет последний стабильный релиз `sefga/dictor-tinyasr` через безлимитный редирект `releases/latest`, скачивает `SHA256SUMS.txt` и платформенный артефакт нативными средствами ОС (`WinHTTP` + `BCrypt` на Windows; `curl` + `shasum` + `ditto` на macOS) с нулём новых внешних крейтов, ожидает простоя диктовки и импорта файлов и подменяет текущую копию по прежнему пути через встроенный `self-trampoline` (`--apply-update` / `--cleanup-update`) с резервным `.bak`-откатом, fallback в UAC / «Загрузки» / `/Applications` и сбросом устаревшего macOS TCC при смене `CDHash`.

## Technical Context

**Language/Version**: Rust (edition 2024, MSRV / toolchain проекта)
**Primary Dependencies**: Только существующие зависимости (`windows = "0.61"` с добавлением встроенных Win32-фич `Win32_Networking_WinHttp`, `Win32_Security_Cryptography`, `Win32_Storage_FileSystem`; на macOS — системные утилиты и `objc2-app-kit` / `objc2-foundation` без изменений `Cargo.lock`) — **0 новых внешних крейтов**
**Storage**: Два опциональных поля в существующем `UserConfig` (`%APPDATA%\TinyASR Desktop\config.json` / `~/Library/Application Support/TinyASR Desktop/config.json`); временный staging только в `std::env::temp_dir()`; технические события в `app.log`
**Testing**: `cargo check --all-targets --locked --offline`, `cargo clippy --no-deps --all-targets --locked --offline -- -D warnings`, `cargo test --release --locked --offline`, `cargo build --release --locked --offline`, кросс-проверка `cargo check --target x86_64-apple-darwin --locked --offline`, юнит-тесты в `src/update/` и `src/storage/config.rs`
**Target Platform**: Windows 10/11 (`x86_64-pc-windows-msvc`) и macOS Apple Silicon (`aarch64-apple-darwin`)
**Project Type**: Native Desktop Application (`tinyasr-desktop` / `dictor`)
**Performance Goals**: Фоновая проверка не блокирует старт ASR и UI (`0` мс на основном потоке); загрузка ~37 МиБ не блокирует диктовку и импорт аудио; прирост размера релизного бинарника `<= 256` КиБ
**Constraints**: Строго без `.bat`/`.cmd`/`.ps1`/`.sh` скриптов; сохранение исходного имени `.exe` и валидности пути автозапуска; нулевая отправка аудио/текста/телеметрии; отключаемая автопроверка
**Scale/Scope**: Переносимая однопользовательская десктоп-утилита; изолированный модуль `src/update/` и минимальные точечные правки в `main.rs`, `config.rs`, `coordinator.rs`, `ui/icon.rs`, `ui/windows/{tray,settings}.rs`, `ui/macos/{tray,settings}.rs`

## Constitution Check

*GATE: Проверка соответствия конституции v1.2.0 (после явной поправки к Принципам I и II).*

- **I. Автономный нативный бандл/бинарник без внешних зависимостей:** PASS — используются только `WinHTTP`/`BCrypt`/`Shell32`/`Win32` на Windows и `curl`/`shasum`/`ditto`/`codesign`/`tccutil`/`open`/AppKit на macOS; `Cargo.lock` не меняется, сторонних runtime-библиотек нет.
- **II. 100% локальная приватность и точность исходного вывода:** PASS — в соответствии с поправкой v1.2.0 выполняются исключительно read-only запросы к официальному GitHub Releases `sefga/dictor-tinyasr`, без передачи аудио, текста, идентификаторов устройства и телеметрии, с сохраняемым тумблером отключения `auto_check_updates`.
- **III. Неинтрузивный UX:** PASS — никаких модальных окон при старте или в фоне; только ненавязчивый индикатор и пункт меню в трее/меню-баре + блок в окне настроек; отложенный перезапуск при активной диктовке/импорте.
- **IV. Переносимость и чистота рабочей папки:** PASS — обновление заменяет `current_exe()` / `Dictor.app` на месте (или в `/Applications` / «Загрузки» при read-only носителе), временные файлы размещаются в системном `temp_dir` и удаляются при `--cleanup-update`, каталог данных профиля не переносится.
- **V. Строгая дисциплина границ и фактологическая верификация:** PASS — все изменения локализованы внутри Scope Lock, детерминированная логика и откат покрываются автотестами.

## Project Structure

### Documentation (this feature)

```text
specs/006-one-click-updater/
├── spec.md
├── research.md
├── data-model.md
├── quickstart.md
├── plan.md
├── tasks.md
├── checklists/
│   ├── requirements.md
│   └── updater.md
└── contracts/
    └── updater-contract.md
```

### Source Code Scope Lock (разрешённые к изменению файлы кода)

```text
Cargo.toml                       # Добавление встроенных Win32-фич WinHttp / Cryptography / FileSystem в windows 0.61
src/
├── lib.rs                       # Экспорт pub mod update;
├── main.rs                      # Обработка CLI --apply-update / --cleanup-update до SingleInstanceGuard и загрузки модели
├── update/
│   ├── mod.rs                   # SemVer, ReleaseTarget, UpdateStatus, UpdateHandle, парсеры SHA256SUMS/URL, 24ч-политика
│   ├── transport.rs             # Нативные WinHTTP/BCrypt (Windows) и curl/shasum (macOS) + браузер/Downloads helpers
│   └── apply.rs                 # Self-trampoline, staging/unzip (ditto), UAC/AppTranslocation fallback, .bak-откат, TCC reset
├── storage/
│   └── config.rs                # Поля auto_check_updates и last_update_check_unix_ms + тесты обратной совместимости
├── app/
│   └── coordinator.rs           # Запуск фоновой проверки, обработка UpdateUiEvent, ожидание idle, координация UI и перезапуска
└── ui/
    ├── icon.rs                  # Индикаторная точка обновления на статусной иконке трея/меню-бара
    ├── windows/
    │   ├── tray.rs              # Пункт обновления в меню трея, tooltip, одноразовый NIF_INFO, TrayAction::TriggerUpdate
    │   └── settings.rs          # Блок версии, статуса, прогресса, кнопок проверки/обновления/«Что нового», чекбокс автопроверки
    └── macos/
        ├── tray.rs              # Пункт обновления в меню-баре, иконка с точкой, tooltip, TrayAction::TriggerUpdate
        └── settings.rs          # Блок версии, статуса, прогресса, кнопок проверки/обновления/«Что нового», чекбокс автопроверки
tests/
└── update_smoke.rs              # Интеграционный тест CLI --apply-update / --cleanup-update и отката .bak (или в src/update/ + tests/)
```

## Design Traceability (Requirement → Design → Files → Verification)

- **FR-001, FR-004** → HTTP-редирект `releases/latest` + `parse_semver` без пререлизов и без телеметрии → `src/update/mod.rs`, `src/update/transport.rs` → unit-тесты парсера тегов и SemVer.
- **FR-002, FR-003** → Поля `auto_check_updates` / `last_update_check_unix_ms` + `is_check_due` (24ч) → `src/storage/config.rs`, `src/update/mod.rs`, `src/app/coordinator.rs` → unit-тесты миграции `UserConfig` и интервала 24ч.
- **FR-005, FR-006** → `TrayAction::TriggerUpdate`, значок с бейджем, одноразовый Win32 balloon, блок обновления в `SettingsWindow` на обеих ОС → `src/ui/icon.rs`, `src/ui/windows/{tray,settings}.rs`, `src/ui/macos/{tray,settings}.rs` → `cargo check` (Win + macOS target), `clippy`, ручная проверка UI на Windows.
- **FR-007, FR-008, FR-014** → Поток `tinyasr-updater`, `WinHTTP`/`BCrypt` и `curl`/`shasum`, строгая сверка `SHA256SUMS.txt` и логирование в `app.log` → `src/update/{mod,transport}.rs`, `Cargo.toml` → unit-тесты `parse_sha256sums` и `BCrypt` SHA-256.
- **FR-009, FR-010, FR-011** → Очередь `pending_apply` до `DictationState::Idle && import_cancel.is_none()`, `--apply-update`/`--cleanup-update` в `main.rs`, `.bak`-откат → `src/main.rs`, `src/update/apply.rs`, `src/app/coordinator.rs` → интеграционный тест в `tests/update_smoke.rs`.
- **FR-012, FR-013** → Проверка прав записи, Win32 UAC `runas` / `FOLDERID_Downloads`, macOS `.dmg`/AppTranslocation `NSAlert` в `/Applications` / `~/Downloads`, `tccutil reset Accessibility` и ресинк `LaunchAgent` → `src/update/apply.rs`, `src/storage/autostart.rs` (переиспользование `build_launch_agent_plist` / `sync_autostart` без изменения сигнатур).

## Risk Assessment

- **Межтомное переименование (`EXDEV`) при `%TEMP%` ≠ диску с `dictor.exe`:** исключается копированием нового файла во временный файл внутри каталога назначения с последующим атомарным `rename` внутри одного тома.
- **Блокировка антивирусом Windows Defender сразу после выхода процесса:** цикл повторных попыток переименования в течение 5 сек с шагом 200 мс.
- **Повторный запуск во время перезапуска:** `--apply-update` и `--cleanup-update` выполняются до `acquire_or_notify_existing()` и дожидаются выхода PID старого процесса перед стартом новой копии.
- **Валидация macOS на Windows-машине:** локально можно выполнить `cargo check --target x86_64-apple-darwin --locked --offline` для проверки типов и сигнатур AppKit/Foundation, но фактическая линковка/рантайм на Apple Silicon возможны только в macOS-окружении (либо CI `build-macos`), что будет явно отражено в отчёте верификации.
