(function () {
  "use strict";

  var RELEASES = {
    windows: {
      url: "https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/dictor.exe",
      ru: { btn: "Скачать для Windows (x64 · v0.3.2)", meta: "Единый портативный dictor.exe (37,3 МиБ) · Windows 10/11" },
      en: { btn: "Download for Windows (x64 · v0.3.2)", meta: "Single portable dictor.exe (37.3 MiB) · Windows 10/11" }
    },
    macos: {
      url: "https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg",
      ru: { btn: "Скачать для macOS (Apple Silicon · v0.3.0)", meta: "Образ Dictor-macos-arm64.dmg (35,8 МиБ) · есть preview v0.4.0-rc.1 с фиксом Issue #3" },
      en: { btn: "Download for macOS (Apple Silicon · v0.3.0)", meta: "Dictor-macos-arm64.dmg (35.8 MiB) · preview v0.4.0-rc.1 (Issue #3 fix) available" }
    },
    linux: {
      url: "https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1",
      ru: { btn: "Открыть Linux x86_64 preview (v0.4.0-rc.1)", meta: "Тестовая сборка (.deb и .tar.gz, glibc 2.39+)" },
      en: { btn: "Open Linux x86_64 preview (v0.4.0-rc.1)", meta: "Preview build (.deb and .tar.gz, glibc 2.39+)" }
    },
    android: {
      url: "https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3",
      ru: { btn: "Открыть Android preview (v0.1.0-rc.3)", meta: "Тестовый APK (arm64-v8a / armeabi-v7a)" },
      en: { btn: "Open Android preview (v0.1.0-rc.3)", meta: "Preview APK (arm64-v8a / armeabi-v7a)" }
    },
    unknown: {
      url: "https://github.com/sefga/dictor-tinyasr/releases",
      ru: { btn: "Выбрать сборку на GitHub Releases", meta: "Выберите подходящую ОС и архитектуру ниже" },
      en: { btn: "Choose a build on GitHub Releases", meta: "Pick your OS and architecture below" }
    }
  };

  var I18N = {
    ru: {
      title: "Dictor — локальная офлайн-диктовка на чистом Rust",
      nav_preview: "Интерфейс",
      nav_security: "Безопасность",
      nav_faq: "FAQ",
      nav_github: "GitHub",
      hero_eyebrow: "100% офлайн · Открытый код GPL-3.0 · 0 ГБ VRAM",
      hero_title: "Голос в текст в любом окне — локально и без подписок",
      hero_lead: "Бесплатная офлайн-замена Wispr Flow на чистом Rust. Один компактный файл (~37 МиБ) со встроенной моделью TinyASR (en-ru-uk) и Silero VAD — без Python, Electron, FFmpeg и видеокарты.",
      chip_win: "Windows x64 · v0.3.2",
      chip_mac: "macOS arm64 · v0.3.0",
      chip_mac_rc: "macOS preview · v0.4.0-rc.1",
      chip_linux: "Linux x86_64 preview · v0.4.0-rc.1",
      chip_android: "Android preview · v0.1.0-rc.3",
      try_wasm: "Попробовать движок TinyASR в браузере →",
      all_downloads: "Downloads / все релизы →",
      preview_title: "Как выглядит Диктор",
      preview_sub: "Скриншоты Windows v0.3.2. На macOS используется нативный AppKit, на Linux — GTK4.",
      shot_settings: "Настройки: горячая клавиша Ctrl + Win, режим, язык, микрофон с индикатором сигнала и обновления.",
      shot_file: "Импорт аудио: WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM — с прогрессом, отменой и сохранением в UTF-8 TXT.",
      shot_tray: "Системный трей: быстрый доступ к настройкам, импорту, последним 10 фразам и восстановлению записи.",
      features_title: "Почему Dictor",
      feat1_t: "Полная приватность",
      feat1_d: "Микрофон и распознавание работают строго на вашем CPU. Аудио, текст и телеметрия никогда не покидают устройство.",
      feat2_t: "Работает на слабых ПК",
      feat2_d: "0 ГБ VRAM, без Electron и Python. Один нативный бинарник (~37 МиБ) с адаптацией потоков под слабые процессоры.",
      feat3_t: "Вставка в любое окно",
      feat3_d: "Удержание или короткое нажатие горячей клавиши, живая мини-панель без потери фокуса и восстановление буфера обмена.",
      downloads_stats: "Смотреть актуальный счётчик Downloads и README на GitHub →",
      sec_title: "Прозрачность и проверка сборок",
      sec_lead: "Релизные файлы собираются из открытого кода под лицензией GPL-3.0-or-later. Перед запуском можно проверить контрольную сумму именно вашей версии.",
      vt_desc: "Относится только к указанному SHA-256 Windows v0.3.2 и не гарантирует абсолютную безопасность. Если отчёт ещё не в кэше, загрузите локальный dictor.exe вручную.",
      vt_link: "Открыть страницу SHA-256 в VirusTotal →",
      src_t: "Открытые исходники и политика",
      src_d: "Весь код, лицензии зависимостей и описание модели угроз открыты для аудита и самостоятельной сборки.",
      licenses_link: "Лицензии",
      faq_title: "Частые вопросы",
      faq1_q: "Почему Windows SmartScreen или macOS Gatekeeper показывает предупреждение?",
      faq1_a: "Проект бесплатный и распространяется без платного EV-сертификата Windows и платной нотаризации Apple (macOS-сборки подписаны ad-hoc). На Windows нажмите «Подробнее → Выполнить в любом случае». На macOS перетащите Dictor.app в /Applications, затем откройте «Системные настройки → Конфиденциальность и безопасность → Всё равно открыть» либо выполните в Терминале: xattr -dr com.apple.quarantine /Applications/Dictor.app.",
      faq2_q: "Куда программа ходит в сеть?",
      faq2_a: "Аудио и текст речи никуда не отправляются. Единственный сетевой запрос на Windows, macOS и Linux — отключаемая read-only проверка новых версий в GitHub Releases раз в 24 часа. На Android разрешения INTERNET нет вообще.",
      faq3_q: "Нужна ли видеокарта или постоянный интернет?",
      faq3_a: "Нет. Модель TinyASR (en-ru-uk) и Silero VAD уже встроены в исполняемый файл. Программа работает на обычном процессоре без GPU и без подключения к сети.",
      faq4_q: "Где хранятся настройки и записи?",
      faq4_a: "Рядом с исполняемым файлом ничего не создаётся. Данные лежат в системной папке профиля: %APPDATA%\\TinyASR Desktop (Windows), ~/Library/Application Support/TinyASR Desktop (macOS) и ~/.local/share/TinyASR Desktop (Linux).",
      footer_prefix: "На базе открытого движка",
      footer_mid: "(Telegram / @dkaraush) и",
      footer_license: "Лицензия GPL-3.0-or-later."
    },
    en: {
      title: "Dictor — Local Offline Speech-to-Text in Pure Rust",
      nav_preview: "Interface",
      nav_security: "Security",
      nav_faq: "FAQ",
      nav_github: "GitHub",
      hero_eyebrow: "100% offline · Open-source GPL-3.0 · 0 GB VRAM",
      hero_title: "Speech to text in any app — local, private, no subscription",
      hero_lead: "Free offline alternative to Wispr Flow built in pure Rust. A single compact binary (~37 MiB) bundling TinyASR (en-ru-uk) and Silero VAD — no Python, Electron, FFmpeg, or GPU required.",
      chip_win: "Windows x64 · v0.3.2",
      chip_mac: "macOS arm64 · v0.3.0",
      chip_mac_rc: "macOS preview · v0.4.0-rc.1",
      chip_linux: "Linux x86_64 preview · v0.4.0-rc.1",
      chip_android: "Android preview · v0.1.0-rc.3",
      try_wasm: "Try the TinyASR engine in your browser →",
      all_downloads: "Downloads / all releases →",
      preview_title: "Inside Dictor",
      preview_sub: "Windows v0.3.2 screenshots. Native AppKit on macOS and GTK4 on Linux.",
      shot_settings: "Settings: Ctrl + Win hotkey, trigger mode, language, microphone signal meter, and updater.",
      shot_file: "Audio transcription: WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM — with progress, cancel, and UTF-8 TXT export.",
      shot_tray: "System tray: quick access to settings, file import, last 10 phrases, and unfinished recording recovery.",
      features_title: "Why Dictor",
      feat1_t: "Private by design",
      feat1_d: "Microphone capture and recognition run strictly on your CPU. Audio, transcripts, and telemetry never leave your device.",
      feat2_t: "Low-end CPU friendly",
      feat2_d: "0 GB VRAM, no Electron or Python. One native binary (~37 MiB) with adaptive threading for modest CPUs.",
      feat3_t: "Paste into any window",
      feat3_d: "Hold or tap hotkey, non-activating live mini-panel, and clipboard preservation across layouts.",
      downloads_stats: "View live Downloads badge and README on GitHub →",
      sec_title: "Transparency & Build Verification",
      sec_lead: "Releases are built from open-source code under GPL-3.0-or-later. Verify the checksum for your exact version before running.",
      vt_desc: "Applies only to the specified Windows v0.3.2 SHA-256 and does not guarantee safety. If no cached scan exists, upload your local dictor.exe manually.",
      vt_link: "Open SHA-256 page on VirusTotal →",
      src_t: "Open source & security policy",
      src_d: "All source code, dependency licenses, and the threat model are public for inspection and local builds.",
      licenses_link: "Licenses",
      faq_title: "Frequently Asked Questions",
      faq1_q: "Why do Windows SmartScreen or macOS Gatekeeper warn on first launch?",
      faq1_a: "Dictor is free open-source software without a paid Windows EV certificate or Apple notarization (macOS builds are ad-hoc signed). On Windows click More info → Run anyway. On macOS drag Dictor.app to /Applications, then use System Settings → Privacy & Security → Open Anyway or run: xattr -dr com.apple.quarantine /Applications/Dictor.app.",
      faq2_q: "What network requests does Dictor make?",
      faq2_a: "Audio and transcripts are never sent anywhere. The only network call on Windows, macOS, and Linux is a toggleable read-only update check against GitHub Releases every 24 hours. Android has no INTERNET permission at all.",
      faq3_q: "Do I need a GPU or internet connection?",
      faq3_a: "No. TinyASR (en-ru-uk) and Silero VAD are bundled inside the binary and run fully offline on a standard CPU.",
      faq4_q: "Where are settings and recordings stored?",
      faq4_a: "Nothing is created next to the binary. Data lives in your OS profile directory: %APPDATA%\\TinyASR Desktop (Windows), ~/Library/Application Support/TinyASR Desktop (macOS), and ~/.local/share/TinyASR Desktop (Linux).",
      footer_prefix: "Powered by open-source",
      footer_mid: "(Telegram / @dkaraush) and",
      footer_license: "License GPL-3.0-or-later."
    }
  };

  function detectOs() {
    var ua = (navigator.userAgent || "").toLowerCase();
    var plat = ((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "").toLowerCase();
    var isWinArm = false;
    if (/arm64|aarch64|wow64.*arm/.test(ua)) {
      isWinArm = true;
    }

    // По контракту: Android проверять до Linux; iOS не считать macOS.
    if (/android/.test(ua)) return "android";
    if (/iphone|ipad|ipod/.test(ua) || (plat === "macintel" && navigator.maxTouchPoints > 1)) return "unknown";
    if (/win/.test(plat) || /windows/.test(ua)) {
      return isWinArm ? "unknown" : "windows";
    }
    if (/mac/.test(plat) || /macintosh|mac os x/.test(ua)) return "macos";
    if (/linux/.test(plat) || /linux/.test(ua)) {
      if (/x86_64|amd64|x64/.test(ua + " " + plat)) return "linux";
      return "unknown";
    }
    return "unknown";
  }

  function readStoredLang() {
    try {
      var val = window.localStorage.getItem("dictor_lang");
      if (val === "ru" || val === "en") return val;
    } catch (_) {
      // Игнорируем недоступное хранилище
    }
    return null;
  }

  function storeLang(lang) {
    try {
      window.localStorage.setItem("dictor_lang", lang);
    } catch (_) {
      // Игнорируем недоступное хранилище
    }
  }

  function initialLang() {
    var stored = readStoredLang();
    if (stored) return stored;
    var nav = (navigator.language || "").toLowerCase();
    if (nav.indexOf("ru") === 0) return "ru";
    if (nav.indexOf("en") === 0) return "en";
    return "ru";
  }

  var currentOs = detectOs();
  var currentLang = initialLang();

  function applyLang(lang) {
    currentLang = lang === "en" ? "en" : "ru";
    document.documentElement.lang = currentLang;
    document.title = I18N[currentLang].title;

    var nodes = document.querySelectorAll("[data-i18n]");
    for (var i = 0; i < nodes.length; i++) {
      var key = nodes[i].getAttribute("data-i18n");
      if (I18N[currentLang][key] !== undefined) {
        nodes[i].textContent = I18N[currentLang][key];
      }
    }

    var rel = RELEASES[currentOs] || RELEASES.unknown;
    var btn = document.getElementById("primary-btn");
    var btnText = document.getElementById("primary-btn-text");
    var meta = document.getElementById("primary-meta");
    if (btn && btnText && meta) {
      btn.setAttribute("href", rel.url);
      btnText.textContent = rel[currentLang].btn;
      meta.textContent = rel[currentLang].meta;
    }

    var chips = document.querySelectorAll(".platform-links .chip");
    for (var j = 0; j < chips.length; j++) {
      chips[j].classList.toggle("chip-active", chips[j].getAttribute("data-os") === currentOs);
    }

    var toggleLabel = currentLang === "ru" ? "EN" : "RU";
    var t1 = document.getElementById("lang-toggle");
    var t2 = document.getElementById("lang-toggle-footer");
    if (t1) t1.textContent = toggleLabel;
    if (t2) t2.textContent = toggleLabel;
  }

  function onToggle() {
    var next = currentLang === "ru" ? "en" : "ru";
    storeLang(next);
    applyLang(next);
  }

  var t1 = document.getElementById("lang-toggle");
  var t2 = document.getElementById("lang-toggle-footer");
  if (t1) t1.addEventListener("click", onToggle);
  if (t2) t2.addEventListener("click", onToggle);

  applyLang(currentLang);
})();
