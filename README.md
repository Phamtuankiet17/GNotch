# GNotch

Lightweight, always-on-top Liquid Glass edge notch for Windows built with Tauri + Rust.

## Download & Install (Windows)

1. Go to [Latest Release](https://github.com/Phamtuankiet17/GNotch/releases/latest) and download `GNotch_*_x64-setup.exe`.
2. Run the installer — no Node.js, Rust, or Docker required.
3. GNotch auto-updates automatically whenever a new build is published, and downloads `yt-dlp` on first YouTube search if not already installed.

## Features

- **Auto-hiding edge notch:** tucks into the left/right screen edge, drags vertically to reposition, expands smoothly on hover, and auto-collapses 2s after the pointer leaves.
- **Ad-free multi-source music player:** search & stream via YouTube (`yt-dlp`), local Music folder, Audius, and Internet Archive; includes queue, favorites, playlists, playback speed (`0.5x–2x`), hover mini-player with cover art + seekable progress bar, and Windows SMTC external media controls (Spotify, browsers, etc.).
- **Quick app/window switcher:** hover to pop out a vertical icon-only rail (max 3 visible, smooth wheel scroll) with real Win32 app icons.
- **Customizable:** Dark/Light/System Liquid Glass theme with Aurora Prism rim, English & Vietnamese language switch, left/right edge, start with Windows, system tray icon, auto-updater.

## Development

Requirements: Node.js, Rust (`rustup`), Visual Studio Build Tools (C++), WebView2, and `yt-dlp` (optional, for YouTube playback).

```powershell
npm install
npm run dev          # run in dev mode
npm run build        # build NSIS installer in src-tauri/target/release/bundle/nsis
```

## Project Structure

- `src/` – Vanilla HTML/CSS/JS frontend (`index.html`, `style.css`, `main.js`, `music.js`)
- `src-tauri/src/main.rs` – Window bounds, vertical drag, tray icon, autostart, local search, Tauri commands
- `src-tauri/src/win.rs` – Win32 window listing, real icon extraction, window activation, always-on-top enforcement
- `src-tauri/src/media.rs` – Windows SMTC external media control & `yt-dlp` YouTube integration
