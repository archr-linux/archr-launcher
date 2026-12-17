//! The 18+ gate (S03c, S03d, S22, S22b, S12h and Options › IPTV's two
//! rows; F005, F029, F102, F103): the section is locked until the consent
//! and the 18+ declaration, the optional PIN of four directions is kept
//! salted and hashed (never in clear), three wrong entries close it for
//! 30 s, and nothing adult shows anywhere else, locked or not. A fake
//! `Http` stands for the lists: nothing here goes online.
use archr_player::app::Cx;
use archr_player::daemon::DaemonLink;
use archr_player::iptv::{self, Channel};
use archr_player::nav::{Button, Nav, Screen, ScreenId, Stack};
use archr_player::net::Net;
use archr_player::prefs::{
    check_pin, hash_pin, AdultPrefs, Dir, PinCheck, Prefs, DEFAULT_PIN, PIN_BLOCK_SECS, PIN_TRIES,
    PREFS_PATH,
};
use archr_player::screens::adult::{self, adult_visible};
use archr_player::screens::iptv::{IptvScreen, IptvTab, Tab, View};
use archr_player::screens::notices::NOTICE_VERSION;
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::{self, stack_on};
use archr_player_proto::{Command, Item, Kind};
use archr_scraper::{Http, NetError, Response};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use Dir::{Down, Left, Right, Up};

/// The built-in list: two groups and an adult channel.
const BUILTIN: &str = "#EXTM3U\n\
#EXTINF:-1 group-title=\"Legislativo\",TV Câmara\n\
https://tv.example/camara.m3u8\n\
#EXTINF:-1 group-title=\"Notícias\",TV Cultura\n\
https://tv.example/cultura.m3u8\n\
#EXTINF:-1 group-title=\"XXX\",Adulto Um\n\
https://tv.example/adulto.m3u8\n";

/// iptv-org's lists: one more channel and an adult one.
const ORG: &str = "#EXTM3U\n\
#EXTINF:-1 group-title=\"Internacional\",Org News\n\
https://org.example/news.m3u8\n\
#EXTINF:-1 group-title=\"Movies;XXX\",Org Adult\n\
https://org.example/adult.m3u8\n";

struct Remote;

impl Http for Remote {
    fn get(&self, url: &str, _limit: u64, _cancel: &AtomicBool) -> Result<Response, NetError> {
        if url.contains("iptv-org.github.io") {
            return Ok(Response {
                status: 200,
                body: ORG.as_bytes().to_vec(),
            });
        }
        Err(NetError::Failed)
    }
}

/// A fixture context whose files go to `dir`, the IPTV notice accepted.
fn cx_in(dir: &Path) -> Cx {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.to_path_buf());
    cx.daemon = DaemonLink::recording();
    cx.prefs = Prefs::load(&cx.at(PREFS_PATH));
    cx.prefs.notice_iptv = NOTICE_VERSION;
    let builtin = cx.at(iptv::sources::BUILTIN_PATH);
    std::fs::create_dir_all(builtin.parent().unwrap()).unwrap();
    std::fs::write(&builtin, BUILTIN).unwrap();
    let http: Arc<dyn Http> = Arc::new(Remote);
    cx.net = Arc::new(Net::new(http, dir.join("cache"), 1 << 22));
    cx
}

fn saved(dir: &Path) -> Prefs {
    Prefs::load(&dir.join(PREFS_PATH.trim_start_matches('/')))
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx| screens::build(id, cx))
}

fn enter(stack: &mut Stack, cx: &mut Cx, pin: [Dir; 4]) {
    for d in pin {
        press(stack, cx, button(d));
    }
}

fn button(d: Dir) -> Button {
    match d {
        Up => Button::Up,
        Down => Button::Down,
        Left => Button::Left,
        Right => Button::Right,
    }
}

fn toast(cx: &Cx) -> String {
    cx.toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

/// Polls `s` until its lists stop loading (at most 5 s).
fn settle(s: &mut dyn Screen, cx: &mut Cx) {
    let until = Instant::now() + Duration::from_secs(5);
    while s.loading() && Instant::now() < until {
        let _ = s.poll(cx);
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = s.poll(cx);
}

/// The +18 tab (S12h) over the home.
fn adult_tab(cx: &mut Cx) -> Stack {
    let stack = stack_on(ScreenId::S12h, cx);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    stack
}

/// S12h → A → S03c → A → S03d; the 18+ toggle on (and the PIN one when
/// `pin`); then Confirmar.
fn unlock_from_tab(stack: &mut Stack, cx: &mut Cx, pin: bool) {
    assert!(press(stack, cx, Button::A));
    assert_eq!(stack.top_id(), ScreenId::S03c, "the consent first");
    assert!(press(stack, cx, Button::A));
    assert_eq!(stack.top_id(), ScreenId::S03d, "then the declaration");
    press(stack, cx, Button::A); // "Tenho 18 anos ou mais" on
    press(stack, cx, Button::Down);
    if pin {
        press(stack, cx, Button::A); // "Pedir PIN ao abrir" on
    }
    press(stack, cx, Button::Down);
    press(stack, cx, Button::A); // Confirmar
}

#[test]
fn locked_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    assert_eq!(Prefs::default().adult, AdultPrefs::default());
    assert!(!cx.prefs.adult.unlocked && !cx.prefs.adult.declared_18);
    assert!(!adult_visible(&cx));
    assert!(
        adult::pass(&cx).is_none(),
        "no pass: adult_channels unreachable"
    );
    let mut s = IptvScreen::new(&mut cx);
    s.set_tab(&mut cx, Tab::Source(IptvTab::Adult));
    assert_eq!(s.view(), View::Locked);
    assert_eq!(s.id(), ScreenId::S12h);
    // A file that is not whole or not ours: locked, whatever it held.
    let path = cx.at(PREFS_PATH);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for bad in [
        "{\"adult\":{\"unlocked\":true,\"declared_18\":true",
        "{\"adult\":{\"unlocked\":\"yes\",\"declared_18\":true}}",
    ] {
        std::fs::write(&path, bad).unwrap();
        let p = Prefs::load(&path);
        assert_eq!(p.adult, AdultPrefs::default(), "{bad}");
        cx.prefs = p;
        assert!(!adult_visible(&cx), "{bad}");
    }
    // Unlocked without the declaration (an edited file): still hidden.
    std::fs::write(&path, "{\"adult\":{\"unlocked\":true}}").unwrap();
    cx.prefs = Prefs::load(&path);
    assert!(!adult_visible(&cx));
}

#[test]
fn confirm_needs_the_18_toggle() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let before = cx.prefs.clone();
    let mut stack = adult_tab(&mut cx);
    press(&mut stack, &mut cx, Button::A);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03d);
    // Straight to Confirmar, the toggle off.
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::Down);
    cx.toast = None;
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03d, "nothing happens");
    assert!(!toast(&cx).is_empty(), "a toast says why");
    assert_eq!(cx.prefs, before);
    assert!(!adult_visible(&cx));
    assert!(
        !dir.path().join(PREFS_PATH.trim_start_matches('/')).exists(),
        "nothing written"
    );
    // B goes back with nothing saved.
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert!(!adult_visible(&cx));
    // B on the consent too.
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03c);
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert_eq!(cx.prefs, before);
}

#[test]
fn consent_then_declaration_unlocks_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = adult_tab(&mut cx);
    unlock_from_tab(&mut stack, &mut cx, false);
    assert_eq!(stack.top_id(), ScreenId::S12h, "back on the tab");
    assert_eq!(stack.depth(), 2);
    assert!(adult_visible(&cx));
    let a = &cx.prefs.adult;
    assert!(a.unlocked && a.declared_18 && a.declared_at.is_some());
    assert!(a.pin.is_none() && !a.pin_on_open);
    // On disk, read in the next run: still open, no PIN asked.
    let on_disk = saved(dir.path());
    assert_eq!(on_disk.adult, cx.prefs.adult);
    assert_eq!(on_disk.notice_iptv, NOTICE_VERSION, "the rest kept");
    let mut cx = cx_in(dir.path());
    assert!(adult_visible(&cx));
    // The tab ends at a neutral page (the content is Task 14).
    let mut s = IptvScreen::new(&mut cx);
    s.set_tab(&mut cx, Tab::Source(IptvTab::Adult));
    assert_eq!(s.view(), View::AdultOpen);
    assert!(s.items().is_empty());
    assert!(matches!(s.input(Button::A, &mut cx), Nav::Stay));
    // The same flow from Options › IPTV › Seção +18.
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    let rows = Options::new(Section::Iptv).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::AdultSection).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03c);
    press(&mut stack, &mut cx, Button::A);
    press(&mut stack, &mut cx, Button::A);
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::Down);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10d);
    assert!(adult_visible(&cx));
    let s = Options::new(Section::Iptv);
    assert_eq!(s.value_of(&cx, Opt::AdultSection), "Liberada");
}

#[test]
fn pin_defined_twice_must_match() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    let rows = Options::new(Section::Iptv).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::AdultPin).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S22b, "define");
    // X deletes the last direction; B would cancel.
    enter(&mut stack, &mut cx, [Up, Left, Down, Down]);
    assert_eq!(stack.top_id(), ScreenId::S22bConfirm, "the fourth confirms");
    // Another PIN: not saved, defined again.
    cx.toast = None;
    enter(&mut stack, &mut cx, [Up, Up, Up, Up]);
    assert_eq!(stack.top_id(), ScreenId::S22b, "asked again");
    assert!(!toast(&cx).is_empty());
    assert!(cx.prefs.adult.pin.is_none());
    // Typed with a correction: Up Left Down (X) Right.
    for b in [
        Button::Up,
        Button::Left,
        Button::Down,
        Button::X,
        Button::Right,
    ] {
        press(&mut stack, &mut cx, b);
    }
    assert_eq!(stack.top_id(), ScreenId::S22b, "three after the X");
    press(&mut stack, &mut cx, Button::Down);
    assert_eq!(stack.top_id(), ScreenId::S22bConfirm);
    enter(&mut stack, &mut cx, [Up, Left, Right, Down]);
    assert_eq!(stack.top_id(), ScreenId::S10d, "saved, back on Options");
    let a = &cx.prefs.adult;
    assert!(a.pin_on_open);
    assert!(check_pin(a, &[Up, Left, Right, Down]));
    assert!(!check_pin(a, &[Up, Left, Down, Right]));
    assert!(!check_pin(a, &DEFAULT_PIN), "the default no longer opens");
    let s = Options::new(Section::Iptv);
    assert_eq!(s.toggle_of(&cx, Opt::AdultPin), Some(true));
    // Never in clear on disk: only the salt and the hash.
    let text =
        std::fs::read_to_string(dir.path().join(PREFS_PATH.trim_start_matches('/'))).unwrap();
    for clear in [
        "Up",
        "Left",
        "Right",
        "Down",
        "\"up\"",
        "[0,2,3,1]",
        "[1,3,4,2]",
    ] {
        assert!(!text.contains(clear), "{clear} in {text}");
    }
    assert_eq!(saved(dir.path()).adult, cx.prefs.adult);
    // Turning it off asks the PIN first.
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S22, "the current PIN");
    enter(&mut stack, &mut cx, [Up, Left, Right, Down]);
    assert_eq!(stack.top_id(), ScreenId::S10d);
    assert!(cx.prefs.adult.pin.is_none() && !cx.prefs.adult.pin_on_open);
}

#[test]
fn pin_hash_salted_per_console() {
    let pin = [Up, Down, Left, Right];
    let a = hash_pin(&pin, [1; 16]);
    let b = hash_pin(&pin, [2; 16]);
    assert_ne!(a.sha256, b.sha256, "same PIN, two salts: two hashes");
    assert_eq!(a, hash_pin(&pin, [1; 16]), "the same salt: the same hash");
    assert_ne!(a.sha256, hash_pin(&[Up, Down, Right, Left], [1; 16]).sha256);
    // Two consoles defining the same PIN get their own random salts.
    let mut salts = Vec::new();
    for _ in 0..2 {
        let dir = tempfile::tempdir().unwrap();
        let mut cx = cx_in(dir.path());
        let mut stack = stack_on(ScreenId::S22b, &mut cx);
        enter(&mut stack, &mut cx, pin);
        enter(&mut stack, &mut cx, pin);
        let h = cx.prefs.adult.pin.clone().expect("a PIN saved");
        assert_ne!(h.salt, [0; 16]);
        salts.push(h);
    }
    assert_ne!(salts[0].salt, salts[1].salt);
    assert_ne!(salts[0].sha256, salts[1].sha256);
    // The hash never shows in a log line (Debug).
    let shown = format!("{:?}", salts[0]);
    assert!(
        !shown.contains(&format!("{:?}", salts[0].sha256)),
        "{shown}"
    );
    assert!(!shown.contains(&format!("{:?}", salts[0].salt)), "{shown}");
}

#[test]
fn default_pin_only_without_a_pin() {
    assert_eq!(DEFAULT_PIN, [Up, Up, Down, Down]);
    let none = AdultPrefs::default();
    assert!(check_pin(&none, &DEFAULT_PIN));
    assert!(!check_pin(&none, &[Up, Up, Down, Left]));
    let set = AdultPrefs {
        pin: Some(hash_pin(&[Left, Left, Right, Right], [7; 16])),
        ..AdultPrefs::default()
    };
    assert!(!check_pin(&set, &DEFAULT_PIN));
    assert!(check_pin(&set, &[Left, Left, Right, Right]));
}

#[test]
fn three_wrong_pins_lock_30_s() {
    assert_eq!((PIN_TRIES, PIN_BLOCK_SECS), (3, 30));
    let right = [Left, Left, Right, Right];
    let wrong = [Up, Up, Up, Up];
    let mut a = AdultPrefs {
        pin: Some(hash_pin(&right, [9; 16])),
        ..AdultPrefs::default()
    };
    let t = 1_800_000_000;
    assert_eq!(a.attempt(&wrong, t), PinCheck::Wrong);
    assert_eq!(a.attempt(&wrong, t + 1), PinCheck::Wrong);
    assert_eq!(a.attempt(&wrong, t + 2), PinCheck::Blocked(30));
    // While closed, even the right PIN is not looked at.
    assert_eq!(a.attempt(&right, t + 3), PinCheck::Blocked(29));
    assert_eq!(a.blocked_for(t + 31), Some(1));
    assert_eq!(a.blocked_for(t + 32), None);
    assert_eq!(a.attempt(&right, t + 32), PinCheck::Right);
    // A right PIN starts the count again.
    assert_eq!(a.attempt(&wrong, t + 40), PinCheck::Wrong);
    assert_eq!(a.attempt(&right, t + 41), PinCheck::Right);
    assert_eq!(a.attempt(&wrong, t + 42), PinCheck::Wrong);
    assert_eq!(a.attempt(&wrong, t + 43), PinCheck::Wrong);
    assert_eq!(a.attempt(&right, t + 44), PinCheck::Right);
    // A clock set back never makes the wait longer than 30 s.
    a.pin_blocked_until = t + 10_000;
    assert_eq!(a.blocked_for(t), Some(30));

    // On the screen: three wrong entries close the tab and survive a
    // restart of the app.
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(t),
        pin: Some(hash_pin(&right, [9; 16])),
        pin_on_open: true,
        ..AdultPrefs::default()
    };
    cx.save_prefs();
    let mut stack = stack_on(ScreenId::S12a, &mut cx);
    press(&mut stack, &mut cx, Button::L); // Canais → +18 (the tab before the search)
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S22, "asked on opening");
    for n in 0..3 {
        enter(&mut stack, &mut cx, wrong);
        if n < 2 {
            assert_eq!(stack.top_id(), ScreenId::S22, "try {n}");
        }
    }
    assert_eq!(stack.top_id(), ScreenId::S12h, "the PIN closed");
    assert!(toast(&cx).contains("30"), "{}", toast(&cx));
    assert!(!adult_visible(&cx));
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S12h, "no PIN while closed");
    // The next run: still closed.
    let mut cx = cx_in(dir.path());
    assert!(cx
        .prefs
        .adult
        .blocked_for(archr_player::prefs::now_secs())
        .is_some());
    let mut stack = adult_tab(&mut cx);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert!(!adult_visible(&cx));
}

#[test]
fn pin_asked_once_per_session_when_on() {
    let right = [Down, Up, Left, Right];
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(1),
        pin: Some(hash_pin(&right, [3; 16])),
        pin_on_open: true,
        ..AdultPrefs::default()
    };
    cx.save_prefs();
    assert!(!adult_visible(&cx), "not before the PIN");
    let mut stack = stack_on(ScreenId::S12a, &mut cx);
    press(&mut stack, &mut cx, Button::L);
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S22);
    // B cancels: the tab stays locked.
    press(&mut stack, &mut cx, Button::B);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert!(!adult_visible(&cx));
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S22, "A asks it");
    enter(&mut stack, &mut cx, right);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert!(adult_visible(&cx));
    // Away and back: not asked again in this session.
    press(&mut stack, &mut cx, Button::R);
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S12i);
    assert!(adult_visible(&cx));
    // The next session asks again.
    let mut cx = cx_in(dir.path());
    assert!(!adult_visible(&cx));
    let mut stack = stack_on(ScreenId::S12a, &mut cx);
    press(&mut stack, &mut cx, Button::L);
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S22);
    // Without "Pedir PIN ao abrir": never asked.
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(1),
        ..AdultPrefs::default()
    };
    let mut stack = stack_on(ScreenId::S12a, &mut cx);
    press(&mut stack, &mut cx, Button::L);
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S12i);
    assert!(adult_visible(&cx));
    // A PIN defined while unlocking (S03d's toggle) counts as entered.
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    let mut stack = adult_tab(&mut cx);
    unlock_from_tab(&mut stack, &mut cx, true);
    assert_eq!(stack.top_id(), ScreenId::S22b);
    enter(&mut stack, &mut cx, right);
    enter(&mut stack, &mut cx, right);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    assert!(adult_visible(&cx));
    assert!(cx.prefs.adult.pin_on_open && check_pin(&cx.prefs.adult, &right));
    // Unlocking again after a lock asks the PIN first.
    adult::lock(&mut cx);
    assert!(!adult_visible(&cx));
    assert!(cx.prefs.adult.pin.is_some(), "the PIN stays");
    let mut stack = adult_tab(&mut cx);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S22, "the PIN before the consent");
    enter(&mut stack, &mut cx, right);
    assert_eq!(stack.top_id(), ScreenId::S03c);
}

#[test]
fn locking_hides_adult_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(1),
        ..AdultPrefs::default()
    };
    // A favourite and a resume entry of adult channels.
    cx.iptv_favorites.toggle("https://tv.example/adulto.m3u8");
    let fav_file = cx.at(iptv::favorites::PATH);
    cx.iptv_favorites.save(&fav_file).unwrap();
    let resume = cx.at(screens::library::RESUME_PATH);
    let mut store = archr_playerd::resume::ResumeStore::load(&resume);
    store.record(
        &Item {
            path: "https://org.example/adult.m3u8".into(),
            title: Some("Org Adult".into()),
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        },
        Kind::Stream,
        120.,
        None,
    );
    std::fs::create_dir_all(resume.parent().unwrap()).unwrap();
    store.save().unwrap();
    let adult = |c: &Channel| c.adult || c.name.contains("Adult");
    for unlocked in [true, false] {
        if !unlocked {
            // Options › IPTV › Seção +18: A locks, no question.
            let mut stack = stack_on(ScreenId::S10d, &mut cx);
            let rows = Options::new(Section::Iptv).rows().to_vec();
            let at = rows.iter().position(|o| *o == Opt::AdultSection).unwrap();
            for _ in 0..at {
                press(&mut stack, &mut cx, Button::Down);
            }
            press(&mut stack, &mut cx, Button::A);
            assert_eq!(stack.top_id(), ScreenId::S10d);
            assert!(!adult_visible(&cx));
            assert_eq!(
                Options::new(Section::Iptv).value_of(&cx, Opt::AdultSection),
                "Bloqueada"
            );
            assert!(!saved(dir.path()).adult.unlocked, "on disk");
        }
        assert_eq!(adult_visible(&cx), unlocked);
        cx.iptv_tab = IptvTab::Channels;
        let mut s = IptvScreen::new(&mut cx);
        settle(&mut s, &mut cx);
        assert!(s.channels().iter().any(adult), "the lists hold them");
        // The groups (no Favoritos: its only favourite is adult), Todos,
        // the search, the live player's list.
        assert!(s.groups().iter().all(|g| g.key != iptv::GROUP_FAVORITES));
        assert!(s.groups().iter().all(|g| !iptv::is_adult_group(&g.label)));
        let todos = s
            .groups()
            .iter()
            .position(|g| g.key == iptv::GROUP_ALL)
            .unwrap();
        for _ in 0..todos {
            s.input(Button::Down, &mut cx);
        }
        s.input(Button::A, &mut cx);
        assert_eq!(s.view(), View::Items);
        assert!(!s.items().iter().any(adult));
        s.input(Button::A, &mut cx);
        assert!(!cx.iptv_live.iter().any(adult));
        s.set_tab(&mut cx, Tab::Search);
        for q in ["adult", "xxx", "um", "org"] {
            s.set_query(&cx, q);
            assert!(!s.results().iter().any(adult), "{q}");
        }
        // Filmes and Séries from the user's lists: never.
        s.set_tab(&mut cx, Tab::Source(IptvTab::Adult));
        assert!(s.items().is_empty());
        assert_eq!(
            s.view(),
            if unlocked {
                View::AdultOpen
            } else {
                View::Locked
            }
        );
        // "Retomar mídia": nothing to resume (a live channel is never kept).
        let mut o = Options::new(Section::Music);
        let at = o.rows().iter().position(|r| *r == Opt::Resume).unwrap();
        for _ in 0..at {
            o.input(Button::Down, &mut cx);
        }
        let loads = cx
            .daemon
            .sent()
            .iter()
            .filter(|c| matches!(c, Command::Load { .. }))
            .count();
        o.input(Button::A, &mut cx);
        assert_eq!(toast(&cx), "Nada para retomar");
        let after = cx
            .daemon
            .sent()
            .iter()
            .filter(|c| matches!(c, Command::Load { .. }))
            .count();
        assert_eq!(loads, after, "nothing loaded");
        // Only the +18 tab's pass reaches them, and only while open.
        match adult::pass(&cx) {
            Some(pass) => {
                assert!(unlocked);
                assert_eq!(iptv::adult_channels(s.channels(), &pass).len(), 2);
            }
            None => assert!(!unlocked),
        }
    }
    // They stay on disk, shown again only when unlocked.
    let favs = iptv::favorites::IptvFavorites::load(&fav_file);
    assert!(favs.contains("https://tv.example/adulto.m3u8"));
    assert!(!cx.adult_pin_ok);
}

#[test]
fn no_adult_in_capture_fixtures() {
    let fx = archr_player::fixture::Mockups::create().unwrap();
    for id in screens::REGISTERED {
        let mut cx = Cx::fixture(640, 480);
        fx.apply(&mut cx, *id);
        if matches!(id, ScreenId::S12i | ScreenId::S12j) {
            // The open tab's own captures: neutral words, no pictures.
            assert!(adult_visible(&cx), "{id:?}");
            let mut s = IptvScreen::open(&mut cx, *id);
            settle(&mut s, &mut cx);
            assert_eq!(s.id(), *id);
            for (n, v) in s.adult_items().iter().enumerate() {
                assert_eq!(v.title, format!("Vídeo {}", n + 1), "{id:?}");
                assert!(v.thumb.is_none(), "{id:?}: grey placeholders only");
            }
            assert_eq!(
                s.adult_items().len(),
                if *id == ScreenId::S12j { 9 } else { 0 }
            );
            continue;
        }
        assert!(!adult_visible(&cx), "{id:?}: the captures never unlock");
        assert!(cx.iptv_live.iter().all(|c| !c.adult), "{id:?}");
        if !matches!(
            id,
            ScreenId::S12a
                | ScreenId::S12b
                | ScreenId::S12c
                | ScreenId::S12d
                | ScreenId::S12e
                | ScreenId::S12f
                | ScreenId::S12g
                | ScreenId::S12h
                | ScreenId::S12k
                | ScreenId::S12l
        ) {
            continue;
        }
        let mut s = IptvScreen::open(&mut cx, *id);
        settle(&mut s, &mut cx);
        assert!(!s.channels().is_empty(), "{id:?}: lists loaded");
        assert!(s.channels().iter().all(|c| !c.adult), "{id:?}");
        assert!(
            s.channels().iter().all(|c| !iptv::is_adult_group(&c.group)),
            "{id:?}"
        );
    }
}

/// While the PIN is closed (30 s after three wrong ones), A on
/// "Desbloquear" says so with the time left, on the tab and in Options.
#[test]
fn a_on_unlock_while_closed_says_the_time_left() {
    let right = [Left, Left, Right, Right];
    let wrong = [Up, Up, Up, Up];
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(1),
        pin: Some(hash_pin(&right, [9; 16])),
        pin_on_open: true,
        ..AdultPrefs::default()
    };
    cx.save_prefs();
    let mut stack = stack_on(ScreenId::S12a, &mut cx);
    press(&mut stack, &mut cx, Button::L);
    press(&mut stack, &mut cx, Button::L);
    assert_eq!(stack.top_id(), ScreenId::S22);
    for _ in 0..3 {
        enter(&mut stack, &mut cx, wrong);
    }
    assert_eq!(stack.top_id(), ScreenId::S12h);
    // The first toast went; A on Desbloquear says it again.
    cx.toast = None;
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S12h);
    let said = toast(&cx);
    assert!(
        said.contains("30") || said.contains("29"),
        "the time left: {said:?}"
    );
    // A toast lasts 2.5 s: the tab itself says it for as long as it lasts.
    let line = archr_player::screens::iptv::locked_hint(&cx);
    assert!(
        line.contains("Tente de novo em 30 s") || line.contains("Tente de novo em 29 s"),
        "{line:?}"
    );
    cx.prefs.adult.pin_blocked_until = 0;
    assert_eq!(
        archr_player::screens::iptv::locked_hint(&cx),
        "Disponível para maiores de 18 anos."
    );
    cx.prefs.adult.pin_blocked_until = archr_player::prefs::now_secs() + 30;
    // The same from Options › IPTV › Seção +18, locked by hand.
    adult::lock(&mut cx);
    cx.prefs.adult.pin_blocked_until = archr_player::prefs::now_secs() + 20;
    cx.toast = None;
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    let rows = Options::new(Section::Iptv).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::AdultSection).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S10d);
    let said = toast(&cx);
    assert!(said.contains("20") || said.contains("19"), "{said:?}");
}

/// Options › IPTV › Fonte on "+18", then Seção +18 locked: the source
/// goes back to the default (Canais), never left on the locked section.
#[test]
fn locking_takes_the_source_off_the_adult_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    cx.prefs.adult = AdultPrefs {
        unlocked: true,
        declared_18: true,
        declared_at: Some(1),
        ..AdultPrefs::default()
    };
    cx.iptv_tab = IptvTab::Adult;
    let o = Options::new(Section::Iptv);
    assert_eq!(o.value_of(&cx, Opt::IptvSource), "+18");
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    let rows = Options::new(Section::Iptv).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::AdultSection).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert!(!adult_visible(&cx));
    assert_eq!(cx.iptv_tab, IptvTab::Channels);
    assert_eq!(
        Options::new(Section::Iptv).value_of(&cx, Opt::IptvSource),
        "Canais"
    );
    // Another source stays as it was.
    cx.prefs.adult.unlocked = true;
    cx.prefs.adult.declared_18 = true;
    cx.iptv_tab = IptvTab::Movies;
    adult::lock(&mut cx);
    assert_eq!(cx.iptv_tab, IptvTab::Movies);
}

/// The consent (S03c) and the declaration (S03d) are drawn over the screen
/// the way in was taken from (the +18 tab, or Options › IPTV), as the PIN
/// is; only a capture with no way in (`--screen s03c`) keeps the home.
#[test]
fn the_gate_dialogs_are_drawn_over_where_they_were_opened() {
    use archr_player::screens::adult::{gate_under, GateFrom};
    let dir = tempfile::tempdir().unwrap();
    let mut cx = cx_in(dir.path());
    assert_eq!(gate_under(&cx), None, "no way in: the home");
    let mut stack = adult_tab(&mut cx);
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03c);
    assert_eq!(gate_under(&cx), Some(GateFrom::Iptv));
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03d);
    assert_eq!(gate_under(&cx), Some(GateFrom::Iptv));
    // From Options › IPTV › Seção +18.
    let mut cx = cx_in(dir.path());
    let mut stack = stack_on(ScreenId::S10d, &mut cx);
    let rows = Options::new(Section::Iptv).rows().to_vec();
    let at = rows.iter().position(|o| *o == Opt::AdultSection).unwrap();
    for _ in 0..at {
        press(&mut stack, &mut cx, Button::Down);
    }
    press(&mut stack, &mut cx, Button::A);
    assert_eq!(stack.top_id(), ScreenId::S03c);
    assert_eq!(gate_under(&cx), Some(GateFrom::Options));
}
