<p align="center">
  <img src="rift/ui/public/logo.svg" width="96" height="96" alt="Rift logo">
</p>

<h1 align="center">Rift</h1>

<p align="center">A controller-friendly game launcher for Linux.<br>One library for your emulated games and their native PC versions.</p>

<p align="center">
  <a href="https://github.com/arthur-devv/rift/releases?q=Rift&amp;expanded=true"><img src="docs/images/download-linux.svg" width="392" alt="Download for Linux. Beta, x86-64"></a>
  <a href="#windows"><img src="docs/images/download-windows.svg" width="392" alt="Download for Windows. Beta, coming soon"></a>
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
> **Rift is in beta.** Expect bugs and changes. Back up `~/.config/retro` and your saves before you try it.

## Features

- **Every way to play, on one page.** A game's page shows emulation next to its native versions, with downloads, supported systems and maturity. Rift recommends one and says why.
- **Discover native versions.** Search GitHub for recompilations, decompilations and ports, matched to the games you have.
- **Emulators taken care of.** Install, update and start standalone emulators for 22 consoles without leaving Rift. [What has been tested](docs/EMULATORS.md#what-has-been-tested)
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

[Linux](#linux) · [Windows](#windows)

### Linux

Rift runs on **Linux x86-64** with glibc 2.39 or newer, such as Arch Linux or Debian 13.

1. Install what it needs.

   ```sh
   # Arch Linux
   sudo pacman -S --needed webkit2gtk-4.1 gtk3 sdl2-compat bubblewrap
   # Debian 13
   sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libsdl2-2.0-0 bubblewrap
   ```

2. Open [Rift's releases](https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true). Under **Assets** of the first one, download the `linux-x86_64.tar.gz` file and `SHA256SUMS` into a new folder.
3. In that folder, check the download, unpack it and start Rift.

   ```sh
   sha256sum -c SHA256SUMS
   tar -xzf rift-*-linux-x86_64.tar.gz
   ./rift-*-linux-x86_64/bin/rift
   ```

[Build from source, update or remove](docs/INSTALL.md)

### Windows

**Coming soon, as a beta.** There is no Windows download yet, because Rift still has to be tested on real Windows PCs. It will appear on [Rift's releases](https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true) for 64-bit Windows 10 and 11, in two forms:

- **Installer.** Run the file ending in `x64-setup.exe`, then open Rift from the Start menu.
- **Portable.** Right-click the file ending in `x64-portable.zip`, choose **Extract All**, then open `rift.exe` in the new folder. It needs Microsoft's [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/), which most Windows PCs already have.

There are no builds for macOS or other processors.

## Getting started

Rift includes no games. Bring your own, and any firmware an emulator asks for.

To look around first, open the bundled sample. It needs no emulator.

```sh
cd rift-*-linux-x86_64
./bin/rift --config share/doc/rift/examples/sample/library.json
```

For your own games:

1. Save [the example configuration](examples/library.json) as `~/.config/retro/retro/library.json`.
2. Set each console's ID, ROM folder and [file extensions](docs/GUIDE.md#library-setup).
3. Run `./bin/rift --check` to confirm each folder, then open Rift. Press **F5** after adding games.
4. Open **Settings → Emulation → Manage emulators** and install the ones your library needs.
5. Open **Discover** and choose **Refresh catalogue** to look for native versions. A GitHub account is optional, but makes this much faster.

**Projects in Discover are made by other people, and nobody here has reviewed them.** Once installed, they run like any other program on your computer.

## Coming from Retro?

Rift is the new name and the new version of Retro, rewritten in Rust and Tauri. It uses the same library, progress and covers, so there is nothing to import. That is also why your settings are still in folders called `retro`.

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
