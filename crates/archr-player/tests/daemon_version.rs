//! An update replaces the app and the daemon; systemd keeps the old
//! daemon running until it restarts. The app notices a daemon of another
//! version and asks for its clean restart, once, only while nothing plays
//! (a song or a radio from before is never cut).
use archr_player::daemon::{needs_restart, DaemonLink, OWN_VERSION};
use archr_player_proto::{Event, Item, Kind, Snapshot};

fn state(daemon: Option<&str>, playing: bool) -> Snapshot {
    Snapshot {
        daemon: daemon.map(Into::into),
        playing,
        ..Snapshot::default()
    }
}

#[test]
fn the_bundled_daemon_and_app_advertise_the_same_version() {
    assert_eq!(archr_playerd::state::VERSION, OWN_VERSION);
    assert_eq!(OWN_VERSION, env!("CARGO_PKG_VERSION"));
}

#[test]
fn another_version_idle_is_restarted_the_same_never() {
    assert!(
        needs_restart(OWN_VERSION, &state(None, false)),
        "older daemon"
    );
    assert!(needs_restart(OWN_VERSION, &state(Some("0.0.1"), false)));
    assert!(!needs_restart(
        OWN_VERSION,
        &state(Some(OWN_VERSION), false)
    ));
    assert!(!needs_restart(OWN_VERSION, &state(None, true)), "it plays");
    // A radio waiting for the network: paused, not stopped, still chosen.
    let waiting = Snapshot {
        kind: Some(Kind::Radio),
        item: Some(Item {
            path: "https://r.example/a.mp3".into(),
            title: None,
            artist: None,
            album: None,
            headers: Vec::new(),
            variants: Vec::new(),
        }),
        ..state(None, false)
    };
    assert!(!needs_restart(OWN_VERSION, &waiting));
    let stopped = Snapshot {
        stopped: true,
        ..waiting.clone()
    };
    assert!(needs_restart(OWN_VERSION, &stopped));
}

#[test]
fn the_link_asks_for_the_restart_once() {
    let mut link = DaemonLink::recording();
    assert!(!link.take_restart(), "nothing heard yet");
    link.feed(Event::State(state(None, true)));
    assert!(!link.take_restart(), "it plays: later");
    link.feed(Event::State(state(None, false)));
    assert!(link.take_restart());
    assert!(!link.take_restart(), "once");
    link.feed(Event::State(state(Some("0.0.1"), false)));
    assert!(!link.take_restart(), "once per app run");
    let mut link = DaemonLink::recording();
    link.feed(Event::State(state(Some(OWN_VERSION), false)));
    assert!(!link.take_restart());
}
