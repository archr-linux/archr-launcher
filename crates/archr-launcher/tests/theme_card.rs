//! Themes on the games card (roms/themes): listed in the store's Installed
//! tab and installed from there, without the network.
use archr_launcher::{paths::Paths, themestore::Shop};
use archr_scraper::{Http, NetError, Response};
use archr_ui::settings::store::{Action, Card, Detail, Origin, Reply, Tab};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
};

const SHA: &str = "8667cb54ce906b39f1abdd0e51728fca6a06b0cb";
const SHA2: &str = "1111111111111111111111111111111111111111";

/// No network unless an address was given an answer.
#[derive(Clone, Default)]
struct Net(Arc<Mutex<BTreeMap<String, String>>>);
impl Http for Net {
    fn get(&self, url: &str, _: u64, _: &AtomicBool) -> Result<Response, NetError> {
        let answers = self.0.lock().unwrap();
        let body = answers.get(url).ok_or(NetError::Failed)?;
        Ok(Response {
            status: 200,
            body: body.clone().into_bytes(),
        })
    }
}

struct Console {
    root: tempfile::TempDir,
    net: Net,
    queue: VecDeque<Card>,
}
impl Console {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("storage/roms/themes")).unwrap();
        Self {
            root,
            net: Net::default(),
            queue: VecDeque::new(),
        }
    }
    fn paths(&self) -> Paths {
        Paths::new(Some(self.root.path().to_owned()))
    }
    fn shop(&self) -> Shop {
        let paths = self.paths();
        let cache = paths.cache.join("store");
        Shop::new(Box::new(self.net.clone()), cache, self.themes()).with_card(&paths)
    }
    fn themes(&self) -> PathBuf {
        self.paths().at("/storage/.config/archr-launcher/themes")
    }
    fn card(&self) -> PathBuf {
        self.paths().at("/storage/roms/themes")
    }
    /// The Installed tab once every file was looked into.
    fn installed(&mut self) -> (BTreeMap<String, String>, Vec<Card>) {
        let shop = self.shop();
        let list = Action::List(Tab::Installed, false);
        let mut replies = shop.handle(list, "", &mut self.queue);
        while let Some(card) = self.queue.pop_front() {
            replies.extend(shop.fill(&card));
        }
        match replies.pop().unwrap() {
            Reply::Installed(map, cards) => (map, cards),
            other => panic!("{other:?}"),
        }
    }
    fn open(&self, card: &Card) -> Result<Detail, &'static str> {
        let card = Box::new(card.clone());
        match self
            .shop()
            .handle(Action::Open(card), "", &mut VecDeque::new())
            .remove(0)
        {
            Reply::Detail(_, detail) => detail.map(|d| *d),
            other => panic!("{other:?}"),
        }
    }
    fn install(&self, detail: &Detail) -> Result<&'static str, &'static str> {
        let action = Action::Install(Box::new(detail.clone()));
        match self
            .shop()
            .handle(action, "", &mut VecDeque::new())
            .pop()
            .unwrap()
        {
            Reply::Done(done) => done,
            other => panic!("{other:?}"),
        }
    }
}
fn theme(name: &str, version: &str) -> String {
    format!("name = \"{name}\"\nauthor = \"Kaio\"\nversion = \"{version}\"\n")
}
fn png() -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(8, 6, image::Rgba([255, 46, 151, 255]))
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}
/// A theme's .zip as GitHub makes it, under the folder `top`.
fn zip(top: &str, sha: &str, toml: &str) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    out.set_comment(sha);
    let files: [(&str, &[u8]); 4] = [
        ("theme.toml", toml.as_bytes()),
        ("preview.png", &png()),
        ("sounds/move.ogg", b"ogg"),
        ("install.sh", b"rm -rf /"),
    ];
    for (name, body) in files {
        let options = zip::write::SimpleFileOptions::default();
        out.start_file(format!("{top}/{name}"), options).unwrap();
        out.write_all(body).unwrap();
    }
    out.finish().unwrap().into_inner()
}
const TOP: &str = "archr-linux-archr-theme-solo-8667cb5";
const SOLO: &str = "archr-linux-archr-theme-solo";

#[test]
fn a_file_as_downloaded_is_listed_shown_and_installed_as_the_store_s_theme() {
    let mut console = Console::new();
    let name = "archr-linux-archr-theme-solo-v1.0.0-0-g8667cb5.zip";
    let body = zip(TOP, SHA, &theme("Solo", "1.0.0"));
    fs::write(console.card().join(name), &body).unwrap();
    let (map, cards) = console.installed();
    assert!(map.is_empty());
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert_eq!((card.origin, card.repo.as_str()), (Origin::Card, name));
    assert_eq!(
        (card.title("pt_BR"), card.folder().as_str()),
        ("Solo", SOLO)
    );
    assert!(card.preview.as_ref().unwrap().is_file());

    let detail = console.open(card).unwrap();
    assert_eq!(
        (detail.author.as_str(), detail.version.as_str()),
        ("Kaio", "1.0.0")
    );
    assert_eq!((detail.tree.as_str(), detail.images.len()), (SHA, 1));
    assert!(detail.includes.contains(&"store.sounds"));
    assert_eq!(console.install(&detail), Ok("store.installed_ok"));
    let home = console.themes().join(SOLO);
    assert!(home.join("theme.toml").is_file() && home.join("sounds/move.ogg").is_file());
    assert!(!home.join("install.sh").exists());
    assert_eq!(
        fs::read(console.card().join(name)).unwrap(),
        body,
        "the file stays"
    );

    // Listed once, and by its place on GitHub.
    let (map, cards) = console.installed();
    assert_eq!(map[SOLO], SHA);
    assert_eq!(cards.len(), 1);
    let solo = (cards[0].owner.as_str(), cards[0].repo.as_str());
    assert_eq!(
        (cards[0].origin, solo),
        (Origin::Store, ("archr-linux", "archr-theme-solo"))
    );
    let left: Vec<_> = fs::read_dir(console.themes()).unwrap().collect();
    assert_eq!(left.len(), 1, "no leftovers");
}

#[test]
fn a_newer_file_updates_and_an_older_one_is_not_offered() {
    let mut console = Console::new();
    let at = console.card().join("solo.zip");
    fs::write(&at, zip(TOP, SHA, &theme("Solo", "1.0.0"))).unwrap();
    let (_, cards) = console.installed();
    console.install(&console.open(&cards[0]).unwrap()).unwrap();

    fs::remove_file(&at).unwrap();
    let old = zip(
        "archr-linux-archr-theme-solo-1111111",
        SHA2,
        &theme("Solo", "0.9.0"),
    );
    fs::write(console.card().join("old.zip"), old).unwrap();
    assert_eq!(console.installed().1.len(), 1, "older");

    let new = zip(
        "archr-linux-archr-theme-solo-1111111",
        SHA2,
        &theme("Solo", "1.1.0"),
    );
    fs::write(console.card().join("new.zip"), new).unwrap();
    let (map, cards) = console.installed();
    assert_eq!(map[SOLO], SHA);
    let newer: Vec<_> = cards.iter().filter(|c| c.origin == Origin::Card).collect();
    assert_eq!(newer.len(), 1);
    assert_eq!(newer[0].repo, "new.zip");
    let detail = console.open(newer[0]).unwrap();
    assert_eq!(console.install(&detail), Ok("store.installed_ok"));
    let (map, cards) = console.installed();
    assert_eq!((map[SOLO].as_str(), cards.len()), (SHA2, 1));
}

/// "Code > Download ZIP" names only the repository.
#[test]
fn the_plain_download_finds_its_owner_in_the_saved_catalogue() {
    let mut console = Console::new();
    let saved = console.paths().cache.join("store/search-stars.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    fs::write(
        saved,
        r#"{"items":[{"name":"archr-theme-solo","owner":{"login":"archr-linux"},
            "stargazers_count":9,"default_branch":"main","pushed_at":"2026-11-27T10:00:00Z"}]}"#,
    )
    .unwrap();
    let body = zip("archr-theme-solo-main", SHA, &theme("Solo", "1.0.0"));
    fs::write(console.card().join("archr-theme-solo-main (1).zip"), body).unwrap();
    let (_, cards) = console.installed();
    assert_eq!(cards[0].folder(), SOLO);
    console.install(&console.open(&cards[0]).unwrap()).unwrap();
    assert_eq!(console.installed().0[SOLO], SHA);
}

#[test]
fn a_theme_from_nowhere_installs_under_its_own_name_and_can_be_removed() {
    let mut console = Console::new();
    let home = console.card().join("Meu tema é");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("theme.toml"), theme("Meu tema", "1")).unwrap();
    let (_, cards) = console.installed();
    assert_eq!((cards.len(), cards[0].origin), (1, Origin::Card));
    let detail = console.open(&cards[0]).unwrap();
    assert_eq!(console.install(&detail), Ok("store.installed_ok"));
    let (map, cards) = console.installed();
    assert_eq!(cards.len(), 1);
    assert_eq!(
        (cards[0].origin, cards[0].title("en")),
        (Origin::Console, "Meu tema")
    );
    let folder = cards[0].folder();
    assert!(map.contains_key(&folder), "{map:?}");
    assert!(console.themes().join(&folder).join("theme.toml").is_file());
    assert_eq!(console.open(&cards[0]).unwrap().version, "1");
    // GitHub is never asked about it.
    assert!(console.shop().latest(true).1 == false);
    console.shop().remove(&folder).unwrap();
    assert_eq!(
        console.installed().1[0].origin,
        Origin::Card,
        "still on the card"
    );
}

/// The games folder shows the launcher's own themes folder (automount).
#[test]
fn with_the_folder_bound_nothing_is_listed_twice_and_files_install_beside() {
    let mut console = Console::new();
    fs::remove_dir(console.card()).unwrap();
    fs::create_dir_all(console.themes()).unwrap();
    std::os::unix::fs::symlink(console.themes(), console.card()).unwrap();
    let hand = console.themes().join("Neon");
    fs::create_dir_all(&hand).unwrap();
    fs::write(hand.join("theme.toml"), theme("Neon", "1")).unwrap();
    fs::write(
        console.card().join("solo.zip"),
        zip(TOP, SHA, &theme("Solo", "1")),
    )
    .unwrap();
    let (map, cards) = console.installed();
    let said: Vec<_> = cards.iter().map(|c| (c.title("en"), c.origin)).collect();
    assert_eq!(said, [("Neon", Origin::Console), ("Solo", Origin::Card)]);
    assert!(
        map.is_empty(),
        "the store does not remove what it did not install"
    );
    assert!(console.open(&cards[0]).is_ok());
    assert!(console.shop().remove("Neon").is_err());
    console.install(&console.open(&cards[1]).unwrap()).unwrap();
    let (map, cards) = console.installed();
    assert_eq!((map.len(), cards.len()), (1, 2));
    assert!(console.themes().join("solo.zip").is_file());
}

/// A theme's folder copied from another console says where it came from.
#[test]
fn a_folder_copied_from_another_console_keeps_its_origin() {
    let (mut one, mut two) = (Console::new(), Console::new());
    fs::write(
        one.card().join("solo.zip"),
        zip(TOP, SHA, &theme("Solo", "1")),
    )
    .unwrap();
    let (_, cards) = one.installed();
    one.install(&one.open(&cards[0]).unwrap()).unwrap();
    copy(&one.themes().join(SOLO), &two.card().join("qualquer"));
    let (_, cards) = two.installed();
    assert_eq!(cards[0].folder(), SOLO);
    two.install(&two.open(&cards[0]).unwrap()).unwrap();
    assert_eq!(two.installed().0[SOLO], SHA);
}
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        if entry.path().is_dir() {
            copy(&entry.path(), &to.join(entry.file_name()));
        } else {
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn a_damaged_file_says_so_and_a_card_taken_out_keeps_what_was_there() {
    let mut console = Console::new();
    fs::write(console.card().join("bad.zip"), b"PK half").unwrap();
    let (_, cards) = console.installed();
    assert_eq!(cards[0].title("en"), "Bad");
    assert_eq!(console.open(&cards[0]).err(), Some("store.damaged"));
    fs::remove_file(console.card().join("bad.zip")).unwrap();

    let at = console.card().join("solo.zip");
    fs::write(&at, zip(TOP, SHA, &theme("Solo", "1"))).unwrap();
    let (_, cards) = console.installed();
    let detail = console.open(&cards[0]).unwrap();
    fs::remove_file(&at).unwrap();
    assert_eq!(console.install(&detail), Err("screens.card_gone"));
    assert_eq!(console.open(&cards[0]).err(), Some("screens.card_gone"));
    assert!(!console.themes().join(SOLO).exists());
    assert!(console.installed().1.is_empty());
}

#[test]
fn a_folder_made_by_hand_is_never_overwritten() {
    let mut console = Console::new();
    let hand = console.themes().join(SOLO);
    fs::create_dir_all(&hand).unwrap();
    fs::write(hand.join("mine.txt"), "x").unwrap();
    fs::write(
        console.card().join("solo.zip"),
        zip(TOP, SHA, &theme("Solo", "1")),
    )
    .unwrap();
    let (_, cards) = console.installed();
    let detail = console.open(&cards[0]).unwrap();
    assert_eq!(console.install(&detail), Err("store.name_taken"));
    assert!(hand.join("mine.txt").is_file());
}

/// `a-b-c` may be a/b-c or a-b/c: the catalogue settles it when it comes.
#[test]
fn the_catalogue_corrects_whose_theme_it_is() {
    let mut console = Console::new();
    let body = zip("foo-bar-neon-8667cb5", SHA, &theme("Neon", "1"));
    fs::write(console.card().join("neon.zip"), body).unwrap();
    let (_, cards) = console.installed();
    console.install(&console.open(&cards[0]).unwrap()).unwrap();
    console.net.0.lock().unwrap().insert(
        "https://api.github.com/search/repositories?q=topic:archr-launcher-theme+archived:false&sort=stars&order=desc&per_page=30".into(),
        r#"{"items":[{"name":"neon","owner":{"login":"foo-bar"},"stargazers_count":3,
            "default_branch":"dev","pushed_at":"2026-10-12T10:00:00Z"}]}"#.into(),
    );
    console
        .shop()
        .handle(Action::List(Tab::Popular, false), "", &mut VecDeque::new());
    let (map, cards) = console.installed();
    assert_eq!(map["foo-bar-neon"], SHA);
    let card = &cards[0];
    assert_eq!(
        (
            card.owner.as_str(),
            card.repo.as_str(),
            card.branch.as_str()
        ),
        ("foo-bar", "neon", "dev")
    );
}
