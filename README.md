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

<video src="https://github.com/user-attachments/assets/b30625b2-39e2-4a1f-a394-e44442761331" controls width="100%"></video>

</div>

---

## Why MacMoji

Windows' default picker (`Win + .`) steals window focus when clicked, closes search popovers, and skips newer glyphs on older builds. MacMoji stays out of the way and keeps the target cursor active.

| Area | Windows `Win + .` | MacMoji |
| :--- | :--- | :--- |
| **Window Focus** | Activates itself and steals cursor focus | `WS_EX_NOACTIVATE` + `MA_NOACTIVATE` keeps focus on your app |
| **Multi-Pick** | Closes after one click | Stays open until `Esc` or close button |
| **Emoji Order** | Windows-specific grid | All 8 Unicode categories + Frequently Used (`9` tabs) in iOS order |
| **Emoji Font** | Fixed system font | Works cleanly with `seguiemj.ttf`, or installs Apple Emoji in 1 click |
| **App Updates** | Bundled with OS updates | Hourly &amp; on-open GitHub Releases checks, Windows toast + tray badge, SHA-256 verified |

---

## Highlights

- **Built-in Clipboard History** — Captures copied text, pure URLs (`Links` with locally cached site favicons), and screenshots (`Images` 2-column thumbnail grid) via `AddClipboardFormatListener` into `%APPDATA%\MacMoji\` — with pinned items kept at the top of History, a dedicated **Favorites** page (`All | Text | Links | Images`), single-item delete with Undo, optional trailing space after text/link paste, pause & privacy controls, and a dedicated shortcut (default `Alt + V`) while keeping MacMoji pastes out of both MacMoji history and Windows `Win + V`.
- **Focus-Free Pasting** — Tracks foreground changes via Windows event hooks (`SetWinEventHook`) and sends `Ctrl + V` without activating the picker, returning focus cleanly after tray opens and optionally restoring common clipboard formats (text, HTML, RTF, `PNG`/`DIB` images, and `CF_HDROP` files up to `64 MB`) with burst debouncing — while tagging MacMoji's own clipboard writes so they stay out of Windows `Win + V` Clipboard History.
- **One-Click macOS Emoji Pack** — Fetches the latest `AppleColorEmoji-Windows.ttf` release from [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf), enforces SHA-256 verification before UAC installation, checks digests to avoid false updates, and reverts cleanly to `seguiemj.ttf` on demand or uninstall.
- **Clean Windows Fallback** — Parses `C:\Windows\Fonts\seguiemj.ttf` (`cmap`, `GSUB`, and `rustybuzz` shaping) at load time so missing Unicode boxes and unrendered regional letter flags are hidden when using the default Windows font.
- **Indexed 64px Texture Cache** — Extracts `64px` PNG strikes into `%APPDATA%\MacMoji\emoji_textures_64_v2.pak` instead of keeping a `250+ MB` font buffer resident in RAM.
- **Skin Tones & Appearance** — Global default skin tone plus per-emoji right-click overrides persisted across restarts, Dark / Light themes, Windows 11 Acrylic and Windows 10 Glass Card / Live Blur, and switchable **Pearl** / **Smoked** tray, window, and shortcut icons.
- **Silent Boot & Direct Launch** — Signing in to Windows launches MacMoji silently in the system tray (`--startup`); launching the app manually from the Start Menu, Desktop shortcut, or executable opens the picker right away so it's immediately ready, and trims WebView2 memory target (`SetMemoryUsageTargetLevel(LOW)`) when hidden.

---

## Controls

| Action | Input |
| :--- | :--- |
| Toggle picker | Customizable shortcut (default <kbd>Alt</kbd> + <kbd>E</kbd>) or tray icon click |
| Open Clipboard tab | Customizable shortcut (default <kbd>Alt</kbd> + <kbd>V</kbd>), dock icon, or tray menu |
| Paste / Copy emoji | <kbd>Click</kbd> or <kbd>Enter</kbd> |
| Paste / Manage clipboard item | <kbd>Click</kbd> or <kbd>Enter</kbd> to paste · Hover actions for **Pin**, **Star**, and **Delete** (with Undo) |
| Skin-tone menu / Remove recent | <kbd>Right-click</kbd> (or <kbd>Shift</kbd> + <kbd>Enter</kbd> on main grid; right-click removes item in *Frequently Used*) |
| Backspace in target app | <kbd>⌫</kbd> button or <kbd>Backspace</kbd> (with empty search) |
| Search by name or `:shortcode:` | Click the search bar and type |
| Navigate grid | <kbd>Arrow</kbd> keys |
| Close picker | <kbd>Esc</kbd> or close button |

---

## Install & Setup

1. Download **`MacMoji_x.x.x_x64-setup.exe`** (recommended) or **`.msi`** from [**Releases**](https://github.com/xAbdoAT/MacMoji/releases/latest).
2. Run the installer, or launch MacMoji anytime (launching manually opens the picker right away; Windows startup stays silent in the tray). Then toggle anywhere with <kbd>Alt</kbd> + <kbd>E</kbd>.
   - *(Note: releases are not Authenticode-signed yet — if Windows SmartScreen prompts on first run, click **More info** → **Run anyway** or verify the SHA-256 digest on the release asset.)*
3. *(Optional)* Open **Settings** → **macOS Emoji Pack** → **Download & Install** to apply Apple Color Emoji system-wide (restart Windows when prompted for other apps to pick up the new system font).

<details>
<summary><strong>Storage Paths, Font Revert &amp; Measured Footprint</strong></summary>

<br />

- **App binaries:** `%LOCALAPPDATA%\MacMoji\` (NSIS `.exe` installer) or `%ProgramFiles%\MacMoji\` (`.msi` installer)
- **User data &amp; cache:** `%APPDATA%\MacMoji\` (`config.json`, `recent.json`, `skin_prefs.json`, `clipboard_history.json`, `clipboard/`, `favicons/`, `emoji_textures_64_v2.pak`)
- **Reverting to Windows defaults:** Click the trash icon next to **Installed** in Settings, or uninstall MacMoji — the uninstaller automatically restores `Segoe UI Emoji (TrueType)` to `seguiemj.ttf` while preserving your font on in-place app updates (`/UPDATE`).
- **Network privacy:** Zero telemetry or analytics. Network calls only occur when checking or downloading `samuelngs/apple-emoji-ttf` or `xAbdoAT/MacMoji` releases from GitHub, or fetching site favicons for copied links (can be disabled anytime under **Fetch Link Icons** in Settings).
- **Measured footprint (Windows 10 x64, `v1.0.0`):**
  - Installer (`MacMoji_1.0.0_x64-setup.exe`): `2.36 MB`
  - `macmoji.exe` (Rust backend): `~6.6 MB` private (`1.1 MB` working set idle in tray; `~46 MB` active)
  - WebView2 child processes (Chromium UI, GPU, renderer): `~172 MB` private idle (`~296 MB` working set idle in tray; `~179 MB` private / `~297 MB` working set combined)

</details>

---

## Roadmap

- Emoji Engine & Rendering
  - [x] Unicode CLDR / iOS category ordering (8 categories + Frequently Used) and keyword/`:shortcode:` search
  - [x] Indexed `64px` PNG strike streaming (`emoji_textures_64_v2.pak`)
  - [x] Dynamic `seguiemj.ttf` (`cmap` / `GSUB`) filtering for clean Windows fallback
  - [x] Global default skin tone and per-emoji right-click persistence
  - [x] Single-item removal from *Frequently Used* via right-click (with Undo)
  - [ ] Kaomoji and quick symbols tab (text faces, punctuation, math, arrows)
- Windows Integration & Focus
  - [x] Non-activating picker window (`WS_EX_NOACTIVATE` + `MA_NOACTIVATE`)
  - [x] Active-window pasting with clipboard restore and `⌫` backspace
  - [x] Silent system-tray launch (`--startup`) with WebView2 idle memory trim
  - [x] DPI-aware positioning (*Corner*, *Cursor*, *Remember Last*)
  - [x] Customizable global hotkey (rebind `Alt + E` live in Settings)
  - [x] Selection modes (*Paste* with clipboard restore, or *Copy Only*)
  - [ ] Optional auto-close after single paste toggle
- macOS Emoji Pack Manager
  - [x] Automatic latest release discovery and SHA-256 verification (`samuelngs/apple-emoji-ttf`)
  - [x] Elevated font install with `PendingFileRenameOperations` uninstall tracking
  - [x] Auto-clearing reboot banner via volatile Windows session keys (`REG_OPTION_VOLATILE`)
  - [x] Automatic `seguiemj.ttf` restoration on uninstall (skipped on `/UPDATE`)
- Clipboard, GIFs &amp; Stickers
  - [x] Clipboard history (`AddClipboardFormatListener`) for text, links, and screenshots/images with Favorites, filters, pause toggle, and live search (`Alt + V`) (`v1.1`)
  - [ ] GIFs tab via a public GIF API with direct image or link insertion
  - [ ] Stickers tab with local and downloadable PNG/WebP sticker packs
- UI, Updates & Distribution
  - [x] Adaptive Windows 11 Acrylic and Windows 10 Glass Card / Live Blur themes
  - [x] Dark / Light mode and live switchable **Pearl** / **Smoked** app, tray, and shortcut icons
  - [x] Built-in GitHub Releases app updater with changelog viewer and SHA-256 check
  - [x] Automated Windows NSIS (`.exe`) and `.msi` builds (`release.yml`)
  - [ ] UI scale slider (`80%–130%`) and compact grid density presets
  - [ ] In-app keyboard and gesture cheat sheet
  - [ ] Standalone portable `macmoji.exe` release asset and `%APPDATA%\MacMoji\` backup export/import
  - [ ] Linux support (`AppleColorEmoji-Linux.ttf`) *(long-term)*

> Have an idea or found a bug? [Request a feature](https://github.com/xAbdoAT/MacMoji/issues/new?template=feature_request.yml) · [Report a bug](https://github.com/xAbdoAT/MacMoji/issues/new?template=bug_report.yml)

---

## Build from Source

Requires [Node.js](https://nodejs.org/) (v22.18+), [Rust](https://rustup.rs/) (stable), Visual Studio C++ Build Tools, and Windows WebView2 Runtime.

```bash
npm ci
npm run tauri dev     # development mode
npm run tauri build   # release .exe and .msi installers
```

Push a version tag (`git tag v1.0.4 && git push origin v1.0.4`) or run the workflow manually in the **Actions** tab to trigger [.github/workflows/release.yml](.github/workflows/release.yml).

---

## License & Credits

- Licensed under the [MIT License](LICENSE).
- macOS emoji packs are downloaded on demand from [`samuelngs/apple-emoji-ttf`](https://github.com/samuelngs/apple-emoji-ttf) and are not bundled inside this repository. Apple Color Emoji artwork belongs to Apple Inc.
