//! SDL integration. Disk scanning and locked config updates run in workers.
mod fb;
mod roms_move;
mod script;
mod transition;
use archr_config::SystemCfg;
use archr_launcher::{
    appearance,
    audio::{self, Audio},
    cheevos::Lookup,
    library::Library,
    modules::{self, Modules, Notice},
    netplay,
    notice::{self, Severity},
    paths::Paths,
    preview::{Preview, Want},
    rescrape::Rescrape,
    resume::{self, Records, Start},
    saves::{Entry, Task},
    state::{App, Button, DataSource, Outcome, Screen, SessionAction},
    toasts::{self, Spool},
    wifi,
};
use archr_ui::{
    apps::{Effect as AppEffect, Session},
    blackbox::{BlackBox, Note},
    controllers::Controllers,
    covers::CoverCache,
    i18n::I18n,
    idle::Background as IdleBackground,
    input::{button_event, Repeat},
    netplay::{Effect, Lobby},
    render::{prepare_first_frame, Art, Ui},
    settings::{Id, Page},
    sounds::{Event as Sound, Sounds},
    startup::StartupTrace,
    startup_phase,
    toast::{Category, Kind, Prefs, Toast},
};
use sdl2::{
    event::{Event, WindowEvent},
    keyboard::Keycode,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Wayland app_id matched by the compositor rules (sway focus/seat, OSD).
const APP_ID: &str = "archr-launcher";
/// "Check at startup" waits this long, so it never slows the first screens.
const UPDATE_CHECK_DELAY: Duration = Duration::from_secs(20);

/// runemu.sh's record of the running game (ROM path, then its PID).
const CURRENT_GAME: &str = "/run/archr/current-game";

fn main() {
    let began = Instant::now();
    // SDL reads this once at video init; set it while still single-threaded.
    // Only the launcher's own helpers inherit it; games start from the session.
    std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", APP_ID);
    init_logging();
    if let Err(error) = run(
        began,
        StartupTrace::new(began),
        std::env::args().skip(1),
        #[cfg(test)]
        |_, _, _| {},
    ) {
        eprintln!("archr-launcher: {error}");
        std::process::exit(1);
    }
}
fn run(
    began: Instant,
    trace: StartupTrace,
    mut args: impl Iterator<Item = String>,
    #[cfg(test)] mut observe: impl FnMut(&App, &Library, Option<&Outcome>),
) -> Result<(), String> {
    let mut windowed = false;
    // A window of another screen's size, to see a layout on a PC.
    let mut window_size = (640, 480);
    let mut roms_screen = false;
    let mut script_source = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--windowed" => windowed = true,
            "--window-size" => {
                let size = args.next().ok_or("--window-size requires WIDTHxHEIGHT")?;
                window_size = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
                    .filter(|&(w, h)| (240..=4096).contains(&w) && (240..=4096).contains(&h))
                    .ok_or_else(|| format!("--window-size {size}: expected e.g. 1280x720"))?;
                windowed = true;
            }
            "--roms-migrate-screen" => roms_screen = true,
            "--script" => {
                script_source = Some(args.next().ok_or("--script requires a button sequence")?)
            }
            "--help" => {
                println!(
                    "archr-launcher [--windowed] [--window-size WIDTHxHEIGHT] [--check-module <dir>] [--roms-migrate-screen]"
                );
                return Ok(());
            }
            "--check-module" => {
                let dir = PathBuf::from(args.next().ok_or("--check-module requires a folder")?);
                return match modules::check_module(&dir) {
                    Ok(warnings) => {
                        warnings.iter().for_each(|w| println!("warning: {w}"));
                        println!("{}: ok", dir.display());
                        Ok(())
                    }
                    Err(errors) => Err(errors.join("\n")),
                };
            }
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    if script_source.is_some() && !windowed {
        return Err("--script requires --windowed".to_owned());
    }
    let mut script = script_source
        .as_deref()
        .map(script::Script::parse)
        .transpose()?;
    let paths = Paths::new(std::env::var_os("ARCHR_LAUNCHER_ROOT").map(PathBuf::from));
    if roms_screen {
        return roms_move::run(&paths, &paths.at(roms_move::PROGRESS), windowed);
    }
    startup_phase!(trace, "args/paths");
    // SDL_ttf's global FreeType library is initialized before the worker and
    // remains alive until every handed-over font is dropped. Only the worker
    // uses TTF until join; video/window/EGL stay on this thread throughout.
    let ttf = sdl2::ttf::init().map_err(|error| error.to_string())?;
    startup_phase!(trace, "TTF_Init");
    let creator;
    #[allow(clippy::type_complexity)]
    let (
        mut ui,
        (
            mut theme,
            (base, look),
            theme_path,
            catalog,
            mut library,
            prepared,
            (netplay_on, cheevos_on, mangohud_on, start),
        ),
    ) = std::thread::scope(|scope| {
        let (sized, size) = std::sync::mpsc::sync_channel(1);
        let paths = &paths;
        let ttf = &ttf;
        let worker = scope.spawn(move || -> Result<_, String> {
            let config = SystemCfg::load(&paths.config).ok();
            startup_phase!(trace, "system.cfg read");
            // The launcher has the screen again: no game is running, so
            // the screenshot shortcut's game record goes.
            let _ = std::fs::remove_file(paths.at(CURRENT_GAME));
            let language = config
                .as_ref()
                .and_then(|cfg| cfg.get_local("system", None, "language"));
            let catalog = I18n::load(
                &paths.at("/usr/share/archr-launcher/locales"),
                language.as_deref(),
                std::env::var("LANG").ok().as_deref(),
            );
            startup_phase!(trace, "locale selection");
            let look = appearance::saved(config.as_ref());
            let (base, theme_path) = appearance::load_theme(paths, &look.theme);
            startup_phase!(trace, "theme load");
            // No per-system scans, controller enumeration or cover work yet.
            let library = Library::initial_traced(paths.clone(), trace);
            let size: (u32, u32) = size
                .recv()
                .map_err(|_| "Video initialization failed".to_owned())?;
            // The layout follows the screen's shape (square, 4:3, 3:2).
            let base = base.fitted(size.0, size.1);
            let theme = look.apply(&base);
            appearance::publish_osd_theme(paths, &theme);
            let mut prepared = prepare_first_frame(
                ttf,
                &theme,
                (
                    paths.root.as_deref(),
                    theme_path.as_deref(),
                    &paths.at(archr_ui::DEFAULT_ICONS_DIR),
                ),
                &catalog,
                &library,
                size,
                trace,
            )?;
            if let Some(banner) = &library.banner {
                prepared.prepare_notice(&banner.render(&catalog), &theme, size)?;
            }
            startup_phase!(trace, "CPU assets ready");
            let setting = |key: &str| {
                config
                    .as_ref()
                    .and_then(|cfg| cfg.get_setting(key, None, None))
            };
            let netplay_on = setting("netplay").is_some_and(|value| value == "1");
            let cheevos_on = setting(Id::Cheevos.key()).is_some_and(|value| value == "1")
                && setting(archr_launcher::settings::CHEEVOS_TOKEN).is_some();
            let mangohud_on = archr_launcher::settings::mangohud_supported(paths);
            // The switcher after its shortcut, the last game at power on.
            let start = resume::start(paths, config.as_ref());
            Ok((
                theme,
                (base, look),
                theme_path,
                catalog,
                library,
                prepared,
                (netplay_on, cheevos_on, mangohud_on, start),
            ))
        });
        let sdl = sdl2::init()?;
        let video = sdl.video()?;
        startup_phase!(trace, "SDL_Init video");
        let size = if windowed {
            window_size
        } else {
            let mode = video.desktop_display_mode(0)?;
            (mode.w.max(1) as u32, mode.h.max(1) as u32)
        };
        // A stopped receiver is reported by join, preserving the worker error.
        let _ = sized.send(size);
        let ui = Ui::with_video(sdl, video, size, windowed, trace);
        // Always join, including window/renderer errors, before TTF can quit.
        let assets = worker
            .join()
            .map_err(|_| "Startup worker panicked".to_owned())?;
        startup_phase!(trace, "worker join");
        Ok::<_, String>((ui?, assets?))
    })?;
    creator = ui.canvas.texture_creator();
    ui.shell.catalog = catalog;
    ui.theme_dir = theme_path;
    ui.default_theme_dir = Some(paths.at(archr_ui::DEFAULT_THEME_DIR));
    ui.text_scale = look.text_scale();
    ui.set_motion(look.animations);
    ui.start_opening();
    ui.configure_prepared(&creator, prepared, paths.root.as_deref())?;
    let mut app = App::new(1);
    // Error reports are on by default: said once (Relatorios-aviso).
    if archr_launcher::reports::notice_due(&paths) {
        app.reports_notice = Some(Default::default());
    }
    app.set_view(&theme.view(&theme.active_view));
    app.netplay = netplay_on;
    app.cheevos = cheevos_on;
    app.mangohud = mangohud_on;
    // AI upscaling on the NPU: asked once, beside the first frames.
    let mut npu = Some({
        let paths = paths.clone();
        std::thread::spawn(move || archr_launcher::settings::npu_systems(&paths))
    });
    // The output scale: asked once too.
    let mut output_scale = Some({
        let paths = paths.clone();
        std::thread::spawn(move || archr_launcher::settings::output_scale_systems(&paths))
    });
    app.compat = archr_launcher::settings::compat_supported(&paths);
    // The switcher waits for the records; the resume for its game's system.
    let mut records = None;
    // The shelves' recent games: the same records, read once and kept, and
    // whether the Continue shelf must be found again.
    let mut home_records: Option<(Records, Option<Vec<resume::Record>>)> = None;
    let mut recent_due = true;
    let mut resuming = None;
    // Back where the last game was chosen when coming back from a game; a
    // power on (Start::Boot) opens on the first system.
    let powered_on = matches!(start, Start::Boot);
    let mut returning = matches!(start, Start::Plain)
        .then(|| library.place().cloned())
        .flatten();
    match start {
        Start::Plain | Start::Boot => {}
        Start::Switcher => {
            app.screen = Screen::Switcher;
            records = Some((Records::read(&paths), None));
        }
        Start::Resume(record) => {
            app.screen = Screen::Resume;
            resuming = Some((record, None::<Instant>));
        }
    }
    let first = library.banner.take();
    let mut banner_timer =
        notice::Timer::new(Severity::of(first.as_ref().map_or("", |m| m.key)), began);
    ui.shell.banner = first.map(|m| m.render(&ui.shell.catalog));
    ui.draw(&app, &library, &theme, None)?;
    eprintln!(
        "archr-launcher: first frame {} ms ({} system rows)",
        began.elapsed().as_millis(),
        App::system_rows(&library).len()
    );
    library.start();
    // Modules start after the first frame; daemons two seconds later.
    let mut modules = Modules::start(modules::Config::production(
        &paths,
        ui.shell.catalog.language(),
    ));
    let mut module_focus = None;
    let startup_config = SystemCfg::load(&paths.config).ok();
    let (sounds_on, sounds_volume) = audio::saved(startup_config.as_ref());
    let mut audio = Audio::new(
        theme_sounds(ui.theme_dir.as_deref(), &theme, &paths),
        sounds_on,
        sounds_volume,
    );
    audio.play(Sound::Boot);
    // The theme's background music: found when the theme or its choices
    // change, switched in Appearance.
    let mut music_file = theme_music(ui.theme_dir.as_deref(), &theme);
    audio.set_music(
        music_file.clone(),
        audio::saved_music(startup_config.as_ref()),
    );
    let mut seen_errors = 0;
    let (width, height) = ui.canvas.output_size()?;
    let saved_number = |key: &str, default: u64| {
        startup_config
            .as_ref()
            .and_then(|cfg| cfg.get_setting(key, None, None))
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let switcher_count = saved_number("launcher.switcher.count", 8) as usize;
    let resume_wait = Duration::from_secs(saved_number("launcher.resume.wait", 3).clamp(1, 60));
    let mut settings = archr_launcher::settings::Runtime::new(paths.clone());
    // The first opening of Settings shows the saved values, not the
    // defaults, while its worker reads the rest (issue 74).
    if let Some(cfg) = startup_config.as_ref() {
        archr_launcher::settings::seed_values(cfg, &mut settings.state);
    }
    let saved = |id: Id| {
        startup_config
            .as_ref()
            .and_then(|cfg| cfg.get_setting(id.key(), None, None))
            .unwrap_or_else(|| id.default_value().into())
    };
    library.show_empty = saved(Id::ShowEmpty) == "1";
    library.collections_last = theme.collections_last;
    // Settings › Launcher › Open on: a power on may come back where the last
    // game was chosen, or to its system's row.
    // Last system: that system's row, or its list on a home root.
    let mut open_row = false;
    if powered_on {
        returning = match saved(Id::OpenAt).as_str() {
            "game" => library.place().cloned(),
            "system" => {
                open_row = true;
                library.place().map(|place| archr_launcher::store::Place {
                    row: place.row.clone(),
                    game: None,
                })
            }
            _ => None,
        };
    }
    // Read before Settings first opens: the details screen needs them now.
    let toasts = Page::Toasts.rows().iter().map(|row| row.id);
    for id in [Id::UpdateNotify, Id::PreviewVideo]
        .into_iter()
        .chain(toasts)
    {
        settings.state.values.insert(id, saved(id));
    }
    let mut update_check =
        (saved(Id::UpdateBoot) == "1").then(|| Instant::now() + UPDATE_CHECK_DELAY);
    // The theme store's badge looks with the system update, never before.
    settings.watch_themes(update_check.map(|_| UPDATE_CHECK_DELAY));
    // The START menu's row, and the copy the Start shortcuts page edits.
    app.shortcuts = library.shortcuts().clone();
    settings.state.shortcuts.saved = app.shortcuts.clone();
    // An update still running from before (the launcher restarted): its screen.
    settings.watch_update();
    settings.state.base_theme = base;
    settings.state.base_dir = ui.theme_dir.clone();
    let mut rooms = netplay::Runtime::new(paths.clone());
    let mut was_browsing = true;
    let mut moonlight = archr_launcher::moonlight::Runtime::new(paths.clone(), (width, height));
    let mut cover_box = cover_size(&theme, (width, height));
    let mut covers = CoverCache::new(
        &creator,
        paths.cache.join("thumbs"),
        cover_box[0].0,
        cover_box[0].1,
    );
    // Details art: the screen shot box and the logo title, at their own sizes.
    let sized = |rect: archr_ui::theme::Rect01| {
        let w = (rect.w * width as f32).round().max(1.) as u32;
        (w, (rect.h * height as f32).round().max(1.) as u32)
    };
    let (shot_w, shot_h) = sized(theme.details_shot);
    let (logo_w, logo_h) = sized(theme.details_title);
    let mut shots = CoverCache::new(&creator, paths.cache.join("thumbs"), shot_w, shot_h);
    let mut logos = CoverCache::new(&creator, paths.cache.join("thumbs"), logo_w, logo_h);
    // Achievement badges, at the list icon's size.
    // The launcher's own scale (render.rs): the 640x480 design fitted to the
    // screen, not the height alone, which oversizes them on a square one.
    let scale = (width as f32 / 640.).min(height as f32 / 480.);
    let side = (36. * scale).round().max(1.) as u32;
    let mut badges = CoverCache::new(&creator, paths.cache.join("thumbs"), side, side);
    // Saves and Screenshots: list and grid pictures, and the large one.
    let cell = |w: f32| (w * scale).round().max(1.) as u32;
    let mut thumbs = CoverCache::new(&creator, paths.cache.join("thumbs"), cell(138.), cell(104.));
    let mut pictures = CoverCache::new(&creator, paths.cache.join("thumbs"), width, height);
    // An app's pictures (API 4), from its own folder: the list's at the
    // size of its [app] art, the detail's at the screen shot box's.
    let mut app_covers = CoverCache::new(
        &creator,
        paths.cache.join("thumbs/apps"),
        cover_box[1].0,
        cover_box[1].1,
    );
    let mut app_shots = CoverCache::new(&creator, paths.cache.join("thumbs/apps"), shot_w, shot_h);
    // The host's copies of the pictures the app's screen asked for, by the
    // module's relative path, and what was asked last.
    let mut app_copies: std::collections::HashMap<PathBuf, PathBuf> = Default::default();
    let mut app_asked: Vec<PathBuf> = Vec::new();
    // `screen.visible`: the window last told to the app, and since when the
    // one drawn now differs (told once it rests `VISIBLE`).
    let mut visible_told: Option<(String, String, usize, usize)> = None;
    let mut visible_since: Option<Instant> = None;
    let mut progress = archr_launcher::saves::Worker::new(&paths);
    let mut preview = Preview::new(&creator);
    let mut cheevos: Option<Lookup> = None;
    let mut rescrape: Option<Rescrape> = None;
    // The ROM on the details screen, followed across re-reads of its system.
    let mut details_rom: Option<PathBuf> = None;
    let mut controllers = Controllers::new_traced(&ui.sdl, trace)?;
    let buttons = startup_config
        .as_ref()
        .and_then(|cfg| cfg.get_setting(Id::Buttons.key(), None, None))
        .unwrap_or_default();
    controllers.set_remap(archr_ui::pad::Remap::saved(&buttons));
    ui.face_letters = archr_ui::pad::face_letters(&archr_ui::pad::bindings(&buttons));
    let mut events = ui.sdl.event_pump()?;
    let mut repeat = Repeat::default();
    let mut dirty = false;
    let mut deferred = None;
    let mut closing = false;
    // Settings › Launcher › Resync under way: the overview it waits past.
    let mut resync_from: Option<u64> = None;
    // A game menu core change: the game and its pair before, until the menu closes.
    let mut core_change: Option<(String, usize, (String, String))> = None;
    // The one owner of save conversion work, for Settings and the game menu.
    let mut converter =
        archr_launcher::convert::Runner::new(archr_launcher::convert::Env::new(&paths));
    let mut usb_seq = 0;
    // Toasts (Avisos): the spool, and what was last seen of the news the
    // launcher itself watches.
    let mut spool = Spool::new(&paths);
    let mut update_checked = None;
    let mut update_ended = false;
    let mut theme_news = toasts::StoreNews::new(toasts::Shop::Themes);
    let mut module_news = toasts::StoreNews::new(toasts::Shop::Modules);
    // Settings were reorganized (0.8.0): told once to who knew the old ones.
    let mut settings_news = toasts::settings_reorganized(&paths);
    let mut scrape_outcome = None;
    // A flag a launcher that died left behind pauses nothing, but goes too.
    let mut hotkeys_paused = false;
    pause_hotkeys(&paths, false);
    let mut blackbox = BlackBox::new(Instant::now());
    // The idle screen (Inatividade): its timer, the backlight and the
    // player's answer; the game played last is read when it opens.
    let mut idle = archr_launcher::idle::Idle::new(&paths, Instant::now());
    let mut idle_records: Option<(Records, Option<Vec<resume::Record>>)> = None;
    loop {
        // A successful power request owns the screen until the OS stops us.
        // Store is already flushed; no more input, scans, scripts or handoffs.
        if ui.shell.transition.is_some() {
            match idle_wait(&mut events, 1000, INPUT_TICK) {
                Some(Event::Quit { .. }) => return Ok(()),
                Some(Event::Window {
                    win_event: WindowEvent::Exposed | WindowEvent::SizeChanged(..),
                    ..
                }) => ui.draw(&app, &library, &theme, None)?,
                _ => {}
            }
            continue;
        }
        let previous_setting = settings.state.pending;
        let (settings_dirty, language) = settings.poll();
        // Remote support: the session and the network as the status bar reads them.
        dirty |= settings.state.remote_sync(ui.support(), ui.online());
        if settings_dirty
            && previous_setting == Some(archr_ui::settings::Id::Timezone)
            && settings.state.pending.is_none()
            && settings.state.error.is_none()
        {
            ui.invalidate_settings_clock();
        }
        // A radio switch's reply: the status bar and the Start menu read the
        // radios on their own 30 s cycle, so read them now or they lag behind.
        if matches!(previous_setting, Some(Id::WifiSwitch | Id::BtSwitch))
            && settings.state.pending.is_none()
        {
            if let Some(refresh) = ui.wifi_refresh_signal() {
                refresh();
            }
        }
        // The clock format's own reply: a failed scan elsewhere never blocks it.
        if previous_setting == Some(archr_ui::settings::Id::ClockFormat)
            && settings.state.pending.is_none()
        {
            ui.set_settings_clock_format(settings.state.value(archr_ui::settings::Id::ClockFormat));
        }
        dirty |= settings_dirty;
        if !settings.state.loading {
            controllers.set_remap(settings.state.remap());
            ui.face_letters = archr_ui::pad::face_letters(&settings.state.bindings());
            audio.configure(
                settings.state.value(Id::Sounds) == "1",
                settings.state.value(Id::SoundsVolume).parse().unwrap_or(60),
            );
            audio.set_music(
                music_file.clone(),
                settings.state.value(Id::ThemeMusic) == "1",
            );
        }
        if settings.state.error_seq != seen_errors {
            seen_errors = settings.state.error_seq;
            audio.play(Sound::Error);
            // A reply that came after Settings closed: no page can say it.
            if let Some(text) = settings.state.error_text(&ui.shell.catalog) {
                if !settings.active {
                    let title = ui.shell.catalog.text("toast.failed");
                    let toast = Toast::new(Kind::Error, Category::Errors, title).detail(text);
                    ui.shell.toasts.push(toast, Instant::now());
                }
            }
        }
        if settings.take_launch_saved() {
            library.reload_config();
        }
        // Ports-panfrost's switch: reboot once persisted, else say why not.
        match settings.take_gpu_switch() {
            Some(Ok(())) => deferred = Some(Outcome::Action(SessionAction::Reboot)),
            Some(Err(error)) => {
                log::warn!("GPU driver switch failed: {error}");
                // As the settings page says a script's failure.
                ui.shell.banner = Some(ui.shell.catalog.text("settings.failed"));
                banner_timer.restart(Severity::Error, Instant::now());
                dirty = true;
            }
            None => {}
        }
        if let Some(look) = settings.state.applied.take() {
            let base = &settings.state.base_theme;
            let next = look.apply(&base.fitted(width, height));
            // Fonts and system art load with the theme; colors apply at once.
            let reload = next.font != theme.font
                || next.font_semibold != theme.font_semibold
                || next.font_bold != theme.font_bold
                || settings.state.base_dir != ui.theme_dir;
            theme = next;
            library.collections_last = theme.collections_last;
            appearance::publish_osd_theme(&paths, &theme);
            app.set_view(&theme.view(&theme.active_view));
            ui.theme_dir = settings.state.base_dir.clone();
            audio.set_sounds(theme_sounds(ui.theme_dir.as_deref(), &theme, &paths));
            music_file = theme_music(ui.theme_dir.as_deref(), &theme);
            ui.text_scale = look.text_scale();
            ui.set_motion(look.animations);
            if reload {
                ui.configure(&ttf, &creator, &theme, paths.root.as_deref())?;
            }
            // Another view may show covers at another size.
            if cover_size(&theme, (width, height)) != cover_box {
                cover_box = cover_size(&theme, (width, height));
                covers = CoverCache::new(
                    &creator,
                    paths.cache.join("thumbs"),
                    cover_box[0].0,
                    cover_box[0].1,
                );
                app_covers = CoverCache::new(
                    &creator,
                    paths.cache.join("thumbs/apps"),
                    cover_box[1].0,
                    cover_box[1].1,
                );
            }
            dirty = true;
        }
        if let Some(systems) = settings.take_scraped() {
            library.reload(&systems);
            covers.clear();
            dirty = true;
        }
        // Settings › Library and System: their readings on every visit, and
        // the end of a resync, once the counts read from the folders arrive.
        if settings.active && settings.state.launcher_wants_look() {
            let facts = archr_launcher::settings::launcher::facts(&library, &paths);
            settings.state.launcher_facts(facts);
            dirty = true;
        }
        if resync_from.is_some_and(|seq| library.overview_seq != seq) {
            resync_from = None;
            let facts = archr_launcher::settings::launcher::facts(&library, &paths);
            settings.state.launcher_facts(facts);
            settings.state.note("launcher.resynced".into());
            dirty = true;
        }
        if let Some(value) = settings.state.values.get(&Id::ShowEmpty) {
            let on = value == "1";
            if library.show_empty != on {
                library.show_empty = on;
                app.follow_row(&library);
                dirty = true;
            }
        }
        dirty |= moonlight.poll();
        if update_check.is_some_and(|at| Instant::now() >= at) {
            update_check = None;
            // Unless the Updates page already looked meanwhile.
            if settings.state.updates.checked.is_none() {
                settings.check_updates();
            }
        }
        if settings.take_reattached() {
            settings.open_updates();
            dirty = true;
        }
        let updates = if settings.state.value(Id::UpdateNotify) == "1" {
            settings.state.updates.count()
        } else {
            0
        };
        dirty |= app.updates != updates;
        app.updates = updates;
        let now = Instant::now();
        ui.shell.toasts.prefs = Prefs::read(|id| settings.state.value(id));
        for toast in spool.poll(now) {
            ui.shell.toasts.push(toast, now);
        }
        if settings_news && settings.active && !settings.state.loading {
            settings_news = false;
            toasts::settings_reorganized_said(&paths);
            let title = ui.shell.catalog.text("settings.reorganized_title");
            let detail = ui.shell.catalog.text("settings.reorganized");
            ui.shell.toasts.push(
                Toast::new(Kind::Info, Category::Updates, title).detail(detail),
                now,
            );
            dirty = true;
        }
        // The pages that already say this news themselves.
        let page = settings.active.then(|| settings.state.page());
        let on_updates = matches!(page, Some(Page::Updates | Page::UpdatePackages));
        let news = &settings.state.updates;
        if news.checked != update_checked {
            update_checked = news.checked;
            let found = news.report.as_ref().filter(|r| !r.packages.is_empty());
            if let Some(report) = found.filter(|_| !on_updates) {
                let said = format!("{} {}", report.new_version, report.packages.len());
                if toasts::first_this_boot(&paths, "updates", &said) {
                    ui.shell
                        .toasts
                        .push(toasts::found(&ui.shell.catalog, report), now);
                }
            }
        }
        let ended = news
            .run
            .as_ref()
            .and_then(|run| toasts::ended(&ui.shell.catalog, run));
        if let Some(toast) = ended.clone().filter(|_| !update_ended && !on_updates) {
            ui.shell.toasts.push(toast, now);
        }
        update_ended = ended.is_some();
        let outcome = settings.state.scrape.outcome;
        if outcome != scrape_outcome {
            scrape_outcome = outcome;
            let failed = outcome.filter(|key| {
                !matches!(*key, "settings.scrape_done" | "settings.scrape_cancelled")
            });
            if let Some(key) = failed.filter(|_| page != Some(Page::Scraper)) {
                let title = ui.shell.catalog.text("toast.scrape_failed");
                let toast = Toast::new(Kind::Error, Category::Errors, title);
                ui.shell
                    .toasts
                    .push(toast.detail(ui.shell.catalog.text(key)), now);
            }
        }
        // Joined on the Wi-Fi page: the page says it.
        if let Some(joined) = ui.take_wifi_change().filter(|_| page != Some(Page::Wifi)) {
            let toast = if joined {
                let ssid = ui
                    .wifi_network()
                    .or_else(|| {
                        SystemCfg::load(&paths.config)
                            .ok()
                            .and_then(|cfg| cfg.get_setting("wifi.ssid", None, None))
                    })
                    .unwrap_or_default();
                Toast::new(
                    Kind::Done,
                    Category::Network,
                    ui.shell.catalog.text("toast.wifi_joined"),
                )
                .detail(ssid)
            } else {
                Toast::new(
                    Kind::Info,
                    Category::Network,
                    ui.shell.catalog.text("toast.wifi_lost"),
                )
            };
            ui.shell.toasts.push(toast, now);
        }
        // The cards change and their time bars move.
        // Not under the idle screen, which shows none.
        dirty |= ui.shell.idle.is_none() && !ui.shell.toasts.shown().is_empty();
        if let Some(shortcuts) = settings.state.take_shortcuts() {
            library.set_shortcuts(shortcuts.clone());
            app.shortcuts = shortcuts;
        }
        for event in modules.poll() {
            match event {
                modules::Event::View(view) => {
                    // The pictures of the games module items are about.
                    let images = &mut settings.state.modules.images;
                    for game in view
                        .items
                        .values()
                        .flatten()
                        .filter_map(|i| i.game.as_ref())
                    {
                        if images.contains_key(game) {
                            continue;
                        }
                        let (system, key) = game;
                        let image = library
                            .emulated(system, key)
                            .and_then(|n| library.games(system).get(n)?.image.clone());
                        if let Some(image) = image {
                            images.insert(game.clone(), image);
                        }
                    }
                    // App rows and the Modules row come and go: the cursor
                    // stays on its row.
                    let apps = archr_launcher::library::app_rows(&paths, view.apps());
                    let listed = view.listed_games();
                    if library.apps != apps || library.modules() != listed.as_slice() {
                        let row = app.rows(&library).get(app.cursor).cloned();
                        library.apps = apps;
                        library.set_modules(listed);
                        let rows = app.rows(&library);
                        if let Some(at) = row.and_then(|r| rows.iter().position(|n| *n == r)) {
                            if app.screen == Screen::Systems {
                                app.cursor = at;
                            }
                        }
                        app.modules_changed(&library);
                    }
                    app.modules = view.clone();
                    settings.state.set_modules(view);
                }
                modules::Event::Screens(module, messages) => {
                    if let Some(session) = ui.shell.app.as_mut().filter(|s| s.module == module) {
                        // Only the batch's last toast shows, with one sound.
                        let mut toast = None;
                        for message in messages {
                            match message {
                                archr_ui::apps::Message::Toast(text, tone) => {
                                    toast = Some((text, tone))
                                }
                                message => session.apply(message),
                            }
                        }
                        if let Some((text, tone)) = toast {
                            let bad = tone == archr_ui::modules::Tone::Bad;
                            let severity = if bad { Severity::Error } else { Severity::Info };
                            ui.shell.banner = Some(text);
                            banner_timer.restart(severity, Instant::now());
                            audio.play(Sound::Notice);
                        }
                    }
                }
                modules::Event::Pictures(module, copies) => {
                    if ui.shell.app.as_ref().is_some_and(|s| s.module == module) {
                        app_copies.extend(copies);
                    }
                }
                modules::Event::AppClosed(module) => {
                    // Gone without the user leaving it.
                    if let Some(session) = ui.shell.app.take_if(|s| s.module == module) {
                        let text = ui
                            .shell
                            .catalog
                            .format("apps.stopped", &[("name", &session.name)]);
                        ui.shell.banner = Some(text);
                        banner_timer.restart(Severity::Error, Instant::now());
                    }
                }
                modules::Event::Installed(system) => library.installed(&system),
                modules::Event::Store(reply) => settings.state.module_store_reply(reply),
                modules::Event::Config => library.reload_config(),
                modules::Event::Launch {
                    system,
                    game_key,
                    owned,
                } => {
                    // Through the same path as the user's own choice: the
                    // hand-off, the module stop and the pending writes.
                    let game = library
                        .emulated(&system, &game_key)
                        .or_else(|| owned.then(|| library.find(&system, &game_key)).flatten());
                    if let (Some(game), None, None, false) =
                        (game, &deferred, &ui.shell.lobby, moonlight.active)
                    {
                        settings.close();
                        deferred = Some(Outcome::Launch { system, game });
                    } else {
                        log::warn!("A module's launch of {system}/{game_key} was refused");
                    }
                }
                modules::Event::Notice(notice) => {
                    let severity = match notice {
                        Notice::Updated(..) | Notice::Text(_) | Notice::System(..) => {
                            Severity::Info
                        }
                        _ => Severity::Error,
                    };
                    let (key, name) = match notice {
                        Notice::Disabled(name) => ("modules.disabled_notice", name),
                        Notice::RolledBack(name) => ("modules.rolled_back", name),
                        Notice::TooMany(name) => ("modules.too_many", name),
                        Notice::System(name, key) => (key, name),
                        Notice::Updated(name, version) => {
                            let text = ui.shell.catalog.format(
                                "modules.auto_updated",
                                &[("name", &name), ("version", &version)],
                            );
                            ("", text)
                        }
                        Notice::Text(text) => ("", text),
                    };
                    ui.shell.banner = Some(if key.is_empty() {
                        name
                    } else {
                        ui.shell.catalog.format(key, &[("name", &name)])
                    });
                    banner_timer.restart(severity, Instant::now());
                    audio.play(Sound::Notice);
                }
            }
            dirty = true;
        }
        // Store updates, marked on the store shortcuts like the system's.
        let stores = if settings.state.value(Id::UpdateNotify) == "1" {
            (settings.state.store.outdated(), app.modules.outdated())
        } else {
            (0, 0)
        };
        dirty |= (app.theme_updates, app.module_updates) != stores;
        (app.theme_updates, app.module_updates) = stores;
        // And told once, as the system's are, unless that store is open.
        let theme_name = |folder: &str| {
            let names = settings.state.theme_names.get(folder);
            let name = names.and_then(|n| n.get(ui.shell.catalog.language()));
            name.unwrap_or(folder).to_owned()
        };
        let themes = settings.state.store.updates();
        let on_themes = matches!(page, Some(Page::Store | Page::StoreTheme));
        let on_modules = matches!(page, Some(Page::ModuleStore | Page::ModuleOffer));
        let found = [
            theme_news.check(&paths, &ui.shell.catalog, &themes, theme_name, on_themes),
            module_news.check(
                &paths,
                &ui.shell.catalog,
                &app.modules.updates(),
                str::to_owned,
                on_modules,
            ),
        ];
        for toast in found.into_iter().flatten() {
            ui.shell.toasts.push(toast, now);
        }
        if let Some(language) = &language {
            modules.language(language);
        }
        if let Some(language) = language {
            ui.shell.catalog = I18n::load(
                &paths.at("/usr/share/archr-launcher/locales"),
                Some(&language),
                None,
            );
        }
        if let Some(lobby) = &mut ui.shell.lobby {
            dirty |= rooms.poll(lobby);
        }
        // No change notification exists: re-read `global.netplay` on returning
        // to the systems screen (e.g. from the settings pages).
        let browsing = app.at_root() && !settings.active && ui.shell.lobby.is_none();
        if browsing && !was_browsing {
            rooms.recheck();
        }
        was_browsing = browsing;
        if let Some(on) = rooms.enabled() {
            app.netplay = on;
        }
        dirty |= ui.tick() || ui.animating();
        app.radios = ui.radios();
        let selected_system = if app.screen == Screen::Systems {
            app.rows(&library).get(app.cursor).cloned()
        } else {
            None
        };
        audio.focus(
            browsing.then_some(selected_system.as_deref()).flatten(),
            Instant::now(),
        );
        // No module screenshot while any Settings page is open (passwords,
        // keys, the network).
        modules.private(settings.active);
        // What the user rests on, for modules (debounced by the host).
        let focus = match &app.screen {
            _ if settings.active || ui.shell.app.is_some() => None,
            Screen::Systems => selected_system.clone().map(|s| (s, None)),
            Screen::Games { system, folder } => {
                App::list_game(&library, system, folder, app.cursor)
                    .and_then(|row| library.origin(system, row))
                    .map(|(real, game)| {
                        let key = library.game_key(&real, game).unwrap_or_default();
                        let name = library.games(&real).get(game).map(|g| g.name.clone());
                        (real, Some((key, name.unwrap_or_default())))
                    })
            }
            _ => None,
        };
        if focus.is_some() && focus != module_focus {
            if let Some((system, game)) = &focus {
                modules.focus(system, game.as_ref().map(|(k, n)| (k.as_str(), n.as_str())));
            }
            module_focus = focus;
        }
        // An app has the screen (and may sound): the music waits.
        audio.hold_music(ui.shell.app.is_some());
        audio.poll();
        if library.poll() {
            recent_due = true;
            if let Some(name) = selected_system {
                if let Some(index) = app.rows(&library).iter().position(|system| *system == name) {
                    app.cursor = index;
                }
            }
            dirty = true;
        }
        if !app.at_root() {
            returning = None;
        }
        if let Some(place) = returning.as_ref() {
            if let Some(game) = library.locate(place) {
                if let Some(row) = App::system_rows(&library)
                    .iter()
                    .position(|r| *r == place.row)
                {
                    if open_row {
                        app.open_row(row, &library);
                    } else {
                        app.return_to(row, game, &library);
                    }
                }
                open_row = false;
                returning = None;
                dirty = true;
            }
        }
        // The switcher's games, once the records and the recent games are read.
        if let Some((reader, read)) = records.as_mut() {
            if read.is_none() {
                *read = reader.poll();
            }
            if let Some(found) = read.as_ref() {
                if let Some(games) = resume::switcher(&mut library, found, switcher_count) {
                    app.switcher_left = games.first().cloned();
                    app.switcher = games;
                    app.cursor = 0;
                    records = None;
                    dirty = true;
                }
            }
        }
        if app.screen != Screen::Switcher {
            records = None;
        }
        // The Continue shelf, without opening the switcher.
        if app.home.is_none() {
            home_records = None;
        } else if recent_due {
            let (reader, read) = home_records.get_or_insert_with(|| (Records::read(&paths), None));
            if read.is_none() {
                *read = reader.poll();
            }
            if let Some(found) = read.as_ref() {
                if let Some(games) = resume::switcher(&mut library, found, HOME_RECENT) {
                    if app.recent != games {
                        app.recent = games;
                        dirty = true;
                    }
                    recent_due = false;
                }
            }
        }
        // The resume at power on: its game, then the countdown.
        if app.screen != Screen::Resume {
            resuming = None;
        }
        if let Some((record, since)) = resuming.as_mut() {
            match since {
                None => match resume::boot(&mut library, record) {
                    Some(Some(boot)) => {
                        app.boot = Some(boot);
                        *since = Some(Instant::now());
                        dirty = true;
                    }
                    Some(None) => {
                        app.go_root();
                        dirty = true;
                    }
                    None => {}
                },
                Some(at) => {
                    let progress = at.elapsed().as_secs_f32() / resume_wait.as_secs_f32();
                    if let Some(boot) = app.boot.as_mut() {
                        boot.progress = progress.min(1.);
                    }
                    dirty = true;
                    if progress >= 1. && deferred.is_none() {
                        if let Some(boot) = app.boot.take() {
                            let game = boot.game;
                            library.entry = resume::entry(&library, &game);
                            deferred = Some(Outcome::Launch {
                                system: game.system,
                                game: game.game,
                            });
                        }
                    }
                }
            }
        }
        if let Screen::Details { system, game } = app.backdrop().0.clone() {
            library.ensure(&system);
            let games = library.games(&system);
            match (&details_rom, games.get(game)) {
                (Some(rom), Some(shown)) if shown.path != *rom => {
                    if let Some(index) = games.iter().position(|g| g.path == *rom) {
                        app.retarget_details(index, &library);
                    }
                }
                (None, Some(shown)) => details_rom = Some(shown.path.clone()),
                _ => {}
            }
        } else {
            details_rom = None;
        }
        if let Some(key) = rescrape.as_mut().and_then(Rescrape::poll) {
            let system = rescrape.take().map(|r| r.system).unwrap_or_default();
            library.reload(&[system]);
            covers.clear();
            shots.clear();
            logos.clear();
            ui.shell.banner = Some(ui.shell.catalog.text(key));
            let severity = match key {
                "details.updated" => Severity::Info,
                _ => Severity::Error,
            };
            banner_timer.restart(severity, Instant::now());
            dirty = true;
        }
        if !matches!(app.screen, Screen::Achievements { .. }) {
            cheevos = None;
        }
        if let Some(sheet) = cheevos.as_mut().and_then(Lookup::poll) {
            app.sheet = sheet;
            dirty = true;
        }
        // The game menu offers achievements once settings know the account.
        if !settings.state.loading {
            app.cheevos =
                settings.state.value(Id::Cheevos) == "1" && !settings.state.cheevos.user.is_empty();
            app.mangohud = settings.state.mangohud_supported;
        }
        if npu
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(Ok(systems)) = npu.take().map(std::thread::JoinHandle::join) {
                settings.state.npu_systems.clone_from(&systems);
                app.npu_systems = systems;
                dirty = true;
            }
        }
        if output_scale
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(Ok(systems)) = output_scale.take().map(std::thread::JoinHandle::join) {
                library.output_half = systems.clone().unwrap_or_default();
                settings.state.output_scale.clone_from(&systems);
                app.output_scale = systems;
                dirty = true;
            }
        }
        if let Some((system, game)) = app.scan.take() {
            if let Some(game) = library.progress_game(&system, game) {
                progress.start(Task::Scan, game);
            }
        }
        if let Some(done) = progress.poll() {
            if let Some(system) = done.reload {
                library.reload(&[system]);
                shots.clear();
            }
            if let Some(key) = done.notice {
                let severity = Severity::of(key);
                ui.shell.banner = Some(ui.shell.catalog.text(key));
                banner_timer.restart(severity, Instant::now());
            }
            if let (Some(entry), Some((system, game))) = (done.play, done.progress.game.clone()) {
                library.entry = Some(entry);
                deferred = Some(Outcome::Launch { system, game });
            }
            app.set_progress(done.progress, &library);
            dirty = true;
        }
        app.rescraping = rescrape.is_some();
        app.can_rescrape = archr_scraper::available() && !settings.state.scrape.running;
        if let Some(banner) = library.banner.take() {
            let severity = Severity::of(banner.key);
            audio.play(match severity {
                Severity::Error => Sound::Error,
                Severity::Info => Sound::Notice,
            });
            ui.shell.banner = Some(banner.render(&ui.shell.catalog));
            banner_timer.restart(severity, Instant::now());
            dirty = true;
        }
        if ui.shell.banner.is_some() && banner_timer.expired(Instant::now()) {
            ui.shell.banner = None;
            dirty = true;
        }
        if ui
            .shell
            .dongle
            .as_ref()
            .is_some_and(|c| c.expired(Instant::now()))
        {
            ui.shell.dongle = None;
            dirty = true;
        }
        if ui.usb_seq() != usb_seq {
            usb_seq = ui.usb_seq();
            settings.usb_changed();
        }
        // The game menu closed on another core: offer to take the save along.
        if !matches!(app.screen, Screen::QuickMenu { .. }) {
            if let Some((system, game, before)) = core_change.take() {
                let after = library.current_core(&system, game);
                let rom = library.games(&system).get(game).map(|g| g.path.clone());
                if let (Some(to), Some(rom)) = (after.filter(|a| *a != before), rom) {
                    converter.send(archr_launcher::convert::Request::Plan {
                        system,
                        rom: Some(rom),
                        from: before,
                        to,
                    });
                }
            }
        }
        for request in settings.take_convert() {
            converter.send(request);
        }
        while let Some(event) = converter.poll() {
            match event {
                archr_launcher::convert::Event::Offer(offer) => {
                    let offer = offer.map(|o| *o);
                    if settings.active {
                        settings.state.convert = offer;
                    } else {
                        app.convert = offer;
                    }
                }
                archr_launcher::convert::Event::Done(report) => {
                    settings.state.converting = false;
                    let count = |key, n: usize| {
                        ui.shell
                            .catalog
                            .plural(key, n as f64, &[("count", &n.to_string())])
                    };
                    let mut text = count("convert.done", report.done);
                    if report.failed > 0 {
                        text = format!("{text}\n{}", count("convert.failed_some", report.failed));
                    }
                    let severity = if report.failed > 0 {
                        Severity::Error
                    } else {
                        Severity::Info
                    };
                    ui.shell.banner = Some(text);
                    banner_timer.restart(severity, Instant::now());
                }
            }
            dirty = true;
        }
        for collection in app.wanted_collections() {
            library.ensure(collection);
        }
        if let Screen::Games { system, folder } = &app.screen {
            library.ensure(system);
            ui.shell.loading = library.loading(system);
            app.cursor = app
                .cursor
                .min(App::list_len(&library, system, folder).saturating_sub(1));
        } else {
            ui.shell.loading = false;
        }
        // The idle screen opens once due, while nothing must stay in view:
        // Settings at work, a prompt, an app, a countdown, a scripted run.
        let idle_prefs = archr_ui::idle::Prefs::read(|id| settings.state.value(id));
        let now = Instant::now();
        let unix_ms = unix_millis();
        let idle_allowed = ui.shell.transition.is_none()
            && resuming.is_none()
            && script.is_none()
            && ui.shell.app.is_none()
            && ui.shell.lobby.is_none()
            && !moonlight.active
            && library.ready
            && !repeat.holding()
            && !settings.mutations_pending()
            && !settings.state.updates.working()
            && !settings.state.capturing()
            && !settings.state.joypad_raw();
        if idle.timer.open(now, &idle_prefs, idle_allowed) {
            let level = settings.state.value(Id::Brightness).parse().unwrap_or(50);
            ui.shell.idle = Some(idle.open(idle_prefs, level, now, unix_ms / 1000));
            if idle_prefs.last_game || idle_prefs.background == IdleBackground::Cover {
                idle_records = Some((Records::read(&paths), None));
            }
            dirty = true;
        }
        let mut idle_pictures: Vec<PathBuf> = Vec::new();
        if let Some(view) = ui.shell.idle.as_mut() {
            dirty |= idle.poll(view, now, unix_ms / 1000);
            if let Some((reader, read)) = idle_records.as_mut() {
                if read.is_none() {
                    *read = reader.poll();
                }
                if let Some(found) = read.as_ref() {
                    if let Some(games) = resume::switcher(&mut library, found, 1) {
                        view.last = games.into_iter().next();
                        if view.prefs.background == IdleBackground::Cover {
                            view.picture = view.last.as_ref().and_then(|g| g.picture.clone());
                        }
                        idle_records = None;
                        dirty = true;
                    }
                }
            }
            let thumb = view.last.as_ref().and_then(|g| g.picture.as_ref());
            for path in view.picture.iter().chain(thumb) {
                if !idle_pictures.contains(path) {
                    idle_pictures.push(path.clone());
                }
            }
        }
        let (selected, neighbours) = cover_paths(&app, &library);
        covers.request(&neighbours);
        let (home_covers, home_pictures) = app.home_paths(&library);
        covers.request(&home_covers);
        pictures.request(&home_pictures);
        let (shot, logo) = details_art(&app, &library);
        shots.request(shot.as_slice());
        logos.request(logo.as_slice());
        badges.request(&badge_paths(&app));
        let (small, large) = app.progress_paths();
        thumbs.request(&small);
        pictures.request(&large);
        if !idle_pictures.is_empty() {
            pictures.request(&idle_pictures);
        }
        let (app_cover, app_near, app_shot) = app_art(ui.shell.app.as_ref());
        // Only what the screen shows now is copied, like the covers of a list.
        let wanted: Vec<PathBuf> = app_near.iter().chain(&app_shot).cloned().collect();
        match &ui.shell.app {
            Some(session) if wanted != app_asked => {
                modules.request(archr_ui::modules::Request::AppPictures {
                    module: session.module.clone(),
                    wanted: wanted.clone(),
                });
                app_asked = wanted;
            }
            None if !app_asked.is_empty() || !app_copies.is_empty() => {
                app_asked.clear();
                app_copies.clear();
            }
            _ => {}
        }
        let visible = ui.shell.app.as_ref().and_then(|s| {
            let (screen, from, to) = s.visible(app.app_nav.page)?;
            Some((s.module.clone(), screen, from, to))
        });
        if visible == visible_told {
            visible_since = None;
        } else if let Some((module, screen, from, to)) = visible.clone() {
            let since = *visible_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= VISIBLE {
                modules.request(archr_ui::modules::Request::AppEvent {
                    module,
                    name: "screen.visible",
                    data: serde_json::json!({"screen": screen, "from": from, "to": to}),
                });
                visible_told = visible;
                visible_since = None;
            }
        } else {
            visible_told = None;
        }
        let copy = |rel: &PathBuf| app_copies.get(rel).cloned();
        let app_cover = app_cover.as_ref().and_then(copy);
        let app_shot = app_shot.as_ref().and_then(copy);
        let app_near: Vec<PathBuf> = app_near.iter().filter_map(copy).collect();
        app_covers.request(&app_near);
        app_shots.request(app_shot.as_slice());
        dirty |= covers.poll()
            | shots.poll()
            | logos.poll()
            | badges.poll()
            | thumbs.poll()
            | pictures.poll()
            | app_covers.poll()
            | app_shots.poll();
        // Videos play on the screen in front, never under a menu, the
        // settings or an app, and only while the user keeps them on.
        let videos = !settings.active
            && ui.shell.app.is_none()
            && ui.shell.idle.is_none()
            && settings.state.value(Id::PreviewVideo) == "1";
        // A free screen's clip is the one its last frame asked for.
        let free = match app.screen {
            Screen::Systems | Screen::Games { .. } => true,
            Screen::Details { .. } => app.details_free(),
            _ => false,
        };
        let video = match &app.screen {
            Screen::Details { system, game } if videos && !free => {
                let path = library
                    .games(system)
                    .get(*game)
                    .and_then(|g| g.video.clone());
                // The art box inside its 1px frame.
                let (w, h) = sized(theme.details_shot);
                path.map(|path| {
                    Want::details(
                        path,
                        (w.saturating_sub(2).max(1), h.saturating_sub(2).max(1)),
                    )
                })
            }
            _ if free => Want::scene(ui.scene_clip.as_ref(), videos),
            _ => None,
        };
        dirty |= preview.poll(video, Instant::now());
        if dirty {
            ui.shell.moonlight = moonlight.active.then(|| moonlight.state.clone());
            let open = ui.shell.app.is_some();
            let art = Art {
                cover: if open {
                    app_cover.as_ref().and_then(|path| app_covers.get(path))
                } else {
                    selected.as_ref().and_then(|path| covers.peek(path))
                },
                covers: Some(&covers),
                shot: if open {
                    app_shot.as_ref().and_then(|path| app_shots.get(path))
                } else {
                    shot.as_ref().and_then(|path| shots.get(path))
                },
                logo: logo.as_ref().and_then(|path| logos.get(path)),
                video: preview.frame(),
                video_file: preview.file(),
                badges: Some(&badges),
                thumbs: Some(&thumbs),
                picture: large.first().and_then(|path| pictures.peek(path)),
                pictures: Some(&pictures),
            };
            ui.draw_with_settings(
                &app,
                &library,
                &theme,
                art,
                settings.active.then_some(&settings.state),
            )?;
            app.details_overflow = ui.details_overflow;
            if let Some(screen) = ui.shell.app.as_mut().and_then(Session::top_mut) {
                screen.overflow = ui.details_overflow;
            }
            app.sheet_page = ui.achievements_page;
            app.saves_page = ui.saves_page;
            (app.shots_columns, app.shots_page) = ui.shots_grid;
            app.shots_split = ui.shots_split;
            dirty = false;
            // The frame just drawn may ask for another clip (a new item):
            // the old one stops now, and the new one's rest starts.
            if free {
                dirty |= preview.poll(Want::scene(ui.scene_clip.as_ref(), videos), Instant::now());
            }
        }
        #[cfg(test)]
        observe(&app, &library, deferred.as_ref());
        // The black box: what the launcher holds while its memory is high.
        let now = Instant::now();
        blackbox.place(
            now,
            if settings.active {
                "Settings"
            } else if ui.shell.app.is_some() {
                "App"
            } else if ui.shell.lobby.is_some() {
                "Netplay"
            } else if moonlight.active {
                "Moonlight"
            } else {
                app.screen.kind()
            },
        );
        if let Some((verdict, mem)) = blackbox.due(now) {
            use archr_ui::blackbox::{self, Verdict};
            use std::sync::atomic::Ordering::Relaxed;
            if verdict == Verdict::Crossed {
                log::warn!(
                    "blackbox: launcher {} | {} | up {} s, launcher {} s",
                    env!("CARGO_PKG_VERSION"),
                    gl_driver(),
                    std::fs::read_to_string("/proc/uptime")
                        .ok()
                        .and_then(|up| Some(up.split('.').next()?.to_owned()))
                        .unwrap_or_default(),
                    began.elapsed().as_secs()
                );
            }
            let textures = (
                blackbox::TEXTURES.load(Relaxed),
                blackbox::TEXTURE_BYTES.load(Relaxed),
            );
            let theme_name = ui.theme_dir.as_deref().and_then(|d| d.file_name());
            let state = &settings.state;
            log::warn!(
                "blackbox{}: {} | {:?}{} theme {} view {} | covers {} shots {} logos {} badges {} thumbs {} pictures {} app {} {} copies {} asked {} | ui {} | video {} | library {} | modules {} items {} images {} | settings values {} store {} | last {}",
                if verdict == Verdict::Ended { " end" } else { "" },
                blackbox::head(mem, blackbox::heap_kib(), textures),
                app.screen,
                if settings.active {
                    format!(" settings {:?}", state.page())
                } else {
                    String::new()
                },
                theme_name.map_or(std::borrow::Cow::Borrowed("-"), |n| n.to_string_lossy()),
                theme.active_view,
                covers.stats(),
                shots.stats(),
                logos.stats(),
                badges.stats(),
                thumbs.stats(),
                pictures.stats(),
                app_covers.stats(),
                app_shots.stats(),
                app_copies.len(),
                app_asked.len(),
                ui.cache_stats(),
                preview.stats(),
                library.stats(),
                app.modules.modules.len(),
                app.modules.items.values().map(Vec::len).sum::<usize>(),
                state.modules.images.len(),
                state.values.len(),
                state.store.cards.iter().map(Vec::len).sum::<usize>(),
                blackbox.recent.take(now)
            );
        }
        let mut button = None;
        let mut close_requested = false;
        if let Some(driver) = &mut script {
            if let Some(step) = driver.poll(
                library.ready
                    && !ui.shell.loading
                    && library.pending_writes == 0
                    && !settings.busy()
                    && (!moonlight.active
                        || !moonlight.state.busy
                        || moonlight.state.pin.is_some()),
            )? {
                match step {
                    script::Step::Button(b) => button = Some(b),
                    script::Step::Quit => close_requested = true,
                    script::Step::Snapshot => {
                        ui.shell.screenshot = Some(
                            std::env::var_os("ARCHR_LAUNCHER_SCREENSHOT")
                                .map(PathBuf::from)
                                .ok_or("SNAPSHOT requires ARCHR_LAUNCHER_SCREENSHOT")?,
                        );
                        dirty = true;
                    }
                    script::Step::Wait => {}
                }
            }
        }
        let timeout = if button.is_some() || ui.animating() {
            0
        } else {
            let now = Instant::now();
            // The resume countdown moves its bar.
            let countdown = if resuming.is_some() { 40 } else { u32::MAX };
            // A visible window waiting to be told wakes the loop.
            let told = visible_since.map_or(u32::MAX, |at| {
                VISIBLE.saturating_sub(at.elapsed()).as_millis() as u32 + 1
            });
            repeat
                .wait_ms(now)
                .min(audio.wait_ms(now))
                .min(preview.wait_ms(now))
                .min(countdown)
                .min(told)
                .min(settings.wait_ms())
                // A text that slides or rolls (a theme's) moves again then.
                .min(ui.wake_ms(now))
                .min(blackbox.wait_ms(now))
                .min(idle.wait_ms(now, unix_millis(), &idle_prefs))
        };
        // A held button keeps SDL's own (1 ms) wait: its release and repeats
        // stay exactly as before. Otherwise the idle wait below.
        let event = if repeat.holding() {
            events.wait_event_timeout(timeout)
        } else if ui.shell.idle.is_some() {
            idle_wait(&mut events, timeout, IDLE_TICK)
        } else {
            idle_wait(&mut events, timeout, INPUT_TICK)
        };
        // A fresh press of any control or key, from the stream the pad is
        // read on (a pad's twin event is not a second press).
        let pressed = event.as_ref().is_some_and(|event| {
            matches!(event, Event::KeyDown { .. }) || controllers.pressed(event).is_some()
        });
        if let Some(event) = event {
            match event {
                Event::Quit { .. } => close_requested = true,
                Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } if windowed => close_requested = true,
                Event::JoyDeviceAdded { .. } | Event::JoyDeviceRemoved { .. } => {
                    for name in controllers.refresh() {
                        let title = ui.shell.catalog.text("toast.controller");
                        let toast = Toast::new(Kind::Done, Category::Network, title).detail(name);
                        ui.shell.toasts.push(toast, Instant::now());
                    }
                    repeat.clear();
                }
                Event::Window {
                    win_event: WindowEvent::Exposed | WindowEvent::SizeChanged(..),
                    ..
                } => dirty = true,
                Event::Window {
                    win_event: WindowEvent::FocusLost,
                    ..
                } => repeat.clear(),
                // The controller tester takes every control itself, the
                // launcher's actions and shortcuts none.
                _ if settings.active && settings.state.joypad_raw() => {
                    repeat.clear();
                    if let Some(input) = controllers.raw(&event) {
                        settings.pad(input);
                        dirty = true;
                    }
                }
                // An open "press a button" prompt takes the next press itself.
                _ if settings.active && settings.state.capturing() => {
                    if let Some(pad) = controllers.pressed(&event) {
                        settings.capture(pad);
                        dirty = true;
                    }
                }
                _ => {
                    if let Some(mapped) = button_event(&event, &controllers, &mut repeat) {
                        button = Some(mapped);
                    }
                }
            }
        }
        if settings.active && settings.state.joypad_wants_device() {
            settings.state.joypad.device = Some(controllers.builtin().unwrap_or_default());
            dirty = true;
        }
        // The controller tester takes every button: input_sense runs no
        // shortcut (volume, screenshot, report) while it is open.
        let tester = settings.active && settings.state.joypad_raw();
        if tester != hotkeys_paused {
            hotkeys_paused = tester;
            pause_hotkeys(&paths, tester);
        }
        // Any press ends the idle screen and does nothing else: the screen
        // under it is as it was.
        if pressed || button.is_some() {
            if idle.timer.press(Instant::now()) {
                button = None;
                repeat.clear();
                ui.shell.idle = None;
                idle_records = None;
                idle.close(settings.state.value(Id::Brightness).parse().unwrap_or(50));
                dirty = true;
            }
        } else if repeat.holding() {
            idle.timer.touch(Instant::now());
        }
        // The adapter card takes Y (its page) and B (close); any other press
        // closes it and still does its own work.
        if let Some(pressed) = button.filter(|_| ui.shell.dongle.is_some()) {
            ui.shell.dongle = None;
            dirty = true;
            match pressed {
                archr_launcher::state::Button::Y => {
                    settings.open_usb();
                    button = None;
                }
                archr_launcher::state::Button::B => button = None,
                _ => {}
            }
        }
        let mut outcome = None;
        closing |= close_requested;
        if closing {
            settings.close();
            moonlight.close();
        }
        close_requested = closing && !settings.mutations_pending() && !moonlight.state.busy;
        if closing {
            button = None;
            repeat.clear();
        }
        settings.track_hold(
            [Button::L, Button::R, Button::Left, Button::Right]
                .iter()
                .any(|b| repeat.is_held(*b)),
        );
        // A repeat only with nothing left to read: after a frame longer than
        // the repeat's 300 ms, the press's twin (SDL sends a pad's button as
        // a joystick and a controller event) and its release still wait in
        // the queue, and a repeat polled before them stepped twice on one
        // press. The release is read first; a button really held repeats on
        // the next pass.
        let queued = |events: &mut sdl2::EventPump| {
            events.pump_events();
            // SAFETY: SDL is initialised (the pump exists); this only reads the queue.
            unsafe {
                sdl2::sys::SDL_HasEvents(
                    sdl2::sys::SDL_EventType::SDL_FIRSTEVENT as u32,
                    sdl2::sys::SDL_EventType::SDL_LASTEVENT as u32,
                ) == sdl2::sys::SDL_bool::SDL_TRUE
            }
        };
        if close_requested {
            deferred = None;
            repeat.clear();
        } else if let Some(button) = button.or_else(|| {
            if repeat.holding() && queued(&mut events) {
                None
            } else {
                repeat.poll(Instant::now())
            }
        }) {
            notice::dismiss(&mut ui.shell.banner);
            ui.snap_animations();
            audio.wake();
            blackbox.recent.push(Instant::now(), Note::Press(button));
            let before = (app.screen.clone(), app.cursor);
            // A button before the list is back: the user goes their own way.
            returning = None;
            let mark = settings
                .active
                .then(|| audio::Mark::of(&settings.state, true));
            let overlay = ui.shell.lobby.is_some() || moonlight.active || ui.shell.app.is_some();
            let requested = if ui.shell.lobby.is_some() {
                lobby_input(&mut ui.shell.lobby, &mut rooms, button)
            } else if moonlight.active {
                moonlight.handle(button)
            } else if settings.active {
                settings.state.held = repeat.repeats();
                settings.handle(button)
            } else if ui.shell.app.is_some() {
                app_input(
                    &mut ui.shell.app,
                    button,
                    app.app_nav.page,
                    &modules,
                    &mut settings,
                );
                Outcome::None
            } else {
                match app.handle(button, &library) {
                    // Ports-panfrost and Ports-libmali: asked instead of a
                    // launch that fails on the driver set.
                    Outcome::Launch { system, game } => match library.needs_driver(&system, game) {
                        Some(offer) => {
                            app.gpu_offer = Some(offer);
                            Outcome::None
                        }
                        // Ports-compat: told before a port opens slower.
                        None if library.compat_notice(&system, game) => {
                            app.compat_offer = Some((system, game));
                            Outcome::None
                        }
                        None => Outcome::Launch { system, game },
                    },
                    Outcome::LaunchCompat { system, game } => {
                        library.compat_seen(&system, game);
                        Outcome::Launch { system, game }
                    }
                    requested => requested,
                }
            };
            let cue = if overlay {
                audio::by_button(button)
            } else if let Some(before) = &mark {
                let after = audio::Mark::of(&settings.state, settings.active);
                audio::settings(button, before, &after)
            } else {
                audio::browse(
                    (button, app.pages_sideways()),
                    (&before.0, before.1),
                    (&app.screen, app.cursor),
                    &requested,
                )
            };
            if let Some(cue) = cue {
                audio.play(cue);
            }
            // Leaving the switcher (a game was just closed) for the systems
            // screen comes back where that game was chosen, as the return
            // from a game does. The resume card shows at power on: skipping
            // it opens on the first system, as a power on does.
            if before.0 == Screen::Switcher && app.at_root() {
                returning = library.place().cloned();
            }
            let requested = if requested == Outcome::Settings {
                // The Games page opens on the system being browsed.
                let system = match &app.screen {
                    Screen::Games { system, .. } => Some(system.clone()),
                    Screen::Systems => app.rows(&library).get(app.cursor).cloned(),
                    _ => None,
                };
                if let Some(system) = system {
                    settings.focus(&system);
                }
                settings.open();
                Outcome::None
            } else if requested == Outcome::Updates {
                settings.open_updates();
                Outcome::None
            } else if let Outcome::Open(page) = requested {
                settings.open_page(page)
            } else if requested == Outcome::IdlePreview {
                idle.timer.ask();
                Outcome::None
            } else if requested == Outcome::Moonlight {
                moonlight.open();
                Outcome::None
            } else {
                requested
            };
            // A launch from a save state: the entry rides with the launch.
            let requested = match requested {
                Outcome::PlayFrom {
                    system,
                    game,
                    state,
                } => {
                    // The worker backs up the cartridge save; the launch
                    // follows its answer.
                    let save = app.progress.saves.iter().find(|save| save.path == state);
                    if let Some(game) = library.progress_game(&system, game) {
                        if let Some(entry) = save.and_then(|save| Entry::of(save, &game)) {
                            progress.start(Task::Play(entry), game);
                        }
                    }
                    Outcome::None
                }
                // The switcher and the resume start the game where it was left.
                Outcome::Continue {
                    system,
                    game,
                    entry,
                } => {
                    let recent = archr_ui::resume::Recent {
                        system: system.clone(),
                        game,
                        entry,
                        ..Default::default()
                    };
                    library.entry = resume::entry(&library, &recent);
                    resuming = None;
                    Outcome::Launch { system, game }
                }
                Outcome::SkipResume => {
                    resume::skip(&paths);
                    resuming = None;
                    Outcome::None
                }
                requested => requested,
            };
            if let Outcome::SetCore { system, game, .. } = &requested {
                if core_change.is_none() {
                    core_change = library
                        .current_core(system, *game)
                        .map(|pair| (system.clone(), *game, pair));
                }
            }
            let requested = match requested {
                Outcome::Convert(offer) => {
                    converter.send(archr_launcher::convert::Request::Run(offer));
                    Outcome::None
                }
                Outcome::ReportsNotice(on) => {
                    archr_launcher::reports::answer(paths.clone(), on);
                    Outcome::None
                }
                Outcome::SwitchGpu(driver) => {
                    settings.switch_gpu(driver.key());
                    Outcome::None
                }
                Outcome::AskRemove { system, game } => {
                    app.removal = library.removal(&system, game);
                    Outcome::None
                }
                Outcome::AskRestore { system, game } => {
                    match library.restore_plan(&system, game) {
                        Some(plan) if !plan.is_empty() => app.restore = Some(plan),
                        plan => {
                            let name = plan.map(|p| p.name).unwrap_or_default();
                            let toast = Toast::new(
                                Kind::Info,
                                Category::Storage,
                                ui.shell.catalog.text("toast.restore_none"),
                            )
                            .detail(
                                ui.shell
                                    .catalog
                                    .format("toast.restore_none_detail", &[("name", &name)]),
                            );
                            ui.shell.toasts.push(toast, Instant::now());
                        }
                    }
                    Outcome::None
                }
                Outcome::Restore(plan) => {
                    let name = [("name", plan.name.as_str())];
                    let toast = match library.restore(&plan) {
                        Ok(()) => Toast::new(
                            Kind::Done,
                            Category::Storage,
                            ui.shell.catalog.format("toast.restored", &name),
                        ),
                        Err(key) => Toast::new(
                            Kind::Error,
                            Category::Errors,
                            ui.shell.catalog.format("toast.restore_failed", &name),
                        )
                        .detail(ui.shell.catalog.text(key)),
                    };
                    ui.shell.toasts.push(toast, Instant::now());
                    Outcome::None
                }
                Outcome::Remove(removal) => {
                    let name = [("name", removal.name.as_str())];
                    let toast = match library.remove(&removal) {
                        Ok(()) => Toast::new(
                            Kind::Done,
                            Category::Storage,
                            ui.shell.catalog.format("toast.removed", &name),
                        ),
                        Err(key) => Toast::new(
                            Kind::Error,
                            Category::Errors,
                            ui.shell.catalog.format("toast.remove_failed", &name),
                        )
                        .detail(ui.shell.catalog.text(key)),
                    };
                    ui.shell.toasts.push(toast, Instant::now());
                    app.removed(&library);
                    recent_due = true;
                    Outcome::None
                }
                requested => requested,
            };
            let requested = if requested == Outcome::OpenNetplay {
                ui.shell.lobby = Some(Lobby::default());
                rooms.refresh();
                Outcome::None
            } else {
                requested
            };
            if matches!(requested, Outcome::ForgetRecent { .. }) {
                recent_due = true;
            }
            if let Outcome::Achievements { system, game } = &requested {
                cheevos = library
                    .games(system)
                    .get(*game)
                    .map(|rom| Lookup::start(paths.clone(), system.clone(), rom.path.clone()));
                outcome = Some(Outcome::None);
            } else if let Outcome::Delete {
                system,
                game,
                paths,
            } = &requested
            {
                if let Some(game) = library.progress_game(system, *game) {
                    progress.start(Task::Delete(paths.clone()), game);
                }
                outcome = Some(Outcome::None);
            } else if let Outcome::UseShot { system, game, path } = &requested {
                if let Some(game) = library.progress_game(system, *game) {
                    progress.start(Task::UseShot(path.clone()), game);
                }
                outcome = Some(Outcome::None);
            } else if let Outcome::Rescrape { system, game } = &requested {
                if let Some(rom) = library
                    .games(system)
                    .get(*game)
                    .filter(|_| rescrape.is_none())
                {
                    rescrape = Some(Rescrape::start(
                        paths.clone(),
                        system.clone(),
                        rom.path.clone(),
                    ));
                    app.rescraping = true;
                }
                outcome = Some(Outcome::None);
            } else if let Outcome::Launcher(action) = &requested {
                use archr_launcher::settings::launcher as host;
                use archr_ui::settings::launcher::Action;
                let note = match action {
                    Action::Look => None,
                    Action::Resync => {
                        library.resync();
                        resync_from = Some(library.overview_seq);
                        None
                    }
                    Action::Prune => {
                        let count = library.prune_missing();
                        Some(format!("launcher.pruned|count={count}"))
                    }
                    Action::ClearCovers => {
                        host::clear_covers(&paths);
                        Some("launcher.covers_cleared".to_owned())
                    }
                    Action::ShowHidden => {
                        library.handle(Outcome::ShowSystems, &controllers.configuration())?;
                        app.follow_row(&library);
                        Some("launcher.shown".to_owned())
                    }
                    Action::ClearRecent => {
                        library.clear_recent();
                        Some("launcher.recent_cleared".to_owned())
                    }
                    Action::Restore => {
                        library.restore_defaults();
                        app.shortcuts = library.shortcuts().clone();
                        app.follow_row(&library);
                        settings.persist_look();
                        Some("launcher.restored".to_owned())
                    }
                    // A clean exit: the session starts the launcher again.
                    Action::Restart => {
                        closing = true;
                        None
                    }
                    Action::ReadLog => {
                        let mut lines = host::read_log(&paths);
                        if lines.is_empty() {
                            lines.push(ui.shell.catalog.text("launcher.log_empty"));
                        }
                        settings.state.launcher_log(lines);
                        None
                    }
                };
                if let Some(note) = note {
                    let facts = host::facts(&library, &paths);
                    settings.state.launcher_facts(facts);
                    settings.state.note(note);
                }
                outcome = Some(Outcome::None);
            } else if let Outcome::Module(request) = &requested {
                match request {
                    archr_ui::modules::Request::Open { module, page } => {
                        settings.open();
                        settings.state.open_module_page(module, *page);
                    }
                    archr_ui::modules::Request::Details(module) => {
                        settings.open();
                        settings.state.open_module_info(module);
                    }
                    archr_ui::modules::Request::OpenApp(module) => {
                        let found = app.modules.modules.iter().find(|m| m.id == *module);
                        if let Some(m) = found {
                            let name = m.app.as_ref().map_or(&m.name, |a| &a.name);
                            ui.shell.app = Some(Session::new(module, name, !m.pages.is_empty()));
                            modules.request(request.clone());
                        }
                    }
                    request => modules.request(request.clone()),
                }
                outcome = Some(Outcome::None);
            } else if requested == Outcome::ToggleWifi {
                if let Err(error) =
                    wifi::toggle(&paths, !ui.wifi_enabled(), ui.wifi_refresh_signal())
                {
                    log::warn!("Cannot start Wi-Fi worker: {error}");
                    ui.shell.banner = Some(ui.shell.catalog.text("error.operation"));
                    banner_timer.restart(Severity::Error, Instant::now());
                }
                outcome = Some(Outcome::None);
            } else if requested == Outcome::ToggleBluetooth {
                settings.switch_bluetooth(!ui.bluetooth_enabled());
                outcome = Some(Outcome::None);
            } else {
                let terminal = transition::is_terminal(&requested);
                if terminal
                    && (library.pending_writes > 0
                        || settings.mutations_pending()
                        || moonlight.state.busy)
                {
                    deferred = Some(requested);
                } else {
                    if terminal {
                        deferred = None;
                    }
                    outcome = Some(requested);
                }
            }
            dirty = true;
        }
        if !close_requested
            && outcome.is_none()
            && library.pending_writes == 0
            && !settings.mutations_pending()
            && !moonlight.state.busy
        {
            outcome = deferred.take().filter(|_| !library.write_failed);
        }
        if close_requested || outcome.is_some() {
            if let Some(outcome) = &outcome {
                arm_terminal_snapshot(&mut ui, &mut script, outcome)?;
            }
            let banner = ui.shell.banner.clone();
            // No module runs while a game has the screen.
            let game = match &outcome {
                Some(Outcome::Launch { system, game }) => Some((system.clone(), *game)),
                Some(
                    Outcome::ArcherPlayer
                    | Outcome::SystemApp(_)
                    | Outcome::Netplay(_)
                    | Outcome::MoonlightStream(_),
                ) => Some((String::new(), 0)),
                _ => None,
            };
            // No preview outlives the launcher's screen, nor an app.
            if close_requested || outcome.as_ref().is_some_and(transition::is_terminal) {
                preview.stop();
                if let Some(session) = ui.shell.app.take() {
                    modules.request(archr_ui::modules::Request::CloseApp(session.module));
                }
            }
            if let Some((system, index)) = &game {
                let key = library.game_key(system, *index).unwrap_or_default();
                let name = library.games(system).get(*index).map(|g| g.name.clone());
                let mut about = serde_json::json!({
                    "system": system,
                    "game_key": key,
                    "name": name.unwrap_or_default(),
                });
                if let Some((emulator, core)) = library.current_core(system, *index) {
                    let full = library.systems().iter().find(|s| s.name == *system);
                    about["system_name"] = full.map(|s| s.fullname.clone()).into();
                    about["emulator"] = emulator.into();
                    about["core"] = core.into();
                }
                library.tune = modules.hand_off(about);
            }
            if let Some(Outcome::Launch { system, game }) = &outcome {
                library.remember_place(app.place(&library), (system, *game));
            }
            if transition::apply(
                &mut ui,
                &mut audio,
                &app,
                &mut library,
                &theme,
                outcome,
                &controllers.configuration(),
                selected.as_ref().and_then(|path| covers.get(path)),
            )? {
                return Ok(());
            }
            if game.is_some() {
                modules.resume();
            }
            // Rows that came back (hidden systems) keep the cursor on its row.
            app.follow_row(&library);
            dirty = true;
            // Back from a failed hand-off (or a suspend): the output returns.
            audio.wake();
            if ui.shell.banner != banner {
                banner_timer.restart(Severity::Error, Instant::now());
                audio.play(Sound::Error);
            }
        }
    }
}

/// The sounds of the theme in `dir`, over the installed default theme's.
fn theme_sounds(dir: Option<&std::path::Path>, theme: &archr_ui::Theme, paths: &Paths) -> Sounds {
    let default = paths.at(archr_ui::DEFAULT_THEME_DIR);
    let base = Sounds::load(&default);
    match dir {
        Some(dir) if dir != default => Sounds::from_table(dir, &theme.sounds, &base),
        _ => base,
    }
}

/// The theme's background music file, inside its folder.
fn theme_music(
    dir: Option<&std::path::Path>,
    theme: &archr_ui::Theme,
) -> Option<std::path::PathBuf> {
    let dir = dir?;
    let file = theme.music()?;
    archr_ui::sounds::music_file(dir, file)
}
/// Lobby input: closing and refreshing are local; a chosen room becomes a terminal outcome.
fn lobby_input(
    lobby: &mut Option<Lobby>,
    rooms: &mut netplay::Runtime,
    button: archr_launcher::state::Button,
) -> Outcome {
    match lobby.as_mut().map(|lobby| lobby.handle(button)) {
        Some(Effect::Close) => *lobby = None,
        Some(Effect::Refresh) => rooms.refresh(),
        Some(Effect::Join(join)) => return Outcome::Netplay(join),
        _ => {}
    }
    Outcome::None
}
/// A button on the open app: what its module hears, START's pages, or B
/// leaving it.
fn app_input(
    open: &mut Option<Session>,
    button: Button,
    page: usize,
    modules: &Modules,
    settings: &mut archr_launcher::settings::Runtime,
) {
    let Some(session) = open.as_mut() else { return };
    let module = session.module.clone();
    use archr_ui::modules::Request;
    match session.handle(button, page) {
        Some(AppEffect::Event(name, data)) => {
            modules.request(Request::AppEvent { module, name, data })
        }
        Some(AppEffect::Invoke(action, call)) => modules.request(Request::Invoke {
            module,
            action,
            call: Some(call),
        }),
        Some(AppEffect::Settings) => {
            settings.open();
            settings.state.open_module_page(&module, 0);
        }
        Some(AppEffect::Close) => {
            *open = None;
            modules.request(Request::CloseApp(module));
        }
        None => {}
    }
}
/// The open app's pictures: the selected item's, the ones near it, and the
/// detail's.
fn app_art(open: Option<&Session>) -> (Option<PathBuf>, Vec<PathBuf>, Option<PathBuf>) {
    let Some(screen) = open.and_then(Session::top) else {
        return (None, Vec::new(), None);
    };
    let image = |n: usize| screen.items.get(n).and_then(|i| i.image.clone());
    let selected = image(screen.cursor);
    let mut near: Vec<PathBuf> = selected.iter().cloned().collect();
    for n in screen.cursor.saturating_sub(2)..=screen.cursor + 2 {
        if let Some(path) = image(n).filter(|p| !near.contains(p)) {
            near.push(path);
        }
    }
    (selected, near, screen.shown().cloned())
}
/// Screen shot and logo of the game on the details screen, if any.
fn details_art(app: &App, data: &dyn DataSource) -> (Option<PathBuf>, Option<PathBuf>) {
    let Screen::Details { system, game } = app.backdrop().0 else {
        return (None, None);
    };
    // A free details screen loads the pictures it shows itself.
    if app.details_free() {
        return (None, None);
    }
    data.games(system).get(*game).map_or((None, None), |game| {
        (game.details.screenshot.clone(), game.details.logo.clone())
    })
}

/// Badges of the achievements on the page the list shows.
fn badge_paths(app: &App) -> Vec<PathBuf> {
    if !matches!(app.screen, Screen::Achievements { .. }) {
        return Vec::new();
    }
    let page = app.sheet_page.max(1);
    let first = app.cursor / page * page;
    app.sheet
        .items
        .iter()
        .skip(first)
        .take(page)
        .filter_map(|item| item.badge.clone())
        .collect()
}

/// Pixel sizes of the games screen's cover and of an app's picture (its
/// `[app]` art) in the active view: each is made at the size drawn.
fn cover_size(theme: &archr_ui::Theme, (width, height): (u32, u32)) -> [(u32, u32); 2] {
    let view = theme.view(&theme.active_view);
    [&view.games, &view.app].map(|layout| {
        let rect = layout.art.map_or(theme.cover, |art| art.rect);
        (
            (rect.w * width as f32).round().max(1.) as u32,
            (rect.h * height as f32).round().max(1.) as u32,
        )
    })
}
/// Recent games the Continue shelf shows at most.
const HOME_RECENT: usize = 12;

fn cover_paths(app: &App, data: &dyn DataSource) -> (Option<PathBuf>, Vec<PathBuf>) {
    let (screen, cursor) = app.backdrop();
    if let Screen::Details { system, game } = screen {
        if app.details_free() {
            return (None, Vec::new());
        }
        let image = data.games(system).get(*game).and_then(|g| g.image.clone());
        return (image.clone(), image.into_iter().collect());
    }
    let Screen::Games { system, folder } = screen else {
        return (None, Vec::new());
    };
    // A free screen loads the pictures it shows itself; only a grid of
    // covers in it takes them from here.
    if app.games_free() && app.games_grid().is_none() {
        return (None, Vec::new());
    }
    let games = data.games(system);
    let game = |row: usize| {
        let game = App::list_game(data, system, folder, row)?;
        games.get(game)?.image.clone()
    };
    let selected = game(cursor);
    let mut paths = Vec::new();
    if let Some(path) = &selected {
        paths.push(path.clone());
    }
    // A folder shows the covers of its first games.
    if let Some(name) =
        App::level(data, system, folder).and_then(|l| l.folder(cursor).map(str::to_owned))
    {
        paths.extend(App::folder_covers(
            data,
            system,
            &archr_ui::folders::join(folder, &name),
        ));
    }
    // A grid shows rows of covers around the cursor.
    let reach = if app.games_grid().is_some() { 12 } else { 2 };
    for index in cursor.saturating_sub(reach)..=cursor.saturating_add(reach) {
        if let Some(path) = game(index) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    (selected, paths)
}

fn arm_terminal_snapshot(
    ui: &mut Ui<'_, '_>,
    script: &mut Option<script::Script>,
    outcome: &Outcome,
) -> Result<(), String> {
    if transition::is_terminal(outcome)
        && script
            .as_mut()
            .is_some_and(script::Script::take_terminal_snapshot)
    {
        ui.shell.screenshot = Some(
            std::env::var_os("ARCHR_LAUNCHER_SCREENSHOT")
                .map(PathBuf::from)
                .ok_or("SNAPSHOT requires ARCHR_LAUNCHER_SCREENSHOT")?,
        );
    }
    Ok(())
}

fn init_logging() {
    struct Stderr;
    impl log::Log for Stderr {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() <= log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                eprintln!("archr-launcher: {}", record.args());
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Stderr = Stderr;
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

/// The GL renderer and its version ("Mali-G31 | OpenGL ES 3.2 v1.g29p1…";
/// panfrost names itself in both), for the black box's first line.
fn gl_driver() -> String {
    type GetString = unsafe extern "C" fn(u32) -> *const std::ffi::c_char;
    // SAFETY: SDL is initialised; the renderer's GL context is current on
    // this (the only drawing) thread, and glGetString returns static strings
    // or null.
    unsafe {
        let get = sdl2::sys::SDL_GL_GetProcAddress(c"glGetString".as_ptr());
        if get.is_null() {
            return "GL ?".into();
        }
        let get: GetString = std::mem::transmute(get);
        let text = |name: u32| {
            let text = get(name);
            if text.is_null() {
                "?".into()
            } else {
                std::ffi::CStr::from_ptr(text)
                    .to_string_lossy()
                    .into_owned()
            }
        };
        // GL_RENDERER, GL_VERSION.
        format!("{} | {}", text(0x1F01), text(0x1F02))
    }
}

/// The visible window of an app's screen rests this long before it is told.
const VISIBLE: Duration = Duration::from_millis(150);
/// Longest nap between input checks while idle: one frame.
const INPUT_TICK: Duration = Duration::from_millis(16);
/// The same under the idle screen, which only a press ends: a tenth of a
/// second, for six times fewer wake-ups.
const IDLE_TICK: Duration = Duration::from_millis(100);

/// The wall clock in milliseconds, for the idle screen's minutes.
fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Waits up to `timeout_ms` for an event. With a pad open, SDL 2's own wait
/// checks for input every 1 ms (EVENT_POLL_INTERVAL_MS): about a thousand
/// wake-ups a second on an idle menu. This checks once a `tick` instead
/// (a frame), so a press is seen at most that later; a zero timeout is a
/// plain poll.
fn idle_wait(events: &mut sdl2::EventPump, timeout_ms: u32, tick: Duration) -> Option<Event> {
    let deadline = Instant::now().checked_add(Duration::from_millis(u64::from(timeout_ms)));
    loop {
        if let Some(event) = events.poll_event() {
            return Some(event);
        }
        let left = deadline.map_or(tick, |at| at.saturating_duration_since(Instant::now()));
        if left.is_zero() {
            return None;
        }
        std::thread::sleep(left.min(tick));
    }
}

/// input_sense skips the controller's shortcuts while this flag holds the
/// PID of a live launcher; power and volume keys stay theirs.
fn pause_hotkeys(paths: &Paths, on: bool) {
    let flag = paths.at("/run/archr/hotkeys-paused");
    let result = if on {
        flag.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&flag, format!("{}\n", std::process::id())))
    } else {
        match std::fs::remove_file(&flag) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    if let Err(error) = result {
        log::warn!("{}: {error}", flag.display());
    }
}
