<p align="center">
  <img src="rift/ui/public/logo.svg" width="96" height="96" alt="Rift logo">
</p>

<h1 align="center">Rift</h1>

<p align="center">A controller-friendly game launcher for Linux with experimental Windows x64 support.<br>One library for your emulated games and their native PC versions.</p>

<p align="center">
  <strong><a href="https://github.com/arthur-devv/rift/releases/tag/rift-v0.1.1">Download the Linux beta</a></strong> ·
  <a href="docs/GUIDE.md">Docs</a> ·
  <a href="https://github.com/arthur-devv/rift/discussions">Discussions</a> ·
  <a href="https://github.com/arthur-devv/rift/issues/new/choose">Report a bug</a>
</p>

![Rift's library: four rows of game covers from many consoles.](docs/images/library.png)

Rift puts the games from all your ROM folders on one shelf. It installs the emulators they need, finds recompilations, decompilations and ports of the games you have, and lets you choose how to play each one.

> [!WARNING]
> **Rift is in beta.** Expect bugs and changes. Back up your configuration and saves before you try it.

## Features

- **Every way to play, on one page.** A game's page shows emulation next to its native versions, with downloads, supported systems and maturity. Rift recommends one and says why.
- **Discover native versions.** Search GitHub for recompilations, decompilations and ports, matched to the games you have.
- **Emulators taken care of.** On Linux, install, update and start standalone emulators for 22 consoles without leaving Rift. [What has been tested](docs/EMULATORS.md#what-has-been-tested)
- **Made for a controller.** Browse and launch with a gamepad, keyboard or mouse.
- **Tidy by itself.** Rift cleans up dump-set file names and uses the artwork already in your ROM folders.
- **Track your progress.** Play time, and a status for each game from not started to mastered.
- **Complete a series.** See which releases you are missing and keep a wishlist.
- **Save backups** for native versions, before and after you play.

| Choose how to play | Discover native versions |
| --- | --- |
| ![Ocarina of Time's page, with emulation and two native versions to choose from.](docs/images/game-page.png) | ![Discover, showing native versions matched to games in the library.](docs/images/discover.png) |
| **Pick up where you left off** | **Complete your collections** |
| ![Home, with recent games, new games and play time.](docs/images/home.png) | ![Collections, showing progress across 25 series.](docs/images/collections.png) |

## Install

[Linux x86-64](#linux-x86-64) · [Windows x64 (experimental)](#windows-x64-experimental)

### Linux x86-64

Rift runs on **Linux x86-64** with glibc 2.39 or newer, such as Arch Linux or Debian 13.

1. Install what it needs.

   ```sh
   # Arch Linux
   sudo pacman -S --needed webkit2gtk-4.1 gtk3 sdl2-compat bubblewrap
   # Debian 13
   sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libsdl2-2.0-0 bubblewrap
   ```

2. Download the archive and `SHA256SUMS` from [the release](https://github.com/arthur-devv/rift/releases/tag/rift-v0.1.1) into one folder.
3. Check it, unpack it and start Rift.

   ```sh
   sha256sum -c SHA256SUMS
   tar -xzf rift-0.1.1-linux-x86_64.tar.gz
   ./rift-0.1.1-linux-x86_64/bin/rift
   ```

[Build from source, update or remove Rift on Linux](docs/INSTALL.md)

### Windows x64 (experimental)

**The current Linux beta has no Windows downloads.** The Windows build has been tested under Wine and still needs verification on Windows hardware. For now, use an unsigned test build or [build it on Windows](docs/WINDOWS.md#build-and-test-on-windows). Once verified, the next [release](https://github.com/arthur-devv/rift/releases) will include both formats below.

Use Windows 10 or 11 x64 with the [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download). Rift uses WebView2 to display its interface.

- **Installer** — Run `Rift_VERSION_x64-setup.exe` for your user account, then open Rift from Start. If WebView2 is missing, the installer needs internet access to download it.
- **Portable ZIP** — Install WebView2 first if needed. Right-click `Rift_VERSION_x64-portable.zip`, choose **Extract All**, then open `portable\rift.exe`. Keep all files together, including `WebView2Loader.dll` if present. The ZIP skips installation but still stores settings and data in AppData.

**Current limits.** Automatic emulator downloads are limited to DuckStation, melonDS and xemu. For other emulators, use an existing Windows installation. Linux guided ports, sandboxed setup programs, GPU telemetry and `--shot` are unavailable. You can link a separately prepared Windows recompilation by selecting its `.exe`. Use copies of your saves for the [hardware testing checklist](docs/WINDOWS.md#native-verification-before-merge).

## Getting started

Rift includes no games. Bring your own, and any firmware an emulator asks for.

On Linux, open the bundled sample to look around first. It needs no emulator.

```sh
cd rift-0.1.1-linux-x86_64
./bin/rift --config share/doc/rift/examples/sample/library.json
```

For your own games:

1. On Linux, save [the example configuration](examples/library.json) as `~/.config/retro/retro/library.json`. On Windows, save the [Windows example](docs/WINDOWS.md#library-and-saves) as `%APPDATA%\rift\library.json`.
2. Set each console's ID, ROM folder and [file extensions](docs/GUIDE.md#library-setup).
3. Run `./bin/rift --check` on Linux or `.\rift.exe --check` from the Windows program folder to confirm each folder, then open Rift. Press **F5** after adding games.
4. Open **Settings → Emulators** and check which emulators are available.
5. Open **Discover** and choose **Refresh catalogue** to look for native versions. A GitHub account is optional, but makes this much faster.

**Projects in Discover are made by other people, and nobody here has reviewed them.** Once installed, they run like any other program on your computer.

## Coming from Retro?

Rift is the new name and the new version of Retro, rewritten in Rust and Tauri. On Linux, it uses the same library, progress and covers, so there is nothing to import. That is also why your settings are still in folders called `retro`.

[Retro v1.0.0](https://github.com/arthur-devv/rift/releases/tag/v1.0.0) stays available, and both can be installed side by side.

## Documentation

- [Installation, updates and removal](docs/INSTALL.md)
- [Library setup, controls and Pegasus imports](docs/GUIDE.md)
- [Emulators, firmware and updates](docs/EMULATORS.md)
- [Troubleshooting](docs/GUIDE.md#troubleshooting) · [Known limits](docs/ARCHITECTURE.md#known-limits) · [Changelog](CHANGELOG.md)

## Contributing

Rift is looking for people to test it, report what breaks and help build it. Start with the [roadmap](ROADMAP.md), a [good first issue](https://github.com/arthur-devv/rift/labels/good%20first%20issue) or [Discussions](https://github.com/arthur-devv/rift/discussions).

Read the [contribution guide](CONTRIBUTING.md) before you open a pull request, and [how Rift works](docs/ARCHITECTURE.md) before you change the code. [Report security problems privately](SECURITY.md).

## Licence and artwork

Rift's own code, documentation and artwork are [MIT licensed](LICENSE). Dependencies keep their [own licences](docs/THIRD-PARTY-NOTICES.md).

Game titles, trademarks and cover art in the screenshots belong to their owners and are **not covered by Rift's licence**. Rift is independent, and is not affiliated with or endorsed by any of them. [Artwork credits](docs/ASSET-OWNERSHIP.md#artwork)
