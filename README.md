<p align="center">
  <img src="app/assets/logo.png" alt="Awilmaka logo" width="140">
</p>

<h1 align="center">Awilmaka · Sticker Studio</h1>

<p align="center">
  Create <b>real animated WhatsApp stickers</b> and <b>videos with audio</b> from your videos, images and GIFs.<br>
  A native desktop app written in Rust for Windows, macOS and Linux.
</p>

<p align="center">
  <b>English</b> · <a href="README.es.md">Español</a>
</p>

<p align="center">
  <a href="https://github.com/vgarcias/Awilmaka/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/vgarcias/Awilmaka?include_prereleases&label=download"></a>
  <a href="https://github.com/vgarcias/Awilmaka/actions/workflows/release.yml"><img alt="Build" src="https://github.com/vgarcias/Awilmaka/actions/workflows/release.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
</p>

![Awilmaka home screen](docs/screenshots/home.png)

> The interface is currently in Spanish.

## Features

Awilmaka has three ways to create content, plus an editor:

| Module | What it does | Outputs |
|---|---|---|
| **Video to sticker** | Pick a fragment of a video and turn it into an animated sticker. The original audio is kept in a separate MP4. | Animated sticker · Video with audio · Sticker sound |
| **Image + audio** | Bring a still image to life with zoom, pan, bounce, camera moves, fades, entry/exit animations and a **pulse synced to the audio volume**. | Animated sticker · Video with audio · Animated GIF |
| **GIF to sticker** | Convert a GIF to a sticker while keeping its frames, frame timings and loop count. | Animated sticker · Animated GIF · Video with audio |
| **Media editor** | Trim with a visual timeline, speed, framing, aspect ratio, size, fps, loop, volume and optimization profile (*Max quality*, *Balanced*, *Light*), with a live preview of the result. | — |

It also includes:

- **Automatic validation**: every export is checked against WhatsApp's official requirements.
- **Automatic size fitting**: stickers are re-encoded at lower quality or fps until they fit within 500 KB.
- **Sticker packs**: generates `contents.json`, a 96×96 tray icon and sticker sounds.
- **Recent exports**: a history of your conversions, with their validation status.
- **Drag and drop** anywhere in the window, plus light and dark themes.
- **Safe exports**: existing files are never overwritten without permission, and cancelling leaves no leftovers.
- **Privacy**: everything is processed locally. Awilmaka uploads nothing and collects no data.

### Sticker vs. video with audio

A WhatsApp sticker is an **animated WebP file and never has sound**. When your source has audio, Awilmaka keeps the audio in an **MP4 video** (H.264 + AAC), which is sent as a regular video, or in a separate **sticker sound** file (`.opus`/`.m4a`).

| | Animated sticker | Video with audio |
|---|---|---|
| Format | WebP, 512×512, transparent background | MP4 · H.264 + AAC |
| Limits | ≤ 500 KB · ≤ 10 s | 16 MB recommended |
| Audio | No | Yes, in sync |

<details>
<summary>WhatsApp requirements checked by the app (source: <a href="https://github.com/WhatsApp/stickers">github.com/WhatsApp/stickers</a>)</summary>

| Requirement | Value |
|---|---|
| Sticker format | WebP (animated for animated stickers), **no audio track** |
| Dimensions | Exactly 512 × 512 |
| Size | ≤ 500 KB animated · ≤ 100 KB static |
| Duration | ≤ 10 s · frames ≥ 8 ms |
| First frame | Must show the complete sticker (WhatsApp stops on it) |
| Pack | 3–30 stickers, animated and static not mixed · 96×96 PNG tray icon ≤ 50 KB |
| Sticker sound | Separate `.opus` (Ogg/Opus) or `.m4a` (AAC) file, ≤ 1 MB, ≤ 10 s, mono recommended |

</details>

## Download

Get the latest version from **[Releases](https://github.com/vgarcias/Awilmaka/releases/latest)**:

| System | File | Notes |
|---|---|---|
| Windows 10/11 (x64) | [⬇ Awilmaka-1.0.0-windows-x64-setup.exe](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-windows-x64-setup.exe) | Installer. No administrator rights required. **FFmpeg included.** |
| Windows (portable) | [⬇ Awilmaka-1.0.0-windows-x64-portable.zip](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-windows-x64-portable.zip) | Unzip and run `awilmaka.exe`. **FFmpeg included.** |
| macOS 11+ (Apple Silicon and Intel) | [⬇ Awilmaka-1.0.0-macos-universal.dmg](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-macos-universal.dmg) | Drag to *Applications*. Requires FFmpeg (see below). |
| Linux (Debian/Ubuntu) | [⬇ Awilmaka-1.0.0-linux-amd64.deb](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-linux-amd64.deb) | `sudo apt install ./Awilmaka-1.0.0-linux-amd64.deb` (installs FFmpeg as a dependency). |
| Linux (other distros) | [⬇ Awilmaka-1.0.0-linux-x86_64.tar.gz](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/Awilmaka-1.0.0-linux-x86_64.tar.gz) | Standalone binary. Requires FFmpeg. |

Each release includes a [`SHA256SUMS.txt`](https://github.com/vgarcias/Awilmaka/releases/download/v1.0.0/SHA256SUMS.txt) file so you can verify your download.

### FFmpeg

Awilmaka uses [FFmpeg](https://ffmpeg.org) as an external program. It must include `libwebp` and an H.264 encoder such as `libx264`.

- **Windows**: already bundled, nothing to do.
- **macOS**: `brew install ffmpeg`
- **Linux**: `sudo apt install ffmpeg`, or your distro's equivalent.

The app looks for FFmpeg in this order: the folder set in **Settings**, next to the executable, in `ffmpeg/bin` next to the executable, and finally on the system `PATH`.

### macOS: first launch

The app is not notarized by Apple. The first time you open it, **right-click → Open**. Alternatively, run:

```sh
xattr -dr com.apple.quarantine /Applications/Awilmaka.app
```

## Building from source

Requirements: [Rust](https://rustup.rs) (stable) and FFmpeg on the `PATH` to run it.

```sh
git clone https://github.com/vgarcias/Awilmaka.git
cd Awilmaka/app
cargo build --release
./target/release/awilmaka
```

On Linux you also need the system libraries for the window and file dialogs:

```sh
sudo apt install libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libgtk-3-dev pkg-config
```

### Command line

```
awilmaka [--page video|imagen|gif|editor|historial|config] [--theme light|dark] [file…]
```

Files passed as arguments are opened directly.

### Tests

```sh
cargo test                 # acceptance and unit tests (require FFmpeg)
cargo test -- --ignored    # large file test (1080p, 2 min)
```

The tests cover video → WebP; video with audio → MP4, checking the audio stays in sync; trimming and speed; image + audio → MP4/WebP/GIF; GIF → WebP, keeping frames and loop count; Opus sticker sound; damaged files; cancelling without leftovers; no overwriting; preview; and packs.

## Architecture

```
app/src/
  lib.rs            UI-independent engine (crate `awilmaka`)
  whatsapp.rs       official requirements (single source of truth)
  engine/
    mod.rs          FFmpeg/FFprobe discovery, capabilities, readable errors
    probe.rs        media analysis with FFprobe (rotation, audio, GIF/WebP)
    container.rs    native GIF and WebP readers (frames, timings, loops, alpha)
    edit.rs         edit settings and filters (trim, speed, framing, aspect)
    animate.rs      image animation in Rust (zoom, pan, bounce, camera, fades, audio pulse)
    export.rs       independent profiles: StickerWebp, VideoMp4, Gif, StickerSound
    job.rs          execution with progress, cancellation and temp files
    preview.rs      result previews, thumbnails and decoding
    validate.rs     automatic validation after every export
  config.rs         preferences (local JSON)
  history.rs        conversion history (local JSON)
  files.rs          supported types, opening files in the system, temp files
  pack.rs           sticker packs (contents.json, tray.png, sounds)
  main.rs, ui/      egui interface
app/tests/engine.rs acceptance tests with real FFmpeg
packaging/          Windows installer (Inno Setup), macOS Info.plist, Linux .desktop
```

**Design decisions**

- **FFmpeg as an external process** rather than linking `ffmpeg-next`: the app builds the same way on all three platforms without headers or linking, and keeps FFmpeg's LGPL/GPL license separate. An FFmpeg crash can't take the app down, and cancelling a job simply kills the process.
- **egui** rather than a web stack: all Rust, a single binary, and no IPC bridge.
- **Standard threads** rather than an async runtime: the work is child processes and pipes, so the UI never blocks.

## Releases (maintainers)

The [`release.yml`](.github/workflows/release.yml) workflow builds every package. To publish a version:

```sh
git tag v1.0.0
git push origin v1.0.0
```

Running it manually (*Run workflow*) builds the packages as artifacts without publishing a release.

## Privacy

All processing happens on your computer. Awilmaka only stores your preferences and conversion history in the local configuration folder (`%APPDATA%\Awilmaka`, `~/Library/Application Support/Awilmaka` or `~/.config/Awilmaka`).

## Requesting changes

This repository does not accept pull requests. Any change, fix or improvement must be requested through an issue: [Open an issue](https://github.com/vgarcias/Awilmaka/issues/new).

## License

Awilmaka is released under the [MIT License](LICENSE).

FFmpeg is not part of this code. It is used as an external program and keeps its own license (LGPL/GPL, depending on the build). The Windows packages bundle a GPL build of FFmpeg with its license and a link to its source code in the `ffmpeg/` folder.

WhatsApp is a trademark of WhatsApp LLC. Awilmaka is an independent project with no affiliation to WhatsApp or Meta.
