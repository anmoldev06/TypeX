<div align="center">

  <img src="public/logo.png" alt="TypeX Logo" width="150" />

  # TypeX

  **Pure Rust Cloud Voice Dictation & AI Text Cleanup for Windows**  
  *Ultra-lightweight (**0.0% idle CPU, 1.5 MB idle RAM**, ~5.9 MB installer, zero WebView2/Electron) powered by Groq Whisper & `qwen/qwen3.8-27b`.*

  [![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0a0a0a?style=for-the-badge&logo=windows)](https://github.com/anmoldev06/TypeX)
  [![Built With](https://img.shields.io/badge/Built%20With-Pure%20Rust-68a888?style=for-the-badge&logo=rust)](https://www.rust-lang.org)
  [![Powered By](https://img.shields.io/badge/Powered%20By-Groq%20API-0a0a0a?style=for-the-badge)](https://groq.com)
  [![Release](https://img.shields.io/badge/Release-v1.1.0-68a888?style=for-the-badge)](https://github.com/anmoldev06/TypeX/releases)
  [![License](https://img.shields.io/badge/License-MIT-22c55e?style=for-the-badge)](LICENSE)

  <br />

  [**Download Installer**](https://github.com/anmoldev06/TypeX/releases/latest) • [**Resource Usage**](#-resource-usage) • [**Features**](#-features) • [**Quick Start**](#-quick-start) • [**Controls & Shortcuts**](#-controls--shortcuts) • [**Architecture**](#-architecture--tech-stack)

</div>

---

## ⚡ Overview

**TypeX** is a Wispr Flow-inspired desktop voice dictation tool written in **Pure Rust**. Instead of shipping a heavy Chromium/WebView2 runtime, TypeX pairs a native `eframe`/`egui` desktop studio with a borderless Win32 floating capsule and a `tokio` + `cpal` + `reqwest` audio/cloud pipeline.

Press your global hotkey from any app, speak naturally in **English**, **English (India)**, **Hindi**, or **Hinglish**, and TypeX transcribes via **Groq Whisper**, cleans and formats via **Groq LLMs** according to your rules, and auto-pastes directly into your active window.

---

## 📊 Resource Usage

TypeX uses a **split-process architecture** so it stays virtually invisible while sitting in your system tray:

<p align="center">
  <img src="public/resource-usage.png" alt="TypeX Task Manager Resource Usage: 0.0% CPU, 1.5 MB RAM" />
</p>

| Mode | CPU | RAM (Working Set) | What's Running |
|---|---:|---:|---|
| **Idle in System Tray** | **0.0%** | **~1.5 MB** | Pure Win32 `GetMessageW` host (`TypeX_TrayHost`) + global hotkey + hidden capsule |
| **Before optimization** *(single `eframe` process)* | 4.5% | ~50.1 MB | `egui`/`winit`/OpenGL event loop running while hidden |
| **Installer Download Size** | — | **~5.9 MB** | Per-user Inno Setup installer (`TypeX-Setup-v1.1.0.exe`, LTO + stripped, zero UAC) |

How TypeX achieves **0.0% CPU / 1.5 MB RAM** at idle:
1. **Split processes**: Background `typex.exe` is a pure Win32 `GetMessageW` message loop for tray, global hotkey, and floating capsule — zero `egui`/`winit`/OpenGL spinning in the background.
2. **On-demand UI**: `typex.exe --ui` spawns only when you open the dashboard and exits completely on close, freeing all GPU and UI memory.
3. **Zero idle polling**: No background timers in the tray host. Update checks run once 2 seconds after the UI window opens.
4. **Working-set trimming**: `SetProcessWorkingSetSize` releases unused pages on startup and after each dictation.
5. **Capped Tokio runtime**: Background async worker threads are capped to `2`.

---

## ✨ Features

- **🪶 Pure Rust & Ultra-Lightweight**: Zero Node.js, zero Electron, zero WebView2 — **0.0% idle CPU** and **~1.5 MB idle RAM** in the system tray.
- **🔄 In-App OTA Auto-Update**:
  - Checks GitHub Releases once on UI open (zero background polling).
  - Optional **Auto-update on app launch** toggle in **Settings → Updates** (off by default).
  - Atomic `.part` → `.exe` download, PE `MZ` header check, `SHA256SUMS.txt` verification, and silent per-user installer upgrade with auto-relaunch.
  - Automatic data backups (`state.json.pre-update.bak` and corrupt-file backup guard) so user data is never lost.
- **💊 Native Win32 Floating Capsule**: Always-on-top, non-focusing pill overlay (`SetWindowRgn` + `WS_EX_NOACTIVATE`) with real-time 30fps audio waveform, Stop & Cancel controls, and crash-safe text truncation.
- **✏️ Text Fix Shortcuts (Select & Replace Anywhere)**:
  - Select text in any Windows app and press a customizable shortcut to simplify/fix and replace it in place via Groq (`qwen/qwen3.8-27b` default).
  - Defaults: **`Ctrl+Shift+S`** (English India / Hinglish), **`Ctrl+Shift+H`** (Hindi Devanagari), **`Ctrl+Shift+E`** (English).
  - Safe by design: blocks terminal windows (`cmd`, Windows Terminal, `mintty`), refuses `> 8,000` chars or cut-off outputs, restores original clipboard on error, and only pastes if the original window is still focused.
  - Editable Simplify system prompt with one-click **Reset to Default** in **Settings → Text Fix Shortcuts**.
- **🎙️ Groq Whisper + Smart Language Lock**: Supports `whisper-large-v3-turbo`, `whisper-large-v3`, and live-fetched Groq models (`qwen/qwen3.8-27b` default LLM) with `Allowed Languages` filtering and Indic/Urdu-to-Hindi fallback.
- **✨ AI Cleanup, Rules & Inline Voice Commands**:
  - Filler-word removal, spoken self-correction resolution, and list formatting.
  - Per-app formatting rules (e.g., `Code.exe`, `slack.exe`, `chrome.exe`).
  - Inline voice commands like *"write it in English"*, *"इसे इंग्लिश में लिखो"*, or *"English India"* (converts to natural Roman-script Hinglish).
  - Customizable **AI Cleanup System Prompt** with one-click **Reset to Default** in the **Rules** tab.
- **📚 Custom Dictionary & Voice Snippets**: Bias transcription toward domain terms and expand spoken trigger phrases into full templates.
- **📋 Reliable Auto-Paste & Clipboard Control**: Win32 `SendInput` (`Ctrl+V`) with `AttachThreadInput` focus handling, hotkey modifier release wait, and independent `Copy to Clipboard` / `Restore Clipboard` toggles.
- **🎛️ Power-User Controls**: Microphone input picker, leading/trailing silence trimming, launch on Windows startup (`--minimized`), single-instance Win32 mutex, and JSON Backup & Restore.

---

## 🚀 Quick Start

1. **Download the Installer**: Grab `TypeX-Setup-v1.1.0.exe` from the [**Latest Release**](https://github.com/anmoldev06/TypeX/releases/latest) and run the Windows Setup Wizard (no admin/UAC required).
2. **Add Your Groq API Key**: Open **TypeX**, go to **Settings -> Groq API & Models**, paste your Groq API key (`gsk_...`), and click **Test Connection** to load live models.
3. **Dictate Anywhere**: Press **`Alt+Space`** (or record your own shortcut in **Settings**), speak, and press the hotkey again (or click **■** on the capsule) to clean & auto-paste into your active app.

---

## 🎮 Controls & Shortcuts

| Action | Default Control | Notes |
|---|---|---|
| **Start / Stop Dictation** | `Alt+Space` (configurable) | Supports **Toggle** or **Push to Talk** modes in Settings |
| **Text Fix — Hinglish (English India)** | `Ctrl+Shift+S` (configurable) | Select text anywhere → simplifies into Roman-script Hinglish |
| **Text Fix — Hindi (Devanagari)** | `Ctrl+Shift+H` (configurable) | Select text anywhere → simplifies into everyday Devanagari Hindi |
| **Text Fix — English** | `Ctrl+Shift+E` (configurable) | Select text anywhere → simplifies into clean English |
| **Record Custom Hotkey** | Click Hotkey box in Settings | Captures modifiers + key (`Esc` cancels, **Clear** unassigns) |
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
    ├── main.rs             # Split Win32 tray host + on-demand eframe (--ui) app shell
    ├── theme.rs            # Dark + sage-green theme, Bahnschrift + Nirmala UI Bold
    ├── win_capsule.rs      # Native Win32 double-buffered GDI floating pill capsule
    ├── engine.rs           # Tokio async orchestration & dictation/OTA state machine
    ├── audio.rs            # cpal mic capture, device picker, silence trim, 16kHz WAV
    ├── groq.rs             # Groq Whisper verbose_json & Chat Completions client
    ├── paste.rs            # Win32 foreground detection, SendInput Ctrl+V, clipboard
    ├── sys_win.rs          # Single-instance mutex, IPC messages, startup registry, dialogs
    ├── store.rs            # Atomic %APPDATA%/TypeX/state.json & backup guards
    ├── updater.rs          # GitHub Releases OTA updater, SHA-256 verify, silent launcher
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
