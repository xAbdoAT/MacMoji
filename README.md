<div align="center">

<img src="src-tauri/icons/icon.png" alt="MacMoji Icon" width="96" height="96" />

# MacMoji

**A fast, native macOS-style Emoji Picker for Windows 10 & 11.**

Built with **Tauri v2**, **Rust**, and **TypeScript** — zero focus-stealing, Retina-sharp emoji textures, and a built-in one-click **macOS Emoji Pack** installer & updater.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Platform: Windows 10 & 11](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6.svg)](#installation)
[![Built with Tauri v2](https://img.shields.io/badge/Built%20with-Tauri%20v2-FFC131.svg)](https://v2.tauri.app/)

</div>

---

## Why MacMoji?

Windows' built-in `Win + .` emoji panel hides unsupported glyphs unevenly and steals focus from search bars and chat popovers. **MacMoji** solves both:

- **Never Steals Focus (`WS_EX_NOACTIVATE`):** Paste emojis straight into browsers, Windows Search, File Explorer search, Discord, VS Code, or any text box without closing popovers or losing your cursor.
- **Exact iPhone / macOS Emoji Order:** All 9 categories (`Frequently Used`, `Smileys & People`, `Animals & Nature`, `Food & Drink`, `Activities`, `Travel & Places`, `Objects`, `Symbols`, `Flags`) ordered by the official Unicode CLDR sequence.
- **Built-In macOS Emoji Pack Manager:** Works cleanly out of the box with Windows' default emojis (filtering out unsupported glyph boxes and missing letter flags automatically), and includes a **1-click installer & updater** in Settings to download the latest `AppleColorEmoji-Windows.ttf` release from [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf), apply it system-wide, or safely revert back to Windows defaults anytime (including automatically on uninstall).
- **64px Texture Streaming:** Extracts `64px` PNG strikes from the font into an indexed on-disk cache (`emoji_textures_64_v2.pak`) instead of keeping a `250+ MB` font buffer loaded in memory.
- **Smart Skin Tones:** Set a **global default skin tone** in Settings (`👋`–`👋🏿`), or **right-click** any emoji to customize just that one — persisted across restarts without duplicating entries in Frequently Used.
- **Adaptive Windows 10 & 11 UI:**
  - **Windows 11:** Native DWM rounded corners (`DWMWCP_ROUND`) + live Acrylic translucency.
  - **Windows 10:** Switch between an anti-aliased **Rounded Glass Card** and **Live DWM Blur** right in Settings, with **Dark / Light** mode and selectable **Pearl / Smoked** app icons.
- **Silent Background Startup:** Launches quietly to the system tray on Windows boot (`--startup`) and stays ready on `Alt + E`.

---

## Shortcuts & Controls

| Action | Shortcut / Gesture |
| :--- | :--- |
| Open / Toggle MacMoji | **`Alt + E`** *(or click tray icon)* |
| Paste Emoji | **Click** or **`Enter`** *(keeps picker open for multi-select)* |
| Skin-Tone Selector | **Right-click** or **`Shift + Enter`** |
| Backspace in Active App | **`⌫`** button or **`Backspace`** *(when search is empty)* |
| Search Emojis | Click **Search Emoji** and type name, keyword, or `:shortcode:` |
| Keyboard Navigation | **Arrow keys** + **`Enter`** |
| Close Picker | **`Esc`** or **`✕`** |

---

## Installation

### Option 1: Download Installer (Recommended)
1. Download the latest **`MacMoji_x.x.x_x64-setup.exe`** (or `.msi` / portable `macmoji.exe`) from [**Releases**](https://github.com/xAbdoAT/MacMoji/releases).
2. Run the installer and launch **MacMoji** (`Alt + E`).
3. *(Optional)* Open **Settings (`⚙`) → macOS Emoji Pack** and click **Download & Install** to fetch and apply the latest Apple emoji font automatically.

> **Privacy & Local Storage:** MacMoji runs 100% locally with zero telemetry. Settings, recent emojis, skin preferences, and the extracted texture cache live in `%APPDATA%\MacMoji\`. Only checking or installing the **macOS Emoji Pack** in Settings connects to GitHub (`api.github.com/repos/samuelngs/apple-emoji-ttf/releases/latest`).

---

## Building from Source

### Prerequisites
- [Node.js](https://nodejs.org/) (v20+)
- [Rust](https://rustup.rs/) (stable toolchain)
- Visual Studio C++ Build Tools (Desktop development with C++) & WebView2 Runtime

### Commands
```bash
npm install
npm run tauri dev     # Run in development mode
npm run tauri build   # Build release .exe / .msi installers
```

### Automated GitHub Actions Build
This repository includes [.github/workflows/release.yml](.github/workflows/release.yml) for `windows-latest`:
- Push a version tag (`git tag v1.0.0 && git push origin v1.0.0`) to automatically build and publish a GitHub Release, or trigger **Run workflow** manually in the **Actions** tab.

---

## Credits & Legal
- **MacMoji** source code is licensed under the [MIT License](LICENSE).
- macOS emoji font packs are fetched on demand directly from the community repository [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf) and are **not** bundled inside this repository or its installers. Apple Color Emoji artwork remains the property of Apple Inc.
