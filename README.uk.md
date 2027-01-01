<div align="center">

<p>
  <a href="README.md">Русский</a> ·
  <a href="README.en.md">English</a> ·
  <strong>Українська</strong> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh-CN.md">中文</a>
</p>

# Dictor — локальна розшифровка мовлення та офлайн-диктування

**Безкоштовна офлайн-альтернатива Wispr Flow та хмарним сервісам диктування — на чистому Rust (`tinyasr`).**

<p>
  <a href="#стек"><img src="https://img.shields.io/badge/Made%20with-Rust-orange.svg" alt="Rust" /></a>
  <a href="#стек"><img src="https://img.shields.io/badge/Model-tinyasr%20(Zipformer2%20en--ru--uk)-blue.svg" alt="Engine: tinyasr" /></a>
  <a href="#стек"><img src="https://img.shields.io/badge/VAD-Silero%20VAD-green.svg" alt="VAD: Silero VAD" /></a>
  <a href="#завантаження-і-запуск"><img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%7C%20Linux%20x64-0078D6.svg" alt="Platforms" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?label=Release&amp;color=2563EB" alt="Latest Release" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases"><img src="https://img.shields.io/github/downloads/sefga/dictor-tinyasr/total?label=Downloads&amp;color=0D9488" alt="Total Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-brightgreen.svg" alt="License" /></a>
</p>

<p>
  Натисніть гарячу клавішу, говоріть — текст з’явиться у <strong>будь-якому вікні</strong>. <strong>Повністю офлайн</strong>, без підписок, хмари, Python, Electron, FFmpeg та відеокарти (<strong>0 ГБ VRAM</strong>).
  <br />
  Один бінарний файл (~37 МіБ) із вбудованою моделлю <a href="https://github.com/dkaraush/tinyasr"><strong>tinyasr</strong></a> (<code>en-ru-uk</code>, Zipformer2) та <strong>Silero VAD</strong>.
</p>

<p>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe"><img src="assets/badges/download-windows.svg" alt="Завантажити для Windows — dictor.exe (x64)" height="68" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg"><img src="assets/badges/download-macos.svg" alt="Завантажити для Mac — Dictor-macos-arm64.dmg (Apple Silicon)" height="68" /></a>
  <br />
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3"><img src="https://img.shields.io/badge/Android-Тестовий_APK-3DDC84?style=for-the-badge&amp;logo=android&amp;logoColor=white" alt="Android APK" height="40" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1"><img src="https://img.shields.io/badge/Linux-Тестова_збірка-FCC624?style=for-the-badge&amp;logo=linux&amp;logoColor=111827" alt="Linux build" height="40" /></a>
</p>

<p>
  <a href="https://sefga.github.io/dictor-tinyasr/"><strong>Сайт проєкту</strong></a> ·
  <a href="https://dkaraush.github.io/tinyasr/web/"><strong>Живе WASM-демо TinyASR</strong></a> ·
  <a href="https://github.com/sefga/dictor-tinyasr/discussions">Обговорення</a>
</p>

</div>

> **Тестові збірки:** [Android (`android-v0.1.0-rc.3`)](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3) ([android/README.md](android/README.md)) · [Linux x86_64 (`linux-v0.4.0-rc.1`)](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1) (`.deb`, `.tar.gz`, `glibc 2.39+`; ручний `Ctrl+V` на Wayland; жива перевірка на Linux-ПК ще не проводилась).

---

## Інтерфейс

> Знімки зроблені на **Windows у версії `v0.3.2`** (російськомовний інтерфейс). На macOS (AppKit) та Linux (GTK4) використовуються нативні вікна системи.

<table align="center">
  <thead>
    <tr>
      <th align="center">Налаштування та диктування</th>
      <th align="center">Розпізнавання аудіофайлів</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="top">
        <a href="assets/dictor-settings.png"><img src="assets/dictor-settings.png" width="300" alt="Налаштування Диктора на Windows v0.3.2" /></a>
        <br /><br />
        <sub>Гаряча клавіша, режим, мова (<code>Авто</code> / <code>RU</code> / <code>EN</code>), мікрофон і перевірка сигналу, живий текст, звукові сигнали, автозапуск, оновлення.</sub>
      </td>
      <td align="center" valign="top">
        <a href="assets/dictor-file.png"><img src="assets/dictor-file.png" width="458" alt="Розпізнавання аудіофайлів на Windows v0.3.2" /></a>
        <br /><br />
        <sub>Перетягніть або виберіть файл (<code>WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM</code> тощо), відстежуйте прогрес, копіюйте або зберігайте в UTF-8 <code>.txt</code>.</sub>
      </td>
    </tr>
    <tr>
      <th colspan="2" align="center">Меню в системному треї</th>
    </tr>
    <tr>
      <td colspan="2" align="center" valign="top">
        <a href="assets/dictor-tray.png"><img src="assets/dictor-tray.png" width="358" alt="Меню у треї Windows v0.3.2" /></a>
        <br /><br />
        <sub>Налаштування · Розпізнати аудіофайл · Останні фрази (до 10) · Папка записів · Відновити незавершений запис · Пауза · Вихід.</sub>
      </td>
    </tr>
  </tbody>
</table>

---

## Можливості

- **100% офлайн-альтернатива Wispr Flow:** працює локально на CPU без підписок, акаунта, телеметрії та GPU.
- **Гібридна гаряча клавіша:** `Ctrl + Win` (Windows), `⌥ + ⌘` (macOS), `Ctrl + Super` (Linux); режими «Гібрид» (утримання або вільні руки до 15 хв), «Утримання», «Перемикання»; `Esc` — скасування.
- **Будь-яке вікно та буфер обміну:** плаваюча міні-панель без перехоплення фокусу; вставка `Ctrl+V` / `Cmd+V` зі збереженням і відновленням буфера (на Wayland — вручну).
- **Моделі та пунктуація:** вбудована модель `en-ru-uk` (`Zipformer2`, 63M, `int4`) автоматично ставить пунктуацію та великі літери; в інтерфейсі вибір `Авто (RU + EN)`, `RU`, `EN` *(українська входить у ваги моделі, окремий перемикач у UI наразі не виведений)*.
- **Офлайн-розпізнавання файлів:** паралельно з диктуванням (`tinyasr-import`), формати `MP3, Opus, M4A, WAV, FLAC, AAC, OGG, AIFF, CAF, MP4, WebM, MKV`.
- **Захист даних і слабкі ПК:** резервний 16 кГц WAV і `draft.json`, `app.log` без тексту мовлення; резервується 1 ядро CPU, `low_cpu` при `<= 4` ядрах.
- **Оновлення в 1 клік:** тиха перевірка GitHub раз на 24 год (вимикається), `SHA256SUMS.txt` та `.bak`-відкат.

---

## Завантаження і запуск

- **Windows 10/11 x64:** [`dictor.exe`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe) (або [`dist/dictor.exe`](dist/dictor.exe)) — запускається без встановлення; дані у `%APPDATA%\TinyASR Desktop`.
- **macOS (Apple Silicon):** [`Dictor-macos-arm64.dmg`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.dmg) / [`ZIP`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.zip). Через `ad-hoc` підпис при першому запуску використайте **Системні параметри → Приватність і безпека → Відкрити все одно** або:
  ```bash
  xattr -dr com.apple.quarantine /Applications/Dictor.app
  ```
  Надайте дозволи **Мікрофон** та **Спеціальні можливості** (*Accessibility*).
- **Linux x86_64:** перевірте [`SHA256SUMS.txt`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/SHA256SUMS.txt); подробиці щодо `.deb`, `AppImage`, `.tar.gz` та прав `uaccess` на Wayland — у [російській](README.md#скачать-и-запустить) або [англійській](README.en.md#download--run) версіях.

---

## Схожі проєкти

| Проєкт | Платформи | Призначення |
| :--- | :--- | :--- |
| **[Handy](https://github.com/cjpais/Handy)** | Windows, macOS, Linux | Популярний Rust + Tauri офлайн-інструмент диктування |
| **[OpenWhispr](https://github.com/OpenWhispr/openwhispr)** | Windows, macOS, Linux | Локальні моделі (Whisper / Parakeet) і BYOK |
| **[Hex](https://github.com/anomalyco/hex)** | Windows, macOS, Linux | Локальна голосова диктовка |
| **[FluidVoice](https://github.com/altic-dev/FluidVoice)** | macOS (бета Win/Linux/mobile) | Локальне STT з AI-очищенням |
| **[VoiceInk](https://github.com/Beingpax/VoiceInk)** | macOS | Нативна альтернатива Superwhisper та Wispr Flow |
| **[FreeFlow](https://github.com/zachlatta/freeflow)** | macOS | Швидка альтернатива Wispr Flow |
| **[Whisper Local](https://github.com/drajb/whisper-local)** | Windows, macOS | Офлайн Push-to-Talk на Whisper |
| **[Voxtype](https://github.com/peteonrails/voxtype)** | Linux (Wayland) | Push-to-Talk для Wayland |
| **[nerd-dictation](https://github.com/ideasman42/nerd-dictation)** | Linux | Мінімалістична диктовка на VOSK |
| **[Vibe](https://github.com/thewh1teagle/vibe)** / **[Buzz](https://github.com/chidiwilliams/buzz)** | Windows, macOS, Linux | Офлайн-розшифрування файлів |
| **[tinyasr](https://github.com/dkaraush/tinyasr)** | Рушій | Легка INT4-бібліотека в основі Диктора |

---

## Стек

**Rust** (Win32/Direct2D · AppKit · GTK4) · [`tinyasr`](https://github.com/dkaraush/tinyasr) (`en-ru-uk`, Zipformer2, `int4`) · **Silero VAD** · `cpal` (WASAPI / CoreAudio / ALSA) · **Symphonia** + `symphonia-opus`. Повні інструкції зі збірки: [README.md](README.md#локальная-сборка-из-исходников) · [README.en.md](README.en.md#build-from-source).

## Подяка, учасники та ліцензія

Дякуємо **Дмитру Караушу ([@dkaraush](https://github.com/dkaraush))**, **розробникам Telegram** і **Павлу Дурову** за відкритий рушій **[TinyASR](https://github.com/dkaraush/tinyasr)** та відкриті моделі ([`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)) — тепер вони служать усім у відкритому коді.

Учасники: **[@dumatel42](https://github.com/dumatel42)** (порт macOS, PR #1), **[@antonstu](https://github.com/antonstu)** (діагностика macOS 14.7.1, [Issue #3](https://github.com/sefga/dictor-tinyasr/issues/3)). Ліцензія: **[GPL-3.0-or-later](LICENSE)** ([NOTICE](NOTICE), [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)).
