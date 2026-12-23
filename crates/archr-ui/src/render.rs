//! Grafite presentation at 640×480, scaled by height, with event-driven idle.
pub use crate::text::PreparedText;
use crate::{
    i18n::I18n,
    icons::Glyph,
    layout::{Backdrop, Container, Header, Layout, List, Mark, Scroll, View},
    motion::{Motion, Tween, CROSSFADE, LIFT, SELECT},
    primitives::{crop, gradient, Geometry, Shadow, WHOLE},
    startup::StartupTrace,
    startup_phase,
    state::{App, DataSource, QuickItem, Screen},
    status::{Battery, Status},
    text::{color, Align, Face, Style, TextCache},
    theme::{Rect01, Rgba, ShadowStyle, Theme},
    HintButton,
};
pub use details::Art;
pub use scene::Clip;
pub(crate) mod apps;
mod cheevos;
mod control;
mod details;
mod effects;
mod hero;
mod menu;
pub(crate) use effects::Pop;
mod home;
mod hub;
mod keyboard;
mod look;
mod material;
mod module_row;
mod moonlight;
mod netplay;
mod roms_move;
pub use roms_move::{MoveStage, RomsMove, DOT_STEP};
mod saves;
mod scene;
mod search;
mod toast;
mod usb;
pub(crate) use usb::tone as usb_tone;
mod convert;
mod idle;
mod reports;
mod switcher;

use sdl2::{
    rect::Rect,
    render::{BlendMode, Canvas, Texture, TextureCreator},
    ttf::Sdl2TtfContext,
    video::{Window, WindowContext},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod system_art;
/// The name a system shares its pictures with (`megadrive` → `genesis`).
pub fn shared_system(name: &str) -> Option<&'static str> {
    system_art::shared(name)
}
use system_art::SystemArt;

/// EmulationStation's horizontal container, measured on ES-DE 3.4 at
/// 640x480 and 1024x768: it slides 3.96 font sizes a second at speed 1
/// (`containerScrollSpeed`), with a gap of 6 font sizes before the copy.
const TICKER_SPEED: f32 = 3.96;
const TICKER_GAP: f32 = 6.;
/// Its vertical container rolls 1.07 font sizes a second at speed 1 and
/// comes back to the top fading in.
const ROLL_SPEED: f32 = 1.07;
const ROLL_FADE: f32 = 0.3;

/// How long a text at `pos` pixels, moving `speed` pixels a second, takes
/// to reach its next whole pixel: no frame is drawn for less than a pixel.
fn next_pixel(pos: f32, speed: f32) -> Duration {
    let left = 1. - pos.fract();
    Duration::from_secs_f32((left / speed.max(1.)).clamp(0.004, 1.))
}

/// A text's key for its motion: the text and the width it moves in.
fn text_key(text: &str, width: u32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    width.hash(&mut h);
    h.finish()
}

/// No text is drawn smaller than this many screen pixels, on any screen
/// and at any text size: on a small screen the text keeps it while the
/// design shrinks around it. The one exception is the MangoHud preview, a
/// miniature of the game's overlay, which sets `Frame::floor` to 0 while
/// it draws.
const MIN_TEXT: i32 = 10;

/// Screen pixels per reference pixel: the 640×480 design fits whole, so
/// the same text keeps its size on screens of the same density.
pub fn scale(width: u32, height: u32) -> f32 {
    (width as f32 / 640.).min(height as f32 / 480.)
}

#[derive(Clone, Copy)]
struct Frame {
    width: u32,
    height: u32,
    scale: f32,
    /// User text-size multiplier, applied to every font size.
    text: f32,
    /// The theme's own multiplier and the grid sizes snap to (0: none).
    font: f32,
    grid: f32,
    /// Smallest text, in reference pixels.
    min: f32,
    /// Smallest text, in screen pixels (`MIN_TEXT`; 0 inside a miniature).
    floor: i32,
    now: Instant,
    unix: u64,
}
impl Frame {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            scale: scale(width, height),
            text: 1.,
            font: 1.,
            grid: 0.,
            min: 8.,
            floor: MIN_TEXT,
            now: Instant::now(),
            unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }
    fn from_size((width, height): (u32, u32)) -> Self {
        Self::new(width, height)
    }
    /// Pixels of a theme size: a fraction of the 480 px reference height.
    fn size(self, fraction: f32) -> f32 {
        fraction * 480. * self.scale
    }
    /// The screen in reference pixels: at least 640×480, the longer side
    /// growing with the screen's shape (640×640 on a square screen).
    fn reference(self) -> (f32, f32) {
        (
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        )
    }
    fn px(self, value: f32) -> i32 {
        (value * self.scale).round().max(1.) as i32
    }
    fn row(self, panel: Rect, inset: f32, y: f32, height: f32) -> Rect {
        Rect::new(
            panel.x() + self.px(inset),
            panel.y() + self.px(y),
            panel
                .width()
                .saturating_sub(self.px(inset * 2.) as u32)
                .max(1),
            self.px(height) as u32,
        )
    }
    fn square(self, x: i32, y: i32, side: f32) -> Rect {
        Rect::new(x, y, self.px(side) as u32, self.px(side) as u32)
    }
    fn font_size(self, value: f32) -> u16 {
        let size = value * self.text * self.font;
        // On a grid, sizes snap to its nearest step; the smallest size asked
        // for is the theme's minimum itself, never a step above it.
        let size = if size <= self.min {
            self.min
        } else if self.grid > 0. {
            ((size / self.grid).round().max(1.) * self.grid).max(self.min)
        } else {
            size
        };
        // Nothing under the floor; a miniature (floor 0) shrinks with the
        // screen from the 8 px it has at 640x480.
        let least = if self.floor == 0 {
            (8. * self.scale.min(1.)).round() as i32
        } else {
            self.floor
        };
        self.px(size).clamp(least, 128) as u16
    }
    /// `font_size` before its rounding to whole pixels.
    fn font_size_exact(self, value: f32) -> f32 {
        let px = self.font_size(value);
        let size = value * self.text * self.font;
        if size <= self.min || self.grid > 0. {
            return f32::from(px);
        }
        let exact = size * self.scale;
        // Only where the rounding alone made the pixel size.
        if (exact - f32::from(px)).abs() < 1. {
            exact
        } else {
            f32::from(px)
        }
    }
    /// The smallest size worth asking for, before the text multipliers.
    fn min_size(self) -> f32 {
        // Below the screen-pixel floor every size looks the same.
        let floor = if self.floor == 0 {
            8.
        } else {
            self.floor as f32
        };
        self.min.max(floor / self.scale) / (self.text * self.font)
    }
}
fn localized_error(catalog: &I18n, error: String) -> String {
    if error.starts_with("error.") {
        catalog.text(&error)
    } else {
        error
    }
}

fn selection<T>(selected: bool, normal: T, highlighted: T) -> T {
    if selected {
        highlighted
    } else {
        normal
    }
}

/// List offset of row `i` when `cursor` is the selected row: rows below it
/// make room for the taller pill, and rows after the collections for the divider.
fn slot(
    i: usize,
    cursor: usize,
    collections: usize,
    (pitch, divider, extra): (f32, f32, f32),
) -> f32 {
    i as f32 * pitch
        + if collections > 0 && i >= collections {
            divider
        } else {
            0.
        }
        + if i > cursor { extra } else { 0. }
}

/// Side of the Lucide chevrons that flank a lifted row.
const CHEVRON: f32 = 18.;

/// "Name (detail)" without its trailing parenthetical, when it has one.
fn without_detail(name: &str) -> &str {
    name.strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .map_or(name, |(short, _)| short)
}

/// How much of the move status survives: everything, a compact position, or
/// the name alone.
#[derive(Clone, Copy)]
enum MoveStatus {
    Full,
    Short,
    Name,
}

fn status_text(
    catalog: &I18n,
    name: &str,
    (n, total): (usize, usize),
    status: MoveStatus,
) -> String {
    let key = match status {
        MoveStatus::Full => "move.status",
        MoveStatus::Short => "move.status_short",
        MoveStatus::Name => return name.to_owned(),
    };
    catalog.format(
        key,
        &[
            ("name", name),
            ("n", &n.to_string()),
            ("total", &total.to_string()),
        ],
    )
}

/// A port's compatibility in the game menu: its value and the line under
/// it, which says what automatic decided when an earlier run left a mark.
pub(super) fn compat_texts(app: &App) -> (&'static str, &'static str) {
    match app.selected_compat() {
        ("debian", _) => ("menu.compat_debian", "menu.compat_debian_detail"),
        ("native", _) => ("menu.compat_native", "menu.compat_native_detail"),
        (_, "wanted") => ("menu.compat_auto", "menu.compat_auto_wanted"),
        (_, "no") => ("menu.compat_auto", "menu.compat_auto_no"),
        _ => ("menu.compat_auto", "menu.compat_auto_detail"),
    }
}
/// The catalog key of a quick menu item's name (a module's has its own).
pub(super) fn quick_key(item: &QuickItem) -> &'static str {
    match item {
        QuickItem::Play => "hint.play",
        QuickItem::Favorite => "hint.favorite",
        QuickItem::Details => "menu.details",
        QuickItem::Saves => "menu.saves",
        QuickItem::Shots => "menu.shots",
        QuickItem::Achievements => "menu.achievements",
        QuickItem::Settings => "settings.title",
        QuickItem::Netplay => "netplay.menu",
        QuickItem::Core => "menu.core",
        QuickItem::Mangohud => "menu.mangohud",
        QuickItem::Npu => "menu.npu",
        QuickItem::OutputScale => "menu.output_scale",
        QuickItem::Compat => "menu.compat",
        QuickItem::Restore => "menu.restore",
        QuickItem::Move => "menu.move",
        QuickItem::RestoreOrder => "menu.restore_order",
        QuickItem::Hide => "menu.hide",
        QuickItem::ShowHidden => "menu.show_hidden",
        QuickItem::ForgetRecent => "menu.forget_recent",
        QuickItem::Search => "menu.search",
        QuickItem::Folders => "menu.folders",
        QuickItem::FavoritesFirst => "menu.favorites_first",
        QuickItem::Suspend => "menu.suspend",
        QuickItem::Reboot => "menu.reboot",
        QuickItem::Shutdown => "menu.shutdown",
        QuickItem::Module(_) => "",
        QuickItem::Delete(false) => "menu.delete_game",
        QuickItem::Delete(true) => "menu.delete_port",
    }
}

/// Status text is never ellipsized: full, compact, then the name without its
/// parenthetical, shrinking to 10px, and finally without the position.
fn fit_status(
    name: &str,
    width: u32,
    mut form: impl FnMut(&str, MoveStatus) -> String,
    mut measure: impl FnMut(&str, f32) -> Result<u32, String>,
) -> Result<(String, f32), String> {
    let short = without_detail(name);
    let tries = [
        (name, MoveStatus::Full, 13.),
        (name, MoveStatus::Short, 13.),
    ]
    .into_iter()
    .chain([
        (short, MoveStatus::Full, 13.),
        (short, MoveStatus::Short, 13.),
    ])
    .chain([12., 11., 10.].map(|size| (short, MoveStatus::Short, size)))
    .chain([13., 12., 11., 10.].map(|size| (short, MoveStatus::Name, size)));
    let mut last = (String::new(), 10.);
    for (name, status, size) in tries {
        last = (form(name, status), size);
        if measure(&last.0, size)? <= width {
            break;
        }
    }
    Ok(last)
}

/// Keep system rows single-line; parenthetical detail remains in the artwork
/// panel. Also tells whether the name fits at the size found.
fn fit_system_name(
    name: &str,
    width: u32,
    (mut size, minimum): (f32, f32),
    mut measure: impl FnMut(&str, f32) -> Result<u32, String>,
) -> Result<(&str, f32, bool), String> {
    if measure(name, size)? <= width {
        return Ok((name, size, true));
    }
    let name = without_detail(name);
    while size > minimum && measure(name, size)? > width {
        size = (size - 1.).max(minimum);
    }
    let fits = measure(name, size)? <= width;
    Ok((name, size, fits))
}

struct ListMotion {
    key: String,
    scroll: Tween,
    pill: Tween,
    /// Cursor of the previous frame while a row is lifted, and the neighbour
    /// it displaced, which glides into its new place.
    held: Option<(usize, usize)>,
    swap_row: usize,
    swap: Tween,
}
impl ListMotion {
    fn new() -> Self {
        Self {
            key: String::new(),
            scroll: Tween::new(0., SELECT),
            pill: Tween::new(0., SELECT),
            held: None,
            swap_row: 0,
            swap: Tween::new(0., SELECT),
        }
    }
}
struct StatusLayout {
    pill: Rect,
    wifi: Option<Rect>,
    bluetooth: Option<Rect>,
    clock: Rect,
    battery: Option<Rect>,
    percent: Option<Rect>,
}

impl StatusLayout {
    /// Everything `dy` pixels lower.
    fn moved(self, dy: i32) -> Self {
        let down = |r: Rect| Rect::new(r.x(), r.y() + dy, r.width(), r.height());
        Self {
            pill: down(self.pill),
            wifi: self.wifi.map(down),
            bluetooth: self.bluetooth.map(down),
            clock: down(self.clock),
            battery: self.battery.map(down),
            percent: self.percent.map(down),
        }
    }
}

fn status_layout(
    right: i32,
    header_height: u32,
    scale: f32,
    clock_width: u32,
    // The battery icon, and the width of its number when that shows.
    (battery, number): (bool, Option<u32>),
    (wifi, bluetooth): (bool, bool),
) -> StatusLayout {
    let px = |v: f32| (v * scale).round().max(1.) as u32;
    let radio = |on: bool| if on { px(16.) + px(12.) } else { 0 };
    let width = px(12.) * 2
        + clock_width
        + radio(wifi)
        + radio(bluetooth)
        + if battery { px(12.) + px(24.) } else { 0 }
        + number.map_or(0, |w| px(6.) + w);
    let center = header_height as i32 / 2;
    let pill = Rect::new(
        right - width as i32,
        center - px(26.) as i32 / 2,
        width,
        px(26.),
    );
    let mut x = pill.x() + px(12.) as i32;
    let mut panel = |width: Option<u32>, height: u32, gap: u32| {
        width.map(|w| {
            let rect = Rect::new(x, center - height as i32 / 2, w, height);
            x += (w + gap) as i32;
            rect
        })
    };
    StatusLayout {
        pill,
        wifi: panel(wifi.then_some(px(16.)), px(16.), px(12.)),
        bluetooth: panel(bluetooth.then_some(px(16.)), px(16.), px(12.)),
        clock: panel(Some(clock_width), px(16.), px(12.)).expect("clock is always visible"),
        battery: panel(battery.then_some(px(24.)), px(24.), px(6.)),
        percent: panel(number, px(16.), 0),
    }
}

fn battery_glyph(battery: Battery) -> Glyph {
    if battery.charging {
        Glyph::BatteryCharging
    } else {
        match battery.percent {
            0 => Glyph::Battery,
            1..=25 => Glyph::BatteryLow,
            26..=69 => Glyph::BatteryMedium,
            _ => Glyph::BatteryFull,
        }
    }
}

#[path = "settings/render.rs"]
mod settings_render;

pub struct Ui<'font, 'texture> {
    startup: StartupTrace,
    pub sdl: sdl2::Sdl,
    pub canvas: Canvas<Window>,
    text: Option<TextCache<'font, 'texture>>,
    shadow: Option<Shadow<'texture>>,
    creator: Option<&'texture TextureCreator<WindowContext>>,
    art: Option<SystemArt<'texture>>,
    /// Theme store covers and screenshots, and the ones the page shows now.
    store_art: Option<crate::covers::CoverCache<'texture>>,
    store_wanted: Vec<PathBuf>,
    root: Option<PathBuf>,
    geometry: Geometry,
    status: Option<Status>,
    /// The support chip's text and width, per minutes and language: made
    /// once a minute, not every frame.
    chip_label: Option<(u64, String, String, i32)>,
    list: ListMotion,
    menu_pill: Tween,
    settings_scroll: settings_render::Scroll,
    settings_banner: settings_render::Banner,
    menu_open: bool,
    /// The Start menu's control center has kept the screen it opened on.
    hub_behind: bool,
    /// Where this frame drew the focused item of the browsing screen: a
    /// context menu (`[menu]`) stands beside it.
    focus_at: Option<Rect>,
    /// The lifted focus (`focus = "lift"`) of shelves and grids: what it
    /// lifts (a key of the item) and how far it has grown, so a new focus
    /// rises on the theme's motion instead of popping up.
    lift: (Option<u64>, Tween),
    /// Each settings switch's last state and its knob's position.
    switches: std::collections::BTreeMap<crate::settings::Id, Tween>,
    cover_key: Option<PathBuf>,
    cover_visible: bool,
    cover_fade: Tween,
    details_wrap: details::Wrapped,
    /// Description lines below the details view, for the host's scroll limit.
    pub details_overflow: usize,
    /// The clip a free screen's `video` element asks for, for the host's
    /// player: set by each frame that draws one.
    pub scene_clip: Option<Clip>,
    /// Achievements that fit one page of the list, for the host's paging.
    pub achievements_page: usize,
    /// States per page of the Saves list, and the Screenshots grid's
    /// columns and pictures per page, for the host's paging.
    pub saves_page: usize,
    pub shots_grid: (usize, usize),
    /// Where the Screenshots grid's second section (the older pictures)
    /// starts on a row of its own, when the theme groups them.
    pub shots_split: Option<usize>,
    /// The active view and the theme it was resolved from.
    view: Option<(Theme, std::rc::Rc<View>)>,
    /// The theme's `no_media` rule for its view in use, and the views it
    /// leads to, made once.
    no_media: Option<(Theme, Option<(Vec<String>, String)>)>,
    no_media_views: std::collections::HashMap<String, std::rc::Rc<View>>,
    /// A theme that reshapes Settings, and itself as Settings draw it
    /// (`settings_render::lit`): the focus lit, the text on it kept.
    settings_look: Option<(Theme, Theme)>,
    animating: bool,
    /// Origin of looping animations such as the search dots.
    born: Instant,
    /// Look-and-feel choices: text-size multiplier and how much things move.
    pub text_scale: f32,
    /// The letter on the control of the A, B, X and Y actions, for hints.
    pub face_letters: [char; 4],
    /// A free screen's hints element, while its hints are drawn: their
    /// colors and style over the theme's.
    hint_ink: Option<crate::layout::Hints>,
    /// The details' buttons in a theme's face (both weights).
    actions_face: Option<Face>,
    /// A theme's buttons end at their box's right side (`align = "right"`).
    actions_right: bool,
    /// A theme's buttons' focus as its list's mark (`ActionsLook::selected_bar`).
    actions_bar: Option<[f32; 2]>,
    /// A free screen's list: its face, alignment and selected picture.
    list_look: Option<scene::ListLook>,
    motion: Motion,
    /// The theme's shadow under panels and its console picture scaling.
    shadow_style: ShadowStyle,
    soft: crate::primitives::SoftLook,
    /// The theme's `title_tracking` (em) while drawing its screens.
    tracking: f32,
    /// The theme's `caps_tracking` (em), and whether the label being
    /// drawn is small capitals that take it.
    caps: (f32, bool),
    /// A clock that stands still (`pin_clock`): captures and tests only.
    pinned: Option<(Instant, u64)>,
    pixel_art: bool,
    /// The list cursor's blink phase as last drawn; None when nothing blinks.
    blink: Option<bool>,
    /// Texts that slide or roll in their box (EmulationStation's marquee
    /// and container): each one's key, when it came and when it was last
    /// drawn; `motion_wake`, the soonest one moves again (the frame's time
    /// while one moves), when the loop must draw.
    motions: Vec<(u64, Instant, Instant)>,
    motion_wake: Option<Instant>,
    effects: effects::Effects<'texture>,
    look: look::Look<'texture>,
    scene_cache: scene::SceneCache<'texture>,
    materials: material::Materials<'texture>,
    has_presented: bool,
    frame: Frame,
    /// The screen area of the composition being staged, if any.
    stage: Option<Rect>,
    pub catalog: I18n,
    pub loading: bool,
    pub banner: Option<String>,
    /// A USB adapter just plugged (Dongle-aviso), over any screen.
    pub dongle: Option<crate::usb::Card>,
    /// Toasts (Avisos) in a top corner, over any screen; never input.
    pub toasts: crate::toast::Toasts,
    pub screenshot: Option<PathBuf>,
    /// Open Netplay lobby; it replaces the browsing screens while present.
    pub lobby: Option<crate::netplay::Lobby>,
    pub transition: Option<String>,
    pub moonlight: Option<crate::moonlight::State>,
    /// The idle screen (Inatividade): drawn alone while the host sets it.
    pub idle: Option<crate::idle::View>,
    /// The open app (API 4); the main loop owns and changes it here.
    pub app: Option<crate::apps::Session>,
    /// The modules as the frame being drawn sees them (`App::modules`):
    /// the Modules row draws their icons and texts.
    modules: std::sync::Arc<crate::modules::View>,
    /// Active theme directory; its `systems/` folder holds console images.
    pub theme_dir: Option<PathBuf>,
    /// Root-mapped installed default theme: icons and console images the
    /// selected theme does not bring come from here.
    pub default_theme_dir: Option<PathBuf>,
}
impl<'font, 'texture> Ui<'font, 'texture> {
    /// The next screen opens as if new: its list or grid scrolled from
    /// the top, as a theme's captures are taken (one screen per start).
    pub fn forget_scroll(&mut self) {
        self.list.key.clear();
    }

    pub fn new(width: u32, height: u32, windowed: bool) -> Result<Self, String> {
        Self::new_traced(width, height, windowed, StartupTrace::default())
    }
    pub fn new_traced(
        width: u32,
        height: u32,
        windowed: bool,
        trace: StartupTrace,
    ) -> Result<Self, String> {
        let sdl = sdl2::init()?;
        let video = sdl.video()?;
        startup_phase!(trace, "SDL_Init video");
        Self::with_video(sdl, video, (width, height), windowed, trace)
    }
    pub fn with_video(
        sdl: sdl2::Sdl,
        video: sdl2::VideoSubsystem,
        (width, height): (u32, u32),
        windowed: bool,
        trace: StartupTrace,
    ) -> Result<Self, String> {
        let gl_window = video.current_video_driver() != "dummy";
        if gl_window {
            // Normal priority preserves an explicit SDL_RENDER_DRIVER override.
            sdl2::hint::set("SDL_RENDER_DRIVER", "opengles2");
            let gl = video.gl_attr();
            gl.set_context_profile(sdl2::video::GLProfile::GLES);
            gl.set_context_version(2, 0);
            gl.set_depth_size(0);
            gl.set_stencil_size(0);
            gl.set_multisample_buffers(0);
            gl.set_multisample_samples(0);
        }
        let mut builder = video.window("archr-launcher", width, height);
        builder.position_centered();
        if gl_window {
            builder.opengl();
        }
        if !windowed {
            builder.fullscreen_desktop();
        }
        let window = builder.build().map_err(|e| e.to_string())?;
        startup_phase!(trace, "window creation");
        let renderer = window.into_canvas();
        let mut canvas = if video.current_video_driver() == "dummy" {
            renderer.software()
        } else {
            renderer.accelerated().present_vsync()
        }
        .build()
        .map_err(|e| e.to_string())?;
        startup_phase!(trace, "renderer / GL context creation");
        canvas.set_blend_mode(BlendMode::Blend);
        Ok(Self {
            startup: trace,
            sdl,
            canvas,
            text: None,
            shadow: None,
            creator: None,
            art: None,
            store_art: None,
            store_wanted: Vec::new(),
            root: None,
            geometry: Geometry::new(),
            status: None,
            chip_label: None,
            list: ListMotion::new(),
            menu_pill: Tween::new(0., SELECT),
            settings_scroll: settings_render::Scroll::default(),
            settings_banner: settings_render::Banner::default(),
            menu_open: false,
            hub_behind: false,
            focus_at: None,
            lift: (None, Tween::new(1., LIFT)),
            switches: std::collections::BTreeMap::new(),
            lobby: None,
            cover_key: None,
            cover_visible: false,
            cover_fade: Tween::new(0., CROSSFADE),
            details_wrap: details::Wrapped::default(),
            details_overflow: 0,
            scene_clip: None,
            achievements_page: 1,
            saves_page: 1,
            shots_grid: (1, 1),
            shots_split: None,
            view: None,
            no_media: None,
            no_media_views: std::collections::HashMap::new(),
            settings_look: None,
            animating: false,
            born: Instant::now(),
            text_scale: 1.,
            face_letters: ['A', 'B', 'X', 'Y'],
            hint_ink: None,
            actions_face: None,
            actions_right: false,
            actions_bar: None,
            list_look: None,
            motion: Motion::On,
            shadow_style: ShadowStyle::Soft,
            soft: Default::default(),
            tracking: 0.,
            caps: (0., false),
            pinned: None,
            pixel_art: false,
            blink: None,
            motions: Vec::new(),
            motion_wake: None,
            effects: effects::Effects::default(),
            look: look::Look::default(),
            scene_cache: scene::SceneCache::default(),
            materials: material::Materials::default(),
            has_presented: false,
            frame: Frame::new(width, height),
            stage: None,
            catalog: I18n::default(),
            loading: false,
            banner: None,
            dongle: None,
            toasts: Default::default(),
            screenshot: None,
            transition: None,
            moonlight: None,
            idle: None,
            app: None,
            modules: Default::default(),
            theme_dir: None,
            default_theme_dir: None,
        })
    }
    pub fn configure(
        &mut self,
        ttf: &'font Sdl2TtfContext,
        creator: &'texture TextureCreator<WindowContext>,
        theme: &Theme,
        root: Option<&Path>,
    ) -> Result<(), String> {
        let default = self.default_theme_dir.clone().unwrap_or_else(|| {
            root.unwrap_or(Path::new("/"))
                .join(crate::theme::DEFAULT_THEME_DIR.trim_start_matches('/'))
        });
        let paths = font_paths(theme, root, &default);
        let mut prepared = PreparedText::new(ttf, paths, self.startup);
        prepared.prepare_icons(
            self.theme_dir.as_deref(),
            &self.default_theme_dir.as_ref().map_or_else(
                || PathBuf::from(crate::icons::DEFAULT_ICONS_DIR),
                |dir| dir.join("icons"),
            ),
            [],
        );
        self.configure_prepared(creator, prepared, root)
    }
    pub fn configure_prepared(
        &mut self,
        creator: &'texture TextureCreator<WindowContext>,
        mut prepared: PreparedText<'font>,
        root: Option<&Path>,
    ) -> Result<(), String> {
        self.frame = self.fresh_frame()?;
        self.frame.text = self.text_scale;
        self.creator = Some(creator);
        self.root = root.map(Path::to_path_buf);
        self.art = None;
        self.shadow = prepared
            .shadow
            .take()
            .map(|surface| Shadow::from_surface(creator, surface))
            .transpose()?;
        if self.shadow.is_some() {
            startup_phase!(self.startup, "shadow texture");
        }
        let text = TextCache::from_prepared(creator, prepared)?;
        self.text = Some(text);
        self.status = Some(Status::new(root, Instant::now()));
        startup_phase!(self.startup, "status initialization");
        Ok(())
    }
    /// Draws from now on as at `now`, `unix` seconds since the epoch: what
    /// prints a date or runs a timer comes out the same on every run, and
    /// nothing times out. For captures and tests.
    pub fn pin_clock(&mut self, now: Instant, unix: u64) {
        self.pinned = Some((now, unix));
    }
    /// The caches' sizes, for a soak test: what may grow as a session goes.
    pub fn cache_stats(&self) -> String {
        let (badges, icons, svgs) = self.text.as_ref().map_or((0, 0, 0), TextCache::pictures);
        let covers =
            |c: Option<&crate::covers::CoverCache<'_>>| c.map_or_else(|| "-".into(), |c| c.stats());
        format!(
            "texts {} ({} KiB) badges {badges} icons {icons} svgs {svgs} | motions {} toasts {} | art {} store {} | {} | {}",
            self.text.as_ref().map_or(0, TextCache::kept),
            self.text.as_ref().map_or(0, TextCache::kept_bytes) >> 10,
            self.motions.len(),
            self.toasts.counts(),
            covers(self.art.as_ref().map(SystemArt::covers)),
            covers(self.store_art.as_ref()),
            self.scene_cache.stats(),
            self.materials.stats()
        )
    }
    /// The console pictures the screens asked for have all loaded: a
    /// capture taken now shows them. For captures and tests.
    pub fn pictures_idle(&self) -> bool {
        self.art.as_ref().is_none_or(SystemArt::idle) && self.scene_cache.idle() && self.look_idle()
    }
    /// The time this frame is drawn at: now, or the pinned clock.
    fn now(&self) -> Instant {
        self.pinned.map_or_else(Instant::now, |(now, _)| now)
    }
    /// This frame's screen and time.
    fn fresh_frame(&self) -> Result<Frame, String> {
        let mut frame = Frame::from_size(self.canvas.output_size()?);
        if let Some((now, unix)) = self.pinned {
            (frame.now, frame.unix) = (now, unix);
        }
        Ok(frame)
    }
    /// Replaces the status bar's source (see `Status::frozen`).
    pub fn set_status(&mut self, status: Status) {
        self.status = Some(status);
    }
    pub fn wifi_enabled(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.wifi.radio())
    }
    pub fn bluetooth_enabled(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.bluetooth.radio())
    }
    /// The radios the console has now (the Start menu's switches).
    /// The remote support session, as the status worker read it.
    pub fn support(&self) -> Option<&crate::support::Support> {
        self.status.as_ref()?.support.as_ref()
    }
    /// A Wi-Fi network is joined.
    pub fn online(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| s.wifi == crate::status::Radio::Connected)
    }
    pub fn radios(&self) -> crate::status::Radios {
        self.status.as_ref().map(|s| s.radios).unwrap_or_default()
    }
    /// See `Status::take_joined`.
    pub fn take_wifi_change(&mut self) -> Option<bool> {
        self.status.as_mut()?.take_joined()
    }
    /// The Wi-Fi network the status names (the one iwd joined, #90).
    pub fn wifi_network(&self) -> Option<String> {
        let network = self.status.as_ref()?.network.as_ref()?;
        Some(network.0.clone()).filter(|name| !name.is_empty())
    }
    pub fn wifi_refresh_signal(&self) -> Option<impl FnOnce() + Send + 'static> {
        self.status.as_ref().and_then(|s| s.refresh_signal())
    }
    /// Called before applying input: finish old targets, never queue gestures.
    pub fn snap_animations(&mut self) {
        self.scene_cache.snap();
        self.list.scroll.snap();
        self.list.pill.snap();
        self.list.swap.snap();
        self.menu_pill.snap();
        self.settings_scroll.tween.snap();
        self.settings_banner.fade.snap();
        for switch in self.switches.values_mut() {
            switch.snap();
        }
        self.cover_fade.snap();
        self.lift.1.snap();
        self.effects.snap();
    }
    pub fn motion(&self) -> Motion {
        self.motion
    }
    /// Full motion, short fades only, or everything instant.
    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
        for tween in [
            &mut self.list.scroll,
            &mut self.list.pill,
            &mut self.list.swap,
            &mut self.menu_pill,
            &mut self.settings_scroll.tween,
        ] {
            tween.set_duration(motion.travel(SELECT));
        }
        self.cover_fade.set_duration(motion.fade(CROSSFADE));
        self.settings_banner
            .fade
            .set_duration(motion.fade(crate::motion::NOTICE));
        self.switches.clear();
    }
    pub fn animating(&self) -> bool {
        self.animating
    }
    /// Milliseconds until a still text starts to slide or roll again (0
    /// while one moves); the loop sleeps no longer.
    pub fn wake_ms(&self, now: Instant) -> u32 {
        self.motion_wake.map_or(u32::MAX, |at| {
            at.saturating_duration_since(now)
                .as_millis()
                .min(u128::from(u32::MAX)) as u32
        })
    }
    /// When the text `key` came (now, the first time it is drawn); texts
    /// not drawn for half a second are forgotten.
    fn motion_since(&mut self, key: u64) -> Instant {
        let now = self.frame.now;
        if let Some(m) = self.motions.iter_mut().find(|m| m.0 == key) {
            m.2 = now;
            return m.1;
        }
        self.motions
            .retain(|m| now.saturating_duration_since(m.2) < Duration::from_millis(500));
        self.motions.push((key, now, now));
        now
    }
    /// The loop draws again at `at` (now: the next frame).
    fn wake_at(&mut self, at: Instant) {
        self.motion_wake = Some(self.motion_wake.map_or(at, |w| w.min(at)));
    }
    /// Timer work, separate from rendering; sysfs refresh is rate limited.
    /// The USB advice's sequence, to notice that it changed.
    pub fn usb_seq(&self) -> u64 {
        self.status.as_ref().map_or(0, Status::usb_seq)
    }
    pub fn tick(&mut self) -> bool {
        // Artwork loading starts after the first frame, never before it.
        let created = self.art.is_none() && self.creator.is_some();
        self.ensure_art();
        let art = self.art.as_mut().is_some_and(SystemArt::tick);
        let store = self.store_tick();
        let now = self.now();
        let status = self.status.as_mut().is_some_and(|s| s.poll(now));
        if let Some(card) = self.status.as_mut().and_then(Status::take_announcement) {
            self.dongle = Some(card);
        }
        let blink = self.blink.is_some_and(|on| on != self.blink_on(now));
        let marquee = self.motion_wake.is_some_and(|at| at <= now);
        let look = self.look_tick();
        let scene = self.scene_cache.poll();
        let toasts = self.toasts.tick(now);
        created || art || store || status || blink || marquee || look || scene || toasts
    }
    /// Loads what the theme store page asked for, sized for its largest box.
    fn store_tick(&mut self) -> bool {
        if self.store_wanted.is_empty() {
            return false;
        }
        let Some(creator) = self.creator else {
            return false;
        };
        let (w, h) = (self.px(324.) as u32, self.px(243.) as u32);
        let cache = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
        let art = self.store_art.get_or_insert_with(|| {
            crate::covers::CoverCache::new(
                creator,
                cache.join("storage/.cache/archr-launcher/thumbs"),
                w,
                h,
            )
        });
        art.request(&self.store_wanted);
        art.poll()
    }
    fn px(&self, value: f32) -> i32 {
        self.frame.px(value)
    }
    /// Corners, borders, shadows and motion: the theme's, or the default
    /// in Settings, where the theme only colors, fonts and icons.
    fn finish(&mut self, theme: &Theme, settings: bool) {
        self.tracking = if settings { 0. } else { theme.title_tracking };
        self.caps = (if settings { 0. } else { theme.caps_tracking }, false);
        if settings {
            self.geometry.style(1., self.px(1.) as u32);
            self.shadow_style = ShadowStyle::Soft;
            self.soft = Default::default();
        } else {
            let border = self.px(theme.border_width).max(1) as u32;
            self.geometry.style(theme.corners, border);
            self.shadow_style = theme.shadow;
            self.soft = crate::primitives::SoftLook {
                color: theme.shadow_color,
                blur: theme.shadow_blur.map(|f| self.frame.size(f)),
                offset: theme.shadow_offset.map(|f| self.frame.size(f)),
            };
        }
        crate::motion::set_steps(!settings && theme.steps);
        // The spring moves things: only with Animations fully on.
        crate::motion::set_spring(
            !settings
                && theme.motion == crate::theme::MotionStyle::Spring
                && self.motion == Motion::On,
        );
    }
    /// Whether a blinking cursor shows at `now`: half a second on, half off;
    /// steady when animations are off.
    fn blink_on(&self, now: Instant) -> bool {
        self.motion == Motion::Off
            || (now.saturating_duration_since(self.born).as_millis() / 500).is_multiple_of(2)
    }
    /// The layout of `theme`'s active view, resolved once per theme change.
    fn view(&mut self, theme: &Theme) -> std::rc::Rc<View> {
        if self.view.as_ref().is_none_or(|(seen, _)| seen != theme) {
            self.view = Some((
                theme.clone(),
                std::rc::Rc::new(theme.view(&theme.active_view)),
            ));
            self.scene_cache.list = None;
            self.scene_cache.systems.clear();
        }
        self.view.as_ref().expect("resolved view").1.clone()
    }
    /// The view the games screen of `backdrop`'s system is drawn with: the
    /// theme's other view when that system has none of the pictures its
    /// view needs (`no_media`), else the one in use.
    fn view_on(
        &mut self,
        theme: &Theme,
        backdrop: &Screen,
        data: &dyn DataSource,
    ) -> std::rc::Rc<View> {
        let system = match backdrop {
            Screen::Games { system, .. } | Screen::Details { system, .. } => system.clone(),
            _ => return self.view(theme),
        };
        let other = match &self.no_media {
            Some((seen, rule)) if seen == theme => rule.clone(),
            _ => {
                let rule = theme.no_media(&theme.active_view);
                self.no_media = Some((theme.clone(), rule.clone()));
                self.no_media_views.clear();
                rule
            }
        };
        let Some((media, view)) = other else {
            return self.view(theme);
        };
        let games = data.games(&system);
        let has = games.iter().any(|g| {
            media.iter().any(|m| match m.as_str() {
                "cover" => g.image.is_some(),
                "screenshot" => g.details.screenshot.is_some(),
                "logo" => g.details.logo.is_some(),
                "video" => g.video.is_some(),
                _ => false,
            })
        });
        if has || games.is_empty() {
            return self.view(theme);
        }
        if let Some(found) = self.no_media_views.get(&view) {
            return found.clone();
        }
        let found = std::rc::Rc::new(theme.view(&view));
        self.no_media_views.insert(view, found.clone());
        found
    }
    /// A theme rectangle on this screen.
    fn area(&self, rect: Rect01) -> Rect {
        pixels(rect, self.frame.width, self.frame.height)
    }
    /// `text` in `panel` as EmulationStation draws a line too long for it:
    /// cut at its edge, no "…"; with `marquee`, it waits, slides left to
    /// its end, waits and starts again.
    fn cut_label(
        &mut self,
        text: &str,
        (face, size, color): (Face, f32, Rgba),
        panel: Rect,
        align: Align,
        (marquee, container): (bool, Option<Container>),
    ) -> Result<(), String> {
        let wide = self.measure(text, face, size)? as i32;
        if wide <= panel.width() as i32 {
            return self.label_aligned(text, (face, size, color), panel, align);
        }
        // At rest, a letter that does not fit whole is left out, as
        // EmulationStation cuts its rows (no half glyph at the edge).
        if !marquee {
            let mut fit = text.len();
            while fit > 0 {
                let part = &text[..fit];
                if self.measure(part, face, size)? as i32 <= panel.width() as i32 {
                    return self.label_aligned(part, (face, size, color), panel, align);
                }
                fit = text[..fit].char_indices().last().map_or(0, |(i, _)| i);
            }
        }
        let over = wide - panel.width() as i32;
        // EmulationStation's container: the line and a copy of it after a
        // gap go round, then it waits again (`ticker`: the copy's place).
        let mut ticker = None;
        let offset = if marquee {
            let now = self.frame.now;
            let since = self.motion_since(text_key(text, panel.width()));
            let t = now.saturating_duration_since(since).as_secs_f32();
            match container {
                Some(c) => {
                    let font = f32::from(self.frame.font_size(size));
                    let gap = (font * TICKER_GAP).round();
                    let speed = (c.speed * TICKER_SPEED * font).max(1.);
                    let travel = (wide as f32 + gap) / speed;
                    let cycle = c.delay + travel;
                    let at = t % cycle;
                    let shift = ((at - c.delay).max(0.) * speed).round() as i32;
                    if at < c.delay {
                        let left = c.delay - at;
                        self.wake_at(now + Duration::from_secs_f32(left));
                    } else {
                        // Drawn again when it has moved a whole pixel.
                        self.wake_at(now + next_pixel((at - c.delay) * speed, speed));
                    }
                    ticker = Some(wide + gap as i32);
                    shift
                }
                None => {
                    let speed = 40. * self.frame.scale;
                    let travel = over as f32 / speed.max(1.);
                    let cycle = 1.5 + travel + 1.;
                    let t = t % cycle;
                    match t {
                        t if t < 1.5 => self.wake_at(now + Duration::from_secs_f32(1.5 - t)),
                        t if t < 1.5 + travel => {
                            self.wake_at(now + next_pixel((t - 1.5) * speed, speed))
                        }
                        t => self.wake_at(now + Duration::from_secs_f32(cycle - t)),
                    }
                    ((t - 1.5).clamp(0., travel) * speed).round() as i32
                }
            }
        } else {
            0
        };
        let outer = self.canvas.clip_rect();
        let clip = match outer {
            sdl2::render::ClippingRect::Some(o) => {
                o.intersection(panel)
                    .unwrap_or(Rect::new(panel.x(), panel.y(), 1, 1))
            }
            sdl2::render::ClippingRect::Zero => return Ok(()),
            sdl2::render::ClippingRect::None => panel,
        };
        self.canvas.set_clip_rect(clip);
        let wide_rect = Rect::new(
            panel.x() - offset,
            panel.y(),
            wide as u32 + 4,
            panel.height(),
        );
        let mut drawn = self.label_aligned(text, (face, size, color), wide_rect, Align::Left);
        if let (Some(step), true) = (ticker, drawn.is_ok()) {
            let next = Rect::new(
                wide_rect.x() + step,
                panel.y(),
                wide as u32 + 4,
                panel.height(),
            );
            if next.x() < panel.right() {
                drawn = self.label_aligned(text, (face, size, color), next, Align::Left);
            }
        }
        self.canvas.set_clip_rect(outer);
        drawn
    }
    fn label(&mut self, text: &str, style: (Face, f32, Rgba), panel: Rect) -> Result<(), String> {
        self.label_aligned(text, style, panel, Align::Left)
    }
    /// `text` in small capitals, spaced by the theme's `caps_tracking`.
    fn caps_label(
        &mut self,
        text: &str,
        style: (Face, f32, Rgba),
        panel: Rect,
        align: Align,
    ) -> Result<(), String> {
        self.caps.1 = true;
        let drawn = self.label_aligned(&text.to_uppercase(), style, panel, align);
        self.caps.1 = false;
        drawn
    }
    fn label_aligned(
        &mut self,
        text: &str,
        (face, size, color): (Face, f32, Rgba),
        panel: Rect,
        align: Align,
    ) -> Result<(), String> {
        let px = self.frame.font_size(size);
        let tracking = match self.caps {
            (em, true) => (em * f32::from(px) * 64.).round() as i16,
            _ => self.tracking(size, px),
        };
        let mut style = Style {
            face,
            size: px,
            color,
            tracking,
        };
        let outline = self.outline();
        let text_cache = self
            .text
            .as_mut()
            .ok_or_else(|| self.catalog.text("error.font_init"))?;
        if let Some((ring, width)) = outline {
            // The text again in the outline color, shifted all around it.
            let edge = Style {
                color: Rgba {
                    a: color.a,
                    ..ring.color
                },
                ..style
            };
            for step in 1..=width {
                for (dx, dy) in [
                    (-1, -1),
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                ] {
                    let at = Rect::new(
                        panel.x() + dx * step,
                        panel.y() + dy * step,
                        panel.width(),
                        panel.height(),
                    );
                    text_cache
                        .draw(&mut self.canvas, text, edge, at, align)
                        .map_err(|e| localized_error(&self.catalog, e))?;
                }
            }
            style.color = ring.ink.map_or(color, |ink| Rgba { a: color.a, ..ink });
        }
        text_cache
            .draw(&mut self.canvas, text, style, panel, align)
            .map_err(|e| localized_error(&self.catalog, e))
    }
    fn packed_label(
        &mut self,
        text: &str,
        style: (Face, f32, Rgba),
        (right, y, h): (i32, i32, u32),
        cap: u32,
        align: Align,
    ) -> Result<i32, String> {
        let w = self.measure(text, style.0, style.1)?.min(cap);
        let left = right - w as i32;
        self.label_aligned(text, style, Rect::new(left, y, w, h), align)?;
        Ok(left)
    }
    fn measure(&mut self, text: &str, face: Face, size: f32) -> Result<u32, String> {
        let px = self.frame.font_size(size);
        let exact = self.frame.font_size_exact(size);
        let tracking = self.tracking(size, px);
        self.text
            .as_mut()
            .ok_or_else(|| self.catalog.text("error.font_init"))?
            .measure(text, face, (px, exact), tracking)
            .map_err(|e| localized_error(&self.catalog, e))
    }
    /// The theme's `title_tracking` for text of `size` reference pixels
    /// drawn `px` tall, in 1/64 pixel: titles (`TITLE_SIZE` and up) only;
    /// body text keeps the font's own spacing.
    fn tracking(&self, size: f32, px: u16) -> i16 {
        tracking_for(self.tracking, size, px)
    }
    fn rounded(
        &mut self,
        rect: Rect,
        radius: f32,
        fill: Rgba,
        border: Option<Rgba>,
    ) -> Result<(), String> {
        self.geometry
            .rounded(&mut self.canvas, rect, radius, fill, border)
    }
    fn panel(&mut self, rect: Rect, radius: f32, fill: Rgba, border: Rgba) -> Result<(), String> {
        self.panel_named("panel", rect, radius, (fill, border))
    }
    /// A raised box, or the theme's `name` frame over it.
    fn panel_named(
        &mut self,
        name: &str,
        rect: Rect,
        radius: f32,
        (fill, border): (Rgba, Rgba),
    ) -> Result<(), String> {
        if self.framed(name, rect)? {
            return Ok(());
        }
        self.cast_shadow(rect, radius)?;
        self.rounded(rect, radius, fill, Some(border))
    }
    /// What a raised box casts under it, in the theme's shadow style.
    fn cast_shadow(&mut self, rect: Rect, radius: f32) -> Result<(), String> {
        if self.shadow.is_none() {
            if let Some(creator) = self.creator {
                self.shadow = Some(Shadow::new(creator)?);
                startup_phase!(self.startup, "shadow texture");
            }
        }
        match (self.shadow_style, &mut self.shadow) {
            (ShadowStyle::Soft, Some(shadow)) => {
                shadow.draw(&mut self.canvas, rect, self.frame.scale, radius, self.soft)?
            }
            (ShadowStyle::Hard, _) => {
                let offset = self.px(4.);
                let block = Rect::new(
                    rect.x() + offset,
                    rect.y() + offset,
                    rect.width(),
                    rect.height(),
                );
                self.rounded(
                    block,
                    radius,
                    Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 150,
                    },
                    None,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
    fn icon(&mut self, glyph: Glyph, panel: Rect, ink: Rgba) -> Result<(), String> {
        self.icon_turned(glyph, panel, ink, 0.)
    }
    fn icon_turned(
        &mut self,
        glyph: Glyph,
        panel: Rect,
        ink: Rgba,
        angle: f64,
    ) -> Result<(), String> {
        let text = self
            .text
            .as_mut()
            .ok_or_else(|| self.catalog.text("error.font_init"))?;
        text.draw_icon(&mut self.canvas, glyph, panel, ink, angle)
    }
    /// A module's icon: its own SVG, else a shipped glyph by Lucide name,
    /// else the puzzle piece.
    fn module_icon(
        &mut self,
        (svg, name): (Option<&str>, &str),
        panel: Rect,
        ink: Rgba,
    ) -> Result<(), String> {
        match svg {
            Some(svg) => {
                let text = self
                    .text
                    .as_mut()
                    .ok_or_else(|| self.catalog.text("error.font_init"))?;
                text.draw_svg(&mut self.canvas, svg, panel, ink)
            }
            None => self.icon(Glyph::named(name).unwrap_or(Glyph::Puzzle), panel, ink),
        }
    }
    /// The ArcherOS logo (symbol and wordmark, 1080 by 290) fitted in
    /// `panel` and centred, in its own colours: the light version (dark
    /// wordmark) on a light ground.
    pub(crate) fn brand_logo(&mut self, panel: Rect, light_ground: bool) -> Result<(), String> {
        const DARK: &str = include_str!("brand/ArcherOS.svg");
        const LIGHT: &str = include_str!("brand/ArcherOS-light.svg");
        let svg = if light_ground { LIGHT } else { DARK };
        // SDL_image keeps the drawing's aspect: the picture comes back
        // `width` by its own height, drawn at exactly that size.
        let width = panel.width().min(panel.height() * 1080 / 290).max(1);
        let height = (width * 290 / 1080).max(1);
        let x = panel.x() + (panel.width() as i32 - width as i32) / 2;
        let y = panel.y() + (panel.height() as i32 - height as i32) / 2;
        let text = self
            .text
            .as_mut()
            .ok_or_else(|| self.catalog.text("error.font_init"))?;
        text.draw_svg(
            &mut self.canvas,
            svg,
            Rect::new(x, y, width, height),
            Rgba { r: 255, g: 255, b: 255, a: 255 },
        )
    }
    fn divider(&mut self, x: i32, y: i32, w: u32, c: Rgba) -> Result<(), String> {
        self.canvas.set_draw_color(color(c));
        self.canvas.fill_rect(Rect::new(x, y, w, 1))
    }
    pub fn draw(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        cover: Option<&Texture<'_>>,
    ) -> Result<(), String> {
        let art = Art {
            cover,
            ..Art::default()
        };
        self.draw_with_settings(app, data, theme, art, None)
    }
    pub fn draw_with_settings(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
        settings: Option<&crate::settings::Settings>,
    ) -> Result<(), String> {
        let began = std::time::Instant::now();
        self.frame = self.fresh_frame()?;
        self.frame.text = self.text_scale;
        self.scene_cache.begin_frame();
        self.modules = app.modules.clone();
        let now = self.frame.now;
        self.canvas.set_draw_color(color(theme.background));
        self.canvas.clear();
        self.store_wanted.clear();
        self.scene_clip = None;
        self.motion_wake = None;
        self.finish(
            theme,
            settings.is_some() && !theme.screens.settings.themed(),
        );
        (self.pixel_art, self.blink) = (theme.pixel_art, None);
        (self.frame.font, self.frame.grid, self.frame.min) =
            (theme.font_scale, theme.font_grid, theme.font_min);
        if let Some(text) = &mut self.text {
            text.set_smoothing(theme.font_smoothing);
            text.set_hinting(theme.font_hinting);
        }
        // The idle screen is alone on the screen: no toast, card or banner
        // over it, nothing that moves.
        if let Some(view) = self.idle.take() {
            self.finish(theme, true);
            let drawn = self.idle_screen(&view, &art);
            self.idle = Some(view);
            drawn?;
            self.animating = false;
            self.capture()?;
            self.canvas.present();
            frame_stats::frame(began);
            self.has_presented = true;
            return Ok(());
        }
        let browsing = self.lobby.is_none() && self.moonlight.is_none() && settings.is_none();
        // Any other screen between: the next control center keeps it anew.
        let kept_behind = std::mem::take(&mut self.hub_behind);
        self.focus_at = None;
        self.look(theme, browsing);
        if let Some(art) = &mut self.art {
            art.set_apps(data.apps());
        }
        if let Some(lobby) = self.lobby.take() {
            let tall = self.frame.reference().1;
            let drawn = self.staged((640., tall), |ui| ui.lobby_page(&lobby, theme));
            self.lobby = Some(lobby);
            drawn?;
            self.animating = false;
        } else if let Some(moonlight) = self.moonlight.take() {
            let tall = self.frame.reference().1;
            let result = self.staged((640., tall), |ui| ui.moonlight_page(&moonlight, theme));
            self.moonlight = Some(moonlight);
            result?;
            self.animating = false;
        } else if let Some(settings) = settings {
            self.settings_page(settings, theme)?;
            self.animating = self.settings_scroll.tween.active(now)
                || self.settings_banner.busy(now)
                || self.switches.values().any(|knob| knob.active(now))
                // Search and busy dots loop for as long as the work runs.
                || ((settings.searching()
                    || settings.updates.working()
                    || settings.pending.is_some())
                    && self.motion != Motion::Off);
        } else if let Some(session) = self.app.take() {
            let drawn = self.app_page(&session, data, theme, art);
            self.app = Some(session);
            drawn?;
            self.animating = self.list.scroll.active(now)
                || self.list.pill.active(now)
                || self.cover_fade.active(now)
                || (self.app.as_ref().is_some_and(|s| s.busy.is_some())
                    && self.motion != Motion::Off)
                // Waiting for its first screen: the dots, then the notice.
                || self
                    .app
                    .as_ref()
                    .is_some_and(|s| s.waiting(now) == Some(false));
        } else if matches!(app.screen, Screen::Switcher | Screen::Resume) {
            // Fixed compositions in their theme rectangles, no decorations.
            self.begin_page(false, None, theme)?;
            if app.screen == Screen::Switcher {
                self.switcher(app, data, theme, art)?;
            } else {
                self.resume(app, data, theme, art)?;
            }
            self.end_page(theme)?;
            self.animating = false;
        } else {
            let (backdrop, cursor) = app.backdrop();
            let view = self.view_on(theme, backdrop, data);
            // The details screen shares the games page: no slide between them.
            let games = !matches!(backdrop, Screen::Systems | Screen::Home { .. });
            let shelves = home::home_at(backdrop).zip(view.home.as_ref());
            let layout = view.screen(games);
            let rows = if matches!(backdrop, Screen::Systems) {
                app.rows(data)
            } else {
                Vec::new()
            };
            // The picture that crossfades when the selection changes.
            let picture = layout
                .art
                .filter(|_| layout.list.mark != Mark::Tile)
                .and_then(|picture| {
                    let key = match backdrop {
                        Screen::Games { system, folder } => {
                            match App::level(data, system, folder).and_then(|l| {
                                l.folder(cursor)
                                    .map(|name| crate::folders::join(folder, name))
                            }) {
                                Some(folder) => Some(folder),
                                None => App::list_game(data, system, folder, cursor)
                                    .and_then(|g| data.games(system).get(g))
                                    .map(|g| g.path.display().to_string()),
                            }
                        }
                        Screen::Systems => rows.get(cursor).cloned(),
                        _ => None,
                    };
                    key.map(|key| (key, self.area(picture.rect)))
                });
            // The control center opens over the screen it was called on:
            // that screen, blurred once, before the page is drawn over.
            let control =
                matches!(app.screen, Screen::StartHub { .. }) && theme.screens.start.control;
            if control && !kept_behind {
                self.keep_behind(theme);
            }
            self.hub_behind = control;
            self.begin_page(games, picture, theme)?;
            // A free screen: the scene, in place of the header, list,
            // panels and footer (not under the Start menu).
            let free = match backdrop {
                Screen::Systems | Screen::Games { .. } => layout.scene.as_ref(),
                Screen::Details { .. } => view.details.as_ref(),
                _ => None,
            }
            .filter(|_| !matches!(app.screen, Screen::StartHub { .. }));
            let system = match backdrop {
                Screen::Games { system, .. } | Screen::Details { system, .. }
                    if !system.starts_with('@') && free.is_none() =>
                {
                    Some(system.as_str())
                }
                _ => None,
            };
            self.backdrop_pictures(theme, system)?;
            // The Start menu, Saves and Screenshots are fixed compositions:
            // no decorations over them.
            let hub = matches!(app.screen, Screen::StartHub { .. });
            let bare = hub
                || matches!(
                    backdrop,
                    Screen::Saves { .. }
                        | Screen::Shots { .. }
                        | Screen::Shot { .. }
                        | Screen::Search { .. }
                );
            let decor = match shelves {
                _ if bare || free.is_some() => &[][..],
                Some((_, home)) => &home.decor[..],
                None => &layout.decor[..],
            };
            self.decor(theme, decor, true)?;
            if let (Some((at, home)), false) = (shelves, hub) {
                self.home(app, data, theme, art, (home, at))?;
            } else if let Screen::Saves { system, game } = backdrop {
                self.saves(app, (system, *game), data, theme, art)?;
            } else if let Screen::Shots { system, game } = backdrop {
                self.shots(app, (system, *game), data, theme, art)?;
            } else if let Screen::Shot { system, game } = backdrop {
                self.shot(app, (system, *game), data, theme, art)?;
            } else if let Screen::Search { system } = backdrop {
                self.search(app, (system, cursor), data, theme, art)?;
            } else if let Screen::Achievements { system, game } = backdrop {
                let name = data
                    .games(system)
                    .get(*game)
                    .map_or("", |g| g.name.as_str());
                self.achievements(app, name, theme, art)?;
            } else if let (Screen::Details { .. }, Some(scene)) = (backdrop, free) {
                self.scene(
                    app,
                    backdrop,
                    (&rows, cursor),
                    data,
                    theme,
                    art,
                    layout,
                    scene,
                )?;
            } else if let Screen::Details { system, game } = backdrop {
                let name = data
                    .games(system)
                    .get(*game)
                    .map_or("", |g| g.name.as_str());
                if theme.screens.details.hero {
                    self.details_hero(app, (system, *game), data, theme, art)?;
                } else {
                    self.details_header(system, name, data, theme)?;
                    self.details(app, (system, *game), data, theme, art)?;
                }
                self.footer(app, data, theme, layout)?;
            } else if let Some(scene) = free {
                self.scene(
                    app,
                    backdrop,
                    (&rows, cursor),
                    data,
                    theme,
                    art,
                    layout,
                    scene,
                )?;
            } else {
                if let (Screen::Games { .. }, Some(wash)) = (backdrop, layout.backdrop) {
                    self.backdrop(art.cover, wash, theme)?;
                }
                // The hub names itself in a view that titles screens; it
                // follows the systems screen's header, whatever lies behind.
                if control {
                    // The control center has its own clock and status.
                } else if matches!(app.screen, Screen::StartHub { .. }) {
                    self.header(&app.screen, cursor, data, theme, &view.systems)?;
                } else if matches!(backdrop, Screen::Games { .. })
                    && layout.list.mark == Mark::Grid
                    && view.home.is_some()
                {
                    // The grid has the shelves' large title instead.
                    self.status_header(theme)?;
                } else {
                    self.header(backdrop, cursor, data, theme, layout)?;
                }
                if matches!(app.screen, Screen::StartHub { .. }) {
                    // The composition, 480 reference px high and as wide as
                    // the theme's `start_area` (the whole screen unless a
                    // theme says), centered in it; tiles may run to its edges.
                    let area = self.area(theme.start_area);
                    let wide = area.width() as f32 / self.frame.scale;
                    if control {
                        self.behind(theme)?;
                    }
                    self.staged_in(area, (wide, 480.), |ui| ui.hub(app, data, theme))?;
                    self.hub_footer(theme)?;
                } else {
                    let lifted = app.moving().is_some();
                    self.faded(layout.list.opacity, |ui| match backdrop {
                        Screen::Games { system, folder } if layout.list.mark == Mark::Grid => {
                            let heading = view.home.as_ref();
                            ui.games_grid(
                                (system, folder),
                                cursor,
                                (data, heading),
                                theme,
                                art,
                                layout,
                            )
                        }
                        _ => ui.list(backdrop, (&rows, lifted), cursor, data, theme, layout),
                    })?;
                    // Secondary visuals follow the redraw requested by the artwork worker.
                    if self.has_presented && matches!(backdrop, Screen::Systems) {
                        self.system_panel(&rows, cursor, data, theme, layout)?;
                        if let Some(panel) = layout.panel.filter(|_| lifted) {
                            self.canvas.set_draw_color(color(Rgba {
                                a: 140,
                                ..theme.background
                            }));
                            self.canvas.fill_rect(self.area(panel.rect))?;
                        }
                    }
                    if let Screen::Games { system, folder } = backdrop {
                        self.cover((system, folder), cursor, data, theme, art, layout)?;
                    }
                    if self.has_presented {
                        self.footer(app, data, theme, layout)?;
                    }
                }
            }
            self.decor(theme, decor, false)?;
            self.end_page(theme)?;
            if let Screen::Saves { system, game }
            | Screen::Shots { system, game }
            | Screen::Shot { system, game } = &app.screen
            {
                self.progress_question(app, (system, *game), data, theme, art)?;
            }
            if matches!(app.screen, Screen::QuickMenu { .. }) {
                self.menu(app, data, theme)?;
            } else {
                self.menu_open = false;
            }
            if let Some(offer) = &app.convert {
                self.convert_question(offer, theme)?;
            } else if let Some(removal) = &app.removal {
                self.removal_question(removal, data, theme, art)?;
            } else if let Some(restore) = &app.restore {
                self.restore_question(restore, data, theme, art)?;
            } else if let Some((title, driver)) = &app.gpu_offer {
                self.gpu_notice(title, *driver, theme)?;
            } else if app.compat_offer.is_some() {
                self.compat_notice(theme)?;
            } else if let Some(notice) = app.reports_notice.as_ref().filter(|_| app.notice_shown())
            {
                self.reports_notice(notice, theme)?;
            }
            self.animating = self.list.scroll.active(now)
                || self.list.pill.active(now)
                || self.scene_cache.active(now)
                || self.list.swap.active(now)
                || self.menu_pill.active(now)
                || self.cover_fade.active(now)
                // The scrape-again dots loop until the job ends.
                || (app.rescraping
                    && matches!(backdrop, Screen::Details { .. })
                    && self.motion != Motion::Off);
        }
        if let Some(card) = self.dongle.clone().filter(|_| self.transition.is_none()) {
            self.dongle_card(&card, theme)?;
        }
        if self.transition.is_none() {
            self.toasts(theme)?;
            // The time bars shrink for as long as a card shows.
            self.animating |= !self.toasts.shown().is_empty();
        }
        // The launch overlay is the last frame before a handoff: never mid-fade.
        if let Some(message) = self.transition.clone() {
            self.scrim(theme, 1.0)?;
            self.notice_panel(&message, theme)?;
        } else if let Some(banner) = self.banner.clone() {
            self.notice(&banner, theme)?;
        }
        self.settle_entrances();
        self.animating |= self.effects.active(now) || self.lift.1.active(now);
        self.capture()?;
        startup_phase!(self.startup, "first frame draw");
        let presenting = Instant::now();
        self.canvas.present();
        span("present", presenting);
        frame_stats::frame(began);
        self.has_presented = true;
        if self.startup.began().is_some() {
            self.startup.phase_once("first present");
            if let Some(text) = &mut self.text {
                text.trace_startup(StartupTrace::default());
            }
        }
        if let Some(status) = &mut self.status {
            status.start();
        }
        Ok(())
    }
    /// Draws on the screen again after a texture, within the composition
    /// being staged.
    fn aim(&mut self) {
        // SAFETY: the renderer is alive; a null target is the screen itself.
        unsafe { sdl2::sys::SDL_SetRenderTarget(self.canvas.raw(), std::ptr::null_mut()) };
        self.canvas.set_viewport(self.stage);
    }
    /// Runs `draw` for a composition designed `w`×`h` reference pixels,
    /// centered on a screen with more room, which it then sees as the
    /// whole screen. Anything the design does not reach keeps the background.
    fn staged<T>(
        &mut self,
        size: (f32, f32),
        draw: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let screen = Rect::new(0, 0, self.frame.width, self.frame.height);
        self.staged_in(screen, size, draw)
    }
    /// `staged`, centered in `area` (pixels of the current stage) instead
    /// of the whole screen.
    fn staged_in<T>(
        &mut self,
        area: Rect,
        (w, h): (f32, f32),
        draw: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        let Frame {
            width,
            height,
            scale,
            ..
        } = self.frame;
        let w = ((w * scale).round() as u32).clamp(1, area.width());
        let h = ((h * scale).round() as u32).clamp(1, area.height());
        if (area.x(), area.y(), w, h) == (0, 0, width, height) {
            return draw(self);
        }
        // Viewports are in screen pixels: a stage inside a stage adds up.
        let (x, y) = self.stage.map_or((0, 0), |outer| (outer.x(), outer.y()));
        let previous = self.stage.replace(Rect::new(
            x + area.x() + ((area.width() - w) / 2) as i32,
            y + area.y() + ((area.height() - h) / 2) as i32,
            w,
            h,
        ));
        self.canvas.set_viewport(self.stage);
        (self.frame.width, self.frame.height) = (w, h);
        let drawn = draw(self);
        (self.frame.width, self.frame.height) = (width, height);
        self.stage = previous;
        self.canvas.set_viewport(self.stage);
        drawn
    }
    /// Explicit debug readback; normal rendering does no disk I/O.
    fn capture(&mut self) -> Result<(), String> {
        let Some(path) = self.screenshot.take() else {
            return Ok(());
        };
        let Frame { width, height, .. } = self.frame;
        let rgba = self
            .canvas
            .read_pixels(None, sdl2::pixels::PixelFormatEnum::RGBA32)?;
        image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())
    }
    fn status_header(&mut self, theme: &Theme) -> Result<i32, String> {
        let area = theme.screens.status.rect.map(|r| self.area(r));
        self.status_pill(theme, area, None)
    }
    /// The status pill at the right of `area` (the header when None), or
    /// its icons and text alone in `plain`.
    fn status_pill(
        &mut self,
        theme: &Theme,
        area: Option<Rect>,
        plain: Option<Rgba>,
    ) -> Result<i32, String> {
        let Frame { width, .. } = self.frame;
        let h = self.frame.size(theme.header_height).round() as u32;
        let pad = self.px(24.);
        let status = self
            .status
            .as_ref()
            .map(|s| (s.clock.clone(), s.battery, s.wifi, s.bluetooth));
        let look = theme.screens.status;
        // A theme's box: the pill's right edge at its right, centered on it.
        let (mut right, h, top) = match area {
            Some(area) => (area.right(), area.height(), area.y()),
            None => (width as i32 - pad, h, 0),
        };
        let clock_face = if look.mono {
            Face::Mono
        } else {
            Face::Semibold
        };
        if let Some((clock, battery, wifi, bluetooth)) = status {
            let battery = battery.filter(|_| look.battery);
            let percent = battery
                .filter(|_| theme.user.battery_percent)
                .map(|b| format!("{}%", b.percent));
            let clock_width = self.measure(&clock, clock_face, 13.)?;
            let percent_width = percent
                .as_deref()
                .map(|s| self.measure(s, Face::Mono, 13.))
                .transpose()?;
            let layout = status_layout(
                right,
                h,
                self.frame.scale,
                clock_width,
                (battery.is_some(), percent_width),
                (
                    wifi.radio() && look.radios,
                    bluetooth.radio() && look.radios,
                ),
            );
            let layout = layout.moved(top);
            if plain.is_some() {
                // Straight over the screen: no pill.
            } else if look.glass {
                let radius = layout.pill.height() as f32 / 2.;
                self.glass(layout.pill, radius, &theme.glass_or_default())?;
            } else {
                self.rounded(
                    layout.pill,
                    layout.pill.height() as f32 / 2.,
                    theme.surface,
                    Some(theme.border),
                )?;
            }
            // Lit when joined or linked; on but idle, dim like the clock.
            for (glyph, radio, icon) in [
                (Glyph::Wifi, wifi, layout.wifi),
                (Glyph::Bluetooth, bluetooth, layout.bluetooth),
            ] {
                if let Some(icon) = icon {
                    let ink = match plain {
                        Some(ink) => Rgba {
                            a: if radio == crate::status::Radio::Connected {
                                ink.a
                            } else {
                                ink.a / 2
                            },
                            ..ink
                        },
                        None if radio == crate::status::Radio::Connected => theme.highlight_bg,
                        None => theme.muted,
                    };
                    self.icon(glyph, icon, ink)?;
                }
            }
            let ink = match plain {
                Some(ink) => ink,
                None if look.mono => theme.muted,
                None => theme.text,
            };
            self.label(&clock, (clock_face, 13., ink), layout.clock)?;
            if let (Some(b), Some(icon)) = (battery, layout.battery) {
                if let (Some(panel), Some(text)) = (layout.percent, percent) {
                    self.label(
                        &text,
                        (Face::Mono, 13., plain.unwrap_or(theme.muted)),
                        panel,
                    )?;
                }
                let ink = match plain {
                    Some(ink) => ink,
                    None if b.charging => theme.highlight_bg,
                    None => theme.muted,
                };
                self.icon(battery_glyph(b), icon, ink)?;
            }
            right = layout.pill.x() - self.px(20.);
            if let Some(chip) = self.status.as_ref().and_then(Status::chip) {
                right = self.support_chip(chip, layout.pill, theme)? - self.px(20.);
            }
        }
        Ok(right)
    }
    /// Remote support's chip left of the status pill (Suporte-ativo): the
    /// wrench and the minutes left, amber while the team has not joined
    /// and green once it has. Returns its left edge.
    fn support_chip(
        &mut self,
        chip: crate::support::Chip,
        pill: Rect,
        theme: &Theme,
    ) -> Result<i32, String> {
        let fresh = self
            .chip_label
            .as_ref()
            .is_some_and(|(minutes, language, ..)| {
                *minutes == chip.minutes && language == self.catalog.language()
            });
        if !fresh {
            let text = self
                .catalog
                .format("support.chip", &[("count", &chip.minutes.to_string())]);
            let width = self.measure(&text, Face::Mono, 13.)? as i32;
            let language = self.catalog.language().to_owned();
            self.chip_label = Some((chip.minutes, language, text, width));
        }
        let (minutes, language, text, text_width) = self.chip_label.take().expect("chip label");
        let (icon, pad, gap) = (self.px(14.), self.px(10.), self.px(6.));
        let w = pad + icon + gap + text_width + self.px(12.);
        let h = pill.height();
        let x = pill.x() - self.px(8.) - w;
        let rect = Rect::new(x, pill.y(), w.max(1) as u32, h);
        let mix = crate::appearance::mix;
        self.rounded(
            rect,
            h as f32 / 2.,
            mix(theme.surface, theme.warning, 0.12),
            Some(mix(theme.surface, theme.warning, 0.39)),
        )?;
        let ink = if chip.connected {
            theme.success
        } else {
            theme.warning
        };
        let top = pill.y() + (h as i32 - icon) / 2;
        self.icon(
            Glyph::Tools,
            Rect::new(x + pad, top, icon as u32, icon as u32),
            ink,
        )?;
        let text_x = x + pad + icon + gap;
        let drawn = self.label(
            &text,
            (Face::Mono, 13., theme.text),
            Rect::new(text_x, pill.y(), text_width.max(1) as u32, h),
        );
        self.chip_label = Some((minutes, language, text, text_width));
        drawn.map(|()| x)
    }
    fn header(
        &mut self,
        screen: &Screen,
        cursor: usize,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
    ) -> Result<(), String> {
        self.look.outlining = true;
        let drawn = self.header_text(screen, cursor, data, theme, layout);
        self.look.outlining = false;
        drawn
    }
    fn header_text(
        &mut self,
        screen: &Screen,
        cursor: usize,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
    ) -> Result<(), String> {
        let pad = self.px(24.);
        let right = if layout.status {
            self.status_header(theme)?
        } else {
            self.frame.width as i32 - pad
        };
        let h = self.frame.size(theme.header_height).round() as u32;
        if let Screen::Games { system, folder } = screen {
            let mut title = system_title(system, data, &self.catalog);
            for name in folder.split('/').filter(|n| !n.is_empty()) {
                title = format!("{title} / {name}");
            }
            // The real games below the folder; a folder row counts from its first.
            let (n, total) = match App::level(data, system, folder) {
                Some(level) => (level.position(cursor), level.total()),
                None => (cursor + 1, data.games(system).len()),
            };
            let n = if total == 0 { 0 } else { n };
            if layout.header == Header::Compact {
                let text = self.catalog.format(
                    "games.position",
                    &[
                        ("system", &title),
                        ("n", &n.to_string()),
                        ("total", &total.to_string()),
                    ],
                );
                let width = (right - pad - self.px(10.)).max(1) as u32;
                return self.label(
                    &text,
                    (Face::Regular, 13., theme.muted),
                    Rect::new(pad, 0, width, h),
                );
            }
            let pos = format!("{n}/{total}");
            let pw = self.measure(&pos, Face::Mono, 13.)?;
            let title_w = self
                .measure(&title, Face::Semibold, 15.)?
                .min((right - pad - self.px(10.) - pw as i32).max(1) as u32);
            self.label(
                &title,
                (Face::Semibold, 15., theme.text),
                Rect::new(pad, 0, title_w, h),
            )?;
            self.label(
                &pos,
                (Face::Mono, 13., theme.muted),
                Rect::new(pad + title_w as i32 + self.px(10.), 0, pw, h),
            )?;
        } else if !layout.brand {
            let title = self
                .catalog
                .text(if matches!(screen, Screen::StartHub { .. }) {
                    "start.title"
                } else {
                    "systems.heading"
                });
            let width = (right - pad - self.px(10.)).max(1) as u32;
            self.label(
                &title,
                (Face::Semibold, 15., theme.text),
                Rect::new(pad, 0, width, h),
            )?;
        } else {
            let mut x = pad;
            for glyph in self.catalog.text("systems.title").chars() {
                let glyph = &glyph.to_string();
                let w = self.measure(glyph, Face::Semibold, 12.)?;
                self.label(
                    glyph,
                    (Face::Semibold, 12., theme.text),
                    Rect::new(x, 0, w, h),
                )?;
                x += w as i32 + self.px(1.);
            }
        }
        Ok(())
    }
    fn list(
        &mut self,
        screen: &Screen,
        (systems, lifted): (&[String], bool),
        cursor: usize,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
    ) -> Result<(), String> {
        let l = &layout.list;
        let level = match screen {
            Screen::Games { system, folder } => App::level(data, system, folder),
            _ => None,
        };
        // A folder's subfolders sit above its games, as the collections above
        // the systems, with the same divider.
        let (key, len, collections, is_games) = match screen {
            Screen::Games { system, folder } => match &level {
                Some(level) => (
                    format!("{system}/{folder}"),
                    level.len(),
                    if level.games.is_empty() {
                        0
                    } else {
                        level.folders.len()
                    },
                    true,
                ),
                None => (system.clone(), data.games(system).len(), 0, true),
            },
            _ if l.mark == Mark::Tile => {
                return self.tiles(systems, cursor, lifted, theme, l);
            }
            _ => (
                "@systems".to_owned(),
                systems.len(),
                systems.iter().take_while(|s| s.starts_with('@')).count(),
                false,
            ),
        };
        let Frame { now, .. } = self.frame;
        let area = self.area(l.rect);
        let (top, bottom, margin, list_width) = (area.y(), area.bottom(), area.x(), area.width());
        // Games never use tiles; such a theme gets the pill.
        let pill = l.mark != Mark::Bar;
        let [row, selected, gap] = [l.row, l.selected, l.gap].map(|h| {
            let v = self.frame.size(h);
            if l.exact {
                v
            } else {
                v.round()
            }
        });
        let extra = selected - row;
        let separator = if collections > 0 {
            self.px(15.) as f32
        } else {
            0.
        };
        let metrics = (row + gap, self.px(15.) as f32, extra);
        let y_of = |i: usize| slot(i, cursor, collections, metrics);
        let target = y_of(cursor);
        let available = (bottom - top).max(1) as f32;
        let total = len as f32 * (row + gap) + separator + extra;
        let scroll = match l.scroll {
            Scroll::Center => target + (selected - available) / 2.,
            Scroll::Edge => {
                let previous = self.list.scroll.target;
                previous.min(target).max(target + selected - available)
            }
        }
        .clamp(0., (total - available).max(0.));
        if self.list.key != key {
            self.list.key = key;
            self.list.scroll.retarget(scroll, now);
            self.list.scroll.snap();
            self.list.pill.retarget(target, now);
            self.list.pill.snap();
        } else {
            self.list.scroll.retarget(scroll, now);
            self.list.pill.retarget(target, now);
        }
        if let Some((prev, was)) = self
            .list
            .held
            .filter(|&(p, _)| lifted && p.abs_diff(cursor) == 1)
        {
            // The displaced row now sits at the lifted row's old index; it
            // starts from where the previous layout actually drew it.
            let before = slot(cursor, prev, was, metrics);
            self.list.swap_row = prev;
            self.list
                .swap
                .retarget(before - slot(prev, cursor, collections, metrics), now);
            self.list.swap.snap();
            self.list.swap.retarget(0., now);
        }
        self.list.held = lifted.then_some((cursor, collections));
        let offset = self.list.scroll.value(now);
        self.framed("list", area)?;
        self.canvas.set_clip_rect(area);
        // Visit only potentially visible rows, even in a ten-thousand-game list.
        let first = ((offset - separator - extra).max(0.) / (row + gap)).floor() as usize;
        let last = ((offset + available) / (row + gap)).ceil() as usize + 1;
        let (swap_row, swap) = (self.list.swap_row, self.list.swap.value(now));
        let glide = |i: usize| if i == swap_row { swap } else { 0. };
        if !lifted && self.has_frame("row") {
            let own = self.has_frame("selected");
            for i in (first..len.min(last)).filter(|&i| !(own && i == cursor)) {
                let y = top + (y_of(i) + glide(i) - offset).round() as i32;
                let rh = if i == cursor { selected } else { row }.max(1.) as u32;
                self.framed("row", Rect::new(margin, y, list_width, rh))?;
            }
        }
        // A band only as wide as the selected row's text (drawn with it).
        let text_band = self.list_look.as_ref().is_some_and(|l| l.text_band);
        // A lifted row sits slightly right of the list, in an outline.
        let lift = if lifted { self.px(6.) } else { 0 };
        let radius = self.frame.size(l.radius);
        let mark_y = top + (self.list.pill.value(now) - offset).round() as i32;
        if len > 0 {
            let row = Rect::new(margin, mark_y, list_width, selected.max(1.) as u32);
            self.focus_at = Some(row);
        }
        if len > 0 && lifted {
            let pill = Rect::new(
                margin + lift,
                mark_y,
                list_width - lift as u32,
                selected.max(1.) as u32,
            );
            let fill = Rgba {
                a: 40,
                ..theme.highlight_bg
            };
            self.rounded(pill, radius, fill, None)?;
            self.geometry
                .dashed(&mut self.canvas, pill, radius, theme.highlight_bg)?;
        } else if let Some([w, h, y]) = self
            .list_look
            .as_ref()
            .and_then(|l| l.bar)
            .filter(|_| len > 0 && pill && !text_band)
        {
            // ES-DE's selector of a few pixels at the row's left edge.
            let (sw, sh) = (self.frame.width as f32, self.frame.height as f32);
            let bar = Rect::new(
                margin,
                mark_y + (y * sh).round() as i32,
                (w * sw).round().max(1.) as u32,
                (h * sh).round().max(1.) as u32,
            );
            self.rounded(bar, 0., theme.highlight_bg, None)?;
        } else if len > 0 && pill && !text_band {
            let pill = Rect::new(margin, mark_y, list_width, selected.max(1.) as u32);
            let own = self.list_look.as_ref().and_then(|l| l.frame.clone());
            if let Some((path, slices)) = own {
                // The scene's picture over the band.
                self.rounded(pill, radius, theme.highlight_bg, None)?;
                self.slices(&path, &slices, pill)?;
            } else if !self.framed("selected", pill)? {
                self.rounded(pill, radius, theme.highlight_bg, None)?;
            }
        } else if len > 0 && !text_band {
            let h = (selected * 0.55).round().max(1.) as u32;
            let bar = Rect::new(
                margin,
                mark_y + (selected as i32 - h as i32) / 2,
                self.px(4.) as u32,
                h,
            );
            self.rounded(bar, self.px(2.) as f32, theme.highlight_bg, None)?;
        }
        if collections > 0 {
            let y = top
                + (collections as f32 * (row + gap) + self.px(6.) as f32 - offset
                    + if cursor < collections { extra } else { 0. })
                .round() as i32;
            self.divider(
                margin + self.px(14.),
                y,
                list_width.saturating_sub(self.px(28.) as u32),
                theme.border,
            )?;
        }
        // On a pill the selection's ink is the accent's; beside a bar it stays plain.
        let on_pill = pill || lifted;
        let inset = match l.padding {
            Some(p) => (p * self.frame.width as f32).round() as i32,
            None if pill => self.px(14.),
            None => 0,
        };
        for i in first..len.min(last) {
            let y = top + (y_of(i) + glide(i) - offset).round() as i32;
            let rh = if i == cursor { selected } else { row }.max(1.) as u32;
            if y + rh as i32 <= top || y >= bottom {
                continue;
            }
            // A row cut by the box's edge (more than a quarter of it).
            let cut = (top - y).max(y + rh as i32 - bottom);
            if l.whole_rows && cut > rh as i32 / 4 {
                continue;
            }
            let selected = i == cursor;
            let (face, size, c) = row_style(theme, l, i, collections, cursor);
            let look = self.list_look.as_ref();
            let (face, align) = (
                look.and_then(|l| l.face).unwrap_or(face),
                look.and_then(|l| l.align),
            );
            let accent_ink = selected && on_pill;
            let step_in = selected && !pill && l.padding.is_none();
            let mut x = margin + inset + if step_in { self.px(14.) } else { 0 };
            // ES-DE clips its names at the box less a margin each side.
            let far = inset;
            let mut right = margin + list_width as i32 - far;
            let folder_row = level.as_ref().and_then(|l| l.folders.get(i));
            let name = if let Some((name, count)) = folder_row {
                let face = selection(selected, Face::Mono, Face::MonoMedium);
                let color = selection(accent_ink, theme.dim_text, theme.accent_text_secondary);
                right = self.packed_label(
                    &count.to_string(),
                    (face, 13., color),
                    (right, y, rh),
                    u32::MAX,
                    Align::Right,
                )? - self.px(14.);
                let icon = self
                    .frame
                    .square(x, y + (rh as i32 - self.px(16.)) / 2, 16.);
                self.icon(Glyph::Folder, icon, c)?;
                x += self.px(26.);
                name.clone()
            } else if let Screen::Games { system, .. } = screen {
                let i = level.as_ref().and_then(|l| l.game(i)).unwrap_or(i);
                let game = &data.games(system)[i];
                if game.favorite && l.star_before {
                    // EmulationStation's "★ " before the name.
                    let side = self.frame.font_size(size) as f32 * 0.8;
                    let px = side.round() as i32;
                    let star = Rect::new(
                        x,
                        y + (rh as i32 - px) / 2,
                        px.max(1) as u32,
                        px.max(1) as u32,
                    );
                    self.star(None, star, 1., Some(c), 1.)?;
                    x += px + (px / 2).max(2);
                } else if game.favorite {
                    let star = self.frame.square(
                        right - self.px(14.),
                        y + (rh as i32 - self.px(14.)) / 2,
                        14.,
                    );
                    self.icon(
                        Glyph::Star,
                        star,
                        selection(accent_ink, theme.highlight_bg, theme.highlight_text),
                    )?;
                    right -= self.px(24.);
                }
                if let Some((badge, tone)) = data.badge(system, i) {
                    let ink = selection(accent_ink, self.tone(tone, theme), theme.highlight_text);
                    right -= self.tone_tag(badge, ink, (right, y + rh as i32 / 2))? + self.px(10.);
                }
                // A module row opens its page: the › of a page row.
                if system == crate::modules::SYSTEM {
                    let mark = self.frame.square(
                        right - self.px(16.),
                        y + (rh as i32 - self.px(16.)) / 2,
                        16.,
                    );
                    let ink = selection(accent_ink, theme.dim_text, theme.highlight_text);
                    self.icon(Glyph::ChevronRight, mark, ink)?;
                    right -= self.px(26.);
                }
                game.name.clone()
            } else {
                let name = systems.get(i).expect("visible system row");
                if lifted && selected {
                    x += lift;
                    let mid = y + rh as i32 / 2;
                    let rect = self.frame.square(
                        right - self.px(CHEVRON - 4.),
                        mid - self.px(CHEVRON / 2.),
                        CHEVRON,
                    );
                    self.icon(Glyph::ChevronsUpDown, rect, theme.highlight_bg)?;
                    right -= self.px(CHEVRON + 4.);
                    let icon = self.frame.square(x, mid - self.px(8.), 16.);
                    self.icon(Glyph::ArrowUpDown, icon, c)?;
                    x += self.px(26.);
                } else {
                    let app = data.apps().iter().find(|a| a.key == *name);
                    let count = if name == crate::moonlight::SYSTEM || !l.counts {
                        String::new()
                    } else if let Some(app) = app {
                        app.summary.clone()
                    } else {
                        system_count(name, data).to_string()
                    };
                    let face = selection(selected, Face::Mono, Face::MonoMedium);
                    let color = selection(accent_ink, theme.dim_text, theme.accent_text_secondary);
                    right = self.packed_label(
                        &count,
                        (face, 13., color),
                        (right, y, rh),
                        u32::MAX,
                        Align::Right,
                    )? - self.px(14.);
                    // Moonlight and the Modules row are drawn like a
                    // regular system row, without an icon.
                    if l.icons && name.starts_with('@') && !crate::modules::system_row(name) {
                        let icon = self
                            .frame
                            .square(x, y + (rh as i32 - self.px(16.)) / 2, 16.);
                        if let Some(app) = app {
                            self.module_icon((app.icon.as_deref(), ""), icon, c)?;
                        } else if name == "@favorites" {
                            self.icon(
                                Glyph::Star,
                                icon,
                                selection(accent_ink, theme.highlight_bg, theme.highlight_text),
                            )?;
                        } else {
                            self.icon(Glyph::Clock, icon, c)?;
                        }
                        x += self.px(26.);
                    }
                }
                system_title(name, data, &self.catalog)
            };
            if selected && !lifted && !l.cursor.is_empty() {
                let w = self.measure(&l.cursor, face, size)?;
                let on = self.blink_on(now);
                self.blink = Some(on);
                if on {
                    let ink = selection(accent_ink, theme.highlight_bg, theme.highlight_text);
                    self.label(&l.cursor, (face, size, ink), Rect::new(x, y, w, rh))?;
                }
                x += w as i32 + self.px(6.);
            }
            let width = (right - x).max(1) as u32;
            let (name, size, fits) = if is_games {
                (name.as_str(), size, true)
            } else {
                let minimum = self.frame.min_size();
                fit_system_name(&name, width, (size, minimum), |name, size| {
                    self.measure(name, face, size)
                })?
            };
            // A system name too long even at the theme's smallest size wraps,
            // when the row holds two lines.
            let two = rh as f32 >= 2. * f32::from(self.frame.font_size(size));
            let lines = if two && !fits {
                system_art::wrap(name, width, |text| self.measure(text, face, size))?
            } else {
                vec![name.to_owned()]
            };
            let step = rh as i32 / lines.len() as i32;
            if selected && text_band && !lifted && pill {
                let widest = lines
                    .iter()
                    .map(|line| self.measure(line, face, size))
                    .collect::<Result<Vec<u32>, String>>()?
                    .into_iter()
                    .max()
                    .unwrap_or(0)
                    .min(width);
                let pad = self.px(4.);
                let left = match align {
                    Some(Align::Right) => x + width as i32 - widest as i32,
                    Some(Align::Center) => x + (width as i32 - widest as i32) / 2,
                    _ => x,
                };
                let band = Rect::new(left - pad, y, widest + 2 * pad as u32, rh);
                self.rounded(band, radius, theme.highlight_bg, None)?;
            }
            for (n, line) in lines.iter().enumerate() {
                let at = Rect::new(x, y + step * n as i32, width, step.max(1) as u32);
                match align {
                    // EmulationStation's rows: cut at the edge, the
                    // selected one sliding through.
                    _ if l.cut => self.cut_label(
                        line,
                        (face, size, c),
                        at,
                        align.unwrap_or(Align::Left),
                        (l.marquee && selected, None),
                    )?,
                    Some(align) => self.label_aligned(line, (face, size, c), at, align)?,
                    None => self.label(line, (face, size, c), at)?,
                }
            }
        }
        if len == 0 {
            self.label(
                &self.catalog.text(if self.loading {
                    "loading"
                } else if is_games {
                    "empty.games"
                } else {
                    "empty.systems"
                }),
                (Face::Regular, 16., theme.muted),
                Rect::new(
                    margin + self.px(14.),
                    top,
                    list_width.saturating_sub(self.px(28.) as u32).max(1),
                    self.px(38.) as u32,
                ),
            )?;
        }
        self.canvas.set_clip_rect(None);
        Ok(())
    }
    /// The cover again behind everything, faded into the background from the left.
    fn backdrop(
        &mut self,
        cover: Option<&Texture<'_>>,
        wash: Backdrop,
        theme: &Theme,
    ) -> Result<(), String> {
        let Some(cover) = cover else { return Ok(()) };
        let Frame { width, height, .. } = self.frame;
        let screen = Rect::new(0, 0, width, height);
        let size = cover.query();
        let alpha = wash.opacity * self.cover_fade.value(self.frame.now);
        self.geometry.cover(
            &mut self.canvas,
            cover,
            screen,
            0.,
            (alpha * 255.).round() as u8,
            crop((size.width, size.height), (width, height)),
        )?;
        let solid = (wash.solid * width as f32).round() as u32;
        self.canvas.set_draw_color(color(theme.background));
        self.canvas
            .fill_rect(Rect::new(0, 0, solid.max(1), height))?;
        gradient(
            &mut self.canvas,
            Rect::new(solid as i32, 0, width.saturating_sub(solid).max(1), height),
            theme.background,
            Rgba {
                a: (wash.edge * 255.).round() as u8,
                ..theme.background
            },
        )
    }
    fn cover(
        &mut self,
        (system, folder): (&str, &str),
        cursor: usize,
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
        layout: &Layout,
    ) -> Result<(), String> {
        let Frame { now, .. } = self.frame;
        if system == crate::modules::SYSTEM {
            return self.module_art(data.games(system).get(cursor), theme, layout);
        }
        if let Some(panel) = layout.panel {
            self.layout_panel("art", &panel, theme)?;
        }
        let level = App::level(data, system, folder);
        if let Some((name, count)) = level.as_ref().and_then(|l| l.folders.get(cursor)) {
            let path = crate::folders::join(folder, name);
            return self.folder_art((system, &path), *count, data, theme, art, layout);
        }
        let cursor = level
            .map_or(Some(cursor), |l| l.game(cursor))
            .unwrap_or(usize::MAX);
        let cover = art.cover;
        let game = data.games(system).get(cursor);
        let key = game.map(|g| g.path.clone());
        if self.cover_key != key {
            self.cover_key = key;
            self.cover_visible = false;
            self.cover_fade = Tween::new(0., self.motion.fade(CROSSFADE));
        }
        match (layout.art, cover) {
            (Some(art), Some(cover)) => {
                if !self.cover_visible {
                    self.cover_visible = true;
                    self.cover_fade.retarget(1., now);
                }
                // One pixel inside the frame's border.
                let rect = self.area(art.rect);
                let inner = Rect::new(
                    rect.x() + 1,
                    rect.y() + 1,
                    rect.width().saturating_sub(2).max(1),
                    rect.height().saturating_sub(2).max(1),
                );
                let size = cover.query();
                let (dst, part) = match art.fit {
                    crate::layout::Fit::Cover => (
                        inner,
                        crop((size.width, size.height), (inner.width(), inner.height())),
                    ),
                    crate::layout::Fit::Contain => {
                        let scale = (inner.width() as f32 / size.width as f32)
                            .min(inner.height() as f32 / size.height as f32);
                        let w = (size.width as f32 * scale).round().max(1.) as u32;
                        let h = (size.height as f32 * scale).round().max(1.) as u32;
                        let dst = Rect::new(
                            rect.x() + (rect.width() as i32 - w as i32) / 2,
                            rect.y() + (rect.height() as i32 - h as i32) / 2,
                            w,
                            h,
                        );
                        (dst, WHOLE)
                    }
                };
                self.geometry.cover(
                    &mut self.canvas,
                    cover,
                    dst,
                    self.frame.size(art.radius),
                    (self.cover_fade.value(now) * art.opacity * 255.).round() as u8,
                    part,
                )?;
            }
            (Some(art), None) => {
                self.cover_visible = false;
                let rect = self.area(art.rect);
                self.label_aligned(
                    &system_title(system, data, &self.catalog),
                    (Face::Regular, 13., theme.dim_text),
                    Rect::new(
                        rect.x() + self.px(12.),
                        rect.y(),
                        rect.width().saturating_sub(self.px(24.) as u32).max(1),
                        rect.height(),
                    ),
                    Align::Center,
                )?;
            }
            (None, _) => {}
        }
        self.old_art()?;
        if let (Some(game), Some(meta)) = (game, layout.meta) {
            self.faded(meta.opacity, |ui| {
                ui.game_meta(game, &meta, (system, cursor), data, theme)
            })?;
        }
        Ok(())
    }
    /// Year, players and when it was last played, under the cover.
    fn game_meta(
        &mut self,
        game: &archr_index::Game,
        meta: &crate::layout::Meta,
        (system, cursor): (&str, usize),
        data: &dyn DataSource,
        theme: &Theme,
    ) -> Result<(), String> {
        let rect = self.area(meta.rect);
        let size = meta.size * 480.;
        let mut parts = Vec::new();
        if let Some(year) = game.year {
            parts.push(year.to_string());
        }
        if let Some(players) = &game.players {
            parts.push(self.catalog.players(players));
        }
        let played = game
            .last_played
            .map(|timestamp| self.catalog.relative_time(timestamp, self.frame.unix))
            .unwrap_or_default();
        // One line, shrinking down to the theme's smallest text; else the
        // facts on one line and "played" on the next. Nothing is cut.
        let facts = data
            .subtitle(system, cursor)
            .map_or_else(|| parts.join(" · "), str::to_owned);
        let (mut size, floor) = (size, self.frame.min_size());
        let (fw, pw, gap) = loop {
            let fw = self.measure(&facts, Face::Regular, size)?;
            let pw = self.measure(&played, Face::Regular, size)?;
            let gap = if pw > 0 && fw > 0 {
                self.px(8.) as u32
            } else {
                0
            };
            if fw + gap + pw <= rect.width() || size <= floor {
                break (fw, pw, gap);
            }
            size = (size - 1.).max(floor);
        };
        let (y, h) = (rect.y(), rect.height());
        let ink = (Face::Regular, size, theme.muted);
        if fw + gap + pw <= rect.width() {
            self.label(&facts, ink, Rect::new(rect.x(), y, fw.max(1), h))?;
            self.label_aligned(
                &played,
                ink,
                Rect::new(rect.right() - pw as i32, y, pw.max(1), h),
                Align::Right,
            )?;
        } else {
            let line = (f32::from(self.frame.font_size(size)) * 1.25).round() as i32;
            let mut lines = self.wrap(&facts, Face::Regular, size, rect.width())?;
            lines.extend(self.wrap(&played, Face::Regular, size, rect.width())?);
            for (n, text) in lines.iter().enumerate() {
                let at = Rect::new(rect.x(), y + line * n as i32, rect.width(), line as u32);
                self.label(text, ink, at)?;
            }
        }
        Ok(())
    }
    fn footer(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
    ) -> Result<(), String> {
        let height = self.frame.height;
        let h = self.frame.size(theme.footer_height).round().max(1.) as u32;
        let y = height as i32 - h as i32;
        self.look.outlining = true;
        let drawn = self.footer_hints(app, data, theme, layout, (y, h));
        self.look.outlining = false;
        drawn
    }
    fn footer_hints(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
        (y, h): (i32, u32),
    ) -> Result<(), String> {
        let width = self.frame.width;
        if layout.divider {
            self.divider(0, y, width, theme.border)?;
        }
        let moving = app.moving();
        let hint_keys = &self.hint_keys(app, data, layout)[..];
        let left = self.placed_hints(hint_keys, theme, (width, y, h))?;
        // A ROMs partition that cannot be written stays in sight on both
        // lists until it is fixed (Storage tells more).
        let alert = self.status.as_ref().and_then(|s| s.roms).filter(|_| {
            moving.is_none() && matches!(app.screen, Screen::Systems | Screen::Games { .. })
        });
        if let Some(key) = alert {
            let text = self.catalog.text(key);
            return self.footer_alert(&text, theme, (y, h), left);
        }
        let modules = matches!(&app.screen, Screen::Games { system, .. }
            if system == crate::modules::SYSTEM && layout.summary && layout.list.mark != Mark::Grid);
        if modules {
            let n = data.games(crate::modules::SYSTEM).len();
            let text =
                self.catalog
                    .plural("modules.listed", n as f64, &[("count", &n.to_string())]);
            self.label(
                &text,
                (Face::Regular, 13., theme.muted),
                Rect::new(self.px(24.), y, (left - self.px(40.)).max(1) as u32, h),
            )?;
        }
        if matches!(app.screen, Screen::Systems) && (layout.summary || moving.is_some()) {
            let width = (left - self.px(40.)).max(1) as u32;
            let (text, size, ink) = match moving {
                Some((name, n, total)) => {
                    let title = system_title(name, data, &self.catalog);
                    let (catalog, frame, fonts) = (&self.catalog, self.frame, &mut self.text);
                    let em = self.tracking;
                    let (text, size) = fit_status(
                        &title,
                        width,
                        |name, status| status_text(catalog, name, (n, total), status),
                        |text, size| {
                            fonts
                                .as_mut()
                                .ok_or_else(|| catalog.text("error.font_init"))?
                                .measure(
                                    text,
                                    Face::Regular,
                                    (frame.font_size(size), frame.font_size_exact(size)),
                                    tracking_for(em, size, frame.font_size(size)),
                                )
                                .map_err(|e| localized_error(catalog, e))
                        },
                    )?;
                    (text, size, theme.text)
                }
                None => (library_summary(data, &self.catalog), 13., theme.muted),
            };
            self.label(
                &text,
                (Face::Regular, size, ink),
                Rect::new(self.px(24.), y, (left - self.px(40.)).max(1) as u32, h),
            )?;
        }
        Ok(())
    }
    /// The buttons and actions the footer offers on `app`'s screen.
    fn hint_keys(
        &self,
        app: &App,
        data: &dyn DataSource,
        layout: &Layout,
    ) -> Vec<(char, &'static str)> {
        let details: Vec<(char, &'static str)>;
        let keys: &[(char, &'static str)] = match app.screen {
            Screen::Details { .. } => {
                let action = crate::state::DETAILS_ACTIONS[app.details_focus.min(2)];
                details = [
                    ('A', action),
                    ('↕', "details.scroll"),
                    ('Y', "details.options"),
                    ('B', "hint.back"),
                ]
                .into_iter()
                .filter(|(button, _)| *button != '↕' || self.details_overflow > 0)
                .collect();
                &details
            }
            Screen::Systems if app.moving().is_some() => &[
                ('↕', "hint.move"),
                ('A', "hint.confirm"),
                ('B', "hint.cancel"),
            ],
            Screen::Systems => &[('A', "hint.open"), ('Y', "hint.menu")],
            // A module row opens; Y shows its details. The grid's hints put
            // Back last, as the shelves' footer does.
            Screen::Games { ref system, .. }
                if system == crate::modules::SYSTEM && layout.list.mark == Mark::Grid =>
            {
                &[
                    ('A', "hint.open"),
                    ('Y', "menu.details"),
                    ('B', "hint.back"),
                ]
            }
            Screen::Games { ref system, .. } if system == crate::modules::SYSTEM => &[
                ('A', "hint.open"),
                ('B', "hint.back"),
                ('Y', "menu.details"),
            ],
            Screen::Games {
                ref system,
                ref folder,
            } if App::level(data, system, folder)
                .is_some_and(|l| l.folder(app.cursor).is_some()) =>
            {
                &[('A', "hint.open"), ('B', "hint.back"), ('Y', "hint.menu")]
            }
            Screen::Games { .. } => &[
                ('A', "hint.play"),
                ('B', "hint.back"),
                ('X', "hint.favorite"),
                ('Y', "hint.menu"),
            ],
            _ => &[('A', "hint.choose"), ('B', "hint.close")],
        };
        keys.to_vec()
    }
    /// A warning icon and text left of the hints: one line, smaller if it
    /// must, else two; never cut.
    fn footer_alert(
        &mut self,
        text: &str,
        theme: &Theme,
        (y, h): (i32, u32),
        left: i32,
    ) -> Result<(), String> {
        let icon = self.px(16.);
        let x = self.px(24.);
        self.icon(
            Glyph::Alert,
            Rect::new(x, y + (h as i32 - icon) / 2, icon as u32, icon as u32),
            theme.warning,
        )?;
        let start = x + icon + self.px(8.);
        let width = (left - self.px(16.) - start).max(1) as u32;
        // Greedy lines, smaller until two fit; three at the smallest size.
        let floor = self.frame.min_size().max(12.);
        let mut size = 13.;
        let lines = loop {
            let mut lines: Vec<String> = vec![String::new()];
            for word in text.split(' ') {
                let line = lines.last_mut().expect("a line");
                let joined = if line.is_empty() {
                    word.to_owned()
                } else {
                    format!("{line} {word}")
                };
                if line.is_empty() || self.measure(&joined, Face::Regular, size)? <= width {
                    *line = joined;
                } else {
                    lines.push(word.to_owned());
                }
            }
            if lines.len() <= 2 || size <= floor {
                break lines;
            }
            size -= 0.5;
        };
        let step = self.px(size + 4.);
        let top = y + (h as i32 - step * lines.len() as i32) / 2;
        for (n, line) in lines.iter().enumerate() {
            self.label(
                line,
                (Face::Regular, size, theme.warning),
                Rect::new(start, top + step * n as i32, width, step as u32),
            )?;
        }
        Ok(())
    }
    fn hints<B: Copy + Into<HintButton>>(
        &mut self,
        hints: &[(B, &str)],
        theme: &Theme,
        width: u32,
        y: i32,
        h: u32,
    ) -> Result<i32, String> {
        let labels: Vec<(HintButton, String)> = hints
            .iter()
            .map(|&(button, key)| (button.into(), self.catalog.text(key)))
            .collect();
        self.hint_labels(&labels, theme, width, y, h)
    }
    /// The footer hints where the theme puts them (`[hints]`): packed to the
    /// right as always, or gathered in a capsule of glass at a side.
    fn placed_hints<B: Copy + Into<HintButton>>(
        &mut self,
        hints: &[(B, &str)],
        theme: &Theme,
        at: (u32, i32, u32),
    ) -> Result<i32, String> {
        let labels: Vec<(HintButton, String)> = hints
            .iter()
            .map(|&(button, key)| (button.into(), self.catalog.text(key)))
            .collect();
        self.placed_labels(&labels, theme, at)
    }
    /// `placed_hints` with their texts already in the user's language.
    fn placed_labels(
        &mut self,
        hints: &[(HintButton, String)],
        theme: &Theme,
        (width, y, h): (u32, i32, u32),
    ) -> Result<i32, String> {
        use crate::screens::{HintsStyle, Side};
        let style = theme.screens.hints;
        if style == crate::screens::Hints::default() {
            return self.hint_labels(hints, theme, width, y, h);
        }
        // Their width: drawn once unseen.
        let margin = self.px(24.);
        let left = self.faded(0., |ui| ui.hint_labels(hints, theme, width, y, h))?;
        let used = (width as i32 - margin - left).max(0);
        let pad = self.px(12.);
        let right = match style.position {
            Side::Right => width as i32 - margin,
            Side::Center => (width as i32 + used) / 2,
            Side::Left => margin + pad + used,
        };
        if style.style == HintsStyle::Capsule && used > 0 {
            let ch = self.px(30.);
            let capsule = Rect::new(
                right - used - pad + self.px(6.),
                y + (h as i32 - ch) / 2,
                (used + 2 * pad - self.px(6.)) as u32,
                ch as u32,
            );
            self.glass(capsule, ch as f32 / 2., &theme.glass_or_default())?;
        }
        self.hint_labels(hints, theme, (right + margin) as u32, y, h)
    }
    /// The hints with their texts already in the user's language.
    fn hint_labels(
        &mut self,
        hints: &[(HintButton, String)],
        theme: &Theme,
        width: u32,
        y: i32,
        h: u32,
    ) -> Result<i32, String> {
        let mut right = width as i32 - self.px(24.);
        for (button, label) in hints.iter().rev() {
            let button = *button;
            let word = match button {
                HintButton::Start => Some("START"),
                HintButton::Select => Some("SELECT"),
                HintButton::StartSelect => Some("START + SELECT"),
                _ => None,
            };
            let start = word.is_some();
            let letter = |key| {
                ['A', 'B', 'X', 'Y']
                    .iter()
                    .position(|k| *k == key)
                    .map_or(key, |n| self.face_letters[n])
            };
            let buttons = match button {
                HintButton::Key(key) => [Some(letter(key)), None],
                HintButton::Pair(left, right) => [Some(letter(left)), Some(letter(right))],
                HintButton::Start | HintButton::Select | HintButton::StartSelect => [None, None],
            };
            let paired = buttons[1].is_some();
            // The START badge holds its word, which the text floor may widen.
            let start_w = if let Some(word) = word {
                self.px(45.)
                    .max(self.measure(word, Face::Regular, 10.)? as i32 + self.px(10.))
            } else {
                0
            };
            // `[hints] lit`: A's in the text colour, the others secondary.
            let lit = theme.screens.hints.lit;
            let primary = lit && button == HintButton::Key('A');
            let ink = match (lit, primary, self.hint_ink.as_ref()) {
                (_, _, Some(own)) => own.color.unwrap_or(theme.text),
                (_, true, _) => theme.text,
                (true, false, _) => theme.text_secondary,
                (false, _, _) => theme.muted,
            };
            right = self.packed_label(
                label,
                (Face::Regular, 13., ink),
                (right, y, h),
                u32::MAX,
                Align::Left,
            )? - self.px(6.)
                - if start {
                    start_w
                } else {
                    self.px(if paired { 50. } else { 20. })
                };
            if let Some(word) = word {
                let badge = Rect::new(
                    right,
                    y + (h as i32 - self.px(20.)) / 2,
                    start_w as u32,
                    self.px(20.) as u32,
                );
                if !theme.user.text_hints {
                    self.rounded(badge, self.px(5.) as f32, theme.badge, None)?;
                }
                self.label_aligned(word, (Face::Regular, 10., theme.text), badge, Align::Center)?;
            }
            if paired {
                self.label_aligned(
                    "/",
                    (Face::Regular, 13., theme.muted),
                    Rect::new(right + self.px(20.), y, self.px(10.) as u32, h),
                    Align::Center,
                )?;
            }
            for (n, button) in buttons.into_iter().flatten().enumerate() {
                let badge = self.frame.square(
                    right + self.px(n as f32 * 30.),
                    y + (h as i32 - self.px(20.)) / 2,
                    20.,
                );
                // Appearance: the letter alone, in the text colour; a
                // free screen's hints: in their own colors and style.
                let own = self.hint_ink.clone();
                let letter_ink = own.as_ref().and_then(|h| h.color).unwrap_or(theme.text);
                if let Some(own) = own
                    .as_ref()
                    .filter(|h| h.style == crate::layout::HintStyle::Outline)
                {
                    let ring = own.badge.or(own.color).unwrap_or(theme.text);
                    let width = (1.5 * self.frame.scale).max(1.);
                    self.geometry.ring(
                        &mut self.canvas,
                        badge,
                        badge.height() as f32 / 2.,
                        width,
                        ring,
                    )?;
                }
                let plain = own
                    .as_ref()
                    .is_some_and(|h| h.style != crate::layout::HintStyle::Filled);
                let ringed = own
                    .as_ref()
                    .is_some_and(|h| h.style == crate::layout::HintStyle::Outline);
                if theme.user.text_hints || plain {
                    if button == '↕' {
                        let icon = self.frame.square(
                            badge.x() + (badge.width() as i32 - self.px(14.)) / 2,
                            badge.y() + (badge.height() as i32 - self.px(14.)) / 2,
                            14.,
                        );
                        self.icon(Glyph::ArrowUpDown, icon, letter_ink)?;
                    } else {
                        let outlining = std::mem::replace(&mut self.look.outlining, false);
                        self.label_aligned(
                            &button.to_string(),
                            (Face::Semibold, if ringed { 11. } else { 14. }, letter_ink),
                            badge,
                            Align::Center,
                        )?;
                        self.look.outlining = outlining;
                    }
                    continue;
                }
                if own.is_none() && self.framed("badge", badge)? {
                    if button == '↕' {
                        let icon = self.frame.square(
                            badge.x() + (badge.width() as i32 - self.px(14.)) / 2,
                            badge.y() + (badge.height() as i32 - self.px(14.)) / 2,
                            14.,
                        );
                        self.icon(Glyph::ArrowUpDown, icon, theme.text)?;
                        continue;
                    }
                    let outlining = std::mem::replace(&mut self.look.outlining, false);
                    self.label_aligned(
                        &button.to_string(),
                        (Face::Semibold, 12., theme.text),
                        badge,
                        Align::Center,
                    )?;
                    self.look.outlining = outlining;
                    continue;
                }
                let size = self.px(11.).clamp(MIN_TEXT, 128) as u16;
                self.text
                    .as_mut()
                    .ok_or_else(|| self.catalog.text("error.font_init"))?
                    .draw_badge(
                        &mut self.canvas,
                        if button == '↕' { ' ' } else { button },
                        size,
                        match (lit, primary, own.as_ref()) {
                            (_, _, Some(own)) => own.badge.or(own.color).unwrap_or(theme.badge),
                            (_, true, _) => theme.text,
                            (true, false, _) => Rgba {
                                a: 51,
                                ..theme.text
                            },
                            (false, _, _) => theme.badge,
                        },
                        match own.as_ref() {
                            Some(own) => own.letter.unwrap_or(theme.background),
                            None if primary => theme.background,
                            None => theme.text,
                        },
                        badge,
                    )?;
                if button == '↕' {
                    let icon = self.frame.square(
                        badge.x() + (badge.width() as i32 - self.px(14.)) / 2,
                        badge.y() + (badge.height() as i32 - self.px(14.)) / 2,
                        14.,
                    );
                    // A free screen's disc: the arrow in its letter's color.
                    let ink = own
                        .as_ref()
                        .map_or(theme.text, |own| own.letter.unwrap_or(theme.background));
                    self.icon(Glyph::ArrowUpDown, icon, ink)?;
                }
            }
            right -= self.px(16.);
        }
        Ok(right + self.px(16.))
    }
    fn scrim(&mut self, theme: &Theme, strength: f32) -> Result<(), String> {
        let Frame { width, height, .. } = self.frame;
        let scrim = Rgba {
            a: (f32::from(theme.scrim.a) * strength).round().min(255.) as u8,
            ..theme.scrim
        };
        self.canvas.set_draw_color(color(scrim));
        self.canvas.fill_rect(Rect::new(0, 0, width, height))
    }
    fn modal(&mut self, theme: &Theme, spec: (f32, f32, f32, i32)) -> Result<Rect, String> {
        let (w, clearance, h, optical_offset) = spec;
        let Frame { width, height, .. } = self.frame;
        let w = (self.px(w) as u32)
            .min(width.saturating_sub(self.px(clearance) as u32))
            .max(1);
        let h = self.px(h) as u32;
        let panel = Rect::new(
            (width - w) as i32 / 2,
            (height.saturating_sub(h) as i32 / 2 + optical_offset).max(0),
            w,
            h,
        );
        self.panel(
            panel,
            self.frame.size(theme.radius_card),
            theme.surface_elevated,
            theme.border,
        )?;
        Ok(panel)
    }
    /// The width of a question over the browsing screens: the theme's
    /// `[dialog]` width, else `default` reference pixels; never wider than
    /// the screen less 16 px a side.
    fn question_width(&self, theme: &Theme, default: f32) -> i32 {
        let w = theme.screens.dialog.width.map_or(default, |w| w * 480.);
        self.px(w)
            .min(self.frame.width as i32 - self.px(32.))
            .max(1)
    }
    /// The panel of such a question: the theme's `[dialog]` corners and
    /// glass, else the raised `fill` with `radius` as always.
    fn question_panel(
        &mut self,
        theme: &Theme,
        panel: Rect,
        radius: f32,
        fill: Rgba,
    ) -> Result<(), String> {
        let style = theme.screens.dialog;
        let radius = style.radius.map_or(radius, |r| self.frame.size(r));
        if style.glass {
            self.cast_shadow(panel, radius)?;
            // Glass over a dimmed screen: the theme's surface under it,
            // nearly opaque, so the page under it never reads through.
            self.rounded(
                panel,
                radius,
                Rgba {
                    a: 240,
                    ..theme.surface
                },
                None,
            )?;
            self.glass(panel, radius, &theme.glass_or_default())
        } else {
            self.panel(panel, radius, fill, theme.border)
        }
    }
    /// An answer of such a question. With the theme's `buttons = "row"` a
    /// pill, the focused one lit (red when it destroys or restarts), the
    /// other on the raised surface with its word red when it would; else
    /// `plain` (fill, border, ink, face) in the launcher's button. Returns
    /// the ink and face of its word.
    fn answer_button(
        &mut self,
        theme: &Theme,
        rect: Rect,
        radius: f32,
        (focused, danger): (bool, bool),
        plain: (Rgba, Option<Rgba>, Rgba, Face),
    ) -> Result<(Rgba, Face), String> {
        let (fill, border, ink, face, radius) = match (theme.screens.dialog.buttons_row, focused) {
            (false, _) => (plain.0, plain.1, plain.2, plain.3, radius),
            (true, true) => (
                if danger {
                    theme.danger
                } else {
                    theme.highlight_bg
                },
                None,
                theme.highlight_text,
                Face::Semibold,
                rect.height() as f32 / 2.,
            ),
            (true, false) => (
                theme.surface_elevated,
                None,
                if danger { theme.danger } else { theme.text },
                Face::Semibold,
                rect.height() as f32 / 2.,
            ),
        };
        let frame = if focused { "button_selected" } else { "button" };
        if !self.framed(frame, rect)? {
            self.rounded(rect, radius, fill, border)?;
        }
        Ok((ink, face))
    }
    fn menu(&mut self, app: &App, data: &dyn DataSource, theme: &Theme) -> Result<(), String> {
        // The mockup combines a dimmed backdrop and its base scrim.
        self.pop_in(effects::Pop::Menu, "menu", (theme, 1.2), |ui| {
            if theme.screens.menu.context {
                ui.menu_card(app, data, theme)
            } else {
                ui.menu_panel(app, data, theme)
            }
        })?;
        // Above the scrim and in place: they replace the footer's own hints.
        let Frame { width, height, .. } = self.frame;
        let footer = self.frame.size(theme.footer_height).round().max(1.) as u32;
        self.hints(
            &[('A', "hint.choose"), ('B', "hint.close")],
            theme,
            width,
            height as i32 - footer as i32,
            footer,
        )?;
        Ok(())
    }
    fn menu_panel(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
    ) -> Result<(), String> {
        let Frame { now, .. } = self.frame;
        let items = app.quick_menu_items(data);
        // Rows with a value are taller: the core's, and MangoHud's subtitle.
        let extra = |item: &QuickItem| match item {
            QuickItem::Core => 4.,
            QuickItem::Mangohud
            | QuickItem::Npu
            | QuickItem::OutputScale
            | QuickItem::Compat
            | QuickItem::Folders
            | QuickItem::FavoritesFirst => 6.,
            _ => 0.,
        };
        let has_core = matches!(items.first(), Some(QuickItem::Core));
        // The power actions (Sleep, Restart, Power off) sit under a divider.
        let power = |item: &QuickItem| {
            matches!(
                item,
                QuickItem::Suspend | QuickItem::Reboot | QuickItem::Shutdown
            )
        };
        let has_divider = items.iter().any(power);
        let panel_h = 80.
            + 42. * items.len() as f32
            + if has_divider { 10. } else { 0. }
            + if has_core { 2. } else { 0. }
            + if items.contains(&QuickItem::Mangohud) {
                6.
            } else {
                0.
            }
            + if items.contains(&QuickItem::Npu) {
                6.
            } else {
                0.
            }
            + if items.contains(&QuickItem::OutputScale) {
                6.
            } else {
                0.
            }
            + if items.contains(&QuickItem::Compat) {
                6.
            } else {
                0.
            }
            + if items.contains(&QuickItem::Folders) {
                6.
            } else {
                0.
            }
            + if items.contains(&QuickItem::FavoritesFirst) {
                6.
            } else {
                0.
            };
        // Optical centering: the approved modal sits 20px above center.
        let panel = self.modal(theme, (340., 32., panel_h, -self.px(20.)))?;
        let (title, subtitle) = if let Screen::QuickMenu {
            game: Some((system, game)),
        } = &app.screen
        {
            (
                data.games(system)
                    .get(*game)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| self.catalog.text("menu.title")),
                system_title(system, data, &self.catalog),
            )
        } else if let Some(system) = app.list_system() {
            (
                self.catalog.text("menu.title"),
                system_title(system, data, &self.catalog),
            )
        } else {
            (
                self.catalog.text("menu.title"),
                self.catalog.text("systems.title"),
            )
        };
        let x = panel.x() + self.px(24.);
        let content_w = panel.width().saturating_sub(self.px(48.) as u32).max(1);
        self.label(
            &title,
            (Face::Semibold, 16., theme.text),
            self.frame.row(panel, 24., 16., 24.),
        )?;
        self.label(
            &subtitle,
            (Face::Regular, 12., theme.muted),
            self.frame.row(panel, 24., 40., 16.),
        )?;
        let top = panel.y() + self.px(64.);
        let row = self.px(42.);
        let divider_index = items.iter().position(power).unwrap_or(usize::MAX);
        let separator = self.px(10.);
        let offsets: Vec<i32> = (0..items.len().max(1))
            .map(|index| {
                index as i32 * row
                    + self.px(items[..index].iter().map(extra).sum())
                    + if index >= divider_index { separator } else { 0 }
            })
            .collect();
        let offset = |index: usize| offsets[index.min(offsets.len() - 1)];
        let target = offset(app.cursor) as f32;
        self.menu_pill.retarget(target, now);
        if !self.menu_open {
            self.menu_pill.snap();
            self.menu_open = true;
        }
        let pill = Rect::new(
            panel.x() + self.px(12.),
            top + self.menu_pill.value(now).round() as i32,
            panel.width().saturating_sub(self.px(24.) as u32).max(1),
            self.px(40. + items.get(app.cursor).map_or(0., extra)) as u32,
        );
        self.rounded(
            pill,
            self.frame.size(theme.radius_item),
            theme.highlight_bg,
            None,
        )?;
        for (index, item) in items.iter().enumerate() {
            let y = top + offset(index);
            let item_height = self.px(40. + extra(item)) as u32;
            if index == divider_index {
                self.divider(x, y - self.px(6.), content_w, theme.border)?;
            }
            let selected = index == app.cursor;
            let c = selection(selected, theme.text, theme.highlight_text);
            let label = match item {
                QuickItem::Module(n) => {
                    let label = app.quick_module(*n, data).map(|(_, q)| q.label.clone());
                    let face = selection(selected, Face::Regular, Face::Semibold);
                    self.label(
                        &label.unwrap_or_default(),
                        (face, 15., c),
                        Rect::new(x, y, content_w, item_height),
                    )?;
                    continue;
                }
                _ => quick_key(item),
            };
            let label = self.catalog.text(label);
            let label = label.as_str();
            let face = selection(selected, Face::Regular, Face::Semibold);
            // Saves and Screenshots: how many (and when), then ›; the count
            // alone when the whole value leaves the label no room.
            if let Some((full, short)) = self.progress_value(app, *item) {
                let sc = selection(selected, theme.muted, theme.accent_text_secondary);
                let end = panel.right() - self.px(24.);
                let arrow = (Face::Regular, 16., sc);
                let right =
                    self.packed_label("›", arrow, (end, y, item_height), u32::MAX, Align::Left)?
                        - self.px(8.);
                let label_w = self.measure(label, face, 15.)? as i32;
                let room = right - x - label_w - self.px(12.);
                let value = if self.measure(&full, Face::Regular, 13.)? as i32 <= room {
                    full
                } else {
                    short
                };
                let style = (Face::Regular, 13., sc);
                let right = self.packed_label(
                    &value,
                    style,
                    (right, y, item_height),
                    u32::MAX,
                    Align::Left,
                )?;
                let width = (right - x - self.px(8.)).max(1) as u32;
                self.label(label, (face, 15., c), Rect::new(x, y, width, item_height))?;
                continue;
            }
            // The list by folder and favorites first: a switch, and what it
            // does on a second line.
            let switch = match item {
                QuickItem::Folders => Some((
                    app.list_system().is_some_and(|s| data.shows_folders(s)),
                    "menu.folders_detail",
                )),
                QuickItem::FavoritesFirst => {
                    Some((data.favorites_first(), "menu.favorites_first_detail"))
                }
                _ => None,
            };
            if let Some((on, detail)) = switch {
                let (w, h) = (self.px(38.), self.px(20.));
                let track = Rect::new(
                    panel.right() - self.px(24.) - w,
                    // Beside the label; the detail below has the whole row.
                    y + self.px(5.) + (self.px(19.) - h) / 2,
                    w as u32,
                    h as u32,
                );
                let lit = selection(selected, theme.highlight_bg, theme.highlight_text);
                self.rounded(
                    track,
                    h as f32 / 2.,
                    if on { lit } else { theme.badge },
                    None,
                )?;
                let knob = self.px(16.);
                let x_knob = track.x()
                    + if on {
                        w - knob - self.px(2.)
                    } else {
                        self.px(2.)
                    };
                let ink = selection(selected && on, theme.text, theme.highlight_bg);
                self.rounded(
                    Rect::new(x_knob, track.y() + self.px(2.), knob as u32, knob as u32),
                    knob as f32 / 2.,
                    ink,
                    None,
                )?;
                let width = (track.x() - x - self.px(8.)).max(1) as u32;
                let sc = selection(selected, theme.muted, theme.accent_text_secondary);
                self.label(
                    label,
                    (face, 15., c),
                    Rect::new(x, y + self.px(5.), width, self.px(19.) as u32),
                )?;
                let detail = self.catalog.text(detail);
                let floor = self.frame.min_size();
                let size = self.shrink(&detail, Face::Regular, 11.5, floor, content_w)?;
                self.label(
                    &detail,
                    (Face::Regular, size.unwrap_or(floor), sc),
                    Rect::new(x, y + self.px(25.), content_w, self.px(15.) as u32),
                )?;
                continue;
            }
            let value = match item {
                QuickItem::Core => Some(app.selected_core().1),
                QuickItem::Mangohud => Some(app.selected_mangohud().0),
                QuickItem::Npu => Some(app.selected_npu().0),
                QuickItem::OutputScale => Some(app.selected_output().0),
                QuickItem::Compat => Some(app.selected_compat().0),
                _ => None,
            };
            let Some(value) = value else {
                self.label(
                    label,
                    (face, 15., c),
                    Rect::new(x, y, content_w, item_height),
                )?;
                continue;
            };
            let value = match (item, value) {
                (QuickItem::Core, _) => app.core_label(&self.catalog),
                (QuickItem::Mangohud | QuickItem::Npu | QuickItem::OutputScale, "") => {
                    self.catalog.text("menu.as_system")
                }
                (QuickItem::Npu, value) => self.catalog.text(crate::settings::npu_label(value)),
                (QuickItem::OutputScale, value) => self
                    .catalog
                    .text(crate::settings::output_scale_label(value)),
                (QuickItem::Mangohud, "1") => self.catalog.text("settings.on"),
                (QuickItem::Mangohud, _) => self.catalog.text("settings.off"),
                (QuickItem::Compat, _) => self.catalog.text(compat_texts(app).0),
                (_, value) => value.to_owned(),
            };
            // MangoHud and NPU upscaling say whose choice this is: the
            // game's, over the system's.
            let system = match item {
                QuickItem::Mangohud if app.selected_mangohud().1 == "1" => Some("settings.on"),
                QuickItem::Mangohud => Some("settings.off"),
                QuickItem::Npu => Some(crate::settings::npu_label(app.selected_npu().1)),
                QuickItem::OutputScale => {
                    Some(crate::settings::output_scale_label(app.selected_output().1))
                }
                _ => None,
            };
            let detail = system
                .map(|system| {
                    let system = self.catalog.text(system);
                    self.catalog
                        .format("menu.mangohud_detail", &[("system", &system)])
                })
                .or_else(|| {
                    (*item == QuickItem::Compat).then(|| self.catalog.text(compat_texts(app).1))
                });
            // ‹ value ›, as the left and right buttons step it; beside both
            // lines, or on the first when the detail needs the whole row.
            let space = self.px(8.);
            let end = panel.right() - self.px(24.);
            let arrows =
                self.measure("‹", Face::Regular, 12.)? + self.measure("›", Face::Regular, 12.)?;
            // Half the row at least; more when the label leaves it free.
            let room = content_w
                .saturating_sub(self.measure(label, face, 15.)? + arrows + 4 * space as u32)
                .max(content_w / 2);
            let block = arrows + self.measure(&value, Face::Regular, 15.)?.min(room);
            let beside = content_w.saturating_sub(block + 3 * space as u32).max(1);
            let floor = self.frame.min_size();
            let mut band = (y, item_height);
            let mut detail_size = (11.5, beside);
            if let Some(detail) = &detail {
                band = (y + self.px(5.), self.px(19.) as u32);
                detail_size = match self.shrink(detail, Face::Regular, 11.5, floor, beside)? {
                    Some(size) => (size, beside),
                    None => {
                        let size = self.shrink(detail, Face::Regular, 11.5, floor, content_w)?;
                        (size.unwrap_or(floor), content_w)
                    }
                };
                if detail_size.1 == beside {
                    band = (y, item_height);
                }
            }
            let cc = selection(selected, theme.dim_text, theme.accent_text_secondary);
            let mut right = end;
            for (text, style, cap, align) in [
                ("›", (Face::Regular, 12., cc), u32::MAX, Align::Left),
                (value.as_str(), (Face::Regular, 15., c), room, Align::Right),
                ("‹", (Face::Regular, 12., cc), u32::MAX, Align::Left),
            ] {
                right =
                    self.packed_label(text, style, (right, band.0, band.1), cap, align)? - space;
            }
            let label_width = content_w.saturating_sub((end - right) as u32).max(1);
            let Some(detail) = detail else {
                self.label(
                    label,
                    (face, 15., c),
                    Rect::new(x, y, label_width, item_height),
                )?;
                continue;
            };
            let sc = selection(selected, theme.muted, theme.accent_text_secondary);
            let top = Rect::new(x, y + self.px(5.), label_width, self.px(19.) as u32);
            self.label(label, (face, 15., c), top)?;
            self.label(
                &detail,
                (Face::Regular, detail_size.0, sc),
                Rect::new(x, y + self.px(25.), detail_size.1, self.px(15.) as u32),
            )?;
        }
        Ok(())
    }
    fn notice(&mut self, message: &str, theme: &Theme) -> Result<(), String> {
        self.pop_in(effects::Pop::Notice, message, (theme, 1.0), |ui| {
            ui.notice_panel(message, theme)
        })
    }
    fn notice_panel(&mut self, message: &str, theme: &Theme) -> Result<(), String> {
        let lines: Vec<_> = message.split('\n').take(3).collect();
        let panel = self.modal(theme, (380., 48., 64. + lines.len() as f32 * 24., 0))?;
        for (i, line) in lines.iter().enumerate() {
            self.label_aligned(
                line,
                (Face::Semibold, 16., theme.text),
                self.frame.row(panel, 24., 32. + i as f32 * 24., 24.),
                Align::Center,
            )?;
        }
        Ok(())
    }
}
pub fn pixels(rect: Rect01, width: u32, height: u32) -> Rect {
    Rect::new(
        (rect.x * width as f32).round() as i32,
        (rect.y * height as f32).round() as i32,
        (rect.w * width as f32).round().max(1.) as u32,
        (rect.h * height as f32).round().max(1.) as u32,
    )
}
/// A game picture's box: `rect` in pixels, narrowed (or shortened) about its
/// centre to 4:3. A theme box sized as screen fractions is 4:3 only at the
/// proportion it was drawn for; on a 16:9 screen it would stretch the
/// picture, and one `[aspect.wide]` table also has to serve 3:2.
pub fn picture_pixels(rect: Rect01, width: u32, height: u32) -> Rect {
    let r = pixels(rect, width, height);
    let (w, h) = (r.width() as f32, r.height() as f32);
    let (fit_w, fit_h) = if w * 3. > h * 4. {
        (h * 4. / 3., h)
    } else {
        (w, w * 3. / 4.)
    };
    let (fit_w, fit_h) = (fit_w.round().max(1.), fit_h.round().max(1.));
    Rect::new(
        r.x() + ((w - fit_w) / 2.).round() as i32,
        r.y() + ((h - fit_h) / 2.).round() as i32,
        fit_w as u32,
        fit_h as u32,
    )
}
fn system_title(name: &str, data: &dyn DataSource, catalog: &I18n) -> String {
    if let Some(app) = data.apps().iter().find(|a| a.key == name) {
        return app.name.clone();
    }
    match name {
        "@favorites" => catalog.text("collections.favorites"),
        "@recent" => catalog.text("collections.recent"),
        crate::modules::SYSTEM => catalog.text("settings.modules"),
        _ => data
            .systems()
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.fullname.clone())
            .unwrap_or_else(|| name.to_owned()),
    }
}

/// Every unselected row shares one ink, so moving never repaints the rest
/// of the list.
fn row_style(
    theme: &Theme,
    list: &List,
    i: usize,
    collections: usize,
    cursor: usize,
) -> (Face, f32, Rgba) {
    let selected = i == cursor;
    let color = if selected {
        selection(list.mark == Mark::Bar, theme.highlight_text, theme.text)
    } else if i < collections {
        theme.muted
    } else {
        theme.text_secondary
    };
    (
        selection(selected, Face::Regular, Face::Semibold),
        selection(selected, list.font, list.selected_font) * 480.,
        color,
    )
}
/// Games in a system or collection.
fn system_count(name: &str, data: &dyn DataSource) -> usize {
    if name.starts_with('@') && !crate::modules::system_row(name) {
        data.collection_len(name)
    } else {
        data.systems()
            .iter()
            .find(|s| s.name == name)
            .map_or(0, |s| s.game_count as usize)
    }
}
fn library_summary(data: &dyn DataSource, catalog: &I18n) -> String {
    let systems = data
        .systems()
        .iter()
        .filter(|s| !s.name.starts_with('@') && s.game_count > 0 && !data.is_tools(&s.name))
        .count();
    let games = data
        .systems()
        .iter()
        .filter(|s| !s.name.starts_with('@') && !data.is_tools(&s.name))
        .map(|s| u64::from(s.game_count))
        .sum::<u64>();
    let count = |key, n: u64| catalog.plural(key, n as f64, &[("count", &n.to_string())]);
    catalog.format(
        "library.summary",
        &[
            ("systems", &count("systems.count", systems as u64)),
            ("games", &count("games.count", games)),
        ],
    )
}

/// First systems screen only: no SDL video calls, textures, sysfs or cover I/O.
/// `em` of tracking for text of `size` reference pixels drawn `px` tall,
/// in 1/64 pixel: titles (`TITLE_SIZE` and up) only.
fn tracking_for(em: f32, size: f32, px: u16) -> i16 {
    if em == 0. || size < crate::theme::TITLE_SIZE {
        return 0;
    }
    (em * f32::from(px) * 64.).round() as i16
}
pub fn prepare_first_frame<'font>(
    ttf: &'font Sdl2TtfContext,
    theme: &Theme,
    (root, theme_dir, system_icons_dir): (Option<&Path>, Option<&Path>, &Path),
    catalog: &I18n,
    data: &dyn DataSource,
    (width, height): (u32, u32),
    trace: StartupTrace,
) -> Result<PreparedText<'font>, String> {
    let frame = Frame::new(width, height);
    // The default theme is the folder of its icons.
    let default = system_icons_dir.parent().unwrap_or(system_icons_dir);
    let mut prepared = PreparedText::new(ttf, font_paths(theme, root, default), trace);
    let style = |face, size, color| Style {
        face,
        size: frame.font_size(size),
        color,
        tracking: 0,
    };
    let label = |prepared: &mut PreparedText,
                 text: &str,
                 (face, size, color),
                 width: Option<u32>|
     -> Result<u32, String> {
        let style = style(face, size, color);
        let width = match width {
            Some(w) => w,
            None => prepared.measure(text, face, style.size)?,
        };
        prepared.label(text, style, width)?;
        Ok(width)
    };
    label(
        &mut prepared,
        &Status::new(root, Instant::now()).clock,
        (Face::Mono, 13., theme.muted),
        None,
    )?;
    for glyph in catalog.text("systems.title").chars() {
        label(
            &mut prepared,
            &glyph.to_string(),
            (Face::Semibold, 12., theme.text),
            None,
        )?;
    }
    let systems = App::system_rows(data);
    let collections = systems.iter().take_while(|s| s.starts_with('@')).count();
    let view = theme.view(&theme.active_view);
    let list = &view.systems.list;
    let area = pixels(list.rect, width, height);
    let (top, bottom, margin, list_width) = (area.y(), area.bottom(), area.x(), area.width());
    let [row, selected, gap] = [list.row, list.selected, list.gap].map(|h| frame.size(h).round());
    let inset = if list.mark == Mark::Pill {
        frame.px(14.)
    } else {
        0
    };
    let mut first_icons = Vec::new();
    // The shelves open instead of the list: their tabs are the first
    // labels. Tiles show art, not labels: nothing to rasterize ahead.
    if let Some(home) = &view.home {
        for tab in &home.tabs {
            for face in [Face::Semibold, Face::Regular] {
                let ink = if face == Face::Semibold {
                    theme.text
                } else {
                    theme.text_secondary
                };
                label(
                    &mut prepared,
                    &catalog.text(tab.key()),
                    (face, 12., ink),
                    None,
                )?;
            }
        }
    }
    let rows = if list.mark == Mark::Tile || view.home.is_some() {
        &[][..]
    } else {
        &systems[..]
    };
    for (i, name) in rows.iter().enumerate() {
        let y = top
            + (i as f32 * (row + gap)
                + if i >= collections && collections > 0 {
                    frame.px(15.) as f32
                } else {
                    0.
                }
                + if i > 0 { selected - row } else { 0. })
            .round() as i32;
        if y >= bottom {
            break;
        }
        if name.starts_with('@') && !crate::modules::system_row(name) {
            first_icons.push((
                if name == "@favorites" {
                    Glyph::Star
                } else {
                    Glyph::Clock
                },
                frame.px(16.) as u32,
            ));
        }
        let count = system_count(name, data);
        let accent = i == 0 && list.mark == Mark::Pill;
        let count_width = label(
            &mut prepared,
            &if name == crate::moonlight::SYSTEM {
                String::new()
            } else {
                count.to_string()
            },
            (
                selection(i == 0, Face::Mono, Face::MonoMedium),
                13.,
                selection(accent, theme.dim_text, theme.accent_text_secondary),
            ),
            None,
        )?;
        let x = margin
            + inset
            + if i == 0 && inset == 0 {
                frame.px(14.)
            } else {
                0
            }
            + if name.starts_with('@') && !crate::modules::system_row(name) {
                frame.px(26.)
            } else {
                0
            };
        let right = margin + list_width as i32 - inset - count_width as i32 - frame.px(14.);
        let title = system_title(name, data, catalog);
        let (face, size, color) = row_style(theme, list, i, collections, 0);
        let width = (right - x).max(1) as u32;
        let minimum = f32::from(frame.font_size(0.)) / frame.scale;
        let (title, size, fits) = fit_system_name(&title, width, (size, minimum), |text, size| {
            prepared.measure(text, face, frame.font_size(size))
        })?;
        // As the list draws it: wrapped when too long and the row holds two lines.
        let rh = frame
            .size(if i == 0 { list.selected } else { list.row })
            .round();
        let lines = if !fits && rh >= 2. * f32::from(frame.font_size(size)) {
            system_art::wrap(title, width, |text| {
                prepared.measure(text, face, frame.font_size(size))
            })?
        } else {
            vec![title.to_owned()]
        };
        for line in &lines {
            label(&mut prepared, line, (face, size, color), Some(width))?;
        }
    }
    if systems.is_empty() {
        label(
            &mut prepared,
            &catalog.text("empty.systems"),
            (Face::Regular, 16., theme.muted),
            Some(list_width.saturating_sub(frame.px(28.) as u32).max(1)),
        )?;
    }
    prepared.prepare_icons(theme_dir, system_icons_dir, first_icons);
    // Deferred settings and move overlays must not read icons on the render thread.
    prepared.preload_icons(&[
        Glyph::ArrowUpDown,
        Glyph::ChevronsUpDown,
        Glyph::Shift,
        Glyph::Backspace,
        Glyph::Eye,
        Glyph::EyeOff,
        Glyph::Signal,
        Glyph::SignalLow,
        Glyph::SignalMedium,
        Glyph::SignalHigh,
        Glyph::Lock,
        Glyph::Check,
        Glyph::CircleX,
        Glyph::CircleCheck,
        Glyph::CircleDashed,
        Glyph::CircleAlert,
        Glyph::FolderOpen,
        Glyph::Download,
    ]);
    Ok(prepared)
}

impl PreparedText<'_> {
    /// Error banners are part of the initial frame too, including their shadow.
    pub fn prepare_notice(
        &mut self,
        message: &str,
        theme: &Theme,
        (width, height): (u32, u32),
    ) -> Result<(), String> {
        let frame = Frame::new(width, height);
        let panel_width = (frame.px(380.) as u32)
            .min(width.saturating_sub(frame.px(48.) as u32))
            .max(1);
        let width = panel_width.saturating_sub(frame.px(48.) as u32).max(1);
        for line in message.split('\n').take(3) {
            self.label(
                line,
                Style {
                    face: Face::Semibold,
                    size: frame.font_size(16.),
                    color: theme.text,
                    tracking: 0,
                },
                width,
            )?;
        }
        self.shadow = Some(Shadow::surface()?);
        Ok(())
    }
}

/// The default theme's regular font (themes/default/theme.toml), the face
/// Settings fall back to when a theme font cannot fit a word.
const DEFAULT_FONT: &str = "fonts/Inter-Regular.ttf";

pub(crate) fn font_paths(
    theme: &Theme,
    root: Option<&Path>,
    default: &Path,
) -> crate::text::FacePaths {
    let defaults = |mono: bool| {
        let names = if mono {
            [
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
            ]
        } else {
            [
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansCondensed.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ]
        };
        let mut paths = Vec::new();
        for name in names {
            if let Some(root) = root {
                paths.push(root.join(name.trim_start_matches('/')));
            }
            paths.push(PathBuf::from(name));
        }
        paths
    };
    let mut paths: crate::text::FacePaths = std::array::from_fn(|i| defaults(i == 2 || i == 3));
    paths[4].insert(0, default.join(DEFAULT_FONT));
    for (i, preferred) in [
        &theme.font,
        &theme.font_semibold,
        &theme.font_mono,
        &theme.font_mono_medium,
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(font) = preferred {
            paths[i].insert(0, font.clone());
        }
    }
    // A theme with one face remains valid; use that face before host fallbacks.
    if theme.font_semibold.is_none() {
        if let Some(font) = &theme.font {
            paths[1].insert(0, font.clone());
        }
    }
    if theme.font_mono_medium.is_none() {
        if let Some(font) = &theme.font_mono {
            paths[3].insert(0, font.clone());
        }
    }
    // Bold: the theme's bold face, else whatever semibold resolves to
    // (made bold when that is a regular weight).
    paths[5] = theme
        .font_bold
        .iter()
        .cloned()
        .chain(paths[1].clone())
        .collect();
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_text_under_ten_screen_pixels_at_any_size_or_scale() {
        for (width, height) in [(640, 480), (720, 720), (480, 320)] {
            for scale in [1., 0.5] {
                let mut frame = Frame::new(width, height);
                (frame.text, frame.font) = (scale, scale);
                for size in [0., 6., 8., 9., 10., 12., 13., 15., 17., 22.] {
                    let px = frame.font_size(size);
                    assert!(px >= 10, "{width}x{height} x{scale} at {size}: {px} px");
                }
                assert!(frame.font_size(frame.min_size()) >= 10);
            }
            // At 640x480 sizes from 10 px up are drawn as they are asked.
            assert_eq!(Frame::new(640, 480).font_size(13.), 13);
        }
        // The miniature, and only it, goes under the floor.
        let mut miniature = Frame::new(480, 320);
        miniature.floor = 0;
        assert_eq!(miniature.font_size(12.), 8);
        let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut opt_outs = Vec::new();
        let mut dirs = vec![sources];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if std::fs::read_to_string(&path)
                    .unwrap()
                    .contains(concat!("&mut self.ui.frame.", "floor, 0)"))
                {
                    opt_outs.push(path.file_stem().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        assert_eq!(opt_outs, ["mangohud"]);
    }
    #[test]
    fn tools_are_neither_systems_nor_games_in_the_library_summary() {
        struct Data(Vec<archr_index::cache::SystemEntry>);
        impl DataSource for Data {
            fn systems(&self) -> &[archr_index::cache::SystemEntry] {
                &self.0
            }
            fn games(&self, _: &str) -> &[archr_index::Game] {
                &[]
            }
            fn origin(&self, _: &str, _: usize) -> Option<(String, usize)> {
                None
            }
            fn cores(&self, _: &str) -> Vec<(String, String)> {
                vec![]
            }
            fn current_core(&self, _: &str, _: usize) -> Option<(String, String)> {
                None
            }
            fn is_tools(&self, system: &str) -> bool {
                system == "tools"
            }
        }
        let entry = |name: &str, game_count| archr_index::cache::SystemEntry {
            name: name.into(),
            fullname: name.into(),
            game_count,
            dir_mtime: 0,
            source_fingerprint: 0,
        };
        let data = Data(vec![
            entry("@moonlight", 1),
            entry("nes", 3),
            entry("tools", 7),
        ]);
        let catalog = I18n::load(Path::new("/nonexistent"), Some("en"), None);
        assert_eq!(library_summary(&data, &catalog), "1 system · 3 games");
    }
    #[test]
    fn move_status_fits_beside_its_hints_in_every_locale_without_ellipsis() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/fonts");
        let mut prepared = PreparedText::new(
            &ttf,
            std::array::from_fn(|_| vec![fonts.join("Inter-Regular.ttf")]),
            StartupTrace::default(),
        );
        let mut measure =
            |text: &str, size: f32| prepared.measure(text, Face::Regular, size as u16);
        for code in ["en", "pt_BR", "es", "ru", "de", "zh_CN"] {
            let i = I18n::load(
                &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales"),
                Some(code),
                None,
            );
            // Footer: 24px margins, three badges with 6px gap, 16px between hints, 40px clearance.
            let hints: u32 = ["hint.move", "hint.confirm", "hint.cancel"]
                .iter()
                .map(|key| measure(&i.text(key), 13.).unwrap() + 26)
                .sum::<u32>()
                + 32;
            // The label ends 16px left of the hints; 24px margins on both sides.
            let width = 640 - 24 - hints - 40 - 24 + 24;
            for name in [
                "Nintendo 64",
                "Super Nintendo Entertainment System (Super Famicom)",
                "MO/TO family (TO7, TO7/70, TO8, TO8D, TO9, TO9+, MO5 and MO6)",
                "Игровая приставка Sega Mega Drive (Genesis)",
            ] {
                let (text, size) = fit_status(
                    name,
                    width,
                    |name, status| status_text(&i, name, (12, 34), status),
                    &mut measure,
                )
                .unwrap();
                assert!(
                    measure(&text, size).unwrap() <= width,
                    "{code}: {text} at {size}"
                );
            }
        }
    }

    #[test]
    fn displaced_row_starts_from_its_previous_position_across_the_separator() {
        let metrics = (40., 15., 6.);
        // Rows: 2 collections, then systems; the first system (index 2) is lifted
        // above Recentes (index 1), leaving a single leading collection.
        let drawn_before = slot(1, 2, 2, metrics);
        let target_after = slot(2, 1, 1, metrics);
        assert_eq!(drawn_before, 40.);
        let start = drawn_before - target_after;
        assert_eq!(
            target_after + start,
            drawn_before,
            "no jump on the first frame"
        );
        // Within one section the offset is the row pitch plus the pill growth.
        assert_eq!(slot(4, 3, 2, metrics) - slot(3, 4, 2, metrics), 40. + 6.);
    }

    #[test]
    fn system_names_fit_selected_and_unselected_rows_without_ellipsis() {
        let _sdl = crate::SDL_TEST_LOCK.lock().unwrap();
        let ttf = sdl2::ttf::init().unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/fonts");
        let full = "MO/TO family (TO7, TO7/70, TO8, TO8D, TO9, TO9+, MO5 and MO6)";
        for selected in [false, true] {
            let face = selection(selected, "Inter-Regular", "Inter-SemiBold");
            let initial = selection(selected, 17., 18.);
            let path = fonts.join(format!("{face}.ttf"));
            let measure = |text: &str, size: f32| {
                let font = crate::text::production_font(&ttf, &path, size as u16);
                Ok(font.size_of(text).unwrap().0)
            };
            for (text, width, want) in [
                (full, 1000, full),
                (full, 280, "MO/TO family"),
                (full, 70, "MO/TO family"),
                (
                    "Super Nintendo Entertainment System",
                    200,
                    "Super Nintendo Entertainment System",
                ),
                ("Name (region) revision", 140, "Name (region) revision"),
            ] {
                let (name, size, fits) =
                    fit_system_name(text, width, (initial, 8.), measure).unwrap();
                assert!(fits);
                assert_eq!(name, want, "selected={selected}, width={width}");
                assert!(measure(name, size).unwrap() <= width);
                assert!((8. ..=initial).contains(&size));
                if width == 70 {
                    assert!(size < initial);
                }
                if width == 1000 || width == 280 {
                    assert_eq!(size, initial);
                }
            }
            let minimum_width = measure("MO/TO family", 8.).unwrap();
            let (name, size, fits) =
                fit_system_name(full, minimum_width, (initial, 8.), measure).unwrap();
            assert_eq!((name, size, fits), ("MO/TO family", 8., true));
            let (_, _, fits) = fit_system_name(full, 10, (initial, 8.), measure).unwrap();
            assert!(!fits, "too long even at the minimum: the row wraps it");
        }
    }

    #[test]
    fn panel_rows_preserve_single_rounding_of_combined_insets() {
        for height in [240, 350, 480, 720, 960, 1080] {
            let frame = Frame::new(640, height);
            for width in [1, 37, 340, 680] {
                let panel = Rect::new(10, 20, width, 256);
                assert_eq!(
                    frame.row(panel, 24., 16., 24.),
                    Rect::new(
                        panel.x() + frame.px(24.),
                        panel.y() + frame.px(16.),
                        width.saturating_sub(frame.px(48.) as u32).max(1),
                        frame.px(24.) as u32,
                    ),
                    "height={height}, width={width}"
                );
            }
        }
    }

    #[test]
    fn battery_glyph_tracks_charge_and_level() {
        for (percent, expected) in [
            (0, Glyph::Battery),
            (1, Glyph::BatteryLow),
            (25, Glyph::BatteryLow),
            (26, Glyph::BatteryMedium),
            (69, Glyph::BatteryMedium),
            (70, Glyph::BatteryFull),
            (100, Glyph::BatteryFull),
        ] {
            assert_eq!(
                battery_glyph(crate::status::Battery {
                    percent,
                    charging: false
                }),
                expected
            );
            assert_eq!(
                battery_glyph(crate::status::Battery {
                    percent,
                    charging: true
                }),
                Glyph::BatteryCharging
            );
        }
    }

    #[test]
    fn status_pill_orders_centers_and_hides_optional_items() {
        for scale in [1., 2.] {
            for (wifi, bluetooth) in [(false, false), (true, false), (false, true), (true, true)] {
                for percent_width in [None, Some(24)] {
                    let layout = status_layout(
                        (616. * scale) as i32,
                        (44. * scale) as u32,
                        scale,
                        (39. * scale) as u32,
                        (
                            percent_width.is_some(),
                            percent_width.map(|w| (w as f32 * scale) as u32),
                        ),
                        (wifi, bluetooth),
                    );
                    assert_eq!(layout.pill.right(), (616. * scale) as i32);
                    assert_eq!(layout.pill.height(), (26. * scale) as u32);
                    assert_eq!(layout.wifi.is_some(), wifi);
                    assert_eq!(layout.bluetooth.is_some(), bluetooth);
                    assert_eq!(layout.battery.is_some(), percent_width.is_some());
                    if let Some(battery) = layout.battery {
                        assert_eq!(battery.width(), (24. * scale) as u32);
                    }
                    assert_eq!(layout.percent.is_some(), percent_width.is_some());
                    let mut right = layout.pill.x() + (12. * scale) as i32;
                    for rect in [
                        layout.wifi,
                        layout.bluetooth,
                        Some(layout.clock),
                        layout.battery,
                        layout.percent,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        assert!(
                            rect.x() >= right,
                            "status items overlap or are out of order"
                        );
                        assert_eq!(rect.center().y(), (22. * scale) as i32);
                        right = rect.right();
                    }
                    assert_eq!(right + (12. * scale) as i32, layout.pill.right());
                }
            }
        }
        let on = status_layout(616, 44, 1., 39, (true, Some(24)), (true, false));
        let off = status_layout(616, 44, 1., 39, (true, Some(24)), (false, false));
        assert_eq!(on.pill.width(), 157);
        assert_eq!(off.pill.width(), 129);
        assert_eq!(on.clock.x() - on.wifi.unwrap().right(), 12);
        assert_eq!(off.wifi, None);
        assert_eq!(off.clock.x() - off.pill.x(), 12);
        assert_eq!(on.battery.unwrap().x() - on.clock.right(), 12);
        assert_eq!(on.percent.unwrap().x() - on.battery.unwrap().right(), 6);
        // The number hidden in Appearance: the icon stays and ends the pill.
        let bare = status_layout(616, 44, 1., 39, (true, None), (true, false));
        assert_eq!(bare.percent, None);
        assert_eq!(bare.pill.right() - bare.battery.unwrap().right(), 12);
        assert_eq!(bare.pill.width(), 157 - 6 - 24);
        // Bluetooth on: its icon between Wi-Fi and the clock, spaced alike;
        // only Bluetooth: first in the pill.
        let both = status_layout(616, 44, 1., 39, (true, Some(24)), (true, true));
        assert_eq!(both.pill.width(), 157 + 28);
        let (wifi, bluetooth) = (both.wifi.unwrap(), both.bluetooth.unwrap());
        assert_eq!(bluetooth.size(), wifi.size());
        assert_eq!(bluetooth.x() - wifi.right(), 12);
        assert_eq!(both.clock.x() - bluetooth.right(), 12);
        let alone = status_layout(616, 44, 1., 39, (true, Some(24)), (false, true));
        assert_eq!(alone.wifi, None);
        assert_eq!(alone.bluetooth.unwrap().x() - alone.pill.x(), 12);
    }
}

/// With `ARCHR_FRAME_STATS` set, a piece of work that took 5 ms or more is
/// logged by name (`theme view`, a frame's parts): what a slow frame spent.
pub fn span(name: &str, began: Instant) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("ARCHR_FRAME_STATS").is_some()) {
        return;
    }
    let ms = began.elapsed().as_secs_f32() * 1000.;
    if ms >= 5. {
        log::warn!("span {name}: {ms:.1} ms");
    }
}

/// The system allocator, counting the allocations and their bytes for the
/// frame stats (two relaxed atomic adds each): a test or a probe build may
/// make it its `#[global_allocator]`; the launcher does not, so nothing in
/// it stands between the launcher and glibc.
pub struct CountingAlloc;
pub static ALLOCS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static ALLOC_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
// SAFETY: every call goes to the system allocator unchanged; only counters
// are added.
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        ALLOCS.fetch_add(1, Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Relaxed);
        // SAFETY: the caller's contract is passed through.
        unsafe { std::alloc::System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        ALLOCS.fetch_add(1, Relaxed);
        ALLOC_BYTES.fetch_add(layout.size() as u64, Relaxed);
        // SAFETY: the caller's contract is passed through; the system's
        // calloc leaves fresh pages untouched (the default would write them).
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the caller's contract is passed through.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        ALLOCS.fetch_add(1, Relaxed);
        ALLOC_BYTES.fetch_add(size as u64, Relaxed);
        // SAFETY: the caller's contract is passed through.
        unsafe { std::alloc::System.realloc(ptr, layout, size) }
    }
}

/// With `ARCHR_FRAME_STATS` set, every two seconds of drawing logs how long
/// the frames took (work up to the present), how far apart they came and
/// how many allocations each made (from the end of the one before).
mod frame_stats {
    use std::{cell::RefCell, time::Instant};

    #[derive(Default)]
    struct Stats {
        since: Option<Instant>,
        last: Option<Instant>,
        work: Vec<f32>,
        gaps: Vec<f32>,
        allocs: (u64, u64),
        last_allocs: (u64, u64),
    }

    thread_local! {
        static ON: bool = std::env::var_os("ARCHR_FRAME_STATS").is_some();
        static STATS: RefCell<Stats> = RefCell::default();
    }

    pub fn frame(began: Instant) {
        if !ON.with(|on| *on) {
            return;
        }
        let now = Instant::now();
        STATS.with_borrow_mut(|s| {
            s.work.push((now - began).as_secs_f32() * 1000.);
            if let Some(last) = s.last {
                s.gaps.push((now - last).as_secs_f32() * 1000.);
            }
            s.last = Some(now);
            use std::sync::atomic::Ordering::Relaxed;
            let counted = (
                super::ALLOCS.load(Relaxed),
                super::ALLOC_BYTES.load(Relaxed),
            );
            if s.last_allocs != (0, 0) {
                s.allocs.0 += counted.0 - s.last_allocs.0;
                s.allocs.1 += counted.1 - s.last_allocs.1;
            }
            s.last_allocs = counted;
            let since = *s.since.get_or_insert(now);
            if (now - since).as_secs_f32() >= 2. {
                let line = |v: &mut Vec<f32>| {
                    v.sort_by(f32::total_cmp);
                    let at = |q: f32| {
                        v.get(((v.len() as f32 - 1.) * q) as usize)
                            .copied()
                            .unwrap_or(0.)
                    };
                    let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
                    format!(
                        "n={} mean={mean:.1} p50={:.1} p95={:.1} max={:.1}",
                        v.len(),
                        at(0.5),
                        at(0.95),
                        at(1.)
                    )
                };
                let frames = s.work.len().max(1) as u64;
                // Allocations are counted only under `CountingAlloc` (the
                // render tests'); the launcher runs on the plain system one.
                let allocs = if s.allocs.0 > 0 {
                    format!(
                        " | allocs/frame {} ({} KiB)",
                        s.allocs.0 / frames,
                        s.allocs.1 / frames / 1024
                    )
                } else {
                    String::new()
                };
                log::warn!(
                    "frame stats: work {} | gaps {}{allocs}",
                    line(&mut s.work),
                    line(&mut s.gaps)
                );
                s.allocs = (0, 0);
                s.work.clear();
                s.gaps.clear();
                s.since = Some(now);
            }
        });
    }
}
