# Quickstart & Verification Guide: 007-modern-minimal-ui

## 1. Статический анализ и модульные тесты (Windows)

```powershell
cargo check --all-targets --locked --offline
cargo clippy --no-deps --all-targets --locked --offline -- -D warnings
cargo test --release --locked --offline
```

Проверяется:
- Новые unit-тесты в `src/ui/theme.rs` (контрастность палитры, кейкапы, сглаживание волны и VU-метра, плавные переходы).
- Новые геометрические/hit-test unit-тесты в `src/ui/windows/settings.rs` и `src/ui/windows/import.rs`.
- Существующие тесты `drop_extracts_unicode_path_and_rejects_multiple_files`, `import_window_routes_a_windows_file_drop_to_the_import_queue`, `save_txt_preserves_an_existing_file`.

## 2. Проверка релизной сборки и отсутствия новых DLL/крейтов (Windows)

```powershell
cargo build --release --locked --offline
(Get-Item target\release\dictor.exe).Length
git diff -- Cargo.toml Cargo.lock
```

Ожидаемый результат:
- `Cargo.toml` и `Cargo.lock` не содержат новых внешних зависимостей (`git diff` пуст либо только обоснованная фича системного крейта).
- Прирост размера `target/release/dictor.exe` укладывается в `<= +256 KiB` относительно базовой сборки.
- `dumpbin /dependents target\release\dictor.exe` показывает только стандартные системные DLL Windows (при наличии Visual Studio `dumpbin` в среде).

## 3. Проверка macOS-таргета

На локальной Windows-машине проверяем статус cross-check (или в CI `macos-15`):
- `cargo check --all-targets --locked` и `cargo clippy --no-deps --all-targets --locked -- -D warnings` на macOS.
- Проверка `otool -L` в CI: только `/System/Library/` и `/usr/lib/`.

## 4. Ручная визуальная проверка UI (Windows Smoke)

1. Запустить `target\release\dictor.exe` в **Тёмной теме** Windows 10/11 и в **Светлой теме** Windows 10/11:
   - Проверить окно **Настроек**: 3 карточки (`Диктовка`, `Микрофон`, `Система и обновления`), кейкапы, сегменты, выбор микрофона через капсулу, тест микрофона (плавный VU-метр), запись хоткея (`Esc` отменяет), переключение тумблеров, компактную строку версии.
   - Переключить тему Windows в настройках ОС при открытом окне — убедиться, что заголовок и карточки обновились мгновенно.
   - Нажать «Распознать аудио…» (или перетащить аудиофайл) → проверить подсветку drop-зоны в **Импорте**, прогресс-бар, выделение/копирование текста из нижней карточки и «Сохранить TXT…».
   - Зажать хоткей в любом текстовом поле → убедиться, что **плавающий оверлей** появляется поверх окон без перехвата фокуса клавиатуры, волна плавная, текст читаем и при отпускании вставляется корректно.
