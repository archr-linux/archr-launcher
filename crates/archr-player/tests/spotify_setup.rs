//! Plan 4, Task 6: the Spotify tab and the setup screens (S30a, S30b,
//! S31a-S31f, S34a, S34b) with a fake daemon (`DaemonLink::recording`), a
//! fake key page and a fake installer: no network, no Soloist.
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::nav::{Button, ScreenId, Stack};
use archr_player::screens::spotify::{spotify_tab, step_of, SetupStep};
use archr_player::screens::{self, TABS};
use archr_player::spotify::pair::{Form, Received};
use archr_player::spotify::{self, Env, Installer, Pairing};
use archr_player_proto::{Command, Snapshot, SpotifyError, SpotifyInfo, SpotifyState};
use archr_playerd::spotify::install::InstallError;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the fake key page will hand over next, and what it was asked.
#[derive(Default)]
struct PageState {
    queue: Vec<Received>,
    started: Vec<Form>,
    new_pins: usize,
}

struct FakePage(Arc<Mutex<PageState>>);

impl Pairing for FakePage {
    fn poll(&mut self) -> Option<Received> {
        let mut s = self.0.lock().unwrap();
        (!s.queue.is_empty()).then(|| s.queue.remove(0))
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/?p=482917".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "482 917".into()
    }
    fn change_pin(&mut self) -> String {
        self.0.lock().unwrap().new_pins += 1;
        "305 664".into()
    }
    fn running(&self) -> bool {
        true
    }
}

/// An installer that writes a `current/soloist` when it is done, stops at
/// `hold` percent until cancelled (when `hold` < 100), and records keys.
struct FakeInstaller {
    hold: AtomicU8,
    keys: Mutex<Vec<String>>,
    cancelled: AtomicBool,
    fail_key: Mutex<Option<InstallError>>,
}

impl FakeInstaller {
    fn new(hold: u8) -> Arc<Self> {
        Arc::new(FakeInstaller {
            hold: AtomicU8::new(hold),
            keys: Mutex::new(Vec::new()),
            cancelled: AtomicBool::new(false),
            fail_key: Mutex::new(None),
        })
    }
}

impl Installer for FakeInstaller {
    fn install(
        &self,
        root: &Path,
        progress: &mut dyn FnMut(u8),
        cancel: &AtomicBool,
    ) -> Result<(), InstallError> {
        let hold = self.hold.load(Ordering::SeqCst);
        progress(hold.min(100));
        if hold < 100 {
            let until = Instant::now() + Duration::from_secs(10);
            while !cancel.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.cancelled.store(true, Ordering::SeqCst);
            return Err(InstallError::Cancelled);
        }
        let dir = root.join("current");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("soloist"), b"#!/bin/sh\n").unwrap();
        Ok(())
    }

    fn set_key(&self, root: &Path, key: &str) -> Result<(), InstallError> {
        if let Some(e) = *self.fail_key.lock().unwrap() {
            return Err(e);
        }
        self.keys.lock().unwrap().push(key.to_owned());
        // Where Soloist 2.0 saves it (`setup-api-key --data-dir data`).
        let creds = root.join("data/credentials");
        std::fs::create_dir_all(&creds).unwrap();
        std::fs::write(creds.join("api_key"), b"x").unwrap();
        Ok(())
    }
}

struct World {
    cx: Cx,
    page: Arc<Mutex<PageState>>,
    installer: Arc<FakeInstaller>,
    _dir: tempfile::TempDir,
}

fn world(hold: u8) -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let page = Arc::new(Mutex::new(PageState::default()));
    let installer = FakeInstaller::new(hold);
    let p = Arc::clone(&page);
    cx.spotify = Env {
        pair: Arc::new(move |form, _lang| {
            p.lock().unwrap().started.push(form);
            Ok(Box::new(FakePage(Arc::clone(&p))) as Box<dyn Pairing>)
        }),
        installer: installer.clone(),
        ..Env::offline()
    };
    World {
        cx,
        page,
        installer,
        _dir: dir,
    }
}

fn root(cx: &Cx) -> PathBuf {
    cx.at(spotify::ROOT_PATH)
}

fn stack(cx: &mut Cx, id: ScreenId) -> Stack {
    Stack::new(screens::build(id, cx))
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx: &mut Cx| screens::build(id, cx))
}

/// Polls the top screen until `want` is on top (the worker's thread).
fn poll_until(stack: &mut Stack, cx: &mut Cx, want: ScreenId) {
    let until = Instant::now() + Duration::from_secs(5);
    while stack.top_id() != want && Instant::now() < until {
        stack.poll(cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(stack.top_id(), want);
}

fn enables(cx: &Cx) -> Vec<bool> {
    cx.daemon
        .sent()
        .iter()
        .filter_map(|c| match c {
            Command::SpotifyEnable { on } => Some(*on),
            _ => None,
        })
        .collect()
}

fn failed(error: SpotifyError) -> Snapshot {
    spotify_in(SpotifyState::Failed { error })
}

fn spotify_in(state: SpotifyState) -> Snapshot {
    Snapshot {
        spotify: Some(SpotifyInfo {
            state,
            device: "ArcherOS (R36S)".into(),
            controller: None,
            cover: None,
            album: None,
            year: None,
            valid_until: None,
            repeat_context: false,
            queue: Vec::new(),
            keep_in_games: false,
        }),
        ..Snapshot::default()
    }
}

/// S30a to S31b: A, A.
fn to_key(w: &mut World) -> Stack {
    let mut s = stack(&mut w.cx, ScreenId::S30a);
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S31a);
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S31b);
    s
}

#[test]
fn tab_is_eighth_before_search() {
    use ScreenId::*;
    assert_eq!(TABS, [S07a, S07b, S07c, S07d, S07g, S07h, S30a, S07i]);
    assert_eq!(screens::tab_of(S30a), 6);
    let mut w = world(100);
    let mut s = stack(&mut w.cx, S07h);
    assert!(press(&mut s, &mut w.cx, Button::R));
    assert_eq!(s.top_id(), S30a);
    assert_eq!(s.depth(), 1, "a tab replaces the one before");
    assert!(press(&mut s, &mut w.cx, Button::R));
    assert_eq!(s.top_id(), S07i);
    assert!(press(&mut s, &mut w.cx, Button::L));
    assert_eq!(s.top_id(), S30a);
    assert!(press(&mut s, &mut w.cx, Button::L));
    assert_eq!(s.top_id(), S07h);
}

#[test]
fn tab_opens_s30a_when_not_configured() {
    let w = world(100);
    assert!(!spotify::configured(&root(&w.cx)));
    assert_eq!(spotify_tab(&w.cx), ScreenId::S30a);
    // A key without a build, or a build without a key, is not set up.
    let r = root(&w.cx);
    std::fs::create_dir_all(r.join("current")).unwrap();
    std::fs::write(r.join("current/soloist"), b"").unwrap();
    assert!(!spotify::configured(&r));
    std::fs::create_dir_all(r.join("data")).unwrap();
    std::fs::write(r.join("data/soloist.api_key"), b"x").unwrap();
    assert!(spotify::configured(&r));
}

#[test]
fn setup_walks_four_steps() {
    let mut w = world(100);
    let mut s = stack(&mut w.cx, ScreenId::S30a);
    let mut steps = Vec::new();
    assert!(press(&mut s, &mut w.cx, Button::A));
    steps.push(step_of(s.top_id()));
    assert!(press(&mut s, &mut w.cx, Button::A));
    steps.push(step_of(s.top_id()));
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    poll_until(&mut s, &mut w.cx, ScreenId::S31e);
    steps.push(step_of(s.top_id()));
    assert_eq!(
        steps,
        vec![
            Some(SetupStep::Requirements),
            Some(SetupStep::Key),
            Some(SetupStep::Done)
        ]
    );
    assert_eq!(step_of(ScreenId::S31d), Some(SetupStep::Download));
    assert_eq!(step_of(ScreenId::S31c), Some(SetupStep::Key));
    assert_eq!(step_of(ScreenId::S30a), None);
    // B on S31e closes the setup: the tab again.
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S30a);
}

#[test]
fn key_from_page_goes_to_download() {
    let mut w = world(40);
    let mut s = to_key(&mut w);
    assert_eq!(w.page.lock().unwrap().started, vec![Form::SoloistKey]);
    // A wrong PIN and a new one change nothing on screen but the PIN.
    w.page.lock().unwrap().queue.push(Received::WrongPin);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::NewPin("305 664".into()));
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S31b);
    // A asks for a new PIN.
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(w.page.lock().unwrap().new_pins, 1);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    poll_until(&mut s, &mut w.cx, ScreenId::S31d);
    assert_eq!(
        enables(&w.cx),
        vec![false],
        "Soloist stopped while its build and key change"
    );
}

#[test]
fn keyboard_saves_with_start_and_validates() {
    let mut w = world(100);
    let mut s = to_key(&mut w);
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert_eq!(s.top_id(), ScreenId::S31c);
    // "1", "2", "3": too short for a key.
    for _ in 0..3 {
        assert!(press(&mut s, &mut w.cx, Button::A));
        assert!(press(&mut s, &mut w.cx, Button::Right));
    }
    assert!(press(&mut s, &mut w.cx, Button::Start));
    assert_eq!(s.top_id(), ScreenId::S31c, "not a key: stays");
    assert!(w.cx.toast.is_some(), "and says why");
    // X erases one; then five more digits make "12456789".
    assert!(press(&mut s, &mut w.cx, Button::X));
    for _ in 0..6 {
        assert!(press(&mut s, &mut w.cx, Button::A));
        assert!(press(&mut s, &mut w.cx, Button::Right));
    }
    assert!(press(&mut s, &mut w.cx, Button::Start));
    poll_until(&mut s, &mut w.cx, ScreenId::S31e);
    assert_eq!(
        *w.installer.keys.lock().unwrap(),
        vec!["12456789".to_owned()]
    );
    // B on the keyboard goes back to the QR (checked on a new walk).
    let mut w = world(100);
    let mut s = to_key(&mut w);
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S31b);
}

#[test]
fn download_progress_drawn_and_cancel_cleans() {
    // Drawn: the capture of S31d shows the fixture's 64 %.
    let dir = std::env::temp_dir().join(format!("ap-sp-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("s31d.png");
    let boxes = capture_all(&[Job {
        id: ScreenId::S31d,
        w: 640,
        h: 480,
        out: out.clone(),
        fixture: Fixture::Mockups,
    }])
    .unwrap();
    let texts: Vec<&str> = boxes[0].iter().map(|b| b.text.as_str()).collect();
    assert!(texts.contains(&"64%"), "{texts:?}");
    assert!(texts.contains(&"Baixando o Soloist"), "{texts:?}");
    let _ = std::fs::remove_dir_all(&dir);
    // Cancelled: B stops the download, nothing installed, back to the key.
    let mut w = world(40);
    let mut s = to_key(&mut w);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    poll_until(&mut s, &mut w.cx, ScreenId::S31d);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S31b);
    let until = Instant::now() + Duration::from_secs(5);
    while !w.installer.cancelled.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(w.installer.cancelled.load(Ordering::SeqCst));
    assert!(w.installer.keys.lock().unwrap().is_empty(), "no key saved");
    assert!(!root(&w.cx).join("current").exists());
    assert!(!spotify::configured(&root(&w.cx)));
}

#[test]
fn no_premium_shows_s34a_and_returns_to_key() {
    let mut w = world(100);
    let mut s = to_key(&mut w);
    w.cx.now_playing = Some(failed(SpotifyError::NoPremium));
    s.top().playback(&w.cx);
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S34a);
    // A "Outra chave": the QR again, with a page started anew.
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S31b);
    assert_eq!(w.page.lock().unwrap().started.len(), 2);
    // The same error does not come back until it changes.
    s.top().playback(&w.cx);
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S31b);
}

#[test]
fn bad_key_shows_s34b() {
    let mut w = world(100);
    let mut s = to_key(&mut w);
    w.cx.now_playing = Some(failed(SpotifyError::BadKey));
    s.top().playback(&w.cx);
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S34b);
    // Y: the keyboard.
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert_eq!(s.top_id(), ScreenId::S31c);
    // A key the installer refuses (Task 4's BadKey) shows S34b too.
    let mut w = world(100);
    *w.installer.fail_key.lock().unwrap() = Some(InstallError::BadKey);
    let mut s = to_key(&mut w);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    poll_until(&mut s, &mut w.cx, ScreenId::S34b);
    // A "Enviar de novo": the QR again.
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S31b);
}

#[test]
fn done_enables_spotify() {
    let mut w = world(100);
    let mut s = to_key(&mut w);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    poll_until(&mut s, &mut w.cx, ScreenId::S31e);
    assert_eq!(enables(&w.cx), vec![false, true]);
    assert!(spotify::configured(&root(&w.cx)));
    assert_eq!(
        *w.installer.keys.lock().unwrap(),
        vec!["abcdefgh1234".to_owned()]
    );
}

/// The RG43V Pro, 2026-12-11: the key arrived, Soloist was downloaded and
/// the key saved (Soloist 2.0 keeps it in `data/credentials/api_key`), the
/// daemon started Soloist (Starting, then Waiting) while the setup was on
/// screen; S31e must show, and closing it must leave the Spotify screen in
/// the tab, not S30a again (which asked for the key a second time).
#[test]
fn setup_ends_on_s31e_and_the_tab_becomes_spotify() {
    let mut w = world(100);
    let mut s = to_key(&mut w);
    w.page
        .lock()
        .unwrap()
        .queue
        .push(Received::Key("abcdefgh1234".into()));
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S31d);
    // The daemon's snapshot mid-flow: Soloist off, then starting.
    w.cx.now_playing = Some(spotify_in(SpotifyState::Off));
    s.top().playback(&w.cx);
    poll_until(&mut s, &mut w.cx, ScreenId::S31e);
    for state in [SpotifyState::Starting, SpotifyState::Waiting] {
        w.cx.now_playing = Some(spotify_in(state));
        s.top().playback(&w.cx);
        s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
        assert_eq!(s.top_id(), ScreenId::S31e, "S31e stays");
    }
    assert!(
        spotify::configured(&root(&w.cx)),
        "set up once the key is saved"
    );
    // A "Conectar a conta" (Task 8): the setup closes on the account's
    // sign-in screen; the tab is Spotify's, never the setup again.
    assert!(press(&mut s, &mut w.cx, Button::A));
    // (S33d without a LAN for its page in this world: S33n.)
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S33n);
    // One key page, one key: nothing asked a second time.
    s.poll(&mut w.cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
    assert_eq!(s.top_id(), ScreenId::S33n);
    assert_eq!(w.page.lock().unwrap().started.len(), 1);
    assert_eq!(w.installer.keys.lock().unwrap().len(), 1);
}

#[test]
fn terms_and_learn_more_open_their_dialogs() {
    let mut w = world(100);
    let mut s = stack(&mut w.cx, ScreenId::S30a);
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert_eq!(s.top_id(), ScreenId::S30b);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S30a);
    assert_eq!(s.depth(), 1);
    // S30b's A "Configurar" starts the setup.
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S31a);
    assert!(press(&mut s, &mut w.cx, Button::Y));
    assert_eq!(s.top_id(), ScreenId::S31f);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S31a);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S30a);
}
