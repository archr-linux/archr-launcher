//! Modules on the games card (roms/modules): listed in the store's
//! Installed tab and installed from there, without the network.
use archr_launcher::{
    modules::{
        registry::{record, Dirs, State},
        store::{saved_reviewed, Installed, Shop, CARD},
    },
    paths::Paths,
};
use archr_scraper::{Http, NetError, Response};
use archr_ui::modules::{Card, Offer, StoreReply, Tab};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

struct NoNet;
impl Http for NoNet {
    fn get(&self, _: &str, _: u64, _: &AtomicBool) -> Result<Response, NetError> {
        Err(NetError::Failed)
    }
}
const TEST_KEY: [u8; 32] = [7; 32];
const REPO: &str = "kaio-dev/archr-bateria";

struct Console(tempfile::TempDir);
impl Console {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("storage/roms/modules")).unwrap();
        Self(root)
    }
    fn paths(&self) -> Paths {
        Paths::new(Some(self.0.path().to_owned()))
    }
    fn dirs(&self) -> Dirs {
        let shipped = self.0.path().join("usr/share/reviewed.json");
        Dirs::new(&self.paths().store).with_shipped(shipped)
    }
    fn shop(&self) -> Shop {
        let public = ed25519_dalek::SigningKey::from_bytes(&TEST_KEY).verifying_key();
        Shop::new(Box::new(NoNet), self.0.path().join("cache"), self.dirs())
            .with_review_key(public.to_bytes())
            .with_card(&self.paths())
    }
    fn card(&self) -> PathBuf {
        self.paths().at("/storage/roms/modules")
    }
    /// The Installed tab once every file was looked into.
    fn installed(&self) -> Vec<Card> {
        let shop = self.shop();
        loop {
            let StoreReply::Listed { cards, .. } = shop.list(Tab::Installed, false) else {
                panic!("no list");
            };
            let Some(open) = cards
                .iter()
                .find(|c| c.on_card && c.id.is_empty() && c.name != "Ruim")
            else {
                return cards;
            };
            shop.fill(open).unwrap();
        }
    }
    fn offer(&self, n: usize) -> Offer {
        self.shop().offer(&self.installed()[n]).unwrap()
    }
    /// Installs and records it as the host does.
    fn install(&self, offer: &Offer) -> Result<Installed, &'static str> {
        let done = self.shop().install(offer)?;
        self.set(&done.id, &done.source, &done.version, &done.digest);
        Ok(done)
    }
    fn set(&self, id: &str, source: &str, version: &str, digest: &str) {
        let at = self.dirs().state;
        let mut state = State::load(&at);
        let found = record(&mut state, id);
        found.source = source.into();
        found.version = version.into();
        found.digest = digest.into();
        (found.enabled, found.consent) = (true, true);
        state.save(&at).unwrap();
    }
    fn ship(&self, serial: u64, digest: &str) {
        let list = review(serial, digest);
        put(&self.dirs().shipped.unwrap(), &list);
    }
}
fn review(serial: u64, digest: &str) -> String {
    format!(
        r#"{{"serial":{serial},"expires":4102444800,"modules":[{{"repo":"{REPO}","digest":"{digest}"}}]}}"#
    )
}
/// A list and its signature beside it.
fn put(at: &Path, list: &str) {
    use ed25519_dalek::Signer;
    let key = ed25519_dalek::SigningKey::from_bytes(&TEST_KEY);
    let signature = key.sign(list.as_bytes()).to_bytes();
    let hex: String = signature.iter().map(|b| format!("{b:02x}")).collect();
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, list).unwrap();
    fs::write(at.with_extension("json.sig"), hex).unwrap();
}
fn manifest(version: &str) -> String {
    format!(
        "id = \"bateria\"\nversion = \"{version}\"\napi_version = 1\n\
         name = {{ en = \"Battery\", pt_BR = \"Bateria\" }}\nicon = \"battery-full\"\n\
         [run]\nruntime = \"bash\"\nentry = \"main.sh\"\nmode = \"daemon\"\n\
         [[start.tiles]]\nid = \"b\"\naction = \"refresh\"\n"
    )
}
fn files(version: &str) -> [(&'static str, Vec<u8>); 4] {
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes/default/icons");
    let icon = fs::read(icons.join("battery-full.svg")).unwrap();
    [
        ("module.toml", manifest(version).into_bytes()),
        ("main.sh", b"#!/bin/bash\n".to_vec()),
        ("locales/en.toml", b"\"x\" = \"y\"\n".to_vec()),
        ("icons/battery-full.svg", icon),
    ]
}
fn tarball(top: &str, version: &str) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut out = tar::Builder::new(gz);
    for (name, body) in files(version) {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        header.set_size(body.len() as u64);
        out.append_data(&mut header, format!("{top}/{name}"), body.as_slice())
            .unwrap();
    }
    out.into_inner().unwrap().finish().unwrap()
}
fn sha(bytes: &[u8]) -> String {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("sha256:{hex}")
}

#[test]
fn a_reviewed_release_keeps_its_seal_and_its_repository() {
    let console = Console::new();
    let body = tarball("bateria", "1.0.0");
    fs::write(console.card().join("bateria-1.0.0.tar.gz"), &body).unwrap();
    console.ship(9, &sha(&body));
    let cards = console.installed();
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert!(card.on_card && card.reviewed);
    assert_eq!(
        (card.name.as_str(), card.version.as_str()),
        ("Battery", "1.0.0")
    );
    let offer = console.offer(0);
    assert!(offer.reviewed && offer.blocked.is_none() && offer.installed.is_none());
    assert_eq!(
        (offer.size, offer.digest.clone()),
        (body.len() as u64, sha(&body))
    );
    let done = console.install(&offer).unwrap();
    assert_eq!(
        (done.source.as_str(), done.version.as_str()),
        (REPO, "1.0.0")
    );
    assert!(console.dirs().module("bateria").join("main.sh").is_file());
    // Once, and as the store's.
    let cards = console.installed();
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].on_card, cards[0].source()), (false, REPO.into()));
}

#[test]
fn one_without_the_seal_installs_all_the_same_and_says_so() {
    for shape in ["zip", "folder", "tar"] {
        let console = Console::new();
        match shape {
            "folder" => {
                let dir = console.card().join("meu modulo");
                fs::create_dir_all(&dir).unwrap();
                for (name, body) in files("0.1.0") {
                    fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
                    fs::write(dir.join(name), body).unwrap();
                }
            }
            "tar" => {
                let at = console.card().join("bateria.tar.gz");
                fs::write(at, tarball("x-main", "0.1.0")).unwrap();
            }
            _ => {
                let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
                for (name, body) in files("0.1.0") {
                    let options = zip::write::SimpleFileOptions::default();
                    out.start_file(format!("archr-bateria-main/{name}"), options)
                        .unwrap();
                    std::io::Write::write_all(&mut out, &body).unwrap();
                }
                let body = out.finish().unwrap().into_inner();
                fs::write(console.card().join("archr-bateria-main.zip"), body).unwrap();
            }
        }
        let offer = console.offer(0);
        assert!(!offer.reviewed && offer.blocked.is_none(), "{shape}");
        assert!(!offer.permissions.is_empty());
        let done = console.install(&offer).unwrap();
        assert_eq!(done.source, CARD, "{shape}");
        use std::os::unix::fs::PermissionsExt;
        let run = console.dirs().module("bateria").join("main.sh");
        let mode = fs::metadata(run).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "{shape}: its program runs");
        // Listed as installed, its page opens without the file, and nothing
        // updates it on its own.
        fs::remove_dir_all(console.card()).unwrap();
        let cards = console.installed();
        assert_eq!((cards.len(), cards[0].on_card), (1, false));
        let offer = console.offer(0);
        assert_eq!(offer.installed.as_deref(), Some("0.1.0"));
        assert_eq!(offer.card.name, "Battery");
        assert!(console.shop().auto("bateria").is_none());
    }
}

#[test]
fn a_newer_file_shows_once_as_the_update() {
    let console = Console::new();
    let old = tarball("bateria", "1.0.0");
    fs::write(console.card().join("a.tar.gz"), &old).unwrap();
    console.ship(9, &sha(&old));
    console.install(&console.offer(0)).unwrap();
    let new = tarball("bateria", "1.1.0");
    fs::write(console.card().join("b.tar.gz"), &new).unwrap();
    console.ship(10, &sha(&new));
    let cards = console.installed();
    assert_eq!(cards.len(), 1);
    assert_eq!(
        (cards[0].on_card, cards[0].version.as_str()),
        (true, "1.1.0")
    );
    let offer = console.offer(0);
    assert_eq!(offer.installed.as_deref(), Some("1.0.0"));
    assert!(offer.added.is_empty(), "asks for nothing new");
    assert_eq!(console.install(&offer).unwrap().version, "1.1.0");
    assert!(console.dirs().previous("bateria").is_dir(), "the way back");
}

/// A file nobody reviewed never takes the place, and the data, of a module
/// of a reviewed repository; of any other it does, as a new install.
#[test]
fn an_unsealed_file_over_a_store_module() {
    let console = Console::new();
    let good = tarball("bateria", "1.0.0");
    fs::write(console.card().join("a.tar.gz"), &good).unwrap();
    console.ship(9, &sha(&good));
    console.install(&console.offer(0)).unwrap();
    fs::write(console.card().join("b.tar.gz"), tarball("bateria", "2.0.0")).unwrap();
    let offer = console.offer(0);
    assert_eq!(offer.version, "2.0.0");
    assert_eq!(offer.blocked, Some("modules.other_source"));
    assert_eq!(
        console.shop().install(&offer).err(),
        Some("modules.other_source")
    );
    // The same module from a repository the project does not review.
    console.set("bateria", "ana/archr-bateria", "1.0.0", "");
    let offer = console.offer(0);
    assert!(offer.blocked.is_none());
    assert!(offer.installed.is_none(), "all it asks for is shown again");
    assert_eq!(console.install(&offer).unwrap().source, CARD);
}

#[test]
fn a_file_changed_after_it_was_shown_is_not_installed() {
    let console = Console::new();
    let at = console.card().join("a.tar.gz");
    let good = tarball("bateria", "1.0.0");
    fs::write(&at, &good).unwrap();
    console.ship(9, &sha(&good));
    let offer = console.offer(0);
    fs::write(&at, tarball("outro", "1.0.0")).unwrap();
    assert_eq!(console.install(&offer).err(), Some("store.file_changed"));
    fs::remove_file(&at).unwrap();
    assert_eq!(console.install(&offer).err(), Some("screens.card_gone"));
    assert!(!console.dirs().module("bateria").exists());
    let broken = console.card().join("ruim.tar.gz");
    fs::write(&broken, b"nada").unwrap();
    console.shop().fill(&console.installed()[0]).unwrap();
    let cards = console.installed();
    assert_eq!(cards[0].title(), "Ruim");
    assert_eq!(console.shop().offer(&cards[0]).err(), Some("store.damaged"));
}

#[test]
fn the_newest_of_the_kept_and_the_shipped_lists_counts() {
    let console = Console::new();
    let public = ed25519_dalek::SigningKey::from_bytes(&TEST_KEY).verifying_key();
    let key = public.to_bytes();
    let first = |console: &Console| {
        let list = saved_reviewed(&console.dirs(), &key).unwrap();
        list.modules.first().map(|(_, digest)| digest.clone())
    };
    assert_eq!(first(&console), None, "none at all");
    console.ship(9, "sha256:shipped");
    assert_eq!(first(&console).as_deref(), Some("sha256:shipped"));
    let kept = console.dirs().state.with_file_name("modules-reviewed.json");
    put(&kept, &review(10, "sha256:kept"));
    assert_eq!(first(&console).as_deref(), Some("sha256:kept"));
    console.ship(11, "sha256:shipped");
    assert_eq!(first(&console).as_deref(), Some("sha256:shipped"));
    // One that is not ours is passed over.
    let bad = console.dirs().shipped.unwrap();
    fs::write(&bad, review(12, "sha256:forged")).unwrap();
    let serial = kept.with_file_name("modules-reviewed.serial");
    fs::remove_file(serial).unwrap();
    assert_eq!(first(&console).as_deref(), Some("sha256:kept"));
}
