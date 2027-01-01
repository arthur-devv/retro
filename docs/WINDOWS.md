# Rift on Windows x64

**This is an experimental beta.** [Install it](INSTALL.md#windows) with the installer or the portable ZIP. Every release is built, installed and
started automatically on a GitHub Windows machine, with a made-up game.
Testing on real Windows PCs is limited. The build is unsigned.
Back up your saves first, and [report what you find](https://github.com/arthur-devv/rift/issues/new/choose).

## Build and test on Windows

Use x64 Windows 10 or 11 with WebView2, the Visual Studio C++ desktop tools
and Windows SDK, stable Rust (MSVC), CMake, Perl, Python 3.11+ and Node.js 22+. Run from the repository root in a Developer PowerShell.

```powershell
.\rift\package-windows.ps1 -Test
```

The script installs locked frontend dependencies, builds the UI, runs the
frontend, core, Windows integration and desktop tests, then creates an
unsigned build. Omit `-Test` for packaging only. The first build needs
internet access for dependencies and Tauri's NSIS tools.

Find the installer, portable ZIP and `SHA256SUMS-windows` in
`rift\target\windows-assets\VERSION`. The installer
downloads the WebView2 bootstrapper if the runtime is missing. For a GNU
build, keep `WebView2Loader.dll` beside the executable when running unpacked.

## Library and saves

Rift uses the Windows profile's known folders, including redirected Documents.
The usual paths are below.

| Contents | Location |
| --- | --- |
| Library and preferences | `%APPDATA%\rift` |
| Play history and library database | `%LOCALAPPDATA%\rift\rift.db` |
| Managed emulators and recompilations | `%LOCALAPPDATA%\rift\emulators` and `projects` |
| Artwork cache and save backups | `%LOCALAPPDATA%\rift\cache` and `backups` |
| ROMs | Existing folders selected in the library configuration |

Rift writes `%APPDATA%\rift\library.json` when you choose your games folder.
You can also write it yourself, or use `--config` with a different file.
For example, use an existing Dolphin installation and a GameCube folder.

```json
{
  "systems": [{
    "id": "gc",
    "name": "GameCube",
    "directory": "D:/My Games/GameCube",
    "extensions": ["iso", "rvz"],
    "emulator": {"id": "dolphin"}
  }]
}
```

Rift looks for Dolphin.exe in the emulator's folder under Program Files,
local Programs, `%LOCALAPPDATA%\rift\emulators\dolphin` and on PATH.
For a custom command replace the emulator object with
`{"program":"D:/Tools/Dolphin.exe","arguments":["-e","{file.path}"]}`.
Use the registered emulator when you want Rift to locate its saves.
Check the detected folder before restoring. Portable modes and custom
emulator settings can change save locations. Back up the original folder
independently before trying this build.

For Game Boy and Game Boy Color, open **Emulators → SameBoy → Files →
Installation folder**. Rift creates the folder when you open it. Extract the
whole Windows SDL package there, keeping `sameboy.exe`, `SDL2.dll` and the
other files together. Select **Check for updates** to rescan. Rift checks
`%LOCALAPPDATA%\rift\emulators\sameboy` first, then the newest extracted
`sameboy_winsdl_v*` package directly inside it. A manual installation may
show **Unknown** for the version. Rift leaves its files under your control.

Add a Windows recompilation by linking its executable on the game page,
or use Discover for supported Windows releases. Project manifests can refer
to Documents, %APPDATA%, %LOCALAPPDATA% and %USERPROFILE%. A project's
private data directory is the fallback backup location when it declares no
save paths. External saves need an explicit mapping.

## Platform audit

| Area | Linux | Windows |
| --- | --- | --- |
| Desktop | GTK, WebKitGTK, Cairo screenshots, system SDL | WebView2, HTTP artwork host, bundled SDL, no `--shot` |
| Configuration and storage | XDG and Retro paths | Known folders, exclusive file sharing and delete-on-close locks |
| Launch and stop | Unix process groups, signals, /proc | Direct executable arguments, job objects, WM_CLOSE and forced job termination |
| Metrics and disk space | Linux system files and filesystem calls | Windows process CPU and memory counters and free space API. GPU telemetry is unavailable |
| Opening folders and project links | xdg-open | Windows shell open |
| Emulator sources | Distribution packages, Flatpak and upstream builds | Local executables and checksum-verified ZIPs for DuckStation, melonDS and xemu. ZIP extraction needs Windows tar.exe or bsdtar |
| Recompilations | Native, Wine and Proton | Native Windows executables and the same guided installs as on Linux. Setup programs that need bubblewrap are unavailable |
| Packaging | package.sh and Linux tarball | package-windows.ps1 and NSIS |

Cemu can be linked locally. Its Windows archive lacked a published digest
when checked. Projects requiring a sandboxed setup program must be prepared
separately and linked manually. Rift does not run that step unsandboxed.

## Testing on a real PC

Not done yet. Reports on any of these points help, and a release does not
wait for them while Windows is experimental.

Use a disposable Windows account and test copies of games and saves.
Record the Windows version, CPU architecture, WebView2 version, build
revision and installer hash with the results.

- [ ] **Installation** — Extract the whole portable ZIP, keeping `WebView2Loader.dll` next to `rift.exe`. Separately, run the installer as a standard user and check the Start menu shortcut.
- [ ] **Startup** — Open each build in turn. Change a preference, close Rift and confirm it persists after reopening.
- [ ] **WebView2** — Check that the library, artwork and settings render. Try fullscreen, a folder dialog and an external link.
- [ ] **ROM scanning** — Scan a folder on a second drive with spaces and non-ASCII names. Compare the library with `rift.exe --check` and rescan for duplicates.
- [ ] **Emulators** — Launch a game with a local emulator and one installed by Rift. Stop and relaunch it. Check play time and that child processes close.
- [ ] **Guided installs** — Install a guided project such as Ship of Harkinian, choose your copy, play and save. Check that Rift lists a save backup, then update or remove the project and confirm the save is still there.
- [ ] **Native recompilations** — Install a Windows release and link a separate local `.exe`. Launch each directly, exit and check that focus returns to Rift.
- [ ] **Controllers** — Connect a gamepad, navigate, select, go back and launch a game. Disconnect and reconnect the pad.
- [ ] **Saves** — Back up a disposable save, change it, restore it and load it in the game. Confirm an update and uninstall leave saves, ROMs and configuration intact.

Wine tests use temporary files and a test executable. They do not verify
native installation, WebView2 rendering, hardware input or real game compatibility.

## Release assets

Run **Experimental Windows x64 packages** manually on the release commit
on `main`. The workflow runs tests on a Windows runner and stages the
`rift-windows-x64` artifact. It has no release write permissions.

1. Confirm the Windows run and the Linux release run both passed on the
   exact commit tagged `rift-vVERSION`. Download the Windows artifact from
   that run into a fresh folder. Locate `SHA256SUMS-windows` and verify both
   files alongside it with `sha256sum -c SHA256SUMS-windows`.
2. Record any [testing on a real PC](#testing-on-a-real-pc) of those exact
   files. Without it, say in the release notes that the Windows version is
   experimental, unsigned and untested on real PCs.
3. Attach **all three files** to the same draft release as
   the Linux archive and its separate `SHA256SUMS`. From the Windows artifact
   folder, replace `VERSION` with the release version and run the following
   before publishing.

   ```sh
   gh release upload rift-vVERSION Rift_VERSION_x64-setup.exe Rift_VERSION_x64-portable.zip SHA256SUMS-windows --repo arthur-devv/rift
   ```

4. [Sign and attach the automatic updates](ARCHITECTURE.md#signing-automatic-updates) before publishing.
5. Check both Windows downloads against the recorded hashes, then update
   the README and the release notes with any remaining limitations. Keep the tested binaries unchanged.
