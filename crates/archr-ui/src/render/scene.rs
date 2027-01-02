//! Free screens (docs/temas.md, Telas livres): the elements of a systems,
//! games or details screen drawn in their order, each in its box. Pictures
//! load on a worker at most one and a half times the screen's size (never
//! enlarged); until one arrives the element is simply not there.
use super::*;
use crate::{
    covers::CoverCache,
    layout::{
        Anim, Collection, Container, Data, Element, Fields, Fill, Font, Hints, Image, ImageFit,
        Kind, ListInk, Ring, Scene, Shape, Slices, Stars, Template, Text, VAlign, Video,
    },
    motion::{Motion, Tween, SELECT},
    primitives::nine_slice,
};
use std::collections::HashMap;
mod collection;

/// Decoded pictures a free screen keeps: the full-screen pictures of a
/// 1024x768 screen's system and its two neighbours, and the game's.
const SCENE_BUDGET: u64 = 48 << 20;
/// Each collection's item pictures (at their cells' size): a systems grid
/// of 30 tiles of 300x300 takes about 11 MiB.
const TILES_BUDGET: u64 = 24 << 20;

/// A focus that moves again sooner than this after the last move (the
/// d-pad held: it repeats every 80 ms) shows the new item at once.
const DEBOUNCE: Duration = Duration::from_millis(150);

/// The launcher's star: Lucide's (ISC), filled.
const STAR_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#fff" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"><path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"/></svg>"##;

/// Most pixels a clip is decoded at (a 640x480 clip's): a larger box is
/// filled by the GPU, so the cost on the RK3326 stays the details' one.
const CLIP_PIXELS: f32 = 640. * 480.;

/// The clip a free screen's `video` element wants played, for the host:
/// decoded at `size` (the box's shape) and drawn over the box.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub file: PathBuf,
    pub size: (u32, u32),
    pub fit: ImageFit,
    pub delay: Duration,
    pub repeat: bool,
}

/// The box's size, made smaller to at most `CLIP_PIXELS`.
fn clip_size(rect: Rect) -> (u32, u32) {
    let (w, h) = (rect.width() as f32, rect.height() as f32);
    let k = (CLIP_PIXELS / (w * h)).sqrt().min(1.);
    (
        (w * k).round().max(1.) as u32,
        (h * k).round().max(1.) as u32,
    )
}

/// An element's box this frame, its opacity (`outer` through a layer,
/// `inner` as it draws), and the layer's move: offset in pixels, size
/// and the point it grows about.
struct Placed {
    rect: Rect,
    rect01: crate::theme::Rect01,
    outer: f32,
    inner: f32,
    moved: Option<(f32, f32, f32, (i32, i32))>,
    /// Not in yet: transparent.
    hidden: bool,
}

/// What the screen knows this frame, for the elements' data.
struct Facts<'a> {
    system: String,
    /// A collection (favorites, recent) rather than a system or an app.
    collection: bool,
    name: String,
    maker: String,
    year: String,
    count: usize,
    games: String,
    favorites: usize,
    game: Option<&'a archr_index::Game>,
    players: String,
    rating: String,
    rating_short: String,
    clock: String,
    played: String,
    favorites_text: String,
    playtime: String,
    never: String,
    index: usize,
    total: usize,
    item: String,
    item_name: String,
    aspect: &'static str,
    /// The system's logo, picture and clip files, when it has them.
    logo: Option<PathBuf>,
    image: Option<PathBuf>,
    clip: Option<PathBuf>,
    /// The game's rating, 0 to 100.
    stars: Option<u8>,
}
impl Facts<'_> {
    fn value(&self, data: Data) -> String {
        let game = |f: &dyn Fn(&archr_index::Game) -> String| self.game.map(f).unwrap_or_default();
        match data {
            Data::System => self.system.clone(),
            Data::SystemName => self.name.clone(),
            Data::SystemMaker => self.maker.clone(),
            Data::SystemYear => self.year.clone(),
            Data::SystemCount => self.count.to_string(),
            Data::SystemGames => self.games.clone(),
            // ES-DE's game count: "24 jogos (1 favorito)", the favorites
            // even when none ("0 favoritos"), but not for a collection.
            Data::SystemGamesFull if !self.collection => {
                format!("{} ({})", self.games, self.favorites_text)
            }
            Data::SystemGamesFull => self.games.clone(),
            // A collection's favorites are not counted, as in ES-DE: blank.
            Data::SystemFavorites if self.collection => String::new(),
            Data::SystemFavorites => self.favorites.to_string(),
            Data::GameName => game(&|g| g.name.clone()),
            Data::GameDescription => game(&|g| g.details.description.clone()),
            Data::GameGenre => game(&|g| g.details.genre.clone()),
            Data::GameDeveloper => game(&|g| g.details.developer.clone()),
            Data::GamePublisher => game(&|g| g.details.publisher.clone()),
            Data::GameYear => game(&|g| g.year.map(|y| y.to_string()).unwrap_or_default()),
            Data::GamePlayers => self.players.clone(),
            Data::GamePlayersCount => game(&|g| g.players.clone().unwrap_or_default()),
            Data::GameRating => self.rating.clone(),
            Data::GameRatingShort => self.rating_short.clone(),
            Data::GamePlayCount => game(&|g| g.details.playcount.to_string()),
            Data::GamePlayTime => self.playtime.clone(),
            // The time alone: nothing when the game was never played.
            Data::GamePlayTimeOnly => game(&|g| {
                if g.details.playtime == 0 {
                    String::new()
                } else {
                    self.playtime.clone()
                }
            }),
            Data::GameDate | Data::GameDateMonth => game(&|g| {
                let d = &g.details.released;
                let part = |a: usize, b: usize| d.get(a..b).unwrap_or("");
                match (data, d.len()) {
                    (_, 0..=3) => String::new(),
                    (_, 4..=5) => part(0, 4).to_owned(),
                    (Data::GameDateMonth, _) | (_, 6..=7) => {
                        format!("{}-{}", part(0, 4), part(4, 6))
                    }
                    _ => format!("{}-{}-{}", part(0, 4), part(4, 6), part(6, 8)),
                }
            }),
            Data::GameLastPlayed => self.played.clone(),
            // Never played: the word for it (ES-DE's "Never").
            Data::GameLastPlayedNever if self.game.is_some() && self.played.is_empty() => {
                self.never.clone()
            }
            Data::GameLastPlayedNever => self.played.clone(),
            Data::GameCover
            | Data::GameScreenshot
            | Data::GameLogo
            | Data::GameVideo
            | Data::SystemLogo
            | Data::SystemImage
            | Data::SystemVideo => String::new(),
            Data::ListIndex => self.index.to_string(),
            Data::ListTotal => self.total.to_string(),
            Data::Item => self.item.clone(),
            Data::ItemName => self.item_name.clone(),
            Data::Aspect => self.aspect.to_owned(),
            Data::Clock => self.clock.clone(),
        }
    }
    /// The file of one of the system's or the game's pictures or clips.
    fn picture(&self, data: Data) -> Option<PathBuf> {
        match data {
            Data::SystemLogo => self.logo.clone(),
            Data::SystemImage => self.image.clone(),
            Data::SystemVideo => self.clip.clone(),
            Data::GameVideo => self.game?.video.clone(),
            Data::GameCover => self.game?.image.clone(),
            Data::GameScreenshot => self.game?.details.screenshot.clone(),
            Data::GameLogo => self.game?.details.logo.clone(),
            _ => None,
        }
    }
    fn has(&self, data: Data) -> bool {
        if data.file() {
            self.picture(data).is_some()
        } else {
            !self.value(data).is_empty()
        }
    }
}

/// A text wrapped: the text, the width, the size and the font (a scene's
/// file by its path: `Font::File(n)` is another file in another scene).
type Wrapping = (String, u32, u16, Font, Option<PathBuf>);
/// A text as `laid` left it: what it was laid for (to tell a hash's two
/// texts apart), its lines, size, room and line height, and when it was
/// last asked for.
struct LaidText {
    text: String,
    how: LaidHow,
    lines: std::rc::Rc<[String]>,
    size: f32,
    room: usize,
    line: i32,
    used: u64,
}
/// What lays a text out besides itself: the element's text style, the box,
/// the screen and the font files of the scene.
#[derive(Clone, PartialEq)]
struct LaidHow {
    style: [u32; 6],
    /// A scene's font file by its place (`Font::File(n)`): the laid texts
    /// go whenever the scene's files change.
    font: Font,
    rect: (u32, u32),
    frame: [u32; 6],
}
/// Laid texts kept, and their text's bytes at most: the oldest go first.
const LAID_KEPT: usize = 96;
const LAID_BYTES: usize = 512 << 10;
impl LaidText {
    fn bytes(&self) -> usize {
        self.text.len() + self.lines.iter().map(String::len).sum::<usize>()
    }
}
/// Wrapped texts kept (`SceneCache::wrapped`).
const WRAPPED_KEPT: usize = 16;
/// Sizes of drawings kept (`SceneCache::drawings`), and each one's room.
const DRAWINGS_KEPT: usize = 8;
const DRAWINGS_BUDGET: u64 = 8 << 20;

/// A drawing (SVG), which is rasterized at its box's size.
fn is_drawing(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}
/// A box's size for its drawing, in steps of 8 pixels.
fn drawing_bound(rect: Rect) -> (u32, u32) {
    let up = |v: u32| v.max(1).div_ceil(8) * 8;
    (up(rect.width()), up(rect.height()))
}

/// What a free screen keeps between frames.
#[derive(Default)]
pub(super) struct SceneCache<'t> {
    /// Its pictures, made for this folder and screen size.
    pictures: Option<(Option<PathBuf>, (u32, u32), CoverCache<'t>)>,
    /// A collection's item pictures, made for its cell (a tile of the
    /// systems' grid is small): one loader per folder and cell size, the
    /// last few kept, so that the systems' tiles are still there on the
    /// way back from a games screen. `tile` is the one in use.
    tiles: Vec<((Option<PathBuf>, (u32, u32)), CoverCache<'t>)>,
    tile: usize,
    /// The theme's drawings (SVG) at the size of their box, one loader per
    /// size: drawn from a larger picture, a line of one pixel breaks up
    /// into dots (EmulationStation rasterizes its SVG at the box's size).
    drawings: Vec<((Option<PathBuf>, (u32, u32)), CoverCache<'t>)>,
    /// The font files named, as given and as found in the theme folder
    /// (an empty path when missing: the regular face stands in).
    fonts: (Vec<String>, Option<PathBuf>, Vec<PathBuf>),
    /// The theme with the list element's colors over it.
    pub list: Option<(ListInk, Theme)>,
    /// Each system's logo, picture and clip files, found once per theme.
    pub systems: HashMap<String, [Option<PathBuf>; 3]>,
    /// Stars drawn at a few sizes: the launcher's (no file) and the theme's.
    stars: Vec<(Option<PathBuf>, u32, Texture<'t>)>,
    /// A carousel's place: its list, the cursor it last saw and where it
    /// stands counting every turn (a loop keeps going the same way).
    glide: Option<(String, usize, f32)>,
    /// A grid's focus growing in: its list, the item and how far.
    focus: Option<(String, usize, Tween)>,
    /// The screen's entrance and its focus's arrival (`enter`, `select`).
    show: Show,
    /// Texts wrapped in lines, by the text, width, size and font they
    /// were wrapped for: the last few, newest last (a screen has a handful;
    /// wrapping a description each frame took a tenth of it).
    wrapped: Vec<(Wrapping, std::rc::Rc<[String]>)>,
    /// Every text as laid last (`laid`): found by a hash of the text and
    /// what lays it, so a frame lays out and allocates nothing for a text
    /// that did not change.
    laid: HashMap<u64, LaidText>,
    laid_clock: u64,
    /// The laid texts' bytes (`LaidText::bytes`), under `LAID_BYTES`.
    laid_bytes: usize,
    /// Tiled pictures made once at their box's size: picture, box, scale
    /// and slices. Drawn tile by tile, a 4x4 pattern over the screen was
    /// 19 200 copies a frame (Albedo's scanlines), most of the frame's time.
    tiled: Vec<(TileKey, Texture<'t>)>,
}
type TileKey = (PathBuf, (u32, u32), u32, [u32; 4]);
/// Copies `texture` from `src` to `dst`, its colours times `tint`.
fn tinted(
    canvas: &mut sdl2::render::Canvas<sdl2::video::Window>,
    texture: &mut Texture<'_>,
    tint: Option<Rgba>,
    (src, dst): (Option<Rect>, Rect),
) -> Result<(), String> {
    if let Some(t) = tint {
        texture.set_color_mod(t.r, t.g, t.b);
        texture.set_alpha_mod(t.a);
    }
    let drawn = canvas.copy(texture, src, dst);
    texture.set_color_mod(255, 255, 255);
    texture.set_alpha_mod(255);
    drawn
}
/// Tiled pictures kept: a screen has one or two (a pattern, a background).
const TILED_KEPT: usize = 4;

/// When the screen came in and its focus last moved, for the elements'
/// `enter` and `select`.
#[derive(Default)]
struct Show {
    /// A free screen was drawn this frame, and the frame before.
    drawn: bool,
    before: bool,
    /// The screen and its item in focus, as last drawn.
    key: String,
    item: String,
    /// When the screen came in and the focus came to its item; None at
    /// rest, or when the move came too soon after the last to play.
    entered: Option<Instant>,
    selected: Option<Instant>,
    moved: Option<Instant>,
    /// How long this screen's entrances and arrivals take.
    spans: (Duration, Duration),
}

/// An element on its way in: off its place (pixels), smaller, see-through.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    dx: f32,
    dy: f32,
    scale: f32,
    alpha: f32,
}
impl Pose {
    const REST: Self = Self {
        dx: 0.,
        dy: 0.,
        scale: 1.,
        alpha: 1.,
    };
    fn moved(self) -> bool {
        self.dx.abs() >= 0.5 || self.dy.abs() >= 0.5 || (self.scale - 1.).abs() > 1e-3
    }
    fn then(self, other: Self) -> Self {
        Self {
            dx: self.dx + other.dx,
            dy: self.dy + other.dy,
            scale: self.scale * other.scale,
            alpha: self.alpha * other.alpha,
        }
    }
}
/// How long `anim` takes with `motion`, its delay included: reduced
/// motion only fades, briefly and at once; off, nothing moves.
fn span(anim: &Anim, motion: Motion) -> Duration {
    let duration = Duration::from_secs_f32(anim.duration);
    match motion {
        Motion::On => duration + Duration::from_secs_f32(anim.delay),
        _ => motion.fade(duration),
    }
}
/// Where `anim` has the element `secs` in, on a `screen` (w, h) in pixels.
fn pose(anim: &Anim, secs: f32, motion: Motion, (w, h): (f32, f32)) -> Pose {
    match motion {
        Motion::Off => Pose::REST,
        Motion::Reduced => {
            let fade = span(anim, motion).as_secs_f32().max(1e-3);
            Pose {
                alpha: (secs / fade).clamp(0., 1.),
                ..Pose::REST
            }
        }
        Motion::On => {
            let p = anim.ease.at((secs - anim.delay) / anim.duration);
            Pose {
                dx: anim.from.0 * w * (1. - p),
                dy: anim.from.1 * h * (1. - p),
                scale: anim.scale + (1. - anim.scale) * p,
                alpha: if anim.fade { p } else { 1. },
            }
        }
    }
}
impl<'t> SceneCache<'t> {
    pub fn poll(&mut self) -> bool {
        let tiles = self
            .tiles
            .iter_mut()
            .fold(false, |any, (_, c)| c.poll() | any);
        let drawings = self
            .drawings
            .iter_mut()
            .fold(false, |any, (_, c)| c.poll() | any);
        self.pictures.as_mut().is_some_and(|(_, _, c)| c.poll()) | tiles | drawings
    }
    /// Its caches' sizes (a soak test's).
    pub fn stats(&self) -> String {
        format!(
            "laid {} ({} KiB) | wrapped {} | tiles {} | drawings {} | tiled {} | stars {} | systems {}",
            self.laid.len(),
            self.laid_bytes >> 10,
            self.wrapped.len(),
            self.tiles.len(),
            self.drawings.len(),
            self.tiled.len(),
            self.stars.len(),
            self.systems.len()
        )
    }
    pub fn idle(&self) -> bool {
        self.pictures.as_ref().is_none_or(|(_, _, c)| c.idle())
            && self.tiles.iter().all(|(_, c)| c.idle())
            && self.drawings.iter().all(|(_, c)| c.idle())
    }
    /// The item pictures' loader in use.
    pub(super) fn tiles(&self) -> Option<&CoverCache<'t>> {
        self.tiles.get(self.tile).map(|(_, c)| c)
    }
    pub(super) fn tiles_mut(&mut self) -> Option<&mut CoverCache<'t>> {
        self.tiles.get_mut(self.tile).map(|(_, c)| c)
    }
    /// A grid's focus grown at once, and every element in its place.
    pub fn snap(&mut self) {
        if let Some((_, _, tween)) = &mut self.focus {
            tween.snap();
        }
        (self.show.entered, self.show.selected) = (None, None);
    }
    /// A grid's focus is still growing, or an element still coming in.
    pub fn active(&self, now: Instant) -> bool {
        let show = &self.show;
        let within = |at: Option<Instant>, span: Duration| {
            at.is_some_and(|at| now.saturating_duration_since(at) < span)
        };
        self.focus.as_ref().is_some_and(|(_, _, t)| t.active(now))
            || within(show.entered, show.spans.0)
            || within(show.selected, show.spans.1)
    }
    /// A new frame: a free screen not drawn in the last one comes in
    /// anew when it is (back from Settings, a game, another screen).
    pub fn begin_frame(&mut self) {
        self.show.before = std::mem::take(&mut self.show.drawn);
    }
}

impl<'t> Ui<'_, 't> {
    /// The free screen `scene` of `backdrop` (systems or games).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn scene(
        &mut self,
        app: &App,
        backdrop: &Screen,
        (rows, cursor): (&[String], usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
        layout: &Layout,
        scene: &Scene,
    ) -> Result<(), String> {
        let began = Instant::now();
        let drawn = self.scene_inner(
            app,
            backdrop,
            (rows, cursor),
            data,
            theme,
            art,
            layout,
            scene,
        );
        super::span("scene", began);
        drawn
    }
    #[allow(clippy::too_many_arguments)]
    fn scene_inner(
        &mut self,
        app: &App,
        backdrop: &Screen,
        (rows, cursor): (&[String], usize),
        data: &dyn DataSource,
        theme: &Theme,
        art: Art<'_, '_>,
        layout: &Layout,
        scene: &Scene,
    ) -> Result<(), String> {
        let began = Instant::now();
        let facts = self.facts(backdrop, (rows, cursor), data, theme);
        super::span("scene facts", began);
        self.scene_fonts(scene);
        let shown: Vec<&Element> = scene
            .elements
            .iter()
            .map(|e| e.for_system(&facts.system))
            .filter(|e| visible(e, &facts))
            .collect();
        // The details' scrolling text: how far it reaches below its box,
        // known before the hints (↕) and the host (↑/↓) need it.
        if matches!(backdrop, Screen::Details { .. }) {
            self.details_overflow = 0;
            for e in &shown {
                if let Kind::Text(t) = &e.kind {
                    if t.scroll {
                        let text = t.text.fill(|d| facts.value(d), |k| self.phrase(k));
                        let (lines, _, room, _) = self.laid(&text, t, self.area(e.rect))?;
                        self.details_overflow = lines.len().saturating_sub(room);
                    }
                }
            }
        }
        let poses = self.poses(scene, &shown, backdrop, (rows, cursor));
        let placed: Vec<Placed> = shown
            .iter()
            .zip(&poses)
            .map(|(e, pose)| self.placed(e, *pose))
            .collect();
        // Every picture shown, asked for at once: neighbours never evict
        // what is on screen.
        // A collection's items, placed for this frame, each with its data;
        // their pictures are asked for first, the focus's before the rest.
        // On the details screen a theme's list or carousel stays as on the
        // games screen, the game in focus (an EmulationStation theme has
        // no details screen of its own).
        let list_of = match backdrop {
            Screen::Details { system, game } => Some((
                Screen::Games {
                    system: system.clone(),
                    folder: String::new(),
                },
                *game,
            )),
            _ => None,
        };
        let (list_screen, list_cursor) = match &list_of {
            Some((screen, game)) => (screen, *game),
            None => (backdrop, cursor),
        };
        let mut spots = Vec::new();
        for (e, at) in shown.iter().zip(&placed) {
            if let Kind::Collection(c) = &e.kind {
                spots = self.spots(
                    c,
                    (at.rect, e.opacity),
                    list_screen,
                    (rows, list_cursor),
                    data,
                    theme,
                );
            }
        }
        let mut items: Vec<Vec<PathBuf>> = Vec::new();
        for (_, facts) in spots.iter().rev() {
            if let Some(c) = scene.collection() {
                for paths in [&c.item.image, &c.item.logo].map(|src| self.files(src, facts)) {
                    if !paths.is_empty() && !items.contains(&paths) {
                        items.push(paths);
                    }
                }
            }
        }
        // The items' pictures at most one and a half times their largest
        // cell (the focus grown), in steps of 32 pixels.
        let focus = scene.collection().map_or(1., |c| c.selected.scale);
        let cell = spots.iter().fold((0f32, 0f32), |(w, h), (spot, _)| {
            let (sw, sh) = spot.reach(focus);
            (w.max(sw), h.max(sh))
        });
        if !items.is_empty() {
            let step = |v: f32| ((v * 1.5 / 32.).ceil().max(1.) * 32.) as u32;
            let tiles = self.tile_pictures(theme.pixel_images, (step(cell.0), step(cell.1)));
            tiles.request_candidates(&items);
        }
        // The drawings at their boxes' sizes (as placed, before any motion).
        // Those of one size are asked for together: one by one, more than
        // its loader holds would push each other out.
        let mut drawings: Vec<((u32, u32), Vec<Vec<PathBuf>>)> = Vec::new();
        for e in &shown {
            if let Kind::Image(image) = &e.kind {
                let paths = self.sources(image, &facts);
                if paths.first().is_some_and(|p| is_drawing(p)) {
                    let bound = drawing_bound(self.area(e.rect));
                    match drawings.iter_mut().find(|(of, _)| *of == bound) {
                        Some((_, group)) => group.push(paths),
                        None => drawings.push((bound, vec![paths])),
                    }
                }
            }
        }
        let sizes = drawings.len();
        for (bound, paths) in drawings {
            self.drawing_pictures(theme.pixel_images, bound, sizes)
                .request_candidates(&paths);
        }
        let mut wanted: Vec<Vec<PathBuf>> = Vec::new();
        wanted.extend(self.wanted(shown.iter().copied(), &facts));
        // A large picture takes 0.3 s or more to load the first time on
        // the RK3326: the systems on either side are asked for once this
        // one's pictures are in, when three systems' worth fit the budget
        // (more would push each other out, loading forever).
        let mut near: Vec<Vec<PathBuf>> = Vec::new();
        if matches!(backdrop, Screen::Systems) && rows.len() > 1 {
            for next in [cursor + 1, cursor + rows.len() - 1] {
                let facts = self.facts(backdrop, (rows, next % rows.len()), data, theme);
                let next = scene
                    .elements
                    .iter()
                    .map(|e| e.for_system(&facts.system))
                    .filter(|e| visible(e, &facts));
                for paths in self.wanted(next, &facts) {
                    if !wanted.contains(&paths) && !near.contains(&paths) {
                        near.push(paths);
                    }
                }
            }
        }
        let pictures = self.scene_pictures(theme.pixel_images);
        pictures.request_candidates(&wanted);
        let held: Option<u64> = wanted.iter().map(|paths| pictures.bytes(&paths[0])).sum();
        if !near.is_empty() && held.is_some_and(|bytes| 3 * bytes <= SCENE_BUDGET) {
            pictures.request_around(&wanted, &near);
        }
        super::span("scene layout and requests", began);
        for (element, at) in shown.into_iter().zip(placed) {
            let Placed {
                rect,
                rect01,
                outer,
                inner,
                moved,
                hidden,
            } = at;
            // Not in yet: nothing to draw (the list and the clip keep
            // their state, so they always draw). An element at opacity 0
            // (a choice turned it off) is not drawn at all: text would
            // come out whole.
            let stateful = matches!(
                element.kind,
                Kind::List(_) | Kind::Video(_) | Kind::Collection(_)
            );
            if (hidden || element.opacity <= 0.) && !stateful {
                continue;
            }
            let turn = (element.rotate != 0.).then(|| {
                let (x, y) = element.pivot;
                (
                    f64::from(element.rotate),
                    (
                        rect.x() + (x * rect.width() as f32).round() as i32,
                        rect.y() + (y * rect.height() as f32).round() as i32,
                    ),
                )
            });
            self.layered_moved(outer, turn, moved, |ui| match &element.kind {
                Kind::Image(image) => {
                    let bound = drawing_bound(ui.area(element.rect));
                    ui.scene_image(image, (rect, Some(bound)), inner, &facts, theme)
                }
                Kind::Text(text) => {
                    let first = text.scroll.then_some(app.details_scroll);
                    ui.scene_text(text, (rect, first), inner, &facts, theme)
                }
                Kind::Rating(stars) => match facts.stars {
                    Some(0) if stars.hide_zero => Ok(()),
                    Some(rating) => ui.stars(stars, rating, rect, inner, &facts, theme),
                    // A game not rated, with the theme's empty stars: all
                    // empty, as ES-DE draws it.
                    None if facts.game.is_some() && stars.empty.is_some() && !stars.hide_zero => {
                        ui.stars(stars, 0, rect, inner, &facts, theme)
                    }
                    None => Ok(()),
                },
                Kind::Fields(fields) => ui.scene_fields(fields, rect, inner, &facts, theme),
                Kind::Fill(fill) => ui.scene_fill(fill, rect, inner),
                Kind::Frame(slices) => ui.scene_frame(slices, rect, &facts),
                // On the details screen the list keeps to its own box there
                // (above the buttons).
                Kind::List(ink) if list_of.is_some() => {
                    let mut own = layout.clone();
                    own.list.rect = rect01;
                    ui.scene_list(
                        app,
                        list_screen,
                        (rows, list_cursor),
                        data,
                        (theme, ink, &facts),
                        art,
                        &own,
                    )
                }
                Kind::List(ink) => ui.scene_list(
                    app,
                    list_screen,
                    (rows, list_cursor),
                    data,
                    (theme, ink, &facts),
                    art,
                    layout,
                ),
                Kind::Collection(c) => ui.collection(c, &spots, rect, theme),
                Kind::Video(video) => ui.scene_video(video, (rect, inner), &facts, theme, art),
                // The quick menu brings its own hints, in the footer.
                Kind::Hints(_) if matches!(app.screen, Screen::QuickMenu { .. }) => Ok(()),
                Kind::Hints(hints) => ui.scene_hints(app, data, theme, layout, (hints, rect)),
                Kind::Status(plain) => ui.status_pill(theme, Some(rect), *plain).map(|_| ()),
                Kind::SystemStatus(status) => ui.system_status(status, rect),
                Kind::Actions(look) => match facts.game {
                    Some(game) => {
                        let buttons = ui.details_buttons(app, game);
                        // The theme's colors over the launcher's.
                        let mut own = theme.clone();
                        if let Some(c) = look.color {
                            own.text = c;
                        }
                        if let Some(c) = look.fill {
                            own.surface = c;
                            own.border = c;
                        }
                        if let Some(c) = look.selected_color {
                            own.highlight_text = c;
                        }
                        if let Some(c) = look.selected_fill {
                            own.highlight_bg = c;
                        }
                        ui.actions_face = look.font.map(face);
                        ui.actions_right = look.right;
                        ui.actions_bar = look.selected_bar;
                        let drawn = ui.details_actions((&buttons, app.details_focus), rect, &own);
                        ui.actions_face = None;
                        ui.actions_right = false;
                        ui.actions_bar = None;
                        drawn
                    }
                    None => Ok(()),
                },
                Kind::Panel(panel) => {
                    let panel = crate::layout::Panel {
                        rect: rect01,
                        ..*panel
                    };
                    ui.layout_panel("panel", &panel, theme).map(|_| ())
                }
            })?;
        }
        Ok(())
    }

    /// Each shown element's pose this frame: the screen comes in when it
    /// was not drawn the frame before or is another screen (`enter`); the
    /// focus's item comes in when it moves, unless it moved again too soon
    /// after the last (`select`).
    fn poses(
        &mut self,
        scene: &Scene,
        shown: &[&Element],
        backdrop: &Screen,
        (rows, cursor): (&[String], usize),
    ) -> Vec<Pose> {
        let (now, motion) = (self.frame.now, self.motion);
        let key = collection::key(backdrop);
        let item = format!("{cursor}:{}", rows.get(cursor).map_or("", String::as_str));
        let longest = |pick: fn(&Element) -> Option<Anim>| {
            scene
                .elements
                .iter()
                .filter_map(pick)
                .map(|a| span(&a, motion))
                .max()
                .unwrap_or_default()
        };
        let spans = (longest(|e| e.enter), longest(|e| e.select));
        let show = &mut self.scene_cache.show;
        show.spans = spans;
        let animated = motion != Motion::Off;
        if !show.before || show.key != key {
            show.key = key;
            show.item = item;
            show.entered = (animated && !spans.0.is_zero()).then_some(now);
            (show.selected, show.moved) = (None, Some(now));
        } else if show.item != item {
            show.item = item;
            let soon = show
                .moved
                .is_some_and(|at| now.saturating_duration_since(at) < DEBOUNCE);
            show.selected = (animated && !soon && !spans.1.is_zero()).then_some(now);
            show.moved = Some(now);
        }
        show.drawn = true;
        let screen = (self.frame.width as f32, self.frame.height as f32);
        let secs =
            |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at).as_secs_f32());
        let (entered, selected) = (secs(show.entered), secs(show.selected));
        shown
            .iter()
            .map(|e| {
                let mut at = Pose::REST;
                if let (Some(anim), Some(secs)) = (&e.enter, entered) {
                    at = at.then(pose(anim, secs, motion, screen));
                }
                if let (Some(anim), Some(secs)) = (&e.select, selected) {
                    at = at.then(pose(anim, secs, motion, screen));
                }
                at
            })
            .collect()
    }

    /// Where `element` draws in `pose`: its box moved and grown when it
    /// draws to fit any box, else through a layer that is.
    fn placed(&self, element: &Element, pose: Pose) -> Placed {
        // Text and the launcher's pieces keep their size in a larger box.
        let fixed = matches!(
            element.kind,
            Kind::Text(_)
                | Kind::Fields(_)
                | Kind::Rating(_)
                | Kind::Collection(_)
                | Kind::Hints(_)
                | Kind::Status(_)
                | Kind::Actions(_)
        );
        // The list is placed by the layout, not by its box.
        let through = pose.moved()
            && (matches!(element.kind, Kind::List(_)) || fixed && (pose.scale - 1.).abs() > 1e-3);
        let (rect01, moved) = if through {
            let rect = self.area(element.rect);
            let middle = (rect.center().x(), rect.center().y());
            (element.rect, Some((pose.dx, pose.dy, pose.scale, middle)))
        } else {
            let r = element.rect;
            let (w, h) = (r.w * pose.scale, r.h * pose.scale);
            let rect01 = crate::theme::Rect01 {
                x: r.x + (r.w - w) / 2. + pose.dx / self.frame.width as f32,
                y: r.y + (r.h - h) / 2. + pose.dy / self.frame.height as f32,
                w,
                h,
            };
            (rect01, None)
        };
        // Pictures, text and boxes take an opacity as they draw; the
        // rest, and anything turned or moved whole, through a layer.
        let simple = matches!(
            element.kind,
            Kind::Image(_)
                | Kind::Text(_)
                | Kind::Rating(_)
                | Kind::Fields(_)
                | Kind::Collection(_)
                | Kind::Video(_)
                | Kind::Fill(Fill { gradient: None, .. })
        );
        let direct = simple && element.rotate == 0. && moved.is_none();
        let (mut outer, mut inner) = if direct {
            (1., element.opacity)
        } else {
            (element.opacity, 1.)
        };
        // A collection's opacity is its items' out of focus: it fades in
        // whole through the layer.
        if direct && !matches!(element.kind, Kind::Collection(_)) {
            inner *= pose.alpha;
        } else {
            outer *= pose.alpha;
        }
        Placed {
            rect: self.area(rect01),
            rect01,
            outer,
            inner,
            moved,
            hidden: pose.alpha < 0.004,
        }
    }

    /// The pictures of `shown` elements, each one's sources in order.
    fn wanted<'e>(
        &self,
        shown: impl Iterator<Item = &'e Element>,
        facts: &Facts<'_>,
    ) -> Vec<Vec<PathBuf>> {
        shown
            .filter_map(|e| match &e.kind {
                // Drawings load at their box's size (`drawing_pictures`).
                Kind::Image(image) => Some(self.sources(image, facts))
                    .filter(|paths| !paths.first().is_some_and(|p| is_drawing(p))),
                Kind::Video(Video {
                    still: Some(image), ..
                }) => Some(self.sources(image, facts)),
                _ => None,
            })
            .filter(|paths| !paths.is_empty())
            .collect()
    }

    /// `system`'s logo in the theme, picture and clip, as files that exist.
    fn system_pictures(&mut self, system: &str) -> [Option<PathBuf>; 3] {
        if let Some(found) = self.scene_cache.systems.get(system) {
            return found.clone();
        }
        let first = |files: Vec<PathBuf>| files.into_iter().find(|f| f.is_file());
        let found = [
            first(self.logo_files(system)),
            first(self.system_files(system)),
            first(self.clip_files(system)),
        ];
        self.scene_cache
            .systems
            .insert(system.to_owned(), found.clone());
        found
    }

    fn facts<'d>(
        &mut self,
        backdrop: &Screen,
        (rows, cursor): (&[String], usize),
        data: &'d dyn DataSource,
        theme: &Theme,
    ) -> Facts<'d> {
        let (system, game, index, total, item) = match backdrop {
            Screen::Games { system, folder } => {
                let (index, total) = match App::level(data, system, folder) {
                    Some(level) => (level.position(cursor), level.total()),
                    None => (cursor + 1, data.games(system).len()),
                };
                let game = App::list_game(data, system, folder, cursor)
                    .and_then(|g| data.games(system).get(g));
                let item = match App::level(data, system, folder)
                    .and_then(|l| l.folder(cursor).map(str::to_owned))
                {
                    Some(name) => name,
                    None => game
                        .and_then(|g| g.path.file_stem())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                };
                (system.clone(), game, index.min(total), total, item)
            }
            // Its place among the system's games.
            Screen::Details { system, game: at } => {
                let games = data.games(system);
                let game = games.get(*at);
                let item = game
                    .and_then(|g| g.path.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (system.clone(), game, at + 1, games.len(), item)
            }
            _ => {
                let system = rows.get(cursor).cloned().unwrap_or_default();
                (system.clone(), None, cursor + 1, rows.len(), system)
            }
        };
        let [logo, image, clip] = self.system_pictures(&system);
        let catalog = &self.shell.catalog;
        let (maker, year) = data.manufacturer(&system).unwrap_or_default();
        let count = system_count(&system, data);
        let rating = game
            .and_then(|g| g.details.rating)
            .map_or_else(String::new, |r| {
                format!("{:.1}", f32::from(r) / 20.).replace('.', &catalog.text("details.decimal"))
            });
        let rating_short = game
            .and_then(|g| g.details.rating)
            .map_or_else(String::new, |r| {
                let halves = (f32::from(r) / 10.).round() as u32;
                if halves % 2 == 0 {
                    (halves / 2).to_string()
                } else {
                    format!("{}{}5", halves / 2, catalog.text("details.decimal"))
                }
            });
        let item_name = match backdrop {
            Screen::Games { system, folder } => App::level(data, system, folder)
                .and_then(|l| l.folder(cursor).map(str::to_owned))
                .or_else(|| game.map(|g| g.name.clone()))
                .unwrap_or_default(),
            Screen::Details { .. } => game.map(|g| g.name.clone()).unwrap_or_default(),
            _ => system_title(&system, data, catalog),
        };
        Facts {
            item_name,
            name: system_title(&system, data, catalog),
            maker: maker.to_owned(),
            year: year.to_owned(),
            count,
            games: catalog.plural(
                "games.count",
                count as f64,
                &[("count", &count.to_string())],
            ),
            favorites: data.favorite_count(&system),
            favorites_text: {
                let n = data.favorite_count(&system);
                catalog.plural("favorites.count", n as f64, &[("count", &n.to_string())])
            },
            players: game
                .and_then(|g| g.players.as_deref())
                .map(|p| catalog.players(p))
                .unwrap_or_default(),
            played: game
                .and_then(|g| g.last_played)
                .map(|t| catalog.relative_time(t, self.frame.unix))
                .unwrap_or_default(),
            // Time played ("1h 5m"), or "never played" (as ES-DE, even
            // when the game was started: only the time counts).
            never: catalog.text("game.never"),
            playtime: game
                .map(|g| match g.details.playtime {
                    0 => catalog.text("game.unplayed"),
                    s if s >= 3600 => format!("{}h {}m", s / 3600, s % 3600 / 60),
                    s if s >= 60 => format!("{}m", s / 60),
                    s => format!("{s}s"),
                })
                .unwrap_or_default(),
            rating,
            rating_short,
            clock: self
                .shell
                .status
                .as_ref()
                .map(|s| s.clock.clone())
                .unwrap_or_default(),
            stars: game.and_then(|g| g.details.rating),
            logo,
            image,
            clip,
            game,
            index,
            total,
            item: item.trim_start_matches('@').to_owned(),
            system: super::system_art::art_key(&system).to_owned(),
            collection: super::system_art::collection(&system),
            aspect: theme.shape.aspect.name(),
        }
    }

    /// A catalog phrase (`@genre`): the scene's own, the details', or any key.
    fn phrase(&self, key: &str) -> String {
        for wanted in [
            format!("scene.{key}"),
            format!("details.{key}"),
            key.to_owned(),
        ] {
            if self.shell.catalog.has(&wanted) {
                return self.shell.catalog.text(&wanted);
            }
        }
        key.to_owned()
    }

    /// The font files the scene names, found once in the theme folder.
    fn scene_fonts(&mut self, scene: &Scene) {
        let stale = {
            let cache = &self.scene_cache.fonts;
            cache.0 != scene.fonts || cache.1 != self.theme_dir
        };
        if stale {
            // Other fonts measure otherwise: every text is laid again.
            self.scene_cache.laid.clear();
            self.scene_cache.laid_bytes = 0;
            let cache = &mut self.scene_cache.fonts;
            cache.2 = scene
                .fonts
                .iter()
                .map(|file| {
                    self.theme_dir
                        .as_deref()
                        .and_then(|dir| crate::theme::resolve_file(dir, file))
                        .unwrap_or_default()
                })
                .collect();
            cache.0.clone_from(&scene.fonts);
            cache.1.clone_from(&self.theme_dir);
        }
        if let Some(text) = &mut self.text {
            text.set_files(&self.scene_cache.fonts.2);
        }
    }

    /// The loader of the items' pictures for cells of `bound` pixels: the
    /// one already made for it, or a new one (the oldest of four goes).
    /// The loader of the drawings made for boxes of `bound` pixels: the
    /// one already made, or a new one (the oldest goes, never one of the
    /// `sizes` the screen shows now).
    fn drawing_pictures(
        &mut self,
        pixel: bool,
        bound: (u32, u32),
        sizes: usize,
    ) -> &mut CoverCache<'t> {
        let key = (self.theme_dir.clone(), bound);
        let cache = &mut self.scene_cache;
        cache.drawings.retain(|((dir, _), _)| *dir == key.0);
        let at = match cache.drawings.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                if cache.drawings.len() >= DRAWINGS_KEPT.max(sizes) {
                    cache.drawings.remove(0);
                }
                let creator = self.creator.expect("configured before drawing");
                let root = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
                let loader = CoverCache::within(
                    creator,
                    root.join("storage/.cache/archr-launcher/thumbs/scene"),
                    bound,
                    pixel,
                )
                .with_budget(DRAWINGS_BUDGET);
                cache.drawings.push((key, loader));
                cache.drawings.len() - 1
            }
        };
        &mut cache.drawings[at].1
    }

    fn tile_pictures(&mut self, pixel: bool, bound: (u32, u32)) -> &mut CoverCache<'t> {
        let key = (self.theme_dir.clone(), bound);
        let cache = &mut self.scene_cache;
        cache.tiles.retain(|((dir, _), _)| *dir == key.0);
        match cache.tiles.iter().position(|(k, _)| *k == key) {
            Some(at) => cache.tile = at,
            None => {
                if cache.tiles.len() >= 4 {
                    cache.tiles.remove(0);
                }
                let creator = self.creator.expect("configured before drawing");
                let root = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
                let loader = CoverCache::within(
                    creator,
                    root.join("storage/.cache/archr-launcher/thumbs/scene"),
                    bound,
                    pixel,
                )
                .with_budget(TILES_BUDGET);
                cache.tiles.push((key, loader));
                cache.tile = cache.tiles.len() - 1;
            }
        }
        &mut cache.tiles[cache.tile].1
    }

    /// A line's height before spacing (see `TextCache::line_px`).
    fn line_px(&mut self, text: &str, face: Face, px: (u16, f32)) -> Result<f32, String> {
        match &mut self.text {
            Some(cache) => cache.line_px(text, face, px),
            None => Ok(f32::from(px.0)),
        }
    }

    /// The scene's picture loader: pictures at most one and a half times
    /// the screen (a full-screen picture still covers it without blur).
    fn scene_pictures(&mut self, pixel: bool) -> &mut CoverCache<'t> {
        let key = (
            self.theme_dir.clone(),
            (self.frame.width, self.frame.height),
        );
        let stale = self
            .scene_cache
            .pictures
            .as_ref()
            .is_none_or(|(dir, size, _)| (dir, size) != (&key.0, &key.1));
        if stale {
            let creator = self.creator.expect("configured before drawing");
            let root = self.root.clone().unwrap_or_else(|| PathBuf::from("/"));
            let (w, h) = key.1;
            let cache = CoverCache::within(
                creator,
                root.join("storage/.cache/archr-launcher/thumbs/scene"),
                (w * 3 / 2, h * 3 / 2),
                pixel,
            )
            .with_budget(SCENE_BUDGET);
            self.scene_cache.pictures = Some((key.0, key.1, cache));
        }
        &mut self.scene_cache.pictures.as_mut().expect("made above").2
    }

    /// The files a picture may come from, in order.
    fn sources(&self, image: &Image, facts: &Facts<'_>) -> Vec<PathBuf> {
        self.files(&image.src, facts)
    }
    /// The files `src` names for what `facts` hold, in order.
    fn files(&self, src: &[Template], facts: &Facts<'_>) -> Vec<PathBuf> {
        src.iter()
            .filter_map(|template| match template.0.as_slice() {
                [crate::layout::Piece::Data(data)] if data.file() => facts.picture(*data),
                _ => self.theme_file(&template.fill(|d| facts.value(d), |k| self.phrase(k))),
            })
            .collect()
    }
    /// `path` inside the theme folder, when it stays there.
    fn theme_file(&self, path: &str) -> Option<PathBuf> {
        if !crate::layout::safe_path(path) {
            return None;
        }
        Some(self.theme_dir.as_ref()?.join(path))
    }

    /// `bound`: the box's size a drawing (SVG) was made at; None: the
    /// picture comes from the screen's loader.
    fn scene_image(
        &mut self,
        image: &Image,
        (rect, bound): (Rect, Option<(u32, u32)>),
        opacity: f32,
        facts: &Facts<'_>,
        theme: &Theme,
    ) -> Result<(), String> {
        let paths = self.sources(image, facts);
        let alpha = (opacity * 255.).round() as u8;
        let radius = image.radius * self.frame.height as f32;
        let drawing = bound.filter(|_| paths.first().is_some_and(|p| is_drawing(p)));
        let dir = &self.theme_dir;
        let found = if let Some(bound) = drawing {
            self.scene_cache
                .drawings
                .iter_mut()
                .find(|((d, b), _)| d == dir && *b == bound)
                .map(|(_, cache)| cache)
        } else {
            self.scene_cache
                .pictures
                .as_mut()
                .map(|(_, _, cache)| cache)
        };
        let (pictures, canvas, geometry) = match found {
            Some(cache) => (cache, &mut self.canvas, &mut self.geometry),
            None => return Ok(()),
        };
        let key = paths.first();
        let missing = key.is_none_or(|k| pictures.has(k) && pictures.peek(k).is_none());
        if let Some(texture) = key.and_then(|k| pictures.get_mut(k)) {
            let size = texture.query();
            let (tw, th) = (size.width.max(1) as f32, size.height.max(1) as f32);
            let (dst, part) = match image.fit {
                ImageFit::Stretch => (rect, WHOLE),
                ImageFit::Cover => (
                    rect,
                    crop((size.width, size.height), (rect.width(), rect.height())),
                ),
                ImageFit::Contain => {
                    let k = (rect.width() as f32 / tw).min(rect.height() as f32 / th);
                    let (w, h) = (
                        (tw * k).round().max(1.) as u32,
                        (th * k).round().max(1.) as u32,
                    );
                    let x = match image.align {
                        Align::Left => rect.x(),
                        Align::Right => rect.right() - w as i32,
                        Align::Center => rect.x() + (rect.width() as i32 - w as i32) / 2,
                    };
                    let y = rect.y() + (rect.height() as i32 - h as i32) / 2;
                    (Rect::new(x, y, w, h), WHOLE)
                }
            };
            if let Some(tint) = image.tint {
                texture.set_color_mod(tint.r, tint.g, tint.b);
            }
            let drawn = if radius > 0. {
                geometry.cover_tinted(canvas, texture, (dst, radius), (alpha, image.tint), part)
            } else {
                let src = Rect::new(
                    (part[0] * tw) as i32,
                    (part[1] * th) as i32,
                    (part[2] * tw).round().max(1.) as u32,
                    (part[3] * th).round().max(1.) as u32,
                );
                match image.gradient {
                    None => {
                        texture.set_alpha_mod(alpha);
                        let drawn = canvas.copy(texture, src, dst);
                        texture.set_alpha_mod(255);
                        drawn
                    }
                    // In strips, each with its share of the colors: a
                    // few pixels apart, the steps do not show.
                    Some((from, to, axis)) => {
                        let vertical = axis == crate::layout::Axis::Vertical;
                        let (long, src_long) = if vertical {
                            (dst.height(), src.height())
                        } else {
                            (dst.width(), src.width())
                        };
                        let n = (long / 3).clamp(1, 96);
                        let mut drawn = Ok(());
                        for i in 0..n {
                            let (a, b) = (long * i / n, long * (i + 1) / n);
                            let (sa, sb) = (src_long * i / n, src_long * (i + 1) / n);
                            if b <= a || sb <= sa {
                                continue;
                            }
                            let k = (i as f32 + 0.5) / n as f32;
                            let c = |x: u8, y: u8| {
                                (f32::from(x) + (f32::from(y) - f32::from(x)) * k).round() as u8
                            };
                            texture.set_color_mod(
                                c(from.r, to.r),
                                c(from.g, to.g),
                                c(from.b, to.b),
                            );
                            let strip_alpha = (f32::from(alpha) * f32::from(c(from.a, to.a)) / 255.)
                                .round() as u8;
                            texture.set_alpha_mod(strip_alpha);
                            let (d, s) = if vertical {
                                (
                                    Rect::new(dst.x(), dst.y() + a as i32, dst.width(), b - a),
                                    Rect::new(src.x(), src.y() + sa as i32, src.width(), sb - sa),
                                )
                            } else {
                                (
                                    Rect::new(dst.x() + a as i32, dst.y(), b - a, dst.height()),
                                    Rect::new(src.x() + sa as i32, src.y(), sb - sa, src.height()),
                                )
                            };
                            drawn = canvas.copy(texture, s, d);
                            if drawn.is_err() {
                                break;
                            }
                        }
                        texture.set_alpha_mod(255);
                        drawn
                    }
                }
            };
            texture.set_color_mod(255, 255, 255);
            drawn?;
            return shade(&mut self.canvas, dst, image.brightness, opacity);
        }
        match &image.fallback {
            Some(text) if missing => self.scene_text(text, (rect, None), opacity, facts, theme),
            _ => Ok(()),
        }
    }

    /// The clip the host plays for this element, once it is the one
    /// asked for; its still until then (and without a clip, or with
    /// videos off). The clip asked for is left in `scene_clip`.
    fn scene_video(
        &mut self,
        video: &Video,
        (rect, opacity): (Rect, f32),
        facts: &Facts<'_>,
        theme: &Theme,
        art: Art<'_, '_>,
    ) -> Result<(), String> {
        let file = self
            .files(&video.src, facts)
            .into_iter()
            .find(|f| f.is_file());
        if let Some(file) = file {
            let playing = art.video.filter(|_| art.video_file == Some(file.as_path()));
            self.scene_clip = Some(Clip {
                file,
                size: clip_size(rect),
                fit: video.fit,
                delay: Duration::from_secs_f32(video.delay),
                repeat: video.repeat,
            });
            if let Some((frame, _)) = playing {
                let radius = video.radius * self.frame.height as f32;
                let alpha = (opacity * 255.).round() as u8;
                self.geometry
                    .cover(&mut self.canvas, frame, rect, radius, alpha, WHOLE)?;
                return shade(&mut self.canvas, rect, video.brightness, opacity);
            }
        }
        match &video.still {
            Some(still) => self.scene_image(still, (rect, None), opacity, facts, theme),
            None => Ok(()),
        }
    }

    /// `first`: the line a scrolling text starts at (`long_text`).
    fn scene_text(
        &mut self,
        t: &Text,
        (rect, first): (Rect, Option<usize>),
        opacity: f32,
        facts: &Facts<'_>,
        theme: &Theme,
    ) -> Result<(), String> {
        let mut text = t.text.fill(|d| facts.value(d), |k| self.phrase(k));
        // "Not played" that does not fit even shrunk: the shorter word.
        // A default word that does not fit even shrunk: its short form.
        if t.shrink && !t.wrap {
            let short = if text == self.shell.catalog.text("game.unplayed") {
                Some("game.never")
            } else if text == self.shell.catalog.text("game.unknown") {
                Some("game.unknown_short")
            } else {
                None
            };
            if let Some(key) = short {
                let face = face(t.font);
                let least = t.size * self.frame.reference().1 * t.shrink_min;
                if self.measure(&text, face, least)? > rect.width() {
                    text = self.shell.catalog.text(key);
                }
            }
        }
        let ink = (t.color.unwrap_or(theme.text), opacity);
        match first {
            Some(first) => self.scene_scroll(&text, t, rect, ink, first),
            None if t.roll => self.scene_roll(&text, t, rect, ink),
            None => self.scene_words(&text, t, rect, ink),
        }
    }

    /// `text` as `t` lays it in `rect`: its lines, its size, how many
    /// lines the box holds and a line's height in pixels. Wrapped lines are
    /// kept for the next frames.
    fn laid(
        &mut self,
        text: &str,
        t: &Text,
        rect: Rect,
    ) -> Result<(std::rc::Rc<[String]>, f32, usize, i32), String> {
        let file = match t.font {
            Font::File(n) => self.scene_cache.fonts.2.get(usize::from(n)),
            _ => None,
        };
        let how = || LaidHow {
            style: [
                t.size.to_bits(),
                t.line.to_bits(),
                t.shrink_min.to_bits(),
                u32::from(t.upper) | u32::from(t.wrap) << 1 | u32::from(t.shrink) << 2,
                0,
                0,
            ],
            font: t.font,
            rect: (rect.width(), rect.height()),
            frame: [
                self.frame.width,
                self.frame.height,
                self.frame.text.to_bits(),
                self.frame.font.to_bits(),
                self.frame.min.to_bits(),
                self.frame.grid.to_bits(),
            ],
        };
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut h);
            t.size.to_bits().hash(&mut h);
            t.line.to_bits().hash(&mut h);
            (t.upper, t.wrap, t.shrink, t.shrink_min.to_bits()).hash(&mut h);
            rect.width().hash(&mut h);
            rect.height().hash(&mut h);
            file.hash(&mut h);
            h.finish()
        };
        self.scene_cache.laid_clock += 1;
        let clock = self.scene_cache.laid_clock;
        if let Some(found) = self.scene_cache.laid.get_mut(&key) {
            let same = found.text == text && { found.how == how() };
            if same {
                found.used = clock;
                return Ok((found.lines.clone(), found.size, found.room, found.line));
            }
        }
        let how = how();
        let laid = self.lay(text, t, rect)?;
        let kept = &mut self.scene_cache;
        if let Some(old) = kept.laid.remove(&key) {
            kept.laid_bytes = kept.laid_bytes.saturating_sub(old.bytes());
        }
        let size = text.len() + laid.0.iter().map(String::len).sum::<usize>();
        while kept.laid.len() >= LAID_KEPT
            || (!kept.laid.is_empty() && kept.laid_bytes + size > LAID_BYTES)
        {
            let Some(oldest) = kept
                .laid
                .iter()
                .min_by_key(|(_, l)| l.used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some(gone) = kept.laid.remove(&oldest) {
                kept.laid_bytes = kept.laid_bytes.saturating_sub(gone.bytes());
            }
        }
        kept.laid_bytes += size;
        kept.laid.insert(
            key,
            LaidText {
                text: text.to_owned(),
                how,
                lines: laid.0.clone(),
                size: laid.1,
                room: laid.2,
                line: laid.3,
                used: clock,
            },
        );
        Ok(laid)
    }
    /// `laid`, done: shrunk, measured and wrapped.
    fn lay(
        &mut self,
        text: &str,
        t: &Text,
        rect: Rect,
    ) -> Result<(std::rc::Rc<[String]>, f32, usize, i32), String> {
        let text = if t.upper {
            text.to_uppercase()
        } else {
            text.to_owned()
        };
        let face = face(t.font);
        let mut size = t.size * self.frame.reference().1;
        if t.shrink && !t.wrap {
            let least = (size * t.shrink_min).max(self.frame.min_size());
            size = self
                .shrink(&text, face, size, least, rect.width())?
                .unwrap_or(least);
        }
        let px = self.frame.font_size(size);
        let tall = self.line_px(&text, face, (px, self.frame.font_size_exact(size)))?;
        let line = (tall * t.line).round().max(1.) as i32;
        let room = if t.wrap {
            (rect.height() as i32 / line).max(1) as usize
        } else {
            1
        };
        if !t.wrap {
            return Ok((std::rc::Rc::from(vec![text]), size, room, line));
        }
        let file = match t.font {
            Font::File(n) => self.scene_cache.fonts.2.get(usize::from(n)).cloned(),
            _ => None,
        };
        let cache = &mut self.scene_cache.wrapped;
        if let Some(at) = cache.iter().position(|((k, w, p, f, path), _)| {
            *w == rect.width() && *p == px && *f == t.font && *path == file && *k == text
        }) {
            let lines = cache[at].1.clone();
            // The newest last: the oldest goes first.
            let last = cache.len() - 1;
            cache.swap(at, last);
            return Ok((lines, size, room, line));
        }
        let lines: std::rc::Rc<[String]> = self.wrap(&text, face, size, rect.width())?.into();
        let cache = &mut self.scene_cache.wrapped;
        if cache.len() >= WRAPPED_KEPT {
            cache.remove(0);
        }
        cache.push(((text, rect.width(), px, t.font, file), lines.clone()));
        Ok((lines, size, room, line))
    }

    /// A wrapped text longer than its box, rolling up by itself as
    /// EmulationStation's vertical container: it waits, rolls to its end,
    /// waits there and comes back to the top fading in.
    fn scene_roll(
        &mut self,
        text: &str,
        t: &Text,
        rect: Rect,
        (ink, opacity): (Rgba, f32),
    ) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let (lines, size, room, line) = self.laid(text, t, rect)?;
        // ES-DE's container holds whole lines: its box cut to them.
        let rect = Rect::new(
            rect.x(),
            rect.y(),
            rect.width(),
            (room as i32 * line).max(1) as u32,
        );
        let content = line * lines.len() as i32;
        let over = (content - rect.height() as i32) as f32;
        let c = t.container.unwrap_or(Container {
            delay: 4.5,
            speed: 1.,
            reset: 7.,
        });
        let (shift, fade) = if over <= 0. {
            (0., 1.)
        } else {
            let now = self.frame.now;
            let since = self.motion_since(super::text_key(text, rect.width()).rotate_left(1));
            let elapsed = now.saturating_duration_since(since).as_secs_f32();
            let font = f32::from(self.frame.font_size(size));
            let speed = (c.speed * super::ROLL_SPEED * font).max(1.);
            let travel = over / speed;
            let cycle = c.delay + travel + c.reset;
            let at = elapsed % cycle;
            let again = elapsed >= cycle;
            let wait = |left: f32| now + Duration::from_secs_f32(left.max(0.));
            if at < c.delay {
                let fading = again && at < super::ROLL_FADE;
                self.wake_at(if fading { now } else { wait(c.delay - at) });
                (0., if fading { at / super::ROLL_FADE } else { 1. })
            } else if at < c.delay + travel {
                let pos = (at - c.delay) * speed;
                self.wake_at(now + super::next_pixel(pos, speed));
                (pos, 1.)
            } else {
                self.wake_at(wait(cycle - at));
                (over, 1.)
            }
        };
        let outer = self.canvas.clip_rect();
        // Cut above and below; a letter's ink may reach past the sides.
        let reach = i32::from(self.frame.font_size(size));
        let rect_clip = Rect::new(
            rect.x() - reach,
            rect.y(),
            rect.width() + 2 * reach as u32,
            rect.height(),
        );
        let clip = match outer {
            sdl2::render::ClippingRect::Some(o) => match o.intersection(rect_clip) {
                Some(c) => c,
                None => return Ok(()),
            },
            sdl2::render::ClippingRect::Zero => return Ok(()),
            sdl2::render::ClippingRect::None => rect_clip,
        };
        self.canvas.set_clip_rect(clip);
        let block = Rect::new(
            rect.x(),
            rect.y() - shift.round() as i32,
            rect.width(),
            content.max(1) as u32,
        );
        let drawn = self.scene_lines(&lines, (t, size, 0), block, (ink, opacity * fade));
        self.canvas.set_clip_rect(outer);
        drawn
    }

    /// A text longer than its box from line `first` on (never past its
    /// last page); with more below, its last line fades.
    fn scene_scroll(
        &mut self,
        text: &str,
        t: &Text,
        rect: Rect,
        (ink, opacity): (Rgba, f32),
        first: usize,
    ) -> Result<(), String> {
        let (lines, size, room, _) = self.laid(text, t, rect)?;
        let first = first.min(lines.len().saturating_sub(room));
        let shown = &lines[first..lines.len().min(first + room)];
        let more = first + room < lines.len();
        let fade = |k: f32| (ink, opacity * k);
        for (n, line) in shown.iter().enumerate() {
            let last = more && n + 1 == shown.len();
            let one = std::slice::from_ref(line);
            self.scene_lines(one, (t, size, n), rect, fade(if last { 0.45 } else { 1. }))?;
        }
        Ok(())
    }

    /// `text` written as `t` says, in `ink`.
    fn scene_words(
        &mut self,
        text: &str,
        t: &Text,
        rect: Rect,
        (ink, opacity): (Rgba, f32),
    ) -> Result<(), String> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let (lines, size, room, _) = self.laid(text, t, rect)?;
        if lines.len() > room && !t.cut {
            let mut shown = lines[..room].to_vec();
            if let Some(last) = shown.last_mut() {
                last.push('…');
            }
            return self.scene_lines(&shown, (t, size, 0), rect, (ink, opacity));
        }
        let shown = &lines[..lines.len().min(room)];
        self.scene_lines(shown, (t, size, 0), rect, (ink, opacity))
    }

    /// `lines` of `t` at `size`, the first in the box's line `at`.
    fn scene_lines(
        &mut self,
        lines: &[String],
        (t, size, at): (&Text, f32, usize),
        rect: Rect,
        (ink, opacity): (Rgba, f32),
    ) -> Result<(), String> {
        let face = face(t.font);
        let px = self.frame.font_size(size);
        let joined;
        let all: &str = match lines {
            [one] => one,
            _ => {
                joined = lines.concat();
                &joined
            }
        };
        let tall = self.line_px(all, face, (px, self.frame.font_size_exact(size)))?;
        let line = (tall * t.line).round().max(1.) as i32;
        let block = line * lines.len() as i32;
        let top = match t.valign {
            _ if t.scroll || t.roll => rect.y() + line * at as i32,
            VAlign::Top => rect.y(),
            VAlign::Middle => rect.y() + (rect.height() as i32 - block) / 2,
            VAlign::Bottom => rect.bottom() - block,
        };
        let fade = |c: Rgba| Rgba {
            a: (f32::from(c.a) * opacity).round() as u8,
            ..c
        };
        let ink = fade(ink);
        let tall = self.frame.height as f32;
        let tracking = self.tracking(size, px);
        let shadow = t.shadow.map(|s| {
            (
                fade(s.color),
                (s.x * tall).round() as i32,
                (s.y * tall).round() as i32,
            )
        });
        // EmulationStation's cut (and sliding) lines.
        if t.cut {
            for (n, text) in lines.iter().enumerate() {
                let at = Rect::new(rect.x(), top + line * n as i32, rect.width(), line as u32);
                let marquee = t.marquee && lines.len() == 1;
                self.cut_label(text, (face, size, ink), at, t.align, (marquee, t.container))?;
            }
            return Ok(());
        }
        let text_cache = self
            .text
            .as_mut()
            .ok_or_else(|| self.shell.catalog.text("error.font_init"))?;
        // A wrapped line fits its box by its advances: drawn as is, its last
        // letter's ink may reach a little past (never "…" nor cut there).
        let reach = if t.wrap { i32::from(px) } else { 0 };
        let (rx, rw) = match t.align {
            Align::Left => (rect.x(), rect.width() + reach as u32),
            Align::Right => (rect.x() - reach, rect.width() + reach as u32),
            Align::Center => (rect.x() - reach, rect.width() + 2 * reach as u32),
        };
        for (n, text) in lines.iter().enumerate() {
            let at = Rect::new(rx, top + line * n as i32, rw, line as u32);
            let mut style = Style {
                face,
                size: px,
                color: ink,
                tracking,
            };
            if let Some((color, dx, dy)) = shadow {
                let under = Rect::new(at.x() + dx, at.y() + dy, at.width(), at.height());
                let shade = Style { color, ..style };
                text_cache
                    .draw(&mut self.canvas, text, shade, under, t.align)
                    .map_err(|e| localized_error(&self.shell.catalog, e))?;
            }
            style.color = ink;
            text_cache
                .draw(&mut self.canvas, text, style, at, t.align)
                .map_err(|e| localized_error(&self.shell.catalog, e))?;
        }
        Ok(())
    }

    /// A label and value per line, top down; a line without a value is
    /// left out and the next moves up.
    fn scene_fields(
        &mut self,
        fields: &Fields,
        rect: Rect,
        opacity: f32,
        facts: &Facts<'_>,
        theme: &Theme,
    ) -> Result<(), String> {
        let fill = |t: &Template| t.fill(|d| facts.value(d), |k| self.phrase(k));
        let lines: Vec<(String, Option<String>)> = fields
            .rows
            .iter()
            .map(|row| (fill(&row.label), row.value.as_ref().map(fill)))
            .filter(|(_, value)| {
                !fields.hide_empty
                    || value
                        .as_ref()
                        .map_or(facts.stars.is_some(), |v| !v.trim().is_empty())
            })
            .collect();
        let tall = self.frame.height as f32;
        let step = fields
            .row
            .map_or(rect.height() as f32 / fields.rows.len() as f32, |r| {
                r * tall
            });
        let gap = self.px(12.);
        let label_ink = fields.label.color.unwrap_or(theme.muted);
        let value_ink = fields.value.color.unwrap_or(theme.text);
        for (n, (label, value)) in lines.iter().enumerate() {
            let (top, bottom) = (
                (rect.y() as f32 + step * n as f32).round() as i32,
                (rect.y() as f32 + step * (n + 1) as f32).round() as i32,
            );
            if bottom > rect.bottom() + 1 {
                break;
            }
            let line = Rect::new(rect.x(), top, rect.width(), (bottom - top).max(1) as u32);
            let shown = if fields.label.upper {
                label.to_uppercase()
            } else {
                label.clone()
            };
            let width = if shown.trim().is_empty() {
                0
            } else {
                let size = fields.label.size * self.frame.reference().1;
                self.measure(&shown, face(fields.label.font), size)? as i32 + gap
            };
            self.scene_words(label, &fields.label, line, (label_ink, opacity))?;
            let room = Rect::new(
                line.x() + width,
                line.y(),
                (line.width() as i32 - width).max(1) as u32,
                line.height(),
            );
            match (value, facts.stars) {
                (Some(value), _) => {
                    self.scene_words(value, &fields.value, room, (value_ink, opacity))?;
                }
                (None, Some(rating)) => {
                    self.stars(&fields.stars, rating, room, opacity, facts, theme)?;
                }
                (None, None) => {}
            }
            if let Some(c) = fields.divider {
                let a = (f32::from(c.a) * opacity).round() as u8;
                self.divider(line.x(), line.bottom() - 1, line.width(), Rgba { a, ..c })?;
            }
        }
        Ok(())
    }

    /// Five stars for `rating` (0 to 100, in halves) in `rect`.
    fn stars(
        &mut self,
        stars: &Stars,
        rating: u8,
        rect: Rect,
        opacity: f32,
        facts: &Facts<'_>,
        theme: &Theme,
    ) -> Result<(), String> {
        let tall = self.frame.height as f32;
        let side = stars
            .size
            .map_or(rect.height() as f32, |s| s * tall)
            .round()
            .max(1.) as i32;
        let gap = stars.spacing.map_or(side as f32 / 5., |s| s * tall).round() as i32;
        let width = 5 * side + 4 * gap;
        let left = match stars.align {
            Align::Left => rect.x(),
            Align::Right => rect.right() - width,
            Align::Center => rect.x() + (rect.width() as i32 - width) / 2,
        };
        let y = rect.y() + (rect.height() as i32 - side) / 2;
        let file = |t: &Option<Template>| {
            let path = t.as_ref()?.fill(|d| facts.value(d), |k| self.phrase(k));
            self.theme_file(&path)
        };
        let (full, half, empty) = (file(&stars.full), file(&stars.half), file(&stars.empty));
        // The launcher's star is white: the theme's text unless colored.
        let color = stars.color.or(full.is_none().then_some(theme.text));
        let alpha = |k: f32| k * opacity;
        let halves = ((u32::from(rating) + 5) / 10).min(10);
        for n in 0..5 {
            let cell = Rect::new(left + n * (side + gap), y, side as u32, side as u32);
            let left = halves.saturating_sub(2 * n as u32).min(2);
            let whole_half = left == 1 && half.is_some();
            if left < 2 && !whole_half {
                match &empty {
                    Some(path) => {
                        let ink = stars.empty_color;
                        self.star(Some(path), cell, 1., ink, alpha(stars.empty_opacity))?;
                    }
                    None => {
                        let ink = stars.empty_color.or(color);
                        self.star(full.as_deref(), cell, 1., ink, alpha(stars.empty_opacity))?;
                    }
                }
            }
            match (left, &half) {
                (2, _) => self.star(full.as_deref(), cell, 1., color, alpha(1.))?,
                (1, Some(path)) => self.star(Some(path), cell, 1., color, alpha(1.))?,
                (1, None) => self.star(full.as_deref(), cell, 0.5, color, alpha(1.))?,
                _ => {}
            }
        }
        Ok(())
    }

    /// One star (the theme's picture, or the launcher's when `path` is
    /// None) fitted in `cell`, `part` of it from the left.
    pub(super) fn star(
        &mut self,
        path: Option<&Path>,
        cell: Rect,
        part: f32,
        tint: Option<Rgba>,
        opacity: f32,
    ) -> Result<(), String> {
        let found = self.star_picture(path, cell.width().max(cell.height()));
        let Some((texture, canvas)) = found else {
            return Ok(());
        };
        let size = texture.query();
        let (tw, th) = (size.width.max(1) as f32, size.height.max(1) as f32);
        let k = (cell.width() as f32 / tw).min(cell.height() as f32 / th);
        let (w, h) = ((tw * k).round().max(1.), (th * k).round().max(1.));
        let dst = Rect::new(
            cell.x() + ((cell.width() as f32 - w) / 2.).round() as i32,
            cell.y() + ((cell.height() as f32 - h) / 2.).round() as i32,
            (w * part).round().max(1.) as u32,
            h as u32,
        );
        let src = Rect::new(0, 0, (tw * part).round().max(1.) as u32, th as u32);
        let mut alpha = opacity;
        if let Some(t) = tint {
            texture.set_color_mod(t.r, t.g, t.b);
            alpha *= f32::from(t.a) / 255.;
        }
        texture.set_alpha_mod((alpha * 255.).round() as u8);
        let drawn = canvas.copy(texture, src, dst);
        texture.set_alpha_mod(255);
        texture.set_color_mod(255, 255, 255);
        drawn
    }

    /// A star (the theme's file, or the launcher's when `path` is None)
    /// made `side` pixels at most. A theme's star is shrunk once with a
    /// smooth filter: the screen's scaling skips pixels at a few pixels
    /// tall, breaking thin outlines and filling the gaps between points.
    fn star_picture(
        &mut self,
        path: Option<&Path>,
        side: u32,
    ) -> Option<(&mut Texture<'t>, &mut Canvas<Window>)> {
        let found = |stars: &[(Option<PathBuf>, u32, Texture<'t>)]| {
            stars
                .iter()
                .position(|(p, s, _)| p.as_deref() == path && *s == side)
        };
        if found(&self.scene_cache.stars).is_none() {
            let creator = self.creator?;
            let image = match path {
                None => crate::icons::rasterize_picture(STAR_SVG.as_bytes(), side).ok()?,
                Some(path) => star_image(path, side)?,
            };
            let mut texture = creator
                .create_texture_static(
                    sdl2::pixels::PixelFormatEnum::RGBA32,
                    image.width(),
                    image.height(),
                )
                .ok()?;
            crate::blackbox::count(&texture);
            texture
                .update(None, image.as_raw(), image.width() as usize * 4)
                .ok()?;
            texture.set_blend_mode(BlendMode::Blend);
            let stars = &mut self.scene_cache.stars;
            if stars.len() >= 8 {
                stars.remove(0);
            }
            stars.push((path.map(Path::to_path_buf), side, texture));
        }
        let at = found(&self.scene_cache.stars)?;
        Some((&mut self.scene_cache.stars[at].2, &mut self.canvas))
    }

    fn scene_fill(&mut self, fill: &Fill, rect: Rect, opacity: f32) -> Result<(), String> {
        let radius = fill.radius * self.frame.height as f32;
        let fade = |c: Rgba| Rgba {
            a: (f32::from(c.a) * opacity).round() as u8,
            ..c
        };
        match fill.gradient {
            Some(gradient) => {
                self.geometry
                    .shaded(&mut self.canvas, rect, radius, &gradient, fill.border)
            }
            None => self.rounded(rect, radius, fade(fill.fill), fill.border.map(fade)),
        }
    }

    fn scene_frame(
        &mut self,
        slices: &Slices,
        rect: Rect,
        facts: &Facts<'_>,
    ) -> Result<(), String> {
        let path = slices.image.fill(|d| facts.value(d), |k| self.phrase(k));
        match self.theme_file(&path) {
            Some(path) => self.slices(&path, slices, rect),
            None => Ok(()),
        }
    }
    /// The theme picture at `path` in nine slices over `rect`.
    pub(super) fn slices(
        &mut self,
        path: &Path,
        slices: &Slices,
        rect: Rect,
    ) -> Result<(), String> {
        let k = (slices.scale * self.frame.scale).round().max(1.) as u32;
        if slices.tile && self.tiled(path, slices, rect, k)? {
            return Ok(());
        }
        let Some((texture, canvas)) = self.picture(path) else {
            return Ok(());
        };
        let size = texture.query();
        for (src, to) in nine_slice(
            (size.width, size.height),
            slices.slice,
            k,
            rect,
            slices.tile,
        ) {
            tinted(canvas, texture, slices.tint, (Some(src), to))?;
        }
        Ok(())
    }

    /// A tiled picture over `rect` in one copy: its tiles are laid once in
    /// a texture of the box's size, kept while the box and the picture stay.
    /// False when no texture can be drawn into (the caller tiles as before).
    fn tiled(&mut self, path: &Path, slices: &Slices, rect: Rect, k: u32) -> Result<bool, String> {
        // A plain pattern (no edges) is the same tiled into any box from its
        // corner: one texture per picture, at the largest box asked, of which
        // each frame copies its box's part. A box that grows or shrinks (an
        // entrance that scales) then makes no new texture every frame.
        let plain = slices.slice == [0; 4];
        let fits = |kept: &TileKey| {
            kept.0 == path
                && kept.2 == k
                && kept.3 == slices.slice
                && if plain {
                    kept.1 .0 >= rect.width() && kept.1 .1 >= rect.height()
                } else {
                    kept.1 == (rect.width(), rect.height())
                }
        };
        if let Some(at) = self
            .scene_cache
            .tiled
            .iter()
            .position(|(kept, _)| fits(kept))
        {
            let mut entry = self.scene_cache.tiled.remove(at);
            let part = Rect::new(0, 0, rect.width(), rect.height());
            let drawn = tinted(
                &mut self.canvas,
                &mut entry.1,
                slices.tint,
                (Some(part), rect),
            );
            self.scene_cache.tiled.push(entry);
            drawn?;
            return Ok(true);
        }
        // Made a little larger than asked when plain, so a box growing a
        // few pixels at a time does not make one each frame.
        let size = if plain {
            let (w, h) = (
                self.frame.width.max(rect.width()),
                self.frame.height.max(rect.height()),
            );
            (w + w / 8, h + h / 8)
        } else {
            (rect.width(), rect.height())
        };
        // The older one of this picture goes: this one covers it.
        self.scene_cache.tiled.retain(|(kept, _)| {
            !(plain && kept.0 == path && kept.2 == k && kept.3 == slices.slice)
        });
        let key: TileKey = (path.to_path_buf(), size, k, slices.slice);
        let Some(mut laid) = self.target_texture(size) else {
            return Ok(false);
        };
        let Some((texture, canvas)) = self.picture(path) else {
            // Not loaded yet: nothing drawn, as when tiled by hand.
            return Ok(true);
        };
        let tile = texture.query();
        // SAFETY: the renderer is alive; the target now drawn into (the page
        // texture, or the window when null) is put back below.
        let before = unsafe { sdl2::sys::SDL_GetRenderTarget(canvas.raw()) };
        if !super::effects::target(Some(&laid), canvas) {
            return Ok(false);
        }
        let ink = canvas.draw_color();
        canvas.set_draw_color(sdl2::pixels::Color::RGBA(0, 0, 0, 0));
        canvas.clear();
        canvas.set_draw_color(ink);
        // The tiles' own pixels, alpha included, not blended over the clear.
        texture.set_blend_mode(sdl2::render::BlendMode::None);
        let local = Rect::new(0, 0, size.0, size.1);
        let mut laid_out = Ok(());
        for (src, to) in nine_slice((tile.width, tile.height), slices.slice, k, local, true) {
            laid_out = canvas.copy(texture, src, to);
            if laid_out.is_err() {
                break;
            }
        }
        texture.set_blend_mode(sdl2::render::BlendMode::Blend);
        // SAFETY: as above; `before` came from this renderer.
        unsafe { sdl2::sys::SDL_SetRenderTarget(canvas.raw(), before) };
        laid_out?;
        laid.set_blend_mode(sdl2::render::BlendMode::Blend);
        let part = Rect::new(0, 0, rect.width(), rect.height());
        tinted(&mut self.canvas, &mut laid, slices.tint, (Some(part), rect))?;
        self.scene_cache.tiled.push((key, laid));
        if self.scene_cache.tiled.len() > TILED_KEPT {
            self.scene_cache.tiled.remove(0);
        }
        Ok(true)
    }

    /// The screen's list where the scene puts it, in its colors.
    #[allow(clippy::too_many_arguments)]
    fn scene_list(
        &mut self,
        app: &App,
        backdrop: &Screen,
        (rows, cursor): (&[String], usize),
        data: &dyn DataSource,
        (theme, ink, facts): (&Theme, &ListInk, &Facts<'_>),
        art: Art<'_, '_>,
        layout: &Layout,
    ) -> Result<(), String> {
        let inked;
        let theme = if ink.colors() == [None; 3] {
            theme
        } else {
            if self
                .scene_cache
                .list
                .as_ref()
                .is_none_or(|(i, _)| i.colors() != ink.colors())
            {
                let mut own = theme.clone();
                if let Some(c) = ink.color {
                    own.text_secondary = c;
                    own.muted = c;
                }
                if let Some(c) = ink.fill {
                    own.highlight_bg = c;
                }
                if let Some(c) = ink.selected {
                    own.highlight_text = c;
                    own.accent_text_secondary = c;
                }
                self.scene_cache.list = Some((ink.clone(), own));
            }
            inked = self
                .scene_cache
                .list
                .as_ref()
                .expect("made above")
                .1
                .clone();
            &inked
        };
        let lifted = app.moving().is_some();
        let style = &ink.style;
        let frame = style.frame.as_ref().and_then(|slices| {
            let path = slices.image.fill(|d| facts.value(d), |k| self.phrase(k));
            Some((self.theme_file(&path)?, slices.clone()))
        });
        self.list_look = Some(ListLook {
            face: style.font.map(face),
            align: style.align,
            frame,
            text_band: style.text_band,
            bar: style.bar,
        });
        let drawn = match backdrop {
            Screen::Games { system, folder } if layout.list.mark == Mark::Grid => {
                let strip = app.strip(data, system);
                let data = (data, None, strip.as_slice());
                self.games_grid((system, folder), cursor, data, theme, art, layout)
            }
            _ => self.list(backdrop, (rows, lifted), cursor, data, theme, layout),
        };
        self.list_look = None;
        drawn
    }

    /// The footer's hints in the box, packed to its side, in the element's
    /// colors and style.
    fn scene_hints(
        &mut self,
        app: &App,
        data: &dyn DataSource,
        theme: &Theme,
        layout: &Layout,
        (hints, rect): (&Hints, Rect),
    ) -> Result<(), String> {
        let keys = self.hint_keys(app, data, layout);
        if let Some(icons) = &hints.icons {
            return self.esde_hints(&keys, hints, icons, rect);
        }
        self.hint_ink = Some(hints.clone());
        let margin = self.px(24.);
        let (y, h) = (rect.y(), rect.height());
        let drawn = (|| {
            let edge = (rect.right() + margin).max(1) as u32;
            let left = self.faded(0., |ui| ui.hints(&keys, theme, edge, y, h))?;
            let used = rect.right() - left;
            let right = match hints.align {
                Align::Right => rect.right(),
                Align::Left => rect.x() + used,
                Align::Center => rect.x() + (rect.width() as i32 + used) / 2,
            };
            self.hints(&keys, theme, (right + margin).max(1) as u32, y, h)
                .map(|_| ())
        })();
        self.hint_ink = None;
        drawn
    }
}

impl Ui<'_, '_> {
    /// EmulationStation's system status in `rect`: Bluetooth and Wi-Fi when
    /// on, the battery's level and its percent, each a picture of the
    /// theme's as tall as the box.
    fn system_status(&mut self, s: &crate::layout::SystemStatus, rect: Rect) -> Result<(), String> {
        let Some(status) = self.shell.status.as_ref() else {
            return Ok(());
        };
        let (battery, wifi, bluetooth) = (status.battery, status.wifi, status.bluetooth);
        let shows = |e: &str| s.entries.as_ref().is_none_or(|l| l.iter().any(|x| x == e));
        let battery = battery.filter(|_| shows("battery"));
        let mut pictures: Vec<&str> = Vec::new();
        if bluetooth.radio() && shows("bluetooth") {
            pictures.push("bluetooth");
        }
        if wifi == crate::status::Radio::Connected && shows("wifi") {
            pictures.push("wifi");
        }
        let percent = battery
            .filter(|_| s.percent)
            .map(|b| format!("{}%", b.percent));
        if let Some(b) = battery {
            pictures.push(match (b.charging, b.percent) {
                (true, _) => "battery_charging",
                (_, 80..) => "battery_full",
                (_, 50..) => "battery_high",
                (_, 20..) => "battery_medium",
                _ => "battery_low",
            });
        }
        let ink = s.color.unwrap_or(Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        });
        let side = rect.height();
        let gap = (s.gap * self.frame.width as f32).round() as i32;
        let face = s.font.map(face).unwrap_or(Face::Regular);
        let size = side as f32 / self.frame.scale.max(0.01) * 0.75;
        let text_w = match &percent {
            Some(p) => self.measure(p, face, size)? as i32 + gap,
            None => 0,
        };
        let total = pictures.len() as i32 * (side as i32 + gap)
            - gap.min(pictures.len() as i32 * gap)
            + text_w;
        let mut x = match s.align {
            Align::Left => rect.x(),
            Align::Center => rect.x() + (rect.width() as i32 - total) / 2,
            Align::Right => rect.right() - total,
        };
        for picture in pictures {
            let path = self.theme_file(&format!("{}/{picture}.svg", s.icons));
            let place = Rect::new(x, rect.y(), side, side);
            if let Some((texture, canvas)) = path.as_deref().and_then(|p| self.picture(p)) {
                texture.set_color_mod(ink.r, ink.g, ink.b);
                texture.set_alpha_mod(ink.a);
                canvas.copy(texture, None, place)?;
            }
            x += side as i32 + gap;
        }
        if let Some(p) = percent {
            self.label(
                &p,
                (face, size, ink),
                Rect::new(x, rect.y(), text_w.max(1) as u32 + 4, side),
            )?;
        }
        Ok(())
    }
    /// EmulationStation's help: for each entry the button's picture (as
    /// tall as the words' capitals and a quarter), a gap, the word; the
    /// whole row placed in `rect` by its side.
    fn esde_hints(
        &mut self,
        keys: &[(char, &'static str)],
        hints: &Hints,
        icons: &str,
        rect: Rect,
    ) -> Result<(), String> {
        let face = hints.font.map(face).unwrap_or(Face::Regular);
        let size = hints.size.unwrap_or(0.035) * self.frame.reference().1;
        let px = f32::from(self.frame.font_size(size));
        let icon = (px * 1.05).round().max(1.) as u32;
        let width = self.frame.width as f32;
        let icon_gap = (hints.icon_gap * width).round() as i32;
        let gap = (hints.gap * width).round() as i32;
        let ink = hints.color.unwrap_or(Rgba {
            r: 0x77,
            g: 0x77,
            b: 0x77,
            a: 255,
        });
        let tint = hints.badge.unwrap_or(ink);
        let entries: Vec<(Vec<&str>, String)> = keys
            .iter()
            .map(|(button, key)| {
                let pictures = match button {
                    'A' => vec!["a"],
                    'B' => vec!["b"],
                    'X' => vec!["x"],
                    'Y' => vec!["y"],
                    '↕' => vec!["dpad_updown"],
                    _ => vec![],
                };
                let word = self.shell.catalog.text(key);
                let word = if hints.upper {
                    word.to_uppercase()
                } else {
                    word
                };
                (pictures, word)
            })
            .collect();
        let mut widths = Vec::new();
        for (pictures, word) in &entries {
            let w = self.measure(word, face, size)? as i32;
            widths.push(pictures.len() as i32 * (icon as i32 + icon_gap) + w);
        }
        let total: i32 = widths.iter().sum::<i32>() + gap * (entries.len() as i32 - 1).max(0);
        let mut x = match hints.align {
            Align::Left => rect.x(),
            Align::Center => rect.x() + (rect.width() as i32 - total) / 2,
            Align::Right => rect.right() - total,
        };
        let mid = rect.y() + rect.height() as i32 / 2;
        for ((pictures, word), w) in entries.iter().zip(&widths) {
            let mut at = x;
            for picture in pictures {
                let path = self.theme_file(&format!("{icons}/{picture}.svg"));
                let place = Rect::new(at, mid - icon as i32 / 2, icon, icon);
                if let Some((texture, canvas)) = path.as_deref().and_then(|p| self.picture(p)) {
                    texture.set_color_mod(tint.r, tint.g, tint.b);
                    texture.set_alpha_mod(tint.a);
                    canvas.copy(texture, None, place)?;
                }
                at += icon as i32 + icon_gap;
            }
            let room = (x + w - at).max(1) as u32;
            let line = (px * 1.4).round().max(1.) as u32;
            self.label(
                word,
                (face, size, ink),
                Rect::new(at, mid - line as i32 / 2, room + 2, line),
            )?;
            x += w + gap;
        }
        Ok(())
    }
}

/// A free screen's list beyond its colors: the face, where the names sit
/// and the selected row's picture, as `list` draws them.
pub(super) struct ListLook {
    pub face: Option<Face>,
    pub align: Option<Align>,
    pub frame: Option<(PathBuf, Slices)>,
    /// The selected row's band as wide as its text.
    pub text_band: bool,
    /// A mark at the row's left edge in place of the band (`ListStyle::bar`).
    pub bar: Option<[f32; 3]>,
}

fn face(font: Font) -> Face {
    match font {
        Font::Regular => Face::Regular,
        Font::Semibold => Face::Semibold,
        Font::Bold => Face::Bold,
        Font::Mono => Face::Mono,
        Font::File(n) => Face::File(n),
    }
}

/// Whether `element` shows for what the screen holds now (`when`).
fn visible(element: &Element, facts: &Facts<'_>) -> bool {
    (element.systems.is_empty()
        || element
            .systems
            .iter()
            .any(|s| s.trim_start_matches('@') == facts.system))
        && element.collection.is_none_or(|c| c == facts.collection)
        && element.has.iter().all(|data| facts.has(*data))
}

/// A theme's star file (SVG or raster) fitted in `side` pixels square,
/// shrunk with a smooth filter.
fn star_image(path: &Path, side: u32) -> Option<image::RgbaImage> {
    let side = side.max(1);
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
    {
        let svg = std::fs::read(path).ok()?;
        return crate::icons::rasterize_picture(&svg, side).ok();
    }
    let image = image::open(path).ok()?.to_rgba8();
    let (w, h) = (image.width().max(1), image.height().max(1));
    if w <= side && h <= side {
        return Some(image);
    }
    let k = (side as f32 / w as f32).min(side as f32 / h as f32);
    let (nw, nh) = (
        ((w as f32 * k).round() as u32).max(1),
        ((h as f32 * k).round() as u32).max(1),
    );
    // Mixed with alpha applied: a clear pixel's color (often black) must
    // not darken the edges.
    let mut image = image;
    for p in image.pixels_mut() {
        let a = u16::from(p[3]);
        for c in 0..3 {
            p[c] = ((u16::from(p[c]) * a + 127) / 255) as u8;
        }
    }
    let mut small = image::imageops::resize(&image, nw, nh, image::imageops::FilterType::Triangle);
    for p in small.pixels_mut() {
        let a = u16::from(p[3]);
        if a > 0 {
            for c in 0..3 {
                p[c] = ((u16::from(p[c]) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(small)
}

/// ES-DE's brightness over `rect`: 0.3 of it added to (or taken from)
/// each channel, as its shader does; a multiple would darken the dark
/// less than the light.
fn shade(
    canvas: &mut Canvas<Window>,
    rect: Rect,
    brightness: f32,
    opacity: f32,
) -> Result<(), String> {
    if brightness.abs() < 0.001 {
        return Ok(());
    }
    let v = (0.3 * brightness.abs() * opacity * 255.)
        .round()
        .clamp(0., 255.) as u8;
    if v == 0 {
        return Ok(());
    }
    use sdl2::sys::{SDL_BlendFactor as F, SDL_BlendOperation as Op};
    let op = if brightness < 0. {
        Op::SDL_BLENDOPERATION_REV_SUBTRACT
    } else {
        Op::SDL_BLENDOPERATION_ADD
    };
    // dst = dst ∓ v, its alpha kept.
    let mode = unsafe {
        sdl2::sys::SDL_ComposeCustomBlendMode(
            F::SDL_BLENDFACTOR_ONE,
            F::SDL_BLENDFACTOR_ONE,
            op,
            F::SDL_BLENDFACTOR_ZERO,
            F::SDL_BLENDFACTOR_ONE,
            Op::SDL_BLENDOPERATION_ADD,
        )
    };
    let before = canvas.blend_mode();
    let color = canvas.draw_color();
    canvas.set_draw_color(sdl2::pixels::Color::RGBA(v, v, v, 255));
    let set = unsafe { sdl2::sys::SDL_SetRenderDrawBlendMode(canvas.raw(), mode) };
    let drawn = if set == 0 {
        canvas.fill_rect(rect)
    } else {
        Ok(())
    };
    canvas.set_blend_mode(before);
    canvas.set_draw_color(color);
    drawn
}
