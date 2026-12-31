# Installing Rift

## Install the beta

The archive is for Linux x86-64 with glibc 2.39 or newer, such as Arch Linux or Debian 13. The v0.1.0 download starts only where OpenSSL 4 is installed, so on Debian 13 [build it from source](#build-from-source) until the next beta.

Rift needs WebKitGTK 4.1, GTK 3, SDL 2 and bubblewrap:

```sh
# Arch Linux
sudo pacman -S --needed webkit2gtk-4.1 gtk3 sdl2-compat bubblewrap
# Debian 13
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libsdl2-2.0-0 bubblewrap
```

Download the archive and `SHA256SUMS` from [the release](https://github.com/arthur-devv/rift/releases/tag/rift-v0.1.0) into one folder, then:

```sh
sha256sum -c SHA256SUMS
tar -xzf rift-0.1.0-linux-x86_64.tar.gz
./rift-0.1.0-linux-x86_64/bin/rift
```

[Configure your library](GUIDE.md#library-setup) before playing. Rift reads `~/.config/retro/retro/library.json`, the same file as Retro. To look around without games of your own, add `--config rift-0.1.0-linux-x86_64/share/doc/rift/examples/sample/library.json`.

Discover starts empty. Choose **Refresh catalogue** to look on GitHub. A GitHub account is optional; without one, the search is slow and downloads are counted only for projects you open.

## Update or uninstall

Back up [your configuration](GUIDE.md#backups) first. To update, unpack the new archive beside the old one, check `./bin/rift --version`, then delete the old folder.

To remove Rift, delete its folder. Its own data is in `~/.local/share/rift`, including native versions you installed and backups of their saves. Your configuration, covers, ROMs and emulator saves are kept elsewhere, and so are the emulators Rift installed: uninstall those under **Emulators** first if you no longer want them.

## Build from source

You need a current stable Rust, Node.js 22 or newer, a C compiler, Perl, pkg-config, and the development files of WebKitGTK 4.1 and SDL 2.

```sh
# Arch Linux
sudo pacman -S --needed base-devel rust nodejs npm python webkit2gtk-4.1 sdl2-compat perl
# Debian 13, with Rust from rustup.rs and Node.js from nodejs.org
sudo apt install build-essential pkg-config perl python3 libwebkit2gtk-4.1-dev libsdl2-dev
```

```sh
npm --prefix rift/ui ci
rift/package.sh
```

The archive is written to `rift/target/package`.

## Retro, the earlier version

Retro v1.0.0 is the Qt app that Rift replaces. It is still available, can be installed beside Rift and shares its library, progress and covers. [Download](https://github.com/arthur-devv/rift/releases/tag/v1.0.0) · [Its installation guide](https://github.com/arthur-devv/rift/blob/v1.0.0/docs/INSTALL.md)

### Build it from source

The Qt code is still in this repository, in `src/` and `qml/`. Install its [runtime dependencies](https://github.com/arthur-devv/rift/blob/v1.0.0/docs/INSTALL.md#runtime-dependencies) and the build tools for your distribution.

| Distribution | Additional packages |
| --- | --- |
| Arch Linux | `base-devel cmake ninja pkgconf python` |
| Debian 13 | `build-essential cmake ninja-build pkg-config python3 qt6-base-dev qt6-declarative-dev libsdl2-dev` |

Use GCC or Clang with C++17, CMake 3.21+, Ninja and pkg-config. Tests require Python 3.9+ and Qt Test. Other Linux distributions are untested.

From a checkout, run the following commands.

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
ctest --test-dir build --output-on-failure
cmake --install build --prefix "$HOME/.local"
"$HOME/.local/bin/retro" --version
```

Add `~/.local/bin` to your desktop session’s `PATH` to use the application menu. For development, `./run` loads QML from the checkout. To build an archive, run `cpack --config build/CPackConfig.cmake -B dist`. Packaging uses Python 3.9+ to remove local account metadata.

It links dynamically to Qt 6 under the [GNU LGPL v3](licenses/LGPL-3.0-only.txt). See the [GNU GPL v3](licenses/GPL-3.0-only.txt) and [third-party notices](THIRD-PARTY-NOTICES.md) for terms and how to replace Qt.
