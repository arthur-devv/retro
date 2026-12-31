# Installing Retro

[Download Retro v1.0.0](https://github.com/arthur-devv/retro/releases/tag/v1.0.0) for **Arch Linux** or **Debian 13** on x86-64. Each build uses its distribution’s shared libraries. Use the matching archive even if another distribution has the same CPU architecture. Include your archive filename when reporting a problem.

## Runtime dependencies

Retro needs Wayland or X11, Qt 6.6+ and SDL 2.24+. Controller input requires an SDL-mapped controller. The commands below include Wayland and WebP support.

**Arch Linux**

```sh
sudo pacman -Syu --needed qt6-base qt6-declarative qt6-5compat qt6-svg \
  qt6-wayland qt6-imageformats sdl2-compat ttf-dejavu
```

**Debian 13**

```sh
sudo apt update
sudo apt install fonts-dejavu-core libqt6concurrent6 qt6-qpa-plugins qml6-module-qtqml qml6-module-qtqml-models \
  qml6-module-qtquick qml6-module-qtquick-window \
  qml6-module-qtqml-workerscript qml6-module-qt-labs-folderlistmodel \
  qml6-module-qt5compat-graphicaleffects qt6-svg-plugins qt6-wayland \
  qt6-image-formats-plugins libsdl2-2.0-0
```

## Verify and extract

Download [SHA256SUMS](https://github.com/arthur-devv/retro/releases/download/v1.0.0/SHA256SUMS) alongside your archive. In that directory, run the following command.

```sh
sha256sum --ignore-missing -c SHA256SUMS
```

Continue only if your archive reports **OK**. Extract it into a fresh directory. Both packages use the same folder name.

**Arch Linux**

```sh
tar -xzf retro-1.0.0-arch-linux-x86_64.tar.gz
```

**Debian 13**

```sh
tar -xzf retro-1.0.0-debian13-x86_64.tar.gz
```

[Configure your library](GUIDE.md#library-setup) before playing. To start Retro, run the following commands.

```sh
cd retro-1.0.0-Linux-x86_64
./bin/retro --check
./bin/retro
```

The commands in the guide use `retro` for brevity. For an unpacked archive, use `./bin/retro` from this folder.

## Build from source

Install the runtime dependencies above and the build tools for your distribution.

| Distribution | Additional packages |
| --- | --- |
| Arch Linux | `base-devel cmake ninja pkgconf python` |
| Debian 13 | `build-essential cmake ninja-build pkg-config python3 qt6-base-dev qt6-declarative-dev libsdl2-dev` |

Use GCC or Clang with C++17, CMake 3.21+, Ninja and pkg-config. Tests require Python 3.9+ and Qt Test. Other Linux distributions are untested.

From a checkout or the extracted [source archive](https://github.com/arthur-devv/retro/releases/download/v1.0.0/retro-1.0.0-source.tar.gz), run the following commands.

```sh
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release
cmake --build build
ctest --test-dir build --output-on-failure
cmake --install build --prefix "$HOME/.local"
"$HOME/.local/bin/retro" --version
```

Add `~/.local/bin` to your desktop session’s `PATH` to use the application menu. For development, `./run` loads QML from the checkout. To build an archive, run `cpack --config build/CPackConfig.cmake -B dist`. Packaging uses Python 3.9+ to remove local account metadata.

Retro links dynamically to Qt 6 under the [GNU LGPL v3](licenses/LGPL-3.0-only.txt). See the [GNU GPL v3](licenses/GPL-3.0-only.txt) and [third-party notices](THIRD-PARTY-NOTICES.md) for terms and how to replace Qt.

## Update or uninstall

Back up [your configuration](GUIDE.md#backups) before upgrading.

- **Archive.** Extract a new copy to a separate directory and check `./bin/retro --version`. Remove the old directory when you no longer need it.
- **From v0.1.0.** Your progress, favourites and covers carry over. Scanned games now show tidied titles and may pick up covers from your ROM folders. Add `"titles": "file"` to a console to keep file names.
- **Source.** Rebuild and reinstall using the same prefix. To uninstall from the default per-user prefix above, remove only the following files and directory.

```text
~/.local/bin/retro
~/.local/share/applications/retro.desktop
~/.local/share/icons/hicolor/scalable/apps/retro.svg
~/.local/share/doc/Retro/
```

Your configuration, covers, ROMs and emulator saves are separate from these application files. So are the emulators Retro installed: uninstall them under **Emulators** first if you no longer want them.

## Rift beta

The archive is for Linux x86-64 with glibc 2.39 or newer, such as Arch Linux or Debian 13. It needs WebKitGTK 4.1, GTK 3, SDL 2 and bubblewrap:

```sh
# Arch Linux
sudo pacman -S --needed webkit2gtk-4.1 gtk3 sdl2-compat bubblewrap
# Debian 13
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libsdl2-2.0-0 bubblewrap
```

Download the archive and `SHA256SUMS` from [the release](https://github.com/arthur-devv/retro/releases/tag/rift-v0.1.0) into one folder, then:

```sh
sha256sum -c SHA256SUMS
tar -xzf rift-0.1.0-linux-x86_64.tar.gz
./rift-0.1.0-linux-x86_64/bin/rift
```

Rift reads the same `~/.config/retro/retro/library.json` as Retro. To look around without games of your own, add `--config rift-0.1.0-linux-x86_64/share/doc/rift/examples/sample/library.json`.

Discover starts empty. Choose **Refresh catalogue** to look on GitHub. A GitHub account is optional; without one, the search is slow and downloads are counted only for projects you open.

To remove Rift, delete the folder. Its own data is in `~/.local/share/rift`, including native versions you installed and backups of their saves.

### Build Rift from source

You need a current stable Rust, Node.js 22 or newer, a C compiler, pkg-config, and the development files of WebKitGTK 4.1, SDL 2 and OpenSSL.

```sh
# Arch Linux
sudo pacman -S --needed base-devel rust nodejs npm python webkit2gtk-4.1 sdl2-compat openssl
# Debian 13, with Rust from rustup.rs and Node.js from nodejs.org
sudo apt install build-essential pkg-config python3 libwebkit2gtk-4.1-dev libsdl2-dev libssl-dev
```

```sh
npm --prefix rift/ui ci
rift/package.sh
```

The archive is written to `rift/target/package`.
