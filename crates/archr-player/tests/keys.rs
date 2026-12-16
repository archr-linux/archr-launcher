//! Plan 5, Task 2: the user's service keys and their screens (S10l, S10m).
use archr_player::app::{capture_all, Cx, Fixture, Job};
use archr_player::daemon::DaemonLink;
use archr_player::keys::{from_typed, looks_valid, Keys, Secret, Service, KEYS_PATH};
use archr_player::nav::{Button, ScreenId, Stack};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::{self, Open};
use archr_player::spotify::pair::{Form, Received};
use archr_player::spotify::{Env, Pairing};
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex};

const NEWS: &str = "pub_0123456789abcdefghij0123456789";
const SCORES: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn round_trip_mode_0600() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("arch-player/keys.json");
    let mut keys = Keys::default();
    keys.set(Service::NewsData, Some(Secret::new(NEWS.into())));
    keys.set(Service::ApiFootball, Some(Secret::new(SCORES.into())));
    keys.save(&path).unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert!(
        std::fs::read_dir(path.parent().unwrap()).unwrap().count() == 1,
        "no temp file left"
    );
    let back = Keys::load(&path);
    assert_eq!(back.get(Service::NewsData).unwrap().expose(), NEWS);
    assert_eq!(back.get(Service::ApiFootball).unwrap().expose(), SCORES);
    // One cleared: the other stays; none left: the file goes.
    let mut keys = back;
    keys.set(Service::NewsData, None);
    keys.save(&path).unwrap();
    let back = Keys::load(&path);
    assert!(back.get(Service::NewsData).is_none());
    assert!(back.get(Service::ApiFootball).is_some());
    keys.set(Service::ApiFootball, None);
    keys.save(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn broken_file_is_empty_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys.json");
    assert_eq!(Keys::load(&path), Keys::default(), "missing");
    for text in ["", "not json", "[1,2]", "{\"newsdata\": 7}", "\u{0}\u{1}"] {
        std::fs::write(&path, text).unwrap();
        let k = Keys::load(&path);
        assert!(k.newsdata.is_none() && k.apifootball.is_none(), "{text:?}");
    }
    // Too big to be ours.
    std::fs::write(&path, vec![b' '; 1 << 20]).unwrap();
    assert_eq!(Keys::load(&path), Keys::default());
}

#[test]
fn debug_never_shows_a_key() {
    let mut keys = Keys::default();
    keys.set(Service::NewsData, Some(Secret::new(NEWS.into())));
    keys.set(Service::ApiFootball, Some(Secret::new(SCORES.into())));
    let text = format!("{keys:?} {:#?}", keys.get(Service::NewsData));
    assert!(!text.contains(NEWS) && !text.contains(SCORES), "{text}");
    assert!(text.contains("<secret>"));
}

#[test]
fn looks_valid_rules() {
    let n = Service::NewsData;
    let a = Service::ApiFootball;
    assert!(looks_valid(n, NEWS));
    assert!(looks_valid(n, &format!("pub_{}", "A".repeat(20))));
    assert!(looks_valid(n, &format!("pub_{}", "z9".repeat(30))));
    assert!(!looks_valid(n, &format!("pub_{}", "A".repeat(19))));
    assert!(!looks_valid(n, &format!("pub_{}", "A".repeat(61))));
    assert!(!looks_valid(n, &format!("PUB_{}", "A".repeat(30))));
    assert!(!looks_valid(n, &format!("pub_{}-", "A".repeat(30))));
    assert!(!looks_valid(n, &"A".repeat(30)));
    assert!(!looks_valid(n, ""));
    assert!(looks_valid(a, SCORES));
    assert!(looks_valid(a, &SCORES.to_uppercase()));
    assert!(!looks_valid(a, &SCORES[..31]));
    assert!(!looks_valid(a, &format!("{SCORES}0")));
    assert!(!looks_valid(a, &format!("{}g", &SCORES[..31])));
    assert!(!looks_valid(a, NEWS));
}

#[test]
fn typed_newsdata_gets_its_prefix() {
    // The console's keyboard has no "_": the key is typed after "pub".
    let rest = "0123456789abcdefghij0123456789";
    for typed in [rest.to_owned(), format!("pub{rest}"), format!("pub_{rest}")] {
        let key = from_typed(Service::NewsData, &typed);
        assert_eq!(key, format!("pub_{rest}"));
        assert!(looks_valid(Service::NewsData, &key));
    }
    assert_eq!(from_typed(Service::ApiFootball, "ab12"), "ab12");
}

// ------------------------------------------------------------ screens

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

struct World {
    cx: Cx,
    page: Arc<Mutex<PageState>>,
    _dir: tempfile::TempDir,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    cx.daemon = DaemonLink::recording();
    let page = Arc::new(Mutex::new(PageState::default()));
    let p = Arc::clone(&page);
    cx.spotify = Env {
        pair: Arc::new(move |form, _lang| {
            p.lock().unwrap().started.push(form);
            Ok(Box::new(FakePage(Arc::clone(&p))) as Box<dyn Pairing>)
        }),
        ..Env::offline()
    };
    World {
        cx,
        page,
        _dir: dir,
    }
}

fn press(stack: &mut Stack, cx: &mut Cx, b: Button) -> bool {
    stack.input(b, cx, &mut |id, cx: &mut Cx| screens::build(id, cx))
}

fn poll(stack: &mut Stack, cx: &mut Cx) {
    stack.poll(cx, &mut |id, cx: &mut Cx| screens::build(id, cx));
}

fn accounts(cx: &mut Cx) -> Stack {
    Stack::new(screens::build(ScreenId::S10l, cx))
}

fn state_of(cx: &Cx, opt: Opt) -> String {
    Options::sub_of(cx, opt).expect("a second line")
}

#[test]
fn s10l_has_two_optional_rows_with_state() {
    let mut w = world();
    let s = Options::new(Section::Accounts);
    use archr_player::nav::Screen;
    assert_eq!(s.id(), ScreenId::S10l);
    assert_eq!(s.rows(), &[Opt::KeyNews, Opt::KeyScores]);
    assert_eq!(
        w.cx.t(Options::label(Opt::KeyNews)),
        "Notícias (NewsData, opcional)"
    );
    assert_eq!(
        w.cx.t(Options::label(Opt::KeyScores)),
        "Placar (API-Football, opcional)"
    );
    assert_eq!(state_of(&w.cx, Opt::KeyNews), "Não configurada");
    assert_eq!(state_of(&w.cx, Opt::KeyScores), "Não configurada");
    w.cx.keys
        .set(Service::ApiFootball, Some(Secret::new(SCORES.into())));
    assert_eq!(state_of(&w.cx, Opt::KeyNews), "Não configurada");
    assert_eq!(state_of(&w.cx, Opt::KeyScores), "Configurada");
    // Reached from Geral's "Contas e chaves", after "Clima e localização".
    let general = Options::new(Section::General);
    let rows = general.rows();
    let at = |o: Opt| rows.iter().position(|r| *r == o).unwrap();
    assert_eq!(at(Opt::Accounts), at(Opt::WeatherSettings) + 1);
}

#[test]
fn unconfigured_row_a_opens_the_page_of_that_service() {
    let mut w = world();
    let mut st = accounts(&mut w.cx);
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert_eq!(
        w.page.lock().unwrap().started,
        vec![Form::Service(Service::NewsData)]
    );
    assert!(press(&mut st, &mut w.cx, Button::B));
    assert_eq!(st.top_id(), ScreenId::S10l);
    assert!(press(&mut st, &mut w.cx, Button::Down));
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert_eq!(
        w.page.lock().unwrap().started.last(),
        Some(&Form::Service(Service::ApiFootball))
    );
}

#[test]
fn configured_row_a_offers_trocar_and_apagar() {
    let mut w = world();
    w.cx.keys
        .set(Service::NewsData, Some(Secret::new(NEWS.into())));
    w.cx.keys.save(&w.cx.at(KEYS_PATH)).unwrap();
    // Y is Voltar on S10l, so the way to delete a key is this dialog.
    let mut s = Options::new(Section::Accounts);
    use archr_player::nav::{Nav, Screen};
    assert!(s.key_ask().is_none());
    assert!(matches!(s.input(Button::A, &mut w.cx), Nav::Stay));
    // Trocar has the focus (the safe one); B closes without touching it.
    assert_eq!(s.key_ask(), Some((Service::NewsData, false)));
    assert!(matches!(s.input(Button::B, &mut w.cx), Nav::Stay));
    assert!(s.key_ask().is_none());
    assert!(w.cx.keys.get(Service::NewsData).is_some());
    // Trocar opens the page.
    s.input(Button::A, &mut w.cx);
    assert!(matches!(
        s.input(Button::A, &mut w.cx),
        Nav::Push(ScreenId::S10m)
    ));
    assert_eq!(w.cx.pending, Some(Open::Service(Service::NewsData)));
    w.cx.pending = None;
    // Apagar deletes the key and the file; the row reads Não configurada.
    s.input(Button::A, &mut w.cx);
    s.input(Button::Right, &mut w.cx);
    assert_eq!(s.key_ask(), Some((Service::NewsData, true)));
    assert!(matches!(s.input(Button::A, &mut w.cx), Nav::Stay));
    assert!(s.key_ask().is_none());
    assert!(w.cx.keys.get(Service::NewsData).is_none());
    assert!(!w.cx.at(KEYS_PATH).exists());
    assert_eq!(state_of(&w.cx, Opt::KeyNews), "Não configurada");
    assert_eq!(
        w.cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Chave apagada")
    );
}

#[test]
fn s10m_a_new_pin_y_keyboard_b_back() {
    let mut w = world();
    let mut st = accounts(&mut w.cx);
    assert!(press(&mut st, &mut w.cx, Button::Down));
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert_eq!(
        w.page.lock().unwrap().started,
        vec![Form::Service(Service::ApiFootball)]
    );
    // A draws a new PIN (the page keeps running).
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(w.page.lock().unwrap().new_pins, 1);
    // Y opens the keyboard (the page is closed); B goes back to the page.
    assert!(press(&mut st, &mut w.cx, Button::Y));
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert!(
        press(&mut st, &mut w.cx, Button::A),
        "a key of the keyboard"
    );
    assert!(press(&mut st, &mut w.cx, Button::B));
    assert_eq!(w.page.lock().unwrap().started.len(), 2, "the page again");
    // B on the page leaves.
    assert!(press(&mut st, &mut w.cx, Button::B));
    assert_eq!(st.top_id(), ScreenId::S10l);
}

#[test]
fn a_key_from_the_phone_is_saved_and_the_row_reads_configurada() {
    let mut w = world();
    let mut st = accounts(&mut w.cx);
    assert!(press(&mut st, &mut w.cx, Button::Down));
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(st.top_id(), ScreenId::S10m);
    w.page.lock().unwrap().queue.push(Received::ServiceKey(
        Service::ApiFootball,
        Secret::new(SCORES.into()),
    ));
    poll(&mut st, &mut w.cx);
    assert_eq!(st.top_id(), ScreenId::S10l, "back on Contas e chaves");
    assert_eq!(
        w.cx.toast.as_ref().map(|t| t.text.as_str()),
        Some("Chave salva")
    );
    assert_eq!(
        w.cx.keys.get(Service::ApiFootball).unwrap().expose(),
        SCORES
    );
    let path = w.cx.at(KEYS_PATH);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        Keys::load(&path)
            .get(Service::ApiFootball)
            .unwrap()
            .expose(),
        SCORES
    );
    assert_eq!(state_of(&w.cx, Opt::KeyScores), "Configurada");
}

#[test]
fn a_typed_key_is_checked_and_saved() {
    let mut w = world();
    w.cx.pending = Some(Open::Service(Service::NewsData));
    let mut st = Stack::new(screens::build(ScreenId::S10m, &mut w.cx));
    press(&mut st, &mut w.cx, Button::Y);
    // Nothing typed: START saves nothing.
    press(&mut st, &mut w.cx, Button::Start);
    assert!(w.cx.keys.get(Service::NewsData).is_none());
    // A short word is not a key: said, kept on the keyboard.
    for _ in 0..3 {
        press(&mut st, &mut w.cx, Button::A);
    }
    press(&mut st, &mut w.cx, Button::Start);
    assert!(w.cx.keys.get(Service::NewsData).is_none());
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert!(w.cx.toast.is_some());
}

// ------------------------------------------------------------ captures

/// SDL starts on one thread at a time.
static SDL: Mutex<()> = Mutex::new(());

/// The text boxes of a screen drawn off-screen.
fn boxes_of(id: ScreenId, w: u32, h: u32) -> Vec<archr_player::app::TextBox> {
    let _one = SDL.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::env::temp_dir().join(format!("archr-keys-{}-{w}x{h}.png", id.code()));
    let job = Job {
        id,
        w,
        h,
        out: out.clone(),
        fixture: Fixture::Mockups,
    };
    let boxes = capture_all(&[job]).unwrap().remove(0);
    let _ = std::fs::remove_file(out);
    boxes
}

#[test]
fn s10m_back_pill_is_one_line_at_640x480() {
    // The mock-up's render wraps "Contas e chaves" in two lines at 640x480;
    // the app draws it as every back pill: one line that fits its pill.
    let boxes = boxes_of(ScreenId::S10m, 640, 480);
    let pill: Vec<_> = boxes
        .iter()
        .filter(|b| b.text.starts_with("Contas"))
        .collect();
    assert_eq!(pill.len(), 1, "{pill:?}");
    let b = pill[0];
    assert!(!b.text.contains('\n'), "{:?}", b.text);
    assert!(
        b.width <= b.rect.width(),
        "text {} px in a {} px box",
        b.width,
        b.rect.width()
    );
    assert!(
        b.rect.height() <= u32::from(b.size) * 2,
        "one line: {:?}",
        b.rect
    );
    // The title sits at the right of the pill, short of the status capsule.
    let title = boxes.iter().find(|b| b.text.starts_with("Placar")).unwrap();
    assert!(title.rect.x() >= b.rect.right(), "{title:?} over the pill");
    let status = boxes.iter().find(|b| b.text == "14:32").unwrap();
    assert!(
        title.rect.right() <= status.rect.x(),
        "{title:?} runs into the status"
    );
}

#[test]
fn s10m_pill_is_shortened_where_the_full_one_would_run_into_the_title() {
    // The mock-up wraps "Contas e chaves" in two lines; on one line it
    // would push the title into the status capsule at the three sizes
    // (pt_BR), so the pill reads "Contas" and the title stays whole.
    for (w, h) in [(640, 480), (720, 720), (1024, 768)] {
        let boxes = boxes_of(ScreenId::S10m, w, h);
        assert!(boxes.iter().any(|b| b.text == "Contas"), "{w}x{h}");
        assert!(
            boxes
                .iter()
                .any(|b| b.text == "Placar (API-Football, opcional)"),
            "{w}x{h}"
        );
    }
}

#[test]
fn s10m_b_leaves_without_a_network() {
    // No LAN: the page cannot start, S10m opens on the keyboard, and B
    // goes back (it used to retry the page and stay on the keyboard).
    let mut w = world();
    w.cx.spotify = Env::offline();
    let mut st = accounts(&mut w.cx);
    assert!(press(&mut st, &mut w.cx, Button::A));
    assert_eq!(st.top_id(), ScreenId::S10m);
    assert!(press(&mut st, &mut w.cx, Button::B));
    assert_eq!(st.top_id(), ScreenId::S10l);
}
