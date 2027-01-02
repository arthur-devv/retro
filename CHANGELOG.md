# Release notes

## Unreleased

- **A complete library by itself.** Rift recognises the games you add and gets their covers, logos, release date, developer, genre and description, without an account or a key. It knows them by name, arcade set, disc ID or checksum from the No-Intro, Redump, GameTDB and arcade databases. Native versions share the artwork of their original game. Backgrounds come from Steam or the game itself, and a free SteamGridDB key adds larger ones for many others. Your own artwork is never replaced. [What is sent and how to turn it off](docs/GUIDE.md#artwork-and-details-for-your-games)

## Rift v0.9.0 (public beta)

- **Home on one page.** Your recent games, what is new, your progress and native games fit the window without scrolling, from small windows to 4K. Recent games show when and how long you played, and **View all** opens the whole shelf.
- **Native games on Home.** Home suggests ports, recompilations and decompilations that run on your system, also before you add any games. Those recommended for your games come first. [Discover](docs/GUIDE.md#the-catalogue)

## Rift v0.8.0 (public beta)

- **One download for Linux.** Rift now comes as an AppImage with everything it needs, for Ubuntu 24.04, Debian 12, Fedora, Arch Linux and others. It updates itself. Your library, saves and settings stay where they are when you switch from the archive, which is still available. [Install it](docs/INSTALL.md#linux)
- **A simpler download page.** The website shows one button for your system and keeps other formats out of the way.

## Rift v0.7.0 (public beta)

- **Automatic Rift updates.** Official Linux and Windows packages check for signed updates at startup and hourly while open. The new version runs the next time you open Rift. Change this under **Settings → Downloads**. Users on 0.6.0 or earlier need one manual upgrade.

## Rift v0.6.0 (public beta)

- **Refresh emulator detection.** Select **Check for updates** to find emulators you installed while Rift was open. On Windows, select **Installation folder** under a missing manual emulator to create and open the folder Rift checks.
- **SameBoy on Windows.** Rift checks for `sameboy.exe` directly in the installation folder first, then looks inside the newest matching `sameboy_winsdl_v*` folder. Keep the other files from the archive alongside it. [Windows setup](docs/WINDOWS.md)
- **Clearer downloads.** The app and website link to Rift releases. The website recommends the Windows installer, labels the portable ZIP and explains the unsigned beta and automatic installation limits.

## Rift v0.5.0 (public beta)

Native gaming and reliability. Rift keeps the list of projects, what is known about them and the reviews. The games themselves come from their developers' own GitHub pages, and your builds, game files and saves stay on your computer. [Who keeps what](docs/GUIDE.md#who-keeps-what)

- **Guided installs on Windows.** All nine projects Rift has a guide for, such as Ship of Harkinian and Zelda 64: Recompiled, can now be installed, updated and removed there too, with the same checks and save backups as on Linux. They have not been played on a real Windows PC yet.
- **Discover fills itself.** Rift fetches a list of the native games on GitHub that is updated several times a day, so you no longer need a GitHub account or a long search to see them. [How](docs/GUIDE.md#the-catalogue)
- **Nothing outdated gets installed.** Before every install from Discover, Rift asks GitHub for the project's current release and checksum. If GitHub cannot be reached, nothing is installed.
- **Compatibility for your system.** A project's reviews are also counted for Linux and Windows apart, with yours first.
- **Tested on both systems.** Changes to Rift's core are now tested on Windows as well as Linux, and once a week every guided project is installed from its real release on both.

## Rift v0.4.0 (public beta)

- **Discover says what it is for:** native games, which run on your PC without an emulator. The **Kind** filter explains recompilations, decompilations and ports. A project nobody has rated shows its GitHub stars, marked as popularity.
- **Rift accounts, if you want one.** Sign in and choose a username, a picture and a few words for your public profile. Everything else in Rift works without one. [What others see](docs/GUIDE.md#rift-account)
- **Reviews by people who use Rift.** Discover shows whether a native version **plays great**, **has problems** or **won’t run**, what happened and on what computer, also without an account. Sign in to publish your own. Your private notes stay on your computer. [How](docs/GUIDE.md#reviews)
- **PC games.** Add anything that runs on your computer, also with Proton or Wine, and it gets a place on the shelf with play time, status and cover. Projects from Discover can be added too. [How](docs/GUIDE.md#pc-games)
- **One entry for a game on several discs**, with the disc to start on its page. [Details](docs/GUIDE.md#games-on-several-discs)
- **Change consoles in the app.** Pick another folder, use your own emulator such as RetroArch, or remove a console, without editing a file.
- **At home on your desktop.** Rift can add itself to the application menu, open fullscreen, switch with F11 and be quit with a controller.
- **Save backups for emulators.** Rift can copy in-game saves before and after you play, and restore them from the game's page. Off until you turn it on under **Settings → Emulation**. [What is covered](docs/GUIDE.md#emulator-saves)
- **Renamed and moved games keep their progress.** Rift finds the file again and asks before it gives it the status, play time, cover and backups. [How](docs/GUIDE.md#moved-or-renamed-games)
- **Everything with a controller.** Every button on a game's page can be reached, files and folders are chosen in a list made for it, and an on-screen keyboard fills in the search and all other fields. A bar shows what the buttons do, with the names on your Xbox, PlayStation or Nintendo controller. [How](docs/GUIDE.md#with-a-controller)
- **Why a game did not start.** Rift shows the last lines the emulator wrote, ready to copy.
- **One missing folder no longer empties the library.** That console is marked unavailable, with the reason, and the rest loads.
- **Crashes keep your play time** if you played for at least a minute.
- **New versions of Rift** are announced once, in the app.
- Older versions of Rift cannot open the play history after this one has. Copy `~/.local/share/rift/rift.db` first if you may go back.

## Rift v0.3.0 (public beta)

- **Set up without writing a file.** Choose your games folder and Rift recognises the consoles, adds the games and installs the emulators they need. It finds usual places like `~/ROMs` by itself, and asks about files it cannot tell apart. Later, use **Settings → Game Library → Add games**. [How it works](docs/GUIDE.md#library-setup)
- **No stray entries for PS3, PS4 and Vita.** Of the `.bin` files in an installed game, only `eboot.bin` is on the shelf.
- **Covers in Discover.** With your SteamGridDB key, Rift finds the game behind every project, also behind names like LAS Recomp or Starship, and shows its cover. This happens once, in the background. Projects without a certain match get a plate with their title instead of plain text.

## Rift v0.2.0 (public beta)

- **Experimental Windows beta.** For 64-bit Windows 10 and 11, as an installer or a portable ZIP. It is not signed and has not been tested on real PCs yet. [Install it](docs/INSTALL.md#windows) · [Limits](docs/WINDOWS.md#platform-audit)
- **A page for the settings.** The gear opens a full page with eight categories, for mouse, keyboard and controller. It also shows your controller's buttons, running installs and the version of Rift.
- **Better matches.** Nintendo 64 games are compared by region and revision, and an add-on's ID is no longer mistaken for the game's. A copy a project cannot use is marked **Incompatible copy** and is never recommended.
- **One recommendation per game**, with its reason. If no native version has enough evidence behind it, Rift suggests your emulator. Your own choice is never changed.
- **Clearer projects.** Each page says how the version was made, when it was last released, whether its author archived it, and everything setup still needs. Archived projects are hidden unless you filter for them.
- **Your own project lists.** Put GitHub names in `projects.json` to have them checked as well. [How](docs/GUIDE.md#optional-public-project-lists)
- **Safer installs.** Cancelling or failing an install keeps your current way to play, and you can retry.
- **Fresher and faster.** Without an account, known projects are checked for new releases too. Refreshing the library reads only the games that changed.

## Rift v0.1.1 (public beta)

- **Starts on Debian 13.** The v0.1.0 download needed OpenSSL 4, which Debian 13 does not have. OpenSSL is now part of Rift, so one download works on Arch Linux and Debian 13.
- The guides and the project page are about Rift now, and the repository has moved to `arthur-devv/rift`. Your library and settings stay where they are.

## Rift v0.1.0 (public beta)

The first public build of the new app, in Rust and Tauri. It installs beside Retro and shares its library, progress and covers.

- **Discover.** Recompilations, decompilations and ports found on GitHub, with search, sorting and filters. The list starts empty: choose **Refresh catalogue** to fill it.
- **Ways to play.** A game's page shows emulation and its native versions together.
- **Compare versions** by downloads, supported systems and maturity. One can be marked as recommended, with the reason. Scores are your own; there are no public ratings.
- **Guided installs** of native versions, with checked downloads and save backups.
- **It is a beta.** Expect bugs, and back up your settings and saves first. Backing up emulator saves is not there yet. [Known limits](docs/ARCHITECTURE.md#known-limits)

## Unreleased

### New

- **Emulators.** Install, update, open and remove standalone emulators for 22 consoles from Home, one at a time or everything your library needs. Downloads are checked against their published checksums. [Sources, limits and test results](docs/EMULATORS.md)
- **Play without writing a command.** A console with a known ID uses its emulator automatically. If it is missing, Retro offers to install it when you start a game.
- **Default controls for melonDS**, which starts with none. When you start a DS game, Retro assigns your controller and the keyboard if melonDS has nothing assigned to them. Controls you set yourself are never changed.
- **Firmware status and import** for the emulators that need files from your console.
- **Emulator icons.** Every supported emulator shows its own icon, installed or not.
- **Portrait covers.** Every game is shown on a larger 2:3 cover, four rows to a screen, in the library, on Home and in collections. A portrait box scan is used when you have one. Art of another shape is shown whole, over a blurred copy of itself.
- **Cover size.** From two to six rows, with the slider at the bottom right, `+` and `-`, or **Filters**.
- **Find portrait covers.** With your own SteamGridDB key, Retro can fetch covers for the games that only have square or landscape art.
- **Game status.** Mark each game as not started, playing, beaten or mastered on its page, or press `S` there. Covers show a mark, Home counts beaten and mastered games, and **Filters** shows one status at a time. A game counts as playing once you have played it. Games you had marked complete are now mastered.
- **Close a game from Retro.** While a game is open, **Play** on its page becomes **Cancel**. Retro asks first, and can force a game that has stopped responding.
- **Sort by status**, the new default: playing, not started, beaten, then mastered, with each series kept together in release order. `S` changes the order, and the sort button in the top bar is gone.
- **How well a game runs** in its emulator, on its page, for libraries that include ratings.
- **PKG and CIA files.** Retro explains how to install one, hands it to the emulator where it can, and then plays the installed copy from the same entry.

### Changed

- **The app is now called Rift**, and so is its repository. The `retro` command of the Qt app, your settings and your library stay where they are.
- **A new look.** Matching icons throughout, soft shadows, smoother menus and pages, and the cover’s own colours behind each game page. Home fills the window with larger covers. The original box is now with the screenshots.
- A game page no longer has buttons for favourites and covers. Press `F` in the library for a favourite, and right-click the cover or press `C` on the page to change it.
- **Refresh library** is a button in the top bar, and the bottom bar is gone.
- **Home** and **Library** tabs in the top bar replace the sidebar, leaving more room for covers. Pick a console or your favourites from **Filters**. `Q`/`E` and the shoulder buttons switch tabs, and `H` no longer does anything.
- Covers load much faster, and a tile no longer shows the game’s initials while its cover is loading. A game without artwork shows its name on a plain cover.
- Scrolling is faster and smoother. One notch of the wheel moves the library by four rows, and quick turns add up.
- The page no longer moves when you point at a row that is partly out of view.
- Retro stays open while you play instead of hiding its window. Closing it during a game no longer closes the emulator.
- Leaving out `emulator` used to mean browse only. For the 22 known console IDs it now selects the managed emulator. Set `"emulator": null` to browse only. Your own `program` commands work as before.
- Games from a Pegasus export start in the managed emulator for their console. Launch commands in the export still need `--trust-legacy-launch`, and take precedence when you use it.
- Retro says when a console has no emulator, when a ROM is really a web page, and why MAME refused a set.
- Installed PS3, PS4 and Vita games named `eboot` take their title from their folder.
- The example configuration no longer uses RetroArch.

## v1.0.0

Retro’s first stable release for Linux x86-64. Your v0.1.0 progress, favourites, completion marks and chosen covers carry over unchanged.

### New

- **Readable titles.** Scanned games show tidied titles instead of dump-set file names. `Legend of Zelda, The (USA) (Rev 1) [!]` becomes *The Legend of Zelda*, and region, revision and disc tags become the game’s version. Add `"titles": "file"` to a console to keep file names.
- **Releases you can tell apart.** When one console has two releases with the same title, their tiles and Home cards show the version. Home cards also name the console. Search matches versions.
- **Automatic covers and screenshots.** Retro finds artwork beside each game and in `covers/`, `media/covers/`, `boxart/` and libretro `Named_Boxarts/` folders, and screenshots in `screenshots/`, `snaps/` and `Named_Snaps/`. Set `"covers"` or `"screenshots"` on a console to use other folders.
- **`retro --check`.** Reports each console’s folder, game count, covers found and emulator, and flags a missing emulator or core path before you launch anything.
- **A sample library.** Try Retro with a bundled two-console sample that needs no emulator.
- **`--launch` by file name.** When a title is shared, launch one release with its file name. The ambiguity message now lists file names.

### Improved

- Home thumbnails show the game’s initials while artwork is missing, matching the game grid.
- iiDB cover search is now labelled experimental rather than beta. Live use remains unverified.
- New tests cover title cleaning, artwork discovery, configuration checks and ambiguous launches through the installed executable.

### Upgrading

Back up your configuration directory, then extract the new archive to a separate folder. Run `./bin/retro --check` to confirm your setup.

## v0.1.0 public beta · revision 2

- Fixed the favourite shortcut changing a hidden game on Home. Removing the last favourite now returns input to Home, and refreshing the library preserves the Favourites view.
- Updated the application and launcher icon, screenshot gallery, installation guide and [contributor roadmap](ROADMAP.md).
- Added Arch Linux and Debian 13 package checks in clean containers. Use the [revision 2 downloads](https://github.com/arthur-devv/rift/releases/tag/v0.1.0) and `SHA256SUMS-r2`. The original tag is unchanged.

## v0.1.0 · original publication

Retro’s first release targets Linux x86-64. The project’s original work is available under the [MIT licence](LICENSE). It includes the desktop launcher and its interface. Bring your own games, emulators, cores and any required firmware.

### Library and play

- Scan local ROM folders by system and configure each emulator’s executable and arguments.
- Browse recent games, search, filter and track favourites, completion and play time. Compare your library with a local series catalogue.
- Navigate by keyboard, mouse or an SDL-mapped controller. Return to the library when the emulator exits.
- Choose local cover images, keep overrides across restarts and view supported legacy JPEG scans stored under PNG filenames.

### Installation and migration

Use the [original installation guide](https://github.com/arthur-devv/rift/blob/v0.1.0/README.md#build-and-install) or unpack the matching Arch Linux or Debian 13 archive. Check the package with `sha256sum --ignore-missing -c SHA256SUMS` in its own directory. The executable embeds the matching QML interface and uses shared system libraries.

Back up your Retro configuration before upgrading. Existing Pegasus exports open in browsing mode. Use `--library` with `--trust-legacy-launch` only for a reviewed export. Preserve the original IDs to keep progress. Native folder scanning uses separate IDs.

### Known limitation

**iiDB artwork retrieval is in beta.** Live authenticated search, preview and download have not been verified. Tests cover these operations using simulated replies and check that chosen artwork survives restart while the session key does not. Local artwork requires no iiDB account.
