//! Rádio Online (`online.js`, s11a-c; KPlayer's `radio.h`, F016, F080,
//! F085-F089): seven tabs of stations and the search, the station that
//! plays at the side (its logo, "AO VIVO", what it says it plays).
//!
//! The regional, Top, Pop, Rock and Notícias tabs come from the Radio
//! Browser directory ([`crate::radio::browser`]) on [`Jobs`] workers: the
//! copy kept on disk is shown at once (F090), then the fresh one; Y asks
//! the directory again whatever the copy's age. With the network down the
//! older copy stays and a toast says so; with nothing kept, an empty state
//! offers to try again. Minhas reads `/storage/roms/radios` (F085),
//! Favoritas the favourites (F086). The search (s11c, the eighth tab)
//! filters every list this screen holds (F087) on s07i's keyboard.
//!
//! A plays the focused station with its tab as the queue (`Kind::Radio`:
//! it plays on when the app closes), or pauses it when it is the one
//! playing; X marks it a favourite; L2/R2 step through the queue (the
//! daemon's Prev/Next). While the station connects or reconnects (F089)
//! the screen is S11b: a spinner, "Tentativa n de 3", and only START and
//! SELECT act (`controls.js`, `radioBusy`). A station whose stream turns
//! out to carry video is opened again as a live stream in the video
//! player (S09f, KPlayer's `radio.h:780`).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Trigger};
use crate::net::Jobs;
use crate::radio::{self, user, RadioTab, Station};
use crate::screens::ui::{self, Lead, Logo, Row, Scroll, Trail};
use crate::screens::{self, icons, Open};
use archr_player_proto::{Command, Item, Kind, Reconnect, MAX_QUEUE};
use archr_ui::keyboard::Mode;
use archr_ui::kit::{Face, Glyph, Keyboard, Rgba};
use sdl2::rect::Rect;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// What the tab bar shows: a list, or the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    List(RadioTab),
    Search,
}

/// The tabs in the mock-up's order (`RADIO_TABS`), the search last.
pub const TABS: [Tab; 8] = [
    Tab::List(RadioTab::Regional),
    Tab::List(RadioTab::Top),
    Tab::List(RadioTab::Pop),
    Tab::List(RadioTab::Rock),
    Tab::List(RadioTab::News),
    Tab::List(RadioTab::Mine),
    Tab::List(RadioTab::Favorites),
    Tab::Search,
];

/// `controls.js`, `radio` (the footer shows the mock-up's five).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.play"),
    (Hint::X, "player.hint.favorite"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L2R2, "player.hint.station"),
    (Hint::B, "player.hint.back"),
];
/// HINTS with A on the station that plays: A stops it there.
const PLAYING_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.stop"),
    (Hint::X, "player.hint.favorite"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L2R2, "player.hint.station"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `radioBusy`.
const BUSY_HINTS: &[(Hint, &str)] = &[
    (Hint::Start, "player.hint.pause"),
    (Hint::Select, "player.hint.options"),
];
/// Nothing to show and the directory did not answer.
const FAILED_HINTS: &[(Hint, &str)] = &[
    (Hint::Y, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `search`.
const SEARCH_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::R1, "player.hint.clear"),
    (Hint::B, "player.hint.back"),
];

/// How often the screen looks for its lists while they load.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// How often Minhas' folder (`roms/radios`) is looked at while the tab
/// shows: one stat from the loop's poll, never from a frame.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The spinner's step while a station connects.
pub(crate) const SPIN_EVERY: Duration = Duration::from_millis(110);
pub(crate) const SPIN_FRAMES: u32 = 8;
/// The side card (`.rd`, 200 wide; the logo 110).
const SIDE_W: f32 = 200.;
const SIDE_LOGO: f32 = 110.;

/// The player's data folder, where the mini-player reads its stations.
const PANEL_DIR: &str = "/storage/.config/arch-player";

/// The tiles' colours when a station has no logo (the mock-up's).
const TILES: [u32; 9] = [
    0x1F6FEB, 0x0F7B3F, 0xB22222, 0x004B87, 0x1D3557, 0xC77D00, 0x6A1B9A, 0x00695C, 0x263238,
];

/// The label of a tab: the regional one is the language's country
/// (F081, F159); the search has only its icon.
pub fn tab_label(cx: &Cx, tab: Tab) -> String {
    let key = match tab {
        Tab::List(RadioTab::Regional) => "player.radio.tab_regional",
        Tab::List(RadioTab::Top) => "player.radio.tab_top",
        Tab::List(RadioTab::Pop) => "player.radio.tab_pop",
        Tab::List(RadioTab::Rock) => "player.radio.tab_rock",
        Tab::List(RadioTab::News) => "player.radio.tab_news",
        Tab::List(RadioTab::Mine) => "player.radio.tab_mine",
        Tab::List(RadioTab::Favorites) => "player.radio.tab_favorites",
        Tab::Search => return String::new(),
    };
    cx.t(key)
}

/// The stations as the daemon's queue items: the URL, the name.
pub fn station_items(list: &[Station]) -> Vec<Item> {
    list.iter()
        .take(MAX_QUEUE)
        .map(|s| Item {
            path: s.url.clone(),
            title: Some(s.name.clone()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        })
        .collect()
}

/// Plays `list[index]` with `list` as the queue (`Kind::Radio`): sends the
/// `Load` and returns it; a toast when it did not reach the daemon.
pub fn play_station(cx: &mut Cx, list: &[Station], index: usize) -> Command {
    let items = station_items(list);
    let start = index.min(items.len().saturating_sub(1));
    let cmd = Command::Load {
        kind: Kind::Radio,
        items,
        start,
        at: None,
        lang: Some(cx.i18n.language().to_owned()),
        max_height: None,
        live: false,
    };
    if let Err(error) = cx.daemon.send(cmd.clone()) {
        log::warn!("Archer Player: radio: {error}");
        let key = if cx.daemon.connected() {
            "player.toast.play_failed"
        } else {
            "player.daemon.away"
        };
        cx.say(cx.t(key));
    }
    cmd
}

/// The letters a station without a logo shows: a word in capitals of two
/// to four letters ("USP", "MPB"; not FM or AM), else the initials of its
/// first two words ("Antena 1" A1, "BandNews FM" BN), else the first
/// three letters of its only word.
pub fn monogram(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let acronym = words.iter().find(|w| {
        let n = w.chars().count();
        (2..=4).contains(&n)
            && w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit())
            && w.chars().any(char::is_alphabetic)
            && !matches!(**w, "FM" | "AM")
    });
    if let Some(a) = acronym {
        return (*a).to_owned();
    }
    // "BandNews" counts as two words.
    let mut parts: Vec<String> = Vec::new();
    for w in &words {
        let mut part = String::new();
        let mut lower = false;
        for c in w.chars().filter(|c| c.is_alphanumeric()) {
            // A capital after a small letter starts a new word.
            if c.is_uppercase() && lower {
                parts.push(std::mem::take(&mut part));
            }
            lower = c.is_lowercase();
            part.push(c);
        }
        if !part.is_empty() {
            parts.push(part);
        }
    }
    let first = |s: &String| s.chars().next().into_iter().flat_map(char::to_uppercase);
    match parts.len() {
        0 => String::new(),
        1 => parts[0]
            .chars()
            .take(3)
            .flat_map(char::to_uppercase)
            .collect(),
        _ => parts.iter().take(2).flat_map(first).collect(),
    }
}

/// The tile colour of a station without a logo (one of the mock-up's,
/// the same for a name every time).
pub fn tint(name: &str) -> Rgba {
    let mut h: u32 = 0x811C_9DC5;
    for b in name.bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    let c = TILES[(h % TILES.len() as u32) as usize];
    Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 0xFF,
    }
}

/// A row's second line: the country and the first two tags ("Brazil ·
/// Pop, Mpb"; the mock-up's "São Paulo · Pop adulto").
pub fn subtitle(s: &Station) -> String {
    let tags: Vec<String> = s
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .take(2)
        .map(|t| {
            let mut c = t.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        })
        .collect();
    let tags = tags.join(", ");
    match (s.country.is_empty(), tags.is_empty()) {
        (false, false) => format!("{} · {tags}", s.country),
        (false, true) => s.country.clone(),
        (true, _) => tags,
    }
}

/// A row's value: "MP3 128k", the codec alone, or nothing (a user's
/// station says only "STREAM").
pub fn quality(s: &Station) -> Option<String> {
    let codec = s.codec.trim();
    let codec = (!codec.is_empty() && !codec.eq_ignore_ascii_case("stream")).then_some(codec);
    match (codec, s.bitrate) {
        (Some(c), b) if b > 0 => Some(format!("{c} {b}k")),
        (Some(c), _) => Some(c.to_owned()),
        (None, b) if b > 0 => Some(format!("{b}k")),
        (None, _) => None,
    }
}

/// What the side card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub name: String,
    /// What the station says it plays, "Conectando", or its tags.
    pub sub: String,
    /// The "AO VIVO" pill (a radio that plays).
    pub live: bool,
    /// The spinner (connecting or reconnecting).
    pub connecting: bool,
    /// "Tentativa n de 3" while reconnecting.
    pub attempt: Option<String>,
    pub mark: String,
    pub color: Rgba,
    pub logo: Option<String>,
}

/// A radio was loaded and has not given sound yet, or dropped and is
/// tried again: Some(the try, when reconnecting).
fn connecting(cx: &Cx) -> Option<Option<Reconnect>> {
    let s = cx.now_playing.as_ref()?;
    if s.kind != Some(Kind::Radio) || s.stopped || s.item.is_none() {
        return None;
    }
    if let Some(r) = s.reconnect {
        return Some(Some(r));
    }
    (s.playing && s.pos <= 0. && s.audio.is_none()).then_some(None)
}

/// The URL of the radio loaded (playing, paused or connecting).
fn radio_url(cx: &Cx) -> Option<&str> {
    let s = cx.now_playing.as_ref()?;
    if s.kind != Some(Kind::Radio) || s.stopped {
        return None;
    }
    s.item.as_ref().map(|i| i.path.as_str())
}

/// What a worker brings back.
enum Loaded {
    /// The copy kept on disk (F090).
    Cached(RadioTab, Vec<Station>),
    /// The directory's answer: the list and whether it is an older copy.
    Fetched(RadioTab, Result<(Vec<Station>, bool), String>),
    /// `/storage/roms/radios`.
    Mine(Vec<Station>),
    /// A play counted (F083).
    Clicked,
}

/// One list tab's stations.
#[derive(Default)]
struct TabList {
    stations: Vec<Station>,
    /// A fetch answered (the disk copy no longer replaces the list).
    fetched: bool,
    /// The last fetch gave nothing at all.
    failed: bool,
    /// Asked for in this screen's life.
    asked: bool,
}

fn index_of(tab: RadioTab) -> usize {
    RadioTab::ALL.iter().position(|t| *t == tab).unwrap_or(0)
}

pub struct RadioScreen {
    tab: Tab,
    /// The list tab the search was opened from (B goes back to it).
    back: RadioTab,
    /// What the screen shows: the tab's stations, or the search's results.
    list: Vec<Station>,
    lists: [TabList; 7],
    scroll: Scroll,
    /// The search's keyboard, its text the query.
    kb: Keyboard,
    in_results: bool,
    /// Columns of the search's results (2, or 1 when square).
    cols: usize,
    /// The regional country (F081, F159).
    cc: &'static str,
    jobs: Option<Jobs<Loaded>>,
    /// List jobs not answered yet (their keys).
    waiting: Vec<u64>,
    /// The radio connects (S11b).
    busy: bool,
    /// The station turned out to carry video: reloaded as a stream
    /// (items, start) by the next poll, which opens S09f.
    to_video: Option<(Vec<Item>, usize)>,
    /// The URL already moved to the video player (once).
    moved: Option<String>,
    /// The station that played at the last state: the focus follows only
    /// a change of station (L2/R2), not every update of the same one.
    followed: Option<String>,
    /// The station that is sounding now (loaded and not paused).
    sounding: Option<String>,
    spin_from: Instant,
    dirty: bool,
    /// What `radio-panel.json` was last written from (a hash): written
    /// again only when it would change.
    panel_key: Option<u64>,
    /// The mtime of Minhas' folder when it was last read.
    mine_mtime: Option<SystemTime>,
    /// When that folder is looked at next.
    mine_look: Instant,
}

impl RadioScreen {
    /// The tab of `cx.radio_tab`, or the search when `cx.pending` asks for
    /// it (`Open::Search`, with its query).
    pub fn new(cx: &mut Cx) -> Self {
        let search = match cx.pending.take() {
            Some(Open::Search { query, .. }) => Some(query),
            other => {
                cx.pending = other;
                None
            }
        };
        let mut s = RadioScreen {
            tab: Tab::List(cx.radio_tab),
            back: cx.radio_tab,
            list: Vec::new(),
            lists: Default::default(),
            scroll: Scroll::default(),
            kb: Keyboard::new(Mode::Search, String::new()),
            in_results: false,
            cols: if cx.m.class == Class::Square { 1 } else { 2 },
            cc: radio::region_code(cx.i18n.language()),
            jobs: None,
            waiting: Vec::new(),
            busy: connecting(cx).is_some(),
            to_video: None,
            moved: None,
            followed: None,
            sounding: None,
            spin_from: Instant::now(),
            dirty: true,
            panel_key: None,
            mine_mtime: None,
            mine_look: Instant::now() + LOOK_EVERY,
        };
        // Every directory tab's kept copy and the user's stations: the
        // search finds them, a tab shows them at once.
        for tab in RadioTab::ALL {
            if radio::tab_path(tab, s.cc).is_some() && tab != cx.radio_tab {
                s.spawn_cached(cx, tab);
            }
        }
        if cx.radio_tab != RadioTab::Mine {
            s.spawn_mine(cx);
        }
        // "Atualizar estações" from Options opened elsewhere (the home)
        // opens the radio asking the directory again.
        let refresh = std::mem::take(&mut cx.radio_reload);
        s.load(cx, cx.radio_tab, refresh);
        if let Some(query) = search {
            s.tab = Tab::Search;
            s.kb = Keyboard::new(Mode::Search, query);
        }
        s.refresh_list(cx);
        s
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The stations shown (the search's results on the search tab).
    pub fn list(&self) -> &[Station] {
        &self.list
    }

    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    pub fn query(&self) -> &str {
        self.kb.text()
    }

    /// The list tab shown has nothing and the directory did not answer:
    /// the empty state offers to try again (Y).
    pub fn failed(&self) -> bool {
        match self.tab {
            Tab::List(t) => self.list.is_empty() && self.lists[index_of(t)].failed,
            Tab::Search => false,
        }
    }

    fn jobs(&mut self) -> &Jobs<Loaded> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    fn spawn_list(&mut self, key: u64, f: impl FnOnce() -> Loaded + Send + 'static) {
        if self.jobs().spawn(key, f) {
            self.waiting.push(key);
        }
    }

    fn spawn_cached(&mut self, cx: &Cx, tab: RadioTab) {
        let net = Arc::clone(&cx.net);
        let cc = self.cc;
        let key = index_of(tab) as u64 * 4;
        self.spawn_list(key, move || {
            Loaded::Cached(tab, radio::cached_tab(&net, tab, cc).unwrap_or_default())
        });
    }

    fn spawn_mine(&mut self, cx: &Cx) {
        let dir = cx.at(user::DIR);
        // Taken before the read: a file added meanwhile moves it again.
        self.mine_mtime = folder_mtime(&dir);
        self.mine_look = Instant::now() + LOOK_EVERY;
        self.spawn_list(MINE_KEY, move || Loaded::Mine(user::load_dir(&dir)));
    }

    /// Asks for `tab`'s list: the directory (`refresh`: whatever the
    /// copy's age), the user's folder, or the favourites at once.
    fn load(&mut self, cx: &Cx, tab: RadioTab, refresh: bool) {
        let i = index_of(tab);
        self.lists[i].asked = true;
        match tab {
            RadioTab::Favorites => {}
            RadioTab::Mine => self.spawn_mine(cx),
            _ => {
                if !refresh && !self.lists[i].fetched {
                    // The kept copy first (F090), the fresh one after it.
                    self.spawn_cached(cx, tab);
                }
                let net = Arc::clone(&cx.net);
                let cc = self.cc;
                let cancel = self.jobs().token();
                self.spawn_list(i as u64 * 4 + 1, move || {
                    Loaded::Fetched(tab, radio::fetch_tab(&net, tab, cc, refresh, &cancel))
                });
            }
        }
        self.dirty = true;
    }

    /// The tab shown and the search's results, from what is held.
    fn refresh_list(&mut self, cx: &Cx) {
        self.list = match self.tab {
            Tab::List(RadioTab::Favorites) => cx.radio_favorites.stations(),
            Tab::List(t) => self.lists[index_of(t)].stations.clone(),
            Tab::Search => {
                let query = self.kb.text().trim();
                if query.is_empty() {
                    Vec::new()
                } else {
                    let mut out: Vec<Station> = Vec::new();
                    for tab in RadioTab::ALL {
                        let from = match tab {
                            RadioTab::Favorites => cx.radio_favorites.stations(),
                            t => self.lists[index_of(t)].stations.clone(),
                        };
                        for s in from {
                            if radio::matches(&s, query) && !out.iter().any(|o| o.url == s.url) {
                                out.push(s);
                            }
                        }
                    }
                    out
                }
            }
        };
        self.scroll.clamp(self.list.len());
        if self.list.is_empty() {
            self.in_results = false;
        }
        self.dirty = true;
    }

    /// Shows `tab` (L1/R1, Left/Right, Options › Rádio's Categoria).
    fn set_tab(&mut self, cx: &mut Cx, tab: Tab) {
        if let Tab::List(t) = self.tab {
            self.back = t;
        }
        self.tab = tab;
        self.scroll = Scroll::default();
        self.in_results = false;
        match tab {
            Tab::Search => self.kb = Keyboard::new(Mode::Search, String::new()),
            Tab::List(t) => {
                cx.radio_tab = t;
                self.back = t;
                if !self.lists[index_of(t)].asked {
                    self.load(cx, t, false);
                }
            }
        }
        self.refresh_list(cx);
        // The station that plays, when it is in the tab.
        if let (Tab::List(_), Some(url)) = (tab, radio_url(cx)) {
            if let Some(at) = self.list.iter().position(|s| s.url == url) {
                self.scroll.focus = at;
            }
        }
    }

    fn step_tab(&mut self, cx: &mut Cx, step: i32) {
        let at = TABS.iter().position(|t| *t == self.tab).unwrap_or(0) as i32;
        let to = TABS[(at + step).rem_euclid(TABS.len() as i32) as usize];
        self.set_tab(cx, to);
    }

    /// Y: the tab again, from the network.
    /// Minhas shows and its folder changed since it was read (a list
    /// copied in): read it again. Once every [`LOOK_EVERY`].
    fn look_mine(&mut self, cx: &Cx) {
        let now = Instant::now();
        if self.tab != Tab::List(RadioTab::Mine)
            || now < self.mine_look
            || self.waiting.contains(&MINE_KEY)
        {
            return;
        }
        self.mine_look = now + LOOK_EVERY;
        if folder_mtime(&cx.at(user::DIR)) != self.mine_mtime {
            self.spawn_mine(cx);
        }
    }

    fn reload(&mut self, cx: &mut Cx) {
        match self.tab {
            Tab::List(RadioTab::Favorites) => self.refresh_list(cx),
            Tab::List(t) => self.load(cx, t, true),
            Tab::Search => {}
        }
    }

    /// A on the focused station: pause it when it plays, else play it
    /// with the list as the queue (and count the play, F083).
    fn activate(&mut self, cx: &mut Cx) {
        let Some(station) = self.list.get(self.scroll.focus).cloned() else {
            return;
        };
        if radio_url(cx) == Some(station.url.as_str()) {
            screens::command(cx, Command::Toggle);
            return;
        }
        play_station(cx, &self.list, self.scroll.focus);
        if let Some(uuid) = station.uuid {
            let net = Arc::clone(&cx.net);
            self.jobs().spawn(1000, move || {
                radio::click(&net, &uuid);
                Loaded::Clicked
            });
        }
    }

    /// X: the focused station in or out of the favourites (F086).
    fn favorite(&mut self, cx: &mut Cx) {
        let Some(station) = self.list.get(self.scroll.focus).cloned() else {
            return;
        };
        let key = match cx.radio_favorites.toggle(&station) {
            radio::favorites::Toggle::Added => "player.toast.favorite_added",
            radio::favorites::Toggle::Removed => "player.toast.favorite_removed",
            radio::favorites::Toggle::Full => "player.toast.favorites_full",
        };
        save_favorites(cx);
        cx.say(cx.t(key));
        if self.tab == Tab::List(RadioTab::Favorites) {
            self.refresh_list(cx);
        }
        self.write_panel(cx);
    }

    /// The mini-player's Radio panel (s24b): the favourites, Minhas, the
    /// regional tab and the other directory tabs this screen holds
    /// (`radio::write_panel`), when that changed since the last write.
    fn write_panel(&mut self, cx: &Cx) {
        use std::hash::{Hash, Hasher};
        let favorites = cx.radio_favorites.stations();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for s in favorites
            .iter()
            .chain(self.lists.iter().flat_map(|l| &l.stations))
        {
            (&s.name, &s.url, &s.tags, &s.country).hash(&mut h);
        }
        self.lists
            .iter()
            .for_each(|l| l.stations.len().hash(&mut h));
        let key = h.finish();
        if self.panel_key == Some(key) {
            return;
        }
        self.panel_key = Some(key);
        let all: Vec<Station> = RadioTab::ALL
            .into_iter()
            .filter(|t| !matches!(t, RadioTab::Mine | RadioTab::Favorites))
            .flat_map(|t| self.lists[index_of(t)].stations.iter().cloned())
            .collect();
        let dir = cx.at(PANEL_DIR);
        if let Err(e) = radio::write_panel(
            &dir,
            &all,
            &cx.radio_favorites,
            &self.lists[index_of(RadioTab::Mine)].stations,
            &self.lists[index_of(RadioTab::Regional)].stations,
        ) {
            log::warn!(
                "Archer Player: {}: {e}",
                dir.join(radio::PANEL_FILE).display()
            );
        }
    }

    /// The station of `url` among the lists held.
    fn find(&self, cx: &Cx, url: &str) -> Option<Station> {
        self.list
            .iter()
            .chain(self.lists.iter().flat_map(|l| l.stations.iter()))
            .find(|s| s.url == url)
            .cloned()
            .or_else(|| {
                cx.radio_favorites
                    .stations()
                    .into_iter()
                    .find(|s| s.url == url)
            })
    }

    /// The side card: the radio loaded, else the focused station.
    pub fn side(&self, cx: &Cx) -> Side {
        let loaded = cx
            .now_playing
            .as_ref()
            .filter(|s| s.kind == Some(Kind::Radio) && !s.stopped)
            .and_then(|s| Some((s, s.item.as_ref()?)));
        if let Some((snap, item)) = loaded {
            let known = self.find(cx, &item.path);
            let name = item
                .title
                .clone()
                .or_else(|| known.as_ref().map(|k| k.name.clone()))
                .unwrap_or_else(|| item.path.clone());
            let busy = connecting(cx);
            let sub = if busy.is_some() {
                cx.t("player.radio.connecting")
            } else {
                snap.stream_title
                    .clone()
                    .filter(|t| !t.is_empty())
                    .or_else(|| known.as_ref().map(subtitle).filter(|t| !t.is_empty()))
                    .unwrap_or_else(|| cx.t("player.home.radio"))
            };
            let attempt = busy.flatten().map(|r| {
                cx.i18n.format(
                    "player.radio.attempt",
                    &[("n", &r.attempt.to_string()), ("of", &r.of.to_string())],
                )
            });
            return Side {
                mark: monogram(&name),
                color: tint(&name),
                logo: known.and_then(|k| k.favicon),
                live: busy.is_none() && snap.playing,
                connecting: busy.is_some(),
                attempt,
                sub,
                name,
            };
        }
        let focused = self.list.get(self.scroll.focus);
        let name = focused.map(|s| s.name.clone()).unwrap_or_default();
        Side {
            mark: monogram(&name),
            color: tint(&name),
            logo: focused.and_then(|s| s.favicon.clone()),
            live: false,
            connecting: false,
            attempt: None,
            sub: focused.map(subtitle).unwrap_or_default(),
            name,
        }
    }

    fn take_results(&mut self, cx: &mut Cx) {
        let Some(jobs) = &self.jobs else {
            return;
        };
        // Idle first: every result is then in the channel (a job that
        // panicked sends none, and is no longer waited for).
        let idle = jobs.idle();
        let results = jobs.poll();
        let mut changed = false;
        for (key, loaded) in results {
            self.waiting.retain(|k| *k != key);
            changed = true;
            match loaded {
                Loaded::Cached(tab, stations) => {
                    let l = &mut self.lists[index_of(tab)];
                    if !l.fetched && !stations.is_empty() {
                        l.stations = stations;
                    }
                }
                Loaded::Fetched(tab, result) => {
                    let shown = self.tab == Tab::List(tab);
                    let l = &mut self.lists[index_of(tab)];
                    l.fetched = true;
                    match result {
                        Ok((stations, stale)) => {
                            l.stations = stations;
                            l.failed = false;
                            if stale && shown {
                                cx.say(cx.t("player.radio.cached"));
                            }
                        }
                        Err(e) => {
                            log::info!("Archer Player: radio {tab:?}: {e}");
                            l.failed = l.stations.is_empty();
                            if !l.failed && shown {
                                cx.say(cx.t("player.radio.cached"));
                            }
                        }
                    }
                }
                Loaded::Mine(stations) => {
                    let l = &mut self.lists[index_of(RadioTab::Mine)];
                    l.stations = stations;
                    l.fetched = true;
                }
                Loaded::Clicked => {}
            }
        }
        if idle {
            self.waiting.clear();
        }
        if changed {
            self.write_panel(cx);
            let (focus, was_empty) = (self.scroll.focus, self.list.is_empty());
            self.refresh_list(cx);
            self.scroll.focus = focus.min(self.list.len().saturating_sub(1));
            // A list that just came: the station that plays, when in it.
            if let (true, Tab::List(_), Some(url)) = (was_empty, self.tab, radio_url(cx)) {
                if let Some(at) = self.list.iter().position(|s| s.url == url) {
                    self.scroll.focus = at;
                }
            }
        }
    }

    fn input_search(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::L => {
                self.step_tab(cx, -1);
                return Nav::Stay;
            }
            Button::R => {
                self.kb = Keyboard::new(Mode::Search, String::new());
                self.refresh_list(cx);
                return Nav::Stay;
            }
            Button::X => {
                self.key(Button::Y, cx);
                return Nav::Stay;
            }
            Button::B if self.in_results => {
                self.in_results = false;
                return Nav::Stay;
            }
            Button::B => {
                let back = self.back;
                self.set_tab(cx, Tab::List(back));
                return Nav::Stay;
            }
            Button::Select => return screens::open(ScreenId::S10e),
            _ => {}
        }
        if self.in_results {
            let (len, cols) = (self.list.len(), self.cols.max(1));
            let focus = &mut self.scroll.focus;
            match b {
                Button::Up if *focus >= cols => *focus -= cols,
                Button::Down => {
                    if *focus + cols < len {
                        *focus += cols;
                    } else if (*focus / cols + 1) * cols < len {
                        *focus = len - 1;
                    } else {
                        self.in_results = false;
                    }
                }
                Button::Left if !focus.is_multiple_of(cols) => *focus -= 1,
                Button::Right if *focus % cols + 1 < cols && *focus + 1 < len => *focus += 1,
                Button::A => self.activate(cx),
                Button::Start => screens::command(cx, Command::Toggle),
                _ => {}
            }
            return Nav::Stay;
        }
        if b == Button::Up && self.kb.selected().0 == 0 && !self.list.is_empty() {
            self.in_results = true;
            self.scroll.clamp(self.list.len());
            return Nav::Stay;
        }
        self.key(b, cx);
        Nav::Stay
    }

    /// A button for the keyboard; the results follow the text.
    fn key(&mut self, b: Button, cx: &Cx) {
        let typed = self.kb.text().to_owned();
        let submitted = self.kb.handle(b).is_some();
        if self.kb.text() != typed {
            self.scroll = Scroll::default();
            self.refresh_list(cx);
        }
        if submitted && !self.list.is_empty() {
            self.in_results = true;
        }
    }

    fn spin_frame(&self) -> u32 {
        (self.spin_from.elapsed().as_millis() / SPIN_EVERY.as_millis()) as u32 % SPIN_FRAMES
    }

    fn draw_list_view(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.title.radio"),
        )?;
        let tabs: Vec<chrome::Tab> = TABS
            .iter()
            .map(|t| match t {
                Tab::Search => chrome::Tab::Icon(Glyph::Search),
                t => chrome::Tab::Text(tab_label(cx, *t)),
            })
            .collect();
        let active = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        let top = chrome::tabs(f, cx, &tabs, active)?;
        let bottom = m.h as i32 - m.foot_h;
        chrome::footer_with(f, cx, self.hints(), false)?;
        let playing = radio_url(cx).map(str::to_owned);
        if self.list.is_empty() && playing.is_none() {
            return self.draw_empty(f, cx, (top, bottom));
        }
        // `.rd`: the list | the card (200, gap 16); square: the card above.
        let square = m.class == Class::Square;
        let gap = m.px(16.);
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let logo = m.px(SIDE_LOGO);
        let (list, card) = if square {
            let card_h = logo + 2 * m.px(14.);
            let list_top = top + card_h + gap;
            (
                Rect::new(
                    left,
                    list_top,
                    (right - left) as u32,
                    (bottom - list_top).max(1) as u32,
                ),
                Rect::new(left, top, (right - left) as u32, card_h as u32),
            )
        } else {
            let side = m.px(SIDE_W);
            let list_w = right - left - gap - side;
            (
                Rect::new(
                    left,
                    top,
                    list_w.max(1) as u32,
                    (bottom - top).max(1) as u32,
                ),
                Rect::new(
                    left + list_w + gap,
                    top,
                    side as u32,
                    (bottom - top - m.px(4.)).max(1) as u32,
                ),
            )
        };
        if self.list.is_empty() {
            self.draw_empty_in(f, cx, list)?;
        } else {
            self.draw_rows(f, cx, list, playing.as_deref())?;
        }
        self.draw_card(f, cx, card, square)
    }

    fn draw_rows(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        list: Rect,
        playing: Option<&str>,
    ) -> Result<(), String> {
        let m = cx.m;
        let pitch = m.row2_h + m.row_gap;
        let lines = ((list.height() as i32 + m.px(8.) + m.row_gap) / pitch.max(1)).max(1) as usize;
        let first = self.scroll.view(self.list.len(), 1, lines);
        let last = self.list.len().min(first + lines);
        let mut y = list.y();
        for i in first..last {
            let s = &self.list[i];
            let sub = subtitle(s);
            let value = quality(s);
            let mark = monogram(&s.name);
            let mut row = Row::new(&s.name);
            row.sub = (!sub.is_empty()).then_some(sub.as_str());
            row.value = value.as_deref();
            row.lead = Lead::Logo(
                Logo {
                    mark: &mark,
                    color: tint(&s.name),
                    url: s.favicon.as_deref(),
                },
                40.,
            );
            row.focus = i == self.scroll.focus;
            // A station still connecting is not lit (s11b).
            row.playing = !self.busy && playing == Some(s.url.as_str());
            if cx.radio_favorites.contains(&s.url) {
                row.trail = Trail::Heart;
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

    /// The empty state of the list: loading, failed (try again), the
    /// user's folder or the favourites with nothing in them.
    fn draw_empty(&self, f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
        let (title, hint) = self.empty_texts();
        let hint = hint.map(|k| cx.t(k));
        ui::empty(f, cx, area, &cx.t(title), hint.as_deref())
    }

    /// The empty state inside the list's column, beside the side card: it
    /// wraps there and never runs under the card (Minhas on .14).
    fn draw_empty_in(&self, f: &mut Frame, cx: &Cx, list: Rect) -> Result<(), String> {
        let (title, hint) = self.empty_texts();
        let hint = hint.map(|k| cx.t(k));
        crate::screens::empty::draw_in(f, cx, list, &cx.t(title), hint.as_deref())
    }

    fn empty_texts(&self) -> (&'static str, Option<&'static str>) {
        match self.tab {
            _ if self.failed() => ("player.radio.failed", Some("player.radio.failed_hint")),
            Tab::List(RadioTab::Mine) if !self.loading() => {
                ("player.radio.mine_empty", Some("player.radio.mine_hint"))
            }
            Tab::List(RadioTab::Favorites) => (
                "player.radio.favorites_empty",
                Some("player.radio.favorites_hint"),
            ),
            _ if self.loading() => ("player.radio.loading", None),
            _ => ("player.radio.none", None),
        }
    }

    /// `.np2`: the logo, then "AO VIVO", the name and what plays (or the
    /// spinner, "Conectando" and the try), the bars.
    fn draw_card(&self, f: &mut Frame, cx: &Cx, card: Rect, square: bool) -> Result<(), String> {
        let m = cx.m;
        let side = self.side(cx);
        if side.name.is_empty() {
            return Ok(());
        }
        f.panel(card, 22. * m.scale, chrome::glass(cx))?;
        let pad = m.px(14.);
        let gap = m.px(8.);
        let logo_px = m.px(SIDE_LOGO);
        let h2 = style(Face::Semibold, m.px(18.) as u16, cx.theme.text);
        let sub_st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let (h2_h, sub_h) = (line_h(h2.size) as i32, line_h(sub_st.size) as i32);
        let pill_h = m.px(22.);
        let spin = m.px(28.);
        let bars_h = m.px(14.);
        let logo_def = Logo {
            mark: &side.mark,
            color: side.color,
            url: side.logo.as_deref(),
        };
        let mark_font = m.px(34.) as u16;
        let pill_text = if side.connecting {
            side.attempt.clone()
        } else if side.live {
            Some(cx.t("player.video.live"))
        } else {
            None
        };
        if square {
            // A row: the logo, the texts, the bars.
            let lx = card.x() + pad;
            let mid = card.y() + card.height() as i32 / 2;
            ui::logo(
                f,
                cx,
                Rect::new(lx, mid - logo_px / 2, logo_px as u32, logo_px as u32),
                &logo_def,
                mark_font,
            )?;
            // `.sq .np2`: a row, gap 16, everything centred on the logo.
            let row_gap = m.px(16.);
            let mut x = lx + logo_px + row_gap;
            let end = card.right() - pad;
            let name_w = f.measure(&side.name, h2) as i32;
            let sub_w = f.measure(&side.sub, sub_st) as i32;
            if side.connecting {
                // The spinner, the texts, the try.
                self.spinner(f, cx, ui::square(x + spin / 2, mid, spin))?;
                x += spin + row_gap;
                let pill_w = pill_text
                    .as_ref()
                    .map_or(0, |t| pill_width(f, cx, t, false));
                let room = (end - x - if pill_w > 0 { pill_w + row_gap } else { 0 }).max(1);
                let w = name_w.max(sub_w).min(room);
                let top = mid - (h2_h + m.px(2.) + sub_h) / 2;
                ui::line(f, &side.name, h2, x, top, w)?;
                ui::line(f, &side.sub, sub_st, x, top + h2_h + m.px(2.), w)?;
                if let Some(t) = &pill_text {
                    pill(f, cx, t, false, x + w + row_gap, mid)?;
                }
                return Ok(());
            }
            // The column (the pill centred over it, the name 4 below), the
            // bars after it.
            let bars = bars_w(cx, 5);
            let room = (end - x - if side.live { bars + row_gap } else { 0 }).max(1);
            let pill_w = pill_text
                .as_ref()
                .map_or(0, |t| pill_width(f, cx, t, side.live));
            let w = name_w.max(sub_w).max(pill_w).min(room);
            let mut total = h2_h + m.px(2.) + sub_h;
            if pill_text.is_some() {
                total += pill_h + m.px(4.) + m.px(3.);
            }
            let mut y = mid - total / 2;
            if let Some(t) = &pill_text {
                pill(f, cx, t, side.live, x + (w - pill_w) / 2, y + pill_h / 2)?;
                y += pill_h + m.px(4.) + m.px(3.);
            }
            ui::line(f, &side.name, h2, x, y, w)?;
            y += h2_h + m.px(2.);
            ui::line(f, &side.sub, sub_st, x, y, w)?;
            if side.live {
                ui_bars(f, cx, x + w + row_gap + bars, mid, 5)?;
            }
            return Ok(());
        }
        // A column, centred.
        let mut total = logo_px + gap + h2_h + m.px(2.) + sub_h;
        if side.connecting {
            total += spin + gap + gap + pill_h;
        } else {
            if pill_text.is_some() {
                total += pill_h + m.px(4.) + m.px(3.);
            }
            if side.live {
                total += gap + bars_h;
            }
        }
        let cx0 = card.x() + card.width() as i32 / 2;
        let mut y = card.y() + (card.height() as i32 - total) / 2;
        ui::logo(
            f,
            cx,
            Rect::new(cx0 - logo_px / 2, y, logo_px as u32, logo_px as u32),
            &logo_def,
            mark_font,
        )?;
        y += logo_px + gap;
        if side.connecting {
            self.spinner(f, cx, ui::square(cx0, y + spin / 2, spin))?;
            y += spin + gap;
        } else if let Some(t) = &pill_text {
            pill_centered(f, cx, t, side.live, cx0, y + pill_h / 2)?;
            y += pill_h + m.px(4.) + m.px(3.);
        }
        ui::line_centered(
            f,
            &side.name,
            h2,
            card.x() + m.px(6.),
            y,
            card.width() as i32 - 2 * m.px(6.),
        )?;
        y += h2_h + m.px(2.);
        ui::line_centered(
            f,
            &side.sub,
            sub_st,
            card.x() + m.px(6.),
            y,
            card.width() as i32 - 2 * m.px(6.),
        )?;
        y += sub_h + gap;
        if side.connecting {
            if let Some(t) = &pill_text {
                pill_centered(f, cx, t, false, cx0, y + pill_h / 2)?;
            }
        } else if side.live {
            let w = bars_w(cx, 5);
            ui_bars(f, cx, cx0 + w / 2, y + bars_h / 2, 5)?;
        }
        Ok(())
    }

    /// `.spin`: a ring of 3 with its top quarter in the accent, turning.
    fn spinner(&self, f: &mut Frame, cx: &Cx, rect: Rect) -> Result<(), String> {
        f.svg(SPIN_RING, rect, white(0x2E))?;
        let arc = spin_arc(self.spin_frame());
        f.svg(&arc, rect, cx.theme.highlight_bg)
    }

    fn draw_search(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        self.cols = if m.class == Class::Square { 1 } else { 2 };
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.title.radio")),
            &cx.t("player.title.search"),
        )?;
        chrome::footer(f, cx, SEARCH_HINTS)?;
        let top = m.top_h;
        let bottom = m.h as i32 - m.foot_h;
        let width = m.w as i32 - 2 * m.pad;
        let field_bottom = crate::screens::search::field(f, cx, self.kb.text(), top)?;
        let kb_top = crate::screens::search::keyboard(
            f,
            cx,
            &self.kb,
            bottom,
            &cx.t("player.title.search"),
        )?;
        let res_top = field_bottom + m.px(8.);
        let res_bottom = kb_top - m.px(8.);
        if self.list.is_empty() {
            let key = if self.kb.text().trim().is_empty() {
                "player.radio.search_hint"
            } else {
                "player.search.none"
            };
            let hint = cx.t(key);
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            ui::line_centered(f, &hint, st, m.pad, (res_top + res_bottom - h) / 2, width)?;
        } else {
            let cols = self.cols;
            let (gap_y, gap_x) = (m.px(6.), m.px(10.));
            let cell_w = (width - gap_x * (cols as i32 - 1)) / cols as i32;
            let pitch = m.row2_h + gap_y;
            let lines = (((res_bottom - res_top + gap_y) / pitch).max(1)) as usize;
            let first = self.scroll.view(self.list.len(), cols, lines) * cols;
            let last = self.list.len().min(first + lines * cols);
            let playing = radio_url(cx);
            for (n, s) in self.list[first..last].iter().enumerate() {
                let col = (n % cols) as i32;
                let line = (n / cols) as i32;
                let sub = subtitle(s);
                let mark = monogram(&s.name);
                let mut row = Row::new(&s.name);
                row.sub = (!sub.is_empty()).then_some(sub.as_str());
                row.lead = Lead::Logo(
                    Logo {
                        mark: &mark,
                        color: tint(&s.name),
                        url: s.favicon.as_deref(),
                    },
                    36.,
                );
                row.fill = Some(white(0x0D));
                row.focus = self.in_results && first + n == self.scroll.focus;
                row.playing = playing == Some(s.url.as_str());
                let rect = Rect::new(
                    m.pad + col * (cell_w + gap_x),
                    res_top + line * pitch,
                    cell_w as u32,
                    m.row2_h as u32,
                );
                ui::row(f, cx, rect, &row)?;
            }
        }
        Ok(())
    }
}

/// `.spin`'s ring (28, border 3).
pub(crate) const SPIN_RING: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"28\" height=\"28\" viewBox=\"0 0 28 28\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\"><circle cx=\"14\" cy=\"14\" r=\"12.5\"/></svg>";

/// The spinner's lit quarter, turned `frame` eighths of a turn.
pub(crate) fn spin_arc(frame: u32) -> String {
    let turn = std::f32::consts::TAU / SPIN_FRAMES as f32 * frame as f32;
    let at = |deg: f32| {
        let a = deg.to_radians() + turn;
        (14. + 12.5 * a.cos(), 14. + 12.5 * a.sin())
    };
    let ((x0, y0), (x1, y1)) = (at(-135.), at(-45.));
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"28\" height=\"28\" viewBox=\"0 0 28 28\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\"><path d=\"M{x0:.2} {y0:.2} A12.5 12.5 0 0 1 {x1:.2} {y1:.2}\"/></svg>"
    )
}

/// The width of `n` bars (`.eq`).
fn bars_w(cx: &Cx, n: i32) -> i32 {
    cx.m.px(3.) * n + cx.m.px(2.) * (n - 1)
}

/// `n` bars ending at `right`, centred on `mid`.
fn ui_bars(f: &mut Frame, cx: &Cx, right: i32, mid: i32, n: usize) -> Result<(), String> {
    ui::bars(f, cx, right, mid, n).map(|_| ())
}

/// `.pill` (`.live`: red with its dot), its left at `x`, centred on `mid`.
pub(crate) fn pill(
    f: &mut Frame,
    cx: &Cx,
    text: &str,
    live: bool,
    x: i32,
    mid: i32,
) -> Result<(), String> {
    let m = cx.m;
    let ph = m.px(22.);
    let ink = if live { white(0xFF) } else { cx.theme.text };
    let st = style(Face::Semibold, m.px(14.) as u16, ink);
    let dot = if live { m.px(8.) + m.px(5.) } else { 0 };
    let pw = 2 * m.px(8.) + dot + f.measure(text, st) as i32;
    let fill = if live { DANGER } else { white(0x1F) };
    f.fill(
        Rect::new(x, mid - ph / 2, pw as u32, ph as u32),
        ph as f32 / 2.,
        fill,
    )?;
    let mut tx = x + m.px(8.);
    if live {
        let d = m.px(8.);
        f.svg(
            icons::DOT,
            Rect::new(tx, mid - d / 2, d as u32, d as u32),
            white(0xFF),
        )?;
        tx += dot;
    }
    chrome::label(f, text, st, tx, mid)?;
    Ok(())
}

/// The width of a `.pill` of `text`.
pub(crate) fn pill_width(f: &mut Frame, cx: &Cx, text: &str, live: bool) -> i32 {
    let m = cx.m;
    let st = style(Face::Semibold, m.px(14.) as u16, cx.theme.text);
    let dot = if live { m.px(8.) + m.px(5.) } else { 0 };
    2 * m.px(8.) + dot + f.measure(text, st) as i32
}

fn pill_centered(
    f: &mut Frame,
    cx: &Cx,
    text: &str,
    live: bool,
    center: i32,
    mid: i32,
) -> Result<(), String> {
    let pw = pill_width(f, cx, text, live);
    pill(f, cx, text, live, center - pw / 2, mid)
}

/// `--danger`: the "AO VIVO" pill.
pub(crate) const DANGER: Rgba = Rgba {
    r: 0xFF,
    g: 0x45,
    b: 0x3A,
    a: 0xFF,
};

/// Writes the favourites (after X, or Options › Rádio).
pub fn save_favorites(cx: &Cx) {
    let file = cx.at(radio::favorites::PATH);
    if let Err(e) = cx.radio_favorites.save(&file) {
        log::warn!("Archer Player: {}: {e}", file.display());
    }
}

impl Screen for RadioScreen {
    fn id(&self) -> ScreenId {
        match self.tab {
            Tab::Search => ScreenId::S11c,
            Tab::List(_) if self.busy => ScreenId::S11b,
            Tab::List(_) => ScreenId::S11a,
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if self.tab == Tab::Search {
            return self.input_search(b, cx);
        }
        if self.busy {
            // `radioBusy`: only START and SELECT.
            return match b {
                Button::Start => {
                    screens::command(cx, Command::Toggle);
                    Nav::Stay
                }
                Button::Select => screens::open(ScreenId::S10e),
                _ => Nav::Stay,
            };
        }
        let len = self.list.len();
        match b {
            Button::Up => {
                self.scroll.step(len, -1);
            }
            Button::Down => {
                self.scroll.step(len, 1);
            }
            Button::L | Button::Left => self.step_tab(cx, -1),
            Button::R | Button::Right => self.step_tab(cx, 1),
            Button::A => self.activate(cx),
            Button::X => self.favorite(cx),
            Button::Y => self.reload(cx),
            Button::B => return Nav::Pop,
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10e),
        }
        Nav::Stay
    }

    fn trigger(&mut self, t: Trigger, cx: &mut Cx) -> Nav {
        if self.busy || radio_url(cx).is_none() {
            return Nav::Stay;
        }
        let cmd = match t {
            Trigger::L2 => Command::Prev,
            Trigger::R2 => Command::Next,
        };
        screens::command(cx, cmd);
        self.dirty = true;
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        match self.tab {
            Tab::Search => self.draw_search(f, cx)?,
            Tab::List(_) => self.draw_list_view(f, cx)?,
        }
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.tab {
            Tab::Search => SEARCH_HINTS,
            Tab::List(_) if self.busy => BUSY_HINTS,
            Tab::List(_) if self.failed() => FAILED_HINTS,
            Tab::List(_)
                if self.sounding.is_some()
                    && self.list.get(self.scroll.focus).map(|s| s.url.as_str())
                        == self.sounding.as_deref() =>
            {
                PLAYING_HINTS
            }
            Tab::List(_) => HINTS,
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn loading(&self) -> bool {
        !self.waiting.is_empty()
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    /// The radio's state: S11a or S11b, the side card; a station that
    /// carries video goes to the video player at the next poll.
    fn playback(&mut self, cx: &Cx) {
        let busy = connecting(cx).is_some();
        if busy && !self.busy {
            self.spin_from = Instant::now();
        }
        self.busy = busy;
        self.dirty = true;
        self.sounding = cx
            .now_playing
            .as_ref()
            .filter(|s| s.kind == Some(Kind::Radio) && s.playing && !s.stopped)
            .and_then(|s| s.item.as_ref())
            .map(|i| i.path.clone());
        let Some(s) = cx.now_playing.as_ref() else {
            return;
        };
        let Some(item) = s.item.as_ref() else {
            return;
        };
        if s.kind == Some(Kind::Radio)
            && s.video.is_some()
            && !s.stopped
            && self.moved.as_deref() != Some(item.path.as_str())
        {
            let queue = cx.daemon.queue();
            let (items, start) = if queue.get(s.index).is_some_and(|q| q.path == item.path) {
                (queue.to_vec(), s.index)
            } else {
                (vec![item.clone()], 0)
            };
            self.moved = Some(item.path.clone());
            self.to_video = Some((items, start));
        }
        // L2/R2 moved the radio: the focus follows on its tab, once per
        // station; a new title of the same one leaves it where it is.
        if self.followed.as_deref() != Some(item.path.as_str()) {
            self.followed = Some(item.path.clone());
            if let Some(at) = self.list.iter().position(|st| st.url == item.path) {
                if s.kind == Some(Kind::Radio) && self.tab != Tab::Search && !self.in_results {
                    self.scroll.focus = at;
                }
            }
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        if self.to_video.is_some() {
            return Some(Instant::now());
        }
        if self.busy {
            return Some(Instant::now() + SPIN_EVERY);
        }
        if self.loading() {
            return Some(Instant::now() + POLL_EVERY);
        }
        // Minhas' folder is looked at next (no frame is drawn for it).
        (self.tab == Tab::List(RadioTab::Mine)).then_some(self.mine_look)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        self.take_results(cx);
        if self.busy {
            // The spinner turns.
            self.dirty = true;
        }
        // Options › Rádio: another category, or "Atualizar estações".
        let wanted = cx.radio_tab;
        match self.tab {
            Tab::List(t) if t != wanted => self.set_tab(cx, Tab::List(wanted)),
            Tab::Search if self.back != wanted => self.set_tab(cx, Tab::List(wanted)),
            _ => {}
        }
        if std::mem::take(&mut cx.radio_reload) {
            self.reload(cx);
        }
        self.look_mine(cx);
        if let Some((items, start)) = self.to_video.take() {
            let sent = screens::load(cx, Kind::Stream, items, start);
            if sent {
                return screens::open(ScreenId::S09f);
            }
        }
        Nav::Stay
    }
}

/// The key of Minhas' list job (its place in `RadioTab::ALL`, as the
/// other tabs' keys).
const MINE_KEY: u64 = 5 * 4 + 2;
const _: () = assert!(matches!(RadioTab::ALL[5], RadioTab::Mine));

/// A folder's mtime (None when it does not exist).
fn folder_mtime(dir: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(dir).and_then(|m| m.modified()).ok()
}
