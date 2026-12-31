use archr_io::{read_bytes, Symlinks::Follow};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::IndexError;

#[derive(Debug, Default)]
pub(crate) struct Metadata {
    path: String,
    pub name: String,
    pub image: String,
    pub thumbnail: String,
    pub video: String,
    pub marquee: String,
    /// Text fields only; art paths are resolved by the scan.
    pub details: crate::Details,
    pub favorite: bool,
    pub last_played: Option<u64>,
    pub year: Option<u16>,
    pub players: Option<String>,
}

impl Metadata {
    /// What `self` leaves empty, taken from `other` (the user's gamelist
    /// first, a port's own description after).
    pub(crate) fn fill_from(&mut self, other: Metadata) {
        let take = |mine: &mut String, theirs: String| {
            if mine.is_empty() {
                *mine = theirs;
            }
        };
        take(&mut self.name, other.name);
        take(&mut self.image, other.image);
        take(&mut self.thumbnail, other.thumbnail);
        take(&mut self.video, other.video);
        take(&mut self.marquee, other.marquee);
        take(&mut self.details.description, other.details.description);
        take(&mut self.details.genre, other.details.genre);
        take(&mut self.details.developer, other.details.developer);
        take(&mut self.details.publisher, other.details.publisher);
        self.details.rating = self.details.rating.or(other.details.rating);
        self.year = self.year.or(other.year);
        self.players = self.players.take().or(other.players);
    }
    fn set(&mut self, field: &[u8], text: &str) {
        let text = text.trim();
        match field {
            b"path" => self.path = text.to_owned(),
            b"name" => self.name = text.to_owned(),
            b"image" => self.image = text.to_owned(),
            b"thumbnail" => self.thumbnail = text.to_owned(),
            b"video" => self.video = text.to_owned(),
            b"marquee" => self.marquee = text.to_owned(),
            b"desc" => self.details.description = text.to_owned(),
            b"genre" => self.details.genre = text.to_owned(),
            b"developer" => self.details.developer = text.to_owned(),
            b"publisher" => self.details.publisher = text.to_owned(),
            b"rating" => {
                self.details.rating = text
                    .parse::<f32>()
                    .ok()
                    .filter(|r| *r > 0. && *r <= 1.)
                    .map(|r| (r * 100.).round() as u8)
            }
            b"favorite" => self.favorite = text == "true",
            b"releasedate" => {
                self.details.released = text
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .take(8)
                    .collect();
                self.year = text
                    .get(..4)
                    .and_then(|s| s.parse().ok())
                    .filter(|y| (1000..=9999).contains(y))
            }
            b"players" => {
                self.players = (!text.is_empty()).then(|| text.chars().take(32).collect())
            }
            b"lastplayed" => self.last_played = parse_last_played(text),
            b"playcount" => self.details.playcount = text.trim().parse().unwrap_or(0),
            b"playtime" => self.details.playtime = text.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
}

fn known_field(name: &[u8]) -> bool {
    matches!(
        name,
        b"path"
            | b"name"
            | b"image"
            | b"thumbnail"
            | b"video"
            | b"marquee"
            | b"desc"
            | b"genre"
            | b"developer"
            | b"publisher"
            | b"rating"
            | b"favorite"
            | b"lastplayed"
            | b"playcount"
            | b"playtime"
            | b"releasedate"
            | b"players"
    )
}

/// Stream the complete document before returning any metadata. A parse error
/// discards every entry, including entries preceding the malformed section.
pub(crate) fn load_gamelist(
    system_dir: &Path,
    mapper: &dyn Fn(&Path) -> PathBuf,
) -> Result<HashMap<PathBuf, Metadata>, IndexError> {
    load_list(
        system_dir,
        &system_dir.join("gamelist.xml"),
        32 * 1024 * 1024,
        mapper,
    )
}

/// The `gameinfo.xml` PortMaster puts in each port's folder (a gamelist of
/// that port alone, its paths from the ports folder), for what the ports'
/// own `gamelist.xml` does not say. Hidden folders and PortMaster's own are
/// skipped; at most 1000 folders are looked at.
pub(crate) fn load_port_infos(
    ports_dir: &Path,
    mapper: &dyn Fn(&Path) -> PathBuf,
) -> HashMap<PathBuf, Metadata> {
    let mut entries = HashMap::new();
    let Ok(dir) = std::fs::read_dir(ports_dir) else {
        return entries;
    };
    for entry in dir.flatten().take(1000) {
        let name = entry.file_name();
        let skip = name
            .to_str()
            .is_none_or(|n| n.starts_with('.') || n == "PortMaster");
        if skip || !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let info = entry.path().join("gameinfo.xml");
        if let Ok(found) = load_list(ports_dir, &info, 256 * 1024, mapper) {
            entries.extend(found);
        }
    }
    entries
}

fn load_list(
    system_dir: &Path,
    file: &Path,
    limit: u64,
    mapper: &dyn Fn(&Path) -> PathBuf,
) -> Result<HashMap<PathBuf, Metadata>, IndexError> {
    let source = read_bytes(file, limit, Follow)?;
    let mut reader = Reader::from_reader(source.as_slice());
    reader.config_mut().expand_empty_elements = true;
    reader.config_mut().check_comments = true;
    let mut buffer = Vec::new();
    let mut stack: Vec<Vec<u8>> = Vec::new();
    let mut found_root = false;
    let mut entries = HashMap::new();
    let mut game = Metadata::default();
    let mut text = String::new();

    loop {
        // Only direct children of game records are fields. Unknown subtrees
        // are parsed for validity but never populate metadata.
        let in_game = stack.len() >= 2 && stack[1] == b"game";
        let in_field = in_game && stack.len() == 3 && known_field(&stack[2]);
        match reader.read_event_into(&mut buffer)? {
            Event::Start(element) => {
                for attribute in element.attributes() {
                    attribute
                        .map_err(quick_xml::Error::from)?
                        .decode_and_unescape_value(reader.decoder())?;
                }
                let name = element.name().as_ref().to_vec();
                if stack.is_empty() {
                    if found_root || name != b"gameList" {
                        return Err(IndexError::InvalidGamelist("expected one gameList root"));
                    }
                    found_root = true;
                } else if in_field {
                    return Err(IndexError::InvalidGamelist("expected a text field"));
                } else if stack.len() == 1 && name == b"game" {
                    game = Metadata::default();
                }
                if in_game && stack.len() == 2 {
                    text.clear();
                }
                stack.push(name);
            }
            Event::End(element) => {
                if stack.last().map(Vec::as_slice) != Some(element.name().as_ref()) {
                    return Err(IndexError::InvalidGamelist("unexpected closing tag"));
                }
                if in_field {
                    game.set(&stack[2], &text);
                } else if in_game && stack.len() == 2 && !game.path.is_empty() {
                    if let Some(path) = resolve_path(system_dir, &game.path)
                        .map(|path| mapper(&path))
                        .filter(|path| path.exists())
                        .and_then(|path| game_path_key(&path))
                    {
                        entries.insert(path, std::mem::take(&mut game));
                    }
                }
                stack.pop();
            }
            Event::Text(part) => {
                let part = part.unescape()?;
                if in_field {
                    text.push_str(&part);
                } else if stack.len() <= 1 && !part.trim().is_empty() {
                    return Err(IndexError::InvalidGamelist(
                        "unexpected text outside a record",
                    ));
                }
            }
            Event::CData(part) => {
                let part = part.decode().map_err(quick_xml::Error::from)?;
                if in_field {
                    text.push_str(&part);
                } else if stack.len() <= 1 {
                    return Err(IndexError::InvalidGamelist(
                        "unexpected CDATA outside a record",
                    ));
                }
            }
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_) => {}
            Event::Eof if found_root && stack.is_empty() => return Ok(entries),
            _ => return Err(IndexError::InvalidGamelist("incomplete XML document")),
        }
        buffer.clear();
    }
}

/// What a folder's gamelist says of one game, for who shows names and
/// plays without scanning the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub rom: PathBuf,
    pub name: String,
    pub playcount: u32,
    /// Seconds.
    pub playtime: u64,
    pub last_played: Option<u64>,
}

/// The games in `system_dir`'s gamelist, in no order; none when there is no
/// list or it does not parse. `mapper` turns a path of the list into the
/// real one.
pub fn listed(system_dir: &Path, mapper: &dyn Fn(&Path) -> PathBuf) -> Vec<Listed> {
    let list = load_gamelist(system_dir, mapper).unwrap_or_default();
    list.into_iter()
        .map(|(rom, m)| Listed {
            rom,
            name: m.name,
            playcount: m.details.playcount,
            playtime: m.details.playtime,
            last_played: m.last_played,
        })
        .collect()
}

pub(crate) fn resolve_path(system_dir: &Path, text: &str) -> Option<PathBuf> {
    if text.is_empty() {
        None
    } else if let Some(relative) = text.strip_prefix("~/") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(relative))
    } else {
        Some(system_dir.join(text.strip_prefix("./").unwrap_or(text)))
    }
}

// Normalize spelling, not filesystem identity: symlink aliases can have their
// own gamelist records even when they launch the same underlying ROM.
pub(crate) fn game_path_key(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    Some(normalized)
}

fn parse_last_played(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    if bytes.len() != 15
        || bytes[8] != b'T'
        || !bytes[..8].iter().chain(&bytes[9..]).all(u8::is_ascii_digit)
    {
        return None;
    }
    let year = text[..4].parse::<u64>().ok()?;
    let month = text[4..6].parse::<usize>().ok()?;
    let day = text[6..8].parse::<u64>().ok()?;
    let hour = text[9..11].parse::<u64>().ok()?;
    let minute = text[11..13].parse::<u64>().ok()?;
    let second = text[13..].parse::<u64>().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if year < 1970
        || !(1..=12).contains(&month)
        || day == 0
        || day > month_days[month - 1]
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    // Gregorian leap days before this year, minus those before the Unix epoch.
    let previous = year - 1;
    let leap_days = previous / 4 - previous / 100 + previous / 400 - 477;
    let days =
        (year - 1970) * 365 + leap_days + month_days[..month - 1].iter().sum::<u64>() + day - 1;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}
