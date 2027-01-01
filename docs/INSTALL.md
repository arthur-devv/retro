# Installing Rift

[Linux](#linux) · [Windows](#windows) · [Build from source](#build-from-source)

Rift through 0.6.0 needs one more manual upgrade to a version with automatic updates. After that, official packages check for signed updates on launch and hourly while open. Change this in **Settings → Downloads → Update Rift automatically**. Keep the app in a folder you can write to. The instructions below also work for manual upgrades.

## Linux

### AppImage (recommended)

One file for Linux x86-64 with glibc 2.36 or newer, such as Ubuntu 24.04, Debian 12, Fedora or Arch Linux. It brings its own GTK, WebKit and SDL. Releases after 0.7.0 have one.

1. [Download `Rift-x86_64.AppImage`](https://arthur-devv.github.io/rift/?os=linux#download) and keep it in a folder you can write to, such as `~/Applications`.
2. Allow it to run as a program in the **Properties** of the file, or with `chmod +x Rift-x86_64.AppImage`.
3. Open it.

To check the download, get `SHA256SUMS` from the same release and run `sha256sum -c --ignore-missing SHA256SUMS`. If your system has no FUSE, start it with `./Rift-x86_64.AppImage --appimage-extract-and-run`. Setup programs of some native games also need bubblewrap, and some downloads need bsdtar. Rift tells you when one is missing.

**Coming from the archive?** Close Rift and open the AppImage. It uses the same library, progress, covers, settings and saves, because none of them are in the folder you unpacked. Delete that folder when you are happy. An entry in the application menu then follows the next time you start the AppImage.

### Archive

For advanced users. It uses the WebKitGTK 4.1, GTK 3, SDL 2 and bubblewrap of your distribution, with glibc 2.36 or newer:

```sh
# Arch Linux
sudo pacman -S --needed webkit2gtk-4.1 gtk3 sdl2-compat bubblewrap
# Debian 13
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0t64 libsdl2-2.0-0 bubblewrap
```

Download the archive and `SHA256SUMS` from [the release](https://github.com/arthur-devv/rift/releases/tag/rift-v0.7.0) into one folder, then:

```sh
sha256sum -c --ignore-missing SHA256SUMS
tar -xzf rift-0.7.0-linux-x86_64.tar.gz
./rift-0.7.0-linux-x86_64/bin/rift
```

The first time, Rift asks for your games folder and [sets up your library](GUIDE.md#library-setup). If you have used Retro, its library is already there. To find Rift in your application menu, turn on **Settings → General → Show Rift in the application menu**. To look around without games of your own, add `--config rift-0.7.0-linux-x86_64/share/doc/rift/examples/sample/library.json`.

Discover starts empty. Choose **Refresh catalogue** to look on GitHub. A GitHub account is optional; without one, the search is slow and downloads are counted only for projects you open.

### Update or uninstall

Back up [your configuration](GUIDE.md#backups) first. To update the AppImage manually, replace the file with the new one. For the archive, unpack the new one beside the old one, check `./bin/rift --version`, then delete the old folder. An entry in the application menu follows when you start the new version.

To remove Rift, turn off its entry in the application menu and delete the AppImage or its folder. Its own data is in `~/.local/share/rift`, including native versions you installed and backups of their saves. Your configuration, covers, ROMs and emulator saves are kept elsewhere, and so are the emulators Rift installed: uninstall those under **Emulators** first if you no longer want them.

## Windows

The Windows version is experimental and testing on real PCs is limited. You need 64-bit Windows 10 or 11 on an x86-64 PC. Download one of these from [Rift's releases](https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true), with `SHA256SUMS-windows` from the same release:

| File | Use it to |
| --- | --- |
| `Rift_VERSION_x64-setup.exe` | Install Rift for your user account, with a Start menu entry |
| `Rift_VERSION_x64-portable.zip` | Run Rift from a folder, without installing it |

The files are not signed, so Windows may warn you before opening them. To check a download first, run this in PowerShell in its folder and compare the result with the line for that file in `SHA256SUMS-windows`:

```powershell
Get-FileHash .\Rift_*_x64-*
```

- **Installer.** Run it, then open Rift from the Start menu. It downloads Microsoft's [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if it is missing.
- **Portable.** Right-click the ZIP, choose **Extract All**, then open `rift.exe` in the `portable` folder. Keep its files together. Install WebView2 yourself if it is missing.

Both keep your settings and data in AppData. The first time, Rift asks for your games folder. [Where it keeps the library](WINDOWS.md#library-and-saves)

### Update or uninstall on Windows

Close Rift and back up `%APPDATA%\rift` and `%LOCALAPPDATA%\rift` first.

- **Installer.** Run the newer installer to update manually. To remove Rift, use **Settings → Apps** in Windows.
- **Portable.** Extract the newer ZIP to a new folder, then delete the old one. To remove Rift, delete its folder.

Your ROMs are never removed. Native versions and emulators that Rift installed are in `%LOCALAPPDATA%\rift`.

## Build from source

On Windows, follow the [Windows guide](WINDOWS.md#build-and-test-on-windows). On Linux, you need a current stable Rust, Node.js 22 or newer, a C compiler, Perl, pkg-config, and the development files of WebKitGTK 4.1 and SDL 2.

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

The archive is written to `rift/target/package`. On Debian 12, `rift/appimage.sh` then makes the AppImage.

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
