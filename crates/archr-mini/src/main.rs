//! archr-launcher-mini: the Clássico. The loop is the full launcher's
//! (`archr_launcher::host`); this draws it in four tones into a `wl_shm`
//! window and reads the pads from evdev.
//!
//! `--headless WIDTHxHEIGHT` draws nowhere (no Wayland): with `--windowed
//! --script …` and `ARCHR_LAUNCHER_SCREENSHOT`, a PC test drives it and
//! takes its screens as PNGs, as the full launcher's script does.
use archr_config::SystemCfg;
use archr_launcher::{
    host::{self, Host, Parsed, PowerEnv, Startup, APP_ID, CURRENT_GAME},
    library::Library,
    paths::Paths,
    resume,
    script::{Script, Step},
    state::{Button, Outcome, Screen, SessionAction},
};
use archr_mini::{
    front::Mini,
    grid::Grid,
    model::{self, Look},
    out::{write_png, Out},
    pad::{keyboard_pad, Pads, Repeat, Source},
    palette::{self, Palette},
    views,
};
use archr_ui::{i18n::I18n, pad::Remap, settings::Id, shell::Shell, status::Status, Theme};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// How often the pads are looked for again (one plugged later).
const PAD_SCAN: Duration = Duration::from_secs(5);

fn main() {
    small_heap();
    host::init_logging("archr-launcher-mini");
    if let Err(error) = run(std::env::args().skip(1).collect()) {
        eprintln!("archr-launcher-mini: {error}");
        std::process::exit(1);
    }
}

/// One malloc arena, trimmed at 128 KiB, set before any thread starts:
/// each thread (the scan, the worker, the sounds) otherwise got an arena of
/// its own and kept what it freed, about 4 MB of the 16 MB budget once a
/// list, Settings or the search had been opened (mini-mem.sh on the .22).
fn small_heap() {
    // SAFETY: mallopt only sets allocator parameters; called first in main.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 128 * 1024);
    }
}

/// `--headless WxH` out of the arguments the host reads.
fn headless(args: &mut Vec<String>) -> Result<Option<(u32, u32)>, String> {
    let Some(at) = args.iter().position(|a| a == "--headless") else {
        return Ok(None);
    };
    args.remove(at);
    let size = if at < args.len() {
        args.remove(at)
    } else {
        String::new()
    };
    size.split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .filter(|&(w, h): &(u32, u32)| (240..=4096).contains(&w) && (160..=4096).contains(&h))
        .map(Some)
        .ok_or_else(|| format!("--headless {size}: expected e.g. 640x480"))
}

/// Where a script's SNAPSHOT goes; `%n` in the name counts the snapshots
/// (1, 2, …), so one run can keep several screens.
fn screenshot_path() -> Result<PathBuf, String> {
    static TAKEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::var("ARCHR_LAUNCHER_SCREENSHOT")
        .map_err(|_| "SNAPSHOT requires ARCHR_LAUNCHER_SCREENSHOT".to_owned())?;
    let n = TAKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    Ok(PathBuf::from(path.replace("%n", &n.to_string())))
}

/// Draws the screen, shows it and writes the snapshot a script asked for.
fn show(
    out: &mut Out,
    grid: &mut Grid,
    look: &Look,
    host: &mut Host,
    fe: &mut Mini,
) -> Result<(), String> {
    // Moonlight's screen, as the full launcher hands it to its painter.
    fe.shell.moonlight = host.moonlight.active.then(|| host.moonlight.state.clone());
    let settings = host.settings.active.then_some(&host.settings.state);
    let back = model::draw(
        grid,
        look,
        &host.app,
        &host.library,
        &fe.shell,
        settings,
        fe.focus,
        host::unix_millis() / 1000,
    );
    if let Some(overflow) = back.app_overflow {
        if let Some(screen) = fe
            .shell
            .app
            .as_mut()
            .and_then(archr_ui::apps::Session::top_mut)
        {
            screen.overflow = overflow;
        }
    }
    if let Some(overflow) = back.details_overflow {
        host.app.details_overflow = overflow;
    }
    if let Some(page) = back.saves_page {
        host.app.saves_page = page;
    }
    out.present(grid, &look.palette)?;
    // With ARCHR_FRAME_STATS: one line a frame drawn (tests count them).
    static STATS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *STATS.get_or_init(|| std::env::var_os("ARCHR_FRAME_STATS").is_some()) {
        eprintln!(
            "archr-launcher-mini: frame toasts={}",
            fe.shell.toasts.shown().len()
        );
    }
    if let Some(path) = fe.shell.screenshot.take() {
        write_png(&path, grid, &look.palette, out.size())?;
    }
    Ok(())
}

/// archr-osd draws over the Clássico in its four tones: the palette, square
/// corners (the full launcher publishes its theme's look the same way).
fn publish_osd(paths: &Paths, look: &Look) {
    let mut theme = Theme::builtin();
    let [t0, t1, t2, t3] = look
        .palette
        .0
        .map(|[r, g, b]| archr_ui::Rgba { r, g, b, a: 255 });
    theme.surface = t0;
    theme.border = t3;
    theme.badge = t1;
    theme.text = t3;
    theme.text_secondary = t2;
    theme.muted = t2;
    theme.highlight_bg = t3;
    theme.success = t3;
    theme.warning = t3;
    theme.danger = t3;
    theme.scrim = archr_ui::Rgba { a: 0xA6, ..t0 };
    theme.screens.osd.radius = Some(0.);
    archr_launcher::appearance::publish_osd_theme(paths, &theme);
}

/// The shelf moves by rows and columns; the list by rows.
fn shelf_grid(host: &mut Host, look: &Look, grid: &Grid) {
    let columns = if grid.wide() {
        model::SHELF_COLUMNS.0
    } else {
        model::SHELF_COLUMNS.1
    };
    // The carousel: one game a row, so ◀ ▶ step one by one too.
    let columns = if look.games_carousel {
        Some(1)
    } else {
        look.shelf.then_some(columns)
    };
    host.app.set_games_grid(columns);
}

/// The systems carousel moves with ◀ ▶ (the list's ↑ ↓).
fn carousel_step(host: &Host, fe: &Mini, look: &Look, button: Button) -> Button {
    let on = look.systems_carousel
        && host.app.screen == Screen::Systems
        && !host.settings.active
        && fe.shell.app.is_none()
        && fe.shell.lobby.is_none()
        && !host.moonlight.active;
    match button {
        Button::Left if on => Button::Up,
        Button::Right if on => Button::Down,
        _ => button,
    }
}

/// The Continuar row above the systems: the Clássico's own, so the press
/// is taken here. Returns true when it took `button`.
fn continue_row(
    host: &mut Host,
    fe: &mut Mini,
    button: Button,
    outcome: &mut Option<Outcome>,
) -> bool {
    let shown = host.app.screen == Screen::Systems
        && !host.settings.active
        && fe.shell.app.is_none()
        && fe.shell.lobby.is_none()
        && !host.moonlight.active
        && !host.app.recent.is_empty();
    if !shown {
        fe.focus.on_continue = false;
        return false;
    }
    if fe.focus.on_continue {
        match button {
            Button::Down => fe.focus.on_continue = false,
            Button::Up => {}
            Button::A => {
                let recent = host.app.recent[0].clone();
                *outcome = host.continue_recent(&recent);
            }
            _ => return false,
        }
    } else if host.app.cursor == 0 && button == Button::Up {
        fe.focus.on_continue = true;
    } else {
        return false;
    }
    host.dirty = true;
    true
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    let began = Instant::now();
    let headless = headless(&mut args)?;
    let options = match host::parse_args(args.into_iter(), "archr-launcher-mini")? {
        Parsed::Done => return Ok(()),
        Parsed::Run(options) => options,
    };
    let mut script = options.script.as_deref().map(Script::parse).transpose()?;
    let paths = Paths::new(std::env::var_os("ARCHR_LAUNCHER_ROOT").map(PathBuf::from));
    let config = SystemCfg::load(&paths.config).ok();
    // The launcher has the screen again: no game is running.
    let _ = std::fs::remove_file(paths.at(CURRENT_GAME));
    let setting = |key: &str| {
        config
            .as_ref()
            .and_then(|cfg| cfg.get_setting(key, None, None))
    };
    let language = config
        .as_ref()
        .and_then(|cfg| cfg.get_local("system", None, "language"));
    let catalog = I18n::load(
        &paths.at("/usr/share/archr-launcher/locales"),
        language.as_deref(),
        std::env::var("LANG").ok().as_deref(),
    );
    let mut large = setting("launcher.mini.large_text").is_some_and(|v| v == "1");
    // ARCHR_MINI_GAMES_VIEW and ARCHR_MINI_SYSTEMS_VIEW override the saved
    // choices (scripted runs).
    let forced_view = std::env::var("ARCHR_MINI_GAMES_VIEW").ok();
    let forced_systems = std::env::var("ARCHR_MINI_SYSTEMS_VIEW").ok();
    let games_view = forced_view.clone().or_else(|| setting(model::GAMES_VIEW));
    let systems_view = forced_systems
        .clone()
        .or_else(|| setting(model::SYSTEMS_VIEW));
    let mut look = Look {
        palette: Palette::named(&setting(palette::KEY).unwrap_or_default()),
        shelf: games_view.as_deref() == Some("shelf"),
        games_carousel: games_view.as_deref() == Some("carousel"),
        systems_carousel: systems_view.as_deref() == Some("carousel"),
    };

    // A scripted run on a PC never powers anything off: no programs.
    let power = match headless {
        Some(_) => PowerEnv {
            systemctl: Default::default(),
            functions: Default::default(),
            fake_suspend: Default::default(),
        },
        None => PowerEnv::system(&paths),
    };
    let mut out = match headless {
        Some(size) => Out::Headless(size),
        None => Out::wayland(APP_ID)?,
    };
    let (width, height) = out.size();
    let mut grid = Grid::new(width, height, large);
    let mut shell = Shell {
        catalog,
        ..Shell::default()
    };
    views::first_frame(
        &mut grid,
        "ArcherOS",
        &shell.catalog.text("mini.name"),
        &shell.catalog.text("mini.loading"),
        40,
    );
    out.present(&grid, &look.palette)?;
    eprintln!(
        "archr-launcher-mini: first frame {} ms",
        began.elapsed().as_millis()
    );

    let library = Library::initial(paths.clone());
    let base = Theme::builtin().fitted(width, height);
    let startup = Startup {
        theme: base.clone(),
        base,
        theme_dir: None,
        library,
        netplay: setting("netplay").is_some_and(|v| v == "1"),
        cheevos: setting(Id::Cheevos.key()).is_some_and(|v| v == "1")
            && setting(archr_launcher::settings::CHEEVOS_TOKEN).is_some(),
        mangohud: archr_launcher::settings::mangohud_supported(&paths),
        start: resume::start(&paths, config.as_ref()),
    };
    shell.status = Some(Status::new(paths.root.as_deref(), Instant::now()));
    let mut opening = host::open(&paths, began, startup, &mut shell);
    let (modules, startup_config) = opening.start(&paths, shell.catalog.language());
    // The full launcher failed 3 times: the Clássico says why it opened.
    let fallback = opening.fallback.map(|classic_failed| !classic_failed);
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
    if let Some(status) = shell.status.as_mut() {
        status.start();
    }
    host.want_recent = true;
    // No time bars on the cards: drawn again only when they change.
    host.toast_bars = false;
    // A scripted run may test the idle screen: ARCHR_MINI_IDLE_AFTER_MS is
    // its wait (Battery and power's are whole minutes).
    let idle_after = std::env::var("ARCHR_MINI_IDLE_AFTER_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(std::time::Duration::from_millis);
    let idle_in_script = idle_after.is_some();
    host.idle_after = idle_after;
    host.app.classic = true;
    host.settings.state.minimal = true;
    shelf_grid(&mut host, &look, &grid);
    let mut fe = Mini {
        beeper: archr_mini::sound::Beeper {
            on: setting("launcher.mini.sounds").is_none_or(|v| v == "1") && headless.is_none(),
            volume: 60,
        },
        shell,
        focus: archr_mini::model::Focus {
            fallback,
            ..Default::default()
        },
        remap: Remap::saved(&buttons),
        repeat: Repeat::default(),
        pads: if headless.is_some() {
            Pads::default()
        } else {
            Pads::open()
        },
    };
    eprintln!(
        "archr-launcher-mini: controllers{}",
        fe.pads.configuration().trim_end()
    );
    host.dirty = true;
    let mut queued: Vec<Button> = Vec::new();
    let mut scanned = Instant::now();
    let mut fds: Vec<libc::pollfd> = Vec::new();
    let mut raw = Vec::new();
    // The battery as last seen, for the low battery question.
    let mut battery_was: Option<u8> = None;
    publish_osd(&paths, &look);
    loop {
        // A power request owns the screen until the system stops us.
        if fe.shell.transition.is_some() {
            out.wait(&mut fds, &fe.pads, 1000)?;
            if out.closed() {
                return Ok(());
            }
            continue;
        }
        host.poll(&mut fe)?;
        // Low battery (Power › Low): asked once on the way down, not
        // while it charges.
        if let Some(battery) = fe.shell.status.as_ref().and_then(|s| s.battery) {
            let low: u8 = host
                .settings
                .state
                .value(Id::BatteryLow)
                .parse()
                .unwrap_or(0);
            let above = battery_was.is_none_or(|was| was > low);
            if !battery.charging && low > 0 && battery.percent <= low && above {
                fe.focus.battery_low = Some(battery.percent);
                host.dirty = true;
            }
            battery_was = Some(battery.percent);
        }
        // Sistema › Clássico, applied as soon as it is saved.
        if !host.settings.state.loading {
            let state = &host.settings.state;
            fe.beeper.on = state.value(Id::ClassicSounds) == "1" && headless.is_none();
            let palette = Palette::named(state.value(Id::ClassicPalette));
            let games = forced_view
                .as_deref()
                .unwrap_or(state.value(Id::ClassicGamesView));
            let (shelf, games_carousel) = (games == "shelf", games == "carousel");
            let systems_carousel = forced_systems
                .as_deref()
                .unwrap_or(state.value(Id::ClassicSystemsView))
                == "carousel";
            let big = state.value(Id::ClassicLargeText) == "1";
            if palette != look.palette
                || shelf != look.shelf
                || games_carousel != look.games_carousel
                || systems_carousel != look.systems_carousel
                || big != large
            {
                look.palette = palette;
                look.shelf = shelf;
                look.games_carousel = games_carousel;
                look.systems_carousel = systems_carousel;
                if big != large {
                    large = big;
                    let (w, h) = out.size();
                    grid = Grid::new(w, h, large);
                }
                shelf_grid(&mut host, &look, &grid);
                publish_osd(&paths, &look);
                host.dirty = true;
            }
        }
        host.idle_screen(&mut fe, script.is_some() && !idle_in_script);
        let _ = host.app_screen(&fe.shell, false);
        if out.take_configured() {
            let (w, h) = out.size();
            grid = Grid::new(w, h, large);
            shelf_grid(&mut host, &look, &grid);
            host.dirty = true;
        }
        // Timed cards leave on their own, input or not (the full launcher
        // ticks them as it draws; the Clássico draws only on change).
        if fe.shell.toasts.tick(Instant::now()) {
            host.dirty = true;
        }
        if host.dirty {
            show(&mut out, &mut grid, &look, &mut host, &mut fe)?;
            host.dirty = false;
        }
        let mut close = out.closed();
        if let Some(driver) = &mut script {
            match driver.poll(host.script_ready(&fe.shell))? {
                Some(Step::Button(b)) => queued.push(b),
                Some(Step::Quit) => close = true,
                Some(Step::Snapshot) => {
                    fe.shell.screenshot = Some(screenshot_path()?);
                    host.dirty = true;
                }
                Some(Step::Wait) | None => {}
            }
        }
        let now = Instant::now();
        // Wake when the next card leaves, never later.
        let card = fe.shell.toasts.next_change().map_or(u32::MAX, |at| {
            at.saturating_duration_since(now).as_millis() as u32 + 1
        });
        let timeout = if queued.is_empty() && !host.dirty {
            host.wait_ms(now)
                .min(fe.repeat.wait_ms(now))
                .min(card)
                .min(100)
        } else {
            0
        };
        out.wait(&mut fds, &fe.pads, timeout)?;
        let mut pressed = false;
        let Mini {
            remap,
            repeat,
            pads,
            ..
        } = &mut fe;
        // The controller tester and a "press a button" prompt take every
        // control themselves, the launcher's actions none.
        let tester = host.settings.active && host.settings.state.joypad_raw();
        let capturing = host.settings.active && host.settings.state.capturing();
        if tester || capturing {
            raw.clear();
            pads.read_raw(&mut raw);
            repeat.clear();
            for input in raw.drain(..) {
                if tester {
                    host.settings.pad(input);
                } else if let archr_ui::settings::joypad::Input::Button(pad, true) = input {
                    host.settings.capture(pad);
                }
                host.dirty = true;
            }
        } else {
            pads.read(remap, repeat, &mut queued, &mut pressed);
        }
        if host.settings.active && host.settings.state.joypad_wants_device() {
            host.settings.state.joypad.device = Some(pads.builtin().unwrap_or_default());
            host.dirty = true;
        }
        let now = Instant::now();
        for (key, down) in out.take_keys() {
            if key == u32::MAX {
                repeat.clear();
                continue;
            }
            let Some(pad) = keyboard_pad(key) else {
                continue;
            };
            pressed |= down;
            let button = down.then(|| remap.button(pad)).flatten();
            queued.extend(repeat.event(Source::Key(key), button, now));
        }
        if headless.is_none() && scanned.elapsed() >= PAD_SCAN {
            scanned = Instant::now();
            pads.scan();
        }
        let mut button = if queued.is_empty() {
            None
        } else {
            Some(queued.remove(0))
        };
        if button.is_none() {
            button = repeat.poll(Instant::now());
        }
        if (fe.focus.battery_low.is_some() || fe.focus.fallback.is_some())
            && (pressed || button.is_some())
        {
            fe.focus.battery_low = None;
            fe.focus.fallback = None;
            button = None;
            host.dirty = true;
        }
        host.after_input(pressed, &mut button, &mut fe);
        let close = host.closing(close || out.closed(), &mut button, &mut fe);
        let mut outcome = None;
        if close {
            host.deferred = None;
            fe.repeat.clear();
        } else if let Some(button) = button {
            let button = carousel_step(&host, &fe, &look, button);
            if !continue_row(&mut host, &mut fe, button, &mut outcome) {
                outcome = host.press(button, &mut fe)?;
            }
        }
        let outcome = host.settle(close, outcome);
        if close || outcome.is_some() {
            let terminal = close || outcome.as_ref().is_some_and(host::is_terminal);
            if terminal && script.as_mut().is_some_and(Script::take_terminal_snapshot) {
                fe.shell.screenshot = Some(screenshot_path()?);
            }
            let handoff = host.before_handoff(outcome.as_ref(), terminal, &mut fe.shell);
            if transition(
                &mut host, &mut fe, &mut grid, &mut out, &look, outcome, &power,
            )? {
                return Ok(());
            }
            host.after_handoff(handoff, &mut fe);
        }
    }
}

/// The hand-off of `outcome` (None: closing): its notice drawn first, then
/// the durable work. Ok(true) ends the Clássico.
fn transition(
    host: &mut Host,
    fe: &mut Mini,
    grid: &mut Grid,
    out: &mut Out,
    look: &Look,
    outcome: Option<Outcome>,
    programs: &PowerEnv,
) -> Result<bool, String> {
    fe.shell.transition = host::message(outcome.as_ref(), &host.library, &fe.shell.catalog);
    if fe.shell.transition.is_some() {
        show(out, grid, look, host, fe)?;
    }
    let power = matches!(
        outcome,
        Some(Outcome::Action(
            SessionAction::Shutdown | SessionAction::Reboot
        ))
    );
    let configuration = fe.pads.configuration();
    let result = host::hand_off(&mut host.library, outcome, &configuration, programs);
    if !power || result.is_err() {
        fe.shell.transition = None;
    }
    match result {
        Ok(exit) => Ok(exit),
        Err(error) => {
            log::warn!("Operation failed: {error}");
            fe.shell.banner = Some(host::failure_text(&error, &fe.shell.catalog));
            host.dirty = true;
            Ok(false)
        }
    }
}
