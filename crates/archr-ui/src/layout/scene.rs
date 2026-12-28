//! Free screens (docs/temas.md, Telas livres): a systems, games or details
//! screen described as a list of elements (`[[view.<id>.<screen>.el]]`)
//! drawn in the order of their `z`, instead of the view's fixed places.
//!
//! The elements are few on purpose: pictures (`image`, `frame`), text
//! (`text`, `fields`), boxes (`rect`, `panel`), the game's stars (`rating`)
//! and the launcher's own pieces (`list`, `hints`, `status`, the details'
//! `actions`), and one
//! clip (`video`). Every value is read once, when the view is laid
//! out; data (`${system}`, `${game.name}`...) is filled in as each frame is
//! drawn. A bad value is logged and left out, never fatal.
use super::{known, Align, List, Panel, PanelStyle, Reader};
use crate::theme::{Aspect, Gradient, Rect01, Rgba};
use std::collections::{BTreeMap, BTreeSet};
use toml::{Table, Value};

/// `[system.<id>.vars]`: variables a system has its own value for. In a
/// free screen's elements they take the focused system's value, else the
/// theme's (`vars`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemVars {
    /// The theme's variables, its shape and choices applied.
    pub vars: Table,
    /// Each system's own, by its id.
    pub systems: BTreeMap<String, Table>,
    /// Every name a system sets.
    pub names: BTreeSet<String>,
}
impl SystemVars {
    /// The element `table` as each system that sets a variable it names
    /// draws it, and as the others do; None when it names none.
    fn variants(&self, table: &Table) -> Option<(Table, Vec<(String, Table)>)> {
        let mut named = BTreeSet::new();
        for value in table.values() {
            names_in(value, &self.names, &mut named);
        }
        if named.is_empty() {
            return None;
        }
        let quiet = Subst {
            keep: None,
            quiet: true,
        };
        let fill = |vars: Vars<'_>| {
            let mut t = table.clone();
            for (key, value) in t.iter_mut() {
                substitute_in(value, vars, key, &quiet, false);
            }
            t
        };
        let base = fill(Vars::of(&self.vars));
        let mut own: Vec<(String, Table)> = self
            .systems
            .iter()
            .filter(|(_, vars)| named.iter().any(|n| vars.contains_key(n)))
            .map(|(system, vars)| {
                let layered = Vars {
                    own: Some(vars),
                    base: &self.vars,
                };
                (system.clone(), fill(layered))
            })
            .collect();
        // A system with its own variables but not these keeps the theme's
        // (Mega Drive), never those of the name it shares pictures with
        // (Genesis): `Element::for_system` would take the shared one.
        let shared: Vec<String> = self
            .systems
            .keys()
            .filter(|system| !own.iter().any(|(s, _)| s == *system))
            .filter(|system| {
                crate::metrics::shared_system(system.trim_start_matches('@'))
                    .is_some_and(|other| own.iter().any(|(s, _)| s == other))
            })
            .cloned()
            .collect();
        own.extend(shared.into_iter().map(|system| (system, base.clone())));
        Some((base, own))
    }
}
/// The system variables `value` names, as `"$name"` or `${name}`.
fn names_in(value: &Value, names: &BTreeSet<String>, out: &mut BTreeSet<String>) {
    match value {
        Value::String(text) => {
            if let Some(name) = text.strip_prefix('$').filter(|n| names.contains(*n)) {
                out.insert(name.to_owned());
            }
            let mut rest = text.as_str();
            while let Some(start) = rest.find("${") {
                let Some(end) = rest[start..].find('}') else {
                    break;
                };
                let name = &rest[start + 2..start + end];
                if names.contains(name) {
                    out.insert(name.to_owned());
                }
                rest = &rest[start + end + 1..];
            }
        }
        Value::Array(items) => items.iter().for_each(|v| names_in(v, names, out)),
        Value::Table(table) => table.values().for_each(|v| names_in(v, names, out)),
        _ => {}
    }
}

/// A free screen: its elements, in drawing order (`z`, then file order).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub elements: Vec<Element>,
    /// Font files the elements name (`font = "fonts/x.ttf"`), inside the
    /// theme folder; `Font::File(n)` is the n-th.
    pub fonts: Vec<String>,
    /// The list element's `loop`: one step past its last row comes to the
    /// first, and back.
    pub wrap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub id: String,
    pub z: i32,
    /// Its box, the anchor already applied: the top left corner. It may
    /// reach past the screen; what is outside is not seen.
    pub rect: Rect01,
    pub opacity: f32,
    /// Degrees, clockwise, about `pivot` (fractions of the box).
    pub rotate: f32,
    pub pivot: (f32, f32),
    /// Drawn only on these systems (`when.system`); empty: on all.
    pub systems: Vec<String>,
    /// Drawn only on collections (true) or only on systems (false):
    /// `when.collection`.
    pub collection: Option<bool>,
    /// As the systems with their own `[system.<id>.vars]` draw it, by id.
    pub variants: BTreeMap<String, Element>,
    /// Drawn only when every one of these has a value (`when.has`).
    pub has: Vec<Data>,
    /// How it comes in when the screen opens (`enter`), and again each
    /// time the focus moves to another item (`select`).
    pub enter: Option<Anim>,
    pub select: Option<Anim>,
    pub kind: Kind,
}

/// Two carousels or grids the d-pad moves through alike (a grid's
/// columns may differ: each system keeps its own steps, `State::games_nav_of`).
fn same_moves(a: &Kind, b: &Kind) -> bool {
    let (Kind::Collection(a), Kind::Collection(b)) = (a, b) else {
        return false;
    };
    let way = |c: &Collection| match c.shape {
        Shape::Carousel { axis, .. } => Some(axis),
        Shape::Grid { .. } => None,
    };
    a.wrap == b.wrap && way(a) == way(b)
}

impl Element {
    /// The element as the system `system` (an id without its `@`) draws
    /// it: its own variant, the one of the name it shares, or this one.
    pub fn for_system(&self, system: &str) -> &Self {
        if self.variants.is_empty() {
            return self;
        }
        self.variants
            .get(system)
            .or_else(|| {
                crate::metrics::shared_system(system).and_then(|other| self.variants.get(other))
            })
            .unwrap_or(self)
    }
}

/// The longest an element's motion takes, its delay included: a screen
/// is still within the next press.
pub const ANIM_MAX: f32 = 0.6;

/// An element arriving: from a little way off, transparent, smaller, or
/// all three, to where the theme put it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anim {
    /// Where it starts, fractions of the screen from its place.
    pub from: (f32, f32),
    pub fade: bool,
    /// Its size as it starts, 1 for its own.
    pub scale: f32,
    /// Seconds; `delay` + `duration` stays within `ANIM_MAX`.
    pub duration: f32,
    pub delay: f32,
    pub ease: Ease,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Out,
    InOut,
    Linear,
}
impl Ease {
    /// How far along at time fraction `t` (0 to 1).
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match self {
            Self::Out => crate::motion::ease(t),
            Self::InOut if t < 0.5 => 4. * t * t * t,
            Self::InOut => 1. - (2. - 2. * t).powi(3) / 2.,
            Self::Linear => t,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Image(Image),
    Text(Text),
    /// A plain, rounded or shaded box (`kind = "rect"`).
    Fill(Fill),
    /// A theme picture as a nine-slice frame over the box.
    Frame(Slices),
    /// The screen's list (the view's `list`, placed here): it takes the
    /// d-pad as always. Its geometry lives in the layout's `list`.
    List(ListInk),
    Hints(Hints),
    /// Clock, battery and radios: the launcher's pill, or plain in `color`.
    Status(Option<Rgba>),
    /// EmulationStation's system status: the radios' and the battery's
    /// pictures of the theme (`icons` folder: `bluetooth.svg`, `wifi.svg`,
    /// `battery_{full,high,medium,low,charging}.svg`) in a row as tall as
    /// the box, from its side, and the battery's percent in `font`.
    SystemStatus(SystemStatus),
    Panel(Panel),
    /// The game's rating as five stars, in halves.
    Rating(Stars),
    /// A label and value per line; a line without a value is left out.
    Fields(Fields),
    /// The screen's items in a row, a column or a wheel, or in a grid: it
    /// takes the d-pad instead of the list.
    Collection(Box<Collection>),
    /// The focused game's or system's clip, after a rest on it.
    Video(Video),
    /// The details screen's buttons (Play, Favorite, Scrape again), the
    /// focused one lit; L1 and R1 move the focus, as on the details.
    /// The details' buttons, in the theme's own font and colors when it
    /// gives them.
    Actions(ActionsLook),
}

/// A muted clip played in the box (the host's preview player), its still
/// picture until it starts, once it ends and when there is none.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    /// The first clip that exists.
    pub src: Vec<Template>,
    pub fit: ImageFit,
    /// Corner radius, a fraction of the screen height.
    pub radius: f32,
    /// Seconds resting on an item before it plays.
    pub delay: f32,
    /// Plays again from the start; else once, then the still.
    pub repeat: bool,
    pub still: Option<Image>,
    /// ES-DE's brightness (-1 to 1): 0.3 of it added to each channel.
    pub brightness: f32,
}

/// A carousel or a grid of the screen's own items (systems or games), each
/// drawn from `item`; the one in focus as `selected` says, the others at the
/// element's opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub shape: Shape,
    pub item: Item,
    pub selected: Focus,
    /// Carousel: room between two items' middles, a fraction of the screen
    /// along the axis (None: the box shared by `visible`). Grid: the gap
    /// between cells, a fraction of the screen height.
    pub spacing: Option<f32>,
    /// One step past the last item comes to the first, and back.
    pub wrap: bool,
    /// A looping carousel with fewer items than places shows them again
    /// until every place is taken, as EmulationStation does (`repeat`);
    /// one item alone stays one.
    pub repeat: bool,
    /// The picture again upside down under it, at this opacity (0: none).
    pub reflection: f32,
    /// A game's mark when it is a favorite.
    pub favorite: Option<Badge>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// `visible` items along `axis`, the focused one in the middle; with a
    /// wheel, all in the middle, each turned about the wheel's pivot.
    Carousel {
        axis: super::Axis,
        visible: usize,
        /// Across the axis, where items sit in the box: `align` in a
        /// column, `valign` along a row (their bottoms on the box's bottom
        /// edge, as EmulationStation's itemVerticalAlignment).
        align: Align,
        valign: VAlign,
        wheel: Option<Wheel>,
    },
    /// `columns` by `rows` cells; the rows scroll to keep the focus in view.
    /// `rows` whole rows in the box, and `part` of one more (ES-DE's
    /// fractional rows: the next row shows cut at the box's edge).
    Grid {
        columns: usize,
        rows: usize,
        part: f32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// Degrees each position away from the focus turns, clockwise.
    pub angle: f32,
    /// The wheel's middle, in item sizes from the item's top left corner.
    pub pivot: (f32, f32),
    /// The items go round the wheel but stay level (ES-DE's
    /// itemAxisHorizontal).
    pub upright: bool,
}
/// One item of a collection: its picture (the first source that exists,
/// with the item's data), a logo over it, and its name when it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub image: Vec<Template>,
    pub logo: Vec<Template>,
    pub text: Text,
    /// An item's box, fractions of the screen; None: a carousel's from
    /// the box and the spacing, a grid's its cell (else centered in it).
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub fit: ImageFit,
    pub radius: f32,
    /// A box behind every item.
    pub fill: Option<Rgba>,
    /// Every item's picture in this color (white logos drawn dark on a
    /// light screen); the focused one turns to `selected.tint`.
    pub tint: Option<Rgba>,
    /// The name of an item without a picture breaks into lines that fit
    /// the item (`wrap = true`) instead of shrinking to one.
    pub wrap: bool,
    /// A box of color behind an item drawn as its name (no picture).
    pub text_fill: Option<Rgba>,
    /// The share of the item's width its name breaks in (`text_w`,
    /// ES-DE's textRelativeScale); 1: the item's.
    pub text_w: f32,
}
/// How the focused item stands out: larger, brighter, tinted, framed.
#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub scale: f32,
    pub opacity: f32,
    pub tint: Option<Rgba>,
    /// The focused item's name, when it shows (else `tint`); it turns to
    /// it as the focus comes, like the tint.
    pub color: Option<Rgba>,
    pub frame: Option<Ring>,
    /// A block of color behind the focused item, as large as its whole
    /// cell (ES-DE's selector), grown with it.
    pub fill: Option<Rgba>,
    /// A carousel's room before and after the focused item (fractions of
    /// the screen along its axis): the others keep that much further off
    /// (ES-DE's selectedItemMargins).
    pub margins: (f32, f32),
}
/// A frame around the focused picture: a colored line, or a theme picture
/// in nine slices.
#[derive(Clone, Debug, PartialEq)]
pub enum Ring {
    Line {
        color: Rgba,
        width: f32,
        radius: f32,
    },
    Slices(Slices),
}
/// A favorite's mark in a corner of its picture: the theme's picture, or
/// the launcher's star.
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    pub image: Option<Template>,
    /// (right, bottom): the corner it sits in.
    pub corner: (bool, bool),
    /// Its side, a fraction of the picture's height.
    pub size: f32,
    pub tint: Option<Rgba>,
}

/// The list element's style beyond its colors: the face, where the text
/// sits and a picture for the selected row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListStyle {
    pub font: Option<Font>,
    pub align: Option<Align>,
    pub frame: Option<Slices>,
    /// The selected row's band only as wide as its text
    /// (`selected.width = "text"`), not the whole row.
    pub text_band: bool,
    /// In place of the band, a mark at the row's left edge
    /// (`selected.bar = { w, h, y }`): its width (a fraction of the
    /// screen's), its height and how far below the row's top it starts
    /// (fractions of the screen's height), as ES-DE's selector of
    /// `selectorWidth`, `selectorHeight` and `selectorVerticalOffset`.
    pub bar: Option<[f32; 3]>,
}

/// Five stars: the theme's pictures (`star`, and `star_half`,
/// `star_empty` if it has them) or the launcher's star.
#[derive(Clone, Debug, PartialEq)]
pub struct Stars {
    pub full: Option<Template>,
    pub half: Option<Template>,
    pub empty: Option<Template>,
    /// Tint of the full stars; the theme's text for the launcher's star.
    pub color: Option<Rgba>,
    /// Tint of an empty star drawn from the full one; `color` when None.
    pub empty_color: Option<Rgba>,
    /// Opacity of an empty star drawn from the full one.
    pub empty_opacity: f32,
    /// A star's side and the room between two, fractions of the screen
    /// height; None: the box's height, a fifth of the star.
    pub size: Option<f32>,
    pub spacing: Option<f32>,
    pub align: Align,
    /// No stars at all for a game not rated (`hide_zero`, ES-DE's
    /// `hideIfZero`), not five empty ones.
    pub hide_zero: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fields {
    pub rows: Vec<Field>,
    /// Lines without a value are left out and the next ones move up.
    pub hide_empty: bool,
    /// A line's height, a fraction of the screen height; None: the box
    /// shared by the lines.
    pub row: Option<f32>,
    /// How labels and values are written (their `text` unused). A label
    /// without `label_color` is the theme's `muted`.
    pub label: Text,
    pub value: Text,
    /// A thin line under each line.
    pub divider: Option<Rgba>,
    /// For the lines that show the rating.
    pub stars: Stars,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub label: Template,
    /// None: the game's rating, as stars.
    pub value: Option<Template>,
}

/// What a picture shows: the first source that exists.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub src: Vec<Template>,
    pub fit: ImageFit,
    /// Horizontal place of a contained picture narrower than its box.
    pub align: Align,
    pub tint: Option<Rgba>,
    /// ES-DE's brightness (-1 to 1): 0.3 of it added to each channel of
    /// the picture's box (a constant, not a multiple: dark stays dark).
    pub brightness: f32,
    /// A tint that goes from one color to another across the picture
    /// (`from` at the top, or left, `to` at the bottom, or right), alpha
    /// included: ES-DE's `color` to `colorEnd`. Over `tint`.
    pub gradient: Option<(Rgba, Rgba, super::Axis)>,
    /// Corner radius, a fraction of the screen height.
    pub radius: f32,
    /// Drawn instead when no source exists.
    pub fallback: Option<Box<Text>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFit {
    Contain,
    Cover,
    Stretch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: Template,
    pub font: Font,
    /// A fraction of the screen height.
    pub size: f32,
    /// The theme's `text` when None.
    pub color: Option<Rgba>,
    pub align: Align,
    pub valign: VAlign,
    pub upper: bool,
    pub shadow: Option<Shadow>,
    /// Several lines; the last one that fits ends in "…".
    pub wrap: bool,
    /// One line too long for its box gets smaller, down to 60 % of `size`,
    /// before it ends in "…" (`fit_text = "shrink"`).
    pub shrink: bool,
    /// How small a shrinking line may get, times `size` (`shrink_min`).
    pub shrink_min: f32,
    /// Line height, times the font size.
    pub line: f32,
    /// Wrapped text longer than its box scrolls with ↑ and ↓ instead of
    /// ending in "…" (`long_text = "scroll"`, one per details screen).
    pub scroll: bool,
    /// A line too long for its box is cut at its edge, no "…"
    /// (`long_text = "clip"`); with `marquee` it also slides through
    /// (`long_text = "marquee"`), as EmulationStation's text does.
    pub cut: bool,
    pub marquee: bool,
    /// Wrapped text longer than its box rolls up by itself, waits at its
    /// end and starts again (`long_text = "roll"`, EmulationStation's
    /// vertical container); `container` says how.
    pub roll: bool,
    /// How a sliding line (`marquee`) or a rolling text (`roll`) moves,
    /// as EmulationStation's container: None, the launcher's own slide.
    pub container: Option<Container>,
}
/// EmulationStation's text container: seconds before it moves and at its
/// end, and its speed (`containerScrollSpeed`, 1 the usual).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Container {
    pub delay: f32,
    pub speed: f32,
    pub reset: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}
/// The text again under it, moved by `x` and `y` (fractions of the height).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Rgba,
    pub x: f32,
    pub y: f32,
}
/// One of the theme's faces, or a font file of the theme (`Scene::fonts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Regular,
    Semibold,
    Bold,
    Mono,
    File(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub fill: Rgba,
    pub border: Option<Rgba>,
    /// A fraction of the screen height.
    pub radius: f32,
    pub gradient: Option<Gradient>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slices {
    pub image: Template,
    /// Image pixels kept whole: left, top, right, bottom.
    pub slice: [u32; 4],
    /// Reference pixels (480 high) per image pixel.
    pub scale: f32,
    pub tile: bool,
    /// Multiplies the picture's colours (a white pattern takes this one).
    pub tint: Option<Rgba>,
    /// A focus frame's size, times the picture it frames (`box`, from its
    /// middle): ES-DE's selector lies inside the picture's edge.
    pub size: f32,
    /// A focus frame drawn beneath the picture (`under`), as ES-DE's
    /// `selectorLayer` "bottom": a glow around it, not over it.
    pub under: bool,
}

/// The list's own colors, over the theme's: rows, the selected row's fill
/// and its text; and its style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListInk {
    pub color: Option<Rgba>,
    pub fill: Option<Rgba>,
    pub selected: Option<Rgba>,
    pub style: ListStyle,
}
impl ListInk {
    /// Only colors: what the theme copy for the list needs.
    pub fn colors(&self) -> [Option<Rgba>; 3] {
        [self.color, self.fill, self.selected]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hints {
    pub align: Align,
    pub style: HintStyle,
    /// The words; the letters' ring or disc too, unless `badge` says.
    pub color: Option<Rgba>,
    pub badge: Option<Rgba>,
    /// The letter inside a filled disc.
    pub letter: Option<Rgba>,
    /// EmulationStation's help (`icons = "<folder>"`): each button a
    /// picture of the theme's (`a.svg`, `b.svg`, `x.svg`, `y.svg`,
    /// `start.svg`, `select.svg`, `dpad_updown.svg`), then its word, left
    /// to right from the box's side; None: the launcher's badges.
    pub icons: Option<String>,
    /// The words' face, size (fraction of the screen's height) and case.
    pub font: Option<Font>,
    pub size: Option<f32>,
    pub upper: bool,
    /// Between a button and its word, and between two entries (fractions
    /// of the screen's width).
    pub icon_gap: f32,
    pub gap: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HintStyle {
    /// The letter in a filled disc (the launcher's).
    Filled,
    /// The letter in a ring.
    Outline,
    /// The letter alone.
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SystemStatus {
    pub icons: String,
    pub color: Option<Rgba>,
    pub font: Option<Font>,
    pub align: Align,
    /// Between two entries (fraction of the screen's width).
    pub gap: f32,
    pub percent: bool,
    /// Which indicators it shows (`entries`: "bluetooth", "wifi",
    /// "battery"); None: all of them.
    pub entries: Option<Vec<String>>,
}

/// The details' buttons as a theme draws them: the words' face, their
/// color and the button's, at rest and focused.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionsLook {
    pub right: bool,
    pub font: Option<Font>,
    pub color: Option<Rgba>,
    pub fill: Option<Rgba>,
    pub selected_color: Option<Rgba>,
    pub selected_fill: Option<Rgba>,
    /// The focus as the theme's list marks its row (`selected_bar =
    /// { w, h }`, as `selected.bar`): a mark at the button's left in
    /// `selected_fill`, its word in `selected_color`, no block.
    pub selected_bar: Option<[f32; 2]>,
}

/// Something the screen knows, filled in as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// The system's id (`snes`); a collection's without its `@`.
    System,
    SystemName,
    SystemMaker,
    SystemYear,
    SystemCount,
    /// "213 games", in the user's language.
    SystemGames,
    SystemFavorites,
    SystemGamesFull,
    GameName,
    GameDescription,
    GameGenre,
    GameDeveloper,
    GamePublisher,
    GameYear,
    GamePlayers,
    /// The players as the game list says them ("1-2"), without words.
    GamePlayersCount,
    GameRating,
    /// The rating as EmulationStation writes it: out of 5, to the nearest
    /// half, no ",0" ("4", "3,5").
    GameRatingShort,
    /// The release date as EmulationStation writes it: `1989-01-15`
    /// (`game.date`), `1989-01` (`game.date.month`).
    GameDate,
    GameDateMonth,
    /// How many times the game was launched.
    GamePlayCount,
    GamePlayTime,
    GamePlayTimeOnly,
    GameLastPlayedNever,
    GameLastPlayed,
    /// The game's pictures: in `src`, the files; in text, nothing.
    GameCover,
    GameScreenshot,
    /// The scraper's wheel (marquee) picture.
    GameLogo,
    /// The scraper's clip of the game.
    GameVideo,
    /// The theme's clip of the system: `videos/<system>.mp4`, its own name
    /// or the one it shares.
    SystemVideo,
    /// The system's logo in the theme's `logos/` folder, any picture type,
    /// its own name or the one it shares (`megadrive` → `genesis`).
    SystemLogo,
    /// The system's picture the launcher shows: the user's, the theme's
    /// `systems/`, then the one shipped with the launcher.
    SystemImage,
    /// Position of the focused item, from 1, and how many there are.
    ListIndex,
    ListTotal,
    /// The focused item's id: the system, or the game's file name.
    Item,
    /// Its name: the system's, the game's or the folder's.
    ItemName,
    /// `classic`, `square` or `wide`.
    Aspect,
    /// The time, as the user's clock reads it ("14:32").
    Clock,
}
impl Data {
    /// `system`, `system.name`, `game.description`...
    pub fn parse(name: &str) -> Option<Self> {
        let (root, field) = name.split_once('.').unwrap_or((name, ""));
        Some(match (root, field) {
            ("system", "") => Self::System,
            ("system", "name" | "fullname") => Self::SystemName,
            ("system", "maker") => Self::SystemMaker,
            ("system", "year") => Self::SystemYear,
            ("system", "count") => Self::SystemCount,
            ("system", "games") => Self::SystemGames,
            ("system", "games.full") => Self::SystemGamesFull,
            ("system", "favorites") => Self::SystemFavorites,
            ("system", "logo") => Self::SystemLogo,
            ("system", "image") => Self::SystemImage,
            ("system", "video") => Self::SystemVideo,
            ("game", "name") => Self::GameName,
            ("game", "description") => Self::GameDescription,
            ("game", "genre") => Self::GameGenre,
            ("game", "developer") => Self::GameDeveloper,
            ("game", "publisher") => Self::GamePublisher,
            ("game", "year") => Self::GameYear,
            ("game", "players") => Self::GamePlayers,
            ("game", field) if field.split('.').eq(["players", "count"]) => Self::GamePlayersCount,
            ("game", "rating") => Self::GameRating,
            ("game", field) if field.split('.').eq(["rating", "short"]) => Self::GameRatingShort,
            ("game", "date") => Self::GameDate,
            ("game", "playcount") => Self::GamePlayCount,
            ("game", "playtime") => Self::GamePlayTime,
            ("game", "playtime.time") => Self::GamePlayTimeOnly,
            ("game", "last_played.never") => Self::GameLastPlayedNever,
            ("game", field) if field.split('.').eq(["date", "month"]) => Self::GameDateMonth,
            ("game", "last_played") => Self::GameLastPlayed,
            ("game", "cover") => Self::GameCover,
            ("game", "screenshot") => Self::GameScreenshot,
            ("game", "logo" | "wheel" | "marquee") => Self::GameLogo,
            ("game", "video") => Self::GameVideo,
            ("list", "index") => Self::ListIndex,
            ("list", "total") => Self::ListTotal,
            ("item", "") => Self::Item,
            ("item", "name") => Self::ItemName,
            ("aspect", "") => Self::Aspect,
            ("clock", "") => Self::Clock,
            _ => return None,
        })
    }
    /// A picture rather than text.
    pub fn picture(self) -> bool {
        matches!(
            self,
            Self::GameCover
                | Self::GameScreenshot
                | Self::GameLogo
                | Self::SystemLogo
                | Self::SystemImage
        )
    }
    /// A clip rather than text.
    pub fn clip(self) -> bool {
        matches!(self, Self::GameVideo | Self::SystemVideo)
    }
    /// A file of the item's (a picture or a clip) rather than text.
    pub fn file(self) -> bool {
        self.picture() || self.clip()
    }
}

/// Text with data in it, read once: `"${system.count} jogos"`. A text that
/// is only `@key` is a phrase of the launcher's catalog instead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Template(pub Vec<Piece>);
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Data(Data),
    /// A catalog phrase (`@description`), in the user's language.
    Phrase(String),
    /// Data, else what stands in when it is empty (`${game.genre|@game.unknown}`:
    /// a phrase; `${game.genre|N/A}`: words), as ES-DE's `defaultValue`.
    DataOr(Data, String),
}
impl Template {
    pub fn parse(source: &str, at: &str) -> Self {
        if let Some(key) = source.strip_prefix('@').filter(|k| phrase_shaped(k)) {
            return Self(vec![Piece::Phrase(key.to_owned())]);
        }
        let mut pieces = Vec::new();
        let mut rest = source;
        while let Some(start) = rest.find("${") {
            let Some(end) = rest[start..].find('}') else {
                break;
            };
            let inner = &rest[start + 2..start + end];
            let (name, or) = match inner.split_once('|') {
                Some((n, o)) => (n, Some(o)),
                None => (inner, None),
            };
            match Data::parse(name) {
                Some(data) => {
                    push_text(&mut pieces, &rest[..start]);
                    pieces.push(match or {
                        Some(o) => Piece::DataOr(data, o.to_owned()),
                        None => Piece::Data(data),
                    });
                }
                None => {
                    log::warn!("Theme {at}: unknown data ${{{name}}}; written as is");
                    push_text(&mut pieces, &rest[..start + end + 1]);
                }
            }
            rest = &rest[start + end + 1..];
        }
        push_text(&mut pieces, rest);
        Self(pieces)
    }
    /// The data it holds.
    pub fn data(&self) -> impl Iterator<Item = Data> + '_ {
        self.0.iter().filter_map(|piece| match piece {
            Piece::Data(data) | Piece::DataOr(data, _) => Some(*data),
            _ => None,
        })
    }
    /// The text, with `value` filling in data and `phrase` the catalog.
    pub fn fill(&self, value: impl Fn(Data) -> String, phrase: impl Fn(&str) -> String) -> String {
        let mut out = String::new();
        for piece in &self.0 {
            match piece {
                Piece::Text(text) => out.push_str(text),
                Piece::Data(data) => out.push_str(&value(*data)),
                Piece::Phrase(key) => out.push_str(&phrase(key)),
                Piece::DataOr(data, or) => {
                    let v = value(*data);
                    if !v.trim().is_empty() {
                        out.push_str(&v);
                    } else if let Some(key) = or.strip_prefix('@') {
                        out.push_str(&phrase(key));
                    } else {
                        out.push_str(or);
                    }
                }
            }
        }
        out
    }
}
fn push_text(pieces: &mut Vec<Piece>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Piece::Text(last)) = pieces.last_mut() {
        last.push_str(text);
    } else {
        pieces.push(Piece::Text(text.to_owned()));
    }
}
/// `description`, `details.genre`: letters, digits, `_` and dots.
fn phrase_shaped(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Where a screen element is read: the view, the screen and the shape the
/// view is laid out for.
pub(super) struct Place<'a> {
    pub view: &'a Table,
    pub screen: &'a str,
    pub at: &'a str,
    pub aspect: Aspect,
    pub vars: &'a SystemVars,
    /// Reference pixels of the screen's height (480; 640 when square):
    /// a size given as a fraction of the height becomes the list's
    /// fraction of 480.
    pub tall: f32,
}

const KINDS: &[&str] = &[
    "image",
    "text",
    "rect",
    "frame",
    "list",
    "hints",
    "status",
    "panel",
    "rating",
    "fields",
    "carousel",
    "grid",
    "video",
    "actions",
    "systemstatus",
];
/// The kinds that take the d-pad: a screen has one of them.
const COLLECTIONS: &[&str] = &["list", "carousel", "grid"];
/// A rating's own keys, also read by `fields` for its stars.
const STARS: &[&str] = &[
    "star",
    "star_half",
    "star_empty",
    "color",
    "empty",
    "empty_opacity",
    "spacing",
    "align",
    "hide_zero",
];
const COMMON: &[&str] = &[
    "id", "kind", "base", "rect", "anchor", "z", "opacity", "rotate", "pivot", "when", "enter",
    "select",
];

impl Scene {
    /// The screen's `el` list; None (with a warning) when it has no
    /// element left, so the screen keeps its fixed places. The `list`
    /// element's geometry goes into `list`.
    pub(super) fn parse(items: &Value, place: &Place<'_>, list: &mut List) -> Option<Self> {
        let at = format!("{}.el", place.at);
        let Some(items) = items.as_array() else {
            log::warn!("Theme {at} must be a list of [[...el]] tables; ignored");
            return None;
        };
        let mut scene = Self::default();
        let details = place.screen == "details";
        let (mut lists, mut videos, mut scrolls) = (0, 0, 0);
        for (n, item) in items.iter().enumerate() {
            let at = format!("{at}[{n}]");
            let Some(table) = resolve(item, place, &at, 0) else {
                continue;
            };
            let (table, own) = match place.vars.variants(&table) {
                Some((base, own)) => (base, own),
                None => (table, Vec::new()),
            };
            // One list, carousel or grid: a second one is turned away
            // before it moves the first.
            let kind = table.get("kind").and_then(Value::as_str).unwrap_or("");
            // The details screen may show the games screen's list (its
            // game in focus); a second one is turned away below.
            if !details && kind == "actions" {
                log::warn!("Theme {at}: actions belong to the details screen; ignored");
                continue;
            }
            if COLLECTIONS.contains(&kind) && lists > 0 {
                log::warn!("Theme {at}: a screen has one list, carousel or grid; ignored");
                continue;
            }
            if let Some(mut element) = scene.element(&table, place, &at, list) {
                // A clip nobody sees (opacity 0: a choice turned it off)
                // is never decoded.
                if matches!(element.kind, Kind::Video(_)) && element.opacity <= 0. {
                    continue;
                }
                // Counted once `when` holds: a clip for another shape is
                // not a second one.
                if matches!(element.kind, Kind::Video(_)) && videos > 0 {
                    log::warn!("Theme {at}: a screen plays one video; ignored");
                    continue;
                }
                if !own.is_empty() {
                    // The systems screen shows every system with one list,
                    // carousel or grid; the games screen shows one system,
                    // whose carousel or grid may be its own while the
                    // d-pad moves through it the same way.
                    let collection = COLLECTIONS.contains(&kind);
                    if collection && (place.screen == "systems" || kind == "list") {
                        log::warn!("Theme {at}: a list, carousel or grid is the same on every system; system vars ignored");
                    } else {
                        for (system, t) in &own {
                            let at = format!("{at}[system.{system}]");
                            if let Some(v) = scene.element(t, place, &at, list) {
                                if collection && !same_moves(&element.kind, &v.kind) {
                                    log::warn!("Theme {at}: a system's carousel or grid moves as the others' (kind, axis, loop); ignored");
                                    continue;
                                }
                                element.variants.insert(system.clone(), v);
                            }
                        }
                    }
                }
                if matches!(element.kind, Kind::List(_) | Kind::Collection(_)) {
                    lists += 1;
                }
                if let Kind::Text(text) = &mut element.kind {
                    if text.scroll && !details {
                        log::warn!("Theme {at}.long_text: only the details screen scrolls text (↑/↓); it ends in \"…\"");
                        text.scroll = false;
                    } else if text.scroll && scrolls > 0 {
                        log::warn!("Theme {at}.long_text: one text scrolls per screen; this one ends in \"…\"");
                        text.scroll = false;
                    }
                    scrolls += usize::from(text.scroll);
                }
                if matches!(element.kind, Kind::Video(_)) {
                    videos += 1;
                }
                scene.elements.push(element);
            }
        }
        if scene.elements.is_empty() {
            log::warn!(
                "Theme {}: no element to draw; the screen keeps its view",
                place.at
            );
            return None;
        }
        if lists == 0 && !details {
            log::info!(
                "Theme {}: no list, carousel or grid; the d-pad still moves through an unseen list",
                place.at
            );
        }
        // Stable: equal z keep the file's order.
        scene.elements.sort_by_key(|e| e.z);
        Some(scene)
    }

    /// The details screen (`[view.<id>.details]`): its own `el`, or with
    /// `base = "games"` the view's games screen less `remove`, its own
    /// elements laid over by id. None: the details of the `details_*` keys.
    pub(super) fn details(table: &Table, place: &Place<'_>, list: &mut List) -> Option<Self> {
        known(table, place.at, &["base", "remove", "el"]);
        let mut screen = Table::new();
        match table.get("base") {
            None => {}
            Some(Value::String(base)) if base == "games" => {
                let games = place
                    .view
                    .get("games")
                    .and_then(|g| g.get("el"))
                    .and_then(Value::as_array);
                match games {
                    // Their `base = "<id>"` still means the games screen's.
                    Some(elements) => {
                        let elements = elements.iter().cloned().map(|mut e| {
                            if let Some(Value::String(base)) =
                                e.as_table_mut().and_then(|t| t.get_mut("base"))
                            {
                                if !base.contains('.') {
                                    *base = format!("games.{base}");
                                }
                            }
                            e
                        });
                        screen.insert("el".into(), Value::Array(elements.collect()));
                    }
                    None => log::warn!(
                        "Theme {}.base: the view's games screen has no elements; only the details' own",
                        place.at
                    ),
                }
            }
            Some(_) => log::warn!("Theme {}.base must be \"games\"; ignored", place.at),
        }
        crate::theme::inherit_screen(&mut screen, table, place.at);
        let items = screen.get("el")?;
        let mut view = place.view.clone();
        view.insert("details".into(), Value::Table(screen.clone()));
        let place = Place {
            view: &view,
            ..*place
        };
        Self::parse(items, &place, list)
    }

    /// The carousel or grid that takes the d-pad, when the screen has one.
    pub fn collection(&self) -> Option<&Collection> {
        self.elements.iter().find_map(|e| match &e.kind {
            Kind::Collection(c) => Some(&**c),
            _ => None,
        })
    }

    fn element(
        &mut self,
        t: &Table,
        place: &Place<'_>,
        at: &str,
        list: &mut List,
    ) -> Option<Element> {
        let r = Reader { table: t, at };
        let kind = t.get("kind").and_then(Value::as_str).unwrap_or("");
        if !KINDS.contains(&kind) {
            log::warn!("Theme {at}.kind must be one of {KINDS:?}; element ignored");
            return None;
        }
        let when = Table::new();
        let when = match t.get("when") {
            None => &when,
            Some(Value::Table(when)) => when,
            Some(_) => {
                log::warn!("Theme {at}.when must be a table; ignored");
                &when
            }
        };
        known(
            when,
            &format!("{at}.when"),
            &["system", "aspect", "has", "collection"],
        );
        let collection = match when.get("collection") {
            None => None,
            Some(Value::Boolean(b)) => Some(*b),
            Some(_) => {
                log::warn!("Theme {at}.when.collection must be true or false; ignored");
                None
            }
        };
        let aspects = names(when.get("aspect"), &format!("{at}.when.aspect"));
        for aspect in &aspects {
            if !["classic", "square", "wide"].contains(&aspect.as_str()) {
                log::warn!("Theme {at}.when.aspect: unknown shape {aspect}");
            }
        }
        if !aspects.is_empty() && !aspects.iter().any(|a| a == place.aspect.name()) {
            return None;
        }
        let has = names(when.get("has"), &format!("{at}.when.has"))
            .iter()
            .filter_map(|name| {
                let data = Data::parse(name);
                if data.is_none() {
                    log::warn!("Theme {at}.when.has: unknown data {name}; ignored");
                }
                data
            })
            .collect();
        let rect = self.rect(&r);
        let (x, y) = r.anchor();
        let rect = Rect01 {
            x: rect.x - x * rect.w,
            y: rect.y - y * rect.h,
            ..rect
        };
        let pivot = match t.get("pivot") {
            None => (0.5, 0.5),
            Some(value) => pair(value, -10., 10.).unwrap_or_else(|| {
                log::warn!("Theme {at}.pivot must be [x, y]; using the middle");
                (0.5, 0.5)
            }),
        };
        let kind = match kind {
            "image" => Kind::Image(self.image(&r)?),
            "text" => Kind::Text(self.text(&r, &[])?),
            "rect" => {
                r.known_with(&["fill", "border", "radius", "gradient"]);
                Kind::Fill(Fill {
                    fill: r.color("fill").unwrap_or(Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0,
                    }),
                    border: r.color("border"),
                    radius: r.number("radius", 0., 0., 0.5),
                    gradient: t
                        .get("gradient")
                        .and_then(|g| crate::theme::gradient(g, &format!("{at}.gradient"))),
                })
            }
            "frame" => {
                r.known_with(&["image", "slice", "scale", "tile", "tint"]);
                Kind::Frame(nine(&r)?)
            }
            "list" => {
                let mut ink = list_element(&r, rect, place, list);
                ink.style.font = t.contains_key("font").then(|| self.font(&r, "font"));
                ink.style.align = t
                    .contains_key("align")
                    .then(|| r.align("align", Align::Left));
                self.wrap = r.flag("loop", false);
                Kind::List(ink)
            }
            "carousel" | "grid" => {
                Kind::Collection(Box::new(self.carousel_or_grid(&r, kind, place)?))
            }
            "hints" => {
                r.known_with(&[
                    "align",
                    "style",
                    "color",
                    "badge",
                    "letter_color",
                    "icons",
                    "font",
                    "size",
                    "upper",
                    "icon_gap",
                    "gap",
                ]);
                Kind::Hints(Hints {
                    icons: r
                        .table
                        .get("icons")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    font: t.contains_key("font").then(|| self.font(&r, "font")),
                    size: r.number_opt_in("size", 0.005, 0.2),
                    upper: r.flag("upper", true),
                    icon_gap: r.number("icon_gap", 0.00416, 0., 0.2),
                    gap: r.number("gap", 0.00833, 0., 0.3),
                    align: r.align("align", Align::Right),
                    style: r.pick(
                        "style",
                        HintStyle::Filled,
                        &[
                            ("filled", HintStyle::Filled),
                            ("outline", HintStyle::Outline),
                            ("text", HintStyle::Text),
                        ],
                    ),
                    color: r.color("color"),
                    badge: r.color("badge"),
                    letter: r.color("letter_color"),
                })
            }
            "status" => {
                r.known_with(&["color"]);
                Kind::Status(r.color("color"))
            }
            "systemstatus" => {
                r.known_with(&[
                    "icons", "color", "font", "align", "gap", "percent", "entries",
                ]);
                let entries = r.table.get("entries").and_then(Value::as_array).map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                });
                Kind::SystemStatus(SystemStatus {
                    icons: r
                        .table
                        .get("icons")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    color: r.color("color"),
                    font: t.contains_key("font").then(|| self.font(&r, "font")),
                    align: r.align("align", Align::Right),
                    gap: r.number("gap", 0.005, 0., 0.2),
                    percent: r.flag("percent", true),
                    entries,
                })
            }
            "rating" => {
                r.known_with(&[STARS, &["value", "size"]].concat());
                if let Some(value) = r
                    .text("value")
                    .filter(|v| Data::parse(v) != Some(Data::GameRating))
                {
                    log::warn!("Theme {at}.value {value:?}: only game.rating has stars; using it");
                }
                let mut stars = stars(&r, Align::Left);
                stars.size = r.number_opt_in("size", 0.005, 0.3);
                Kind::Rating(stars)
            }
            "fields" => Kind::Fields(self.fields(&r)?),
            "video" => Kind::Video(video(&r)?),
            "actions" => {
                r.known_with(&[
                    "font",
                    "color",
                    "fill",
                    "selected_color",
                    "selected_fill",
                    "selected_bar",
                    "align",
                ]);
                let selected_bar = match t.get("selected_bar") {
                    Some(Value::Table(b)) => {
                        let at = format!("{}.selected_bar", r.at);
                        let b = Reader { table: b, at: &at };
                        b.known(&["w", "h"]);
                        b.number_opt_in("w", 0., 1.)
                            .zip(b.number_opt_in("h", 0., 1.))
                            .map(|(w, h)| [w, h])
                    }
                    Some(_) => {
                        log::warn!("Theme {}.selected_bar must be {{ w, h }}; ignored", r.at);
                        None
                    }
                    None => None,
                };
                Kind::Actions(ActionsLook {
                    right: r.align("align", Align::Left) == Align::Right,
                    font: t.contains_key("font").then(|| self.font(&r, "font")),
                    color: r.color("color"),
                    fill: r.color("fill"),
                    selected_color: r.color("selected_color"),
                    selected_fill: r.color("selected_fill"),
                    selected_bar,
                })
            }
            _ => {
                r.known_with(&["radius", "style", "gradient"]);
                Kind::Panel(Panel {
                    rect,
                    radius: r.number("radius", super::h(14.), 0., 0.5),
                    style: r.pick(
                        "style",
                        PanelStyle::Plain,
                        &[("plain", PanelStyle::Plain), ("glass", PanelStyle::Glass)],
                    ),
                    gradient: t
                        .get("gradient")
                        .and_then(|g| crate::theme::gradient(g, &format!("{at}.gradient"))),
                    opacity: 1.,
                })
            }
        };
        Some(Element {
            id: r.text("id").unwrap_or_default(),
            z: r.number("z", 0., -1000., 1000.).round() as i32,
            rect,
            opacity: r.number("opacity", 1., 0., 1.),
            rotate: r.number("rotate", 0., -360., 360.),
            pivot,
            systems: names(when.get("system"), &format!("{at}.when.system")),
            collection,
            variants: BTreeMap::new(),
            has,
            enter: anim(&r, "enter", 0.3),
            select: anim(&r, "select", crate::motion::SELECT.as_secs_f32()),
            kind,
        })
    }

    /// `rect = { x, y, w, h }`: fractions of the screen, the whole screen
    /// when left out.
    fn rect(&self, r: &Reader) -> Rect01 {
        let whole = Rect01 {
            x: 0.,
            y: 0.,
            w: 1.,
            h: 1.,
        };
        let Some(value) = r.table.get("rect") else {
            return whole;
        };
        let Some(t) = value.as_table() else {
            log::warn!(
                "Theme {}.rect must be {{ x, y, w, h }}; the whole screen",
                r.at
            );
            return whole;
        };
        let at = format!("{}.rect", r.at);
        let r = Reader { table: t, at: &at };
        r.known(&["x", "y", "w", "h"]);
        Rect01 {
            x: r.number("x", 0., -1., 2.),
            y: r.number("y", 0., -1., 2.),
            w: r.number("w", 1., 0.001, 4.),
            h: r.number("h", 1., 0.001, 4.),
        }
    }

    fn image(&mut self, r: &Reader) -> Option<Image> {
        r.known_with(&[
            "src",
            "fit",
            "align",
            "tint",
            "gradient",
            "brightness",
            "radius",
            "fallback",
            "fallback_text",
        ]);
        let mut src: Vec<Template> = match r.table.get("src") {
            Some(Value::String(one)) => vec![source(one, r.at)],
            Some(Value::Array(many)) => many
                .iter()
                .filter_map(|v| match v.as_str() {
                    Some(one) => Some(source(one, r.at)),
                    None => {
                        log::warn!("Theme {}.src: each source must be text; ignored", r.at);
                        None
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        src.extend(r.path("fallback"));
        src.retain(|t| !t.0.is_empty());
        let fallback = match r.table.get("fallback_text") {
            None => None,
            Some(Value::String(text)) => {
                let mut table = Table::new();
                table.insert("text".into(), Value::String(text.clone()));
                let at = format!("{}.fallback_text", r.at);
                self.text(
                    &Reader {
                        table: &table,
                        at: &at,
                    },
                    &[],
                )
                .map(Box::new)
            }
            Some(Value::Table(table)) => {
                let at = format!("{}.fallback_text", r.at);
                self.text(&Reader { table, at: &at }, &["text"])
                    .map(Box::new)
            }
            Some(_) => {
                log::warn!(
                    "Theme {}.fallback_text must be text or a table; ignored",
                    r.at
                );
                None
            }
        };
        if src.is_empty() && fallback.is_none() {
            log::warn!("Theme {}.src names no picture; element ignored", r.at);
            return None;
        }
        Some(Image {
            src,
            fit: r.pick(
                "fit",
                ImageFit::Contain,
                &[
                    ("contain", ImageFit::Contain),
                    ("cover", ImageFit::Cover),
                    ("stretch", ImageFit::Stretch),
                ],
            ),
            align: r.align("align", Align::Center),
            tint: r.color("tint"),
            brightness: r.number("brightness", 0., -1., 1.),
            gradient: match r.table.get("gradient") {
                None => None,
                Some(Value::Table(g)) => {
                    let at = format!("{}.gradient", r.at);
                    let g = Reader { table: g, at: &at };
                    g.known(&["from", "to", "axis"]);
                    match (g.color("from"), g.color("to")) {
                        (Some(from), Some(to)) => Some((
                            from,
                            to,
                            g.pick(
                                "axis",
                                super::Axis::Vertical,
                                &[
                                    ("vertical", super::Axis::Vertical),
                                    ("horizontal", super::Axis::Horizontal),
                                ],
                            ),
                        )),
                        _ => {
                            log::warn!("Theme {at} needs from and to; ignored");
                            None
                        }
                    }
                }
                Some(_) => {
                    log::warn!(
                        "Theme {}.gradient must be {{ from, to, axis }}; ignored",
                        r.at
                    );
                    None
                }
            },
            radius: r.number("radius", 0., 0., 0.5),
            fallback,
        })
    }

    /// A text element's fields; `only` limits them (a fallback table).
    fn text(&mut self, r: &Reader, only: &[&str]) -> Option<Text> {
        let keys = [
            "text",
            "font",
            "size",
            "color",
            "align",
            "valign",
            "upper",
            "shadow",
            "wrap",
            "line",
            "fit_text",
            "shrink_min",
            "long_text",
            "container",
        ];
        if only.is_empty() {
            r.known_with(&keys);
        } else {
            known(r.table, r.at, &keys);
        }
        let Some(text) = r.text("text") else {
            log::warn!("Theme {}.text must be text; element ignored", r.at);
            return None;
        };
        let wrap = r.flag("wrap", false);
        let (scroll, cut, marquee, roll) = r.pick(
            "long_text",
            (false, false, false, false),
            &[
                ("ellipsis", (false, false, false, false)),
                ("scroll", (true, false, false, false)),
                ("clip", (false, true, false, false)),
                ("marquee", (false, true, true, false)),
                ("roll", (false, false, false, true)),
            ],
        );
        if roll && !wrap {
            log::warn!(
                "Theme {}.long_text: only wrapped text (wrap = true) rolls; it is cut",
                r.at
            );
        }
        let container = match r.table.get("container") {
            None => None,
            Some(Value::Table(t)) => {
                let at = format!("{}.container", r.at);
                let c = Reader { table: t, at: &at };
                c.known(&["delay", "speed", "reset"]);
                Some(Container {
                    delay: c.number("delay", 4.5, 0., 60.),
                    speed: c.number("speed", 1., 0.1, 10.),
                    reset: c.number("reset", 7., 0., 60.),
                })
            }
            Some(_) => {
                log::warn!(
                    "Theme {}.container must be {{ delay, speed, reset }}; ignored",
                    r.at
                );
                None
            }
        };
        if scroll && !wrap {
            log::warn!(
                "Theme {}.long_text: only wrapped text (wrap = true) scrolls; it ends in \"…\"",
                r.at
            );
        }
        let shadow = match r.table.get("shadow") {
            None => None,
            Some(Value::Table(t)) => {
                let at = format!("{}.shadow", r.at);
                let s = Reader { table: t, at: &at };
                s.known(&["color", "x", "y"]);
                Some(Shadow {
                    color: s.color("color").unwrap_or(Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 160,
                    }),
                    x: s.number("x", 0.0021, -0.05, 0.05),
                    y: s.number("y", 0.0021, -0.05, 0.05),
                })
            }
            Some(_) => {
                log::warn!("Theme {}.shadow must be {{ color, x, y }}; ignored", r.at);
                None
            }
        };
        Some(Text {
            text: Template::parse(&text, r.at),
            font: self.font(r, "font"),
            size: r.number("size", 0.035, 0.01, 0.3),
            color: r.color("color"),
            align: r.align("align", Align::Left),
            valign: r.pick(
                "valign",
                if wrap { VAlign::Top } else { VAlign::Middle },
                &[
                    ("top", VAlign::Top),
                    ("middle", VAlign::Middle),
                    ("bottom", VAlign::Bottom),
                ],
            ),
            upper: r.flag("upper", false),
            shadow,
            wrap,
            shrink: r.pick("fit_text", false, &[("ellipsis", false), ("shrink", true)]),
            shrink_min: r.number("shrink_min", 0.6, 0.5, 1.),
            line: r.number("line", 1.25, 0.8, 3.),
            scroll: scroll && wrap,
            cut,
            marquee,
            roll: roll && wrap,
            container,
        })
    }

    /// `key`: a face of the theme by name, or a file in its folder.
    fn font(&mut self, r: &Reader, key: &str) -> Font {
        let Some(name) = r.text(key) else {
            return Font::Regular;
        };
        match name.as_str() {
            "regular" => Font::Regular,
            "semibold" => Font::Semibold,
            "bold" => Font::Bold,
            "mono" => Font::Mono,
            file if safe_path(file) => {
                let index = self
                    .fonts
                    .iter()
                    .position(|f| f == file)
                    .unwrap_or_else(|| {
                        self.fonts.push(file.to_owned());
                        self.fonts.len() - 1
                    });
                match u8::try_from(index) {
                    Ok(n) if n < 16 => Font::File(n),
                    _ => {
                        log::warn!("Theme {}.{key}: at most 16 font files; regular face", r.at);
                        Font::Regular
                    }
                }
            }
            _ => {
                log::warn!(
                    "Theme {}.{key} must be regular, semibold, bold, mono or a file inside the theme; regular face",
                    r.at
                );
                Font::Regular
            }
        }
    }
}

impl Scene {
    /// `rows = [{ label, value }, { label, rating = "game.rating" }]` and
    /// how labels and values are written.
    fn fields(&mut self, r: &Reader) -> Option<Fields> {
        r.known_with(
            &[
                STARS,
                &[
                    "rows",
                    "hide_empty",
                    "upper_labels",
                    "row",
                    "font",
                    "size",
                    "label_font",
                    "label_size",
                    "label_color",
                    "divider",
                    "star_size",
                ],
            ]
            .concat(),
        );
        let Some(items) = r.table.get("rows").and_then(Value::as_array) else {
            log::warn!(
                "Theme {}.rows must be a list of {{ label, value }}; element ignored",
                r.at
            );
            return None;
        };
        let mut rows = Vec::new();
        for (n, item) in items.iter().enumerate() {
            let at = format!("{}.rows[{n}]", r.at);
            let Some(t) = item.as_table() else {
                log::warn!("Theme {at} must be {{ label, value }}; ignored");
                continue;
            };
            let row = Reader { table: t, at: &at };
            row.known(&["label", "value", "rating"]);
            let label = Template::parse(&row.text("label").unwrap_or_default(), &at);
            let value = match (row.text("value"), row.text("rating")) {
                (Some(value), _) => Some(Template::parse(&value, &at)),
                (None, Some(rating)) => {
                    if Data::parse(&rating) != Some(Data::GameRating) {
                        log::warn!(
                            "Theme {at}.rating {rating:?}: only game.rating has stars; using it"
                        );
                    }
                    None
                }
                (None, None) => {
                    log::warn!("Theme {at} needs a value or a rating; ignored");
                    continue;
                }
            };
            rows.push(Field { label, value });
        }
        if rows.is_empty() {
            log::warn!("Theme {}.rows has no line; element ignored", r.at);
            return None;
        }
        let size = r.number("size", 0.03, 0.01, 0.3);
        let value = Text {
            text: Template::default(),
            font: self.font(r, "font"),
            size,
            color: r.color("color"),
            align: Align::Right,
            valign: VAlign::Middle,
            upper: false,
            shadow: None,
            wrap: false,
            shrink: true,
            shrink_min: 0.6,
            line: 1.25,
            scroll: false,
            cut: false,
            marquee: false,
            roll: false,
            container: None,
        };
        let label = Text {
            font: self.font(r, "label_font"),
            size: r.number("label_size", size, 0.01, 0.3),
            color: r.color("label_color"),
            align: Align::Left,
            upper: r.flag("upper_labels", false),
            shrink: false,
            shrink_min: 0.6,
            ..value.clone()
        };
        let mut stars = stars(r, Align::Right);
        stars.size = r.number_opt_in("star_size", 0.005, 0.3).or(Some(size));
        Some(Fields {
            rows,
            hide_empty: r.flag("hide_empty", true),
            row: r.number_opt_in("row", 0.01, 1.),
            label,
            value,
            divider: r.color("divider"),
            stars,
        })
    }
}

impl Scene {
    /// `kind = "carousel"` or `"grid"`: the screen's items, from `item`.
    fn carousel_or_grid(
        &mut self,
        r: &Reader,
        kind: &str,
        place: &Place<'_>,
    ) -> Option<Collection> {
        let carousel = kind == "carousel";
        let own: &[&str] = if carousel {
            &["axis", "visible", "align", "valign", "wheel", "reflection"]
        } else {
            &["columns", "rows"]
        };
        r.known_with(
            &[
                own,
                &[
                    "of", "item", "selected", "spacing", "loop", "repeat", "favorite",
                ],
            ]
            .concat(),
        );
        let screen = if matches!(place.screen, "games" | "details") {
            "games"
        } else {
            "systems"
        };
        if let Some(of) = r.text("of").filter(|of| of != screen) {
            log::warn!(
                "Theme {}.of = {of:?}: this screen's items are its {screen}; using them",
                r.at
            );
        }
        let shape = if carousel {
            let wheel = match r.table.get("wheel") {
                None => None,
                Some(Value::Table(w)) => {
                    let at = format!("{}.wheel", r.at);
                    let w = Reader { table: w, at: &at };
                    w.known(&["angle", "pivot", "upright"]);
                    let pivot = match w.table.get("pivot") {
                        None => (-3., 0.5),
                        Some(value) => pair(value, -50., 50.).unwrap_or_else(|| {
                            log::warn!("Theme {at}.pivot must be [x, y]; using [-3, 0.5]");
                            (-3., 0.5)
                        }),
                    };
                    Some(Wheel {
                        angle: w.number("angle", 5., -90., 90.),
                        pivot,
                        upright: w.flag("upright", false),
                    })
                }
                Some(_) => {
                    log::warn!("Theme {}.wheel must be {{ angle, pivot }}; ignored", r.at);
                    None
                }
            };
            Shape::Carousel {
                axis: r.pick(
                    "axis",
                    super::Axis::Horizontal,
                    &[
                        ("horizontal", super::Axis::Horizontal),
                        ("vertical", super::Axis::Vertical),
                    ],
                ),
                visible: r.number("visible", 3., 1., 15.).round() as usize,
                align: r.align("align", Align::Center),
                valign: r.pick(
                    "valign",
                    VAlign::Middle,
                    &[
                        ("top", VAlign::Top),
                        ("middle", VAlign::Middle),
                        ("bottom", VAlign::Bottom),
                    ],
                ),
                wheel,
            }
        } else {
            // A fraction of a row past the whole ones (2.4: two rows and
            // the top of a third) shows cut; under a tenth counts as none.
            let rows = r.number("rows", 3., 1., 8.);
            let whole = (rows + 0.001).floor();
            let part = if rows - whole >= 0.1 {
                rows - whole
            } else {
                0.
            };
            Shape::Grid {
                columns: r.number("columns", 3., 1., 8.).round() as usize,
                rows: (whole as usize).max(1),
                part,
            }
        };
        let games = screen == "games";
        let item = self.item(r, games)?;
        let selected = match r.table.get("selected") {
            None => Table::new(),
            Some(Value::Table(t)) => t.clone(),
            Some(_) => {
                log::warn!("Theme {}.selected must be a table; ignored", r.at);
                Table::new()
            }
        };
        let at = format!("{}.selected", r.at);
        let s = Reader {
            table: &selected,
            at: &at,
        };
        s.known(&[
            "scale", "opacity", "tint", "color", "frame", "fill", "margins",
        ]);
        let frame = match s.table.get("frame") {
            None => None,
            Some(Value::Table(f)) if f.contains_key("image") => {
                slices(&Value::Table(f.clone()), &format!("{at}.frame")).map(Ring::Slices)
            }
            Some(Value::Table(f)) => {
                let at = format!("{at}.frame");
                let f = Reader { table: f, at: &at };
                f.known(&["color", "width", "radius"]);
                Some(Ring::Line {
                    color: f.color("color").unwrap_or(Rgba {
                        r: 255,
                        g: 255,
                        b: 255,
                        a: 255,
                    }),
                    width: f.number("width", 0.005, 0.001, 0.05),
                    radius: f.number("radius", 0., 0., 0.5),
                })
            }
            Some(_) => {
                log::warn!("Theme {at}.frame must be a table; ignored");
                None
            }
        };
        let favorite = match r.table.get("favorite") {
            Some(Value::Boolean(false)) => None,
            None | Some(Value::Boolean(true)) => games.then_some(Badge {
                image: None,
                corner: (true, false),
                size: 0.2,
                tint: None,
            }),
            Some(Value::Table(f)) => {
                let at = format!("{}.favorite", r.at);
                let f = Reader { table: f, at: &at };
                f.known(&["image", "corner", "size", "tint"]);
                Some(Badge {
                    image: f.path("image"),
                    corner: f.pick(
                        "corner",
                        (true, false),
                        &[
                            ("top-left", (false, false)),
                            ("top-right", (true, false)),
                            ("bottom-left", (false, true)),
                            ("bottom-right", (true, true)),
                        ],
                    ),
                    size: f.number("size", 0.2, 0.05, 1.),
                    tint: f.color("tint"),
                })
            }
            Some(_) => {
                log::warn!(
                    "Theme {}.favorite must be true, false or a table; ignored",
                    r.at
                );
                None
            }
        };
        Some(Collection {
            shape,
            item,
            selected: Focus {
                scale: s.number("scale", 1., 0.25, 4.),
                opacity: s.number("opacity", 1., 0., 1.),
                tint: s.color("tint"),
                color: s.color("color"),
                frame,
                fill: s.color("fill"),
                margins: match s.table.get("margins") {
                    None => (0., 0.),
                    Some(v) => pair(v, 0., 0.5).unwrap_or_else(|| {
                        log::warn!(
                            "Theme {at}.margins must be [before, after] within 0..0.5; ignored"
                        );
                        (0., 0.)
                    }),
                },
            },
            spacing: r.number_opt_in("spacing", 0., 1.),
            wrap: r.flag("loop", false),
            repeat: carousel && r.flag("repeat", false),
            reflection: if carousel {
                r.number("reflection", 0., 0., 1.)
            } else {
                0.
            },
            favorite,
        })
    }

    /// `item = { image, logo, text, font, size, color, w, h, fit, radius,
    /// fill }`: a game's cover or a system's logo unless the theme says.
    fn item(&mut self, r: &Reader, games: bool) -> Option<Item> {
        let empty = Table::new();
        let table = match r.table.get("item") {
            None => &empty,
            Some(Value::Table(t)) => t,
            Some(_) => {
                log::warn!("Theme {}.item must be a table; the screen's pictures", r.at);
                &empty
            }
        };
        let at = format!("{}.item", r.at);
        let i = Reader { table, at: &at };
        i.known(&[
            "image",
            "logo",
            "text",
            "font",
            "size",
            "color",
            "w",
            "h",
            "fit",
            "radius",
            "fill",
            "tint",
            "wrap",
            "upper",
            "text_fill",
            "text_w",
        ]);
        let sources = |key: &str| match i.table.get(key) {
            None => None,
            Some(Value::String(one)) => Some(vec![source(one, &format!("{at}.{key}"))]),
            Some(Value::Array(many)) => Some(
                many.iter()
                    .filter_map(|v| v.as_str().map(|one| source(one, &format!("{at}.{key}"))))
                    .filter(|t| !t.0.is_empty())
                    .collect(),
            ),
            Some(_) => {
                log::warn!("Theme {at}.{key} must be a source or a list of them; ignored");
                None
            }
        };
        let picture = if games {
            Data::GameCover
        } else {
            Data::SystemLogo
        };
        let image = sources("image").unwrap_or_else(|| vec![Template(vec![Piece::Data(picture)])]);
        let logo = sources("logo").unwrap_or_default();
        let mut text = table.clone();
        text.retain(|k, _| ["text", "font", "size", "color", "upper"].contains(&k));
        text.entry("text")
            .or_insert_with(|| Value::String("${item.name}".into()));
        text.insert("align".into(), Value::String("center".into()));
        let wrap = i.flag("wrap", false);
        if !wrap {
            text.insert("fit_text".into(), Value::String("shrink".into()));
        }
        let text = self.text(
            &Reader {
                table: &text,
                at: &at,
            },
            &["text"],
        )?;
        Some(Item {
            image,
            logo,
            text,
            w: i.number_opt_in("w", 0.01, 1.),
            h: i.number_opt_in("h", 0.01, 1.),
            fit: i.pick(
                "fit",
                ImageFit::Contain,
                &[
                    ("contain", ImageFit::Contain),
                    ("cover", ImageFit::Cover),
                    ("stretch", ImageFit::Stretch),
                ],
            ),
            radius: i.number("radius", 0., 0., 0.5),
            fill: i.color("fill"),
            tint: i.color("tint"),
            wrap,
            text_fill: i.color("text_fill"),
            text_w: i.number("text_w", 1., 0.2, 1.),
        })
    }
}

/// The stars' pictures, colors and room, as `rating` and `fields` give them.
/// `enter` or `select = { from, distance, fade, scale, duration, delay,
/// ease }`; None (with a warning when it is wrong) when left out.
fn anim(r: &Reader, key: &str, duration: f32) -> Option<Anim> {
    let at = format!("{}.{key}", r.at);
    let t = match r.table.get(key)? {
        Value::Table(t) => t,
        _ => {
            log::warn!("Theme {at} must be a table; ignored");
            return None;
        }
    };
    let a = Reader { table: t, at: &at };
    a.known(&[
        "from", "distance", "fade", "scale", "duration", "delay", "ease",
    ]);
    let side = a.pick(
        "from",
        (0., 0.),
        &[
            ("none", (0., 0.)),
            ("left", (-1., 0.)),
            ("right", (1., 0.)),
            ("top", (0., -1.)),
            ("bottom", (0., 1.)),
        ],
    );
    let distance = a.number("distance", 0.04, 0., 1.);
    let duration = a.number("duration", duration, 0.05, ANIM_MAX);
    let mut delay = a.number("delay", 0., 0., ANIM_MAX);
    if delay + duration > ANIM_MAX + 1e-4 {
        delay = ANIM_MAX - duration;
        log::warn!("Theme {at}: delay + duration past {ANIM_MAX} s; delay {delay:.2} s");
    }
    let anim = Anim {
        from: (side.0 * distance, side.1 * distance),
        fade: a.flag("fade", true),
        scale: a.number("scale", 1., 0.1, 4.),
        duration,
        delay,
        ease: a.pick(
            "ease",
            Ease::Out,
            &[
                ("out", Ease::Out),
                ("in-out", Ease::InOut),
                ("linear", Ease::Linear),
            ],
        ),
    };
    if anim.from == (0., 0.) && !anim.fade && anim.scale == 1. {
        log::warn!("Theme {at} neither moves, fades nor grows; ignored");
        return None;
    }
    Some(anim)
}

/// `kind = "video"`: its clips and its still; None (with a warning)
/// without either.
fn video(r: &Reader) -> Option<Video> {
    r.known_with(&[
        "src",
        "fit",
        "radius",
        "delay",
        "mute",
        "loop",
        "fallback",
        "brightness",
        "align",
    ]);
    let list = |key: &str, each: fn(&str, &str) -> Template| -> Vec<Template> {
        let at = format!("{}.{key}", r.at);
        let texts = match r.table.get(key) {
            None => Vec::new(),
            Some(Value::String(one)) => vec![one.as_str()],
            Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
            Some(_) => {
                log::warn!("Theme {at} must be a source or a list of them; ignored");
                Vec::new()
            }
        };
        let mut found: Vec<Template> = texts.into_iter().map(|t| each(t, &at)).collect();
        found.retain(|t| !t.0.is_empty());
        found
    };
    let src = list("src", clip_source);
    let still = list("fallback", source);
    if src.is_empty() && still.is_empty() {
        log::warn!("Theme {}.src names no video; element ignored", r.at);
        return None;
    }
    if !r.flag("mute", true) {
        log::warn!(
            "Theme {}.mute = false: videos play without sound for now; muted",
            r.at
        );
    }
    let fit = r.pick(
        "fit",
        ImageFit::Cover,
        &[
            ("contain", ImageFit::Contain),
            ("cover", ImageFit::Cover),
            ("stretch", ImageFit::Stretch),
        ],
    );
    let radius = r.number("radius", 0., 0., 0.5);
    Some(Video {
        src,
        fit,
        radius,
        delay: r.number("delay", 1., 0., 10.),
        repeat: r.flag("loop", true),
        brightness: r.number("brightness", 0., -1., 1.),
        still: (!still.is_empty()).then_some(Image {
            src: still,
            fit,
            // A picture narrower than the box keeps to its side.
            align: r.pick(
                "align",
                Align::Center,
                &[
                    ("left", Align::Left),
                    ("center", Align::Center),
                    ("right", Align::Right),
                ],
            ),
            tint: None,
            gradient: None,
            brightness: r.number("brightness", 0., -1., 1.),
            radius,
            fallback: None,
        }),
    })
}

fn stars(r: &Reader, align: Align) -> Stars {
    let full = r.path("star");
    let empty_color = r.color("empty");
    let empty = r.path("star_empty");
    // A plain empty star is a faded full one, unless the theme colors it.
    let faded = if empty_color.is_some() || empty.is_some() {
        1.
    } else {
        0.35
    };
    Stars {
        half: r.path("star_half"),
        color: r.color("color"),
        empty_opacity: r.number("empty_opacity", faded, 0., 1.),
        size: None,
        spacing: r.number_opt_in("spacing", 0., 0.2),
        align: r.align("align", align),
        hide_zero: r.flag("hide_zero", false),
        full,
        empty,
        empty_color,
    }
}

/// The list element: its box and sizes into the layout's list (sizes as
/// fractions of the screen height become the list's fractions of 480),
/// its colors kept for drawing.
fn list_element(r: &Reader, rect: Rect01, place: &Place<'_>, list: &mut List) -> ListInk {
    r.known_with(&[
        "row",
        "selected",
        "gap",
        "size",
        "selected_size",
        "radius",
        "axis",
        "mark",
        "scroll",
        "cursor",
        "columns",
        "color",
        "font",
        "align",
        "loop",
        "whole_rows",
        "exact",
        "padding",
        "counts",
        "icons",
        "favorite",
        "cut",
        "marquee",
    ]);
    let k = place.tall / 480.;
    let mut t = Table::new();
    let x = rect.x.clamp(0., 0.99);
    let y = rect.y.clamp(0., 0.99);
    let fraction = |n: f32| Value::Float(f64::from(n));
    t.insert("x".into(), fraction(x));
    t.insert("y".into(), fraction(y));
    t.insert("w".into(), fraction((rect.x + rect.w).min(1.) - x));
    t.insert("h".into(), fraction((rect.y + rect.h).min(1.) - y));
    let scaled = |key: &str| {
        r.table
            .get(key)
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|n| n as f64)))
            .map(|n| Value::Float(n * f64::from(k)))
    };
    for (from, to) in [
        ("row", "row"),
        ("gap", "gap"),
        ("radius", "radius"),
        ("size", "font"),
        ("selected_size", "selected_font"),
    ] {
        if let Some(value) = scaled(from) {
            t.insert(to.into(), value);
        } else if r.table.contains_key(from) {
            log::warn!("Theme {}.{from} must be a number; ignored", r.at);
        }
    }
    let mut ink = ListInk {
        color: r.color("color"),
        ..ListInk::default()
    };
    match r.table.get("selected") {
        None => {}
        Some(Value::Table(s)) => {
            let at = format!("{}.selected", r.at);
            let s = Reader { table: s, at: &at };
            s.known(&["height", "fill", "color", "frame", "width", "bar"]);
            ink.style.bar = match s.table.get("bar") {
                None => None,
                Some(Value::Table(b)) => {
                    let bat = format!("{at}.bar");
                    let b = Reader { table: b, at: &bat };
                    b.known(&["w", "h", "y"]);
                    match (b.number_opt_in("w", 0., 1.), b.number_opt_in("h", 0., 1.)) {
                        (Some(w), Some(h)) => {
                            Some([w, h, b.number_opt_in("y", -1., 1.).unwrap_or(0.)])
                        }
                        _ => {
                            log::warn!("Theme {bat} needs w and h; the band");
                            None
                        }
                    }
                }
                Some(_) => {
                    log::warn!("Theme {at}.bar must be a table; the band");
                    None
                }
            };
            ink.style.text_band = match s.table.get("width") {
                None => false,
                Some(Value::String(w)) if w == "text" => true,
                Some(Value::String(w)) if w == "row" => false,
                Some(_) => {
                    log::warn!("Theme {at}.width must be \"text\" or \"row\"; the row");
                    false
                }
            };
            ink.style.frame = s
                .table
                .get("frame")
                .and_then(|f| slices(f, &format!("{at}.frame")));
            ink.fill = s.color("fill");
            ink.selected = s.color("color");
            if let Some(height) = s.number_opt("height") {
                t.insert("selected".into(), Value::Float(f64::from(height * k)));
            }
        }
        Some(_) => {
            if let Some(value) = scaled("selected") {
                t.insert("selected".into(), value);
            } else {
                log::warn!(
                    "Theme {}.selected must be a number or a table; ignored",
                    r.at
                );
            }
        }
    }
    // A new row height brings a selected row as tall, a new size the
    // selected text one pixel larger, unless they are given.
    if t.contains_key("row") && !t.contains_key("selected") {
        t.insert("selected".into(), t["row"].clone());
    }
    if let (Some(Value::Float(font)), false) = (t.get("font"), t.contains_key("selected_font")) {
        let font = *font + 1. / 480.;
        t.insert("selected_font".into(), Value::Float(font));
    }
    for key in [
        "axis",
        "mark",
        "scroll",
        "cursor",
        "columns",
        "whole_rows",
        "exact",
        "padding",
        "counts",
        "icons",
        "favorite",
        "cut",
        "marquee",
    ] {
        if let Some(value) = r.table.get(key) {
            t.insert(key.into(), value.clone());
        }
    }
    // The row before the selected height: List::overlay limits one by the other.
    if let Some(row) = t.get("row").and_then(Value::as_float) {
        list.row = (row as f32).clamp(0.02, 1.);
        list.selected = list.selected.max(list.row);
    }
    list.overlay(&t, r.at);
    list.opacity = 1.;
    ink
}

/// `image`, `slice`, `scale` and `tile` of a nine-slice picture; None
/// (with a warning) without a picture or slices.
fn nine(r: &Reader) -> Option<Slices> {
    let image = r.path("image")?;
    let Some(slice) = crate::theme::sides(r.table.get("slice"), 256.) else {
        log::warn!(
            "Theme {}.slice must be a number or [l, t, r, b]; ignored",
            r.at
        );
        return None;
    };
    Some(Slices {
        image,
        slice: slice.map(|n| n as u32),
        scale: r.number("scale", 1., 0.25, 8.),
        tile: r.flag("tile", false),
        tint: r.color("tint"),
        size: r.number("box", 1., 0.5, 1.5),
        under: r.flag("under", false),
    })
}
/// A `frame = { image, slice, scale, tile }` table.
fn slices(value: &Value, at: &str) -> Option<Slices> {
    let Some(table) = value.as_table() else {
        log::warn!("Theme {at} must be {{ image, slice }}; ignored");
        return None;
    };
    let r = Reader { table, at };
    r.known(&["image", "slice", "scale", "tile", "tint", "box", "under"]);
    nine(&r)
}

/// The element's table, with the element it names in `base` under it.
fn resolve(item: &Value, place: &Place<'_>, at: &str, depth: u8) -> Option<Table> {
    let Some(table) = item.as_table() else {
        log::warn!("Theme {at} must be a table; ignored");
        return None;
    };
    let Some(base) = table.get("base") else {
        return Some(table.clone());
    };
    let found = base.as_str().and_then(|name| {
        let (screen, id) = name.split_once('.').unwrap_or((place.screen, name));
        place
            .view
            .get(screen)?
            .get("el")?
            .as_array()?
            .iter()
            .find(|e| e.get("id").and_then(Value::as_str) == Some(id))
    });
    let Some(found) = found.filter(|_| depth < 4) else {
        log::warn!("Theme {at}.base names no element of this view; ignored");
        return None;
    };
    let mut merged = resolve(found, place, at, depth + 1)?;
    for (key, value) in table {
        if key != "base" {
            merged.insert(key.clone(), value.clone());
        }
    }
    Some(merged)
}

/// A picture source: a game's picture (`game.cover`) or a path inside the
/// theme folder, which may hold data (`arts/${system}.jpg`).
fn source(text: &str, at: &str) -> Template {
    if let Some(data) = Data::parse(text).filter(|d| d.picture()) {
        return Template(vec![Piece::Data(data)]);
    }
    // A variable a choice sets to nothing: no picture there.
    if text.is_empty() {
        return Template::default();
    }
    if !safe_path(text) {
        log::warn!("Theme {at}.src {text:?} must be a path inside the theme; ignored");
        return Template::default();
    }
    Template::parse(text, at)
}
/// A clip's source: `game.video`, `system.video` or a path in the theme.
fn clip_source(text: &str, at: &str) -> Template {
    match Data::parse(text) {
        Some(data) if data.clip() => return Template(vec![Piece::Data(data)]),
        Some(_) => {
            log::warn!(
                "Theme {at} {text:?} is no clip (game.video, system.video or a file); ignored"
            );
            return Template::default();
        }
        None => {}
    }
    if !safe_path(text) {
        log::warn!("Theme {at} {text:?} must be a path inside the theme; ignored");
        return Template::default();
    }
    Template::parse(text, at)
}
/// Relative, inside the folder: no root, no `..`.
pub(crate) fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && std::path::Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}
/// One name or a list of them.
fn names(value: Option<&Value>, at: &str) -> Vec<String> {
    match value {
        None => Vec::new(),
        Some(Value::String(one)) => vec![one.clone()],
        Some(Value::Array(many)) => many
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(_) => {
            log::warn!("Theme {at} must be text or a list of text; ignored");
            Vec::new()
        }
    }
}
/// `[a, b]`, each within `min..=max`.
fn pair(value: &Value, min: f32, max: f32) -> Option<(f32, f32)> {
    let items = value.as_array()?;
    let number = |v: &Value| {
        v.as_float()
            .or_else(|| v.as_integer().map(|n| n as f64))
            .map(|n| n as f32)
            .filter(|n| n.is_finite() && (min..=max).contains(n))
    };
    match items.as_slice() {
        [a, b] => Some((number(a)?, number(b)?)),
        _ => None,
    }
}

impl Reader<'_> {
    fn known_with(&self, own: &[&str]) {
        let keys: Vec<&str> = COMMON.iter().chain(own).copied().collect();
        known(self.table, self.at, &keys);
    }
    fn text(&self, key: &str) -> Option<String> {
        match self.table.get(key)? {
            Value::String(text) => Some(text.clone()),
            _ => {
                log::warn!("Theme {}.{key} must be text; ignored", self.at);
                None
            }
        }
    }
    fn number_opt(&self, key: &str) -> Option<f32> {
        self.number_opt_in(key, 0., 1.)
    }
    /// A number within `min..=max` when given; a bad one is left out.
    fn number_opt_in(&self, key: &str, min: f32, max: f32) -> Option<f32> {
        self.table.get(key)?;
        let n = self.number(key, f32::NAN, min, max);
        (!n.is_nan()).then_some(n)
    }
    fn color(&self, key: &str) -> Option<Rgba> {
        let text = self.text(key)?;
        let color = crate::theme::color(text.clone());
        if color.is_none() {
            log::warn!("Theme {}.{key} = {text:?} is not a color; ignored", self.at);
        }
        color
    }
    fn align(&self, key: &str, current: Align) -> Align {
        self.pick(
            key,
            current,
            &[
                ("left", Align::Left),
                ("center", Align::Center),
                ("right", Align::Right),
            ],
        )
    }
    /// A path inside the theme folder, which may hold data.
    fn path(&self, key: &str) -> Option<Template> {
        let text = self.text(key)?;
        if safe_path(&text) {
            Some(Template::parse(&text, &format!("{}.{key}", self.at)))
        } else {
            log::warn!(
                "Theme {}.{key} {text:?} must be a path inside the theme; ignored",
                self.at
            );
            None
        }
    }
    /// `anchor`: the point of the box at `x`, `y`, as a fraction of it.
    fn anchor(&self) -> (f32, f32) {
        let Some(value) = self.table.get("anchor") else {
            return (0., 0.);
        };
        if let Some(point) = pair(value, 0., 1.) {
            return point;
        }
        let named = value.as_str().and_then(|name| {
            Some(match name {
                "top-left" => (0., 0.),
                "top" => (0.5, 0.),
                "top-right" => (1., 0.),
                "left" => (0., 0.5),
                "center" => (0.5, 0.5),
                "right" => (1., 0.5),
                "bottom-left" => (0., 1.),
                "bottom" => (0.5, 1.),
                "bottom-right" => (1., 1.),
                _ => return None,
            })
        });
        named.unwrap_or_else(|| {
            log::warn!(
                "Theme {}.anchor must be top-left, top, top-right, left, center, right, bottom-left, bottom, bottom-right or [x, y]; top-left",
                self.at
            );
            (0., 0.)
        })
    }
}

/// `[vars]` written into every value of a theme table: a value that is
/// `"$name"` becomes the variable itself (a number stays a number), and
/// `${name}` inside text its text. Data names (`${system}`) are left for
/// drawing. The `vars` table itself is left alone.
pub(crate) fn substitute(table: &mut Table, vars: &Table, keep: &BTreeSet<String>) {
    if vars.is_empty() && keep.is_empty() {
        return;
    }
    let how = Subst {
        keep: Some(keep),
        quiet: false,
    };
    for (key, value) in table.iter_mut() {
        if key != "vars" {
            substitute_value(value, vars, key, &how, false);
        }
    }
}
/// How variables are written in: `keep` (the system variables) stays for
/// the elements (`el`) to fill in per system; `quiet` says nothing of a
/// name it does not know.
/// Variables looked up in a system's own first, then the theme's: no
/// merged copy per system (Atelier: 200 systems times every element).
#[derive(Clone, Copy)]
struct Vars<'a> {
    own: Option<&'a Table>,
    base: &'a Table,
}
impl<'a> Vars<'a> {
    fn of(base: &'a Table) -> Self {
        Self { own: None, base }
    }
    fn get(&self, name: &str) -> Option<&'a Value> {
        self.own
            .and_then(|o| o.get(name))
            .or_else(|| self.base.get(name))
    }
}
struct Subst<'a> {
    keep: Option<&'a BTreeSet<String>>,
    quiet: bool,
}
fn substitute_value(value: &mut Value, vars: &Table, at: &str, how: &Subst<'_>, el: bool) {
    substitute_in(value, Vars::of(vars), at, how, el);
}
fn substitute_in(value: &mut Value, vars: Vars<'_>, at: &str, how: &Subst<'_>, el: bool) {
    let kept = |name: &str| el && how.keep.is_some_and(|k| k.contains(name));
    match value {
        Value::String(text) => {
            if let Some(name) = text.strip_prefix('$').filter(|n| var_shaped(n)) {
                if kept(name) {
                    return;
                }
                match vars.get(name) {
                    Some(var) => *value = var.clone(),
                    None if how.quiet => {}
                    None => log::warn!("Theme {at}: unknown variable ${name}; written as is"),
                }
                return;
            }
            if text.contains("${") {
                *text = fill_vars(text, vars, &kept);
            }
        }
        Value::Array(items) => {
            for item in items {
                substitute_in(item, vars, at, how, el);
            }
        }
        Value::Table(table) => {
            for (key, item) in table.iter_mut() {
                let el = el || key == "el";
                // The path is only for a warning: built only when one may come.
                let sub = if how.quiet {
                    String::new()
                } else {
                    format!("{at}.{key}")
                };
                substitute_in(item, vars, &sub, how, el);
            }
        }
        _ => {}
    }
}
fn fill_vars(text: &str, vars: Vars<'_>, kept: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        let name = &rest[start + 2..start + end];
        out.push_str(&rest[..start]);
        // Data names are filled in as the screen is drawn, never by a
        // variable; system variables, for each system.
        let var = if Data::parse(name).is_some() || kept(name) {
            None
        } else {
            vars.get(name)
        };
        match var {
            Some(Value::String(var)) => out.push_str(var),
            Some(Value::Float(n)) => out.push_str(&n.to_string()),
            Some(Value::Integer(n)) => out.push_str(&n.to_string()),
            _ => out.push_str(&rest[start..start + end + 1]),
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}
fn var_shaped(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_split_data_from_text_and_keep_unknown_names() {
        let t = Template::parse("${system.count} jogos · ${odd} ${game.name}", "t");
        assert_eq!(
            t.0,
            vec![
                Piece::Data(Data::SystemCount),
                Piece::Text(" jogos · ${odd} ".into()),
                Piece::Data(Data::GameName),
            ]
        );
        let filled = t.fill(
            |d| match d {
                Data::SystemCount => "213".into(),
                _ => "Sonic".into(),
            },
            |_| String::new(),
        );
        assert_eq!(filled, "213 jogos · ${odd} Sonic");
        assert_eq!(
            Template::parse("@description", "t").0,
            vec![Piece::Phrase("description".into())]
        );
        assert_eq!(
            Template::parse("@ home", "t").0,
            vec![Piece::Text("@ home".into())]
        );
    }

    #[test]
    fn the_players_as_the_list_says_them_are_data() {
        let name = |parts: &[&str]| parts.join(".");
        assert_eq!(
            Data::parse(&name(&["game", "players", "count"])),
            Some(Data::GamePlayersCount)
        );
        assert_eq!(
            Data::parse(&name(&["game", "players"])),
            Some(Data::GamePlayers)
        );
    }

    #[test]
    fn variables_fill_whole_values_and_text() {
        let vars: Table = toml::from_str("a = '#112233'\nn = 0.4\np = 'arts'").unwrap();
        let mut t: Table = toml::from_str(
            "accent = '$a'\n[x]\nopacity = '$n'\nsrc = ['${p}/${system}.jpg', '$missing']",
        )
        .unwrap();
        substitute(&mut t, &vars, &BTreeSet::new());
        assert_eq!(t["accent"].as_str(), Some("#112233"));
        assert_eq!(t["x"]["opacity"].as_float(), Some(0.4));
        let src = t["x"]["src"].as_array().unwrap();
        assert_eq!(src[0].as_str(), Some("arts/${system}.jpg"));
        assert_eq!(src[1].as_str(), Some("$missing"));
    }
}
