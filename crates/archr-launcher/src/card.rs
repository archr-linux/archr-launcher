//! What the person put in the games card for the stores to install: a file
//! as downloaded (`.zip`, `.tar.gz`) or a folder, in `roms/themes`,
//! `roms/modules` and `roms/bootscreens` of either card. Only reads: the
//! files stay there as they were.
use crate::{
    github::{Rules, Writer},
    paths::Paths,
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Seek},
    path::{Component, Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

/// More than this in one folder is not a shelf of themes.
const ITEMS: usize = 200;
/// A .zip's index, and all that is read of one: some files make their reader
/// go over the index for ever, or keep it all in memory.
const INDEX_LIMIT: u64 = 1 << 20;
const READ_LIMIT: u64 = 512 << 20;
/// Entries a look goes over.
const ENTRIES: usize = 10_000;
/// How deep the manifest may be: inside a folder inside the unpacked one.
const DEPTH: usize = 2;

/// `roms/<kind>` of the first card, and of the second when it is its own.
pub fn folders(paths: &Paths, kind: &str) -> Vec<PathBuf> {
    let mut found = vec![paths.at("/storage/roms").join(kind)];
    found.extend(crate::worker::second_card(paths).map(|card| card.join(kind)));
    found
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Zip,
    Tar,
    Folder,
}
fn shape(name: &str) -> Option<Shape> {
    let lower = name.to_lowercase();
    if lower.ends_with(".zip") {
        Some(Shape::Zip)
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Some(Shape::Tar)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    /// The file's (or folder's) name.
    pub name: String,
    pub path: PathBuf,
    shape: Shape,
    /// What tells a change: the archive, or the folder's manifest.
    mark: PathBuf,
}

/// The archives in `folders` and the folders holding a `manifest`, by name.
/// One name on both cards counts once.
pub fn items(folders: &[PathBuf], manifest: &str) -> Vec<Item> {
    let mut found: Vec<Item> = Vec::new();
    let mut names = BTreeSet::new();
    for folder in folders {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if found.len() == ITEMS {
                break;
            }
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let (shape, mark) = if kind.is_dir() {
                match within(&path, manifest, DEPTH) {
                    Some(mark) => (Shape::Folder, mark),
                    None => continue,
                }
            } else {
                match shape(&name).filter(|_| kind.is_file()) {
                    Some(shape) => (shape, path.clone()),
                    None => continue,
                }
            };
            if names.insert(name.to_lowercase()) {
                found.push(Item {
                    name,
                    path,
                    shape,
                    mark,
                });
            }
        }
    }
    found.sort_by_key(|item| item.name.to_lowercase());
    found
}
/// The nearest `manifest` in `dir`, at most `depth` folders down.
fn within(dir: &Path, manifest: &str, depth: usize) -> Option<PathBuf> {
    let here = dir.join(manifest);
    if fs::symlink_metadata(&here).is_ok_and(|m| m.is_file()) {
        return Some(here);
    }
    if depth == 0 {
        return None;
    }
    let mut inner: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .take(ITEMS)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| !hidden(p))
        .collect();
    inner.sort();
    inner.iter().find_map(|p| within(p, manifest, depth - 1))
}
fn hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_none_or(|n| n.starts_with('.') || n == "__MACOSX")
}

/// What an item holds, its paths counted from the manifest's folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// The manifest's folder inside the item, empty at the top.
    pub root: String,
    /// The name GitHub gave the top folder; of a folder, its own.
    pub top: String,
    /// The commit GitHub packed (40 hex digits), when the archive says it.
    pub commit: String,
    pub files: Vec<(String, u64)>,
    /// The wanted files that are there and within their limit.
    pub bodies: BTreeMap<String, Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Folder,
    /// A link, a device and the like.
    Other,
}
/// Path, size and contents of an entry; an error stops there.
type Each<'a> = &'a mut dyn FnMut(&str, u64, Kind, &mut dyn Read) -> Result<(), &'static str>;

impl Item {
    pub fn is_folder(&self) -> bool {
        self.shape == Shape::Folder
    }
    /// Changes when the file does.
    pub fn stamp(&self) -> String {
        let meta = fs::metadata(&self.mark).ok();
        let size = meta.as_ref().map_or(0, fs::Metadata::len);
        let at = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        format!("{:08x}-{size}-{at}", crc32fast::hash(self.name.as_bytes()))
    }
    /// A name to show before the manifest says its own.
    pub fn title(&self) -> String {
        let lower = self.name.to_lowercase();
        let end = [".tar.gz", ".tgz", ".zip"]
            .iter()
            .find(|e| !self.is_folder() && lower.ends_with(**e))
            .map_or(0, |e| e.len());
        let stem = &self.name[..self.name.len() - end];
        crate::screenstore::own_title(&format!("{stem}."))
    }
    /// `sha256:<hex>` of the file; empty for a folder.
    pub fn digest(&self) -> Result<String, &'static str> {
        if self.is_folder() {
            return Ok(String::new());
        }
        let mut file = self.open()?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 64 << 10];
        loop {
            match file.read(&mut buffer).map_err(|_| "screens.card_gone")? {
                0 => break,
                n => hash.update(&buffer[..n]),
            }
        }
        let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        Ok(format!("sha256:{hex}"))
    }
    fn open(&self) -> Result<fs::File, &'static str> {
        fs::File::open(&self.path).map_err(|_| "screens.card_gone")
    }
    /// Goes over every entry; the archive's comment comes back.
    fn each(&self, entries: usize, f: Each) -> Result<String, &'static str> {
        match self.shape {
            Shape::Zip => self.each_zip(entries, f),
            Shape::Tar => self.each_tar(entries, f),
            Shape::Folder => self.each_file(entries, f).map(|()| String::new()),
        }
    }
    fn each_zip(&self, entries: usize, f: Each) -> Result<String, &'static str> {
        let (mut zip, left) = open_zip(self.open()?)?;
        left.set(READ_LIMIT);
        if zip.len() > entries {
            return Err("store.too_big");
        }
        let comment = String::from_utf8_lossy(zip.comment()).trim().to_owned();
        for n in 0..zip.len() {
            let mut entry = zip.by_index(n).map_err(|_| "store.damaged")?;
            let Some(path) = clean(entry.name())? else {
                continue;
            };
            let kind = match entry.unix_mode().map(|m| m & 0o170_000) {
                _ if entry.is_dir() => Kind::Folder,
                // Regular, or no type said at all.
                None | Some(0 | 0o100_000) => Kind::File,
                _ => Kind::Other,
            };
            let size = entry.size();
            f(&path, size, kind, &mut entry)?;
        }
        Ok(comment)
    }
    fn each_tar(&self, entries: usize, f: Each) -> Result<String, &'static str> {
        let file = io::BufReader::with_capacity(64 << 10, self.open()?);
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
        let mut comment = String::new();
        let mut n = 0;
        for entry in archive.entries().map_err(|_| "store.damaged")? {
            let mut entry = entry.map_err(|_| "store.damaged")?;
            let kind = entry.header().entry_type();
            if kind.is_pax_global_extensions() {
                // "52 comment=<commit>", as `git archive` writes it.
                let mut text = String::new();
                let _ = (&mut entry).take(1024).read_to_string(&mut text);
                let said = text.lines().find_map(|l| l.split_once("comment="));
                comment = said.map(|(_, c)| c.to_owned()).unwrap_or_default();
                continue;
            }
            if kind.is_pax_local_extensions() {
                continue;
            }
            n += 1;
            if n > entries {
                return Err("store.too_big");
            }
            let path = entry.path().map_err(|_| "store.invalid")?.into_owned();
            let Some(path) = clean(path.to_str().ok_or("store.invalid")?)? else {
                continue;
            };
            let kind = match kind {
                k if k.is_file() => Kind::File,
                k if k.is_dir() => Kind::Folder,
                _ => Kind::Other,
            };
            let size = entry.header().size().map_err(|_| "store.damaged")?;
            f(&path, size, kind, &mut entry)?;
        }
        Ok(comment)
    }
    fn each_file(&self, entries: usize, f: Each) -> Result<(), &'static str> {
        let mut pending = vec![(self.path.clone(), String::new(), 0)];
        let mut n = 0;
        while let Some((dir, prefix, depth)) = pending.pop() {
            for entry in fs::read_dir(&dir).map_err(|_| "screens.card_gone")? {
                let entry = entry.map_err(|_| "screens.card_gone")?;
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if hidden(&path) {
                    continue;
                }
                n += 1;
                if n > entries {
                    return Err("store.too_big");
                }
                let inner = format!("{prefix}{name}");
                let kind = entry.file_type().map_err(|_| "screens.card_gone")?;
                if kind.is_dir() {
                    if depth < 16 {
                        pending.push((path, format!("{inner}/"), depth + 1));
                    }
                } else if kind.is_file() {
                    let mut file = fs::File::open(&path).map_err(|_| "screens.card_gone")?;
                    let size = file.metadata().map_err(|_| "screens.card_gone")?.len();
                    f(&inner, size, Kind::File, &mut file)?;
                } else {
                    f(&inner, 0, Kind::Other, &mut io::empty())?;
                }
            }
        }
        Ok(())
    }
    /// Finds `manifest` and reads the `wanted` files beside it (path and
    /// most bytes). A .tar.gz is gone through whole.
    pub fn look(&self, manifest: &str, wanted: &[(&str, u64)]) -> Result<Look, &'static str> {
        let mut all: Vec<(String, u64)> = Vec::new();
        let mut kept: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let comment = self.each(ENTRIES, &mut |path, size, kind, body| {
            if kind != Kind::File {
                return Ok(());
            }
            all.push((path.to_owned(), size));
            // The manifest may come after them: kept by name until then.
            let limit = wanted
                .iter()
                .find(|(name, _)| beside(path, name).is_some_and(|root| depth(root) <= DEPTH))
                .map_or(0, |(_, limit)| *limit);
            if size > 0 && size <= limit && kept.len() < 64 {
                let mut bytes = Vec::with_capacity(size as usize);
                body.take(limit + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "store.damaged")?;
                if bytes.len() as u64 <= limit {
                    kept.insert(path.to_owned(), bytes);
                }
            }
            Ok(())
        })?;
        let root = all
            .iter()
            .filter_map(|(path, _)| beside(path, manifest))
            .filter(|root| depth(root) <= DEPTH)
            .min_by_key(|root| (depth(root), root.to_lowercase()))
            .ok_or("store.invalid")?
            .to_owned();
        let inside = |path: &str| under(path, &root).map(str::to_owned);
        let commit = Some(comment)
            .filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()))
            .unwrap_or_default();
        let top = match root.rsplit('/').next().unwrap_or_default() {
            "" if self.is_folder() => self.name.clone(),
            last => last.to_owned(),
        };
        Ok(Look {
            top,
            commit,
            files: all
                .iter()
                .filter_map(|(path, size)| Some((inside(path)?, *size)))
                .collect(),
            bodies: kept
                .into_iter()
                .filter_map(|(path, body)| Some((inside(&path)?, body)))
                .filter(|(path, _)| wanted.iter().any(|(name, _)| name == path))
                .collect(),
            root,
        })
    }
    /// Copies what `rules` keep of the folder `root` into `into`.
    pub fn unpack(&self, root: &str, into: &Path, rules: &Rules) -> Result<(), &'static str> {
        let mut writer = Writer::new(into, rules);
        self.each(rules.entries, &mut |path, size, kind, body| {
            let Some(relative) = under(path, root) else {
                return Ok(());
            };
            match kind {
                Kind::File => writer.put(relative, size, body),
                Kind::Other if rules.strict => Err("store.invalid"),
                _ => Ok(()),
            }
        })
        .map(|_| ())
    }
}

/// The folder of `path` when it ends in `name` (which may have a folder of
/// its own).
fn beside<'a>(path: &'a str, name: &str) -> Option<&'a str> {
    let root = path.strip_suffix(name)?;
    if root.is_empty() {
        return Some(root);
    }
    root.strip_suffix('/')
}
fn depth(root: &str) -> usize {
    root.split('/').filter(|p| !p.is_empty()).count()
}
fn under<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    if root.is_empty() {
        return Some(path);
    }
    path.strip_prefix(root)?.strip_prefix('/')
}
/// An entry's path with `/` only; `None` is one to pass over. A path that
/// leaves the archive refuses it all.
fn clean(path: &str) -> Result<Option<String>, &'static str> {
    let path = path.replace('\\', "/");
    let mut parts = Vec::new();
    for component in Path::new(&path).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str().ok_or("store.invalid")?),
            Component::CurDir => {}
            _ => return Err("store.invalid"),
        }
    }
    if parts.is_empty() || parts[0] == "__MACOSX" {
        return Ok(None);
    }
    Ok(Some(parts.join("/")))
}

/// A file that ends with an error once `left` bytes were read.
pub(crate) struct Rationed {
    file: fs::File,
    left: Rc<Cell<u64>>,
}
impl Read for Rationed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(left) = self.left.get().checked_sub(buffer.len() as u64) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        self.left.set(left);
        self.file.read(buffer)
    }
}
impl Seek for Rationed {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}
/// A .zip with its index read within its limit, and how much more may be
/// read of it, for the caller to set.
pub(crate) fn open_zip(
    file: fs::File,
) -> Result<(zip::ZipArchive<Rationed>, Rc<Cell<u64>>), &'static str> {
    let left = Rc::new(Cell::new(INDEX_LIMIT));
    let source = Rationed {
        file,
        left: left.clone(),
    };
    let zip = zip::ZipArchive::new(source).map_err(|_| "store.damaged")?;
    Ok((zip, left))
}
