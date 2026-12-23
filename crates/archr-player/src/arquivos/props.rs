//! S40i, permissions and properties (`docs/arquivos/maquetes/Arquivos-permissoes.dc.html`).
//!
//! PERMISSÕES is a 3×3 grid (Dono, Grupo, Outros × LER, GRAVAR,
//! EXECUTAR): A toggles the focused cell and the octal (`755`) and the
//! `-rwxr-xr-x` text follow. Dono and Grupo cycle with ‹ › (or A) over the
//! system's users and groups. X applies: an `Op::Chmod` on every item, then
//! an `Op::Chown` when the owner or the group changed, as engine jobs one
//! after the other; the item is read again once they end. PROPRIEDADES lists
//! Tipo, Tamanho (a folder's summed on a worker, bounded by
//! [`SIZE_NODES`]), Local, Modificado and Criado, and SHA-256 "—" until Y
//! computes it (files only; its progress shows, B cancels).
//!
//! Where the file system keeps no permissions (exFAT, FAT32, NTFS) the grid
//! is greyed with "Este cartão (exFAT) não guarda permissões nem dono" and X
//! does nothing; where the place is read-only the lock shows and X is
//! greyed.
//!
//! Nothing here touches the disk: the properties, the owners table and a
//! folder's size are read on Arquivos' workers, the hash on its own thread,
//! the changes as engine jobs.
use super::actions::{finished_text, Work};
use super::delete::real_mounts;
use super::panes::{fit, take_shared};
use super::transfer::{inset, text_at, text_right, tpx};
use super::{size_text, Arquivos, Done};
use crate::app::{Cx, Frame};
use crate::chrome::{self, glass, line_h, style, white};
use crate::files::mounts::{mount_of, Fs};
use crate::files::ops::{Op, Outcome};
use crate::files::props::{self as engine, HashJob, Owners, Props};
use crate::files::Kind;
use crate::nav::{Button, Hint, Nav, Screen, ScreenId};
use crate::screens::files::error_text;
use crate::screens::ui;
use archr_ui::kit::{Face, Glyph, Rgba, Style};
use sdl2::rect::Rect;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The mock-up's footer.
const HINTS: &[(Hint, &str)] = &[
    (Hint::A, "arquivos.hint_toggle"),
    (Hint::X, "arquivos.hint_apply"),
    (Hint::Y, "arquivos.hint_sha"),
    (Hint::B, "arquivos.hint_back"),
];

/// How often the screen looks for a worker's, the hash's or a job's end.
const POLL_EVERY: Duration = Duration::from_millis(60);

/// A folder's size stops counting after this many entries (its line then
/// says "mais de …").
pub const SIZE_NODES: u32 = 100_000;

/// At most this many users and groups are cycled through.
const MAX_OWNERS: usize = 512;

/// The grid's rows: Dono, Grupo, Outros; then the owner and group lines.
const ROWS: usize = 5;
const OWNER_ROW: usize = 3;
const GROUP_ROW: usize = 4;

// ---------------------------------------------------------------- state

/// What a properties worker brings back.
pub(crate) enum Found {
    Read {
        path: PathBuf,
        result: Result<Box<Read>, String>,
    },
    Sized {
        path: PathBuf,
        bytes: u64,
        /// Stopped at [`SIZE_NODES`] entries.
        cut: bool,
    },
}

/// The item as read: its properties, its file system, the owners table.
#[derive(Clone, Debug)]
pub struct Read {
    pub props: Props,
    pub fs: Fs,
    pub owners: Owners,
}

/// The properties' part of the shared state.
#[derive(Default)]
pub(crate) struct Prop {
    reading: Option<u64>,
    read: Option<(PathBuf, Result<Box<Read>, String>)>,
    /// Moves when `read` does.
    read_gen: u64,
    sizing: Option<(u64, Arc<AtomicBool>)>,
    size: Option<(PathBuf, u64, bool)>,
    size_gen: u64,
    /// The mock-up's item (captures only): never read.
    posed: bool,
}

impl Arquivos {
    /// S40i opens on `paths` (real paths): the mock-up's capture.
    pub fn ask_props(&mut self, paths: Vec<PathBuf>) {
        self.act.subject = paths;
    }

    /// The mock-up's item in place of a reading (captures only).
    pub fn pose_props(&mut self, path: PathBuf, read: Read) {
        self.props.posed = true;
        self.props.read = Some((path, Ok(Box::new(read))));
        self.props.read_gen += 1;
    }

    /// Reads `path`'s properties, its file system and the owners table on
    /// a worker.
    pub(crate) fn read_props(&mut self, path: PathBuf) {
        if self.props.posed {
            return;
        }
        let source = Arc::clone(&self.mount_source);
        let prefix = self.prefix.clone();
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || {
            let ms = real_mounts(&prefix, source());
            let result = engine::props(&path, &ms)
                .map(|props| {
                    let fs = mount_of(&path, &ms).map_or(Fs::Ext4, |m| m.fs.clone());
                    let (mut users, mut groups) = engine::owners();
                    users.truncate(MAX_OWNERS);
                    groups.truncate(MAX_OWNERS);
                    Box::new(Read {
                        props,
                        fs,
                        owners: (users, groups),
                    })
                })
                .map_err(|e| e.to_string());
            Done::Props(Found::Read { path, result })
        });
        self.props.reading = queued.then_some(key);
    }

    /// Sums what the folder `path` holds on a worker (a file: its size).
    pub(crate) fn size_props(&mut self, path: PathBuf) {
        if self.props.posed {
            return;
        }
        self.stop_sizing();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        self.seq += 1;
        let key = self.seq;
        let queued = self.jobs.spawn(key, move || {
            let (bytes, cut) = tree_size(&path, SIZE_NODES, &stop);
            Done::Props(Found::Sized { path, bytes, cut })
        });
        if queued {
            self.props.sizing = Some((key, cancel));
        }
    }

    /// Stops the folder's sizing in flight.
    pub(crate) fn stop_sizing(&mut self) {
        if let Some((_, stop)) = self.props.sizing.take() {
            stop.store(true, Relaxed);
        }
    }

    /// The properties are being read or the folder sized.
    pub fn reading_props(&self) -> bool {
        self.props.reading.is_some() || self.props.sizing.is_some()
    }

    /// From [`Arquivos::tick`]: what a properties worker found.
    pub(super) fn props_done(&mut self, key: u64, found: Found) {
        match found {
            Found::Read { path, result } => {
                if self.props.reading == Some(key) && !self.props.posed {
                    self.props.reading = None;
                    self.props.read = Some((path, result));
                    self.props.read_gen += 1;
                }
            }
            Found::Sized { path, bytes, cut } => {
                if self.props.sizing.as_ref().is_some_and(|(k, _)| *k == key) {
                    self.props.sizing = None;
                    self.props.size = Some((path, bytes, cut));
                    self.props.size_gen += 1;
                }
            }
        }
    }
}

/// The bytes of the files under `path` (links not followed), and whether
/// it stopped at `max` entries or was cancelled.
fn tree_size(path: &Path, max: u32, cancel: &AtomicBool) -> (u64, bool) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, false);
    };
    if !meta.is_dir() {
        return (if meta.is_file() { meta.len() } else { 0 }, false);
    }
    let (mut bytes, mut nodes) = (0u64, 0u32);
    let mut dirs = vec![path.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            nodes += 1;
            if nodes > max || cancel.load(Relaxed) {
                return (bytes, true);
            }
            let Ok(ft) = e.file_type() else {
                continue;
            };
            if ft.is_dir() {
                dirs.push(e.path());
            } else if ft.is_file() {
                bytes += e.metadata().map_or(0, |m| m.len());
            }
        }
    }
    (bytes, false)
}

// ---------------------------------------------------------------- texts

/// The file system's name in the reason ("exFAT", "FAT32", "NTFS").
fn fs_name(fs: &Fs) -> String {
    match fs {
        Fs::Ext4 => "ext4".into(),
        Fs::Vfat => "FAT32".into(),
        Fs::Exfat => "exFAT".into(),
        Fs::Ntfs => "NTFS".into(),
        Fs::Squashfs => "squashfs".into(),
        Fs::Tmpfs => "tmpfs".into(),
        Fs::Other(s) => s.clone(),
    }
}

/// "Script shell (.sh)", "Pasta", "Imagem (.png)".
fn kind_text(cx: &Cx, kind: Kind, name: &str) -> String {
    let key = match kind {
        Kind::Dir => return cx.t("arquivos.kind_dir"),
        Kind::Archive => "arquivos.kind_archive",
        Kind::Script => "arquivos.kind_script",
        Kind::Exec => "arquivos.kind_exec",
        Kind::Pdf => "arquivos.kind_pdf",
        Kind::Playlist => "arquivos.kind_playlist",
        Kind::Station => "arquivos.kind_station",
        Kind::Text => "arquivos.kind_text",
        Kind::Audio => "arquivos.kind_audio",
        Kind::Video => "arquivos.kind_video",
        Kind::Image => "arquivos.kind_image",
        Kind::Other => "arquivos.kind_other",
    };
    let kind = cx.t(key);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => cx
            .i18n
            .format("arquivos.kind_ext", &[("kind", &kind), ("ext", ext)]),
        _ => kind,
    }
}

/// "612 bytes" under 1 KB, else "4,0 MB".
fn bytes_text(cx: &Cx, bytes: u64) -> String {
    if bytes < 1024 {
        cx.i18n.plural(
            "arquivos.props_bytes",
            bytes as f64,
            &[("count", &bytes.to_string())],
        )
    } else {
        size_text(cx, bytes)
    }
}

/// "21/12/2026 19:42", local; "—" when unknown.
fn date_text(cx: &Cx, t: Option<SystemTime>) -> String {
    let tm = t
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| archr_ui::status::local_time(d.as_secs()));
    let Some(tm) = tm else {
        return cx.t("arquivos.props_none");
    };
    cx.i18n.format(
        "arquivos.props_date",
        &[
            ("day", &format!("{:02}", tm.tm_mday)),
            ("month", &format!("{:02}", tm.tm_mon + 1)),
            ("year", &(tm.tm_year + 1900).to_string()),
            ("hour", &format!("{:02}", tm.tm_hour)),
            ("minute", &format!("{:02}", tm.tm_min)),
        ],
    )
}

/// The id after (`step` 1) or before (-1) `cur` in `list` (sorted by id);
/// `cur` itself when the list is empty.
fn cycle(list: &[(u32, String)], cur: u32, step: i32) -> u32 {
    if list.is_empty() {
        return cur;
    }
    let n = list.len();
    let at = match list.iter().position(|(id, _)| *id == cur) {
        Some(i) if step > 0 => (i + 1) % n,
        Some(i) => (i + n - 1) % n,
        None if step > 0 => list.iter().position(|(id, _)| *id > cur).unwrap_or(0),
        None => list.iter().rposition(|(id, _)| *id < cur).unwrap_or(n - 1),
    };
    list[at].0
}

/// `id`'s name in `list`, else the number.
fn name_in(list: &[(u32, String)], id: u32) -> String {
    list.iter()
        .find(|(i, _)| *i == id)
        .map_or_else(|| id.to_string(), |(_, n)| n.clone())
}

/// The labels, made once per language.
struct Labels {
    lang: String,
    perms: String,
    props: String,
    cols: [String; 3],
    rows: [String; 3],
    owner: String,
    group: String,
    fields: [String; 5],
    sha: String,
    calc: String,
    cancel: String,
    read_only: String,
    none: String,
}

impl Labels {
    fn new(cx: &Cx) -> Self {
        let t = |k: &str| cx.t(k);
        Labels {
            lang: cx.i18n.language().to_owned(),
            perms: t("arquivos.props_perms"),
            props: t("arquivos.props_props"),
            cols: [
                t("arquivos.props_read"),
                t("arquivos.props_write"),
                t("arquivos.props_exec"),
            ],
            rows: [
                t("arquivos.props_owner"),
                t("arquivos.props_group"),
                t("arquivos.props_others"),
            ],
            owner: t("arquivos.props_owner"),
            group: t("arquivos.props_group"),
            fields: [
                t("arquivos.props_kind"),
                t("arquivos.props_size"),
                t("arquivos.props_where"),
                t("arquivos.props_modified"),
                t("arquivos.props_created"),
            ],
            sha: t("arquivos.props_sha"),
            calc: t("arquivos.props_sha_calc"),
            cancel: t("arquivos.hint_cancel"),
            read_only: t("arquivos.props_read_only"),
            none: t("arquivos.props_none"),
        }
    }
}

// ---------------------------------------------------------------- S40i

pub struct PropsScreen {
    a: Rc<RefCell<Arquivos>>,
    /// What X applies to (real paths); the first is shown.
    paths: Vec<PathBuf>,
    path: PathBuf,
    crumb: String,
    title: String,
    /// The reading shown (its gen), the size's gen.
    seen: Option<u64>,
    seen_size: Option<u64>,
    read: Option<Box<Read>>,
    failed: bool,
    /// The values the fields show (Tipo, Tamanho, Local, Modificado, Criado).
    values: [String; 5],
    /// Why the grid is greyed (the file system keeps no permissions).
    reason: Option<String>,
    /// What the grid and the lines show now (X applies it).
    mode: u32,
    uid: u32,
    gid: u32,
    /// 0-2 the grid's rows, 3 Dono, 4 Grupo; the grid's column.
    row: usize,
    col: usize,
    hash: Option<HashJob>,
    digest: Option<String>,
    /// The changes still to start once the running one ends.
    queue: VecDeque<(Op, Work)>,
    applying: bool,
    labels: Option<Labels>,
    dirty: bool,
}

impl PropsScreen {
    /// S40i on what Permissões or Propriedades set ([`Arquivos::subject`]):
    /// read on a worker.
    pub fn on(a: Rc<RefCell<Arquivos>>) -> Self {
        let paths = {
            let a = a.borrow();
            let mut paths = a.subject().to_vec();
            if paths.is_empty() {
                let p = &a.panes[a.focus];
                paths.extend(p.focused().map(|e| e.path.clone()));
            }
            paths
        };
        let path = paths.first().cloned().unwrap_or_default();
        {
            let mut a = a.borrow_mut();
            a.read_props(path.clone());
            a.size_props(path.clone());
        }
        PropsScreen {
            a,
            paths,
            path,
            crumb: String::new(),
            title: String::new(),
            seen: None,
            seen_size: None,
            read: None,
            failed: false,
            values: Default::default(),
            reason: None,
            mode: 0,
            uid: 0,
            gid: 0,
            row: 0,
            col: 0,
            hash: None,
            digest: None,
            queue: VecDeque::new(),
            applying: false,
            labels: None,
            dirty: true,
        }
    }

    /// S40i as `screens::build` makes it.
    pub fn build(cx: &mut Cx) -> Self {
        Self::on(take_shared(cx, false))
    }

    /// "755".
    pub fn octal(&self) -> String {
        format!("{:o}", self.mode & 0o7777)
    }

    /// "-rwxr-xr-x".
    pub fn mode_text(&self) -> String {
        engine::mode_text(self.mode)
    }

    /// The owner's and the group's names.
    pub fn owner(&self) -> String {
        self.read
            .as_ref()
            .map_or_else(String::new, |r| name_in(&r.owners.0, self.uid))
    }

    pub fn group(&self) -> String {
        self.read
            .as_ref()
            .map_or_else(String::new, |r| name_in(&r.owners.1, self.gid))
    }

    /// Why the grid is greyed: the file system keeps no permissions.
    pub fn perms_reason(&self) -> Option<String> {
        self.reason.clone()
    }

    /// The place is read-only (the lock shows, X is greyed).
    pub fn locked(&self) -> bool {
        let Some(r) = &self.read else {
            return false;
        };
        if r.props.read_only {
            return true;
        }
        let a = self.a.borrow();
        let parent = self.path.parent();
        a.panes
            .iter()
            .any(|p| p.lock && Some(p.dir.as_path()) == parent)
    }

    fn perms_kept(&self) -> bool {
        self.read.as_ref().is_some_and(|r| r.props.caps.perms)
    }

    /// The grid can be changed and X applies it.
    pub fn can_apply(&self) -> bool {
        self.perms_kept() && !self.locked() && !self.applying
    }

    /// The fields: (Tipo, "Script shell (.sh)"), (Tamanho, ...), (Local,
    /// ...), (Modificado, ...), (Criado, ...).
    pub fn fields(&self) -> Vec<(String, String)> {
        match &self.labels {
            Some(l) => l
                .fields
                .iter()
                .cloned()
                .zip(self.values.iter().cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    /// The SHA-256 in lower-case hex, "—" before Y.
    pub fn sha(&self) -> String {
        self.digest.clone().unwrap_or_else(|| "—".to_owned())
    }

    /// The hash runs.
    pub fn hashing(&self) -> bool {
        self.hash.is_some()
    }

    fn is_dir(&self) -> bool {
        self.read
            .as_ref()
            .is_some_and(|r| r.props.kind == Kind::Dir)
    }

    /// Takes a new reading or size from the shared state.
    fn take_read(&mut self, cx: &Cx) {
        let lang_changed = self
            .labels
            .as_ref()
            .is_none_or(|l| l.lang != cx.i18n.language());
        if lang_changed {
            self.labels = Some(Labels::new(cx));
        }
        let a = self.a.borrow();
        let gen = a.props.read_gen;
        let size_gen = a.props.size_gen;
        let fresh = self.seen != Some(gen);
        if fresh {
            if let Some((path, result)) = &a.props.read {
                if *path == self.path {
                    match result {
                        Ok(r) => {
                            self.mode = r.props.mode;
                            self.uid = r.props.uid;
                            self.gid = r.props.gid;
                            self.read = Some(r.clone());
                            self.failed = false;
                        }
                        Err(e) => {
                            log::warn!("Arquivos: {}: {e}", self.path.display());
                            self.failed = true;
                        }
                    }
                }
            }
            self.seen = Some(gen);
        }
        let sized = self.seen_size != Some(size_gen);
        self.seen_size = Some(size_gen);
        if !(fresh || sized || lang_changed) {
            return;
        }
        self.dirty = true;
        let name = self
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let parent = self.path.parent().map(|p| a.console(p)).unwrap_or_default();
        let parent_name = parent
            .file_name()
            .map_or_else(|| "/".to_owned(), |n| n.to_string_lossy().into_owned());
        self.crumb = format!("{} / {parent_name}", cx.t("arquivos.title"));
        self.title = name.clone();
        let none = cx.t("arquivos.props_none");
        self.reason = self.read.as_ref().filter(|r| !r.props.caps.perms).map(|r| {
            cx.i18n
                .format("arquivos.props_no_perms", &[("fs", &fs_name(&r.fs))])
        });
        let Some(r) = &self.read else {
            self.values = std::array::from_fn(|_| none.clone());
            if self.failed {
                self.values[0] = cx.t("arquivos.props_unreadable");
            }
            return;
        };
        let size = if r.props.kind == Kind::Dir {
            match &a.props.size {
                Some((p, bytes, cut)) if *p == self.path => {
                    let s = bytes_text(cx, *bytes);
                    if *cut {
                        cx.i18n.format("arquivos.props_size_more", &[("size", &s)])
                    } else {
                        s
                    }
                }
                _ => cx.t("arquivos.props_sizing"),
            }
        } else {
            bytes_text(cx, r.props.size)
        };
        self.values = [
            kind_text(cx, r.props.kind, &name),
            size,
            a.console(&r.props.location).display().to_string(),
            date_text(cx, r.props.modified),
            date_text(cx, r.props.created),
        ];
    }

    /// A on a cell: its bit on or off.
    fn toggle(&mut self) {
        if !self.can_apply() || self.row > 2 {
            return;
        }
        let bit = 1u32 << ((2 - self.row) * 3 + (2 - self.col));
        self.mode ^= bit;
    }

    /// ‹ › (or A) on the owner's or the group's line.
    fn cycle_owner(&mut self, step: i32) {
        let ok = self.can_apply() && self.read.as_ref().is_some_and(|r| r.props.caps.owner);
        let Some(r) = self.read.as_ref().filter(|_| ok) else {
            return;
        };
        match self.row {
            OWNER_ROW => self.uid = cycle(&r.owners.0, self.uid, step),
            GROUP_ROW => self.gid = cycle(&r.owners.1, self.gid, step),
            _ => {}
        }
    }

    /// X: the changes as engine jobs, one after the other.
    fn apply(&mut self, cx: &mut Cx) {
        let Some(r) = &self.read else {
            return;
        };
        if !self.can_apply() {
            let why = if self.locked() {
                cx.t("arquivos.why_locked")
            } else {
                self.reason.clone().unwrap_or_default()
            };
            if !why.is_empty() {
                cx.say(why);
            }
            return;
        }
        let mode = self.mode & 0o7777;
        let chown = (self.uid, self.gid) != (r.props.uid, r.props.gid);
        let mut queue: VecDeque<(Op, Work)> = self
            .paths
            .iter()
            .map(|p| {
                (
                    Op::Chmod {
                        path: p.clone(),
                        mode,
                    },
                    Work::Chmod,
                )
            })
            .collect();
        if chown {
            queue.extend(self.paths.iter().map(|p| {
                (
                    Op::Chown {
                        path: p.clone(),
                        uid: self.uid,
                        gid: self.gid,
                    },
                    Work::Chown,
                )
            }));
        }
        self.queue = queue;
        if self.start_next() {
            self.applying = true;
        } else {
            self.queue.clear();
            cx.say(cx.t("arquivos.why_busy"));
        }
    }

    /// Starts the next change waiting; false when none started.
    fn start_next(&mut self) -> bool {
        let Some((op, work)) = self.queue.pop_front() else {
            return false;
        };
        self.a.borrow_mut().start_op(op, work, None)
    }

    /// Y: the hash of a file on its own thread.
    fn start_hash(&mut self, cx: &mut Cx) {
        if self.hash.is_some() || self.read.is_none() {
            return;
        }
        if self.is_dir() {
            cx.say(cx.t("arquivos.props_sha_folder"));
            return;
        }
        self.digest = None;
        self.hash = Some(engine::sha256_job(self.path.clone()));
    }

    /// The hash's end, a change's end.
    fn poll_work(&mut self, cx: &mut Cx) {
        if let Some(job) = &self.hash {
            self.dirty = true;
            if job.finished() {
                match job.result() {
                    Some(Ok(d)) => self.digest = Some(d),
                    Some(Err(e)) => cx.say(error_text(cx, &e)),
                    None => {}
                }
                self.hash = None;
            }
        }
        if !self.applying {
            return;
        }
        let done = self
            .a
            .borrow_mut()
            .take_finished_if(|f| matches!(f.work, Work::Chmod | Work::Chown));
        let Some(done) = done else {
            return;
        };
        self.dirty = true;
        let ok = matches!(done.outcome, Outcome::Done { .. });
        if ok && self.start_next() {
            return;
        }
        self.queue.clear();
        self.applying = false;
        cx.say(finished_text(cx, &done));
        // What the item has now.
        let path = self.path.clone();
        self.a.borrow_mut().read_props(path);
    }

    fn draw_body(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        let m = &cx.m;
        let (left, right) = (m.px(14.), m.w as i32 - m.px(24.));
        let top = m.top_h + m.px(2.);
        let gap = m.px(22.);
        let lw = m.px(300.).min((right - left - gap) * 11 / 20);
        self.draw_perms(f, cx, (left, top, lw))?;
        self.draw_props(f, cx, (left + lw + gap, top, right - left - lw - gap))
    }

    /// The section's cap ("PERMISSÕES"); its height.
    fn cap(f: &mut Frame, cx: &Cx, text: &str, (x, y, w): (i32, i32, i32)) -> Result<i32, String> {
        let st = cap_style(cx);
        let lh = line_h(st.size) as i32;
        let text = fit(f, text, st, w - m10(cx));
        text_at(f, &text, st, x + m10(cx), y + cx.m.px(6.), lh)?;
        Ok(cx.m.px(6.) + lh + cx.m.px(3.))
    }

    fn draw_perms(&self, f: &mut Frame, cx: &Cx, (x, y, w): (i32, i32, i32)) -> Result<(), String> {
        let Some(l) = &self.labels else {
            return Ok(());
        };
        let m = &cx.m;
        let t = &cx.theme;
        let mut y = y;
        let locked = self.locked();
        let cap_h = Self::cap(f, cx, &l.perms, (x, y, w))?;
        if locked {
            // The lock and "Somente leitura" at the cap's right.
            let st = style(Face::Regular, tpx(cx, 11.), t.warning);
            let lh = line_h(st.size) as i32;
            let end = x + w - m10(cx);
            let tw = text_right(f, &l.read_only, st, end, y + m.px(6.), lh)?;
            let ic = m.px(12.);
            f.icon(
                Glyph::Lock,
                ui::square(end - tw - m.px(4.) - ic / 2, y + m.px(6.) + lh / 2, ic),
                t.warning,
            )?;
        }
        y += cap_h + m.px(8.);
        let editable = self.can_apply();
        // The columns' heads.
        let (gx, gw) = (x + m10(cx), w - 2 * m10(cx));
        let col_w = m.px(64.).min(gw / 4);
        let col_mid = |c: usize| gx + gw - col_w * (3 - c as i32) + col_w / 2;
        let head_h = m.px(22.);
        let st = cap_style(cx);
        let lh = line_h(st.size) as i32;
        for (c, label) in l.cols.iter().enumerate() {
            // Wider than its column: without the spacing, the last one
            // into the section's padding.
            let room = col_w + if c == 2 { m10(cx) } else { 0 };
            let st = if f.measure(label, st) as i32 > col_w {
                Style { tracking: 0, ..st }
            } else {
                st
            };
            let label = fit(f, label, st, room);
            let tw = f.measure(&label, st) as i32;
            let lx = (col_mid(c) - tw / 2).min(gx + gw + m10(cx) - tw);
            text_at(f, &label, st, lx, y + (head_h - lh) / 2, lh)?;
        }
        y += head_h;
        let row_h = m.px(40.);
        let body = m.body_px.min(tpx(cx, 14.));
        let rst = style(
            Face::Regular,
            body,
            if self.perms_kept() { t.text } else { t.muted },
        );
        let rlh = line_h(rst.size) as i32;
        for (r, label) in l.rows.iter().enumerate() {
            f.fill(Rect::new(gx, y, gw as u32, 1), 0., t.border)?;
            let mid = y + row_h / 2;
            let label = fit(f, label, rst, gw - 3 * col_w);
            text_at(f, &label, rst, gx, mid - rlh / 2, rlh)?;
            for c in 0..3 {
                let bit = 1u32 << ((2 - r) * 3 + (2 - c));
                let lit = self.row == r && self.col == c;
                toggle(f, cx, col_mid(c), mid, self.mode & bit != 0, editable, lit)?;
            }
            y += row_h;
        }
        y += m.px(8.);
        // The octal and the ls text.
        let big = {
            let size = tpx(cx, 28.);
            Style {
                tracking: (0.08 * f32::from(size) * 64.).round() as i16,
                ..style(Face::MonoMedium, size, t.text)
            }
        };
        let blh = line_h(big.size) as i32;
        let box_h = blh + 2 * m.px(10.);
        let r = Rect::new(x, y, w as u32, box_h as u32);
        inset(f, cx, r, 12. * m.scale)?;
        let octal = self.octal();
        text_at(f, &octal, big, x + m.px(12.), y + m.px(10.), blh)?;
        let sst = style(Face::Mono, tpx(cx, 13.), t.text_secondary);
        let slh = line_h(sst.size) as i32;
        text_right(
            f,
            &self.mode_text(),
            sst,
            x + w - m.px(12.),
            y + (box_h - slh) / 2,
            slh,
        )?;
        y += box_h + m.px(8.);
        // The owner and the group, or why the card keeps neither.
        if let Some(reason) = &self.reason {
            let st = style(Face::Regular, m.small_px, t.text_secondary);
            let lh = line_h(st.size) as i32;
            for (n, line) in ui::wrap(f, reason, st, w - 2 * m10(cx), 2)
                .iter()
                .enumerate()
            {
                let line = fit(f, line, st, w - 2 * m10(cx));
                text_at(f, &line, st, x + m10(cx), y + m.px(6.) + n as i32 * lh, lh)?;
            }
            return Ok(());
        }
        let owners_ok = editable && self.read.as_ref().is_some_and(|r| r.props.caps.owner);
        for (row, label, value) in [
            (OWNER_ROW, &l.owner, self.owner()),
            (GROUP_ROW, &l.group, self.group()),
        ] {
            let h = m.px(34.);
            let r = Rect::new(x, y, w as u32, h as u32);
            let lit = self.row == row;
            let (ink, val_ink, chev) = if lit {
                f.fill(r, 9. * m.scale, t.highlight_bg)?;
                let soft = Rgba {
                    a: 0xB0,
                    ..t.highlight_text
                };
                (t.highlight_text, t.highlight_text, soft)
            } else if owners_ok {
                (t.text, t.text_secondary, t.muted)
            } else {
                (t.muted, t.muted, t.muted)
            };
            let st = style(Face::Regular, body, ink);
            let lh = line_h(st.size) as i32;
            let mid = y + h / 2;
            let label = fit(f, label, st, w / 2);
            text_at(f, &label, st, x + m10(cx), mid - lh / 2, lh)?;
            let end = x + w - m10(cx);
            let cst = style(Face::Regular, body, chev);
            let vst = style(Face::Regular, body, val_ink);
            let cw = text_right(f, "›", cst, end, mid - lh / 2, lh)?;
            let value = fit(f, &value, vst, w / 2 - 2 * cw - m.px(16.));
            let vw = text_right(f, &value, vst, end - cw - m.px(8.), mid - lh / 2, lh)?;
            text_right(f, "‹", cst, end - cw - vw - m.px(16.), mid - lh / 2, lh)?;
            y += h + m.px(2.);
        }
        Ok(())
    }

    fn draw_props(&self, f: &mut Frame, cx: &Cx, (x, y, w): (i32, i32, i32)) -> Result<(), String> {
        let Some(l) = &self.labels else {
            return Ok(());
        };
        let m = &cx.m;
        let t = &cx.theme;
        let mut y = y + Self::cap(f, cx, &l.props, (x, y, w))?;
        let (ix, iw) = (x + m10(cx), w - 2 * m10(cx));
        let lst = style(Face::Regular, tpx(cx, 11.), t.muted);
        let llh = line_h(lst.size) as i32;
        let pad = m.px(5.);
        for (n, (label, value)) in l.fields.iter().zip(&self.values).enumerate() {
            f.fill(Rect::new(ix, y, iw as u32, 1), 0., t.border)?;
            y += pad;
            let label = fit(f, label, lst, iw);
            text_at(f, &label, lst, ix, y, llh)?;
            y += llh + m.px(2.);
            // Local and the dates in the mono face.
            let vst = if n >= 2 {
                style(Face::Mono, tpx(cx, 11.5), t.text_secondary)
            } else {
                style(Face::Regular, tpx(cx, 13.), t.text_secondary)
            };
            let vlh = line_h(vst.size) as i32;
            let shown = if n == 2 {
                fit_start(f, value, vst, iw)
            } else {
                fit(f, value, vst, iw).into_owned()
            };
            text_at(f, &shown, vst, ix, y, vlh)?;
            y += vlh + pad;
        }
        // SHA-256: "—", the progress or the digest; the button at its right.
        f.fill(Rect::new(ix, y, iw as u32, 1), 0., t.border)?;
        y += m.px(7.);
        let button_h = m.px(30.);
        let mst = style(Face::Mono, tpx(cx, 11.5), t.muted);
        let mlh = line_h(mst.size) as i32;
        let button = if self.digest.is_some() || self.is_dir() {
            None
        } else if self.hash.is_some() {
            Some((Hint::B, l.cancel.as_str()))
        } else {
            Some((Hint::Y, l.calc.as_str()))
        };
        let bw = match button {
            Some((hint, label)) => {
                let bst = style(Face::Semibold, tpx(cx, 12.), t.text);
                let gw = chrome::glyph_w(f, cx, hint);
                let tw = f.measure(label, bst) as i32;
                let bw = m.px(10.) + gw + m.px(6.) + tw + m.px(10.);
                let bx = ix + iw - bw;
                let block_h = llh + m.px(2.) + mlh;
                let by = y + (block_h - button_h) / 2;
                let br = Rect::new(bx, by, bw as u32, button_h as u32);
                f.panel(br, 9. * m.scale, glass(cx))?;
                let mid = by + button_h / 2;
                chrome::glyph_keyed(f, cx, hint, bx + m.px(10.), mid, false, m.key_h)?;
                let blh = line_h(bst.size) as i32;
                text_at(
                    f,
                    label,
                    bst,
                    bx + m.px(10.) + gw + m.px(6.),
                    mid - blh / 2,
                    blh,
                )?;
                bw + m.px(8.)
            }
            None => 0,
        };
        let room = iw - bw;
        let sha = fit(f, &l.sha, lst, room);
        text_at(f, &sha, lst, ix, y, llh)?;
        y += llh + m.px(2.);
        match (&self.digest, &self.hash) {
            (Some(d), _) => {
                let dst = style(Face::Mono, tpx(cx, 11.5), t.text_secondary);
                let bottom = m.h as i32 - m.foot_h - m.px(4.);
                for line in hex_lines(f, d, dst, room) {
                    if y + mlh > bottom {
                        break;
                    }
                    text_at(f, &line, dst, ix, y, mlh)?;
                    y += mlh;
                }
            }
            (None, Some(job)) => {
                let (done, total) = job.progress();
                let pct = done
                    .saturating_mul(100)
                    .checked_div(total)
                    .unwrap_or(0)
                    .min(100);
                let s = cx
                    .i18n
                    .format("arquivos.props_sha_running", &[("pct", &pct.to_string())]);
                let s = fit(f, &s, mst, room);
                text_at(f, &s, mst, ix, y, mlh)?;
            }
            (None, None) => text_at(f, &l.none, mst, ix, y, mlh)?,
        }
        Ok(())
    }
}

/// The side padding of the mock-up's sections (10 css px).
fn m10(cx: &Cx) -> i32 {
    cx.m.px(10.)
}

/// The caps' style: small, muted, spaced.
fn cap_style(cx: &Cx) -> Style {
    let size = tpx(cx, 11.);
    Style {
        tracking: (0.06 * f32::from(size) * 64.).round() as i16,
        ..style(Face::Regular, size, cx.theme.muted)
    }
}

/// `text` cut at its start with "…" to fit `room` (a path keeps its end).
fn fit_start(f: &mut Frame, text: &str, st: Style, room: i32) -> String {
    if f.measure(text, st) as i32 <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    for skip in 1..chars.len() {
        let s: String = std::iter::once('…')
            .chain(chars[skip..].iter().copied())
            .collect();
        if f.measure(&s, st) as i32 <= room {
            return s;
        }
    }
    String::new()
}

/// The digest in lines as wide as `room` allows (whole characters).
fn hex_lines(f: &mut Frame, hex: &str, st: Style, room: i32) -> Vec<String> {
    let cw = (f.measure("0000000000000000", st) as i32 / 16).max(1);
    let per = ((room / cw) as usize).clamp(8, hex.len().max(8));
    hex.as_bytes()
        .chunks(per)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect()
}

/// `.tog` (34 by 20) centred at (`mid_x`, `mid`): on in the highlight,
/// greyed when it cannot change, the focus ring when `lit`.
fn toggle(
    f: &mut Frame,
    cx: &Cx,
    mid_x: i32,
    mid: i32,
    on: bool,
    editable: bool,
    lit: bool,
) -> Result<(), String> {
    let m = &cx.m;
    let t = &cx.theme;
    let (tw, th) = (m.px(34.), m.px(20.));
    let r = Rect::new(mid_x - tw / 2, mid - th / 2, tw as u32, th as u32);
    if lit {
        let ring = m.px(4.);
        let outer = Rect::new(
            r.x() - ring,
            r.y() - ring,
            (tw + 2 * ring) as u32,
            (th + 2 * ring) as u32,
        );
        f.fill(outer, (th + 2 * ring) as f32 / 2., t.text)?;
        let gap = m.px(2.);
        let inner = Rect::new(
            r.x() - gap,
            r.y() - gap,
            (tw + 2 * gap) as u32,
            (th + 2 * gap) as u32,
        );
        f.fill(inner, (th + 2 * gap) as f32 / 2., t.background)?;
    }
    let fill = match (on, editable) {
        (true, true) => t.highlight_bg,
        (true, false) => Rgba {
            a: 0x59,
            ..t.highlight_bg
        },
        (false, _) => white(0x29),
    };
    f.fill(r, th as f32 / 2., fill)?;
    let k = m.px(16.);
    let kx = if on {
        r.x() + tw - m.px(2.) - k
    } else {
        r.x() + m.px(2.)
    };
    let knob = if editable { white(0xFF) } else { white(0x80) };
    f.fill(
        Rect::new(kx, mid - k / 2, k as u32, k as u32),
        k as f32 / 2.,
        knob,
    )
}

impl Drop for PropsScreen {
    /// Leaving stops the hash and the folder's sizing.
    fn drop(&mut self) {
        if let Some(job) = &self.hash {
            job.cancel();
        }
        if let Ok(mut a) = self.a.try_borrow_mut() {
            a.stop_sizing();
        }
    }
}

impl Screen for PropsScreen {
    fn id(&self) -> ScreenId {
        ScreenId::S40i
    }

    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav {
        self.dirty = true;
        match b {
            Button::Up => self.row = self.row.saturating_sub(1),
            Button::Down => self.row = (self.row + 1).min(ROWS - 1),
            Button::Left if self.row > 2 => self.cycle_owner(-1),
            Button::Right if self.row > 2 => self.cycle_owner(1),
            Button::Left => self.col = self.col.saturating_sub(1),
            Button::Right => self.col = (self.col + 1).min(2),
            Button::A if self.row > 2 => self.cycle_owner(1),
            Button::A => self.toggle(),
            Button::X => self.apply(cx),
            Button::Y => self.start_hash(cx),
            Button::B => {
                if let Some(job) = &self.hash {
                    job.cancel();
                    return Nav::Stay;
                }
                return Nav::Pop;
            }
            _ => {}
        }
        Nav::Stay
    }

    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String> {
        self.take_read(cx);
        let m = &cx.m;
        f.fill(Rect::new(0, 0, m.w, m.h), 0., cx.theme.background)?;
        chrome::top_bar(f, cx, Some(&self.crumb), &self.title)?;
        self.draw_body(f, cx)?;
        let dim: &[Hint] = if self.can_apply() { &[] } else { &[Hint::X] };
        chrome::footer_dimmed(f, cx, HINTS, false, dim)?;
        ui::toast(f, cx)?;
        self.dirty = self.loading() || self.hash.is_some();
        Ok(())
    }

    fn hints(&self) -> &'static [(Hint, &'static str)] {
        HINTS
    }

    fn dirty(&self) -> bool {
        self.dirty
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    fn loading(&self) -> bool {
        self.applying || self.a.borrow().reading_props()
    }

    fn wake_at(&self) -> Option<Instant> {
        (self.loading() || self.hash.is_some()).then(|| Instant::now() + POLL_EVERY)
    }

    fn poll(&mut self, cx: &mut Cx) -> Nav {
        {
            let mut a = self.a.borrow_mut();
            if a.leaving() {
                return Nav::Pop;
            }
            a.tick();
        }
        self.poll_work(cx);
        self.take_read(cx);
        Nav::Stay
    }
}
