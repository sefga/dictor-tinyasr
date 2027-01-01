<div align="center">

<p>
  <a href="README.md">Русский</a> ·
  <strong>English</strong> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.zh-CN.md">中文</a>
</p>

# Dictor — Local Speech-to-Text & Offline Voice Dictation

**Free, offline, open-source alternative to Wispr Flow and cloud dictation services — built in pure Rust (`tinyasr`).**

<p>
  <a href="#tech-stack--weak-cpu-design"><img src="https://img.shields.io/badge/Made%20with-Rust-orange.svg" alt="Rust" /></a>
  <a href="#tech-stack--weak-cpu-design"><img src="https://img.shields.io/badge/Model-tinyasr%20(Zipformer2%20en--ru--uk)-blue.svg" alt="Engine: tinyasr" /></a>
  <a href="#tech-stack--weak-cpu-design"><img src="https://img.shields.io/badge/VAD-Silero%20VAD-green.svg" alt="VAD: Silero VAD" /></a>
  <a href="#download--run"><img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%7C%20Linux%20x64-0078D6.svg" alt="Platform: Windows x64 | macOS | Linux x64" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?label=Release&amp;color=2563EB" alt="Latest Release" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases"><img src="https://img.shields.io/github/downloads/sefga/dictor-tinyasr/total?label=Downloads&amp;color=0D9488" alt="Total Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-brightgreen.svg" alt="License: GPL-3.0-or-later" /></a>
</p>

<p>
  Press a hotkey, speak, and text is pasted into <strong>any app</strong> — <strong>100% offline</strong>, no subscription, no account, no Python, no Electron, no FFmpeg, and <strong>0 GB VRAM</strong>.
  <br />
  A single ~37 MiB native binary (<a href="dist/dictor.exe"><code>dictor.exe</code></a> on Windows, <code>Dictor.app</code> on macOS) powered by open-source <a href="https://github.com/dkaraush/tinyasr"><strong>TinyASR</strong></a> (<code>en-ru-uk</code>, Zipformer2) models released by Telegram and <strong>Silero VAD</strong>.
</p>

<p>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe"><img src="assets/badges/download-windows.svg" alt="Download for Windows — dictor.exe (x64)" height="68" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg"><img src="assets/badges/download-macos.svg" alt="Download for Mac — Dictor-macos-arm64.dmg (Apple Silicon)" height="68" /></a>
  <br />
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3"><img src="https://img.shields.io/badge/Android-Preview_APK-3DDC84?style=for-the-badge&amp;logo=android&amp;logoColor=white" alt="Download Android preview APK" height="40" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1"><img src="https://img.shields.io/badge/Linux-Preview_Build-FCC624?style=for-the-badge&amp;logo=linux&amp;logoColor=111827" alt="Download Linux x86_64 preview build" height="40" /></a>
  <br />
  <sub>
    Windows (`latest`): <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?display_name=tag&amp;label=latest&amp;color=2563EB" alt="Latest release" valign="middle" /></a> ·
    Mac: <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/v0.3.0"><code>v0.3.0</code></a> (<a href="https://github.com/sefga/dictor-tinyasr/releases/tag/macos-v0.4.0-rc.1">preview <code>v0.4.0-rc.1</code></a>) ·
    Repo binary: <a href="dist/dictor.exe"><code>dist/dictor.exe</code></a> ·
    <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt"><code>SHA256SUMS.txt</code></a>
  </sub>
</p>

<p>
  <a href="https://sefga.github.io/dictor-tinyasr/"><strong>Landing Page</strong></a> ·
  <a href="https://dkaraush.github.io/tinyasr/web/"><strong>Live TinyASR WASM Demo</strong></a> ·
  <a href="https://github.com/sefga/dictor-tinyasr/discussions">Discussions</a> ·
  <a href="#privacy-network--security-faq">Security / FAQ</a>
</p>

<p>
  <a href="#screenshots">Screenshots</a> ·
  <a href="#features">Features</a> ·
  <a href="#download--run">Download</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#related-projects">Related Projects</a> ·
  <a href="#tech-stack--weak-cpu-design">Stack</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#license">License</a>
</p>

</div>

> **Preview builds:**
> - **Android** ([`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3)) — test APK by phone architecture; floating-button recording and other features need on-device testing. See [android/README.md](android/README.md).
> - **Linux x86_64** ([`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1)) — `.deb` and `.tar.gz` (`glibc 2.39+`, Ubuntu 24.04+ / recent Fedora & Arch; manual `Ctrl+V` on Wayland). Not yet live-tested on a real Linux PC — please report issues.

---

## Screenshots

> Captured on **Windows (`v0.3.2`)**; UI labels in the screenshots are in Russian. macOS (`AppKit`) and Linux (`GTK4`) use native system windows.

<table align="center">
  <thead>
    <tr>
      <th align="center">Settings &amp; Dictation</th>
      <th align="center">Audio File Transcription</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="top">
        <a href="assets/dictor-settings.png"><img src="assets/dictor-settings.png" width="300" alt="Dictor settings window on Windows v0.3.2: hotkey, trigger mode, language selector, microphone level check, live text overlay, sound cues, autostart, and updater" /></a>
        <br /><br />
        <sub>
          Hotkey (<code>Ctrl + Win</code>), trigger mode (Hybrid / Hold / Toggle), language (<code>Auto</code> / <code>RU</code> / <code>EN</code>), microphone test, live text, sound cues, autostart, and updates.
        </sub>
      </td>
      <td align="center" valign="top">
        <a href="assets/dictor-file.png"><img src="assets/dictor-file.png" width="458" alt="Dictor file transcription window on Windows v0.3.2: drag-and-drop audio area, language selector, progress bar, transcript view, Copy and Save TXT buttons" /></a>
        <br /><br />
        <sub>
          Drag and drop or browse audio files (<code>WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM</code>, etc.), pick language, track progress/cancel, copy or save UTF-8 <code>.txt</code>.
        </sub>
      </td>
    </tr>
    <tr>
      <th colspan="2" align="center">System Tray Menu</th>
    </tr>
    <tr>
      <td colspan="2" align="center" valign="top">
        <a href="assets/dictor-tray.png"><img src="assets/dictor-tray.png" width="358" alt="Dictor system tray menu on Windows v0.3.2: Settings, Transcribe audio file, Recent phrases, Open recordings folder, Recover last unfinished recording, Pause hotkey, Exit" /></a>
        <br /><br />
        <sub>
          Quick actions: Settings · Transcribe audio file · Recent phrases (copy, up to 10) · Open recordings folder · Recover last unfinished recording · Pause hotkey · Exit.
        </sub>
      </td>
    </tr>
  </tbody>
</table>

During dictation, a compact non-activating floating mini-panel displays the mic level and optional live transcript over the active window.

---

## Features

| Feature | Details |
| :--- | :--- |
| **Offline Wispr Flow alternative** | Runs 100% locally on CPU — no cloud APIs, no subscriptions, no telemetry, no GPU required. |
| **Hybrid hotkey** | Defaults: `Ctrl + Win` (Windows), `⌥ + ⌘` (macOS), `Ctrl + Super` (Linux). **Hybrid** (hold for Push-to-Talk, tap for hands-free up to 15 min), **Hold**, or **Toggle**; `Esc` cancels. Suppresses Start menu on Windows; uses `CGEventTap` on macOS, `XInput2` / optional `uaccess` (`evdev`/`uinput`) / CLI on Linux. |
| **Languages & punctuation** | `Auto (RU + EN)` (default, lower CPU load), `RU`, or `EN`. The bundled `en-ru-uk` Zipformer2 model handles punctuation and capitalization; Silero VAD trims silence. |
| **Works in any app** | Non-activating floating bar (`WS_EX_NOACTIVATE` / `NSWindowStyleMaskNonactivatingPanel`, optional `gtk4-layer-shell` on Linux). Layout-independent `Ctrl+V` / `Cmd+V` paste with clipboard backup & restore (text, images, files, HTML/RTF; `org.nspasteboard.TransientType` on macOS; manual `Ctrl+V` on Wayland). |
| **Parallel file transcription** | Drag-and-drop offline import (`MP3, Opus, M4A (AAC-LC/ALAC), WAV, FLAC, AAC, Ogg Vorbis, AIFF, CAF, MP4, WebM, MKV`; AMR/WMA unsupported). Runs on a low-priority `tinyasr-import` thread sharing `Arc<Models>` so live dictation (`tinyasr-dictation`) stays responsive. Source files are read-only; output copies or saves as UTF-8 `.txt`. |
| **Crash-safe & private** | Continuous 16 kHz WAV backup (`Recordings/`) with periodic header checkpoints for recovery, startup `draft.json` recovery, last 10 phrases in tray, and rotated `app.log` strictly without speech text or audio. |
| **One-click updates** | Silent read-only GitHub check every 24h (toggleable), verifies platform asset presence and `SHA256SUMS.txt`, waits for active dictation/import to finish, then swaps the binary atomically with `.bak` rollback. |

---

## Download & Run

- **Windows 10/11 x64 (`v0.3.2`):** [`dictor.exe`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/dictor.exe) · repo mirror: [`dist/dictor.exe`](dist/dictor.exe) · [`SHA256SUMS.txt`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt)
- **macOS (Apple Silicon, `v0.3.0`):** [`Dictor-macos-arm64.dmg`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg) · [`Dictor-macos-arm64.zip`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.zip) · preview with Issue #3 fix: [`macos-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/macos-v0.4.0-rc.1)
- **Linux x86_64 (preview):** [`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1) (`.deb`, `.tar.gz`, `glibc 2.39+`; build `glibc 2.35+` / `AppImage` with `bash scripts/build-linux.sh`)
- **Android (preview):** [`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3) — see [android/README.md](android/README.md)
- **All releases & checksums:** [GitHub Releases](https://github.com/sefga/dictor-tinyasr/releases) · [Landing Page](https://sefga.github.io/dictor-tinyasr/)

**Quick start:**
- **Windows:** No installer needed — run `dictor.exe`, focus any text field, press **`Ctrl + Win`**, and speak. Data lives in `%APPDATA%\TinyASR Desktop`.
- **macOS:** Drag `Dictor.app` from `.dmg` into `/Applications`. Because free release builds are `ad-hoc` signed (not notarized), Gatekeeper blocks the first launch *(on macOS 15+, right-click → Open is gone)* — see `Как открыть на Mac.txt` inside the `.dmg`:
  1. **Via System Settings:** try opening `Dictor.app` → click **Done / OK** → **System Settings → Privacy & Security → Open Anyway**.
  2. **Via Terminal:**
     ```bash
     xattr -dr com.apple.quarantine /Applications/Dictor.app
     ```
  Grant **Microphone** and **Accessibility** permissions. Data lives in `~/Library/Application Support/TinyASR Desktop`.
- **Linux (`0.4.0`):** Verify with `sha256sum --ignore-missing -c SHA256SUMS.txt`, then use one package:
  - Debian/Ubuntu: `sudo apt install ./dictor_0.4.0_amd64.deb` then `dictor --settings` (without sudo).
  - AppImage: `chmod +x Dictor-linux-x86_64.AppImage && ./Dictor-linux-x86_64.AppImage --settings` (without FUSE: `APPIMAGE_EXTRACT_AND_RUN=1 ./Dictor-linux-x86_64.AppImage --settings`).
  - Tarball: `tar -xzf Dictor-linux-x86_64.tar.gz && ./Dictor-linux-x86_64/dictor --settings` (requires GTK 4.6+ and ALSA; PipeWire/PulseAudio ALSA plugin for modern desktops).

No config or database is created next to the executable.

---

## Privacy, Network & Security (FAQ)

- **What network requests does Dictor make?**
  Audio, transcripts, keystrokes, and telemetry are **never sent** anywhere. The only network request on Windows, macOS, and Linux is a toggleable read-only update check against GitHub Releases every 24 hours. Android does not even declare the `INTERNET` permission.
- **Verifying `dictor.exe` (`v0.3.2`) & checksums:**
  - SHA-256 of `dictor.exe` (`v0.3.2`): `f491642b7875162c86d8667fdf95862b34778f17e58c81545813f44fad282ce1` ([`SHA256SUMS.txt`](https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.2/SHA256SUMS.txt))
  - [VirusTotal page for `v0.3.2` SHA-256](https://www.virustotal.com/gui/file/f491642b7875162c86d8667fdf95862b34778f17e58c81545813f44fad282ce1) — *applies only to this exact Windows `v0.3.2` hash and does not guarantee absolute safety. If no cached scan exists, upload your local `dictor.exe` manually.*
  - Security policy & private vulnerability reporting: [`SECURITY.md`](SECURITY.md).
- **Why do Windows SmartScreen and macOS Gatekeeper warn?**
  Dictor is free open-source software without a paid Windows EV certificate or Apple notarization (`ad-hoc` signed). On Windows click **More info → Run anyway**; on macOS follow the steps above (**Privacy & Security → Open Anyway** or `xattr -dr com.apple.quarantine /Applications/Dictor.app`).
- **How can I audit the binary?**
  All source code is open under `GPL-3.0-or-later`, model weights live in `assets/models/`, and every build is reproducible locally (see below).

---

## Roadmap

- **Stable `0.4.0` releases for macOS & Linux:** live verification of `macos-v0.4.0-rc.1` and `linux-v0.4.0-rc.1`.
- **`0.5` — multilingual packs & helpers:** bundled `tinylid` (language ID) and `tinypar` (paragraph splitting) plus optional download and offline import of `tinyasr` language packs (`ES`, `DE`, `FR`, `ZH`, `JA`, `KO`, `AR`, `TR`, etc.) while keeping `en-ru-uk` built in.
- **Short GIF demo:** recording guide prepared in [`docs/DEMO_GUIDE.md`](docs/DEMO_GUIDE.md).

---

## Related Projects

Other open-source, local-first alternatives to cloud dictation services (Wispr Flow, Superwhisper, etc.) and core speech engines:

| Project | Platforms | Focus |
| :--- | :--- | :--- |
| **[Handy](https://github.com/cjpais/Handy)** | Windows, macOS, Linux | Popular Rust + Tauri offline speech-to-text app |
| **[OpenWhispr](https://github.com/OpenWhispr/openwhispr)** | Windows, macOS, Linux | Local (Whisper / Parakeet) & optional BYOK cloud dictation |
| **[Hex](https://github.com/anomalyco/hex)** | Windows, macOS, Linux | Local voice dictation across desktop OSes |
| **[FluidVoice](https://github.com/altic-dev/FluidVoice)** | macOS (Win/Linux/mobile beta) | On-device STT with local AI text cleanup |
| **[VoiceInk](https://github.com/Beingpax/VoiceInk)** | macOS | Native alternative to Superwhisper & Wispr Flow |
| **[FreeFlow](https://github.com/zachlatta/freeflow)** | macOS | Fast, free Wispr Flow alternative |
| **[Whisper Local](https://github.com/drajb/whisper-local)** | Windows, macOS | Offline push-to-talk Whisper dictation |
| **[Voxtype](https://github.com/peteonrails/voxtype)** | Linux (Wayland) | Push-to-talk voice-to-text for Wayland compositors |
| **[nerd-dictation](https://github.com/ideasman42/nerd-dictation)** | Linux | Simple, hackable offline dictation using VOSK |
| **[Vibe](https://github.com/thewh1teagle/vibe)** | Windows, macOS, Linux | Offline audio/video file transcription |
| **[Buzz](https://github.com/chidiwilliams/buzz)** | Windows, macOS, Linux | Offline Whisper transcription & translation |
| **[tinyasr](https://github.com/dkaraush/tinyasr)** | Engine | Lightweight INT4 ASR library & models powering Dictor |
| **[whisper.cpp](https://github.com/ggml-org/whisper.cpp)** | Engine | C/C++ port of OpenAI's Whisper |

---

## Tech Stack & Weak-CPU Design

| Layer | Technology | Details |
| :--- | :--- | :--- |
| **Language & UI** | **Rust** + Win32/Direct2D (Windows) · AppKit via `objc2` (macOS) · GTK4 (Linux) | Native code; no Electron, Node.js, or Python |
| **ASR engine** | **[`tinyasr`](https://github.com/dkaraush/tinyasr)** (`vendor/tinyasr/`, commit `074a3276`) | Pure Rust, zero dependencies, CPU SIMD, streaming + 2-pass `beam = 4` |
| **Acoustic model** | **`en-ru-uk`** (`Zipformer2`, 63M params, `int4`) | ~31.9 MiB gzip; built-in punctuation & casing; trained on YODAS v3 (`CC BY 3.0`) |
| **VAD** | **Silero VAD** (`silero_vad.onnx.gz`) | Silence trimming & utterance boundaries |
| **Audio capture** | **WASAPI** + MMCSS `"Audio"` (Windows) · **CoreAudio** (macOS) · **ALSA** (Linux) via `cpal` | Dedicated 16 kHz processing thread & non-blocking callback |
| **File decoding** | **Symphonia** + **`symphonia-opus`** | Pure Rust, no external FFmpeg |

**Optimized for weak / low-end CPUs:**
1. **`AsrCpuProfile`:** uses `threads = (logical_cores - 1).clamp(1, 4)` so at least 1 core stays free for OS/audio; enables `low_cpu = true` on `<= 4` logical cores while keeping full `beam = 4` finalization.
2. **Zero-allocation audio callback:** raw packets move through a fixed pool of `PACKETS = 512` buffers under MMCSS `"Audio"` priority on Windows.
3. **`Xrun`-resilient capture:** `ErrorKind::Xrun` events are logged without aborting dictation or losing speech.
4. **Light default profile:** `Auto (RU + EN)` runs a 2-language decoder instead of 3 to reduce CPU load.

---

## Build from Source

`vendor/tinyasr` and model weights (`assets/models/`) are already in the repository. Platform code is gated with `#[cfg(target_os = ...)]`:

| Layer | Shared core | Windows (`x64`) | macOS (`Apple Silicon`) | Linux (`x86_64`) |
| :--- | :--- | :--- | :--- | :--- |
| **UI** | `src/ui/icon.rs`, `src/ui/mod.rs`, `src/ui/theme.rs` | `src/ui/windows/` | `src/ui/macos/` | `src/ui/linux/` |
| **Hotkeys** | `src/hotkey/state.rs`, `binding.rs` | `src/hotkey/win32_hook.rs` | `src/hotkey/macos_tap.rs` | `src/hotkey/linux.rs` |
| **Adapters** | `src/asr/`, `src/audio/`, `src/storage/`, `src/app/` | Win32 in `clipboard/paste.rs`, `single_instance.rs`, `autostart.rs` | AppKit/CGEvent in `clipboard/paste.rs`, `single_instance.rs`, `autostart.rs` | `clipboard/paste/linux.rs`, GTK/Unix/XDG adapters |
| **Packaging** | `Cargo.toml`, `build.rs` | `assets/dictor.*`, `assets/app.manifest`, `.cargo/config.toml` | `assets/macos/`, `scripts/build-macos-app.sh` | `packaging/linux/`, `scripts/build-linux.sh` |

### Windows 10/11 x64

Requires Rust (MSVC) and Visual Studio Build Tools with Windows SDK:

```powershell
cargo check --all-targets --locked --offline
cargo clippy --no-deps --all-targets --locked --offline -- -D warnings
cargo test --release --locked --offline
cargo build --release --locked --offline
```

Output: `target\release\dictor.exe` *(optional model refresh: `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\fetch-models.ps1`)*.

### macOS (Apple Silicon)

Requires Xcode Command Line Tools and Rust (`aarch64-apple-darwin`):

```bash
cargo clippy --no-deps --all-targets --locked -- -D warnings
cargo test --release --locked
bash scripts/build-macos-app.sh           # builds dist/Dictor.app
bash scripts/build-macos-app.sh --install # + installs to /Applications/Dictor.app
bash scripts/build-macos-app.sh --package # + creates .zip and .dmg in dist/
```

<details>
<summary><b>Persistent code signing for local <code>.app</code> builds (keep Accessibility permissions across updates)</b></summary>

Without an Apple Developer ID, builds are `ad-hoc` signed (`-`), so each update changes `CDHash` and macOS resets *Accessibility*. To preserve permissions during local builds:
1. Create a Code Signing certificate in **Keychain Access** (or use `Developer ID Application`).
2. Pass it when packaging locally with `scripts/build-macos-app.sh` (see script comments). Releases are built locally without automated cloud builds.

</details>

### Linux x86_64 (`glibc 2.35+`, X11 & Wayland)

Requires Rust (`stable`), `build-essential`, `pkg-config`, `libgtk-4-dev`, `libasound2-dev`, `libwayland-dev`, `dpkg-dev`, `file`, `binutils`, `libglib2.0-bin`, and `gsettings-desktop-schemas` (for `AppImage`, also `appimagetool`, `libgtk4-layer-shell.so.0`, and its license via `LAYER_SHELL_LIB` / `LAYER_SHELL_LICENSE` if non-system):

```bash
cargo check --all-targets --locked
cargo clippy --no-deps --all-targets --locked -- -D warnings
cargo test --release --locked
bash scripts/build-linux.sh           # builds .tar.gz, .deb, and .AppImage in dist/
```

Use `--allow-newer-glibc` for local checks on newer distros (e.g. Ubuntu 24.04; do not publish those builds) and `--optional-appimage` without `appimagetool`.

**Linux permissions & Wayland notes:**
- **X11:** `XInput2` hotkeys and `XTest` paste work out of the box.
- **Wayland** (GNOME, KDE Plasma, Sway, Hyprland): optional `udev` rule with `TAG+="uaccess"` (`packaging/linux/70-dictor.rules`) grants access to the **active local session only** (no `input` group). **Note:** any process running under that user can then read keystrokes and inject input:
  - Enable: **Enable access (uaccess)** in Settings, `sudo /usr/share/dictor/setup-input.sh install`, or `./setup-input.sh install` from the extracted tarball.
  - Revoke: **Revoke access** in Settings or `sudo /usr/share/dictor/setup-input.sh remove` (re-login may be needed).
- Dictor does **not** send `Ctrl+V` on Wayland because the target window cannot be verified reliably — paste manually (or use **Copy last phrase** in Settings; manual copy does not restore previous clipboard contents).
- Without `systemd-logind` active-session confirmation, `evdev` is not opened. GlobalShortcuts portal is supported when available; otherwise use DE/WM keybindings pointing to `dictor --toggle`, `--start`, `--stop`, `--cancel`, or `--settings`.
- Without an AppIndicator tray host (e.g. stock Debian GNOME), Settings opens automatically. `.deb` sets `Recommends: gnome-shell-extension-appindicator, libgtk4-layer-shell0, pipewire-alsa | pulseaudio`.
- Data path: `$XDG_DATA_HOME/TinyASR Desktop/` (`~/.local/share/TinyASR Desktop/`); autostart: `$XDG_CONFIG_HOME/autostart/dictor.desktop` (stores `$APPIMAGE` for AppImage builds).

Specs: [File import](specs/dictor-next.md) · [Dictation](specs/001-tinyasr-desktop/spec.md) · [Weak CPU](specs/002-resilience-and-weak-cpu/spec.md) · [macOS](specs/003-macos-port/spec.md) · [Concurrent import](specs/004-concurrent-file-import/spec.md) · [macOS updater & Accessibility](specs/005-safe-update-and-accessibility/spec.md) · [One-click updater](specs/006-one-click-updater/spec.md) · [Modern UI](specs/007-modern-minimal-ui/spec.md) · [macOS UI parity](specs/008-macos-ui-parity/spec.md) · [Linux port](specs/011-linux-port/spec.md).

---

## Acknowledgements & Contributors

Special thanks to **Dmytro Karaush ([@dkaraush](https://github.com/dkaraush))**, the **Telegram developers**, and **Pavel Durov** for creating and open-sourcing **[TinyASR](https://github.com/dkaraush/tinyasr)** and its compact open models ([`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)) — now serving everyone freely in open source.

- **[@dumatel42](https://github.com/dumatel42)** — native macOS Apple Silicon port (PR #1).
- **[@antonstu](https://github.com/antonstu)** — root-cause analysis of the `NSPasteboard.accessBehavior` crash on macOS 14.7.1 and updater platform-asset check ([Issue #3](https://github.com/sefga/dictor-tinyasr/issues/3)).

---

## License

**Dictor (`tinyasr-desktop`)** is licensed under **[GNU General Public License v3.0 or later (`GPL-3.0-or-later`)](LICENSE)** because it bundles **[tinyasr](https://github.com/dkaraush/tinyasr)** (`GPL-3.0-or-later` at vendored commit `074a3276`).

| Component | License | Source & Notes |
| :--- | :--- | :--- |
| **Dictor (`tinyasr-desktop`)** | `GPL-3.0-or-later` | Full source in this repo and release archives — [LICENSE](LICENSE), [NOTICE](NOTICE) |
| **tinyasr + `en-ru-uk.tzf.gz`** | `GPL-3.0-or-later` | [dkaraush/tinyasr](https://github.com/dkaraush/tinyasr) (commit `074a3276`), [`vendor/tinyasr/LICENSE`](vendor/tinyasr/LICENSE); trained mainly on [ESPnet YODAS v3](https://huggingface.co/datasets/espnet/yodas3) (`CC BY 3.0`) |
| **Silero VAD (`silero_vad.onnx.gz`)** | `MIT` | [snakers4/silero-vad](https://github.com/snakers4/silero-vad), `Copyright (c) 2020-present Silero Team` |
| **Symphonia** & **`symphonia-opus`** | `MPL-2.0` | [pdeljanov/Symphonia](https://github.com/pdeljanov/Symphonia), [symphonia-opus](https://crates.io/crates/symphonia-opus) |
| **`cpal`**, **`windows-rs`**, **`objc2`**, **`crossbeam-channel`**, etc. | `Apache-2.0`, `MIT`, `BSD-2/3-Clause`, `Unicode-3.0`, `Zlib`, `0BSD`, `Unlicense` | Full `Cargo.lock` inventory, `CC BY 3.0` notice (`matching.go` in `crossbeam-channel`), and license texts in [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md) |

---

`#dictor` `#wispr-flow-alternative` `#offline-dictation` `#local-dictation` `#speech-to-text` `#voice-dictation` `#tinyasr` `#zipformer2` `#silero-vad` `#rust` `#cpu-inference` `#low-end-pc` `#no-gpu` `#single-binary` `#windows` `#macos` `#linux` `#symphonia`
