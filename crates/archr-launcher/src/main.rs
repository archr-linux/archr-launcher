//! SDL integration: the launcher's painter, sounds, pictures and events.
//! The loop's own work is `archr_launcher::host`, shared with the Clássico.
mod fb;
mod roms_move;
mod script;
mod transition;
use archr_config::SystemCfg;
use archr_launcher::{
    appearance,
    audio::{self, Audio},
    host::{self, Forget, Frontend, Host, Parsed, Startup, APP_ID, CURRENT_GAME},
    library::Library,
    paths::Paths,
    preview::{Preview, Want},
    resume,
    state::{App, Button, DataSource, Outcome, Screen},
};
use archr_ui::{
    appearance::Appearance,
    blackbox::{BlackBox, Note},
    controllers::Controllers,
    covers::CoverCache,
    i18n::I18n,
    input::{button_event, Repeat},
    pad::Remap,
    render::{prepare_first_frame, Art, Ui},
    settings::Id,
    shell::Shell,
    sounds::{Event as Sound, Sounds},
    startup::StartupTrace,
    startup_phase,
    toast::{Category, Kind, Toast},
    Theme,
};
use sdl2::{
    event::{Event, WindowEvent},
    keyboard::Keycode,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn main() {
    let began = Instant::now();
    // SDL reads this once at video init; set it while still single-threaded.
    // Only the launcher's own helpers inherit it; games start from the session.
    std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", APP_ID);
    host::init_logging("archr-launcher");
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

/// The SDL side of the loop: the painter and its picture caches, the
/// sounds, the video previews and the controls.
struct Sdl<'a, 'font, 'texture> {
    ui: Ui<'font, 'texture>,
    ttf: &'font sdl2::ttf::Sdl2TtfContext,
    creator: &'texture sdl2::render::TextureCreator<sdl2::video::WindowContext>,
    paths: &'a Paths,
    size: (u32, u32),
    audio: Audio,
    /// The theme's background music: found when the theme or its choices
    /// change, switched in Appearance.
    music_file: Option<PathBuf>,
    controllers: Controllers,
    repeat: Repeat,
    cover_box: [(u32, u32); 2],
    covers: CoverCache<'texture>,
    shots: CoverCache<'texture>,
    logos: CoverCache<'texture>,
    badges: CoverCache<'texture>,
    thumbs: CoverCache<'texture>,
    pictures: CoverCache<'texture>,
    app_covers: CoverCache<'texture>,
    app_shots: CoverCache<'texture>,
    preview: Preview<'texture>,
}

impl Frontend for Sdl<'_, '_, '_> {
    fn shell(&mut self) -> &mut Shell {
        &mut self.ui.shell
    }
    fn tick(&mut self) -> bool {
        self.ui.tick()
    }
    fn animating(&self) -> bool {
        self.ui.animating()
    }
    fn snap_animations(&mut self) {
        self.ui.snap_animations();
    }
    fn theme_dir(&self) -> Option<&Path> {
        self.ui.theme_dir.as_deref()
    }
    fn apply_look(
        &mut self,
        look: &Appearance,
        theme: &Theme,
        theme_dir: Option<PathBuf>,
        reload: bool,
    ) -> Result<(), String> {
        let (width, height) = self.size;
        self.ui.theme_dir = theme_dir;
        self.audio.set_sounds(theme_sounds(
            self.ui.theme_dir.as_deref(),
            theme,
            self.paths,
        ));
        self.music_file = theme_music(self.ui.theme_dir.as_deref(), theme);
        self.ui.text_scale = look.text_scale();
        self.ui.set_motion(look.animations);
        if reload {
            self.ui
                .configure(self.ttf, self.creator, theme, self.paths.root.as_deref())?;
        }
        // Another view may show covers at another size.
        if host::cover_size(theme, (width, height)) != self.cover_box {
            self.cover_box = host::cover_size(theme, (width, height));
            self.covers = CoverCache::new(
                self.creator,
                self.paths.cache.join("thumbs"),
                self.cover_box[0].0,
                self.cover_box[0].1,
            );
            self.app_covers = CoverCache::new(
                self.creator,
                self.paths.cache.join("thumbs/apps"),
                self.cover_box[1].0,
                self.cover_box[1].1,
            );
        }
        Ok(())
    }
    fn forget_art(&mut self, art: Forget) {
        match art {
            Forget::Covers => self.covers.clear(),
            Forget::Rescraped => {
                self.covers.clear();
                self.shots.clear();
                self.logos.clear();
            }
            Forget::Shots => self.shots.clear(),
        }
    }
    fn set_remap(&mut self, remap: Remap, face_letters: [char; 4]) {
        self.controllers.set_remap(remap);
        self.ui.face_letters = face_letters;
    }
    fn controller_configuration(&self) -> String {
        self.controllers.configuration()
    }
    fn holding(&self) -> bool {
        self.repeat.holding()
    }
    fn is_held(&self, button: Button) -> bool {
        self.repeat.is_held(button)
    }
    fn repeats(&self) -> u32 {
        self.repeat.repeats()
    }
    fn clear_repeat(&mut self) {
        self.repeat.clear();
    }
    fn sound(&mut self, cue: Sound) {
        self.audio.play(cue);
    }
    fn configure_sounds(&mut self, on: bool, volume: u8, music: bool) {
        self.audio.configure(on, volume);
        self.audio.set_music(self.music_file.clone(), music);
    }
    fn sound_focus(&mut self, system: Option<&str>, now: Instant) {
        self.audio.focus(system, now);
    }
    fn hold_music(&mut self, held: bool) {
        self.audio.hold_music(held);
    }
    fn poll_sounds(&mut self) {
        self.audio.poll();
    }
    fn wake_sounds(&mut self) {
        self.audio.wake();
    }
}

fn run(
    began: Instant,
    trace: StartupTrace,
    args: impl Iterator<Item = String>,
    #[cfg(test)] mut observe: impl FnMut(&App, &Library, Option<&Outcome>),
) -> Result<(), String> {
    let host::Options {
        windowed,
        window_size,
        roms_screen,
        script: script_source,
    } = match host::parse_args(args, "archr-launcher")? {
        Parsed::Run(options) => options,
        Parsed::Done => return Ok(()),
    };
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
            theme,
            (base, look),
            theme_path,
            catalog,
            library,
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
    ui.theme_dir = theme_path.clone();
    ui.default_theme_dir = Some(paths.at(archr_ui::DEFAULT_THEME_DIR));
    ui.text_scale = look.text_scale();
    ui.set_motion(look.animations);
    ui.start_opening();
    ui.configure_prepared(&creator, prepared, paths.root.as_deref())?;
    let startup = Startup {
        theme,
        base,
        theme_dir: theme_path,
        library,
        netplay: netplay_on,
        cheevos: cheevos_on,
        mangohud: mangohud_on,
        start,
    };
    let mut opening = host::open(&paths, began, startup, &mut ui.shell);
    ui.draw(&opening.app, &opening.library, &opening.theme, None)?;
    eprintln!(
        "archr-launcher: first frame {} ms ({} system rows)",
        began.elapsed().as_millis(),
        App::system_rows(&opening.library).len()
    );
    let (modules, startup_config) = opening.start(&paths, ui.shell.catalog.language());
    let (sounds_on, sounds_volume) = audio::saved(startup_config.as_ref());
    let mut audio = Audio::new(
        theme_sounds(ui.theme_dir.as_deref(), &opening.theme, &paths),
        sounds_on,
        sounds_volume,
    );
    audio.play(Sound::Boot);
    let music_file = theme_music(ui.theme_dir.as_deref(), &opening.theme);
    audio.set_music(
        music_file.clone(),
        audio::saved_music(startup_config.as_ref()),
    );
    let (width, height) = ui.canvas.output_size()?;
    let buttons = startup_config
        .as_ref()
        .and_then(|cfg| cfg.get_setting(Id::Buttons.key(), None, None))
        .unwrap_or_default();
    let mut host = Host::new(
        paths.clone(),
        opening,
        modules,
        startup_config,
        (width, height),
    );
    let theme = &host.theme;
    let cover_box = host::cover_size(theme, (width, height));
    let covers = CoverCache::new(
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
    let shots = CoverCache::new(&creator, paths.cache.join("thumbs"), shot_w, shot_h);
    let logos = CoverCache::new(&creator, paths.cache.join("thumbs"), logo_w, logo_h);
    // Achievement badges, at the list icon's size.
    // The launcher's own scale (render.rs): the 640x480 design fitted to the
    // screen, not the height alone, which oversizes them on a square one.
    let scale = (width as f32 / 640.).min(height as f32 / 480.);
    let side = (36. * scale).round().max(1.) as u32;
    let badges = CoverCache::new(&creator, paths.cache.join("thumbs"), side, side);
    // Saves and Screenshots: list and grid pictures, and the large one.
    let cell = |w: f32| (w * scale).round().max(1.) as u32;
    let thumbs = CoverCache::new(&creator, paths.cache.join("thumbs"), cell(138.), cell(104.));
    let pictures = CoverCache::new(&creator, paths.cache.join("thumbs"), width, height);
    // An app's pictures (API 4), from its own folder: the list's at the
    // size of its [app] art, the detail's at the screen shot box's.
    let app_covers = CoverCache::new(
        &creator,
        paths.cache.join("thumbs/apps"),
        cover_box[1].0,
        cover_box[1].1,
    );
    let app_shots = CoverCache::new(&creator, paths.cache.join("thumbs/apps"), shot_w, shot_h);
    let preview = Preview::new(&creator);
    let mut controllers = Controllers::new_traced(&ui.sdl, trace)?;
    controllers.set_remap(archr_ui::pad::Remap::saved(&buttons));
    ui.face_letters = archr_ui::pad::face_letters(&archr_ui::pad::bindings(&buttons));
    let mut events = ui.sdl.event_pump()?;
    let mut fe = Sdl {
        ui,
        ttf: &ttf,
        creator: &creator,
        paths: &paths,
        size: (width, height),
        audio,
        music_file,
        controllers,
        repeat: Repeat::default(),
        cover_box,
        covers,
        shots,
        logos,
        badges,
        thumbs,
        pictures,
        app_covers,
        app_shots,
        preview,
    };
    let mut blackbox = BlackBox::new(Instant::now());
    loop {
        // A successful power request owns the screen until the OS stops us.
        // Store is already flushed; no more input, scans, scripts or handoffs.
        if fe.ui.shell.transition.is_some() {
            match idle_wait(&mut events, 1000, INPUT_TICK) {
                Some(Event::Quit { .. }) => return Ok(()),
                Some(Event::Window {
                    win_event: WindowEvent::Exposed | WindowEvent::SizeChanged(..),
                    ..
                }) => fe.ui.draw(&host.app, &host.library, &host.theme, None)?,
                _ => {}
            }
            continue;
        }
        host.poll(&mut fe)?;
        let idle_pictures = host.idle_screen(&mut fe, script.is_some());
        let (selected, neighbours) = host::cover_paths(&host.app, &host.library);
        fe.covers.request(&neighbours);
        let (home_covers, home_pictures) = host.app.home_paths(&host.library);
        fe.covers.request(&home_covers);
        fe.pictures.request(&home_pictures);
        let (shot, logo) = host::details_art(&host.app, &host.library);
        fe.shots.request(shot.as_slice());
        fe.logos.request(logo.as_slice());
        fe.badges.request(&host::badge_paths(&host.app));
        let (small, large) = host.app.progress_paths();
        fe.thumbs.request(&small);
        fe.pictures.request(&large);
        if !idle_pictures.is_empty() {
            fe.pictures.request(&idle_pictures);
        }
        let (app_cover, app_near, app_shot) = host.app_screen(&fe.ui.shell, true);
        fe.app_covers.request(&app_near);
        fe.app_shots.request(app_shot.as_slice());
        host.dirty |= fe.covers.poll()
            | fe.shots.poll()
            | fe.logos.poll()
            | fe.badges.poll()
            | fe.thumbs.poll()
            | fe.pictures.poll()
            | fe.app_covers.poll()
            | fe.app_shots.poll();
        let settings = &host.settings;
        // Videos play on the screen in front, never under a menu, the
        // settings or an app, and only while the user keeps them on.
        let videos = !settings.active
            && fe.ui.shell.app.is_none()
            && fe.ui.shell.idle.is_none()
            && settings.state.value(Id::PreviewVideo) == "1";
        // A free screen's clip is the one its last frame asked for.
        let free = match host.app.screen {
            Screen::Systems | Screen::Games { .. } => true,
            Screen::Details { .. } => host.app.details_free(),
            _ => false,
        };
        let video = match &host.app.screen {
            Screen::Details { system, game } if videos && !free => {
                let path = host
                    .library
                    .games(system)
                    .get(*game)
                    .and_then(|g| g.video.clone());
                // The art box inside its 1px frame.
                let (w, h) = sized(host.theme.details_shot);
                path.map(|path| {
                    Want::details(
                        path,
                        (w.saturating_sub(2).max(1), h.saturating_sub(2).max(1)),
                    )
                })
            }
            _ if free => Want::scene(fe.ui.scene_clip.as_ref(), videos),
            _ => None,
        };
        host.dirty |= fe.preview.poll(video, Instant::now());
        if host.dirty {
            fe.ui.shell.moonlight = host.moonlight.active.then(|| host.moonlight.state.clone());
            let open = fe.ui.shell.app.is_some();
            let art = Art {
                cover: if open {
                    app_cover.as_ref().and_then(|path| fe.app_covers.get(path))
                } else {
                    selected.as_ref().and_then(|path| fe.covers.peek(path))
                },
                covers: Some(&fe.covers),
                shot: if open {
                    app_shot.as_ref().and_then(|path| fe.app_shots.get(path))
                } else {
                    shot.as_ref().and_then(|path| fe.shots.get(path))
                },
                logo: logo.as_ref().and_then(|path| fe.logos.get(path)),
                video: fe.preview.frame(),
                video_file: fe.preview.file(),
                badges: Some(&fe.badges),
                thumbs: Some(&fe.thumbs),
                picture: large.first().and_then(|path| fe.pictures.peek(path)),
                pictures: Some(&fe.pictures),
            };
            fe.ui.draw_with_settings(
                &host.app,
                &host.library,
                &host.theme,
                art,
                host.settings.active.then_some(&host.settings.state),
            )?;
            let app = &mut host.app;
            app.details_overflow = fe.ui.details_overflow;
            if let Some(screen) = fe
                .ui
                .shell
                .app
                .as_mut()
                .and_then(archr_ui::apps::Session::top_mut)
            {
                screen.overflow = fe.ui.details_overflow;
            }
            app.sheet_page = fe.ui.achievements_page;
            app.saves_page = fe.ui.saves_page;
            (app.shots_columns, app.shots_page) = fe.ui.shots_grid;
            app.shots_split = fe.ui.shots_split;
            host.dirty = false;
            // The frame just drawn may ask for another clip (a new item):
            // the old one stops now, and the new one's rest starts.
            if free {
                host.dirty |= fe.preview.poll(
                    Want::scene(fe.ui.scene_clip.as_ref(), videos),
                    Instant::now(),
                );
            }
        }
        #[cfg(test)]
        observe(&host.app, &host.library, host.deferred.as_ref());
        // The black box: what the launcher holds while its memory is high.
        let now = Instant::now();
        blackbox.place(now, host.place(&fe.ui.shell));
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
            let theme_name = fe.ui.theme_dir.as_deref().and_then(|d| d.file_name());
            let state = &host.settings.state;
            let app = &host.app;
            log::warn!(
                "blackbox{}: {} | {:?}{} theme {} view {} | covers {} shots {} logos {} badges {} thumbs {} pictures {} app {} {} copies {} asked {} | ui {} | video {} | library {} | modules {} items {} images {} | settings values {} store {} | last {}",
                if verdict == Verdict::Ended { " end" } else { "" },
                blackbox::head(mem, blackbox::heap_kib(), textures),
                app.screen,
                if host.settings.active {
                    format!(" settings {:?}", state.page())
                } else {
                    String::new()
                },
                theme_name.map_or(std::borrow::Cow::Borrowed("-"), |n| n.to_string_lossy()),
                host.theme.active_view,
                fe.covers.stats(),
                fe.shots.stats(),
                fe.logos.stats(),
                fe.badges.stats(),
                fe.thumbs.stats(),
                fe.pictures.stats(),
                fe.app_covers.stats(),
                fe.app_shots.stats(),
                host.app_copies(),
                host.app_asked(),
                fe.ui.cache_stats(),
                fe.preview.stats(),
                host.library.stats(),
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
            if let Some(step) = driver.poll(host.script_ready(&fe.ui.shell))? {
                match step {
                    script::Step::Button(b) => button = Some(b),
                    script::Step::Quit => close_requested = true,
                    script::Step::Snapshot => {
                        fe.ui.shell.screenshot = Some(
                            std::env::var_os("ARCHR_LAUNCHER_SCREENSHOT")
                                .map(PathBuf::from)
                                .ok_or("SNAPSHOT requires ARCHR_LAUNCHER_SCREENSHOT")?,
                        );
                        host.dirty = true;
                    }
                    script::Step::Wait => {}
                }
            }
        }
        let timeout = if button.is_some() || fe.ui.animating() {
            0
        } else {
            let now = Instant::now();
            fe.repeat
                .wait_ms(now)
                .min(fe.audio.wait_ms(now))
                .min(fe.preview.wait_ms(now))
                .min(host.wait_ms(now))
                // A text that slides or rolls (a theme's) moves again then.
                .min(fe.ui.wake_ms(now))
                .min(blackbox.wait_ms(now))
        };
        // A held button keeps SDL's own (1 ms) wait: its release and repeats
        // stay exactly as before. Otherwise the idle wait below.
        let event = if fe.repeat.holding() {
            events.wait_event_timeout(timeout)
        } else if fe.ui.shell.idle.is_some() {
            idle_wait(&mut events, timeout, IDLE_TICK)
        } else {
            idle_wait(&mut events, timeout, INPUT_TICK)
        };
        // A fresh press of any control or key, from the stream the pad is
        // read on (a pad's twin event is not a second press).
        let pressed = event.as_ref().is_some_and(|event| {
            matches!(event, Event::KeyDown { .. }) || fe.controllers.pressed(event).is_some()
        });
        if let Some(event) = event {
            let settings = &mut host.settings;
            match event {
                Event::Quit { .. } => close_requested = true,
                Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } if windowed => close_requested = true,
                Event::JoyDeviceAdded { .. } | Event::JoyDeviceRemoved { .. } => {
                    for name in fe.controllers.refresh() {
                        let title = fe.ui.shell.catalog.text("toast.controller");
                        let toast = Toast::new(Kind::Done, Category::Network, title).detail(name);
                        fe.ui.shell.toasts.push(toast, Instant::now());
                    }
                    fe.repeat.clear();
                }
                Event::Window {
                    win_event: WindowEvent::Exposed | WindowEvent::SizeChanged(..),
                    ..
                } => host.dirty = true,
                Event::Window {
                    win_event: WindowEvent::FocusLost,
                    ..
                } => fe.repeat.clear(),
                // The controller tester takes every control itself, the
                // launcher's actions and shortcuts none.
                _ if settings.active && settings.state.joypad_raw() => {
                    fe.repeat.clear();
                    if let Some(input) = fe.controllers.raw(&event) {
                        settings.pad(input);
                        host.dirty = true;
                    }
                }
                // An open "press a button" prompt takes the next press itself.
                _ if settings.active && settings.state.capturing() => {
                    if let Some(pad) = fe.controllers.pressed(&event) {
                        settings.capture(pad);
                        host.dirty = true;
                    }
                }
                _ => {
                    if let Some(mapped) = button_event(&event, &fe.controllers, &mut fe.repeat) {
                        button = Some(mapped);
                    }
                }
            }
        }
        if host.settings.active && host.settings.state.joypad_wants_device() {
            host.settings.state.joypad.device = Some(fe.controllers.builtin().unwrap_or_default());
            host.dirty = true;
        }
        host.after_input(pressed, &mut button, &mut fe);
        let close_requested = host.closing(close_requested, &mut button, &mut fe);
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
        let mut outcome = None;
        if close_requested {
            host.deferred = None;
            fe.repeat.clear();
        } else if let Some(button) = button.or_else(|| {
            if fe.repeat.holding() && queued(&mut events) {
                None
            } else {
                fe.repeat.poll(Instant::now())
            }
        }) {
            blackbox.recent.push(Instant::now(), Note::Press(button));
            outcome = host.press(button, &mut fe)?;
        }
        let outcome = host.settle(close_requested, outcome);
        if close_requested || outcome.is_some() {
            if let Some(outcome) = &outcome {
                arm_terminal_snapshot(&mut fe.ui, &mut script, outcome)?;
            }
            // No preview outlives the launcher's screen, nor an app.
            let terminal = close_requested || outcome.as_ref().is_some_and(host::is_terminal);
            if terminal {
                fe.preview.stop();
            }
            let handoff = host.before_handoff(outcome.as_ref(), terminal, &mut fe.ui.shell);
            let configuration = fe.controllers.configuration();
            if transition::apply(
                &mut fe.ui,
                &mut fe.audio,
                &host.app,
                &mut host.library,
                &host.theme,
                outcome,
                &configuration,
                selected.as_ref().and_then(|path| fe.covers.get(path)),
            )? {
                return Ok(());
            }
            host.after_handoff(handoff, &mut fe);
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

fn arm_terminal_snapshot(
    ui: &mut Ui<'_, '_>,
    script: &mut Option<script::Script>,
    outcome: &Outcome,
) -> Result<(), String> {
    if host::is_terminal(outcome)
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

/// Longest nap between input checks while idle: one frame.
const INPUT_TICK: Duration = Duration::from_millis(16);
/// The same under the idle screen, which only a press ends: a tenth of a
/// second, for six times fewer wake-ups.
const IDLE_TICK: Duration = Duration::from_millis(100);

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
