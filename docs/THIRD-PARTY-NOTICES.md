# Third-party notices

## Runtime dependencies

- **Qt 6**, copyright The Qt Company Ltd. and contributors. Retro, the earlier app, uses system copies of Qt Core, Concurrent, GUI, Network, QML, Quick, FolderListModel, Qt 5 Compatibility graphical effects and Qt SVG image support. The open-source builds of these components are available under LGPL v3 among other options. See the [Qt licensing overview](https://doc.qt.io/qt-6/licensing.html), [LGPL v3](licenses/LGPL-3.0-only.txt), [GPL v3](licenses/GPL-3.0-only.txt) and [Qt source repositories](https://code.qt.io/cgit/qt/).
- **SDL 2**, copyright Sam Lantinga and contributors, is used for controller input. System distributions may supply SDL 2 through SDL2-compat, backed by SDL 3. These libraries use the zlib license. See the [SDL 2 license](https://github.com/libsdl-org/SDL/blob/SDL2/LICENSE.txt), [SDL2-compat license](https://github.com/libsdl-org/sdl2-compat/blob/main/LICENSE.txt) and [SDL 3 license](https://github.com/libsdl-org/SDL/blob/main/LICENSE.txt).
- **Inter and Inter Display** and **JetBrains Mono** are optional system fonts offered under SIL Open Font License 1.1. See the [Inter license](https://github.com/rsms/inter/blob/master/LICENSE.txt) and [JetBrains Mono license](https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt).

Both apps link to shared system libraries. The archive of Rift also contains `THIRD-PARTY-LICENCES.txt`, with the licence of everything compiled into it. Users can replace Qt with a compatible build through their system package manager or run Retro with a compatible private copy of Qt on its library and plugin search paths. If a future distribution bundles Qt libraries or plugins, include the exact versions’ copyright and license notices and provide corresponding source under the applicable terms. [Qt’s LGPL obligations](https://www.qt.io/development/open-source-lgpl-obligations)

### Rift beta

- **Windows builds** bundle SDL 2 and use the Microsoft Edge WebView2 runtime. GNU builds include WebView2Loader.dll.
- **WebKitGTK** and **GTK 3** are, in the archive, used from the system under the LGPL. See the [WebKit licences](https://webkit.org/licensing-webkit/) and the [GTK repository](https://gitlab.gnome.org/GNOME/gtk). SDL 2 is used the same way.
- **The AppImage** bundles WebKitGTK, GTK 3, SDL 2 and the libraries they use, unmodified from Debian 12 except for library search paths and the folder WebKit looks for its helpers in. `usr/share/doc` in the image has the licence of each, and `usr/share/doc/rift/BUNDLED-PACKAGES.txt` the exact source packages, which [Debian keeps](https://snapshot.debian.org/). To use your own build of a library, unpack the image with `--appimage-extract` and replace it in `usr/lib`.
- **Rust crates and npm packages** are compiled into the program. The archive has their licences in `THIRD-PARTY-LICENCES.txt`, written by [`rift/licences.py`](../rift/licences.py). `rift/Cargo.lock` and `rift/ui/package-lock.json` list the exact versions.

## Emulator icons

The icons in `qml/ui/icons/emulators/` and `rift/ui/public/emulators/` identify the emulators Rift can install. They remain the work and trademarks of their projects, which have no connection with Rift and do not endorse it. Rift’s MIT licence does not cover them. The licence listed is the project’s own; where a project states no separate terms for its icon, the project licence is shown. Some of them forbid commercial use, so check them before selling a copy of Rift.

| Emulator | Source | Licence | Changes |
| --- | --- | --- | --- |
| Mesen | [nesdev-org/MesenCE@ab091ea](https://github.com/nesdev-org/MesenCE/blob/ab091ea/UI/Assets/MesenIcon.icns) | GPL-3.0 | 256px image from the file |
| SameBoy | [LIJI32/SameBoy@ea667ad](https://github.com/LIJI32/SameBoy/blob/ea667ad/FreeDesktop/AppIcon/256x256.png) | Expat, © Lior Halphon | unchanged |
| Snes9x | [snes9xgit/snes9x@e466fef](https://github.com/snes9xgit/snes9x/blob/e466fef/gtk/data/snes9x.svg) | Snes9x licence, non-commercial | drawn at 256px |
| DuckStation | [stenzek/duckstation@d6d22c7](https://github.com/stenzek/duckstation/blob/d6d22c7/src/duckstation-qt/duckstation-qt.ico) | CC BY-NC-ND 4.0, © Connor McLaughlin | 256px image from the file, unchanged |
| Rosalie's Mupen GUI | [Rosalie241/RMG@4598db8](https://github.com/Rosalie241/RMG/blob/4598db8/Artwork/RMG.svg) | GPL-3.0 | drawn at 256px |
| PCSX2 | [PCSX2/pcsx2@8f1524e](https://github.com/PCSX2/pcsx2/blob/8f1524e/pcsx2/Resources/PCSX2.icns) | GPL-3.0 | 256px image from the file |
| mGBA | [mgba-emu/mgba@da012a3](https://github.com/mgba-emu/mgba/blob/da012a3/res/mgba.ico) | MPL-2.0 | 256px image from the file |
| Dolphin | [dolphin-emu/dolphin@35ac3a3](https://github.com/dolphin-emu/dolphin/blob/35ac3a3/Data/dolphin-emu.svg) | GPL-2.0-or-later | drawn at 256px |
| xemu | [xemu-project/xemu@aebf218](https://github.com/xemu-project/xemu/blob/aebf218/ui/icons/xemu.svg) | GPL-2.0 | drawn at 256px |
| melonDS | [melonDS-emu/melonDS@068ef39](https://github.com/melonDS-emu/melonDS/blob/068ef39/res/icon/melon_256x256.png) | GPL-3.0 | unchanged |
| PPSSPP | [hrydgard/ppsspp@5116eb3](https://github.com/hrydgard/ppsspp/blob/5116eb3416142fde2efa8252701d5e893cb9bbe8/icons/icon-512.svg) | GPL-2.0-or-later | drawn at 256px |
| Xenia Canary | [xenia-canary/xenia-canary@9f27f98](https://github.com/xenia-canary/xenia-canary/blob/9f27f98/assets/icon/256.png) | [CC BY-SA 4.0](https://github.com/xenia-canary/xenia-canary/blob/9f27f985e48f4732891073d14dc2b10e4cd31c0d/assets/icon/LICENSE) | unchanged |
| RPCS3 | [RPCS3/rpcs3@1d1f471](https://github.com/RPCS3/rpcs3/blob/1d1f471/rpcs3/rpcs3.svg) | GPL-2.0 | drawn at 256px |
| Azahar | [azahar-emu/azahar@bfb6fce](https://github.com/azahar-emu/azahar/blob/bfb6fce/dist/azahar.png) | GPL-2.0-or-later / GPL-3.0 | reduced to 256px |
| Vita3K | [Vita3K/Vita3K@7b6b9c3](https://github.com/Vita3K/Vita3K/blob/7b6b9c3/vita3k/Vita3K.ico) | GPL-2.0 | 256px image from the file |
| Cemu | [cemu-project/Cemu@f1e764e](https://github.com/cemu-project/Cemu/blob/f1e764e/src/resource/logo_icon.png) | MPL-2.0 | unchanged |
| shadPS4 | [shadps4-emu/shadPS4@d4d90f3](https://github.com/shadps4-emu/shadPS4/blob/d4d90f3/src/resources/shadps4.png) | GPL-2.0 | reduced to 256px |
| MAME | [mamedev/mame@9c3f224](https://github.com/mamedev/mame/blob/9c3f224/scripts/resources/windows/mame/mame.ico) | GPL-2.0; MAME is a registered trademark of Gregory Ember | 256px image from the file |
| Eden | `dev.eden_emu.eden.svg` in the [official Flatpak](https://git.eden-emu.dev/eden-emu/eden), version 0.2.1 | GPL-3.0-or-later | drawn at 256px |
| BlastEm | `com.retrodev.blastem.png` in the [Flathub package](https://flathub.org/apps/com.retrodev.blastem), version 1.0 | GPL-3.0-or-later | unchanged |

## External game data and artwork

- **Libretro database** tells Rift which game a file is. Rift fetches its lists unchanged and keeps them in your cache directory; no release contains them. It collects the work of [No-Intro](https://no-intro.org/), [Redump](http://redump.org/), [GameTDB](https://www.gametdb.com/), [MAME](https://www.mamedev.org/) and [FinalBurn Neo](https://github.com/finalburnneo/FBNeo), and is licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). [Libretro database](https://github.com/libretro/libretro-database)
- **Libretro thumbnails**, **Steam** and **Wikipedia** are sources of covers, logos and backgrounds, which remain subject to the rights of their respective owners. Descriptions from Wikipedia are licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) and shown with a link to the article. Facts from **Wikidata** are CC0.
- **SteamGridDB** is an optional source of portrait covers, used with your own key. Images are made by its community and remain subject to the rights of their respective owners. [SteamGridDB](https://www.steamgriddb.com/)
- **iiDB** is an optional source of cover art. Catalog data from iiDB is adapted from the Libretro Database and licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Images are subject to the rights of their respective owners. The provider documents the applicable terms for requests and private caching. [iiDB](https://iidb.iisu.network/) · [Licensing and copyright](https://iisu.network/license) · [Terms of service](https://iisu.network/terms)
- **LaunchBox Games Database** is the historical source for locally supplied catalogues produced by external tooling. Use catalogue data and any accompanying artwork according to their own terms and permissions. [LaunchBox Games Database](https://gamesdb.launchbox-app.com/)
- **Pegasus Frontend** is a separate GPL-3.0-or-later project. The legacy import reads a JSON export produced by separate tools. The Pegasus application is supplied separately. [Pegasus source and license](https://github.com/mmatyas/pegasus-frontend/blob/master/LICENSE.md)
