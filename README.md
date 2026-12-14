<div align="center">
<img src="app-icon.png" width="160" height="160" alt="GNotch logo">
<h1>GNotch — Lightweight Edge Notch for Windows &amp; Gamers</h1>
<p>A lightweight (&lt;100 MB RAM), always-on-top Monochrome Liquid Glass edge notch for Windows built with Tauri 2 and Rust. Designed for gamers and multitaskers who want ad-free background music, instant Discord &amp; browser tab switching, and multi-monitor controls tucked neatly into the screen edge without eating FPS or cluttering the screen.</p>
</div>

<p align="center">
  <a href="https://github.com/Phamtuankiet17/GNotch/releases/latest"><img src="https://img.shields.io/badge/download-latest-brightgreen?style=flat-square" height="20" alt="Download"></a>
  <a href="https://github.com/Phamtuankiet17/GNotch/releases"><img src="https://img.shields.io/github/downloads/Phamtuankiet17/GNotch/total?style=flat-square" height="20" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows-blue?style=flat-square" height="20" alt="Platform">
  <img src="https://img.shields.io/badge/Tauri%202-Rust-orange?style=flat-square" height="20" alt="Tauri 2 + Rust">
  <a href="https://github.com/Phamtuankiet17/GNotch/stargazers"><img src="https://img.shields.io/github/stars/Phamtuankiet17/GNotch?style=flat-square" height="20" alt="GitHub stars"></a>
  <a href="https://github.com/Phamtuankiet17/GNotch/network/members"><img src="https://img.shields.io/github/forks/Phamtuankiet17/GNotch?style=flat-square" height="20" alt="GitHub forks"></a>
  <a href="https://github.com/Phamtuankiet17/GNotch/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-yellow?style=flat-square" height="20" alt="License: MIT"></a>
</p>

> **Note:** Built to stay out of your way while gaming or working — GNotch runs quietly under 100 MB RAM with hardware GPU acceleration disabled for minimal FPS impact, stays always-on-top over borderless games and apps without stealing focus, and auto-updates silently whenever a new release ships. Grab the latest installer from the [releases page](https://github.com/Phamtuankiet17/GNotch/releases/latest).

> **Tip:** Drag the collapsed pull-handle up or down so GNotch never overlaps your in-game HUD or minimap. When you connect a second monitor, the **Display Switcher** button appears automatically (and hides again on a single-monitor setup).

## Features

- **Gamer-friendly performance & HUD-safe edge dock** — runs under 100 MB RAM in a single lightweight process, tucks into the left or right screen edge, drags vertically away from your game HUD, and auto-collapses 2 seconds after your pointer leaves
- **Ad-free music while you play** — search and stream from YouTube Music (fast direct stream + automatic `yt-dlp` fallback), local `Music` folder, Audius, and Internet Archive with queue, favorites, and playlists — no ads breaking your focus mid-match
- **Hover mini-player & automatic audio mastering** — hover the Music button for cover art, seekable progress bar, and playback speed (`0.5x–2x`), with punchy mastering at normal/fast speeds and automatic warm reverb when slowed (`< 1x`)
- **External media control (Windows SMTC)** — view and control Spotify, browsers, and other media players without Alt-Tabbing out of your session
- **Instant app & browser tab switcher** — jump straight to Discord, game guides, or open browser tabs with one hover and click (click once to focus, click again to minimize)
- **Dynamic multi-monitor Display Switcher** — switch between **Screen 1 only**, **Screen 2 only**, **Extend**, and **Duplicate** on hover; automatically shown only when 2+ physical monitors are connected
- **Built for daily use** — Dark / Light / System themes, English & Vietnamese language switcher, Start with Windows, system tray menu, and silent auto-updates

## Install

**Windows Installer** (recommended — auto-updates automatically):

1. Download `GNotch_*_x64-setup.exe` from the [latest release](https://github.com/Phamtuankiet17/GNotch/releases/latest).
2. Run the installer — no Node.js, Rust, or Docker required (uses Windows' built-in WebView2).
3. If Windows SmartScreen warns on first launch (GNotch is not signed with a paid EV certificate), click **More info** → **Run anyway**.
4. On first run, GNotch enables launch at startup automatically and downloads `yt-dlp` in the background if it isn't already installed.

## Usage

Hover the thin pull-handle on the edge of your screen to expand the dock, or drag it up/down to reposition it.

| Dock button | What it does |
| --- | --- |
| **Music** | Click to open search, queue, favorites, playlists & external media bar; hover while a song is loaded to pop out the mini-player (seek, `0.5x–2x` speed, prev/play/next) |
| **Open Apps** | Hover to pop out running windows with real app icons (scroll wheel to browse); click once to focus or again to minimize; hover a browser icon to switch its open tabs |
| **Display Mode** *(2+ monitors)* | Hover to switch between Screen 1 only, Screen 2 only, Extend, or Duplicate; highlights the active mode and hides automatically on 1-monitor setups |
| **Settings** | Toggle Start with Windows, switch Language (English / Vietnamese), Screen edge (Left / Right), Theme (System / Dark / Light), Music sources, or check for updates |

> **Note:** You can right-click the **GNotch** icon in the Windows system tray to quit anytime. On the speed pill (`1x`), left-click or scroll wheel adjusts playback speed and right-click resets to `1x`.

## Gallery

<table>
<tr>
<td align="center" valign="top" width="50%">
<b>Hover the edge, everything slides out</b>
<br><br>
<img src="media/demo.gif" width="100%" alt="Demo of GNotch expanding from the screen edge to show the hover mini-player, app and browser tab switcher, display mode switcher, and full music player">
<br><br>
Hover the pull-handle to open the Liquid Glass dock. Pop out the mini-player, switch windows and browser tabs, toggle multi-monitor layouts, or open the full ad-free music search — then let it tuck back automatically.
</td>
<td align="center" valign="top" width="50%">
<b>Clean Liquid Glass settings</b>
<br><br>
<img src="media/settings.png" width="100%" alt="GNotch settings panel on Windows">
<br><br>
Toggle Start with Windows, pick English or Vietnamese, anchor to the left or right edge, choose Dark / Light / System themes, enable or disable ad-free music sources, and check for updates.
</td>
</tr>
</table>

## Build from source

Requirements: [Node.js](https://nodejs.org/), [Rust](https://rustup.rs/), Visual Studio Build Tools (C++), and WebView2 (preinstalled on Windows 10/11).

```powershell
git clone https://github.com/Phamtuankiet17/GNotch.git
cd GNotch
npm install
npm run dev      # run in development mode
npm run build    # build NSIS installer in src-tauri/target/release/bundle/nsis
```

To run the Rust unit & security test suite:

```powershell
cd src-tauri
cargo test
```

## Uninstall

Open **Settings → Apps → Installed apps**, find **GNotch**, and click **Uninstall**.

To also remove cached app data (`yt-dlp.exe` and settings):

```powershell
Remove-Item -Recurse -Force "$env:APPDATA\com.gnotch.app"
```

## Contributing

Contributions are welcome! If you run into a bug, a broken music source, or have a feature idea, feel free to open an issue or pull request.

## License

[MIT](https://github.com/Phamtuankiet17/GNotch/blob/main/LICENSE) — GNotch is free and open-source.
