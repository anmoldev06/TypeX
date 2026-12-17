<div align="center">

  <img src="public/logo.png" alt="TypeX Logo" width="150" />

  # TypeX

  **Pure Rust Cloud Voice Dictation & AI Text Cleanup for Windows**  
  *Ultra-lightweight (~23 MB native binary, zero WebView2/Electron) powered by Groq Whisper & LLMs.*

  [![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0a0a0a?style=for-the-badge&logo=windows)](https://github.com/anmoldev06/TypeX)
  [![Built With](https://img.shields.io/badge/Built%20With-Pure%20Rust-68a888?style=for-the-badge&logo=rust)](https://www.rust-lang.org)
  [![Powered By](https://img.shields.io/badge/Powered%20By-Groq%20API-0a0a0a?style=for-the-badge)](https://groq.com)
  [![Release](https://img.shields.io/badge/Release-v0.1.0-68a888?style=for-the-badge)](https://github.com/anmoldev06/TypeX/releases)
  [![License](https://img.shields.io/badge/License-MIT-22c55e?style=for-the-badge)](LICENSE)

  <br />

  [**Download Installer**](https://github.com/anmoldev06/TypeX/releases/latest) • [**Features**](#-features) • [**Quick Start**](#-quick-start) • [**Controls & Shortcuts**](#-controls--shortcuts) • [**Architecture**](#-architecture--tech-stack)

</div>

---

## ⚡ Overview

**TypeX** is a Wispr Flow-inspired desktop voice dictation tool written in **Pure Rust**. Instead of shipping a heavy Chromium/WebView2 runtime, TypeX pairs a native `eframe`/`egui` desktop studio with a borderless Win32 floating capsule and a `tokio` + `cpal` + `reqwest` audio/cloud pipeline.

Press your global hotkey from any app, speak naturally in **English**, **English (India)**, **Hindi**, or **Hinglish**, and TypeX transcribes via **Groq Whisper**, cleans and formats via **Groq LLMs** according to your rules, and auto-pastes directly into your active window.

---

## ✨ Features

- **🪶 Pure Rust & Ultra-Lightweight**: Zero Node.js, zero Electron, zero WebView2 — single native Windows binary (~23 MB) with minimal RAM and ~0% idle CPU in tray.
- **💊 Native Win32 Floating Capsule**: Always-on-top, non-focusing pill overlay (`SetWindowRgn` + `WS_EX_NOACTIVATE`) with real-time 30fps audio waveform, Stop & Cancel controls.
- **🎙️ Groq Whisper + Smart Language Lock**: Supports `whisper-large-v3-turbo`, `whisper-large-v3`, and `distil-whisper-large-v3-en` with `Allowed Languages` filtering and automatic Indic/Urdu-to-Hindi Devanagari fallback.
- **✨ AI Cleanup, Rules & Inline Voice Commands**:
  - Filler-word removal, spoken self-correction resolution, and list formatting.
  - Per-app formatting rules (e.g., `Code.exe`, `slack.exe`, `chrome.exe`).
  - Inline voice commands like *"write it in English"*, *"इसे इंग्लिश में लिखो"*, or *"English India"* (converts to natural Roman-script Hinglish).
  - Customizable **AI Cleanup System Prompt** with one-click **Reset to Default** in the **Rules** tab.
- **📚 Custom Dictionary & Voice Snippets**: Bias transcription toward domain terms and expand spoken trigger phrases into full templates.
- **📋 Reliable Auto-Paste & Clipboard Control**: Win32 `SendInput` (`Ctrl+V`) with `AttachThreadInput` focus handling, hotkey modifier release wait, and independent `Copy to Clipboard` / `Restore Clipboard` toggles.
- **🎛️ Power-User Controls**: Microphone input picker, leading/trailing silence trimming, auto-mute system media while listening, launch on Windows startup (`--minimized`), and JSON Backup & Restore.

---

## 🚀 Quick Start

1. **Download the Installer**: Grab `TypeX-Setup-v0.1.0.exe` from the [**Latest Release**](https://github.com/anmoldev06/TypeX/releases/latest) and run the Windows Setup Wizard.
2. **Add Your Groq API Key**: Open **TypeX**, go to **Settings -> Groq API & Models**, paste your Groq API key (`gsk_...`), and click **Test Connection** to load live models.
3. **Dictate Anywhere**: Press **`Alt+Space`** (or record your own shortcut in **Settings**), speak, and press the hotkey again (or click **■** on the capsule) to clean & auto-paste into your active app.

---

## 🎮 Controls & Shortcuts

| Action | Default Control | Notes |
|---|---|---|
| **Start / Stop Dictation** | `Alt+Space` (configurable) | Supports **Toggle** or **Push to Talk** modes in Settings |
| **Record Custom Hotkey** | Click Hotkey box in Settings | Captures modifiers + key (`Esc` cancels) |
| **Stop & Transcribe (Capsule)** | Green `■` button | Finishes recording and runs Whisper + LLM cleanup |
| **Cancel Dictation (Capsule)** | `×` button | Discards audio and hides capsule immediately |
| **Hide to System Tray** | Window Close (`×`) | Keeps hotkey & tray menu active in background |
| **Quit Application** | Tray Icon -> `Quit` | Cleanly exits TypeX |

---

## 🛠️ Architecture & Tech Stack

```text
TypeX/
├── Cargo.toml              # Pure Rust dependencies & Windows features
├── build.rs                # Embeds multi-resolution public/icon.ico via windres
├── public/
│   ├── logo.png            # App & tray icon source
│   └── icon.ico            # Multi-size Windows icon (16, 32, 48, 256)
├── installer/
│   └── TypeX.iss           # Inno Setup 6 Windows Installer script
└── src/
    ├── main.rs             # eframe app shell, system tray, global hotkey handlers
    ├── theme.rs            # Dark + sage-green theme, Bahnschrift + Nirmala UI Bold
    ├── win_capsule.rs      # Native Win32 double-buffered GDI floating pill capsule
    ├── engine.rs           # Tokio async orchestration & dictation state machine
    ├── audio.rs            # cpal mic capture, device picker, silence trim, 16kHz WAV
    ├── groq.rs             # Groq Whisper verbose_json & Chat Completions client
    ├── paste.rs            # Win32 foreground detection, SendInput Ctrl+V, clipboard
    ├── sys_win.rs          # Media auto-mute, Windows startup registry, file dialogs
    ├── store.rs            # Atomic %APPDATA%/TypeX/state.json & backup export/import
    └── ui/                 # Text View, History, Dictionary, Rules, Settings tabs
```

- **GUI & Tray**: `eframe` / `egui`, native Win32 GDI capsule, `tray-icon`, `global-hotkey`
- **Audio & Cloud**: `cpal`, `hound`, `tokio`, `reqwest` (rustls)
- **Windows Integration**: `windows` (`Win32` SendInput, Audio Endpoint Volume, Registry, Common Dialogs), `arboard`

---

## 💻 Building From Source

### Prerequisites
- **Rust** (`stable-x86_64-pc-windows-gnu` or `msvc`)
- **MinGW-w64** (`windres.exe` / `gcc.exe` on `PATH` for GNU target)
- *(Optional, for installer)* **Inno Setup 6** (`ISCC.exe`)

### Build Commands
```powershell
git clone https://github.com/anmoldev06/TypeX.git
cd TypeX
cargo build --release
```

To build the Windows Installer:
```powershell
"C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\TypeX.iss
```

---

## 📄 License

Distributed under the **MIT License**. See [LICENSE](LICENSE) for details.
