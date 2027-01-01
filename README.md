<div align="center">

<p>
  <strong>Русский</strong> ·
  <a href="README.en.md">English</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh-CN.md">中文</a>
</p>

# Dictor — локальная расшифровка речи и офлайн-диктовка

**Бесплатная офлайн-замена Wispr Flow и других облачных сервисов диктовки — на чистом Rust (`tinyasr`).**

<p>
  <a href="#нейросеть-и-стек"><img src="https://img.shields.io/badge/Made%20with-Rust-orange.svg" alt="Rust" /></a>
  <a href="#нейросеть-и-стек"><img src="https://img.shields.io/badge/Model-tinyasr%20(Zipformer2%20en--ru--uk)-blue.svg" alt="Engine: tinyasr" /></a>
  <a href="#нейросеть-и-стек"><img src="https://img.shields.io/badge/VAD-Silero%20VAD-green.svg" alt="VAD: Silero VAD" /></a>
  <a href="#скачать-и-запустить"><img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%7C%20Linux%20x64-0078D6.svg" alt="Platform: Windows x64 | macOS | Linux x64" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?label=Release&amp;color=2563EB" alt="Latest Release" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases"><img src="https://img.shields.io/github/downloads/sefga/dictor-tinyasr/total?label=Downloads&amp;color=0D9488" alt="Total Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-brightgreen.svg" alt="License: GPL-3.0-or-later" /></a>
</p>

<p>
  Нажмите горячую клавишу, говорите — и текст вставится в <strong>любое окно</strong>. <strong>Полностью офлайн</strong>, без подписок, облака, Python, Electron, FFmpeg и видеокарты (<strong>0 ГБ VRAM</strong>).
  <br />
  Один бинарный файл (~37 МиБ: <a href="dist/dictor.exe"><code>dictor.exe</code></a> на Windows, <code>Dictor.app</code> на macOS) на базе открытых моделей <a href="https://github.com/dkaraush/tinyasr"><strong>TinyASR</strong></a> (<code>en-ru-uk</code>, Zipformer2) от Telegram и <strong>Silero VAD</strong>.
</p>

<p>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe"><img src="assets/badges/download-windows.svg" alt="Скачать для Windows — dictor.exe (x64)" height="68" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg"><img src="assets/badges/download-macos.svg" alt="Скачать для Mac — Dictor-macos-arm64.dmg (Apple Silicon)" height="68" /></a>
  <br />
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3"><img src="https://img.shields.io/badge/Android-Тестовый_APK-3DDC84?style=for-the-badge&amp;logo=android&amp;logoColor=white" alt="Скачать тестовую версию для Android" height="40" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1"><img src="https://img.shields.io/badge/Linux-Тестовая_сборка-FCC624?style=for-the-badge&amp;logo=linux&amp;logoColor=111827" alt="Скачать тестовую сборку для Linux x86_64" height="40" /></a>
  <br />
  <sub>
    Windows (`latest`): <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?display_name=tag&amp;label=latest&amp;color=2563EB" alt="Последний релиз" valign="middle" /></a> ·
    Mac: <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/v0.3.0"><code>v0.3.0</code></a> (<a href="https://github.com/sefga/dictor-tinyasr/releases/tag/macos-v0.4.0-rc.1">preview <code>v0.4.0-rc.1</code></a>) ·
    Из репозитория: <a href="dist/dictor.exe"><code>dist/dictor.exe</code></a> ·
    <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt"><code>SHA256SUMS.txt</code></a>
  </sub>
</p>

<p>
  <a href="https://sefga.github.io/dictor-tinyasr/"><strong>Сайт (лендинг)</strong></a> ·
  <a href="https://dkaraush.github.io/tinyasr/web/"><strong>Живое WASM-демо TinyASR</strong></a> ·
  <a href="https://github.com/sefga/dictor-tinyasr/discussions">Обсуждения</a> ·
  <a href="#приватность-сеть-и-безопасность-faq">Безопасность / FAQ</a>
</p>

<p>
  <a href="#как-выглядит-диктор">Интерфейс</a> ·
  <a href="#возможности">Возможности</a> ·
  <a href="#скачать-и-запустить">Скачать</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#похожие-проекты">Похожие проекты</a> ·
  <a href="#нейросеть-и-стек">Стек</a> ·
  <a href="#локальная-сборка-из-исходников">Сборка</a> ·
  <a href="#лицензирование">Лицензия</a>
</p>

</div>

> **Тестовые сборки:**
> - **Android** ([`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3)) — выберите APK по архитектуре телефона; запись с плавающей кнопки и другие функции требуют проверки на устройстве ([android/README.md](android/README.md)).
> - **Linux x86_64** ([`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1)) — `.deb` и `.tar.gz` (`glibc 2.39+`, Ubuntu 24.04+ / свежие Fedora и Arch; на Wayland вставка вручную через `Ctrl+V`). Живая проверка на Linux-ПК ещё не проводилась.

---

## Как выглядит Диктор

> Снимки сделаны на **Windows в версии `v0.3.2`**. На macOS (AppKit) и Linux (GTK4) используются нативные окна системы.

<table align="center">
  <thead>
    <tr>
      <th align="center">Настройки и диктовка</th>
      <th align="center">Распознавание аудиофайлов</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="top">
        <a href="assets/dictor-settings.png"><img src="assets/dictor-settings.png" width="300" alt="Окно настроек Диктора на Windows v0.3.2: горячая клавиша Ctrl + Win, режим, язык, микрофон с проверкой сигнала, живой текст, звуковой сигнал, автозапуск и обновления" /></a>
        <br /><br />
        <sub>
          Горячая клавиша (<code>Ctrl + Win</code>), режим (<code>Гибрид</code> / <code>Удержание</code> / <code>Переключение</code>), язык (<code>Авто</code> / <code>RU</code> / <code>EN</code>), микрофон с проверкой сигнала, живой текст, звуковой сигнал, автозапуск и обновления.
        </sub>
      </td>
      <td align="center" valign="top">
        <a href="assets/dictor-file.png"><img src="assets/dictor-file.png" width="458" alt="Окно распознавания аудиофайлов Диктора на Windows v0.3.2: перетаскивание файла, выбор языка, прогресс, текст, кнопки Копировать и Сохранить TXT" /></a>
        <br /><br />
        <sub>
          Перетащите файл или нажмите <code>Выбрать файл...</code> (<code>WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM</code> и др.), выберите язык, следите за прогрессом и отменой. Результат копируется или сохраняется в UTF-8 <code>.txt</code>.
        </sub>
      </td>
    </tr>
    <tr>
      <th colspan="2" align="center">Меню в системном трее</th>
    </tr>
    <tr>
      <td colspan="2" align="center" valign="top">
        <a href="assets/dictor-tray.png"><img src="assets/dictor-tray.png" width="358" alt="Меню Диктора в системном трее Windows v0.3.2" /></a>
        <br /><br />
        <sub>
          <code>Настройки...</code> · <code>Распознать аудиофайл...</code> · <code>Последние фразы (копировать)</code> (до 10) · <code>Открыть папку записей</code> · <code>Распознать последнюю незавершённую запись</code> · <code>Пауза перехвата</code> · <code>Выход</code>.
        </sub>
      </td>
    </tr>
  </tbody>
</table>

Во время диктовки поверх активного окна показывается компактная плавающая мини-панель без перехвата фокуса — с уровнем микрофона и, по желанию, живым текстом.

---

## Возможности

| Возможность | Как работает |
| :--- | :--- |
| **Замена облачной диктовки** | Полностью локально на CPU — без Wispr Flow и облачных API, подписок, телеметрии и видеокарты. |
| **Гибридная горячая клавиша** | По умолчанию `Ctrl + Win` (Windows), `⌥ + ⌘` (macOS), `Ctrl + Super` (Linux). Режимы: **Гибрид** (удержание — Push-to-Talk, короткое нажатие — «свободные руки» до 15 мин), **Удержание** и **Переключение**; `Esc` — отмена. На Windows подавляется «Пуск», на macOS — `CGEventTap`, на Linux — `XInput2` / опциональный `uaccess` (`evdev`/`uinput`) / CLI. |
| **Языки и пунктуация** | `Авто (RU + EN)` (по умолчанию, ниже нагрузка), `RU`, `EN`. Встроенная модель `en-ru-uk` сама ставит знаки препинания и заглавные буквы; `Silero VAD` отсекает тишину. |
| **Вставка в любое окно** | Неактивирующая мини-панель (`WS_EX_NOACTIVATE` / `NSWindowStyleMaskNonactivatingPanel`, на Linux — опциональный `gtk4-layer-shell`). Вставка `Ctrl+V` / `Cmd+V` независимо от раскладки с сохранением и восстановлением буфера (текст, скриншоты, файлы, HTML/RTF; `org.nspasteboard.TransientType` на macOS; на Wayland вставка вручную). |
| **Параллельный импорт файлов** | Перетащите или выберите аудио: **MP3, Opus, M4A (AAC-LC/ALAC), WAV, FLAC, AAC, Ogg Vorbis, AIFF, CAF, MP4, WebM, MKV** *(AMR и WMA не поддерживаются)*. Отдельный низкоприоритетный поток `tinyasr-import` поверх общей `Arc<Models>` не блокирует диктовку (`tinyasr-dictation`). Оригинал только читается; результат копируется или сохраняется в UTF-8 `.txt`. |
| **Надёжность и приватность** | Параллельная запись 16 кГц WAV (`Recordings/`) с контрольными точками для восстановления, `draft.json` при старте, история 10 фраз в трее и ротируемый `app.log` строго без текста речи и аудио. |
| **Обновление в один клик** | Тихая read-only проверка релизов раз в 24 ч (отключается), проверка наличия файла для текущей ОС, сверка `SHA256SUMS.txt`, ожидание окончания диктовки/импорта и атомарная замена с `.bak`-откатом. |

---

## Скачать и запустить

- **Windows 10/11 x64 (`v0.3.2`):** [`dictor.exe`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/dictor.exe) · зеркало в репозитории: [`dist/dictor.exe`](dist/dictor.exe) · [`SHA256SUMS.txt`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt)
- **macOS Apple Silicon (`v0.3.0`):** [`Dictor-macos-arm64.dmg`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg) · [`Dictor-macos-arm64.zip`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.zip) · предрелиз с фиксом Issue #3: [`macos-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/macos-v0.4.0-rc.1)
- **Linux x86_64 (тест):** [`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1) (`.deb`, `.tar.gz`, `glibc 2.39+`; сборка под `glibc 2.35+` и `AppImage` — через `bash scripts/build-linux.sh`)
- **Android (тест):** [`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3) — [android/README.md](android/README.md)
- **Все релизы и суммы:** [GitHub Releases](https://github.com/sefga/dictor-tinyasr/releases) · [Лендинг проекта](https://sefga.github.io/dictor-tinyasr/)

**Быстрый старт:**
- **Windows:** установка не нужна — запустите `dictor.exe`, нажмите **`Ctrl + Win`** в любом поле ввода и говорите. Данные: `%APPDATA%\TinyASR Desktop`.
- **macOS:** перетащите `Dictor.app` из `.dmg` в `/Applications`. Релиз подписан `ad-hoc` без нотаризации Apple, поэтому при первом запуске Gatekeeper блокирует его *(на macOS 15+ обход «ПКМ → Открыть» убран)* — памятка есть в `Как открыть на Mac.txt` внутри `.dmg`:
  1. **Системные настройки:** попробуйте открыть `Dictor.app` → **«Готово» / «ОК»** → **Конфиденциальность и безопасность → «Всё равно открыть»**.
  2. **Терминал:**
     ```bash
     xattr -dr com.apple.quarantine /Applications/Dictor.app
     ```
  Выдайте права **«Микрофон»** и **«Универсальный доступ»** (*Accessibility*). Данные: `~/Library/Application Support/TinyASR Desktop`.
- **Linux (`0.4.0`):** проверьте `sha256sum --ignore-missing -c SHA256SUMS.txt`, затем выберите формат:
  - Debian/Ubuntu: `sudo apt install ./dictor_0.4.0_amd64.deb`, затем `dictor --settings` (без sudo).
  - AppImage: `chmod +x Dictor-linux-x86_64.AppImage && ./Dictor-linux-x86_64.AppImage --settings` (без FUSE: `APPIMAGE_EXTRACT_AND_RUN=1 ./Dictor-linux-x86_64.AppImage --settings`).
  - Архив: `tar -xzf Dictor-linux-x86_64.tar.gz && ./Dictor-linux-x86_64/dictor --settings` (нужны GTK 4.6+ и ALSA; для PipeWire/PulseAudio — соответствующий плагин ALSA).

Рядом с бинарником настройки и базы не создаются.

---

## Приватность, сеть и безопасность (FAQ)

- **Куда программа ходит в сеть?**
  Аудио, текст речи, нажатия клавиш и телеметрия **никогда не отправляются** в сеть. Единственное сетевое обращение на Windows, macOS и Linux — отключаемая read-only проверка и загрузка официальных релизов из GitHub Releases раз в 24 часа. На Android разрешения `INTERNET` нет вообще.
- **Проверка `dictor.exe` (`v0.3.2`) и контрольные суммы:**
  - SHA-256 `dictor.exe` (`v0.3.2`): `f491642b7875162c86d8667fdf95862b34778f17e58c81545813f44fad282ce1` ([`SHA256SUMS.txt`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt))
  - [Страница VirusTotal для SHA-256 `v0.3.2`](https://www.virustotal.com/gui/file/f491642b7875162c86d8667fdf95862b34778f17e58c81545813f44fad282ce1) — *относится только к указанному SHA-256 Windows `v0.3.2` и не гарантирует абсолютную безопасность. Если отчёт ещё отсутствует в кэше VirusTotal, загрузите локальный `dictor.exe` вручную.*
  - Политика безопасности и приватный канал сообщений об уязвимостях: [`SECURITY.md`](SECURITY.md).
- **Почему предупреждают Windows SmartScreen и macOS Gatekeeper?**
  Dictor бесплатен и собирается без платного EV-сертификата Windows и без нотаризации Apple (`ad-hoc` подпись). На Windows нажмите **«Подробнее → Выполнить в любом случае»**; на macOS используйте инструкцию выше (`Конфиденциальность и безопасность → Всё равно открыть` либо `xattr -dr com.apple.quarantine /Applications/Dictor.app`).
- **Как проверить, что ничего лишнего не вшито?**
  Все исходники открыты под `GPL-3.0-or-later`, веса лежат в `assets/models/`, а сборка полностью воспроизводима локально (см. раздел ниже).

---

## Roadmap

- **Стабильные релизы `0.4.0` для macOS и Linux:** живая приёмка предрелизов `macos-v0.4.0-rc.1` и `linux-v0.4.0-rc.1`.
- **Версия `0.5` — мультиязычность по запросу:** встроенные `tinylid` (автоопределение языка) и `tinypar` (разбиение длинных текстов на абзацы), плюс опциональная докачка и ручной импорт языковых паков `tinyasr` (`ES`, `DE`, `FR`, `ZH`, `JA`, `KO`, `AR`, `TR` и др.) с сохранением встроенной `en-ru-uk`.
- **Живое GIF-демо в README:** сценарий записи подготовлен в [`docs/DEMO_GUIDE.md`](docs/DEMO_GUIDE.md).

---

## Похожие проекты

Другие открытые решения для локального голосового ввода (альтернативы Wispr Flow, Superwhisper и облачным сервисам) и базовые движки:

| Проект | Платформы | Особенность |
| :--- | :--- | :--- |
| **[Handy](https://github.com/cjpais/Handy)** | Windows, macOS, Linux | Популярное офлайн-приложение на Rust + Tauri |
| **[OpenWhispr](https://github.com/OpenWhispr/openwhispr)** | Windows, macOS, Linux | Локальные модели (Whisper / Parakeet) и опциональный облачный BYOK |
| **[Hex](https://github.com/anomalyco/hex)** | Windows, macOS, Linux | Локальная голосовая диктовка |
| **[FluidVoice](https://github.com/altic-dev/FluidVoice)** | macOS (бета Win/Linux/mobile) | Локальное STT с AI-очисткой текста |
| **[VoiceInk](https://github.com/Beingpax/VoiceInk)** | macOS | Нативная альтернатива Superwhisper и Wispr Flow |
| **[FreeFlow](https://github.com/zachlatta/freeflow)** | macOS | Быстрая бесплатная альтернатива Wispr Flow |
| **[Whisper Local](https://github.com/drajb/whisper-local)** | Windows, macOS | Офлайн Push-to-Talk диктовка на Whisper |
| **[Voxtype](https://github.com/peteonrails/voxtype)** | Linux (Wayland) | Push-to-Talk ввод для Wayland-композиторов |
| **[nerd-dictation](https://github.com/ideasman42/nerd-dictation)** | Linux | Минималистичная офлайн-диктовка на VOSK |
| **[Vibe](https://github.com/thewh1teagle/vibe)** | Windows, macOS, Linux | Офлайн-расшифровка аудио и видео |
| **[Buzz](https://github.com/chidiwilliams/buzz)** | Windows, macOS, Linux | Офлайн-расшифровка и перевод на базе Whisper |
| **[tinyasr](https://github.com/dkaraush/tinyasr)** | Движок | Лёгкая INT4-библиотека и модели, на которых работает Диктор |
| **[whisper.cpp](https://github.com/ggml-org/whisper.cpp)** | Движок | C/C++ порт OpenAI Whisper |

---

## Нейросеть и стек

| Компонент | Технология / Модель | Детали |
| :--- | :--- | :--- |
| **Язык и UI** | **Rust** + Win32/Direct2D (Windows) · AppKit via `objc2` (macOS) · GTK4 (Linux) | Без Electron, Node.js и Python |
| **ASR-движок** | **[`tinyasr`](https://github.com/dkaraush/tinyasr)** (`vendor/tinyasr/`, commit `074a3276`) | Чистый Rust, zero dependencies, SIMD на CPU, streaming + 2-pass `beam = 4` |
| **Модель** | **`en-ru-uk`** (`Zipformer2`, 63M параметров, `int4`) | ~31.9 MiB gzip; пунктуация и регистр; обучение на YODAS v3 (`CC BY 3.0`) |
| **VAD** | **Silero VAD** (`silero_vad.onnx.gz`) | Отсечение тишины и границы фраз |
| **Аудиозахват** | **WASAPI** + MMCSS `"Audio"` (Windows) · **CoreAudio** (macOS) · **ALSA** (Linux) via `cpal` | Отдельный поток 16 кГц и неблокирующий коллбэк |
| **Декодеры** | **Symphonia** + **`symphonia-opus`** | Чистый Rust, без FFmpeg |

**Оптимизация под слабое железо:**
1. **`AsrCpuProfile`:** `threads = (logical_cores - 1).clamp(1, 4)` — минимум одно ядро остаётся для ОС и звука; при `<= 4` логических ядрах включается `low_cpu = true` (финализация всегда с `beam = 4`).
2. **Без нагрузки на коллбэк:** фиксированный пул из `PACKETS = 512` буферов и приоритет MMCSS `"Audio"` на Windows.
3. **Устойчивость к `Xrun`:** `ErrorKind::Xrun` учитывается в диагностике без потери речи.
4. **Лёгкий профиль по умолчанию:** `Авто (RU + EN)` снижает нагрузку на декодер по сравнению с 3-язычным режимом.

---

## Локальная сборка из исходников

`vendor/tinyasr` и веса моделей (`assets/models/`) уже в репозитории. Платформенный код разделён через `#[cfg(target_os = ...)]`:

| Слой | Общее ядро | Windows (`x64`) | macOS (`Apple Silicon`) | Linux (`x86_64`) |
| :--- | :--- | :--- | :--- | :--- |
| **UI** | `src/ui/icon.rs`, `src/ui/mod.rs`, `src/ui/theme.rs` | `src/ui/windows/` | `src/ui/macos/` | `src/ui/linux/` |
| **Клавиши** | `src/hotkey/state.rs`, `binding.rs` | `src/hotkey/win32_hook.rs` | `src/hotkey/macos_tap.rs` | `src/hotkey/linux.rs` |
| **Адаптеры** | `src/asr/`, `src/audio/`, `src/storage/`, `src/app/` | Win32 в `clipboard/paste.rs`, `single_instance.rs`, `autostart.rs` | AppKit/CGEvent в `clipboard/paste.rs`, `single_instance.rs`, `autostart.rs` | `clipboard/paste/linux.rs`, GTK/Unix/XDG |
| **Сборка** | `Cargo.toml`, `build.rs` | `assets/dictor.*`, `assets/app.manifest`, `.cargo/config.toml` | `assets/macos/`, `scripts/build-macos-app.sh` | `packaging/linux/`, `scripts/build-linux.sh` |

### Windows 10/11 x64

Нужны Rust (MSVC) и Visual Studio Build Tools с Windows SDK:

```powershell
cargo check --all-targets --locked --offline
cargo clippy --no-deps --all-targets --locked --offline -- -D warnings
cargo test --release --locked --offline
cargo build --release --locked --offline
```

Результат: `target\release\dictor.exe` *(обновить веса из upstream: `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\fetch-models.ps1`)*.

### macOS (Apple Silicon)

Нужны Xcode Command Line Tools и Rust (`aarch64-apple-darwin`):

```bash
cargo clippy --no-deps --all-targets --locked -- -D warnings
cargo test --release --locked
bash scripts/build-macos-app.sh           # dist/Dictor.app
bash scripts/build-macos-app.sh --install # + /Applications/Dictor.app
bash scripts/build-macos-app.sh --package # + .zip и .dmg в dist/
```

<details>
<summary><b>Постоянная подпись локальных сборок <code>.app</code> (чтобы не сбрасывались права macOS)</b></summary>

Без Apple Developer ID сборки подписываются `ad-hoc` (`-`), из-за чего при обновлении меняется `CDHash` и сбрасывается *Accessibility*. Чтобы сохранять права при локальной сборке:
1. Создайте сертификат *Code Signing* в **Связка ключей** (или используйте `Developer ID Application`).
2. Задайте его при локальной упаковке через `scripts/build-macos-app.sh` (см. комментарии внутри скрипта). Релизы собираются локально без автоматических сборок на сервере.

</details>

### Linux x86_64 (`glibc 2.35+`, X11 и Wayland)

Нужны Rust (`stable`), `build-essential`, `pkg-config`, `libgtk-4-dev`, `libasound2-dev`, `libwayland-dev`, `dpkg-dev`, `file`, `binutils`, `libglib2.0-bin`, `gsettings-desktop-schemas` (для `AppImage` дополнительно `appimagetool`, `libgtk4-layer-shell.so.0` и лицензия через `LAYER_SHELL_LIB` / `LAYER_SHELL_LICENSE`):

```bash
cargo check --all-targets --locked
cargo clippy --no-deps --all-targets --locked -- -D warnings
cargo test --release --locked
bash scripts/build-linux.sh           # .tar.gz, .deb и .AppImage в dist/
```

На более новых дистрибутивах (Ubuntu 24.04) для локальной проверки есть `--allow-newer-glibc` (не для публикации) и `--optional-appimage`.

**Права на Linux и Wayland:**
- **X11:** `XInput2` и `XTest` работают сразу.
- **Wayland** (GNOME, KDE Plasma, Sway, Hyprland): опциональное правило `udev` с `TAG+="uaccess"` (`packaging/linux/70-dictor.rules`) выдаёт доступ только активной локальной сессии без группы `input` *(все процессы пользователя смогут читать нажатия и имитировать ввод)*:
  - включение: **«Включить доступ (uaccess)»** в Настройках, `sudo /usr/share/dictor/setup-input.sh install` или `./setup-input.sh install` из архива;
  - отзыв: **«Отозвать доступ»** или `sudo /usr/share/dictor/setup-input.sh remove` (может понадобиться повторный вход).
- На Wayland Диктор не посылает `Ctrl+V` — вставляйте вручную (или «Копировать последнюю фразу» в Настройках; при ручном копировании старый буфер не восстанавливается).
- Без активной сессии `systemd-logind` `evdev` не открывается; поддерживается портал GlobalShortcuts и команды `dictor --toggle`, `--start`, `--stop`, `--cancel`, `--settings`.
- Без AppIndicator (чистый Debian GNOME) автоматически открываются Настройки. В `.deb` указано `Recommends: gnome-shell-extension-appindicator, libgtk4-layer-shell0, pipewire-alsa | pulseaudio`.
- Данные: `$XDG_DATA_HOME/TinyASR Desktop/` (`~/.local/share/TinyASR Desktop/`); автозапуск: `$XDG_CONFIG_HOME/autostart/dictor.desktop` (для AppImage сохраняется `$APPIMAGE`).

Спецификации: [Импорт аудио](specs/dictor-next.md) · [Диктовка](specs/001-tinyasr-desktop/spec.md) · [Слабые ПК](specs/002-resilience-and-weak-cpu/spec.md) · [macOS](specs/003-macos-port/spec.md) · [Параллельный импорт](specs/004-concurrent-file-import/spec.md) · [Обновление и Accessibility macOS](specs/005-safe-update-and-accessibility/spec.md) · [Обновление в 1 клик](specs/006-one-click-updater/spec.md) · [Современный UI](specs/007-modern-minimal-ui/spec.md) · [Паритет UI macOS](specs/008-macos-ui-parity/spec.md) · [Linux](specs/011-linux-port/spec.md).

---

## Благодарность и участники

Спасибо **Дмитрию Караушу ([@dkaraush](https://github.com/dkaraush))**, **разработчикам Telegram** и **Павлу Дурову** за открытый движок **[TinyASR](https://github.com/dkaraush/tinyasr)** и открытые компактные модели ([`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)) — теперь они служат всем вместе с открытым исходным кодом.

- **[@dumatel42](https://github.com/dumatel42)** — нативный порт для macOS Apple Silicon (PR #1).
- **[@antonstu](https://github.com/antonstu)** — анализ падения `NSPasteboard.accessBehavior` на macOS 14.7.1 и проверки артефактов обновления ([Issue #3](https://github.com/sefga/dictor-tinyasr/issues/3)).

---

## Лицензирование

Проект распространяется под **[GNU General Public License v3.0 or later (`GPL-3.0-or-later`)](LICENSE)**, так как включает **[tinyasr](https://github.com/dkaraush/tinyasr)** (`GPL-3.0-or-later` на зафиксированном коммите `074a3276`).

| Компонент | Лицензия | Источник |
| :--- | :--- | :--- |
| **Dictor (`tinyasr-desktop`)** | `GPL-3.0-or-later` | [LICENSE](LICENSE), [NOTICE](NOTICE) |
| **tinyasr + `en-ru-uk.tzf.gz`** | `GPL-3.0-or-later` | [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) (`074a3276`), [`vendor/tinyasr/LICENSE`](vendor/tinyasr/LICENSE); обучение на [ESPnet YODAS v3](https://huggingface.co/datasets/espnet/yodas3) (`CC BY 3.0`) |
| **Silero VAD (`silero_vad.onnx.gz`)** | `MIT` | [snakers4/silero-vad](https://github.com/snakers4/silero-vad) |
| **Symphonia** и **`symphonia-opus`** | `MPL-2.0` | [pdeljanov/Symphonia](https://github.com/pdeljanov/Symphonia), [symphonia-opus](https://crates.io/crates/symphonia-opus) |
| **`cpal`**, **`windows-rs`**, **`objc2`**, **`crossbeam-channel`** и др. | `Apache-2.0`, `MIT`, `BSD-2/3-Clause`, `Unicode-3.0`, `Zlib`, `0BSD`, `Unlicense` | Полный список из `Cargo.lock`, уведомление `CC BY 3.0` (`matching.go`) и тексты лицензий — в [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) |
