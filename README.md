# Duck Image

A fast, native Windows image, animation, and video viewer built with Rust and egui/eframe.

## Features

- **Gallery** with search, media-type filters, favorites, sort options, and multi-select.
- **Viewer** with zoom/pan, rotate, flip, filmstrip navigation, fullscreen, slideshow, and file info.
- **Transforms and export**: resize, save a copy, copy frame to clipboard, export current frame, and save resized image.
- **Animation and video**: animated GIF, APNG, and animated WebP playback plus video playback through the bundled FFmpeg binaries (`ffmpeg.exe`, `ffprobe.exe`).
- **Wide format support**: JPG, PNG, WebP, AVIF, HEIC/HEIF, GIF/APNG, BMP, TIFF, ICO, TGA, PNM, DDS, HDR, EXR, QOI, Farbfeld, PSD, JPEG 2000, PCX, SGI, XBM, XPM, DPX, FITS, and common video containers.
- **Isolated viewer windows**: double-clicking or opening media in the gallery launches a separate viewer process, so multiple images/videos can be open side by side.
- **Library tools**: sort by name/size/date, show in Explorer, Open with, move to Recycle Bin, and copy the file path.
- **Settings and integration**: persistent settings/favorites/recents (`data\settings.json` next to the executable), optional Windows file-type registration (`tools\register-file-types.ps1`), default-app settings shortcut, and desktop background option.
- **Per-user installer**: custom Rust setup stub with an embedded zlib payload; no admin rights required. Installs to `%LOCALAPPDATA%\Programs\Duck Image`, creates Desktop/Start Menu shortcuts, and registers an uninstall entry under `HKCU`.

## Requirements

- Windows 10/11 x64.
- PowerShell and Python (only for the installer packaging script).
- Rust (Windows GNU toolchain) and FFmpeg, bootstrapped locally by `tools\bootstrap.ps1`.

## Getting started

The quickest way to run the app is the repository launcher, which bootstraps missing tools, packages the app if needed, and starts it:

```powershell
.\Duck Image.cmd
```

Or run the steps manually:

```powershell
# Download/install Rust, FFmpeg, and vendored crates into this folder
powershell -NoProfile -ExecutionPolicy Bypass -File tools\bootstrap.ps1

# Build (offline, using the local toolchain and vendor folder)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\duck.ps1 build --locked --offline

# Run unit tests
powershell -NoProfile -ExecutionPolicy Bypass -File tools\duck.ps1 test --locked --offline

# Package the release into .\Duck Image
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package.ps1

# Build the per-user installer .\Duck Image Setup.exe
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1
```

Toolchains, download caches, vendored crates, and packaged outputs are intentionally not tracked in git.

## Repository layout

| Path | Purpose |
| --- | --- |
| `src/` | Application source (`app.rs`, `pages.rs`, `panels.rs`, `library.rs`, `media.rs`, `video.rs`, `theme.rs`, `ui.rs`, `main.rs`). |
| `assets/` | UI icons (Lucide SVG/PNG) and licenses. |
| `tools/` | Bootstrap/build/test/package scripts, icon tools, and the Rust installer/uninstaller in `tools/installer/`. |
| `tools/installer/` | Self-contained setup stub and `duck-uninstaller` source. |
| `docs/feedback-design.md` | Feedback, toast, progress, and error-message design recommendations. |
| `tests/benchmarks/performance/` | Duck Image vs Microsoft Photos benchmark harness (`Compare-Photos.ps1`) and results. |
| `Cargo.toml`, `Cargo.lock` | Rust package manifest and locked dependencies. |
| `.cargo/config.toml` | Local target dir and vendored/offline build configuration. |
| `.gitignore` | Excludes toolchains, caches, vendored crates, and packaged outputs. |
