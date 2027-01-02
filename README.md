<p align="center">
  <img src="rift/ui/public/logo.svg" width="96" height="96" alt="Rift logo">
</p>

<h1 align="center">Rift</h1>

<p align="center">A controller-friendly game launcher for Linux and Windows.<br>One library for your emulated games and their native PC versions.</p>

<p align="center">Use the buttons below for Rift betas. Retro v1.0.0 is the older app, even when GitHub labels it “Latest”.</p>

<p align="center">
  <a href="https://arthur-devv.github.io/rift/?os=linux#download"><img src="docs/images/download-linux.svg" width="392" alt="Download for Linux. Beta, x86-64"></a>
  <a href="https://arthur-devv.github.io/rift/?os=windows#download"><img src="docs/images/download-windows.svg" width="392" alt="Download for Windows. Beta, x86-64"></a>
</p>

<p align="center">
  <strong><a href="https://arthur-devv.github.io/rift/">Official website</a></strong> ·
  <a href="docs/GUIDE.md">Docs</a> ·
  <a href="https://github.com/arthur-devv/rift/discussions">Discussions</a> ·
  <a href="https://github.com/arthur-devv/rift/issues/new/choose">Report a bug</a>
</p>

<p align="center">
  <a href="https://discord.gg/kwhmEfx2vA"><img src="https://img.shields.io/badge/Join_us_on_Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Join us on Discord"></a>
</p>

![Rift's library: four rows of game covers from many consoles.](docs/images/library.png)

Rift puts the games from all your ROM folders on one shelf. It installs the emulators they need, finds recompilations, decompilations and ports of the games you have, and lets you choose how to play each one.

> [!WARNING]
> **Rift is in beta.** Expect bugs and changes. Back up your configuration and saves before you try it.

## Features

- **Every way to play, on one page.** A game's page shows emulation next to its native versions, with downloads, supported systems and maturity. Rift recommends one and says why.
- **Discover native versions.** A list of recompilations, decompilations and ports on GitHub, matched to the games you have. They are downloaded from their developers; Rift hosts no games.
- **See what runs.** Reviews say whether a native version plays great, has problems or won’t run, and on what computer. [Sign in](docs/GUIDE.md#rift-account) to add yours. Accounts are optional.
- **Emulators taken care of.** On Linux, install, update and start standalone emulators for 22 consoles without leaving Rift. [What has been tested](docs/EMULATORS.md#what-has-been-tested)
- **PC games too.** Add any Linux program, or a Windows one with Proton or Wine, beside your emulated games.
- **Made for a controller.** Browse and launch with a gamepad, keyboard or mouse.
- **Tidy by itself.** Rift cleans up dump-set file names, uses the artwork already in your ROM folders, and [finds the covers, logos and descriptions](docs/GUIDE.md#artwork-and-details-for-your-games) that are missing.
- **Track your progress.** Play time, and a status for each game from not started to mastered.
- **Complete a series.** See which releases you are missing and keep a wishlist.
- **Save backups** for native versions and, if you turn it on, emulators, before and after you play.

| Choose how to play | Discover native versions |
| --- | --- |
| ![Ocarina of Time's page, with emulation and two native versions to choose from.](docs/images/game-page.png) | ![Discover, showing native versions matched to games in the library.](docs/images/discover.png) |
| **Pick up where you left off** | **Complete your collections** |
| ![Home, with recent games, new games and play time.](docs/images/home.png) | ![Collections, showing progress across 25 series.](docs/images/collections.png) |

## Install

[Linux](#linux) · [Windows](#windows)

### Linux

Rift runs on **Linux x86-64** distributions with glibc 2.36 or newer, such as Ubuntu 24.04, Debian 12, Fedora and Arch Linux.

1. [Download the AppImage](https://arthur-devv.github.io/rift/?os=linux#download).
2. Allow it to run. In most file managers, open its **Properties** and turn on **Executable as Program**. In a terminal, use `chmod +x Rift-x86_64.AppImage`.
3. Open it. To find Rift in your application menu, turn on **Settings → General → Show Rift in the application menu**.

It brings what it needs and updates itself. Your library, saves and settings are kept outside it. [Other installation methods](docs/INSTALL.md#archive)

[Build from source, update or remove Rift on Linux](docs/INSTALL.md)

### Windows

Rift runs on **64-bit Windows 10 and 11** (x86-64). Open [Rift's releases](https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true). Under **Assets** of the newest one with Windows files, choose a download:

- **Installer (recommended).** Run the file ending in `x64-setup.exe`, then open Rift from the Start menu. It installs for your user account only, and downloads Microsoft's [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if it is missing.
- **Portable.** Right-click the file ending in `x64-portable.zip`, choose **Extract All**, then open `rift.exe` in the `portable` folder. Keep its files together. If Rift does not open, install WebView2 first. Settings and data are still stored in AppData.

**The Windows version is experimental.** Testing on real PCs is limited, so back up your saves first. The files are not signed, so Windows may warn you before opening them. [Check the download, update or remove Rift on Windows](docs/INSTALL.md#windows)

**Current limits.** Automatic emulator downloads are limited to DuckStation, melonDS and xemu. For other emulators, use an existing Windows installation. Sandboxed setup programs, GPU telemetry and `--shot` are unavailable. You can link a separately prepared Windows recompilation by selecting its `.exe`. [Windows guide](docs/WINDOWS.md)

There are no builds for macOS or other processors.

## Getting started

Rift includes no games. Bring your own, and any firmware an emulator asks for.

On Linux, the [archive](docs/INSTALL.md#archive) has a sample to look around in first. It needs no emulator.

```sh
cd rift-*-linux-x86_64
./bin/rift --config share/doc/rift/examples/sample/library.json
```

For your own games:

1. Open Rift and pick your games folder. Rift recognises the consoles in it and shows what it found. [How it tells them apart](docs/GUIDE.md#library-setup)
2. Choose **Add games and install emulators**. Where Rift cannot install an emulator, it says what to do instead.
3. Import firmware for the emulators that ask for it, such as a PlayStation BIOS from your own console.
4. Open **Discover** and choose **Refresh catalogue** to look for native versions. A GitHub account is optional, but makes this much faster.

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
