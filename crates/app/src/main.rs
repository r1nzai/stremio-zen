//! Stremio Zen: the app. See `specs/`.

// No console window beside a finished build's.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod addons;
mod arrange;
mod arrows;
mod art;
mod board;
mod buttons;
mod caching;
mod calendar;
mod called;
mod card;
mod crashes;
mod desktop;
mod discover;
mod door;
mod frame;
mod grid;
mod keys;
mod library;
mod links;
mod look;
mod measure;
mod menus;
mod mini;
mod now;
mod others;
mod people;
mod place;
mod playing;
mod profiles;
mod releases;
mod remembered;
mod root;
mod search;
mod secrets;
mod settings;
mod shared;
mod shelf;
mod sources;
mod speed;
mod spotlight;
#[cfg(test)]
mod stage;
mod streams;
mod tastes;
mod this_pc;
mod title;
mod trakt;
mod tray;
mod update;
mod waits;
mod watch;
mod who;
mod zoom;

use std::{borrow::Cow, fs, path::PathBuf, sync::Mutex, time::Instant};

use gpui::{App, AppContext, TitlebarOptions, WindowOptions};

struct Assets;

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        impl gpui::AssetSource for Assets {
            fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
                Ok(match path {
                    $($name => Some(Cow::Borrowed(include_bytes!(concat!("../assets/", $name)))),)*
                    _ => None,
                })
            }

            fn list(&self, _: &str) -> gpui::Result<Vec<gpui::SharedString>> {
                Ok(vec![$($name.into()),*])
            }
        }
    };
}

assets!(
    "cache.svg",
    "compass.svg",
    "fullscreen.svg",
    "gauge.svg",
    "home.svg",
    "info.svg",
    "keyboard.svg",
    "link.svg",
    "list.svg",
    "maximize.svg",
    "minimize.svg",
    "addons.svg",
    "bell.svg",
    "bookmark.svg",
    "bookmark-empty.svg",
    "star.svg",
    "star-full.svg",
    "people.svg",
    "person.svg",
    "releases.svg",
    "restore.svg",
    "settings.svg",
    "next.svg",
    "outside.svg",
    "pc.svg",
    "previous.svg",
    "quit.svg",
    "subtitles.svg",
    "thumb.svg",
    "thumb-full.svg",
    "topo.svg",
    "trailer.svg",
    "undone.svg",
    "watched.svg",
    "windowed.svg",
);

/// Where everything this app keeps is: `STREMIO_ZEN_DATA`, or the system's place for such things.
fn data_folder() -> PathBuf {
    std::env::var_os("STREMIO_ZEN_DATA").map_or_else(
        || {
            dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("stremio-zen")
        },
        PathBuf::from,
    )
}

/// Into `log.txt` beside the data, from the start each time. Addresses never go in: addon links
/// and stream links are credentials.
fn log_to(folder: &std::path::Path, alone: bool) {
    let filter = tracing_subscriber::EnvFilter::try_from_env("STREMIO_ZEN_LOG")
        .unwrap_or_else(|_| "warn,stremio_zen=info,bridge=info,player=info".into());
    let log = tracing_subscriber::fmt().with_env_filter(filter);
    let name = if alone { "log-tray.txt" } else { "log.txt" };
    if !alone {
        // The one of a crash is asked for when the app has been started again.
        let _ = fs::rename(folder.join(name), folder.join("log-before.txt"));
    }
    match fs::File::create(folder.join(name)) {
        Ok(file) => log.with_ansi(false).with_writer(Mutex::new(file)).init(),
        Err(_) => log.init(),
    }
}

fn main() {
    let started = Instant::now();
    // Asked now: an update renames the file this runs from.
    let exe = std::env::current_exe().ok();
    let folder = data_folder();
    let made = fs::create_dir_all(&folder);
    let given: Vec<_> = std::env::args().skip(1).collect();
    // What stays beside the clock, once the window has closed.
    let alone = given.iter().any(|text| text == tray::ALONE);
    let link = given.into_iter().find(|text| text.starts_with("stremio:"));
    if alone && !desktop::is_free(&folder) {
        return;
    }
    if !alone && !desktop::is_alone(&folder, link.as_deref()) {
        return;
    }
    log_to(&folder, alone);
    crashes::write_down(&folder);
    if let Err(error) = made {
        desktop::tell(&format!("{} can't be made: {error}", folder.display()));
        std::process::exit(1);
    }
    update::started_from(exe);
    if !alone && update::is_taken_out(&folder) {
        return update::start(link.as_deref());
    }
    let data = folder.clone();
    let (bridge, changes) = match bridge::Bridge::start(&folder) {
        Ok(started) => started,
        Err(error) if alone => {
            tracing::error!("nothing stays beside the clock: {}", error.0);
            return;
        }
        Err(error) => {
            desktop::tell(&format!("Stremio Zen can't start: {}", error.0));
            std::process::exit(1);
        }
    };
    if alone {
        return tray::run(&folder, bridge, changes);
    }

    // While the window opens, Board is read from disk: its first frame then has posters.
    bridge.open_board();
    bridge.load_rows(bridge::Field::Board, 0..board::FIRST);

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            zen::init(cx);
            let looks = remembered::looks(&bridge);
            settings::wear(&remembered::habits(&bridge), cx);
            let place = looks.window;
            let (window_bounds, display_id) = remembered::window(place, cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                display_id,
                window_min_size: Some(remembered::LEAST),
                titlebar: Some(TitlebarOptions {
                    title: Some(desktop::NAME.into()),
                    // The app draws its own.
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_decorations: Some(gpui::WindowDecorations::Client),
                app_id: Some("stremio-zen".into()),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                desktop::wear_icon(window);
                cx.new(|cx| {
                    let mut root = root::Root::new(bridge, changes, &folder, started, window, cx);
                    if let Some(link) = link {
                        root.open_link(link, window, cx);
                    }
                    root
                })
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    desktop::tell(&format!("Stremio Zen's window didn't open: {error:#}"));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.on_window_closed(|cx, _| {
                // Picture in picture goes with the app's own window.
                let app =
                    |window: &gpui::AnyWindowHandle| window.downcast::<root::Root>().is_some();
                if !cx.windows().iter().any(app) {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
    update::close();
    update::closed(&data);
    if update::starts_again() {
        update::start(None);
    } else if tray::comes() {
        update::start(Some(tray::ALONE));
    }
}
