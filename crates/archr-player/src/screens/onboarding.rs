//! The first run (F001, F002, F007, F008, F161, F162): the splash (S00),
//! the welcome (S01), the commands (S04, `commands.rs`) and what's new
//! (S05), then the home. `--open FILE` goes straight to the player.
//!
//! The app starts with every step it needs already on the stack, the home
//! at its root: each step pops itself when done, and the next one is under
//! it. A step is saved in `preferences.json` only when it is finished
//! (Começar on S01, Continuar on S04, closing S05), so a power cut on any
//! of them asks it again.
use crate::app::{Cx, Frame};
use crate::chrome::{self, line_h, style, white};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId, Stack};
use crate::screens::music::{glow, Wash};
use crate::screens::{self, icons, ui, Open};
use archr_ui::kit::Glyph;
use archr_ui::kit::{Face, Rgba, Style};
use archr_ui::theme::Gradient;
use sdl2::rect::Rect;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The steps of a start, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Splash,
    Welcome,
    Tutorial,
    WhatsNew,
    Home,
}

impl Step {
    pub fn screen(self) -> ScreenId {
        match self {
            Step::Splash => ScreenId::S00,
            Step::Welcome => ScreenId::S01,
            Step::Tutorial => ScreenId::S04(0),
            Step::WhatsNew => ScreenId::S05,
            Step::Home => ScreenId::S06a,
        }
    }
}

/// The screens a start goes through, first to last: none with `--open
/// FILE` (the player at once); else the splash, the welcome until it was
/// finished, the commands until they were seen, the news of `version`
/// when it has news not yet closed, and the home.
pub fn first_screens(p: &crate::prefs::Prefs, version: &str, open_file: bool) -> Vec<ScreenId> {
    if open_file {
        return Vec::new();
    }
    let mut steps = vec![Step::Splash];
    if !p.onboarding_done {
        steps.push(Step::Welcome);
    }
    if !p.tutorial_done {
        steps.push(Step::Tutorial);
    }
    if p.seen_version != version && news_for(version).is_some() {
        steps.push(Step::WhatsNew);
    }
    steps.push(Step::Home);
    steps.into_iter().map(Step::screen).collect()
}

/// The stack of a start: the home at the root and the other steps over
/// it, the first on top.
pub fn first_stack(cx: &mut Cx, version: &str, open_file: bool) -> Stack {
    let steps = first_screens(&cx.prefs, version, open_file);
    let mut build = |id: ScreenId, cx: &mut Cx| screens::build(id, cx);
    let mut stack = Stack::new(build(ScreenId::S06a, cx));
    for id in steps.iter().rev().filter(|id| **id != ScreenId::S06a) {
        stack.apply(Nav::Push(*id), cx, &mut build);
    }
    stack
}

// ---------- S00: the splash ----------

/// The splash never stays longer: the warm-ups go on in the background.
pub const SPLASH_CAP: Duration = Duration::from_secs(3);

/// The splash's chips, in the mock-up's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chip {
    Library,
    Radio,
    Iptv,
    /// Placar: no scores before phase 6; it lights with the last.
    Scores,
}

const CHIPS: [Chip; 4] = [Chip::Library, Chip::Radio, Chip::Iptv, Chip::Scores];

impl Chip {
    fn key(self) -> &'static str {
        match self {
            Chip::Library => "player.splash.chip_library",
            Chip::Radio => "player.splash.chip_radio",
            Chip::Iptv => "player.splash.chip_iptv",
            Chip::Scores => "player.splash.chip_scores",
        }
    }
}

/// Work done while the splash shows, on its own thread; its chip lights
/// when it ends.
pub struct Warmup {
    chip: Chip,
    run: Box<dyn FnOnce() + Send>,
}

impl Warmup {
    pub fn new(chip: Chip, run: impl FnOnce() + Send + 'static) -> Self {
        Warmup {
            chip,
            run: Box::new(run),
        }
    }
}

/// The app's warm-ups, from the disk only (never waiting for the
/// network): the library's index is already loaded when the window opens
/// (`LibraryHandle::start`), the radio's directory tab and the IPTV lists
/// as last kept, read into the system's file cache for their screens.
fn app_warmups(cx: &Cx) -> Vec<Warmup> {
    let lang = cx.i18n.language().to_owned();
    let cc = crate::radio::region_code(&lang).to_owned();
    let tab = cx.radio_tab;
    let net = Arc::clone(&cx.net);
    let radio_cc = cc.clone();
    let iptv_net = Arc::clone(&cx.net);
    let builtin = cx.at(crate::iptv::sources::BUILTIN_PATH);
    vec![
        Warmup::new(Chip::Library, || {}),
        Warmup::new(Chip::Radio, move || {
            let _ = crate::radio::cached_tab(&net, tab, &radio_cc);
        }),
        Warmup::new(Chip::Iptv, move || {
            let lang3 = crate::iptv::sources::lang3(&lang);
            let _ = crate::iptv::sources::cached_public(&iptv_net, &cc, lang3);
            let _ = crate::iptv::sources::builtin(&builtin);
        }),
    ]
}

/// S00: the mark, the version, the progress and the chips while the
/// warm-ups run; no minimum time, never longer than [`SPLASH_CAP`]
/// (KPlayer's `run_boot_splash`, F001).
pub struct Splash {
    started: Instant,
    jobs: Vec<(Chip, Arc<AtomicBool>)>,
    /// A capture's state: this many chips lit, nothing running.
    fixed: Option<usize>,
    lit_count: usize,
    wash: Wash,
    dirty: bool,
}

impl Splash {
    /// Starts `warmups`, each on its own thread, at `now`.
    pub fn start(warmups: Vec<Warmup>, now: Instant) -> Self {
        let mut jobs = Vec::with_capacity(warmups.len());
        for w in warmups {
            let done = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&done);
            let run = w.run;
            let spawned = std::thread::Builder::new()
                .name("splash-warmup".into())
                .spawn(move || {
                    run();
                    flag.store(true, Ordering::Release);
                });
            if let Err(e) = spawned {
                log::warn!("Archer Player: warm-up thread: {e}");
                done.store(true, Ordering::Release);
            }
            jobs.push((w.chip, done));
        }
        Splash {
            started: now,
            jobs,
            fixed: None,
            lit_count: 0,
            wash: Wash::default(),
            dirty: true,
        }
    }

    /// The app's splash.
    pub fn for_app(cx: &Cx) -> Self {
        Self::start(app_warmups(cx), Instant::now())
    }

    /// The mock-up's moment: the first `lit` chips lit, standing still.
    pub fn frozen(lit: usize) -> Self {
        let mut s = Self::start(Vec::new(), Instant::now());
        s.fixed = Some(lit.min(CHIPS.len()));
        s
    }

    fn all_done(&self) -> bool {
        self.jobs.iter().all(|(_, d)| d.load(Ordering::Acquire))
    }

    /// The chips lit, in order: a warm-up's when it ended, the others
    /// (Placar) with the last.
    pub fn lit(&self) -> Vec<Chip> {
        if let Some(n) = self.fixed {
            return CHIPS[..n].to_vec();
        }
        let all = self.all_done();
        CHIPS
            .iter()
            .copied()
            .filter(|c| match self.jobs.iter().find(|(chip, _)| chip == c) {
                Some((_, done)) => done.load(Ordering::Acquire),
                None => all,
            })
            .collect()
    }

    /// The bar, 0 to 1: KPlayer's steps (0.14, then 0.24 a warm-up, full
    /// when all ended).
    pub fn progress(&self) -> f32 {
        let lit = self.lit();
        if lit.len() == CHIPS.len() {
            return 1.;
        }
        0.14 + 0.24 * lit.len() as f32
    }

    fn stage(&self) -> &'static str {
        let lit = self.lit();
        if lit.len() == CHIPS.len() {
            "player.splash.ready"
        } else if !lit.contains(&Chip::Library) {
            "player.splash.library"
        } else {
            "player.splash.online"
        }
    }

    /// At `now`: the next step (Pop) once every warm-up ended or at
    /// [`SPLASH_CAP`]; Stay before.
    pub fn step(&mut self, now: Instant) -> Nav {
        if self.fixed.is_some() {
            return Nav::Stay;
        }
        let n = self.lit().len();
        if n != self.lit_count {
            self.lit_count = n;
            self.dirty = true;
        }
        if self.all_done() || now.saturating_duration_since(self.started) >= SPLASH_CAP {
            Nav::Pop
        } else {
            Nav::Stay
        }
    }
}

/// The Archer Player mark (`.brand`): a rounded square of the brand
/// gradient with a light at its top left, its glow below and the
/// `audio-lines` mark in white, `side` px a side at (`x`, `y`).
pub(crate) fn brand(
    f: &mut Frame,
    cx: &Cx,
    wash: &mut Wash,
    x: i32,
    y: i32,
    side: i32,
) -> Result<(), String> {
    let s = cx.m.scale;
    let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
    let (cxf, cyf, sf) = (
        x as f32 + side as f32 / 2.,
        y as f32 + side as f32 / 2.,
        side as f32,
    );
    // `box-shadow: 0 12 30 #0A84FF55`.
    wash.clear();
    glow(
        wash,
        (cxf, cyf + 12. * s),
        (sf * 0.5 + 24. * s, sf * 0.5 + 24. * s),
        rgb(0x0A84FF),
        &[(0., 0.3), (0.5, 0.12), (1., 0.)],
    );
    wash.draw(f)?;
    let rect = Rect::new(x, y, side as u32, side as u32);
    let radius = f.radius(rect, sf * 0.27);
    let rgba = |c: u32| Rgba {
        r: (c >> 16) as u8,
        g: (c >> 8) as u8,
        b: c as u8,
        a: 0xFF,
    };
    f.shapes.shaded(
        f.canvas,
        rect,
        radius,
        &Gradient {
            from: rgba(0x0A84FF),
            to: rgba(0xBF5AF2),
            angle: 145.,
        },
        None,
    )?;
    // `radial-gradient(80% 80% at 25% 20%, #5EB5FF, transparent 60%)`.
    wash.clear();
    glow(
        wash,
        (x as f32 + sf * 0.3, y as f32 + sf * 0.27),
        (sf * 0.27, sf * 0.27),
        rgb(0x5EB5FF),
        &[(0., 0.75), (0.6, 0.25), (1., 0.)],
    );
    wash.draw(f)?;
    // `inset 0 1 0 #FFFFFF59`: a light along the top edge.
    let inset = (radius * f.shapes.corners()).ceil() as i32;
    if side > 2 * inset {
        f.fill(
            Rect::new(
                x + inset,
                y + (s.round() as i32).max(1) - 1,
                (side - 2 * inset) as u32,
                (s.round() as u32).max(1),
            ),
            0.,
            white(0x30),
        )?;
    }
    let mark = (side as f32 * 0.5).round() as i32;
    f.svg(
        icons::BRAND,
        ui::square(x + side / 2, y + side / 2, mark),
        white(0xFF),
    )
}

impl Screen for Splash {
    fn id(&self) -> ScreenId {
        ScreenId::S00
    }

    fn input(&mut self, _b: Button, _cx: &mut Cx) -> Nav {
        Nav::Stay
    }

    fn poll(&mut self, _cx: &mut Cx) -> Nav {
        self.step(Instant::now())
    }

    fn loading(&self) -> bool {
        self.fixed.is_none() && !self.all_done()
    }

    fn wake_at(&self) -> Option<Instant> {
        // Look at the warm-ups again soon, while they run.
        (self.fixed.is_none()).then(|| Instant::now() + Duration::from_millis(40))
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = cx.m;
        let s = m.scale;
        let (w, h) = (m.w as f32, m.h as f32);
        // `.wash.bleed`: two soft lights behind the mark.
        self.wash.clear();
        glow(
            &mut self.wash,
            (w * 0.5, h * 0.4),
            (0.35 * w, 0.35 * h),
            [0x0A, 0x84, 0xFF],
            &[(0., 0.2), (0.35, 0.09), (0.7, 0.)],
        );
        glow(
            &mut self.wash,
            (w * 0.6, h * 0.6),
            (0.3 * w, 0.3 * h),
            [0xBF, 0x5A, 0xF2],
            &[(0., 0.14), (0.35, 0.06), (0.7, 0.)],
        );
        self.wash.draw(f)?;
        // `.sp`: the column centred, gap 14: the mark (88), the name (32
        // bold), the version pill, the progress (margin-top 10: bar 280
        // wide and the stage, 8 apart) and the chips (margin-top 6).
        let gap = m.px(14.);
        let side = m.px(88.);
        let name = Style {
            face: Face::Bold,
            size: ((32. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.025 * 32. * s * 64.).round() as i16,
        };
        let name_h = (f32::from(name.size) * 1.2).round() as i32;
        let pill_h = m.px(22.);
        let bar_h = m.px(6.);
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let sub_h = (f32::from(sub.size) * 1.2).round() as i32;
        let prog_h = bar_h + m.px(8.) + sub_h;
        let chip_h = m.px(28.);
        let total =
            side + gap + name_h + gap + pill_h + gap + m.px(10.) + prog_h + gap + m.px(6.) + chip_h;
        let mid_x = m.w as i32 / 2;
        let mut y = (m.h as i32 - total) / 2;
        let mut brand_wash = Wash::default();
        brand(f, cx, &mut brand_wash, mid_x - side / 2, y, side)?;
        y += side + gap;
        ui::line_centered(f, &cx.t("player.name"), name, 0, y, m.w as i32)?;
        y += name_h + gap;
        let version = crate::screens::options::VERSION;
        let pw = crate::screens::radio::pill_width(f, cx, version, false);
        crate::screens::radio::pill(f, cx, version, false, mid_x - pw / 2, y + pill_h / 2)?;
        y += pill_h + gap + m.px(10.);
        let bar_w = m.px(280.);
        let bar = Rect::new(mid_x - bar_w / 2, y, bar_w as u32, bar_h as u32);
        f.fill(bar, bar_h as f32 / 2., white(0x2E))?;
        let filled = (bar_w as f32 * self.progress()).round() as i32;
        if filled > 0 {
            f.fill(
                Rect::new(bar.x(), y, filled as u32, bar_h as u32),
                bar_h as f32 / 2.,
                cx.theme.highlight_bg,
            )?;
        }
        y += bar_h + m.px(8.);
        ui::line_centered(f, &cx.t(self.stage()), sub, 0, y, m.w as i32)?;
        y += sub_h + gap + m.px(6.);
        // `.chips .pill` (28 high, padding 0 12, 14; `.lit`: #0A84FF33
        // with #8FC7FF and a check), 8 apart.
        let lit = self.lit();
        let st = style(Face::Semibold, m.small_px, cx.theme.text);
        let lit_ink = Rgba {
            r: 0x8F,
            g: 0xC7,
            b: 0xFF,
            a: 0xFF,
        };
        let check = m.px(14.);
        let chips: Vec<(String, bool, i32)> = CHIPS
            .iter()
            .map(|c| {
                let text = cx.t(c.key());
                let on = lit.contains(c);
                let tw = f.measure(&text, st) as i32;
                let cw = 2 * m.px(12.) + tw + if on { check + m.px(5.) } else { 0 };
                (text, on, cw)
            })
            .collect();
        let cgap = m.px(8.);
        let row_w: i32 = chips.iter().map(|c| c.2).sum::<i32>() + cgap * (chips.len() as i32 - 1);
        let mut x = mid_x - row_w / 2;
        let cmid = y + chip_h / 2;
        for (text, on, cw) in &chips {
            let r = Rect::new(x, y, *cw as u32, chip_h as u32);
            let fill = if *on {
                Rgba {
                    r: 0x0A,
                    g: 0x84,
                    b: 0xFF,
                    a: 0x33,
                }
            } else {
                white(0x1F)
            };
            f.fill(r, chip_h as f32 / 2., fill)?;
            let mut tx = x + m.px(12.);
            let ink = if *on { lit_ink } else { cx.theme.text };
            if *on {
                f.icon(
                    Glyph::Check,
                    Rect::new(tx, cmid - check / 2, check as u32, check as u32),
                    lit_ink,
                )?;
                tx += check + m.px(5.);
            }
            chrome::label(f, text, Style { color: ink, ..st }, tx, cmid)?;
            x += cw + cgap;
        }
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        &[]
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}

// ---------- S01: the welcome ----------

const WELCOME_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.start"),
    (Hint::Y, "player.hint.terms"),
    (Hint::UD, "player.hint.choose"),
];

/// S01 (F002): Idioma and Tema show the system's choices (they are the
/// launcher's: A or Left/Right on them say where to change them), then
/// Começar and Termos de uso. Y opens the terms, X starts at once.
pub struct Welcome {
    /// 0 Idioma, 1 Tema, 2 Começar, 3 Termos de uso.
    focus: usize,
    wash: Wash,
    dirty: bool,
}

impl Welcome {
    pub fn new(_cx: &Cx) -> Self {
        Welcome {
            focus: 0,
            wash: Wash::default(),
            dirty: true,
        }
    }

    /// Idioma and Tema with the system's values.
    pub fn rows(&self, cx: &Cx) -> Vec<(String, String)> {
        let lang = cx.i18n.language();
        let base = lang.split('_').next().unwrap_or(lang);
        let key = format!("settings.lang_{base}");
        let language = if cx.i18n.has(&key) {
            cx.t(&key)
        } else {
            cx.t("player.options.system")
        };
        let theme = cx
            .theme
            .name
            .get(lang)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| cx.t("player.options.system"));
        vec![
            (cx.t("player.opt.language"), language),
            (cx.t("player.opt.theme"), theme),
        ]
    }

    fn finish(cx: &mut Cx) -> Nav {
        cx.prefs.onboarding_done = true;
        cx.save_prefs();
        Nav::Pop
    }

    fn terms(cx: &mut Cx) -> Nav {
        cx.pending = Some(Open::Terms {
            page: 0,
            from: ScreenId::S01,
        });
        Nav::Push(ScreenId::S02)
    }
}

impl Screen for Welcome {
    fn id(&self) -> ScreenId {
        ScreenId::S01
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match (b, self.focus) {
            (Button::Up, 0) => {}
            (Button::Up, 1) => self.focus = 0,
            (Button::Up, _) => self.focus = 1,
            (Button::Down, 0) => self.focus = 1,
            (Button::Down, 1) => self.focus = 2,
            (Button::Down, _) => {}
            (Button::A | Button::Left | Button::Right, 0 | 1) => {
                cx.say(cx.t("player.options.system_owned"))
            }
            (Button::Left, _) => self.focus = 2,
            (Button::Right, _) => self.focus = 3,
            (Button::A, 3) | (Button::Y, _) => return Self::terms(cx),
            (Button::A | Button::X, _) => return Self::finish(cx),
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = cx.m;
        let s = m.scale;
        chrome::top_bar(f, cx, None, "")?;
        // `.wl`: at most 520 wide, centred in the body, gap 16: the head
        // (mark 64, `.lt` and `.sub`), the group of two rows, the buttons.
        let w = m.px(520.).min(m.w as i32 - 2 * m.pad);
        let x = (m.w as i32 - w) / 2;
        let gap = m.px(16.);
        let head = m.px(64.);
        let (gpad, row_h, border) = (m.px(4.), m.row_h, 1);
        let group_h = 2 * row_h + 2 * (gpad + border);
        let btn_h = m.px(40.);
        let total = head + gap + group_h + gap + btn_h;
        let body_top = m.top_h;
        let body_h = m.h as i32 - m.foot_h - body_top;
        let mut y = body_top + (body_h - total) / 2;
        brand(f, cx, &mut self.wash, x, y, head)?;
        let lt = Style {
            face: Face::Bold,
            size: ((28. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.022 * 28. * s * 64.).round() as i16,
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let lt_h = (f32::from(lt.size) * 1.1).round() as i32;
        let sub_h = line_h(sub.size) as i32;
        let tx = x + head + m.px(16.);
        let tw = x + w - tx;
        let block = lt_h + m.px(4.) + sub_h;
        let ty = y + (head - block) / 2;
        let lh = line_h(lt.size) as i32;
        ui::line(
            f,
            &cx.t("player.welcome.title"),
            lt,
            tx,
            ty + lt_h / 2 - lh / 2,
            tw,
        )?;
        ui::line(
            f,
            &cx.t("player.welcome.text"),
            sub,
            tx,
            ty + lt_h + m.px(4.),
            tw,
        )?;
        y += head + gap;
        let group = Rect::new(x, y, w as u32, group_h as u32);
        f.panel(group, m.r_card, (white(0x0D), white(0x14), None))?;
        let rows = self.rows(cx);
        let icons = [
            (icons::LANGUAGES, 0x5E5CE6u32),
            (icons::PALETTE, 0xBF5AF2u32),
        ];
        for (i, ((title, value), (svg, color))) in rows.iter().zip(icons).enumerate() {
            let r = Rect::new(
                x + border + gpad,
                y + border + gpad + i as i32 * row_h,
                (w - 2 * (border + gpad)) as u32,
                row_h as u32,
            );
            if i == 1 && self.focus > 1 {
                // `.group .r + .r::before`: the hairline, none by the focus.
                f.fill(
                    Rect::new(
                        r.x() + m.px(12.),
                        r.y() - 1,
                        (r.width() as i32 - 2 * m.px(12.)).max(1) as u32,
                        1,
                    ),
                    0.,
                    white(0x14),
                )?;
            }
            let mut row = ui::Row::new(title);
            row.value = Some(value);
            row.trail = ui::Trail::Chevron;
            row.focus = self.focus == i;
            row.lead = ui::Lead::Tile(
                Rgba {
                    r: (color >> 16) as u8,
                    g: (color >> 8) as u8,
                    b: color as u8,
                    a: 0xFF,
                },
                ui::Icon::Svg(svg),
            );
            ui::row(f, cx, r, &row)?;
        }
        y += group_h + gap;
        // `.btn.pri` Começar and `.btn` Termos de uso, 10 apart.
        let label = style(Face::Semibold, m.body_px, cx.theme.text);
        let mut bx = x;
        for (i, key) in ["player.hint.start", "player.opt.terms"].iter().enumerate() {
            let text = cx.t(key);
            let bw = f.measure(&text, label) as i32 + 2 * m.px(18.);
            let r = Rect::new(bx, y, bw as u32, btn_h as u32);
            let (fill, ink) = if i == 0 {
                (
                    cx.theme.text,
                    Rgba {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0xFF,
                    },
                )
            } else {
                (white(0x1F), cx.theme.text)
            };
            f.fill(r, btn_h as f32 / 2., fill)?;
            if self.focus == 2 + i {
                ui::ring(f, cx, r, btn_h as f32 / 2., 2.)?;
            }
            chrome::label(
                f,
                &text,
                Style {
                    color: ink,
                    ..label
                },
                bx + m.px(18.),
                y + btn_h / 2,
            )?;
            bx += bw + m.px(10.);
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        WELCOME_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}

// ---------- S05: what's new ----------

/// The news of the versions, carried inside the app.
const NEWS: &str = include_str!("../../data/novidades.toml");

/// One version's news: its date (`YYYY-MM-DD`) and its rows (an icon of
/// [`news_icon`] and a catalog key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhatsNew {
    pub version: String,
    pub date: String,
    pub items: Vec<(String, String)>,
}

#[derive(serde::Deserialize)]
struct NewsFile {
    version: Vec<NewsEntry>,
}

#[derive(serde::Deserialize)]
struct NewsEntry {
    version: String,
    date: String,
    items: Vec<(String, String)>,
}

/// The news of `version`, if `novidades.toml` has any.
pub fn news_for(version: &str) -> Option<WhatsNew> {
    let file: NewsFile = match toml::from_str(NEWS) {
        Ok(f) => f,
        Err(e) => {
            log::warn!("Archer Player: novidades.toml: {e}");
            return None;
        }
    };
    file.version
        .into_iter()
        .find(|v| v.version == version && !v.items.is_empty())
        .map(|v| WhatsNew {
            version: v.version,
            date: v.date,
            items: v.items,
        })
}

/// A news row's icon and its tile's colour (`s05-novidades`).
pub fn news_icon(name: &str) -> Option<(&'static str, u32)> {
    Some(match name {
        "library" => (icons::LIBRARY, 0xFF375F),
        "mic-vocal" => (icons::MIC_VOCAL, 0xBF5AF2),
        "audio-lines" => (icons::AUDIO_LINES, 0x0A84FF),
        "tv" => (icons::TV, 0x30B0C7),
        "radio" => (icons::RADIO, 0xFF9F0A),
        "gamepad-2" => (icons::GAMEPAD_2, 0x30D158),
        "palette" => (icons::PALETTE, 0xFF9F0A),
        "newspaper" => (icons::NEWSPAPER, 0xFF453A),
        "cloud-sun" => (icons::CLOUD_SUN, 0x0A84FF),
        "folder" => (icons::FOLDER, 0xFF9F0A),
        "wifi" => (icons::WIFI, 0x30B0C7),
        "house" => (icons::HOUSE, 0x30D158),
        "gauge" => (icons::GAUGE, 0x5E5CE6),
        _ => return None,
    })
}

const NEWS_HINTS: &[(Hint, &str)] = &[
    (Hint::A, "player.hint.close"),
    (Hint::UD, "player.hint.scroll"),
];

/// S05 (F008): the version's rows; Up/Down move through them, A or B
/// close and keep the version as seen.
pub struct NewsScreen {
    news: WhatsNew,
    scroll: ui::Scroll,
    wash: Wash,
    dirty: bool,
}

impl NewsScreen {
    pub fn new(version: &str) -> Self {
        NewsScreen {
            news: news_for(version).unwrap_or_else(|| WhatsNew {
                version: version.to_owned(),
                date: String::new(),
                items: Vec::new(),
            }),
            scroll: ui::Scroll::default(),
            wash: Wash::default(),
            dirty: true,
        }
    }

    /// "8 de dezembro de 2026".
    fn date(&self, cx: &Cx) -> String {
        let mut parts = self.news.date.split('-');
        let (Some(y), Some(mo), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
            return self.news.date.clone();
        };
        let (Ok(mo), Ok(d)) = (mo.parse::<u32>(), d.parse::<u32>()) else {
            return self.news.date.clone();
        };
        cx.i18n.format(
            "player.news.date",
            &[
                ("day", &d.to_string()),
                ("month", &cx.t(&format!("player.home.month_{mo}"))),
                ("year", y),
            ],
        )
    }
}

impl Screen for NewsScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S05
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        let n = self.news.items.len();
        match b {
            Button::Up => {
                self.scroll.focus = self.scroll.focus.saturating_sub(1);
            }
            Button::Down => {
                self.scroll.focus = (self.scroll.focus + 1).min(n.saturating_sub(1));
            }
            Button::A | Button::B => {
                if cx.prefs.seen_version != self.news.version {
                    cx.prefs.seen_version = self.news.version.clone();
                    cx.save_prefs();
                }
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = cx.m;
        let s = m.scale;
        chrome::top_bar(f, cx, None, &cx.t("player.news.title"))?;
        // `.nv`: gap 12; the head (mark 48, `.h1` and `.sub`), the rows.
        let x = m.pad;
        let w = m.w as i32 - 2 * m.pad;
        let mut y = m.top_h;
        let head = m.px(48.);
        brand(f, cx, &mut self.wash, x, y, head)?;
        let h1 = Style {
            face: Face::Bold,
            size: ((22. * s - 0.01).ceil() as u16).max(1),
            color: cx.theme.text,
            tracking: (-0.02 * 22. * s * 64.).round() as i16,
        };
        let sub = style(Face::Regular, m.hint_px, cx.theme.text_secondary);
        let h1_h = (f32::from(h1.size) * 1.15).round() as i32;
        let sub_h = line_h(sub.size) as i32;
        let block = h1_h + m.px(2.) + sub_h;
        let tx = x + head + m.px(14.);
        let ty = y + (head - block) / 2;
        let lh = line_h(h1.size) as i32;
        let title = format!("{} {}", cx.t("player.name"), self.news.version);
        ui::line(f, &title, h1, tx, ty + h1_h / 2 - lh / 2, x + w - tx)?;
        ui::line(f, &self.date(cx), sub, tx, ty + h1_h + m.px(2.), x + w - tx)?;
        y += head + m.px(12.);
        let row_h = m.row_h;
        let step = row_h + m.row_gap;
        let room = m.h as i32 - m.foot_h - y;
        let lines = ((room + m.row_gap) / step).max(1) as usize;
        let n = self.news.items.len();
        let first = self.scroll.view(n, 1, lines);
        let texts: Vec<String> = self.news.items.iter().map(|(_, k)| cx.t(k)).collect();
        for (i, text) in texts.iter().enumerate().skip(first).take(lines) {
            let (svg, color) =
                news_icon(&self.news.items[i].0).unwrap_or((icons::SPARKLES, 0x0A84FF));
            let mut row = ui::Row::new(text);
            row.focus = i == self.scroll.focus;
            row.fill = Some(white(0x0D));
            row.keep_fill = true;
            row.lead = ui::Lead::Tile(
                Rgba {
                    r: (color >> 16) as u8,
                    g: (color >> 8) as u8,
                    b: color as u8,
                    a: 0xFF,
                },
                ui::Icon::Svg(svg),
            );
            ui::row(f, cx, Rect::new(x, y, w as u32, row_h as u32), &row)?;
            y += step;
        }
        chrome::footer_with(f, cx, self.hints(), false)?;
        ui::toast(f, cx)
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        NEWS_HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }
}
