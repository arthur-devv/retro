// Generated from Rust by desktop/src/bindings.rs. Do not edit.

export type Status = "playing" | "unplayed" | "beaten" | "completed";

export type Game = { id: string, title: string, version: string, ambiguous: boolean, console: string, 
/**
 * Changes with the cover; empty when there is none.
 */
cover: string, playable: boolean, native: boolean, 
/**
 * You added it, so it has no emulator.
 */
own: boolean, favorite: boolean, status: Status, playCount: number, playTime: number, lastPlayed: number, timeToBeat: number, timeToBeatIsYours: boolean, };

export type Runner = "windows" | "linux" | "wine" | "proton";

export type NativeVersion = { id: number, name: string, program: string, arguments: Array<string>, runner: Runner, 
/**
 * The Proton folder, for that runner.
 */
proton: string, 
/**
 * The project it is, when Rift installed it.
 */
port: string, };

export type PlayOption = { 
/**
 * "emulation" or "native:" and a number.
 */
key: string, name: string, detail: string, 
/**
 * Why it cannot start now, or empty.
 */
problem: string, 
/**
 * In seconds, with this version alone.
 */
playTime: number, version: NativeVersion | null, };

export type Performance = { 
/**
 * Percent of the whole processor, by the game alone.
 */
processor: number, 
/**
 * Bytes, by the game alone.
 */
memory: number, 
/**
 * Percent, by everything on the screen.
 */
graphics: number | null, 
/**
 * Of the graphics card, in degrees Celsius.
 */
temperature: number | null, };

export type LastSession = { name: string, started: number, seconds: number, performance: Performance, };

export type Compatibility = { rating: string, source: string, estimate: boolean, };

export type GameDetails = { id: string, description: string, 
/**
 * The page on Wikipedia that is from, or 0.
 */
page: number, developer: string, publisher: string, genre: string, players: number, release: string, releaseYear: number, emulator: string, compatibility: Compatibility | null, hasLogo: boolean, hasBox: boolean, 
/**
 * You chose the cover it has.
 */
ownCover: boolean, screenshots: number, options: Array<PlayOption>, 
/**
 * What its discs are called, when there are several.
 */
discs: Array<string>, 
/**
 * Which of them it starts with.
 */
disc: number, preferred: string, 
/**
 * The last one that was measured.
 */
lastSession: LastSession | null, };

export type Console = { shortName: string, name: string, abbr: string, brand: string, year: number, date: string, note: string, order: number, count: number, hasIcon: boolean, 
/**
 * Why its games are not here now, or empty.
 */
problem: string, };

export type Facet = { name: string, count: number, };

export type Facets = { genres: Array<Facet>, decades: Array<Facet>, franchises: Array<Facet>, };

export type Running = { game: string, option: string, name: string, stopping: boolean, };

export type Source = "system" | "upstream" | "aur" | "flatpak" | "external";

export type EmulatorStatus = "unsupported" | "missing" | "queued" | "downloading" | "installing" | "failed" | "updateAvailable" | "installed";

export type SourceChoice = { source: Source, label: string, 
/**
 * What it is called there.
 */
package: string, };

export type FirmwareView = { name: string, help: string, required: boolean, present: boolean, canImport: boolean, };

export type FolderView = { label: string, note: string, 
/**
 * False when it is not one folder, but beside each game.
 */
fixed: boolean, };

export type EmulatorView = { id: string, name: string, consoles: string, status: EmulatorStatus, statusText: string, 
/**
 * More about the status, or why it failed.
 */
detail: string, installed: boolean, busy: boolean, 
/**
 * Something in the library needs it.
 */
required: boolean, 
/**
 * Empty when it is not installed.
 */
installedVersion: string, latestVersion: string, 
/**
 * Where the installed copy came from.
 */
source: string, 
/**
 * Of a download, from 0 to 1.
 */
progress: number | null, canCancel: boolean, canUninstall: boolean, 
/**
 * Where it can be installed from here, the best first.
 */
sources: Array<SourceChoice>, firmware: Array<FirmwareView>, firmwareStatus: string, 
/**
 * It takes a package to install, instead of only offering a menu for it.
 */
installsPackages: boolean, folders: Array<FolderView>, limitations: string, evidence: string, };

export type Emulators = { items: Array<EmulatorView>, installed: number, updates: number, requiredMissing: number, checking: boolean, autoCheck: boolean, fullscreen: boolean, 
/**
 * Copy the saves before and after playing.
 */
backUpSaves: boolean, };

export type Action = "install" | "update" | "uninstall";

export type Wish = "install" | "update" | "uninstall" | "allMissing" | "allRequired" | "allUpdates";

export type Plan = { action: Action, ids: Array<string>, source: Source | null, title: string, body: string, 
/**
 * Empty when there is nothing to do but read.
 */
button: string, 
/**
 * Ask before doing it.
 */
confirm: boolean, };

export type PortView = { id: string, name: string, console: string, 
/**
 * Which copy it needs.
 */
needs: string, limitations: string, website: string, 
/**
 * Rift can install it. The others are only linked to.
 */
guided: boolean, status: EmulatorStatus, statusText: string, 
/**
 * More about the status, or why it failed.
 */
detail: string, installed: boolean, busy: boolean, installedVersion: string, latestVersion: string, 
/**
 * Of a download, from 0 to 1.
 */
progress: number | null, canCancel: boolean, 
/**
 * The games in the library it plays.
 */
games: Array<string>, };

export type Ports = { items: Array<PortView>, updates: number, checking: boolean, };

export type Verdict = "accepted" | "refused" | "unknown";

export type CopyCheck = { verdict: Verdict, text: string, };

export type Need = { name: string, 
/**
 * Unknown when the computer does not say.
 */
met: boolean | null, detail: string, };

export type Backup = { id: string, 
/**
 * Seconds since 1970.
 */
created: number, reason: string, files: number, bytes: number, };

export type Importable = { emulator: string, 
/**
 * Seconds since 1970.
 */
modified: number, };

export type PortDetails = { port: string, game: string, copy: CopyCheck, needs: Array<Need>, firstStart: string, 
/**
 * Where it keeps saves and settings.
 */
folder: string, saves: number, 
/**
 * Newest first.
 */
backups: Array<Backup>, importable: Importable | null, 
/**
 * How this game starts with it, or empty when it is not linked.
 */
option: string, };

export type ConsoleSetup = { id: string, name: string, folder: string, games: number, 
/**
 * Why the folder cannot be opened, or empty.
 */
problem: string, 
/**
 * The emulator Rift would use, or empty when it has none.
 */
usual: string, 
/**
 * The emulator Rift uses, or empty.
 */
emulator: string, 
/**
 * A program of your own that is used instead, or empty.
 */
program: string, arguments: string, };

export type GameSaves = { emulator: string, 
/**
 * The emulator keeps the saves of all its games together.
 */
shared: boolean, 
/**
 * Why they cannot be backed up, or empty.
 */
unavailable: string, files: number, 
/**
 * Newest first.
 */
backups: Array<Backup>, };

export type Graphics = { name: string, driver: string, 
/**
 * The newest version its driver offers, or empty.
 */
vulkan: string, };

export type Helper = { name: string, present: boolean, about: string, };

export type Hardware = { system: string, kernel: string, processor: string, threads: number, 
/**
 * The newest vector instructions it has.
 */
vectors: string, memory: number, graphics: Array<Graphics>, helpers: Array<Helper>, };

export type Portraits = { hasKey: boolean, busy: boolean, 
/**
 * From 0 to 1.
 */
progress: number, status: string, };

export type ArtKind = "iisu" | "originalBox";

export type IidbResult = { title: string, note: string, 
/**
 * Names its preview, or empty while there is none.
 */
preview: string, };

export type Iidb = { hasKey: boolean, busy: boolean, status: string, art: ArtKind, choosingTitle: boolean, results: Array<IidbResult>, };

export type System = "linux" | "windows";

export type Role = "game" | "disc" | "dlc" | "update" | "key" | "other";

export type Evidence = "otherCopy" | "title" | "id";

export type Stage = "idle" | "queued" | "downloading" | "installing" | "settingUp";

export type ProjectJob = { id: string, stage: Stage, text: string, 
/**
 * From 0 to 1.
 */
progress: number | null, canCancel: boolean, 
/**
 * Why the last change failed, or empty.
 */
error: string, };

export type Account = "none" | "tool" | "token";

export type Projects = { total: number, 
/**
 * How many of your games one of them plays.
 */
games: number, installed: number, updates: number, searching: boolean, searchText: string, searchProgress: number, error: string, 
/**
 * Seconds since 1970, or 0.
 */
searched: number, account: Account, 
/**
 * The command-line tool is there to sign in with.
 */
tool: boolean, jobs: Array<ProjectJob>, 
/**
 * Goes up when a list or a page has to be read again.
 */
revision: number, };

export type Scope = "library" | "installed" | "playable" | "all";

export type Making = "recompilation" | "decompilation" | "port";

export type Maturity = "released" | "beta" | "early" | "archived";

export type Offer = "installable" | "guided" | "manual";

export type ProjectSort = "popular" | "updated" | "title" | "mine";

export type Standing = "discovered" | "otherCopy" | "compatible" | "installed" | "playable";

export type ProjectQuery = { scope: Scope, text: string, 
/**
 * Only the ones with a build for it.
 */
system: System | null, making: Making | null, maturity: Maturity | null, offer: Offer | null, 
/**
 * Empty for every console.
 */
console: string, 
/**
 * The projects of one game, likeliest first. Nothing else counts then.
 */
game: string, sort: ProjectSort, 
/**
 * How many to show, or 0 for all.
 */
limit: number, };

export type Outcome = "great" | "problems" | "broken";

export type Review = { verdict: Outcome, note: string, };

export type ProjectGame = { id: string, title: string, evidence: Evidence, 
/**
 * Why this is the one to try among the projects of this game, or empty.
 */
recommended: string, };

export type ProjectRow = { id: string, title: string, owner: string, 
/**
 * Its name on GitHub, in small letters. Reviews are kept by it.
 */
repository: string, about: string, 
/**
 * What the game itself is called, or empty.
 */
plays: string, 
/**
 * Their names.
 */
consoles: Array<string>, making: Making, maturity: Maturity, standing: Standing, 
/**
 * 0 when it is not known.
 */
stars: number, 
/**
 * Of all its releases, or null when they were not counted yet.
 */
downloads: number | null, 
/**
 * There were more than that.
 */
moreDownloads: boolean, 
/**
 * Yours.
 */
review: Review | null, version: string, 
/**
 * When that came out, as a date and time.
 */
published: string, 
/**
 * Which cover there is when you do not have the game: empty for none, and
 * "wanted" when it may be found.
 */
art: string, linux: boolean, windows: boolean, 
/**
 * It has a setup file that Rift reads.
 */
described: boolean, 
/**
 * Why it cannot be installed, or empty.
 */
refusal: string, installed: boolean, update: boolean, test: boolean, 
/**
 * Rift's own guide for it, to install it with instead, or empty.
 */
port: string, games: Array<ProjectGame>, };

export type ProjectConsole = { id: string, name: string, count: number, };

export type ScopeCounts = { all: number, library: number, installed: number, playable: number, };

export type ProjectList = { total: number, items: Array<ProjectRow>, counts: ScopeCounts, consoles: Array<ProjectConsole>, };

export type BuildView = { system: System, file: string, size: number, 
/**
 * Why Rift will not install it, or empty.
 */
refusal: string, };

export type InputView = { id: string, label: string, help: string, role: Role, required: boolean, folder: boolean, file: boolean, extensions: Array<string>, 
/**
 * Your file, or empty.
 */
path: string, check: CopyCheck | null, };

export type OptionView = { id: string, label: string, note: string, on: boolean, required: boolean, licence: string, licenceUrl: string, };

export type SliderView = { min: number, max: number, step: number, };

export type BindingView = { key: string, label: string, value: string, };

export type SettingView = { id: string, label: string, help: string, group: string, advanced: boolean, enabled: boolean, choices: Array<string>, slider: SliderView | null, bindings: Array<BindingView>, 
/**
 * The choice or the number it has now, or what else is in the file.
 */
value: string, };

export type ActionView = { id: string, label: string, help: string, clears: boolean, };

export type EditionView = { id: string, name: string, console: string, };

export type ProjectDetails = { row: ProjectRow, game: string, 
/**
 * The game it is in the library as, when it plays none of yours.
 */
shelf: string, website: string, licence: string, stars: number, archived: boolean, version: string, published: string, builds: Array<BuildView>, 
/**
 * What it will ask for, or asks for once it is installed.
 */
inputs: Array<InputView>, notes: string, installedVersion: string, system: System | null, editions: Array<EditionView>, edition: string, 
/**
 * It has to be set up before it can be played.
 */
needsSetup: boolean, 
/**
 * What is missing before that can start, or empty.
 */
missing: string, prepares: boolean, options: Array<OptionView>, settings: Array<SettingView>, actions: Array<ActionView>, folder: string, 
/**
 * How the game starts with it, or empty when it is not linked.
 */
option: string, saves: number, 
/**
 * Newest first.
 */
backups: Array<Backup>, };

export type ProjectChange = { "type": "input", id: string, path: string | null, } | { "type": "option", id: string, on: boolean, } | { "type": "setting", id: string, value: string, } | { "type": "binding", key: string, value: string, };

export type NewRelease = { 
/**
 * The newer version, or empty.
 */
newer: string, checking: boolean, automatic: boolean, supported: boolean, downloading: boolean, ready: boolean, problem: string, };

export type FileMatch = { game: string, file: string, 
/**
 * The files have the same contents, and not just the same title.
 */
sameFile: boolean, };

export type LostGame = { id: string, title: string, console: string, 
/**
 * Where it was, below the folder of its console.
 */
file: string, favorite: boolean, status: Status, playTime: number, lastPlayed: number, 
/**
 * What it could be now, the most likely first.
 */
matches: Array<FileMatch>, };

export type LibraryKind = "new" | "folders" | "export";

export type Provider = "google" | "github";

export type SignInWays = { google: boolean, github: boolean, email: boolean, };

export type Keeping = "system" | "file" | "memory";

export type Profile = { id: string, username: string, displayName: string, bio: string, 
/**
 * Changes with the picture; empty when there is none.
 */
picture: string, 
/**
 * It belongs to the people who make Rift.
 */
official: boolean, 
/**
 * When the profile was made.
 */
created: string, };

export type AccountStage = "off" | "out" | "waiting" | "loading" | "new" | "in";

export type RiftAccount = { stage: AccountStage, 
/**
 * The page the browser should show, while waiting for it.
 */
page: string, 
/**
 * Only when the stage is `in`.
 */
profile: Profile | null, email: string, 
/**
 * `google`, `github` or `email`.
 */
provider: string, keeping: Keeping, 
/**
 * Why the latest state could not be loaded, or empty.
 */
problem: string, };

export type CommunityRating = { great: number, problems: number, broken: number, };

export type PublishedReview = { 
/**
 * The repository on GitHub, in small letters.
 */
project: string, verdict: Outcome, 
/**
 * What happened, or empty.
 */
text: string, 
/**
 * The author's computer, as far as they want to say.
 */
specs: string, 
/**
 * What it was played on, `linux` or `windows`, or empty.
 */
system: string, version: string, 
/**
 * A moderator took it down. Only its author gets such a one.
 */
hidden: boolean, created: string, author: Profile, };

export type ReviewPage = { reviews: Array<PublishedReview>, more: boolean, };

export type ProjectOpinion = { rating: CommunityRating | null, 
/**
 * The same for each system it was played on, `linux` and `windows`. A
 * review can leave that out.
 */
systems: { [key in string]: CommunityRating }, 
/**
 * What you published. Nothing when you are signed out.
 */
yours: PublishedReview | null, };

export type ReviewDraft = { verdict: Outcome, text: string, specs: string, system: string, version: string, };

export type ReviewsOf = { "type": "project", "id": string } | { "type": "person", "id": string };

export type Snapshot = { version: string, 
/**
 * This release is not a final one.
 */
beta: boolean, 
/**
 * The name of the connected controller, or empty.
 */
controller: string, controllerFamily: ControllerFamily, library: LibraryKind, games: Array<Game>, consoles: Array<Console>, facets: Facets, running: Running | null, refreshing: boolean, error: string, 
/**
 * How many games you did something with are no longer where they were.
 */
lost: number, release: NewRelease, emulators: Emulators, portraits: Portraits, iidb: Iidb, ports: Ports, projects: Projects, account: RiftAccount, };

export type GamesPlace = { folder: string, games: number, consoles: Array<string>, };

export type FoundConsole = { id: string, name: string, emulator: string, games: number, folder: string, 
/**
 * Where the library has this console already, or empty.
 */
known: string, };

export type ConsoleChoice = { id: string, name: string, };

export type Unsorted = { folder: string, games: number, extensions: Array<string>, 
/**
 * What to do about them, when choosing a console does not help.
 */
note: string, choices: Array<ConsoleChoice>, };

export type FoundGames = { folder: string, consoles: Array<FoundConsole>, unsorted: Array<Unsorted>, 
/**
 * The folder holds too much to read all of it.
 */
partial: boolean, };

export type ProblemKind = "failed" | "notInstalled" | "missingFirmware" | "savesNotBackedUp" | "needsInstall" | "missingLicence";

export type Problem = { kind: ProblemKind, message: string, };

export type Report = { 
/**
 * How it was started.
 */
command: string, 
/**
 * The end of what it wrote, or empty.
 */
output: string, };

export type Event = { "type": "libraryChanged" } | { "type": "gamesChanged", games: Array<Game>, } | { "type": "runningChanged", running: Running | null, } | { "type": "refreshingChanged", refreshing: boolean, } | { "type": "emulatorsChanged", emulators: Emulators, } | { "type": "releaseChanged", release: NewRelease, } | { "type": "portsChanged", ports: Ports, } | { "type": "projectsChanged", projects: Projects, } | { "type": "accountChanged", account: RiftAccount, } | { "type": "performanceChanged", performance: Performance, } | { "type": "portraitsChanged", portraits: Portraits, } | { "type": "iidbChanged", iidb: Iidb, } | { "type": "controllerChanged", name: string, family: ControllerFamily, } | { "type": "fileAsked", list: FileList, } | { "type": "collectionsChanged" } | { "type": "launchProblem", game: string, option: string, 
/**
 * The emulator it is about, or empty.
 */
emulator: string, problem: Problem, 
/**
 * What the program said, when it started at all.
 */
report: Report | null, } | { "type": "notice", text: string, } | { "type": "key", key: string, };

export type Sort = "status" | "franchise" | "title" | "releaseYear" | "lastPlayed" | "playTime" | "added";

export type GameQuery = { 
/**
 * Empty for every console, as are the other lists for every value.
 */
console: string, search: string, 
/**
 * Only favourites, or only the others.
 */
favourites: boolean | null, played: boolean, status: Status | null, genres: Array<string>, decades: Array<string>, franchises: Array<string>, sort: Sort, descending: boolean, };

export type WindowsRunner = { runner: Runner, name: string, path: string, };

export type Place = "recent" | "pictures" | "downloads" | "desktop" | "home";

export type FolderEntry = { name: string, isFolder: boolean, 
/**
 * In seconds.
 */
modified: number, };

export type Folder = { 
/**
 * Names this listing when something in it is picked.
 */
token: number, place: Place | null, 
/**
 * Only to show.
 */
path: string, canGoUp: boolean, entries: Array<FolderEntry>, };

export type FileEntry = { name: string, isFolder: boolean, 
/**
 * Of the kind that is asked for.
 */
fits: boolean, };

export type FileList = { 
/**
 * Names this listing when something in it is picked.
 */
token: number, title: string, 
/**
 * A folder is asked for, so the open one can be the answer.
 */
folder: boolean, 
/**
 * Only to show.
 */
path: string, canGoUp: boolean, 
/**
 * Where to start: your home folder and the drives.
 */
places: Array<string>, 
/**
 * Why there is nothing in it.
 */
problem: string, entries: Array<FileEntry>, };

export type ControllerFamily = "xbox" | "playStation" | "nintendo";

export type Release = { id: string, name: string, series: string, console: string, platform: string, 
/**
 * 0 when it is not known.
 */
year: number, 
/**
 * "game", "rerelease", "compilation" or "extra".
 */
kind: string, owned: boolean, 
/**
 * You said so; it was not found in the library.
 */
ownedByHand: boolean, wishlisted: boolean, 
/**
 * Towards completing the series.
 */
counts: boolean, 
/**
 * The game in the library that it is, or empty.
 */
game: string, 
/**
 * Changes with the cover; empty when there is none.
 */
cover: string, };

export type Series = { name: string, total: number, owned: number, firstYear: number, 
/**
 * The release whose cover stands for all of them, or empty.
 */
cover: string, };

export type Collections = { 
/**
 * There is a catalogue.
 */
loaded: boolean, 
/**
 * When it was made.
 */
built: string, series: Array<Series>, 
/**
 * In the order of the catalogue.
 */
releases: Array<Release>, total: number, owned: number, wishlisted: number, };

export type Decision = { "wishlist": boolean } | { "owned": boolean | null } | { "counts": boolean };

export type Have = "all" | "missing" | "owned" | "wishlist";

export type ReleaseSort = "year" | "title" | "console";

export type ReleaseQuery = { search: string, 
/**
 * Empty for all of them, as are the next two.
 */
series: string, console: string, decade: string, have: Have, 
/**
 * Also ports, compilations and what is not a game.
 */
extras: boolean, sort: ReleaseSort, descending: boolean, };

export type ReleaseChoice = { value: string, label: string, count: number, };

export type Releases = { ids: Array<string>, series: Array<ReleaseChoice>, consoles: Array<ReleaseChoice>, decades: Array<ReleaseChoice>, };
