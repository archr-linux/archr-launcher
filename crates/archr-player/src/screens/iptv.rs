//! IPTV (`online.js`, s12a-c, s12f, s12g, s12k; KPlayer's `iptv.h`, F017,
//! F092-F099): the channel groups (S12a) with four of the focused
//! group's logos at the side, a group's channels with what is on now and
//! next (S12b), the programme guide (S12c), the user's lists (S12f) and
//! the keyboard that adds one by its address (S12g), and the search
//! (S12k, the sixth tab).
//!
//! The channels are the built-in list of broadcasters' own free streams,
//! the public iptv-org lists and the user's lists, merged
//! ([`crate::iptv`]); they load on [`Jobs`] workers (the copy kept on
//! disk first, F100), then the guide of the lists' channels
//! ([`crate::iptv::epg`]). Y asks the network again for both. Adult
//! channels never reach a group, a list, the search or a favourite here:
//! the +18 tab is behind its gate ([`crate::screens::adult`]: S12h locked,
//! A unlocks; open, the providers S12i and their videos S12j, kept apart
//! in [`adult::AdultBrowser`]).
//!
//! A on a channel watches it with its list as the queue (`Kind::Stream`:
//! owned, it stops when the app goes) and opens the live player (S09f),
//! where L1/R1 step through that list (F078). Right on a channel opens the
//! guide at it (owner's decision 8). The focused channel's now and next
//! are looked up at most every [`NOW_NEXT_GAP`] (KPlayer's 350 ms).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::iptv::epg::{self, Guide, Programme};
use crate::iptv::sources::{self, Lists};
use crate::iptv::user::{self, ListState, UserList, USER_DIR};
use crate::iptv::vod::{self, Episode, Title, VodKind};
use crate::iptv::xtream;
use crate::iptv::{self, Channel, Group, GROUP_ALL, GROUP_FAVORITES, GROUP_WORLD, MAX_QUERY};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::screens::files::{draw_menu, draw_sheet, MenuLine, MENU_HINTS, NAME_HINTS};
use crate::screens::radio::{self as radio_screen, tint};
use crate::screens::ui::{self, Icon, Lead, Logo, Row, Scroll, Trail};
use crate::screens::vod::{favorite_key, panel_key, Act, Body, PanelRow, Vod};
use crate::screens::{self, adult, icons, library, Open};
use archr_player_proto::{Command, Item, Kind, Variant, MAX_QUEUE};
use archr_ui::keyboard::{Key, Mode};
use archr_ui::kit::{Align, Face, Glyph, Keyboard, Rgba, Style};
use sdl2::rect::Rect;
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// IPTV's sources, the tabs before the search (`IPTV_TABS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IptvTab {
    Channels,
    /// Public-domain movies (Task 12).
    Movies,
    /// Public-domain series (Task 12).
    Series,
    Mine,
    /// The +18 section, behind its gate (Task 13).
    Adult,
}

impl IptvTab {
    pub const ALL: [IptvTab; 5] = [
        IptvTab::Channels,
        IptvTab::Movies,
        IptvTab::Series,
        IptvTab::Mine,
        IptvTab::Adult,
    ];
}

/// What the tab bar shows: a source, or the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Source(IptvTab),
    Search,
}

/// The tabs in the mock-up's order (`IPTV_TABS`), the search last.
pub const TABS: [Tab; 6] = [
    Tab::Source(IptvTab::Channels),
    Tab::Source(IptvTab::Movies),
    Tab::Source(IptvTab::Series),
    Tab::Source(IptvTab::Mine),
    Tab::Source(IptvTab::Adult),
    Tab::Search,
];

/// What the screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// S12a.
    Groups,
    /// S12b: a group's channels, or a user list's.
    Items,
    /// S12c.
    Guide,
    /// S12f.
    Lists,
    /// S12g.
    Url,
    /// S12k.
    Search,
    /// Movies and Series (S12d, s12l): the category chips, a shelf, a
    /// list of genres or letters, or an empty category.
    Vod,
    /// A series' chapters (S12e).
    Episodes,
    /// The +18 tab, locked (S12h).
    Locked,
    /// The +18 tab, open: the providers (S12i), a provider (S12j).
    AdultOpen,
}

/// What Options › IPTV (S10d) asks of the IPTV screen under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IptvRequest {
    /// Pesquisar canais: the search tab.
    Search,
    /// Limpar pesquisa.
    ClearSearch,
    /// Atualizar listas e guia.
    Refresh,
    /// Adicionar lista M3U: the address keyboard.
    AddList,
}

/// KPlayer spaces the focused channel's now/next lookups this far apart.
pub const NOW_NEXT_GAP: Duration = Duration::from_millis(350);
/// The most search results kept.
const MAX_RESULTS: usize = 500;
/// How often the screen looks for its lists while they load.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// The guide's window (`.epg`: four columns of 30 min) and its steps.
const GUIDE_SPAN: Duration = Duration::from_secs(2 * 3600);
const GUIDE_STEP: Duration = Duration::from_secs(3600);
/// The side column (`.ip`, 220 wide).
const SIDE_W: f32 = 220.;

/// `controls.js`, `iptv` (the footer shows the mock-up's four).
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.source"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `iptvChannel`.
const CHANNEL_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.watch"),
    (Hint::X, "player.hint.favorite"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `epg`.
const GUIDE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.watch"),
    (Hint::DPad, "player.hint.navigate"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `iptvUser`.
const LIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `iptvUser` on an address of `playlists.txt`: X edits it.
const ADDRESS_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::X, "player.hint.edit"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `urlkb`.
const URL_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::Start, "player.hint.save"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `search`.
const SEARCH_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::R1, "player.hint.clear"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `iptvLocked`.
const LOCKED_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.unlock_section"),
    (Hint::B, "player.hint.back"),
];
/// Nothing to show and the lists did not answer.
const FAILED_HINTS: &[(Hint, &str)] = &[
    (Hint::Y, "player.hint.retry"),
    (Hint::B, "player.hint.back"),
];

/// The label of a tab; the search has only its icon.
pub fn tab_label(cx: &Cx, tab: Tab) -> String {
    let key = match tab {
        Tab::Source(IptvTab::Channels) => "player.iptv.tab_channels",
        Tab::Source(IptvTab::Movies) => "player.iptv.tab_movies",
        Tab::Source(IptvTab::Series) => "player.iptv.tab_series",
        Tab::Source(IptvTab::Mine) => "player.iptv.tab_mine",
        Tab::Source(IptvTab::Adult) => "player.iptv.tab_adult",
        Tab::Search => return String::new(),
    };
    cx.t(key)
}

/// `t` as the console's clock shows it (its time zone): "14:00".
pub fn clock(t: SystemTime) -> String {
    let unix = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    archr_ui::status::local_clock(unix, false)
}

/// The time the guide is read at (`cx.iptv_now`, else now).
fn now_of(cx: &Cx) -> SystemTime {
    cx.iptv_now.unwrap_or_else(SystemTime::now)
}

/// The start of the hour `t` is in, on the console's clock.
fn hour_floor(t: SystemTime) -> SystemTime {
    let unix = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let into = archr_ui::status::local_time(unix)
        .map_or(unix % 3600, |tm| (tm.tm_min * 60 + tm.tm_sec) as u64);
    UNIX_EPOCH + Duration::from_secs(unix - into.min(unix))
}

/// Lookups at most once every `gap` (the focused channel's now/next).
#[derive(Clone, Debug)]
pub struct Spacing {
    gap: Duration,
    last: Option<Instant>,
}

impl Spacing {
    pub fn new(gap: Duration) -> Self {
        Spacing { gap, last: None }
    }

    /// True (and counted) when a lookup may run at `now`.
    pub fn ready(&mut self, now: Instant) -> bool {
        let ok = self
            .last
            .is_none_or(|l| now.saturating_duration_since(l) >= self.gap);
        if ok {
            self.last = Some(now);
        }
        ok
    }

    /// When the next lookup may run.
    fn next(&self) -> Option<Instant> {
        self.last.map(|l| l + self.gap)
    }
}

/// The focused channel's now and next, as last looked up.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub url: String,
    pub now: Option<Programme>,
    pub next: Option<Programme>,
}

/// The letters a channel without a logo shows: its name's leading
/// acronym ("NASA TV" NASA, "DW English" DW), else the first two words'
/// initials, a word in capitals or digits kept whole ("TV Cultura" TVC,
/// "France 24" F24); at most four.
pub fn channel_mark(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let whole = |w: &str| {
        w.chars().all(|c| c.is_uppercase() || c.is_ascii_digit()) && w.chars().count() <= 4
    };
    if let Some(first) = words.first() {
        let n = first.chars().count();
        if (2..=4).contains(&n)
            && whole(first)
            && first.chars().any(char::is_alphabetic)
            && *first != "TV"
        {
            return (*first).to_owned();
        }
    }
    let mut out = String::new();
    for w in words.iter().take(2) {
        let w: String = w.chars().filter(|c| c.is_alphanumeric()).collect();
        if whole(&w) || w.chars().all(|c| c.is_ascii_digit()) {
            out.push_str(&w);
        } else if let Some(c) = w.chars().next() {
            out.extend(c.to_uppercase());
        }
    }
    out.chars().take(4).collect()
}

/// A channel's logo: its picture when the list names one, else its
/// letters on a colour of its name.
fn logo_of(ch: &Channel) -> (String, Rgba) {
    (channel_mark(&ch.name), tint(&ch.name))
}

/// A group's icon and tile colour (s12a): by what its name says, else a
/// screen of a colour of its name.
fn group_look(g: &Group) -> (&'static str, Rgba) {
    let rgb = |c: u32| Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 0xFF,
    };
    let name = crate::radio::fold(&g.label);
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match g.key.as_str() {
        GROUP_FAVORITES => return (icons::STAR, rgb(0xFF9F0A)),
        GROUP_WORLD => return (icons::GLOBE, rgb(0x30B0C7)),
        GROUP_ALL => return (icons::TV, rgb(0x8E8E93)),
        _ => {}
    }
    if has(&["noticia", "news", "jornal"]) {
        (icons::NEWSPAPER, rgb(0x0A84FF))
    } else if has(&["legislat", "politic", "govern"]) {
        (icons::LANDMARK, rgb(0x30D158))
    } else if has(&["educa", "kids", "infantil", "crianc"]) {
        (icons::GRADUATION_CAP, rgb(0xBF5AF2))
    } else if has(&["cienc", "science", "document"]) {
        (icons::TELESCOPE, rgb(0x5E5CE6))
    } else if has(&["cultur", "music", "music", "entret", "entertain"]) {
        (icons::PALETTE, rgb(0xFF375F))
    } else if has(&["internac", "mundo", "world", "international"]) {
        (icons::GLOBE, rgb(0x30B0C7))
    } else {
        (icons::LIST_VIDEO, tint(&g.label))
    }
}

/// "Agora: Cartão Verde" and "14:00 – 15:00" for S09f, from the guide.
pub fn live_lines(
    cx: &Cx,
    guide: Option<&Guide>,
    ch: &Channel,
) -> (Option<String>, Option<String>) {
    let Some(now) = guide.and_then(|g| g.now_next(ch, now_of(cx)).0) else {
        return (None, None);
    };
    (
        Some(cx.i18n.format("player.iptv.now", &[("title", &now.title)])),
        Some(format!("{} – {}", clock(now.start), clock(now.stop))),
    )
}

/// Watches `chs[index]` with `chs` as the queue (`Kind::Stream`, at most
/// [`MAX_QUEUE`] around it): sends the `Load` and returns it; a toast
/// when it did not reach the daemon. The channels are what the live
/// player steps through ([`Cx::iptv_live`]); adult ones never go in.
pub fn watch(cx: &mut Cx, chs: &[Channel], index: usize) -> Command {
    let target = chs.get(index).map(|c| c.url.clone());
    let shown: Vec<&Channel> = chs.iter().filter(|c| !c.adult).collect();
    let at = target
        .and_then(|u| shown.iter().position(|c| c.url == u))
        .unwrap_or(0);
    let from = at
        .saturating_sub(MAX_QUEUE / 2)
        .min(shown.len().saturating_sub(MAX_QUEUE));
    let window: Vec<Channel> = shown[from..shown.len().min(from + MAX_QUEUE)]
        .iter()
        .map(|c| (*c).clone())
        .collect();
    let guide = cx.iptv_guide.clone();
    let items: Vec<Item> = window
        .iter()
        .map(|c| {
            let (artist, album) = live_lines(cx, guide.as_deref(), c);
            Item {
                path: c.url.clone(),
                title: Some(c.name.clone()),
                artist,
                album,
                headers: Vec::new(),
                variants: Vec::new(),
            }
        })
        .collect();
    cx.iptv_live = window;
    let cmd = Command::Load {
        kind: Kind::Stream,
        items,
        start: at - from,
        at: None,
        lang: Some(cx.i18n.language().to_owned()),
        max_height: crate::quality::cap(cx),
        live: true,
    };
    if let Err(error) = cx.daemon.send(cmd.clone()) {
        log::warn!("Archer Player: iptv: {error}");
        let key = if cx.daemon.connected() {
            "player.toast.play_failed"
        } else {
            "player.daemon.away"
        };
        cx.say(cx.t(key));
    }
    cmd
}

/// The channel of the live player's `url` (its logo, its guide).
pub fn live_channel<'a>(cx: &'a Cx, url: &str) -> Option<&'a Channel> {
    cx.iptv_live.iter().find(|c| c.url == url)
}

/// The live player's next (`step` 1) or previous (-1) channel of the list
/// it was watched from, wrapping (F078); false when the playing item is
/// not one of them.
pub fn step_channel(cx: &mut Cx, url: &str, step: isize) -> bool {
    let n = cx.iptv_live.len();
    let Some(at) = cx.iptv_live.iter().position(|c| c.url == url) else {
        return false;
    };
    let to = (at as isize + step).rem_euclid(n as isize) as usize;
    let list = std::mem::take(&mut cx.iptv_live);
    watch(cx, &list, to);
    true
}

/// What a worker brings back.
enum Loaded {
    Builtin(Vec<Channel>),
    /// The iptv-org lists as last kept (F100).
    Cached(Option<Lists>),
    Public(Result<Lists, String>),
    User(Vec<(UserList, Vec<Channel>)>),
    Guide(Result<epg::Loaded, String>),
    /// The public-domain catalogue of a kind.
    Vod(VodKind, Result<vod::Loaded, String>),
    /// A title's files: what A on it plays or opens.
    Meta(Title, Meta),
    /// A provider's category's titles (None: it did not answer).
    Category(VodKind, String, Option<Vec<Title>>),
}

/// What a title's files gave.
enum Meta {
    /// A movie's best file.
    Movie(Option<String>, Vec<Variant>),
    /// A series' chapters, with which were watched to the end.
    Series(Vec<Episode>, Vec<bool>),
    Failed,
}

const KEY_BUILTIN: u64 = 1;
const KEY_CACHED: u64 = 2;
const KEY_PUBLIC: u64 = 3;
const KEY_USER: u64 = 4;
const KEY_GUIDE: u64 = 5;
const KEY_VOD_MOVIES: u64 = 6;
const KEY_VOD_SERIES: u64 = 7;
const KEY_META: u64 = 8;
const KEY_CATEGORY_MOVIES: u64 = 9;
const KEY_CATEGORY_SERIES: u64 = 10;

/// Where the console says what it is (the file a film is known by).
const COMPATIBLE: &str = "/proc/device-tree/compatible";

/// Whether `url` was watched to the end, from the daemon's resume file.
fn watched_of(cx: &Cx, urls: &[String]) -> Vec<bool> {
    let store = archr_playerd::resume::ResumeStore::load(&cx.at(library::RESUME_PATH));
    urls.iter().map(|u| store.watched(u)).collect()
}

/// S12f's X on an address (`tools.js`' s16f menu, s16h sheet and s16g
/// question, in IPTV): its actions, its name, its delete.
enum ListModal {
    None,
    /// Editar endereço, Renomear, Apagar for list `list` (in `user`, for
    /// its row's words), at `url` named `label`.
    Menu {
        list: usize,
        url: String,
        label: String,
        focus: usize,
        top: Cell<usize>,
    },
    /// The name of the list at `url`.
    Rename {
        url: String,
        kb: Box<Keyboard>,
    },
    /// Whether "Apagar" (true) or "Cancelar" has the focus.
    Delete {
        url: String,
        label: String,
        ok: bool,
    },
}

/// The menu's lines, in order.
const MENU_EDIT: usize = 0;
const MENU_RENAME: usize = 1;
const MENU_DELETE: usize = 2;

/// The opened list of S12b: a group of the channels, or a user list.
#[derive(Clone, Debug, PartialEq)]
enum Opened {
    Group(String),
    List(usize),
}

pub struct IptvScreen {
    tab: Tab,
    view: View,
    /// The source tab the search was opened from (B goes back to it).
    back: IptvTab,
    builtin: Vec<Channel>,
    public: Lists,
    public_failed: bool,
    user: Vec<(UserList, Vec<Channel>)>,
    /// Every channel, merged (built-in first): the groups and the search.
    all: Arc<Vec<Channel>>,
    groups: Vec<Group>,
    /// S12b's list and what it is.
    opened: Option<Opened>,
    items: Vec<Channel>,
    guide: Option<Arc<Guide>>,
    /// The group list (S12a), the channels (S12b), the user's lists (S12f).
    groups_scroll: Scroll,
    items_scroll: Scroll,
    lists_scroll: Scroll,
    /// S12c: the row's channel (in `items`), the programme, the window.
    guide_row: usize,
    guide_prog: usize,
    guide_from: SystemTime,
    guide_top: usize,
    /// The search (S12k) and its results: the channels, then the movies
    /// and series whose title holds the text (F099).
    kb: Keyboard,
    results: Vec<Channel>,
    titles_found: Vec<(VodKind, Title)>,
    results_scroll: Scroll,
    in_results: bool,
    cols: usize,
    /// The address keyboard (S12g).
    url: Keyboard,
    /// S12g changes this address (its old address and label) instead of
    /// adding one.
    editing: Option<(String, String)>,
    /// S12f's actions on an address.
    modal: ListModal,
    /// The focused channel's now and next, spaced.
    preview: Option<Preview>,
    spacing: Spacing,
    preview_due: bool,
    /// What to show once the lists come (`--screen s12b`, captures): a
    /// group's channels, or its guide.
    want: Option<(View, String)>,
    jobs: Option<Jobs<Loaded>>,
    waiting: Vec<u64>,
    /// The guide is to be read again once the lists have come (`true`:
    /// from the network).
    guide_wanted: Option<bool>,
    /// Filmes and Séries.
    movies: Vod,
    series: Vod,
    /// The title whose files are being read (A on it).
    meta_for: Option<String>,
    /// Open a series' chapters once the catalogue came (`--screen s12e`).
    want_series: bool,
    /// The screen to open once a title's files came (the player).
    go: Option<ScreenId>,
    /// Back from the player: the chapters' checks again.
    watched_due: bool,
    /// The +18 tab was just shown: its PIN is asked when due.
    ask_pin: bool,
    /// The open +18 tab's content (S12i, S12j).
    browser: adult::AdultBrowser,
    dirty: bool,
    /// The seconds of the PIN's closing the locked tab shows (it counts
    /// down: redrawn when they change).
    block_shown: Option<u64>,
}

impl IptvScreen {
    /// The tab of `cx.iptv_tab`, or the search when `cx.pending` asks for
    /// it (`Open::Search`, with its query).
    pub fn new(cx: &mut Cx) -> Self {
        let search = match cx.pending.take() {
            Some(Open::Search { query, .. }) => Some(query),
            other => {
                cx.pending = other;
                None
            }
        };
        let mut s = IptvScreen {
            tab: Tab::Source(cx.iptv_tab),
            view: View::Groups,
            back: cx.iptv_tab,
            builtin: Vec::new(),
            public: Lists::default(),
            public_failed: false,
            user: Vec::new(),
            all: Arc::new(Vec::new()),
            groups: Vec::new(),
            opened: None,
            items: Vec::new(),
            guide: cx.iptv_guide.clone(),
            groups_scroll: Scroll::default(),
            items_scroll: Scroll::default(),
            lists_scroll: Scroll::default(),
            guide_row: 0,
            guide_prog: 0,
            guide_from: hour_floor(now_of(cx)),
            guide_top: 0,
            kb: search_keyboard(String::new()),
            results: Vec::new(),
            titles_found: Vec::new(),
            results_scroll: Scroll::default(),
            in_results: false,
            cols: if cx.m.class == Class::Square { 1 } else { 2 },
            url: Keyboard::new(Mode::Url, String::new()),
            editing: None,
            modal: ListModal::None,
            preview: None,
            spacing: Spacing::new(NOW_NEXT_GAP),
            preview_due: false,
            want: None,
            jobs: None,
            waiting: Vec::new(),
            guide_wanted: None,
            movies: Vod::new(VodKind::Movies, cx.m.class == Class::Square),
            series: Vod::new(VodKind::Series, cx.m.class == Class::Square),
            meta_for: None,
            want_series: false,
            go: None,
            watched_due: false,
            ask_pin: false,
            browser: adult::AdultBrowser::new(),
            dirty: true,
            block_shown: None,
        };
        s.view = s.view_of(cx, s.tab);
        s.ask_pin = s.tab == Tab::Source(IptvTab::Adult);
        s.load(cx, false);
        if let Tab::Source(t) = s.tab {
            s.ensure_vod(cx, t);
        }
        if let Some(query) = search {
            s.set_tab(cx, Tab::Search);
            s.set_query(cx, &query);
        }
        s
    }

    /// The screen as `id` shows it (`--screen`, captures): S12b and S12c
    /// open `cx.pending`'s group (`Open::IptvGroup`) once the lists come,
    /// S12g the address keyboard with `Open::Url`'s text.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let pending = cx.pending.take();
        let group = match &pending {
            Some(Open::IptvGroup(key)) => Some(key.clone()),
            _ => None,
        };
        let text = match &pending {
            Some(Open::Url(text)) => Some(text.clone()),
            _ => None,
        };
        if matches!(pending, Some(Open::Search { .. })) {
            cx.pending = pending;
        }
        match id {
            ScreenId::S12f | ScreenId::S12g => cx.iptv_tab = IptvTab::Mine,
            ScreenId::S12a | ScreenId::S12b | ScreenId::S12c => cx.iptv_tab = IptvTab::Channels,
            ScreenId::S12d | ScreenId::S12l => cx.iptv_tab = IptvTab::Movies,
            ScreenId::S12e => cx.iptv_tab = IptvTab::Series,
            ScreenId::S12h | ScreenId::S12i | ScreenId::S12j => cx.iptv_tab = IptvTab::Adult,
            _ => {}
        }
        let mut s = Self::new(cx);
        match id {
            ScreenId::S12b | ScreenId::S12c => {
                let view = if id == ScreenId::S12c {
                    View::Guide
                } else {
                    View::Items
                };
                s.want = Some((view, group.unwrap_or_else(|| GROUP_ALL.into())));
                s.apply_want(cx);
            }
            ScreenId::S12g => {
                s.view = View::Url;
                s.url = Keyboard::new(Mode::Url, text.unwrap_or_default());
            }
            ScreenId::S12k if s.tab != Tab::Search => s.set_tab(cx, Tab::Search),
            // An empty category: Animes (s12l).
            ScreenId::S12l => s.movies.show(vod::Chip::Anime, &cx.iptv_favorites),
            // The first series' chapters, once the catalogue came.
            ScreenId::S12e => s.want_series = true,
            // A provider's first section (`--screen s12j`, captures).
            ScreenId::S12j if s.view == View::AdultOpen => s
                .browser
                .open_provider(cx, crate::iptv::adult::Provider::PornHub),
            _ => {}
        }
        s
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// S12a's rows.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// S12b's channels.
    pub fn items(&self) -> &[Channel] {
        &self.items
    }

    /// The focused channel of S12b.
    pub fn focus(&self) -> usize {
        self.items_scroll.focus
    }

    /// The search's results (S12k): the channels.
    pub fn results(&self) -> &[Channel] {
        &self.results
    }

    /// The search's movies and series, after the channels (F099).
    pub fn title_results(&self) -> &[(VodKind, Title)] {
        &self.titles_found
    }

    /// Every result of the search: channels, then titles.
    fn hits(&self) -> usize {
        self.results.len() + self.titles_found.len()
    }

    pub fn query(&self) -> &str {
        self.kb.text()
    }

    /// The address typed on S12g.
    pub fn url_text(&self) -> &str {
        self.url.text()
    }

    /// The focused channel's now and next, as last looked up.
    pub fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    /// S12c's focus: the channel's row and the programme in the window.
    pub fn guide_focus(&self) -> (usize, usize) {
        (self.guide_row, self.guide_prog)
    }

    /// The name a group shows: its title, or the words of the fixed rows.
    pub fn group_name(&self, cx: &Cx, g: &Group) -> String {
        match g.key.as_str() {
            GROUP_FAVORITES => cx.t("player.iptv.group_favorites"),
            GROUP_WORLD => cx.t("player.iptv.group_world"),
            GROUP_ALL => cx.t("player.iptv.group_all"),
            _ => g.label.clone(),
        }
    }

    /// `ch`'s programme on now and the next, from the guide.
    pub fn now_next<'a>(
        &'a self,
        cx: &Cx,
        ch: &Channel,
    ) -> (Option<&'a Programme>, Option<&'a Programme>) {
        match &self.guide {
            Some(g) => g.now_next(ch, now_of(cx)),
            None => (None, None),
        }
    }

    /// S12f's rows: "Adicionar endereço", then each list with where it is
    /// and its channels.
    pub fn list_rows(&self, cx: &Cx) -> Vec<(String, String)> {
        let mut rows = vec![(cx.t("player.iptv.add_address"), String::new())];
        for (l, _) in &self.user {
            let origin = if l.file {
                cx.shown(Path::new(&l.origin))
            } else {
                short_host(&l.origin)
            };
            let count = cx.i18n.plural(
                "player.count.channels",
                l.count as f64,
                &[("count", &l.count.to_string())],
            );
            let sub = match l.state {
                ListState::Ok => count,
                ListState::Partial => format!("{count} · {}", cx.t("player.iptv.list_partial")),
                ListState::Failed => cx.t("player.iptv.list_failed"),
                ListState::Refused => cx.t("player.iptv.list_refused"),
            };
            rows.push((l.label.clone(), format!("{origin} · {sub}")));
        }
        rows
    }

    /// The programme focused on S12c.
    pub fn guide_programme(&self, cx: &Cx) -> Option<Programme> {
        self.row_programmes(cx, self.guide_row)
            .get(self.guide_prog)
            .cloned()
    }

    fn row_programmes(&self, _cx: &Cx, row: usize) -> &[Programme] {
        match (&self.guide, self.items.get(row)) {
            (Some(g), Some(ch)) => g.window(ch, self.guide_from, self.guide_from + GUIDE_SPAN),
            _ => &[],
        }
    }

    /// The list tab shown has nothing and the lists did not answer.
    pub fn failed(&self) -> bool {
        self.view == View::Groups
            && self.groups.is_empty()
            && self.public_failed
            && self.waiting.is_empty()
    }

    fn jobs(&mut self) -> &Jobs<Loaded> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    fn spawn(&mut self, key: u64, f: impl FnOnce() -> Loaded + Send + 'static) {
        if self.jobs().spawn(key, f) {
            self.waiting.push(key);
        }
    }

    /// The lists (`refresh`: from the network whatever the copies' age),
    /// then the guide.
    fn load(&mut self, cx: &Cx, refresh: bool) {
        let builtin = cx.at(sources::BUILTIN_PATH);
        self.spawn(KEY_BUILTIN, move || {
            Loaded::Builtin(sources::builtin(&builtin))
        });
        let cc = crate::radio::region_code(cx.i18n.language());
        let lang3 = sources::lang3(cx.i18n.language());
        if !refresh && self.public.channels.is_empty() {
            let net = Arc::clone(&cx.net);
            self.spawn(KEY_CACHED, move || {
                Loaded::Cached(sources::cached_public(&net, cc, lang3))
            });
        }
        let net = Arc::clone(&cx.net);
        let cancel = self.jobs().token();
        self.spawn(KEY_PUBLIC, move || {
            Loaded::Public(sources::fetch_public(&net, cc, lang3, refresh, &cancel))
        });
        self.load_user(cx, refresh);
        self.guide_wanted = Some(refresh);
        self.dirty = true;
    }

    fn load_user(&mut self, cx: &Cx, refresh: bool) {
        let net = Arc::clone(&cx.net);
        let dir = cx.at(USER_DIR);
        let cancel = self.jobs().token();
        self.spawn(KEY_USER, move || {
            Loaded::User(user::user_lists(&dir, &net, refresh, &cancel))
        });
    }

    /// The guide of the loaded channels, on a worker.
    fn load_guide(&mut self, cx: &Cx, refresh: bool) {
        let all = Arc::clone(&self.all);
        let user: Vec<String> = self
            .user
            .iter()
            .flat_map(|(l, _)| l.epg_urls.iter().cloned())
            .collect();
        let remote = epg::sources(&self.public.epg_urls);
        let net = Arc::clone(&cx.net);
        let now = now_of(cx);
        let cancel = self.jobs().token();
        self.spawn(KEY_GUIDE, move || {
            let shown: Vec<Channel> = all.iter().filter(|c| !c.adult).cloned().collect();
            let wanted = epg::wanted(&shown);
            Loaded::Guide(epg::load(
                &net, &user, &remote, &wanted, now, refresh, &cancel,
            ))
        });
    }

    /// The merged channels, the groups and the open list, from what came.
    fn rebuild(&mut self, cx: &Cx) {
        let mut lists = vec![self.builtin.clone(), self.public.channels.clone()];
        lists.extend(self.user.iter().map(|(_, c)| c.clone()));
        self.all = Arc::new(iptv::merge(lists));
        // A provider's panel gives live channels only: its movies and
        // series are its categories, read when opened.
        let mine: Vec<Channel> = self
            .user
            .iter()
            .filter(|(l, _)| l.panel.is_none())
            .flat_map(|(_, c)| c.iter().cloned())
            .collect();
        let (mut movie_rows, mut series_rows) = (Vec::new(), Vec::new());
        for (i, (l, _)) in self.user.iter().enumerate() {
            let Some(p) = &l.panel else {
                continue;
            };
            let rows = |cats: &[xtream::Category]| {
                cats.iter()
                    .map(|c| PanelRow {
                        key: format!("{}{i}:{}", crate::screens::vod::PANEL_KEY, c.id),
                        name: c.name.clone(),
                        from: l.label.clone(),
                        chip: c.chip,
                    })
                    .collect::<Vec<_>>()
            };
            movie_rows.extend(rows(&p.movies));
            series_rows.extend(rows(&p.series));
        }
        let favs = &cx.iptv_favorites;
        self.movies
            .set_user(vod::user_titles(&mine, VodKind::Movies), favs);
        self.series
            .set_user(vod::user_titles(&mine, VodKind::Series), favs);
        self.movies.set_panel(movie_rows, favs);
        self.series.set_panel(series_rows, favs);
        self.groups = iptv::groups(&self.all, &cx.iptv_favorites);
        self.groups_scroll.clamp(self.groups.len());
        self.lists_scroll.clamp(self.user.len() + 1);
        self.refresh_items(cx);
        if self.tab == Tab::Search {
            self.filter();
        }
        self.apply_want(cx);
    }

    /// S12b's channels again (a favourite changed, the lists came), the
    /// focus kept on its channel.
    fn refresh_items(&mut self, cx: &Cx) {
        let focused = self
            .items
            .get(self.items_scroll.focus)
            .map(|c| c.url.clone());
        self.items = match &self.opened {
            Some(Opened::Group(key)) => iptv::channels_of(&self.all, key, &cx.iptv_favorites)
                .into_iter()
                .cloned()
                .collect(),
            Some(Opened::List(i)) => match self.user.get(*i) {
                Some((_, chs)) => iptv::channels_of(chs, GROUP_ALL, &cx.iptv_favorites)
                    .into_iter()
                    .cloned()
                    .collect(),
                None => Vec::new(),
            },
            None => Vec::new(),
        };
        if let Some(url) = focused {
            if let Some(at) = self.items.iter().position(|c| c.url == url) {
                self.items_scroll.focus = at;
            }
        }
        self.items_scroll.clamp(self.items.len());
        self.guide_row = self.guide_row.min(self.items.len().saturating_sub(1));
        self.dirty = true;
    }

    /// `--screen s12b`: the wanted group once it is listed.
    fn apply_want(&mut self, cx: &Cx) {
        let Some((view, key)) = self.want.clone() else {
            return;
        };
        if !self.groups.iter().any(|g| g.key == key) {
            return;
        }
        self.want = None;
        self.open_group(cx, &key);
        if view == View::Guide {
            self.open_guide(cx);
        }
    }

    fn view_of(&self, cx: &Cx, tab: Tab) -> View {
        match tab {
            Tab::Source(IptvTab::Channels) => View::Groups,
            Tab::Source(IptvTab::Movies | IptvTab::Series) => View::Vod,
            Tab::Source(IptvTab::Mine) => View::Lists,
            Tab::Source(IptvTab::Adult) => adult_view(cx),
            Tab::Search => View::Search,
        }
    }

    /// The +18 tab follows the gate (unlocked or locked elsewhere, a PIN
    /// entered over it).
    fn sync_adult(&mut self, cx: &Cx) {
        if matches!(self.view, View::Locked | View::AdultOpen) {
            let view = adult_view(cx);
            if view != self.view {
                self.view = view;
                // Locked meanwhile: its jobs cancelled, nothing shown.
                self.browser.reset();
                self.dirty = true;
            }
        }
    }

    /// The +18 tab's videos shown (S12j).
    pub fn adult_items(&self) -> &[crate::iptv::adult::AdultItem] {
        self.browser.items()
    }

    /// All the channels loaded, adult ones too (tests: what the lists
    /// hold; nothing here shows them).
    pub fn channels(&self) -> &[Channel] {
        &self.all
    }

    /// Shows `tab` (L1/R1, Left/Right, X, Options › IPTV's Fonte).
    pub fn set_tab(&mut self, cx: &mut Cx, tab: Tab) {
        if let Tab::Source(t) = self.tab {
            self.back = t;
        }
        // Leaving the +18 tab (or showing it again): back at its providers,
        // its work cancelled.
        self.browser.reset();
        self.tab = tab;
        self.view = self.view_of(cx, tab);
        // The PIN, when the section asks it on opening (after this input).
        self.ask_pin = tab == Tab::Source(IptvTab::Adult);
        self.opened = None;
        self.items.clear();
        self.in_results = false;
        match tab {
            Tab::Search => {
                self.kb = search_keyboard(String::new());
                // Movies and series are searched too: their catalogues
                // are read if no tab has read them yet.
                self.ensure_vod(cx, IptvTab::Movies);
                self.ensure_vod(cx, IptvTab::Series);
                self.filter();
            }
            Tab::Source(t) => {
                cx.iptv_tab = t;
                self.back = t;
                self.ensure_vod(cx, t);
            }
        }
        self.dirty = true;
    }

    /// The kind of a Filmes or Séries tab.
    fn kind_of(t: IptvTab) -> Option<VodKind> {
        match t {
            IptvTab::Movies => Some(VodKind::Movies),
            IptvTab::Series => Some(VodKind::Series),
            _ => None,
        }
    }

    /// Filmes or Séries, when one is shown.
    pub fn vod(&self) -> Option<&Vod> {
        match self.tab {
            Tab::Source(IptvTab::Movies) => Some(&self.movies),
            Tab::Source(IptvTab::Series) => Some(&self.series),
            _ => None,
        }
    }

    fn vod_mut(&mut self) -> Option<&mut Vod> {
        match self.tab {
            Tab::Source(IptvTab::Movies) => Some(&mut self.movies),
            Tab::Source(IptvTab::Series) => Some(&mut self.series),
            _ => None,
        }
    }

    fn vod_of(&mut self, kind: VodKind) -> &mut Vod {
        match kind {
            VodKind::Movies => &mut self.movies,
            VodKind::Series => &mut self.series,
        }
    }

    /// The catalogue of tab `t` (Filmes, Séries), the first time it shows.
    fn ensure_vod(&mut self, cx: &Cx, t: IptvTab) {
        let Some(kind) = Self::kind_of(t) else {
            return;
        };
        let key = Self::vod_key(kind);
        if !self.vod_of(kind).loaded() && !self.waiting.contains(&key) {
            self.load_vod(cx, kind, false);
        }
    }

    /// The shown tab's catalogue is being read (the channels' lists and
    /// guide do not count).
    fn vod_loading(&self) -> bool {
        self.vod()
            .is_some_and(|v| self.waiting.contains(&Self::vod_key(v.kind())))
    }

    fn vod_key(kind: VodKind) -> u64 {
        match kind {
            VodKind::Movies => KEY_VOD_MOVIES,
            VodKind::Series => KEY_VOD_SERIES,
        }
    }

    /// The catalogue file and the archive's word on its items, on a worker
    /// (`refresh`: from the network whatever the copies' age).
    fn load_vod(&mut self, cx: &Cx, kind: VodKind, refresh: bool) {
        let net = Arc::clone(&cx.net);
        let file = cx.at(vod::CATALOG_PATH);
        let cancel = self.jobs().token();
        self.spawn(Self::vod_key(kind), move || {
            let catalog = vod::Catalog::load(&file);
            Loaded::Vod(kind, vod::fetch(&net, &catalog, kind, refresh, &cancel))
        });
        self.dirty = true;
    }

    /// A title's files on a worker: a movie's best file for this console
    /// (in the system's language first), a series' chapters.
    fn load_meta(&mut self, cx: &Cx, kind: VodKind, title: Title, refresh: bool) {
        let net = Arc::clone(&cx.net);
        let cancel = self.jobs().token();
        if let Some(info) = title.series_info.clone() {
            // A provider's series: its episodes from the panel.
            let resume = cx.at(library::RESUME_PATH);
            self.meta_for = Some(title.id.clone());
            self.spawn(KEY_META, move || {
                let meta = match xtream::fetch_episodes(&net, &info, refresh, &cancel) {
                    Ok(eps) => {
                        let store = archr_playerd::resume::ResumeStore::load(&resume);
                        let watched = eps.iter().map(|e| store.watched(&e.url)).collect();
                        Meta::Series(eps, watched)
                    }
                    Err(_) => Meta::Failed,
                };
                Loaded::Meta(title, meta)
            });
            self.dirty = true;
            return;
        }
        let lang = cx.i18n.language().to_owned();
        let resume = cx.at(library::RESUME_PATH);
        let compatible = cx.at(COMPATIBLE);
        self.meta_for = Some(title.id.clone());
        // On exec.log (crate::logging): which step a title that does not
        // open stopped at.
        log::info!("Archer Player: vod: {} asked ({kind:?})", title.id);
        self.spawn(KEY_META, move || {
            // The file a film is known by (its resume entry, what an older
            // daemon plays) stays the chip's as before; the daemon plays
            // the size Qualidade picks from the others (S09i).
            let max =
                vod::max_height_for(&std::fs::read_to_string(&compatible).unwrap_or_default());
            let meta = match vod::fetch_meta(&net, &title.id, refresh, &cancel) {
                Err(e) => {
                    log::info!("Archer Player: vod: {e}");
                    Meta::Failed
                }
                Ok(body) => match kind {
                    VodKind::Movies => {
                        let url = vod::best_file_in(&body, max, &lang);
                        let sizes = url
                            .as_deref()
                            .map(|u| vod::sizes_of(&body, u))
                            .unwrap_or_default();
                        Meta::Movie(url, sizes)
                    }
                    VodKind::Series => {
                        let eps = vod::episodes(&body, max);
                        log::info!(
                            "Archer Player: vod: {}: {} chapters of {} bytes",
                            title.id,
                            eps.len(),
                            body.len()
                        );
                        let store = archr_playerd::resume::ResumeStore::load(&resume);
                        let watched = eps.iter().map(|e| store.watched(&e.url)).collect();
                        Meta::Series(eps, watched)
                    }
                },
            };
            Loaded::Meta(title, meta)
        });
        self.dirty = true;
    }

    /// A provider's category's titles on a worker (`refresh`: from the
    /// network whatever the copy's age).
    fn load_category(&mut self, cx: &Cx, kind: VodKind, key: String, refresh: bool) {
        let favs = &cx.iptv_favorites;
        let found = panel_key(&key).and_then(|(i, cat)| {
            let (l, _) = self.user.get(i)?;
            let p = l.panel.as_ref()?;
            let cats = match kind {
                VodKind::Movies => &p.movies,
                VodKind::Series => &p.series,
            };
            let c = cats.iter().find(|c| c.id == cat)?;
            Some((p.account.clone(), c.id.clone(), c.chip, l.label.clone()))
        });
        let Some((account, cat, chip, label)) = found else {
            self.vod_of(kind).set_picked(&key, None, favs);
            return;
        };
        let net = Arc::clone(&cx.net);
        let cancel = self.jobs().token();
        let job = match kind {
            VodKind::Movies => KEY_CATEGORY_MOVIES,
            VodKind::Series => KEY_CATEGORY_SERIES,
        };
        self.spawn(job, move || {
            let got = xtream::fetch_titles(
                &net, &account, kind, &cat, &key, chip, &label, refresh, &cancel,
            );
            Loaded::Category(kind, key, got.ok())
        });
        self.dirty = true;
    }

    fn step_tab(&mut self, cx: &mut Cx, step: i32) {
        let at = TABS.iter().position(|t| *t == self.tab).unwrap_or(0) as i32;
        let to = TABS[(at + step).rem_euclid(TABS.len() as i32) as usize];
        self.set_tab(cx, to);
    }

    /// The search's text (at most [`MAX_QUERY`] characters, F099).
    pub fn set_query(&mut self, _cx: &Cx, query: &str) {
        let query: String = query.chars().take(MAX_QUERY).collect();
        self.kb = search_keyboard(query);
        self.results_scroll = Scroll::default();
        self.filter();
    }

    fn filter(&mut self) {
        let query = self.kb.text().trim();
        self.results = if query.is_empty() {
            Vec::new()
        } else {
            iptv::search(&self.all, query)
                .into_iter()
                .take(MAX_RESULTS)
                .cloned()
                .collect()
        };
        let room = MAX_RESULTS - self.results.len();
        let needle = crate::radio::fold(query);
        self.titles_found = if needle.is_empty() {
            Vec::new()
        } else {
            [
                (VodKind::Movies, &self.movies),
                (VodKind::Series, &self.series),
            ]
            .into_iter()
            .flat_map(|(kind, vod)| vod.titles().iter().map(move |t| (kind, t)))
            .filter(|(_, t)| crate::radio::fold(&t.title).contains(&needle))
            .take(room)
            .map(|(kind, t)| (kind, t.clone()))
            .collect()
        };
        self.results_scroll.clamp(self.hits());
        if self.hits() == 0 {
            self.in_results = false;
        }
        self.dirty = true;
    }

    fn open_group(&mut self, cx: &Cx, key: &str) {
        self.opened = Some(Opened::Group(key.to_owned()));
        self.items_scroll = Scroll::default();
        self.refresh_items(cx);
        self.view = View::Items;
        self.preview = None;
        self.look(cx);
    }

    fn open_list(&mut self, cx: &Cx, i: usize) {
        self.opened = Some(Opened::List(i));
        self.items_scroll = Scroll::default();
        self.refresh_items(cx);
        self.view = View::Items;
        self.preview = None;
        self.look(cx);
    }

    /// The focused channel's now and next: at once when the last lookup
    /// was [`NOW_NEXT_GAP`] ago, else when that time comes (poll).
    fn look(&mut self, cx: &Cx) {
        if self.view != View::Items || self.items.is_empty() {
            self.preview_due = false;
            return;
        }
        if self.spacing.ready(Instant::now()) {
            self.preview_due = false;
            self.preview = self.items.get(self.items_scroll.focus).map(|ch| {
                let (now, next) = self.now_next(cx, ch);
                Preview {
                    url: ch.url.clone(),
                    now: now.cloned(),
                    next: next.cloned(),
                }
            });
        } else {
            self.preview_due = true;
        }
        self.dirty = true;
    }

    /// S12c at the focused channel, the programme on now.
    fn open_guide(&mut self, cx: &Cx) {
        let now = now_of(cx);
        self.view = View::Guide;
        self.guide_row = self.items_scroll.focus;
        self.guide_from = hour_floor(now);
        self.guide_prog = self
            .row_programmes(cx, self.guide_row)
            .iter()
            .position(|p| p.start <= now && p.stop > now)
            .unwrap_or(0);
        self.dirty = true;
    }

    /// Y: lists and guide again, from the network.
    fn reload(&mut self, cx: &Cx) {
        self.load(cx, true);
    }

    fn favorite(&mut self, cx: &mut Cx) {
        let Some(ch) = self.items.get(self.items_scroll.focus).cloned() else {
            return;
        };
        if ch.adult {
            return;
        }
        let key = match cx.iptv_favorites.toggle(&ch.url) {
            iptv::favorites::Toggle::Added => "player.iptv.favorite_added",
            iptv::favorites::Toggle::Removed => "player.iptv.favorite_removed",
            iptv::favorites::Toggle::Full => "player.iptv.favorites_full",
        };
        let file = cx.at(iptv::favorites::PATH);
        if let Err(e) = cx.iptv_favorites.save(&file) {
            log::warn!("Archer Player: {}: {e}", file.display());
        }
        cx.say(cx.t(key));
        self.groups = iptv::groups(&self.all, &cx.iptv_favorites);
        self.groups_scroll.clamp(self.groups.len());
        self.refresh_items(cx);
        self.look(cx);
    }

    fn watch_items(&mut self, cx: &mut Cx, list: &[Channel], at: usize) -> Nav {
        if list.get(at).is_none() {
            return Nav::Stay;
        }
        watch(cx, list, at);
        screens::open(ScreenId::S09f)
    }

    /// START or A on Salvar: the address into `playlists.txt` (a new
    /// line, or the one being edited changed in its place).
    fn save_url(&mut self, cx: &mut Cx) {
        let dir = cx.at(USER_DIR);
        let (saved, done) = match &self.editing {
            Some((old, label)) => (
                user::edit_url(&dir, old, label, self.url.text()),
                "player.iptv.list_saved",
            ),
            None => (
                user::add_url(&dir, "", self.url.text()),
                "player.iptv.list_added",
            ),
        };
        match saved {
            Ok(()) => {
                cx.say(cx.t(done));
                self.close_url();
                self.lists_changed(cx);
            }
            Err(e) => {
                // Never the address: it may carry an account.
                log::info!("Archer Player: iptv address: {e}");
                let key = match e.as_str() {
                    "invalid address" => "player.iptv.url_invalid",
                    "already listed" => "player.iptv.url_duplicate",
                    _ => "player.iptv.url_failed",
                };
                cx.say(cx.t(key));
            }
        }
    }

    /// Out of S12g, back at the lists, the keyboard emptied.
    fn close_url(&mut self) {
        self.url = Keyboard::new(Mode::Url, String::new());
        self.editing = None;
        self.view = View::Lists;
    }

    /// `playlists.txt` changed: the lists and the guide again.
    fn lists_changed(&mut self, cx: &Cx) {
        self.load_user(cx, false);
        self.guide_wanted = Some(false);
    }

    /// The focused row of S12f as an address of `playlists.txt`: its
    /// index in the lists, address and label.
    fn focused_address(&self) -> Option<(usize, String, String)> {
        let i = self.lists_scroll.focus.checked_sub(1)?;
        let (l, _) = self.user.get(i)?;
        Some((i, l.url.clone()?, l.label.clone()))
    }

    /// S12f's actions: the menu, the name sheet, the delete question.
    fn input_list_modal(&mut self, b: Button, cx: &mut Cx) {
        match std::mem::replace(&mut self.modal, ListModal::None) {
            ListModal::None => {}
            ListModal::Menu {
                list,
                url,
                label,
                mut focus,
                top,
            } => {
                match b {
                    Button::Up => focus = focus.saturating_sub(1),
                    Button::Down => focus = (focus + 1).min(MENU_DELETE),
                    Button::A => {
                        self.menu_action(url, label, focus);
                        return;
                    }
                    Button::B | Button::X => return,
                    _ => {}
                }
                self.modal = ListModal::Menu {
                    list,
                    url,
                    label,
                    focus,
                    top,
                };
            }
            ListModal::Rename { url, mut kb } => {
                let typed = match b {
                    Button::B => return,
                    Button::X => {
                        kb.handle(Button::Y);
                        None
                    }
                    Button::Select => None,
                    b => kb.handle(b),
                };
                let Some(label) = typed else {
                    self.modal = ListModal::Rename { url, kb };
                    return;
                };
                match user::edit_url(&cx.at(USER_DIR), &url, label.trim(), &url) {
                    Ok(()) => {
                        cx.say(cx.t("player.iptv.list_saved"));
                        self.lists_changed(cx);
                    }
                    Err(e) => {
                        log::info!("Archer Player: iptv rename: {e}");
                        cx.say(cx.t("player.iptv.url_failed"));
                        self.modal = ListModal::Rename { url, kb };
                    }
                }
            }
            ListModal::Delete { url, label, ok } => match b {
                Button::Left | Button::Right => {
                    self.modal = ListModal::Delete {
                        url,
                        label,
                        ok: !ok,
                    }
                }
                Button::A if ok => match user::remove_url(&cx.at(USER_DIR), &url) {
                    Ok(()) => {
                        cx.say(cx.t("player.iptv.list_deleted"));
                        self.lists_scroll.focus = self.lists_scroll.focus.saturating_sub(1);
                        self.lists_changed(cx);
                    }
                    Err(e) => {
                        log::info!("Archer Player: iptv delete: {e}");
                        cx.say(cx.t("player.iptv.url_failed"));
                    }
                },
                Button::A | Button::B => {}
                _ => self.modal = ListModal::Delete { url, label, ok },
            },
        }
    }

    /// A on a line of S12f's menu for the list at `url` named `label`.
    fn menu_action(&mut self, url: String, label: String, line: usize) {
        match line {
            MENU_EDIT => {
                self.url = Keyboard::new(Mode::Url, url.clone());
                self.editing = Some((url, label));
                self.view = View::Url;
            }
            MENU_RENAME => {
                self.modal = ListModal::Rename {
                    url,
                    kb: Box::new(Keyboard::new(Mode::FileName, label)),
                };
            }
            _ => {
                // Cancelar first: deleting is not undone.
                self.modal = ListModal::Delete {
                    url,
                    label,
                    ok: false,
                };
            }
        }
    }

    fn take_results(&mut self, cx: &mut Cx) {
        let Some(jobs) = &self.jobs else {
            return;
        };
        let idle = jobs.idle();
        let results = jobs.poll();
        let mut lists = false;
        for (key, loaded) in results {
            self.waiting.retain(|k| *k != key);
            self.dirty = true;
            match loaded {
                Loaded::Builtin(chs) => {
                    self.builtin = chs;
                    lists = true;
                }
                Loaded::Cached(got) => {
                    if let Some(got) = got.filter(|_| self.public.channels.is_empty()) {
                        self.public = got;
                        lists = true;
                    }
                }
                Loaded::Public(Ok(got)) => {
                    if got.stale {
                        cx.say(cx.t("player.iptv.cached"));
                    }
                    self.public = got;
                    self.public_failed = false;
                    lists = true;
                }
                Loaded::Public(Err(e)) => {
                    log::info!("Archer Player: iptv-org: {e}");
                    self.public_failed = self.public.channels.is_empty();
                    if !self.public_failed {
                        cx.say(cx.t("player.iptv.cached"));
                    }
                }
                Loaded::User(got) => {
                    self.user = got;
                    lists = true;
                }
                Loaded::Guide(Ok(got)) => {
                    if got.stale {
                        cx.say(cx.t("player.iptv.cached"));
                    }
                    let guide = Arc::new(got.guide);
                    cx.iptv_guide = Some(Arc::clone(&guide));
                    self.guide = Some(guide);
                    self.preview = None;
                    self.look(cx);
                }
                Loaded::Guide(Err(e)) => log::info!("Archer Player: guide: {e}"),
                Loaded::Vod(kind, got) => {
                    let titles = match got {
                        Ok(got) => {
                            if got.stale {
                                cx.say(cx.t("player.iptv.cached"));
                            }
                            Some(got.titles)
                        }
                        Err(e) => {
                            log::info!("Archer Player: vod: {e}");
                            None
                        }
                    };
                    let favs = &cx.iptv_favorites;
                    match kind {
                        VodKind::Movies => self.movies.set_catalog(titles, favs),
                        VodKind::Series => self.series.set_catalog(titles, favs),
                    }
                    if self.view == View::Search {
                        self.filter();
                    }
                    if kind == VodKind::Series && self.want_series {
                        self.want_series = false;
                        if let Some(t) = self.series.shelf_titles().first().cloned() {
                            self.load_meta(cx, VodKind::Series, t, false);
                        }
                    }
                }
                Loaded::Meta(title, meta) => {
                    if self.meta_for.as_deref() == Some(title.id.as_str()) {
                        self.meta_for = None;
                        self.took_meta(cx, title, meta);
                    }
                }
                Loaded::Category(kind, key, titles) => {
                    let favs = std::mem::take(&mut cx.iptv_favorites);
                    self.vod_of(kind).set_picked(&key, titles, &favs);
                    cx.iptv_favorites = favs;
                    if self.view == View::Search {
                        self.filter();
                    }
                }
            }
        }
        if idle {
            self.waiting.clear();
        }
        if lists {
            self.rebuild(cx);
        }
        let lists_waiting = self.waiting.iter().any(|k| *k != KEY_GUIDE);
        if !lists_waiting {
            if let Some(refresh) = self.guide_wanted.take() {
                self.load_guide(cx, refresh);
            }
        }
    }

    /// A title's files came: play the movie, or show the chapters.
    fn took_meta(&mut self, cx: &mut Cx, title: Title, meta: Meta) {
        match meta {
            Meta::Movie(Some(url), sizes) => {
                if self.play_title(cx, &title, url, sizes) {
                    self.go = Some(ScreenId::S09a);
                }
            }
            Meta::Movie(None, _) => cx.say(cx.t("player.vod.no_file")),
            Meta::Series(eps, _) if eps.is_empty() => cx.say(cx.t("player.vod.no_file")),
            Meta::Series(eps, watched) => {
                self.series.open_series(title, eps, watched);
                if self.tab == Tab::Source(IptvTab::Series) {
                    self.view = View::Episodes;
                }
            }
            Meta::Failed => cx.say(cx.t("player.vod.failed")),
        }
    }

    /// `url` of `title` as a video (it has a length: S09a, resume F077).
    fn play_title(&mut self, cx: &mut Cx, title: &Title, url: String, sizes: Vec<Variant>) -> bool {
        let item = Item {
            path: url,
            title: Some(title.title.clone()),
            artist: Some(title.collection.clone()),
            album: title.year.map(|y| y.to_string()),
            headers: Vec::new(),
            variants: sizes,
        };
        screens::load(cx, Kind::Video, vec![item], 0)
    }

    /// What a button on Filmes or Séries asked.
    fn input_vod(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let loading = self.vod_loading();
        let favs = std::mem::take(&mut cx.iptv_favorites);
        let act = match self.vod_mut() {
            Some(v) => v.input(b, loading, &favs),
            None => Act::None,
        };
        cx.iptv_favorites = favs;
        let kind = self.vod().map_or(VodKind::Movies, Vod::kind);
        match act {
            Act::None => {}
            Act::Tab(step) => self.step_tab(cx, step),
            Act::Pop => return Nav::Pop,
            Act::Mine => self.set_tab(cx, Tab::Source(IptvTab::Mine)),
            Act::Reload => self.load_vod(cx, kind, true),
            Act::Options => return screens::open(ScreenId::S10d),
            Act::Toggle => screens::command(cx, Command::Toggle),
            Act::Open(t) => {
                if let Some(url) = t.url.clone() {
                    // A user's item: its own address, as it is.
                    if self.play_title(cx, &t, url, Vec::new()) {
                        return screens::open(ScreenId::S09a);
                    }
                } else {
                    let refresh = self.view == View::Episodes;
                    self.load_meta(cx, kind, t, refresh);
                }
            }
            Act::Favorite(t) => {
                let key = match cx.iptv_favorites.toggle(&favorite_key(&t)) {
                    iptv::favorites::Toggle::Added => "player.iptv.favorite_added",
                    iptv::favorites::Toggle::Removed => "player.iptv.favorite_removed",
                    iptv::favorites::Toggle::Full => "player.iptv.favorites_full",
                };
                let file = cx.at(iptv::favorites::PATH);
                if let Err(e) = cx.iptv_favorites.save(&file) {
                    log::warn!("Archer Player: {}: {e}", file.display());
                }
                cx.say(cx.t(key));
                let favs = std::mem::take(&mut cx.iptv_favorites);
                if let Some(v) = self.vod_mut() {
                    v.rebuild(&favs);
                }
                cx.iptv_favorites = favs;
            }
            Act::Play(at) => return self.play_episode(cx, at),
            Act::Category(key, refresh) => self.load_category(cx, kind, key, refresh),
        }
        if self.view == View::Episodes && self.vod().is_some_and(|v| v.series().is_none()) {
            self.view = View::Vod;
        }
        Nav::Stay
    }

    /// Chapter `at` with the ones around it as the queue.
    fn play_episode(&mut self, cx: &mut Cx, at: usize) -> Nav {
        let Some(s) = self.vod().and_then(Vod::series).cloned() else {
            return Nav::Stay;
        };
        let from = at
            .saturating_sub(MAX_QUEUE / 2)
            .min(s.episodes.len().saturating_sub(MAX_QUEUE));
        let items: Vec<Item> = s.episodes[from..s.episodes.len().min(from + MAX_QUEUE)]
            .iter()
            .map(|e| Item {
                path: e.url.clone(),
                title: Some(if e.title.is_empty() {
                    cx.i18n
                        .format("player.vod.chapter", &[("n", &e.n.to_string())])
                } else {
                    e.title.clone()
                }),
                artist: Some(s.title.title.clone()),
                album: s.title.year.map(|y| y.to_string()),
                headers: Vec::new(),
                variants: e.variants.clone(),
            })
            .collect();
        if screens::load(cx, Kind::Video, items, at - from) {
            return screens::open(ScreenId::S09a);
        }
        Nav::Stay
    }

    fn input_search(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::L => {
                self.step_tab(cx, -1);
                return Nav::Stay;
            }
            Button::R => {
                self.set_query(cx, "");
                return Nav::Stay;
            }
            Button::X => {
                self.key(Button::Y);
                return Nav::Stay;
            }
            Button::B if self.in_results => {
                self.in_results = false;
                return Nav::Stay;
            }
            Button::B => {
                let back = self.back;
                self.set_tab(cx, Tab::Source(back));
                return Nav::Stay;
            }
            Button::Select => return screens::open(ScreenId::S10d),
            _ => {}
        }
        if self.in_results {
            let (len, cols) = (self.hits(), self.cols.max(1));
            let focus = &mut self.results_scroll.focus;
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
                Button::A => {
                    let at = self.results_scroll.focus;
                    if at < self.results.len() {
                        let list = self.results.clone();
                        return self.watch_items(cx, &list, at);
                    }
                    let Some((kind, t)) = self.titles_found.get(at - self.results.len()).cloned()
                    else {
                        return Nav::Stay;
                    };
                    if let Some(url) = t.url.clone() {
                        // A user's item: its own address, as it is.
                        if self.play_title(cx, &t, url, Vec::new()) {
                            return screens::open(ScreenId::S09a);
                        }
                        return Nav::Stay;
                    }
                    // A series' chapters show on Séries; a movie plays.
                    if kind == VodKind::Series {
                        self.set_tab(cx, Tab::Source(IptvTab::Series));
                    }
                    self.load_meta(cx, kind, t, false);
                }
                _ => {}
            }
            return Nav::Stay;
        }
        if b == Button::Up && self.kb.selected().0 == 0 && self.hits() > 0 {
            self.in_results = true;
            self.results_scroll.clamp(self.hits());
            return Nav::Stay;
        }
        self.key(b);
        Nav::Stay
    }

    /// A button for the search's keyboard; the results follow the text.
    fn key(&mut self, b: Button) {
        let typed = self.kb.text().to_owned();
        let submitted = self.kb.handle(b).is_some();
        if self.kb.text() != typed {
            self.results_scroll = Scroll::default();
            self.filter();
        }
        if submitted && self.hits() > 0 {
            self.in_results = true;
        }
    }

    fn input_url(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::B => self.close_url(),
            Button::X => {
                self.url.handle(Button::Y);
            }
            Button::Start => self.save_url(cx),
            Button::A => {
                let (r, c) = self.url.selected();
                match self.url.rows()[r][c] {
                    Key::Cancel => self.close_url(),
                    Key::Submit => self.save_url(cx),
                    _ => {
                        self.url.handle(Button::A);
                    }
                }
            }
            Button::Select => return screens::open(ScreenId::S10d),
            other => {
                self.url.handle(other);
            }
        }
        Nav::Stay
    }

    fn input_guide(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let len = self.items.len();
        match b {
            Button::Up | Button::Down => {
                if len == 0 {
                    return Nav::Stay;
                }
                let at = self
                    .guide_programme(cx)
                    .map(|p| p.start.max(self.guide_from))
                    .unwrap_or_else(|| now_of(cx));
                self.guide_row = if b == Button::Up {
                    (self.guide_row + len - 1) % len
                } else {
                    (self.guide_row + 1) % len
                };
                self.guide_prog = self
                    .row_programmes(cx, self.guide_row)
                    .iter()
                    .position(|p| p.start <= at && p.stop > at)
                    .unwrap_or(0);
            }
            Button::Right => {
                let n = self.row_programmes(cx, self.guide_row).len();
                if self.guide_prog + 1 < n {
                    self.guide_prog += 1;
                } else if self.guide_from + GUIDE_STEP < hour_floor(now_of(cx)) + epg::EPG_WINDOW {
                    self.guide_from += GUIDE_STEP;
                    self.guide_prog = self
                        .row_programmes(cx, self.guide_row)
                        .len()
                        .saturating_sub(1);
                }
            }
            Button::Left => {
                if self.guide_prog > 0 {
                    self.guide_prog -= 1;
                } else if self.guide_from > hour_floor(now_of(cx)) - epg::EPG_BACK {
                    self.guide_from -= GUIDE_STEP;
                    self.guide_prog = 0;
                }
            }
            Button::A => {
                let list = self.items.clone();
                let at = self.guide_row;
                return self.watch_items(cx, &list, at);
            }
            Button::Y => self.reload(cx),
            Button::B => {
                self.view = View::Items;
                self.items_scroll.focus = self.guide_row;
                self.look(cx);
            }
            Button::L => self.step_tab(cx, -1),
            Button::R => self.step_tab(cx, 1),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10d),
            Button::X => {}
        }
        Nav::Stay
    }

    fn input_items(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let len = self.items.len();
        match b {
            Button::Up => {
                self.items_scroll.step(len, -1);
                self.look(cx);
            }
            Button::Down => {
                self.items_scroll.step(len, 1);
                self.look(cx);
            }
            // Right on a channel: its guide (owner's decision 8).
            Button::Right if len > 0 => self.open_guide(cx),
            Button::A => {
                let list = self.items.clone();
                let at = self.items_scroll.focus;
                return self.watch_items(cx, &list, at);
            }
            Button::X => self.favorite(cx),
            Button::Y => self.reload(cx),
            Button::B => {
                self.view = if matches!(self.opened, Some(Opened::List(_))) {
                    View::Lists
                } else {
                    View::Groups
                };
                self.opened = None;
                self.items.clear();
            }
            Button::L => self.step_tab(cx, -1),
            Button::R => self.step_tab(cx, 1),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10d),
            Button::Left | Button::Right => {}
        }
        Nav::Stay
    }

    fn input_lists(&mut self, b: Button, cx: &mut Cx) -> Nav {
        if !matches!(self.modal, ListModal::None) {
            self.input_list_modal(b, cx);
            return Nav::Stay;
        }
        let len = self.user.len() + 1;
        match b {
            // X on an address: Editar endereço, Renomear, Apagar.
            Button::X => {
                if let Some((list, url, label)) = self.focused_address() {
                    self.modal = ListModal::Menu {
                        list,
                        url,
                        label,
                        focus: MENU_EDIT,
                        top: Cell::new(0),
                    };
                }
            }
            Button::Up => {
                self.lists_scroll.step(len, -1);
            }
            Button::Down => {
                self.lists_scroll.step(len, 1);
            }
            Button::A if self.lists_scroll.focus == 0 => self.view = View::Url,
            Button::A => self.open_list(cx, self.lists_scroll.focus - 1),
            Button::Y => self.reload(cx),
            Button::B => return Nav::Pop,
            Button::L | Button::Left => self.step_tab(cx, -1),
            Button::R | Button::Right => self.step_tab(cx, 1),
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10d),
        }
        Nav::Stay
    }

    fn input_groups(&mut self, b: Button, cx: &mut Cx) -> Nav {
        let len = self.groups.len();
        match b {
            Button::Up => {
                self.groups_scroll.step(len, -1);
            }
            Button::Down => {
                self.groups_scroll.step(len, 1);
            }
            Button::A => {
                if let Some(g) = self.groups.get(self.groups_scroll.focus) {
                    let key = g.key.clone();
                    self.open_group(cx, &key);
                }
            }
            // `iptv`: X, L1/R1 and Left/Right change the source.
            Button::X | Button::R | Button::Right => self.step_tab(cx, 1),
            Button::L | Button::Left => self.step_tab(cx, -1),
            Button::Y => self.reload(cx),
            Button::B => return Nav::Pop,
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10d),
        }
        Nav::Stay
    }

    /// The open +18 tab: what its content asks.
    fn input_adult(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match self.browser.input(b, cx) {
            adult::Act::None => {}
            adult::Act::Tab(step) => self.step_tab(cx, step),
            adult::Act::Pop => return Nav::Pop,
            adult::Act::Options => return screens::open(ScreenId::S10d),
            adult::Act::Toggle => screens::command(cx, Command::Toggle),
        }
        Nav::Stay
    }

    fn input_other(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            // S12h: the PIN of an open section, or the way in.
            Button::A => {
                self.ask_pin = false;
                return if cx.prefs.adult.open() {
                    adult::ask_on_open(cx).unwrap_or(Nav::Stay)
                } else {
                    adult::start_unlock(cx, false)
                };
            }
            Button::L | Button::Left | Button::X => self.step_tab(cx, -1),
            Button::R | Button::Right => self.step_tab(cx, 1),
            Button::B => return Nav::Pop,
            Button::Start => screens::command(cx, Command::Toggle),
            Button::Select => return screens::open(ScreenId::S10d),
            _ => {}
        }
        Nav::Stay
    }

    // ---------- drawing ----------

    fn draw_top(&self, f: &mut Frame, cx: &Cx) -> Result<i32, String> {
        let (crumb, title) = match self.view {
            View::Items => match &self.opened {
                Some(Opened::List(i)) => (
                    cx.t("player.iptv.tab_mine"),
                    self.user
                        .get(*i)
                        .map(|l| l.0.label.clone())
                        .unwrap_or_default(),
                ),
                Some(Opened::Group(key)) => (
                    cx.t("player.title.iptv"),
                    self.groups
                        .iter()
                        .find(|g| g.key == *key)
                        .map(|g| self.group_name(cx, g))
                        .unwrap_or_default(),
                ),
                None => (cx.t("player.crumb.home"), cx.t("player.title.iptv")),
            },
            View::Guide => (cx.t("player.title.iptv"), cx.t("player.iptv.guide")),
            View::Url if self.editing.is_some() => {
                (cx.t("player.iptv.tab_mine"), cx.t("player.iptv.edit"))
            }
            View::Url => (cx.t("player.iptv.tab_mine"), cx.t("player.iptv.add")),
            View::Search => (cx.t("player.title.iptv"), cx.t("player.title.search")),
            View::Vod => (cx.t("player.title.iptv"), tab_label(cx, self.tab)),
            View::Episodes => (tab_label(cx, self.tab), String::new()),
            View::AdultOpen => self.browser.title(cx),
            _ => (cx.t("player.crumb.home"), cx.t("player.title.iptv")),
        };
        chrome::top_bar(f, cx, Some(&crumb), &title)?;
        if matches!(self.view, View::Url | View::Search)
            || (self.view == View::AdultOpen && !self.browser.tabs())
        {
            return Ok(cx.m.top_h);
        }
        let tabs: Vec<chrome::Tab> = TABS
            .iter()
            .map(|t| match t {
                Tab::Search => chrome::Tab::Icon(Glyph::Search),
                Tab::Source(IptvTab::Adult) => {
                    let lock = if adult::adult_visible(cx) {
                        icons::LOCK_OPEN
                    } else {
                        icons::LOCK
                    };
                    chrome::Tab::Marked(lock, tab_label(cx, *t))
                }
                t => chrome::Tab::Text(tab_label(cx, *t)),
            })
            .collect();
        let active = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
        chrome::tabs(f, cx, &tabs, active)
    }

    /// `.ip`: the list and the side column (220, gap 16); square: the
    /// side above the list.
    fn split(&self, cx: &Cx, top: i32, side_h: i32) -> (Rect, Rect) {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let gap = m.px(16.);
        if m.class == Class::Square {
            let list_top = top + side_h + gap;
            (
                Rect::new(
                    left,
                    list_top,
                    (right - left) as u32,
                    (bottom - list_top).max(1) as u32,
                ),
                Rect::new(left, top, (right - left) as u32, side_h.max(1) as u32),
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
                    (bottom - top).max(1) as u32,
                ),
            )
        }
    }

    fn rows_fit(cx: &Cx, area: Rect) -> usize {
        let m = cx.m;
        let pitch = m.row2_h + m.row_gap;
        ((area.height() as i32 + m.px(8.) + m.row_gap) / pitch.max(1)).max(1) as usize
    }

    fn draw_groups(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        if self.groups.is_empty() {
            return self.draw_empty(f, cx, (top, bottom));
        }
        let square = m.class == Class::Square;
        // `.gg`: two by two logos of 50 high (70 wide in square: 1.4).
        let tile_h = m.px(50.);
        let name_h = line_h(m.small_px) as i32;
        let gg_h = 2 * (tile_h + m.px(4.) + name_h) + m.px(8.);
        let (list, side) = self.split(cx, top, gg_h);
        let lines = Self::rows_fit(cx, list);
        let first = self.groups_scroll.view(self.groups.len(), 1, lines);
        let last = self.groups.len().min(first + lines);
        let pitch = m.row2_h + m.row_gap;
        let mut y = list.y();
        for i in first..last {
            let g = &self.groups[i];
            let name = self.group_name(cx, g);
            let count = cx.i18n.plural(
                "player.count.channels",
                g.count as f64,
                &[("count", &g.count.to_string())],
            );
            let (svg, color) = group_look(g);
            let mut row = Row::new(&name);
            row.sub = Some(&count);
            row.lead = Lead::Tile(color, Icon::Svg(svg));
            row.trail = Trail::Chevron;
            row.focus = i == self.groups_scroll.focus;
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        // The focused group's first four channels.
        let Some(g) = self.groups.get(self.groups_scroll.focus) else {
            return Ok(());
        };
        let chs: Vec<&Channel> = iptv::channels_of(&self.all, &g.key, &cx.iptv_favorites)
            .into_iter()
            .take(4)
            .collect();
        let caps_st = caps_style(cx);
        let caps = self.group_name(cx, g).to_uppercase();
        let (grid, caps_at) = if square {
            // `.sq .prev`: a row, the caps then the grid (gap 14).
            let cw = (f.measure(&caps, caps_st) as i32 + 1).min(side.width() as i32 / 3);
            let gx = side.x() + cw + m.px(14.);
            let gw = (m.px(78.) * 2 + m.px(8.)).min(side.right() - gx);
            (
                Rect::new(gx, side.y(), gw as u32, gg_h as u32),
                (
                    side.x(),
                    side.y() + gg_h / 2 - line_h(caps_st.size) as i32 / 2,
                    cw,
                ),
            )
        } else {
            let ch = line_h(caps_st.size) as i32;
            (
                Rect::new(
                    side.x(),
                    side.y() + ch + m.px(8.),
                    side.width(),
                    gg_h as u32,
                ),
                (side.x(), side.y(), side.width() as i32),
            )
        };
        ui::line(f, &caps, caps_st, caps_at.0, caps_at.1, caps_at.2)?;
        let gap = m.px(8.);
        let cell_w = (grid.width() as i32 - gap) / 2;
        let name_st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        for (n, ch) in chs.iter().enumerate() {
            let col = (n % 2) as i32;
            let line = (n / 2) as i32;
            let x = grid.x() + col * (cell_w + gap);
            let y = grid.y() + line * (tile_h + m.px(4.) + name_h + gap);
            let (mark, color) = logo_of(ch);
            ui::logo(
                f,
                cx,
                Rect::new(x, y, cell_w as u32, tile_h as u32),
                &Logo {
                    mark: &mark,
                    color,
                    url: ch.logo.as_deref(),
                },
                m.px(15.) as u16,
            )?;
            let name = ellipsize(f, &ch.name, name_st, cell_w);
            ui::line_centered(f, &name, name_st, x, y + tile_h + m.px(4.), cell_w)?;
        }
        Ok(())
    }

    /// A channel's second line: the programme on now with its start
    /// ("14:00 Cartão Verde"), else its group.
    fn channel_sub(&self, cx: &Cx, ch: &Channel) -> String {
        match self.now_next(cx, ch).0 {
            Some(p) => format!("{} {}", clock(p.start), p.title),
            None => ch.group.clone(),
        }
    }

    fn draw_items(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        if self.items.is_empty() {
            let hint = cx.t("player.iptv.empty_hint");
            return ui::empty(
                f,
                cx,
                (top, bottom),
                &cx.t("player.iptv.empty"),
                Some(&hint),
            );
        }
        let square = m.class == Class::Square;
        let scr_w = if square { m.px(240.) } else { m.px(SIDE_W) };
        let scr_h = scr_w * 9 / 16;
        let (list, side) = self.split(cx, top, scr_h);
        let lines = Self::rows_fit(cx, list);
        let first = self.items_scroll.view(self.items.len(), 1, lines);
        let last = self.items.len().min(first + lines);
        let pitch = m.row2_h + m.row_gap;
        let mut y = list.y();
        let playing = cx
            .now_playing
            .as_ref()
            .filter(|s| s.kind == Some(Kind::Stream) && !s.stopped)
            .and_then(|s| s.item.as_ref())
            .map(|i| i.path.clone());
        for i in first..last {
            let ch = &self.items[i];
            let sub = self.channel_sub(cx, ch);
            let (mark, color) = logo_of(ch);
            let mut row = Row::new(&ch.name);
            row.sub = (!sub.is_empty()).then_some(sub.as_str());
            row.lead = Lead::Wide(
                Logo {
                    mark: &mark,
                    color,
                    url: ch.logo.as_deref(),
                },
                40.,
            );
            row.focus = i == self.items_scroll.focus;
            row.playing = playing.as_deref() == Some(ch.url.as_str());
            if cx.iptv_favorites.contains(&ch.url) {
                row.trail = Trail::Star;
            }
            ui::row(
                f,
                cx,
                Rect::new(list.x(), y, list.width(), m.row2_h as u32),
                &row,
            )?;
            y += pitch;
        }
        self.draw_preview(f, cx, side, scr_w, scr_h, square)
    }

    /// `.prev`: the channel's screen (its logo on its colour, "AO VIVO"),
    /// its name, the programme's progress, now and next.
    fn draw_preview(
        &self,
        f: &mut Frame,
        cx: &Cx,
        side: Rect,
        scr_w: i32,
        scr_h: i32,
        square: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        let Some(ch) = self.items.get(self.items_scroll.focus) else {
            return Ok(());
        };
        let scr = Rect::new(side.x(), side.y(), scr_w as u32, scr_h as u32);
        let (mark, color) = logo_of(ch);
        let dark = |c: u8| (u16::from(c) * 2 / 5) as u8;
        f.fill(
            scr,
            14. * m.scale,
            Rgba {
                r: dark(color.r),
                g: dark(color.g),
                b: dark(color.b),
                a: 0xFF,
            },
        )?;
        let lh = scr_h * 2 / 5;
        let lw = lh * 7 / 5;
        ui::logo(
            f,
            cx,
            Rect::new(
                scr.center().x() - lw / 2,
                scr.center().y() - lh / 2 + m.px(6.),
                lw as u32,
                lh as u32,
            ),
            &Logo {
                mark: &mark,
                color,
                url: ch.logo.as_deref(),
            },
            m.px(20.) as u16,
        )?;
        let live = cx.t("player.video.live");
        radio_screen::pill(
            f,
            cx,
            &live,
            true,
            scr.x() + m.px(8.),
            scr.y() + m.px(8.) + m.px(11.),
        )?;
        // The texts: under the screen, or beside it when square.
        let (x, mut y, w) = if square {
            let x = scr.right() + m.px(14.);
            (x, scr.y(), side.right() - x)
        } else {
            (side.x(), scr.bottom() + m.px(8.), side.width() as i32)
        };
        let h2 = Style {
            face: Face::Semibold,
            size: tpx(cx, 18.),
            color: cx.theme.text,
            tracking: (-0.01 * f32::from(tpx(cx, 18.)) * 64.).round() as i16,
        };
        let shown = self
            .preview
            .as_ref()
            .filter(|p| p.url == ch.url)
            .cloned()
            .unwrap_or(Preview {
                url: ch.url.clone(),
                now: None,
                next: None,
            });
        let tm = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let now_st = style(Face::Regular, m.hint_px, cx.theme.text);
        let line_hh = line_h(tm.size) as i32;
        let bar_h = m.px(4.);
        let total = line_h(h2.size) as i32
            + m.px(4.)
            + m.px(3.)
            + bar_h
            + m.px(4.)
            + 2 * line_hh
            + m.px(4.);
        if square {
            y = scr.y() + (scr_h - total) / 2;
        }
        y += ui::line(f, &ch.name, h2, x, y, w)? + m.px(4.);
        // `.epgr .bar`: the programme's part gone.
        let bar_w = if square { w.min(m.px(164.)) } else { w };
        let part = shown.now.as_ref().map_or(0., |p| progress(p, now_of(cx)));
        let bar = Rect::new(x, y + m.px(3.), bar_w.max(1) as u32, bar_h as u32);
        f.fill(bar, bar_h as f32 / 2., white(0x2E))?;
        let filled = (bar_w as f32 * part).round() as i32;
        if filled > 0 {
            f.fill(
                Rect::new(bar.x(), bar.y(), filled as u32, bar_h as u32),
                bar_h as f32 / 2.,
                cx.theme.highlight_bg,
            )?;
        }
        y += m.px(3.) + bar_h + m.px(4.) + m.px(4.);
        let tm_w = m.px(44.) + m.px(8.);
        for (p, st) in [(shown.now.as_ref(), now_st), (shown.next.as_ref(), tm)] {
            let Some(p) = p else {
                continue;
            };
            ui::line(f, &clock(p.start), tm, x, y, m.px(44.))?;
            ui::line(f, &p.title, st, x + tm_w, y, (w - tm_w).max(1))?;
            y += line_hh + m.px(4.);
        }
        Ok(())
    }

    fn draw_guide(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        if self.items.is_empty() {
            return ui::empty(f, cx, (top, bottom), &cx.t("player.iptv.empty"), None);
        }
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let chan_w = m.px(56.);
        let gap = m.px(6.);
        let grid_x = left + chan_w + gap;
        let grid_w = right - grid_x;
        // `.ru`: Hoje, then the half hours; the now marker.
        let ru_st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let ru_h = m.px(20.);
        let ru_mid = top + ru_h / 2;
        chrome::label(f, &cx.t("player.iptv.today"), ru_st, left, ru_mid)?;
        let span = GUIDE_SPAN.as_secs_f32();
        let x_of = |t: SystemTime| {
            let s = t
                .duration_since(self.guide_from)
                .map_or(0., |d| d.as_secs_f32())
                .min(span);
            grid_x + (grid_w as f32 * s / span).round() as i32
        };
        // The ruler's columns start at the logos' edge (`.ru`: 56 and four
        // equal columns); the half hour now is in shows the clock instead
        // of its time (`.nowm`, 4 in).
        let line = white(0x24);
        let now = now_of(cx);
        let end = self.guide_from + GUIDE_SPAN;
        let col_w = (right - left - chan_w) / 4;
        for k in 0..4u64 {
            let t = self.guide_from + Duration::from_secs(k * 1800);
            let x = left + chan_w + k as i32 * col_w;
            f.fill(
                Rect::new(x, top, m.px(1.).max(1) as u32, ru_h as u32),
                0.,
                line,
            )?;
            let here = now >= t && now < t + Duration::from_secs(1800) && now < end;
            if !here {
                chrome::label(f, &clock(t), ru_st, x + m.px(6.), ru_mid)?;
                continue;
            }
            let st = style(Face::Bold, m.small_px, white(0xFF));
            let text = clock(now);
            let w = f.measure(&text, st) as i32 + 2 * m.px(6.);
            let h = m.px(20.);
            let mx = x + m.px(4.);
            f.fill(
                Rect::new(mx, ru_mid - h / 2, w as u32, h as u32),
                h as f32 / 2.,
                radio_screen::DANGER,
            )?;
            chrome::label(f, &text, st, mx + m.px(6.), ru_mid)?;
        }
        // `.rows`: 44 high, 6 apart.
        let rows_top = top + ru_h + m.px(6.);
        let row_h = m.px(44.);
        let pitch = row_h + gap;
        let lines = (((bottom - rows_top) + gap) / pitch).max(1) as usize;
        if self.guide_row < self.guide_top {
            self.guide_top = self.guide_row;
        } else if self.guide_row >= self.guide_top + lines {
            self.guide_top = self.guide_row + 1 - lines;
        }
        self.guide_top = self.guide_top.min(self.items.len().saturating_sub(lines));
        let pb_st = style(Face::Semibold, m.hint_px, cx.theme.text);
        let dim = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let last = self.items.len().min(self.guide_top + lines);
        for (n, i) in (self.guide_top..last).enumerate() {
            let y = rows_top + n as i32 * pitch;
            let ch = &self.items[i];
            let (mark, color) = logo_of(ch);
            let lh = m.px(36.);
            ui::logo(
                f,
                cx,
                Rect::new(left, y + (row_h - lh) / 2, chan_w as u32, lh as u32),
                &Logo {
                    mark: &mark,
                    color,
                    url: ch.logo.as_deref(),
                },
                m.px(if mark.chars().count() > 3 { 14. } else { 15. }) as u16,
            )?;
            let progs = self.row_programmes(cx, i);
            if progs.is_empty() {
                let r = Rect::new(
                    grid_x + m.px(2.),
                    y,
                    (grid_w - m.px(4.)) as u32,
                    row_h as u32,
                );
                f.panel(r, 10. * m.scale, (rgb(0x1C1C22), white(0x14), None))?;
                ui::line(
                    f,
                    &cx.t("player.iptv.no_guide"),
                    dim,
                    r.x() + m.px(8.),
                    y + row_h / 2 - line_h(dim.size) as i32 / 2,
                    r.width() as i32 - m.px(16.),
                )?;
                continue;
            }
            for (j, p) in progs.iter().enumerate() {
                let (a, b) = (x_of(p.start.max(self.guide_from)), x_of(p.stop.min(end)));
                let r = Rect::new(
                    a + m.px(2.),
                    y,
                    (b - a - m.px(4.)).max(1) as u32,
                    row_h as u32,
                );
                let focus = i == self.guide_row && j == self.guide_prog;
                let on = p.start <= now && p.stop > now;
                let fill = if focus {
                    rgb(0x3A3A44)
                } else if on {
                    rgb(0x2A2A33)
                } else {
                    rgb(0x1C1C22)
                };
                f.panel(r, 10. * m.scale, (fill, white(0x14), None))?;
                if focus {
                    ui::ring(f, cx, r, 10. * m.scale, 2.)?;
                }
                let tw = r.width() as i32 - 2 * m.px(8.);
                if tw > m.px(12.) {
                    let fits = ellipsize(f, &p.title, pb_st, tw);
                    ui::line(
                        f,
                        &fits,
                        pb_st,
                        r.x() + m.px(8.),
                        y + row_h / 2 - line_h(pb_st.size) as i32 / 2,
                        tw,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn draw_lists(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let list = Rect::new(
            m.pad,
            top,
            (m.w as i32 - 2 * m.pad) as u32,
            (bottom - top).max(1) as u32,
        );
        let rows = self.list_rows(cx);
        let lines = Self::rows_fit(cx, list);
        let first = self.lists_scroll.view(rows.len(), 1, lines);
        let last = rows.len().min(first + lines);
        let mut y = list.y();
        for i in first..last {
            let (title, sub) = &rows[i];
            let mut row = Row::new(title);
            let h = if i == 0 {
                row.lead = Lead::Tile(rgb(0x0A84FF), Icon::Svg(icons::PLUS));
                m.row_h
            } else {
                let file = self.user[i - 1].0.file;
                row.sub = Some(sub);
                row.lead = if file {
                    Lead::Tile(rgb(0x8E8E93), Icon::Svg(icons::FILE_TEXT))
                } else {
                    Lead::Tile(rgb(0x30B0C7), Icon::Svg(icons::LIST_VIDEO))
                };
                row.trail = Trail::Chevron;
                m.row2_h
            };
            row.focus = i == self.lists_scroll.focus;
            ui::row(f, cx, Rect::new(list.x(), y, list.width(), h as u32), &row)?;
            y += h + m.row_gap;
        }
        self.draw_list_modal(f, cx, &rows)
    }

    /// S12f's actions over the lists: the menu (s16f's card), the name
    /// sheet (s16h's), the delete question (s16g's dialog).
    fn draw_list_modal(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rows: &[(String, String)],
    ) -> Result<(), String> {
        match &self.modal {
            ListModal::None => Ok(()),
            ListModal::Menu {
                list, focus, top, ..
            } => {
                let (title, sub) = rows
                    .get(list + 1)
                    .map_or(("", ""), |(t, s)| (t.as_str(), s.as_str()));
                let line = |key: &str, svg: &'static str, danger: bool| MenuLine {
                    label: cx.t(key),
                    icon: Icon::Svg(svg),
                    danger,
                    dim: false,
                };
                let lines = [
                    line("player.iptv.act_edit", icons::LINK, false),
                    line("player.iptv.act_rename", icons::PENCIL, false),
                    line("player.iptv.act_delete", icons::TRASH, true),
                ];
                draw_menu(f, cx, (title, sub), &lines, *focus, top)
            }
            ListModal::Rename { kb, .. } => {
                draw_sheet(f, cx, kb, &cx.t("player.iptv.rename_title"), None)
            }
            ListModal::Delete { label, ok, .. } => {
                let text = cx
                    .i18n
                    .format("player.iptv.delete_text", &[("name", label)]);
                ui::ask(
                    f,
                    cx,
                    &ui::Ask {
                        glyph: Glyph::Trash,
                        title: &cx.t("player.iptv.delete_title"),
                        text: &text,
                        action: &cx.t("player.iptv.act_delete"),
                    },
                    *ok,
                )
            }
        }
    }

    /// `.ue`: the caption, the field, the keyboard at the bottom.
    fn draw_url(&self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h - m.px(4.);
        let key_h = if m.class == Class::Square {
            m.px(40.)
        } else {
            m.px(32.)
        };
        let kb_top = crate::screens::search::keyboard_sized(
            f,
            cx,
            &self.url,
            bottom,
            &cx.t("player.hint.save"),
            key_h,
        )?;
        let field_h = m.px(40.);
        let field_top = kb_top - m.px(8.) - field_h;
        let caps_st = caps_style(cx);
        let ch = line_h(caps_st.size) as i32;
        ui::line(
            f,
            &cx.t("player.iptv.address").to_uppercase(),
            caps_st,
            m.pad,
            field_top - m.px(8.) - ch,
            m.w as i32 - 2 * m.pad,
        )?;
        crate::screens::search::url_field(f, cx, self.url.text(), field_top)?;
        Ok(())
    }

    fn draw_search(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        self.cols = if m.class == Class::Square { 1 } else { 2 };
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
        if self.hits() == 0 {
            let key = if self.kb.text().trim().is_empty() {
                "player.iptv.search_hint"
            } else {
                "player.search.none"
            };
            let hint = cx.t(key);
            let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
            let h = line_h(st.size) as i32;
            return ui::line_centered(f, &hint, st, m.pad, (res_top + res_bottom - h) / 2, width)
                .map(|_| ());
        }
        let cols = self.cols;
        let (gap_y, gap_x) = (m.px(6.), m.px(10.));
        let cell_w = (width - gap_x * (cols as i32 - 1)) / cols as i32;
        let pitch = m.row2_h + gap_y;
        let lines = (((res_bottom - res_top + gap_y) / pitch).max(1)) as usize;
        let hits = self.hits();
        let first = self.results_scroll.view(hits, cols, lines) * cols;
        let first = first.min(hits);
        let last = hits.min(first + lines * cols);
        for at in first..last {
            let n = at - first;
            let col = (n % cols) as i32;
            let line = (n / cols) as i32;
            let rect = Rect::new(
                m.pad + col * (cell_w + gap_x),
                res_top + line * pitch,
                cell_w as u32,
                m.row2_h as u32,
            );
            let focus = self.in_results && at == self.results_scroll.focus;
            let Some(ch) = self.results.get(at) else {
                // A movie or series (F099): its title, its tab's name.
                let (kind, t) = &self.titles_found[at - self.results.len()];
                let tab = match kind {
                    VodKind::Movies => IptvTab::Movies,
                    VodKind::Series => IptvTab::Series,
                };
                let sub = match t.year {
                    Some(y) => format!("{} · {y}", tab_label(cx, Tab::Source(tab))),
                    None => tab_label(cx, Tab::Source(tab)),
                };
                let mark = channel_mark(&t.title);
                let mut row = Row::new(&t.title);
                row.sub = Some(sub.as_str());
                row.lead = Lead::Wide(
                    Logo {
                        mark: &mark,
                        color: tint(&t.title),
                        url: (!t.poster.is_empty()).then_some(t.poster.as_str()),
                    },
                    32.,
                );
                row.fill = Some(white(0x0D));
                row.focus = focus;
                ui::row(f, cx, rect, &row)?;
                continue;
            };
            let now = self.now_next(cx, ch).0.map(|p| p.title.clone());
            let sub = match (ch.group.is_empty(), now) {
                (false, Some(t)) => format!("{} · {t}", ch.group),
                (true, Some(t)) => t,
                (_, None) => ch.group.clone(),
            };
            let (mark, color) = logo_of(ch);
            let mut row = Row::new(&ch.name);
            row.sub = (!sub.is_empty()).then_some(sub.as_str());
            row.lead = Lead::Wide(
                Logo {
                    mark: &mark,
                    color,
                    url: ch.logo.as_deref(),
                },
                32.,
            );
            row.fill = Some(white(0x0D));
            row.focus = focus;
            ui::row(f, cx, rect, &row)?;
        }
        Ok(())
    }

    /// The locked +18 tab (s12h): its lock, a title, the text, one button.
    fn draw_state(&self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let bottom = cx.m.h as i32 - cx.m.foot_h;
        let (icon, tint, title, button) = (
            icons::LOCK,
            cx.theme.danger,
            "player.iptv.adult_locked",
            cx.t("player.iptv.unlock"),
        );
        let lines = [(locked_hint(cx), false)];
        state_panel(
            f,
            cx,
            (top, bottom),
            &StatePanel {
                icon,
                tint,
                icon_ref: 64.,
                title: &cx.t(title),
                lines: &lines,
                button: &button,
            },
        )
    }

    fn draw_empty(&self, f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
        let (title, hint) = if self.failed() {
            ("player.iptv.failed", Some("player.iptv.failed_hint"))
        } else if self.loading() {
            ("player.iptv.loading", None)
        } else {
            ("player.iptv.none", Some("player.iptv.empty_hint"))
        };
        let hint = hint.map(|k| cx.t(k));
        ui::empty(f, cx, area, &cx.t(title), hint.as_deref())
    }
}

/// The locked +18 tab's line (S12h): who it is for or, while the PIN is
/// closed after three wrong ones, the time left (a toast lasts 2.5 s; A on
/// Desbloquear says it again).
pub fn locked_hint(cx: &Cx) -> String {
    match cx.prefs.adult.blocked_for(crate::prefs::now_secs()) {
        Some(secs) => cx
            .i18n
            .format("player.pin.blocked", &[("secs", &secs.to_string())]),
        None => cx.t("player.iptv.adult_locked_hint"),
    }
}

/// What an empty category (s12l) or the locked +18 tab (s12h) says.
pub(crate) struct StatePanel<'a> {
    pub icon: &'static str,
    pub tint: Rgba,
    /// The icon's circle, in reference px (s12l 60, s12h 64).
    pub icon_ref: f32,
    pub title: &'a str,
    /// Its lines; `true` for the monospace one (a folder).
    pub lines: &'a [(String, bool)],
    /// The focused button; none when empty.
    pub button: &'a str,
}

/// `p` centered in `area` (top, bottom): the icon in its tinted circle,
/// the title, the wrapped lines, one focused button.
pub(crate) fn state_panel(
    f: &mut Frame,
    cx: &Cx,
    (top, bottom): (i32, i32),
    p: &StatePanel,
) -> Result<(), String> {
    let m = cx.m;
    let h1 = Style {
        face: Face::Bold,
        size: tpx(cx, 22.),
        color: cx.theme.text,
        tracking: (-0.02 * f32::from(tpx(cx, 22.)) * 64.).round() as i16,
    };
    let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
    let mono = style(Face::Mono, m.hint_px, cx.theme.text);
    let width = m.px(460.).min(m.w as i32 - 2 * m.pad);
    let mut wrapped: Vec<(String, Style)> = Vec::new();
    for (l, is_mono) in p.lines {
        let st = if *is_mono { mono } else { sub };
        for w in ui::wrap(f, l, st, width, 3) {
            wrapped.push((w, st));
        }
    }
    let ic = m.px(p.icon_ref);
    let gap = m.px(8.);
    let lh = line_h(sub.size) as i32;
    let h1_h = line_h(h1.size) as i32;
    let btn_h = if p.button.is_empty() { 0 } else { m.px(40.) };
    let total = ic
        + m.px(2.)
        + gap
        + h1_h
        + gap
        + wrapped.len() as i32 * (lh + m.px(2.))
        + gap
        + m.px(6.)
        + btn_h;
    let x = (m.w as i32 - width) / 2;
    let mut y = top + ((bottom - top) - total).max(0) / 2;
    let cx0 = m.w as i32 / 2;
    let c = Rect::new(cx0 - ic / 2, y, ic as u32, ic as u32);
    f.fill(c, ic as f32 / 2. - 0.5, Rgba { a: 0x29, ..p.tint })?;
    ui::icon(
        f,
        Icon::Svg(p.icon),
        ui::square(cx0, y + ic / 2, ic * 7 / 15),
        p.tint,
    )?;
    y += ic + m.px(2.) + gap;
    ui::line_centered(f, p.title, h1, x, y, width)?;
    y += h1_h + gap;
    for (l, st) in &wrapped {
        ui::line_centered(f, l, *st, x, y, width)?;
        y += lh + m.px(2.);
    }
    y += gap + m.px(6.);
    if p.button.is_empty() {
        return Ok(());
    }
    // `.btn.pri.focus`.
    let label = style(Face::Semibold, tpx(cx, 16.), rgb(0x000000));
    let bw = f.measure(p.button, label) as i32 + 2 * m.px(18.);
    let r = Rect::new(cx0 - bw / 2, y, bw as u32, btn_h as u32);
    f.fill(r, btn_h as f32 / 2. - 0.5, cx.theme.text)?;
    ui::ring(f, cx, r, btn_h as f32 / 2., 2.)?;
    let llh = line_h(label.size);
    f.text(
        p.button,
        label,
        Rect::new(r.x(), r.center().y() - llh as i32 / 2, r.width(), llh),
        Align::Center,
    )
}

/// The search keyboard, its text at most [`MAX_QUERY`] characters.
fn search_keyboard(text: String) -> Keyboard {
    let mut kb = Keyboard::new(Mode::Search, text);
    kb.max = MAX_QUERY * 4;
    kb
}

/// How far `p` has gone at `now` (0 to 1).
fn progress(p: &Programme, now: SystemTime) -> f32 {
    let total = p
        .stop
        .duration_since(p.start)
        .map_or(0., |d| d.as_secs_f32());
    let gone = now.duration_since(p.start).map_or(0., |d| d.as_secs_f32());
    if total <= 0. {
        0.
    } else {
        (gone / total).clamp(0., 1.)
    }
}

/// `s` cut with an ellipsis to fit `width` (a programme's block).
fn ellipsize(f: &mut Frame, s: &str, st: Style, width: i32) -> String {
    if f.measure(s, st) as i32 <= width {
        return s.to_owned();
    }
    let mut out: String = s.to_owned();
    while !out.is_empty() {
        out.pop();
        let t = format!("{}…", out.trim_end());
        if f.measure(&t, st) as i32 <= width {
            return t;
        }
    }
    String::new()
}

pub(crate) fn rgb(c: u32) -> Rgba {
    Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 0xFF,
    }
}

/// A reference size at this scale, as the mock-ups' rem.
pub(crate) fn tpx(cx: &Cx, reference: f32) -> u16 {
    ((reference * cx.m.scale - 0.01).ceil() as u16).max(1)
}

/// `.caps`: 14, semibold, uppercase, letter-spacing .12em.
pub(crate) fn caps_style(cx: &Cx) -> Style {
    let size = tpx(cx, 14.);
    Style {
        face: Face::Semibold,
        size,
        color: cx.theme.text_secondary,
        tracking: (0.12 * f32::from(size) * 64.).round() as i16,
    }
}

impl Screen for IptvScreen {
    fn id(&self) -> ScreenId {
        match self.view {
            View::Groups => ScreenId::S12a,
            View::Locked => ScreenId::S12h,
            View::AdultOpen => self.browser.id(),
            View::Vod => match self.vod().map(|v| v.body(self.vod_loading())) {
                Some(Body::Shelf | Body::List) => ScreenId::S12d,
                _ => ScreenId::S12l,
            },
            View::Episodes => ScreenId::S12e,
            View::Items => ScreenId::S12b,
            View::Guide => ScreenId::S12c,
            View::Lists => ScreenId::S12f,
            View::Url => ScreenId::S12g,
            View::Search => ScreenId::S12k,
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        self.sync_adult(cx);
        let nav = match self.view {
            View::Search => self.input_search(b, cx),
            View::Url => self.input_url(b, cx),
            View::Guide => self.input_guide(b, cx),
            View::Items => self.input_items(b, cx),
            View::Lists => self.input_lists(b, cx),
            View::Groups => self.input_groups(b, cx),
            View::Vod | View::Episodes => self.input_vod(b, cx),
            View::Locked => self.input_other(b, cx),
            View::AdultOpen => self.input_adult(b, cx),
        };
        if std::mem::take(&mut self.ask_pin) && matches!(nav, Nav::Stay) {
            if let Some(ask) = adult::ask_on_open(cx) {
                return ask;
            }
        }
        nav
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.sync_adult(cx);
        self.dirty = false;
        let top = self.draw_top(f, cx)?;
        chrome::footer_with(f, cx, self.hints(), false)?;
        match self.view {
            View::Groups => self.draw_groups(f, cx, top)?,
            View::Items => self.draw_items(f, cx, top)?,
            View::Guide => self.draw_guide(f, cx, top)?,
            View::Lists => self.draw_lists(f, cx, top)?,
            View::Url => self.draw_url(f, cx)?,
            View::Search => self.draw_search(f, cx)?,
            View::Vod => {
                let loading = self.vod_loading();
                if let Some(v) = self.vod_mut() {
                    v.draw(f, cx, top, loading)?;
                }
            }
            View::Episodes => {
                if let Some(v) = self.vod_mut() {
                    v.draw_series(f, cx, top)?;
                }
            }
            View::Locked => self.draw_state(f, cx, top)?,
            View::AdultOpen => self.browser.draw(f, cx, top)?,
        }
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.view {
            View::Groups if self.failed() => FAILED_HINTS,
            View::Groups => HINTS,
            View::Items => CHANNEL_HINTS,
            View::Guide => GUIDE_HINTS,
            View::Lists => match &self.modal {
                ListModal::Menu { .. } => MENU_HINTS,
                ListModal::Rename { .. } => NAME_HINTS,
                ListModal::Delete { .. } => ui::ASK_HINTS,
                ListModal::None if self.focused_address().is_some() => ADDRESS_HINTS,
                ListModal::None => LIST_HINTS,
            },
            View::Url => URL_HINTS,
            View::Search => SEARCH_HINTS,
            View::Vod | View::Episodes => self
                .vod()
                .map_or(LIST_HINTS, |v| v.hints(self.vod_loading())),
            View::Locked => LOCKED_HINTS,
            View::AdultOpen => self.browser.hints(),
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn loading(&self) -> bool {
        !self.waiting.is_empty() || (self.view == View::AdultOpen && self.browser.loading())
    }

    fn touch(&mut self) {
        self.dirty = true;
        // Back from the player: a chapter may be watched now.
        self.watched_due = true;
    }

    fn playback(&mut self, _cx: &Cx) {
        if self.view == View::Items {
            self.dirty = true;
        }
    }

    fn wake_at(&self) -> Option<Instant> {
        if self.preview_due {
            return self.spacing.next().or_else(|| Some(Instant::now()));
        }
        self.loading().then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        self.take_results(cx);
        self.sync_adult(cx);
        if self.view == View::Locked {
            let left = cx.prefs.adult.blocked_for(crate::prefs::now_secs());
            if left != self.block_shown {
                self.block_shown = left;
                self.dirty = true;
            }
        }
        // Options › IPTV: another source, or what it asked for.
        let wanted = cx.iptv_tab;
        match self.tab {
            Tab::Source(t) if t != wanted => self.set_tab(cx, Tab::Source(wanted)),
            Tab::Search if self.back != wanted => self.set_tab(cx, Tab::Source(wanted)),
            _ => {}
        }
        match cx.iptv_request.take() {
            Some(IptvRequest::Search) => {
                if self.tab != Tab::Search {
                    self.set_tab(cx, Tab::Search);
                }
            }
            Some(IptvRequest::ClearSearch) => self.set_query(cx, ""),
            Some(IptvRequest::Refresh) => self.reload(cx),
            Some(IptvRequest::AddList) => {
                self.set_tab(cx, Tab::Source(IptvTab::Mine));
                self.view = View::Url;
            }
            None => {}
        }
        if self.preview_due && self.view == View::Items {
            self.look(cx);
        }
        if std::mem::take(&mut self.watched_due) {
            let urls: Option<Vec<String>> = self
                .vod()
                .and_then(Vod::series)
                .map(|s| s.episodes.iter().map(|e| e.url.clone()).collect());
            if let Some(urls) = urls {
                let watched = watched_of(cx, &urls);
                if let Some(v) = self.vod_mut() {
                    v.set_watched(watched);
                }
            }
        }
        if let Some(id) = self.go.take() {
            return screens::open(id);
        }
        if self.view == View::AdultOpen {
            if let Some(id) = self.browser.poll(cx) {
                return screens::open(id);
            }
        }
        if std::mem::take(&mut self.ask_pin) {
            if let Some(ask) = adult::ask_on_open(cx) {
                return ask;
            }
        }
        Nav::Stay
    }
}

/// The +18 tab's view as the gate stands.
fn adult_view(cx: &Cx) -> View {
    if adult::adult_visible(cx) {
        View::AdultOpen
    } else {
        View::Locked
    }
}

/// A list's host as S12f names it: without `www.`, a GitHub Pages site
/// by its owner ("iptv-org.github.io" is iptv-org).
pub fn short_host(host: &str) -> String {
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.strip_suffix(".github.io").unwrap_or(host).to_owned()
}
