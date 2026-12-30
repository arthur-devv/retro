# Storage

Rift can keep everything it needs in one folder, `~/Rift` unless you choose another. Open **Settings › Storage** to see what is there, what is elsewhere, and how much space it takes.

Nothing is created or moved until you ask for it. A library that stays where it is keeps working.

[Folders](#folders) · [Moving your library](#moving-your-library) · [Saves](#saves) · [Everyday tools](#everyday-tools) · [What stays elsewhere](#what-stays-elsewhere) · [For developers](#for-developers)

## Folders

```text
Rift/
├── ROMs/<console>/             games
├── Updates/<console>/<game>/   updates
├── DLC/<console>/<game>/       add-ons
├── Saves/
│   ├── GameSaves/<console>/<game>/<emulator or port>/
│   └── SaveStates/<console>/<game>/<emulator or port>/
├── Native/<console>/<game>/        ports and recompilations
├── Mods/<console>/<game>/
├── Screenshots/<console>/<game>/
├── Emulators/  Firmware/  Runtimes/  Backups/  Downloads/
└── Metadata/                       the storage’s own ID and the list of checksums
```

`<game>` is a readable title and a code made from the game’s ID, such as `mario-kart-ds-3f9a0c21b7d4`. It stays the same when you rename the game. Rift makes these folders only when it has something to put in them. ROMs have no folder per game.

**Change folder…** moves the whole storage to another place, for example another disk. **Keep elsewhere…** does it for one category. Neither moves files that are there already: the old place is listed under **Elsewhere**, and **Move library here…** brings them over.

If the storage is on a disk that is not connected, Rift says so and changes nothing. It does not start again with empty folders.

## Moving your library

**Move library here…** first shows a preview: each console with its old and new folder, every file and its size, the saves that go along, what is backed up, and which settings name an old folder. Select a console to leave it out. Nothing has happened until you select **Move now**.

Then, in this order:

1. Rift checks that nothing changed since the preview, that no program is using the files and that there is enough space.
2. It copies your saves, emulator settings and library file to `Backups`.
3. On the same disk it renames files, which takes seconds and no extra space. To another disk it copies them and compares the SHA-256 of every copy.
4. It points your library to the new places, and checks that every game is found under the same ID. Play time, favourites, covers and status belong to that ID, so they stay.
5. Only now does it delete originals that were copied. A link remains at each old folder, so other programs still find the games.

An existing file is never overwritten. If a step fails, or you cancel, every file goes back. If the computer stops in the middle, the page offers to finish: before step 5 it puts everything back, after that it completes the move. A game cannot start while files are moving.

**Undo the last move…** puts everything back later, with saves you have made since. Moves are undone newest first.

## Saves

- Rift never replaces or deletes a save without asking.
- **Back up saves** copies the saves of every emulator Rift knows, wherever they are, and those beside your ROMs.
- **Restore saves…** lists your backups. If a save has changed since, Rift shows which, asks again, and backs up the newer one first.
- Saves and save states are kept apart. A save state works only in the emulator that made it.
- An emulator and a native port do not share a save folder. Rift would share one only after a test showed that both read the same files. No pair has been tested so far.

## Everyday tools

| Tool | What it does |
| --- | --- |
| **Scan for games…** | Looks through a folder and shows new games, games you have already, and files it cannot place. **Import** copies the new ones, checks each copy, and leaves the originals. |
| **Check files** | Compares games, updates, add-ons and firmware in the storage with their last checksum. The first check records them. |
| **Find duplicates** | Lists games that are stored twice, by content. Rift does not delete them. |
| **Clean up…** | Removes unfinished downloads and covers that can be fetched again. Never games, saves or finished downloads. |

A console that already has a folder in your library receives new games there. Rift can tell a console by a folder name, such as `nds`, or by a file type only one console uses.

## What stays elsewhere

Some files work only where they are, so Rift counts them and leaves them alone:

- **Saves, updates and firmware inside an emulator’s own folder.** The emulator decides where it reads them. Backups include the saves.
- **Native games that another program installed**, such as RecompLauncher. It would lose track of them.
- **Emulators from your system or Flatpak**, and those Rift installed before.

## For developers

The storage is a Rust library of its own, [`rift/crates/storage`](../rift/crates/storage/README.md). Its README describes the interfaces for the app, for native game discovery and for a home server later, and what happens after a crash. Settings are in `~/.config/rift/storage.json` and records of moves in `~/.local/share/rift/storage`. Both follow the XDG variables. Nothing uses the network.

You can add an emulator, or correct where one keeps its files, in `~/.config/rift/adapters.json`. It has the format of [`adapters.json`](../rift/crates/storage/src/adapters.json), and an entry with a known `id` replaces that one.
