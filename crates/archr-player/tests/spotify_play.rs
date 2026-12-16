//! Plan 4, Task 7: connecting and playing (S32a, S32b, S32c, S34c, S34d,
//! S34e) and Opções › Spotify (S10k), with a fake daemon
//! (`DaemonLink::recording`) and the snapshots Soloist's recorded messages
//! make (`archr-playerd/tests/fixtures/soloist`, through the daemon's own
//! `Bridge`): no network, no Soloist.
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::layout::metrics;
use archr_player::nav::{Button, Hint, ScreenId, Stack};
use archr_player::screens::options::{Options, Section, SPOTIFY_ROWS};
use archr_player::screens::spotify_play::{
    cover_radius, fit_cover, queue_rows, renew_pct, spotify_screen_for,
};
use archr_player::screens::{self};
use archr_player::spotify;
use archr_player_proto::{Command, Item, Kind, Snapshot, SpotifyError, SpotifyInfo, SpotifyState};
use archr_playerd::spotify::ws::Bridge;
use sdl2::rect::Rect;
use std::path::{Path, PathBuf};

fn info(state: SpotifyState) -> SpotifyInfo {
    SpotifyInfo {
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
    }
}

/// What the daemon sends while Spotify is the source and `state`.
fn snap(state: SpotifyState, playing: bool) -> Snapshot {
    Snapshot {
        kind: Some(Kind::Spotify),
        playing,
        queue_len: 1,
        item: Some(Item {
            path: "spotify:track:T000000000000000000002".into(),
            title: Some("Sina".into()),
            artist: Some("Djavan".into()),
            album: Some("Luz".into()),
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        pos: 131.,
        dur: Some(252.),
        volume: 70,
        spotify: Some(info(state)),
        ..Snapshot::default()
    }
}

struct World {
    cx: Cx,
    _dir: tempfile::TempDir,
}

/// Spotify set up (a build and a key under the root) and the daemon a
/// recorder.
fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let r = root(&cx);
    std::fs::create_dir_all(r.join("current")).unwrap();
    std::fs::write(r.join("current/soloist"), b"#!/bin/sh\n").unwrap();
    std::fs::create_dir_all(r.join("data")).unwrap();
    std::fs::write(r.join("data/soloist.api_key"), b"x").unwrap();
    assert!(spotify::configured(&r));
    World { cx, _dir: dir }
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

fn poll(stack: &mut Stack, cx: &mut Cx) {
    stack.poll(cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
}

/// The daemon's state changed: the top screen hears it, then polls.
fn hear(stack: &mut Stack, cx: &mut Cx, s: Snapshot) {
    cx.now_playing = Some(s);
    stack.top().playback(cx);
    poll(stack, cx);
}

fn sent(cx: &Cx) -> Vec<Command> {
    cx.daemon.sent().to_vec()
}

fn fixture(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../archr-playerd/tests/fixtures/soloist")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The capture of `id` at 640x480 (the mock-ups' fixture): its texts and
/// the PNG's path.
fn capture(id: ScreenId, tag: &str) -> (Vec<String>, PathBuf) {
    // SDL lives on one thread at a time.
    static SDL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("ap-sp-play-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(format!("{}.png", id.code()));
    let boxes = capture_all(&[Job {
        id,
        w: 640,
        h: 480,
        out: out.clone(),
        fixture: Fixture::Mockups,
    }])
    .unwrap();
    (boxes[0].iter().map(|b| b.text.clone()).collect(), out)
}

#[test]
fn state_picks_screen() {
    use ScreenId::*;
    let cases = [
        (SpotifyState::Waiting, S32a),
        (SpotifyState::Active, S32b),
        (SpotifyState::Elsewhere, S34e),
        (SpotifyState::Renewing { pct: 38 }, S34c),
        (SpotifyState::Offline, S34d),
    ];
    for (state, id) in cases {
        assert_eq!(spotify_screen_for(&info(state), false), id, "{state:?}");
    }
    // Still starting, or Soloist failing: the wait, with its line.
    assert_eq!(
        spotify_screen_for(&info(SpotifyState::Starting), false),
        S32a
    );
    let crashed = SpotifyState::Failed {
        error: SpotifyError::Crashed,
    };
    assert_eq!(spotify_screen_for(&info(crashed), false), S32a);
    // The 2 s the daemon holds a takeover back: this console still plays.
    assert_eq!(
        spotify_screen_for(&info(SpotifyState::Elsewhere), true),
        S32b
    );
}

/// Soloist's recorded messages, through the daemon's bridge, walk the
/// screen: waiting, a phone picks the console, the phone takes it back,
/// the network goes, an account error.
#[test]
fn recorded_states_walk_the_screens() {
    let mut w = world();
    let mut b = Bridge::new();
    b.on_message(&fixture("rec-auth_state-logged-out.json"));
    w.cx.now_playing = Some(b.snapshot(0));
    // Task 8: unlinked, the tab links the account first (S33d); the
    // phone's screen (S33d's "Agora não") follows the state.
    assert_eq!(spotify_tab_of(&w.cx), ScreenId::S33d);
    let mut s = stack(&mut w.cx, ScreenId::S32a);
    assert_eq!(s.top_id(), ScreenId::S32a);
    for name in [
        "rec-auth_state.json",
        "rec-playback_state.json",
        "rec-device_changed-active.json",
    ] {
        b.on_message(&fixture(name));
    }
    hear(&mut s, &mut w.cx, b.snapshot(1_796_997_460_994));
    assert_eq!(s.top_id(), ScreenId::S32b);
    b.on_message(&fixture("rec-device_changed.json"));
    hear(&mut s, &mut w.cx, b.snapshot(1_796_997_460_994));
    assert_eq!(s.top_id(), ScreenId::S34e);
    let mut off = b.snapshot(1_796_997_460_994);
    off.spotify.as_mut().unwrap().state = SpotifyState::Offline;
    hear(&mut s, &mut w.cx, off);
    assert_eq!(s.top_id(), ScreenId::S34d);
    assert_eq!(s.depth(), 1, "one screen that follows the state");
    // A free account's key (the synthetic error): S34a over the setup.
    b.on_message(&fixture("syn-error-no-premium.json"));
    hear(&mut s, &mut w.cx, b.snapshot(1_796_997_460_994));
    assert_eq!(s.top_id(), ScreenId::S34a);
}

fn spotify_tab_of(cx: &Cx) -> ScreenId {
    archr_player::screens::spotify::spotify_tab(cx)
}

#[test]
fn tab_opens_the_player_once_set_up() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Active, true));
    assert_eq!(spotify_tab_of(&w.cx), ScreenId::S32b);
    // No word from the daemon yet, the library not linked: linking it
    // (Task 8; S32a is S33d's "Agora não").
    w.cx.now_playing = None;
    assert_eq!(spotify_tab_of(&w.cx), ScreenId::S33d);
    // S30a set up (back from the setup) gives way to it.
    // (Env::offline has no LAN for S33d's page: it shows as S33n.)
    let mut s = stack(&mut w.cx, ScreenId::S30a);
    poll(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S33n);
    assert_eq!(s.depth(), 1);
}

#[test]
fn done_connects_the_account() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Waiting, false));
    // The tab, then the setup's last step over it.
    let mut s = stack(&mut w.cx, ScreenId::S06a);
    w.cx.pending = Some(screens::Open::Spotify(
        screens::spotify::SetupView::Requirements,
    ));
    s.apply(
        archr_player::nav::Nav::Push(ScreenId::S30a),
        &mut w.cx,
        &mut |id, cx: &mut Cx| screens::build(id, cx),
    );
    w.cx.pending = Some(screens::Open::Spotify(screens::spotify::SetupView::Done));
    s.apply(
        archr_player::nav::Nav::Push(ScreenId::S31e),
        &mut w.cx,
        &mut |id, cx: &mut Cx| screens::build(id, cx),
    );
    assert_eq!(s.top_id(), ScreenId::S31e);
    // A "Conectar a conta" (Task 8): linking the account where the tab was.
    assert!(press(&mut s, &mut w.cx, Button::A));
    poll(&mut s, &mut w.cx);
    // S33d without a LAN for its page (Env::offline): S33n.
    assert_eq!(s.top_id(), ScreenId::S33n);
    assert_eq!(s.depth(), 2, "home, then the Spotify screen");
    // B "Agora não": the phone's screen; B again goes home, not to S30a.
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S32a);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S06a);
}

#[test]
fn start_toggles_through_daemon() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Active, true));
    let mut s = stack(&mut w.cx, ScreenId::S32b);
    assert!(press(&mut s, &mut w.cx, Button::Start));
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(sent(&w.cx), vec![Command::Toggle, Command::Toggle]);
    assert_eq!(s.top_id(), ScreenId::S32b);
}

#[test]
fn l1r1_skip_and_lr_seek_10_s() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Active, true));
    let mut s = stack(&mut w.cx, ScreenId::S32b);
    for b in [Button::L, Button::R, Button::Left, Button::Right] {
        assert!(press(&mut s, &mut w.cx, b));
    }
    assert_eq!(
        sent(&w.cx),
        vec![
            Command::Prev,
            Command::Next,
            Command::Seek {
                secs: -10.,
                relative: true
            },
            Command::Seek {
                secs: 10.,
                relative: true
            },
        ]
    );
}

#[test]
fn select_opens_s10k_and_b_leaves() {
    let mut w = world();
    for state in [SpotifyState::Waiting, SpotifyState::Active] {
        w.cx.now_playing = Some(snap(state, false));
        let mut s = stack(&mut w.cx, ScreenId::S06a);
        s.apply(
            archr_player::nav::Nav::Push(archr_player::screens::spotify_play::screen_of(&w.cx)),
            &mut w.cx,
            &mut |id, cx: &mut Cx| screens::build(id, cx),
        );
        assert!(press(&mut s, &mut w.cx, Button::Select));
        assert_eq!(s.top_id(), ScreenId::S10k);
        assert!(press(&mut s, &mut w.cx, Button::B));
        assert!(press(&mut s, &mut w.cx, Button::B));
        assert_eq!(s.top_id(), ScreenId::S06a);
    }
}

#[test]
fn cover_never_cropped() {
    // A square cover fills the box; a wide or tall one is fitted whole,
    // centred, its aspect kept.
    let area = Rect::new(16, 124, 236, 236);
    assert_eq!(fit_cover((640, 640), area), area);
    let wide = fit_cover((640, 320), area);
    assert_eq!((wide.width(), wide.height()), (236, 118));
    assert_eq!(wide.center(), area.center());
    let tall = fit_cover((300, 600), area);
    assert_eq!((tall.width(), tall.height()), (118, 236));
    assert!(area.contains_rect(tall) && area.contains_rect(wide));
    // 8 px corners at every size.
    assert_eq!(cover_radius(&metrics(640, 480)), 8.);
    let big = metrics(1024, 768);
    assert!((cover_radius(&big) - 8. * big.scale).abs() < 0.01);
}

#[test]
fn no_wash_on_spotify_screens() {
    // S32b's background is S32a's plain one; S08a's carries the cover's
    // colours there.
    let at = |path: &Path, x: u32, y: u32| image::open(path).unwrap().to_rgba8().get_pixel(x, y).0;
    let (_, plain) = capture(ScreenId::S32a, "wash");
    let (texts, spotify) = capture(ScreenId::S32b, "wash");
    let (_, music) = capture(ScreenId::S08a, "wash");
    assert!(texts.iter().any(|t| t == "Sina"), "{texts:?}");
    let mut washed = 0;
    for (x, y) in [(6, 100), (320, 70), (630, 400), (6, 400)] {
        assert_eq!(at(&spotify, x, y), at(&plain, x, y), "({x}, {y})");
        washed += usize::from(at(&music, x, y) != at(&plain, x, y));
    }
    assert!(washed > 0, "S08a's wash differs from the plain background");
}

#[test]
fn tocar_aqui_sends_here() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Elsewhere, false));
    let mut s = stack(&mut w.cx, ScreenId::S34e);
    assert_eq!(s.top_id(), ScreenId::S34e);
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(sent(&w.cx), vec![Command::SpotifyHere]);
    // S34d's A: Soloist's next start (enable again).
    w.cx.now_playing = Some(snap(SpotifyState::Offline, false));
    let mut s = stack(&mut w.cx, ScreenId::S34d);
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyEnable { on: true })
    );
}

#[test]
fn rename_validates_and_sends() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Waiting, false));
    let mut s = stack(&mut w.cx, ScreenId::S32a);
    assert!(press(&mut s, &mut w.cx, Button::X));
    assert_eq!(s.top_id(), ScreenId::S32c);
    let hints: Vec<Hint> = s.top().hints().iter().map(|(h, _)| *h).collect();
    assert_eq!(hints, vec![Hint::A, Hint::X, Hint::Start, Hint::B]);
    // X erases: "ArcherOS (R36S" saved with START, back on S32a.
    assert!(press(&mut s, &mut w.cx, Button::X));
    assert!(press(&mut s, &mut w.cx, Button::Start));
    assert_eq!(
        sent(&w.cx),
        vec![Command::SpotifyRename {
            name: "ArcherOS (R36S".into()
        }]
    );
    assert_eq!(s.top_id(), ScreenId::S32a);
    // Blank: not sent, a toast, the keyboard stays.
    assert!(press(&mut s, &mut w.cx, Button::X));
    for _ in 0..20 {
        assert!(press(&mut s, &mut w.cx, Button::X));
    }
    w.cx.toast = None;
    assert!(press(&mut s, &mut w.cx, Button::Start));
    assert_eq!(s.top_id(), ScreenId::S32c);
    assert!(w.cx.toast.is_some());
    assert_eq!(sent(&w.cx).len(), 1);
    // Padrão (bottom row, third key) puts "ArcherOS (<model>)" back.
    for b in [
        Button::Down,
        Button::Down,
        Button::Down,
        Button::Right,
        Button::Right,
    ] {
        assert!(press(&mut s, &mut w.cx, b));
    }
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert!(press(&mut s, &mut w.cx, Button::Start));
    let default = archr_playerd::spotify::supervisor::default_name();
    assert_eq!(
        sent(&w.cx).last(),
        Some(&Command::SpotifyRename { name: default })
    );
    // B leaves the keyboard without sending.
    assert!(press(&mut s, &mut w.cx, Button::X));
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S32a);
    assert_eq!(sent(&w.cx).len(), 2);
}

#[test]
fn renewing_shows_progress_from_snapshot() {
    let mut w = world();
    let mut i = info(SpotifyState::Renewing { pct: 70 });
    assert_eq!(renew_pct(&i), Some(70));
    i.state = SpotifyState::Active;
    assert_eq!(renew_pct(&i), None);
    w.cx.now_playing = Some(snap(SpotifyState::Active, true));
    let mut s = stack(&mut w.cx, ScreenId::S32b);
    hear(
        &mut s,
        &mut w.cx,
        snap(SpotifyState::Renewing { pct: 12 }, false),
    );
    assert_eq!(s.top_id(), ScreenId::S34c);
    // The capture (the mock-up's 38 %) draws the snapshot's percent.
    let (texts, _) = capture(ScreenId::S34c, "renew");
    assert!(texts.iter().any(|t| t == "38%"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t == "Atualizando o Spotify"),
        "{texts:?}"
    );
    // Done: the player again.
    hear(&mut s, &mut w.cx, snap(SpotifyState::Active, true));
    assert_eq!(s.top_id(), ScreenId::S32b);
}

#[test]
fn x_lists_soloists_queue() {
    let mut w = world();
    let mut b = Bridge::new();
    for name in [
        "rec-auth_state.json",
        "rec-playback_state.json",
        "rec-queue_changed.json",
    ] {
        b.on_message(&fixture(name));
    }
    let shot = b.snapshot(1_796_997_460_994);
    let rows = queue_rows(shot.spotify.as_ref().unwrap());
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0].0, "Track 3");
    w.cx.now_playing = Some(shot);
    let mut s = stack(&mut w.cx, ScreenId::S32b);
    let before: Vec<Hint> = s.top().hints().iter().map(|(h, _)| *h).collect();
    assert!(press(&mut s, &mut w.cx, Button::X));
    let queue: Vec<Hint> = s.top().hints().iter().map(|(h, _)| *h).collect();
    assert_ne!(before, queue, "the queue's own footer");
    assert!(press(&mut s, &mut w.cx, Button::B));
    let back: Vec<Hint> = s.top().hints().iter().map(|(h, _)| *h).collect();
    assert_eq!(back, before, "B closes the queue, not the screen");
    assert_eq!(s.depth(), 1);
}

#[test]
fn forget_asks_then_clears() {
    let mut w = world();
    w.cx.now_playing = Some(snap(SpotifyState::Waiting, false));
    let mut s = stack(&mut w.cx, ScreenId::S06a);
    s.apply(
        archr_player::nav::Nav::Push(ScreenId::S32a),
        &mut w.cx,
        &mut |id, cx: &mut Cx| screens::build(id, cx),
    );
    assert!(press(&mut s, &mut w.cx, Button::Select));
    assert_eq!(s.top_id(), ScreenId::S10k);
    for _ in 0..SPOTIFY_ROWS.len() - 1 {
        assert!(press(&mut s, &mut w.cx, Button::Down));
    }
    // A asks; B on the question keeps everything.
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S10k);
    assert!(spotify::configured(&root(&w.cx)));
    assert!(sent(&w.cx).is_empty());
    // A, A: forgotten, Soloist off, back to the tab, which is S30a again.
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert!(spotify::configured(&root(&w.cx)), "not before the answer");
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert!(!spotify::configured(&root(&w.cx)));
    assert!(!root(&w.cx).join("data/soloist.api_key").exists());
    assert_eq!(sent(&w.cx), vec![Command::SpotifyEnable { on: false }]);
    poll(&mut s, &mut w.cx);
    assert_eq!(s.top_id(), ScreenId::S30a);
    assert_eq!(s.depth(), 2);
}

#[test]
fn s10k_rows_follow_the_mockup() {
    let mut w = world();
    let mut i = info(SpotifyState::Waiting);
    i.valid_until = Some(20_886 * 86_400 + 12 * 3_600);
    w.cx.now_playing = Some(Snapshot {
        spotify: Some(i),
        ..Snapshot::default()
    });
    let o = Options::new(Section::Spotify);
    let titles: Vec<String> = o
        .rows()
        .iter()
        .map(|r| w.cx.t(Options::label(*r)))
        .collect();
    assert_eq!(
        titles,
        [
            "Nome no Spotify",
            "Continuar tocando nos jogos",
            "Biblioteca do Spotify",
            "Renovar agora",
            "Versão do Soloist",
            "Esquecer chave e desligar",
        ]
    );
    assert_eq!(o.value_of(&w.cx, SPOTIFY_ROWS[0]), "ArcherOS (R36S)");
    assert_eq!(
        o.toggle_of(&w.cx, SPOTIFY_ROWS[1]),
        Some(false),
        "off by default"
    );
    assert_eq!(o.value_of(&w.cx, SPOTIFY_ROWS[4]), "vale até 9 mar 2027");
    // The sidebar: Spotify after Rádio once set up, absent before.
    let names = |cx: &Cx| -> Vec<String> {
        Options::sections(cx)
            .iter()
            .map(|(k, ..)| cx.t(k))
            .collect()
    };
    assert_eq!(names(&w.cx)[5], "Spotify");
    assert_eq!(names(&w.cx).len(), 9);
    let plain = Cx::fixture(640, 480);
    assert_eq!(names(&plain).len(), 8);
    assert!(!names(&plain).iter().any(|n| n == "Spotify"));
    // The toggle goes to the daemon; Renovar agora asks for a build and
    // goes back to the Spotify screen (S34c follows the state).
    let mut s = stack(&mut w.cx, ScreenId::S06a);
    s.apply(
        archr_player::nav::Nav::Push(ScreenId::S32a),
        &mut w.cx,
        &mut |id, cx: &mut Cx| screens::build(id, cx),
    );
    assert!(press(&mut s, &mut w.cx, Button::Select));
    assert!(press(&mut s, &mut w.cx, Button::Down));
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(sent(&w.cx), vec![Command::SpotifyKeepInGames { on: true }]);
    assert!(press(&mut s, &mut w.cx, Button::Down));
    assert!(press(&mut s, &mut w.cx, Button::Down));
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(sent(&w.cx).last(), Some(&Command::SpotifyRenew));
    assert_eq!(s.top_id(), ScreenId::S32a);
    // Nome no Spotify opens S32c; B comes back to the options.
    assert!(press(&mut s, &mut w.cx, Button::Select));
    assert!(press(&mut s, &mut w.cx, Button::A));
    assert_eq!(s.top_id(), ScreenId::S32c);
    assert!(press(&mut s, &mut w.cx, Button::B));
    assert_eq!(s.top_id(), ScreenId::S10k);
}
