# Rift architecture

Rift is a Rust core with a TypeScript interface in Tauri 2, in [`rift/`](../rift). It replaces Retro, the Qt app in `src/` and `qml/`, which stays in the repository until Rift can do everything it needs to ([what is missing](#audit)).

## Rules

- The core (`rift/crates/core`) decides; the interface shows. Scanning, sorting, filtering, launching and saving happen in Rust only.
- The interface never sends a file path to be read or run, except the program you pick for a native version, a PC game or a console. Pictures are requested by game ID, your own images by their row in a folder Rust has listed, and firmware files and games folders are chosen in a dialog that Rust opens. With a controller, which such a dialog does not hear, Rust lists the folders itself (`files`) and the answer is a row as well. Folders and unsorted games found during setup (`setup`) are chosen by their row as well.
- IPC types are generated from Rust into `rift/ui/src/bindings.ts`. A test fails when they are out of date.
- One entry per game. Emulation and native versions are ways to play it.
- Both apps share your data. The new one never needs a one-way import.

## Data

| What | Where | Who writes it |
| --- | --- | --- |
| Favourites, status, play time | `~/.config/retro/retro/state.json` | Both apps, under the same lock, merging only changed fields |
| View preferences, controller mapping | `memory.json`, `pad.json` next to it | Both apps |
| Your covers, fetched portraits | `covers/` next to `state.json` | Both apps, with the same names and formats |
| SteamGridDB key, games without a match | `steamgriddb.json`, `portraits.json` next to it | Both apps |
| Wishlist and corrections in collections | `collections.json` next to it | Both apps, merging only the changed release |
| Keyboard shortcuts | `keys.json` next to it, as Qt key codes | You; both apps read it |
| Releases in each series | `catalogue.json` beside the library | You; both apps read it |
| Emulators | `~/.local/share/retro/retro/emulators` | Both apps, one at a time under `.lock`, with the same receipts |
| Emulator settings, latest versions, also of Rift | `emulators.json` next to `state.json` | Both apps |
| Native versions, sessions, unsaved progress, what the files of played games were, PC games you added, the disc of each game | `~/.local/share/rift/rift.db` (SQLite) | The new app |
| Native versions Rift installed, their latest versions | `~/.local/share/rift/ports` | The new app, in the same form as emulators |
| Backups of native and emulator saves | `~/.local/share/rift/backups` | The new app |
| Wine and Proton prefixes | `~/.local/share/rift/prefixes/<version>` | One for each native version |
| Projects found on GitHub | `~/.local/share/rift/projects/index.db` | The new app. Only a cache: deleting it costs a new search |
| Projects Rift installed, with their settings, saves and prefix | `~/.local/share/rift/projects` | The new app, one folder each |
| GitHub sign-in, if you gave one | `account.json` in the same folder, readable by you only | The new app |
| Your Rift account, without its secret | `~/.local/share/rift/account.json` | The new app |
| Your Rift sign-in | The keyring of the system, or `session` next to it, readable by you only | The new app |

`state.json` remains the record while both apps exist. SQLite can replace it only at the cutover.

## Emulators

`rift/crates/core/src/emulators` holds one module for each concern:

| Module | Does |
| --- | --- |
| `registry` | Which emulators exist, where each can come from, how it starts |
| `host` | What this computer supports |
| `installation` | What is installed, by whom, and whether it runs or has firmware |
| `releases` | Latest versions and official downloads |
| `payload` | Downloaded emulators on disk: receipt, atomic replacement, recovery |
| `jobs` | One install, update or removal, with progress and cancelling |
| `manager` | The list, the queue, plans to agree to, settings |

An official release is installed only from GitHub, over HTTPS, with a published SHA-256 that matches. It is unpacked in a temporary folder and then moved into place. Removal deletes only the files listed in the receipt. A change that runs as root is never interrupted: Rift waits for it before quitting.

## Playing and progress

| Module | Does |
| --- | --- |
| `launch`, `session` | Starts a game and follows its processes until it ends |
| `output` | Passes on what a game writes and keeps the last 64 KiB to explain a failure |
| `store` | Progress in `state.json`, and everything in `rift.db` |
| `identity` | Recognises a file by its size and three samples of 256 KB |
| `engine/lost` | Games with progress whose file is gone, and giving their progress to another |
| `engine/own` | PC games: a title in `rift.db` with a native version, and an ID that is never used twice |
| `engine/consoles` | Changes one console in `library.json` and leaves the rest as it is |
| `engine/saves` | Which saves belong to a game in an emulator, and their backups |
| `release` | Rift releases, update preferences and signed executable replacement |

- **Missing folders.** A console whose folder cannot be read stays in the library with its `problem` and no games. Its games are not counted as lost.
- **Moved files.** Only games with progress are fingerprinted, in the background and only when the size or date changed. Nothing is reconnected without being confirmed, because two games can have the same title.
- **Emulator saves** use `saves` too, and are off by default. The registry names each emulator's folders, what to leave out (`savesExclude`) and why some cannot be copied (`savesUnavailable`). Links are not followed out of a folder and nothing is restored through one.

## Native versions

| Module | Does |
| --- | --- |
| `ports` | Which projects play which game, and how each one is installed, started and saved |
| `ports/copy` | Whether your copy of a game is one a project accepts, and handing it over |
| `ports/manager` | Install, update, removal and version checks, through the emulators' `jobs` and `payload` |
| `saves` | Backups, restoring, and bringing over a save from an emulator |
| `native` | Any version you link yourself, with Wine or Proton for Windows programs |
| `hardware` | Processor, memory, graphics, Vulkan and helper programs, read from files |
| `performance` | Load and memory of the running game, and the averages kept with each session |

`ports.json` lists the projects. One with a `guide` can be installed by Rift. The others publish no checksum or need steps of their own, so Rift only links to their page. `windows` in a guide names the Windows file, its program and, where it differs, the folder the project keeps its files in. `cargo test --test guides -- --ignored` installs every guided project from its real release, for Linux and for Windows; GitHub runs it once a week.

- **Your copy.** Cartridges are compared by SHA-1 in any byte order, discs only by their ID. A project that wants the game in its own folder gets a copy, never a link, because some write to it. Your file is only read.
- **Saves.** Rift backs them up before and after playing and before an update, removal, restore or import. A backup is made only when something changed. Of those made around playing, the newest 30 are kept within 1 GB, and never fewer than five. All others stay. Files that did not change are hard links to the previous backup. Removing a project leaves its saves alone.
- **Conversion.** Two formats are supported, both from RMG: Majora's Mask to Zelda 64: Recompiled and Star Fox 64 to Starfox 64: Recompiled. The save has to pass the game's own checksum. Save states are never converted.
- **Overlay.** MangoHud is off until you turn it on under **Settings → General**.

## Projects from GitHub

`ports` knows a few projects by name. `rift/crates/core/src/projects` finds the others by itself: developers publish on GitHub and do nothing for Rift.

| Module | Does |
| --- | --- |
| `discover` | Searches GitHub by words and topics, splits a search GitHub cuts off by date, and follows topics that turn out useful |
| `github` | Paces API requests and reads a release and its public setup file concurrently |
| `classify` | Whether a repository is a game that runs natively |
| `describe` | How a project was made, how far it says it is, and what its game is called |
| `naming` | Which game a project is probably of, from its description, its own name and other projects of that name |
| `art` | A cover for every project, from SteamGridDB with your key and from libretro, kept in the cache |
| `builds` | Which file of a release is for Linux or Windows |
| `index` | What was found, in SQLite |
| `shared` | Rift's own catalogue: packing an index, fetching it or what changed, and merging it into yours |
| `service` | Sends what a search finds to the database. Only the [catalogue service](CATALOGUE.md) in `rift/catalogue` uses it |
| `manifest` | Reads and checks `recomplauncher.json`, the open setup format |
| `identify`, `matching` | Which of your games a project plays, by the ID in your copy or by title |
| `install`, `program` | Download, checksum, unpack, look at the real file headers, move into place |
| `sandbox` | Runs setup steps and `prepare` in bubblewrap |
| `setup`, `values` | Your inputs, options and settings, and what is still needed to play |
| `manager` | The list, and one change at a time |

- **The shared catalogue.** `.github/workflows/catalogue.yml` searches four times a day, in rounds of ten minutes. Each round keeps its place and replaces the branch `catalogue` with one file, so what was found is there within minutes. It has everything found so far and everything published before, except what a later look rejected or GitHub says is gone. Only new and changed projects are read closely. A list a fifth shorter than the published one is not published. Rift fetches it at most once a day by itself and merges it into the local index. Where a [service](CATALOGUE.md) keeps the list in the database, Rift asks that for changes every hour instead; what you looked up later yourself wins. It is metadata only. Before an install `manager` asks GitHub for the project again, by its ID, and uses that answer's release, checksum and setup file, so a wrong catalogue cannot choose what is installed.
- **Discover.** The tab reads the local index and built-in guides. Optional [public project lists](GUIDE.md#optional-public-project-lists) supply GitHub names only. Looking on GitHub starts from its button, or once a day after a full search has finished.
- **How far it is.** Discovered, compatible (your copy has the ID it asks for), likely match (only the title is the same), needs setup, ready to play. The core decides which.
- **Trust.** Being found is not a recommendation. A project is installed only when you ask, from GitHub over HTTPS, and only with a SHA-256 published by GitHub that matches. That proves the file is the one on GitHub, not that it is harmless. Setup steps run sandboxed; the game itself runs with your rights, like any other program.
- **Network.** The setup format has no word for "needs the network", so setup steps have it. You can forbid it for each project.
- **Your copy.** An ID that differs from the one a project asks for stops the setup before anything runs.
- **Doubles.** Several projects for one game are listed under that game. A project that `ports` can install is shown once and installed there.
- **Downloads** (`opinion`) are GitHub's own counts for all files in a project's releases, kept for a day in `downloads.json`. Without an account GitHub allows 60 questions an hour, so only projects you open are counted; with one, those on screen are.
- **Recommended** explains one native suggestion per game. Rift checks the match, release status, a build for your system or a guide, setup features and your review. An incompatible copy, an archived project, an early build, a prerelease or your own **Won’t run** rules it out. Ways to play falls back to a configured emulator when no native option qualifies.
- **Refresh** walks the tree to detect additions, deletions and artwork changes. It reuses parsed filenames and, for single files with the same path, size and modification time, their IDs. Matching also requires an unchanged title, console and project index. Folders, sheets and playlists are always checked. These in-memory caches never replace installation checks.
- **Verdicts** are your own, with a note, in `reviews.json`. A score from an earlier Rift becomes one of the three. Only they affect recommendations. What others think comes from reviews published with a Rift account (`account/reviews`). A build with `VITE_SAMPLES=1` shows made-up ones to work on the design; published builds never do.
- **RecompLauncher's catalogue** is not used. Its data has no licence that allows it.

## Artwork and collections

| Module | Does |
| --- | --- |
| `covers` | Which picture a game shows, drawing it, and storing yours without its metadata |
| `files` | Lists folders and drives when a file is asked for with a controller |
| `pictures` | Lists your folders for the cover picker |
| `gamedb` | Which release a file is, by its name, arcade set, ID or checksum |
| `lookup` | Finds out about games through Wikidata and knows the art that needs no key |
| `portraits` | The background search for covers, backgrounds and logos, four games at a time |
| `iidb` | A search on iiDB, only when you ask for one |
| `catalogue` | Every release in a series, which you own, and your corrections |
| `keys` | Translates `keys.json` into what a browser calls the keys |
| `network` | The one way to the internet. `ask` refuses redirects and limits size and time |

`lookup` fetches the names of all games of a console with one query, because Wikidata allows only a few searches a minute, and then reads about the games you have, 60 at a time. Two games of one name on a console are told apart by the year or not at all. What it learns is kept in `details.json` and only fills in what the library leaves empty. To see what it makes of a library, run `cargo run --release --example complete`.

`gamedb` reads the lists of the libretro database, which are fetched for the consoles you have and kept for 30 days. Nintendo's product codes differ only in the last letter between countries, so releases with one code know each other's names. That is not used where two releases of one country share a code, the titles have different numbers, the years are far apart, neither title nor makers have a word in common, or Wikidata has both names as different games. To measure what is recognised and has art on every console, run `cargo run --release --example coverage -- <folder> 700`. It needs no games and writes a line for each to `coverage.tsv`.

SteamGridDB and iiDB get only titles and your key. The key goes to their API and never to their image servers. The iiDB key is not saved.

A project in Discover shows, in order: your own cover of the game it plays, the cover of its game from SteamGridDB or libretro, and a plate with its title. No project declares a cover of its own yet, so there is no step for that. `naming` proposes up to six names, and `portraits::the_game` accepts one only when SteamGridDB has a game of that name, or of which it is the full subtitle. The console or year in the description decides between games of the same name. What fits two games is no match, so a wrong cover is less likely than none.

Covers are looked for in the background after the list changes, most stars first, about three a second, and those on the screen go before all others. `project-art/answers.db` in the cache keeps what each name led to and `project-art/portraits/` one picture per game, so projects of the same game share it. Names without a match are tried again after 30 days. A refusal, an empty reply or no connection is not a miss: Rift leaves SteamGridDB alone for five minutes and goes on. To see what is found for a copy of the index and why the rest is not, run `cargo run --release --example covers`.

Which releases you own is worked out on every refresh and never stored. The keyboard is translated in one place, so the rest of the interface knows only the default keys, and a controller works whatever `keys.json` says.

## Accounts

`account` signs in to an optional Rift account on Supabase. Nothing else in the core depends on it. What someone may do is decided by the database, in [`supabase/migrations`](../supabase/migrations). [Setup, rules and modules](ACCOUNTS.md)

## Audit

| Area | Qt app | New app |
| --- | --- | --- |
| Library files, folder scanning, titles, covers | `Library`, `Scanner`, `Titles`, `Covers` | Migrated |
| Sorting, filters, search | `GameFilterModel` | Migrated to the core |
| Emulator detection, launch arguments, firmware checks | `emulators/*` | Migrated |
| Processes, play time, closing a game | `Launcher`, `ProcessSession` | Migrated |
| Home, Library, game page, filters, controller | `qml/` | Migrated |
| Native versions, Proton, Wine | None | New |
| Emulator install, update, removal, firmware import, PKG/CIA help | `emulators/Manager`, `Jobs` | Migrated |
| Cover picker, SteamGridDB portraits, iiDB | `CoverPicker`, `Portraits`, `IiDB` | Migrated |
| Collections, missing games, wishlist | `Collection`, `Catalogue` | Migrated |
| Custom keyboard shortcuts (`keys.json`) | `Keys` | Migrated |
| Guided installs of native versions, version checks | None | New |
| Hardware detection, performance monitoring | None | New |
| Finding, setting up and updating projects from GitHub | None | New |
| Backup and conversion of native saves | None | New |
| Backup of emulator saves | None | New |
| Finding moved or renamed games, on-screen keyboard | None | New |
| PC games, one entry for several discs, changing consoles in the app | None | New. The Qt app lists each disc |

## Phases

Each phase ends with both apps working and the tests passing.

1. **Core.** Done. Compared with the Qt app on a real library and on folder scans.
2. **Desktop app.** Done: Home, Library, game page, native versions, controller.
3. **Emulators.** Done: verified downloads, staged installs, updates, removal, progress and notifications.
4. **Artwork and collections.** Done: cover picker, SteamGridDB, iiDB, catalogue, missing games, wishlist, custom keys.
5. **Native versions.** Done: guided installs, version checks, save backups, two save conversions, hardware and performance information.
   Extended with discovery on GitHub and the open setup format.
6. **Cutover.** Packaging and CI for the new app are done. Still to do: SQLite becomes the record and the Qt app is retired. No row above is missing any more.

## Known limits

- The first game in a new Wine prefix can make Wine ask to install Mono. Answer it once; Proton does not ask.
- Without `umu-run`, Proton starts outside the Steam runtime. Some games may need `umu-run`.
- The AUR is offered only with `paru` or `yay`. Its packages are built without being shown first, and Rift says so before it starts.
- AVIF images cannot be used as covers, although the Qt app reads them.
- Emulator saves and native saves are kept apart. Bringing one over copies it once; the two are not kept in sync.
- The save conversions were tested with made-up saves only, since no real one was at hand.
- Memory is measured every 10 seconds, because counting it pauses a large game for a moment. A game in a Flatpak shows no overlay.
- An older build cannot open `rift.db` once a newer one has changed its layout. v0.3.0 and earlier cannot after the version that finds renamed games.
- xemu's saves are inside a disk image and are not backed up.
- Discovery on GitHub is by words, so it lists some projects that are not games and misses some that are.
- Guided installs on Windows were tested with the real releases, and the programs were started under Wine to see where they keep their files. Nobody has played them on a real Windows PC with Rift yet.
- Starship and Unleashed Recompiled publish no checksums, so Rift only links to them.
- Setup programs of projects run only in bubblewrap, so these projects cannot be set up on Windows. On a system that forbids unprivileged user namespaces they stop with an error, and Rift never runs them without it.
- Some projects' setup programs do not work under Proton. You can cancel them; the end of their output is shown and all of it is in `setup.log`.
- The system keyring for Rift accounts has been tried only without one on Linux, where a private file takes its place. Windows and macOS are untested, and there is no Rift for macOS yet.

## Build

Needs Rust, Node.js, Perl, WebKitGTK 4.1 and SDL2. OpenSSL is compiled in, because Arch Linux and Debian ship different major versions of it.

```sh
cd rift/ui && npm ci && npm test && npm run build
cd .. && cargo test && cargo build --release --features custom-protocol
./target/release/rift --help
```

`rift/package.sh` builds the archive that is published, with the licences of everything in it. `rift/appimage.sh` turns it into the AppImage. Run both on Debian 12, as CI does: the libraries it bundles must be older than those of the systems it runs on.

In an AppImage, [`appimage.rs`](../rift/crates/core/src/appimage.rs) points GTK and WebKit at the bundled parts. Call `.outside()` on every program Rift starts, so that emulators get your environment and not the one inside the image.

### Signing automatic updates

Both official package scripts enable the `self-update` feature. Leave it off for downstream packages. Keep the private Ed25519 key outside the repository and back it up securely. Only the public key in `rift/crates/core/src/release/public-key.hex` ships with Rift. Losing the private key requires a manual upgrade to trust a new one.

[The release workflow](RELEASING.md) signs with `rift/sign_updates.py`, which takes the two executables and the whole AppImage, because that has an update of its own. Each `.update` file starts with a 64-byte Ed25519 signature over the format, version, channel, platform and SHA-256 of the remaining bytes. This channel must match GitHub's pre-release flag, so it is `stable` for every release after 0.9.0, betas included. The tool refuses a key that is not Rift's, and checks every file as Rift would before it installs one.

There is no other update metadata. Rift reads the list of releases on GitHub, so an update exists from the moment its release is published, with all files.

The updater takes only the executable, or the AppImage as a whole. It leaves icons, launch arguments, configuration, saves, bundled documents and Windows installer metadata alone. Linux replaces the file atomically. Windows moves the running image to a versioned `.previous` file before placing the replacement and attempts to restore it on failure. After closing Rift you can remove old backups. If interrupted during that move, rename the previous image back to `rift.exe` or reinstall.

After changing a type that crosses IPC, run `RIFT_BINDINGS=write cargo test`.
