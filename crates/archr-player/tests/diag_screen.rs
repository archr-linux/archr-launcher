//! S20, Diagnóstico's screen (plan 5, Task 14): driven with buttons over a
//! fake system and a fake sound output, in a temp root. Options › Geral's
//! "Diagnóstico do sistema" and "Backup e restauração" both open it.
use archr_player::app::Cx;
use archr_player::backup::BACKUP_DIR;
use archr_player::clicks::ClickOut;
use archr_player::diag::{Env, MiniState, Status};
use archr_player::nav::{Button, ScreenId, Stack};
use archr_player::screens::diag::{Act, DiagScreen, CONFIG_DIR};
use archr_player::screens::options::{Opt, Options, Section};
use archr_player::screens::{self, REGISTERED};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Log {
    played: Vec<(PathBuf, u8)>,
    quiet: u32,
}

#[derive(Clone, Default)]
struct Out(Arc<Mutex<Log>>);

impl ClickOut for Out {
    fn play(&mut self, file: &Path, volume: u8) {
        self.0
            .lock()
            .unwrap()
            .played
            .push((file.to_owned(), volume));
    }
    fn quiet(&mut self) {
        self.0.lock().unwrap().quiet += 1;
    }
}

fn mock_status() -> Status {
    Status {
        mini: MiniState::Active,
        audio: Some("PipeWire".into()),
        wifi: Some(("Casa".into(), [192, 168, 3, 14].into())),
        battery: Some((87, Some(3.98))),
        cpu: Some((1296, Some(52.))),
        brightness: Some(80),
        free: Some(((21.4 * f64::from(1u32 << 30)) as u64, 58 << 30)),
    }
}

struct World {
    cx: Cx,
    out: Out,
    reads: Arc<AtomicU32>,
    _dir: tempfile::TempDir,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = Cx::fixture(640, 480);
    cx.root = Some(dir.path().to_path_buf());
    let out = Out::default();
    let reads = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&reads);
    cx.diag = Env {
        source: Arc::new(move |_, _| {
            counter.fetch_add(1, Ordering::SeqCst);
            mock_status()
        }),
        out: Arc::new(Mutex::new(out.clone())),
        volume: 37,
    };
    World {
        cx,
        out,
        reads,
        _dir: dir,
    }
}

fn press(st: &mut DiagScreen, cx: &mut Cx, b: Button) {
    use archr_player::nav::Screen;
    st.input(b, cx);
}

/// Polls until `done` or two seconds pass.
fn wait(s: &mut DiagScreen, cx: &mut Cx, done: impl Fn(&DiagScreen, &Cx) -> bool) {
    use archr_player::nav::Screen;
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        s.poll(cx);
        if done(s, cx) || Instant::now() > end {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn settled(s: &mut DiagScreen, cx: &mut Cx) {
    wait(s, cx, |s, _| !s.busy());
}

fn toast(cx: &Cx) -> String {
    cx.toast
        .as_ref()
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

#[test]
fn s20_is_registered_with_its_mockup_name() {
    assert!(REGISTERED.contains(&ScreenId::S20));
    assert_eq!(ScreenId::S20.code(), "s20");
    assert_eq!(ScreenId::S20.slug(), "s20-diagnostico");
    assert_eq!(ScreenId::parse("s20"), Some(ScreenId::S20));
}

#[test]
fn both_options_rows_open_s20() {
    for row in [Opt::Diagnostics, Opt::Backup] {
        let mut w = world();
        let rows = Options::new(Section::General).rows().to_vec();
        let at = rows.iter().position(|r| *r == row).unwrap();
        let mut st = Stack::new(screens::build(ScreenId::S10a, &mut w.cx));
        for _ in 0..at {
            st.input(Button::Down, &mut w.cx, &mut |id, cx: &mut Cx| {
                screens::build(id, cx)
            });
        }
        st.input(Button::A, &mut w.cx, &mut |id, cx: &mut Cx| {
            screens::build(id, cx)
        });
        assert_eq!(st.top_id(), ScreenId::S20, "{row:?}");
    }
}

#[test]
fn rows_are_the_mockups_and_dashes_before_the_reading() {
    let mut w = world();
    let mut s = DiagScreen::new(&mut w.cx);
    // Before the worker answers: nothing invented.
    let before = s.rows(&w.cx);
    assert!(before.iter().all(|(_, v)| v == "—"), "{before:?}");
    settled(&mut s, &mut w.cx);
    let rows = s.rows(&w.cx);
    let want = [
        ("Mini-Player", "Ativo"),
        ("Áudio", "PipeWire"),
        ("Wi-Fi", "Casa · 192.168.3.14"),
        ("Bateria", "87% · 3,98 V"),
        ("CPU", "1296 MHz · 52 °C"),
        ("Brilho", "80%"),
        ("Espaço livre", "21,4 de 58 GB"),
    ];
    let got: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(got, want);
}

#[test]
fn unreadable_values_show_a_dash() {
    let mut w = world();
    w.cx.diag.source = Arc::new(|_, _| Status {
        mini: MiniState::SwitchOff,
        audio: None,
        wifi: None,
        battery: Some((40, None)),
        cpu: Some((600, None)),
        brightness: None,
        free: Some((0, 0)),
    });
    let mut s = DiagScreen::new(&mut w.cx);
    settled(&mut s, &mut w.cx);
    let v: Vec<String> = s.rows(&w.cx).into_iter().map(|(_, v)| v).collect();
    assert_eq!(
        v,
        ["Desligado nas Opções", "—", "—", "40%", "600 MHz", "—", "—"]
    );
}

#[test]
fn refresh_reads_again_off_the_render_thread() {
    let mut w = world();
    let mut s = DiagScreen::new(&mut w.cx);
    settled(&mut s, &mut w.cx);
    assert_eq!(w.reads.load(Ordering::SeqCst), 1);
    press(&mut s, &mut w.cx, Button::Down);
    assert_eq!(s.act(), Act::Refresh);
    press(&mut s, &mut w.cx, Button::A);
    settled(&mut s, &mut w.cx);
    assert_eq!(w.reads.load(Ordering::SeqCst), 2);
}

#[test]
fn focus_walks_the_four_actions() {
    let mut w = world();
    let mut s = DiagScreen::new(&mut w.cx);
    assert_eq!(s.act(), Act::Tone);
    for want in [Act::Refresh, Act::Backup, Act::Restore, Act::Tone] {
        press(&mut s, &mut w.cx, Button::Down);
        assert_eq!(s.act(), want);
    }
    press(&mut s, &mut w.cx, Button::Up);
    assert_eq!(s.act(), Act::Restore);
    // Two by two on the square screen.
    let mut sq = world();
    sq.cx.m = archr_player::layout::metrics(720, 720);
    let mut s = DiagScreen::new(&mut sq.cx);
    press(&mut s, &mut sq.cx, Button::Right);
    assert_eq!(s.act(), Act::Refresh);
    press(&mut s, &mut sq.cx, Button::Down);
    assert_eq!(s.act(), Act::Restore);
    press(&mut s, &mut sq.cx, Button::Left);
    assert_eq!(s.act(), Act::Backup);
}

#[test]
fn sound_test_plays_at_the_system_volume_and_stops() {
    let mut w = world();
    let mut s = DiagScreen::new(&mut w.cx);
    press(&mut s, &mut w.cx, Button::A);
    assert!(s.sounding());
    let log = Arc::clone(&w.out.0);
    wait(&mut s, &mut w.cx, |_, _| {
        !log.lock().unwrap().played.is_empty()
    });
    let (file, volume) = log.lock().unwrap().played[0].clone();
    assert_eq!(volume, 37, "the system's volume, not a fixed one");
    assert!(file.starts_with(w.cx.runtime_dir()));
    // The file is the one-second stereo tone.
    let wav = fs::read(&file).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(wav.len(), 44 + 2 * 2 * 44_100);
    // Pressed again while it sounds: it stops, nothing new plays.
    press(&mut s, &mut w.cx, Button::A);
    assert!(!s.sounding());
    assert_eq!(log.lock().unwrap().quiet, 1);
    assert_eq!(log.lock().unwrap().played.len(), 1);
    // B leaves and silences.
    press(&mut s, &mut w.cx, Button::A);
    wait(&mut s, &mut w.cx, |_, _| {
        log.lock().unwrap().played.len() == 2
    });
    let nav = {
        use archr_player::nav::Screen;
        s.input(Button::B, &mut w.cx)
    };
    assert!(matches!(nav, archr_player::nav::Nav::Pop));
    assert_eq!(log.lock().unwrap().quiet, 2);
}

fn profile(w: &World) {
    let cfg = w.cx.at(CONFIG_DIR);
    fs::create_dir_all(&cfg).unwrap();
    fs::write(cfg.join("settings.json"), r#"{"eq": "rock"}"#).unwrap();
    fs::write(
        cfg.join("preferences.json"),
        r#"{"key_sounds": false, "mini_player": false}"#,
    )
    .unwrap();
    fs::write(cfg.join("keys.json"), r#"{"newsdata": "K"}"#).unwrap();
}

#[test]
fn create_backup_toasts_the_file_name() {
    let mut w = world();
    profile(&w);
    let mut s = DiagScreen::new(&mut w.cx);
    for _ in 0..2 {
        press(&mut s, &mut w.cx, Button::Down);
    }
    assert_eq!(s.act(), Act::Backup);
    press(&mut s, &mut w.cx, Button::A);
    wait(&mut s, &mut w.cx, |_, cx| cx.toast.is_some());
    let made = archr_player::backup::latest(&w.cx.at(BACKUP_DIR)).unwrap();
    let name = made.file_name().unwrap().to_str().unwrap();
    assert_eq!(toast(&w.cx), format!("Backup criado: {name}"));
    assert!(name.starts_with("archer-player-") && name.ends_with(".zip"));
}

#[test]
fn restore_asks_then_reloads_in_place_and_keeps_the_secrets() {
    let mut w = world();
    profile(&w);
    let mut s = DiagScreen::new(&mut w.cx);
    for _ in 0..3 {
        press(&mut s, &mut w.cx, Button::Down);
    }
    assert_eq!(s.act(), Act::Restore);
    // No backup yet.
    press(&mut s, &mut w.cx, Button::A);
    assert!(!s.confirming());
    assert_eq!(toast(&w.cx), "Nenhum backup encontrado");
    // Make one from the profile above, then change the live state.
    let made = archr_player::backup::create(
        &w.cx.at(CONFIG_DIR),
        &w.cx.at("/storage/roms"),
        &w.cx.at(BACKUP_DIR),
        std::time::SystemTime::now(),
    )
    .unwrap();
    let cfg = w.cx.at(CONFIG_DIR);
    fs::write(cfg.join("settings.json"), r#"{"eq": "pop"}"#).unwrap();
    fs::write(cfg.join("keys.json"), r#"{"newsdata": "MINE"}"#).unwrap();
    w.cx.prefs.key_sounds = true;
    w.cx.prefs.adult.pin_failures = 2;
    w.cx.save_prefs();
    press(&mut s, &mut w.cx, Button::A);
    assert!(s.confirming(), "asks before touching anything");
    // B cancels: nothing changed.
    press(&mut s, &mut w.cx, Button::B);
    assert!(!s.confirming());
    assert_eq!(
        fs::read_to_string(cfg.join("settings.json")).unwrap(),
        r#"{"eq": "pop"}"#
    );
    // A, then A on "Restaurar" (the action has the focus).
    press(&mut s, &mut w.cx, Button::A);
    press(&mut s, &mut w.cx, Button::A);
    settled(&mut s, &mut w.cx);
    assert!(
        toast(&w.cx).starts_with("Backup restaurado"),
        "{}",
        toast(&w.cx)
    );
    assert!(made.exists());
    assert!(!w.cx.prefs.key_sounds, "preferences read again");
    assert_eq!(
        w.cx.prefs.adult.pin_failures, 2,
        "the 18+ block stays the console's"
    );
    assert_eq!(w.cx.settings.eq, "rock", "settings read again");
    assert_eq!(
        fs::read_to_string(cfg.join("keys.json")).unwrap(),
        r#"{"newsdata": "MINE"}"#,
        "the keys are not the backup's to touch"
    );
}

#[test]
fn a_foreign_archive_is_refused_with_a_message() {
    let mut w = world();
    let dir = w.cx.at(BACKUP_DIR);
    fs::create_dir_all(&dir).unwrap();
    let z = dir.join("archer-player-20261216-120000.zip");
    {
        use std::io::Write;
        let mut zw = zip::ZipWriter::new(fs::File::create(&z).unwrap());
        zw.start_file(
            "../../etc/cron.d/x",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zw.write_all(b"x").unwrap();
        zw.finish().unwrap();
    }
    let mut s = DiagScreen::new(&mut w.cx);
    for _ in 0..3 {
        press(&mut s, &mut w.cx, Button::Down);
    }
    press(&mut s, &mut w.cx, Button::A);
    press(&mut s, &mut w.cx, Button::A);
    settled(&mut s, &mut w.cx);
    assert_eq!(
        toast(&w.cx),
        "Este arquivo não é um backup do Archer Player"
    );
    assert!(!w.cx.at("/etc").exists());
}

#[test]
fn restore_dialog_names_the_date_of_the_file() {
    let mut w = world();
    let dir = w.cx.at(BACKUP_DIR);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("archer-player-20261216-143200.zip"), b"x").unwrap();
    let mut s = DiagScreen::new(&mut w.cx);
    for _ in 0..3 {
        press(&mut s, &mut w.cx, Button::Down);
    }
    press(&mut s, &mut w.cx, Button::A);
    assert!(s.confirming());
    assert_eq!(
        s.confirm_title(&w.cx).unwrap(),
        "Restaurar o backup de 16/12/2026?"
    );
}
