//! Everything the interface can ask for. `ui/src/ipc.ts` mirrors this list.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rift_core::Engine;
use rift_core::account::{
    CommunityRating, Profile, ProjectOpinion, Provider, PublishedReview, ReviewDraft, ReviewPage,
    ReviewsOf, SignInWays,
};
#[cfg(unix)]
use rift_core::appimage::Outside;
use rift_core::catalogue::{Collections, Decision, ReleaseQuery, Releases};
use rift_core::emulators::manager::{Action, Plan, Wish};
use rift_core::emulators::registry::Source;
use rift_core::engine::{ConsoleSetup, GameDetails, GameSaves, LostGame, PortDetails, Snapshot};
use rift_core::hardware::Hardware;
use rift_core::iidb::ArtKind;
use rift_core::native::{NativeVersion, Runner, WindowsRunner};
use rift_core::pictures::{Folder, Place};
use rift_core::ports;
use rift_core::projects::builds::System;
use rift_core::projects::manager::{
    Account, ProjectChange, ProjectDetails, ProjectList, ProjectQuery, Work,
};
use rift_core::projects::opinion::Outcome;
use rift_core::query::GameQuery;
use rift_core::setup::{FoundGames, GamesPlace};
use rift_core::store::Status;
use serde_json::{Map, Value};
use tauri::{AppHandle, Manager, State};

use crate::choose;
use crate::gamepad::Buttons;
use crate::menu::AppMenu;

type Rift<'a> = State<'a, Arc<Engine>>;

#[tauri::command(async)]
pub fn snapshot(rift: Rift) -> Snapshot {
    rift.snapshot()
}

#[tauri::command(async)]
pub fn preferences(rift: Rift) -> Map<String, Value> {
    rift.preferences()
}

#[tauri::command(async)]
pub fn set_preference(rift: Rift, key: String, value: Value) {
    rift.set_preference(&key, value);
}

#[tauri::command(async)]
pub fn query(rift: Rift, query: GameQuery) -> Vec<String> {
    rift.query(&query)
}

#[tauri::command(async)]
pub fn details(rift: Rift, game: String) -> Option<GameDetails> {
    rift.details(&game)
}

#[tauri::command(async)]
pub fn refresh(rift: Rift) {
    rift.refresh();
}

// ── adding games ─────────────────────────────────────────────────────

#[tauri::command(async)]
pub fn games_places(rift: Rift) -> Vec<GamesPlace> {
    rift.games_places()
}

/// In a place that was listed, else in a folder to ask for here, so that no
/// path comes from the interface. Nothing when none was chosen.
#[tauri::command(async)]
pub fn find_games(
    app: AppHandle,
    rift: Rift,
    place: Option<usize>,
    pad: bool,
) -> Result<Option<FoundGames>, String> {
    let folder = match place {
        Some(row) => Some(rift.games_place(row).ok_or("It is gone.")?),
        None => choose::folder(&app, pad, "Choose your games folder"),
    };
    folder.map(|f| rift.find_games(&f)).transpose()
}

#[tauri::command(async)]
pub fn sort_games(rift: Rift, row: usize, console: String) -> Result<FoundGames, String> {
    rift.sort_games(row, &console)
}

#[tauri::command(async)]
pub fn plan_games(rift: Rift, skip: Vec<String>) -> Result<Plan, String> {
    rift.plan_games(&skip)
}

#[tauri::command(async)]
pub fn add_games(rift: Rift, skip: Vec<String>) -> Result<(), String> {
    rift.add_games(&skip)
}

/// How each console of a folder library is set up.
#[tauri::command(async)]
pub fn console_setups(rift: Rift) -> Vec<ConsoleSetup> {
    rift.console_setups()
}

/// Asks for the folder itself. False when none was chosen.
#[tauri::command(async)]
pub fn move_console(
    app: AppHandle,
    rift: Rift,
    console: String,
    pad: bool,
) -> Result<bool, String> {
    let Some(folder) = choose::folder(&app, pad, "Choose the folder of its games") else {
        return Ok(false);
    };
    rift.move_console(&console, &folder).map(|()| true)
}

/// Without a program, the emulator Rift has for it plays it again.
#[tauri::command(async)]
pub fn set_console_program(
    rift: Rift,
    console: String,
    program: String,
    arguments: String,
) -> Result<(), String> {
    rift.set_console_program(&console, &program, &arguments)
}

#[tauri::command(async)]
pub fn remove_console(rift: Rift, console: String) -> Result<(), String> {
    rift.remove_console(&console)
}

#[tauri::command(async)]
pub fn launch(rift: Rift, game: String, option: Option<String>, anyway: bool) {
    rift.launch(&game, option.as_deref(), anyway);
}

#[tauri::command(async)]
pub fn stop(rift: Rift) {
    rift.stop();
}

#[tauri::command(async)]
pub fn set_favorite(rift: Rift, game: String, on: bool) {
    rift.set_favorite(&game, on);
}

#[tauri::command(async)]
pub fn set_status(rift: Rift, game: String, status: Status) {
    rift.set_status(&game, status);
}

#[tauri::command(async)]
pub fn set_time_to_beat(rift: Rift, game: String, seconds: u32) {
    rift.set_time_to_beat(&game, seconds);
}

#[tauri::command(async)]
pub fn windows_runners(rift: Rift) -> Vec<WindowsRunner> {
    rift.windows_runners()
}

#[tauri::command(async)]
pub fn add_native(
    rift: Rift,
    game: String,
    name: String,
    program: String,
    arguments: String,
    runner: Runner,
    proton: String,
) -> Result<(), String> {
    let arguments =
        rift_core::launch::tokenize(&arguments).ok_or("The options have an unfinished quote.")?;
    rift.add_native(NativeVersion {
        id: 0,
        game,
        name,
        program,
        arguments,
        runner,
        proton,
        port: String::new(),
    })
}

/// A game without a ROM. Returns its ID.
#[tauri::command(async)]
pub fn add_own(
    rift: Rift,
    title: String,
    program: String,
    arguments: String,
    runner: Runner,
    proton: String,
) -> Result<String, String> {
    let arguments =
        rift_core::launch::tokenize(&arguments).ok_or("The options have an unfinished quote.")?;
    let version = NativeVersion {
        id: 0,
        game: String::new(),
        name: String::new(),
        program,
        arguments,
        runner,
        proton,
        port: String::new(),
    };
    rift.add_own(&title, version)
}

#[tauri::command(async)]
pub fn rename_own(rift: Rift, game: String, title: String) -> Result<(), String> {
    rift.rename_own(&game, &title)
}

#[tauri::command(async)]
pub fn remove_own(rift: Rift, game: String) -> Result<(), String> {
    rift.remove_own(&game)
}

/// Put an installed project on the shelf that plays none of your games.
#[tauri::command(async)]
pub fn add_project(rift: Rift, id: String, title: String) -> Result<String, String> {
    let installed = rift.projects().installed(&id);
    rift.add_project(&installed.ok_or("It is not installed.")?, &title)
}

#[tauri::command(async)]
pub fn set_disc(rift: Rift, game: String, disc: usize) -> Result<(), String> {
    rift.set_disc(&game, disc)
}

#[tauri::command(async)]
pub fn remove_native(rift: Rift, id: i64) -> Result<(), String> {
    rift.remove_native(id)
}

#[tauri::command(async)]
pub fn set_preferred(rift: Rift, game: String, option: String) -> Result<(), String> {
    rift.set_preferred(&game, &option)
}

#[tauri::command(async)]
pub fn pick_program(app: AppHandle, pad: bool) -> Option<String> {
    let file = choose::file(&app, pad, "Choose the program that starts the game", &[])?;
    Some(file.to_string_lossy().into_owned())
}

const PAGES: [&str; 6] = [
    "https://arthur-devv.github.io/rift/submit/",
    "https://github.com/arthur-devv/rift",
    "https://github.com/arthur-devv/rift/releases?q=Rift&expanded=true",
    "https://github.com/arthur-devv/rift/issues/new/choose",
    "https://www.steamgriddb.com/profile/preferences/api",
    "https://iidb.iisu.network/",
];

/// Whether Rift is in the application menu, or nothing when it cannot be.
#[tauri::command(async)]
pub fn app_menu(menu: State<AppMenu>) -> Option<bool> {
    menu.shown()
}

#[tauri::command(async)]
pub fn set_app_menu(menu: State<AppMenu>, on: bool) -> Result<(), String> {
    menu.show(on)
}

/// Fill the screen or not, or the other way round. Returns what it is now.
#[tauri::command(async)]
pub fn fill_screen(app: AppHandle, on: Option<bool>) -> Result<bool, String> {
    let window = app
        .get_webview_window("main")
        .ok_or("There is no window.")?;
    let now = window.is_fullscreen().map_err(|e| e.to_string())?;
    let on = on.unwrap_or(!now);
    window.set_fullscreen(on).map_err(|e| e.to_string())?;
    Ok(on)
}

/// As the button of the window does, which waits for a game to end.
#[tauri::command(async)]
pub fn quit(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("There is no window.")?;
    window.close().map_err(|e| e.to_string())
}

/// For the interface, which may copy only after a click of the mouse.
#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        // Commands that are not async run on the main thread, as GTK needs.
        let display = gtk::gdk::Display::default().ok_or("There is no display.")?;
        let clipboard = gtk::Clipboard::default(&display).ok_or("There is no clipboard.")?;
        clipboard.set_text(&text);
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        drop(text);
        Err("The page copies it itself.".into())
    }
}

/// Only pages from Rift's own list, never an address from elsewhere.
#[tauri::command(async)]
pub fn open_website(url: String) -> Result<(), String> {
    let known = ports::ports().iter().any(|p| p.website == url);
    // The page a description is from, by its number.
    let page = url.strip_prefix("https://en.wikipedia.org/?curid=");
    let page = page.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if !known && !page && !PAGES.contains(&url.as_str()) {
        return Err("This is not a page Rift knows.".into());
    }
    open_with_desktop(&url)
}

#[cfg(windows)]
fn open_with_desktop(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target = target.as_ref();
    if !target.to_string_lossy().starts_with("https://") && !std::path::Path::new(target).is_dir() {
        return Err("Expected a folder or HTTPS page.".into());
    }
    let name: Vec<_> = target.encode_wide().chain([0]).collect();
    // ShellExecute receives one terminated filename, never a shell command.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            name.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        Err("Windows could not open this location.".into())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn open_with_desktop(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let opened = tokio::process::Command::new(program)
        .outside()
        .arg(target)
        .spawn();
    opened
        .map(drop)
        .map_err(|e| format!("Could not run {program}: {e}"))
}

// ── your Rift account ────────────────────────────────────────────────

/// Shows the browser, and waits until you are back. False when you stopped.
#[tauri::command]
pub async fn sign_in(app: AppHandle, rift: Rift<'_>, provider: Provider) -> Result<bool, String> {
    let open = |page: &str| open_with_desktop(page);
    let signed_in = rift.accounts().sign_in(provider, open).await?;
    if let Some(window) = app.get_webview_window("main").filter(|_| signed_in) {
        let _ = window.set_focus();
    }
    Ok(signed_in)
}

#[tauri::command(async)]
pub fn cancel_sign_in(rift: Rift) {
    rift.accounts().cancel();
}

#[tauri::command]
pub async fn sign_in_ways(rift: Rift<'_>) -> Result<SignInWays, String> {
    rift.accounts().ways().await
}

#[tauri::command]
pub async fn send_sign_in_code(rift: Rift<'_>, email: String) -> Result<(), String> {
    rift.accounts().send_code(&email).await
}

#[tauri::command]
pub async fn enter_sign_in_code(
    rift: Rift<'_>,
    email: String,
    code: String,
) -> Result<bool, String> {
    rift.accounts().verify(&email, &code).await
}

/// `free`, `taken`, `reserved` or `invalid`.
#[tauri::command]
pub async fn username_state(rift: Rift<'_>, username: String) -> Result<String, String> {
    rift.accounts().username_state(&username).await
}

#[tauri::command]
pub async fn save_profile(
    rift: Rift<'_>,
    username: String,
    display_name: String,
    bio: String,
) -> Result<(), String> {
    let accounts = rift.accounts();
    accounts.save_profile(&username, &display_name, &bio).await
}

/// Asks for the file itself. False when none was chosen.
#[tauri::command]
pub async fn choose_profile_picture(
    app: AppHandle,
    rift: Rift<'_>,
    pad: bool,
) -> Result<bool, String> {
    let types = ["png", "jpg", "jpeg", "webp", "gif", "bmp"].map(String::from);
    let asked = tauri::async_runtime::spawn_blocking(move || {
        choose::file(&app, pad, "Choose a profile picture", &types)
    });
    match asked.await.map_err(|e| e.to_string())? {
        Some(file) => rift.accounts().set_picture(file).await.map(|()| true),
        None => Ok(false),
    }
}

#[tauri::command]
pub async fn remove_profile_picture(rift: Rift<'_>) -> Result<(), String> {
    rift.accounts().remove_picture().await
}

#[tauri::command]
pub async fn reload_account(rift: Rift<'_>) -> Result<(), String> {
    rift.accounts().reload().await;
    Ok(())
}

#[tauri::command]
pub async fn sign_out(rift: Rift<'_>) -> Result<(), String> {
    rift.accounts().sign_out().await;
    Ok(())
}

/// For good. `username` is what you typed to be sure.
#[tauri::command]
pub async fn delete_account(rift: Rift<'_>, username: String) -> Result<(), String> {
    rift.accounts().delete(&username).await
}

/// What everyone sees of someone.
#[tauri::command]
pub async fn find_profile(rift: Rift<'_>, username: String) -> Result<Option<Profile>, String> {
    rift.accounts().profile(&username).await
}

// ── published reviews ────────────────────────────────────────────────

/// By the repository of each project.
#[tauri::command]
pub async fn community_ratings(
    rift: Rift<'_>,
) -> Result<BTreeMap<String, CommunityRating>, String> {
    rift.accounts().ratings().await
}

#[tauri::command]
pub async fn published_reviews(
    rift: Rift<'_>,
    of: ReviewsOf,
    skip: u32,
) -> Result<ReviewPage, String> {
    rift.accounts().reviews(&of, skip).await
}

#[tauri::command]
pub async fn project_opinion(rift: Rift<'_>, project: String) -> Result<ProjectOpinion, String> {
    rift.accounts().opinion(&project).await
}

#[tauri::command]
pub async fn publish_review(
    rift: Rift<'_>,
    project: String,
    draft: ReviewDraft,
) -> Result<PublishedReview, String> {
    rift.accounts().publish(&project, &draft).await
}

#[tauri::command]
pub async fn unpublish_review(rift: Rift<'_>, project: String) -> Result<(), String> {
    rift.accounts().unpublish(&project).await
}

// ── native versions Rift installs ────────────────────────────────────

#[tauri::command(async)]
pub fn port_details(rift: Rift, port: String, game: String) -> Option<PortDetails> {
    rift.port_details(&port, &game)
}

#[tauri::command(async)]
pub fn change_port(rift: Rift, port: String, action: Action, game: String) {
    rift.ports().change(&port, action, &game);
}

#[tauri::command(async)]
pub fn cancel_port(rift: Rift, port: String) {
    rift.ports().cancel(&port);
}

#[tauri::command(async)]
pub fn check_ports(rift: Rift) {
    rift.ports().check_for_updates();
}

#[tauri::command(async)]
pub fn link_port(rift: Rift, port: String, game: String) -> Result<(), String> {
    rift.link_port(&port, &game)
}

#[tauri::command(async)]
pub fn back_up_saves(rift: Rift, port: String) -> Result<(), String> {
    rift.back_up_saves(&port)
}

#[tauri::command(async)]
pub fn restore_saves(rift: Rift, port: String, backup: String) -> Result<(), String> {
    rift.restore_saves(&port, &backup)
}

#[tauri::command(async)]
pub fn game_saves(rift: Rift, game: String) -> Option<GameSaves> {
    rift.game_saves(&game)
}

#[tauri::command(async)]
pub fn back_up_game(rift: Rift, game: String) -> Result<(), String> {
    rift.back_up_game(&game)
}

#[tauri::command]
pub async fn restore_game(rift: Rift<'_>, game: String, backup: String) -> Result<(), String> {
    rift.restore_game(&game, &backup).await
}

#[tauri::command]
pub async fn set_automatic_rift(rift: Rift<'_>, on: bool) -> Result<(), String> {
    rift.releases_of_rift().set_automatic(on)
}

/// Look for a newer Rift.
#[tauri::command]
pub async fn check_release(rift: Rift<'_>) -> Result<(), String> {
    rift.releases_of_rift().check();
    Ok(())
}

/// Games you did something with that are no longer where they were.
#[tauri::command(async)]
pub fn lost_games(rift: Rift) -> Vec<LostGame> {
    rift.lost_games()
}

#[tauri::command(async)]
pub fn reconnect_game(rift: Rift, lost: String, game: String) -> Result<(), String> {
    rift.reconnect(&lost, &game)
}

#[tauri::command(async)]
pub fn forget_lost(rift: Rift, lost: String) -> Result<(), String> {
    rift.forget_lost(&lost)
}

#[tauri::command(async)]
pub fn set_back_up_saves(rift: Rift, on: bool) {
    rift.emulators().set_back_up_saves(on);
}

#[tauri::command(async)]
pub fn import_save(rift: Rift, port: String, game: String) -> Result<(), String> {
    rift.import_save(&port, &game)
}

#[tauri::command(async)]
pub fn open_port_folder(rift: Rift, port: String) -> Result<(), String> {
    open_with_desktop(rift.port_folder(&port)?)
}

#[tauri::command(async)]
pub fn hardware(rift: Rift) -> Hardware {
    rift.hardware()
}

// ── projects found on GitHub ─────────────────────────────────────────

#[tauri::command(async)]
pub fn query_projects(rift: Rift, query: ProjectQuery) -> ProjectList {
    rift.query_projects(&query)
}

#[tauri::command(async)]
pub fn project_details(rift: Rift, id: String, game: String) -> Option<ProjectDetails> {
    rift.project_details(&id, &game)
}

/// With a game only for that one, else for everything there is.
#[tauri::command]
pub async fn search_projects(rift: Rift<'_>, game: String) -> Result<(), String> {
    if game.is_empty() {
        rift.projects().search();
    } else {
        rift.search_projects_of(&game);
    }
    Ok(())
}

/// Returns at once. What is counted shows up in the list.
#[tauri::command]
pub async fn count_downloads(rift: Rift<'_>, ids: Vec<String>) -> Result<(), String> {
    let projects = rift.projects().clone();
    tauri::async_runtime::spawn(async move { projects.count_downloads(&ids).await });
    Ok(())
}

/// Without a verdict, your review is forgotten.
#[tauri::command(async)]
pub fn review_project(
    rift: Rift,
    id: String,
    verdict: Option<Outcome>,
    note: String,
) -> Result<(), String> {
    rift.projects().review(&id, verdict, &note)
}

#[tauri::command(async)]
pub fn stop_project_search(rift: Rift) {
    rift.projects().stop_search();
}

#[tauri::command]
pub async fn sign_in_projects(
    rift: Rift<'_>,
    account: Account,
    token: String,
) -> Result<(), String> {
    rift.projects().sign_in(account, &token)
}

#[tauri::command]
pub async fn install_project(
    rift: Rift<'_>,
    id: String,
    system: System,
    game: String,
) -> Result<(), String> {
    rift.projects().start(&id, Work::Install { system, game });
    Ok(())
}

#[tauri::command]
pub async fn update_project(rift: Rift<'_>, id: String) -> Result<(), String> {
    rift.projects().start(&id, Work::Update);
    Ok(())
}

#[tauri::command]
pub async fn remove_project(rift: Rift<'_>, id: String) -> Result<(), String> {
    rift.projects().start(&id, Work::Uninstall);
    Ok(())
}

#[tauri::command]
pub async fn set_up_project(
    rift: Rift<'_>,
    id: String,
    game: String,
    edition: String,
) -> Result<(), String> {
    rift.projects().start(&id, Work::SetUp { game, edition });
    Ok(())
}

#[tauri::command]
pub async fn cancel_project(rift: Rift<'_>, id: String) -> Result<(), String> {
    rift.projects().cancel(&id);
    Ok(())
}

/// Make a game start with an installed project.
#[tauri::command(async)]
pub fn link_project(rift: Rift, id: String, game: String) -> Result<(), String> {
    let installed = rift.projects().installed(&id);
    rift.link_project(&installed.ok_or("It is not installed.")?, &game)
}

#[tauri::command(async)]
pub fn change_project(rift: Rift, id: String, change: ProjectChange) -> Result<(), String> {
    if matches!(change, ProjectChange::Input { path: Some(_), .. }) {
        return Err("Choose the file in the dialog.".into());
    }
    rift.projects().change(&id, change)
}

/// Ask for one of the files a project needs. No path comes from the interface.
#[tauri::command(async)]
pub fn choose_project_input(
    app: AppHandle,
    rift: Rift,
    id: String,
    input: String,
    folder: bool,
    pad: bool,
) -> Result<(), String> {
    let details = rift.project_details(&id, "").ok_or("It is gone.")?;
    let wanted = details.inputs.iter().find(|i| i.id == input);
    let wanted = wanted.ok_or("It does not ask for this.")?;
    let picked = if folder {
        choose::folder(&app, pad, &wanted.label)
    } else {
        choose::file(&app, pad, &wanted.label, &wanted.extensions)
    };
    let Some(path) = picked else {
        return Ok(());
    };
    let path = Some(path.to_string_lossy().into_owned());
    rift.projects()
        .change(&id, ProjectChange::Input { id: input, path })
}

/// Opens or empties one of its folders.
#[tauri::command(async)]
pub fn act_on_project(rift: Rift, id: String, action: String) -> Result<(), String> {
    let folder = rift.projects().act(&id, &action)?;
    if folder.as_os_str().is_empty() {
        return Ok(());
    }
    open_with_desktop(folder)
}

#[tauri::command(async)]
pub fn open_project_folder(rift: Rift, id: String) -> Result<(), String> {
    let details = rift.project_details(&id, "").ok_or("It is gone.")?;
    if details.folder.is_empty() {
        return Err("It is not installed.".into());
    }
    open_with_desktop(details.folder)
}

/// Its page, or with an option the page with the licence of that.
#[tauri::command(async)]
pub fn open_project_page(rift: Rift, id: String, option: String) -> Result<(), String> {
    let page = rift.projects().page(&id, &option);
    open_with_desktop(page.ok_or("It has no page.")?)
}

// ── emulators ────────────────────────────────────────────────────────

#[tauri::command(async)]
pub fn plan_emulators(rift: Rift, wish: Wish, id: String, source: Option<Source>) -> Plan {
    rift.emulators().plan(wish, &id, source)
}

#[tauri::command(async)]
pub fn change_emulators(rift: Rift, plan: Plan) {
    rift.emulators().run(&plan);
}

#[tauri::command(async)]
pub fn retry_emulator(rift: Rift, id: String) {
    rift.emulators().retry(&id);
}

#[tauri::command(async)]
pub fn cancel_emulator(rift: Rift, id: String) {
    rift.emulators().cancel(&id);
}

#[tauri::command(async)]
pub fn refresh_emulators(rift: Rift) {
    rift.emulators().refresh();
}

#[tauri::command(async)]
pub fn check_for_updates(rift: Rift) {
    rift.emulators().check_for_updates();
}

#[tauri::command(async)]
pub fn set_auto_check(rift: Rift, on: bool) {
    rift.emulators().set_auto_check(on);
}

#[tauri::command(async)]
pub fn set_fullscreen(rift: Rift, on: bool) {
    rift.emulators().set_fullscreen(on);
}

#[tauri::command(async)]
pub fn open_emulator(rift: Rift, id: String) {
    rift.emulators().open(&id);
}

#[tauri::command(async)]
pub fn open_emulator_website(rift: Rift, id: String) -> Result<(), String> {
    rift.emulators()
        .website(&id)
        .map_or(Ok(()), open_with_desktop)
}

/// `index` counts the folders the interface was told about.
#[tauri::command(async)]
pub fn open_emulator_folder(rift: Rift, id: String, index: usize) -> Result<(), String> {
    open_with_desktop(rift.emulators().folder(&id, index)?)
}

/// Ask for the file here, so that no path comes from the interface.
#[tauri::command(async)]
pub fn import_firmware(app: AppHandle, rift: Rift, id: String, index: usize, pad: bool) {
    let emulators = rift.emulators();
    let items = emulators.view().items;
    let emulator = items.iter().find(|e| e.id == id);
    let Some(firmware) = emulator.and_then(|e| e.firmware.get(index)) else {
        return;
    };
    let title = format!("Import {}", firmware.name);
    if let Some(file) = choose::file(&app, pad, &title, &[]) {
        emulators.import_firmware(&id, index, &file);
    }
}

#[tauri::command(async)]
pub fn install_package(rift: Rift, game: String) {
    rift.install_package(&game);
}

// ── covers ───────────────────────────────────────────────────────────

/// Without a place, the folder that was open last.
#[tauri::command(async)]
pub fn browse_pictures(rift: Rift, place: Option<Place>) -> Folder {
    rift.pictures().browse(place)
}

#[tauri::command(async)]
pub fn enter_folder(rift: Rift, token: u32, index: usize) -> Folder {
    rift.pictures().enter(token, index)
}

#[tauri::command(async)]
pub fn leave_folder(rift: Rift) -> Folder {
    rift.pictures().up()
}

/// `token` and `index` name a picture that was listed.
#[tauri::command(async)]
pub fn set_cover(rift: Rift, game: String, token: u32, index: usize) -> Result<(), String> {
    rift.set_cover(&game, token, index)
}

#[tauri::command(async)]
pub fn reset_cover(rift: Rift, game: String) -> Result<(), String> {
    rift.reset_cover(&game)
}

#[tauri::command(async)]
pub fn set_portrait_key(rift: Rift, key: String) -> Result<(), String> {
    rift.portraits().set_key(&key)?;
    rift.projects().find_covers();
    Ok(())
}

#[tauri::command(async)]
pub fn find_portraits(rift: Rift) {
    rift.find_portraits();
}

#[tauri::command(async)]
pub fn stop_portraits(rift: Rift) {
    rift.portraits().stop();
}

#[tauri::command(async)]
pub fn set_iidb_key(rift: Rift, key: String) -> Result<(), String> {
    rift.iidb().set_key(&key)
}

#[tauri::command(async)]
pub fn set_iidb_art(rift: Rift, art: ArtKind) {
    rift.iidb().set_art(art);
}

#[tauri::command(async)]
pub fn search_iidb(rift: Rift, game: String, title: String) {
    rift.iidb().search(&game, &title);
}

#[tauri::command(async)]
pub fn open_iidb_title(rift: Rift, index: usize) {
    rift.iidb().open(index);
}

#[tauri::command(async)]
pub fn choose_iidb_cover(rift: Rift, index: usize) {
    rift.iidb().choose(index);
}

#[tauri::command(async)]
pub fn clear_iidb(rift: Rift) {
    rift.iidb().clear();
}

// ── collections ──────────────────────────────────────────────────────

#[tauri::command(async)]
pub fn collections(rift: Rift) -> Collections {
    rift.collections()
}

#[tauri::command(async)]
pub fn releases(rift: Rift, query: ReleaseQuery) -> Releases {
    rift.releases(&query)
}

#[tauri::command(async)]
pub fn decide(rift: Rift, release: String, decision: Decision) {
    rift.decide(&release, decision);
}

/// Which key to hear for the one that was pressed.
#[tauri::command(async)]
pub fn key_map(rift: Rift) -> BTreeMap<String, String> {
    rift.key_map()
}

/// What the controller's buttons do in Rift, since it started.
pub struct ButtonMap {
    pub buttons: Buttons,
    /// Where its file is.
    pub folder: PathBuf,
}

/// Each button, and the key it stands for.
#[tauri::command(async)]
pub fn button_map(map: State<ButtonMap>) -> Buttons {
    map.buttons.clone()
}

#[tauri::command(async)]
pub fn open_button_map(map: State<ButtonMap>) -> Result<(), String> {
    open_with_desktop(&map.folder)
}
