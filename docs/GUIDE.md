# Retro user guide

[Installation](INSTALL.md) · [Emulators](EMULATORS.md) · [Controls](#controls) · [Pegasus imports](#existing-pegasus-libraries) · [Collections and covers](#collections-and-covers) · [Troubleshooting](#troubleshooting)

## Library setup

Retro uses `$XDG_CONFIG_HOME/retro/retro/library.json` or, by default, `~/.config/retro/retro/library.json`. To create a configuration from the extracted Linux archive, run these commands from the folder containing `bin` and `share`. The copy prompts before overwriting an existing file.

```sh
config="${XDG_CONFIG_HOME:-$HOME/.config}/retro/retro"
mkdir -p "$config"
cp -i share/doc/Retro/examples/library.json "$config/library.json"
```

For a source checkout, copy [examples/library.json](../examples/library.json) instead.

1. Set `directory` to your ROM folder. Relative paths start at the configuration file’s directory.
2. Set `extensions` to the file types your emulator accepts. For multi-file games, list only the entry file type. Your emulator handles archives.
3. Set `id` to one of the [console IDs Retro knows](EMULATORS.md#consoles-and-sources), and Retro installs and starts the emulator for it. For anything else, [choose an emulator](#choosing-an-emulator).
4. Run `retro --check`. It lists each console’s folder, game count, covers found and emulator, and reports a custom emulator or core path that does not exist.
5. Start `./bin/retro` from the archive or `retro` after a source installation. Select **Refresh library** or press **F5** after adding games or editing the configuration.

Retro scans subdirectories and skips symlinks. Each matching file becomes a game. Keep the system ID and relative ROM path stable when moving a library to preserve progress.

To try Retro before configuring anything, open the bundled two-console sample with `retro --config share/doc/Retro/examples/sample/library.json`. It contains placeholder files and needs no emulator.

### Choosing an emulator

Add `emulator` to a console to change what plays it:

| Value | Effect |
| --- | --- |
| Left out | The emulator Retro manages for this console ID |
| `{"id": "mgba"}` | An emulator Retro manages, for a console with an ID of your own |
| `{"program": "my-emulator", "arguments": ["--fullscreen", "{file.path}"]}` | Your own command |
| `null` | Browse without playing |

For your own command, set `program` to an executable on `PATH` or an absolute path, and put each option in a separate `arguments` string. Retro replaces `{file.path}` with the selected game’s full path. Existing configurations with a `program` keep working unchanged.

### Moving from RetroArch

A command of your own always comes first, so a console set up with RetroArch stays with it. To switch, remove `emulator` from that console. For a Pegasus export, open it without `--trust-legacy-launch`.

RetroArch keeps its saves and save states in its own folders, and standalone emulators do not look there. Save states cannot be moved. Copy in-game saves to the [emulator’s save folder](EMULATORS.md#where-files-live) before you continue a game, and keep the originals. Snes9x reads an `.srm` file with the name of the ROM. For SameBoy, rename the copy to `.sav`.

### Titles and versions

Retro turns dump-set file names into titles. `Legend of Zelda, The (USA) (Rev 1) [!].nes` appears as *The Legend of Zelda*, with **USA · Rev 1** as its version on the game page. When one console has two releases with the same title, their tiles show the version. Search matches titles and versions.

To show file names unchanged for a console, add `"titles": "file"` to its entry. Game IDs come from the file path, so changing this setting keeps your progress.

### Artwork in your ROM folders

Retro looks for a cover for each game in these places, in order:

1. An image beside the game with the same name, such as `Metroid (Europe).png`.
2. Inside the console’s ROM folder: `covers/`, `media/covers/`, `media/box2dfront/`, `boxart/` or `Named_Boxarts/`.

Screenshots come from `screenshots/`, `media/screenshots/`, `snaps/` or `Named_Snaps/`. An image matches the full file name, the tidied title, or the libretro thumbnail name, where the characters `` &*/:`<>?\|" `` become underscores. PNG, JPEG and WebP are supported.

To use folders elsewhere, set `"covers"` or `"screenshots"` on the console to a path or a list of paths. Relative paths start at the configuration file’s directory. A configured folder replaces the default locations. A cover you choose in Retro always takes precedence.

![Retro Home showing Super Mario 64 in progress, recent games and completion across nine consoles.](images/home.png)

## Controls

| Action | Keyboard | Controller default |
| --- | --- | --- |
| Move between cards or games | Arrow keys | D-pad or left stick |
| Open the selection, then play | Enter | A |
| Go back | Esc | B |
| Toggle favourite on the game grid | F | X |
| Toggle wishlist on Missing Games | F | X |
| Open filters | T | Y |
| Cycle game grid sort modes | S | Left stick click |
| Change the status on a game page | S | Left stick click |
| Change the cover on a game page | C, or right-click the cover | |
| Larger or smaller covers | + / - | Y then LB for **Settings** |
| Switch between Home and Library | Q / E | Left / right shoulder |
| Page up or down | Page Up / Page Down | Left / right trigger |

Press `/` to search. Open **Show** to choose Favourites, Not started, Playing, Beaten or Mastered. Select the same option again to clear it. **Settings → More filters…** combines filters such as genre and decade. **All consoles** lists your systems by release year, oldest first. With a menu open, use Q/E or LB/RB to switch menus. In the game grid, click to open details or right-click to play. On the Home game cards, click to resume or right-click for details. Click the time-to-beat estimate on a game page to enter a value such as `8h 30m`, `90m` or `2.5h`.

The library is sorted by status. Press **S** in the game grid to cycle through the other orders. **Status** shows the games you are playing first, then not started, beaten and mastered. Each group is in order of series, then release. **New to Library** shows newer files first, using file modification time rather than the game's release date.

If A and B feel reversed, use `--pad-test` to identify the SDL names. Edit `pad.json` in the configuration directory and restart Retro. For example, set `"a": "escape"` and `"b": "return"` to swap them. Use an empty string to unbind a button.

## Command line

Use `./bin/retro` in place of `retro` when running from the extracted archive.

| Command | Use |
| --- | --- |
| `retro --config /path/to/library.json` | Use an alternative folder configuration |
| `retro --fullscreen` | Open fullscreen |
| `retro --window-size 1280x720` | Set the initial window size |
| `retro --pad-test` | Show available input names and mappings |
| `retro --check` | Check each console’s folder, emulator and artwork, then quit |
| `retro --launch "Game title"` | Run a game by title, file name or ID and report the exit status |

## Existing Pegasus libraries

Open a trusted Pegasus JSON export with `retro --library /path/to/library.json`. If the native configuration is absent, Retro checks `${XDG_DATA_HOME:-$HOME/.local/share}/pegasus-launcher/library.json`. The source export is read-only. Regenerate it with your existing tools and click **Refresh library** to read the new file.

Games on a [console Retro knows](EMULATORS.md#consoles-and-sources) start in the emulator Retro manages for it. Launch commands in the export stay disabled by default. Enable them for an export you created and inspected with `retro --library /path/to/library.json --trust-legacy-launch`. Retro reads a quoted executable and arguments, then launches the program with your user permissions. Shell operators, variable expansion and pipelines are unsupported. Use native configuration or a trusted wrapper script for complex emulator setups. Keep imported game IDs stable to retain your history. Folder scanning uses its own IDs, so progress from the export stays with the legacy entries.

## Collections and covers

Place `catalogue.json` beside your configuration or Pegasus export. The [example catalogue](../examples/catalogue.json) shows how to group releases by series. Retro matches system IDs and normalised titles.

![Collections showing progress across 16 series, including Castlevania, Kirby and The Legend of Zelda.](images/collections.png)

Find releases missing from your library on the **Missing Games** page. A gold star marks a wishlist entry.

![Missing Games sorted by release year, with filters for console, series and decade.](images/missing.png)

Right-click a catalogue entry to update your wishlist, correct ownership or change whether it counts towards completion.

### Local artwork

Open game details and select a PNG, JPEG or WebP image you have permission to use. Retro stores your choice in its configuration directory. Imported libraries can also provide supported raster artwork.

![Tobu Tobu Girl Deluxe on Game Boy Color with play time, completion controls and four gameplay images.](images/details.png)

*Tobu Tobu Girl Deluxe* graphics by Lukas Erritsø Hansen for Tangram Games, scaled for display under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See [artwork sources and credits](ASSET-OWNERSHIP.md#artwork). Screenshots use sample data. Third-party artwork remains the property of its owners and is excluded from Retro’s MIT licence. No affiliation or endorsement is implied.

### Cover shape and size

Covers are shown at 2:3. Retro uses, in order: the cover you chose, a portrait it fetched, the scan of the box, and the imported cover. A picture close to 2:3 is trimmed slightly to fit. Any other shape is shown whole over a blurred copy of itself. Your files are never changed.

The library shows four whole rows. Choose from two to six under **Settings → Cover size** or with `+` and `-`. Press the comma key to open Settings directly.

### Portrait covers from SteamGridDB

Select **Find portrait covers**, enter the API key from [your SteamGridDB preferences](https://www.steamgriddb.com/profile/preferences/api) and start. Retro sends the names of the games that have no portrait artwork, and uses a result only when the name matches and the release year, if both are known, is within three years.

Each cover is downloaded once to `covers/portraits/` in the configuration directory. Existing artwork is kept. Games with no match are recorded in `portraits.json` and tried again after 30 days. New games are looked for at startup and after a refresh. The key is stored in `steamgriddb.json`, readable only by your user; delete that file to stop.

### iiDB cover search (experimental)

**Live authenticated search, previews and downloads are unverified.** Tests use simulated replies. Local covers require no account.

Open the iiDB tab in the cover picker, enter your individual API key and click **Search**. Choose a matching title and select an image. iiDB receives your query and requests for the title and images. Retro keeps the key in memory only until you quit. [iiDB developer guide](https://iisu.network/wiki/iidb-developers/getting-started)

## Closing a game

While a game is open, **Play** on its page becomes **Cancel**. Save in the game first: Retro asks the emulator to close, and anything not saved may be lost. If it does not close, press the button again to force it. Your controller belongs to the emulator during a game, so use the mouse or keyboard. Only the Retro window that started the game can close it.

## Play history

Retro records a session after the emulator exits successfully and has run for at least five seconds. Failed or shorter launches do not add play time.

### How well a game runs

A game page shows how well the game runs in its emulator, from **Perfect** to **Does not run**, when the library file says so. Retro does not test games or look ratings up itself. In an exported library, give the game a `compatibility` object with `rating` (`perfect`, `great`, `playable`, `issues` or `broken`), `source`, and `"estimate": true` if it describes the console rather than the game.

### Status

| Status | Meaning |
| --- | --- |
| Not started | You have never played it |
| Playing | You have started it |
| Beaten | You finished the main story |
| Mastered | You finished everything |

A game is not started until you play it, and playing after that. Choose any status on the game page to set it yourself. Playing a beaten or mastered game again does not change its status.

## Backups

Back up `${XDG_CONFIG_HOME:-$HOME/.config}/retro/retro/` for progress, preferences, controller mappings and covers. Back up your emulator saves separately.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| Covers are black after a source update | Check the desktop entry’s executable with `--version`. Rebuild and reinstall the same checkout so Retro uses its matching embedded interface. Restart the app. Keep the existing artwork and configuration folders. |
| An imported game is blocked | Its console has no managed emulator, or its file type has to be converted or installed first. Start it to see the reason. Use the explicit trusted export command above only for a reviewed file. |
| An emulator fails to install | Open **Emulators** and select it to read the reason, then **Retry**. See [sources and limits](EMULATORS.md#install-and-update). |
| The shelf is empty | Run `retro --check`. Check the configuration path in Home, the folder permissions and the allowed extensions. Use **Refresh library** after correcting them. |
| A game fails to launch | Open the emulator from **Emulators** to finish its first setup. For your own command, run `retro --check`, then run the emulator with the same arguments in a terminal. Check the executable path, core path, file permissions and emulator-specific BIOS setup. |
| Covers are not found | Compare the image name with the game’s file name. `retro --check` shows how many covers each console found. Refresh after adding images. |
| `--launch` reports several games | Two releases share the title. Use the file name, such as `retro --launch "Tetris (USA)"`, or one of the listed IDs. |
| Retro reports a missing Qt module | Install the matching Qt Quick, Qt 5 Compatibility and FolderListModel packages. Use a consistent Qt installation across those modules. |
| The window opens with a rendering error | Try `QT_QUICK_BACKEND=software retro` and check whether your Qt platform plugin matches the desktop session. |
| A pad is present but inactive | Check `retro --pad-test`, then focus the Retro window. The first SDL-mapped controller controls Retro. |
| iiDB replies with an authentication error | Re-enter your individual key in the cover picker and confirm it is active. |
| A state or preference file is invalid | Back up your Retro configuration directory before editing or restoring any JSON file. Retro preserves malformed state files so they can be recovered. |
