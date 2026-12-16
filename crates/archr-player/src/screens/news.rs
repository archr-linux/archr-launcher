//! Notícias (plan 5, Task 4; F019, F107-F110): the list (S13a) and the
//! reader (S13b), one screen whose id follows its view
//! (`maquetes/screens/online.js`, s13a and s13b).
//!
//! The articles come from [`crate::news::fetch`] on a [`Jobs`] worker,
//! never on the render thread; the last answer per (language, filter) is
//! kept in [`Cx::news_cache`] for [`crate::news::NEWS_TTL`] so a visit does
//! not spend NewsData's credits (Y always asks again). Thumbnails and the
//! reader's picture come from [`crate::art::RemoteArt`] (JPEG and PNG: a
//! `.webp` one shows the no-picture look). START (the list) and X (the
//! reader) play the article's video as an owned stream (`Kind::Stream`:
//! no resume, no history, it stops with the app) over S09a; B comes back.
//! SELECT opens Options › Notícias, whose switches decide the sources:
//! back here the list asks again when they changed.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::layout::Class;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::net::Jobs;
use crate::news::{self, Article, Filter, News, Signature, FILTERS};
use crate::screens::icons;
use crate::screens::iptv::tpx;
use crate::screens::ui::{self, Icon, Scroll};
use archr_player_proto::{Item, Kind};
use archr_ui::kit::{Align, Face, Rgba, Style};
use sdl2::rect::Rect;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often the screen looks for the fetch's answer.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// `controls.js`, `news` (A, X, Y, L1R1, B: the footer shows the mock-up's
/// five; START and SELECT are in the commands page).
const LIST_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.read"),
    (Hint::X, "player.hint.filter"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L1R1, "player.hint.scores"),
    (Hint::B, "player.hint.back"),
];
/// The list with nothing in it: what can still be done.
const EMPTY_HINTS: &[(Hint, &str)] = &[
    (Hint::X, "player.hint.filter"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::L1R1, "player.hint.scores"),
    (Hint::B, "player.hint.back"),
];
/// `controls.js`, `reader`.
const READER_HINTS: &[(Hint, &str)] = &[
    (Hint::UD, "player.hint.scroll"),
    (Hint::L1R1, "player.hint.story"),
    (Hint::X, "player.hint.video"),
    (Hint::B, "player.hint.back"),
];
/// The reader of an article with no video: no "Vídeo".
const READER_NO_VIDEO_HINTS: &[(Hint, &str)] = &[
    (Hint::UD, "player.hint.scroll"),
    (Hint::L1R1, "player.hint.story"),
    (Hint::Y, "player.hint.refresh"),
    (Hint::B, "player.hint.back"),
];

/// What a worker brings back.
struct Fetched {
    filter: Filter,
    sig: Signature,
    result: Result<News, String>,
}

pub struct NewsScreen {
    /// S13a, or S13b while an article is open.
    reading: Option<usize>,
    lang: String,
    filter: usize,
    articles: Vec<Article>,
    /// The fetch failed and there is nothing to show.
    failed: bool,
    scroll: Scroll,
    /// The reader's first body line.
    read_top: usize,
    /// The most the reader can scroll (set by the last draw).
    read_max: usize,
    jobs: Option<Jobs<Fetched>>,
    /// The job whose answer is wanted.
    pending: Option<u64>,
    seq: u64,
    /// The sources the shown articles were made for.
    sig: Option<Signature>,
    dirty: bool,
}

impl NewsScreen {
    /// S13a with the first filter; S13b opens the first article (the
    /// capture of the reader). The articles are asked for at once, off
    /// this thread.
    pub fn open(cx: &mut Cx, id: ScreenId) -> Self {
        let mut s = NewsScreen {
            reading: None,
            lang: cx.i18n.language().to_owned(),
            filter: 0,
            articles: Vec::new(),
            failed: false,
            scroll: Scroll::default(),
            read_top: 0,
            read_max: 0,
            jobs: None,
            pending: None,
            seq: 0,
            sig: None,
            dirty: true,
        };
        s.start(cx, false);
        if id == ScreenId::S13b {
            s.reading = Some(0);
        }
        s
    }

    pub fn filter(&self) -> Filter {
        FILTERS[self.filter]
    }

    pub fn articles(&self) -> &[Article] {
        &self.articles
    }

    /// The focused row of the list.
    pub fn focus(&self) -> usize {
        self.scroll.focus
    }

    /// The article open in the reader.
    pub fn reading(&self) -> Option<usize> {
        self.reading
    }

    /// Nothing came and nothing was kept.
    pub fn failed(&self) -> bool {
        self.failed
    }

    fn jobs(&mut self) -> &Jobs<Fetched> {
        self.jobs.get_or_insert_with(Jobs::new)
    }

    /// Shows the kept answer for the filter, or asks for it (`refresh`:
    /// always asks, and the network layer skips its own copy too).
    fn start(&mut self, cx: &mut Cx, refresh: bool) {
        let f = self.filter();
        let sig = news::signature(&cx.prefs.news, &cx.keys);
        if !refresh {
            if let Some(kept) = cx.news_cache.get(&self.lang, f, &sig, Instant::now()) {
                self.cancel();
                self.apply(kept, sig);
                return;
            }
        } else {
            cx.news_cache.forget(&self.lang, f);
        }
        // The signature asked for, even if the answer fails: a change in
        // the sources fires one fetch, not one per poll.
        self.sig = Some(sig.clone());
        self.cancel();
        self.seq += 1;
        let key = self.seq;
        let net = std::sync::Arc::clone(&cx.net);
        let keyed = std::sync::Arc::clone(&cx.news_http);
        let keys = cx.keys.clone();
        let prefs = cx.prefs.news.clone();
        let lang = self.lang.clone();
        let token = self.jobs().token();
        let job_sig = sig.clone();
        let queued = self.jobs().spawn(key, move || Fetched {
            filter: f,
            sig: job_sig,
            result: news::fetch(&net, &*keyed, &keys, &prefs, &lang, f, refresh, &token),
        });
        if queued {
            self.pending = Some(key);
        } else {
            self.pending = None;
            self.failed = self.articles.is_empty();
        }
        self.dirty = true;
    }

    /// Drops the fetch in flight.
    fn cancel(&mut self) {
        if let Some(jobs) = &self.jobs {
            jobs.cancel_all();
        }
        self.pending = None;
    }

    /// Takes `news` as the list, keeping the row (or the article being
    /// read) when it is still there.
    fn apply(&mut self, news: News, sig: Signature) {
        let was = self
            .reading
            .or(Some(self.scroll.focus))
            .and_then(|i| self.articles.get(i))
            .map(|a| a.link.clone())
            .filter(|l| !l.is_empty());
        self.articles = news.articles;
        self.failed = false;
        self.sig = Some(sig);
        let at = was
            .and_then(|l| self.articles.iter().position(|a| a.link == l))
            .unwrap_or(0);
        self.scroll = Scroll { focus: at, top: 0 };
        if self.reading.is_some() {
            if self.articles.is_empty() {
                self.reading = None;
            } else {
                self.reading = Some(at);
                self.read_top = 0;
            }
        }
        self.dirty = true;
    }

    fn set_filter(&mut self, cx: &mut Cx, step: isize) {
        let n = FILTERS.len() as isize;
        self.filter = (self.filter as isize + step).rem_euclid(n) as usize;
        self.articles.clear();
        self.scroll = Scroll::default();
        self.failed = false;
        self.start(cx, false);
    }

    fn video_of(&self, i: usize) -> Option<&Article> {
        self.articles.get(i).filter(|a| a.video.is_some())
    }

    /// The video of article `i` as an owned stream over S09a.
    fn play(&mut self, cx: &mut Cx, i: usize) -> Nav {
        let Some(a) = self.video_of(i) else {
            return Nav::Stay;
        };
        let item = Item {
            path: a.video.clone().unwrap_or_default(),
            title: Some(a.title.clone()),
            artist: Some(a.source.clone()),
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        };
        cx.iptv_live.clear();
        if crate::screens::load(cx, Kind::Stream, vec![item], 0) {
            Nav::Push(ScreenId::S09a)
        } else {
            Nav::Stay
        }
    }

    /// L1/R1 on the list: Placar. Until it is built: "Em breve".
    fn scores(cx: &mut Cx) -> Nav {
        if crate::screens::REGISTERED.contains(&ScreenId::S14a) {
            Nav::Replace(ScreenId::S14a)
        } else {
            cx.say(cx.t("player.soon"));
            Nav::Stay
        }
    }

    fn input_list(&mut self, b: Button, cx: &mut Cx) -> Nav {
        match b {
            Button::Up => {
                self.scroll.step(self.articles.len(), -1);
            }
            Button::Down => {
                self.scroll.step(self.articles.len(), 1);
            }
            Button::Left => self.set_filter(cx, -1),
            Button::Right | Button::X => self.set_filter(cx, 1),
            Button::A if !self.articles.is_empty() => {
                self.reading = Some(self.scroll.focus);
                self.read_top = 0;
            }
            Button::Start => return self.play(cx, self.scroll.focus),
            Button::Y => self.start(cx, true),
            Button::L | Button::R => return Self::scores(cx),
            Button::Select => return Nav::Push(ScreenId::S10n),
            Button::B => return Nav::Pop,
            _ => {}
        }
        Nav::Stay
    }

    fn input_reader(&mut self, b: Button, at: usize, cx: &mut Cx) -> Nav {
        let last = self.articles.len().saturating_sub(1);
        let to = match b {
            Button::Up => {
                self.read_top = self.read_top.saturating_sub(1);
                None
            }
            Button::Down => {
                self.read_top = (self.read_top + 1).min(self.read_max);
                None
            }
            Button::Left | Button::L => Some(at.saturating_sub(1)),
            Button::Right | Button::R => Some((at + 1).min(last)),
            Button::X | Button::Start => return self.play(cx, at),
            Button::Y => {
                self.start(cx, true);
                None
            }
            Button::B => {
                self.reading = None;
                self.scroll.focus = at;
                None
            }
            _ => None,
        };
        if let Some(to) = to.filter(|t| *t != at) {
            self.reading = Some(to);
            self.scroll.focus = to;
            self.read_top = 0;
        }
        Nav::Stay
    }

    // ---- drawing ----

    /// `.chips .pill`: 28 high, 12 in, 6 apart, 14 semibold; the filter
    /// shown white with black words. The y under them (10 below).
    fn draw_chips(&self, f: &mut Frame, cx: &Cx, top: i32) -> Result<i32, String> {
        let m = cx.m;
        let h = m.px(28.);
        let (pad_in, gap) = (m.px(12.), m.px(6.));
        let st = style(Face::Semibold, m.small_px, cx.theme.text_secondary);
        let on = style(Face::Semibold, m.small_px, rgb(0x000000));
        let labels: Vec<String> = FILTERS.iter().map(|f| cx.t(filter_key(*f))).collect();
        let widths: Vec<i32> = labels
            .iter()
            .map(|l| f.measure(l, st).max(f.measure(l, on)) as i32 + 2 * pad_in)
            .collect();
        let room = m.w as i32 - 2 * m.pad;
        // Longer words (other languages): start where the lit one fits.
        let mut first = 0;
        while first < self.filter
            && widths[first..=self.filter].iter().sum::<i32>() + gap * (self.filter - first) as i32
                > room
        {
            first += 1;
        }
        let mut x = m.pad;
        for (i, (l, w)) in labels.iter().zip(&widths).enumerate().skip(first) {
            if x + w > m.w as i32 - m.pad {
                break;
            }
            let r = Rect::new(x, top, *w as u32, h as u32);
            let lit = i == self.filter;
            f.fill(
                r,
                h as f32 / 2.,
                if lit { cx.theme.text } else { white(0x14) },
            )?;
            let s = if lit { on } else { st };
            let lh = line_h(s.size);
            f.text(
                l,
                s,
                Rect::new(r.x(), r.center().y() - lh as i32 / 2, r.width(), lh),
                Align::Center,
            )?;
            x += w + gap;
        }
        Ok(top + h + m.px(10.))
    }

    fn draw_list(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(
            f,
            cx,
            Some(&cx.t("player.crumb.home")),
            &cx.t("player.nws.title"),
        )?;
        let tabs = [
            chrome::Tab::Marked(icons::NEWSPAPER, cx.t("player.nws.tab_news")),
            chrome::Tab::Marked(icons::TROPHY, cx.t("player.nws.tab_scores")),
        ];
        let top = chrome::tabs(f, cx, &tabs, 0)?;
        let top = self.draw_chips(f, cx, top)?;
        let bottom = m.h as i32 - m.foot_h;
        chrome::footer_with(f, cx, self.hints(), false)?;
        if self.articles.is_empty() {
            return self.draw_empty(f, cx, (top, bottom));
        }
        // `.nws .r`: a thumbnail of 54 high with 6 above and below, taller
        // when the title takes two lines.
        let width = (m.w as i32 - 2 * m.pad) as u32;
        let mut shape: Vec<Option<(Vec<String>, i32)>> = vec![None; self.articles.len()];
        let mut shaped = |me: &Self, f: &mut Frame, i: usize| -> (Vec<String>, i32) {
            if shape[i].is_none() {
                shape[i] = Some(me.shape(f, cx, &me.articles[i], width as i32));
            }
            shape[i].clone().unwrap_or_default()
        };
        // The first row shown: the focus and the row after it fit.
        let focus = self.scroll.focus.min(self.articles.len() - 1);
        let mut first = self.scroll.top.min(focus);
        let need = (focus + 1).min(self.articles.len() - 1);
        while first < focus {
            let used: i32 = (first..=need)
                .map(|i| shaped(self, f, i).1 + m.row_gap)
                .sum::<i32>()
                - m.row_gap;
            if used <= bottom - top {
                break;
            }
            first += 1;
        }
        self.scroll.top = first;
        let now = SystemTime::now();
        let mut y = top;
        for i in first..self.articles.len() {
            let (lines, row_h) = shaped(self, f, i);
            if y + row_h > bottom {
                break;
            }
            let rect = Rect::new(m.pad, y, width, row_h as u32);
            self.draw_row(f, cx, rect, (&self.articles[i], &lines), i == focus, now)?;
            y += row_h + m.row_gap;
        }
        Ok(())
    }

    /// The title's lines (at most two) and the row's height.
    fn shape(&self, f: &mut Frame, cx: &Cx, a: &Article, row_w: i32) -> (Vec<String>, i32) {
        let m = cx.m;
        let tx = m.px(12.) + m.px(96.) + m.px(12.);
        let width = (row_w - m.px(12.) - tx).max(1);
        let st = title_style_of(cx);
        let lines = ui::wrap(f, &a.title, st, width, 2);
        let lh = (f32::from(st.size) * 1.25).round() as i32;
        let sub = line_h(cx.m.small_px) as i32;
        let text = lines.len() as i32 * lh + m.px(4.) + sub;
        (lines, m.px(12.) + text.max(m.px(54.)))
    }

    fn draw_row(
        &self,
        f: &mut Frame,
        cx: &Cx,
        rect: Rect,
        (a, lines): (&Article, &[String]),
        focus: bool,
        now: SystemTime,
    ) -> Result<(), String> {
        let m = cx.m;
        let radius = m.r_item;
        if focus {
            f.fill(rect, radius, white(ui::FOCUS_FILL))?;
            ui::ring(f, cx, rect, radius, 2.)?;
        }
        let x = rect.x() + m.px(12.);
        let top = rect.y() + m.px(6.);
        let (tw, th) = (m.px(96.), m.px(54.));
        let thumb = Rect::new(x, top, tw as u32, th as u32);
        ui::picture(
            f,
            cx,
            a.image.as_deref().unwrap_or(""),
            tw as u32,
            thumb,
            10. * m.scale,
            Icon::Svg(icons::NEWSPAPER),
        )?;
        if a.video.is_some() {
            // `.vb`: 22 across, 5 in from the corner, a play icon of 12.
            let d = m.px(22.);
            let badge = Rect::new(
                thumb.x() + m.px(5.),
                thumb.bottom() - m.px(5.) - d,
                d as u32,
                d as u32,
            );
            f.fill(badge, d as f32 / 2., black(0xA6))?;
            let c = badge.center();
            f.svg(
                icons::PLAY,
                ui::square(c.x(), c.y(), m.px(12.)),
                white(0xFF),
            )?;
        }
        let tx = x + tw + m.px(12.);
        let width = (rect.right() - m.px(12.) - tx).max(1);
        let st = title_style_of(cx);
        // `.t`: line-height 1.25.
        let lh = (f32::from(st.size) * 1.25).round() as i32;
        let mut y = top;
        for l in lines {
            f.text(
                l,
                st,
                Rect::new(
                    tx,
                    y + (lh - line_h(st.size) as i32) / 2,
                    width as u32,
                    line_h(st.size),
                ),
                Align::Left,
            )?;
            y += lh;
        }
        y += m.px(4.);
        self.draw_sub(f, cx, (tx, y, width), a, now)
    }

    /// "Urgente · g1 · há 12 min": the tag red and semibold.
    fn draw_sub(
        &self,
        f: &mut Frame,
        cx: &Cx,
        (x, y, width): (i32, i32, i32),
        a: &Article,
        now: SystemTime,
    ) -> Result<(), String> {
        let m = cx.m;
        let st = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let h = line_h(st.size);
        let mut text = a.source.clone();
        if let Some(t) = a.published {
            text = format!("{text} · {}", ago(cx, t, now));
        }
        let mut x = x;
        let mut room = width;
        if a.breaking {
            let tag = cx.t("player.nws.breaking_tag");
            let bad = style(Face::Semibold, m.small_px, cx.theme.danger);
            let w = f.measure(&tag, bad) as i32;
            f.text(&tag, bad, Rect::new(x, y, w as u32 + 1, h), Align::Left)?;
            text = format!(" · {text}");
            x += w;
            room -= w;
        }
        f.text(
            &text,
            st,
            Rect::new(x, y, room.max(1) as u32, h),
            Align::Left,
        )
    }

    fn draw_empty(&self, f: &mut Frame, cx: &Cx, area: (i32, i32)) -> Result<(), String> {
        let (title, hint) = if self.failed {
            ("player.nws.failed", Some("player.nws.failed_hint"))
        } else if self.pending.is_some() {
            ("player.nws.loading", None)
        } else {
            ("player.nws.none", Some("player.nws.none_hint"))
        };
        let hint = hint.map(|k| cx.t(k));
        ui::empty(f, cx, area, &cx.t(title), hint.as_deref())
    }

    fn draw_reader(&mut self, f: &mut Frame, cx: &Cx, at: usize) -> Result<(), String> {
        let m = cx.m;
        chrome::top_bar(f, cx, Some(&cx.t("player.nws.title")), "")?;
        chrome::footer_with(f, cx, self.hints(), false)?;
        let Some(a) = self.articles.get(at) else {
            return Ok(());
        };
        let square = m.class == Class::Square;
        let bottom = m.h as i32 - m.foot_h;
        let panel = Rect::new(
            m.pad,
            m.top_h,
            (m.w as i32 - 2 * m.pad) as u32,
            (bottom - m.top_h).max(1) as u32,
        );
        f.panel(panel, 22. * m.scale, chrome::glass(cx))?;
        let (px, py, gap) = (m.px(18.), m.px(14.), m.px(8.));
        let x = panel.x() + px;
        let width = panel.width() as i32 - 2 * px;
        let mut y = panel.y() + py;
        // `.hi`: 120 high (200 square), the video pill at its corner.
        if a.image.is_some() || a.video.is_some() {
            let h = m.px(if square { 200. } else { 120. });
            let hero = Rect::new(x, y, width as u32, h as u32);
            ui::picture(
                f,
                cx,
                a.image.as_deref().unwrap_or(""),
                width as u32,
                hero,
                14. * m.scale,
                Icon::Svg(icons::NEWSPAPER),
            )?;
            if a.video.is_some() {
                let label = cx.t("player.nws.video");
                let st = style(Face::Semibold, m.small_px, white(0xFF));
                let (ph, i, g, pad) = (m.px(22.), m.px(14.), m.px(5.), m.px(8.));
                let w = pad * 2 + i + g + f.measure(&label, st) as i32;
                let pill = Rect::new(
                    hero.x() + m.px(10.),
                    hero.bottom() - m.px(10.) - ph,
                    w as u32,
                    ph as u32,
                );
                f.fill(pill, ph as f32 / 2., black(0xA6))?;
                let mid = pill.center().y();
                f.svg(
                    icons::PLAY,
                    ui::square(pill.x() + pad + i / 2, mid, i),
                    white(0xFF),
                )?;
                chrome::label(f, &label, st, pill.x() + pad + i + g, mid)?;
            }
            y += h + gap;
        }
        let small = style(Face::Regular, m.small_px, cx.theme.text_secondary);
        let sh = line_h(small.size) as i32;
        let mut meta = a.source.clone();
        if let Some(t) = a.published {
            meta = format!("{meta} · {}", stamp(cx, t));
        }
        f.text(
            &meta,
            small,
            Rect::new(x, y, width as u32, sh as u32),
            Align::Left,
        )?;
        y += sh + gap;
        let h1 = Style {
            face: Face::Bold,
            size: tpx(cx, 22.),
            color: cx.theme.text,
            tracking: (-0.02 * f32::from(tpx(cx, 22.)) * 64.).round() as i16,
        };
        let h1_lh = (f32::from(h1.size) * 1.15).round() as i32;
        for l in ui::wrap(f, &a.title, h1, width, 3) {
            f.text(
                &l,
                h1,
                Rect::new(
                    x,
                    y + (h1_lh - line_h(h1.size) as i32) / 2,
                    width as u32,
                    line_h(h1.size),
                ),
                Align::Left,
            )?;
            y += h1_lh;
        }
        y += gap;
        // The body: paragraphs in lines of 1.45, scrolled by lines.
        let body_st = Style {
            face: Face::Regular,
            size: tpx(cx, if square { 17. } else { 16. }),
            color: Rgba {
                r: 0xEB,
                g: 0xEB,
                b: 0xF5,
                a: 0xD9,
            },
            tracking: 0,
        };
        let lh = (f32::from(body_st.size) * 1.45).round() as i32;
        let mut lines: Vec<Option<String>> = Vec::new();
        for p in a.body.split('\n').filter(|p| !p.trim().is_empty()) {
            if !lines.is_empty() {
                lines.push(None);
            }
            lines.extend(
                ui::wrap(f, p.trim(), body_st, width, usize::MAX)
                    .into_iter()
                    .map(Some),
            );
        }
        let area_bottom = panel.bottom() - py;
        let visible = (((area_bottom - y) + 0) / lh.max(1)).max(1) as usize;
        self.read_max = lines.len().saturating_sub(visible);
        self.read_top = self.read_top.min(self.read_max);
        let gap_p = gap;
        let mut draw_y = y;
        for l in lines.iter().skip(self.read_top) {
            let step = if l.is_some() { lh } else { gap_p };
            if draw_y + step > area_bottom + 1 {
                break;
            }
            if let Some(l) = l {
                f.text(
                    l,
                    body_st,
                    Rect::new(
                        x,
                        draw_y + (lh - line_h(body_st.size) as i32) / 2,
                        width as u32,
                        line_h(body_st.size),
                    ),
                    Align::Left,
                )?;
            }
            draw_y += step;
        }
        Ok(())
    }
}

/// `.nws .t`: the body size, semibold.
fn title_style_of(cx: &Cx) -> Style {
    Style {
        face: Face::Semibold,
        size: cx.m.body_px,
        color: cx.theme.text,
        tracking: 0,
    }
}

fn rgb(c: u32) -> Rgba {
    Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 255,
    }
}

fn black(a: u8) -> Rgba {
    Rgba {
        r: 0,
        g: 0,
        b: 0,
        a,
    }
}

/// S13a's chip words.
pub fn filter_key(f: Filter) -> &'static str {
    match f {
        Filter::All => "player.nws.filter_all",
        Filter::Breaking => "player.nws.filter_breaking",
        Filter::World => "player.nws.filter_world",
        Filter::Crime => "player.nws.filter_crime",
        Filter::Entertainment => "player.nws.filter_entertainment",
        Filter::Sports => "player.nws.filter_sports",
    }
}

/// "há 12 min", "há 3 h", "há 2 dias" (the catalog's `time.*`); a future
/// or missing time reads as the shortest span.
pub fn ago(cx: &Cx, t: SystemTime, now: SystemTime) -> String {
    let secs = now.duration_since(t).map_or(0, |d| d.as_secs());
    let (key, n) = if secs < 3600 {
        ("time.minutes", (secs / 60).max(1))
    } else if secs < 86_400 {
        ("time.hours", secs / 3600)
    } else {
        ("time.days", secs / 86_400)
    };
    cx.i18n.plural(key, n as f64, &[("count", &n.to_string())])
}

/// "8 dez 2026, 14:05" on the console's clock (the catalog's
/// `saves.date_long` and `saves.months`).
pub fn stamp(cx: &Cx, t: SystemTime) -> String {
    let unix = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let Some(tm) = archr_ui::status::local_time(unix) else {
        return String::new();
    };
    let months = cx.t("saves.months");
    let month = months
        .split_whitespace()
        .nth(tm.tm_mon.clamp(0, 11) as usize)
        .unwrap_or("")
        .to_owned();
    cx.i18n.format(
        "saves.date_long",
        &[
            ("d", &tm.tm_mday.to_string()),
            ("month_name", &month),
            ("year", &(tm.tm_year + 1900).to_string()),
            ("time", &archr_ui::status::local_clock(unix, false)),
        ],
    )
}

impl Screen for NewsScreen {
    fn id(&self) -> ScreenId {
        if self.reading.is_some() {
            ScreenId::S13b
        } else {
            ScreenId::S13a
        }
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match self.reading {
            Some(at) => self.input_reader(b, at, cx),
            None => self.input_list(b, cx),
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        match self.reading {
            Some(at) => self.draw_reader(f, cx, at)?,
            None => self.draw_list(f, cx)?,
        }
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        match self.reading {
            Some(at) if self.articles.get(at).is_some_and(|a| a.video.is_some()) => READER_HINTS,
            Some(_) => READER_NO_VIDEO_HINTS,
            None if self.articles.is_empty() => EMPTY_HINTS,
            None => LIST_HINTS,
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
        let done = self.jobs.as_ref().map(Jobs::poll).unwrap_or_default();
        for (key, got) in done {
            if self.pending != Some(key) {
                continue;
            }
            self.pending = None;
            self.dirty = true;
            match got.result {
                Ok(news) => {
                    let stale = news.stale;
                    cx.news_cache.put(
                        &self.lang,
                        got.filter,
                        got.sig.clone(),
                        news.clone(),
                        Instant::now(),
                    );
                    self.apply(news, got.sig);
                    if stale {
                        cx.say(cx.t("player.nws.stale"));
                    }
                }
                Err(e) => {
                    log::info!("Archer Player: news: {e}");
                    if self.articles.is_empty() {
                        self.failed = true;
                        self.reading = None;
                    } else {
                        cx.say(cx.t("player.nws.refresh_failed"));
                    }
                }
            }
        }
        self.resync(cx)
    }
}

impl NewsScreen {
    /// Back from Options: the sources changed, so ask again.
    fn resync(&mut self, cx: &mut Cx) -> Nav {
        if self.pending.is_none() {
            if let Some(shown) = &self.sig {
                if *shown != news::signature(&cx.prefs.news, &cx.keys) {
                    self.start(cx, false);
                }
            }
        }
        Nav::Stay
    }
}
