//! IPTV's Filmes and Séries tabs (`online.js`, s12d, s12e, s12l; F095,
//! F096): the category chips under the tabs (Destaques, Animes, Doramas,
//! Kids, Novelas, Gêneros, A-Z), a shelf of posters with the focused
//! title over it, the list of genres or letters, the empty state of a
//! category the public domain has nothing for (owner's decision 9), and
//! a series' chapters with a check on those watched to the end (F077).
//!
//! The data is [`crate::iptv::vod`]'s; the IPTV screen loads it on its
//! workers and hands it over here. Up from the shelf's first row reaches
//! the chips, where Left/Right change the category; on an empty category
//! Left/Right change it at once (`vodEmpty`: LR Categoria).
use crate::app::{Cx, Frame};
use crate::chrome::{line_h, style, white};
use crate::iptv::favorites::IptvFavorites;
use crate::iptv::user::USER_DIR;
use crate::iptv::vod::{self, Chip, Episode, Shelf, Title, VodKind, CHIPS};
use crate::layout::Class;
use crate::nav::{Button, Hint};
use crate::screens::icons;
use crate::screens::iptv::{caps_style, rgb, state_panel, tpx, StatePanel};
use crate::screens::radio::tint;
use crate::screens::ui::{self, Icon, Lead, Logo, Row, Scroll, Trail};
use archr_ui::kit::{Face, Rgba, Style};
use archr_ui::theme::Gradient;
use sdl2::rect::Rect;

/// Where the D-pad is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Chips,
    Body,
}

/// What the area under the chips shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// Posters (s12d).
    Shelf,
    /// Genres or letters.
    List,
    /// Nothing in this category (s12l).
    Empty,
    Loading,
    /// The catalogue did not answer and none was kept.
    Failed,
}

/// What a button asks of the IPTV screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    /// L1/R1: the previous (-1) or next tab.
    Tab(i32),
    Pop,
    /// The empty state's button: Minhas listas.
    Mine,
    /// Y: the catalogue again from the network.
    Reload,
    /// A on a title: play it (a movie) or open its chapters (a series).
    Open(Title),
    /// X: a favourite.
    Favorite(Title),
    /// A on a chapter.
    Play(usize),
    Options,
    Toggle,
    /// A provider's category was opened (or Y on it: `true`, from the
    /// network): its titles are to be read ([`Vod::set_picked`]).
    Category(String, bool),
}

/// A provider's category key starts so: `x:<list>:<category>`.
pub const PANEL_KEY: &str = "x:";

/// The list and the category of a provider's category key.
pub fn panel_key(key: &str) -> Option<(usize, &str)> {
    let (list, cat) = key.strip_prefix(PANEL_KEY)?.split_once(':')?;
    Some((list.parse().ok()?, cat))
}

/// A provider's category (a panel's, [`crate::iptv::xtream`]): a row of
/// Gêneros, and of its chip (Animes, Doramas...) while that has nothing
/// else.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelRow {
    /// [`PANEL_KEY`], the list's index and the category's id.
    pub key: String,
    pub name: String,
    /// The list's label (the row's second line).
    pub from: String,
    /// The chip's category key (`anime`...), from the name.
    pub chip: Option<&'static str>,
}

/// The provider's category opened: one at a time is kept.
#[derive(Clone, Debug, PartialEq)]
enum Picked {
    Loading,
    Ready(Vec<Title>),
    Failed,
}

/// `controls.js`, `iptvItems` (the footer shows the mock-up's four).
const SHELF_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.watch"),
    (Hint::X, "player.hint.favorite"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
const SERIES_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.favorite"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// The chips: Left/Right change the category.
const CHIP_HINTS: &[(Hint, &str)] = &[
    (Hint::LR, "player.hint.category"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
const LIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::LR, "player.hint.category"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `vodEmpty`.
const EMPTY_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.my_lists"),
    (Hint::LR, "player.hint.category"),
    (Hint::B, "player.hint.back"),
];
const FAILED_HINTS: &[(Hint, &str)] = &[
    (Hint::Y, "player.hint.retry"),
    (Hint::LR, "player.hint.category"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `iptvEpisodes`.
const EPISODE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.watch"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];

/// A series open on its chapters (s12e).
#[derive(Clone, Debug)]
pub struct Series {
    pub title: Title,
    pub episodes: Vec<Episode>,
    /// Watched to the end ([`archr_playerd::resume::ResumeStore::watched`]).
    pub watched: Vec<bool>,
    scroll: Scroll,
}

/// One kind's tab: Filmes or Séries.
pub struct Vod {
    kind: VodKind,
    /// The catalogue's titles, confirmed public domain.
    catalog: Vec<Title>,
    /// The user's lists' titles of this kind.
    user: Vec<Title>,
    /// Both, the catalogue first.
    all: Vec<Title>,
    /// The catalogue came (or failed) at least once.
    loaded: bool,
    failed: bool,
    chip: usize,
    focus: Focus,
    /// The genre or letter opened from the list.
    sub: Option<Shelf>,
    rows: Vec<(String, usize)>,
    rows_scroll: Scroll,
    shelf: Vec<Title>,
    shelf_scroll: Scroll,
    cols: usize,
    series: Option<Series>,
    /// The providers' categories of this kind.
    panel: Vec<PanelRow>,
    /// The provider's category opened and its titles.
    picked: Option<(String, Picked)>,
}

/// The favourite key of a title: its own address, a provider's series'
/// address, or its archive page.
pub fn favorite_key(t: &Title) -> String {
    t.url
        .clone()
        .or_else(|| t.series_info.clone())
        .unwrap_or_else(|| vod::details_url(&t.id))
}

impl Vod {
    pub fn new(kind: VodKind, square: bool) -> Self {
        Vod {
            kind,
            catalog: Vec::new(),
            user: Vec::new(),
            all: Vec::new(),
            loaded: false,
            failed: false,
            chip: 0,
            focus: Focus::Body,
            sub: None,
            rows: Vec::new(),
            rows_scroll: Scroll::default(),
            shelf: Vec::new(),
            shelf_scroll: Scroll::default(),
            cols: if square { 4 } else { 6 },
            series: None,
            panel: Vec::new(),
            picked: None,
        }
    }

    pub fn kind(&self) -> VodKind {
        self.kind
    }

    pub fn chip(&self) -> Chip {
        CHIPS[self.chip]
    }

    pub fn focus(&self) -> usize {
        self.shelf_scroll.focus
    }

    pub fn focus_area(&self) -> Focus {
        self.focus
    }

    /// The shelf shown (favourites first).
    pub fn shelf_titles(&self) -> &[Title] {
        &self.shelf
    }

    /// Genres (keys) or letters with their titles, when the chip shows a
    /// list.
    pub fn rows(&self) -> &[(String, usize)] {
        &self.rows
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Every title of this kind (the catalogue's, then the user's), for
    /// the IPTV search (F099).
    pub fn titles(&self) -> &[Title] {
        &self.all
    }

    pub fn series(&self) -> Option<&Series> {
        self.series.as_ref()
    }

    pub fn episodes(&self) -> &[Episode] {
        self.series.as_ref().map_or(&[], |s| &s.episodes)
    }

    pub fn watched(&self, i: usize) -> bool {
        self.series
            .as_ref()
            .and_then(|s| s.watched.get(i).copied())
            .unwrap_or(false)
    }

    /// The catalogue as it came; `failed` when it did not and none was
    /// kept.
    pub fn set_catalog(&mut self, titles: Option<Vec<Title>>, favs: &IptvFavorites) {
        self.loaded = true;
        match titles {
            Some(t) => {
                self.catalog = t;
                self.failed = false;
            }
            None => self.failed = self.catalog.is_empty(),
        }
        self.rebuild(favs);
    }

    pub fn set_user(&mut self, titles: Vec<Title>, favs: &IptvFavorites) {
        self.user = titles;
        self.rebuild(favs);
    }

    /// The providers' categories of this kind (the lists came again): an
    /// opened one that is gone closes.
    pub fn set_panel(&mut self, rows: Vec<PanelRow>, favs: &IptvFavorites) {
        self.panel = rows;
        let gone = |k: &String| !self.panel.iter().any(|r| r.key == *k);
        if self.picked.as_ref().is_some_and(|(k, _)| gone(k)) {
            self.picked = None;
        }
        if matches!(&self.sub, Some(Shelf::Genre(k)) if panel_key(k).is_some() && gone(k)) {
            self.sub = None;
            self.shelf.clear();
            self.shelf_scroll = Scroll::default();
        }
        self.rebuild(favs);
    }

    /// The providers' categories of this kind.
    pub fn panel_rows(&self) -> &[PanelRow] {
        &self.panel
    }

    /// A provider's category's titles came (None: it did not answer); a
    /// category no longer open is not kept.
    pub fn set_picked(&mut self, key: &str, titles: Option<Vec<Title>>, favs: &IptvFavorites) {
        if self.picked.as_ref().is_none_or(|(k, _)| k != key) {
            return;
        }
        self.picked = Some((
            key.to_owned(),
            match titles {
                Some(t) => Picked::Ready(t),
                None => Picked::Failed,
            },
        ));
        self.rebuild(favs);
    }

    /// The provider's category shown, when one is.
    fn open_panel(&self) -> Option<&str> {
        match &self.sub {
            Some(Shelf::Genre(k)) if panel_key(k).is_some() => Some(k),
            _ => None,
        }
    }

    /// Y: the catalogue again, or the provider's category shown.
    fn reload(&mut self) -> Act {
        match self.open_panel().map(str::to_owned) {
            Some(key) => {
                self.picked = Some((key.clone(), Picked::Loading));
                Act::Category(key, true)
            }
            None => Act::Reload,
        }
    }

    /// The shelf and the list again (a favourite changed, data came), the
    /// focus kept on its title.
    pub fn rebuild(&mut self, favs: &IptvFavorites) {
        let picked: &[Title] = match &self.picked {
            Some((_, Picked::Ready(t))) => t,
            _ => &[],
        };
        self.all = self
            .catalog
            .iter()
            .chain(self.user.iter())
            .take(2 * vod::MAX_TITLES)
            .chain(picked.iter())
            .cloned()
            .collect();
        // A provider's rows: its own count is not known before it opens.
        let panel = |chip: Option<&str>| -> Vec<(String, usize)> {
            self.panel
                .iter()
                .filter(|r| chip.is_none() || r.chip == chip)
                .map(|r| (r.key.clone(), 0))
                .collect()
        };
        self.rows = match self.chip() {
            Chip::Genres => {
                let mut rows = vod::genres(&self.all);
                rows.retain(|(k, _)| panel_key(k).is_none());
                rows.extend(panel(None));
                rows
            }
            Chip::AZ => vod::letters(&self.all)
                .into_iter()
                .map(|(l, n)| (l.to_string(), n))
                .collect(),
            Chip::Highlights => Vec::new(),
            chip => match chip.shelf() {
                Some(Shelf::Category(c)) => panel(Some(c.as_str())),
                _ => Vec::new(),
            },
        };
        self.rows_scroll.clamp(self.rows.len());
        let shelf = self.sub.clone().or_else(|| self.chip().shelf());
        let focused = self
            .shelf
            .get(self.shelf_scroll.focus)
            .map(|t| t.id.clone());
        self.shelf = match shelf {
            Some(s) => {
                let list: Vec<Title> = vod::shelf(&self.all, &s).into_iter().cloned().collect();
                let (mut fav, rest): (Vec<Title>, Vec<Title>) = list
                    .into_iter()
                    .partition(|t| favs.contains(&favorite_key(t)));
                fav.extend(rest);
                fav
            }
            None => Vec::new(),
        };
        if let Some(id) = focused {
            if let Some(at) = self.shelf.iter().position(|t| t.id == id) {
                self.shelf_scroll.focus = at;
            }
        }
        self.shelf_scroll.clamp(self.shelf.len());
    }

    /// What the area under the chips shows.
    pub fn body(&self, loading: bool) -> Body {
        if let Some(key) = self.open_panel() {
            return match &self.picked {
                Some((k, Picked::Ready(_))) if k == key && !self.shelf.is_empty() => Body::Shelf,
                Some((k, Picked::Ready(_))) if k == key => Body::Empty,
                Some((k, Picked::Failed)) if k == key => Body::Failed,
                _ => Body::Loading,
            };
        }
        // A chip of a category shows the providers' categories under it
        // while it has no titles of its own.
        let list = self.sub.is_none()
            && (matches!(self.chip(), Chip::Genres | Chip::AZ)
                || (self.shelf.is_empty() && !self.rows.is_empty()));
        let has = if list {
            !self.rows.is_empty()
        } else {
            !self.shelf.is_empty()
        };
        // The categories the public domain has nothing for wait for no
        // one: they say so at once.
        let special = matches!(self.chip(), Chip::Anime | Chip::Dorama | Chip::Novela);
        match (has, list) {
            (true, true) => Body::List,
            (true, false) => Body::Shelf,
            _ if special => Body::Empty,
            _ if loading || !self.loaded => Body::Loading,
            _ if self.failed => Body::Failed,
            _ => Body::Empty,
        }
    }

    pub fn hints(&self, loading: bool) -> &'static [(Hint, &'static str)] {
        if self.series.is_some() {
            return EPISODE_HINTS;
        }
        if self.focus == Focus::Chips {
            return CHIP_HINTS;
        }
        match self.body(loading) {
            Body::Shelf if self.kind == VodKind::Series => SERIES_HINTS,
            Body::Shelf => SHELF_HINTS,
            Body::List => LIST_HINTS,
            Body::Empty if self.open_panel().is_none() => EMPTY_HINTS,
            Body::Empty | Body::Loading | Body::Failed => FAILED_HINTS,
        }
    }

    /// Shows chip `i` (wrapping).
    fn set_chip(&mut self, i: isize, favs: &IptvFavorites) {
        let n = CHIPS.len() as isize;
        self.chip = i.rem_euclid(n) as usize;
        self.sub = None;
        self.shelf.clear();
        self.shelf_scroll = Scroll::default();
        self.rows_scroll = Scroll::default();
        self.rebuild(favs);
    }

    fn step_chip(&mut self, step: isize, favs: &IptvFavorites) {
        self.set_chip(self.chip as isize + step, favs);
    }

    /// Captures and `--screen`: chip `chip`, the body focused.
    pub fn show(&mut self, chip: Chip, favs: &IptvFavorites) {
        let at = CHIPS.iter().position(|c| *c == chip).unwrap_or(0);
        self.set_chip(at as isize, favs);
        self.focus = Focus::Body;
    }

    /// The buttons every view shares.
    fn common(b: Button) -> Option<Act> {
        match b {
            Button::L => Some(Act::Tab(-1)),
            Button::R => Some(Act::Tab(1)),
            Button::Start => Some(Act::Toggle),
            Button::Select => Some(Act::Options),
            _ => None,
        }
    }

    pub fn input(&mut self, b: Button, loading: bool, favs: &IptvFavorites) -> Act {
        if self.series.is_some() {
            return self.input_series(b);
        }
        if let Some(act) = Self::common(b) {
            return act;
        }
        if self.focus == Focus::Chips {
            match b {
                Button::Left => self.step_chip(-1, favs),
                Button::Right => self.step_chip(1, favs),
                Button::Down | Button::A => self.focus = Focus::Body,
                Button::Y => return Act::Reload,
                Button::B => return Act::Pop,
                _ => {}
            }
            return Act::None;
        }
        match self.body(loading) {
            Body::Shelf => self.input_shelf(b, favs),
            Body::List => self.input_list(b, favs),
            body => {
                match b {
                    Button::Left => self.step_chip(-1, favs),
                    Button::Right => self.step_chip(1, favs),
                    Button::Up => self.focus = Focus::Chips,
                    Button::A if body == Body::Empty && self.open_panel().is_none() => {
                        return Act::Mine
                    }
                    Button::Y => return self.reload(),
                    Button::B => return self.back(favs),
                    _ => {}
                }
                Act::None
            }
        }
    }

    /// B: out of a genre's shelf to the list, else out of IPTV.
    fn back(&mut self, favs: &IptvFavorites) -> Act {
        if self.sub.take().is_some() {
            self.shelf.clear();
            self.shelf_scroll = Scroll::default();
            self.rebuild(favs);
            return Act::None;
        }
        Act::Pop
    }

    fn input_shelf(&mut self, b: Button, favs: &IptvFavorites) -> Act {
        let (len, cols) = (self.shelf.len(), self.cols.max(1));
        let focus = &mut self.shelf_scroll.focus;
        match b {
            Button::Left if !focus.is_multiple_of(cols) => *focus -= 1,
            Button::Right if *focus % cols + 1 < cols && *focus + 1 < len => *focus += 1,
            Button::Up if *focus >= cols => *focus -= cols,
            Button::Up => self.focus = Focus::Chips,
            Button::Down => {
                if *focus + cols < len {
                    *focus += cols;
                } else if (*focus / cols + 1) * cols < len {
                    *focus = len - 1;
                }
            }
            Button::A => {
                if let Some(t) = self.shelf.get(*focus) {
                    return Act::Open(t.clone());
                }
            }
            Button::X => {
                if let Some(t) = self.shelf.get(*focus) {
                    return Act::Favorite(t.clone());
                }
            }
            Button::Y => return self.reload(),
            Button::B => return self.back(favs),
            _ => {}
        }
        Act::None
    }

    fn input_list(&mut self, b: Button, favs: &IptvFavorites) -> Act {
        let len = self.rows.len();
        match b {
            Button::Up if self.rows_scroll.focus == 0 => self.focus = Focus::Chips,
            Button::Up => {
                self.rows_scroll.step(len, -1);
            }
            Button::Down => {
                self.rows_scroll.step(len, 1);
            }
            Button::Left => self.step_chip(-1, favs),
            Button::Right => self.step_chip(1, favs),
            Button::A => {
                if let Some((key, _)) = self.rows.get(self.rows_scroll.focus) {
                    let key = key.clone();
                    self.sub = Some(match self.chip() {
                        Chip::AZ => Shelf::AZ(key.chars().next().unwrap_or('#')),
                        _ => Shelf::Genre(key.clone()),
                    });
                    self.shelf_scroll = Scroll::default();
                    // A provider's category is read when opened (the one
                    // kept is shown at once).
                    let kept = matches!(&self.picked, Some((k, Picked::Ready(_))) if *k == key);
                    if panel_key(&key).is_some() && !kept {
                        self.picked = Some((key.clone(), Picked::Loading));
                        self.rebuild(favs);
                        return Act::Category(key, false);
                    }
                    self.rebuild(favs);
                }
            }
            Button::Y => return Act::Reload,
            Button::B => return Act::Pop,
            _ => {}
        }
        Act::None
    }

    fn input_series(&mut self, b: Button) -> Act {
        if let Some(act) = Self::common(b) {
            return act;
        }
        let Some(s) = self.series.as_mut() else {
            return Act::None;
        };
        let len = s.episodes.len();
        match b {
            Button::Up => {
                s.scroll.step(len, -1);
            }
            Button::Down => {
                s.scroll.step(len, 1);
            }
            Button::A if len > 0 => return Act::Play(s.scroll.focus),
            Button::Y => return Act::Open(s.title.clone()),
            Button::B => self.series = None,
            _ => {}
        }
        Act::None
    }

    /// `title`'s chapters (s12e), the first not watched focused.
    pub fn open_series(&mut self, title: Title, episodes: Vec<Episode>, watched: Vec<bool>) {
        let keep = self
            .series
            .as_ref()
            .filter(|s| s.title.id == title.id)
            .map(|s| s.scroll.focus);
        let mut scroll = Scroll {
            focus: keep.unwrap_or_else(|| watched.iter().position(|w| !w).unwrap_or(0)),
            ..Scroll::default()
        };
        scroll.clamp(episodes.len());
        self.series = Some(Series {
            title,
            episodes,
            watched,
            scroll,
        });
    }

    /// The checks again (back from the player).
    pub fn set_watched(&mut self, watched: Vec<bool>) {
        if let Some(s) = self.series.as_mut() {
            s.watched = watched;
        }
    }

    /// The focused chapter (captures).
    pub fn episode_focus(&self) -> usize {
        self.series.as_ref().map_or(0, |s| s.scroll.focus)
    }

    // ---------- drawing ----------

    /// The chips (`.chips`, centered under the tabs) and the area under
    /// them.
    pub fn draw(&mut self, f: &mut Frame, cx: &Cx, top: i32, loading: bool) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let below = self.draw_chips(f, cx, top)?;
        match self.body(loading) {
            Body::Shelf => self.draw_shelf(f, cx, below, bottom),
            Body::List => self.draw_list(f, cx, below, bottom),
            Body::Empty if self.open_panel().is_some() => ui::empty(
                f,
                cx,
                (below, bottom),
                &cx.t("player.vod.panel_empty"),
                None,
            ),
            Body::Empty => self.draw_empty(f, cx, below, bottom),
            Body::Loading => ui::empty(f, cx, (below, bottom), &cx.t("player.vod.loading"), None),
            Body::Failed => {
                let hint = cx.t("player.iptv.failed_hint");
                ui::empty(
                    f,
                    cx,
                    (below, bottom),
                    &cx.t("player.vod.failed"),
                    Some(&hint),
                )
            }
        }
    }

    /// `.chips .pill`: 28 high, 12 in, 6 apart, 14 semibold; the shown
    /// one white with black words. The y under them (10 below).
    fn draw_chips(&self, f: &mut Frame, cx: &Cx, top: i32) -> Result<i32, String> {
        let m = cx.m;
        let h = m.px(28.);
        let (pad_in, gap) = (m.px(12.), m.px(6.));
        let st = style(Face::Semibold, m.small_px, cx.theme.text_secondary);
        let on = style(Face::Semibold, m.small_px, rgb(0x000000));
        let labels: Vec<String> = CHIPS.iter().map(|c| cx.t(c.label_key())).collect();
        let widths: Vec<i32> = labels
            .iter()
            .map(|l| f.measure(l, st).max(f.measure(l, on)) as i32 + 2 * pad_in)
            .collect();
        let room = m.w as i32 - 2 * m.pad;
        let total: i32 = widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1);
        // Too wide (longer words): the chips start where the shown one
        // still fits.
        let mut first = 0;
        while first < self.chip
            && widths[first..=self.chip].iter().sum::<i32>() + gap * (self.chip - first) as i32
                > room
        {
            first += 1;
        }
        let mut x = if total <= room {
            (m.w as i32 - total) / 2
        } else {
            m.pad
        };
        for (i, (l, w)) in labels.iter().zip(&widths).enumerate().skip(first) {
            if x + w > m.w as i32 - m.pad {
                break;
            }
            let r = Rect::new(x, top, *w as u32, h as u32);
            let lit = i == self.chip;
            f.fill(
                r,
                h as f32 / 2.,
                if lit { cx.theme.text } else { white(0x14) },
            )?;
            if lit && self.focus == Focus::Chips && self.series.is_none() {
                ui::ring(f, cx, r, h as f32 / 2., 2.)?;
            }
            let s = if lit { on } else { st };
            let lh = line_h(s.size);
            f.text(
                l,
                s,
                Rect::new(r.x(), r.center().y() - lh as i32 / 2, r.width(), lh),
                archr_ui::kit::Align::Center,
            )?;
            x += w + gap;
        }
        Ok(top + h + m.px(10.))
    }

    /// The year, the first genre and the length: "1927 · Ficção
    /// científica · 2 h 28 min".
    fn facts(&self, cx: &Cx, t: &Title) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(y) = t.year {
            parts.push(y.to_string());
        }
        if let Some(g) = t.genres.first() {
            // A provider's category by its name, with the list's.
            match self.panel.iter().find(|r| r.key == *g) {
                Some(r) => parts.push(format!("{} · {}", r.from, r.name)),
                None => parts.push(genre_name(cx, g)),
            }
        }
        if let Some(r) = t.runtime {
            parts.push(runtime(cx, r));
        }
        if parts.is_empty() {
            parts.push(t.collection.clone());
        }
        parts.join(" · ")
    }

    /// `.mv`: the focused title over the shelf (`.hero`, 128 high, 210 on
    /// square screens, less when the shelf would not fit), then the
    /// posters (`.shelf`, six columns, four on square, 2:3).
    fn draw_shelf(&mut self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let m = cx.m;
        let square = m.class == Class::Square;
        let cols = self.cols.max(1);
        let gap = m.px(10.);
        let width = m.w as i32 - 2 * m.pad;
        let card_w = (width - gap * (cols as i32 - 1)) / cols as i32;
        let cover_h = card_w * 3 / 2;
        let ct = style(Face::Semibold, m.hint_px, cx.theme.text);
        let card_h = cover_h + m.px(4.) + line_h(ct.size) as i32;
        let hero_gap = m.px(12.);
        let want = m.px(if square { 210. } else { 128. });
        let hero_h = want.min(bottom - top - hero_gap - card_h).max(m.px(88.));
        let poster_side = (cover_h as u32).max(hero_h as u32);
        if let Some(t) = self.shelf.get(self.shelf_scroll.focus) {
            let hero = Rect::new(m.pad, top, width as u32, hero_h as u32);
            // Its own size: the card's would be blown up across the hero.
            let side = (width as u32).min(crate::art::ART_DRAW_SIDE);
            self.draw_hero(f, cx, hero, t, side)?;
        }
        let grid_top = top + hero_h + hero_gap;
        let pitch = card_h + gap;
        let lines = (((bottom - grid_top) + gap) / pitch.max(1)).max(1) as usize;
        let first = self.shelf_scroll.view(self.shelf.len(), cols, lines) * cols;
        let last = self.shelf.len().min(first + lines * cols);
        let r = 10. * m.scale;
        for i in first..last {
            let n = i - first;
            let x = m.pad + (n % cols) as i32 * (card_w + gap);
            let y = grid_top + (n / cols) as i32 * pitch;
            let t = &self.shelf[i];
            let rect = Rect::new(x, y, card_w as u32, cover_h as u32);
            Self::poster(f, cx, t, rect, r, poster_side)?;
            if i == self.shelf_scroll.focus && self.focus == Focus::Body {
                ui::ring(f, cx, rect, r, 2.)?;
            }
            if cx.iptv_favorites.contains(&favorite_key(t)) {
                let s = m.px(18.);
                f.svg(
                    icons::STAR,
                    Rect::new(
                        rect.right() - s - m.px(6.),
                        y + m.px(6.),
                        s as u32,
                        s as u32,
                    ),
                    ui::STAR,
                )?;
            }
            ui::line(f, &t.title, ct, x, y + cover_h + m.px(4.), card_w)?;
        }
        Ok(())
    }

    /// A title's poster filling `rect`; a user item without one: its
    /// initials on a colour of its name.
    fn poster(
        f: &mut Frame,
        cx: &Cx,
        t: &Title,
        rect: Rect,
        radius: f32,
        side: u32,
    ) -> Result<(), String> {
        if t.poster.is_empty() {
            let mark: String = t
                .title
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            f.fill(rect, radius, tint(&t.title))?;
            let st = style(Face::Bold, cx.m.px(22.) as u16, white(0xFF));
            let lh = line_h(st.size);
            return f.text(
                &mark,
                st,
                Rect::new(
                    rect.x(),
                    rect.center().y() - lh as i32 / 2,
                    rect.width(),
                    lh,
                ),
                archr_ui::kit::Align::Center,
            );
        }
        ui::picture(f, cx, &t.poster, side, rect, radius, Icon::Svg(icons::FILM))
    }

    /// `.hero`: the poster under a shade from the left (#000000D9 to
    /// clear), the source in caps, the title, its facts.
    fn draw_hero(
        &self,
        f: &mut Frame,
        cx: &Cx,
        hero: Rect,
        t: &Title,
        side: u32,
    ) -> Result<(), String> {
        let m = cx.m;
        let r = 20. * m.scale;
        let rr = f.radius(hero, r);
        let got = if t.poster.is_empty() {
            None
        } else {
            f.art.get(&t.poster, side)
        };
        match got {
            Some(texture) => {
                let q = texture.query();
                let crop = ui::fill_crop(q.width, q.height, hero.width(), hero.height());
                f.shapes.cover(f.canvas, texture, hero, rr, 255, crop)?;
            }
            None => f.fill(hero, r, tint(&t.title))?,
        }
        f.shapes.shaded(
            f.canvas,
            hero,
            rr,
            &Gradient {
                from: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0xD9,
                },
                to: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0,
                },
                angle: 0.,
            },
            None,
        )?;
        let caps = caps_style(cx);
        let h1 = Style {
            face: Face::Bold,
            size: tpx(cx, 22.),
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(tpx(cx, 22.)) * 64.).round() as i16,
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let w = hero.width() as i32 * 62 / 100;
        let (x, gap) = (hero.x() + m.px(16.), m.px(4.));
        let total =
            line_h(caps.size) as i32 + line_h(h1.size) as i32 + line_h(sub.size) as i32 + 2 * gap;
        let mut y = hero.bottom() - m.px(14.) - total;
        let source = if t.url.is_some() {
            cx.i18n
                .format("player.vod.mine_source", &[("list", &t.collection)])
        } else {
            cx.t("player.vod.source")
        };
        y += ui::line(f, &source.to_uppercase(), caps, x, y, w)? + gap;
        y += ui::line(f, &t.title, h1, x, y, w)? + gap;
        ui::line(f, &self.facts(cx, t), sub, x, y, w)?;
        Ok(())
    }

    /// The genres (a film tile) or letters (the letter) with how many.
    fn draw_list(&mut self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let m = cx.m;
        let pitch = m.row2_h + m.row_gap;
        let lines = (((bottom - top) + m.row_gap) / pitch.max(1)).max(1) as usize;
        let first = self.rows_scroll.view(self.rows.len(), 1, lines);
        let last = self.rows.len().min(first + lines);
        let count_key = match self.kind {
            VodKind::Movies => "player.count.movies",
            VodKind::Series => "player.count.series",
        };
        let az = self.chip() == Chip::AZ;
        let mut y = top;
        for i in first..last {
            let (key, n) = &self.rows[i];
            let from = self.panel.iter().find(|r| r.key == *key);
            let name = match from {
                Some(r) => r.name.clone(),
                None if az => key.clone(),
                None => genre_name(cx, key),
            };
            let count = match from {
                Some(r) => r.from.clone(),
                None => cx
                    .i18n
                    .plural(count_key, *n as f64, &[("count", &n.to_string())]),
            };
            let mut row = Row::new(&name);
            row.sub = Some(&count);
            row.lead = if az {
                Lead::Logo(
                    Logo {
                        mark: key,
                        color: tint(key),
                        url: None,
                    },
                    30.,
                )
            } else {
                Lead::Tile(tint(key), Icon::Svg(icons::FILM))
            };
            row.trail = Trail::Chevron;
            row.focus = i == self.rows_scroll.focus && self.focus == Focus::Body;
            ui::row(
                f,
                cx,
                Rect::new(m.pad, y, (m.w as i32 - 2 * m.pad) as u32, m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        Ok(())
    }

    /// s12l: "Nada em Animes ainda", what the catalogue lacks, the folder
    /// for the user's lists, "Abrir Minhas listas".
    fn draw_empty(&self, f: &mut Frame, cx: &Cx, top: i32, bottom: i32) -> Result<(), String> {
        let chip = self.chip();
        let what = cx.t(chip.label_key());
        let what_text = cx.t(&format!("{}_text", chip.label_key()));
        let lines = [
            (
                cx.i18n
                    .format("player.iptv.vod_empty_hint", &[("what", &what_text)]),
                false,
            ),
            (USER_DIR.to_owned() + "/", true),
            (cx.t("player.iptv.vod_empty_hint2"), false),
        ];
        state_panel(
            f,
            cx,
            (top, bottom),
            &StatePanel {
                icon: icons::CLAPPERBOARD,
                tint: cx.theme.highlight_bg,
                icon_ref: 60.,
                title: &cx.i18n.format("player.iptv.vod_empty", &[("what", &what)]),
                lines: &lines,
                button: &cx.t("player.iptv.open_mine"),
            },
        )
    }

    /// s12e: the poster (170 wide, 2:3) with the title and "1936 · 13
    /// capítulos" beside the chapters (`.ep`); square: a 110 poster with
    /// its words in a row over the list.
    pub fn draw_series(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let square = m.class == Class::Square;
        let Some(s) = self.series.as_mut() else {
            return Ok(());
        };
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(cx, 18.),
            color: cx.theme.text,
            tracking: (-0.01 * f32::from(tpx(cx, 18.)) * 64.).round() as i16,
        };
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let n = s.episodes.len();
        let count = cx.i18n.plural(
            "player.count.chapters",
            n as f64,
            &[("count", &n.to_string())],
        );
        let sub = match s.title.year {
            Some(y) => format!("{y} · {count}"),
            None => count,
        };
        let pw = m.px(if square { 110. } else { 170. });
        let ph = pw * 3 / 2;
        let gap = m.px(16.);
        let side = ph as u32;
        let poster = Rect::new(m.pad, top, pw as u32, ph as u32);
        let r = 14. * m.scale;
        Self::poster(f, cx, &s.title, poster, r, side)?;
        let list = if square {
            let x = poster.right() + m.px(14.);
            let w = m.w as i32 - m.pad - x;
            let block = line_h(h2.size) as i32 + m.px(6.) + line_h(small.size) as i32;
            let y = top + (ph - block) / 2;
            ui::line(f, &s.title.title, h2, x, y, w)?;
            ui::line(f, &sub, small, x, y + line_h(h2.size) as i32 + m.px(6.), w)?;
            let lt = top + ph + gap;
            Rect::new(
                m.pad,
                lt,
                (m.w as i32 - 2 * m.pad) as u32,
                (bottom - lt).max(1) as u32,
            )
        } else {
            let y = poster.bottom() + m.px(6.);
            ui::line(f, &s.title.title, h2, m.pad, y, pw)?;
            ui::line(
                f,
                &sub,
                small,
                m.pad,
                y + line_h(h2.size) as i32 + m.px(6.),
                pw,
            )?;
            let x = poster.right() + gap;
            Rect::new(
                x,
                top,
                (m.w as i32 - m.pad - x) as u32,
                (bottom - top).max(1) as u32,
            )
        };
        let pitch = m.row2_h + m.row_gap;
        let lines = ((list.height() as i32 + m.row_gap) / pitch.max(1)).max(1) as usize;
        let first = s.scroll.view(n, 1, lines);
        let last = n.min(first + lines);
        let mut y = list.y();
        let thumb = s.title.poster.clone();
        for i in first..last {
            let e = &s.episodes[i];
            let chapter = cx
                .i18n
                .format("player.vod.chapter", &[("n", &e.n.to_string())]);
            let title = if e.title.is_empty() {
                chapter.clone()
            } else {
                e.title.clone()
            };
            let line2 = match e.runtime {
                Some(r) => format!("{chapter} · {}", runtime(cx, r)),
                None => chapter,
            };
            let mut row = Row::new(&title);
            row.sub = Some(&line2);
            row.lead = Lead::Thumb(&thumb, 64., 36.);
            row.cover_side = side;
            row.focus = i == s.scroll.focus;
            if s.watched.get(i).copied().unwrap_or(false) {
                row.trail = Trail::CircleCheck;
            }
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        Ok(())
    }
}

/// A genre's words (`player.vod.genre.<key>`).
pub fn genre_name(cx: &Cx, key: &str) -> String {
    cx.t(&format!("player.vod.genre.{key}"))
}

/// "2 h 28 min", "20 min".
pub fn runtime(cx: &Cx, secs: u32) -> String {
    let mins = (secs + 30) / 60;
    let (h, m) = (mins / 60, mins % 60);
    if h > 0 {
        cx.i18n.format(
            "player.vod.runtime_hm",
            &[("h", &h.to_string()), ("m", &m.to_string())],
        )
    } else {
        cx.i18n
            .format("player.vod.runtime_m", &[("m", &mins.to_string())])
    }
}
