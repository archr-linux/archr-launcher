//! S10m (`online.js`, s10m-chave): one optional service key by the phone,
//! from Options › Contas e chaves (S10l). The same page as the Soloist key
//! (`spotify::pair`, QR and PIN on the LAN), a new PIN on A, the keyboard
//! on Y ("ou digite aqui, no console"), B back. A key that arrives (or is
//! typed) is checked against its shape, saved in `keys.json` (0600) and
//! the screen goes back to S10l with "Chave salva". The key is handed
//! over in memory only: never logged, never in a toast.
use crate::app::{Cx, Frame};
use crate::chrome;
use crate::keys::{from_typed, looks_valid, Secret, Service, KEYS_PATH};
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::radio::{SPIN_EVERY, SPIN_FRAMES};
use crate::screens::spotify::{key_keyboard, phone_key, PhoneKey, KB_HINTS, KEY_HINTS};
use crate::screens::{ui, Open};
use crate::spotify::pair::{Form, Received};
use crate::spotify::Pairing;
use archr_ui::keyboard::Mode;
use archr_ui::kit::Keyboard;
use std::time::Instant;

/// The catalog key of a service's long name (S10l's row, S10m's title).
pub fn label(s: Service) -> &'static str {
    match s {
        Service::NewsData => "player.keys.newsdata",
        Service::ApiFootball => "player.keys.apifootball",
    }
}

/// The short name ("NewsData") the dialog and the keyboard use.
pub fn short_name(s: Service) -> &'static str {
    match s {
        Service::NewsData => "NewsData",
        Service::ApiFootball => "API-Football",
    }
}

/// Saves `key` as `service`'s: memory first, then `keys.json`. A failure to
/// write is said and logged (never with the key); the key stays for this
/// run.
pub fn save(cx: &mut Cx, service: Service, key: Secret) -> bool {
    cx.keys.set(service, Some(key));
    match cx.keys.save(&cx.at(KEYS_PATH)) {
        Ok(()) => {
            cx.say(cx.t("player.keys.saved"));
            true
        }
        Err(e) => {
            log::warn!("Archer Player: keys.json: {}", e.kind());
            cx.say(cx.t("player.keys.save_failed"));
            false
        }
    }
}

pub struct KeyPage {
    service: Service,
    page: Option<Box<dyn Pairing>>,
    pin: String,
    address: String,
    url: String,
    /// The keyboard, once Y opened it (the page is closed meanwhile).
    kb: Option<Keyboard>,
    spin_from: Instant,
    frame: u32,
    dirty: bool,
}

impl KeyPage {
    /// The page for the service S10l put in `cx.pending`; without one, the
    /// mock-up's (Placar).
    pub fn open(cx: &mut Cx) -> Self {
        let service = match cx.pending.take() {
            Some(Open::Service(s)) => s,
            other => {
                cx.pending = other;
                Service::ApiFootball
            }
        };
        let mut s = KeyPage {
            service,
            page: None,
            pin: String::new(),
            address: String::new(),
            url: String::new(),
            kb: None,
            spin_from: Instant::now(),
            frame: 0,
            dirty: true,
        };
        s.show_page(cx);
        s
    }

    pub fn service(&self) -> Service {
        self.service
    }

    /// Whether the keyboard is showing (Y), not the page.
    pub fn typing(&self) -> bool {
        self.kb.is_some()
    }

    /// Starts the page; without a network the keyboard instead.
    fn start_page(&mut self, cx: &mut Cx) -> bool {
        self.page = None;
        match (cx.spotify.pair)(Form::Service(self.service), cx.i18n.language()) {
            Ok(page) => {
                self.pin = page.pin();
                self.address = page.address();
                self.url = page.url();
                self.page = Some(page);
                true
            }
            Err(e) => {
                log::warn!("Archer Player: key page: {e}");
                false
            }
        }
    }

    fn show_page(&mut self, cx: &mut Cx) {
        if self.start_page(cx) {
            self.kb = None;
        } else {
            cx.say(cx.t("player.spotify.no_page"));
            self.show_keyboard();
        }
    }

    fn show_keyboard(&mut self) {
        self.page = None;
        self.kb = Some(Keyboard::new(Mode::Key, String::new()));
    }

    /// The keyboard with `typed` already in it.
    pub fn typing_with(cx: &mut Cx, service: Service, typed: &str) -> Self {
        cx.pending = Some(Open::Service(service));
        let mut s = Self::open(cx);
        s.page = None;
        s.kb = Some(Keyboard::new(Mode::Key, typed.to_owned()));
        s
    }

    fn save_typed(&mut self, cx: &mut Cx, typed: String) -> Nav {
        let key = Secret::new(from_typed(self.service, &typed));
        drop(Secret::new(typed));
        if looks_valid(self.service, key.expose()) {
            save(cx, self.service, key);
            Nav::Pop
        } else {
            cx.say(cx.t("player.spotify.key_shape"));
            Nav::Stay
        }
    }
}

impl KeyPage {
    /// The back pill's text and the title: the mock-up's wording when both
    /// fit left of the status capsule, else the pill shortened ("Contas"),
    /// else the title too ("API-Football"). The pill is one line always
    /// (the mock-up's render wraps it at 640x480).
    fn top_texts(&self, f: &mut Frame, cx: &Cx) -> (String, String) {
        let m = &cx.m;
        let room = chrome::status_left(f, cx) - m.gap;
        let crumb_st = chrome::style(
            archr_ui::kit::Face::Semibold,
            m.hint_px,
            cx.theme.text_secondary,
        );
        let title_st = chrome::title_style(cx, m.title_px);
        let long = cx.t(label(self.service));
        let (crumb, short_crumb) = (cx.t("player.options.accounts"), cx.t("player.keys.crumb"));
        let short = short_name(self.service).to_owned();
        let mut width = |text: &str, st| f.measure(text, st) as i32;
        let pill = |w: i32| m.px(8.) + m.px(16.) + m.px(4.) + w + m.px(12.);
        let title_w = width(&long, title_st);
        let fits = |crumb_w: i32, title_w: i32| m.pad + pill(crumb_w) + m.gap + title_w <= room;
        let short = short_name(self.service).to_owned();
        if fits(width(&crumb, crumb_st), title_w) {
            (crumb, long)
        } else if fits(width(&short_crumb, crumb_st), title_w) {
            (short_crumb, long)
        } else {
            (short_crumb, short)
        }
    }
}

impl Screen for KeyPage {
    fn id(&self) -> ScreenId {
        ScreenId::S10m
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        if let Some(kb) = self.kb.as_mut() {
            match b {
                // Back to the page when it can start; with no network
                // there is no page to go back to: leave.
                Button::B => {
                    if self.start_page(cx) {
                        self.kb = None;
                    } else {
                        return Nav::Pop;
                    }
                }
                Button::X => {
                    kb.handle(Button::Y);
                }
                Button::Y | Button::Select => {}
                b => {
                    if let Some(value) = kb.handle(b) {
                        return self.save_typed(cx, value);
                    }
                }
            }
            return Nav::Stay;
        }
        match b {
            Button::A => {
                if let Some(page) = self.page.as_mut() {
                    self.pin = page.change_pin();
                }
            }
            Button::Y => self.show_keyboard(),
            Button::B => {
                self.page = None;
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        let mut key = None;
        if let Some(page) = self.page.as_mut() {
            while let Some(r) = page.poll() {
                match r {
                    Received::ServiceKey(s, k) if s == self.service => {
                        key = Some(k);
                        break;
                    }
                    Received::NewPin(p) => {
                        self.pin = p;
                        self.dirty = true;
                    }
                    _ => {}
                }
            }
            // Expired (ten minutes): a new page, a new PIN.
            if key.is_none() && !page.running() {
                self.start_page(cx);
                self.dirty = true;
            }
        }
        if let Some(k) = key {
            self.page = None;
            save(cx, self.service, k);
            return Nav::Pop;
        }
        let frame =
            (self.spin_from.elapsed().as_millis() / SPIN_EVERY.as_millis()) as u32 % SPIN_FRAMES;
        if self.page.is_some() && frame != self.frame {
            self.frame = frame;
            self.dirty = true;
        }
        Nav::Stay
    }

    fn wake_at(&self) -> Option<Instant> {
        self.page.is_some().then(|| Instant::now() + SPIN_EVERY)
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        if self.kb.is_some() {
            KB_HINTS
        } else {
            KEY_HINTS
        }
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.dirty = false;
        let m = &cx.m;
        let (crumb, title) = self.top_texts(f, cx);
        chrome::top_bar(f, cx, Some(&crumb), &title)?;
        chrome::footer(f, cx, self.hints())?;
        let bottom = m.h as i32 - m.foot_h;
        match &self.kb {
            Some(kb) => key_keyboard(
                f,
                cx,
                kb,
                &cx.i18n.format(
                    "player.keys.ask_title",
                    &[("service", short_name(self.service))],
                ),
                &cx.t(match self.service {
                    Service::NewsData => "player.keys.kb_text_newsdata",
                    Service::ApiFootball => "player.keys.kb_text_apifootball",
                }),
            )?,
            None => phone_key(
                f,
                cx,
                (m.top_h, bottom),
                &PhoneKey {
                    url: &self.url,
                    address: &self.address,
                    pin: &self.pin,
                    title: cx.t("player.spotify.key_title"),
                    steps: [
                        cx.t("player.spotify.key_step1"),
                        cx.t(match self.service {
                            Service::NewsData => "player.keys.step2_newsdata",
                            Service::ApiFootball => "player.keys.step2_apifootball",
                        }),
                        cx.t("player.spotify.key_step3"),
                    ],
                    or_type: Some(cx.t("player.keys.or_type")),
                    waiting: Some((cx.t("player.spotify.waiting_key"), self.frame)),
                },
            )?,
        }
        ui::toast(f, cx)
    }
}
