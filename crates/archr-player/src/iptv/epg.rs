//! The programme guide (F094): XMLTV files read as a stream, gzipped or
//! not, keeping only the channels of the loaded lists and the programmes
//! from 2 h before now to 24 h after, with hard bounds on everything (the
//! inflated size, one XML node, channels, programmes, titles): a guide
//! file that gunzips to gigabytes or holds a 100 MB text node is refused
//! with flat memory. Matching after KPlayer's `iptv_fetch.py` (`cmd_epg`,
//! kaiaum01, GPL-2.0): the channel's `tvg-id` first, then its name, both
//! normalised (no accents, no "TV"/"HD"-like words, letters and digits
//! only); a guide name that contains the list's name also matches (the
//! guide says "São Paulo/SP Record News" for "Record News").
//!
//! Sources ([`sources`]): the lists' own `url-tvg` first, then KPlayer's
//! two Brazilian files, the second only when the first fails (as KPlayer
//! does). The full grid (S12c) is beyond KPlayer's now/next.
use super::{Channel, MAX_CHANNELS};
use crate::net::Net;
use crate::radio::{clean_text, fold, stream_url};
use archr_scraper::NetError;
use quick_xml::events::{BytesStart, Event};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A guide younger than this is used without the network (F094).
pub const EPG_TTL: Duration = Duration::from_secs(3 * 3600);
/// The largest guide file downloaded (F094, KPlayer's 32 MiB).
pub const EPG_DOWNLOAD: u64 = 32 * 1024 * 1024;
/// The most bytes read out of one guide (after gunzip): past this the
/// guide is refused.
pub const EPG_INFLATED: u64 = 128 * 1024 * 1024;
/// The largest single XML node (a tag, a text, a comment): past this the
/// guide is refused, so one node never fills the memory.
pub const EPG_MAX_NODE: u64 = 64 * 1024;
/// Programmes are kept up to this far after now...
pub const EPG_WINDOW: Duration = Duration::from_secs(24 * 3600);
/// ...and from this far before it.
pub const EPG_BACK: Duration = Duration::from_secs(2 * 3600);
/// The most programmes one guide keeps, all channels together.
pub const EPG_MAX_PROGRAMMES: usize = 50_000;
/// The most guide files read in one load.
pub const EPG_MAX_SOURCES: usize = 8;
/// The longest title kept, in characters.
pub const MAX_TITLE: usize = 160;
/// KPlayer's two guides (paridade.md §2.4); the second stands in for the
/// first when it fails.
pub const EPG_BR_URLS: [&str; 2] = [
    "https://epgshare01.online/epgshare01/epg_ripper_BR1.xml.gz",
    "https://www.open-epg.com/files/brazil1.xml.gz",
];

/// The longest guide name tried for a list's name inside it.
const MAX_NAME_SCAN: usize = 64;
/// The shortest list name looked for inside a guide name.
const MIN_INSIDE: usize = 3;
/// Display names read per `<channel>`.
const MAX_NAMES: usize = 8;
/// Bytes of one text gathered (a title, a display name).
const MAX_TEXT: usize = 1024;
/// Read buffer behind gunzip.
const INFLATE_BUF: usize = 64 * 1024;

const TOO_LARGE: &str = "guide too large";
const NODE_TOO_LARGE: &str = "guide node too large";

/// One programme of a channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programme {
    pub start: SystemTime,
    pub stop: SystemTime,
    pub title: String,
}

#[derive(Clone, Copy, Debug)]
struct Match {
    chan: usize,
    /// The key equals a guide name (else it was found inside one).
    exact: bool,
    /// The length of the guide name it was found in: the shortest wins
    /// ("Band" is "SP Band", not "SP Band Sports").
    span: usize,
}

/// The programmes of the loaded lists' channels, each channel's sorted by
/// start and without overlaps.
#[derive(Debug, Default)]
pub struct Guide {
    chans: Vec<Vec<Programme>>,
    /// A channel's key ([`key_for`]) → its programmes.
    by_key: HashMap<String, Match>,
}

/// The guide parse's state for the node being read.
enum In {
    Out,
    Channel,
    DisplayName,
    Programme,
    Title,
}

impl Guide {
    /// Reads an XMLTV guide from `reader` (gzip is recognised by its
    /// magic), keeping the channels whose key is in `wanted` ([`wanted`])
    /// and the programmes from `now - 2 h` to `now + 24 h`, at most
    /// [`EPG_MAX_PROGRAMMES`]. Blocking: call it on a worker. Malformed
    /// XML ends the reading with what was read; more than
    /// [`EPG_INFLATED`] bytes or a node over [`EPG_MAX_NODE`] is an error.
    pub fn parse(
        mut reader: impl BufRead,
        wanted: &HashSet<String>,
        now: SystemTime,
    ) -> Result<Guide, String> {
        let gz = reader
            .fill_buf()
            .map(|b| b.starts_with(&[0x1f, 0x8b]))
            .unwrap_or(false);
        let source: Box<dyn BufRead + '_> = if gz {
            Box::new(BufReader::with_capacity(
                INFLATE_BUF,
                flate2::bufread::MultiGzDecoder::new(reader),
            ))
        } else {
            Box::new(reader)
        };
        let mut xml = quick_xml::Reader::from_reader(Bounded {
            inner: source,
            total: 0,
            node: 0,
        });
        xml.config_mut().check_end_names = false;
        let mut p = Parse {
            wanted,
            from: now.checked_sub(EPG_BACK).unwrap_or(UNIX_EPOCH),
            to: now + EPG_WINDOW,
            guide: Guide::default(),
            ids: HashMap::new(),
            last: None,
            kept: 0,
            state: In::Out,
            id: String::new(),
            names: Vec::new(),
            text: String::new(),
            prog: None,
            title: None,
        };
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let event = xml.read_event_into(&mut buf);
            xml.get_mut().node = 0;
            match event {
                Ok(Event::Eof) => break,
                Ok(Event::Start(e)) => p.start(&e, false),
                Ok(Event::Empty(e)) => p.start(&e, true),
                Ok(Event::End(e)) => p.end(e.local_name().as_ref()),
                Ok(Event::Text(t)) => {
                    let text = t.unescape().map(|s| s.into_owned());
                    p.text(&text.unwrap_or_else(|_| String::from_utf8_lossy(&t).into_owned()));
                }
                Ok(Event::CData(c)) => p.text(&String::from_utf8_lossy(&c)),
                Ok(_) => {}
                Err(quick_xml::Error::Io(e)) => {
                    let msg = e.to_string();
                    if msg == TOO_LARGE || msg == NODE_TOO_LARGE {
                        return Err(msg);
                    }
                    log::info!("Archer Player: guide read stopped: {msg}");
                    break;
                }
                Err(e) => {
                    log::info!("Archer Player: guide is malformed, kept what was read: {e}");
                    break;
                }
            }
        }
        let mut guide = p.guide;
        guide.tidy();
        Ok(guide)
    }

    /// The programme on at `at` and the one after it, for `ch`.
    pub fn now_next(
        &self,
        ch: &Channel,
        at: SystemTime,
    ) -> (Option<&Programme>, Option<&Programme>) {
        let progs = self.of(ch);
        let i = progs.partition_point(|p| p.start <= at);
        let now = i.checked_sub(1).map(|j| &progs[j]).filter(|p| p.stop > at);
        (now, progs.get(i))
    }

    /// `ch`'s programmes that overlap `from..to` (S12c's rows).
    pub fn window(&self, ch: &Channel, from: SystemTime, to: SystemTime) -> &[Programme] {
        let progs = self.of(ch);
        let lo = progs.partition_point(|p| p.stop <= from);
        let hi = progs.partition_point(|p| p.start < to).max(lo);
        &progs[lo..hi]
    }

    /// Programmes kept, all channels together.
    pub fn programmes(&self) -> usize {
        self.chans.iter().map(Vec::len).sum()
    }

    /// Nothing kept.
    pub fn is_empty(&self) -> bool {
        self.chans.iter().all(Vec::is_empty)
    }

    /// Takes the channels of `other` this guide does not have (or has
    /// only through a name found inside a guide name), within
    /// [`EPG_MAX_PROGRAMMES`]: the earlier source wins.
    pub fn absorb(&mut self, mut other: Guide) {
        let mut room = EPG_MAX_PROGRAMMES.saturating_sub(self.programmes());
        let mut moved: HashMap<usize, usize> = HashMap::new();
        let mut keys: Vec<(String, Match)> = other.by_key.drain().collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        for (key, m) in keys {
            let take = match self.by_key.get(&key) {
                None => true,
                Some(mine) => !mine.exact && m.exact,
            };
            if !take {
                continue;
            }
            let chan = match moved.get(&m.chan) {
                Some(&c) => c,
                None => {
                    let progs = std::mem::take(&mut other.chans[m.chan]);
                    if progs.is_empty() || progs.len() > room || self.chans.len() >= MAX_CHANNELS {
                        continue;
                    }
                    room -= progs.len();
                    self.chans.push(progs);
                    moved.insert(m.chan, self.chans.len() - 1);
                    self.chans.len() - 1
                }
            };
            self.by_key.insert(key, Match { chan, ..m });
        }
    }

    fn of(&self, ch: &Channel) -> &[Programme] {
        key_for(ch)
            .iter()
            .filter_map(|k| self.by_key.get(k))
            .map(|m| self.chans[m.chan].as_slice())
            .find(|p| !p.is_empty())
            .unwrap_or(&[])
    }

    /// Each channel's programmes by start, overlaps out (the earlier
    /// one stays), the spare room given back.
    fn tidy(&mut self) {
        for progs in &mut self.chans {
            progs.sort_by_key(|p| p.start);
            let mut last_stop = UNIX_EPOCH;
            progs.retain(|p| {
                let keep = p.start >= last_stop;
                if keep {
                    last_stop = p.stop;
                }
                keep
            });
            progs.shrink_to_fit();
        }
    }
}

/// The parse's working state.
struct Parse<'w> {
    wanted: &'w HashSet<String>,
    from: SystemTime,
    to: SystemTime,
    guide: Guide,
    /// A guide channel id → its programmes' index (wanted ids only).
    ids: HashMap<String, usize>,
    /// The last programme's channel and what it resolved to (programmes
    /// come in runs of one channel).
    last: Option<(String, Option<usize>)>,
    kept: usize,
    state: In,
    id: String,
    names: Vec<String>,
    text: String,
    /// The programme being read, when it is kept: channel, start, stop.
    prog: Option<(usize, SystemTime, SystemTime)>,
    title: Option<String>,
}

impl Parse<'_> {
    fn start(&mut self, e: &BytesStart, empty: bool) {
        match (&self.state, e.local_name().as_ref()) {
            (In::Out, b"channel") => {
                self.id = attr(e, b"id").unwrap_or_default();
                self.names.clear();
                self.state = In::Channel;
                if empty {
                    self.end(b"channel");
                }
            }
            (In::Channel, b"display-name") if !empty => {
                self.text.clear();
                self.state = In::DisplayName;
            }
            (In::Out, b"programme") => {
                self.prog = self.programme(e);
                self.title = None;
                self.state = In::Programme;
                if empty {
                    self.end(b"programme");
                }
            }
            (In::Programme, b"title") if !empty && self.title.is_none() && self.prog.is_some() => {
                self.text.clear();
                self.state = In::Title;
            }
            _ => {}
        }
    }

    fn text(&mut self, t: &str) {
        if matches!(self.state, In::DisplayName | In::Title) && self.text.len() < MAX_TEXT {
            let room = MAX_TEXT - self.text.len();
            let mut cut = t.len().min(room);
            while !t.is_char_boundary(cut) {
                cut -= 1;
            }
            self.text.push_str(&t[..cut]);
        }
    }

    fn end(&mut self, name: &[u8]) {
        match (&self.state, name) {
            (In::DisplayName, b"display-name") => {
                if self.names.len() < MAX_NAMES {
                    self.names.push(std::mem::take(&mut self.text));
                }
                self.state = In::Channel;
            }
            (In::Channel, b"channel") => {
                self.channel();
                self.state = In::Out;
            }
            (In::Title, b"title") => {
                let title: String = clean_text(&self.text).chars().take(MAX_TITLE).collect();
                self.title = Some(title);
                self.state = In::Programme;
            }
            (In::Programme, b"programme") => {
                if let (Some((chan, start, stop)), Some(title)) =
                    (self.prog.take(), self.title.take())
                {
                    if !title.is_empty() && self.kept < EPG_MAX_PROGRAMMES {
                        self.guide.chans[chan].push(Programme { start, stop, title });
                        self.kept += 1;
                    }
                }
                self.state = In::Out;
            }
            _ => {}
        }
    }

    /// A `<channel>` read whole: its id and display names against the
    /// wanted keys.
    fn channel(&mut self) {
        let id = std::mem::take(&mut self.id);
        let mut found: Vec<(String, bool, usize)> = Vec::new();
        let keys: Vec<String> = std::iter::once(norm(&id))
            .chain(self.names.iter().map(|n| norm(n)))
            .filter(|k| !k.is_empty())
            .collect();
        for k in &keys {
            if self.wanted.contains(k) {
                found.push((k.clone(), true, k.len()));
            }
        }
        for k in &keys {
            inside(k, self.wanted, &mut found);
        }
        if found.is_empty() {
            return;
        }
        let Some(chan) = self.chan_for(&id) else {
            return;
        };
        for (key, exact, span) in found {
            let new = Match { chan, exact, span };
            let m = self.guide.by_key.entry(key).or_insert(new);
            if (exact && !m.exact) || (!exact && !m.exact && span < m.span) {
                *m = new;
            }
        }
    }

    /// The index of guide channel `id`, made when new (within
    /// [`MAX_CHANNELS`]).
    fn chan_for(&mut self, id: &str) -> Option<usize> {
        if let Some(&c) = self.ids.get(id) {
            return Some(c);
        }
        if self.guide.chans.len() >= MAX_CHANNELS || id.len() > 256 {
            return None;
        }
        self.guide.chans.push(Vec::new());
        let c = self.guide.chans.len() - 1;
        self.ids.insert(id.to_owned(), c);
        self.last = None;
        Some(c)
    }

    /// A `<programme>`'s channel, start and stop when it is kept: a
    /// wanted channel, in the window, start before stop.
    fn programme(&mut self, e: &BytesStart) -> Option<(usize, SystemTime, SystemTime)> {
        if self.kept >= EPG_MAX_PROGRAMMES {
            return None;
        }
        let cid = attr(e, b"channel")?;
        let chan = match &self.last {
            Some((last, c)) if *last == cid => *c,
            _ => {
                let c = match self.ids.get(&cid) {
                    Some(&c) => Some(c),
                    None => {
                        // A programme of a channel the guide never
                        // described: by its id alone (KPlayer).
                        let key = norm(&cid);
                        if self.wanted.contains(&key) {
                            let c = self.chan_for(&cid);
                            if let Some(c) = c {
                                let span = key.len();
                                self.guide.by_key.entry(key).or_insert(Match {
                                    chan: c,
                                    exact: true,
                                    span,
                                });
                            }
                            c
                        } else {
                            None
                        }
                    }
                };
                self.last = Some((cid, c));
                c
            }
        }?;
        let start = parse_time(&attr(e, b"start")?)?;
        let stop = parse_time(&attr(e, b"stop")?)?;
        (start < stop && stop > self.from && start < self.to).then_some((chan, start, stop))
    }
}

/// Every wanted key found inside the guide name `k` (at most its first
/// [`MAX_NAME_SCAN`] characters), not already found.
fn inside(k: &str, wanted: &HashSet<String>, found: &mut Vec<(String, bool, usize)>) {
    let cuts: Vec<usize> = k
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(k.len()))
        .take(MAX_NAME_SCAN + 1)
        .collect();
    for i in 0..cuts.len() {
        for j in i + MIN_INSIDE..cuts.len() {
            let part = &k[cuts[i]..cuts[j]];
            if part.len() < k.len()
                && wanted.contains(part)
                && !found.iter().any(|(f, ..)| f == part)
            {
                found.push((part.to_owned(), false, k.len()));
            }
        }
    }
}

/// An attribute's value, unescaped (lossy when not UTF-8).
fn attr(e: &BytesStart, name: &[u8]) -> Option<String> {
    let a = e
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)?;
    Some(match a.unescape_value() {
        Ok(v) => v.into_owned(),
        Err(_) => String::from_utf8_lossy(&a.value).into_owned(),
    })
}

/// The guide's reader with its bounds: [`EPG_INFLATED`] bytes in all and
/// [`EPG_MAX_NODE`] bytes per node (the parse sets `node` back to zero
/// after each one); past either, reading fails.
struct Bounded<R> {
    inner: R,
    total: u64,
    node: u64,
}

impl<R: BufRead> Read for Bounded<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = {
            let have = self.fill_buf()?;
            let n = have.len().min(out.len());
            out[..n].copy_from_slice(&have[..n]);
            n
        };
        self.consume(n);
        Ok(n)
    }
}

impl<R: BufRead> BufRead for Bounded<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.total > EPG_INFLATED {
            return Err(io::Error::other(TOO_LARGE));
        }
        if self.node > EPG_MAX_NODE {
            return Err(io::Error::other(NODE_TOO_LARGE));
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.total += n as u64;
        self.node += n as u64;
        self.inner.consume(n);
    }
}

/// An XMLTV time (`YYYYMMDDhhmmss` and an optional `±hhmm`; no offset
/// is UTC, as KPlayer reads it).
pub fn parse_time(s: &str) -> Option<SystemTime> {
    let s = s.trim();
    let digits = s.get(..14)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |a: usize, b: usize| digits[a..b].parse::<i64>().ok();
    let (y, mo, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    let (h, mi, se) = (n(8, 10)?, n(10, 12)?, n(12, 14)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let rest = s[14..].trim();
    let offset = if rest.is_empty() {
        0
    } else {
        let (sign, hm) = match rest.as_bytes()[0] {
            b'+' => (1, &rest[1..]),
            b'-' => (-1, &rest[1..]),
            _ => return None,
        };
        if hm.len() != 4 || !hm.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let oh: i64 = hm[..2].parse().ok()?;
        let om: i64 = hm[2..].parse().ok()?;
        sign * (oh * 3600 + om * 60)
    };
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se - offset;
    u64::try_from(secs)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's
/// `days_from_civil`).
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Words that say nothing about which channel it is (KPlayer's
/// `_norm_epg_key`).
const NOISE: [&str; 11] = [
    "fhd", "uhd", "hd", "sd", "4k", "h265", "hevc", "br", "brasil", "tv", "canal",
];

/// A name or id for matching: folded, notes in brackets out, KPlayer's
/// noise words out ("ao vivo" too), letters and digits only.
pub fn norm(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut depth = 0u32;
    for c in fold(text).chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => plain.push(c),
            _ if depth == 0 => plain.push(' '),
            _ => {}
        }
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < words.len() {
        if words[i] == "ao" && words.get(i + 1) == Some(&"vivo") {
            i += 2;
            continue;
        }
        if !NOISE.contains(&words[i]) {
            out.push_str(words[i]);
        }
        i += 1;
    }
    out
}

/// `ch`'s keys in KPlayer's matching order: its `tvg-id` (without
/// iptv-org's `@feed`), then its name; empty ones left out.
pub fn key_for(ch: &Channel) -> Vec<String> {
    let mut keys = Vec::with_capacity(2);
    if let Some(id) = &ch.tvg_id {
        let id = id.split('@').next().unwrap_or("");
        keys.push(norm(id));
    }
    let name = norm(&ch.name);
    if !keys.contains(&name) {
        keys.push(name);
    }
    keys.retain(|k| !k.is_empty());
    keys
}

/// The keys of all `chs`, for [`Guide::parse`].
pub fn wanted(chs: &[Channel]) -> HashSet<String> {
    chs.iter().flat_map(key_for).collect()
}

/// The guides to read: the lists' own (`url-tvg`, http(s) only, once
/// each), then KPlayer's two; at most [`EPG_MAX_SOURCES`].
pub fn sources(list_header_urls: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for url in list_header_urls.iter().filter_map(|u| stream_url(u)) {
        if !out.contains(&url) && out.len() < EPG_MAX_SOURCES - EPG_BR_URLS.len() {
            out.push(url);
        }
    }
    out.extend(EPG_BR_URLS.iter().map(|u| u.to_string()));
    out
}

/// An answer that can be a guide: gzip, or XML naming `<tv` early (a
/// captive portal's HTML is not).
pub fn looks_like_xmltv(body: &[u8]) -> bool {
    body.starts_with(&[0x1f, 0x8b]) || body[..body.len().min(4096)].windows(3).any(|w| w == b"<tv")
}

/// A loaded guide.
#[derive(Debug, Default)]
pub struct Loaded {
    pub guide: Guide,
    /// Some guide came from an older copy.
    pub stale: bool,
}

/// Reads every guide in order into one: `user` (guides named by the
/// user's own files, which may be on the LAN: `Net::get_user_valid`),
/// then `remote` ([`sources`]: `Net::get_valid`, internal addresses
/// refused). Each through [`Net`]'s cache ([`EPG_TTL`] fresh, older copy
/// on failure); KPlayer's second guide only when its first fails.
/// Blocking: call it on [`crate::net::Jobs`]. Err when cancelled or when
/// no guide answered nor was kept.
pub fn load(
    net: &Net,
    user: &[String],
    remote: &[String],
    wanted: &HashSet<String>,
    now: SystemTime,
    refresh: bool,
    cancel: &AtomicBool,
) -> Result<Loaded, String> {
    let mut out = Loaded::default();
    let mut answered = 0;
    let mut br_done = false;
    let urls = user
        .iter()
        .map(|u| (u, true))
        .chain(remote.iter().map(|u| (u, false)));
    for (url, mine) in urls.take(EPG_MAX_SOURCES) {
        if br_done && url == EPG_BR_URLS[1] {
            continue;
        }
        let got = if mine {
            net.get_user_valid(
                url,
                EPG_TTL,
                EPG_DOWNLOAD,
                refresh,
                cancel,
                &looks_like_xmltv,
            )
        } else {
            net.get_valid(
                url,
                EPG_TTL,
                EPG_DOWNLOAD,
                refresh,
                cancel,
                &looks_like_xmltv,
            )
        };
        let fetched = match got {
            Ok(f) => f,
            Err(NetError::Cancelled) => return Err("cancelled".into()),
            Err(_) => {
                log::info!("Archer Player: a guide is unreachable");
                continue;
            }
        };
        match Guide::parse(io::Cursor::new(fetched.body), wanted, now) {
            Ok(guide) => {
                answered += 1;
                out.stale |= fetched.stale;
                br_done |= url == EPG_BR_URLS[0];
                out.guide.absorb(guide);
            }
            Err(e) => log::info!("Archer Player: a guide was refused: {e}"),
        }
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("cancelled".into());
        }
    }
    if answered == 0 {
        return Err("no guide".into());
    }
    Ok(out)
}
