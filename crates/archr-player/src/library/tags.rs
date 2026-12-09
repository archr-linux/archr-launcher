//! Tags for one file (F034, F035): lofty reads ID3v2.2/2.3/2.4, ID3v1,
//! Vorbis comments (FLAC, OGG, Opus), MP4 atoms and RIFF INFO, without the
//! pictures (they are read only when shown, Task 9). Whatever cannot be
//! read falls back to the file name, so every entry has a title.
use super::scan::AUDIO;
use lofty::config::ParseOptions;
use lofty::file::FileType;
use lofty::prelude::*;
use lofty::probe::Probe;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// What the index keeps of a file's tags.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub track: Option<u16>,
    /// The first genre the tags name (ID3v1 numbers as their names).
    pub genre: Option<String>,
    /// The year of the recording date (1-9999).
    pub year: Option<u16>,
    /// Whole seconds.
    pub duration: Option<u32>,
    /// An embedded picture was seen (ID3v2 APIC/PIC, FLAC PICTURE); for
    /// the other formats it is only known once the picture is read.
    pub has_picture: bool,
    pub has_lyrics: bool,
}

impl Tags {
    /// No tags: the file name without its extension is the title.
    pub fn from_name(path: &Path) -> Self {
        Tags {
            title: name_title(path),
            ..Tags::default()
        }
    }
}

/// The title a file shows when it has none: the stem, lossy for names
/// that are not UTF-8.
pub fn name_title(path: &Path) -> String {
    let stem = path.file_stem().or(path.file_name());
    stem.map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Files with an extension lofty has no reader for (Matroska, AVI, ...)
/// are not opened: lofty would search them for an MPEG frame, end to end.
const MP4_VIDEO: [&str; 3] = ["mp4", "m4v", "mov"];
/// What lofty may read of one file beyond its ID3v2 tag: enough for every
/// header it needs, and a stop for the frame search in a file that is not
/// what its name says (it would read a 20 MB file five times over).
const READ_BUDGET: u64 = 2 * 1024 * 1024;
/// lofty seeks a lot and every seek drops the read buffer: small reads
/// keep a 7 MB MP3 to about 12 KB read instead of 90 KB.
const READ_CHUNK: usize = 1024;

/// Reads the tags of `path`; never fails, never reads the whole file.
pub fn read_tags(path: &Path) -> Tags {
    let mut tags = Tags::from_name(path);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !AUDIO.contains(&ext.as_str()) && !MP4_VIDEO.contains(&ext.as_str()) {
        return tags;
    }
    // lofty reads every Ogg page for the duration; the last page says it.
    let ogg = ext == "ogg" || ext == "opus";
    // Pictures are found by their headers; the bodies of big ID3v2 ones
    // become holes lofty skips without reading them.
    let (has_picture, holes) = match ext.as_str() {
        "mp3" | "aac" | "flac" => pictures(path).unwrap_or_default(),
        _ => (false, Vec::new()),
    };
    tags.has_picture = has_picture;
    let file = match open(path, !ogg, &holes, OpenFor::Tags) {
        Ok(file) => file,
        // lofty refuses an MP4 with no audio track (a silent clip) while
        // reading its properties; its tags are still there.
        Err(_) if MP4_VIDEO.contains(&ext.as_str()) => {
            match open(path, false, &holes, OpenFor::Tags) {
                Ok(file) => file,
                Err(e) => {
                    log::debug!("tags of {}: {e}", path.display());
                    return tags;
                }
            }
        }
        Err(e) => {
            log::debug!("tags of {}: {e}", path.display());
            return tags;
        }
    };
    let secs = if ogg {
        ogg_duration(path).ok().flatten().unwrap_or(0)
    } else {
        file.properties().duration().as_secs()
    };
    if secs > 0 {
        tags.duration = Some(secs.min(u64::from(u32::MAX)) as u32);
    }
    // The primary tag first (ID3v2 over ID3v1, ...), then the others for
    // whatever the first one lacks.
    let mut all: Vec<&lofty::tag::Tag> = file.tags().iter().collect();
    if let Some(primary) = file.primary_tag() {
        all.retain(|t| t.tag_type() != primary.tag_type());
        all.insert(0, primary);
    }
    let mut title = None;
    for tag in all {
        title = title.or_else(|| clean(tag.title().as_deref()));
        tags.artist = tags.artist.or_else(|| clean(tag.artist().as_deref()));
        tags.album = tags.album.or_else(|| clean(tag.album().as_deref()));
        tags.track = tags.track.or_else(|| {
            tag.track()
                .filter(|&t| t > 0)
                .map(|t| t.min(u32::from(u16::MAX)) as u16)
        });
        tags.genre = tags
            .genre
            .or_else(|| clean(tag.genre().as_deref()).map(genre_name));
        tags.year = tags.year.or_else(|| {
            tag.year()
                .filter(|y| (1..=9999).contains(y))
                .map(|y| y as u16)
        });
        tags.has_lyrics |= tag
            .get_string(&ItemKey::Lyrics)
            .is_some_and(|l| !l.trim().is_empty());
    }
    if let Some(title) = title {
        tags.title = title;
    }
    tags
}

/// Formats whose files carry a sample depth of their own (FLAC, WAV,
/// ALAC in M4A, AIFF, WavPack, Monkey's Audio). Lossy ones (MP3, AAC,
/// Vorbis, Opus) have none: their decoders give float samples.
const DEPTH: [&str; 7] = ["flac", "wav", "m4a", "aif", "aiff", "wv", "ape"];

/// Bits per sample the file stores (its STREAMINFO, `fmt ` chunk, ALAC
/// atom ...), not what a decoder turns it into: FFmpeg decodes a 24-bit
/// FLAC as s32. None for lossy formats and files lofty cannot read; reads
/// the headers only (no tags, no pictures) within the read budget.
pub fn bit_depth(path: &Path) -> Option<u8> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !DEPTH.contains(&ext.as_str()) {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let budget = READ_BUDGET + id3v2_size(&mut file).unwrap_or(0);
    file.seek(SeekFrom::Start(0)).ok()?;
    let reader = BufReader::with_capacity(
        READ_CHUNK,
        Budget {
            file,
            pos: 0,
            left: budget,
            holes: Vec::new(),
        },
    );
    let probe = match FileType::from_path(path) {
        Some(ty) => Probe::with_file_type(reader, ty),
        None => Probe::new(reader),
    };
    let options = ParseOptions::new()
        .read_tags(false)
        .read_cover_art(false)
        .read_properties(true);
    let file = probe.options(options).guess_file_type().ok()?.read().ok()?;
    file.properties().bit_depth().filter(|b| *b > 0)
}

/// A genre as a name: ID3's numbers ("13", "(13)") become the ID3v1
/// list's names; anything else is kept.
fn genre_name(genre: String) -> String {
    let number = genre
        .strip_prefix('(')
        .and_then(|g| g.strip_suffix(')'))
        .unwrap_or(&genre);
    match number.parse::<usize>() {
        Ok(n) if n < lofty::id3::v1::GENRES.len() => lofty::id3::v1::GENRES[n].to_owned(),
        _ => genre,
    }
}

/// What lofty is opened for.
#[derive(Clone, Copy)]
enum OpenFor {
    /// Tags only, pictures skipped.
    Tags,
    /// Tags and pictures of at most this many bytes each.
    Pictures(u64),
}

/// lofty over a reader with a budget, pictures skipped unless asked for.
fn open(
    path: &Path,
    properties: bool,
    holes: &[(u64, u64)],
    purpose: OpenFor,
) -> lofty::error::Result<lofty::file::TaggedFile> {
    let mut file = File::open(path)?;
    let extra = match purpose {
        OpenFor::Tags => 0,
        // Base64 in Ogg comments: 4 bytes for every 3.
        OpenFor::Pictures(max) => max / 3 * 4 + 4,
    };
    let budget = READ_BUDGET + extra + id3v2_size(&mut file).unwrap_or(0);
    file.seek(SeekFrom::Start(0))?;
    let reader = BufReader::with_capacity(
        READ_CHUNK,
        Budget {
            file,
            pos: 0,
            left: budget,
            holes: holes.to_vec(),
        },
    );
    let probe = match FileType::from_path(path) {
        Some(ty) => Probe::with_file_type(reader, ty),
        None => Probe::new(reader),
    };
    let options = ParseOptions::new()
        .read_cover_art(matches!(purpose, OpenFor::Pictures(_)))
        .read_properties(properties);
    probe.options(options).guess_file_type()?.read()
}

/// A file that reads as ended once `left` bytes were read, and reads
/// zeros, without touching the disk, inside `holes` (byte ranges lofty
/// only skips over: picture bodies).
struct Budget {
    file: File,
    pos: u64,
    left: u64,
    holes: Vec<(u64, u64)>,
}

impl Read for Budget {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let pos = self.pos;
        let mut n = buf.len() as u64;
        if let Some(&(_, end)) = self.holes.iter().find(|h| h.0 <= pos && pos < h.1) {
            let n = n.min(end - pos) as usize;
            buf[..n].fill(0);
            self.pos = self.file.seek(SeekFrom::Start(pos + n as u64))?;
            return Ok(n);
        }
        if let Some(next) = self.holes.iter().map(|h| h.0).filter(|&a| a > pos).min() {
            n = n.min(next - pos);
        }
        let n = n.min(self.left) as usize;
        let got = self.file.read(&mut buf[..n])?;
        self.left -= got as u64;
        self.pos += got as u64;
        Ok(got)
    }
}

impl Seek for Budget {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.pos = self.file.seek(to)?;
        Ok(self.pos)
    }
}

/// The size of the ID3v2 tag at the start, header included.
fn id3v2_size(f: &mut File) -> std::io::Result<u64> {
    let mut head = [0u8; 10];
    f.read_exact(&mut head)?;
    Ok(if &head[..3] == b"ID3" {
        10 + synchsafe(&head[6..10])
    } else {
        0
    })
}

/// Duration of an Ogg Vorbis or Opus file from the first page (the rate)
/// and the last page's granule position: two small reads.
fn ogg_duration(path: &Path) -> std::io::Result<Option<u64>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut head = vec![0u8; len.min(4096) as usize];
    f.read_exact(&mut head)?;
    let find = |hay: &[u8], what: &[u8]| hay.windows(what.len()).position(|w| w == what);
    let le16 = |b: &[u8], at: usize| b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let le32 = |b: &[u8], at: usize| {
        b.get(at..at + 4)
            .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    let (rate, skip) = if let Some(p) = find(&head, b"OpusHead") {
        (48_000u64, u64::from(le16(&head, p + 10).unwrap_or(0)))
    } else if let Some(p) = find(&head, b"\x01vorbis") {
        (u64::from(le32(&head, p + 12).unwrap_or(0)), 0)
    } else {
        return Ok(None);
    };
    if rate == 0 {
        return Ok(None);
    }
    // The last page is usually a few KB; a 64 KB page is the most Ogg allows.
    for tail_len in [8 * 1024, 64 * 1024 + 300] {
        let tail_len = len.min(tail_len);
        let mut tail = vec![0u8; tail_len as usize];
        f.seek(SeekFrom::Start(len - tail_len))?;
        f.read_exact(&mut tail)?;
        let mut end = tail.len();
        while let Some(p) = tail[..end].windows(4).rposition(|w| w == b"OggS") {
            if let Some(g) = tail.get(p + 6..p + 14) {
                let granule = i64::from_le_bytes(g.try_into().unwrap_or([0xff; 8]));
                if granule >= 0 {
                    return Ok(Some((granule as u64).saturating_sub(skip) / rate));
                }
            }
            end = p;
        }
        if tail_len == len {
            break;
        }
    }
    Ok(None)
}

fn clean(value: Option<&str>) -> Option<String> {
    let v = value?.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!v.is_empty()).then(|| v.to_string())
}

/// ID3v2 pictures from this size on are skipped as holes.
const HOLE_MIN: u64 = 64 * 1024;

/// Whether `path` has an embedded picture (by the headers alone), and the
/// byte ranges of large ID3v2 picture bodies lofty may skip.
fn pictures(path: &Path) -> std::io::Result<(bool, Vec<(u64, u64)>)> {
    let spans = picture_spans(path)?;
    let holes = spans
        .iter()
        .filter(|s| s.format != PicFormat::Flac && s.hole && s.len >= HOLE_MIN)
        .map(|s| (s.start, s.start + s.len))
        .collect();
    Ok((!spans.is_empty(), holes))
}

/// The kind of frame or block an embedded picture sits in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PicFormat {
    /// ID3v2.3/2.4 APIC: encoding, MIME, type, description, data.
    Apic,
    /// ID3v2.2 PIC: encoding, 3-letter format, type, description, data.
    Pic,
    /// FLAC PICTURE block (the same layout Vorbis comments carry).
    Flac,
}

/// Where one embedded picture's body sits in the file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PicSpan {
    pub format: PicFormat,
    pub start: u64,
    pub len: u64,
    /// The body is on disk as it is read (no unsynchronisation,
    /// compression, encryption or grouping), so it can be read directly.
    pub plain: bool,
    /// Inside a tag that is not unsynchronised as a whole: lofty may skip
    /// it as a hole.
    hole: bool,
}

/// Walks the ID3v2 frame headers and the FLAC metadata block headers,
/// seeking over the bodies, and lists the pictures. A few hundred bytes
/// are read whatever the pictures' size.
pub(crate) fn picture_spans(path: &Path) -> std::io::Result<Vec<PicSpan>> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 10];
    f.read_exact(&mut head)?;
    let mut at = 0u64;
    let mut spans = Vec::new();
    if &head[..3] == b"ID3" {
        // A tag-level unsynchronised tag is not read as it sits on disk.
        let tag_plain = head[5] & 0x80 == 0;
        let version = head[3];
        let size = synchsafe(&head[6..10]);
        let end = 10 + size;
        let mut pos = 10u64;
        if head[5] & 0x40 != 0 && version >= 3 {
            let mut ext = [0u8; 4];
            f.seek(SeekFrom::Start(pos))?;
            f.read_exact(&mut ext)?;
            pos += if version == 4 {
                synchsafe(&ext)
            } else {
                4 + u64::from(u32::from_be_bytes(ext))
            };
        }
        let (id_len, header_len) = if version == 2 { (3, 6) } else { (4, 10) };
        for _ in 0..512 {
            if pos + header_len > end {
                break;
            }
            let mut fh = [0u8; 10];
            f.seek(SeekFrom::Start(pos))?;
            f.read_exact(&mut fh[..header_len as usize])?;
            if fh[0] == 0 {
                break; // padding
            }
            let body = match version {
                2 => u64::from(u32::from_be_bytes([0, fh[3], fh[4], fh[5]])),
                3 => u64::from(u32::from_be_bytes([fh[4], fh[5], fh[6], fh[7]])),
                _ => synchsafe(&fh[4..8]),
            };
            let id = &fh[..id_len];
            if id == b"APIC" || id == b"PIC" {
                let (a, b) = (pos + header_len, pos + header_len + body);
                // Frame flags: 2.3 compression/encryption/grouping, 2.4
                // grouping/compression/encryption/unsync/data length.
                let frame_plain = match version {
                    2 => true,
                    3 => fh[9] & 0xe0 == 0,
                    _ => fh[9] & 0x4f == 0,
                };
                spans.push(PicSpan {
                    format: if version == 2 {
                        PicFormat::Pic
                    } else {
                        PicFormat::Apic
                    },
                    start: a,
                    len: body,
                    plain: tag_plain && frame_plain && b <= end,
                    hole: tag_plain && b <= end,
                });
            }
            pos += header_len + body;
        }
        // A FLAC file may carry an ID3v2 tag before "fLaC".
        at = end;
        f.seek(SeekFrom::Start(at))?;
        if f.read_exact(&mut head[..4]).is_err() {
            return Ok(spans);
        }
    }
    if &head[..4] != b"fLaC" {
        return Ok(spans);
    }
    let mut pos = at + 4;
    for _ in 0..128 {
        let mut bh = [0u8; 4];
        f.seek(SeekFrom::Start(pos))?;
        if f.read_exact(&mut bh).is_err() {
            break;
        }
        let len = u64::from(u32::from_be_bytes([0, bh[1], bh[2], bh[3]]));
        if bh[0] & 0x7f == 6 {
            spans.push(PicSpan {
                format: PicFormat::Flac,
                start: pos + 4,
                len,
                plain: true,
                hole: false,
            });
        }
        if bh[0] & 0x80 != 0 {
            break; // last block
        }
        pos += 4 + len;
    }
    Ok(spans)
}

/// The embedded lyrics (ID3v2 USLT/ULT in Latin-1, UTF-16 or UTF-8,
/// Vorbis LYRICS, MP4 ©lyr), as lofty decodes them; pictures skipped.
pub(crate) fn read_lyrics(path: &Path) -> Option<String> {
    let ext = lower_ext(path);
    if !AUDIO.contains(&ext.as_str()) {
        return None;
    }
    let holes = match ext.as_str() {
        "mp3" | "aac" | "flac" => pictures(path).map(|p| p.1).unwrap_or_default(),
        _ => Vec::new(),
    };
    let file = open(path, false, &holes, OpenFor::Tags)
        .map_err(|e| log::debug!("lyrics of {}: {e}", path.display()))
        .ok()?;
    let mut all: Vec<&lofty::tag::Tag> = file.tags().iter().collect();
    if let Some(primary) = file.primary_tag() {
        all.retain(|t| t.tag_type() != primary.tag_type());
        all.insert(0, primary);
    }
    all.into_iter()
        .filter_map(|t| t.get_string(&ItemKey::Lyrics))
        .find(|l| !l.trim().is_empty())
        .map(str::to_string)
}

/// The embedded front cover (else the first picture) as lofty reads it,
/// for the formats whose pictures cannot be read in place (Ogg Vorbis and
/// Opus comments, unsynchronised ID3v2 frames). At most `max_bytes` of
/// picture; lofty may read that much (base64 in Ogg: 4/3 of it) beyond the
/// usual budget, never the whole file.
pub(crate) fn lofty_picture(path: &Path, max_bytes: usize) -> Option<Vec<u8>> {
    let file = open(path, false, &[], OpenFor::Pictures(max_bytes as u64))
        .map_err(|e| log::debug!("picture of {}: {e}", path.display()))
        .ok()?;
    let pictures = file
        .tags()
        .iter()
        .flat_map(|t| t.pictures())
        .filter(|p| !p.data().is_empty() && p.data().len() <= max_bytes);
    let mut first = None;
    for p in pictures {
        if p.pic_type() == lofty::picture::PictureType::CoverFront {
            return Some(p.data().to_vec());
        }
        first = first.or(Some(p));
    }
    first.map(|p| p.data().to_vec())
}

fn lower_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn synchsafe(b: &[u8]) -> u64 {
    b.iter()
        .fold(0u64, |acc, &x| (acc << 7) | u64::from(x & 0x7f))
}
