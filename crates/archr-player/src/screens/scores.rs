//! Placar (plan 5, Task 6; F020, F111, F112): the day's matches (S14a) and
//! one match's tabs, Estatísticas and Eventos (S14b) and Escalações (S14c)
//! (`maquetes/screens/online.js`, s14a, s14b and s14c).
//!
//! The data comes from [`crate::scores`] on a [`Jobs`] worker, never on the
//! render thread: ESPN's public JSON by default, API-Football when the user
//! saved a key (Options › Contas e chaves). With no key at all the screen
//! works. When API-Football fails for the key, the quota or the season the
//! answer already comes from ESPN ([`Day::fell_back`]): the list is kept and
//! a toast says why, once per refresh. A match opens with A: the row goes in
//! [`Cx::scores_link`] and S14b is pushed; B comes back to the same row.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::{Jobs, CACHE_PATH};
use crate::scores::{
    self, Day, Detail, Espn, Event, EventKind, Filter, Lineup, Match, MatchId, Provider,
    ScoresError, Stat, Status, Team, FILTERS, LEAGUES,
};
use crate::screens::icons;
use crate::screens::iptv::tpx;
use crate::screens::radio;
use crate::screens::ui::{self, Scroll};
use archr_ui::kit::{Align, Face, Rgba, Style};
use sdl2::rect::Rect;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// How often the screen looks for a fetch's answer.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// Where the time zone comes from when the weather place has none: the
/// players KPlayer's score list was made for.
const DEFAULT_TZ: &str = "America/Sao_Paulo";

/// `controls.js`, `scores` (A, X, Y, L1R1, B).
const LIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.details"),
    (Hint::X, "player.hint.filter"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L1R1, "player.hint.news"),
    (Hint::B, "player.hint.back"),
];
/// The list with no match: what can still be done.
const EMPTY_HINTS: &[(Hint, &str)] = &[
    (Hint::X, "player.hint.filter"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L1R1, "player.hint.news"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `match` (X, UD, Y, B).
const MATCH_HINTS: &[(Hint, &str)] = &[
    (Hint::X, "player.hint.tab"),
    (Hint::UD, "player.hint.scroll"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];

/// What the list and a match hand each other through [`Cx`].
#[derive(Default)]
pub struct Link {
    /// The match A picked on the list, for S14b.
    pub pick: Option<Match>,
    /// A match could not be had from this source: the list asks for the
    /// day again (which falls back to ESPN) when it is back on top.
    pub reload: bool,
}

/// The time zone the day is asked in: the weather place's, else Brazil's.
pub(crate) fn zone(cx: &Cx) -> String {
    cx.weather
        .location
        .as_ref()
        .map(|l| l.tz.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| DEFAULT_TZ.to_owned())
}

pub(crate) fn cache_dir(cx: &Cx) -> std::path::PathBuf {
    cx.at(CACHE_PATH).join("scores")
}

/// The text of a match's status column: "Fim", "67'", the half-time word,
/// the kickoff on the console's clock ("17:00") or "Adiado".
pub fn status_label(cx: &Cx, s: &Status) -> String {
    match s {
        Status::Finished => cx.t("player.scr.s_end"),
        Status::Live { minute } => minute.clone(),
        Status::HalfTime => cx.t("player.scr.s_half"),
        Status::Postponed => cx.t("player.scr.s_off"),
        Status::Scheduled { kickoff } => {
            let unix = kickoff
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            archr_ui::status::local_clock(unix, false)
        }
    }
}

fn is_live(s: &Status) -> bool {
    matches!(s, Status::Live { .. } | Status::HalfTime)
}

/// The status column's colour: red while the match is on.
pub fn status_ink(cx: &Cx, s: &Status) -> Rgba {
    if is_live(s) {
        cx.theme.danger
    } else {
        cx.theme.text_secondary
    }
}

/// The status as the match's header pill says it (the word, not the
/// column's short one).
fn pill_label(cx: &Cx, s: &Status) -> String {
    match s {
        Status::Finished => cx.t("player.scr.h_end"),
        Status::HalfTime => cx.t("player.scr.h_half"),
        Status::Postponed => cx.t("player.scr.h_off"),
        other => status_label(cx, other),
    }
}

/// "62.418" in the catalog's thousands separator.
pub(crate) fn thousands(cx: &Cx, n: u32) -> String {
    let sep = cx.t("player.scr.thousands");
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push_str(&sep);
        }
        out.push(c);
    }
    out
}

/// S14b's line under the header: "Maracanã · Público 62.418". The crowd is
/// there only when the source gives it (ESPN does, API-Football does not);
/// the city stands in when there is no venue.
pub fn venue_line(cx: &Cx, d: &Detail) -> String {
    let place = if d.venue.is_empty() {
        &d.city
    } else {
        &d.venue
    };
    let mut parts: Vec<String> = Vec::new();
    if !place.is_empty() {
        parts.push(place.clone());
    }
    if let Some(n) = d.attendance {
        let n = thousands(cx, n);
        parts.push(cx.i18n.format("player.scr.attendance", &[("n", &n)]));
    }
    parts.join(" · ")
}

/// A crest's fallback letters: the first of each word, at most three.
fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| !w.is_empty())
        .collect();
    let text: String = if words.len() > 1 {
        words
            .iter()
            .filter_map(|w| w.chars().next())
            .take(3)
            .collect()
    } else {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .take(3)
            .collect()
    };
    text.to_uppercase()
}

/// A team's crest in `rect`: its picture (after `public_url`, through
/// [`crate::art::RemoteArt`]) in a circle, a hairline inside its edge; until
/// it comes, or without one, a neutral circle with the team's letters.
fn crest(f: &mut Frame, cx: &Cx, team: &Team, rect: Rect) -> Result<(), String> {
    let side = rect.width();
    let radius = f.radius(rect, side as f32 / 2.);
    let mut drawn = false;
    if let Some(url) = team.logo.as_deref().filter(|u| crate::net::public_url(u)) {
        if let Some(texture) = f.art.get(url, side) {
            let q = texture.query();
            let crop = ui::fill_crop(q.width, q.height, rect.width(), rect.height());
            f.shapes.cover(f.canvas, texture, rect, radius, 255, crop)?;
            drawn = true;
        }
    }
    if !drawn {
        f.fill(rect, side as f32 / 2., cx.theme.surface_elevated)?;
        let st = style(
            Face::Bold,
            ((side as f32 * 0.34).round() as u16).max(1),
            cx.theme.text_secondary,
        );
        f.text(&initials(&team.name), st, rect, Align::Center)?;
    }
    let w = cx.m.px(2.) as f32;
    f.shapes.ring(f.canvas, rect, radius, w, white(0x33))
}

/// What a worker brings back to the list.
struct Fetched {
    result: Result<Day, ScoresError>,
}

enum Item {
    Head(String),
    /// Index in the visible matches.
    Row(usize),
}

pub struct ScoresScreen {
    all: Vec<Match>,
    visible: Vec<Match>,
    items: Vec<Item>,
    filter: usize,
    remaining: Option<u32>,
    /// The fetch failed and there is nothing to show.
    failed: bool,
    scroll: Scroll,
    /// The first item drawn.
    top: usize,
    jobs: Option<Jobs<Fetched>>,
    pending: Option<u64>,
    seq: u64,
    dirty: bool,
}

impl ScoresScreen {
    /// S14a with the first filter; the day is asked for at once, off this
    /// thread.
    pub fn open(cx: &mut Cx, _id: ScreenId) -> Self {
        let mut s = ScoresScreen {
            all: Vec::new(),
            visible: Vec::new(),
            items: Vec::new(),
            filter: 0,
            remaining: None,
            failed: false,
            scroll: Scroll::default(),
            top: 0,
            jobs: None,
            pending: None,
            seq: 0,
            dirty: true,
        };
        s.start(cx, false);
        s
    }

    pub fn filter(&self) -> Filter {
        FILTERS[self.filter]
    }

    /// The whole day, as the source gave it.
    pub fn matches(&self) -> &[Match] {
        &self.all
    }

    /// What the filter keeps, grouped by league.
    pub fn visible(&self) -> &[Match] {
        &self.visible
    }

    /// The focused match among [`ScoresScreen::visible`].
    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// API-Football's requests left today, when it is the source.
    pub fn remaining(&self) -> Option<u32> {
        self.remaining
    }

    fn jobs(&mut self) -> &Jobs<Fetched> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Asks for the day (`refresh`: skips the copy on disk, and the quota
    /// floor of API-Football).
    fn start(&mut self, cx: &mut Cx, refresh: bool) {
        if let Some(jobs) = &self.jobs {
            jobs.cancel_all();
        }
        self.seq += 1;
        let key = self.seq;
        let http = std::sync::Arc::clone(&cx.scores_http);
        let keys = cx.keys.clone();
        let cache = cache_dir(cx);
        let tz = zone(cx);
        let token = self.jobs().token();
        let queued = self.jobs().spawn(key, move || {
            let src = scores::choose(&keys, std::sync::Arc::clone(&http));
            let espn = Espn::new(http);
            Fetched {
                result: scores::day(&*src, &espn, &cache, &tz, refresh, &token),
            }
        });
        if queued {
            self.pending = Some(key);
        } else {
            self.pending = None;
            self.failed = self.all.is_empty();
        }
        self.dirty = true;
    }

    /// Takes `day` as the list, keeping the focused match when it is still
    /// there.
    fn apply(&mut self, day: Day) {
        let was = self.visible.get(self.scroll.focus).map(|m| m.id);
        self.all = day.matches;
        self.remaining = day.remaining;
        self.failed = false;
        self.rebuild(was);
    }

    /// The visible matches (the filter's, grouped by league in the table's
    /// order, each league keeping the source's order) and the rows between
    /// the league headers.
    fn rebuild(&mut self, keep: Option<MatchId>) {
        let f = self.filter();
        self.visible = self.all.iter().filter(|m| f.keeps(m)).cloned().collect();
        // Leagues with a match on come first, then those with finished
        // ones, then the rest (KPlayer's order of matches, by league), each
        // group in the table's order; inside a league the source's order.
        let group = |m: &Match| match m.status {
            Status::Live { .. } | Status::HalfTime => 0u8,
            Status::Finished => 1,
            Status::Scheduled { .. } | Status::Postponed => 2,
        };
        let mut best = [u8::MAX; LEAGUES.len()];
        for m in &self.visible {
            best[m.id.league] = best[m.id.league].min(group(m));
        }
        self.visible
            .sort_by_key(|m| (best[m.id.league], m.id.league));
        self.items.clear();
        let mut league = None;
        for (i, m) in self.visible.iter().enumerate() {
            if league != Some(m.id.league) {
                league = Some(m.id.league);
                let name = LEAGUES[m.id.league].name;
                let head = if m.round.is_empty() {
                    name.to_owned()
                } else {
                    format!("{name} · {}", m.round)
                };
                self.items.push(Item::Head(head));
            }
            self.items.push(Item::Row(i));
        }
        let at = keep
            .and_then(|id| self.visible.iter().position(|m| m.id == id))
            .unwrap_or(0);
        self.scroll = Scroll { focus: at, top: 0 };
        self.top = 0;
        self.dirty = true;
    }

    fn set_filter(&mut self, step: isize) {
        let n = FILTERS.len() as isize;
        self.filter = (self.filter as isize + step).rem_euclid(n) as usize;
        self.rebuild(None);
    }

    fn input_list(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::Up => {
                self.scroll.step(self.visible.len(), -1);
            }
            Button::Down => {
                self.scroll.step(self.visible.len(), 1);
            }
            Button::Left => self.set_filter(-1),
            Button::Right | Button::X => self.set_filter(1),
            Button::A => {
                if let Some(m) = self.visible.get(self.scroll.focus) {
                    cx.scores_link.pick = Some(m.clone());
                    return Nav::Push(ScreenId::S14b);
                }
            }
            Button::Y => self.start(cx, true),
            Button::L | Button::R => return Nav::Replace(ScreenId::S13a),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    // ---- drawing ----

    /// `.lg`'s height and a match row's (`.mt2`).
    fn heights(cx: &Cx) -> (i32, i32) {
        let m = cx.m;
        (
            m.px(6.) + (f32::from(m.small_px) * 1.2).ceil() as i32 + m.px(2.),
            m.px(46.),
        )
    }

    fn draw_list(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.scr.title"),
        )?;
        let tabs = [
            chrome::Tab::Marked(icons::NEWSPAPER, cx.t("player.nws.tab_news")),
            chrome::Tab::Marked(icons::TROPHY, cx.t("player.nws.tab_scores")),
        ];
        let top = chrome::tabs(f, cx, &tabs, 1)?;
        let labels: Vec<String> = FILTERS.iter().map(|f| cx.t(filter_key(*f))).collect();
        let top = crate::screens::news::chips(f, cx, &labels, self.filter, top)?;
        let bottom = m.h as i32 - m.foot_h;
        chrome::footer_with(f, cx, self.hints(), false)?;
        if self.visible.is_empty() {
            return self.draw_empty(f, cx, (top, bottom));
        }
        let (head_h, row_h) = Self::heights(cx);
        let gap = m.px(4.);
        let height = |i: &Item| match i {
            Item::Head(_) => head_h,
            Item::Row(_) => row_h,
        };
        let focus = self.scroll.focus.min(self.visible.len() - 1);
        let at = self
            .items
            .iter()
            .position(|i| matches!(i, Item::Row(n) if *n == focus))
            .unwrap_or(0);
        // The first item shown: the focused row fits, and its league's
        // header with it when it is the first row on screen.
        let mut first = self.top.min(at);
        while first < at {
            let used: i32 = self.items[first..=at]
                .iter()
                .map(|i| height(i) + gap)
                .sum::<i32>()
                - gap;
            if used <= bottom - top {
                break;
            }
            first += 1;
        }
        if first == at && first > 0 && matches!(self.items[first - 1], Item::Head(_)) {
            first -= 1;
        }
        self.top = first;
        let width = m.w as i32 - 2 * m.pad;
        let mut y = top;
        for i in first..self.items.len() {
            let h = height(&self.items[i]);
            // A league's header only with its first row under it.
            let need = match self.items.get(i + 1) {
                Some(next) if matches!(self.items[i], Item::Head(_)) => h + gap + height(next),
                _ => h,
            };
            if y + need > bottom {
                break;
            }
            let rect = Rect::new(m.pad, y, width as u32, h as u32);
            match &self.items[i] {
                Item::Head(text) => self.draw_head(f, cx, rect, text)?,
                Item::Row(n) => self.draw_match(f, cx, rect, &self.visible[*n], *n == focus)?,
            }
            y += h + gap;
        }
        Ok(())
    }

    /// `.lg`: 14, semibold, uppercase, letter-spacing .1em, the secondary
    /// colour; 6 above, 12 in, 2 below.
    fn draw_head(&self, f: &mut Frame, cx: &Cx, rect: Rect, text: &str) -> Result<(), String> {
        let m = cx.m;
        let size = tpx(cx, 14.);
        let st = Style {
            face: Face::Semibold,
            size,
            color: cx.theme.text_secondary,
            tracking: (0.1 * f32::from(size) * 64.).round() as i16,
        };
        f.text(
            &text.to_uppercase(),
            st,
            Rect::new(
                rect.x() + m.px(12.),
                rect.y() + m.px(6.),
                (rect.width() as i32 - 2 * m.px(12.)).max(1) as u32,
                line_h(size),
            ),
            Align::Left,
        )
    }

    /// `.mt2`: the status 62 wide, the home team right-aligned with its
    /// crest after it, the score 58, the crest and the away team; 8 apart,
    /// 12 in.
    fn draw_match(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rect: Rect,
        game: &Match,
        focus: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        if focus {
            f.fill(rect, m.r_item, white(ui::FOCUS_FILL))?;
            ui::ring(f, cx, rect, m.r_item, 2.)?;
        }
        let (pad, gap) = (m.px(12.), m.px(8.));
        let (st_w, sc_w, crest_d) = (m.px(62.), m.px(58.), m.px(30.));
        let inner = rect.width() as i32 - 2 * pad;
        let team_w = (inner - st_w - sc_w - 3 * gap) / 2;
        let x0 = rect.x() + pad;
        let live = is_live(&game.status);
        let ink = status_ink(cx, &game.status);
        let st = style(
            if live { Face::Bold } else { Face::Regular },
            m.small_px,
            ink,
        );
        f.text(
            &status_label(cx, &game.status),
            st,
            Rect::new(x0, rect.y(), st_w as u32, rect.height()),
            Align::Left,
        )?;
        let name_st = style(Face::Regular, m.body_px, cx.theme.text);
        let name_w = (team_w - crest_d - gap).max(1);
        // Home: the name ends where the crest begins.
        let hx = x0 + st_w + gap;
        let mid = rect.center().y();
        f.text(
            &game.home.name,
            name_st,
            Rect::new(hx, rect.y(), name_w as u32, rect.height()),
            Align::Right,
        )?;
        let crest_rect = |x: i32| Rect::new(x, mid - crest_d / 2, crest_d as u32, crest_d as u32);
        crest(f, cx, &game.home, crest_rect(hx + name_w + gap))?;
        let sx = hx + team_w + gap;
        let score = match game.goals {
            Some((a, b)) => format!("{a} – {b}"),
            None => "–".to_owned(),
        };
        let size = tpx(cx, 19.);
        let sc = Style {
            face: Face::Bold,
            size,
            color: cx.theme.text,
            tracking: (0.02 * f32::from(size) * 64.).round() as i16,
        };
        f.text(
            &score,
            sc,
            Rect::new(sx, rect.y(), sc_w as u32, rect.height()),
            Align::Center,
        )?;
        let ax = sx + sc_w + gap;
        crest(f, cx, &game.away, crest_rect(ax))?;
        f.text(
            &game.away.name,
            name_st,
            Rect::new(ax + crest_d + gap, rect.y(), name_w as u32, rect.height()),
            Align::Left,
        )
    }

    fn draw_empty(&self, f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
        let (title, hint) = if self.failed {
            ("player.scr.failed", Some("player.scr.failed_hint"))
        } else if self.pending.is_some() {
            ("player.scr.loading", None)
        } else {
            ("player.scr.none", Some("player.scr.none_hint"))
        };
        let hint = hint.map(|k| cx.t(k));
        ui::empty(f, cx, area, &cx.t(title), hint.as_deref())
    }

    /// One toast for what a fetch settled: the reason ESPN stood in, the
    /// older copy, or nothing.
    fn say(cx: &mut Cx, day: &Day) {
        let key = match day.fell_back {
            Some(ScoresError::Quota) => Some("player.scr.fb_quota"),
            Some(ScoresError::BadKey) => Some("player.scr.fb_badkey"),
            Some(ScoresError::Season) => Some("player.scr.fb_season"),
            _ if day.stale => Some("player.scr.stale"),
            _ => None,
        };
        if let Some(key) = key {
            cx.say(cx.t(key));
        }
    }
}

/// S14a's chip words.
pub fn filter_key(f: Filter) -> &'static str {
    match f {
        Filter::All => "player.scr.filter_all",
        Filter::Live => "player.scr.filter_live",
        Filter::Brazil => "player.scr.filter_brazil",
        Filter::Europe => "player.scr.filter_europe",
    }
}

impl Screen for ScoresScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S14a
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        self.input_list(b, cx)
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        self.draw_list(f, cx)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.visible.is_empty() {
            EMPTY_HINTS
        } else {
            LIST_HINTS
        }
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.pending.map(|_| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        // Back from a match this source could not give: ask for the day
        // again, which falls back to ESPN.
        if std::mem::take(&mut cx.scores_link.reload) {
            self.start(cx, true);
        }
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, got) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            match got.result {
                Ok(day) => {
                    Self::say(cx, &day);
                    self.apply(day);
                }
                Err(e) => {
                    log::info!("Archer Player: scores: {e:?}");
                    if self.all.is_empty() {
                        self.failed = true;
                    } else {
                        cx.say(cx.t("player.scr.refresh_failed"));
                    }
                }
            }
        }
        Nav::Stay
    }
}

// ---- one match ----

struct Loaded {
    result: Result<Detail, ScoresError>,
}

/// S14b (Estatísticas, Eventos) and S14c (Escalações) of the match A
/// picked; X or Left/Right change the tab.
pub struct MatchScreen {
    game: Option<Match>,
    tab: usize,
    detail: Option<Detail>,
    failed: bool,
    scroll: Scroll,
    jobs: Option<Jobs<Loaded>>,
    pending: Option<u64>,
    seq: u64,
    dirty: bool,
}

const TABS: usize = 3;

/// The stat bars' two inks: the home side's blue (`--accent` of the
/// mock-ups) and the away side's orange; the mock-up paints each team's own
/// colours, which no source gives.
const HOME_INK: Rgba = Rgba {
    r: 0x0A,
    g: 0x84,
    b: 0xFF,
    a: 0xFF,
};

impl MatchScreen {
    /// The match of [`Cx::scores_link`]; S14c opens on Escalações. Its
    /// detail is asked for at once, off this thread.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let mut s = MatchScreen {
            game: cx.scores_link.pick.clone(),
            tab: if id == ScreenId::S14c { 2 } else { 0 },
            detail: None,
            failed: false,
            scroll: Scroll::default(),
            jobs: None,
            pending: None,
            seq: 0,
            dirty: true,
        };
        s.start(cx);
        s
    }

    /// 0 Estatísticas, 1 Eventos, 2 Escalações.
    pub fn tab(&self) -> usize {
        self.tab
    }

    pub fn match_id(&self) -> MatchId {
        self.game.as_ref().map(|g| g.id).unwrap_or(MatchId {
            provider: Provider::Espn,
            league: 0,
            id: 0,
        })
    }

    pub fn detail(&self) -> Option<&Detail> {
        self.detail.as_ref()
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    fn jobs(&mut self) -> &Jobs<Loaded> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Asks for the detail. A match on now is asked for again after a
    /// minute, a finished one after a day (Y asks the same way: the
    /// sources have no forced refresh, and finished data does not change).
    fn start(&mut self, cx: &mut Cx) {
        let Some(game) = self.game.clone() else {
            self.failed = true;
            return;
        };
        if let Some(jobs) = &self.jobs {
            jobs.cancel_all();
        }
        self.seq += 1;
        let key = self.seq;
        let http = std::sync::Arc::clone(&cx.scores_http);
        let keys = cx.keys.clone();
        let cache = cache_dir(cx);
        let token = self.jobs().token();
        let live = is_live(&game.status);
        let queued = self.jobs().spawn(key, move || {
            let src = scores::choose(&keys, std::sync::Arc::clone(&http));
            let espn = Espn::new(http);
            Loaded {
                result: scores::detail(&*src, &espn, &cache, &game.id, live, &token),
            }
        });
        if queued {
            self.pending = Some(key);
        } else {
            self.pending = None;
            self.failed = self.detail.is_none();
        }
        self.dirty = true;
    }

    fn set_tab(&mut self, step: isize) {
        self.tab = (self.tab as isize + step).rem_euclid(TABS as isize) as usize;
        self.scroll = Scroll::default();
    }

    /// How many rows the open tab has.
    fn len(&self) -> usize {
        let Some(d) = &self.detail else {
            return 0;
        };
        match self.tab {
            0 => d.stats.len(),
            1 => d.events.len(),
            _ => d.lineups.as_ref().map_or(0, |l| {
                lineup_rows(&l[0], "")
                    .len()
                    .max(lineup_rows(&l[1], "").len())
            }),
        }
    }

    // ---- drawing ----

    fn draw_stats_or_events(&mut self, f: &mut Frame, cx: &Cx, game: &Match) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.scr.title")), "")?;
        chrome::footer_with(f, cx, self.hints(), false)?;
        let mut y = self.draw_header(f, cx, game, m.top_h)?;
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let sh = line_h(small.size) as i32;
        let width = m.w as i32 - 2 * m.pad;
        let mut lines: Vec<String> = Vec::new();
        if let Some(d) = &self.detail {
            let v = venue_line(cx, d);
            if !v.is_empty() {
                lines.push(v);
            }
            if !d.referee.is_empty() {
                lines.push(
                    cx.i18n
                        .format("player.scr.referee", &[("name", &d.referee)]),
                );
            }
        }
        y += m.px(8.);
        for l in &lines {
            ui::line_centered(f, l, small, m.pad, y, width)?;
            y += sh;
        }
        y += m.px(6.);
        let tabs = tab_labels(cx);
        let top = chrome::tabs_plain(f, cx, &tabs, self.tab, y)?;
        let bottom = m.h as i32 - m.foot_h;
        let Some(detail) = self.detail.clone() else {
            return self.draw_empty(f, cx, (top, bottom));
        };
        match self.tab {
            0 => self.draw_stats(f, cx, &detail.stats, (top, bottom)),
            _ => self.draw_events(f, cx, &detail.events, (top, bottom)),
        }
    }

    /// `.mh`: the two teams with their crests (44), the score (34, bold)
    /// and the status pill between them, on glass; the y under it.
    fn draw_header(&self, f: &mut Frame, cx: &Cx, game: &Match, top: i32) -> Result<i32, String> {
        let m = cx.m;
        let width = m.w as i32 - 2 * m.pad;
        let (padx, pady, gap) = (m.px(14.), m.px(10.), m.px(10.));
        let crest_d = m.px(44.);
        let name_st = style(Face::Semibold, tpx(cx, 18.), cx.theme.text);
        let name_h = (f32::from(name_st.size) * 1.2).ceil() as i32;
        let team_h = crest_d + m.px(4.) + name_h;
        let size = tpx(cx, 34.);
        let sc = Style {
            face: Face::Bold,
            size,
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(size) * 64.).round() as i16,
        };
        let score = match game.goals {
            Some((a, b)) => format!("{a} – {b}"),
            None => "–".to_owned(),
        };
        let pill = pill_label(cx, &game.status);
        let live = is_live(&game.status) && matches!(game.status, Status::Live { .. });
        let pill_w = radio::pill_width(f, cx, &pill, live);
        let ph = m.px(22.);
        let sc_w = f.measure(&score, sc) as i32;
        let sc_h = (f32::from(size) * 1.05).round() as i32;
        let center_w = sc_w.max(pill_w);
        let center_h = sc_h + m.px(6.) + ph;
        let h = 2 * pady + team_h.max(center_h);
        let panel = Rect::new(m.pad, top, width as u32, h as u32);
        f.panel(panel, 20. * m.scale, chrome::glass(cx))?;
        let col_w = (width - 2 * padx - center_w - 2 * gap) / 2;
        let mid_y = top + h / 2;
        let team = |f: &mut Frame, t: &Team, x: i32| -> Result<(), String> {
            let y0 = mid_y - team_h / 2;
            crest(
                f,
                cx,
                t,
                Rect::new(
                    x + (col_w - crest_d) / 2,
                    y0,
                    crest_d as u32,
                    crest_d as u32,
                ),
            )?;
            f.text(
                &t.name,
                name_st,
                Rect::new(
                    x,
                    y0 + crest_d + m.px(4.),
                    col_w.max(1) as u32,
                    name_h as u32,
                ),
                Align::Center,
            )
        };
        let x0 = panel.x() + padx;
        team(f, &game.home, x0)?;
        team(f, &game.away, x0 + col_w + gap + center_w + gap)?;
        let cx0 = x0 + col_w + gap;
        let cy = mid_y - center_h / 2;
        f.text(
            &score,
            sc,
            Rect::new(cx0, cy, center_w as u32, sc_h as u32),
            Align::Center,
        )?;
        radio::pill(
            f,
            cx,
            &pill,
            live,
            cx0 + (center_w - pill_w) / 2,
            cy + sc_h + m.px(6.) + ph / 2,
        )?;
        Ok(top + h)
    }

    /// `.sr`: the home value, the label over two bars, the away value;
    /// 38 high.
    fn draw_stats(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        stats: &[Stat],
        (top, bottom): (i32, i32),
    ) -> Result<(), String> {
        if stats.is_empty() {
            return self.draw_note(f, cx, (top, bottom), "player.scr.no_stats");
        }
        let m = cx.m;
        let (row_h, gap) = (m.px(38.), m.px(2.));
        let fit = (((bottom - top + gap) / (row_h + gap)).max(1)) as usize;
        self.scroll.clamp(stats.len());
        let first = self.scroll.view(stats.len(), 1, fit);
        let width = m.w as i32 - 2 * m.pad;
        let (home_ink, away_ink) = (HOME_INK, ui::STAR);
        let val = style(Face::Semibold, m.body_px, cx.theme.text);
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        for (n, s) in stats.iter().enumerate().skip(first).take(fit) {
            let rect = Rect::new(
                m.pad,
                top + (n - first) as i32 * (row_h + gap),
                width as u32,
                row_h as u32,
            );
            if n == self.scroll.focus {
                f.fill(rect, m.r_item, white(ui::FOCUS_FILL))?;
                ui::ring(f, cx, rect, m.r_item, 2.)?;
            }
            let (pad, col, gap_c) = (m.px(12.), m.px(44.), m.px(10.));
            f.text(
                &s.home,
                val,
                Rect::new(rect.x() + pad, rect.y(), col as u32, rect.height()),
                Align::Center,
            )?;
            f.text(
                &s.away,
                val,
                Rect::new(
                    rect.right() - pad - col,
                    rect.y(),
                    col as u32,
                    rect.height(),
                ),
                Align::Center,
            )?;
            let mx = rect.x() + pad + col + gap_c;
            let mw = rect.width() as i32 - 2 * (pad + col + gap_c);
            let (lh, bh, bgap) = (line_h(small.size) as i32, m.px(5.), m.px(4.));
            let y = rect.center().y() - (lh + bgap + bh) / 2;
            f.text(
                &cx.t(stat_key(s.key)),
                small,
                Rect::new(mx, y, mw.max(1) as u32, lh as u32),
                Align::Center,
            )?;
            let by = y + lh + bgap;
            let seg = m.px(3.);
            let room = (mw - seg).max(1) as f32;
            let (a, b) = (
                (room * s.share.0).round() as i32,
                (room * s.share.1).round() as i32,
            );
            let r = (bh as f32 / 2. - 0.75).max(0.);
            match (a > 0, b > 0) {
                (true, true) => {
                    f.fill(Rect::new(mx, by, a as u32, bh as u32), r, home_ink)?;
                    f.fill(
                        Rect::new(mx + a + seg, by, b as u32, bh as u32),
                        r,
                        away_ink,
                    )?;
                }
                (true, false) => f.fill(Rect::new(mx, by, mw as u32, bh as u32), r, home_ink)?,
                (false, true) => f.fill(Rect::new(mx, by, mw as u32, bh as u32), r, away_ink)?,
                (false, false) => {}
            }
        }
        Ok(())
    }

    /// Eventos: the minute between the two sides, each event on its team's
    /// side with what it was under it; 44 high.
    fn draw_events(
        &mut self,
        f: &mut Frame,
        cx: &Cx,
        events: &[Event],
        (top, bottom): (i32, i32),
    ) -> Result<(), String> {
        if events.is_empty() {
            return self.draw_note(f, cx, (top, bottom), "player.scr.no_events");
        }
        let m = cx.m;
        let (row_h, gap) = (m.px(44.), m.px(2.));
        let fit = (((bottom - top + gap) / (row_h + gap)).max(1)) as usize;
        self.scroll.clamp(events.len());
        let first = self.scroll.view(events.len(), 1, fit);
        let width = m.w as i32 - 2 * m.pad;
        let title = style(Face::Semibold, m.body_px, cx.theme.text);
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let (pad, mid_w, gap_c) = (m.px(12.), m.px(52.), m.px(10.));
        for (n, e) in events.iter().enumerate().skip(first).take(fit) {
            let rect = Rect::new(
                m.pad,
                top + (n - first) as i32 * (row_h + gap),
                width as u32,
                row_h as u32,
            );
            if n == self.scroll.focus {
                f.fill(rect, m.r_item, white(ui::FOCUS_FILL))?;
                ui::ring(f, cx, rect, m.r_item, 2.)?;
            }
            let side_w = (rect.width() as i32 - 2 * pad - mid_w - 2 * gap_c) / 2;
            let mx = rect.x() + pad + side_w + gap_c;
            f.text(
                &e.minute,
                style(Face::Semibold, m.body_px, cx.theme.text_secondary),
                Rect::new(mx, rect.y(), mid_w as u32, rect.height()),
                Align::Center,
            )?;
            let (sx, align) = if e.home {
                (rect.x() + pad, Align::Right)
            } else {
                (mx + mid_w + gap_c, Align::Left)
            };
            let (th, sh) = (line_h(title.size) as i32, line_h(small.size) as i32);
            let y = rect.center().y() - (th + sh) / 2;
            f.text(
                &e.player,
                title,
                Rect::new(sx, y, side_w.max(1) as u32, th as u32),
                align,
            )?;
            f.text(
                &event_note(cx, e),
                small,
                Rect::new(sx, y + th, side_w.max(1) as u32, sh as u32),
                align,
            )?;
        }
        Ok(())
    }

    /// S14c: two glass columns, each with its crest, name and formation,
    /// the starters, the substitutes and the coach.
    fn draw_lineups(&mut self, f: &mut Frame, cx: &Cx, game: &Match) -> Result<(), String> {
        let m = cx.m;
        let title = format!(
            "{} {} {}",
            game.home.name,
            game.goals
                .map_or("–".to_owned(), |(a, b)| format!("{a} – {b}")),
            game.away.name
        );
        chrome::top_bar(f, cx, Some(&cx.t("player.scr.title")), &title)?;
        chrome::footer_with(f, cx, self.hints(), false)?;
        let tabs = tab_labels(cx);
        let top = chrome::tabs_plain(f, cx, &tabs, self.tab, m.top_h)?;
        let bottom = m.h as i32 - m.foot_h;
        let Some(lineups) = self.detail.as_ref().and_then(|d| d.lineups.clone()) else {
            let key = if self.pending.is_some() {
                "player.scr.m_loading"
            } else if self.failed {
                "player.scr.m_failed"
            } else {
                "player.scr.no_lineups"
            };
            return self.draw_note(f, cx, (top, bottom), key);
        };
        let gap = m.px(12.);
        let col_w = (m.w as i32 - 2 * m.pad - gap) / 2;
        let col_h = (bottom - top).max(1);
        let teams = [&game.home, &game.away];
        let coach_key = "player.scr.coach";
        let rows: Vec<Vec<LRow>> = lineups
            .iter()
            .map(|l| {
                let coach = if l.coach.is_empty() {
                    String::new()
                } else {
                    cx.i18n.format(coach_key, &[("name", &l.coach)])
                };
                lineup_rows(l, &coach)
            })
            .collect();
        let reserves = cx.t("player.scr.reserves");
        let (pad, row_h, row_gap) = (m.px(8.), m.px(32.), m.px(2.));
        let head_h = m.px(26.) + m.px(2.) + m.px(6.);
        let area = col_h - 2 * pad - head_h;
        let fit = (((area + row_gap) / (row_h + row_gap)).max(1)) as usize;
        let len = rows[0].len().max(rows[1].len());
        self.scroll.clamp(len);
        let first = self.scroll.view(len, 1, fit);
        for c in 0..2 {
            let x = m.pad + c as i32 * (col_w + gap);
            let panel = Rect::new(x, top, col_w as u32, col_h as u32);
            f.panel(panel, 18. * m.scale, chrome::glass(cx))?;
            // `.hd`: the crest, the name, the formation.
            let hy = top + pad + m.px(2.);
            let cd = m.px(26.);
            crest(
                f,
                cx,
                teams[c],
                Rect::new(x + pad + m.px(6.), hy, cd as u32, cd as u32),
            )?;
            let formation = &lineups[c].formation;
            let fw = if formation.is_empty() {
                0
            } else {
                radio::pill_width(f, cx, formation, false)
            };
            let nx = x + pad + m.px(6.) + cd + m.px(8.);
            let nw = col_w - (nx - x) - pad - m.px(6.) - fw - if fw > 0 { m.px(8.) } else { 0 };
            f.text(
                &teams[c].name,
                style(Face::Semibold, tpx(cx, 18.), cx.theme.text),
                Rect::new(nx, hy, nw.max(1) as u32, cd as u32),
                Align::Left,
            )?;
            if fw > 0 {
                radio::pill(
                    f,
                    cx,
                    formation,
                    false,
                    x + col_w - pad - m.px(6.) - fw,
                    hy + cd / 2,
                )?;
            }
            let ry = top + pad + head_h;
            for (n, row) in rows[c].iter().enumerate().skip(first).take(fit) {
                let rect = Rect::new(
                    x + pad,
                    ry + (n - first) as i32 * (row_h + row_gap),
                    (col_w - 2 * pad) as u32,
                    row_h as u32,
                );
                let focus = c == 0 && n == self.scroll.focus && matches!(row, LRow::Player(..));
                self.draw_lrow(f, cx, rect, row, &reserves, focus)?;
            }
        }
        Ok(())
    }

    /// `.lu .r`: the number (14, muted) and the name (15); 32 high.
    fn draw_lrow(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rect: Rect,
        row: &LRow,
        reserves: &str,
        focus: bool,
    ) -> Result<(), String> {
        let m = cx.m;
        if focus {
            f.fill(rect, m.r_item, white(ui::FOCUS_FILL))?;
            ui::ring(f, cx, rect, m.r_item, 2.)?;
        }
        let name_st = Style {
            face: if focus { Face::Semibold } else { Face::Regular },
            size: tpx(cx, 15.),
            color: cx.theme.text,
            tracking: 0,
        };
        match row {
            LRow::Player(num, name) => {
                f.text(
                    num,
                    style(Face::Regular, m.small_px, cx.theme.text_secondary),
                    Rect::new(
                        rect.x() + m.px(2.),
                        rect.y(),
                        m.px(24.) as u32,
                        rect.height(),
                    ),
                    Align::Right,
                )?;
                f.text(
                    name,
                    name_st,
                    Rect::new(
                        rect.x() + m.px(43.),
                        rect.y(),
                        (rect.width() as i32 - m.px(43.) - m.px(8.)).max(1) as u32,
                        rect.height(),
                    ),
                    Align::Left,
                )
            }
            LRow::Reserves => f.text(
                &reserves.to_uppercase(),
                style(Face::Semibold, m.small_px, cx.theme.text_secondary),
                Rect::new(
                    rect.x() + m.px(8.),
                    rect.y(),
                    (rect.width() as i32 - m.px(16.)).max(1) as u32,
                    rect.height(),
                ),
                Align::Left,
            ),
            LRow::Coach(text) => f.text(
                text,
                style(Face::Regular, m.small_px, cx.theme.text_secondary),
                Rect::new(
                    rect.x() + m.px(8.),
                    rect.y(),
                    (rect.width() as i32 - m.px(16.)).max(1) as u32,
                    rect.height(),
                ),
                Align::Left,
            ),
        }
    }

    /// What a tab says when it has nothing: loading, failed, or its note.
    fn draw_note(
        &self,
        f: &mut Frame,
        cx: &Cx,
        area: (i32, i32),
        none: &str,
    ) -> Result<(), String> {
        let (title, hint) = if self.pending.is_some() && self.detail.is_none() {
            ("player.scr.m_loading", None)
        } else if self.failed {
            ("player.scr.m_failed", Some("player.scr.failed_hint"))
        } else {
            (none, None)
        };
        let hint = hint.map(|k| cx.t(k));
        ui::empty(f, cx, area, &cx.t(title), hint.as_deref())
    }

    fn draw_empty(&self, f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
        self.draw_note(f, cx, area, "player.scr.no_stats")
    }
}

enum LRow {
    Player(String, String),
    Reserves,
    Coach(String),
}

/// The starters, then the substitutes under their label, then the coach.
fn lineup_rows(l: &Lineup, coach: &str) -> Vec<LRow> {
    let mut rows: Vec<LRow> = l
        .start
        .iter()
        .map(|(n, p)| LRow::Player(n.clone(), p.clone()))
        .collect();
    if !l.subs.is_empty() {
        rows.push(LRow::Reserves);
        rows.extend(
            l.subs
                .iter()
                .map(|(n, p)| LRow::Player(n.clone(), p.clone())),
        );
    }
    if !coach.is_empty() {
        rows.push(LRow::Coach(coach.to_owned()));
    }
    rows
}

fn tab_labels(cx: &Cx) -> [chrome::Tab; 3] {
    [
        chrome::Tab::Text(cx.t("player.scr.tab_stats")),
        chrome::Tab::Text(cx.t("player.scr.tab_events")),
        chrome::Tab::Text(cx.t("player.scr.tab_lineups")),
    ]
}

/// The catalog key of a stat's name.
fn stat_key(key: &str) -> &'static str {
    match key {
        "possessionPct" => "player.scr.stat_possession",
        "totalShots" => "player.scr.stat_shots",
        "shotsOnTarget" => "player.scr.stat_on_target",
        "wonCorners" => "player.scr.stat_corners",
        "foulsCommitted" => "player.scr.stat_fouls",
        "yellowCards" => "player.scr.stat_yellow",
        "redCards" => "player.scr.stat_red",
        "saves" => "player.scr.stat_saves",
        "offsides" => "player.scr.stat_offsides",
        _ => "player.scr.stat_passes",
    }
}

/// What an event was: its kind, and for a goal the assist, for a
/// substitution who went off.
fn event_note(cx: &Cx, e: &Event) -> String {
    let kind = cx.t(match e.kind {
        EventKind::Goal => "player.scr.ev_goal",
        EventKind::OwnGoal => "player.scr.ev_own_goal",
        EventKind::Penalty => "player.scr.ev_penalty",
        EventKind::MissedPenalty => "player.scr.ev_missed_penalty",
        EventKind::Yellow => "player.scr.ev_yellow",
        EventKind::Red => "player.scr.ev_red",
        EventKind::Sub => "player.scr.ev_sub",
        EventKind::Var => "player.scr.ev_var",
    });
    if e.assist.is_empty() {
        return kind;
    }
    let key = if e.kind == EventKind::Sub {
        "player.scr.sub_off"
    } else {
        "player.scr.assist"
    };
    format!("{kind} · {}", cx.i18n.format(key, &[("name", &e.assist)]))
}

impl Screen for MatchScreen {
    fn id(&self) -> ScreenId {
        if self.tab == 2 {
            ScreenId::S14c
        } else {
            ScreenId::S14b
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::X | Button::Right => self.set_tab(1),
            Button::Left => self.set_tab(-1),
            Button::Up => {
                let n = self.len();
                self.scroll.step(n, -1);
            }
            Button::Down => {
                let n = self.len();
                self.scroll.step(n, 1);
            }
            Button::Y => self.start(cx),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        if let Some(game) = self.game.clone() {
            if self.tab == 2 {
                self.draw_lineups(f, cx, &game)?;
            } else {
                self.draw_stats_or_events(f, cx, &game)?;
            }
        } else {
            chrome::top_bar(f, cx, Some(&cx.t("player.scr.title")), "")?;
            chrome::footer_with(f, cx, self.hints(), false)?;
        }
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        MATCH_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.pending.is_some()
    }

    fn wake_at(&self) -> Option<Instant> {
        self.pending.map(|_| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, got) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            match got.result {
                Ok(d) => {
                    self.detail = Some(d);
                    self.failed = false;
                    self.scroll.clamp(self.len());
                }
                // This source cannot give the match (its key, its quota or
                // its season): back to the list, which asks for the day
                // again and gets ESPN's.
                Err(ScoresError::ReloadDay) => {
                    cx.scores_link.reload = true;
                    cx.say(cx.t("player.scr.reload"));
                    return Nav::Pop;
                }
                Err(e) => {
                    log::info!("Archer Player: scores detail: {e:?}");
                    if self.detail.is_none() {
                        self.failed = true;
                    } else {
                        cx.say(cx.t("player.scr.refresh_failed"));
                    }
                }
            }
        }
        Nav::Stay
    }
}
