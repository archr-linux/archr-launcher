//! S19, Wi-Fi Transfer's screen (plan 5, Task 13): driven with buttons over
//! a fake server (the real one is `tests/transfer.rs`). Options › Geral's
//! "Transferir via Wi-Fi" opens it; A draws a new PIN; B stops the server
//! and goes back; no network says "Conecte o Wi-Fi" and A tries again;
//! the idle stop is said and A starts it again.
use archr_player::app::Cx;
use archr_player::nav::{Button, Screen, ScreenId, Stack};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::transfer::{State, TransferScreen};
use archr_player::screens::{self, REGISTERED};
use archr_player::transfer::{Category, StartTransfer, Transfer, TransferEvent};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Spy {
    started: Vec<(String, PathBuf)>,
    new_pins: u32,
    dropped: u32,
    queue: Vec<TransferEvent>,
    running: bool,
}

struct Fake(Arc<Mutex<Spy>>);

impl Transfer for Fake {
    fn poll(&mut self) -> Vec<TransferEvent> {
        std::mem::take(&mut self.0.lock().unwrap().queue)
    }
    fn url(&self) -> String {
        "http://192.168.3.14:8080/#p=482917".into()
    }
    fn address(&self) -> String {
        "192.168.3.14:8080".into()
    }
    fn pin(&self) -> String {
        "482 917".into()
    }
    fn new_pin(&mut self) -> String {
        let mut s = self.0.lock().unwrap();
        s.new_pins += 1;
        format!("305 66{}", s.new_pins)
    }
    fn running(&self) -> bool {
        self.0.lock().unwrap().running
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.0.lock().unwrap().dropped += 1;
    }
}

fn online(spy: &Arc<Mutex<Spy>>) -> StartTransfer {
    let spy = Arc::clone(spy);
    Arc::new(move |lang, roms| {
        let mut s = spy.lock().unwrap();
        s.started.push((lang.to_owned(), roms.to_path_buf()));
        s.running = true;
        drop(s);
        Ok(Box::new(Fake(Arc::clone(&spy))) as Box<dyn Transfer>)
    })
}

fn world() -> (Cx, Arc<Mutex<Spy>>) {
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(PathBuf::from("/tmp/arch-player-s19-test"));
    let spy = Arc::new(Mutex::new(Spy::default()));
    cx.transfer = online(&spy);
    (cx, spy)
}

fn press(st: &mut Stack, cx: &mut Cx, b: Button) {
    st.input(b, cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
}

fn poll(st: &mut Stack, cx: &mut Cx) {
    st.poll(cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
}

fn got(name: &str, bytes: u64) -> TransferEvent {
    TransferEvent::Received {
        name: name.into(),
        bytes,
        category: Category::Music,
    }
}

#[test]
fn s19_is_registered_with_its_mockup_name() {
    assert!(REGISTERED.contains(&ScreenId::S19));
    assert_eq!(ScreenId::S19.code(), "s19");
    assert_eq!(ScreenId::S19.slug(), "s19-wifi-transfer");
}

#[test]
fn options_row_opens_s19_and_b_stops_it() {
    let (mut cx, spy) = world();
    let rows = Options::new(Section::General).rows().to_vec();
    let at = rows.iter().position(|r| *r == Opt::WifiTransfer).unwrap();
    let mut st = Stack::new(screens::build(ScreenId::S10a, &mut cx));
    for _ in 0..at {
        press(&mut st, &mut cx, Button::Down);
    }
    press(&mut st, &mut cx, Button::A);
    assert_eq!(st.top_id(), ScreenId::S19);
    {
        let s = spy.lock().unwrap();
        assert_eq!(s.started.len(), 1, "the server starts with the screen");
        assert_eq!(s.started[0].0, "pt_BR", "in the system's language");
        assert_eq!(
            s.started[0].1,
            PathBuf::from("/tmp/arch-player-s19-test/storage/roms")
        );
        assert_eq!(s.dropped, 0);
    }
    press(&mut st, &mut cx, Button::B);
    assert_eq!(st.top_id(), ScreenId::S10a);
    assert_eq!(spy.lock().unwrap().dropped, 1, "B closes the port");
}

#[test]
fn leaving_the_stack_closes_the_port() {
    let (mut cx, spy) = world();
    let st = Stack::new(Box::new(TransferScreen::new(&mut cx)));
    assert_eq!(spy.lock().unwrap().dropped, 0);
    drop(st);
    assert_eq!(spy.lock().unwrap().dropped, 1, "the app leaving drops it");
}

#[test]
fn a_draws_a_new_pin() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    assert_eq!(s.state(), State::Running);
    assert_eq!(s.pin(), "482 917");
    s.input(Button::A, &mut cx);
    assert_eq!(s.pin(), "305 661");
    assert_eq!(spy.lock().unwrap().new_pins, 1);
}

#[test]
fn what_came_is_listed_newest_first_five_at_most() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    for n in 1..=7u64 {
        spy.lock()
            .unwrap()
            .queue
            .push(got(&format!("f{n}.mp3"), n << 20));
    }
    s.poll(&mut cx);
    assert_eq!(
        s.received(),
        ["f7.mp3", "f6.mp3", "f5.mp3", "f4.mp3", "f3.mp3"]
    );
    spy.lock().unwrap().queue.push(got("late.mp3", 1));
    s.poll(&mut cx);
    assert_eq!(s.received()[0], "late.mp3");
    assert_eq!(s.received().len(), 5);
}

#[test]
fn new_pin_and_wrong_pin_events_reach_the_screen() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    spy.lock().unwrap().queue.push(TransferEvent::WrongPin);
    s.poll(&mut cx);
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Alguém usou um PIN errado")
    );
    spy.lock()
        .unwrap()
        .queue
        .push(TransferEvent::NewPin("111 222".into()));
    s.poll(&mut cx);
    assert_eq!(s.pin(), "111 222");
}

#[test]
fn a_refused_file_is_toasted_with_its_name() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    spy.lock().unwrap().queue.push(TransferEvent::Refused {
        name: "run.sh".into(),
        why: archr_player::transfer::TransferError::Extension,
    });
    s.poll(&mut cx);
    assert_eq!(
        cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Arquivo recusado: run.sh")
    );
    assert!(s.received().is_empty());
}

#[test]
fn no_network_says_so_and_a_tries_again() {
    let (mut cx, spy) = world();
    cx.transfer = Arc::new(|_, _| Err(io::ErrorKind::NetworkUnreachable.into()));
    let mut s = TransferScreen::new(&mut cx);
    assert_eq!(s.state(), State::NoNetwork);
    let hints: Vec<String> = s.hints().iter().map(|(_, k)| cx.t(k)).collect();
    assert_eq!(hints, ["Tentar de novo", "Voltar"]);
    assert_eq!(cx.t("player.transfer.offline_title"), "Conecte o Wi-Fi");
    // A with the network still down stays; with it back, starts.
    s.input(Button::A, &mut cx);
    assert_eq!(s.state(), State::NoNetwork);
    cx.transfer = online(&spy);
    s.input(Button::A, &mut cx);
    assert_eq!(s.state(), State::Running);
    assert_eq!(s.pin(), "482 917");
    let hints: Vec<String> = s.hints().iter().map(|(_, k)| cx.t(k)).collect();
    assert_eq!(hints, ["Novo PIN", "Parar"]);
}

#[test]
fn idle_stop_is_said_and_a_starts_again() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    spy.lock().unwrap().queue.push(TransferEvent::Stopped);
    spy.lock().unwrap().running = false;
    s.poll(&mut cx);
    assert_eq!(s.state(), State::Stopped);
    assert_eq!(spy.lock().unwrap().dropped, 1, "the dead server is let go");
    assert_eq!(
        cx.t("player.transfer.stopped_title"),
        "Transferência parada"
    );
    s.input(Button::A, &mut cx);
    assert_eq!(s.state(), State::Running);
    assert_eq!(spy.lock().unwrap().started.len(), 2);
    // The list of what came stays across the stop.
}

#[test]
fn six_locales_have_the_screen_and_page_words() {
    use archr_ui::i18n::I18n;
    let keys = [
        "received",
        "offline_title",
        "offline_text",
        "stopped_title",
        "stopped_text",
        "wrong_pin",
        "refused",
        "empty",
        "page.title",
        "page.hint",
        "page.pin",
        "page.category",
        "page.files",
        "page.send",
        "page.sending",
        "page.done",
        "page.stopped",
        "page.err_pin",
        "page.err_new_pin",
        "page.err_extension",
        "page.err_too_big",
        "page.err_no_space",
        "page.err_name",
        "page.err_io",
        "page.err_network",
        "page.err_locked",
        "paused_title",
        "paused_text",
        "page.cat_music",
        "page.cat_videos",
        "page.cat_documents",
        "page.cat_playlists",
        "page.cat_iptv",
        "page.cat_radios",
    ];
    for lang in ["pt_BR", "en", "es", "de", "ru", "zh_CN"] {
        let i = I18n::load(std::path::Path::new("/nonexistent"), Some(lang), None);
        for k in keys {
            let key = format!("player.transfer.{k}");
            let text = i.text(&key);
            assert!(!text.is_empty() && text != key, "{lang}: {key}");
        }
    }
}

#[test]
fn too_many_wrong_pins_pause_the_screen_and_a_does_not_rearm() {
    let (mut cx, spy) = world();
    let mut s = TransferScreen::new(&mut cx);
    spy.lock().unwrap().queue.push(TransferEvent::Locked);
    s.poll(&mut cx);
    assert_eq!(s.state(), State::Paused);
    assert_eq!(
        spy.lock().unwrap().dropped,
        0,
        "the server stays to answer 403"
    );
    let hints: Vec<String> = s.hints().iter().map(|(_, k)| cx.t(k)).collect();
    assert_eq!(hints, ["Voltar"]);
    assert_eq!(cx.t("player.transfer.paused_title"), "Envio pausado");
    s.input(Button::A, &mut cx);
    assert_eq!(s.state(), State::Paused);
    assert_eq!(spy.lock().unwrap().started.len(), 1, "A starts nothing");
    // Leaving and coming back is a new screen, a new server.
    s.input(Button::B, &mut cx);
    assert_eq!(spy.lock().unwrap().dropped, 1);
    let s2 = TransferScreen::new(&mut cx);
    assert_eq!(s2.state(), State::Running);
}
