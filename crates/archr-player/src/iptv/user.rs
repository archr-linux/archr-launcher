//! The user's IPTV lists (F097), as KPlayer's `load_user_entries` and
//! `user-add-url`: `.m3u`, `.m3u8` and `.txt` files in
//! `/storage/roms/iptv` (the PC share) and the addresses in its
//! `playlists.txt` (`label<TAB>url`, a bare URL labelled by its host;
//! fetched through [`Net::get_user`], 15 min fresh). What the user adds
//! is their responsibility: their lists may name LAN addresses.
use super::{header_epg_urls, host, parse_m3u, xtream, Channel, Source, LIST_LIMIT, MAX_CHANNELS};
use crate::iptv::sources::looks_like_m3u;
use crate::net::Net;
use crate::radio::{clean_text, stream_url};
use archr_scraper::NetError;
use std::fs::{self, File};
use std::io::{Read as _, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// The user's lists folder.
pub const USER_DIR: &str = "/storage/roms/iptv";
/// The addresses' file in it.
pub const PLAYLISTS: &str = "playlists.txt";
/// An address's list younger than this is used without the network
/// (KPlayer's 15 min).
pub const USER_TTL: Duration = Duration::from_secs(15 * 60);
/// The most lists read (files and addresses together).
pub const MAX_USER_LISTS: usize = 32;
/// The longest address kept.
pub const MAX_URL: usize = 2048;
/// The largest `playlists.txt` read.
const PLAYLISTS_LIMIT: u64 = 64 * 1024;
/// The longest label kept.
const MAX_LABEL: usize = 64;

/// How a list read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListState {
    /// Read (its channels may still be none).
    Ok,
    /// An address that did not answer a list and has no copy kept: down,
    /// or larger than [`LIST_LIMIT`].
    Failed,
    /// A provider's panel that refused the account (wrong or expired).
    Refused,
    /// A file larger than [`LIST_LIMIT`]: its first part is read.
    Partial,
}

/// One row of S12f.
#[derive(Clone, Debug, PartialEq)]
pub struct UserList {
    /// The address's label, or the file's name.
    pub label: String,
    /// Where it is: the address's host, or the folder.
    pub origin: String,
    /// Its channels, adult ones not counted.
    pub count: usize,
    /// A file in the folder (else an address of `playlists.txt`).
    pub file: bool,
    /// The address as `playlists.txt` holds it (what S12f edits); None
    /// for a file.
    pub url: Option<String>,
    /// The guides its header names (`url-tvg`): the user's own, read
    /// through [`Net::get_user_valid`].
    pub epg_urls: Vec<String>,
    pub state: ListState,
    /// A provider's panel read through its API ([`xtream`]): its movie and
    /// series categories.
    pub panel: Option<Arc<xtream::Panel>>,
}

/// What one list gave.
struct Read {
    chs: Vec<Channel>,
    epg_urls: Vec<String>,
    state: ListState,
    panel: Option<Arc<xtream::Panel>>,
    origin: String,
}

impl Read {
    fn empty(state: ListState, origin: String) -> Self {
        Read {
            chs: Vec::new(),
            epg_urls: Vec::new(),
            state,
            panel: None,
            origin,
        }
    }
}

/// An address's list: a provider's panel through its API (its M3U when
/// the API does not answer), else the M3U at it. None when cancelled,
/// Err when nothing answered and no copy was kept.
fn read_address(
    net: &Net,
    url: &str,
    label: &str,
    room: usize,
    (refresh, cancel): (bool, &AtomicBool),
    valid: &dyn Fn(&[u8]) -> bool,
) -> Option<Result<Read, ()>> {
    if let Some(account) = xtream::Account::from_url(url) {
        let origin = account.host().to_owned();
        match xtream::read(net, &account, label, room, refresh, cancel) {
            Ok((panel, chs)) => {
                return Some(Ok(Read {
                    chs,
                    panel: Some(Arc::new(panel)),
                    ..Read::empty(ListState::Ok, origin)
                }))
            }
            Err(xtream::Fail::Cancelled) => return None,
            Err(xtream::Fail::Refused) => return Some(Ok(Read::empty(ListState::Refused, origin))),
            // Not a panel's API after all (or it is off): its M3U.
            Err(xtream::Fail::Failed) => {}
        }
    }
    match net.get_user_valid(url, USER_TTL, LIST_LIMIT, refresh, cancel, valid) {
        Ok(got) => Some(Ok(Read {
            chs: parse_m3u(&got.body, Source::User(label.to_owned())),
            epg_urls: header_epg_urls(&got.body),
            ..Read::empty(ListState::Ok, host(url).to_owned())
        })),
        Err(NetError::Cancelled) => None,
        Err(_) => Some(Err(())),
    }
}

/// Every user list with its channels: the addresses of `playlists.txt`
/// first (its order), then the files in name order (as s12f); at most
/// [`MAX_USER_LISTS`] lists and [`MAX_CHANNELS`] channels in all. Entries
/// without a group take the list's name (KPlayer: the file's stem). An
/// address that fails with no copy kept is listed with no channels
/// ([`ListState::Failed`]); a provider's panel is read through its API
/// ([`xtream`]); a file past [`LIST_LIMIT`] gives its first part
/// ([`ListState::Partial`]). Blocking (the addresses): call it on
/// [`crate::net::Jobs`]; `refresh` (Y) skips the fresh copies; a cancel
/// stops at the next list.
pub fn user_lists(
    dir: &Path,
    net: &Net,
    refresh: bool,
    cancel: &AtomicBool,
) -> Vec<(UserList, Vec<Channel>)> {
    let mut out: Vec<(UserList, Vec<Channel>)> = Vec::new();
    let mut total = 0usize;
    // Keeps a list; the room left for the next ones' channels.
    let mut push = |out: &mut Vec<(UserList, Vec<Channel>)>,
                    label: String,
                    url: Option<String>,
                    read: Read,
                    group: &str| {
        let mut chs = read.chs;
        chs.truncate(MAX_CHANNELS - total);
        total += chs.len();
        for c in chs.iter_mut().filter(|c| c.group.is_empty()) {
            c.group = group.to_owned();
        }
        let count = chs.iter().filter(|c| !c.adult).count();
        out.push((
            UserList {
                label,
                origin: read.origin,
                count,
                file: url.is_none(),
                url,
                epg_urls: read.epg_urls,
                state: read.state,
                panel: read.panel,
            },
            chs,
        ));
        MAX_CHANNELS - total
    };
    let mut room = MAX_CHANNELS;
    for (label, url) in addresses(dir) {
        if out.len() >= MAX_USER_LISTS || cancel.load(Ordering::SeqCst) {
            return out;
        }
        let read = match read_address(net, &url, &label, room, (refresh, cancel), &looks_like_m3u) {
            None => return out,
            Some(Ok(read)) => read,
            Some(Err(())) => Read::empty(ListState::Failed, host(&url).to_owned()),
        };
        let group = label.clone();
        room = push(&mut out, label, Some(url), read, &group);
    }
    let shown = dir.display().to_string();
    for path in list_files(dir) {
        if out.len() >= MAX_USER_LISTS {
            break;
        }
        // A file past the limit gives its first part, not nothing.
        let Some((text, whole)) = File::open(&path).ok().and_then(|f| read_head(f).ok()) else {
            continue;
        };
        let name = |s: Option<&std::ffi::OsStr>| {
            s.map(|n| clean_text(&n.to_string_lossy()))
                .unwrap_or_default()
        };
        let label = name(path.file_name());
        let stem = name(path.file_stem()).replace('_', " ");
        // A file holding only an address (a provider's link saved from a
        // notepad) is that list, read like a playlists.txt line; a single
        // stream, or an address that fails, stays the one channel it names.
        if let Some(url) = sole_link(&text) {
            match read_address(net, &url, &label, room, (refresh, cancel), &is_channel_list) {
                None => return out,
                Some(Ok(read)) => {
                    room = push(&mut out, label, None, read, stem.trim());
                    continue;
                }
                Some(Err(())) => {}
            }
        }
        let state = if whole {
            ListState::Ok
        } else {
            ListState::Partial
        };
        let read = Read {
            chs: parse_m3u(&text, Source::User(label.clone())),
            epg_urls: header_epg_urls(&text),
            ..Read::empty(state, shown.clone())
        };
        room = push(&mut out, label, None, read, stem.trim());
    }
    out
}

/// The first [`LIST_LIMIT`] bytes of `file`, and whether that is all of
/// it; a cut last line is dropped (its entry with it).
fn read_head(file: File) -> std::io::Result<(Vec<u8>, bool)> {
    let mut text = Vec::new();
    file.take(LIST_LIMIT + 1).read_to_end(&mut text)?;
    if text.len() as u64 <= LIST_LIMIT {
        return Ok((text, true));
    }
    text.truncate(LIST_LIMIT as usize);
    let end = text.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    text.truncate(end);
    Ok((text, false))
}

/// The one address of a list file that holds nothing else (an `#EXTM3U`
/// header aside): http(s), not a media file by its name. None when the
/// file has any other line, an `#EXTINF` included.
fn sole_link(text: &[u8]) -> Option<String> {
    let mut found = None;
    for line in String::from_utf8_lossy(text).lines() {
        let line = line.trim().trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.eq_ignore_ascii_case("#EXTM3U") {
            continue;
        }
        if line.starts_with('#') || found.is_some() {
            return None;
        }
        found = Some(address(line)?);
    }
    let url = found?;
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let media = [
        ".ts", ".mp4", ".mkv", ".mp3", ".aac", ".flv", ".avi", ".mpd",
    ];
    (!media.iter().any(|e| path.ends_with(e))).then_some(url)
}

/// A list of channels, not an HLS playlist (whose `#EXT-X-` tags make it
/// one stream).
fn is_channel_list(body: &[u8]) -> bool {
    let head = &body[..body.len().min(64 * 1024)];
    looks_like_m3u(body) && !head.windows(6).any(|w| w == b"#EXT-X")
}

/// The list files of `dir` in name order: regular, not hidden, `.m3u`,
/// `.m3u8` or `.txt`, not `playlists.txt` nor `readme.txt`.
fn list_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            !name.starts_with('.')
                && name != PLAYLISTS
                && name != "readme.txt"
                && [".m3u", ".m3u8", ".txt"].iter().any(|e| name.ends_with(e))
        })
        .collect();
    files.sort();
    files
}

/// `playlists.txt`'s (label, url) pairs: comments and bad lines skipped,
/// a repeated address kept once.
fn addresses(dir: &Path) -> Vec<(String, String)> {
    let bytes = File::open(dir.join(PLAYLISTS))
        .and_then(|f| archr_io::read_bounded(&f, PLAYLISTS_LIMIT))
        .unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (label, url) = line.split_once('\t').unwrap_or(("", line));
        let Some(url) = address(url) else {
            continue;
        };
        if out.iter().any(|(_, u)| *u == url) {
            continue;
        }
        out.push((label_for(label, &url), url));
    }
    out
}

/// A playable address the user may keep: http(s), at most [`MAX_URL`].
fn address(url: &str) -> Option<String> {
    stream_url(url).filter(|u| u.len() <= MAX_URL)
}

/// `label` without control characters, at most [`MAX_LABEL`]
/// characters; the address's host when empty.
fn label_for(label: &str, url: &str) -> String {
    let label: String = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_LABEL)
        .collect();
    if label.is_empty() {
        host(url).to_owned()
    } else {
        label
    }
}

/// Adds the address `url` to `dir`'s `playlists.txt` (s12g's Salvar),
/// making the folder when missing; http(s) only, at most [`MAX_URL`]
/// characters, no space or control character. The same address again
/// is Ok without a second line; Err when it is refused, when the file
/// already holds [`MAX_USER_LISTS`] addresses, or on a write error. The
/// file is written through a temporary file renamed over it.
pub fn add_url(dir: &Path, label: &str, url: &str) -> Result<(), String> {
    let url = typed_address(url)?;
    let existing = addresses(dir);
    if existing.iter().any(|(_, u)| *u == url) {
        return Ok(());
    }
    if existing.len() >= MAX_USER_LISTS {
        return Err("too many lists".into());
    }
    let mut text = playlists_text(dir);
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&label_for(label, &url));
    text.push('\t');
    text.push_str(&url);
    text.push('\n');
    write_playlists(dir, &text)
}

/// Changes the list at address `old` (S12f's Editar endereço, Renomear)
/// to `label` and `url`, in its place; the other lines and comments stay
/// as they are. An empty label is the address's host. Err "invalid
/// address" as [`add_url`], "already listed" when `url` is another
/// list's, "not found" when no line holds `old`, or a write error.
pub fn edit_url(dir: &Path, old: &str, label: &str, url: &str) -> Result<(), String> {
    let url = typed_address(url)?;
    if url != old && addresses(dir).iter().any(|(_, u)| *u == url) {
        return Err("already listed".into());
    }
    let text = playlists_text(dir);
    let mut out = String::with_capacity(text.len() + url.len());
    let mut found = false;
    for line in text.lines() {
        if line_address(line).as_deref() == Some(old) {
            // A repeated line of the same address goes with the first.
            if !found {
                out.push_str(&label_for(label, &url));
                out.push('\t');
                out.push_str(&url);
                out.push('\n');
            }
            found = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !found {
        return Err("not found".into());
    }
    write_playlists(dir, &out)
}

/// Takes the list at address `url` out of `playlists.txt` (S12f's
/// Apagar): every line holding it; comments and the other lines stay.
/// Err "not found" when none holds it, or a write error.
pub fn remove_url(dir: &Path, url: &str) -> Result<(), String> {
    let text = playlists_text(dir);
    let mut out = String::with_capacity(text.len());
    let mut found = false;
    for line in text.lines() {
        if line_address(line).as_deref() == Some(url) {
            found = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !found {
        return Err("not found".into());
    }
    write_playlists(dir, &out)
}

/// An address as typed (S12g): trimmed, http(s), at most [`MAX_URL`]
/// characters, no space or control character.
fn typed_address(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.chars().any(char::is_control) {
        return Err("invalid address".into());
    }
    address(url).ok_or_else(|| "invalid address".into())
}

/// The address a `playlists.txt` line holds, as [`addresses`] reads it.
fn line_address(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    address(line.split_once('\t').map_or(line, |(_, url)| url))
}

/// `playlists.txt` as it is (empty when missing).
fn playlists_text(dir: &Path) -> String {
    File::open(dir.join(PLAYLISTS))
        .and_then(|f| archr_io::read_bounded(&f, PLAYLISTS_LIMIT))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

/// Writes `playlists.txt` through a temporary file renamed over it,
/// making the folder when missing.
fn write_playlists(dir: &Path, text: &str) -> Result<(), String> {
    if text.len() as u64 > PLAYLISTS_LIMIT {
        return Err("too many lists".into());
    }
    let path = dir.join(PLAYLISTS);
    let written = fs::create_dir_all(dir).and_then(|()| {
        let tmp = dir.join(".playlists.txt.tmp");
        let done = File::create(&tmp)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&tmp, &path));
        if done.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        done
    });
    written.map_err(|e| e.to_string())
}
