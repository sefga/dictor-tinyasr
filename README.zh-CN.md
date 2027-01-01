<div align="center">

<p>
  <a href="README.md">Русский</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.uk.md">Українська</a> ·
  <a href="README.es.md">Español</a> ·
  <strong>中文</strong>
</p>

# Dictor — 本地离线语音转文字与听写

**免费、开源、完全离线的 Wispr Flow 与云端语音输入替代方案 — 基于纯 Rust（`tinyasr`）。**

<p>
  <a href="#技术栈与构建"><img src="https://img.shields.io/badge/Made%20with-Rust-orange.svg" alt="Rust" /></a>
  <a href="#技术栈与构建"><img src="https://img.shields.io/badge/Model-tinyasr%20(Zipformer2%20en--ru--uk)-blue.svg" alt="Engine: tinyasr" /></a>
  <a href="#技术栈与构建"><img src="https://img.shields.io/badge/VAD-Silero%20VAD-green.svg" alt="VAD: Silero VAD" /></a>
  <a href="#下载与使用"><img src="https://img.shields.io/badge/Platform-Windows%20x64%20%7C%20macOS%20Apple%20Silicon%20%7C%20Linux%20x64-0078D6.svg" alt="Platforms" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest"><img src="https://img.shields.io/github/v/release/sefga/dictor-tinyasr?label=Release&amp;color=2563EB" alt="Latest Release" /></a>
  <a href="https://github.com/sefga/dictor-tinyasr/releases"><img src="https://img.shields.io/github/downloads/sefga/dictor-tinyasr/total?label=Downloads&amp;color=0D9488" alt="Total Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-brightgreen.svg" alt="License" /></a>
</p>

<p>
  按下快捷键说话，文字即可自动粘贴到<strong>任意应用</strong>。<strong>100% 离线</strong>，无需订阅、无需账号、无需 Python / Electron / FFmpeg，<strong>0 GB 显存</strong>。
  <br />
  <em>语言说明：</em>内置模型（<code>en-ru-uk</code>）当前支持识别<strong>英语、俄语和乌克兰语</strong>（界面选项为 <code>Auto (RU + EN)</code>、<code>RU</code>、<code>EN</code>）。
</p>

<p>
  <a href="https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe"><img src="assets/badges/download-windows.svg" alt="下载 Windows 版本 — dictor.exe (x64)" height="68" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/download/v0.3.0/Dictor-macos-arm64.dmg"><img src="assets/badges/download-macos.svg" alt="下载 Mac 版本 — Dictor-macos-arm64.dmg (Apple Silicon)" height="68" /></a>
  <br />
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3"><img src="https://img.shields.io/badge/Android-测试版_APK-3DDC84?style=for-the-badge&amp;logo=android&amp;logoColor=white" alt="Android APK" height="40" /></a>
  &nbsp;&nbsp;
  <a href="https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1"><img src="https://img.shields.io/badge/Linux-测试版-FCC624?style=for-the-badge&amp;logo=linux&amp;logoColor=111827" alt="Linux build" height="40" /></a>
</p>

<p>
  <a href="https://sefga.github.io/dictor-tinyasr/"><strong>项目主页</strong></a> ·
  <a href="https://dkaraush.github.io/tinyasr/web/"><strong>TinyASR 在线 WASM 演示</strong></a> ·
  <a href="https://github.com/sefga/dictor-tinyasr/discussions">讨论区</a>
</p>

</div>

---

## 界面截图

> 截图来自 **Windows `v0.3.2`**（界面为俄语）。macOS（`AppKit`）与 Linux（`GTK4`）使用系统原生窗口。

<table align="center">
  <thead>
    <tr>
      <th align="center">设置与语音输入</th>
      <th align="center">音频文件转写</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td align="center" valign="top">
        <a href="assets/dictor-settings.png"><img src="assets/dictor-settings.png" width="300" alt="Dictor Windows v0.3.2 设置窗口" /></a>
        <br /><br />
        <sub>快捷键（<code>Ctrl + Win</code>）、模式（混合 / 按住 / 切换）、语言、麦克风测试、实时字幕、提示音、开机自启与更新。</sub>
      </td>
      <td align="center" valign="top">
        <a href="assets/dictor-file.png"><img src="assets/dictor-file.png" width="458" alt="Dictor Windows v0.3.2 文件转写窗口" /></a>
        <br /><br />
        <sub>拖放或选择音频（<code>WAV, MP3, M4A, OGG, FLAC, OPUS, WEBM</code> 等），显示进度并支持复制或保存为 UTF-8 <code>.txt</code>。</sub>
      </td>
    </tr>
    <tr>
      <th colspan="2" align="center">系统托盘菜单</th>
    </tr>
    <tr>
      <td colspan="2" align="center" valign="top">
        <a href="assets/dictor-tray.png"><img src="assets/dictor-tray.png" width="358" alt="Dictor Windows v0.3.2 系统托盘菜单" /></a>
        <br /><br />
        <sub>设置 · 转写音频文件 · 最近短语（最多 10 条） · 打开录音目录 · 恢复未完成录音 · 暂停热键 · 退出。</sub>
      </td>
    </tr>
  </tbody>
</table>

---

## 核心特性

- **本地替代 Wispr Flow：** 单个约 37 MiB 的原生可执行文件，纯 CPU 离线运行，无云端上传、无遥测。
- **混合快捷键：** 默认 `Ctrl + Win`（Windows）、`⌥ + ⌘`（macOS）、`Ctrl + Super`（Linux）；按住说话或轻点免提（最长 15 分钟），`Esc` 取消。
- **任意应用粘贴：** 不抢焦点的悬浮条；自动 `Ctrl+V` / `Cmd+V` 并备份恢复剪贴板（Wayland 下需手动粘贴）。
- **并行文件转写：** 低优先级后台线程支持 `MP3, Opus, M4A, WAV, FLAC, AAC, OGG, AIFF, CAF, MP4, WebM, MKV`，不阻塞实时语音输入。
- **可靠且适合低配电脑：** 持续保存 16 kHz WAV 以便崩溃恢复，日志不含识别文本或音频；保留 1 个 CPU 核心，`<= 4` 核自动启用 `low_cpu`。

---

## 下载与使用

- **Windows 10/11 x64：** [`dictor.exe`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/dictor.exe)（免安装，数据位于 `%APPDATA%\TinyASR Desktop`）。
- **macOS (Apple Silicon)：** [`Dictor-macos-arm64.dmg`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.dmg) / [`ZIP`](https://github.com/sefga/dictor-tinyasr/releases/latest/download/Dictor-macos-arm64.zip)。因使用 `ad-hoc` 签名，首次启动请在 **系统设置 → 隐私与安全性 → 仍要打开**，或执行 `xattr -dr com.apple.quarantine /Applications/Dictor.app`。
- **Linux x86_64（预览版）：** [`linux-v0.4.0-rc.1`](https://github.com/sefga/dictor-tinyasr/releases/tag/linux-v0.4.0-rc.1)（`glibc 2.39+`，尚未在真机 Linux 上完成测试）。
- **Android（预览版）：** [`android-v0.1.0-rc.3`](https://github.com/sefga/dictor-tinyasr/releases/tag/android-v0.1.0-rc.3) — [android/README.md](android/README.md)。

---

## 相关开源项目

本地语音输入与离线转写相关项目：
**[Handy](https://github.com/cjpais/Handy)** · **[OpenWhispr](https://github.com/OpenWhispr/openwhispr)** · **[Hex](https://github.com/anomalyco/hex)** · **[FluidVoice](https://github.com/altic-dev/FluidVoice)** · **[VoiceInk](https://github.com/Beingpax/VoiceInk)** · **[FreeFlow](https://github.com/zachlatta/freeflow)** · **[Whisper Local](https://github.com/drajb/whisper-local)** · **[Voxtype](https://github.com/peteonrails/voxtype)** · **[nerd-dictation](https://github.com/ideasman42/nerd-dictation)** · **[Vibe](https://github.com/thewh1teagle/vibe)** · **[Buzz](https://github.com/chidiwilliams/buzz)** · **[tinyasr](https://github.com/dkaraush/tinyasr)** · **[whisper.cpp](https://github.com/ggml-org/whisper.cpp)**。

---

## 技术栈与构建

**Rust**（Win32/Direct2D · AppKit · GTK4）+ [`tinyasr`](https://github.com/dkaraush/tinyasr)（`Zipformer2`, `en-ru-uk`, 63M, `int4`）+ **Silero VAD** + `cpal` + **Symphonia**。完整构建步骤、macOS 签名与 Wayland 权限说明见 [README.en.md](README.en.md#build-from-source)。

## 致谢与许可证

感谢 **Dmytro Karaush（[@dkaraush](https://github.com/dkaraush)）**、**Telegram 开发团队**以及 **Pavel Durov** 开源 **[TinyASR](https://github.com/dkaraush/tinyasr)** 与轻量化开放模型（[`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)），让所有人都能在开源社区中受益。

**许可证：** [GPL-3.0-or-later](LICENSE) · [NOTICE](NOTICE) · [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
