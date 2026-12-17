//! The 18+ section's gate (F005, F102, F103; KPlayer's "Seção +18"): off
//! by default, it opens only after the consent (S03c) and the declaration
//! "Tenho 18 anos ou mais" (S03d, kept with its time in
//! `preferences.json`), and, with "Pedir PIN ao abrir", the PIN of four
//! directions once per app session (S22, [`crate::screens::pin`]).
//!
//! Nothing adult is shown anywhere but the +18 tab: the lists' adult
//! channels reach the screen only through [`crate::iptv::adult_channels`],
//! which asks for an [`AdultPass`], and only [`pass`] makes one, while the
//! section is open. Locking (Options › IPTV › Seção +18) hides it all at
//! once; favourites stay on disk.
//!
//! Open, the tab shows its content ([`AdultBrowser`]): the providers
//! (S12i), then a provider's sections and videos (S12j), from
//! [`crate::iptv::adult`] with the pass. Its videos play as owned streams
//! under the provider's name and are kept nowhere but in this session's
//! memory ([`Cx::adult`]).
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::iptv::adult::{
    self, AdultItem, PhOrder, PhQuery, Provider, Query, SxPath, XhPath, XvPath,
};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::prefs::{now_secs, AdultPrefs};
use crate::screens::home::Home;
use crate::screens::iptv::{caps_style, tpx};
use crate::screens::pin::PinStep;
use crate::screens::ui::{self, DialogFocus, Icon, Lead, Logo, Row, Scroll, Trail};
use crate::screens::{icons, Open};
use archr_ui::keyboard::{Key, Mode};
use archr_ui::kit::{Face, Keyboard, Rgba, Style};
use sdl2::rect::Rect;
use std::sync::Arc;

/// Whether the 18+ section shows: unlocked with the declaration and, with
/// "Pedir PIN ao abrir", the PIN entered in this session.
pub fn adult_visible(cx: &Cx) -> bool {
    let a = &cx.prefs.adult;
    a.open() && (!a.pin_on_open || cx.adult_pin_ok)
}

/// Proof that the section is open, asked by everything that hands out
/// adult items or reaches the providers. Only [`pass`] makes one (a
/// worker gets its own copy; locking cancels the workers).
#[derive(Clone)]
pub struct AdultPass(());

/// A pass while [`adult_visible`], none otherwise.
pub fn pass(cx: &Cx) -> Option<AdultPass> {
    adult_visible(cx).then_some(AdultPass(()))
}

/// The toast of a section closed after three wrong PINs.
pub fn say_blocked(cx: &mut Cx, secs: u64) {
    let text = cx
        .i18n
        .format("player.pin.blocked", &[("secs", &secs.to_string())]);
    cx.say(text);
}

/// The section closed by wrong PINs: a toast, and true.
fn blocked(cx: &mut Cx) -> bool {
    match cx.prefs.adult.blocked_for(now_secs()) {
        Some(secs) => {
            say_blocked(cx, secs);
            true
        }
        None => false,
    }
}

/// Where the way into the section was taken: the consent (S03c) and the
/// declaration (S03d) are drawn over it, as the PIN (S22) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateFrom {
    /// The locked +18 tab (S12h).
    Iptv,
    /// Options › IPTV › Seção +18 (S10d).
    Options,
}

/// The screen the gate's dialogs are drawn over; None: the home (a
/// capture of a dialog alone, as its mock-up).
pub fn gate_under(cx: &Cx) -> Option<GateFrom> {
    cx.adult_gate
}

/// Under a gate's dialog (its scrim comes with the dialog): the screen it
/// was opened from, as the PIN draws it. The +18 tab: IPTV's bar and the
/// locked panel; Options: its bar and the row's title.
pub(crate) fn draw_gate_under(f: &mut Frame, cx: &Cx, from: GateFrom) -> Result<(), String> {
    let m = cx.m;
    let bottom = m.h as i32 - m.foot_h;
    match from {
        GateFrom::Iptv => {
            chrome::top_bar(
                f,
                cx,
                Some(&cx.t("player.crumb.home")),
                &cx.t("player.title.iptv"),
            )?;
            let lines = [(crate::screens::iptv::locked_hint(cx), false)];
            crate::screens::iptv::state_panel(
                f,
                cx,
                (m.top_h, bottom),
                &crate::screens::iptv::StatePanel {
                    icon: icons::LOCK,
                    tint: cx.theme.danger,
                    icon_ref: 64.,
                    title: &cx.t("player.iptv.adult_locked"),
                    lines: &lines,
                    button: &cx.t("player.iptv.unlock"),
                },
            )
        }
        GateFrom::Options => {
            chrome::top_bar(
                f,
                cx,
                Some(&cx.t("player.title.options")),
                &cx.t("player.title.iptv"),
            )?;
            let h1 = Style {
                face: Face::Bold,
                size: ((22. * m.scale - 0.01).ceil() as u16).max(1),
                color: cx.theme.text,
                tracking: 0,
            };
            let lh = line_h(h1.size) as i32;
            ui::line_centered(
                f,
                &cx.t("player.opt.adult_section"),
                h1,
                m.pad,
                (m.top_h + bottom) / 2 - lh / 2,
                m.w as i32 - 2 * m.pad,
            )?;
            Ok(())
        }
    }
}

/// The way in (A on S12h, A on Options › IPTV › Seção +18): the PIN first
/// when one is set, then the consent (S03c) and the declaration (S03d).
pub fn start_unlock(cx: &mut Cx, from_options: bool) -> Nav {
    cx.adult_from_options = from_options;
    cx.adult_gate = Some(if from_options {
        GateFrom::Options
    } else {
        GateFrom::Iptv
    });
    if blocked(cx) {
        return Nav::Stay;
    }
    if cx.prefs.adult.pin.is_some() && !cx.adult_pin_ok {
        cx.pending = Some(Open::Pin(PinStep::Unlock));
        return Nav::Push(ScreenId::S22);
    }
    Nav::Push(ScreenId::S03c)
}

/// Options › IPTV › PIN da seção +18: on, the current PIN first (S22)
/// and the PIN goes; off, a new PIN (S22b, then again to confirm).
pub fn toggle_pin(cx: &mut Cx) -> Nav {
    cx.adult_from_options = true;
    if cx.prefs.adult.pin_on_open {
        if blocked(cx) {
            return Nav::Stay;
        }
        cx.pending = Some(Open::Pin(PinStep::Disable));
        return Nav::Push(ScreenId::S22);
    }
    cx.pending = Some(Open::Pin(PinStep::Define(
        crate::screens::pin::Finish::Options,
    )));
    Nav::Push(ScreenId::S22b)
}

/// The +18 tab opened while unlocked: the PIN when it is asked and was
/// not entered in this session (`None`: nothing to ask).
pub fn ask_on_open(cx: &mut Cx) -> Option<Nav> {
    let a = &cx.prefs.adult;
    if !a.open() || !a.pin_on_open || cx.adult_pin_ok {
        return None;
    }
    cx.adult_from_options = false;
    if blocked(cx) {
        return Some(Nav::Stay);
    }
    cx.pending = Some(Open::Pin(PinStep::Open));
    Some(Nav::Push(ScreenId::S22))
}

/// Locks the section again (no question): hidden everywhere at once, the
/// PIN kept, the declaration asked again next time.
pub fn lock(cx: &mut Cx) {
    let a = &mut cx.prefs.adult;
    a.unlocked = false;
    a.declared_18 = false;
    a.declared_at = None;
    cx.adult_pin_ok = false;
    // What the section fetched goes, and its stream stops when it is
    // what plays (or nothing is known to play).
    if let Some(url) = cx.adult.playing() {
        let ours = cx
            .now_playing
            .as_ref()
            .and_then(|s| s.item.as_ref())
            .is_none_or(|i| i.path == url);
        if ours {
            crate::screens::command(cx, archr_player_proto::Command::Stop);
        }
    }
    cx.adult.clear();
    // Options › IPTV › Fonte (and the IPTV screen, which follows it) is
    // never left on the section just locked: back to the default source.
    if cx.iptv_tab == crate::screens::iptv::IptvTab::Adult {
        cx.iptv_tab = crate::screens::iptv::IptvTab::Channels;
    }
    cx.save_prefs();
    cx.say(cx.t("player.iptv.adult_locked"));
}

/// Opens the section with the declaration made now; `pin` is the PIN to
/// keep (the toggle "Pedir PIN ao abrir" on) or none (off).
pub fn unlock(cx: &mut Cx, pin: Option<crate::prefs::PinHash>) {
    let failures = cx.prefs.adult.pin_failures;
    let until = cx.prefs.adult.pin_blocked_until;
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(now_secs()),
        pin_on_open: pin.is_some(),
        pin,
        pin_failures: failures,
        pin_blocked_until: until,
    };
    // The PIN was just entered or defined.
    cx.adult_pin_ok = true;
    cx.save_prefs();
    cx.say(cx.t("player.adult.unlocked"));
}

/// `controls.js`, `age` (the mock-up's footer: A, LR, B).
const AGE_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.confirm"),
    (Hint::LR, "player.hint.choose"),
    (Hint::B, "player.hint.back"),
];

/// The mock-up's amber (`shield-check`, #FF9F0A).
const AMBER: Rgba = Rgba {
    r: 0xFF,
    g: 0x9F,
    b: 0x0A,
    a: 0xFF,
};

/// S03d: "Confirme sua idade" over where the way in was taken
/// ([`gate_under`]; the home in a capture alone), two toggles ("Tenho 18 anos
/// ou mais", "Pedir PIN ao abrir") and Voltar / Confirmar. Up/Down move
/// between the two rows and the buttons; A or Left/Right turn a row's
/// toggle, Left/Right choose a button. Confirmar does nothing while the
/// 18+ toggle is off (a toast says why); with "Pedir PIN ao abrir" on and
/// no PIN yet it defines one first (S22b).
pub struct AgeScreen {
    home: Home,
    adult: bool,
    ask_pin: bool,
    focus: DialogFocus,
    dirty: bool,
}

impl AgeScreen {
    pub fn new(cx: &mut Cx) -> Self {
        AgeScreen {
            home: Home::under(cx),
            adult: false,
            ask_pin: cx.prefs.adult.pin_on_open && cx.prefs.adult.pin.is_some(),
            focus: DialogFocus::Toggle(0),
            dirty: true,
        }
    }

    fn confirm(&mut self, cx: &mut Cx) -> Nav {
        if !self.adult {
            cx.say(cx.t("player.age.need_18"));
            self.dirty = true;
            return Nav::Stay;
        }
        // A PIN set before: only who entered it may keep or drop it
        // (`--screen s03d` does not get past it).
        if cx.prefs.adult.pin.is_some() && !cx.adult_pin_ok {
            cx.pending = Some(Open::Pin(PinStep::Unlock));
            return Nav::Replace(ScreenId::S22);
        }
        match (self.ask_pin, cx.prefs.adult.pin.clone()) {
            (true, Some(pin)) => unlock(cx, Some(pin)),
            (true, None) => {
                cx.pending = Some(Open::Pin(PinStep::Define(
                    crate::screens::pin::Finish::Unlock,
                )));
                return Nav::Replace(ScreenId::S22b);
            }
            (false, _) => unlock(cx, None),
        }
        Nav::Pop
    }
}

impl Screen for AgeScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S03d
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match (b, self.focus) {
            (Button::B, _) => return Nav::Pop,
            (Button::Up, DialogFocus::Toggle(n)) => {
                self.focus = DialogFocus::Toggle(n.saturating_sub(1))
            }
            (Button::Up, _) => self.focus = DialogFocus::Toggle(1),
            (Button::Down, DialogFocus::Toggle(0)) => self.focus = DialogFocus::Toggle(1),
            (Button::Down, DialogFocus::Toggle(_)) => self.focus = DialogFocus::Action,
            (Button::A | Button::Left | Button::Right, DialogFocus::Toggle(0)) => {
                self.adult = !self.adult
            }
            (Button::A | Button::Left | Button::Right, DialogFocus::Toggle(_)) => {
                self.ask_pin = !self.ask_pin
            }
            (Button::Left, _) => self.focus = DialogFocus::Cancel,
            (Button::Right, _) => self.focus = DialogFocus::Action,
            (Button::A, DialogFocus::Cancel) => return Nav::Pop,
            (Button::A, DialogFocus::Action) => return self.confirm(cx),
            // F003: the terms on Seção +18.
            (Button::Y, _) => return crate::screens::open_terms(cx, ScreenId::S03d),
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        match gate_under(cx) {
            Some(from) => draw_gate_under(f, cx, from)?,
            None => self.home.draw(f, cx)?,
        }
        let adult = cx.t("player.age.adult");
        let ask_pin = cx.t("player.age.pin");
        let back = cx.t("player.hint.back");
        let confirm = cx.t("player.hint.confirm");
        ui::dialog(
            f,
            cx,
            &ui::Dialog {
                icon: Icon::Svg(icons::SHIELD_CHECK),
                tint: AMBER,
                title: &cx.t("player.age.title"),
                text: &cx.t("player.age.text"),
                cancel: &back,
                action: &confirm,
                action_fill: cx.theme.text,
                action_text: Rgba {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: 0xFF,
                },
                hints: AGE_HINTS,
                toggles: &[(&adult, self.adult), (&ask_pin, self.ask_pin)],
            },
            self.focus,
        )?;
        ui::toast(f, cx)?;
        self.dirty = false;
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        AGE_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
        self.home.touch();
    }

    fn playback(&mut self, cx: &Cx) {
        self.home.playback(cx);
        self.dirty |= self.home.dirty();
    }
}

// ---------- the open tab's content (S12i, S12j) ----------

/// The screens that show the section's content (their thumbnails live
/// only while one of them is on top).
pub fn shows_content(id: ScreenId) -> bool {
    matches!(id, ScreenId::S12i | ScreenId::S12j)
}

/// What a button on the open tab asks of the IPTV screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    None,
    /// L1/R1 (and Left/Right on S12i): another tab.
    Tab(i32),
    Pop,
    Options,
    Toggle,
}

/// A provider's section (the side column of s12j).
#[derive(Clone, Debug, PartialEq, Eq)]
enum SecKind {
    List(Query),
    Categories,
    Search,
}

/// Sections per provider.
const SECTIONS: usize = 5;

/// A provider's sections: label key, icon, what it shows. PornHub as the
/// mock-up; XVideos as KPlayer's rows (home, best, new, tags, search);
/// xHamster the same with categories; SxyPrn most viewed, new, best, tags,
/// search.
fn sections(p: Provider) -> [(&'static str, &'static str, SecKind); SECTIONS] {
    match p {
        Provider::PornHub => [
            (
                "player.adult.most_viewed",
                icons::FLAME,
                SecKind::List(Query::Ph(PhQuery::Top(PhOrder::MostViewed))),
            ),
            (
                "player.adult.newest",
                icons::SPARKLES,
                SecKind::List(Query::Ph(PhQuery::Top(PhOrder::Newest))),
            ),
            (
                "player.adult.top_rated",
                icons::THUMBS_UP,
                SecKind::List(Query::Ph(PhQuery::Top(PhOrder::Rating))),
            ),
            (
                "player.adult.categories",
                icons::LAYOUT_GRID,
                SecKind::Categories,
            ),
            ("player.adult.search", icons::SEARCH, SecKind::Search),
        ],
        Provider::XVideos => [
            (
                "player.adult.featured",
                icons::FLAME,
                SecKind::List(Query::Xv(XvPath::Home)),
            ),
            (
                "player.adult.best",
                icons::THUMBS_UP,
                SecKind::List(Query::Xv(XvPath::Best)),
            ),
            (
                "player.adult.newest",
                icons::SPARKLES,
                SecKind::List(Query::Xv(XvPath::New)),
            ),
            ("player.adult.tags", icons::LAYOUT_GRID, SecKind::Categories),
            ("player.adult.search", icons::SEARCH, SecKind::Search),
        ],
        Provider::XHamster => [
            (
                "player.adult.featured",
                icons::FLAME,
                SecKind::List(Query::Xh(XhPath::Home)),
            ),
            (
                "player.adult.best",
                icons::THUMBS_UP,
                SecKind::List(Query::Xh(XhPath::Best)),
            ),
            (
                "player.adult.newest",
                icons::SPARKLES,
                SecKind::List(Query::Xh(XhPath::New)),
            ),
            (
                "player.adult.categories",
                icons::LAYOUT_GRID,
                SecKind::Categories,
            ),
            ("player.adult.search", icons::SEARCH, SecKind::Search),
        ],
        Provider::SxyPrn => [
            (
                "player.adult.most_viewed",
                icons::FLAME,
                SecKind::List(Query::Sx(SxPath::Viewed)),
            ),
            (
                "player.adult.newest",
                icons::SPARKLES,
                SecKind::List(Query::Sx(SxPath::New)),
            ),
            (
                "player.adult.best",
                icons::THUMBS_UP,
                SecKind::List(Query::Sx(SxPath::Best)),
            ),
            ("player.adult.tags", icons::LAYOUT_GRID, SecKind::Categories),
            ("player.adult.search", icons::SEARCH, SecKind::Search),
        ],
    }
}

/// What the area right of the column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Items,
    Categories,
    Keyboard,
}

enum Got {
    List(Query, Result<Vec<AdultItem>, String>),
    Categories(Provider, Result<Vec<(String, String)>, String>),
    #[allow(clippy::type_complexity)]
    Stream(
        Result<
            (
                String,
                Vec<archr_player_proto::Header>,
                Vec<archr_player_proto::Variant>,
            ),
            String,
        >,
    ),
}

const KEY_LIST: u64 = 1;
const KEY_CATS: u64 = 2;
const KEY_STREAM: u64 = 3;
/// `.ag`: three columns.
const COLS: usize = 3;

/// `controls.js`, `iptv` (the mock-up's footer: A, Y, B).
const PROVIDER_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.open"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `iptvAdult` (A, DPAD, Y, B).
const ITEM_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.watch"),
    (Hint::DPad, "player.hint.navigate"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];
/// The search keyboard.
const KEYBOARD_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.type"),
    (Hint::X, "player.hint.erase"),
    (Hint::B, "player.hint.back"),
];

/// `#3A3A42`: the grey of the providers' tiles and of a video without its
/// picture (`greyLogo`, `.ag .ph`).
const GREY: Rgba = Rgba {
    r: 0x3A,
    g: 0x3A,
    b: 0x42,
    a: 0xFF,
};

/// `--success` (#30D158), the green pill's tint.
const SUCCESS: Rgba = Rgba {
    r: 0x30,
    g: 0xD1,
    b: 0x58,
    a: 0xFF,
};

/// The open +18 tab: the providers (S12i), then a provider's sections and
/// videos (S12j). Its lists come only through `iptv::adult` with the
/// gate's pass, on its own workers; [`AdultBrowser::reset`] (leaving the
/// tab, locking) cancels them and drops what is shown.
pub struct AdultBrowser {
    /// None: the providers (S12i).
    provider: Option<Provider>,
    providers: Scroll,
    sec: usize,
    /// The focus is in the side column.
    side: bool,
    body: Body,
    /// The list shown, and whether it is a category's (B goes back to
    /// the categories).
    query: Option<Query>,
    from_categories: bool,
    items: Vec<AdultItem>,
    grid: Scroll,
    categories: Vec<(String, String)>,
    cats_scroll: Scroll,
    kb: Keyboard,
    jobs: Option<Jobs<Got>>,
    waiting: Vec<u64>,
    failed: bool,
    /// The screen to open once a stream came (the live player).
    go: Option<ScreenId>,
}

impl Default for AdultBrowser {
    fn default() -> Self {
        Self::new()
    }
}

impl AdultBrowser {
    pub fn new() -> Self {
        AdultBrowser {
            provider: None,
            providers: Scroll::default(),
            sec: 0,
            side: false,
            body: Body::Items,
            query: None,
            from_categories: false,
            items: Vec::new(),
            grid: Scroll::default(),
            categories: Vec::new(),
            cats_scroll: Scroll::default(),
            kb: search_keyboard(),
            jobs: None,
            waiting: Vec::new(),
            failed: false,
            go: None,
        }
    }

    /// Back to the providers, every job cancelled, nothing shown.
    pub fn reset(&mut self) {
        if let Some(jobs) = &self.jobs {
            jobs.cancel_all();
        }
        let jobs = self.jobs.take();
        *self = AdultBrowser {
            jobs,
            ..AdultBrowser::new()
        };
    }

    pub fn id(&self) -> ScreenId {
        if self.provider.is_some() {
            ScreenId::S12j
        } else {
            ScreenId::S12i
        }
    }

    pub fn hints(&self) -> &'static [(Hint, &'static str)] {
        match (self.provider, self.body) {
            (None, _) => PROVIDER_HINTS,
            (Some(_), Body::Keyboard) if !self.side => KEYBOARD_HINTS,
            _ => ITEM_HINTS,
        }
    }

    /// The videos shown.
    pub fn items(&self) -> &[AdultItem] {
        &self.items
    }

    pub fn provider(&self) -> Option<Provider> {
        self.provider
    }

    pub fn loading(&self) -> bool {
        !self.waiting.is_empty()
    }

    fn typing(&self) -> bool {
        self.provider.is_some() && self.body == Body::Keyboard && !self.side
    }

    /// The top bar: crumb and title.
    pub fn title(&self, cx: &Cx) -> (String, String) {
        match self.provider {
            None => (cx.t("player.crumb.home"), cx.t("player.title.iptv")),
            Some(p) if self.typing() => (p.name().to_owned(), cx.t("player.title.search")),
            Some(p) => (cx.t("player.title.iptv"), p.name().to_owned()),
        }
    }

    /// The tab bar is drawn (not over the keyboard).
    pub fn tabs(&self) -> bool {
        !self.typing()
    }

    fn spawn(&mut self, key: u64, f: impl FnOnce() -> Got + Send + 'static) {
        let jobs = self.jobs.get_or_insert_with(Jobs::new);
        if jobs.spawn(key, f) {
            self.waiting.retain(|k| *k != key);
            self.waiting.push(key);
        }
    }

    fn token(&mut self) -> Arc<std::sync::atomic::AtomicBool> {
        self.jobs.get_or_insert_with(Jobs::new).token()
    }

    /// Opens `p` at its first section (S12j).
    pub fn open_provider(&mut self, cx: &mut Cx, p: Provider) {
        self.provider = Some(p);
        self.side = false;
        self.show_section(cx, 0, false);
    }

    /// Section `i` of the provider: its list, its categories, or the
    /// keyboard.
    fn show_section(&mut self, cx: &mut Cx, i: usize, refresh: bool) {
        let Some(p) = self.provider else {
            return;
        };
        self.sec = i.min(SECTIONS - 1);
        self.from_categories = false;
        self.failed = false;
        match sections(p)[self.sec].2.clone() {
            SecKind::List(q) => self.show_list(cx, q, refresh),
            SecKind::Categories => {
                self.body = Body::Categories;
                self.query = None;
                self.items.clear();
                self.cats_scroll = Scroll::default();
                match cx.adult.categories(p).filter(|_| !refresh) {
                    Some(c) => self.categories = c.to_vec(),
                    None => {
                        self.categories.clear();
                        let Some(open) = pass(cx) else {
                            return;
                        };
                        let net = Arc::clone(&cx.adult_net);
                        let cancel = self.token();
                        self.spawn(KEY_CATS, move || {
                            Got::Categories(p, adult::categories(&net, &open, p, &cancel))
                        });
                    }
                }
            }
            SecKind::Search => {
                self.body = Body::Keyboard;
                self.query = None;
                self.items.clear();
                self.kb = search_keyboard();
            }
        }
    }

    fn show_list(&mut self, cx: &mut Cx, q: Query, refresh: bool) {
        self.body = Body::Items;
        self.grid = Scroll::default();
        self.query = Some(q.clone());
        self.failed = false;
        if let Some(items) = cx.adult.list(&q).filter(|_| !refresh) {
            self.items = items.to_vec();
            return;
        }
        self.items.clear();
        let Some(open) = pass(cx) else {
            return;
        };
        let net = Arc::clone(&cx.adult_net);
        let cancel = self.token();
        self.spawn(KEY_LIST, move || {
            let got = adult::list(&net, &open, &q, &cancel);
            Got::List(q, got)
        });
    }

    /// A on a video: its stream on a worker, then the live player.
    fn watch(&mut self, cx: &mut Cx) {
        let Some(item) = self.items.get(self.grid.focus).cloned() else {
            return;
        };
        let Some(open) = pass(cx) else {
            return;
        };
        let net = Arc::clone(&cx.adult_net);
        let cancel = self.token();
        // Qualidade padrão's cap: the stream an older daemon plays; the
        // others go with it as the item's sizes.
        let max = crate::quality::cap(cx).unwrap_or(u32::MAX);
        self.spawn(KEY_STREAM, move || {
            Got::Stream(adult::resolve(&net, &open, &item, max, &cancel))
        });
        cx.say(cx.t("player.adult.opening"));
    }

    /// What the workers finished; the screen to open (the live player).
    pub fn poll(&mut self, cx: &mut Cx) -> Option<ScreenId> {
        let jobs = self.jobs.as_ref()?;
        let idle = jobs.idle();
        for (key, got) in jobs.poll() {
            self.waiting.retain(|k| *k != key);
            // The gate closed meanwhile: nothing of it is kept.
            if !adult_visible(cx) {
                continue;
            }
            match got {
                Got::List(q, Ok(items)) => {
                    cx.adult.keep_list(q.clone(), items.clone());
                    if self.query.as_ref() == Some(&q) {
                        self.items = items;
                        self.grid.clamp(self.items.len());
                    }
                }
                Got::List(q, Err(e)) => {
                    log::info!("Archer Player: +18 list: {e}");
                    if self.query.as_ref() == Some(&q) {
                        self.failed = true;
                    }
                }
                Got::Categories(p, Ok(cats)) => {
                    cx.adult.keep_categories(p, cats.clone());
                    if self.provider == Some(p) && self.body == Body::Categories {
                        self.categories = cats;
                        self.cats_scroll.clamp(self.categories.len());
                    }
                }
                Got::Categories(_, Err(e)) => {
                    log::info!("Archer Player: +18 categories: {e}");
                    self.failed = true;
                }
                Got::Stream(Ok((url, headers, sizes))) => {
                    let Some(p) = self.provider else {
                        continue;
                    };
                    // The provider's name, never the video's: the
                    // snapshot every client reads stays neutral. An owned
                    // stream: no resume, no history, it stops with the app.
                    let item = archr_player_proto::Item {
                        path: url.clone(),
                        title: Some(p.name().to_owned()),
                        artist: None,
                        album: None,
                        headers,
                        variants: sizes,
                    };
                    cx.iptv_live.clear();
                    if crate::screens::load(cx, archr_player_proto::Kind::Stream, vec![item], 0) {
                        cx.adult.set_playing(Some(url));
                        self.go = Some(ScreenId::S09f);
                    }
                }
                Got::Stream(Err(e)) => {
                    log::info!("Archer Player: +18 stream: {e}");
                    cx.say(cx.t("player.adult.video_failed"));
                }
            }
        }
        if idle {
            self.waiting.clear();
        }
        self.go.take()
    }

    pub fn input(&mut self, b: Button, cx: &mut Cx) -> Act {
        let Some(p) = self.provider else {
            return self.input_providers(b, cx);
        };
        let typing = self.typing();
        match b {
            Button::Select => return Act::Options,
            Button::Start if !typing => return Act::Toggle,
            Button::L if !typing => return Act::Tab(-1),
            Button::R if !typing => return Act::Tab(1),
            _ => {}
        }
        if typing {
            self.input_keyboard(b, cx, p);
            return Act::None;
        }
        if self.side {
            match b {
                Button::Up => self.show_section(cx, (self.sec + SECTIONS - 1) % SECTIONS, false),
                Button::Down => self.show_section(cx, (self.sec + 1) % SECTIONS, false),
                Button::Right | Button::A => self.side = false,
                Button::Y => self.refresh(cx),
                Button::B => self.reset(),
                _ => {}
            }
            return Act::None;
        }
        match self.body {
            Body::Categories => self.input_categories(b, cx, p),
            _ => self.input_grid(b, cx),
        }
        Act::None
    }

    fn input_providers(&mut self, b: Button, cx: &mut Cx) -> Act {
        let n = Provider::ALL.len();
        match b {
            Button::Up => {
                self.providers.step(n, -1);
            }
            Button::Down => {
                self.providers.step(n, 1);
            }
            Button::A => {
                let p = Provider::ALL[self.providers.focus.min(n - 1)];
                self.open_provider(cx, p);
            }
            // Atualizar: the lists are asked again when opened.
            Button::Y => {
                let playing = cx.adult.playing().map(str::to_owned);
                cx.adult.clear();
                cx.adult.set_playing(playing);
            }
            Button::B => return Act::Pop,
            Button::L | Button::Left | Button::X => return Act::Tab(-1),
            Button::R | Button::Right => return Act::Tab(1),
            Button::Start => return Act::Toggle,
            Button::Select => return Act::Options,
        }
        Act::None
    }

    fn refresh(&mut self, cx: &mut Cx) {
        match (self.body, self.query.clone()) {
            (Body::Items, Some(q)) => {
                let back = self.from_categories;
                self.show_list(cx, q, true);
                self.from_categories = back;
            }
            (Body::Categories, _) => self.show_section(cx, self.sec, true),
            _ => {}
        }
    }

    fn input_grid(&mut self, b: Button, cx: &mut Cx) {
        let len = self.items.len();
        let focus = self.grid.focus;
        match b {
            Button::Left if focus.is_multiple_of(COLS) => self.side = true,
            Button::Left => self.grid.focus -= 1,
            Button::Right if focus % COLS + 1 < COLS && focus + 1 < len => self.grid.focus += 1,
            Button::Up if focus >= COLS => self.grid.focus -= COLS,
            Button::Down if focus + COLS < len => self.grid.focus += COLS,
            Button::Down if (focus / COLS + 1) * COLS < len => self.grid.focus = len - 1,
            Button::A if self.failed => self.refresh(cx),
            Button::A => self.watch(cx),
            Button::Y => self.refresh(cx),
            Button::B if self.from_categories => {
                self.body = Body::Categories;
                self.query = None;
                self.items.clear();
                self.from_categories = false;
                self.failed = false;
            }
            Button::B => self.reset(),
            _ => {}
        }
    }

    fn input_categories(&mut self, b: Button, cx: &mut Cx, p: Provider) {
        let len = self.categories.len();
        match b {
            Button::Up => {
                self.cats_scroll.step(len, -1);
            }
            Button::Down => {
                self.cats_scroll.step(len, 1);
            }
            Button::Left => self.side = true,
            Button::A if self.failed => self.refresh(cx),
            Button::A => {
                let Some((slug, _)) = self.categories.get(self.cats_scroll.focus).cloned() else {
                    return;
                };
                let q = match p {
                    Provider::PornHub => Query::Ph(PhQuery::Category(slug)),
                    Provider::XVideos => Query::Xv(XvPath::Tag(slug)),
                    Provider::XHamster => Query::Xh(XhPath::Category(slug)),
                    Provider::SxyPrn => Query::Sx(SxPath::Tag(slug)),
                };
                self.show_list(cx, q, false);
                self.from_categories = true;
            }
            Button::Y => self.refresh(cx),
            Button::B => self.reset(),
            _ => {}
        }
    }

    fn input_keyboard(&mut self, b: Button, cx: &mut Cx, p: Provider) {
        match b {
            Button::B => {
                self.side = true;
                return;
            }
            Button::X => {
                self.kb.handle(Button::Y);
                return;
            }
            _ => {}
        }
        let submit = match b {
            Button::A => {
                let (r, c) = self.kb.selected();
                matches!(self.kb.rows()[r][c], Key::Submit)
            }
            Button::Start => true,
            _ => false,
        };
        if !submit {
            self.kb.handle(b);
            return;
        }
        let text = adult::search_text(self.kb.text());
        if text.is_empty() {
            return;
        }
        let q = match p {
            Provider::PornHub => Query::Ph(PhQuery::Search(text)),
            Provider::XVideos => Query::Xv(XvPath::Search(text)),
            Provider::XHamster => Query::Xh(XhPath::Search(text)),
            Provider::SxyPrn => Query::Sx(SxPath::Search(text)),
        };
        self.show_list(cx, q, false);
    }

    // ---------- drawing ----------

    pub fn draw(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        match self.provider {
            None => self.draw_providers(f, cx, top),
            Some(_) if self.typing() => self.draw_keyboard(f, cx),
            Some(p) => self.draw_provider(f, cx, top, p),
        }
    }

    /// S12i: the providers' rows and, beside them (above on square
    /// screens), what the section is.
    fn draw_providers(&mut self, f: &mut Frame, cx: &Cx, top: i32) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let gap = m.px(16.);
        let square = m.class == Class::Square;
        let side_w = if square { right - left } else { m.px(220.) };
        let side_x = right - side_w;
        let side_h = self.side_panel(f, cx, Rect::new(side_x, top, side_w as u32, 1), false)?;
        self.side_panel(
            f,
            cx,
            Rect::new(side_x, top, side_w as u32, side_h as u32),
            true,
        )?;
        let (ly, lw) = if square {
            (top + side_h + gap, right - left)
        } else {
            (top, right - side_w - gap - left)
        };
        let pitch = m.row2_h + m.row_gap;
        for (i, p) in Provider::ALL.iter().enumerate() {
            let y = ly + i as i32 * pitch;
            if y + m.row2_h > bottom {
                break;
            }
            let sub = cx.t(match p {
                Provider::PornHub => "player.adult.ph_sub",
                Provider::XVideos => "player.adult.xv_sub",
                Provider::XHamster => "player.adult.xh_sub",
                Provider::SxyPrn => "player.adult.sx_sub",
            });
            let mut row = Row::new(p.name());
            row.sub = Some(&sub);
            row.lead = Lead::Wide(
                Logo {
                    mark: p.mark(),
                    color: GREY,
                    url: None,
                },
                40.,
            );
            row.trail = Trail::Chevron;
            row.focus = i == self.providers.focus;
            ui::row(f, cx, Rect::new(left, y, lw as u32, m.row2_h as u32), &row)?;
        }
        Ok(())
    }

    /// `.prev.adl.glass`: "Seção +18", its two lines, the state pills.
    /// Returns its height; draws only when `draw`.
    fn side_panel(&self, f: &mut Frame, cx: &Cx, r: Rect, draw: bool) -> Result<i32, String> {
        let m = cx.m;
        let (px, py) = (m.px(14.), m.px(12.));
        let gap = m.px(8.);
        let inner = r.width() as i32 - 2 * px;
        let caps = caps_style(cx);
        let sub = style(Face::Regular, tpx(cx, 15.), cx.theme.text_secondary);
        let paragraphs: Vec<Vec<String>> = ["player.adult.external", "player.adult.private"]
            .iter()
            .map(|k| ui::wrap(f, &cx.t(k), sub, inner, 4))
            .collect();
        let lh = line_h(sub.size) as i32;
        let caps_h = line_h(caps.size) as i32;
        let pill_h = m.px(22.);
        let mut pills = vec![(cx.t("player.adult.unlocked_pill"), icons::LOCK_OPEN, true)];
        if cx.prefs.adult.pin_on_open {
            pills.push((cx.t("player.adult.pin_pill"), icons::LOCK_KEYHOLE, false));
        }
        let pill_st = style(Face::Semibold, tpx(cx, 14.), cx.theme.text);
        let icon = m.px(14.);
        let widths: Vec<i32> = pills
            .iter()
            .map(|(t, _, _)| 2 * m.px(8.) + icon + m.px(5.) + f.measure(t, pill_st) as i32)
            .collect();
        // `.row-f`, wrapping: pills 6 apart.
        let mut pill_rows = 1;
        let mut x = 0;
        for w in &widths {
            if x > 0 && x + w > inner {
                pill_rows += 1;
                x = 0;
            }
            x += w + m.px(6.);
        }
        let text_h: i32 = paragraphs.iter().map(|p| p.len() as i32 * lh).sum();
        let h = py * 2
            + caps_h
            + text_h
            + (paragraphs.len() as i32 + 1) * gap
            + pill_rows * pill_h
            + (pill_rows - 1) * m.px(6.);
        if !draw {
            return Ok(h);
        }
        f.panel(r, 18. * m.scale, crate::chrome::glass(cx))?;
        let x0 = r.x() + px;
        let mut y = r.y() + py;
        let caps_text = cx.t("player.adult.section").to_uppercase();
        ui::line(f, &caps_text, caps, x0, y, inner)?;
        y += caps_h + gap;
        for p in &paragraphs {
            for l in p {
                ui::line(f, l, sub, x0, y, inner)?;
                y += lh;
            }
            y += gap;
        }
        let mut x = x0;
        for ((text, svg, green), w) in pills.iter().zip(&widths) {
            if x > x0 && x + w > x0 + inner {
                x = x0;
                y += pill_h + m.px(6.);
            }
            let (fill, ink) = if *green {
                (Rgba { a: 0x29, ..SUCCESS }, cx.theme.success)
            } else {
                (white(0x1F), cx.theme.text)
            };
            let pill = Rect::new(x, y, *w as u32, pill_h as u32);
            f.fill(pill, pill_h as f32 / 2., fill)?;
            let mid = y + pill_h / 2;
            f.svg(
                svg,
                Rect::new(x + m.px(8.), mid - icon / 2, icon as u32, icon as u32),
                ink,
            )?;
            chrome::label(
                f,
                text,
                Style {
                    color: ink,
                    ..pill_st
                },
                x + m.px(8.) + icon + m.px(5.),
                mid,
            )?;
            x += w + m.px(6.);
        }
        Ok(h)
    }

    /// S12j: the sections' column and the videos (or the categories).
    fn draw_provider(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        top: i32,
        p: Provider,
    ) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let (left, right) = (m.pad, m.w as i32 - m.pad);
        let col_w = m.px(158.);
        let gap = m.px(14.);
        // `.cl`: 6 in, rows of 38, 1 apart.
        let row_h = m.px(38.);
        let pad = m.px(6.);
        let col_h = 2 * pad + SECTIONS as i32 * row_h + (SECTIONS as i32 - 1) * m.px(1.);
        let col = Rect::new(left, top, col_w as u32, col_h as u32);
        f.panel(col, 18. * m.scale, chrome::glass(cx))?;
        let text = style(Face::Regular, tpx(cx, 15.), cx.theme.text);
        let cur = Style {
            face: Face::Semibold,
            ..text
        };
        let ic = m.px(17.);
        for (i, (key, svg, _)) in sections(p).iter().enumerate() {
            let r = Rect::new(
                col.x() + pad,
                col.y() + pad + i as i32 * (row_h + m.px(1.)),
                (col_w - 2 * pad) as u32,
                row_h as u32,
            );
            let now = i == self.sec;
            if now {
                f.fill(r, m.r_item, white(0x1F))?;
                if self.side {
                    ui::ring(f, cx, r, m.r_item, 2.)?;
                }
            }
            let mid = r.center().y();
            f.svg(
                svg,
                Rect::new(r.x() + m.px(10.), mid - ic / 2, ic as u32, ic as u32),
                cx.theme.text,
            )?;
            let st = if now { cur } else { text };
            let tx = r.x() + m.px(10.) + ic + m.px(9.);
            ui::line(
                f,
                &cx.t(key),
                st,
                tx,
                mid - line_h(st.size) as i32 / 2,
                r.right() - m.px(10.) - tx,
            )?;
        }
        let area = Rect::new(
            left + col_w + gap,
            top,
            (right - left - col_w - gap).max(1) as u32,
            (bottom - top).max(1) as u32,
        );
        match self.body {
            Body::Categories if !self.categories.is_empty() => self.draw_categories(f, cx, area),
            Body::Items if !self.items.is_empty() => self.draw_grid(f, cx, area),
            _ => {
                let (title, hint) = if self.loading() {
                    ("player.adult.loading", None)
                } else if self.failed {
                    ("player.adult.failed", Some("player.adult.failed_hint"))
                } else {
                    ("player.adult.empty", None)
                };
                let hint = hint.map(|k| cx.t(k));
                ui::empty(f, cx, (top, bottom), &cx.t(title), hint.as_deref())
            }
        }
    }

    fn draw_categories(&mut self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = cx.m;
        let pitch = m.row_h + m.row_gap;
        let lines = ((area.height() as i32 + m.row_gap) / pitch.max(1)).max(1) as usize;
        let len = self.categories.len();
        let first = self.cats_scroll.view(len, 1, lines);
        for i in first..len.min(first + lines) {
            let mut row = Row::new(&self.categories[i].1);
            row.trail = Trail::Chevron;
            row.focus = !self.side && i == self.cats_scroll.focus;
            let y = area.y() + (i - first) as i32 * pitch;
            ui::row(
                f,
                cx,
                Rect::new(area.x(), y, area.width(), m.row_h as u32),
                &row,
            )?;
        }
        Ok(())
    }

    /// `.ag`: three columns of 16:9 pictures (10 rounded), the length on
    /// a dark pill in the corner, the title under it.
    fn draw_grid(&mut self, f: &mut Frame, cx: &Cx, area: Rect) -> Result<(), String> {
        let m = cx.m;
        let (gap_x, gap_y) = (m.px(12.), m.px(10.));
        let cell_w = (area.width() as i32 - gap_x * (COLS as i32 - 1)) / COLS as i32;
        let ph_h = cell_w * 9 / 16;
        let ct = style(Face::Semibold, tpx(cx, 15.), cx.theme.text);
        let card_h = ph_h + m.px(5.) + line_h(ct.size) as i32;
        let pitch = card_h + gap_y;
        let lines = ((area.height() as i32 + gap_y) / pitch.max(1)).max(1) as usize;
        let len = self.items.len();
        let first = self.grid.view(len, COLS, lines) * COLS;
        let last = len.min(first + lines * COLS);
        let radius = 10. * m.scale;
        let side = (cell_w as u32).min(crate::art::ART_DRAW_SIDE);
        let pill_st = style(Face::Semibold, tpx(cx, 14.), cx.theme.text);
        for i in first..last {
            let n = i - first;
            let x = area.x() + (n % COLS) as i32 * (cell_w + gap_x);
            let y = area.y() + (n / COLS) as i32 * pitch;
            let item = &self.items[i];
            let ph = Rect::new(x, y, cell_w as u32, ph_h as u32);
            let rr = f.radius(ph, radius);
            let got = item.thumb.as_deref().and_then(|u| f.adult_art.get(u, side));
            match got {
                Some(texture) => {
                    let q = texture.query();
                    let crop = ui::fill_crop(q.width, q.height, ph.width(), ph.height());
                    f.shapes.cover(f.canvas, texture, ph, rr, 255, crop)?;
                }
                None => {
                    f.fill(ph, radius, GREY)?;
                    let s = m.px(24.);
                    let c = ph.center();
                    f.svg(
                        icons::IMAGE,
                        Rect::new(c.x() - s / 2, c.y() - s / 2, s as u32, s as u32),
                        white(0x33),
                    )?;
                }
            }
            if let Some(secs) = item.runtime {
                let t = ui::duration(secs);
                let pill_h = m.px(22.);
                let w = 2 * m.px(8.) + f.measure(&t, pill_st) as i32;
                let r = Rect::new(
                    ph.right() - m.px(5.) - w,
                    ph.bottom() - m.px(5.) - pill_h,
                    w as u32,
                    pill_h as u32,
                );
                f.fill(
                    r,
                    pill_h as f32 / 2.,
                    Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0xA6,
                    },
                )?;
                chrome::label(f, &t, pill_st, r.x() + m.px(8.), r.center().y())?;
            }
            if !self.side && i == self.grid.focus {
                ui::ring(f, cx, ph, radius, 2.)?;
            }
            ui::line(f, &item.title, ct, x, y + ph_h + m.px(5.), cell_w)?;
        }
        Ok(())
    }

    /// The search: its field and the keyboard (as s12k, without results).
    fn draw_keyboard(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        let bottom = m.h as i32 - m.foot_h;
        let field_bottom = crate::screens::search::field(f, cx, self.kb.text(), m.top_h)?;
        let kb_top = crate::screens::search::keyboard(
            f,
            cx,
            &self.kb,
            bottom,
            &cx.t("player.title.search"),
        )?;
        let hint = cx.t("player.adult.search_hint");
        let st = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let h = line_h(st.size) as i32;
        ui::line_centered(
            f,
            &hint,
            st,
            m.pad,
            (field_bottom + kb_top - h) / 2,
            m.w as i32 - 2 * m.pad,
        )
        .map(|_| ())
    }
}

fn search_keyboard() -> Keyboard {
    let mut kb = Keyboard::new(Mode::Search, String::new());
    kb.max = adult::MAX_SEARCH * 4;
    kb
}
