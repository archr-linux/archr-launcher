//! The app: the context every screen sees, the frame it draws on, the
//! loop and the off-screen captures (`--capture`, tests/captures.rs).
use crate::art::RemoteArt;
use crate::daemon::DaemonLink;
use crate::iptv::epg::Guide;
use crate::iptv::favorites::{self as iptv_favorites, IptvFavorites};
use crate::iptv::Channel;
use crate::layout::{metrics, Metrics};
use crate::library::covers::CoverCache;
use crate::library::favorites::{Favorites, FAVORITES_PATH};
use crate::library::LibraryHandle;
use crate::nav::{Nav, ScreenId, Stack};
use crate::net::{Net, CACHE_BUDGET, CACHE_PATH};
use crate::prefs::{Prefs, PREFS_PATH};
use crate::radio::favorites::{self as radio_favorites, RadioFavorites};
use crate::radio::RadioTab;
use crate::screens::home::Moment;
use crate::screens::iptv::{IptvRequest, IptvTab};
use crate::screens::{self, Open};
use crate::settings::{Settings, BRIGHTNESS_MIN, SETTINGS_PATH};
use crate::weather::{Forecast, WeatherStore, WEATHER_PATH};
use archr_config::SystemCfg;
use archr_player_proto::Snapshot;
use archr_scraper::Curl;
use archr_ui::appearance::Appearance;
use archr_ui::i18n::I18n;
use archr_ui::kit::{
    font_paths, Align, Geometry, Glyph, PreparedText, Rgba, Style, TextCache, Theme,
};
use archr_ui::settings::Id;
use archr_ui::sounds::Sounds;
use archr_ui::status::{Battery, Radio, Status};
use sdl2::event::Event;
use sdl2::rect::Rect;
use sdl2::render::Canvas;
use sdl2::video::Window;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// Wayland app_id (the compositor's rules and archr-osd match it).
pub const APP_ID: &str = "archr-player";
const SYSTEM_CFG: &str = "/storage/.config/system/configs/system.cfg";
const LOCALES: &str = "/usr/share/archr-launcher/locales";
const USER_THEMES: &str = "/storage/.config/archr-launcher/themes";
const SYSTEM_THEMES: &str = "/usr/share/archr-launcher/themes";
/// Input is looked at once a frame while idle (the launcher's idle_wait).
const INPUT_TICK: Duration = Duration::from_millis(16);
/// How long a toast stays.
pub const TOAST: Duration = Duration::from_millis(2500);

/// A short message over the screen (`.toast` of the mock-ups).
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub until: Instant,
}

/// One job for the tools thread: read a level first (into `into`, when it
/// prints one), then run `commands` in order.
struct ToolJob {
    read: Option<(Vec<String>, Arc<AtomicU8>)>,
    commands: Vec<Vec<String>>,
    /// Last, `archr-levels brightness <level>` with the level as it is
    /// when the job runs (a read queued before it has landed by then).
    restore: Option<Arc<AtomicU8>>,
}

/// The backlight tool (`archr-levels brightness [N]`).
pub const LEVELS: &str = "archr-levels";
/// At most this long, when the app ends, for the tools still queued (the
/// pocket's level set back among them).
const TOOLS_FLUSH: Duration = Duration::from_secs(2);

/// System tools the player runs (the brightness of `archr-levels`, the
/// pill of `archr-osd`): one thread runs them in the order asked, so a
/// level set after another lands last; or, for tests and captures, they
/// are only kept ([`Tools::ran`]).
///
/// It also keeps the pocket mode's guard ("Apagar tela", F079): while the
/// backlight is down, dropping the tools (the app closing, SIGTERM and
/// SIGINT through SDL's Quit, a panic unwinding) sets the level back and
/// waits for it; the daemon covers a death that runs nothing (SIGKILL,
/// abort), see [`Tools::pocket_level`].
pub struct Tools {
    log: Option<Vec<Vec<String>>>,
    tx: Option<std::sync::mpsc::Sender<ToolJob>>,
    /// Told when the tools thread has run everything and ended.
    done: Option<std::sync::mpsc::Receiver<()>>,
    /// The PATH the tools run with (tests); the app's own otherwise.
    path: Option<std::ffi::OsString>,
    /// The pocket mode is on: the level to set back (read before turning
    /// it down; the level shown until the read lands).
    pocket: Option<Arc<AtomicU8>>,
}

impl Tools {
    /// Runs them (the app).
    pub fn spawn() -> Self {
        Tools {
            log: None,
            tx: None,
            done: None,
            path: None,
            pocket: None,
        }
    }

    /// Runs them with `path` as their PATH (tests with fake tools).
    pub fn spawn_with_path(path: &Path) -> Self {
        let mut tools = Self::spawn();
        tools.path = Some(path.as_os_str().to_owned());
        tools
    }

    /// Keeps them (tests, captures).
    pub fn recording() -> Self {
        let mut tools = Self::spawn();
        tools.log = Some(Vec::new());
        tools
    }

    /// What a recording runner was asked to run, in order.
    pub fn ran(&self) -> &[Vec<String>] {
        self.log.as_deref().unwrap_or(&[])
    }

    /// Runs `commands` one after the other, after the jobs before.
    pub fn run(&mut self, commands: &[&[&str]]) {
        self.job(None, commands);
    }

    /// Reads the level `read` prints (0-100, its first word) into `into`,
    /// then runs `commands`. A recording runner leaves `into` alone.
    pub fn read_then(&mut self, read: &[&str], into: &Arc<AtomicU8>, commands: &[&[&str]]) {
        self.job(Some((read, into)), commands);
    }

    /// Pocket mode on: reads the backlight level (`shown` until it is
    /// read), then turns it to its lowest. Again while on does nothing.
    pub fn pocket_on(&mut self, shown: u8) {
        if self.pocket.is_some() {
            return;
        }
        let before = Arc::new(AtomicU8::new(shown));
        self.read_then(
            &[LEVELS, "brightness"],
            &before,
            &[&[LEVELS, "brightness", "0"]],
        );
        self.pocket = Some(before);
    }

    /// Pocket mode off: the level read before goes back (after the jobs
    /// queued, so it lands after the dimming).
    pub fn pocket_off(&mut self) {
        let Some(before) = self.pocket.take() else {
            return;
        };
        if let Some(log) = self.log.as_mut() {
            log.push(restore_command(&before));
            return;
        }
        self.send(ToolJob {
            read: None,
            commands: Vec::new(),
            restore: Some(before),
        });
    }

    /// The level to set back while the pocket mode is on (what the app
    /// arms the daemon with, again on every reconnect).
    pub fn pocket_level(&self) -> Option<u8> {
        self.pocket
            .as_ref()
            .map(|b| b.load(Ordering::Acquire).clamp(BRIGHTNESS_MIN, 100))
    }

    fn job(&mut self, read: Option<(&[&str], &Arc<AtomicU8>)>, commands: &[&[&str]]) {
        let own = |c: &[&str]| c.iter().map(|w| (*w).to_owned()).collect::<Vec<String>>();
        if let Some(log) = self.log.as_mut() {
            log.extend(read.map(|(r, _)| own(r)));
            log.extend(commands.iter().map(|c| own(c)));
            return;
        }
        self.send(ToolJob {
            read: read.map(|(r, into)| (own(r), into.clone())),
            commands: commands.iter().map(|c| own(c)).collect(),
            restore: None,
        });
    }

    fn send(&mut self, job: ToolJob) {
        if self.tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<ToolJob>();
            let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
            let path = self.path.clone();
            let spawned = std::thread::Builder::new()
                .name("player-tools".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        run_job(job, path.as_deref());
                    }
                    let _ = done_tx.send(());
                });
            if let Err(e) = spawned {
                log::warn!("Archer Player: cannot start the tools thread: {e}");
                return;
            }
            self.tx = Some(tx);
            self.done = Some(done_rx);
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
        }
    }
}

impl Drop for Tools {
    /// The app is ending (closed, SIGTERM/SIGINT, a panic unwinding): a
    /// backlight still down goes back up, and the jobs queued run, for at
    /// most [`TOOLS_FLUSH`].
    fn drop(&mut self) {
        let before = self.pocket.clone();
        if before.is_some() {
            log::info!("Archer Player: leaving in pocket mode, backlight back up");
        }
        self.pocket_off();
        let Some(tx) = self.tx.take() else {
            return;
        };
        drop(tx);
        let flushed = self
            .done
            .take()
            .is_some_and(|done| done.recv_timeout(TOOLS_FLUSH).is_ok());
        if !flushed {
            if let Some(before) = before {
                // The thread is stuck on a tool: set it from here.
                let job = ToolJob {
                    read: None,
                    commands: Vec::new(),
                    restore: Some(before),
                };
                run_job(job, self.path.as_deref());
            }
        }
    }
}

/// `archr-levels brightness <level>`, the level `before` holds now, raised
/// to the legible minimum.
fn restore_command(before: &AtomicU8) -> Vec<String> {
    let level = before.load(Ordering::Acquire).clamp(BRIGHTNESS_MIN, 100);
    vec![LEVELS.into(), "brightness".into(), level.to_string()]
}

fn run_job(job: ToolJob, path: Option<&std::ffi::OsStr>) {
    use std::process::{Command, Stdio};
    let command = |argv: &[String]| {
        let mut c = Command::new(&argv[0]);
        c.args(&argv[1..])
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        if let Some(path) = path {
            c.env("PATH", path);
        }
        c
    };
    if let Some((read, into)) = job.read {
        match command(&read).output() {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(v) = text
                    .split_ascii_whitespace()
                    .next()
                    .and_then(|w| w.parse::<u8>().ok())
                    .filter(|v| *v <= 100)
                {
                    into.store(v, Ordering::Release);
                }
            }
            Ok(_) => log::warn!("Archer Player: {} failed", read.join(" ")),
            Err(e) => log::warn!("Archer Player: {}: {e}", read[0]),
        }
    }
    let restore = job.restore.as_deref().map(restore_command);
    for c in job.commands.into_iter().chain(restore) {
        let status = command(&c).stdout(Stdio::null()).status();
        match status {
            Ok(s) if s.success() => {}
            Ok(_) => log::warn!("Archer Player: {} failed", c.join(" ")),
            Err(e) => log::warn!("Archer Player: {}: {e}", c[0]),
        }
    }
}

/// What every screen sees.
pub struct Cx {
    pub i18n: I18n,
    pub theme: Theme,
    pub m: Metrics,
    /// The screen's height in pixels (Automática's cap, Qualidade): the
    /// panel's, whatever area Adaptação de tela draws in.
    pub screen_h: u32,
    pub now_playing: Option<Snapshot>,
    pub daemon: DaemonLink,
    pub library: LibraryHandle,
    pub favorites: Favorites,
    /// The message shown over the screen, until it times out.
    pub toast: Option<Toast>,
    /// What the next screen built opens (an album, a folder ...): set by
    /// the screen that pushes it, taken by `screens::build`.
    pub pending: Option<Open>,
    /// Prefix of every system path (PC fixtures, `ARCH_PLAYER_ROOT`).
    pub root: Option<PathBuf>,
    /// The player's settings ([`Cx::save_settings`] writes them).
    pub settings: Settings,
    /// System tools (brightness) run off the render thread.
    pub tools: Tools,
    /// The fetch layer (disk cache, stale copies): used from worker
    /// threads only, never from the render thread.
    pub net: Arc<Net>,
    /// The saved weather place and the status bar switch
    /// ([`Cx::save_weather`] writes them).
    pub weather: WeatherStore,
    /// The conditions at the saved place, once fetched (the home asks).
    pub forecast: Option<Forecast>,
    /// `preferences.json` ([`Cx::save_prefs`] writes it).
    pub prefs: Prefs,
    /// The favourite stations (F086).
    pub radio_favorites: RadioFavorites,
    /// Rádio Online's tab (Options › Rádio's Categoria sets it).
    pub radio_tab: RadioTab,
    /// Options › Rádio's "Atualizar estações": the radio screen asks the
    /// directory again when it is back on top.
    pub radio_reload: bool,
    /// Something was written under Arquivos by a screen above it (an
    /// archive extracted): the folder lists itself again when it is back
    /// on top.
    pub files_changed: bool,
    /// The code the app exits with (0; Arquivos' S16k sets `EXIT_RUN`).
    pub exit_code: i32,
    /// The day and hour screens show; None is now (captures fix the
    /// mock-ups' Monday 8 December, 14:32).
    pub clock: Option<Moment>,
    /// The favourite channels (F098, `iptv-favorites.cfg`).
    pub iptv_favorites: IptvFavorites,
    /// IPTV's source tab (Options › IPTV's Fonte sets it).
    pub iptv_tab: IptvTab,
    /// What Options › IPTV asked of the IPTV screen under it, done when
    /// that screen is back on top.
    pub iptv_request: Option<IptvRequest>,
    /// The screen right under the top one, as the stack last left it
    /// (None: the top is the root). Options looks at it to tell whether
    /// the IPTV or radio screen it asks something of is there to do it.
    pub under: Option<ScreenId>,
    /// The channels the live player (S09f) steps through with L1/R1 and
    /// shows the logo of: the list a channel was watched from.
    pub iptv_live: Vec<Channel>,
    /// The programme guide of the loaded lists (S12b/c, S09f's "Agora").
    pub iptv_guide: Option<Arc<Guide>>,
    /// The time the guide is read at; None is now (captures and tests fix
    /// 8 December, 14:32 in São Paulo).
    pub iptv_now: Option<SystemTime>,
    /// The 18+ PIN was entered (or defined) in this app session: with
    /// "Pedir PIN ao abrir" it is asked once per session. Never saved.
    pub adult_pin_ok: bool,
    /// The 18+ gate was opened from Options › IPTV (the PIN screens'
    /// crumb says Opções), not from the +18 tab.
    pub adult_from_options: bool,
    /// Where the +18 section's way in was taken (S03c, S03d are drawn
    /// over it); None before (a capture of the dialog alone: the home).
    pub adult_gate: Option<crate::screens::adult::GateFrom>,
    /// The +18 section's network (`iptv::adult::adult_net`): the remote
    /// client behind the providers' allow-list, no disk cache.
    pub adult_net: Arc<Net>,
    /// What the +18 section fetched in this session, in memory only;
    /// emptied when it is locked.
    pub adult: crate::iptv::adult::Session,
    /// Spotify's key page and installer (plan 4): the console's, fakes in
    /// tests and captures.
    pub spotify: crate::spotify::Env,
    /// Wi-Fi Transfer's page (S19): the console's LAN server, a fake in
    /// tests and captures.
    pub transfer: crate::transfer::StartTransfer,
    /// What Diagnóstico (S20) reaches outside the app: the system's
    /// readers and the sound output of its test.
    pub diag: crate::diag::Env,
    /// The user's own service keys (NewsData, API-Football): both optional,
    /// `keys.json` (0600); never printed.
    pub keys: crate::keys::Keys,
    /// The client NewsData is asked through: its host only, the key in a
    /// header ([`crate::news::keyed_client`]); fails in captures and tests.
    pub news_http: Arc<dyn archr_scraper::keyed::KeyedHttp>,
    /// The last news per language and filter (Notícias, F109).
    pub news_cache: crate::news::NewsCache,
    /// The client Placar is asked through: ESPN's and API-Football's hosts
    /// only, the key in a header ([`crate::scores::keyed_client`]); fails
    /// in captures and tests that bring no network.
    pub scores_http: Arc<dyn archr_scraper::keyed::KeyedHttp>,
    /// What the list and a match hand each other (S14a, S14b).
    pub scores_link: crate::screens::scores::Link,
}

impl Cx {
    /// A context with no disk, daemon or library: the builtin theme and
    /// the Portuguese catalog (the mock-ups' language). For tests.
    pub fn fixture(w: u32, h: u32) -> Self {
        Cx {
            i18n: I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None),
            theme: Theme::builtin(),
            m: metrics(w, h),
            screen_h: h,
            now_playing: None,
            daemon: DaemonLink::offline(),
            library: LibraryHandle::empty(),
            favorites: Favorites::default(),
            toast: None,
            pending: None,
            root: None,
            settings: Settings::default(),
            tools: Tools::recording(),
            net: Arc::new(Net::offline()),
            weather: WeatherStore::default(),
            forecast: None,
            prefs: Prefs::default(),
            radio_favorites: RadioFavorites::default(),
            radio_tab: RadioTab::Regional,
            radio_reload: false,
            files_changed: false,
            exit_code: 0,
            clock: None,
            iptv_favorites: IptvFavorites::default(),
            iptv_tab: IptvTab::Channels,
            iptv_request: None,
            under: None,
            iptv_live: Vec::new(),
            iptv_guide: None,
            iptv_now: None,
            adult_pin_ok: false,
            adult_from_options: false,
            adult_gate: None,
            adult_net: Arc::new(Net::offline()),
            adult: Default::default(),
            spotify: crate::spotify::Env::offline(),
            transfer: crate::transfer::offline(),
            diag: crate::diag::Env::offline(),
            keys: crate::keys::Keys::default(),
            news_http: Arc::new(crate::news::NoKeyed),
            news_cache: Default::default(),
            scores_http: Arc::new(crate::news::NoKeyed),
            scores_link: Default::default(),
        }
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.text(key)
    }

    /// Shows `text` as a toast for [`TOAST`].
    pub fn say(&mut self, text: String) {
        self.toast = Some(Toast {
            text,
            until: Instant::now() + TOAST,
        });
    }

    /// A system path under `root` (`/storage/roms/music` on the console).
    pub fn at(&self, path: &str) -> PathBuf {
        at(self.root.as_deref(), path)
    }

    /// Where the runtime files go (`$XDG_RUNTIME_DIR`, as the start script
    /// reads it; a test's root has its own `run`).
    pub fn runtime_dir(&self) -> PathBuf {
        match &self.root {
            Some(root) => root.join("run"),
            None => std::env::var_os("XDG_RUNTIME_DIR")
                .map(PathBuf::from)
                .filter(|d| d.is_absolute())
                .unwrap_or_else(|| PathBuf::from("/var/run/0-runtime-dir")),
        }
    }

    /// Writes [`Cx::settings`] (called when a value changes, never per
    /// frame); a failure is logged, the value stays for this run.
    /// Writes `weather.json`.
    pub fn save_weather(&self) {
        let path = self.at(WEATHER_PATH);
        if let Err(e) = self.weather.save(&path) {
            log::warn!("Archer Player: {}: {e}", path.display());
        }
    }

    /// Writes `preferences.json`.
    pub fn save_prefs(&self) {
        let path = self.at(PREFS_PATH);
        if let Err(e) = self.prefs.save(&path) {
            log::warn!("Archer Player: {}: {e}", path.display());
        }
    }

    pub fn save_settings(&self) {
        let path = self.at(SETTINGS_PATH);
        if let Err(e) = self.settings.save(&path) {
            log::warn!("Archer Player: {}: {e}", path.display());
        }
    }

    /// `path` as the user knows it: without the fixture root.
    pub fn shown(&self, path: &Path) -> String {
        let path = match &self.root {
            Some(root) => match path.strip_prefix(root) {
                Ok(rest) => Path::new("/").join(rest),
                Err(_) => path.to_path_buf(),
            },
            None => path.to_path_buf(),
        };
        path.to_string_lossy().into_owned()
    }
}

/// One text drawn, as the captures check it.
#[derive(Clone, Debug)]
pub struct TextBox {
    pub rect: Rect,
    /// The text's own width, measured.
    pub width: u32,
    pub size: u16,
    pub text: String,
}

/// What a screen draws with.
pub struct Frame<'a, 'f, 't> {
    pub canvas: &'a mut Canvas<Window>,
    pub text: &'a mut TextCache<'f, 't>,
    pub shapes: &'a mut Geometry,
    pub status: &'a Status,
    /// Covers of what is on screen: asked for while drawing, decoded off
    /// the render thread.
    pub covers: &'a mut CoverCache<'t>,
    /// Pictures from URLs (logos, posters): asked for while drawing,
    /// fetched and decoded off the render thread.
    pub art: &'a mut RemoteArt<'t>,
    /// The +18 section's thumbnails (`Cx::adult_net`): kept apart from
    /// `art`, emptied whenever the section is not on screen.
    pub adult_art: &'a mut RemoteArt<'t>,
    /// Every text drawn, while capturing.
    pub boxes: Option<&'a mut Vec<TextBox>>,
}

impl Frame<'_, '_, '_> {
    /// The area drawn on, in the layout's pixels: the screen, or what
    /// Adaptação de tela leaves of it ([`apply_view`]).
    pub fn size(&self) -> (u32, u32) {
        let v = self.canvas.viewport();
        (v.width().max(1), v.height().max(1))
    }

    pub fn measure(&mut self, s: &str, style: Style) -> u32 {
        self.text
            .measure(
                s,
                style.face,
                (style.size, f32::from(style.size)),
                style.tracking,
            )
            .unwrap_or(0)
    }

    /// `s` in `rect`, vertically centered (an ellipsis when it does not fit).
    pub fn text(&mut self, s: &str, style: Style, rect: Rect, align: Align) -> Result<(), String> {
        if self.boxes.is_some() {
            let width = self.measure(s, style);
            if let Some(boxes) = self.boxes.as_deref_mut() {
                boxes.push(TextBox {
                    rect,
                    width,
                    size: style.size,
                    text: s.to_owned(),
                });
            }
        }
        self.text.draw(self.canvas, s, style, rect, align)
    }

    pub fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) -> Result<(), String> {
        let radius = self.radius(rect, radius);
        self.shapes.rounded(self.canvas, rect, radius, color, None)
    }

    /// `radius` kept half a pixel short of a full capsule or circle: there
    /// the mesh's arcs meet in a repeated vertex, and SDL's software
    /// renderer (the captures) draws the zero-area triangle it makes as a
    /// 1 px line across the shape; GPUs draw nothing. Not visible.
    pub fn radius(&self, rect: Rect, radius: f32) -> f32 {
        let half = rect.width().min(rect.height()) as f32 / 2. - 0.5;
        radius.min(half / self.shapes.corners().max(0.01)).max(0.)
    }

    /// A pane as the mock-ups' `.glass`: its fill under the whole box, a
    /// 1 px border over the fill's edge (CSS paints the background under
    /// the border) and, with `highlight`, a 1 px light along the top
    /// between the corners. A bordered fan (`rounded_lined`) would lay the
    /// border's colour under the whole fill, leaving the band darker than
    /// the inside: the faint border of the first captures.
    pub fn panel(
        &mut self,
        rect: Rect,
        radius: f32,
        (fill, border, highlight): (Rgba, Rgba, Option<Rgba>),
    ) -> Result<(), String> {
        let radius = self.radius(rect, radius);
        self.shapes.rounded(self.canvas, rect, radius, fill, None)?;
        if border.a > 0 {
            self.shapes.ring(self.canvas, rect, radius, 1., border)?;
        }
        let inset = (radius * self.shapes.corners()).ceil() as i32;
        let w = rect.width() as i32 - 2 * inset;
        if let Some(light) = highlight.filter(|c| c.a > 0 && w > 0) {
            self.canvas.set_draw_color(sdl2::pixels::Color::RGBA(
                light.r, light.g, light.b, light.a,
            ));
            self.canvas
                .fill_rect(Rect::new(rect.x() + inset, rect.y() + 1, w as u32, 1))?;
        }
        Ok(())
    }

    pub fn icon(&mut self, glyph: Glyph, rect: Rect, ink: Rgba) -> Result<(), String> {
        self.text.draw_icon(self.canvas, glyph, rect, ink, 0.)
    }

    /// A Lucide SVG of the player's own (`screens::icons`), tinted.
    pub fn svg(&mut self, svg: &str, rect: Rect, ink: Rgba) -> Result<(), String> {
        self.text.draw_svg(self.canvas, svg, rect, ink)
    }
}

/// The launcher's look: its theme with the user's Appearance choices, and
/// the system language. `root` prefixes every path (PC fixtures).
pub struct Look {
    pub theme: Theme,
    pub i18n: I18n,
    /// The installed default theme (fonts the others fall back to).
    pub default_dir: PathBuf,
    /// The theme's sounds over the default theme's (the launcher's
    /// `theme_sounds`), its Settings' "Sons" switch and volume (F156).
    pub sounds: Sounds,
    pub sounds_on: bool,
    pub sounds_volume: u8,
}

fn at(root: Option<&Path>, path: &str) -> PathBuf {
    match root {
        Some(root) => root.join(path.trim_start_matches('/')),
        None => PathBuf::from(path),
    }
}

impl Look {
    pub fn load(root: Option<&Path>) -> Self {
        let cfg = SystemCfg::load(&at(root, SYSTEM_CFG)).ok();
        let language = cfg
            .as_ref()
            .and_then(|cfg| cfg.get_local("system", None, "language"));
        let i18n = I18n::load(
            &at(root, LOCALES),
            language.as_deref(),
            std::env::var("LANG").ok().as_deref(),
        );
        let look = appearance(cfg.as_ref());
        let default_dir = at(root, archr_ui::DEFAULT_THEME_DIR);
        let theme = theme(
            &at(root, USER_THEMES),
            &at(root, SYSTEM_THEMES),
            &default_dir,
            &look,
            cfg.as_ref(),
        );
        let base = Sounds::load(&default_dir);
        let sounds = match archr_ui::theme_dir(
            &at(root, USER_THEMES),
            &at(root, SYSTEM_THEMES),
            &look.theme,
        ) {
            Some(dir) if dir != default_dir => Sounds::from_table(&dir, &theme.sounds, &base),
            _ => base,
        };
        // The launcher's `audio::saved`.
        let get = |id: Id| {
            cfg.as_ref()
                .and_then(|cfg| cfg.get_setting(id.key(), None, None))
                .unwrap_or_else(|| id.default_value().into())
        };
        Look {
            theme,
            i18n,
            default_dir,
            sounds,
            sounds_on: get(Id::Sounds) == "1",
            sounds_volume: get(Id::SoundsVolume).parse().unwrap_or(60),
        }
    }

    /// The look of the mock-ups: Ellegance from the source tree (or the
    /// installed themes), Portuguese, no user choices.
    pub fn mockups() -> Self {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let themes = std::env::var_os("ARCH_PLAYER_THEMES")
            .map(PathBuf::from)
            .filter(|d| d.join("default/theme.toml").is_file())
            .unwrap_or_else(|| {
                if source.join("default/theme.toml").is_file() {
                    source
                } else {
                    PathBuf::from(SYSTEM_THEMES)
                }
            });
        let default_dir = themes.join("default");
        let look = Appearance {
            theme: "ellegance".into(),
            ..Appearance::default()
        };
        let theme = theme(&themes, &themes, &default_dir, &look, None);
        Look {
            theme,
            i18n: I18n::load(Path::new("/nonexistent"), Some("pt_BR"), None),
            default_dir,
            // Captures make no sound.
            sounds: Sounds::default(),
            sounds_on: false,
            sounds_volume: 0,
        }
    }
}

/// The saved Appearance choices (the launcher's `appearance::saved`).
fn appearance(cfg: Option<&SystemCfg>) -> Appearance {
    let get = |id: Id| {
        cfg.and_then(|cfg| cfg.get_setting(id.key(), None, None))
            .unwrap_or_else(|| id.default_value().into())
    };
    Appearance {
        theme: get(Id::Theme),
        accent: get(Id::Accent),
        background: get(Id::Background),
        font: get(Id::Font),
        text_size: get(Id::TextSize),
        animations: archr_ui::motion::Motion::parse(&get(Id::Animations)),
        view: get(Id::View),
        font_weight: get(Id::FontWeight),
        battery_percent: get(Id::BatteryPercent),
        game_art: get(Id::GameArt),
        art_width: get(Id::ArtWidth),
        art_radius: get(Id::ArtRadius),
        switcher_curtain: get(Id::SwitcherCurtain),
        text_color: get(Id::TextColor),
        selected_text_color: get(Id::SelectedTextColor),
        secondary_color: get(Id::SecondaryColor),
        text_hints: get(Id::TextHints),
        system_background: get(Id::SystemBackground),
        options: Vec::new(),
    }
}

/// The launcher's `appearance::load_theme` followed by `Appearance::apply`.
fn theme(
    user: &Path,
    system: &Path,
    default_dir: &Path,
    look: &Appearance,
    cfg: Option<&SystemCfg>,
) -> Theme {
    let base = if default_dir.join("theme.toml").is_file() {
        Theme::load(default_dir)
    } else {
        Theme::builtin()
    };
    let dir = archr_ui::theme_dir(user, system, &look.theme);
    let mut theme = match dir.as_deref() {
        Some(dir) if dir != default_dir => Theme::load_over(dir, &base),
        _ => base,
    };
    if let Some(cfg) = cfg {
        let chosen: Vec<(String, String)> = theme
            .options()
            .iter()
            .filter_map(|o| {
                let key = archr_ui::appearance::option_key(&look.theme, &o.id)?;
                Some((o.id.clone(), cfg.get_setting(&key, None, None)?))
            })
            .collect();
        if !chosen.is_empty() {
            theme = theme.with_options(&chosen);
        }
    }
    look.apply(&theme)
}

/// What the daemon said that moves the screens: an error is a toast (the
/// video's own over a video), and nothing left to play leaves the video
/// for the screen it was opened from (F080). Called once a loop.
pub fn follow_daemon(stack: &mut Stack, cx: &mut Cx) {
    if let Some(error) = cx.daemon.take_error() {
        log::warn!("archr-playerd: {}", loggable(cx, &error));
        let key = if stack.over_video() {
            "player.video.failed"
        } else {
            "player.toast.play_failed"
        };
        cx.say(cx.t(key));
        stack.top().touch();
    }
    if cx.daemon.take_ended() && stack.over_video() {
        stack.leave_video();
    }
}

/// `message` as it may reach the log: one about the +18 section's stream
/// (or any of its hosts) says only that a private item failed.
pub fn loggable(cx: &Cx, message: &str) -> String {
    let playing = cx.adult.playing().is_some_and(|p| message.contains(p));
    let hosts = crate::iptv::adult::ALLOWED_HOSTS
        .iter()
        .any(|h| message.contains(h));
    if playing || hosts {
        "a private item could not be played".into()
    } else {
        message.to_owned()
    }
}

/// The data a capture shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fixture {
    /// The mock-ups' library, folders and covers (`crate::fixture`).
    Mockups,
    /// Nothing: no library, no favorites, nothing playing.
    Empty,
}

/// One off-screen capture.
pub struct Job {
    pub id: ScreenId,
    pub w: u32,
    pub h: u32,
    pub out: PathBuf,
    pub fixture: Fixture,
}

/// The status bar of the captures: the mock-ups' 14:32, 87 %, Wi-Fi joined.
fn fixture_status() -> Status {
    let mut status = Status::frozen("14:32");
    status.battery = Some(Battery {
        percent: 87,
        charging: false,
    });
    status.wifi = Radio::Connected;
    status
}

/// Draws each job's screen off-screen (SDL's dummy driver, software
/// renderer) with fixture data, writes its PNG and returns the texts drawn.
pub fn capture_all(jobs: &[Job]) -> Result<Vec<Vec<TextBox>>, String> {
    capture_all_in(jobs, Look::mockups().i18n.language())
}

/// [`capture_all`] with the texts of `language` (`pt_BR`, `de`, ...).
pub fn capture_all_in(jobs: &[Job], language: &str) -> Result<Vec<Vec<TextBox>>, String> {
    std::env::set_var("SDL_VIDEODRIVER", "dummy");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let ttf = sdl2::ttf::init().map_err(|e| e.to_string())?;
    let look = Look::mockups();
    let status = fixture_status();
    // The mock-ups' library on disk (covers, folders), only when asked.
    let mockups = if jobs.iter().any(|j| j.fixture == Fixture::Mockups) {
        Some(crate::fixture::Mockups::create()?)
    } else {
        None
    };
    let nowhere = std::env::temp_dir().join(format!("arch-player-empty-{}", std::process::id()));
    let mut out = Vec::with_capacity(jobs.len());
    for job in jobs {
        let window = video
            .window("arch-player-capture", job.w, job.h)
            .hidden()
            .build()
            .map_err(|e| e.to_string())?;
        let mut canvas = window
            .into_canvas()
            .software()
            .build()
            .map_err(|e| e.to_string())?;
        canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
        let creator = canvas.texture_creator();
        let prepared = PreparedText::new(
            &ttf,
            font_paths(&look.theme, None, &look.default_dir),
            Default::default(),
        );
        let mut text = TextCache::from_prepared(&creator, prepared)?;
        let mut shapes = Geometry::new();
        shapes.style(
            look.theme.corners,
            ((look.theme.border_width * metrics(job.w, job.h).scale).round() as u32).max(1),
        );
        let mut cx = Cx {
            i18n: I18n::load(Path::new("/nonexistent"), Some(language), None),
            theme: look.theme.fitted(job.w, job.h),
            m: metrics(job.w, job.h),
            screen_h: job.h,
            now_playing: None,
            daemon: DaemonLink::offline(),
            library: LibraryHandle::empty(),
            favorites: Favorites::default(),
            toast: None,
            pending: None,
            root: Some(nowhere.clone()),
            settings: Settings::default(),
            tools: Tools::recording(),
            net: Arc::new(Net::offline()),
            weather: WeatherStore::default(),
            forecast: None,
            prefs: Prefs::default(),
            radio_favorites: RadioFavorites::default(),
            radio_tab: RadioTab::Regional,
            radio_reload: false,
            files_changed: false,
            exit_code: 0,
            clock: None,
            iptv_favorites: IptvFavorites::default(),
            iptv_tab: IptvTab::Channels,
            iptv_request: None,
            under: None,
            iptv_live: Vec::new(),
            iptv_guide: None,
            iptv_now: None,
            adult_pin_ok: false,
            adult_from_options: false,
            adult_gate: None,
            adult_net: Arc::new(Net::offline()),
            adult: Default::default(),
            spotify: crate::spotify::Env::offline(),
            transfer: crate::transfer::offline(),
            diag: crate::diag::Env::offline(),
            keys: crate::keys::Keys::default(),
            news_http: Arc::new(crate::news::NoKeyed),
            news_cache: Default::default(),
            scores_http: Arc::new(crate::news::NoKeyed),
            scores_link: Default::default(),
        };
        let mut covers = CoverCache::new(&creator, &cx.m);
        match (job.fixture, &mockups) {
            (Fixture::Mockups, Some(fx)) => fx.apply(&mut cx, job.id),
            _ => cx.daemon = DaemonLink::recording(),
        }
        // After the fixture: posters come from its network.
        let mut art = RemoteArt::new(Arc::clone(&cx.net));
        let mut adult_art = RemoteArt::new(Arc::clone(&cx.adult_net));
        let mut screen = screens::build(job.id, &mut cx);
        // Lists the screen fetches (the fixture's network): drawn once in.
        let until = Instant::now() + Duration::from_secs(5);
        while screen.loading() && Instant::now() < until {
            let _ = screen.poll(&mut cx);
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = screen.poll(&mut cx);
        if job.fixture == Fixture::Mockups {
            // The focus the mock-up shows.
            for b in crate::fixture::pose(job.id) {
                screen.input(*b, &mut cx);
            }
            // A lookup the pose put off (IPTV's now/next, 350 ms apart):
            // its turn comes before the picture.
            if let Some(at) = screen.wake_at() {
                let soon = Instant::now() + crate::screens::iptv::NOW_NEXT_GAP;
                if at <= soon {
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    let _ = screen.poll(&mut cx);
                }
            }
        }
        let poster = match crate::fixture::video_art(job.id) {
            Some(key) if job.fixture == Fixture::Mockups => {
                let mut img = crate::fixture::paint(key, job.w, job.h);
                let surface = sdl2::surface::Surface::from_data(
                    img.as_mut(),
                    job.w,
                    job.h,
                    job.w * 4,
                    sdl2::pixels::PixelFormatEnum::ABGR8888,
                )?;
                Some(
                    creator
                        .create_texture_from_surface(&surface)
                        .map_err(|e| e.to_string())?,
                )
            }
            _ => None,
        };
        let mut boxes = Vec::new();
        // Draw, wait for the covers asked for, draw again.
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            boxes.clear();
            {
                let mut frame = Frame {
                    canvas: &mut canvas,
                    text: &mut text,
                    shapes: &mut shapes,
                    status: &status,
                    covers: &mut covers,
                    art: &mut art,
                    adult_art: &mut adult_art,
                    boxes: Some(&mut boxes),
                };
                match &poster {
                    // Where mpv's picture would be: the mock-up's art.
                    Some(art) => frame.canvas.copy(art, None, None)?,
                    None => crate::chrome::background(&mut frame, &cx)?,
                }
                screen.draw(&mut frame, &cx)?;
            }
            let idle = |covers: &CoverCache, art: &RemoteArt, adult: &RemoteArt| {
                covers.idle() && art.idle() && adult.idle()
            };
            if idle(&covers, &art, &adult_art) || Instant::now() >= until {
                break;
            }
            while !idle(&covers, &art, &adult_art) && Instant::now() < until {
                covers.poll();
                art.poll(&creator);
                adult_art.poll(&creator);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        save_png(&canvas, &job.out)?;
        out.push(boxes);
    }
    Ok(out)
}

/// How long `runs` draws of `screen` take, each in ms, on an off-screen
/// software canvas of `cx`'s size (tests of a screen's frame time on the
/// PC; the console's figures come from `ARCH_PLAYER_FRAMES=1`). The first
/// draw is not counted: it fills the text cache.
pub fn draw_ms(
    screen: &mut dyn crate::nav::Screen,
    cx: &Cx,
    runs: u32,
) -> Result<Vec<f64>, String> {
    std::env::set_var("SDL_VIDEODRIVER", "dummy");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let ttf = sdl2::ttf::init().map_err(|e| e.to_string())?;
    let look = Look::mockups();
    let status = fixture_status();
    let window = video
        .window("arch-player-draw", cx.m.w, cx.m.h)
        .hidden()
        .build()
        .map_err(|e| e.to_string())?;
    let mut canvas = window
        .into_canvas()
        .software()
        .build()
        .map_err(|e| e.to_string())?;
    canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
    let creator = canvas.texture_creator();
    let prepared = PreparedText::new(
        &ttf,
        font_paths(&look.theme, None, &look.default_dir),
        Default::default(),
    );
    let mut text = TextCache::from_prepared(&creator, prepared)?;
    let mut shapes = Geometry::new();
    shapes.style(
        look.theme.corners,
        ((look.theme.border_width * cx.m.scale).round() as u32).max(1),
    );
    let mut covers = CoverCache::new(&creator, &cx.m);
    let mut art = RemoteArt::new(Arc::clone(&cx.net));
    let mut adult_art = RemoteArt::new(Arc::clone(&cx.adult_net));
    let mut times = Vec::with_capacity(runs as usize);
    for run in 0..=runs {
        let start = Instant::now();
        let mut frame = Frame {
            canvas: &mut canvas,
            text: &mut text,
            shapes: &mut shapes,
            status: &status,
            covers: &mut covers,
            art: &mut art,
            adult_art: &mut adult_art,
            boxes: None,
        };
        crate::chrome::background(&mut frame, cx)?;
        screen.draw(&mut frame, cx)?;
        if run > 0 {
            times.push(start.elapsed().as_secs_f64() * 1000.);
        }
    }
    Ok(times)
}

/// Drives `stack` as the app's loop does, on one off-screen software
/// canvas of `cx`'s size whose caches (texts, covers, pictures) live for
/// the whole run: `step` acts (a button, a poll) until it returns false,
/// and the top screen is drawn after each step it left dirty (tests of
/// what a long session keeps). The frames drawn.
pub fn drive(
    stack: &mut Stack,
    cx: &mut Cx,
    mut step: impl FnMut(&mut Stack, &mut Cx) -> bool,
) -> Result<u64, String> {
    std::env::set_var("SDL_VIDEODRIVER", "dummy");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let ttf = sdl2::ttf::init().map_err(|e| e.to_string())?;
    let look = Look::mockups();
    let status = fixture_status();
    let window = video
        .window("arch-player-drive", cx.m.w, cx.m.h)
        .hidden()
        .build()
        .map_err(|e| e.to_string())?;
    let mut canvas = window
        .into_canvas()
        .software()
        .build()
        .map_err(|e| e.to_string())?;
    canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
    let creator = canvas.texture_creator();
    let prepared = PreparedText::new(
        &ttf,
        font_paths(&look.theme, None, &look.default_dir),
        Default::default(),
    );
    let mut text = TextCache::from_prepared(&creator, prepared)?;
    let mut shapes = Geometry::new();
    shapes.style(
        look.theme.corners,
        ((look.theme.border_width * cx.m.scale).round() as u32).max(1),
    );
    let mut covers = CoverCache::new(&creator, &cx.m);
    let mut art = RemoteArt::new(Arc::clone(&cx.net));
    let mut adult_art = RemoteArt::new(Arc::clone(&cx.adult_net));
    let mut frames = 0;
    while step(stack, cx) {
        if covers.poll() || art.poll(&creator) {
            stack.top().touch();
        }
        if !stack.top().dirty() {
            continue;
        }
        let mut frame = Frame {
            canvas: &mut canvas,
            text: &mut text,
            shapes: &mut shapes,
            status: &status,
            covers: &mut covers,
            art: &mut art,
            adult_art: &mut adult_art,
            boxes: None,
        };
        crate::chrome::background(&mut frame, cx)?;
        stack.top().draw(&mut frame, cx)?;
        frames += 1;
    }
    Ok(frames)
}

fn save_png(canvas: &Canvas<Window>, path: &Path) -> Result<(), String> {
    use sdl2::image::SaveSurface;
    use sdl2::pixels::PixelFormatEnum;
    let (w, h) = canvas.output_size()?;
    let mut pixels = canvas.read_pixels(None, PixelFormatEnum::ABGR8888)?;
    let surface =
        sdl2::surface::Surface::from_data(&mut pixels, w, h, w * 4, PixelFormatEnum::ABGR8888)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    surface.save(path)
}

/// Start options (`main.rs`).
pub struct Options {
    /// The screen to open on (`--screen`, the player of `--open`); None is
    /// a start: the splash and the first run's steps, then the home.
    pub screen: Option<ScreenId>,
    /// A window of this size instead of the whole screen (PC).
    pub window: Option<(u32, u32)>,
    /// A file to play at once (`start_archplayer.sh FILE`): the app sends
    /// the Load itself, so it owns a video as when picked in the library.
    pub open: Option<(archr_player_proto::Kind, PathBuf)>,
    /// Arquivos alone (`--arquivos`, start_archfiles.sh): no splash, no
    /// first-run steps, no home; the panes (S40a) are the root and B at
    /// Locais leaves the app.
    pub arquivos: bool,
    /// `--dir D`: the folder the focused pane opens on, when it is one.
    pub dir: Option<PathBuf>,
}

/// The stack of `--arquivos [--dir D]`: the panes (S40a) alone, in
/// standalone mode.
pub fn arquivos_stack(cx: &mut Cx, dir: Option<PathBuf>) -> Stack {
    let a = crate::arquivos::Arquivos::open_at(cx, true, dir).shared();
    cx.pending = Some(Open::Arquivos(crate::arquivos::Shared(a)));
    Stack::new(screens::build(ScreenId::S40a, cx))
}

/// What `--open` plays: a list's songs that are on the card (the
/// launcher opens `playlists/*.m3u` from its music system too), else the
/// file itself with its tags, as the library would hand them.
pub fn open_items(path: &std::path::Path) -> Vec<archr_player_proto::Item> {
    use crate::library::{scan::kind_of, MediaKind};
    if kind_of(path) == Some(MediaKind::Playlist) {
        return crate::playlists::load(path)
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !crate::playlists::missing(i))
            .collect();
    }
    let tags = crate::library::tags::read_tags(path);
    vec![archr_player_proto::Item {
        path: path.to_string_lossy().into_owned(),
        title: Some(tags.title),
        artist: tags.artist,
        album: tags.album,
        headers: Vec::new(),
        variants: Vec::new(),
    }]
}

/// ms per frame, logged as p50/p95 every 10 s (ARCH_PLAYER_FRAMES=1).
struct Frames {
    on: bool,
    samples: Vec<f32>,
    since: Instant,
}

impl Frames {
    fn new() -> Self {
        Frames {
            on: std::env::var_os("ARCH_PLAYER_FRAMES").is_some_and(|v| v == "1"),
            samples: Vec::with_capacity(1024),
            since: Instant::now(),
        }
    }
    fn add(&mut self, ms: f32) {
        if !self.on {
            return;
        }
        if self.samples.len() < 4096 {
            self.samples.push(ms);
        }
        if self.since.elapsed() >= Duration::from_secs(10) {
            self.samples.sort_by(|a, b| a.total_cmp(b));
            let at = |q: f32| self.samples[((self.samples.len() - 1) as f32 * q) as usize];
            // No logger in the app: stderr, as the session journals it.
            eprintln!(
                "archr-player: frames: {} in 10 s, p50 {:.1} ms, p95 {:.1} ms",
                self.samples.len(),
                at(0.5),
                at(0.95)
            );
            self.samples.clear();
            self.since = Instant::now();
        }
    }
}

/// The daemon (re)connected: a restarted daemon starts from its defaults
/// and knows nothing of the pocket mode, so the app's choices and, while
/// the screen is off, the level to set back reach it again.
pub fn reconnected(cx: &mut Cx) {
    for cmd in cx.settings.commands() {
        if let Err(e) = cx.daemon.send(cmd) {
            log::warn!("Archer Player: settings: {e}");
        }
    }
    if let Some(level) = cx.tools.pocket_level() {
        let cmd = archr_player_proto::Command::Pocket { level: Some(level) };
        if let Err(e) = cx.daemon.send(cmd) {
            log::warn!("Archer Player: pocket: {e}");
        }
    }
}

/// Draws from now on in `view` with the metrics `m` (Adaptação de tela,
/// [`crate::layout::viewport`]): the layout's pixels scaled by view / m
/// (only [`crate::layout::Display::Fill`] scales), the rest of the target
/// cleared to black when `clear`. `None` goes back to the whole target.
pub fn set_view(canvas: &mut Canvas<Window>, view: Option<(Rect, &Metrics)>, clear: bool) {
    let _ = canvas.set_scale(1., 1.);
    canvas.set_viewport(None);
    if clear {
        canvas.set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
        canvas.clear();
    }
    if let Some((v, m)) = view {
        canvas.set_viewport(v);
        let sx = v.width() as f32 / m.w.max(1) as f32;
        let sy = v.height() as f32 / m.h.max(1) as f32;
        if let Err(e) = canvas.set_scale(sx, sy) {
            log::debug!("Archer Player: scale: {e}");
        }
    }
}

/// Opens the window and runs until B on the root (or the session closes it).
pub fn run(options: Options) -> Result<i32, String> {
    // The pad must reach the app while mpv's window is on top.
    std::env::set_var("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", APP_ID);
    let root = std::env::var_os("ARCH_PLAYER_ROOT").map(PathBuf::from);
    let mut look = Look::load(root.as_deref());
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let size = match options.window {
        Some(size) => size,
        None => {
            let mode = video.desktop_display_mode(0)?;
            (mode.w.max(1) as u32, mode.h.max(1) as u32)
        }
    };
    let gl = video.current_video_driver() != "dummy";
    if gl {
        sdl2::hint::set("SDL_RENDER_DRIVER", "opengles2");
        let attr = video.gl_attr();
        attr.set_context_profile(sdl2::video::GLProfile::GLES);
        attr.set_context_version(2, 0);
    }
    let mut builder = video.window("Archer Player", size.0, size.1);
    builder.position_centered();
    if gl {
        builder.opengl();
    }
    if options.window.is_none() {
        builder.fullscreen_desktop();
    }
    let window = builder.build().map_err(|e| e.to_string())?;
    let renderer = window.into_canvas();
    let mut canvas = if gl {
        renderer.accelerated().present_vsync()
    } else {
        renderer.software()
    }
    .build()
    .map_err(|e| e.to_string())?;
    canvas.set_blend_mode(sdl2::render::BlendMode::Blend);
    let (w, h) = canvas.output_size()?;
    // Adaptação de tela (F153): where the app draws and its metrics.
    let prefs = Prefs::load(&at(root.as_deref(), PREFS_PATH));
    let mut display = prefs.display;
    let (mut view, m) = crate::layout::viewport(display, w, h);
    let base_theme = look.theme.clone();
    // Sons das teclas (F156): the theme's, on their own thread. Declared
    // after `sdl`, so it is dropped (the output closed) before SDL_Quit.
    // The same output carries Diagnóstico's sound test (one SDL_mixer
    // thread, one open device); the last owner dropped closes it.
    let mixer: crate::diag::Out = Arc::new(std::sync::Mutex::new(crate::clicks::Mixer::new()));
    let mut clicks = crate::clicks::KeySounds::new(
        std::mem::take(&mut look.sounds),
        look.sounds_on,
        look.sounds_volume,
        Box::new(crate::diag::Shared(Arc::clone(&mixer))),
    );
    let ttf = sdl2::ttf::init().map_err(|e| e.to_string())?;
    let creator = canvas.texture_creator();
    let prepared = PreparedText::new(
        &ttf,
        font_paths(&look.theme, root.as_deref(), &look.default_dir),
        Default::default(),
    );
    let mut text = TextCache::from_prepared(&creator, prepared)?;
    let mut shapes = Geometry::new();
    shapes.style(
        look.theme.corners,
        ((look.theme.border_width * m.scale).round() as u32).max(1),
    );

    // A daemon event wakes the loop through SDL's queue.
    let events_sys = sdl.event()?;
    // SAFETY: registering one user event type before any is pushed.
    let wake_type = unsafe { events_sys.register_event()? };
    let sender = events_sys.event_sender();
    let waker: crate::daemon::Waker = Box::new(move || {
        let _ = sender.push_event(Event::User {
            timestamp: 0,
            window_id: 0,
            type_: wake_type,
            code: 0,
            data1: std::ptr::null_mut(),
            data2: std::ptr::null_mut(),
        });
    });
    // So does a finished library scan.
    let sender = events_sys.event_sender();
    let library_waker: crate::library::Waker = Box::new(move || {
        let _ = sender.push_event(Event::User {
            timestamp: 0,
            window_id: 0,
            type_: wake_type,
            code: 0,
            data1: std::ptr::null_mut(),
            data2: std::ptr::null_mut(),
        });
    });

    // Remote data (directories, remote lists, logos, posters, the +18
    // section): any public address, never an internal one.
    let remote: Arc<dyn archr_scraper::Http> = Arc::new(Curl {
        tmp: at(root.as_deref(), CACHE_PATH).join(".curl"),
        user_agent: crate::net::user_agent(),
        hosts: archr_scraper::ANY_HOST,
    });
    let mut cx = Cx {
        i18n: look.i18n,
        theme: look.theme.fitted(m.w, m.h),
        m,
        screen_h: h,
        now_playing: None,
        daemon: DaemonLink::start_with(Some(waker)),
        library: LibraryHandle::start(
            at(root.as_deref(), crate::library::INDEX_PATH),
            crate::library::ROOTS
                .iter()
                .map(|r| at(root.as_deref(), r))
                .collect(),
            Some(library_waker),
        ),
        favorites: Favorites::load(&at(root.as_deref(), FAVORITES_PATH)),
        toast: None,
        pending: None,
        root: root.clone(),
        settings: Settings::load(&at(root.as_deref(), SETTINGS_PATH)),
        tools: Tools::spawn(),
        net: Arc::new(
            Net::new(
                Arc::clone(&remote),
                at(root.as_deref(), CACHE_PATH),
                CACHE_BUDGET,
            )
            // The user's own lists may name LAN servers; remote data never.
            .user_http(Arc::new(Curl {
                tmp: at(root.as_deref(), CACHE_PATH).join(".curl"),
                user_agent: crate::net::user_agent(),
                hosts: archr_scraper::ANY_HOST_LAN,
            })),
        ),
        weather: WeatherStore::load(&at(root.as_deref(), WEATHER_PATH)),
        forecast: None,
        prefs,
        radio_favorites: RadioFavorites::load(&at(root.as_deref(), radio_favorites::PATH)),
        radio_tab: RadioTab::Regional,
        radio_reload: false,
        files_changed: false,
        exit_code: 0,
        clock: None,
        iptv_favorites: IptvFavorites::load(&at(root.as_deref(), iptv_favorites::PATH)),
        iptv_tab: IptvTab::Channels,
        iptv_request: None,
        under: None,
        iptv_live: Vec::new(),
        iptv_guide: None,
        iptv_now: None,
        adult_pin_ok: false,
        adult_from_options: false,
        adult_gate: None,
        adult_net: Arc::new(crate::iptv::adult::adult_net(Arc::clone(&remote))),
        adult: Default::default(),
        transfer: crate::transfer::system(),
        diag: crate::diag::Env::system(mixer),
        spotify: crate::spotify::Env::system(
            &at(root.as_deref(), crate::spotify::ROOT_PATH).join("tmp"),
        ),
        keys: crate::keys::Keys::load(&at(root.as_deref(), crate::keys::KEYS_PATH)),
        news_http: Arc::new(crate::news::keyed_client(
            at(root.as_deref(), CACHE_PATH).join(".curl"),
        )),
        news_cache: Default::default(),
        scores_http: Arc::new(crate::scores::keyed_client(
            at(root.as_deref(), CACHE_PATH).join(".curl"),
        )),
        scores_link: Default::default(),
    };
    let mut covers = CoverCache::new(&creator, &cx.m);
    let mut art = RemoteArt::new(Arc::clone(&cx.net));
    // The +18 section's thumbnails: their own set, never on disk.
    let mut adult_art = RemoteArt::new(Arc::clone(&cx.adult_net));
    let cfg = SystemCfg::load(&at(root.as_deref(), SYSTEM_CFG)).ok();
    let buttons = cfg
        .as_ref()
        .and_then(|cfg| cfg.get_setting(Id::Buttons.key(), None, None))
        .unwrap_or_default();
    let mut controllers = archr_ui::controllers::Controllers::new(&sdl)?;
    controllers.set_remap(archr_ui::pad::Remap::saved(&buttons));
    let mut repeat = archr_ui::kit::Repeat::default();
    let mut pump = sdl.event_pump()?;
    let mut status = Status::new(root.as_deref(), Instant::now());
    status.start();
    let mut build = |id: ScreenId, cx: &mut Cx| screens::build(id, cx);
    if let Some((kind, path)) = &options.open {
        // The link connects on its own thread; a Load sent before it is
        // up would be refused as "not running".
        let until = Instant::now() + Duration::from_secs(3);
        while !cx.daemon.connected() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let items = open_items(path);
        if !items.is_empty() {
            screens::load(&mut cx, *kind, items, 0);
        }
    }
    // The home at the root, the screen asked for (the player of
    // `--open`, `--screen`) over it: B there goes home. A start puts the
    // first run's steps over the home instead (F001-F008).
    let mut stack = match options.screen {
        _ if options.arquivos => arquivos_stack(&mut cx, options.dir.clone()),
        Some(id) => screens::stack_on(id, &mut cx),
        None => crate::screens::onboarding::first_stack(
            &mut cx,
            crate::screens::options::VERSION,
            options.open.is_some(),
        ),
    };
    let mut connected = false;
    let mut generation = cx.library.generation();
    let mut frames = Frames::new();
    let mut triggers = Triggers::default();
    let mut video = VideoLayer::default();
    // F065, F166: the screensaver after the idle time of S10h; any key
    // starts the count again.
    let mut idle = crate::screens::screensaver::Idle::new(Instant::now());

    loop {
        let now = Instant::now();
        let mut timeout = if repeat.holding() {
            repeat.wait_ms(now)
        } else {
            1000
        };
        // Covers and remote art being decoded: look for them once a frame.
        if !covers.idle() || !art.idle() || !adult_art.idle() {
            timeout = timeout.min(16);
        }
        if let Some(t) = &cx.toast {
            let left = t.until.saturating_duration_since(now).as_millis() as u32;
            timeout = timeout.min(left.max(1));
        }
        // A redraw the screen put off (the progress, 4 times a second).
        if let Some(at) = stack.top().wake_at() {
            let left = at.saturating_duration_since(now).as_millis() as u32;
            timeout = timeout.min(left.max(1));
        }
        // The screensaver's time, only while it could come.
        if let Some(left) = idle.wait(&cx, &stack, now) {
            timeout = timeout.min((left.as_millis() as u32).max(1));
        }
        let mut pressed = None;
        let mut trigger = None;
        let mut typed = None;
        if let Some(event) = idle_wait(&mut pump, timeout) {
            match &event {
                Event::Quit { .. } => return Ok(cx.exit_code),
                Event::JoyDeviceAdded { .. } | Event::JoyDeviceRemoved { .. } => {
                    controllers.refresh();
                    repeat.clear();
                }
                Event::Window { .. } => stack.top().touch(),
                _ => {}
            }
            let keyboard = matches!(
                event,
                Event::KeyDown { .. } | Event::KeyUp { .. } | Event::TextInput { .. }
            );
            if keyboard && stack.top().wants_text() {
                // The editor (S40h): the keys are typing, not the pad's
                // buttons. A key let go still reaches the repeat (one held
                // when the editor opened stops repeating).
                typed = archr_ui::input::text_event(&event);
                if matches!(event, Event::KeyUp { .. }) {
                    let _ = archr_ui::input::button_event(&event, &controllers, &mut repeat);
                }
            } else {
                pressed = archr_ui::input::button_event(&event, &controllers, &mut repeat);
                if pressed.is_none() {
                    match triggers.read(&event, &controllers) {
                        Some((t, true)) => trigger = Some(t),
                        Some((t, false)) => stack.trigger_up(t, &mut cx),
                        None => {}
                    }
                }
            }
        }
        let pressed = pressed.or_else(|| repeat.poll(Instant::now()));
        if pressed.is_some() || trigger.is_some() || typed.is_some() {
            idle.touch(Instant::now());
        }
        if let Some(k) = typed {
            if !stack.text(k, &mut cx, &mut build) {
                return Ok(cx.exit_code);
            }
        }
        if let Some(button) = pressed {
            clicks.press(button, &cx);
            if !stack.input(button, &mut cx, &mut build) {
                return Ok(cx.exit_code);
            }
        }
        // Adaptação de tela changed (Options › Geral): the next frame is
        // drawn with the new area and metrics.
        if cx.prefs.display != display {
            display = cx.prefs.display;
            let (v, m) = crate::layout::viewport(display, w, h);
            view = v;
            cx.m = m;
            cx.theme = base_theme.fitted(m.w, m.h);
            shapes.style(
                base_theme.corners,
                ((base_theme.border_width * m.scale).round() as u32).max(1),
            );
            covers = CoverCache::new(&creator, &cx.m);
            stack.top().touch();
        }
        if let Some(t) = trigger {
            if !stack.trigger(t, &mut cx, &mut build) {
                return Ok(cx.exit_code);
            }
        }
        // Background work of the top screen (a lookup it asked for).
        if !stack.poll(&mut cx, &mut build) {
            return Ok(cx.exit_code);
        }
        if let Some(snapshot) = cx.daemon.drain() {
            cx.now_playing = Some(snapshot);
            stack.top().playback(&cx);
            // An update left the older daemon running: restarted once,
            // while nothing of it is in use.
            if cx.daemon.take_restart() {
                crate::daemon::restart_daemon();
            }
        }
        if cx.daemon.connected() != connected {
            connected = cx.daemon.connected();
            if !connected {
                cx.now_playing = None;
                // mpv went with the daemon.
                stack.leave_video();
            } else {
                reconnected(&mut cx);
            }
            stack.top().playback(&cx);
        }
        if status.poll(Instant::now()) {
            stack.top().touch();
        }
        follow_daemon(&mut stack, &mut cx);
        if idle.due(&cx, &stack, Instant::now()) {
            stack.apply(Nav::Push(ScreenId::S17), &mut cx, &mut build);
        }
        if cx.toast.as_ref().is_some_and(|t| t.until <= Instant::now()) {
            cx.toast = None;
            stack.top().touch();
        } else if cx.toast.is_some() && pressed.is_some() {
            stack.top().touch();
        }
        if cx.library.generation() != generation {
            generation = cx.library.generation();
            covers.clear();
            stack.top().touch();
        }
        if covers.poll() {
            stack.top().touch();
        }
        if art.poll(&creator) {
            stack.top().touch();
        }
        // The +18 section's thumbnails live only while it is on screen.
        if crate::screens::adult::shows_content(stack.top_id()) {
            if adult_art.poll(&creator) {
                stack.top().touch();
            }
        } else if !adult_art.is_empty() || !adult_art.idle() {
            adult_art.clear();
        }
        if stack.over_video() && video.layer.is_none() && !video.failed {
            match crate::video::LayerSink::connect() {
                Ok(sink) => video.layer = Some(crate::video::Layer::new(Box::new(sink))),
                Err(e) => {
                    // The PC's compositor, mostly: the controls go to the window.
                    log::warn!("Archer Player: controls layer: {e}");
                    video.failed = true;
                }
            }
        }
        if let (true, Some(layer)) = (stack.over_video(), video.layer.as_mut()) {
            // mpv's window covers the app's: it shows black under it
            // while the video starts and ends, never a stale screen.
            if !video.blanked {
                canvas.set_draw_color(sdl2::pixels::Color::RGB(0, 0, 0));
                canvas.clear();
                canvas.present();
                video.blanked = true;
            }
            let began = Instant::now();
            let top = stack.top();
            let shown = top.layer(&cx, began);
            let visible = shown.unwrap_or(true);
            lift_subtitles(&mut cx, &mut video.sub_lift, visible);
            let dirty = top.dirty();
            let target = &mut video.target;
            let drawn = layer.update(visible, dirty, |pixels| {
                let target = match target {
                    Some(t) => t,
                    None => target.insert(crate::video::controls::Target::new(&creator, w, h)?),
                };
                target.render(&mut canvas, pixels, |c| {
                    // The bars stay see-through over the video.
                    set_view(c, Some((view, &cx.m)), false);
                    let mut frame = Frame {
                        canvas: c,
                        text: &mut text,
                        shapes: &mut shapes,
                        status: &status,
                        covers: &mut covers,
                        art: &mut art,
                        adult_art: &mut adult_art,
                        boxes: None,
                    };
                    // A screen over the video (Options) covers it whole.
                    let drawn = if shown.is_none() {
                        crate::chrome::background(&mut frame, &cx)
                    } else {
                        Ok(())
                    }
                    .and_then(|()| top.draw(&mut frame, &cx));
                    // The whole target is read back.
                    set_view(c, None, false);
                    drawn
                })
            });
            match drawn {
                Ok(()) => {
                    if visible && dirty {
                        frames.add(began.elapsed().as_secs_f32() * 1000.);
                    }
                }
                Err(e) => {
                    log::warn!("Archer Player: controls layer: {e}");
                    video.layer = None;
                    video.failed = true;
                    stack.top().touch();
                }
            }
            continue;
        }
        if let Some(layer) = video.layer.as_mut() {
            layer.hide();
        }
        lift_subtitles(&mut cx, &mut video.sub_lift, false);
        video.blanked = false;
        if stack.top().dirty() {
            let began = Instant::now();
            set_view(&mut canvas, Some((view, &cx.m)), true);
            let mut frame = Frame {
                canvas: &mut canvas,
                text: &mut text,
                shapes: &mut shapes,
                status: &status,
                covers: &mut covers,
                art: &mut art,
                adult_art: &mut adult_art,
                boxes: None,
            };
            crate::chrome::background(&mut frame, &cx)?;
            stack.top().draw(&mut frame, &cx)?;
            canvas.present();
            frames.add(began.elapsed().as_secs_f32() * 1000.);
        }
    }
}

/// The video's controls layer as the loop keeps it: made the first time a
/// video opens, kept for the next one (its surface unmapped between).
#[derive(Default)]
struct VideoLayer<'t> {
    layer: Option<crate::video::Layer>,
    target: Option<crate::video::controls::Target<'t>>,
    /// No layer to be had (no wlr-layer-shell): draw in the window.
    failed: bool,
    /// The window was cleared to black under mpv's.
    blanked: bool,
    /// The subtitles were lifted above the controls (SubLift sent).
    sub_lift: bool,
}

/// Lifts the video's subtitles above the controls while they show, puts
/// them back when they go (the daemon's SubLift; an older one refuses it).
fn lift_subtitles(cx: &mut Cx, lifted: &mut bool, shown: bool) {
    if *lifted == shown {
        return;
    }
    *lifted = shown;
    let permille = if shown {
        crate::screens::video::controls_lift(cx)
    } else {
        0
    };
    if let Err(e) = cx
        .daemon
        .send(archr_player_proto::Command::SubLift { permille })
    {
        log::debug!("Archer Player: subtitles: {e}");
    }
}

/// L2 and R2 (no launcher action, so not a `Button`): a fresh press of
/// either, once per press (`true`), and its release (`false`). Analog
/// triggers send many axis events while held; a press counts again only
/// after the trigger was let go.
#[derive(Default)]
struct Triggers {
    held: [bool; 2],
}

impl Triggers {
    fn read(
        &mut self,
        event: &Event,
        controllers: &archr_ui::controllers::Controllers,
    ) -> Option<(crate::nav::Trigger, bool)> {
        use crate::nav::Trigger;
        use archr_ui::pad::Pad;
        use sdl2::controller::Axis;
        if let Event::ControllerAxisMotion { axis, value, .. } = *event {
            let (slot, t) = match axis {
                Axis::TriggerLeft => (0, Trigger::L2),
                Axis::TriggerRight => (1, Trigger::R2),
                _ => return None,
            };
            // The same threshold as the pad's own (`Pad::pressed`).
            if value <= 19660 {
                let was = std::mem::take(&mut self.held[slot]);
                return was.then_some((t, false));
            }
            if self.held[slot] {
                return None;
            }
        }
        let t = match controllers.pressed(event)? {
            Pad::L2 => Trigger::L2,
            Pad::R2 => Trigger::R2,
            _ => return None,
        };
        if let Event::ControllerAxisMotion { .. } = event {
            self.held[t as usize] = true;
        }
        Some((t, true))
    }
}

/// The next event within `timeout_ms`, looking once a frame (SDL's own wait
/// polls every 1 ms: a thousand wake-ups a second on an idle screen).
fn idle_wait(pump: &mut sdl2::EventPump, timeout_ms: u32) -> Option<Event> {
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    loop {
        if let Some(event) = pump.poll_event() {
            return Some(event);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        std::thread::sleep(left.min(INPUT_TICK));
    }
}
