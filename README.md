<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Grabalo icon">
</p>

<h1 align="center">Grabalo</h1>

<p align="center">
  <b>A native screen recorder for macOS, written in Rust.</b><br>
  Light on your Mac: no Electron, no ffmpeg. Screen, window or area, with system audio and microphone.
</p>

<p align="center">
  <b>English</b> · <a href="README.es.md">Español</a> · <a href="README.pt-BR.md">Português</a>
</p>

<p align="center">
  <a href="https://github.com/diegonella/grabalo/releases/latest"><b>Download for macOS</b></a>
  &nbsp;·&nbsp;
  <a href="#install">Install</a>
  &nbsp;·&nbsp;
  <a href="docs/BENCHMARKS.md">How we measured</a>
  &nbsp;·&nbsp;
  <a href="docs/qa.md">QA checklist (in Spanish)</a>
</p>

<p align="center">
  <img src="docs/screenshot.png" width="320" alt="Grabalo window: capture mode, audio, webcam, delay and the Record button">
</p>

> [!NOTE]
> Grabalo is in early development. What is under **Features** exists today; what is under the **Roadmap** does not yet. The automatic stop notice and the configurable hotkeys have logic tests but little manual testing: if something fails, please open an issue.

## Features

- **Three capture modes**: the full screen, a specific **window**, or an **area** you draw with the mouse (with a visible *Record* button; Enter or a double click also work).
- **Audio**: system audio and microphone, as separate tracks in the same file.
- **Real pause and resume**: the paused span is cut out of the video, no gap.
- **Optional countdown** (3, 5 or 10 s).
- **Global hotkeys**, configurable, that work while any other app is focused (by default `Ctrl+Opt+R` records/stops and `Ctrl+Opt+P` pauses).
- **Menu bar**: a status item with record, pause, stop and open folder.
- **Webcam over the video** (picture-in-picture): circle or square, any corner, adjustable size. The camera only turns on while you record, and an optional floating preview lets you check how you look.
- **Microphone picker**: the built-in one, a headset, USB or Bluetooth. One switch turns all audio on or off.
- **Stays out of your way**: the window can hide while recording, leaving a small floating bar (timer, pause, stop) that you can drag anywhere.
- **Tells you what is missing**: if a permission is denied it explains how to fix it instead of failing silently.
- **After recording**: shows the file in Finder, or opens YouTube's upload page ready to drag it in.
- **Three languages**: Spanish, English and Portuguese. It follows your system language and falls back to English; you can change it in Settings.
- **Formats**: H.264 or HEVC, MP4 or MOV, at 24, 30 or 60 fps. Encoded with `AVAssetWriter`, which uses Apple's encoder (in hardware when the system allows it).
- **It never records itself**: its panel and the area selector stay out of the video.
- **It tells you if a recording stops on its own** (for example, if you close the window you are recording) and keeps what was recorded up to that point.
- **Settings that stick**: output folder, quality, cursor, hotkeys. If the settings file gets corrupted, it starts with defaults and keeps a backup copy.

## Light by design

Grabalo vs **Movavi Screen Recorder** 24.8.3, recording the full screen with system audio:

|                      | Grabalo        | Movavi          | Grabalo uses |
| -------------------- | -------------- | --------------- | ------------ |
| CPU (one core)       | **5.1 %**      | 19.7 %          | 74 % less    |
| Memory               | **62 MB**      | 163 MB          | 62 % less    |
| Recorded resolution  | 3024 × 1964    | ≈ 1512 × 982    | 4× the pixels |

<sub>Apple M5, macOS 26.5. Average of 3 runs of 15 s each (CPU from `ps`, 100 % = one core; Grabalo 4.8–5.4 %, Movavi 19.5–19.8 %). Grabalo: release build, H.264 at 30 fps, native Retina resolution. Movavi: 25 fps, *Scale down Retina* and *SuperSpeed* turned on.</sub>

**Read this before quoting the numbers.** They are honest, but they have limits:

- **Nearly static scene.** ScreenCaptureKit only delivers frames when the screen changes; in this test Grabalo wrote ~13 effective fps. With constantly moving content (a video, an animation) Grabalo's CPU goes up. We have not measured that case yet.
- **One machine, one scene.** Other hardware or content will give different results.
- **Movavi varied between measurements**: an earlier run, with different activity on screen, gave 32 % CPU and 355 MB. We used the three stable runs, which are the most favorable to Movavi.
- Measured with the [`scripts/bench.sh`](scripts/bench.sh) script. Raw data and how to repeat the runs are in [docs/BENCHMARKS.md](docs/BENCHMARKS.md). If your results differ, please open an issue.

## Install

**You need:** a Mac with **macOS 15 or newer** and **Apple Silicon**. It has been tested only on **macOS 26.5**.

With [Homebrew](https://brew.sh):

```sh
brew install --cask diegonella/tap/grabalo
```

Or by hand:

1. Download `Grabalo-…-macos-arm64.zip` from [Releases](https://github.com/diegonella/grabalo/releases/latest).
2. Unzip it and move **Grabalo** to Applications.
3. Open it. The app is signed and notarized by Apple, so macOS opens it without warnings.

Grabalo is a **menu bar app**: it has no Dock icon. Look for the small dot in the menu bar; its menu has *Show Grabalo*, *Record*, *Pause* and *Stop*. The default hotkey to start and stop is `Ctrl+Opt+R`.

### Build from source

You do not need this to use Grabalo. It is for developers, and it takes a few minutes. You do not need to know Rust.

1. **Install Apple's command line tools** (compiler and linker). A window will ask you to confirm:

   ```sh
   xcode-select --install
   ```

2. **Install Rust** (1.90 or newer), then **close and reopen the terminal**:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

3. **Download and build the app.** The first build compiles every dependency and can take several minutes:

   ```sh
   git clone https://github.com/diegonella/grabalo
   cd grabalo
   scripts/bundle.sh
   ```

   It ends by printing the path of the finished app, `target/grabalo.app`. You may see a warning about signing; it is explained [below](#signing-and-permissions-that-come-back).

4. **Open it** (optionally copy it to Applications first):

   ```sh
   cp -R target/grabalo.app /Applications/    # optional
   open target/grabalo.app
   ```

Prefer to skip the `.app`? `cargo run --release -p grabalo` also works, but macOS then grants the permissions to your terminal instead of to Grabalo.

### Permissions

- **Screen Recording** is required. If it is missing, the app says so and shows a button that opens *System Settings → Privacy & Security → Screen Recording*. Turn **Grabalo** on there and **reopen the app**: macOS only applies this permission to apps that start afterwards.
- **Microphone** and **Camera** are asked for the first time you use them. If you deny one, Grabalo tells you and keeps working without it.

### Signing and permissions that come back

This section only applies if you build from source: the release you download is already signed and notarized by Apple.

`scripts/bundle.sh` signs the app with a certificate called `grabalo-dev`. If it does not exist on your Mac it signs *ad-hoc* and prints a warning. That works, but macOS treats every rebuild as a different app and **asks for the Screen Recording permission again each time**. If you only build once, ignore this. If you rebuild often, create the certificate once: *Keychain Access → Certificate Assistant → Create a Certificate…*, name it `grabalo-dev`, type **Code Signing**, and the script will use it from then on.

### Where things live, and uninstalling

- Recordings go to `~/Movies/grabalo` unless you pick another folder in Settings.
- Settings are in `~/Library/Application Support/dev.grabalo.grabalo/`.
- To uninstall, run `brew uninstall --cask grabalo` (or delete `Grabalo.app`) and delete that settings folder. Your recordings are not touched.

### If recording does nothing

First check that **Grabalo** is turned on in *System Settings → Privacy & Security → Screen Recording*, then reopen the app. If it is on and still does nothing, reset the permission and grant it again:

```sh
tccutil reset ScreenCapture dev.grabalo.app
```

There is also a command-line tool to diagnose permissions and record without a UI:

```sh
cargo run -p grabalo-cli -- doctor --request   # permission status
cargo run -p grabalo-cli -- windows            # available windows
cargo run -p grabalo-cli -- record --out test.mp4 --duration 5 --system-audio
```

## Architecture

A Cargo workspace with a hexagonal architecture:

| Crate | Responsibility |
| --- | --- |
| `grabalo-core` | Pure domain, no macOS: session state machine, pause clock, settings and ports. |
| `grabalo-macos` | Adapters: ScreenCaptureKit, `AVAssetWriter`, TCC permissions. |
| `grabalo-cli` | Command-line tool on top of the engine. |
| `grabalo` | Menu bar app built with egui. |

The pipeline is `SCStream → CMSampleBuffer → our own AVAssetWriter` (not `SCRecordingOutput`), because we need control over the timestamps to be able to pause.

## Roadmap

Pending, in rough order: drawing on screen, screenshots and scrolling capture, a recording scheduler, and a trim editor with export (GIF, M4A).

## Thanks and disclaimers

Grabalo is an **independent** project. It has no relationship, affiliation or endorsement with Movavi, and shares no code, icons or assets with any other product. *Movavi* and *Movavi Screen Recorder* are trademarks of their respective owners, mentioned only to describe what the resource comparison was run against.

Grabalo's features are inspired by what screen recorders like that one do, and this README's layout by [Midulive](https://github.com/midudev/midulive)'s.

## License

[GNU GPL v3](LICENSE). If you distribute a modified version, it must remain free software under the same license.
