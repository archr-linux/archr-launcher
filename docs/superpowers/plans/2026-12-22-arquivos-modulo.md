# Arquivos (file manager module) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A two-pane file manager, "Arquivos", that the user installs from
the Loja as a module. It opens from the launcher's carousel and from the
Archer Player's Files card, follows the active theme (Ellegance by default),
and replaces the player's own browser (S16*) whenever it is installed.

**Architecture:** A module cannot do this job inside the module sandbox. A
module never draws, never reads the pad, never runs as root, and sees
`/storage` only through `TemporaryFileSystem=/storage:ro` plus its `read`
folders (`docs/modulos.md` §2.2 and §3; `write` is reserved). A file
manager needs all four. So the **code ships with the system** and the
**module only activates it**:

- **Engine:** `crates/archr-player/src/files/` already has no SDL and its
  own tests (`tests/files_ops.rs`). It grows new submodules: mounts, trash,
  conflicts, properties, search, places, text buffer, captured run.
  **No new crate.** Both UIs (the player's S16* and Arquivos) live in the
  same binary, so a separate crate would only move code around and add no
  second user.
- **UI:** new screens `S40a`–`S40q` in `crates/archr-player/src/arquivos/`,
  on the player's shell (`app::{Cx, Frame, Look}`, `chrome`, `screens::ui`,
  the `Screen` trait and the capture harness). The look comes from
  `Look::load`, which is the active theme with the user's appearance
  choices.
- **Two ways in:** (1) the launcher hands off to
  `/usr/bin/start_archfiles.sh`, which runs `archr-player --arquivos`
  (standalone: no splash, no home, and B at Locais leaves); (2) the
  player's Files card pushes `S40a` in-process when Arquivos is installed,
  and `S16a` otherwise (the fallback).
- **Module:** repository `archr-linux/archr-module-arquivos`. It holds
  only a manifest with API 5, `runtime = "system"` and `entry = "arquivos"`,
  plus locales, an icon and a preview. The launcher accepts `system`
  entries only from a compiled allowlist (`arquivos` →
  `/usr/bin/start_archfiles.sh`), never starts a sandboxed process for
  them, and writes the ids of the system apps that are enabled to
  `/storage/.config/archr-launcher/system-apps`. The player reads that
  file.

**Tech Stack:** Rust 2021 (workspace `archr-launcher`), sdl2 0.38 through
`archr-ui`, `libc` (statx, renameat2, fadvise, setsid, killpg), `sha2`
0.10, `toml` 0.8, `serde`. Everything above is already a dependency of
`archr-player`.

**Spec:** the owner's decisions in this plan's brief (2026-12-22), plus
the approved mock-ups `Arquivos-{paineis,atalhos,acoes,colar,conflito,apagar,editor,permissoes,lixeira}.dc.html`
(copied into `docs/arquivos/maquetes/` by Task 1). The module rules come
from `docs/modulos.md`; the player shell from
`docs/superpowers/specs/2026-12-08-arch-player-design.md`.

## Global Constraints

- Launcher workspace version: `0.19.1` → **`0.20.0`** (`Cargo.toml`
  `[workspace.package] version`). Every doc that says "hoje X.Y.Z" moves to
  0.20.0.
- Format only the files you touched: `rustfmt --edition 2021 <files>`.
  Never run `cargo fmt -p` or `cargo fmt`.
- Run every heavy build or test under
  `systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0 choom -n 1000 --`.
- `cargo clippy --all-targets -- -D warnings` stays clean.
- Screen codes: `S40a`–`S40q` (free: the player uses up to S34e). Every
  screen goes in `screens::REGISTERED`, so `tests/captures.rs` captures it
  at **640×480, 720×720 and 1024×768**, with no text off screen or cut.
- The mock-up fixes structure, texts and buttons. Colours, glass, radii and
  fonts come from the theme (`cx.theme`, `chrome::glass`). No hard-coded
  colour except the kind tiles S16 already uses (`screens::files::tile`).
- Six locales get every key: `locales/{pt_BR,en,es,ru,de,zh_CN}.toml`,
  prefix `arquivos.`. The module repository gets the same six.
- Caches and lists are bounded. Listing: `files::MAX_ENTRIES` = 4096.
  Search: 2000 hits. Recents: 20. Favorites: 50. Run output: 256 KiB.
  Undo: 500 steps or 4 MiB. Editor: files up to 2 MiB. Folder counts:
  `COUNTED_DIRS` = 256.
- The render thread never touches the disk. Listing, scans, copies,
  hashes, searches and runs all happen on `net::Jobs` or engine jobs.
- Nothing gets slower than today. S16a's open time and a 1 GiB copy are
  measured before and after (Task 27). A regression means you keep the old
  path.
- Sound is muted on the console before tests (`wpctl set-mute @DEFAULT_SINK@ 1`).
  Use scripted buttons only on .10 and .14, never on .16.
- Commits carry no AI attribution. The author is the repository's usual
  author.

## Review Focus

1. **A pendrive or the 2nd card unplugged during a copy, move or listing.**
   The job ends with "O dispositivo foi removido". The partial temp file is
   gone, and the pane on it goes back to Locais without a panic. Tests:
   Task 4 `source_vanishes_mid_copy_fails_clean`, Task 12
   `pane_on_vanished_mount_falls_back_to_places`.
2. **Names that are not UTF-8 or are illegal on FAT** (Latin-1 names from a
   PC, `:` or `?` going onto exFAT). Every operation works on `OsStr` paths
   and never on the display `String`. A name the destination cannot hold
   stops the job with "Nome inválido neste cartão: X" before any byte is
   written. Tests: Task 4 `invalid_utf8_name_copies_byte_exact`,
   `fat_illegal_name_refused_before_writing`.
3. **The trash folder seen by the launcher's index.**
   `/storage/roms/.Trash-0` must never show up as a system or a game, and a
   ROM in the trash must not keep its gamelist entry visible. Test: Task 5
   `trash_root_is_dot_folder_ignored_by_index`, which runs
   `archr_index::games` over a tree with `.Trash-0`.
4. **A file that changes or disappears on disk while it is open in the
   editor.** Save compares size and mtime from the load. A mismatch asks
   "O arquivo mudou no disco: Substituir / Cancelar", and a missing parent
   folder fails with a message, never silently. Test: Task 9
   `save_detects_change_on_disk`.
5. **Huge folders** (an arcade set with 30k files, Select all, Copy). The
   listing is truncated at 4096 with the notice. "Select all" says it
   selects only the listed entries. Copying a selected folder walks the
   disk and never the listing. RSS stays under the player's plan-5 ceiling.
   Tests: Task 12 `select_all_on_truncated_listing_says_so`, plus the
   console RSS run (Task 27).

---

## File structure

| Path | Responsibility |
|---|---|
| `docs/arquivos/maquetes/*.dc.html`, `png/` | approved mock-ups (contract) and their 640×480 renders |
| `crates/archr-player/src/files/mounts.rs` | mountinfo parse, `Mount`, `Caps` per filesystem |
| `crates/archr-player/src/files/ops.rs` (modify) | new `Op::Paste` with conflicts, FAT checks, durable copy |
| `crates/archr-player/src/files/trash.rs` | `.Trash-0` per mount: trash, list, restore, empty |
| `crates/archr-player/src/files/props.rs` | properties, SHA-256 job, chmod/chown, owners, templates |
| `crates/archr-player/src/files/search.rs` | recursive name search job |
| `crates/archr-player/src/files/places.rs` | shortcuts, storage list, favorites, recents, saved state |
| `crates/archr-player/src/files/text.rs` | editor buffer: load/save, edits, selection, undo, find |
| `crates/archr-player/src/files/syntax.rs` | line tokenizer (sh, ini/cfg, m3u, plain) |
| `crates/archr-player/src/files/run.rs` (modify) | `Captured`: run a script with output in the app |
| `crates/archr-ui/src/keyboard.rs` (modify) | `Mode::Code`: an on-screen keyboard that emits keys |
| `crates/archr-ui/src/input.rs` (modify) | `text_event`: physical keyboard to `TextKey` |
| `crates/archr-player/src/arquivos/mod.rs` | `Arquivos` state shared by its screens, `installed()` |
| `crates/archr-player/src/arquivos/panes.rs` | S40a two panes |
| `crates/archr-player/src/arquivos/places.rs` | S40b Locais |
| `crates/archr-player/src/arquivos/actions.rs` | S40c actions, S40d new file, S40l view sheet, S40o name |
| `crates/archr-player/src/arquivos/transfer.rs` | S40e progress, S40f conflict |
| `crates/archr-player/src/arquivos/delete.rs` | S40g delete question, S40j trash |
| `crates/archr-player/src/arquivos/props.rs` | S40i permissions and properties |
| `crates/archr-player/src/arquivos/search.rs` | S40k search |
| `crates/archr-player/src/arquivos/editor.rs` | S40h editor, S40q find/replace, S40m config warning |
| `crates/archr-player/src/arquivos/output.rs` | S40n script output |
| `crates/archr-player/src/{nav,screens/mod,fixture,main,app}.rs` (modify) | ids, registry, fixtures, `--arquivos`, standalone mode |
| `crates/archr-player/src/screens/home.rs` (modify) | Files card → S40a or S16a |
| `crates/archr-launcher/src/modules/{manifest,mod,registry}.rs`, `src/library.rs` (modify) | API 5 system apps |
| `crates/archr-launcher/src/modules/system_app.rs` | allowlist, marker file |
| `distribution/.../multimedia/arch-player/scripts/{start_archfiles.sh,run-request.sh}` | entry script and shared run request |
| `archr-module-arquivos/` (new repo) | module.toml, locales, icon, preview, README, LICENSE |
| `docs/arquivos.md`, `docs/modulos.md` §11, site, skill | documentation |

Here the distribution path means
`/media/disco-local/.archr-rel331/3326/builder/projects/ArchR/packages`.
The same change goes into the RK3562 builder tree, which holds the same
package.

---

### Task 1: Mock-ups into the repository and the compare page

The mock-ups live in a scratchpad that a reboot clears. Copy them before
anything else.

**Files:**
- Create: `docs/arquivos/maquetes/Arquivos-*.dc.html` (9 files, copied from `/tmp/claude-1000/s/633412869847/scratchpad/canvas-arquivos/project/`)
- Create: `tools/arquivos/render-mockups.sh`
- Create: `docs/arquivos/maquetes/png/<code>-640x480.png`
- Modify: `tools/arch-player/compare.sh` (look up `s40*` mock-ups in `docs/arquivos/maquetes/png/`)

Map from mock-up to screen: paineis→s40a, atalhos→s40b, acoes→s40c (the
menu) and s40d (the NOVO ARQUIVO submenu, same file), colar→s40e,
conflito→s40f, apagar→s40g, editor→s40h, permissoes→s40i, lixeira→s40j.

- [ ] **Step 1:** Copy the 9 files. Write `render-mockups.sh`:
  `chromium --headless=new --hide-scrollbars --window-size=640,480 --screenshot=<png> file://<html>`
  for each pair in the map. The script exits non-zero if any PNG is
  missing or smaller than 5 KB.
- [ ] **Step 2:** Run it. Expected: 10 PNGs. Open each one and check that
  it shows the mock-up and not an error page. (`support.js` is missing,
  but the `x-dc` body is plain HTML.)
- [ ] **Step 3:** Change `compare.sh` so a code starting with `s40` takes
  its mock-up from `docs/arquivos/maquetes/png/`. For 720x720 and 1024x768
  the cell reads "sem maquete: conferir proporção".
- [ ] **Step 4:** Commit `docs(arquivos): approved mock-ups and their renders`.

### Task 2: Mounts and filesystem capabilities

**Files:**
- Create: `crates/archr-player/src/files/mounts.rs`; Modify: `files/mod.rs` (`pub mod mounts;`)
- Test: `crates/archr-player/tests/arquivos_mounts.rs`, fixture `tests/fixtures/arquivos/mountinfo.txt`

**Interfaces (produces):**
```rust
pub enum Fs { Ext4, Vfat, Exfat, Ntfs, Squashfs, Tmpfs, Other(String) }
pub struct Mount { pub root: PathBuf, pub dev: u64, pub source: String, pub fs: Fs, pub read_only: bool }
pub struct Caps { pub perms: bool, pub owner: bool, pub exec_bit: bool, pub symlinks: bool,
                  pub case_insensitive: bool, pub max_file: Option<u64>, pub fat_names: bool }
pub fn parse_mountinfo(text: &str) -> Vec<Mount>;
pub fn mounts() -> Vec<Mount>;                       // /proc/self/mountinfo
pub fn mount_of<'a>(path: &Path, all: &'a [Mount]) -> Option<&'a Mount>; // longest root prefix
impl Fs { pub fn caps(&self) -> Caps; }
pub fn free_total(path: &Path) -> io::Result<(u64, u64)>; // statvfs
```

- [ ] **Step 1: Failing tests.**
  - `parses_octal_escapes`: a mount point with `\040` gives a root with a space.
  - `vfat_caps`: `Fs::Vfat.caps()` gives perms=false, owner=false,
    exec_bit=false, symlinks=false, case_insensitive=true,
    `max_file == Some(4_294_967_295)`, fat_names=true.
  - `exfat_caps`: like vfat, but `max_file == None`.
  - `ext4_caps`: everything true, `max_file == None`, fat_names=false.
  - `ro_flag`: a line whose mount options hold `ro` gives `read_only = true`.
  - `longest_prefix`: with `/storage` and `/storage/roms`, `mount_of("/storage/roms/snes/a.sfc")` is `/storage/roms`.
- [ ] **Step 2:** Run
  `cargo test -p archr-player --test arquivos_mounts`. Expected: FAIL
  (unresolved module).
- [ ] **Step 3:** Implement. Mountinfo fields: 5 is the mount point, 6 the
  options, and after `-` come fstype and source. Unescape `\NNN` octal.
- [ ] **Step 4:** Tests pass. Commit `feat(files): mounts and filesystem capabilities`.

### Task 3: Names for the destination filesystem

**Files:** Modify `crates/archr-player/src/files/mod.rs`. Test: `tests/arquivos_names.rs`.

**Interfaces:**
`pub fn valid_name_for(name: &OsStr, caps: &Caps) -> bool`. It covers
`valid_name` rules, and with `caps.fat_names` it also refuses
`<>:"\|?*` plus control characters, a trailing dot or space, and names
over 255 UTF-16 units. `valid_name_in` keeps its current behaviour for
S16.

- [ ] **Step 1: Failing tests.** `fat_refuses_colon` (`"a:b.sfc"` false
  on vfat, true on ext4). `fat_refuses_trailing_dot`.
  `non_utf8_name_valid_on_ext4` (bytes `b"caf\xe9.txt"`).
- [ ] **Step 2:** Run and see them fail. **Step 3:** Implement.
  **Step 4:** They pass. **Step 5:** Commit `feat(files): names valid for the destination filesystem`.

### Task 4: Paste with conflicts, durable copy, cross-filesystem move

**Files:** Modify `crates/archr-player/src/files/ops.rs`. Test: `tests/arquivos_paste.rs`.

**Interfaces (produces; `Op::Copy` and `Op::Move` stay as they are for S16):**
```rust
pub enum Choice { Replace, KeepBoth, Skip }
pub enum Policy { Ask, Always(Choice) }
pub struct Facts { pub size: u64, pub modified: Option<SystemTime>, pub dir: bool }
pub struct Question { pub name: OsString, pub dest: PathBuf, pub incoming: Facts,
                      pub existing: Facts, pub remaining: u32 }
Op::Paste { from: Vec<PathBuf>, to: PathBuf, cut: bool, policy: Policy }
impl Control { pub fn question(&self) -> Option<Question>;
               pub fn answer(&self, choice: Choice, all: bool); }
// Progress gains: pub file_bytes: u64, pub file_total: u64, pub skipped: u32
// Env gains: pub caps_of: Arc<dyn Fn(&Path) -> Caps + Send + Sync> (default: mounts::mount_of(..).fs.caps())
// OpError gains: TooBigForFs { name: OsString }, Removed (ENODEV/ENXIO/EIO on a vanished mount)
```

Behaviour that the tests pin down:
- **Same device and `cut`:** `rename(2)` with no byte copied. On a
  case-insensitive filesystem, a rename that only changes case goes
  through a temp name.
- **`cut` across devices:** copy each top item completely and `fsync` it,
  then delete that source item. The next item starts only after that.
- **Each file:** write to `<dest dir>/.arq_<pid>_<n>`, then `fdatasync`,
  then copy mode and mtime (when `caps.perms`), then `rename` into place.
  `Replace` renames over the existing file, so the old one is never
  deleted first. Every 32 MiB: `fdatasync` and
  `posix_fadvise(DONTNEED)` on both fds.
- **A conflicting folder:** "Replace" merges the folders, and the files
  inside go through the same question. The UI labels that button
  "Mesclar".
- **Preflight, before any write:** total size + `SPACE_MARGIN` against
  free space, every file ≤ `caps.max_file`, every name
  `valid_name_for` the destination, and not into itself.
- **Cancel:** removes the current temp file. Finished items stay. The
  outcome is `Cancelled`, and `Progress.items` says how many finished.
- **While waiting for an answer:** the job blocks on a `Condvar`. Cancel
  wakes it.

- [ ] **Step 1: Failing tests.**
  - `paste_same_fs_cut_renames` (the inode is kept).
  - `paste_cross_fs_cut_copies_then_deletes` (two trusted roots with `Env::dev` faked: the source is gone, the bytes are equal).
  - `conflict_asks_and_replace_keeps_atomicity` (`Control::question()`
    names the file; after `answer(Replace,false)` the destination holds
    the new bytes and no `.arq_` file is left).
  - `keep_both_names_with_number` (gives `Golden Sun (USA) (2).gba`).
  - `skip_all_applies_to_rest` (3 conflicts, one answer, `skipped == 3`).
  - `folder_conflict_merges`.
  - `too_big_for_vfat_refused_before_writing` (a sparse 4 GiB file to a
    root with `caps_of` vfat: `TooBigForFs`, nothing written).
  - `no_space_refused_before_writing`.
  - `cancel_mid_file_removes_temp` (cancel from `on_block`).
  - `source_vanishes_mid_copy_fails_clean` (`on_block` deletes the source
    dir: the job fails and no temp is left).
  - `progress_reports_file_and_total` (`file_total` is the file's size,
    `total` the sum).
  - `invalid_utf8_name_copies_byte_exact` (a name of bytes
    `b"caf\xe9.txt"` pasted between two ext4 folders keeps its bytes).
  - `fat_illegal_name_refused_before_writing` (`a?.txt` into a root whose
    `caps_of` is vfat gives `Failed(NameInvalid)`, and the destination
    stays empty).
- [ ] **Step 2:** They fail. **Step 3:** Implement `paste()` next to
  `copy_or_move`. Reuse `resolve`, `target_dir`, `scan`, `need_space` and
  `refuse_mounts`, and do not change them for S16. **Step 4:** All of
  `tests/files_ops.rs` and the new file pass.
  **Step 5:** Commit `feat(files): paste with conflict choice and durable copy`.

### Task 5: Trash per filesystem

**Files:** Create `crates/archr-player/src/files/trash.rs`. Test: `tests/arquivos_trash.rs`.

Layout: the FreeDesktop trash spec, as uid 0, at each mount's top
(`<mount root>/.Trash-0/{files,info}`). That gives `/storage/.Trash-0`,
`/storage/roms/.Trash-0` when ROMS is its own partition, `/roms2/.Trash-0`
and `/var/media/<x>/.Trash-0`. The `.trashinfo` file holds `Path=`
percent-encoded and relative to the mount root, and
`DeletionDate=YYYY-MM-DDThh:mm:ss` in local time. Moving into the trash is
always a `rename` on the same filesystem. There is no trash on read-only
mounts, protected paths or tmpfs. `files::list` hides `.Trash-0`, even
when hidden files are shown.

**Interfaces:**
```rust
pub const DIR: &str = ".Trash-0";
pub fn trash_for(path: &Path, mounts: &[Mount]) -> Option<PathBuf>;
pub struct TrashItem { pub trash: PathBuf, pub stored: OsString, pub original: PathBuf,
                       pub deleted: SystemTime, pub size: u64, pub dir: bool }
pub fn list(mounts: &[Mount], cancel: &AtomicBool) -> Vec<TrashItem>; // newest first, sizes by scan, ≤ 1000 items
Op::Trash(Vec<PathBuf>), Op::Restore { items: Vec<TrashItem>, policy: Policy }, Op::EmptyTrash(Vec<TrashItem>)
```

- [ ] **Step 1: Failing tests.**
  - `trash_moves_by_rename_and_writes_info` (the inode is kept and the
    info `Path` decodes to the original).
  - `same_name_twice_gets_unique_stored_name`.
  - `restore_puts_back_and_recreates_parent`.
  - `restore_conflict_uses_policy`.
  - `empty_removes_files_and_info`.
  - `orphan_info_or_file_is_listed_and_emptyable`.
  - `no_trash_on_read_only_mount` (`trash_for` gives `None`).
  - `listing_hides_trash_dir`.
  - `trash_root_is_dot_folder_ignored_by_index` (build
    `roms/.Trash-0/files/snes/x.sfc` and `roms/snes/a.sfc`, run
    `archr_index`'s game scan over `roms`; `x.sfc` must not appear).
- [ ] **Step 2:** They fail. **Step 3:** Implement. Write the info file
  with `O_EXCL` before the rename, and remove it if the rename fails.
  **Step 4:** They pass. **Step 5:** Commit `feat(files): trash per filesystem`.

### Task 6: Properties, SHA-256, permissions, owners, new-file templates

**Files:** Create `crates/archr-player/src/files/props.rs`. Test: `tests/arquivos_props.rs`.

**Interfaces:**
```rust
pub struct Props { pub kind: Kind, pub size: u64, pub modified: Option<SystemTime>,
                   pub created: Option<SystemTime>, pub mode: u32, pub uid: u32, pub gid: u32,
                   pub location: PathBuf, pub caps: Caps, pub read_only: bool }
pub fn props(path: &Path, mounts: &[Mount]) -> io::Result<Props>; // statx for btime; folder size via ops::scan on a job
pub fn sha256_job(path: PathBuf) -> HashJob;   // HashJob { progress(), cancel(), result() -> Option<Result<String, OpError>> }, 256 KiB blocks
pub fn mode_text(mode: u32) -> String;         // "-rwxr-xr-x"
Op::Chmod { path: PathBuf, mode: u32 }, Op::Chown { path: PathBuf, uid: u32, gid: u32 }
pub fn owners() -> (Vec<(u32, String)>, Vec<(u32, String)>); // /etc/passwd, /etc/group, sorted by id
pub enum Template { Txt, Sh, Cfg, Ini, M3u }
Op::NewFile { dir: PathBuf, name: OsString, template: Template }
```
Chmod and Chown on a filesystem without `caps.perms`/`caps.owner` give
`OpError::Unsupported`. `Template::Sh` writes `"#!/bin/bash\n\n"` and
sets 0755 when `caps.exec_bit`. The other templates write an empty file
with 0644. `NewFile` opens with `O_CREAT|O_EXCL`.

- [ ] **Step 1: Failing tests.** `mode_text_755`. `sha256_of_known_bytes`
  (`"abc"` gives `ba7816bf…15ad`). `sha256_cancel`. `chmod_on_vfat_unsupported`
  (`caps_of` faked). `sh_template_has_shebang_and_exec`.
  `new_file_never_overwrites`. `owners_parse_fixture` (passwd text with
  root and nobody).
- [ ] **Steps 2–4:** fail, implement, pass. **Step 5:** Commit `feat(files): properties, hash, permissions, templates`.

### Task 7: Recursive search by name

**Files:** Create `crates/archr-player/src/files/search.rs`. Test: `tests/arquivos_search.rs`.

**Interfaces:**
`pub fn search_job(root: PathBuf, needle: String, hidden: bool) -> SearchJob`.
`SearchJob { hits() -> Vec<Entry>, done() -> bool, cancel() }`. It matches
case-insensitively and ignores accents (NFD-free fold: lowercase plus a
fixed table for á→a, ç→c and the like). It does not follow links, does
not enter another mount below `root`, skips `/proc /sys /dev /run` and
`.Trash-0`, and stops at 2000 hits with `truncated()`.

- [ ] **Step 1: Failing tests.** `finds_nested_case_and_accent_insensitive`
  (`"pokemon"` finds `Pokémon Emerald.gba`). `does_not_follow_links`.
  `stops_at_cap`. `cancel_stops_walk`.
- [ ] **Steps 2–5:** fail, implement, pass, commit `feat(files): recursive name search`.

### Task 8: Places, favorites, recents, saved state

**Files:** Create `crates/archr-player/src/files/places.rs`. Test: `tests/arquivos_places.rs`.

**Interfaces:**
```rust
pub enum Shortcut { Games, Bios, Ports, Music, Videos, Config, Card2, Usb, System }
// paths: /storage/roms, /storage/roms/bios, /storage/roms/ports, /storage/roms/music,
// /storage/roms/videos, /storage/.config, /roms2 (only when mounted), first /var/media/* (only when mounted), /
pub struct Storage { pub label_key: &'static str, pub root: PathBuf, pub device: String, pub fs: Fs, pub free: u64, pub total: u64 }
pub fn storages(mounts: &[Mount]) -> Vec<Storage>;  // Cartão principal, 2º cartão, Pendrive (one per /var/media mount)
pub struct State { pub favorites: Vec<PathBuf>, pub recents: Vec<PathBuf>, pub sort: Sort,
                   pub descending: bool, pub hidden: bool, pub left: PathBuf, pub right: PathBuf }
pub enum Sort { Name, Size, Date, Kind }
pub const STATE: &str = "/storage/.config/arquivos/state.toml";
impl State { pub fn load(path: &Path) -> State; pub fn save(&self, path: &Path) -> io::Result<()>;
             pub fn visit(&mut self, dir: &Path); pub fn toggle_favorite(&mut self, p: &Path) -> bool; }
pub fn sort(entries: &mut [Entry], sort: Sort, descending: bool); // folders first, then natural_cmp
```
`visit` dedupes, puts the folder first and keeps at most 20. Favorites
keep at most 50. `save` is atomic: temp file, fsync, rename. A corrupt
file loads as the default.

- [ ] **Step 1: Failing tests.** `recents_dedupe_and_cap`.
  `favorites_cap_and_toggle`. `state_roundtrip_and_corrupt_default`.
  `storages_from_fixture_mountinfo` (labels and order: main, 2nd card,
  pendrive). `sort_size_desc_dirs_first`.
- [ ] **Steps 2–5:** fail, implement, pass, commit `feat(files): places, favorites, recents`.

### Task 9: Text buffer for the editor

**Files:** Create `crates/archr-player/src/files/text.rs`. Test: `tests/arquivos_text.rs`.

**Interfaces:**
```rust
pub const MAX_FILE: u64 = 2 << 20;
pub enum Encoding { Utf8, Utf8Bom, Cp1252 }
pub enum Eol { Lf, CrLf }
pub enum LoadError { TooBig(u64), Binary, Io(String) }
pub struct Pos { pub line: usize, pub col: usize }          // col in chars
pub struct Buffer { /* lines: Vec<String>, cursor, anchor, undo, redo, dirty, encoding, eol, final_newline, stamp */ }
impl Buffer {
  pub fn load(path: &Path) -> Result<Buffer, LoadError>;
  pub fn from_text(text: &str) -> Buffer;
  pub fn save(&mut self, path: &Path, force: bool) -> Result<(), SaveError>; // SaveError::ChangedOnDisk | Io
  pub fn insert(&mut self, s: &str); pub fn backspace(&mut self); pub fn delete(&mut self);
  pub fn newline(&mut self);  // keeps the line's indentation
  pub fn move_to(&mut self, p: Pos, select: bool); pub fn step(&mut self, dir: Dir, select: bool);
  pub fn selection(&self) -> Option<(Pos, Pos)>; pub fn selected_text(&self) -> String;
  pub fn cut(&mut self) -> String; pub fn select_all(&mut self); pub fn select_line(&mut self);
  pub fn undo(&mut self) -> bool; pub fn redo(&mut self) -> bool;
  pub fn find(&self, needle: &str, from: Pos, case: bool, back: bool) -> Option<(Pos, Pos)>;
  pub fn replace_all(&mut self, needle: &str, with: &str, case: bool) -> usize; // one undo step
  pub fn goto(&mut self, line: usize);
  pub fn line(&self, i: usize) -> &str; pub fn len(&self) -> usize; pub fn dirty(&self) -> bool;
  pub fn encoding(&self) -> Encoding; pub fn eol(&self) -> Eol; pub fn cursor(&self) -> Pos;
}
```
- **Decoding:** valid UTF-8 (a BOM is kept) is `Utf8`. Anything else
  decodes as Windows-1252 and saves back as 1252. A character 1252 cannot
  hold (typed in by the user) moves the file to UTF-8, and the status bar
  says so. A NUL in the first 8 KiB is `Binary`.
- **Line endings:** the majority of LF or CRLF decides, and saving writes
  that one. The final newline is kept as it was.
- **Undo:** groups of typed characters merge until a cursor jump, up to
  500 steps or 4 MiB. Older steps fall off.
- **Save:** temp file in the same folder, fsync, copy mode and owner,
  rename. The stamp (size, mtime) is checked unless `force`.

- [ ] **Step 1: Failing tests.** `utf8_bom_roundtrip_byte_exact`.
  `cp1252_roundtrip_byte_exact` (bytes `b"caf\xe9\n"`).
  `crlf_preserved`. `binary_refused`. `too_big_refused` (sparse 3 MiB).
  `typing_groups_into_one_undo`. `undo_cap_drops_oldest`.
  `selection_cut_and_paste`. `newline_keeps_indent`.
  `find_case_insensitive_wraps`. `replace_all_is_one_undo`.
  `save_detects_change_on_disk` (touch the file after load: save gives
  `ChangedOnDisk`, `force` saves). `save_keeps_mode` (0755 kept).
- [ ] **Steps 2–5:** fail, implement, pass, commit `feat(files): editor buffer`.

### Task 10: Syntax tokens and captured script runs

**Files:** Create `files/syntax.rs`; Modify `files/run.rs`. Test: `tests/arquivos_syntax_run.rs`.

**Interfaces:**
```rust
pub enum Lang { Sh, Ini, M3u, Plain }  pub fn lang_of(name: &str, first_line: &str) -> Lang; // shebang wins
pub enum Tok { Text, Comment, String, Keyword, Variable, Key, Section, Number }
pub fn tokens(lang: Lang, line: &str) -> Vec<(Tok, Range<usize>)>; // one line, no state across lines
pub struct Captured { /* child in its own session, reader thread, ring of 256 KiB */ }
impl Captured { pub fn start(path: &Path) -> io::Result<Captured>; // `bash -- path` for .sh, else the program; cwd = its folder; stdin null; stdout+stderr merged
  pub fn lines(&self, from: usize) -> (usize, Vec<String>); // first index kept, lines since `from`
  pub fn status(&self) -> RunStatus; // Running | Exited(i32) | Signalled(i32) | Stopped
  pub fn stop(&self); }            // SIGTERM to the group, SIGKILL after 3 s
```
Lines over 1000 chars are wrapped by the screen, not the buffer. Bytes
that are not UTF-8 are shown lossy. ANSI CSI sequences are stripped.

- [ ] **Step 1: Failing tests.** `sh_tokens_comment_string_var`
  (`echo "$HOME" # x`). `ini_section_key`. `shebang_selects_sh`.
  `captured_merges_stdout_stderr`. `captured_ring_drops_oldest` (a script
  printing 1 MiB). `captured_stop_kills_group` (a script that starts
  `sleep 100 &`; after stop, no `sleep` child left in the group).
  `ansi_stripped`.
- [ ] **Steps 2–5:** fail, implement, pass, commit `feat(files): syntax tokens and captured run`.

### Task 11: Code keyboard and physical keyboard in `archr-ui`

**Files:** Modify `crates/archr-ui/src/keyboard.rs` and `crates/archr-ui/src/input.rs`. Test: `crates/archr-ui/tests/keyboard_code.rs`.

**Interfaces:**
```rust
pub enum TextKey { Insert(String), Backspace, Delete, Enter, Tab, Left, Right, Up, Down,
                   Home, End, PageUp, PageDown, Shortcut(char) /* Ctrl+letter */, Escape, Select(bool) /* shift held */ }
Mode::Code                          // letters, digits, symbols for sh/ini (#+= layer: $ { } [ ] | & ; < > " ' ` ~ \ / = - _),
                                    // bottom row: ABC, #+=, Tab, espaço, ←, →, ⏎, ⌫, OK
impl Keyboard { pub fn key(&mut self, b: Button) -> Option<TextKey>; } // Mode::Code only; OK = Escape
pub fn text_event(e: &Event) -> Option<TextKey>; // SDL TextInput + KeyDown of editing keys, Ctrl+letter
```

- [ ] **Step 1: Failing tests.** `code_keyboard_types_symbol_layer`
  (navigate to `$`, A gives `Insert("$")`). `code_keyboard_enter_and_backspace`.
  `text_event_ctrl_s` (a KeyDown `S` with `LCTRLMOD` gives `Shortcut('s')`).
  `text_event_textinput` (`"ç"` gives `Insert("ç")`).
- [ ] **Steps 2–4:** fail, implement, pass. Draw `Mode::Code` with the
  existing keyboard renderer (`render/keyboard.rs`), using the FileName
  layout's bottom row. **Step 5:** Commit `feat(ui): code keyboard and text events`.

### Task 12: Screen ids, fixtures and the two panes (S40a)

**Files:** Modify `src/nav.rs`, `src/screens/mod.rs`, `src/fixture.rs`, `src/lib.rs` (`pub mod arquivos;`). Create `src/arquivos/mod.rs`, `src/arquivos/panes.rs`. Test: `tests/arquivos_screens.rs`.

**Interfaces:**
```rust
// nav.rs: ScreenId::{S40a,S40b,S40c,S40d,S40e,S40f,S40g,S40h,S40i,S40j,S40k,S40l,S40m,S40n,S40o,S40q}, slugs "s40a".., all in REGISTERED
pub struct Pane { pub dir: PathBuf, pub listing: Listing, pub scroll: Scroll, pub marked: HashSet<PathBuf>, pub lock: bool }
pub struct Arquivos { pub panes: [Pane; 2], pub focus: usize, pub clip: Option<Clip>, pub state: State,
                      pub mounts: Vec<Mount>, pub standalone: bool }
pub struct Clip { pub paths: Vec<PathBuf>, pub cut: bool, pub from: PathBuf }
pub fn installed(cx: &Cx) -> bool; // marker /storage/.config/archr-launcher/system-apps holds "arquivos" and /usr/bin/start_archfiles.sh exists (both via cx.at)
pub struct PanesScreen { pub(crate) a: Rc<RefCell<Arquivos>>, .. } // the shared state for its modals
```
S40a follows the mock-up. Header: breadcrumb "Módulos / Arquivos" in
standalone mode, "Archer Player / Arquivos" from the player, plus clock
and battery as in the player chrome. Each pane has a path bar
(`screens::files::path_bar`) with "N itens", and a lock glyph when the
folder is protected or read-only. Rows show a kind tile, the name and the
size. The unfocused pane is drawn at 60 % ink. The status line reads
"N selecionado(s) · size".

Footer: A Abrir, X Selecionar, Y Ações, L1/R1 Painel, B Voltar.
L2/R2 jump `files::JUMP` rows. SELECT opens Buscar (S40k) and START opens
Exibir (S40l). B goes to the parent folder; at a Locais root (a shortcut,
a storage root or `/`) it opens S40b. Listing runs on `Jobs` as S16 does
it (`list_dir`), and both panes refresh when a job ends.

Fixture: build `roms/snes` and `roms/gba` exactly as in the mock-up
(sparse files with the mock's sizes and mtimes), with
`Super Mario World (USA).sfc` focused and marked.

- [ ] **Step 1: Failing tests** (in `arquivos_screens.rs`, which drives a
  screen with `Cx::fixture` and buttons, as `files_screens.rs` does).
  - `l1_r1_switch_focus`.
  - `x_marks_and_status_counts_size`.
  - `b_at_shortcut_root_opens_places`.
  - `read_only_folder_shows_lock_and_greys_paste`.
  - `select_all_on_truncated_listing_says_so` (a folder of 4097 sparse
    files; Select all gives the toast "Só os 4096 primeiros foram selecionados").
  - `pane_on_vanished_mount_falls_back_to_places` (remove the pane's
    folder, then poll: the pane is at S40b with a toast).
  - `standalone_b_at_places_exits` (Nav::Quit) /
    `in_player_b_at_places_pops`.
- [ ] **Step 2:** They fail. **Step 3:** Implement. **Step 4:** They
  pass. `cargo test -p archr-player --test captures` is green for `s40a`.
  **Step 5:** Run `tools/arch-player/compare.sh s40a` and look at the
  pair. The structure has to match the mock-up. Commit
  `feat(arquivos): two panes`.

### Task 13: Locais (S40b)

**Files:** Create `src/arquivos/places.rs`; modify fixture and tests.

S40b follows the mock-up: three columns (ATALHOS · FAVORITOS · RECENTES)
and a storage band (ARMAZENAMENTO, with a free/total bar per storage).
‹ › moves between columns, ↑↓ within one. A opens the entry in the
focused pane. Y adds or removes a favorite (on a favorite or a recent).
B goes back to the panes; in standalone mode at the top level B leaves the
app. A shortcut whose folder is missing is hidden (2º cartão, Pendrive).

- [ ] **Step 1: Failing tests.** `places_hide_missing_card2`.
  `a_opens_in_focused_pane`. `y_toggles_favorite_and_saves` (the state
  file holds it). `storage_band_shows_free_of_total`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40b` with the
  mock-up, commit `feat(arquivos): Locais`.

### Task 14: Actions (S40c), new file (S40d), view sheet (S40l), name keyboard (S40o)

**Files:** Create `src/arquivos/actions.rs`.

- **S40c** is the mock-up's menu over the panes, with the item's name,
  size and folder on top. Copiar, Recortar, Colar aqui, Renomear,
  Apagar…, Novo arquivo, Nova pasta, Permissões, Propriedades, and
  Adicionar/Remover dos favoritos. An item that would be refused is
  greyed, with its reason as the hint: a protected or read-only place, no
  clipboard, or permissions on a filesystem without them. With items
  marked, the actions apply to all of them (Renomear only with one item).
  Colar aqui starts `Op::Paste` from `clip.from` into the focused pane
  with `Policy::Ask`.
- **S40d** is the NOVO ARQUIVO submenu: Texto .txt, Script .sh (#!/bin/bash,
  executável; the line reads "sem bit de execução neste cartão" when
  `!caps.exec_bit`), Configuração .cfg, Configuração .ini, Lista de discos
  .m3u. Then S40o asks for the name with the default `novo.<ext>` and the
  stem selected. The editor opens on the new file.
- **S40o** is the name keyboard. It reuses `Mode::FileName` and S16h's
  drawing, and checks the name with `valid_name_for` for the pane's
  filesystem. It serves Renomear, Nova pasta and the new file.
- **S40l (Exibir, START)** has no mock-up: a sheet in S40c's style.
  Ordenar por (Nome, Tamanho, Data, Tipo; A toggles the direction, shown
  with ↑ or ↓), Mostrar ocultos (toggle), Selecionar tudo, Inverter
  seleção, Locais, Lixeira. Choices go to `State` and are saved.

- [ ] **Step 1: Failing tests.** `menu_greys_paste_without_clip`.
  `menu_marked_applies_to_all` (Copiar with 3 marked gives a clip of 3).
  `rename_disabled_with_many`. `new_sh_on_vfat_says_no_exec_bit`.
  `new_file_opens_editor` (Nav pushes S40h). `name_keyboard_refuses_fat_illegal`.
  `view_sheet_sort_size_persists`. `invert_selection`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40c` and `s40d`
  (S40l and S40o have no mock-up: check them against S40c's style),
  commit `feat(arquivos): actions, new file, view, names`.

### Task 15: Paste progress (S40e) and conflict (S40f)

**Files:** Create `src/arquivos/transfer.rs`.

- **S40e** follows the mock-up: "Copiando N itens" or "Movendo N itens",
  `from → to`, the current file with a bar and "1,9 / 3,0 MB", "2 de 5 ·
  46 %", the total bar with "6,6 / 14,0 MB", speed, and ETA ("falta menos
  de 1 min", from `ops::eta`). B cancels. It only shows when the job
  outlives `MODAL_AFTER` (150 ms). The result is a toast: "5 itens
  copiados", "3 de 5 copiados (cancelado)", or the error (`error_text`
  plus the new errors `TooBigForFs`, `Removed`, `NameInvalid` with the
  name).
- **S40f** opens when `Control::question()` is `Some`. It follows the
  mock-up: "Já existe no destino", the name and folder, O QUE CHEGA / O
  QUE ESTÁ LÁ with size and date, and the buttons Substituir (or Mesclar
  for a folder), Manter os dois (with the resulting name), Pular. X
  toggles "Aplicar a todos (N restantes)". B cancels the whole job.

- [ ] **Step 1: Failing tests.** `progress_shows_after_150ms_only`.
  `conflict_screen_answers_control` (A on "Manter os dois" calls
  `answer(KeepBoth,false)`). `apply_all_toggle_with_x`.
  `folder_conflict_label_is_mesclar`. `cancel_toast_counts_done`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40e` and `s40f`,
  commit `feat(arquivos): progress and conflicts`.

### Task 16: Delete question (S40g) and trash (S40j)

**Files:** Create `src/arquivos/delete.rs`.

- **S40g** follows the mock-up: "Apagar N itens?", the total size and
  folder, up to 3 names, then Mover para a lixeira ("Dá para restaurar
  depois"), Apagar definitivamente ("Não dá para desfazer"), Cancelar.
  Cancelar has the focus at first. The trash option is greyed, with
  "Sem lixeira neste local", when `trash_for` is `None` for any item.
- **S40j** follows the mock-up: ITEM · ORIGEM | APAGADO, and a total of
  "N itens · size". A restores the focused or marked items (conflicts go
  to S40f). X marks. Y empties: it asks "Esvaziar a lixeira? N itens ·
  size · Não dá para desfazer", with Cancelar focused. B goes back.
  It is reached from S40l (Lixeira) and from Locais (a "Lixeira" row at
  the end of ATALHOS when it is not empty; owner to confirm, see
  Questions).

- [ ] **Step 1: Failing tests.** `delete_defaults_to_cancel`.
  `trash_option_disabled_on_read_only`. `delete_trash_then_restore_roundtrip`
  (through the screens). `empty_asks_first`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40g` and `s40j`,
  commit `feat(arquivos): delete and trash`.

### Task 17: Permissions and properties (S40i)

**Files:** Create `src/arquivos/props.rs`.

S40i follows the mock-up. PERMISSÕES is a 3×3 grid (Dono, Grupo, Outros ×
LER, GRAVAR, EXECUTAR); A toggles a cell, and the octal and `-rwxr-xr-x`
follow. Dono and Grupo cycle with ‹ › over `owners()`. X applies
(`Op::Chmod`, then `Op::Chown` if changed). PROPRIEDADES lists Tipo,
Tamanho (computed for a folder), Local, Modificado and Criado, and
SHA-256 "—" until Y computes it (with progress, cancellable with B; files
only). When `!caps.perms`, the grid is greyed with "Este cartão (exFAT)
não guarda permissões nem dono" and X does nothing. When the place is
read-only, the lock shows and X is greyed.

- [ ] **Step 1: Failing tests.** `toggle_updates_octal_text`.
  `apply_calls_chmod_with_mode`. `perms_disabled_on_exfat_with_reason`.
  `sha_on_demand_shows_digest`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40i`, commit
  `feat(arquivos): permissions and properties`.

### Task 18: Search (S40k)

**Files:** Create `src/arquivos/search.rs`.

No mock-up. S40k uses S40a's pane style at full width. SELECT on a pane
opens the `Mode::Search` keyboard. The title reads `Buscar "x" em
roms/snes`, and results stream in as rows with the name, the folder
relative to the root, and the size. A footer says "Buscando…" or "N
encontrados (limite 2000)". A opens the hit's folder in the focused pane
with the hit focused. B stops the search and goes back.

- [ ] **Step 1: Failing tests.** `search_streams_and_opens_folder_with_focus`.
  `b_cancels_job`. `cap_notice`.
- [ ] **Steps 2–5:** fail, implement, pass, capture, commit `feat(arquivos): search`.

### Task 19: Editor (S40h), find/replace (S40q), config warning (S40m)

**Files:** Create `src/arquivos/editor.rs`.

- **S40h** follows the mock-up. Header "Arquivos / folder / name" with ●
  when dirty. A top hint strip: Salvar START · Desfazer L1 · Buscar R1 ·
  Ir para linha SELECT. A line-number gutter, tokens coloured from theme
  roles (Comment = `muted`, String = `success`, Keyword = accent,
  Variable = `highlight` mix, Key/Section = `text_secondary`), a
  selection fill and a caret. A status line "Ln 15, Col 35 · 25
  selecionados" | "UTF-8 · LF · Bash". Footer: A Editar, Y Teclado, L2/R2
  Selecionar, X Copiar e colar, B Sair.
- **Navigation mode:** the D-pad moves the caret. Holding L2 or R2 while
  moving extends the selection. A or Y shows the docked `Mode::Code`
  keyboard (the text area shrinks so the caret line stays visible), whose
  keys go through `Keyboard::key`. B on the keyboard hides it. X opens a
  menu: Copiar, Recortar, Colar, Selecionar linha, Selecionar tudo,
  Refazer. START saves, L1 undoes, R1 opens S40q, SELECT opens the
  `Mode::Digits` keyboard for "Ir para linha".
- **Physical keyboard:** while S40h is on top, `app` sends
  `input::text_event` results to the screen and not
  `input::button_event`, so the arrow keys move the caret and do not act
  as the D-pad. Supported: Ctrl+S/Z/Y/F/G/C/X/V/A, Shift+arrows, Esc = B.
- **B with changes:** asks Salvar / Descartar / Cancelar. A file over
  `MAX_FILE` or a binary file never opens: the toast says why.
- **S40q** (no mock-up; a bar above the status line): Buscar field,
  Substituir field, Diferenciar maiúsculas toggle, Próximo/Anterior,
  Substituir, Substituir tudo ("N substituídos").
- **S40m** (no mock-up; S40g's dialog style): it opens before a file
  under `/storage/.config` enters the editor. "Arquivo de configuração do
  sistema. Um erro aqui pode impedir um emulador ou o console de
  funcionar." Then Editar mesmo assim, Só ler, Cancelar (focused). Só ler
  opens S40h read-only (no keyboard, START greyed). "Editar mesmo assim"
  copies the original to `<name>.bak` (replacing an older `.bak`) before
  the first save of the session.
- **Rendering:** only visible lines are drawn. Line tokens are cached for
  the visible window, keyed by line index and buffer revision, and the
  cache is cleared when the window moves past it.

- [ ] **Step 1: Failing tests.** `dpad_moves_caret_l2_extends_selection`.
  `keyboard_insert_marks_dirty_dot`. `start_saves_and_clears_dirty`.
  `b_dirty_asks_three_choices`. `config_file_warns_first_defaults_cancel`.
  `read_only_mode_refuses_edits`. `bak_written_once_per_session`.
  `physical_ctrl_s_saves` (inject `TextKey::Shortcut('s')`).
  `goto_line_moves_caret`. `replace_all_counts`. `too_big_toast_no_open`.
- [ ] **Steps 2–5:** fail, implement, pass, compare `s40h` (S40m and
  S40q against S40g's style), commit `feat(arquivos): text editor`.

### Task 20: Opening files and script output (S40n)

**Files:** Create `src/arquivos/output.rs`; modify `src/arquivos/panes.rs` and `src/screens/files.rs` (factor out `pub(crate) fn open_file(cx: &mut Cx, entry: &Entry) -> Nav` from FilesScreen; S16a calls it the same way as before).

What A does, by kind:
- **Dir:** enter.
- **Archive:** S16b (`ArchiveScreen`, reused as it is).
- **Playlist or Station:** S16d.
- **Audio or Video:** what S16 does (the daemon plays, the player screen
  opens; B comes back to Arquivos).
- **Text:** S40h.
- **Script or Exec:** a question in the S16k style with Ver a saída aqui
  (S40n), Em tela cheia (exit 43 handoff, `run::request`, `mini: true`),
  Editar (S40h, scripts only) and Cancelar.
- **Other:** S40i.

S40n has no mock-up: S40h's text area in mono, auto-scrolling, with the
title "Executando start.sh…" or "Terminou (código 0)" or "Parado". B
stops (`Captured::stop`), and a second B closes. ↑↓ scroll and turn
auto-scroll off. START turns it back on.

- [ ] **Step 1: Failing tests.** `a_on_sh_asks_run_choice`.
  `output_screen_streams_and_b_stops`. `audio_opens_like_s16`
  (`open_file` gives the same `Nav` for both screens).
  `fullscreen_choice_writes_request_and_quits_43`.
- [ ] **Steps 2–5:** fail, implement, pass, capture `s40n`, commit `feat(arquivos): open by kind and script output`.

### Task 21: Standalone entry, start script, and the player's Files card

**Files:**
- Modify: `crates/archr-player/src/main.rs` (`--arquivos [--dir D]`), `src/app.rs` (`Options { arquivos: Option<PathBuf>, .. }`; standalone: no splash or onboarding, start on S40a, Nav::Quit at Locais), `src/screens/home.rs:111` (Files → `if arquivos::installed(cx) { S40a } else { S16a }`)
- Create: `<distribution>/multimedia/arch-player/scripts/run-request.sh` (the `run_request` function moved out of `start_archplayer.sh`), `start_archfiles.sh`
- Modify: `start_archplayer.sh` (sources `/usr/lib/archr/run-request.sh`), `package.mk` (installs both)
- Test: `tools/arch-player/test_start_script.sh` (extend), `tests/arquivos_screens.rs`

`start_archfiles.sh [DIR]`:
1. `set_kill set "archr-player"`.
2. Start `archr-playerd` if it is not active.
3. Run `archr-player --arquivos [--dir DIR]`.
4. Exit codes: 43 runs `run_request` (same contract); 129, 130 and 143
   become 0.

- [ ] **Step 1: Failing tests.** `home_files_opens_s40a_when_marker` (the
  `cx.at` root holds the marker and the script) /
  `home_files_opens_s16a_without_marker`. In `test_start_script.sh`,
  `start_archfiles` with a fake binary that exits 43 after writing a
  request runs the requested script once, and the player script still
  passes its old cases.
- [ ] **Steps 2–4:** fail, implement, pass. **Step 5:** Commit in both
  repos: `feat(arquivos): standalone entry and player fallback`.

### Task 22: Launcher API 5, system apps

**Files:** Create `crates/archr-launcher/src/modules/system_app.rs`. Modify `modules/manifest.rs`, `modules/mod.rs` (`open_app`), `modules/registry.rs` (marker on save), `src/library.rs` (`Outcome::SystemApp`), `crates/archr-ui/src/state.rs` (`Outcome::SystemApp(PathBuf)`). Test: `crates/archr-launcher/tests/modules.rs` (extend), `tests/library.rs`.

**Interfaces:**
```rust
pub const API_5: i64 = 5;
pub const KNOWN: &[(&str, &str)] = &[("arquivos", "/usr/bin/start_archfiles.sh")];
pub const MARKER: &str = "system-apps";        // in the launcher's store dir, one id per line
pub fn start_of(entry: &str) -> Option<&'static str>;
pub fn write_marker(dir: &Path, ids: &[String]) -> io::Result<()>; // atomic; empty list removes the file
// manifest: runtime = "system" needs api_version >= 5, entry ∈ KNOWN, [app] with label/icon, permissions.files = true;
// no entry file in the package, no mode, no uid, no process; any other permission or [[settings.pages]] is an error.
// Permission token "files": "Lê, muda e apaga todos os seus arquivos; roda como o sistema" (amber).
```
`open_app(id)` for a system module returns `Outcome::SystemApp(start)`,
and `library` writes it with `write_next` the same way as
`Outcome::ArcherPlayer`. If the start script is missing, the toast is
`modules.system_missing` ("Precisa de uma atualização do sistema").
`--check-module` accepts a system manifest without code.

- [ ] **Step 1: Failing tests.**
  - `system_runtime_needs_api_5`.
  - `system_entry_must_be_known` (`entry = "x"` is an error).
  - `system_refuses_other_permissions`.
  - `system_module_never_spawns` (the executor records no command).
  - `marker_lists_enabled_consented_system_apps` (disabled: not listed;
    removed: file gone).
  - `open_system_app_hands_off_start_script` (`write_next` gets
    `/usr/bin/start_archfiles.sh`).
  - `missing_start_script_toasts`.
  - `check_module_accepts_codeless_system_manifest`.
- [ ] **Steps 2–4:** fail, implement, pass (`cargo test -p archr-launcher`
  in full). **Step 5:** Commit `feat(modules): API 5 system apps (Arquivos)`.

### Task 23: Locales in six languages

**Files:** Modify `locales/{pt_BR,en,es,ru,de,zh_CN}.toml`. Test: `crates/archr-player/tests/arquivos_i18n.rs`.

pt_BR is the source and every text comes from the mock-ups. The others
are translated. Plurals use the `{ one, other }` form already in the
files.

- [ ] **Step 1: Failing tests.** `every_arquivos_key_in_six_locales`
  (the set of `arquivos.*` keys in pt_BR equals the set in each other
  file). `captures_fit_in_every_language`: `capture_all_in` over every
  `S40*` at 640×480 for the 6 languages asserts no text box is cut
  (the same assertion as `captures.rs`).
- [ ] **Steps 2–4:** fail, translate, pass. Shorten a text when needed;
  never shrink fonts below the theme's sizes. **Step 5:** Commit
  `i18n(arquivos): six locales`.

### Task 24: The module repository

**Files (new repository `archr-linux/archr-module-arquivos`, local `/media/disco-local/ArchR/archr-module-arquivos`):** `module.toml`, `locales/{en,pt_BR,es,ru,de,zh_CN}.toml`, `icons/folder-open.svg` (Lucide 0.468.0 unmodified), `preview.png` (the S40a capture at 640×480), `LICENSE` (GPL-2.0-or-later, as the player), `README.md`.

```toml
id = "arquivos"
version = "1.0.0"
api_version = 5
name = { en = "Files", pt_BR = "Arquivos", es = "Archivos", ru = "Файлы", de = "Dateien", zh_CN = "文件" }
icon = "folder-open"
[run]
runtime = "system"
entry = "arquivos"
[app]
label = "@app.name"
subtitle = "@app.subtitle"
icon = "folder-open"
[permissions]
files = true
```
- [ ] **Step 1:** `archr-launcher --check-module /media/disco-local/ArchR/archr-module-arquivos`.
  Expected: no errors.
- [ ] **Step 2:** On a PC run of the launcher, install it from a local
  folder. Check the permission page shows the amber "files" line, the
  carousel row "Arquivos" appears, and A hands off (`next` file content).
- [ ] **Step 3:** Commit and tag `v1.0.0` locally. **Publishing the
  release, adding the topic and signing the reviewed list
  (`tools/sign-reviewed`) wait for the owner** (Task 27).

### Task 25: Packaging

**Files:** `<distribution>/multimedia/arch-player/package.mk` (the pin
moves to the commit that carries Tasks 2–23; install `start_archfiles.sh`
to `/usr/bin` and `run-request.sh` to `/usr/lib/archr/`), and the same
in the RK3562 tree. `PKG_LONGDESC` adds "and Arquivos".

- [ ] **Step 1:** Build the package for RK3326 under the memory-limited
  scope. Expected: `/usr/bin/start_archfiles.sh` and
  `/usr/lib/archr/run-request.sh` are in the package listing.
- [ ] **Step 2:** Run `tools/arch-player/test_start_script.sh`. Expected:
  PASS.
- [ ] **Step 3:** Commit `arch-player: Arquivos entry script`.

### Task 26: Documentation and version

**Files:**
- `Cargo.toml` → 0.20.0, and every "hoje 0.19.x" in docs.
- `docs/modulos.md`: intro (API 5) and new **§11 "API 5 — apps do
  sistema"** (why, the allowlist, `files` permission, marker, no process).
- `docs/arquivos.md`: new. What it does, the screens and buttons, the
  trash layout, filesystem limits (FAT 4 GiB, no permissions or exec bit
  on exFAT/vfat), files and limits, how the player chooses S40a or S16a.
- `docs/arch-player/paridade.md`: F123–F133 note "substituído pelo
  Arquivos quando instalado".
- Site: `archr-website/content/docs/modules.mdx` and `.pt-BR.mdx`
  (system apps and Arquivos), plus a new `files.mdx` and `files.pt-BR.mdx`
  with an entry in `meta.json` and `meta.pt-BR.json`. Run the site's full
  build before any push.
- Skill: `/media/disco-local/ArchR/archr-skills/archr-launcher-dev/references/modules.md`
  (API 5).

- [ ] **Step 1:** Edit. **Step 2:** Run `npm run build` in
  `archr-website`. Expected: success.
- [ ] **Step 3:** Commit each repository: `docs: Arquivos and API 5`.

### Task 27: Console verification and release

- [ ] **Step 1: Baseline before the change** (on the 0.19.1 build):
  `tools/arch-player/bench-player.sh` for S16a open, plus a 1 GiB copy
  `/storage/roms → /roms2` with the S16 engine, timed on .14 and .16.
  Keep the numbers in `docs/arch-player/medidas-arquivos.md`.
- [ ] **Step 2:** Install the build on .14 (scripted buttons) and .16 (by
  hand), muted. Capture every S40 screen on the device
  (`tools/arch-player/screens-console.sh s40`) and compare each one with
  its mock-up on the compare page. Fix differences before going on.
- [ ] **Step 3: RSS ≥ 20 min** on .14 and .16
  (`tools/arch-player/app-rss-console.sh`, Arquivos standalone). The
  script loops a copy, the editor on a 2 MiB file, a search over
  `/storage/roms` and the trash. RSS must flatten (no growth over the
  last 10 min) and stay within 10 % of the player's plan-5 figure.
- [ ] **Step 4:** Rerun Step 1 with the new engine. A paste on the same
  pair must be no slower than S16's copy by more than noise. S16a's open
  must not change.
- [ ] **Step 5:** Run real cases on the device:
  - Unplug the pendrive mid-copy (on .14 with an OTG drive).
  - Trash and restore on exFAT and on ext4.
  - Edit `/storage/.config/retroarch/retroarch.cfg` (warning, `.bak`).
  - Run a `.sh` in both modes.
  - Use a BT keyboard in the editor.
  - On the launcher side, confirm the carousel row, the handoff and that
    the Files card opens S40a.
- [ ] **Step 6: Release** (follow `liberar-como-update` and
  `publicar-sem-esperar-ok`).
  1. Push and release the module repository, and add the topic. **The
     owner signs the reviewed list.**
  2. Bump the launcher pin, then do the update build and the update.
  3. `npm run changelog:add -- launcher "new feature: Arquivos, two-pane file manager module" --block <update id>`.
  4. `npm run changelog:add -- system "new: system apps in the module store (API 5)" --block <update id>`.
  5. `npm run changelog:check`, then `npm run changelog:publish`.
  6. Update the graph:
     `graphify update /media/disco-local/ArchR`, then
     `graphify export obsidian --graph graphify-out/graph.json --dir archr-vault`.

---

## Questions only the owner can answer

1. **Distribution model.** This plan puts Arquivos' code in the system
   (the `arch-player` package, updated by system updates), and the Loja
   module only activates it. Root code cannot come in a Loja tarball
   without breaking the module security model. Is that acceptable? The
   alternative is for the Loja to install a signed pacman package
   (`archr-update` would need an "install optional package" command and
   internet at install time).
2. **480×320.** The player shell is captured at 640×480, 720×720 and
   1024×768, and not at 480×320, which the launcher supports. Does
   Arquivos need 480×320 in this version?
3. **Activated by default on new images?** Or only after a Loja install,
   which is what this plan does?
4. **Trash policy.** Should the trash empty itself after N days or above
   N % of the card? The plan has no automatic emptying. And should Locais
   show a "Lixeira" row when the trash is not empty?

## Owner's answers (2026-12-23 01:46, binding; they override any earlier assumption in this plan)

1. The Arquivos code ships with the system (normal updates, `arch-player` package); the Loja entry only switches it on. Approved.
2. 480×320 is **required** in this version: add captures and layouts at 480×320 for every Arquivos screen.
3. Arquivos is **on by default** (new images and existing consoles after the update); the Loja entry can still switch it off.
4. Trash empties itself: items older than 30 days are removed automatically (at most once a day, never while a copy is running), and the "Locais" list shows a "Lixeira" row when the trash is not empty.
