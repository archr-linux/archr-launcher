//! The text editor's buffer (Task 9, used by S40h): load and save with the
//! file's encoding and line endings preserved, edits, selection, undo/redo
//! and find/replace. No drawing and no UI text here: the screen reads the
//! state (`encoding_changed`, `dirty`, `SaveError`) and words it.
//!
//! * Lines are `Vec<String>` (Unicode, no line terminator); `Pos.col` counts
//!   chars. Lines are always joined with `\n` inside the buffer; the file's
//!   own ending (`Eol`) is applied on save.
//! * Windows-1252 goes through a fixed 256-entry table. The five bytes 1252
//!   leaves undefined (0x81 0x8D 0x8F 0x90 0x9D) map to U+0081 etc., so any
//!   byte string round-trips exactly.
//! * `goto` takes a 0-based line; the "go to line N" dialog subtracts 1.
//! * `PAGE` is how many lines PageUp/PageDown move.

use std::collections::VecDeque;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Largest file the editor opens.
pub const MAX_FILE: u64 = 2 << 20;
/// Lines moved by PageUp/PageDown.
pub const PAGE: usize = 10;
/// Undo is capped at this many steps...
pub const UNDO_STEPS: usize = 500;
/// ...or this many bytes of stored text, oldest dropped first.
pub const UNDO_BYTES: usize = 4 << 20;

const BINARY_SNIFF: usize = 8 << 10;
const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Cp1252,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    CrLf,
}

#[derive(Debug)]
pub enum LoadError {
    TooBig(u64),
    Binary,
    Io(String),
}

#[derive(Debug)]
pub enum SaveError {
    /// Size or mtime differ from what was loaded (or the target appeared).
    /// The UI asks "O arquivo mudou no disco: Substituir / Cancelar".
    ChangedOnDisk,
    Io(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    WordLeft,
    WordRight,
}

// --- Windows-1252 -----------------------------------------------------

/// 0x80..=0x9F of Windows-1252. The undefined five keep their C1 code point.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

fn cp1252_char(b: u8) -> char {
    match b {
        0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

fn cp1252_byte(c: char) -> Option<u8> {
    let u = c as u32;
    if u < 0x80 || (0xA0..=0xFF).contains(&u) {
        return Some(u as u8);
    }
    CP1252_HIGH
        .iter()
        .position(|&h| h == c)
        .map(|i| 0x80 + i as u8)
}

// --- helpers ----------------------------------------------------------

fn nchars(s: &str) -> usize {
    s.chars().count()
}

fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map_or(s.len(), |(i, _)| i)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn fold(c: char, case: bool) -> char {
    if case {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Char columns where the (already folded) `needle` starts in `line`.
fn matches_in(line: &str, needle: &[char], case: bool) -> Vec<usize> {
    let hay: Vec<char> = line.chars().map(|c| fold(c, case)).collect();
    if needle.is_empty() || hay.len() < needle.len() {
        return Vec::new();
    }
    (0..=hay.len() - needle.len())
        .filter(|&i| hay[i..i + needle.len()] == *needle)
        .collect()
}

fn end_of(at: Pos, text: &str) -> Pos {
    match text.rfind('\n') {
        None => Pos {
            line: at.line,
            col: at.col + nchars(text),
        },
        Some(i) => Pos {
            line: at.line + text.matches('\n').count(),
            col: nchars(&text[i + 1..]),
        },
    }
}

#[derive(Clone, Debug)]
struct Edit {
    at: Pos,
    removed: String,
    inserted: String,
    before: Pos,
    after: Pos,
    /// A single typed character: may merge with the next one.
    typing: bool,
    /// Unique per state change; `dirty` compares the top id to the saved one.
    id: u64,
}

impl Edit {
    fn cost(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    mtime: Option<SystemTime>,
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    Some(Stamp {
        size: m.len(),
        mtime: m.modified().ok(),
    })
}

pub struct Buffer {
    lines: Vec<String>,
    cursor: Pos,
    anchor: Option<Pos>,
    want_col: Option<usize>,
    undo: VecDeque<Edit>,
    undo_bytes: usize,
    redo: Vec<Edit>,
    /// The last edit was a typed char and nothing moved since.
    group_open: bool,
    /// Id of the top undo step when the file was loaded/saved (0 = none).
    saved: u64,
    next_id: u64,
    encoding: Encoding,
    encoding_changed: bool,
    eol: Eol,
    final_newline: bool,
    stamp: Option<(PathBuf, Stamp)>,
}

impl Buffer {
    fn blank() -> Buffer {
        Buffer {
            lines: vec![String::new()],
            cursor: Pos::default(),
            anchor: None,
            want_col: None,
            undo: VecDeque::new(),
            undo_bytes: 0,
            redo: Vec::new(),
            group_open: false,
            saved: 0,
            next_id: 1,
            encoding: Encoding::Utf8,
            encoding_changed: false,
            eol: Eol::Lf,
            final_newline: false,
            stamp: None,
        }
    }

    /// A UTF-8 buffer from text (also detects EOL and the final newline).
    pub fn from_text(text: &str) -> Buffer {
        let mut b = Buffer::blank();
        b.set_text(text);
        b
    }

    fn set_text(&mut self, text: &str) {
        let crlf = text.matches("\r\n").count();
        let lf = text.matches('\n').count() - crlf;
        self.eol = if crlf > lf { Eol::CrLf } else { Eol::Lf };
        self.final_newline = text.ends_with('\n');
        // Strip '\r' only from lines that end with '\n'; a lone CR at the
        // very end of the file stays (byte-exact round trip).
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let n = lines.len();
        for l in &mut lines[..n - 1] {
            if l.ends_with('\r') {
                l.pop();
            }
        }
        if self.final_newline {
            lines.pop();
        }
        self.lines = lines;
    }

    pub fn load(path: &Path) -> Result<Buffer, LoadError> {
        let io = |e: std::io::Error| LoadError::Io(e.to_string());
        let meta = fs::metadata(path).map_err(io)?;
        if !meta.is_file() {
            return Err(LoadError::Io("não é um arquivo comum".into()));
        }
        if meta.len() > MAX_FILE {
            return Err(LoadError::TooBig(meta.len()));
        }
        let bytes = fs::read(path).map_err(io)?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(LoadError::TooBig(bytes.len() as u64));
        }
        if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
            return Err(LoadError::Binary);
        }
        let mut b = Buffer::blank();
        let text = match std::str::from_utf8(&bytes) {
            Ok(s) => match s.strip_prefix('\u{FEFF}') {
                Some(rest) => {
                    b.encoding = Encoding::Utf8Bom;
                    rest.to_string()
                }
                None => s.to_string(),
            },
            Err(_) => {
                b.encoding = Encoding::Cp1252;
                bytes.iter().map(|&x| cp1252_char(x)).collect()
            }
        };
        b.set_text(&text);
        b.stamp = Some((
            path.to_path_buf(),
            Stamp {
                size: meta.len(),
                mtime: meta.modified().ok(),
            },
        ));
        Ok(b)
    }

    // --- save ----------------------------------------------------------

    fn encode(&mut self) -> Vec<u8> {
        let nl = match self.eol {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
        };
        let mut text = self.lines.join(nl);
        if self.final_newline {
            text.push_str(nl);
        }
        if self.encoding == Encoding::Cp1252 {
            match text.chars().map(cp1252_byte).collect::<Option<Vec<u8>>>() {
                Some(v) => return v,
                None => {
                    self.encoding = Encoding::Utf8;
                    self.encoding_changed = true;
                }
            }
        }
        let mut out = Vec::with_capacity(text.len() + 3);
        if self.encoding == Encoding::Utf8Bom {
            out.extend_from_slice(BOM);
        }
        out.extend_from_slice(text.as_bytes());
        out
    }

    /// Where a save of `path` writes (a symlink's target) and its folder.
    fn target_of(path: &Path) -> Result<(PathBuf, PathBuf), SaveError> {
        let io = |what: &str, e: std::io::Error| SaveError::Io(format!("{what}: {e}"));
        // Write through a symlink instead of replacing it.
        let target = match fs::symlink_metadata(path) {
            Ok(m) if m.file_type().is_symlink() => {
                fs::canonicalize(path).map_err(|e| io("link quebrado", e))?
            }
            _ => path.to_path_buf(),
        };
        let parent = match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        if !parent.is_dir() {
            return Err(SaveError::Io(format!(
                "a pasta não existe: {}",
                parent.display()
            )));
        }
        Ok((target, parent))
    }

    /// What [`Buffer::save`] would refuse before writing anything: the
    /// folder missing (`Io`), or (unless `force`) the file changed on disk
    /// since the load (`ChangedOnDisk`). The editor asks this before it
    /// keeps a `.bak`, so a refused save leaves the older copy alone.
    pub fn check_save(&self, path: &Path, force: bool) -> Result<(), SaveError> {
        let (target, _) = Self::target_of(path)?;
        if !force {
            let now = stamp_of(&target);
            let known = self
                .stamp
                .as_ref()
                .filter(|(p, _)| p == path)
                .map(|(_, s)| *s);
            // A loaded file that vanished or changed, or an existing file
            // that is not the one loaded, asks first. A new file does not.
            if (known.is_some() || now.is_some()) && now != known {
                return Err(SaveError::ChangedOnDisk);
            }
        }
        Ok(())
    }

    /// Writes a temp file in the same folder, fsyncs it, copies mode and
    /// owner, renames it over `path` and refreshes the stamp. Unless
    /// `force`, a target whose size/mtime differ from the load (or that was
    /// not the loaded file) gives `ChangedOnDisk`.
    pub fn save(&mut self, path: &Path, force: bool) -> Result<(), SaveError> {
        let io = |what: &str, e: std::io::Error| SaveError::Io(format!("{what}: {e}"));
        self.check_save(path, force)?;
        let (target, parent) = Self::target_of(path)?;
        let existing = fs::metadata(&target).ok();
        let bytes = self.encode();
        // New files: 0o666 so the umask applies. Existing: 0o600 until the
        // original mode is copied over.
        let create_mode = if existing.is_some() { 0o600 } else { 0o666 };
        let mut tmp = parent.join(format!(".arq_edit_{}", std::process::id()));
        let mut file = None;
        for n in 0..32 {
            if n > 0 {
                tmp = parent.join(format!(".arq_edit_{}_{n}", std::process::id()));
            }
            // create_new never follows a symlink planted at the temp name.
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(create_mode)
                .open(&tmp)
            {
                Ok(f) => {
                    file = Some(f);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io("não foi possível criar o arquivo temporário", e)),
            }
        }
        let Some(mut f) = file else {
            return Err(SaveError::Io(
                "não foi possível criar o arquivo temporário".into(),
            ));
        };
        // vfat/exFAT and unprivileged users cannot chown/chmod: not errors.
        let soft = |e: &std::io::Error| {
            matches!(
                e.raw_os_error(),
                Some(libc::EPERM)
                    | Some(libc::EINVAL)
                    | Some(libc::ENOSYS)
                    | Some(libc::EOPNOTSUPP)
            )
        };
        let result = (|| -> Result<(), SaveError> {
            if let Some(m) = &existing {
                // Owner first: chown clears setuid/setgid, chmod restores.
                let r = unsafe { libc::fchown(f.as_raw_fd(), m.uid(), m.gid()) };
                if r != 0 {
                    let e = std::io::Error::last_os_error();
                    if !soft(&e) {
                        return Err(io("falha ao copiar o dono", e));
                    }
                }
                let mode = m.permissions().mode() & 0o7777;
                if let Err(e) = f.set_permissions(fs::Permissions::from_mode(mode)) {
                    if !soft(&e) {
                        return Err(io("falha ao copiar as permissões", e));
                    }
                }
            }
            f.write_all(&bytes).map_err(|e| io("falha ao gravar", e))?;
            f.sync_all().map_err(|e| io("falha ao sincronizar", e))?;
            fs::rename(&tmp, &target).map_err(|e| io("falha ao substituir o arquivo", e))
        })();
        drop(f);
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        // Make the rename itself durable.
        if let Ok(d) = fs::File::open(&parent) {
            let _ = d.sync_all();
        }
        self.stamp = stamp_of(&target).map(|s| (path.to_path_buf(), s));
        self.saved = self.top_id();
        self.group_open = false;
        Ok(())
    }

    // --- text plumbing --------------------------------------------------

    fn clamp(&self, p: Pos) -> Pos {
        let line = p.line.min(self.lines.len() - 1);
        Pos {
            line,
            col: p.col.min(nchars(&self.lines[line])),
        }
    }

    fn text_range(&self, a: Pos, b: Pos) -> String {
        if a.line == b.line {
            let l = &self.lines[a.line];
            return l[byte_at(l, a.col)..byte_at(l, b.col)].to_string();
        }
        let first = &self.lines[a.line];
        let mut out = first[byte_at(first, a.col)..].to_string();
        for l in &self.lines[a.line + 1..b.line] {
            out.push('\n');
            out.push_str(l);
        }
        out.push('\n');
        let last = &self.lines[b.line];
        out.push_str(&last[..byte_at(last, b.col)]);
        out
    }

    /// Replaces `a..b` (ordered) with `ins`; returns where the insertion ends.
    fn splice(&mut self, a: Pos, b: Pos, ins: &str) -> Pos {
        let head = self.lines[a.line][..byte_at(&self.lines[a.line], a.col)].to_string();
        let tail = self.lines[b.line][byte_at(&self.lines[b.line], b.col)..].to_string();
        let joined = format!("{head}{ins}{tail}");
        let new: Vec<String> = joined.split('\n').map(str::to_string).collect();
        self.lines.splice(a.line..=b.line, new);
        end_of(a, ins)
    }

    fn push_undo(&mut self, e: Edit) {
        self.undo_bytes += e.cost();
        self.undo.push_back(e);
        self.enforce_cap();
    }

    fn top_id(&self) -> u64 {
        self.undo.back().map_or(0, |e| e.id)
    }

    fn fresh_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn enforce_cap(&mut self) {
        while self.undo.len() > 1 && (self.undo.len() > UNDO_STEPS || self.undo_bytes > UNDO_BYTES)
        {
            if let Some(old) = self.undo.pop_front() {
                self.undo_bytes -= old.cost();
            }
        }
    }

    /// The one edit path: records undo, moves the cursor to the end of the
    /// inserted text, clears the selection.
    fn edit(&mut self, a: Pos, b: Pos, ins: &str, typing: bool) {
        if a == b && ins.is_empty() {
            return;
        }
        let removed = self.text_range(a, b);
        let before = self.cursor;
        let end = self.splice(a, b, ins);
        if self.encoding == Encoding::Cp1252 && ins.chars().any(|c| cp1252_byte(c).is_none()) {
            self.encoding = Encoding::Utf8;
            self.encoding_changed = true;
        }
        self.redo.clear();
        let merged = typing
            && self.group_open
            && self
                .undo
                .back()
                .is_some_and(|l| l.typing && l.after == a && before == a);
        if merged {
            let id = self.fresh_id();
            if let Some(last) = self.undo.back_mut() {
                last.inserted.push_str(ins);
                last.after = end;
                last.id = id;
            }
            self.undo_bytes += ins.len();
            self.enforce_cap();
        } else {
            let id = self.fresh_id();
            self.push_undo(Edit {
                id,
                at: a,
                removed,
                inserted: ins.to_string(),
                before,
                after: end,
                typing,
            });
        }
        self.group_open = typing;
        self.cursor = end;
        self.anchor = None;
        self.want_col = None;
    }

    // --- editing --------------------------------------------------------

    pub fn insert(&mut self, s: &str) {
        let s = s.replace('\r', "");
        if s.is_empty() {
            return;
        }
        let typing = nchars(&s) == 1 && s != "\n" && self.selection().is_none();
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        self.edit(a, b, &s, typing);
    }

    /// Splits the line at the cursor, copying the indentation to its left.
    pub fn newline(&mut self) {
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        let indent: String = self.lines[a.line]
            .chars()
            .take(a.col)
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.edit(a, b, &format!("\n{indent}"), false);
    }

    pub fn backspace(&mut self) {
        if let Some((a, b)) = self.selection() {
            return self.edit(a, b, "", false);
        }
        let c = self.cursor;
        let a = if c.col > 0 {
            Pos {
                line: c.line,
                col: c.col - 1,
            }
        } else if c.line > 0 {
            Pos {
                line: c.line - 1,
                col: nchars(&self.lines[c.line - 1]),
            }
        } else {
            return;
        };
        self.edit(a, c, "", false);
    }

    pub fn delete(&mut self) {
        if let Some((a, b)) = self.selection() {
            return self.edit(a, b, "", false);
        }
        let c = self.cursor;
        let b = if c.col < nchars(&self.lines[c.line]) {
            Pos {
                line: c.line,
                col: c.col + 1,
            }
        } else if c.line + 1 < self.lines.len() {
            Pos {
                line: c.line + 1,
                col: 0,
            }
        } else {
            return;
        };
        self.edit(c, b, "", false);
    }

    // --- cursor and selection ---------------------------------------------

    pub fn move_to(&mut self, p: Pos, select: bool) {
        let p = self.clamp(p);
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = p;
        self.group_open = false;
        self.want_col = None;
    }

    pub fn step(&mut self, dir: Dir, select: bool) {
        // A plain Left/Right with a selection collapses it to that edge.
        if !select {
            if let Some((a, b)) = self.selection() {
                match dir {
                    Dir::Left => return self.move_to(a, false),
                    Dir::Right => return self.move_to(b, false),
                    _ => {}
                }
            }
        }
        let c = self.cursor;
        let last = self.lines.len() - 1;
        let len_of = |s: &Self, i: usize| nchars(&s.lines[i]);
        let vertical = matches!(dir, Dir::Up | Dir::Down | Dir::PageUp | Dir::PageDown);
        let want = if vertical {
            self.want_col.unwrap_or(c.col)
        } else {
            0
        };
        let to = match dir {
            Dir::Left if c.col > 0 => Pos {
                line: c.line,
                col: c.col - 1,
            },
            Dir::Left if c.line > 0 => Pos {
                line: c.line - 1,
                col: len_of(self, c.line - 1),
            },
            Dir::Left => c,
            Dir::Right if c.col < len_of(self, c.line) => Pos {
                line: c.line,
                col: c.col + 1,
            },
            Dir::Right if c.line < last => Pos {
                line: c.line + 1,
                col: 0,
            },
            Dir::Right => c,
            Dir::Up | Dir::PageUp => {
                let n = if dir == Dir::Up { 1 } else { PAGE };
                if c.line == 0 {
                    Pos { line: 0, col: 0 }
                } else {
                    Pos {
                        line: c.line.saturating_sub(n),
                        col: want,
                    }
                }
            }
            Dir::Down | Dir::PageDown => {
                let n = if dir == Dir::Down { 1 } else { PAGE };
                if c.line == last {
                    Pos {
                        line: last,
                        col: len_of(self, last),
                    }
                } else {
                    Pos {
                        line: (c.line + n).min(last),
                        col: want,
                    }
                }
            }
            Dir::Home => Pos {
                line: c.line,
                col: 0,
            },
            Dir::End => Pos {
                line: c.line,
                col: len_of(self, c.line),
            },
            Dir::WordLeft => {
                let cs: Vec<char> = self.lines[c.line].chars().collect();
                let mut i = c.col;
                if i == 0 {
                    let to = if c.line > 0 {
                        Pos {
                            line: c.line - 1,
                            col: len_of(self, c.line - 1),
                        }
                    } else {
                        c
                    };
                    return self.move_to(to, select);
                }
                while i > 0 && !is_word(cs[i - 1]) {
                    i -= 1;
                }
                while i > 0 && is_word(cs[i - 1]) {
                    i -= 1;
                }
                Pos {
                    line: c.line,
                    col: i,
                }
            }
            Dir::WordRight => {
                let cs: Vec<char> = self.lines[c.line].chars().collect();
                let mut i = c.col;
                if i >= cs.len() {
                    let to = if c.line < last {
                        Pos {
                            line: c.line + 1,
                            col: 0,
                        }
                    } else {
                        c
                    };
                    return self.move_to(to, select);
                }
                while i < cs.len() && is_word(cs[i]) {
                    i += 1;
                }
                while i < cs.len() && !is_word(cs[i]) {
                    i += 1;
                }
                Pos {
                    line: c.line,
                    col: i,
                }
            }
        };
        self.move_to(to, select);
        if vertical {
            self.want_col = Some(want);
        }
    }

    /// The selection, ordered, or `None` when empty.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        if a == self.cursor {
            return None;
        }
        Some(if a < self.cursor {
            (a, self.cursor)
        } else {
            (self.cursor, a)
        })
    }

    pub fn selected_text(&self) -> String {
        self.selection()
            .map(|(a, b)| self.text_range(a, b))
            .unwrap_or_default()
    }

    /// Removes and returns the selection ("" when there is none).
    pub fn cut(&mut self) -> String {
        match self.selection() {
            Some((a, b)) => {
                let t = self.text_range(a, b);
                self.edit(a, b, "", false);
                t
            }
            None => String::new(),
        }
    }

    pub fn select_all(&mut self) {
        let last = self.lines.len() - 1;
        self.anchor = Some(Pos::default());
        self.cursor = Pos {
            line: last,
            col: nchars(&self.lines[last]),
        };
        self.group_open = false;
        self.want_col = None;
    }

    /// Selects the cursor's line; the newline too when a next line exists,
    /// so a cut removes the whole line.
    pub fn select_line(&mut self) {
        let l = self.cursor.line;
        self.anchor = Some(Pos { line: l, col: 0 });
        self.cursor = if l + 1 < self.lines.len() {
            Pos {
                line: l + 1,
                col: 0,
            }
        } else {
            Pos {
                line: l,
                col: nchars(&self.lines[l]),
            }
        };
        self.group_open = false;
        self.want_col = None;
    }

    /// Moves to the start of `line` (0-based, clamped).
    pub fn goto(&mut self, line: usize) {
        let line = line.min(self.lines.len() - 1);
        self.move_to(Pos { line, col: 0 }, false);
    }

    // --- undo -----------------------------------------------------------

    pub fn undo(&mut self) -> bool {
        let Some(e) = self.undo.pop_back() else {
            return false;
        };
        self.undo_bytes -= e.cost();
        let end = end_of(e.at, &e.inserted);
        self.splice(e.at, end, &e.removed);
        self.cursor = e.before;
        self.anchor = None;
        self.group_open = false;
        self.want_col = None;
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(e) = self.redo.pop() else {
            return false;
        };
        let end = end_of(e.at, &e.removed);
        self.splice(e.at, end, &e.inserted);
        self.cursor = e.after;
        self.anchor = None;
        self.group_open = false;
        self.want_col = None;
        self.push_undo(e);
        true
    }

    // --- find / replace -------------------------------------------------

    /// First match at or after `from` (strictly before it when `back`),
    /// wrapping around the end. Single-line needles only.
    pub fn find(&self, needle: &str, from: Pos, case: bool, back: bool) -> Option<(Pos, Pos)> {
        if needle.is_empty() || needle.contains('\n') {
            return None;
        }
        let nd: Vec<char> = needle.chars().map(|c| fold(c, case)).collect();
        let n = self.lines.len();
        let from = self.clamp(from);
        for i in 0..=n {
            let line = if back {
                (from.line + n - i % n) % n
            } else {
                (from.line + i) % n
            };
            let ms = matches_in(&self.lines[line], &nd, case);
            let first = i == 0;
            let wrapped = i == n; // the starting line again, other half
            let pick = if back {
                ms.into_iter()
                    .filter(|&c| {
                        if first {
                            c < from.col
                        } else if wrapped {
                            c >= from.col
                        } else {
                            true
                        }
                    })
                    .max()
            } else {
                ms.into_iter()
                    .filter(|&c| {
                        if first {
                            c >= from.col
                        } else if wrapped {
                            c < from.col
                        } else {
                            true
                        }
                    })
                    .min()
            };
            if let Some(c) = pick {
                return Some((
                    Pos { line, col: c },
                    Pos {
                        line,
                        col: c + nd.len(),
                    },
                ));
            }
        }
        None
    }

    /// `(a, b)` is a match of `needle` as [`Buffer::find`] matches it
    /// (the same folding): what Substituir may replace.
    pub fn is_match(&self, (a, b): (Pos, Pos), needle: &str, case: bool) -> bool {
        if needle.is_empty() || needle.contains('\n') || a.line != b.line {
            return false;
        }
        let nd: Vec<char> = needle.chars().map(|c| fold(c, case)).collect();
        b.col == a.col + nd.len() && matches_in(self.line(a.line), &nd, case).contains(&a.col)
    }

    /// Replaces every match (left to right, no overlap) as ONE undo step.
    /// Returns how many were replaced.
    pub fn replace_all(&mut self, needle: &str, with: &str, case: bool) -> usize {
        if needle.is_empty() || needle.contains('\n') {
            return 0;
        }
        let with = with.replace(['\r', '\n'], "");
        let nd: Vec<char> = needle.chars().map(|c| fold(c, case)).collect();
        let mut count = 0;
        let mut first: Option<usize> = None;
        let mut last = 0;
        let mut new_lines: Vec<String> = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            let ms = matches_in(line, &nd, case);
            if ms.is_empty() {
                if first.is_some() {
                    new_lines.push(line.clone());
                }
                continue;
            }
            if first.is_none() {
                first = Some(i);
            }
            last = i;
            let cs: Vec<char> = line.chars().collect();
            let mut out = String::new();
            let mut pos = 0;
            for m in ms {
                if m < pos {
                    continue; // overlaps the previous match
                }
                out.extend(&cs[pos..m]);
                out.push_str(&with);
                pos = m + nd.len();
                count += 1;
            }
            out.extend(&cs[pos..]);
            new_lines.push(out);
        }
        let Some(first) = first else { return 0 };
        new_lines.truncate(last - first + 1);
        let a = Pos {
            line: first,
            col: 0,
        };
        let b = Pos {
            line: last,
            col: nchars(&self.lines[last]),
        };
        let text = new_lines.join("\n");
        self.edit(a, b, &text, false);
        count
    }

    // --- reading --------------------------------------------------------

    pub fn line(&self, i: usize) -> &str {
        self.lines.get(i).map_or("", String::as_str)
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].is_empty()
    }

    pub fn dirty(&self) -> bool {
        self.top_id() != self.saved
    }

    pub fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// True once typing moved a 1252 file to UTF-8 (the status bar says so).
    pub fn encoding_changed(&self) -> bool {
        self.encoding_changed
    }

    pub fn eol(&self) -> Eol {
        self.eol
    }

    pub fn cursor(&self) -> Pos {
        self.cursor
    }
}
