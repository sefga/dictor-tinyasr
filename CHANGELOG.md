# История изменений (Changelog)

## [0.3.2] - 2026-12-21

### Исправлено
- **Надёжная автовставка на Windows ([spec.md](specs/010-fix-windows-paste/spec.md), `src/clipboard/paste.rs`, `src/app/coordinator.rs`):**
  - Исключён вывод сырых системных ошибок Win32 (включая `Операция успешно завершена. (0x00000000)`) в оверлей: техническая диагностика (`operation`, `format`, `code`) пишется в `app.log`, пользователю показываются понятные сообщения.
  - Введена строгая проверка переносимых форматов буфера обмена (без копирования небезопасных OLE/GDI-хендлов).
  - Добавлен резервный Unicode-ввод (`KEYEVENTF_UNICODE`), если буфер обмена не удаётся безопасно сохранить или подготовить.
  - Снимок `GetClipboardSequenceNumber()` и проверка владельца буфера выполняются после `CloseClipboard()`; исходы отправки и восстановления разделены, чтобы сбой восстановления не скрывал результат вставки.
  - Добавлена безопасная обработка частично принятого `SendInput` без повторной отправки текста.
  - Добавлены 7 регрессионных тестов (`src/clipboard/paste/imp/tests.rs`) и обновлён `dist/dictor.exe` под версию `0.3.2`.

## [0.3.1] - 2026-12-11

### Добавлено и улучшено
- **Полный визуальный паритет интерфейса macOS с Windows (`src/ui/macos/`, [spec.md](specs/008-macos-ui-parity/spec.md)):**
  - Заменены стандартные кнопки и селекторы AppKit на кастомные векторные компоненты (`DictorButtonView`, `DictorSelectorView` + нативное меню `NSMenu`, `DictorBadgeView`, `DictorTextBoxBgView`, `DictorDropZoneView`) с единой мятно-изумрудной палитрой и пиктограммами из `src/ui/theme.rs`.
  - Добавлено живое переключение светлой и тёмной темы через `viewDidChangeEffectiveAppearance` и принудительный вывод окон Настроек и Импорта на передний план (`orderFrontRegardless` + `activate`).
- **Постоянная подпись `Dictor.app` в CI/релизах (`.github/workflows/ci.yml`, `release.yml`, `scripts/ci-macos-signing.sh`, `scripts/build-macos-app.sh`):**
  - Добавлен опциональный импорт сертификата `.p12` из секретов GitHub (`MACOS_CERT_P12`, `MACOS_CERT_PASSWORD`, `MACOS_SIGN_IDENTITY`) во временную связку ключей с безопасным откатом на `ad-hoc` при отсутствии секретов.
  - Автоматическая синхронизация `CFBundleShortVersionString` в `Info.plist` из `Cargo.toml` при сборке бандла и инструкция по настройке постоянной подписи в [README.md](README.md).

### Исправлено
- **Надёжное отображение капсулы диктовки поверх окон на Windows (`src/ui/windows/overlay.rs`, `src/app/coordinator.rs`):** при показе и периодически во время видимости восстанавливается z-order (`SetWindowPos` с `HWND_TOPMOST` и `SWP_NOACTIVATE`), чтобы браузеры (включая Chrome) не перекрывали капсулу без перехвата фокуса клавиатуры.
- Пересобран портативный Windows-бинарник `dist/dictor.exe` под версию `0.3.1`.

## [0.3.0] - 2026-12-08

### Добавлено
- **Обновление в один клик (Windows и macOS)** без установщика и без новых внешних Cargo-крейтов (`src/update/`, [spec.md](specs/006-one-click-updater/spec.md)):
  - Тихая read-only проверка последнего стабильного релиза `vX.Y.Z` через редирект GitHub Releases (при старте и раз в 24 часа, с тумблером отключения в Настройках и нулём фоновых запросов при отключении).
  - Индикатор и пункт быстрого обновления в трее Windows (`TrayController` + однократный `NIF_INFO`) и меню-баре macOS (`NSStatusItem`), а также блок версии, прогресса загрузки, кнопки «Обновить» и ссылки «Что нового» в Настройках.
  - Нативный транспорт (`WinHTTP` + `BCrypt` на Windows, `curl` + `shasum` + `ditto` на macOS) со строгой проверкой `SHA256SUMS.txt`.
  - Отложенный перезапуск до окончания активной диктовки или импорта аудио, замена на месте через self-trampoline (`--apply-update` / `--cleanup-update`) с сохранением пользовательского имени файла и `.bak`-откатом при сбое, fallback в UAC / «Загрузки» (Windows) и предложение установки в `/Applications` + сброс устаревшего Accessibility TCC на macOS.
- Динамические ссылки и бейдж последнего релиза в [README.md](README.md) (кнопки и версия всегда указывают на `releases/latest`).
- Пересобран портативный Windows-бинарник `dist/dictor.exe` под версию `0.3.0`.

## [0.2.0] - 2026-12-06

### Добавлено
- Нативный порт **Dictor** для **macOS (Apple Silicon / `aarch64-apple-darwin`)** на чистом Rust + AppKit (`objc2`), `CGEventTap`, `CoreAudio` (`cpal`) и `NSPasteboard` (PR #1 от `dumatel42`).
- Параллельное выполнение живой диктовки и офлайн-распознавания аудиофайлов на двух отдельных ASR-потоках (`tinyasr-dictation` и фоновый `tinyasr-import` поверх общей модели `Arc<Models>`) для **Windows** и **macOS**.
- Автоматическая сборка и публикация релизов для **Windows x64** (`dictor.exe`) и **macOS Apple Silicon** (`Dictor-macos-arm64.dmg`, `Dictor-macos-arm64.zip`) через GitHub Actions (`.github/workflows/ci.yml`, `.github/workflows/release.yml`) и опция `--package` в `scripts/build-macos-app.sh`.

### Исправлено
- Восстановлен строгий белый список переносимых форматов при снимке буфера обмена Windows (`src/clipboard/paste.rs`).
- Добавлена немедленная отправка ошибки `AsrUiEvent::FileFinished(Err(...))` и сброс `import_busy` при сбое отправки команды в поток импорта (`src/asr/worker.rs`).
- Расширен тест параллельности в `tests/asr_smoke.rs` для проверки обоих порядков запуска (диктовка во время импорта и импорт во время открытой диктовки).
- Пересобран и обновлён портативный Windows-бинарник `dist/dictor.exe` под версию `0.2.0`.

## [0.1.0] - 2026-12-03

### Добавлено
- Первый публичный релиз **Dictor** для Windows 10/11 x64 (`dictor.exe`, `tinyasr` Zipformer2 `en-ru-uk`, Silero VAD, WASAPI, оверлей Direct2D, восстановление черновиков и офлайн-импорт аудиофайлов).
