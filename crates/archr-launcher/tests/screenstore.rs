//! Boot screens against canned GitHub answers and files made here: no test
//! ever reaches the network.
use archr_launcher::{
    modules::store::HOSTS,
    paths::Paths,
    screenstore::{in_use, Shop},
};
use archr_scraper::{trusted_on, Http, NetError, Response};
use archr_ui::settings::store::{Action, Card, Detail, Reply, Tab, SYSTEM_SCREEN};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Clone, Default)]
struct Fake {
    answers: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    offline: Arc<Mutex<bool>>,
}
impl Http for Fake {
    fn get(&self, url: &str, limit: u64, cancel: &AtomicBool) -> Result<Response, NetError> {
        assert!(trusted_on(url, HOSTS), "left GitHub: {url}");
        if cancel.load(Ordering::Relaxed) {
            return Err(NetError::Cancelled);
        }
        if *self.offline.lock().unwrap() {
            return Err(NetError::Failed);
        }
        let body = self.answers.lock().unwrap().get(url).cloned();
        if body.as_ref().is_some_and(|b| b.len() as u64 > limit) {
            return Err(NetError::Failed);
        }
        Ok(Response {
            status: if body.is_some() { 200 } else { 404 },
            body: body.unwrap_or_default(),
        })
    }
}
const ABOUT: &str = "name = { en = \"Cartridge\", pt_BR = \"Cartucho\" }\nauthor = \"kaio\"\nversion = \"1.0\"\nlicense = \"CC BY 4.0\"\n";

/// An animation of `size`: a second of intro and two frames of loop, all of
/// one colour.
fn anim(size: (u16, u16), colour: u16) -> Vec<u8> {
    let zstd = |data: &[u8]| {
        let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0];
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(&((data.len() as u32) << 3 | 1).to_le_bytes()[..3]);
        out.extend(data);
        out
    };
    let frame = |y: u16| {
        let mut out = 1u32.to_le_bytes().to_vec();
        for v in [y, 0, 2, colour, colour] {
            out.extend(v.to_le_bytes());
        }
        out
    };
    let intro = zstd(&(0..25).flat_map(frame).collect::<Vec<_>>());
    let looped = zstd(&(0..2).flat_map(frame).collect::<Vec<_>>());
    let mut out = b"ARAN\x02\x19".to_vec();
    for v in [size.0, size.1, 25, 2, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend((intro.len() as u32).to_le_bytes());
    out.extend((looped.len() as u32).to_le_bytes());
    out.extend(intro);
    out.extend(looped);
    out
}
struct Console {
    root: tempfile::TempDir,
    fake: Fake,
}
impl Console {
    /// An R36S: 640x480, the system's screen in place.
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let put = |path: &str, body: &[u8]| {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        };
        put("sys/class/graphics/fb0/mode", b"");
        put("sys/class/graphics/fb0/modes", b"U:640x480p-0\n");
        for (name, size) in [("640x480", (640, 480)), ("640", (640, 360))] {
            put(
                &format!("usr/share/archr-splash/archeros-{name}.anim"),
                &anim(size, 1),
            );
        }
        fs::create_dir_all(root.path().join("storage/.config")).unwrap();
        Self {
            root,
            fake: Fake::default(),
        }
    }
    fn at(&self, path: &str) -> std::path::PathBuf {
        self.root.path().join(path)
    }
    fn paths(&self) -> Paths {
        Paths::new(Some(self.root.path().to_owned()))
    }
    fn shop(&self) -> Shop {
        Shop::new(Box::new(self.fake.clone()), &self.paths())
    }
    /// `publish`, with the saved answer an hour old by now.
    fn release(&self, tag: &str, files: &[(&str, Vec<u8>)], lie: &str) {
        self.publish(tag, files, lie);
        let _ = fs::remove_file(
            self.at("storage/.cache/archr-launcher/screens/kaio-dev-cartucho/release.json"),
        );
    }
    /// Publishes kaio-dev/cartucho `tag` with `files`; `lie` is the one
    /// whose digest is not its own.
    fn publish(&self, tag: &str, files: &[(&str, Vec<u8>)], lie: &str) {
        let mut answers = self.fake.answers.lock().unwrap();
        let assets: Vec<_> = files
            .iter()
            .map(|(name, body)| {
                let url = format!(
                    "https://github.com/kaio-dev/cartucho/releases/download/{tag}/{name}"
                );
                answers.insert(url, body.clone());
                let digest: String = Sha256::digest(if *name == lie { b"other" } else { &body[..] })
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                serde_json::json!({"name": name, "size": body.len(), "digest": format!("sha256:{digest}")})
            })
            .collect();
        let release = serde_json::json!({"tag_name": tag, "published_at": "2027-01-01T10:00:00Z", "assets": assets});
        answers.insert(
            "https://api.github.com/repos/kaio-dev/cartucho/releases/latest".into(),
            serde_json::to_vec(&release).unwrap(),
        );
    }
    fn chosen(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.at("storage/.config/boot-screen").join(name)).ok()
    }
    fn active(&self) -> (String, String) {
        let Reply::Active(folder, name) = in_use(&self.paths()) else {
            panic!()
        };
        (folder, name.get("pt_BR").unwrap_or("").to_owned())
    }
}
fn files(colour: u16) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("boot-screen.toml", ABOUT.into()),
        ("640x480.anim", anim((640, 480), colour)),
        ("640x360.anim", anim((640, 360), colour)),
        ("1024x768.anim", anim((1024, 768), colour)),
    ]
}
fn card() -> Card {
    Card {
        owner: "kaio-dev".into(),
        repo: "cartucho".into(),
        stars: 96,
        branch: "main".into(),
        pushed: "2027-01-01".into(),
        ..Card::default()
    }
}
fn install(shop: &Shop, detail: &Detail) -> Result<(), &'static str> {
    shop.install(detail, &mut |_| {})
}
/// The Installed tab as it ends up: listed at once, the files of the card
/// looked into one by one after that.
fn own_cards(shop: &Shop) -> Vec<Card> {
    let mut queue = VecDeque::new();
    let replies = shop.handle(Action::List(Tab::Installed, false), &mut queue, &mut |_| {});
    let Some(Reply::Installed(map, mut cards)) = replies.into_iter().nth(1) else {
        panic!()
    };
    assert!(map.is_empty(), "nothing to remove from here");
    for card in queue {
        let seen = shop.decorate(&card).unwrap();
        let place = cards.iter_mut().find(|c| c.repo == seen.repo).unwrap();
        assert!(place.preview.is_none(), "{} looked into twice", seen.repo);
        *place = seen;
    }
    // Listed again, there is nothing left to look into.
    let mut queue = VecDeque::new();
    shop.handle(Action::List(Tab::Installed, false), &mut queue, &mut |_| {});
    assert!(queue.is_empty());
    cards
}
fn leftovers(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().into_string().unwrap())
        .filter(|n| n.starts_with('.'))
        .collect()
}

#[test]
fn a_screen_from_the_store_is_seen_installed_used_and_put_back() {
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let shop = console.shop();
    assert_eq!(console.active(), (SYSTEM_SCREEN.into(), "ArcherOS".into()));
    let detail = shop.detail(&card()).unwrap();
    assert_eq!(detail.card.title("pt_BR"), "Cartucho");
    assert_eq!(detail.tenths, (10, 1));
    assert_eq!(detail.shapes, ["4:3", "16:9"]);
    assert_eq!(detail.size, anim((640, 480), 7).len() as u64);
    assert_eq!(
        (detail.reference.as_str(), detail.date.as_str()),
        ("1.0", "2027-01-01")
    );
    // This panel's file, ready to play, and its pictures.
    let clip = detail.clip.clone().unwrap();
    assert_eq!(fs::read(&clip).unwrap(), anim((640, 480), 7));
    assert_eq!(detail.images.len(), 3);
    assert!(detail.images.iter().all(|p| image::open(p).is_ok()));

    let mut steps = Vec::new();
    shop.install(&detail, &mut |p| steps.push(p.step)).unwrap();
    steps.dedup();
    assert_eq!(steps, [0, 1, 2]);
    let listed = Action::List(Tab::Installed, false);
    let replies = shop.handle(listed, &mut VecDeque::new(), &mut |_| {});
    let Some(Reply::Installed(map, cards)) = replies.get(1) else {
        panic!()
    };
    assert_eq!(map["kaio-dev-cartucho"], detail.tree);
    let titles: Vec<_> = cards.iter().map(|c| c.title("pt_BR")).collect();
    assert_eq!(titles, ["ArcherOS", "Cartucho"]);
    assert!(cards.iter().all(|c| c.preview.is_some()));
    assert_eq!(
        console.active().0,
        SYSTEM_SCREEN,
        "installing does not choose"
    );

    shop.use_screen("kaio-dev-cartucho").unwrap();
    assert_eq!(
        console.chosen("archeros-640x480.anim"),
        Some(anim((640, 480), 7)),
        "under the name the system's player looks for"
    );
    assert_eq!(
        console.active(),
        ("kaio-dev-cartucho".into(), "Cartucho".into())
    );
    assert_eq!(shop.remove("kaio-dev-cartucho"), Err("screens.active"));
    // Without a network it still opens.
    *console.fake.offline.lock().unwrap() = true;
    let _ = fs::remove_dir_all(console.at("storage/.cache/archr-launcher/screens"));
    assert_eq!(shop.detail(&card()).unwrap().tree, detail.tree);

    shop.use_screen(SYSTEM_SCREEN).unwrap();
    assert!(!console.at("storage/.config/boot-screen").exists());
    assert_eq!(console.active().0, SYSTEM_SCREEN);
    shop.remove("kaio-dev-cartucho").unwrap();
    assert!(!console
        .at("storage/.config/archr-launcher/boot-screens/kaio-dev-cartucho")
        .exists());
    for dir in [
        "storage/.config",
        "storage/.config/archr-launcher/boot-screens",
    ] {
        assert_eq!(leftovers(&console.at(dir)), [""; 0]);
    }
}
/// Y on the list asks about every screen in it again: a version out since
/// the last look shows at once, not when the hour ends.
#[test]
fn refreshing_the_list_sees_a_new_version_at_once() {
    let console = Console::new();
    console.fake.answers.lock().unwrap().insert(
        "https://api.github.com/search/repositories?q=topic:archr-boot-screen+archived:false&sort=updated&order=desc&per_page=30".into(),
        br#"{"items":[{"name":"cartucho","owner":{"login":"kaio-dev"},"stargazers_count":1,"default_branch":"main","pushed_at":"2027-01-01T10:00:00Z"}]}"#.to_vec(),
    );
    let shop = console.shop();
    let version = || shop.detail(&card()).unwrap().reference;
    console.publish("1.0", &files(7), "");
    shop.list(Tab::Recent, false);
    assert_eq!(version(), "1.0");
    console.publish("1.1", &files(9), "");
    shop.list(Tab::Recent, false);
    assert_eq!(version(), "1.0", "within the hour nothing is asked");
    *console.fake.offline.lock().unwrap() = true;
    shop.list(Tab::Recent, true);
    *console.fake.offline.lock().unwrap() = false;
    assert_eq!(version(), "1.0", "GitHub did not answer: nothing changes");
    shop.list(Tab::Recent, true);
    assert_eq!(version(), "1.1");
}
#[test]
fn an_update_of_the_one_in_use_shows_at_the_next_start() {
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let shop = console.shop();
    install(&shop, &shop.detail(&card()).unwrap()).unwrap();
    shop.use_screen("kaio-dev-cartucho").unwrap();
    console.release("1.1", &files(9), "");
    let newer = shop.detail(&card()).unwrap();
    install(&shop, &newer).unwrap();
    assert_eq!(
        console.chosen("archeros-640x480.anim"),
        Some(anim((640, 480), 9))
    );
}
#[test]
fn what_is_not_the_release_s_file_or_does_not_play_is_refused() {
    let console = Console::new();
    let shop = console.shop();
    assert_eq!(
        shop.detail(&card()).unwrap_err(),
        "screens.invalid",
        "nothing released"
    );
    console.release("1.0", &files(7), "640x480.anim");
    assert_eq!(shop.detail(&card()).unwrap_err(), "screens.download_failed");
    let mut cut = files(7);
    let length = cut[1].1.len();
    cut[1].1.truncate(length - 3);
    console.release("1.1", &cut, "");
    assert_eq!(shop.detail(&card()).unwrap_err(), "screens.invalid");
    // Another size under this one's name.
    let mut other = files(7);
    other[1].1 = anim((480, 360), 7);
    console.release("1.2", &other, "");
    assert_eq!(shop.detail(&card()).unwrap_err(), "screens.invalid");
    // Only for panels this one is not.
    let big = files(7).into_iter().filter(|(n, _)| !n.starts_with("640"));
    console.release("1.3", &big.collect::<Vec<_>>(), "");
    assert_eq!(shop.detail(&card()).unwrap_err(), "screens.no_size");
    assert!(!console
        .at("storage/.config/archr-launcher/boot-screens")
        .exists());
}
#[test]
fn a_file_on_the_games_card_is_listed_used_and_kept_without_the_card() {
    let console = Console::new();
    let own = console.at("storage/roms/bootscreens");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("minha-tela.anim"), anim((640, 480), 5)).unwrap();
    fs::write(own.join("leia-me.txt"), "x").unwrap();
    fs::write(own.join("quebrada.anim"), "x").unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(own.join("cartucho-1.0.zip")).unwrap());
    for (name, body) in files(6) {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(format!("cartucho/{name}"), options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
    let shop = console.shop();
    let cards = own_cards(&shop);
    let shown: Vec<_> = cards
        .iter()
        .map(|c| (c.title("pt_BR"), c.preview.is_some()))
        .collect();
    assert_eq!(
        shown,
        [
            ("ArcherOS", true),
            ("Cartucho", true),
            ("Minha tela", true),
            ("Quebrada", false)
        ]
    );
    assert_eq!(shop.detail(&cards[3]).unwrap_err(), "screens.invalid");
    let zipped = shop.detail(&cards[1]).unwrap();
    assert_eq!((zipped.author.as_str(), zipped.shapes.len()), ("kaio", 2));
    assert!(zipped.clip.unwrap().is_file());

    shop.use_screen(&cards[2].folder()).unwrap();
    fs::remove_dir_all(&own).unwrap();
    assert_eq!(
        console.active(),
        ("-minha-tela.anim".into(), "Minha tela".into())
    );
    assert_eq!(
        console.chosen("archeros-640x480.anim"),
        Some(anim((640, 480), 5))
    );
    assert_eq!(
        shop.use_screen("-minha-tela.anim"),
        Err("screens.card_gone")
    );
    assert_eq!(shop.use_screen("-../x.anim"), Err("screens.invalid"));
    assert_eq!(
        console.active().0,
        "-minha-tela.anim",
        "a refusal changes nothing"
    );
}
#[test]
fn the_lane_answers_a_choice_with_what_is_in_use() {
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let (shop, mut queue) = (console.shop(), VecDeque::new());
    let mut ask = |action| shop.handle(action, &mut queue, &mut |_| {});
    let detail = Box::new(shop.detail(&card()).unwrap());
    assert!(matches!(
        ask(Action::Install(detail))[..],
        [
            Reply::Installed(..),
            Reply::Done(Ok("screens.installed_ok"))
        ]
    ));
    let replies = ask(Action::Use("kaio-dev-cartucho".into()));
    assert!(matches!(&replies[..],
        [Reply::Active(folder, _), Reply::Done(Ok("screens.used"))] if folder == "kaio-dev-cartucho"));
    let replies = ask(Action::Remove("kaio-dev-cartucho".into()));
    assert!(matches!(replies[1], Reply::Done(Err("screens.active"))));
    assert!(matches!(
        ask(Action::List(Tab::Installed, false))[..],
        [Reply::Active(..), Reply::Installed(..)]
    ));
    // The store's card takes its name and picture from the release.
    let named = shop.decorate(&card()).unwrap();
    assert_eq!(named.title("en"), "Cartridge");
}

#[test]
fn b_stops_an_install_at_any_step_and_only_that_install() {
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let (shop, mut queue) = (console.shop(), VecDeque::new());
    let detail = shop.detail(&card()).unwrap();
    let library = console.at("storage/.config/archr-launcher/boot-screens");
    for when in 0..3 {
        // `when` 2: pressed while the install waited for its turn.
        if when == 2 {
            shop.github.cancel.store(true, Ordering::Relaxed);
        }
        let replies = shop.handle(
            Action::Install(Box::new(detail.clone())),
            &mut queue,
            &mut |reply| {
                if matches!(reply, Reply::Progress(p) if p.step == when) {
                    shop.github.cancel.store(true, Ordering::Relaxed);
                }
            },
        );
        assert!(
            matches!(replies[1], Reply::Done(Err("store.cancelled"))),
            "step {when}: {replies:?}"
        );
        assert!(!library.join("kaio-dev-cartucho").exists(), "step {when}");
        assert_eq!(leftovers(&library), [""; 0]);
        // A press that came too late for the install.
        shop.github.cancel.store(true, Ordering::Relaxed);
        let _ = fs::remove_dir_all(console.at("storage/.cache/archr-launcher/screens"));
        let replies = shop.handle(Action::Open(Box::new(card())), &mut queue, &mut |_| {});
        assert!(matches!(replies[0], Reply::Detail(_, Ok(_))), "{replies:?}");
        shop.github.cancel.store(true, Ordering::Relaxed);
        let _ = fs::remove_dir_all(console.at("storage/.cache/archr-launcher/screens"));
        assert!(shop.decorate(&card()).is_some());
    }
}
#[test]
fn a_folder_left_half_written_by_a_power_cut_is_replaced() {
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let library = console.at("storage/.config/archr-launcher/boot-screens");
    for name in ["kaio-dev-cartucho", ".screen-old-abc", ".screen-abc"] {
        fs::create_dir_all(library.join(name)).unwrap();
        fs::write(library.join(name).join("manifest.toml"), "").unwrap();
    }
    let config = console.at("storage/.config");
    fs::create_dir_all(config.join(".boot-screen-abc")).unwrap();
    let shop = console.shop();
    install(&shop, &shop.detail(&card()).unwrap()).unwrap();
    shop.use_screen("kaio-dev-cartucho").unwrap();
    assert_eq!(console.active().0, "kaio-dev-cartucho");
    assert_eq!(leftovers(&library), [""; 0]);
    assert_eq!(leftovers(&config), [""; 0]);
}
#[test]
fn a_file_the_boot_player_refuses_is_not_chosen() {
    use std::os::unix::fs::PermissionsExt;
    let console = Console::new();
    console.release("1.0", &files(7), "");
    let player = console.at("usr/bin/archr-splash");
    fs::create_dir_all(player.parent().unwrap()).unwrap();
    let say = |code: u8| {
        let asked = "[ \"$1\" = check ] && [ -s \"$2\" ] || exit 9";
        fs::write(&player, format!("#!/bin/sh\n{asked}\nexit {code}\n")).unwrap();
        fs::set_permissions(&player, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let shop = console.shop();
    install(&shop, &shop.detail(&card()).unwrap()).unwrap();
    say(1);
    assert_eq!(shop.use_screen("kaio-dev-cartucho"), Err("screens.invalid"));
    assert_eq!(console.active().0, SYSTEM_SCREEN);
    say(0);
    shop.use_screen("kaio-dev-cartucho").unwrap();
    assert_eq!(console.active().0, "kaio-dev-cartucho");
}
#[test]
fn a_hostile_zip_is_refused_before_it_costs() {
    let console = Console::new();
    let own = console.at("storage/roms/bootscreens");
    fs::create_dir_all(&own).unwrap();
    let pack = |name: &str, animation: Vec<u8>, extra: usize| {
        let mut zip = zip::ZipWriter::new(fs::File::create(own.join(name)).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("640x480.anim", options).unwrap();
        zip.write_all(&animation).unwrap();
        for n in 0..extra {
            zip.start_file(format!("{n:06}"), options).unwrap();
        }
        zip.finish().unwrap();
    };
    pack("boa.zip", anim((640, 480), 7), 200);
    // Far more entries than a screen has: its index alone would fill memory.
    pack("indice.zip", anim((640, 480), 7), 30_000);
    // Another size under this one's name: the player would skip it.
    pack("troca.zip", anim((1024, 768), 7), 0);
    let shop = console.shop();
    shop.use_screen("-boa.zip").unwrap();
    for bad in ["-indice.zip", "-troca.zip"] {
        assert_eq!(shop.use_screen(bad), Err("screens.invalid"), "{bad}");
    }
    assert_eq!(console.active().0, "-boa.zip");
}
#[test]
fn a_card_pulled_out_while_it_is_read_is_looked_into_again() {
    let console = Console::new();
    let own = console.at("storage/roms/bootscreens");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("a.anim"), anim((640, 480), 5)).unwrap();
    let shop = console.shop();
    let mut queue = VecDeque::new();
    shop.handle(Action::List(Tab::Installed, false), &mut queue, &mut |_| {});
    fs::rename(&own, own.with_extension("out")).unwrap();
    assert!(shop.decorate(&queue[0]).unwrap().preview.is_none());
    fs::rename(own.with_extension("out"), &own).unwrap();
    assert!(own_cards(&shop)[1].preview.is_some());
}
