# Duck Image

A fast, native Windows image, animation, and video viewer built with Rust and egui/eframe.

Duck Image is a local desktop app: it has no accounts, telemetry, or background uploads.

## Features

- **Gallery** with search, media-type filters, favorites, sort options, and multi-select.
- **Viewer** with zoom/pan, rotate, flip, filmstrip navigation, fullscreen, slideshow, and file info.
- **Transforms and export**: resize, save a copy, copy frame to clipboard, export current frame, and save resized image.
- **Animation and video**: animated GIF, APNG, and animated WebP playback plus real-time video playback with audio and speed control through the bundled FFmpeg binaries (`ffmpeg.exe`, `ffprobe.exe`).
- **Wide format support**: JPG, PNG, WebP, AVIF, HEIC/HEIF, GIF/APNG, BMP, TIFF, ICO, TGA, PNM, DDS, HDR, EXR, QOI, Farbfeld, PSD, JPEG 2000, PCX, SGI, XBM, XPM, DPX, FITS, and common video containers.
- **Memory-conscious viewing**: large still images are released from the CPU after upload to the GPU and decoded again only when you copy, export, or resize them.
- **Isolated viewer windows**: double-clicking or opening media in the gallery launches a separate viewer process, so multiple images/videos can be open side by side.
- **Library tools**: sort by name/size/date, show in Explorer, Open with, move to Recycle Bin, and copy the file path.
- **Settings and integration**: persistent settings/favorites/recents (`data\settings.json` next to the executable), optional Windows file-type registration (`tools\register-file-types.ps1`), default-app settings shortcut, and desktop background option.
- **Per-user installer**: custom Rust setup stub with an embedded zlib payload; no admin rights required. Installs to `%LOCALAPPDATA%\Programs\Duck Image`, creates Desktop/Start Menu shortcuts, and registers an uninstall entry under `HKCU`.

## Requirements

- Windows 10/11 x64.
- PowerShell and Python (only for the installer packaging script).
- Rust (Windows GNU toolchain) and FFmpeg, bootstrapped locally by `tools\bootstrap.ps1`.

## Getting started

Bootstrap the local toolchain, fetch FFmpeg, and vendor crates (first run needs network access and writes only inside this repository), then build and package:

```powershell
# Download/install Rust, FFmpeg, and vendored crates into this folder.
# The first run needs network access and writes only inside this repository.
powershell -NoProfile -ExecutionPolicy Bypass -File tools\bootstrap.ps1

# Build (offline, using the local toolchain and vendor folder)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\duck.ps1 build --locked --offline

# Run unit tests (FFmpeg-backed tests skip themselves if binaries are absent)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\duck.ps1 test --locked --offline

# Package the release into .\Duck Image
powershell -NoProfile -ExecutionPolicy Bypass -File tools\package.ps1

# Build the per-user installer .\Duck Image Setup.exe
powershell -NoProfile -ExecutionPolicy Bypass -File tools\build-installer.ps1

# Launch the packaged app (the packaged launcher or duck-image.exe directly)
.\Duck Image\Duck Image.cmd
```

Toolchains, download caches, vendored crates, FFmpeg binaries, setup installers, `.cmd`
launchers, and packaged outputs are intentionally not tracked in git. `tools\bootstrap.ps1`
recreates the dependencies locally. If you
prefer a standard crates.io build (for example in CI), remove `.cargo\config.toml`
before running `cargo test --locked`; the workflows under `.github\workflows\` show both
the offline local build and the online CI build.

## Sending feedback

Use **Send feedback** in the app (Help menu or Settings) to report a bug or request a
feature:

1. Write a short message. Empty messages show an inline validation hint.
2. Optionally include diagnostics: app version, OS architecture, Windows build, theme,
   and the current media format/dimensions/category.
3. Choose **Open GitHub issue** to copy the report and open a prefilled
   `github.com/DuckQuack1084/DuckImage` issue page in your browser, or **Copy report**
   to copy it for any other channel.

Nothing is sent automatically. You review and submit the issue yourself on GitHub, which
requires a GitHub account. The diagnostics never include file names, paths, or image
contents; only a sanitized last error message is appended when one exists. If a report is
too long to prefill in a URL, the issue page opens with the title and the full report is
still copied to your clipboard for pasting.

Please report security vulnerabilities privately as described in [SECURITY.md](SECURITY.md).

## Performance

The benchmark harness in `tests/benchmarks/performance/` measures startup, first painted frame,
memory, CPU time, folder navigation, and AVIF/HEIC support against Microsoft Photos on the same
machine. Latest results are in `tests/benchmarks/performance/results/latest.md`. In v0.2,
releasing large still-image CPU buffers after GPU upload reduced 24 MP private bytes from
308.8 MB to 216.8 MB (about 30%) and working set from 181.9 MB to 90.5 MB in the benchmark
environment, while folder navigation and modern-format support remain fast.

## License

Duck Image is open source under the [MIT License](LICENSE).

Copyright (c) 2026 DuckQuacky1084.

### Third-party notices

- **FFmpeg / FFprobe**: release packages and the installer bundle Windows binaries from
  the [gyan.dev FFmpeg builds](https://www.gyan.dev/ffmpeg/builds/) (`ffmpeg-release-essentials.zip`).
  Those builds are licensed under the GNU General Public License v3.0; the license text
  is included in the package as `binaries\FFmpeg-LICENSE.txt`. FFmpeg is a separate
  program aggregated with Duck Image and is invoked as an external process. Corresponding
  FFmpeg source is available from <https://git.ffmpeg.org/ffmpeg.git> and from the build
  provider listed on gyan.dev.
- **Lucide icons**: see `assets/icons/LICENSE.txt` (bundled in packages as
  `icons-LICENSE.txt`).
- **Rust crates**: dependency licenses are declared in their crate manifests and
  `Cargo.lock`; see `vendor/` after bootstrapping for full texts.

## Repository layout

| Path | Purpose |
| --- | --- |
| `src/` | Application source (`app.rs`, `pages.rs`, `panels.rs`, `library.rs`, `media.rs`, `video.rs`, `audio.rs`, `theme.rs`, `ui.rs`, `main.rs`). |
| `assets/` | App icon (`app-icon.svg` source and rendered PNG/ICO) and UI icons (Lucide SVG/PNG) and licenses. |
| `tools/` | Bootstrap/build/test/package scripts, icon tools, and the Rust installer/uninstaller in `tools/installer/`. |
| `tools/installer/` | Self-contained setup stub and `duck-uninstaller` source. |
| `docs/feedback-design.md` | Feedback, toast, progress, and error-message design guide and implemented dialog flow. |
| `tests/benchmarks/performance/` | Duck Image vs Microsoft Photos benchmark harness (`Compare-Photos.ps1`) and results. |
| `.github/` | Issue templates and CI/release workflows. |
| `Cargo.toml`, `Cargo.lock` | Rust package manifest and locked dependencies. |
| `.cargo/config.toml` | Local target dir and vendored/offline build configuration. |
| `.gitignore` | Excludes toolchains, caches, vendored crates, FFmpeg binaries, and packaged outputs. |
