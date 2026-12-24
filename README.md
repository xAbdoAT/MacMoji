<div align="center">

<img src="docs/banner.png" alt="MacMoji — Focus-free macOS emoji picker for Windows 10 & 11" width="100%" />

<br /><br />

<a href="https://github.com/xAbdoAT/MacMoji/releases/latest">
  <img src="https://img.shields.io/github/v/release/xAbdoAT/MacMoji?style=flat-square&label=Release&color=0a84ff&labelColor=1c1d22" alt="Latest Release" />
</a>
<img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64)-1c1d22?style=flat-square&labelColor=121317" alt="Windows 10 and 11" />
<img src="https://img.shields.io/badge/Stack-Tauri%20v2%20%C2%B7%20Rust%20%C2%B7%20TypeScript-1c1d22?style=flat-square&labelColor=121317" alt="Tauri v2 Rust TypeScript" />
<a href="LICENSE">
  <img src="https://img.shields.io/badge/License-MIT-1c1d22?style=flat-square&labelColor=121317" alt="MIT License" />
</a>

<br />

<p>
  <strong>Focus-free emoji picker for Windows 10 &amp; 11 with a built-in macOS emoji pack manager.</strong>
</p>

<p>
  <a href="https://github.com/xAbdoAT/MacMoji/releases/latest">Download Installer</a>
  &nbsp;·&nbsp;
  <a href="#controls">Controls</a>
  &nbsp;·&nbsp;
  <a href="#install--setup">Setup</a>
  &nbsp;·&nbsp;
  <a href="#roadmap">Roadmap</a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a>
</p>

<br />

<img src="docs/preview.gif" alt="MacMoji pasting emojis into a focused browser input without stealing focus" width="760" />

</div>

---

## Why MacMoji

Windows' default picker (`Win + .`) steals window focus when clicked, closes search popovers, and skips newer glyphs on older builds. MacMoji stays out of the way and keeps the target cursor active.

| Area | Windows `Win + .` | MacMoji |
| :--- | :--- | :--- |
| **Window Focus** | Activates itself and steals cursor focus | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` keeps focus on your app |
| **Multi-Pick** | Closes after one click | Stays open until `Esc` or close button |
| **Emoji Order** | Windows-specific grid | All 9 categories in Unicode CLDR / iOS order |
| **Emoji Font** | Fixed system font | Works cleanly with `seguiemj.ttf`, or installs Apple Emoji in 1 click |
| **App Updates** | Bundled with OS updates | Built-in GitHub Releases checker with SHA-256 verification |

---

## Highlights

- **Focus-Free Pasting** — Tracks the last foreground window and sends `Ctrl + V` without activating the picker, optionally restoring your previous clipboard text afterward.
- **One-Click macOS Emoji Pack** — Fetches the latest `AppleColorEmoji-Windows.ttf` release from [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf), checks SHA-256 to avoid false updates, applies it system-wide via a single UAC prompt, and reverts cleanly to `seguiemj.ttf` on demand or uninstall.
- **Clean Windows Fallback** — Parses `C:\Windows\Fonts\seguiemj.ttf` (`cmap`, `GSUB`, and `rustybuzz` shaping) at load time so missing Unicode boxes and unrendered regional letter flags are hidden when using the default Windows font.
- **Indexed 64px Texture Cache** — Extracts `64px` PNG strikes into `%APPDATA%\MacMoji\emoji_textures_64_v2.pak` instead of keeping a `250+ MB` font buffer resident in RAM.
- **Skin Tones & Appearance** — Global default skin tone plus per-emoji right-click overrides persisted across restarts, Dark / Light themes, Windows 11 Acrylic and Windows 10 Glass Card / Live Blur, and switchable **Pearl** / **Smoked** tray, window, and shortcut icons.
- **Silent Tray Launch & Idle Trim** — Starts silently in the system tray on Windows boot (`--startup`) and lowers WebView2 memory target (`SetMemoryUsageTargetLevel(LOW)`) when hidden.

---

## Controls

| Action | Input |
| :--- | :--- |
| Toggle picker | <kbd>Alt</kbd> + <kbd>E</kbd> or tray icon click |
| Paste emoji | <kbd>Click</kbd> or <kbd>Enter</kbd> |
| Skin-tone menu | <kbd>Right-click</kbd> or <kbd>Shift</kbd> + <kbd>Enter</kbd> |
| Backspace in target app | <kbd>⌫</kbd> button or <kbd>Backspace</kbd> (with empty search) |
| Search by name or `:shortcode:` | Click the search bar and type |
| Navigate grid | <kbd>Arrow</kbd> keys |
| Close picker | <kbd>Esc</kbd> or close button |

---

## Install & Setup

1. Download **`MacMoji_x.x.x_x64-setup.exe`** (or `.msi`) from [**Releases**](https://github.com/xAbdoAT/MacMoji/releases/latest).
2. Run the installer, then press <kbd>Alt</kbd> + <kbd>E</kbd>.
3. *(Optional)* Open **Settings** → **macOS Emoji Pack** → **Download & Install** to apply Apple Color Emoji system-wide (restart Windows when prompted for other apps to pick up the new system font).

<details>
<summary><strong>Storage Paths, Font Revert &amp; Measured Footprint</strong></summary>

<br />

- **App binaries:** `%LOCALAPPDATA%\MacMoji\`
- **User data &amp; cache:** `%APPDATA%\MacMoji\` (`config.json`, `recent.json`, `skin_prefs.json`, `emoji_textures_64_v2.pak`)
- **Reverting to Windows defaults:** Click the trash icon next to **Installed** in Settings, or uninstall MacMoji — the uninstaller automatically restores `Segoe UI Emoji (TrueType)` to `seguiemj.ttf` while preserving your font on in-place app updates (`/UPDATE`).
- **Network privacy:** Zero telemetry or analytics. Network calls only occur when checking or downloading `samuelngs/apple-emoji-ttf` or `xAbdoAT/MacMoji` releases from GitHub.
- **Measured footprint (Windows 10 x64, `v1.0.0`):**
  - Installer (`MacMoji_1.0.0_x64-setup.exe`): `2.36 MB`
  - `macmoji.exe` (Rust backend): `~6.6 MB` private (`1.1 MB` working set idle in tray; `~46 MB` active)
  - WebView2 child processes (Chromium UI, GPU, renderer): `~172 MB` private idle (`~296 MB` working set idle in tray; `~179 MB` private / `~297 MB` working set combined)

</details>

---

## Roadmap

### Shipped (`v1.0.0`)

- [x] **Focus-Free Pasting** — `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` click-to-paste and active-window backspace without losing cursor focus
- [x] **iOS / Unicode Order** — All 9 categories in Unicode CLDR order with keyword and `:shortcode:` search
- [x] **Skin Tones & Memory** — Global default tone plus per-emoji right-click overrides persisted in `%APPDATA%\MacMoji\`
- [x] **macOS Emoji Pack Manager** — One-click `AppleColorEmoji-Windows.ttf` installer, SHA-256 update checks, and automatic uninstall revert
- [x] **Polish & Updates** — Clean `seguiemj.ttf` fallback filtering, Pearl / Smoked icons, Dark / Light themes, silent tray startup, and built-in GitHub Releases updater

### Next (`v1.1`)

- [ ] **Clipboard History** — Background Windows clipboard listener (`AddClipboardFormatListener`) saving copied text, links, and screenshots/images in `%APPDATA%\MacMoji\`, with search, pinning, and instant paste
- [ ] **Customizable Global Hotkey** — Rebind <kbd>Alt</kbd> + <kbd>E</kbd> in Settings to any shortcut combination
- [ ] **Selection Modes** — Switch between *Paste & Restore Clipboard*, *Copy Only*, and *Paste & Keep in Clipboard*
- [ ] **Single-Item Recent Removal** — Remove individual emojis from *Frequently Used* via right-click without clearing the full history
- [ ] **Close Behavior Toggle** — Choose between *Stay open for multi-pick* and *Auto-close after single paste*

### Planned

- [ ] **GIFs Tab** — Trending and searchable GIFs from a public GIF API with direct image or link insertion
- [ ] **Stickers Tab** — Local and downloadable PNG/WebP sticker packs with one-click image paste
- [ ] **Kaomoji & Symbols Tab** — Built-in text faces (`¯\_(ツ)_/¯`) and common punctuation/math symbols (`→`, `•`, `—`)
- [ ] **UI Scale & Window Sizing** — Adjustable interface scaling (`80%–130%`) and compact density presets for 1080p to 4K monitors
- [ ] **Shortcuts Cheat Sheet** — Built-in quick-reference view inside Settings for mouse, keyboard, and skin-tone gestures
- [ ] **Portable Release & Settings Backup** — Standalone `macmoji.exe` attached on Releases plus `%APPDATA%\MacMoji\` export and import

### Future

- [ ] **Linux Support** — Cross-platform build integrating `AppleColorEmoji-Linux.ttf` alongside Windows

> Have an idea or found a bug? [Request a feature](https://github.com/xAbdoAT/MacMoji/issues/new?template=feature_request.yml) · [Report a bug](https://github.com/xAbdoAT/MacMoji/issues/new?template=bug_report.yml)

---

## Build from Source

Requires [Node.js](https://nodejs.org/) (v20+), [Rust](https://rustup.rs/) (stable), Visual Studio C++ Build Tools, and Windows WebView2 Runtime.

```bash
npm install
npm run tauri dev     # development mode
npm run tauri build   # release .exe and .msi installers
```

Push a version tag (`git tag v1.0.0 && git push origin v1.0.0`) or run the workflow manually in the **Actions** tab to trigger [.github/workflows/release.yml](.github/workflows/release.yml).

---

## License & Credits

- Licensed under the [MIT License](LICENSE).
- macOS emoji packs are downloaded on demand from [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf) and are not bundled inside this repository. Apple Color Emoji artwork belongs to Apple Inc.
