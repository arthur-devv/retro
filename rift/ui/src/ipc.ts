import { byPad } from "./hands";
import { artworkOrigin, windows } from "./platform";
// The only file that talks to Rust. Each function mirrors a command in
// desktop/src/commands.rs, with types generated from Rust.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Account,
  Action,
  ArtKind,
  Collections,
  CommunityRating,
  ConsoleSetup,
  Decision,
  Event,
  FileList,
  Folder,
  FoundGames,
  GameDetails,
  GameQuery,
  GameSaves,
  GamesPlace,
  Hardware,
  LostGame,
  Outcome,
  Place,
  Plan,
  PortDetails,
  Profile,
  ProjectChange,
  ProjectDetails,
  ProjectList,
  ProjectOpinion,
  ProjectQuery,
  Provider,
  PublishedReview,
  ReleaseQuery,
  Releases,
  ReviewDraft,
  ReviewPage,
  ReviewsOf,
  Runner,
  SignInWays,
  Snapshot,
  Source,
  Status,
  System,
  WindowsRunner,
  Wish,
} from "./bindings";

export const snapshot = () => invoke<Snapshot>("snapshot");
export const preferences = () => invoke<Record<string, unknown>>("preferences");
export const setPreference = (key: string, value: unknown) => invoke<void>("set_preference", { key, value });
export const query = (query: GameQuery) => invoke<string[]>("query", { query });
export const details = (game: string) => invoke<GameDetails | null>("details", { game });
export const refresh = () => invoke<void>("refresh");
export const gamesPlaces = () => invoke<GamesPlace[]>("games_places");
/** Without a place from that list, it asks for a folder. Null when none was chosen. */
export const findGames = (place: number | null) => invoke<FoundGames | null>("find_games", { place, pad: byPad() });
export const sortGames = (row: number, console: string) => invoke<FoundGames>("sort_games", { row, console });
export const planGames = (skip: string[]) => invoke<Plan>("plan_games", { skip });
export const addGames = (skip: string[]) => invoke<void>("add_games", { skip });
/** Empty for a library another program keeps. */
export const consoleSetups = () => invoke<ConsoleSetup[]>("console_setups");
/** Asks for the folder itself. False when none was chosen. */
export const moveConsole = (console: string) => invoke<boolean>("move_console", { console, pad: byPad() });
/** Without a program, the emulator Rift has for it plays it again. */
export const setConsoleProgram = (console: string, program: string, args: string) =>
  invoke<void>("set_console_program", { console, program, arguments: args });
export const removeConsole = (console: string) => invoke<void>("remove_console", { console });
/** Without an option, the game starts the way you prefer. */
export const launch = (game: string, option: string | null = null, anyway = false) =>
  invoke<void>("launch", { game, option, anyway });
export const stop = () => invoke<void>("stop");
export const setFavorite = (game: string, on: boolean) => invoke<void>("set_favorite", { game, on });
export const setStatus = (game: string, status: Status) => invoke<void>("set_status", { game, status });
export const setTimeToBeat = (game: string, seconds: number) => invoke<void>("set_time_to_beat", { game, seconds });
export const windowsRunners = () => invoke<WindowsRunner[]>("windows_runners");
export const addNative = (version: {
  game: string;
  name: string;
  program: string;
  arguments: string;
  runner: Runner;
  proton: string;
}) => invoke<void>("add_native", version);
/** A game without a ROM. Its ID. */
export const addOwn = (game: { title: string; program: string; arguments: string; runner: Runner; proton: string }) => invoke<string>("add_own", game);
export const renameOwn = (game: string, title: string) => invoke<void>("rename_own", { game, title });
export const removeOwn = (game: string) => invoke<void>("remove_own", { game });
/** Put an installed project on the shelf that plays none of your games. Its ID there. */
export const addProject = (id: string, title: string) => invoke<string>("add_project", { id, title });
export const setDisc = (game: string, disc: number) => invoke<void>("set_disc", { game, disc });
export const removeNative = (id: number) => invoke<void>("remove_native", { id });
export const setPreferred = (game: string, option: string) => invoke<void>("set_preferred", { game, option });
export const pickProgram = () => invoke<string | null>("pick_program", { pad: byPad() });
/** While a file is asked for with a controller: one of its places, a listed folder, or the one above. */
export const goToPlace = (index: number) => invoke<FileList>("go_to_place", { index });
export const goIntoFolder = (token: number, index: number) => invoke<FileList>("go_into_folder", { token, index });
export const goUp = () => invoke<FileList>("go_up");
/** The listed file, without an index the open folder, or nothing at all. False when that is gone. */
export const answerFile = (token: number | null, index: number | null) => invoke<boolean>("answer_file", { token, index });
/** Whether Rift is in the application menu. Null when it cannot add itself. */
export const appMenu = () => invoke<boolean | null>("app_menu");
export const setAppMenu = (on: boolean) => invoke<void>("set_app_menu", { on });
/** Without a value, the other way round. */
export const fillScreen = (on: boolean | null = null) => invoke<boolean>("fill_screen", { on });
export const quit = () => invoke<void>("quit");
/** WebKitGTK lets a page copy only after a click, which a controller is not. */
export const copyText = (text: string) => (windows ? navigator.clipboard.writeText(text) : invoke<void>("copy_text", { text }));
export const openWebsite = (url: string) => invoke<void>("open_website", { url });

export const portDetails = (port: string, game: string) => invoke<PortDetails | null>("port_details", { port, game });
export const changePort = (port: string, action: Action, game: string) => invoke<void>("change_port", { port, action, game });
export const cancelPort = (port: string) => invoke<void>("cancel_port", { port });
export const checkPorts = () => invoke<void>("check_ports");
/** Make a game start with an installed project. */
export const linkPort = (port: string, game: string) => invoke<void>("link_port", { port, game });
export const backUpSaves = (port: string) => invoke<void>("back_up_saves", { port });
export const restoreSaves = (port: string, backup: string) => invoke<void>("restore_saves", { port, backup });
/** What an emulator saved for a game. Null when Rift does not know where. */
export const gameSaves = (game: string) => invoke<GameSaves | null>("game_saves", { game });
export const backUpGame = (game: string) => invoke<void>("back_up_game", { game });
export const restoreGame = (game: string, backup: string) => invoke<void>("restore_game", { game, backup });
/** Games you did something with whose file is gone, and what they could be now. */
export const lostGames = () => invoke<LostGame[]>("lost_games");
export const reconnectGame = (lost: string, game: string) => invoke<void>("reconnect_game", { lost, game });
export const forgetLost = (lost: string) => invoke<void>("forget_lost", { lost });
export const setAutomaticRift = (on: boolean) => invoke<void>("set_automatic_rift", { on });
/** Look for a newer Rift. */
export const checkRelease = () => invoke<void>("check_release");
export const importSave = (port: string, game: string) => invoke<void>("import_save", { port, game });
export const openPortFolder = (port: string) => invoke<void>("open_port_folder", { port });
export const hardware = () => invoke<Hardware>("hardware");

export const queryProjects = (query: ProjectQuery) => invoke<ProjectList>("query_projects", { query });
export const projectDetails = (id: string, game: string) => invoke<ProjectDetails | null>("project_details", { id, game });
/** Look on GitHub, for everything or for one game. */
export const searchProjects = (game = "") => invoke<void>("search_projects", { game });
/** Ask GitHub how often these were downloaded. The list changes when it is known. */
export const countDownloads = (ids: string[]) => invoke<void>("count_downloads", { ids });
/** Your own opinion. Without a verdict it is forgotten. */
export const reviewProject = (id: string, verdict: Outcome | null, note: string) => invoke<void>("review_project", { id, verdict, note });
export const stopProjectSearch = () => invoke<void>("stop_project_search");
export const signInProjects = (account: Account, token = "") => invoke<void>("sign_in_projects", { account, token });
export const installProject = (id: string, system: System, game: string) => invoke<void>("install_project", { id, system, game });
export const updateProject = (id: string) => invoke<void>("update_project", { id });
export const removeProject = (id: string) => invoke<void>("remove_project", { id });
export const setUpProject = (id: string, game: string, edition: string) => invoke<void>("set_up_project", { id, game, edition });
export const cancelProject = (id: string) => invoke<void>("cancel_project", { id });
export const linkProject = (id: string, game: string) => invoke<void>("link_project", { id, game });
export const changeProject = (id: string, change: ProjectChange) => invoke<void>("change_project", { id, change });
/** Asks for the file itself. */
export const chooseProjectInput = (id: string, input: string, folder: boolean) =>
  invoke<void>("choose_project_input", { id, input, folder, pad: byPad() });
export const actOnProject = (id: string, action: string) => invoke<void>("act_on_project", { id, action });
export const openProjectFolder = (id: string) => invoke<void>("open_project_folder", { id });
/** With an option, the page with its licence. */
export const openProjectPage = (id: string, option = "") => invoke<void>("open_project_page", { id, option });

/** Waits until you are back from the browser. False when you stopped. */
export const signIn = (provider: Provider) => invoke<boolean>("sign_in", { provider });
export const cancelSignIn = () => invoke<void>("cancel_sign_in");
export const signInWays = () => invoke<SignInWays>("sign_in_ways");
export const sendSignInCode = (email: string) => invoke<void>("send_sign_in_code", { email });
export const enterSignInCode = (email: string, code: string) => invoke<boolean>("enter_sign_in_code", { email, code });
export const usernameState = (username: string) => invoke<"free" | "taken" | "reserved" | "invalid">("username_state", { username });
export const saveProfile = (username: string, displayName: string, bio: string) =>
  invoke<void>("save_profile", { username, displayName, bio });
/** Asks for the file itself. False when none was chosen. */
export const chooseProfilePicture = () => invoke<boolean>("choose_profile_picture", { pad: byPad() });
export const removeProfilePicture = () => invoke<void>("remove_profile_picture");
export const reloadAccount = () => invoke<void>("reload_account");
export const signOut = () => invoke<void>("sign_out");
export const deleteAccount = (username: string) => invoke<void>("delete_account", { username });
/** What everyone sees of someone. */
export const findProfile = (username: string) => invoke<Profile | null>("find_profile", { username });

/** What others think, by the repository of each project. */
export const communityRatings = () => invoke<Record<string, CommunityRating>>("community_ratings");
export const publishedReviews = (of: ReviewsOf, skip = 0) => invoke<ReviewPage>("published_reviews", { of, skip });
export const projectOpinion = (project: string) => invoke<ProjectOpinion>("project_opinion", { project });
/** Everyone sees it. It takes the place of an earlier one. */
export const publishReview = (project: string, draft: ReviewDraft) => invoke<PublishedReview>("publish_review", { project, draft });
export const unpublishReview = (project: string) => invoke<void>("unpublish_review", { project });

/** What a change would do, to show first and then hand to `changeEmulators`. */
export const planEmulators = (wish: Wish, id = "", source: Source | null = null) =>
  invoke<Plan>("plan_emulators", { wish, id, source });
export const changeEmulators = (plan: Plan) => invoke<void>("change_emulators", { plan });
export const retryEmulator = (id: string) => invoke<void>("retry_emulator", { id });
export const cancelEmulator = (id: string) => invoke<void>("cancel_emulator", { id });
export const refreshEmulators = () => invoke<void>("refresh_emulators");
export const checkForUpdates = () => invoke<void>("check_for_updates");
export const setAutoCheck = (on: boolean) => invoke<void>("set_auto_check", { on });
export const setFullscreen = (on: boolean) => invoke<void>("set_fullscreen", { on });
export const setBackUpSaves = (on: boolean) => invoke<void>("set_back_up_saves", { on });
export const openEmulator = (id: string) => invoke<void>("open_emulator", { id });
export const openEmulatorWebsite = (id: string) => invoke<void>("open_emulator_website", { id });
export const openEmulatorFolder = (id: string, index: number) => invoke<void>("open_emulator_folder", { id, index });
/** Asks for the file itself. */
export const importFirmware = (id: string, index: number) => invoke<void>("import_firmware", { id, index, pad: byPad() });
/** Install a game that comes as a package, in its emulator. */
export const installPackage = (game: string) => invoke<void>("install_package", { game });

/** Without a place, the folder that was open last. */
export const browsePictures = (place: Place | null) => invoke<Folder>("browse_pictures", { place });
export const enterFolder = (token: number, index: number) => invoke<Folder>("enter_folder", { token, index });
export const leaveFolder = () => invoke<Folder>("leave_folder");
/** Use a picture of a folder that was listed. */
export const setCover = (game: string, token: number, index: number) => invoke<void>("set_cover", { game, token, index });
export const resetCover = (game: string) => invoke<void>("reset_cover", { game });

export const setPortraitKey = (key: string) => invoke<void>("set_portrait_key", { key });
export const findPortraits = () => invoke<void>("find_portraits");
export const stopPortraits = () => invoke<void>("stop_portraits");

export const setIidbKey = (key: string) => invoke<void>("set_iidb_key", { key });
export const setIidbArt = (art: ArtKind) => invoke<void>("set_iidb_art", { art });
export const searchIidb = (game: string, title: string) => invoke<void>("search_iidb", { game, title });
export const openIidbTitle = (index: number) => invoke<void>("open_iidb_title", { index });
export const chooseIidbCover = (index: number) => invoke<void>("choose_iidb_cover", { index });
export const clearIidb = () => invoke<void>("clear_iidb");

export const collections = () => invoke<Collections>("collections");
export const releases = (query: ReleaseQuery) => invoke<Releases>("releases", { query });
export const decide = (release: string, decision: Decision) => invoke<void>("decide", { release, decision });

/** Each button of the controller, and the key it stands for. */
export const buttonMap = () => invoke<Record<string, string>>("button_map");
export const openButtonMap = () => invoke<void>("open_button_map");

export const keyMap = () => invoke<Record<string, string>>("key_map");

export const onEvent = (handler: (event: Event) => void) => listen<Event>("rift", (e) => handler(e.payload));

/** The address of a picture. `version` changes when the picture does. */
export function picture(kind: string, id: string, version = "", width = 0): string {
  const size = width ? `&width=${Math.ceil(width * devicePixelRatio)}` : "";
  return `${artworkOrigin}/${encodeURIComponent(kind)}/${encodeURIComponent(id)}?v=${version}${size}`;
}
