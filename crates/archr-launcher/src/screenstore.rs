//! Boot screens' engine: what people publish on GitHub (docs/telas-de-boot.md),
//! the files on the games card and the system's own, which of them shows when
//! the console starts, and the pictures the pages need of each. Every call
//! blocks; the settings worker runs them on the store lane.
use crate::{
    github::{day, name_ok, GitHub, API},
    modules::store::same_digest,
    paths::Paths,
    themestore::{card_ok, now_day, Manifest, MANIFEST},
};
use archr_io::{atomic_publish, read_bytes, read_utf8, Symlinks};
use archr_scraper::Http;
use archr_ui::{
    bootscreen::{check, file_name, ranked, Anim, Player, FILE_LIMIT, OWN_DIR, SIZES},
    layout::Names,
    progress::{Meter, Progress},
    settings::store::{Action, Card, Detail, Reply, Tab, SCREEN_TOPIC, SYSTEM_SCREEN},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeMap, VecDeque},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

/// The one in use, where the system's player looks first (the initramfs
/// reads it, before anything of the system runs).
const CHOSEN: &str = "/storage/.config/boot-screen";
const SYSTEM: &str = "/usr/share/archr-splash";
/// The system's player; it says whether it can show a file.
const PLAYER: &str = "/usr/bin/archr-splash";
const PLAYER_TIME: Duration = Duration::from_secs(30);
const LIBRARY: &str = "/storage/.config/archr-launcher/boot-screens";
/// What a screen says of itself, in the release and in the card's .zip.
const ABOUT: &str = "boot-screen.toml";
/// Beside the animation in use: which one it is.
const WHICH: &str = "chosen.toml";
const TOML_LIMIT: u64 = 64 << 10;
/// The eight animations and what comes with them.
const ZIP_LIMIT: u64 = 40 << 20;
/// What may be read of a .zip to learn what is in it.
const INDEX_LIMIT: u64 = 1 << 20;
/// Files of the card the page lists.
const OWN_LIMIT: usize = 60;
/// Opened screens kept ready in the cache (4 MiB each at most).
const KEPT: usize = 8;
/// Pictures of one screen.
const STILLS: usize = 3;

/// Which one is in use and what it is called.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Chosen {
    folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<toml::Value>,
}

/// One file of a release.
#[derive(Clone, Debug)]
struct Asset {
    url: String,
    size: u64,
    digest: String,
}
type Assets = BTreeMap<String, Asset>;

fn fail(_: io::Error) -> &'static str {
    "store.failed"
}
fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
/// "640x480.anim": how a release and the card's .zip name a size.
fn asset_name((w, h): (u32, u32)) -> String {
    format!("{w}x{h}.anim")
}
fn sizes() -> impl Iterator<Item = (u32, u32)> {
    SIZES.iter().map(|(w, h, _)| (*w, *h))
}
/// The shapes a screen was made for, by the sizes it `has`.
fn shapes(has: impl Fn((u32, u32)) -> bool) -> Vec<&'static str> {
    let wide = |(w, h): (u32, u32)| h * 16 < w * 10;
    [("4:3", false), ("16:9", true)]
        .into_iter()
        .filter(|(_, is)| sizes().any(|s| wide(s) == *is && has(s)))
        .map(|(shape, _)| shape)
        .collect()
}
fn write_png(path: &Path, player: &Player) -> io::Result<()> {
    let (width, height) = (player.anim().width, player.anim().height);
    let pixels = player
        .frame
        .iter()
        .flat_map(|p| archr_ui::bootscreen::rgb(*p));
    let image = image::RgbImage::from_raw(width, height, pixels.collect())
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut png = io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    atomic_publish(path, false, |file| {
        io::Write::write_all(file, png.get_ref())
    })
}
/// The screen's pictures in `dir`, made once: the art as the intro leaves it
/// (the cover), half way there, and half way through the loop.
fn stills(anim: &Anim, dir: &Path) -> Vec<PathBuf> {
    let paths: Vec<_> = (0..STILLS).map(|n| dir.join(format!("{n}.png"))).collect();
    if paths.iter().all(|p| p.is_file()) {
        return paths;
    }
    let (intro, looped) = (anim.intro, anim.looped);
    let at = if intro > 0 {
        [intro - 1, intro / 2, intro + looped / 2]
    } else {
        [looped / 2, 0, looped - 1]
    };
    let mut player = Player::new(anim.clone());
    let last = at.into_iter().max().unwrap_or(0);
    for frame in 0..=last {
        if player.step().is_err() {
            break;
        }
        for (path, _) in paths.iter().zip(at).filter(|(_, at)| *at == frame) {
            if let Err(error) = write_png(path, &player) {
                log::warn!("Boot screen picture: {error}");
            }
        }
    }
    paths.into_iter().filter(|p| p.is_file()).collect()
}
/// Keeps the `keep` newest folders of `dir`.
fn prune(dir: &Path, keep: usize) {
    let mut found: Vec<(SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let at = e.metadata().and_then(|m| m.modified());
            (at.unwrap_or(SystemTime::UNIX_EPOCH), e.path())
        })
        .collect();
    found.sort();
    let extra = found.len().saturating_sub(keep);
    for (_, path) in found.into_iter().take(extra) {
        let _ = fs::remove_dir_all(path);
    }
}
/// `card` with what its boot-screen.toml says.
fn describe(card: Card, source: &str) -> Result<Detail, &'static str> {
    Detail::describe(card, source, &[], env!("CARGO_PKG_VERSION")).map_err(|_| "screens.invalid")
}
/// "minha-tela_2.anim" as a person would write it.
fn own_title(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let plain = stem.replace(['-', '_'], " ");
    let mut title = plain.trim().chars();
    title.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(title).collect()
    })
}
/// The panel's size, from the framebuffer the boot screen's player draws on.
fn panel(paths: &Paths) -> (u32, u32) {
    // "U:640x480p-0"; `mode` is empty on some kernels, `modes` lists it.
    let size = |text: String| {
        let (w, h) = text.lines().next()?.split(':').nth(1)?.split_once('x')?;
        let h: String = h.chars().take_while(char::is_ascii_digit).collect();
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    ["mode", "modes"]
        .iter()
        .find_map(|name| {
            let path = paths.at("/sys/class/graphics/fb0").join(name);
            size(fs::read_to_string(path).ok()?)
        })
        .unwrap_or((640, 480))
}

/// A file that ends with an error once `left` bytes were read: some .zip
/// files make their reader go over the index for ever, or keep it all in
/// memory.
struct Rationed {
    file: fs::File,
    left: Rc<Cell<u64>>,
}
impl io::Read for Rationed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(left) = self.left.get().checked_sub(buffer.len() as u64) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        self.left.set(left);
        self.file.read(buffer)
    }
}
impl io::Seek for Rationed {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// A file of the card: a bare animation, or a .zip with a whole screen.
struct Own {
    /// Its animation for this panel, and what it says of itself.
    bytes: Vec<u8>,
    about: Option<String>,
    shapes: Vec<&'static str>,
}

pub struct Shop {
    pub github: GitHub,
    library: PathBuf,
    chosen: PathBuf,
    system: PathBuf,
    own: PathBuf,
    player: PathBuf,
    /// The sizes this panel can show, the best first.
    picks: Vec<(u32, u32)>,
}
impl Shop {
    pub fn new(http: Box<dyn Http>, paths: &Paths) -> Self {
        let (w, h) = panel(paths);
        Self {
            github: GitHub::new(http, paths.cache.join("screens")),
            library: paths.at(LIBRARY),
            chosen: paths.at(CHOSEN),
            system: paths.at(SYSTEM),
            own: paths.at("/storage/roms").join(OWN_DIR),
            player: paths.at(PLAYER),
            // The player turns the art on a panel that stands on its side.
            picks: ranked(w.max(h), w.min(h)),
        }
    }
    /// The system `curl`, held to GitHub and its release files.
    pub fn production(paths: &Paths) -> Self {
        let cache = paths.cache.join("screens");
        Self::new(GitHub::curl(&cache, crate::modules::store::HOSTS), paths)
    }

    /// The latest release: its tag, day and files.
    fn release(&self, card: &Card) -> Result<(String, String, Assets), &'static str> {
        let url = format!("{API}/repos/{}/{}/releases/latest", card.owner, card.repo);
        let name = format!("{}/release.json", card.folder());
        let (saved, problem) = self.github.saved(&url, &name, false);
        let body = saved.ok_or(problem.unwrap_or("store.failed"))?.0;
        // An empty answer is GitHub's 404: nothing was released.
        let release: Value = serde_json::from_slice(&body).map_err(|_| "screens.invalid")?;
        let tag = release["tag_name"]
            .as_str()
            .filter(|t| name_ok(t))
            .ok_or("screens.invalid")?;
        let assets = release["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let name = a["name"].as_str().filter(|n| name_ok(n))?;
                let asset = Asset {
                    url: format!(
                        "https://github.com/{}/{}/releases/download/{tag}/{name}",
                        card.owner, card.repo
                    ),
                    size: a["size"].as_u64()?,
                    digest: a["digest"].as_str().unwrap_or("").to_owned(),
                };
                Some((name.to_owned(), asset))
            })
            .collect();
        Ok((tag.to_owned(), day(&release["published_at"]), assets))
    }
    /// A release file, as GitHub says it is or not at all.
    fn fetch(
        &self,
        asset: &Asset,
        limit: u64,
        seen: &mut dyn FnMut(u64),
    ) -> Result<Vec<u8>, &'static str> {
        let body = self
            .github
            .get_watched(&asset.url, limit, seen)?
            .ok_or("screens.invalid")?;
        if !same_digest(&sha256(&body), &asset.digest) {
            return Err("screens.download_failed");
        }
        Ok(body)
    }
    fn about(&self, assets: &Assets) -> Result<String, &'static str> {
        let about = assets.get(ABOUT).ok_or("screens.invalid")?;
        let body = self.fetch(about, TOML_LIMIT, &mut |_| {})?;
        String::from_utf8(body).map_err(|_| "screens.invalid")
    }
    /// The file of a release this panel plays.
    fn asset(&self, assets: &Assets) -> Result<((u32, u32), Asset), &'static str> {
        self.picks
            .iter()
            .find_map(|size| Some((*size, assets.get(&asset_name(*size))?.clone())))
            .ok_or("screens.no_size")
    }
    /// The checked animation of `asset`, from the cache or GitHub.
    fn clip(
        &self,
        card: &Card,
        (size, asset): &((u32, u32), Asset),
        seen: &mut dyn FnMut(u64),
    ) -> Result<(Anim, PathBuf), &'static str> {
        let id: String = asset
            .digest
            .trim_start_matches("sha256:")
            .chars()
            .filter(char::is_ascii_hexdigit)
            .collect();
        let clips = self.github.cache.join("clips");
        let path = clips
            .join(format!("{}-{id}", card.folder()))
            .join(asset_name(*size));
        let kept = read_bytes(&path, FILE_LIMIT, Symlinks::Reject)
            .ok()
            .filter(|bytes| same_digest(&sha256(bytes), &asset.digest));
        let fresh = kept.is_none();
        let bytes = match kept {
            Some(bytes) => bytes,
            None => self.fetch(asset, FILE_LIMIT, seen)?,
        };
        let (anim, _) = check(bytes.clone())?;
        if (anim.width, anim.height) != *size {
            return Err("screens.invalid");
        }
        if fresh {
            // Before it is there: with the clock behind it would be the oldest.
            prune(&clips, KEPT - 1);
            self.github.keep(&path, &bytes);
        }
        Ok((anim, path))
    }

    /// One tab from GitHub's search, saved for an hour.
    pub fn list(&self, tab: Tab, refresh: bool) -> Reply {
        let sort = if tab == Tab::Popular {
            "stars"
        } else {
            "updated"
        };
        let (repos, problem, fetched) = self.github.search(SCREEN_TOPIC, sort, refresh);
        let cards = repos
            .unwrap_or_default()
            .into_iter()
            .map(|r| Card {
                owner: r.owner,
                repo: r.repo,
                stars: r.stars,
                branch: r.branch,
                pushed: r.pushed,
                ..Card::default()
            })
            .collect();
        Reply::Listed {
            tab,
            cards,
            problem,
            fetched,
        }
    }
    /// The card with its screen's name and picture, from the latest release,
    /// fetched again only when that changes.
    pub fn decorate(&self, card: &Card) -> Option<Card> {
        self.github.cancelled();
        if card.local() {
            return Some(self.look_into(&card.repo));
        }
        if !card_ok(card) {
            return None;
        }
        let (tag, _, assets) = self.release(card).ok()?;
        let dir = self.github.cache.join("cards").join(card.folder());
        let (about, preview, stamp) = (dir.join(ABOUT), dir.join("preview.png"), dir.join("seen"));
        let picture = assets.get("preview.png");
        let seen = format!("{tag} {}", picture.map_or("", |p| &p.digest));
        if !read_utf8(&stamp, 512, Symlinks::Reject).is_ok_and(|s| s == seen) {
            // Fetched first: offline, the saved card stays.
            let source = self.about(&assets).ok()?;
            let _ = fs::remove_dir_all(&dir);
            self.github.keep(&about, source.as_bytes());
            if let Some(picture) = picture {
                self.github.picture(&picture.url, &preview);
            }
            self.github.keep(&stamp, seen.as_bytes());
        }
        let source = read_utf8(&about, TOML_LIMIT, Symlinks::Reject).ok()?;
        Some(Card {
            preview: preview.is_file().then_some(preview),
            ..describe(card.clone(), &source).ok()?.card
        })
    }
    /// The open screen: what it says, its pictures and its animation for this
    /// console's panel, ready to play.
    pub fn detail(&self, card: &Card) -> Result<Detail, &'static str> {
        if card.folder() == SYSTEM_SCREEN {
            return self.system_detail(card);
        }
        if card.local() {
            return self.own_detail(card);
        }
        if !card_ok(card) {
            return Err("screens.invalid");
        }
        self.remote(card)
            .or_else(|problem| self.local(card).ok_or(problem))
    }
    fn remote(&self, card: &Card) -> Result<Detail, &'static str> {
        let (tag, date, assets) = self.release(card)?;
        let mut detail = describe(card.clone(), &self.about(&assets)?)?;
        let pick = self.asset(&assets)?;
        let (anim, clip) = self.clip(card, &pick, &mut |_| {})?;
        detail.images = stills(&anim, archr_io::parent_dir(&clip));
        detail.clip = Some(clip);
        detail.tenths = anim.tenths();
        detail.shapes = shapes(|s| assets.contains_key(&asset_name(s)));
        detail.size = pick.1.size;
        detail.date = date;
        detail.reference = tag;
        detail.tree = pick.1.digest;
        Ok(detail)
    }
    /// An installed one's animation.
    fn library_clip(&self, folder: &str) -> Option<PathBuf> {
        sizes()
            .map(|s| self.library.join(folder).join(asset_name(s)))
            .find(|p| p.is_file())
    }
    /// An installed one, when GitHub cannot be reached.
    fn local(&self, card: &Card) -> Option<Detail> {
        let dir = self.library.join(card.folder());
        let manifest = Manifest::read(&dir)?;
        let source = read_utf8(&dir.join(ABOUT), TOML_LIMIT, Symlinks::Reject).ok()?;
        let clip = self.library_clip(&card.folder())?;
        let bytes = read_bytes(&clip, FILE_LIMIT, Symlinks::Reject).ok()?;
        let mut detail = describe(card.clone(), &source).ok()?;
        detail.size = bytes.len() as u64;
        let anim = Anim::parse(bytes).ok()?;
        detail.images = stills(&anim, &dir);
        detail.clip = Some(clip);
        detail.tenths = anim.tenths();
        detail.shapes = shapes(|s| s == (anim.width, anim.height));
        detail.date = manifest.date;
        detail.reference = manifest.reference;
        detail.tree = manifest.tree;
        Some(detail)
    }
    /// Downloads what the details showed (from the cache, if it still is
    /// there), checks it and puts it in the library in one rename.
    pub fn install(
        &self,
        detail: &Detail,
        report: &mut dyn FnMut(Progress),
    ) -> Result<(), &'static str> {
        let card = &detail.card;
        if !card_ok(card) {
            return Err("screens.invalid");
        }
        if self.github.cancelled() {
            return Err("store.cancelled");
        }
        let mut meter = Meter::new(detail.size);
        report(Progress {
            step: 0,
            transfer: Some(meter.read(0)),
        });
        let offline = |problem| match problem {
            "store.offline" => "screens.download_failed",
            problem => problem,
        };
        let (tag, date, assets) = self.release(card).map_err(offline)?;
        let about = self.about(&assets).map_err(offline)?;
        describe(card.clone(), &about)?;
        let pick = self.asset(&assets)?;
        let (anim, clip) = self
            .clip(card, &pick, &mut |bytes| {
                report(Progress {
                    step: 0,
                    transfer: Some(meter.read(bytes)),
                })
            })
            .map_err(offline)?;
        report(Progress {
            step: 1,
            transfer: None,
        });
        let manifest = Manifest {
            owner: card.owner.clone(),
            repo: card.repo.clone(),
            branch: card.branch.clone(),
            reference: tag,
            tree: pick.1.digest.clone(),
            date: if date.is_empty() { now_day() } else { date },
            stars: card.stars,
        };
        let manifest = toml::to_string(&manifest).map_err(|_| "store.failed")?;
        let bytes = read_bytes(&clip, FILE_LIMIT, Symlinks::Reject).map_err(fail)?;
        let staging = staging(&self.library, LIBRARY_PREFIX)?;
        for (name, body) in [
            (asset_name(pick.0).as_str(), bytes.as_slice()),
            (ABOUT, about.as_bytes()),
            (MANIFEST, manifest.as_bytes()),
        ] {
            publish(&staging.path().join(name), body)?;
        }
        stills(&anim, staging.path());
        if self.github.cancelled() {
            return Err("store.cancelled");
        }
        report(Progress {
            step: 2,
            transfer: None,
        });
        // The new version of the one in use is the one that shows. First, so
        // that what does not fit leaves the old version in both places.
        let folder = card.folder();
        if self.active().folder == folder {
            self.choose(&folder, &bytes, Some(&about))?;
        }
        swap(staging.path(), &self.library.join(folder))
    }
    /// Deletes one the store installed; never the one in use.
    pub fn remove(&self, folder: &str) -> Result<(), &'static str> {
        let target = self.library.join(folder);
        if folder.contains('/') || Manifest::read(&target).is_none() {
            return Err("store.failed");
        }
        if self.active().folder == folder {
            return Err("screens.active");
        }
        discard(&target, LIBRARY_PREFIX)
    }

    fn active(&self) -> Chosen {
        active(&self.chosen)
    }
    /// `folder` shows from the next start on. Its animation is copied to the
    /// internal storage: with another games card in, it is still there.
    pub fn use_screen(&self, folder: &str) -> Result<(), &'static str> {
        if folder == SYSTEM_SCREEN {
            return if self.chosen.exists() {
                discard(&self.chosen, CHOSEN_PREFIX)
            } else {
                Ok(())
            };
        }
        let (bytes, about) = if let Some(file) = folder.strip_prefix('-') {
            let own = self.own_file(file)?;
            (own.bytes, own.about)
        } else {
            let dir = self.library.join(folder);
            if folder.contains('/') || Manifest::read(&dir).is_none() {
                return Err("store.failed");
            }
            let clip = self.library_clip(folder).ok_or("screens.invalid")?;
            (
                read_bytes(&clip, FILE_LIMIT, Symlinks::Reject).map_err(fail)?,
                read_utf8(&dir.join(ABOUT), TOML_LIMIT, Symlinks::Reject).ok(),
            )
        };
        self.choose(folder, &bytes, about.as_deref())
    }
    /// Puts `bytes` where the start looks first, as the screen `folder`.
    fn choose(&self, folder: &str, bytes: &[u8], about: Option<&str>) -> Result<(), &'static str> {
        let (anim, _) = check(bytes.to_vec())?;
        let which = Chosen {
            folder: folder.to_owned(),
            name: about
                .and_then(|text| toml::from_str::<toml::Table>(text).ok())
                .and_then(|mut table| table.remove("name")),
        };
        let which = toml::to_string(&which).map_err(|_| "store.failed")?;
        let staging = staging(archr_io::parent_dir(&self.chosen), CHOSEN_PREFIX)?;
        let clip = staging.path().join(file_name((anim.width, anim.height)));
        publish(&clip, bytes)?;
        publish(&staging.path().join(WHICH), which.as_bytes())?;
        if !self.plays(&clip) {
            return Err("screens.invalid");
        }
        swap(staging.path(), &self.chosen)
    }
    /// The system's player has the last word: its decoder refuses some files
    /// that ours reads.
    fn plays(&self, clip: &Path) -> bool {
        let mut command = Command::new(&self.player);
        command.arg("check").arg(clip);
        let never = AtomicBool::new(false);
        match crate::process::capture(&mut command, PLAYER_TIME, &never, 4096) {
            Ok(output) => output.status.success(),
            // Not on this system: the start falls back to its own screen.
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => {
                log::warn!("Boot player: {error}");
                false
            }
        }
    }

    fn system_detail(&self, card: &Card) -> Result<Detail, &'static str> {
        let (clip, bytes) = self
            .picks
            .iter()
            .map(|s| self.system.join(file_name(*s)))
            .find_map(|p| {
                Some((
                    p.clone(),
                    read_bytes(&p, FILE_LIMIT, Symlinks::Reject).ok()?,
                ))
            })
            .ok_or("screens.invalid")?;
        let size = bytes.len() as u64;
        let anim = Anim::parse(bytes)?;
        Ok(Detail {
            card: card.clone(),
            author: "archr-linux".into(),
            images: stills(&anim, &self.pictures(SYSTEM_SCREEN, &clip)),
            tenths: anim.tenths(),
            shapes: shapes(|s| self.system.join(file_name(s)).is_file()),
            clip: Some(clip),
            size,
            license: "GPL-2.0".into(),
            ..Detail::default()
        })
    }
    /// Where the pictures of a file on disk are kept: another file under the
    /// same name gets others.
    fn pictures(&self, name: &str, path: &Path) -> PathBuf {
        let meta = fs::metadata(path).ok();
        let size = meta.as_ref().map_or(0, fs::Metadata::len);
        let at = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let key = crc32fast::hash(name.as_bytes());
        let own = self.github.cache.join("own");
        own.join(format!("{key:08x}-{size}-{at}"))
    }
    /// The person's own files on the games card, by name.
    fn own_names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.own)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                let lower = n.to_lowercase();
                !n.starts_with('.') && (lower.ends_with(".anim") || lower.ends_with(".zip"))
            })
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.truncate(OWN_LIMIT);
        names
    }
    /// A file of the card, read for this panel.
    fn own_file(&self, file: &str) -> Result<Own, &'static str> {
        if file.contains('/') || file.starts_with('.') {
            return Err("screens.invalid");
        }
        let source = fs::File::open(self.own.join(file)).map_err(|_| "screens.card_gone")?;
        let size = source.metadata().map_err(fail)?.len();
        if !file.to_lowercase().ends_with(".zip") {
            if size > FILE_LIMIT {
                return Err("screens.too_heavy");
            }
            let mut bytes = Vec::new();
            io::Read::read_to_end(&mut io::Read::take(source, FILE_LIMIT), &mut bytes)
                .map_err(fail)?;
            let anim = Anim::parse(bytes.clone())?;
            let size = (anim.width, anim.height);
            if !self.picks.contains(&size) {
                return Err("screens.no_size");
            }
            return Ok(Own {
                bytes,
                about: None,
                shapes: shapes(|s| s == size),
            });
        }
        if size > ZIP_LIMIT {
            return Err("screens.too_heavy");
        }
        let left = Rc::new(Cell::new(INDEX_LIMIT));
        let source = Rationed {
            file: source,
            left: left.clone(),
        };
        let mut zip = zip::ZipArchive::new(source).map_err(|_| "screens.invalid")?;
        left.set(ZIP_LIMIT);
        // The files may sit in a folder, as some tools pack them.
        let names: Vec<String> = zip.file_names().map(str::to_owned).collect();
        let within = |wanted: &str| {
            names
                .iter()
                .find(|n| n.rsplit('/').next() == Some(wanted))
                .cloned()
        };
        let mut read = |name: &str, limit: u64| {
            let entry = zip.by_name(name).ok()?;
            let mut body = Vec::new();
            io::Read::read_to_end(&mut io::Read::take(entry, limit + 1), &mut body).ok()?;
            (body.len() as u64 <= limit).then_some(body)
        };
        let (size, name) = self
            .picks
            .iter()
            .find_map(|s| Some((*s, within(&asset_name(*s))?)))
            .ok_or("screens.no_size")?;
        let bytes = read(&name, FILE_LIMIT).ok_or("screens.invalid")?;
        let anim = Anim::parse(bytes.clone())?;
        if (anim.width, anim.height) != size {
            return Err("screens.invalid");
        }
        let about = within(ABOUT)
            .and_then(|name| read(&name, TOML_LIMIT))
            .and_then(|body| String::from_utf8(body).ok());
        Ok(Own {
            bytes,
            about,
            shapes: shapes(|s| within(&asset_name(s)).is_some()),
        })
    }
    fn own_detail(&self, card: &Card) -> Result<Detail, &'static str> {
        let own = self.own_file(&card.repo)?;
        let dir = self.pictures(&card.repo, &self.own.join(&card.repo));
        let size = own.bytes.len() as u64;
        let (anim, _) = check(own.bytes.clone())?;
        let clip = dir.join("clip.anim");
        if !clip.is_file() {
            self.github.keep(&clip, &own.bytes);
        }
        let plain = Detail {
            card: card.clone(),
            ..Detail::default()
        };
        let said = own.about.and_then(|s| describe(card.clone(), &s).ok());
        Ok(Detail {
            images: stills(&anim, &dir),
            clip: Some(clip),
            tenths: anim.tenths(),
            shapes: own.shapes,
            size,
            ..said.unwrap_or(plain)
        })
    }
    /// Decodes an own file's pictures, once, for its card.
    fn look_into(&self, file: &str) -> Card {
        let dir = self.pictures(file, &self.own.join(file));
        let own = self.own_file(file);
        if let Some(anim) = own
            .as_ref()
            .ok()
            .and_then(|o| Anim::parse(o.bytes.clone()).ok())
        {
            stills(&anim, &dir);
        }
        // A card pulled out meanwhile says nothing of the file.
        if !matches!(own, Err("screens.card_gone" | "store.failed")) {
            let said = own.ok().and_then(|o| o.about).unwrap_or_default();
            self.github.keep(&dir.join(ABOUT), said.as_bytes());
        }
        self.own_card(file).0
    }
    /// The card of an own file and whether it was looked into; one that does
    /// not open is listed without a picture, and its page says why.
    fn own_card(&self, file: &str) -> (Card, bool) {
        let plain = Card {
            repo: file.to_owned(),
            name: Names::plain(&own_title(file)),
            ..Card::default()
        };
        let dir = self.pictures(file, &self.own.join(file));
        let (cover, about) = (dir.join("0.png"), dir.join(ABOUT));
        let said = read_utf8(&about, TOML_LIMIT, Symlinks::Reject)
            .ok()
            .and_then(|source| describe(plain.clone(), &source).ok());
        let card = Card {
            preview: cover.is_file().then_some(cover),
            ..said.map_or(plain, |d| d.card)
        };
        (card, about.is_file())
    }
    /// The Installed tab: the system's, the store's and the card's; what of
    /// these was not looked into yet goes to `queue`.
    fn installed(&self, queue: &mut VecDeque<Card>) -> Reply {
        let mut map = BTreeMap::new();
        let mut cards = Vec::new();
        for entry in fs::read_dir(&self.library).into_iter().flatten().flatten() {
            let dir = entry.path();
            let Some(manifest) = Manifest::read(&dir) else {
                continue;
            };
            let card = Card {
                owner: manifest.owner,
                repo: manifest.repo,
                stars: manifest.stars,
                branch: manifest.branch,
                pushed: manifest.date,
                ..Card::default()
            };
            let said = read_utf8(&dir.join(ABOUT), TOML_LIMIT, Symlinks::Reject)
                .ok()
                .and_then(|source| describe(card.clone(), &source).ok());
            let cover = dir.join("0.png");
            let card = Card {
                preview: cover.is_file().then_some(cover),
                ..said.map_or(card, |d| d.card)
            };
            map.insert(card.folder(), manifest.tree);
            cards.push(card);
        }
        cards.sort_by_key(|card| card.folder());
        let mut system = Card {
            repo: ".".into(),
            name: Names::plain(SYSTEM_NAME),
            ..Card::default()
        };
        if let Ok(detail) = self.system_detail(&system) {
            system.preview = detail.images.first().cloned();
        }
        cards.insert(0, system);
        for file in self.own_names() {
            let (card, seen) = self.own_card(&file);
            if !seen && !queue.contains(&card) {
                queue.push_back(card.clone());
            }
            cards.push(card);
        }
        prune(&self.github.cache.join("own"), OWN_LIMIT + KEPT);
        Reply::Installed(map, cards)
    }

    /// One request of the store lane; `queue` collects cards to decorate, an
    /// install tells `report` its progress while it runs.
    pub fn handle(
        &self,
        action: Action,
        queue: &mut VecDeque<Card>,
        report: &mut dyn FnMut(Reply),
    ) -> Vec<Reply> {
        let ended = |what: &str, folder: &str, done: Result<&'static str, &'static str>| {
            if let Some(problem) = done.err().filter(|p| *p != "store.cancelled") {
                log::warn!("Boot screen {folder}: {what} failed: {problem}");
            }
            Reply::Done(done)
        };
        // A B that came after the install it was meant for stops nothing else.
        if !matches!(action, Action::Install(_)) {
            self.github.cancelled();
        }
        match action {
            Action::List(Tab::Installed, _) => {
                // What this tab shows comes before the covers of the others.
                let mut others = std::mem::take(queue);
                others.retain(|card| !card.local());
                let installed = self.installed(queue);
                queue.extend(others);
                vec![shown(self.active()), installed]
            }
            Action::List(tab, refresh) => {
                let listed = self.list(tab, refresh);
                if let Reply::Listed { cards, .. } = &listed {
                    *queue = cards.iter().cloned().collect();
                }
                vec![shown(self.active()), self.installed(queue), listed]
            }
            Action::Open(card) => vec![Reply::Detail(
                card.folder(),
                self.detail(&card).map(Box::new),
            )],
            Action::Install(detail) => {
                let done = self
                    .install(&detail, &mut |progress| report(Reply::Progress(progress)))
                    .map(|()| "screens.installed_ok");
                let done = ended("install", &detail.card.folder(), done);
                vec![self.installed(queue), done]
            }
            Action::Use(folder) => {
                let done = self.use_screen(&folder).map(|()| "screens.used");
                vec![shown(self.active()), ended("use", &folder, done)]
            }
            // Raised by the settings worker on its own: never queued here.
            Action::Cancel => Vec::new(),
            Action::Remove(folder) => {
                let done = self.remove(&folder).map(|()| "screens.removed");
                vec![self.installed(queue), ended("removal", &folder, done)]
            }
        }
    }
}
/// The one in use; the system's when nothing whole is there.
fn active(dir: &Path) -> Chosen {
    let chosen = || {
        sizes().find(|s| dir.join(file_name(*s)).is_file())?;
        let text = read_utf8(&dir.join(WHICH), TOML_LIMIT, Symlinks::Reject).ok()?;
        toml::from_str(&text).ok()
    };
    chosen().unwrap_or_else(|| Chosen {
        folder: SYSTEM_SCREEN.into(),
        name: None,
    })
}
fn shown(Chosen { folder, name }: Chosen) -> Reply {
    let name = match &name {
        Some(name) => Names::parse(Some(name), ABOUT),
        None if folder == SYSTEM_SCREEN => Names::plain(SYSTEM_NAME),
        None => Names::plain(&own_title(folder.trim_start_matches('-'))),
    };
    Reply::Active(folder, name)
}
/// What the Appearance page shows beside "Boot screen".
pub fn in_use(paths: &Paths) -> Reply {
    shown(active(&paths.at(CHOSEN)))
}
/// The name of the system's own screen.
const SYSTEM_NAME: &str = "ArcherOS";

/// Work in progress beside what it replaces; only this lane makes these.
const LIBRARY_PREFIX: &str = ".screen-";
const CHOSEN_PREFIX: &str = ".boot-screen-";

/// An empty folder in `parent`, which loses those a power cut left there.
fn staging(parent: &Path, prefix: &str) -> Result<tempfile::TempDir, &'static str> {
    fs::create_dir_all(parent).map_err(fail)?;
    for entry in fs::read_dir(parent).into_iter().flatten().flatten() {
        let left = entry.file_name();
        if left.to_str().is_some_and(|name| name.starts_with(prefix)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(parent)
        .map_err(fail)
}
/// A file whole on disk before its folder takes the old one's place: the
/// power may go at any moment.
fn publish(path: &Path, body: &[u8]) -> Result<(), &'static str> {
    atomic_publish(path, true, |file| io::Write::write_all(file, body)).map_err(fail)
}
/// Deletes `path` in one step.
fn discard(path: &Path, prefix: &str) -> Result<(), &'static str> {
    let aside = staging(archr_io::parent_dir(path), prefix)?;
    fs::rename(path, aside.path()).map_err(fail)
}
/// Puts `new` in `target`'s place in one step: at any moment one of them is
/// there, whole. `new` then holds what was there.
fn swap(new: &Path, target: &Path) -> Result<(), &'static str> {
    if target.exists() {
        let name = |path: &Path| std::ffi::CString::new(path.as_os_str().as_encoded_bytes());
        let (Ok(from), Ok(to)) = (name(new), name(target)) else {
            return Err("store.failed");
        };
        // SAFETY: two NUL-terminated paths that outlive the call.
        let done = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        };
        if done != 0 {
            return Err(fail(io::Error::last_os_error()));
        }
    } else {
        fs::rename(new, target).map_err(fail)?;
    }
    fs::File::open(archr_io::parent_dir(target))
        .and_then(|dir| dir.sync_all())
        .map_err(fail)
}
