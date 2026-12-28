//! archr-launcher-mini: the Clássico. The loop is the full launcher's
//! (`archr_launcher::host`); this draws it in four tones into a `wl_shm`
//! window and reads the pads from evdev.
use archr_config::SystemCfg;
use archr_launcher::{
    host::{self, Host, Parsed, PowerEnv, Startup, APP_ID, CURRENT_GAME},
    library::Library,
    paths::Paths,
    resume,
    state::{Outcome, SessionAction},
};
use archr_mini::{
    front::Mini,
    grid::Grid,
    model,
    pad::{keyboard_pad, Pads, Repeat, Source},
    palette::{self, Palette},
    views,
    wl::Wl,
};
use archr_ui::{i18n::I18n, pad::Remap, settings::Id, shell::Shell, status::Status, Theme};
use smithay_client_toolkit::reexports::client::{backend::WaylandError, EventQueue};
use std::{
    os::fd::AsRawFd,
    path::PathBuf,
    time::{Duration, Instant},
};

/// How often the pads are looked for again (one plugged later).
const PAD_SCAN: Duration = Duration::from_secs(5);

fn main() {
    host::init_logging("archr-launcher-mini");
    if let Err(error) = run(std::env::args().skip(1)) {
        eprintln!("archr-launcher-mini: {error}");
        std::process::exit(1);
    }
}

fn run(args: impl Iterator<Item = String>) -> Result<(), String> {
    let began = Instant::now();
    if let Parsed::Done = host::parse_args(args, "archr-launcher-mini")? {
        return Ok(());
    }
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
    let palette = Palette::named(&setting(palette::KEY).unwrap_or_default());
    let large = setting("launcher.mini.large_text").is_some_and(|v| v == "1");

    let (mut wl, mut queue) = Wl::connect(APP_ID)?;
    while !wl.configured {
        queue
            .blocking_dispatch(&mut wl)
            .map_err(|e| e.to_string())?;
    }
    wl.configured = false;
    let (width, height) = wl.size;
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
    wl.present(&grid, &palette)?;
    queue.flush().map_err(|e| e.to_string())?;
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
    let mut fe = Mini {
        shell,
        remap: Remap::saved(&buttons),
        repeat: Repeat::default(),
        pads: Pads::open(),
    };
    eprintln!(
        "archr-launcher-mini: controllers{}",
        fe.pads.configuration().trim_end()
    );
    host.dirty = true;
    let mut queued: Vec<archr_ui::state::Button> = Vec::new();
    let mut scanned = Instant::now();
    let mut fds: Vec<libc::pollfd> = Vec::new();
    loop {
        // A power request owns the screen until the system stops us.
        if fe.shell.transition.is_some() {
            wait(&mut wl, &mut queue, &mut fds, &fe.pads, 1000)?;
            if wl.closed {
                return Ok(());
            }
            continue;
        }
        host.poll(&mut fe)?;
        host.idle_screen(&mut fe, false);
        let _ = host.app_screen(&fe.shell, false);
        if wl.configured {
            wl.configured = false;
            grid = Grid::new(wl.size.0, wl.size.1, large);
            host.dirty = true;
        }
        if host.dirty {
            model::draw(
                &mut grid,
                &host.app,
                &host.library,
                &fe.shell,
                host.settings.active,
            );
            wl.present(&grid, &palette)?;
            host.dirty = false;
        }
        let now = Instant::now();
        let timeout = if queued.is_empty() {
            host.wait_ms(now).min(fe.repeat.wait_ms(now)).min(100)
        } else {
            0
        };
        wait(&mut wl, &mut queue, &mut fds, &fe.pads, timeout)?;
        let mut pressed = false;
        let Mini {
            remap,
            repeat,
            pads,
            ..
        } = &mut fe;
        pads.read(remap, repeat, &mut queued, &mut pressed);
        let now = Instant::now();
        for (key, down) in std::mem::take(&mut wl.keys) {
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
        if scanned.elapsed() >= PAD_SCAN {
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
        host.after_input(pressed, &mut button, &mut fe);
        let close = host.closing(wl.closed, &mut button, &mut fe);
        let mut outcome = None;
        if close {
            host.deferred = None;
            fe.repeat.clear();
        } else if let Some(button) = button {
            outcome = host.press(button, &mut fe)?;
        }
        let outcome = host.settle(close, outcome);
        if close || outcome.is_some() {
            let terminal = close || outcome.as_ref().is_some_and(host::is_terminal);
            let handoff = host.before_handoff(outcome.as_ref(), terminal, &mut fe.shell);
            if transition(
                &mut host, &mut fe, &mut grid, &mut wl, &mut queue, &palette, outcome,
            )? {
                return Ok(());
            }
            host.after_handoff(handoff, &mut fe);
        }
    }
}

/// Waits up to `timeout` ms for Wayland or a pad, then reads what came.
fn wait(
    wl: &mut Wl,
    queue: &mut EventQueue<Wl>,
    fds: &mut Vec<libc::pollfd>,
    pads: &Pads,
    timeout: u32,
) -> Result<(), String> {
    queue.dispatch_pending(wl).map_err(|e| e.to_string())?;
    queue.flush().map_err(|e| e.to_string())?;
    let Some(guard) = queue.prepare_read() else {
        return queue
            .dispatch_pending(wl)
            .map(drop)
            .map_err(|e| e.to_string());
    };
    fds.clear();
    fds.extend(
        std::iter::once(guard.connection_fd().as_raw_fd())
            .chain(pads.fds())
            .map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            }),
    );
    // SAFETY: valid pollfd entries whose descriptors outlive the call.
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout as i32) };
    if ready > 0 && fds[0].revents != 0 {
        if let Err(e) = guard.read() {
            if !matches!(&e, WaylandError::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock) {
                return Err(format!("wayland: {e}"));
            }
        }
    } else {
        drop(guard);
    }
    queue
        .dispatch_pending(wl)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The hand-off of `outcome` (None: closing): its notice drawn first, then
/// the durable work. Ok(true) ends the Clássico.
fn transition(
    host: &mut Host,
    fe: &mut Mini,
    grid: &mut Grid,
    wl: &mut Wl,
    queue: &mut EventQueue<Wl>,
    palette: &Palette,
    outcome: Option<Outcome>,
) -> Result<bool, String> {
    fe.shell.transition = host::message(outcome.as_ref(), &host.library, &fe.shell.catalog);
    if fe.shell.transition.is_some() {
        model::draw(grid, &host.app, &host.library, &fe.shell, false);
        wl.present(grid, palette)?;
        queue.flush().map_err(|e| e.to_string())?;
    }
    let power = matches!(
        outcome,
        Some(Outcome::Action(
            SessionAction::Shutdown | SessionAction::Reboot
        ))
    );
    let configuration = fe.pads.configuration();
    let result = host::hand_off(
        &mut host.library,
        outcome,
        &configuration,
        &PowerEnv::system(&host.paths),
    );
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
