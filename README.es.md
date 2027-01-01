<div align="center">

<p>
  <a href="README.md">Русский</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.uk.md">Українська</a> ·
  <strong>Español</strong> ·
  <a href="README.zh-CN.md">中文</a>
</p>

# Dictor — transcripción y dictado de voz local sin conexión

**Alternativa gratuita, abierta y 100% sin conexión a Wispr Flow y otros servicios de dictado en la nube — hecha en Rust (`tinyasr`).**

<p>
  <a href="#arquitectura-y-compilación"><img src="https://img.shields.io/badge/Made%20with-Rust-orange.svg" alt="Rust" /></a>
  <a href="#arquitectura-y-compilación"><img src="https://img.shields.io/badge/Model-tinyasr%20(Zipformer2%20en--ru--uk)-blue.svg" alt="Engine: tinyasr" /></a>
  <a href="#arquitectura-y-compilación"><img src="https://img.shields.io/badge/VAD-Silero%20VAD-green.svg" alt="VAD: Silero VAD" /></a>
  <a href="#descarga-y-uso"><img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%7C%20Linux%20x64-0078D6.svg" alt="Platforms" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?label=Release&amp;color=2563EB" alt="Latest Release" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases"><img src="https://img.shields.io/github/downloads/sefga/dictor-tinyasr/total?label=Downloads&amp;color=0D9488" alt="Total Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-brightgreen.svg" alt="License" /></a>
</p>

<p>
  Pulsa un atajo, habla y el texto se pega en <strong>cualquier aplicación</strong> — <strong>sin conexión</strong>, sin suscripciones, sin cuenta, sin Python, sin Electron, sin FFmpeg y con <strong>0 GB VRAM</strong>.
  <br />
  <em>Nota sobre idiomas:</em> el modelo integrado (<code>en-ru-uk</code>) actualmente reconoce <strong>inglés, ruso y ucraniano</strong> (la interfaz ofrece <code>Auto (RU + EN)</code>, <code>RU</code> y <code>EN</code>).
</p>

<p>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe"><img src="assets/badges/download-windows.svg" alt="Descargar para Windows — dictor.exe (x64)" height="68" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg"><img src="assets/badges/download-macos.svg" alt="Descargar para Mac — Dictor-macos-arm64.dmg (Apple Silicon)" height="68" /></a>
  <br />
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3"><img src="https://img.shields.io/badge/Android-APK_de_prueba-3DDC84?style=for-the-badge&amp;logo=android&amp;logoColor=white" alt="Android APK" height="40" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1"><img src="https://img.shields.io/badge/Linux-Compilación_de_prueba-FCC624?style=for-the-badge&amp;logo=linux&amp;logoColor=111827" alt="Linux build" height="40" /></a>
</p>

<p>
  <a href="https://sefga.github.io/dictor-tinyasr/"><strong>Página web</strong></a> ·
  <a href="https://dkaraush.github.io/tinyasr/web/"><strong>Demo WASM en vivo (TinyASR)</strong></a> ·
  <a href="https://github.com/sefga/dictor-tinyasr/discussions">Discussions</a>
</p>

</div>

---

## Capturas

> Capturas tomadas en **Windows (`v0.3.2`)**; la interfaz visible está en ruso. macOS (`AppKit`) y Linux (`GTK4`) utilizan ventanas nativas del sistema.

<table align="center">
  <thead>
    <tr>
      <th align="center">Ajustes y dictado</th>
      <th align="center">Transcripción de archivos</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="top">
        <a href="assets/dictor-settings.png"><img src="assets/dictor-settings.png" width="300" alt="Ventana de ajustes de Dictor en Windows v0.3.2" /></a>
        <br /><br />
        <sub>Atajo (<code>Ctrl + Win</code>), modo (Híbrido / Mantener / Alternar), idioma, micrófono y prueba de señal, texto en vivo, sonidos, inicio automático y actualizaciones.</sub>
      </td>
      <td align="center" valign="top">
        <a href="assets/dictor-file.png"><img src="assets/dictor-file.png" width="458" alt="Ventana de transcripción de archivos en Windows v0.3.2" /></a>
        <br /><br />
        <sub>Arrastra o elige archivos (<code>WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM</code>, etc.), sigue el progreso y guarda en UTF-8 <code>.txt</code>.</sub>
      </td>
    </tr>
    <tr>
      <th colspan="2" align="center">Menú en la bandeja del sistema</th>
    </tr>
    <tr>
      <td colspan="2" align="center" valign="top">
        <a href="assets/dictor-tray.png"><img src="assets/dictor-tray.png" width="358" alt="Menú en la bandeja de Windows v0.3.2" /></a>
        <br /><br />
        <sub>Ajustes · Transcribir archivo · Frases recientes (hasta 10) · Carpeta de grabaciones · Recuperar última grabación · Pausar atajo · Salir.</sub>
      </td>
    </tr>
  </tbody>
</table>

---

## Características principales

- **Reemplazo local de Wispr Flow:** todo se procesa en tu CPU (~37 MiB en un solo binario), sin nube ni telemetría.
- **Atajo híbrido:** `Ctrl + Win` (Windows), `⌥ + ⌘` (macOS), `Ctrl + Super` (Linux); mantener (Push-to-Talk), toque corto (manos libres hasta 15 min) o alternar; `Esc` cancela.
- **Pega en cualquier app:** panel flotante sin robar foco; `Ctrl+V` / `Cmd+V` guardando y restaurando el portapapeles *(en Wayland el pegado es manual)*.
- **Archivos en paralelo:** `MP3, Opus, M4A, WAV, FLAC, AAC, OGG, AIFF, CAF, MP4, WebM, MKV` en un hilo de baja prioridad que no bloquea el dictado.
- **Seguro en PCs modestos:** copia WAV continua para recuperación ante fallos, historial de 10 frases, `app.log` sin texto ni audio, reserva 1 núcleo de CPU y activa `low_cpu` con `<= 4` núcleos.

---

## Descarga y uso

- **Windows 10/11 x64:** [`dictor.exe`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe) (portable, datos en `%APPDATA%\TinyASR Desktop`).
- **macOS (Apple Silicon):** [`Dictor-macos-arm64.dmg`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.dmg) / [`ZIP`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.zip). Con firma `ad-hoc`, abre desde **Ajustes del Sistema → Privacidad y seguridad → Abrir de todos modos** o ejecuta `xattr -dr com.apple.quarantine /Applications/Dictor.app`.
- **Linux x86_64 (vista previa):** [`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1) (`glibc 2.39+`; sin pruebas aún en hardware Linux real).
- **Android (vista previa):** [`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3) — [android/README.md](android/README.md).

---

## Proyectos relacionados

Alternativas abiertas de dictado local y motores STT:
**[Handy](https://github.com/cjpais/Handy)** · **[OpenWhispr](https://github.com/OpenWhispr/openwhispr)** · **[Hex](https://github.com/anomalyco/hex)** · **[FluidVoice](https://github.com/altic-dev/FluidVoice)** · **[VoiceInk](https://github.com/Beingpax/VoiceInk)** · **[FreeFlow](https://github.com/zachlatta/freeflow)** · **[Whisper Local](https://github.com/drajb/whisper-local)** · **[Voxtype](https://github.com/peteonrails/voxtype)** · **[nerd-dictation](https://github.com/ideasman42/nerd-dictation)** · **[Vibe](https://github.com/thewh1teagle/vibe)** · **[Buzz](https://github.com/chidiwilliams/buzz)** · **[tinyasr](https://github.com/dkaraush/tinyasr)** · **[whisper.cpp](https://github.com/ggml-org/whisper.cpp)**.

---

## Arquitectura y compilación

**Rust** (Win32/Direct2D · AppKit · GTK4) + [`tinyasr`](https://github.com/dkaraush/tinyasr) (`Zipformer2`, `en-ru-uk`, 63M, `int4`) + **Silero VAD** + `cpal` + **Symphonia**. Guía completa de compilación, firma macOS y permisos Wayland: [README.en.md](README.en.md#build-from-source).

## Agradecimientos y licencia

Gracias a **Dmytro Karaush ([@dkaraush](https://github.com/dkaraush))**, a los **desarrolladores de Telegram** y a **Pavel Durov** por liberar **[TinyASR](https://github.com/dkaraush/tinyasr)** y sus modelos abiertos ([`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)): ahora están al servicio de todos en código abierto.

**Licencia:** [GPL-3.0-or-later](LICENSE) · [NOTICE](NOTICE) · [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
