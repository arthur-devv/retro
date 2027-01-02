# Rift user guide

[Installation](INSTALL.md) · [Emulators](EMULATORS.md) · [Ways to play](#ways-to-play) · [Controls](#controls) · [Pegasus imports](#existing-pegasus-libraries) · [Collections and covers](#collections-and-covers) · [Troubleshooting](#troubleshooting)

## Library setup

Until you have games, **Home** asks where they are. It lists usual places that have some, such as `~/ROMs`, `~/Emulation/roms` or a USB drive. Pick one or choose another folder. Rift then shows each console it found and the emulators it would install. Nothing changes until you choose **Add games**, and your files are never moved. Below that are native games you can start with before you add any.

To add more consoles later, open **Settings → Game Library → Add games**. Games you put in a folder Rift already knows only need **Refresh library**, or **F5**.

Rift looks at these, in this order:

1. **The folder's name**, such as `SNES`, `psx` or `Nintendo - Game Boy Advance`. This is the surest way, and the only one for most ZIP files.
2. **The kind of file**, when only one console uses it, such as `.gba`.
3. **The start of a disc image**, for GameCube, Wii, PlayStation, PlayStation 2 and PSP.

Anything else is listed under **Not added yet**, where you can choose its console. A console has one folder in the library. If Rift says that games share a folder with other files of the same kind, give each console a folder of its own. Folders named `bios`, `firmware`, `saves`, `states`, `covers` or `screenshots` are not searched.

### Changing a console

**Settings → Game Library → Consoles** lists the consoles of your library. For each one you can:

- **Choose the folder** again after you moved the games. They keep their progress.
- **Use a program of your own** instead of the emulator Rift manages, such as RetroArch, and go back at any time. In the options, `{file.path}` stands for the game.
- **Remove it from the library.** Its files, saves and progress stay.

A library that another program exports is changed there.

### PC games

**Settings → Game Library → Add a PC game** adds a game that needs no ROM: choose its program, and Proton or Wine for a Windows program. It is listed under **PC Games**, with play time, status, favourite and cover like any other game, and works beside an imported library too. Each Windows game gets a Proton or Wine prefix of its own. **Edit** on its page renames it or takes it out of the library. Its files stay where they are.

A project you installed from **Discover** that plays none of your games can be put there with **Add to library**, so that its play time counts.

Rift measures how long the program you chose runs. A program that only hands over to another launcher, such as Steam, is counted until it closes itself.

### Games on several discs

Files that differ only in the number of the disc, such as `Saga (USA) (Disc 1).chd` and `Saga (USA) (Disc 2).chd`, are one game. Choose the disc on its page. Rift remembers it. Regions, revisions and file types are never mixed. If the emulator accepts `.m3u` playlists and you have one, the playlist is the game and its discs are not listed.

The game has the progress of its first disc. What the other discs had is kept but not shown. To list every disc by itself again, add `"discs": "separate"` to the console in `library.json`.

### Setting it up by hand

You can write the library file yourself, for example to use an emulator of your own. Rift adds to the same file and keeps what you wrote.

Rift uses `$XDG_CONFIG_HOME/retro/retro/library.json` or, by default, `~/.config/retro/retro/library.json`. The folder keeps the name of Retro, the earlier version of Rift, so both share one library.

Save [examples/library.json](../examples/library.json) there, creating the folder if needed, then edit it:

1. Set `directory` to your ROM folder. Relative paths start at the configuration file’s directory.
2. Set `extensions` to the file types your emulator accepts. For multi-file games, list only the entry file type. Your emulator handles archives.
3. Set `id` to one of the [console IDs Rift knows](EMULATORS.md#consoles-and-sources), and Rift installs and starts the emulator for it. For anything else, [choose an emulator](#choosing-an-emulator).
4. Run `rift --check`. It lists each console’s folder, game count, covers found and emulator, and reports a custom emulator or core path that does not exist.
5. Start Rift. Select **Refresh library** or press **F5** after adding games or editing the configuration.

Rift scans subdirectories and skips symlinks. Each matching file becomes a game. Its progress belongs to the system ID and the path below the console’s folder, so you can move the whole folder and keep everything. For a single file, see [moved or renamed games](#moved-or-renamed-games).

If a console’s folder cannot be opened, for example because its drive is not connected, Rift leaves that console out and loads the rest. **Settings → Game Library** marks it **Unavailable** and says why. Its progress is kept. Connect the drive and refresh.

To try Rift before configuring anything, open the bundled two-console sample with `rift --config share/doc/rift/examples/sample/library.json`. It contains placeholder files and needs no emulator.

### Choosing an emulator

Add `emulator` to a console to change what plays it:

| Value | Effect |
| --- | --- |
| Left out | The emulator Rift manages for this console ID |
| `{"id": "mgba"}` | An emulator Rift manages, for a console with an ID of your own |
| `{"program": "my-emulator", "arguments": ["--fullscreen", "{file.path}"]}` | Your own command |
| `null` | Browse without playing |

For your own command, set `program` to an executable on `PATH` or an absolute path, and put each option in a separate `arguments` string. Rift replaces `{file.path}` with the selected game’s full path. Existing configurations with a `program` keep working unchanged.

### Moving from RetroArch

A command of your own always comes first, so a console set up with RetroArch stays with it. To switch, remove `emulator` from that console. For a Pegasus export, open it without `--trust-legacy-launch`.

RetroArch keeps its saves and save states in its own folders, and standalone emulators do not look there. Save states cannot be moved. Copy in-game saves to the [emulator’s save folder](EMULATORS.md#where-files-live) before you continue a game, and keep the originals. Snes9x reads an `.srm` file with the name of the ROM. For SameBoy, rename the copy to `.sav`.

### Titles and versions

Rift turns dump-set file names into titles. `Legend of Zelda, The (USA) (Rev 1) [!].nes` appears as *The Legend of Zelda*, with **USA · Rev 1** as its version on the game page. When one console has two releases with the same title, their tiles show the version. Search matches titles and versions.

To show file names unchanged for a console, add `"titles": "file"` to its entry. Game IDs come from the file path, so changing this setting keeps your progress.

### Artwork in your ROM folders

Rift looks for a cover for each game in these places, in order:

1. An image beside the game with the same name, such as `Metroid (Europe).png`.
2. Inside the console’s ROM folder: `covers/`, `media/covers/`, `media/box2dfront/`, `boxart/` or `Named_Boxarts/`.

Screenshots come from `screenshots/`, `media/screenshots/`, `snaps/` or `Named_Snaps/`. An image matches the full file name, the tidied title, or the libretro thumbnail name, where the characters `` &*/:`<>?\|" `` become underscores. PNG, JPEG and WebP are supported.

To use folders elsewhere, set `"covers"` or `"screenshots"` on the console to a path or a list of paths. Relative paths start at the configuration file’s directory. A configured folder replaces the default locations. A cover you choose in Rift always takes precedence.

![Home, with recent games, new games and play time.](images/home.png)

## Ways to play

Open a game and choose the **Emulation** or **Native** tab to select what starts it. The **+** on the Native tab links a program you installed yourself, unlinks it again, or finds more native versions. A game you added yourself has **Play with** beside Play instead. Saves can differ between versions.

Below the game's figures, **Emulation** and **Native** show one list at a time. The tab with a tick has what **Play** starts.

- **Emulation** shows the emulator Rift uses for the console, whether it is installed and how well it runs the game. **Configure** opens its page.
- **Native** shows the first three projects that play this game. Your own version is listed below them when it is not one of these. Sort by recommendation, rating, downloads or last release. A project without reviews or a download count gets no rank for that. The rating is what people who use Rift say, never how popular a project is. Choose a row to read more, or **Select** to make an installed one your default.

**View all native projects** opens a page with every project for that game. Search it by name or author (**/**), and narrow it down by system, kind, status or rating. Everything about the selected project, and its installation, is beside the list. Choose **Add to comparison** on two or three projects to see them side by side.

A recompilation translates the original game code for a PC. A decompilation reconstructs source code that developers can build for a PC. A port adapts the game or its engine. Bring your own game files. Rift checks the selected copy against the project's setup file when available. A **Likely match** is based on a title. An **Incompatible copy** may need a different region or revision. Check the listed requirements before downloading.

### Who keeps what

| Where | What |
| --- | --- |
| Rift | The list of projects, what is known about each one, and the reviews people publish |
| The developers' GitHub repositories | The native ports and recompilations. Rift hosts none and links to no other copies |
| Your computer | The builds you install, your own game files and your saves. Rift uploads none of them |

### The catalogue

Discover shows Rift's own list of native games on GitHub. It is updated several times a day and holds names, descriptions, releases and setup files, never a game. While **Check for updates daily** is on, Rift fetches it once a day, or asks for what changed every hour. It also does so when you choose **Discover → Refresh catalogue**. No account is needed. It is the same for everyone, and Rift sends nothing about you or your library.

The list only says what there is. Before Rift installs a project, it asks GitHub for its current release and checksum, and installs nothing if GitHub does not answer.

With a GitHub account connected, **Refresh catalogue** also searches GitHub from your computer. After the first successful full search, Rift repeats it daily while open or at the next start. Searching for one game sends its title to GitHub and reuses a successful lookup for 15 minutes. Use the **Archived** maturity filter for retired projects. Installed projects remain visible.

### Optional public project lists

If you have permission to use a public list, save it as `$XDG_CONFIG_HOME/rift/projects.json` (normally `~/.config/rift/projects.json`). This file is separate from your library. It accepts a JSON array of GitHub names such as `["owner/repository"]`, or a saved GitHub repository search with an `items` array of objects containing `full_name`.

Refresh the catalogue to check up to ten new or stale names, oldest first. Rift ignores download links in the list and asks GitHub for each public project's releases and setup file. Names that were renamed, removed or blocked are skipped, so use a project's current name. The list is limited to 1 MiB. Removing it stops future list lookups. Previously discovered projects can remain in the cache.

A checksum confirms that the download matches the published file. Review the author and licence before installing. Setup runs in a sandbox. The game runs with your account's permissions. During setup, a percentage appears only when the project reports progress.

## Controls

| Action | Keyboard | Controller default |
| --- | --- | --- |
| Move between cards, games or the buttons of a page | Arrow keys | D-pad or left stick |
| Open the selection, then play | Enter | A |
| Use the selected button or picture on a game page | Enter | A |
| Go back | Esc | B |
| Toggle favourite on the game grid | F | X |
| Toggle wishlist on Missing Games | F | X |
| Open filters | T | Y |
| Choose what a game is played with, on its page | T | Y |
| Cycle game grid sort modes | S | Left stick click |
| Change the status on a game page | S | Left stick click |
| Search with the on-screen keyboard | | Right stick click |
| Fill the screen, or go back to a window | F11 | |
| Change the cover on a game page | C, or right-click the cover | |
| Larger or smaller covers | + / - | Y then LB for **Settings** |
| Switch between Home, Library and Discover | Q / E | Left / right shoulder |
| Page up or down | Page Up / Page Down | Left / right trigger |

Press `/` to search. Open **Show** to choose Favourites, Not started, Playing, Beaten or Mastered. Select the same option again to clear it. **Settings → Game Library → More filters** combines filters such as genre and decade. **All consoles** lists your systems by release year, oldest first. With a menu open, use Q/E or LB/RB to switch menus. In the game grid, click to open details or right-click to play. On the Home game cards, click to resume or right-click for details. **View all** opens the whole shelf in the library and leaves your own sort order alone. Home fits on one page: the window decides how many covers there are, and **Cover size** how large they are. **Discover native games** suggests projects that run on your system, with the ones recommended for your games first. It reads the same [catalogue](#the-catalogue) and reviews as Discover. Click the time-to-beat estimate on a game page to enter a value such as `8h 30m`, `90m` or `2.5h`.

The library is sorted by status. Press **S** in the game grid to cycle through the other orders. **Status** shows the games you are playing first, then not started, beaten and mastered. Each group is in order of series, then release. **Recently added** shows newer files first, using file modification time rather than the game's release date.

On a game page, A plays until you move to something else with the D-pad. From there it reaches every button: the cover, the disc, the status, the time to beat, other versions and the pictures. Where there is only text, the page scrolls.

### With a controller

While you use a controller, the bar at the bottom shows what the buttons do on the current page. It has the names of Xbox, PlayStation and Nintendo controllers, follows your own `pad.json` and goes away when you use the mouse or the keyboard.

The on-screen keyboard opens for the search in Library, Discover and Missing Games, and when you press A on any text field. Move with the D-pad and press A to type. X deletes, Y adds a space, a left stick click clears everything and B closes it. In fields where capitals matter, LB or RB switches between small letters, capitals and signs. The results of a search change while you type, and a real keyboard keeps working.

When Rift needs a file or folder, it opens a list you can use with a controller, with your home folder and your drives beside it. LT and RT move ten rows, and X uses the open folder when a folder is asked for. With the mouse or keyboard, the file dialog of your desktop opens instead.

**Settings → Controllers** shows the connected controller and what each button does. If A and B feel reversed, use `--pad-test` to identify the SDL names. Edit `pad.json` in the configuration directory and restart Rift. For example, set `"a": "escape"` and `"b": "return"` to swap them. Use an empty string to unbind a button.

## Settings

Select the gear at the top right or press the comma key. In Settings, **Q** / **E** or LB / RB switch categories. **Back**, Esc or B returns to the page you came from. Changes are saved at once.

| Category | What is there |
| --- | --- |
| General | Fullscreen, the application menu, quitting, frame rate over games, and what this computer has |
| Account | Signing in, your profile and picture, signing out, deleting the account |
| Appearance | Cover size, artwork and details |
| Game Library | Sorting, refreshing, adding games, consoles and their emulators, unavailable consoles, moved or renamed games, filters, collections and missing games |
| Emulation | Fullscreen play, save backups and your emulators |
| Native Gaming | Native versions, Discover, your GitHub account, Proton and Wine |
| Controllers | The connected controller and its buttons |
| Downloads | Daily update checks, available updates, a new version of Rift and running installs |
| About Rift | Version, a newer one if there is, release notes and problem reports |

### Rift account

You need no account to find, install and play games. With one you have a public profile and can publish reviews of native games. Nothing of your library, saves or progress is sent.

Select the person at the top right, or **Settings → Account**. Rift shows the ways to sign in that are switched on: Google, GitHub or a code sent to your email address. The first time, choose a username. A display name, a picture and a short text are up to you.

- **Everyone can see** your username, display name, picture, text, published reviews and the day you joined. Your email address is never shown.
- **Sign out** affects only this computer.
- **Delete account** removes the profile, picture, published reviews and sign-in from the server for good. Your games, saves and progress stay.

#### Reviews

Open a project in **Discover** and choose **Write a review**. Say how it runs: **Plays great**, **Has problems** or **Won’t run**. Then write what happened if you like, and choose **Publish**. Everyone sees it with your name, and with the system and version you played if the project is installed. You can change or remove it at any time.

- **Your specs** go with it: processor, graphics card, memory and system. Rift fills them in. Change them, or empty the field to keep them to yourself.
- **How did it run for you?** is for yourself. What you choose there stays on this computer until you publish a review, and your notes stay even then.
- **The label on a cover** is what you chose, otherwise what most reviews say. Without either, the GitHub stars stand there.
- Reading reviews needs no account.

### New versions of Rift

**Settings → Downloads → Update Rift automatically** checks GitHub when Rift starts and once an hour while it stays open. Official Linux and Windows packages enable this by default unless you previously turned off daily checks. A beta receives newer betas and stable versions. A stable version only receives stable releases.

Rift verifies the update signature and replaces its executable or AppImage in the same folder. Keep playing and reopen Rift when convenient. **About Rift** shows the running version and whether an update is ready. This does not install games or emulators. If you turn automatic updates off, **Check for updates daily** can still tell you about releases. **Check for updates** checks immediately and installs a newer Rift only if automatic updates are enabled.

If the update is unavailable, fails verification or cannot be written, use the [manual installation steps](INSTALL.md). A system package should be updated through its package manager.

## Command line

Use `./Rift-x86_64.AppImage` or, from the extracted archive, `./bin/rift` in place of `rift`.

| Command | Use |
| --- | --- |
| `rift --config /path/to/library.json` | Use an alternative folder configuration |
| `rift --fullscreen` | Open fullscreen |
| `rift --window-size 1280x720` | Set the initial window size |
| `rift --pad-test` | Show available input names and mappings |
| `rift --check` | Check each console’s folder, emulator and artwork, then quit |
| `rift --launch "Game title"` | Run a game by title, file name or ID and report the exit status |

## Existing Pegasus libraries

Open a trusted Pegasus JSON export with `rift --library /path/to/library.json`. If the native configuration is absent, Rift checks `${XDG_DATA_HOME:-$HOME/.local/share}/pegasus-launcher/library.json`. The source export is read-only. Regenerate it with your existing tools and click **Refresh library** to read the new file.

Games on a [console Rift knows](EMULATORS.md#consoles-and-sources) start in the emulator Rift manages for it. Launch commands in the export stay disabled by default. Enable them for an export you created and inspected with `rift --library /path/to/library.json --trust-legacy-launch`. Rift reads a quoted executable and arguments, then launches the program with your user permissions. Shell operators, variable expansion and pipelines are unsupported. Use native configuration or a trusted wrapper script for complex emulator setups. Keep imported game IDs stable to retain your history. Folder scanning uses its own IDs, so progress from the export stays with the legacy entries.

## Collections and covers

Place `catalogue.json` beside your configuration or Pegasus export. The [example catalogue](../examples/catalogue.json) shows how to group releases by series. Rift matches system IDs and normalised titles.

![Collections, showing progress across 25 series.](images/collections.png)

Find releases missing from your library on the **Missing Games** page. A gold star marks a wishlist entry.

Right-click a catalogue entry to update your wishlist, correct ownership or change whether it counts towards completion.

### Local artwork

Open game details and select a PNG, JPEG or WebP image you have permission to use. Rift stores your choice in its configuration directory. Imported libraries can also provide supported raster artwork.

![Ocarina of Time's page, with its status, play time and ways to play.](images/game-page.png)

See [artwork sources and credits](ASSET-OWNERSHIP.md#artwork). Third-party artwork remains the property of its owners and is excluded from Rift’s MIT licence. No affiliation or endorsement is implied.

### Cover shape and size

Covers are shown at 2:3. Rift uses, in order: the cover you chose, a portrait it fetched, the scan of the box, and the imported cover. A picture close to 2:3 is trimmed slightly to fit. Any other shape is shown whole over a blurred copy of itself. Your files are never changed.

The library shows four whole rows. Choose from two to six under **Settings → Appearance** or with `+` and `-`. Press the comma key to open or close Settings.

### Artwork and details for your games

Rift recognises the games you add and gets what they lack: a cover, a background and a logo, with the release date, developer, publisher, genre and a description. This needs no account or key. It happens at startup and when new games appear.

| Source | What it has |
|---|---|
| [libretro database](https://github.com/libretro/libretro-database) | Every release of a console and its details, collected from No-Intro, Redump, GameTDB, MAME and FinalBurn Neo |
| [Wikidata](https://www.wikidata.org/) | Which game it is, release date, developer, publisher, genre |
| [Wikipedia](https://en.wikipedia.org/) | The description, and a cover where no other source has one |
| [libretro thumbnails](https://thumbnails.libretro.com/) | Scans of boxes, logos, and pictures from the game |
| Steam | Covers, backgrounds and logos of games that are also sold there |

A game is matched by its console and file name, and arcade games by the name of their set, such as `dkong.zip`. If the name says nothing, Rift reads the ID of the disc or card, or compares the checksum of a card of up to 64 MB. A game sold under another name in another country gets the artwork of that release if its own has none. What leaves a doubt is not matched. Artwork and details that your library already has are never replaced. What was not found is tried again after 30 days.

Ports, recompilations and decompilations get the artwork of the game they are made from.

Rift fetches the list of all games of a console, so Wikidata and libretro never receive your file names, and your files are compared on your computer. They and Wikipedia see requests for the games you have. Steam receives the titles of [PC games you added yourself](#pc-games). Turn all this off in **Settings → Appearance → Find them automatically**.

Large backgrounds come from Steam, so few Nintendo games have one. The others show a picture from the game, or the colours of the cover. SteamGridDB has many more: choose **Settings → Appearance → Look for artwork now → Add SteamGridDB key** and enter the free key from [your SteamGridDB preferences](https://www.steamgriddb.com/profile/preferences/api). Rift sends it the names of the games that still lack something, and uses a result only when the name matches and the release year, if both are known, is within three years. Discover also gets covers for the games its projects are of, without a key from libretro and with one also from SteamGridDB. The key is stored in `steamgriddb.json`, readable only by your user; delete that file to stop.

Artwork is kept in `covers/` in the configuration directory and details in `~/.local/share/rift/details.json`.

### iiDB cover search (experimental)

**Live authenticated search, previews and downloads are unverified.** Tests use simulated replies. Local covers require no account.

Open the iiDB tab in the cover picker, enter your individual API key and click **Search**. Choose a matching title and select an image. iiDB receives your query and requests for the title and images. Rift keeps the key in memory only until you quit. [iiDB developer guide](https://iisu.network/wiki/iidb-developers/getting-started)

## Closing a game

While a game is open, **Play** on its page becomes **Cancel**. Save in the game first: Rift asks the emulator to close, and anything not saved may be lost. If it does not close, press the button again to force it. Your controller belongs to the emulator during a game, so use the mouse or keyboard. Only the Rift window that started the game can close it.

## Play history

Rift records a session that lasted at least five seconds. If the game crashed or closed with an error, it counts from one minute, so a long session is never lost and a failed start is not play time.

### When a game closes with an error

Rift shows the exit status and the last lines the emulator wrote, which usually name the cause. Scroll with the arrow keys or D-pad. **Copy details** copies the command and the output for a problem report. They can contain folder names, so read them before you post them.

### Moved or renamed games

Rift knows a game by its place, so a renamed file looks like a new game. For games with progress, your own cover or a native version, Rift remembers what the file was. When such a file is gone, **Settings → Game Library → Moved or renamed games** lists it with the files it could be now:

- **Same contents** means the file matches the old one by size and by samples of its contents.
- **Same title, other contents** is only a guess, for example another revision.

Choose the right one, or any other game of that console, and confirm. It then gets the favourite, status, play time, cover, native versions and save backups. Progress that both have is added together, which cannot be undone. Rift changes nothing without asking and never renames your files. If the emulator keeps saves beside the game, rename the save file to match yourself.

Only games that Rift has seen since this version can be found again. Games you deleted need no action: choose **Do not list it**, or leave them. Consoles that are unavailable or empty are not listed.

### How well a game runs

A game page shows how well the game runs in its emulator, from **Perfect** to **Does not run**, when the library file says so. Rift does not test games or look ratings up itself. In an exported library, give the game a `compatibility` object with `rating` (`perfect`, `great`, `playable`, `issues` or `broken`), `source`, and `"estimate": true` if it describes the console rather than the game.

### Status

| Status | Meaning |
| --- | --- |
| Not started | You have never played it |
| Playing | You have started it |
| Beaten | You finished the main story |
| Mastered | You finished everything |

A game is not started until you play it, and playing after that. Choose any status on the game page to set it yourself. Playing a beaten or mastered game again does not change its status.

## Backups

Back up `${XDG_CONFIG_HOME:-$HOME/.config}/retro/retro/` for progress, preferences, controller mappings and covers. Play history of native versions is in `~/.local/share/rift/rift.db`.

### Emulator saves

Rift can copy the in-game saves of its managed emulators before and after you play. This is **off** until you turn on **Settings → Emulation → Back up saves**. It is also on each game’s **Saves** page, where you can make a backup at any time and restore an earlier one.

- Save states are not copied, and neither are saves made by a command of your own or by RetroArch.
- Some emulators keep the saves of all games together. A backup then holds, and restores, those of every game in that emulator. The page says so before you restore.
- **xemu** keeps saves inside a large disk image, which Rift does not copy. Copy it yourself.
- Before restoring, Rift backs up what you have now. It never restores while a game is running.
- A backup is made only when something changed. Rift keeps up to 30 automatic backups and 1 GB for each game or emulator, but always the newest five. Those you make yourself stay.
- Saves over 256 MB are not copied. If a backup fails before a game starts, Rift says why and lets you **Play anyway**.

Backups are in `~/.local/share/rift/backups`, on the same disk as your saves. Copy that folder elsewhere to be safe from a broken disk.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| An imported game is blocked | Its console has no managed emulator, or its file type has to be converted or installed first. Start it to see the reason. Use the explicit trusted export command above only for a reviewed file. |
| An emulator fails to install | Open **Emulators** and select it to read the reason, then **Retry**. See [sources and limits](EMULATORS.md#install-and-update). |
| The shelf is empty | Run `rift --check`. Check the configuration path in Home, the folder permissions and the allowed extensions. Use **Refresh library** after correcting them. |
| A game fails to launch | Read the output Rift shows. Open the emulator from **Emulators** to finish its first setup. For your own command, run `rift --check`, then run the emulator with the same arguments in a terminal. Check the executable path, core path, file permissions and emulator-specific BIOS setup. |
| Covers are not found | Compare the image name with the game’s file name. `rift --check` shows how many covers each console found. Refresh after adding images. |
| `--launch` reports several games | Two releases share the title. Use the file name, such as `rift --launch "Tetris (USA)"`, or one of the listed IDs. |
| A pad is present but inactive | Check `rift --pad-test`, then focus the Rift window. The first SDL-mapped controller controls Rift. |
| iiDB replies with an authentication error | Re-enter your individual key in the cover picker and confirm it is active. |
| A state or preference file is invalid | Back up your Rift configuration directory before editing or restoring any JSON file. Rift preserves malformed state files so they can be recovered. |
