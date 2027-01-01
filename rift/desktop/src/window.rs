//! The window, the pictures it shows and the controller that drives it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, OnceLock};
use std::thread;
#[cfg(target_os = "linux")]
use std::time::Duration;

use percent_encoding::percent_decode_str;
use rift_core::covers::Picture;
use rift_core::library::Source;
use rift_core::{Engine, Event, Host};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::webview::PageLoadEvent;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tokio::sync::Semaphore;

use crate::cli::Options;
use crate::menu::AppMenu;
use crate::{choose, commands, gamepad};

pub const EVENT: &str = "rift";

pub fn run(options: Options, host: Host, config: PathBuf, source: Source) -> Result<(), String> {
    let program = rift_core::appimage::program().unwrap_or_default();
    let menu = AppMenu::new(&host, program, options.library_arguments());
    menu.follow();
    let app = Arc::new(OnceLock::<AppHandle>::new());
    let sink = app.clone();
    let engine = Engine::open(
        host,
        config.clone(),
        source,
        Arc::new(move |event| {
            let Some(app) = sink.get() else { return };
            let closed = matches!(event, Event::GamesChanged { .. });
            if let Err(e) = app.emit(EVENT, event) {
                log::error!("could not tell the interface: {e}");
            }
            // The window was closed during a game; this was its last session.
            let hidden = |w: WebviewWindow| !w.is_visible().unwrap_or(true);
            if closed
                && app.get_webview_window("main").is_some_and(hidden)
                && !app.state::<Arc<Engine>>().is_playing()
            {
                app.exit(0);
            }
        }),
    )?;

    let pictures = engine.clone();
    let leaving = engine.clone();
    // Drawing a cover holds the whole picture in memory, so only a few at once.
    let turns = Arc::new(Semaphore::new(
        thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 6)),
    ));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(engine.clone())
        .manage(menu)
        .register_asynchronous_uri_scheme_protocol("rift", move |_, request, responder| {
            let (engine, turns) = (pictures.clone(), turns.clone());
            tauri::async_runtime::spawn(async move {
                // It may have to be fetched, which must not hold up the others.
                if let Some(id) = request.uri().path().strip_prefix("/project/") {
                    let found = engine.project_picture(id, width(&request)).await;
                    return responder.respond(shown(found));
                }
                if let Some(path) = request.uri().path().strip_prefix("/avatar/") {
                    let path = percent_decode_str(path).decode_utf8_lossy();
                    return responder.respond(shown(engine.accounts().picture(&path).await));
                }
                // Icons, logos and screenshots are only read, so they go ahead.
                let drawn = ["/poster/", "/backdrop/", "/release/", "/file/"]
                    .iter()
                    .any(|kind| request.uri().path().starts_with(kind));
                let _turn = if drawn {
                    turns.acquire_owned().await.ok()
                } else {
                    None
                };
                let answer =
                    tauri::async_runtime::spawn_blocking(move || picture(&engine, &request)).await;
                responder
                    .respond(answer.unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR)));
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::preferences,
            commands::set_preference,
            commands::query,
            commands::details,
            commands::refresh,
            commands::games_places,
            commands::find_games,
            commands::sort_games,
            commands::plan_games,
            commands::add_games,
            commands::console_setups,
            commands::move_console,
            commands::set_console_program,
            commands::remove_console,
            commands::launch,
            commands::stop,
            commands::set_favorite,
            commands::set_status,
            commands::set_time_to_beat,
            commands::windows_runners,
            commands::add_native,
            commands::add_own,
            commands::rename_own,
            commands::remove_own,
            commands::add_project,
            commands::set_disc,
            commands::remove_native,
            commands::set_preferred,
            commands::pick_program,
            choose::go_to_place,
            choose::go_into_folder,
            choose::go_up,
            choose::answer_file,
            commands::app_menu,
            commands::set_app_menu,
            commands::fill_screen,
            commands::quit,
            commands::copy_text,
            commands::open_website,
            commands::port_details,
            commands::change_port,
            commands::cancel_port,
            commands::check_ports,
            commands::link_port,
            commands::back_up_saves,
            commands::restore_saves,
            commands::game_saves,
            commands::back_up_game,
            commands::restore_game,
            commands::set_back_up_saves,
            commands::check_release,
            commands::set_automatic_rift,
            commands::lost_games,
            commands::reconnect_game,
            commands::forget_lost,
            commands::import_save,
            commands::open_port_folder,
            commands::hardware,
            commands::query_projects,
            commands::project_details,
            commands::search_projects,
            commands::count_downloads,
            commands::review_project,
            commands::stop_project_search,
            commands::sign_in_projects,
            commands::install_project,
            commands::update_project,
            commands::remove_project,
            commands::set_up_project,
            commands::cancel_project,
            commands::link_project,
            commands::change_project,
            commands::choose_project_input,
            commands::act_on_project,
            commands::open_project_folder,
            commands::open_project_page,
            commands::sign_in,
            commands::cancel_sign_in,
            commands::sign_in_ways,
            commands::send_sign_in_code,
            commands::enter_sign_in_code,
            commands::username_state,
            commands::save_profile,
            commands::choose_profile_picture,
            commands::remove_profile_picture,
            commands::reload_account,
            commands::sign_out,
            commands::delete_account,
            commands::find_profile,
            commands::community_ratings,
            commands::published_reviews,
            commands::project_opinion,
            commands::publish_review,
            commands::unpublish_review,
            commands::plan_emulators,
            commands::change_emulators,
            commands::retry_emulator,
            commands::cancel_emulator,
            commands::refresh_emulators,
            commands::check_for_updates,
            commands::set_auto_check,
            commands::set_fullscreen,
            commands::open_emulator,
            commands::open_emulator_website,
            commands::open_emulator_folder,
            commands::import_firmware,
            commands::install_package,
            commands::browse_pictures,
            commands::enter_folder,
            commands::leave_folder,
            commands::set_cover,
            commands::reset_cover,
            commands::set_portrait_key,
            commands::find_portraits,
            commands::stop_portraits,
            commands::set_iidb_key,
            commands::set_iidb_art,
            commands::search_iidb,
            commands::open_iidb_title,
            commands::choose_iidb_cover,
            commands::clear_iidb,
            commands::collections,
            commands::releases,
            commands::decide,
            commands::key_map,
            commands::button_map,
            commands::open_button_map,
        ])
        .setup(move |handle| {
            // Without a resolution, as on a virtual display, WebKit scales
            // the page to nothing.
            #[cfg(target_os = "linux")]
            if let Some(screen) = gtk::gdk::Screen::default().filter(|s| s.resolution() <= 0.0) {
                screen.set_resolution(96.0);
            }
            app.set(handle.handle().clone()).expect("set up once");
            // Read once, so what the settings show is what the buttons do.
            let buttons = gamepad::load(&config.join("pad.json"));
            handle.manage(choose::Question::default());
            handle.manage(commands::ButtonMap {
                buttons: buttons.clone(),
                folder: config,
            });
            open(handle.handle(), &options, &engine)?;
            if options.shot.is_none() {
                // Its work goes on in the background.
                let begun = engine.clone();
                tauri::async_runtime::block_on(async move { begun.begin() });
                let releases = Arc::downgrade(engine.releases_of_rift());
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                        let Some(releases) = releases.upgrade() else {
                            break;
                        };
                        if releases.view().automatic {
                            releases.begin();
                        }
                    }
                });
                watch_controller(handle.handle(), engine, buttons);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|e| format!("Could not open the window: {e}"))?
        .run(move |_, event| {
            if let RunEvent::Exit = event {
                leaving.shut_down();
            }
        });
    Ok(())
}

fn open(app: &AppHandle, options: &Options, engine: &Arc<Engine>) -> tauri::Result<()> {
    let screen = app
        .primary_monitor()?
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()));
    let (width, height) = match (options.size, screen) {
        (Some((width, height)), _) => (width.into(), height.into()),
        (None, Some(s)) => (
            (s.width * 0.9).floor().min(1600.0),
            (s.height * 0.85).floor().min(900.0),
        ),
        (None, None) => (1600.0, 900.0),
    };
    let shot = options.shot.clone();
    let always = engine.preferences().get("startFullscreen") == Some(&true.into());
    let fullscreen = options.fullscreen || always;
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Rift")
        .inner_size(width, height)
        .background_color(tauri::window::Color(0x18, 0x21, 0x2d, 0xff))
        .on_page_load(move |window, load| {
            if load.event() != PageLoadEvent::Finished {
                return;
            }
            if let Some(path) = shot.clone() {
                #[cfg(windows)]
                let _ = path;
                #[cfg(target_os = "linux")]
                capture(window, path);
            } else if fullscreen {
                // Only now has the compositor put the window on a monitor.
                let _ = window.set_fullscreen(true);
            }
        })
        .build()?;

    let engine = engine.clone();
    let this = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } if engine.is_playing() => {
            // Leave when the game does, so its time still counts.
            api.prevent_close();
            let _ = this.hide();
        }
        WindowEvent::Focused(true) => {
            let engine = engine.clone();
            thread::spawn(move || engine.sync_progress());
        }
        _ => {}
    });
    Ok(())
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .body(Vec::new())
        .expect("a plain response")
}

/// `rift://localhost/<kind>/<id>?width=…&v=…`, each part percent-encoded.
fn picture(engine: &Engine, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let mut parts = request.uri().path().trim_start_matches('/').splitn(2, '/');
    let mut part = || {
        percent_decode_str(parts.next()?)
            .decode_utf8()
            .ok()
            .map(|p| p.into_owned())
    };
    let (Some(kind), Some(id)) = (part(), part()) else {
        return status(StatusCode::BAD_REQUEST);
    };
    shown(engine.picture(&kind, &id, width(request)))
}

fn width(request: &Request<Vec<u8>>) -> u32 {
    let query = request.uri().query().unwrap_or_default();
    let mut parts = query.split('&');
    parts
        .find_map(|q| q.strip_prefix("width=")?.parse().ok())
        .unwrap_or(300)
}

fn shown(picture: Option<Picture>) -> Response<Vec<u8>> {
    let Some(picture) = picture else {
        return status(StatusCode::NOT_FOUND);
    };
    Response::builder()
        .header(header::CONTENT_TYPE, picture.mime)
        // The address changes with the picture.
        .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
        .body(picture.bytes)
        .expect("a plain response")
}

fn watch_controller(app: &AppHandle, engine: Arc<Engine>, buttons: gamepad::Buttons) {
    static FOCUSED: AtomicBool = AtomicBool::new(false);
    if let Some(window) = app.get_webview_window("main") {
        window.on_window_event(|event| {
            if let WindowEvent::Focused(focused) = event {
                FOCUSED.store(*focused, Relaxed);
            }
        });
    }
    let app = app.clone();
    thread::spawn(move || {
        let active = || FOCUSED.load(Relaxed) && !engine.is_playing();
        let watched = gamepad::watch(&buttons, active, |input| match input {
            gamepad::Input::Controller(pad) => {
                let (name, mapping, family) = pad.unwrap_or_default();
                engine.set_controller(name, mapping, family);
            }
            gamepad::Input::Key(key) => {
                let _ = app.emit(EVENT, Event::Key { key });
            }
            gamepad::Input::Button(..) => {}
        });
        if let Err(why) = watched {
            log::warn!("controllers are not available: {why}");
        }
    });
}

/// Save what the page shows, then quit.
#[cfg(target_os = "linux")]
fn capture(window: WebviewWindow, path: PathBuf) {
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt, gio::Cancellable};
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(2500));
        let app = window.app_handle().clone();
        let shown = window.with_webview(move |webview| {
            let done = move |result: Result<gtk::cairo::Surface, gtk::glib::Error>| {
                let saved = result.map_err(|e| e.to_string()).and_then(|surface| {
                    let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                    surface.write_to_png(&mut file).map_err(|e| e.to_string())
                });
                if let Err(why) = &saved {
                    eprintln!("Could not save the screenshot: {why}");
                }
                app.exit(i32::from(saved.is_err()));
            };
            let region = SnapshotRegion::Visible;
            webview
                .inner()
                .snapshot(region, SnapshotOptions::NONE, Cancellable::NONE, done);
        });
        if let Err(e) = shown {
            log::error!("{e}");
        }
    });
}
