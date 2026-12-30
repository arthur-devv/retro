// Generated from Rust by src/bindings.rs. Do not edit.

export type Category = "roms" | "updates" | "dlc" | "gameSaves" | "saveStates" | "native" | "emulators" | "firmware" | "runtimes" | "mods" | "screenshots" | "backups" | "downloads" | "metadata";

export type StorageRef = string;

export type FileKind = "game" | "update" | "dlc" | "save" | "saveState" | "artwork" | "other";

export type Kind = "invalid" | "notFound" | "conflict" | "inUse" | "offline" | "noSpace" | "corrupt" | "cancelled" | "io";

export type Error = { kind: Kind, 
/**
 * Written for the person using Rift.
 */
message: string, };

export type State = "ready" | "missing" | "notAFolder" | "readOnly" | "offline";

export type Folder = { key: Category, label: string, path: string, state: State, 
/**
 * You chose this place yourself.
 */
custom: boolean, };

export type Overview = { root: string, 
/**
 * Set up, and there.
 */
ready: boolean, 
/**
 * Set up before, but its disk or share is not connected.
 */
offline: boolean, folders: Array<Folder>, 
/**
 * Something is changing files right now, here or in another program.
 */
working: boolean, 
/**
 * The migration that was interrupted, unless `working`.
 */
unfinished: string | null, 
/**
 * Newest first.
 */
history: Array<Record>, 
/**
 * Places a category was kept before, while files are still there.
 */
previous: { [key in Category]?: Array<string> }, };

export type Place = { category: Category, label: string, path: string, bytes: number, files: number, 
/**
 * A migration can bring it into the storage.
 */
movable: boolean, 
/**
 * Why it stays where it is.
 */
note: string, };

export type Row = { key: Category, label: string, path: string, state: State, custom: boolean, bytes: number, files: number, elsewhere: Array<Place>, elsewhereBytes: number, };

export type Usage = { root: string, ready: boolean, offline: boolean, bytes: number, elsewhereBytes: number, free: number, disk: number, categories: Array<Row>, };

export type Status = "new" | "duplicate" | "conflict" | "needsConsole" | "problem";

export type Item = { title: string, kind: FileKind, console: string | null, 
/**
 * What to copy, and where to. A disc image has several files.
 */
files: Array<[string, string]>, bytes: number, status: Status, note: string, };

export type Found = { items: Array<Item>, 
/**
 * Files the library has already.
 */
known: number, 
/**
 * Saves, artwork and everything else that is not a game.
 */
ignored: number, };

export type Imported = { imported: number, bytes: number, failed: Array<[string, string]>, 
/**
 * Checked copies whose original could not be deleted.
 */
kept: Array<string>, };

export type Verified = { intact: number, 
/**
 * Seen for the first time. The next check compares with this one.
 */
recorded: number, changed: Array<StorageRef>, missing: Array<StorageRef>, };

export type Duplicates = { bytes: number, files: Array<string>, };

export type Junk = { path: string, bytes: number, 
/**
 * "Unfinished downloads", "Unfinished copies" or "Caches".
 */
kind: string, };

export type Cleaned = { files: number, bytes: number, 
/**
 * Files that could not be removed.
 */
kept: number, 
/**
 * Programs that were using a folder, which was then left alone.
 */
busy: Array<string>, };

export type Backup = { id: string, path: string, created: number, reason: string, labels: Array<string>, files: number, bytes: number, };

export type Restored = { restored: number, unchanged: number, 
/**
 * Files that are there with other content. When this is not empty and
 * you had not agreed to replace them, nothing was restored.
 */
differ: Array<string>, 
/**
 * Where the replaced files were copied to first.
 */
safety: string | null, };

export type Phase = "planned" | "moving" | "finishing" | "done" | "undoing" | "undone";

export type Progress = { phase: Phase, 
/**
 * The backup made before files moved.
 */
backup: string | null, 
/**
 * What needs a look, such as an original that was kept.
 */
warnings: Array<string>, };

export type Record = { id: string, created: number, games: number, bytes: number, phase: Phase, 
/**
 * The backup made before files moved.
 */
backup: string | null, 
/**
 * What needs a look, such as an original that was kept.
 */
warnings: Array<string>, };

export type Line = { name: string, bytes: number, files: number, };

export type UnitPreview = { 
/**
 * What to pass to plan only some of them.
 */
key: string, console: string, name: string, source: string, target: string, games: number, files: number, saves: number, bytes: number, copy: boolean, blocked: string | null, 
/**
 * Everything directly inside the source.
 */
entries: Array<Line>, 
/**
 * Updates and DLC that go to a folder of their own.
 */
sorted: Array<Line>, };

export type Preview = { id: string, units: Array<UnitPreview>, games: number, files: number, bytes: number, link: boolean, 
/**
 * Saves and settings that are copied to Backups first.
 */
backups: Array<Line>, backupBytes: number, 
/**
 * The library file, and how many entries change in it.
 */
library: [string, number] | null, 
/**
 * Settings of other programs that name an old folder. They are not
 * changed, and the links keep them working.
 */
mentions: Array<string>, 
/**
 * Programs using the files now.
 */
busy: Array<string>, 
/**
 * Space the copies need, and what is free there.
 */
needed: number, free: number, 
/**
 * Why it cannot be applied as it is.
 */
problem: string | null, };
