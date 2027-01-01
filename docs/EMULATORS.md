# Emulators

[Install and update](#install-and-update) · [Firmware](#firmware) · [Launching](#launching) · [What has been tested](#what-has-been-tested) · [Where files live](#where-files-live) · [For contributors](#for-contributors)

Rift installs, updates and starts one standalone emulator per console. Open **Emulators** on Home. You can still [use your own command](GUIDE.md#library-setup) for any console.

![Emulators, listing which ones are installed, missing or have an update.](images/emulators.png)

## Consoles and sources

Rift uses the first source that works on your computer. You can pick another in the emulator's details.

| Console (ID) | Emulator | Sources, in order |
| --- | --- | --- |
| NES (`nes`) | Mesen | Official release, AUR |
| Game Boy (`gb`), Game Boy Color (`gbc`) | SameBoy | Flathub, AUR |
| Super Nintendo (`snes`) | Snes9x | Arch package, Flathub |
| PlayStation (`ps1`) | DuckStation | Official release, Flathub, AUR |
| Nintendo 64 (`n64`) | Rosalie's Mupen GUI | Official release, Flathub, AUR |
| PlayStation 2 (`ps2`) | PCSX2 | Official release, Flathub, AUR |
| Game Boy Advance (`gba`) | mGBA | Arch package, official release, Flathub |
| GameCube (`gamecube`), Wii (`wii`) | Dolphin | Arch package, Flathub |
| Xbox (`xbox`) | xemu | Official release, Flathub, AUR |
| Nintendo DS (`nds`) | melonDS | Official release, Flathub, AUR |
| PSP (`psp`) | PPSSPP | Arch package, official release, Flathub |
| Xbox 360 (`xbox360`) | Xenia Canary | Official release, AUR |
| PlayStation 3 (`ps3`) | RPCS3 | Official release, Flathub, AUR |
| Nintendo 3DS (`n3ds`) | Azahar | Official release, Flathub, AUR |
| PlayStation Vita (`psvita`) | Vita3K | Official release, AUR |
| Wii U (`wiiu`) | Cemu | Official release, Flathub, AUR |
| PlayStation 4 (`ps4`) | shadPS4 | Official release, Flathub, AUR |
| Switch (`switch`) | Eden | Flathub, AUR |
| Arcade (`arcade`) | MAME | Arch package, Flathub |
| Mega Drive (`megadrive`) | BlastEm | Flathub |

Common alternative IDs such as `psx`, `gc`, `3ds` and `genesis` also work. None of these emulators needs Wine.

On Windows, Rift can install DuckStation, melonDS and xemu; install the others yourself. [Windows limits](WINDOWS.md#platform-audit)

On Linux, installation works on x86-64. Arch packages and the AUR need Arch Linux or a distribution based on it, but not SteamOS, whose system partition is replaced on updates. On other systems the page lists every emulator as unsupported. Emulators you installed yourself are still found and used.

## Install and update

| Source | What Rift does |
| --- | --- |
| Arch package | Runs `pacman -S` through `pkexec`, so your system asks for permission. Several packages share one request. |
| Official release | Downloads from the project's GitHub releases over HTTPS and compares the file with the SHA-256 GitHub publishes. A release without a checksum is refused. The emulator goes into `~/.local/share/retro/retro/emulators`. |
| Flathub | Installs for your user account only. The first one also downloads a shared runtime. |
| AUR | Runs `paru` or `yay`. AUR packages are build scripts written by other users and are built without being shown to you first, so Rift only uses the AUR when you choose it or nothing else works. |

Rift itself never runs as root. It asks before anything that needs administrator rights, installs several emulators or removes one.

- **Cancel** stops a download and deletes the unfinished file. A running pacman transaction cannot be cancelled, and if you quit Rift it finishes first.
- **Retry** repeats a failed change. A failed update leaves the previous version in place.
- **Updates** use the source the emulator came from. Rift refuses to update or remove an emulator that is running.
- **Arch packages** are updated with your system. Arch does not support updating a single package, so Rift shows the new version and leaves `sudo pacman -Syu` to you.
- **AUR packages ending in `-git`** cannot be checked for updates.
- **Installed outside Rift** means no package manager owns the program. Rift starts it and never changes it.

Rift looks for updates once a day while it starts, only for installed emulators. Turn this off with **Check daily**. It asks archlinux.org, aur.archlinux.org, flathub.org or api.github.com for package names, and sends nothing about your library. GitHub allows 60 anonymous requests an hour. After that, Rift asks you to try again later.

**Uninstall** keeps saves, save states, settings, controller profiles and firmware. Files an emulator wrote beside its own program are kept too.

## Firmware

Some emulators need files from your own console. Rift does not download firmware, BIOS images or keys, and does not link to them. Select an item under **Firmware** in the emulator's details to import a file you have.

| Emulator | Needs | Import |
| --- | --- | --- |
| DuckStation | PlayStation BIOS | Copied by Rift |
| PCSX2 | PlayStation 2 BIOS | Copied by Rift |
| xemu | MCPX boot ROM, flash ROM, hard disk image | Chosen in xemu |
| RPCS3 | System software (`PS3UPDAT.PUP`) | Installed by RPCS3 |
| Vita3K | System software (`PSVUPDAT.PUP`) | Installed by Vita3K |
| Eden | `prod.keys` | Copied by Rift |
| Cemu | `keys.txt`, only for encrypted disc images | Copied by Rift |
| shadPS4 | System modules, for some games | Placed by you |

An import never replaces an existing file. Rift checks that files are there and, for BIOS images, their size. It cannot tell whether they are genuine.

## Launching

Rift starts the emulator with the game and stays open behind it. One game runs at a time, and the controller goes to the emulator until it closes. If you close Rift during a game, it finishes recording your play time in the background and then quits. **Play fullscreen** applies to every emulator except Snes9x, which has no such option.

If the emulator is missing, Rift offers to install it and then to start the game. If firmware is missing, you can import it or play anyway.

Several emulators show their own setup or welcome window the first time. Finish it once and later launches go straight to the game.

A file that turns out to be a web page, usually a failed download, is refused with that reason.

### PKG and CIA files

PS3 and Vita PKG files and 3DS CIA files are installers. Starting one explains what to do:

| File | Install it | It also needs |
| --- | --- | --- |
| PS3 PKG | **Install in RPCS3** hands over the file | For bought games, the `.rap` licence from your console. Rift shows its exact name |
| 3DS CIA | **Install in Azahar** hands over the file | A decrypted file. Azahar refuses encrypted ones, and Rift says so beforehand |
| Vita PKG | Open Vita3K and choose File, then Install .pkg | The zRIF licence of your copy, which Vita3K asks for |

Keep the file in your library. Rift reads the title from it, finds the installed copy and starts that from the same entry, so there is nothing to register.

You can also add an installed game directly. Installed PS3, PS4 and Vita games are all called `eboot.bin`, so Rift takes the title from their folder.

### Arcade

MAME finds a game by its file name, so a ZIP has to keep the short name MAME uses, such as `dkong.zip`, and hold a complete set for your version of MAME. Clones may also need their parent set in the same folder. Rift says when MAME reports an unknown or incomplete set. `mame -rompath FOLDER -verifyroms NAME` lists what is missing.

## What has been tested

Checked on 28 December 2026 with Retro, the earlier app, whose emulator list and launch arguments Rift uses. The tests ran on Arch Linux with an NVIDIA GPU, in an isolated profile under a headless X11 compositor. Most were tried with small programs written for the test, and those marked † with games from a contributor's own library. No BIOS images, keys or licences were used, and no controller was connected. Nobody has played a game through: **Plays** covers starting, title screens and simple keyboard input, not performance, sound or controllers.

**Plays** means Rift started a test program in the emulator, the emulator ran it, and closing it returned to Rift. **Starts** means the published build started from Rift with these arguments, but no program ran in it.

| Emulator | Version and source | Result |
| --- | --- | --- |
| Mesen | 2.2.1, official release | Plays † |
| SameBoy | 1.0.3, Flathub | Plays †, and reads a save copied from RetroArch |
| Snes9x | 1.63, Flathub | Plays †, and reads saves copied from RetroArch |
| mGBA | 0.11.0, official release | Plays † |
| Dolphin | 2609, Arch package | Plays † (GameCube and Wii) |
| melonDS | 1.1, official release | Plays † |
| PPSSPP | 1.20.4, Arch package | Plays † |
| Azahar | 2127.1.1, official release | Plays † |
| MAME | 0.289, Arch package | Plays † |
| BlastEm | 1.0, Flathub | Plays † |
| Rosalie's Mupen GUI | 0.9.2, official release | Plays † |
| DuckStation | 2026-12-26, official release | Starts. Stops at its first-run questions |
| PCSX2 | 2.8.2, official release | Starts. Stops at its setup wizard |
| xemu | 0.8.141, official release | Starts, with blank files in place of firmware |
| Xenia Canary | 2026-12-24, official release | Starts. The test file is not a valid game |
| RPCS3 | 0.0.44-20787, official release | Starts. Installed a PKG handed over by Rift, which then found the copy. Not run without system software |
| Vita3K | 4806, official release | Starts. Stops at its welcome window |
| Cemu | 2.6, official release | Starts †. After its setup a game reached its logo, but no further in 90 seconds, and Cemu had to be stopped |
| shadPS4 | 0.22.0, official release | Starts. The test file is not a valid game |
| Eden | 0.2.1, Flathub | Starts. Asks for keys |

Installing from official releases was run for every emulator that offers one except PPSSPP, and from Flathub for SameBoy, Snes9x, Eden and BlastEm. Installing through pacman and the AUR has only been tested with stand-in programs, because it changes the whole system. Updating and importing firmware have been tested with stand-in files. Checking for updates and uninstalling were also run against the real services and installations.

### Known issues

- **Mesen** closes and opens again after its first-run setup, without the game. Rift returns; start the game again.
- **melonDS** starts with no controls assigned, so Rift adds defaults when you start a game: your controller, with the d-pad and left stick both steering, and the keyboard (arrows, `X` A, `Z` B, `S` X, `A` Y, `Q` L, `W` R, `Enter` Start, `Backspace` Select). It fills in the controller only if it was connected when you started the game, and never changes a device that already has a DS button assigned. Change them in melonDS under Config, Input and hotkeys. A few controllers cannot be matched to the official release and have to be set there.
- **Snes9x** from Flathub starts with no controls assigned. Set them once under Options, Preferences.
- **Dolphin** asks for confirmation before it runs an NKit image. The dialog has a box to turn that off.
- **MAME from Flathub** has not been tried, and neither has installing the MAME package from Rift.
- **Vita PKG files** have not been installed in a test. Azahar was only tested with encrypted CIA files, which it refused.
- A library entry counts as playable when Rift has an emulator for it. Missing firmware, licences and damaged files are reported when you start it.

## Where files live

Each emulator keeps its own files. The details page lists the exact folders for your installation and opens them.

| Files | Location |
| --- | --- |
| Emulators from official releases | `~/.local/share/retro/retro/emulators` |
| Settings and saves of official releases, Arch and AUR packages | The emulator's folder in `~/.config` or `~/.local/share` |
| Settings and saves of Flathub emulators | `~/.var/app/<application>` |
| Saves of SameBoy, Snes9x, mGBA and melonDS | Beside each game |
| MAME settings, scores and states | `~/.mame` |
| BlastEm saves | `blastem` in the data folder, one folder per game |
| Rift's own emulator preferences | `~/.config/retro/retro/emulators.json` |

Rift can [back up in-game saves](GUIDE.md#emulator-saves) before and after you play, for every emulator except xemu.

An emulator from Flathub does not see the settings and saves of one from another source. Move them yourself if you switch.

## For contributors

Rift's emulator code is in `rift/crates/core/src/emulators`, and the [architecture](ARCHITECTURE.md#emulators) lists its modules. The rest of this section is about the Qt code of Retro.

| File in `src/emulators` | Purpose |
| --- | --- |
| `Registry` | Every emulator and console, in one place |
| `Host` | What the computer offers |
| `Installation` | Finding emulators, their files and firmware |
| `Package` | Reading PKG and CIA files and finding what was installed from them |
| `Jobs`, `Payload` | Installing, updating and removing |
| `ReleaseFeed` | Looking up new versions |
| `Manager` | What the interface uses |
| `Provider`, `StandaloneProvider`, `ProcessSession` | Checking and starting a game |

`Provider` separates playing a game from how it is played. A native Libretro provider would implement `suits`, `check` and `createSession`, and return a `GameSession` that draws in Rift's window. The launcher, the library and the interface would not change. No Libretro code is included.

To change an emulator, edit its entry in `Registry.cpp`, add its arguments to `launchArguments` in `tests/emulator_tests.cpp`, and update this page. Check package names, release file names and arguments against the project itself. Raise its evidence level only after starting it from Rift.
