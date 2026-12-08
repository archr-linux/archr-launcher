# Arch Player, plan 2 (phase 4): daemon, music, video, mini-player

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the core of Arch Player: the playback daemon `archr-playerd`,
the `archr-player` app with the library, the music player and the video
player, and the L3+R3 mini-player card in `archr-osd`, installable on the
test consoles behind an opt-in entry, never slower than gmu/mpv.

**Architecture:** Architecture B of the spec. `archr-playerd` owns libmpv,
the queue, resume positions, equalizer and sleep timer, and serves a JSON
lines API on a Unix socket; music never needs the app. `archr-player` is
UI only (SDL2 through `archr-ui`), with the library index of its own. Video
is path B (spike decision): libmpv `vo=gpu` on its own Wayland surface,
the app's controls composited above it; Task 1 measures that overlay first
and picks one of two overlay mechanisms (or stops the video work). The
mini-player is a new card in `archr-osd`, which already draws over games.

**Tech Stack:** Rust 2021 (workspace `archr-launcher`), sdl2 0.38 via
`archr-ui`, libmpv (mpv 0.38 rev 4, client API, hand-written FFI),
`lofty` (tags and embedded pictures, every format), libpulse-simple through
pipewire-pulse (visualizer capture), `smithay-client-toolkit` 0.19 and
`tiny-skia` (archr-osd), serde/serde_json, systemd, bash, the distribution's
cargo cross build.

**Spec:** `docs/superpowers/specs/2026-12-08-arch-player-design.md`
(approved 08/12/2026). Plan 1 outputs this plan argues from:
`docs/arch-player/paridade.md` (F001-F167, S00-S24),
`docs/arch-player/baseline.md` (the "never slower" gate),
`docs/arch-player/spike-video.md` (path B), `docs/arch-player/raw/ledger-plan1.md`,
mockups `docs/arch-player/maquetes/` (render with `node build.js`; the
approved set is the board artifact 5PcWSfpuziY5rbRBTvmRoE).

## Global Constraints

- No KPlayer feature may be removed; the only exceptions are system themes
  and system languages (and the `replaced` rows in `paridade.md`).
- No pirate URLs anywhere in code, tests, fixtures or docs.
- Never slower: every Arch Player number must match or beat the matching
  row of `docs/arch-player/baseline.md` on .14 libmali, .14 panfrost and
  .16 (start_ms, cpu_pct, rss_mb, drops). A failing row blocks the step
  that replaces that player; it is never waved through.
- Launcher quality: industrial and lean; no clone or allocation per frame
  for data that did not change; every cache has a fixed bound; measure
  ms/frame (p50/p95) and RSS on .14 and .16; RSS watched for at least
  20 minutes on both before anything is published.
- Visual before ms: beauty first; 10-50 ms do not matter; no rigid 300 ms
  target.
- Approved mockup is a contract: every screen is captured at 640x480,
  720x720 and 1024x768 and compared side by side with its mockup before it
  counts as done. Mockup ids are the screen ids in code (`s07a` ...).
- System themes (store themes included) and system languages; no theme or
  language of the player's own. Strings live in `locales/*.toml` under the
  `player.` prefix, all six locales (en, es, pt_BR, ru, de, zh_CN).
- Controller only; on-screen keyboard from `archr-ui`. Arch R convention: A
  confirms, B goes back (`maquetes/controls.js` is the binding table).
- Music and radio keep playing over games; video and IPTV stop when the app
  is left (including when the app dies).
- Adult module gated by consent + 18+ (plan 3; nothing in this plan may
  expose it).
- SemVer: every change to a launcher crate (`archr-ui`, `archr-osd`,
  `archr-launcher`) bumps `[workspace.package] version` in `Cargo.toml`;
  docs say "hoje X.Y.Z". The player crates carry their own version
  starting at `0.1.0`, bumped on every change.
- `cargo fmt` only on the files touched (`rustfmt --edition 2021 <files>`),
  never `cargo fmt -p`.
- Memory on the PC: builds and graphify run under
  `systemd-run --user --scope -p MemoryMax=8G`.
- Console tests: .14 (R36S Soysauce, 640x480, libmali and panfrost) and .16
  (RG43V PRO, 1024x768) over SSH; mute first
  (`wpctl set-mute @DEFAULT_AUDIO_SINK@ 1`), backup before installing and a
  written rollback, never inject button presses (a person presses them, or
  the test drives the daemon socket).
- Commits: no AI attribution, no mention of Claude or Anthropic.
- Before exploring code: `graphify query "<q>" --graph
  /media/disco-local/ArchR/graphify-out/graph.json`; after merging this
  plan: `graphify update` and `graphify export obsidian`.
- Parity rows go to `done` only with console evidence (date, console,
  what was seen) in the Evidence cell.

## Review Focus

- A music file with an embedded cover: libmpv treats the picture as a video
  track and opens a window over the app or the game. Expected: music never
  opens a window (`vid=no`, `audio-display=no` for `Kind::Music`). Test in
  Task 5.
- The app crashes or is killed while a video plays: mpv's fullscreen window
  would stay over the launcher. Expected: the daemon stops video and
  streams when the client that started them disconnects. Test in Task 4.
- Missing media: a file deleted, an SD card or USB stick removed, a resume
  entry or playlist pointing at nothing. Expected: an error event, the
  queue skips to the next playable item, stale resume entries are dropped,
  nothing panics. Tests in Tasks 3, 4 and 8.
- Hostile library contents: non-UTF-8 names, broken tags, a 20 MB embedded
  PNG, 10 000 files in one folder, deep symlink loops. Expected: the scan
  keeps its bounds (depth 8, 4096 items, pictures capped), skips what it
  cannot read and never follows a loop. Tests in Task 8.
- The mini-player over a game: the pad must never stay grabbed. Expected:
  `EVIOCGRAB` released on close, on the daemon becoming unreachable, on a
  pad unplugged and when `archr-osd` exits; the game sees no navigation
  presses while the card is open. Tests in Task 16.

---

## File structure

- `crates/archr-player-proto/` (new): socket API types, encode/decode,
  socket path, blocking client. Used by the daemon, the app, `archr-osd`
  and the launcher.
- `crates/archr-playerd/` (new): the daemon. `queue.rs` (pure queue
  model), `server.rs` (socket, clients, ownership), `state.rs`
  (the state machine over an `Engine`), `engine.rs` (trait + fake),
  `mpv/ffi.rs` + `mpv/mod.rs` (libmpv engine), `eq.rs` (18 presets),
  `resume.rs`, `sleep.rs`, `gpu.rs` (driver detection, hwdec).
- `crates/archr-player/` (new): the app. `app.rs` (loop), `nav.rs`
  (screen stack), `layout.rs` (metrics per size class), `daemon.rs`
  (client thread), `library/` (scan, tags, covers, lrc, index, favorites),
  `screens/` (one file per screen group), `viz/` (capture, spectrum,
  styles), `video/` (controls, sinks), `playlists.rs`, `tests/captures.rs`.
- `crates/archr-ui/src/kit.rs` (new): the public drawing kit the app uses
  (text, primitives, covers, status, keyboard), re-exported, no new
  behaviour.
- `crates/archr-osd/src/mini.rs`, `pads.rs`, `player_link.rs` (new): the
  mini-player card, evdev reading and grabbing, the daemon link.
- `session/archr-playerd.service` (new).
- `spikes/arch-player-overlay/` (new, throwaway): Task 1's measurement.
- Distribution: `projects/ArchR/packages/multimedia/arch-player/package.mk`
  and `scripts/start_archplayer.sh` (new).
- Docs: `docs/arch-player/api.md` (socket API), `docs/arch-player/teste.md`
  (opt-in entry and console test steps), `docs/arch-player/medidas-plano2.md`
  (measures against the baseline), updates to `spike-video.md`,
  `paridade.md`, `raw/ledger-plan2.md`.

---

### Task 1: Path B with an overlay, measured (decides the video path)

**Files:**
- Create: `spikes/arch-player-overlay/overlay.c`, `spikes/arch-player-overlay/run.sh`
- Modify: `docs/arch-player/spike-video.md` (new section "Path B with an overlay")
- Create: `docs/arch-player/raw/overlay-14-libmali.txt`, `overlay-14-panfrost.txt`, `overlay-16.txt`, `docs/arch-player/raw/ledger-plan2.md`

**Interfaces:**
- Consumes: `tools/arch-player/bench-baseline.sh` (cases, guards, output
  line format), `spikes/arch-player-video/run.sh` (cross build with the
  toolchain gcc), `docs/arch-player/baseline.md` rows.
- Produces: in `spike-video.md` a block other tasks read literally:
  ```
  overlay = mpv | layer | none
  hwdec.libmali = <value>
  hwdec.panfrost = <value>
  hwdec.rk3562 = <value>
  ```
  `mpv` = controls as a BGRA image composited by mpv itself (`overlay-add`
  from a `/dev/shm` file); `layer` = a wlr-layer-shell surface above mpv's
  window (archr-osd style); `none` = neither passes, video work (Task 15)
  stops and Douglas decides.

- [ ] **Step 1: Write the spike.** One C program, libmpv client API,
  `vo=gpu` (mpv's own Wayland window, as `start_mplayer.sh`), `hwdec` from
  argv, three modes from argv: `plain` (no overlay, control), `mpvosd`
  (a 100%-wide, 28%-high BGRA bar written to `/dev/shm/archr-player-osd`
  and passed with `overlay-add 0 0 <y> /dev/shm/archr-player-osd 0 bgra w h
  stride`), `layer` (a `zwlr_layer_shell_v1` surface, layer `overlay`,
  anchored bottom, same size, `wl_shm` buffer). In both overlay modes the
  bar is repainted and re-sent once per second (clock, progress) and 10
  times per second during a 5 s burst every 20 s (seek), like the real
  controls. Prints at exit, one line:
  `mode=<m> hwdec=<reported> drops=<frame+decoder> tpos_end=<s>`.
- [ ] **Step 2: Write `run.sh HOST [RUNS]`.** Reuses bench-baseline's
  guards (battload refusal, muted sink checked, stale players killed) and
  measures, per case h264-480p, h264-720p, h265-720p and mode
  plain/mpvosd/layer: start_ms, cpu_pct over 30 s, rss_mb at 30 s, drops,
  and `time-pos` sampled at 10 s and 30 s (a stall shows as tpos not
  advancing ~20 s; baseline.md's open item on the .16). Same line format
  as the baseline plus `mode=` and `tpos=`. 3 runs per case.
- [ ] **Step 3: Verify the script refuses when unmuted.** Run on .14 with
  the sink unmuted. Expected: `refused: sink not muted`, exit 1, nothing
  played.
- [ ] **Step 4: Measure.** `./run.sh 14` with libmali, switch the .14 to
  panfrost (Settings, reboot, by a person), `./run.sh 14` again,
  `./run.sh 16`. Also on .14 libmali: `plain` with `hwdec=no` against
  `hwdec=auto-safe` (start_ms, since drm fails there). Save the raw output
  to the three `raw/overlay-*.txt` files.
- [ ] **Step 5: Decide by rule, write it down.** A mode passes a case when
  median cpu_pct ≤ baseline median + max(3, baseline range), median drops ≤
  baseline upper range, rss_mb ≤ baseline + 10 (the app's own RSS is
  measured in Task 18), and tpos advanced ≥ 18 s between samples. Order:
  `mpv` if it passes every case on every driver, else `layer` if it does,
  else `none`. hwdec per driver: the value with the lower start_ms among
  those that decode at least as well (drops) as the baseline. Write the
  table and the block from Interfaces in `spike-video.md`; one ledger line
  per ruling in `raw/ledger-plan2.md` with "cost if wrong".
- [ ] **Step 6: Check the block parses.**
  Run: `grep -E '^overlay = (mpv|layer|none)$' docs/arch-player/spike-video.md && grep -c '^hwdec\.' docs/arch-player/spike-video.md`
  Expected: the overlay line, then `3`.
- [ ] **Step 7: Commit.**
  ```bash
  git add spikes/arch-player-overlay docs/arch-player/spike-video.md docs/arch-player/raw/overlay-*.txt docs/arch-player/raw/ledger-plan2.md
  git commit -m "docs: Arch Player path B measured with an overlay"
  ```
  If the result is `none`: stop here for video, tell Douglas with the
  table, continue with Tasks 2-14 and 16-18 (music does not depend on it).

---

### Task 2: `archr-player-proto`, the socket API

**Files:**
- Create: `crates/archr-player-proto/Cargo.toml` (`version = "0.1.0"`, deps `serde`, `serde_json`), `crates/archr-player-proto/src/lib.rs`, `crates/archr-player-proto/src/client.rs`
- Modify: `Cargo.toml` (workspace members)
- Create: `docs/arch-player/api.md`
- Test: `crates/archr-player-proto/tests/proto.rs`

**Interfaces:**
- Produces (every later task uses these names):
  ```rust
  pub const MAX_LINE: usize = 64 * 1024;      // longer lines are refused
  pub const MAX_QUEUE: usize = 4096;          // = the scan limit (F032)
  pub fn socket_path() -> PathBuf;            // $XDG_RUNTIME_DIR/archr-playerd.sock, /run fallback

  #[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
  pub enum Kind { Music, Video, Stream }      // Stream = radio/IPTV (plan 3)
  #[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
  pub struct Item { pub path: String, pub title: Option<String>, pub artist: Option<String>, pub album: Option<String> }
  pub enum Repeat { Off, One, All }           // F040
  pub enum SleepAction { Pause, PowerOff }    // F045
  pub enum Aspect { Original, Fill, Stretch } // F068
  pub enum Track { Audio, Sub }

  #[serde(tag = "cmd", rename_all = "snake_case")]
  pub enum Command {
    Load { kind: Kind, items: Vec<Item>, start: usize, at: Option<f64> },
    Play, Pause, Toggle, Stop,
    Seek { secs: f64, relative: bool },
    Next, Prev, Jump { index: usize },
    QueueAdd { items: Vec<Item> }, QueueRemove { index: usize }, QueueMove { from: usize, to: usize },
    SetVolume { percent: u8 }, SetShuffle { on: bool }, SetRepeat { mode: Repeat },
    SetSpeed { speed: f32 },                  // 0.5..=2.0, F047
    SetEq { preset: String },                 // one of eq::PRESETS names, "flat" = off
    SetSleep { minutes: u32, action: SleepAction }, // 0 = off
    SetAspect { aspect: Aspect }, CycleTrack { track: Track }, AbLoop,
    Overlay { path: String, x: i32, y: i32, w: u32, h: u32, stride: u32 }, OverlayClear,
    GetState, Subscribe,
  }
  pub struct Request { pub id: u64, #[serde(flatten)] pub cmd: Command }
  pub enum Reply { Ok { id: u64 }, Err { id: u64, error: String }, State { id: u64, state: Snapshot } }

  pub struct Snapshot {
    pub kind: Option<Kind>, pub playing: bool, pub index: usize, pub queue_len: usize,
    pub item: Option<Item>, pub pos: f64, pub dur: Option<f64>,   // None = live
    pub volume: u8, pub shuffle: bool, pub repeat: Repeat, pub speed: f32,
    pub eq: String, pub sleep_left: Option<u32>, pub audio: Option<AudioInfo>,
  }
  pub struct AudioInfo { pub codec: String, pub rate: u32, pub channels: u8, pub bitrate: Option<u32> } // F038
  #[serde(tag = "event", rename_all = "snake_case")]
  pub enum Event { State(Snapshot), Position { pos: f64, dur: Option<f64> }, Ended, Error { message: String }, Queue { items: Vec<Item>, index: usize } }

  pub fn encode<T: Serialize>(v: &T) -> String;          // one line, '\n'-terminated
  pub fn decode_request(line: &str) -> Result<Request, String>;
  pub fn decode_event(line: &str) -> Result<Event, String>;
  // client.rs
  pub struct Client { /* UnixStream, read/write timeouts 500 ms */ }
  impl Client {
    pub fn connect() -> io::Result<Self>;
    pub fn call(&mut self, cmd: Command) -> Result<Reply, String>;
    pub fn subscribe(self) -> io::Result<Events>;   // Events: Iterator<Item = Event>
  }
  ```

- [ ] **Step 1: Write the failing tests** in `tests/proto.rs`:
  `request_round_trip_every_command` (encode then decode each `Command`
  variant, equal), `decode_rejects_line_over_max_line`,
  `decode_rejects_unknown_cmd` (error text names the cmd),
  `load_refuses_more_than_max_queue` (`decode_request` of a Load with 4097
  items is `Err`), `snapshot_live_has_no_dur` (`"dur":null` survives),
  `socket_path_uses_xdg_runtime_dir` (env set in the test to a temp dir).
- [ ] **Step 2: Run** `cargo test -p archr-player-proto`. Expected: compile
  failure (crate empty).
- [ ] **Step 3: Implement** the types and functions above. Limits checked in
  `decode_request`, not by callers.
- [ ] **Step 4: Run** `cargo test -p archr-player-proto`. Expected: 6 passed.
- [ ] **Step 5: Write `docs/arch-player/api.md`:** socket path, framing,
  each command and event with one JSON example, limits, and the ownership
  rule from Task 4. One example per line, no prose beyond what a plan 3
  author needs.
- [ ] **Step 6: Commit.**
  ```bash
  rustfmt --edition 2021 crates/archr-player-proto/src/*.rs crates/archr-player-proto/tests/proto.rs
  git add Cargo.toml Cargo.lock crates/archr-player-proto docs/arch-player/api.md
  git commit -m "feat(player): socket API types for archr-playerd"
  ```

---

### Task 3: Queue model (pure)

**Files:**
- Create: `crates/archr-playerd/Cargo.toml` (`version = "0.1.0"`; deps `archr-player-proto`, `serde`, `serde_json`, `libc`, `log`), `crates/archr-playerd/src/lib.rs`, `crates/archr-playerd/src/queue.rs`
- Modify: `Cargo.toml` (members)
- Test: `crates/archr-playerd/tests/queue.rs`

**Interfaces:**
- Consumes: `Item`, `Repeat`, `MAX_QUEUE` (Task 2).
- Produces:
  ```rust
  pub struct Queue { /* items, current, order (shuffle), played-in-cycle set, rng seed */ }
  impl Queue {
    pub fn new(items: Vec<Item>, start: usize, seed: u64) -> Self;   // truncates at MAX_QUEUE
    pub fn current(&self) -> Option<(usize, &Item)>;
    pub fn advance(&mut self, repeat: Repeat, shuffle: bool, by_user: bool) -> Option<usize>; // F050
    pub fn back(&mut self, shuffle: bool) -> Option<usize>;
    pub fn jump(&mut self, index: usize) -> Option<usize>;
    pub fn add(&mut self, items: Vec<Item>) -> usize;                // how many were taken
    pub fn remove(&mut self, index: usize) -> bool;                  // F039 (Y)
    pub fn move_item(&mut self, from: usize, to: usize) -> bool;     // F039 (L2/R2)
    pub fn mark_missing(&mut self, index: usize);                    // skipped by advance
    pub fn items(&self) -> &[Item];
  }
  ```

- [ ] **Step 1: Write the failing tests:**
  `repeat_off_stops_at_end` (3 items, advance from 2 → `None`),
  `repeat_all_wraps`, `repeat_one_stays_unless_user` (auto advance keeps
  index; `by_user = true` moves on),
  `shuffle_plays_each_once_per_cycle` (10 items, 10 advances visit 10
  distinct indexes; the 11th starts a new cycle; F041),
  `remove_current_keeps_next_playable`, `remove_last_item_empties`,
  `move_item_keeps_current_pointing_at_same_item`,
  `missing_items_are_skipped` (mark 1 missing, advance from 0 → 2),
  `all_missing_returns_none` (no infinite loop),
  `new_truncates_at_max_queue` (5000 → 4096).
- [ ] **Step 2: Run** `cargo test -p archr-playerd --test queue`. Expected: FAIL (no `Queue`).
- [ ] **Step 3: Implement `Queue`.** Shuffle: a xorshift seeded by the
  daemon, a cycle bitmap; no external RNG crate.
- [ ] **Step 4: Run** the same command. Expected: 10 passed.
- [ ] **Step 5: Commit** `feat(playerd): play queue with repeat, shuffle and reorder`.

---

### Task 4: Daemon server, state machine, resume, sleep timer

**Files:**
- Create: `crates/archr-playerd/src/engine.rs`, `state.rs`, `server.rs`, `resume.rs`, `sleep.rs`, `main.rs`
- Test: `crates/archr-playerd/tests/state.rs`, `crates/archr-playerd/tests/server.rs`, `crates/archr-playerd/tests/resume.rs`

**Interfaces:**
- Consumes: Task 2 types, `Queue` (Task 3).
- Produces:
  ```rust
  // engine.rs: what the state machine needs from libmpv; FakeEngine for tests (pub, cfg(any(test, feature = "fake")))
  pub trait Engine {
    fn open(&mut self, item: &Item, kind: Kind, at: f64) -> Result<(), String>;
    fn set_pause(&mut self, pause: bool); fn stop(&mut self);
    fn seek(&mut self, secs: f64, relative: bool);
    fn set_volume(&mut self, percent: u8); fn set_speed(&mut self, speed: f32);
    fn set_af(&mut self, label: &str, filter: Option<&str>);
    fn set_aspect(&mut self, aspect: Aspect); fn cycle(&mut self, track: Track); fn ab_loop(&mut self);
    fn overlay(&mut self, o: Option<&OverlaySpec>);
    fn poll(&mut self, timeout: Duration) -> Vec<EngineEvent>;   // Position, AudioInfo, EndOfFile{error}, Idle
    fn shutdown(&mut self);                                     // free libmpv (idle release)
  }
  // state.rs
  pub struct Player<E: Engine, P: Power> { /* queue, snapshot, resume, sleep, owner */ }
  impl<E: Engine, P: Power> Player<E, P> {
    pub fn new(engine: E, power: P, store: ResumeStore, now: Instant) -> Self;
    pub fn handle(&mut self, client: ClientId, cmd: Command, now: Instant) -> Reply;
    pub fn tick(&mut self, now: Instant) -> Vec<Event>;          // engine events, sleep, resume saves, idle release
    pub fn client_gone(&mut self, client: ClientId) -> Vec<Event>;
    pub fn snapshot(&self) -> &Snapshot;
  }
  pub trait Power { fn power_off(&mut self); }                   // real: `systemctl poweroff`
  // resume.rs
  pub struct ResumeStore { /* path, last music, video history */ }
  impl ResumeStore {
    pub fn load(path: &Path) -> Self;                          // corrupt file = empty
    pub fn last(&self) -> Option<(&Item, Kind, f64)>;          // F048
    pub fn video_at(&self, path: &str) -> Option<f64>;         // F077: None below 5 s or at >= 95 %
    pub fn record(&mut self, item: &Item, kind: Kind, pos: f64, dur: Option<f64>);
    pub fn save(&self) -> io::Result<()>;                      // atomic (tmp + rename)
    pub fn drop_missing(&mut self, exists: impl Fn(&str) -> bool);
  }
  pub const VIDEO_HISTORY: usize = 32;
  // server.rs
  pub fn serve(path: &Path, player: Player<impl Engine, impl Power>) -> io::Result<()>;
  pub const MAX_CLIENTS: usize = 8;
  ```
  Data file: `/storage/.config/arch-player/resume.json` (directory created
  0700). Ownership rule: the client that sent the `Load` of a `Video` or
  `Stream` owns it; when that client disconnects, the daemon stops it.
  `Music` has no owner (keeps playing).

- [ ] **Step 1: Write the failing tests** (`FakeEngine` records calls):
  `state.rs`: `load_music_opens_first_item`, `end_of_file_advances` (F050),
  `open_error_skips_to_next_and_emits_error` (missing file),
  `video_owner_disconnect_stops_video`,
  `music_survives_owner_disconnect`,
  `sleep_timer_pauses_after_minutes` (fake `now` +15 min, action Pause),
  `sleep_timer_power_off_calls_power_once` (fake `Power` counter),
  `sleep_values_are_kplayer_seven` (only 0, 15, 30, 45, 60, 90, 120
  accepted, others `Err`; paridade.md option 15),
  `sleep_end_saves_resume_then_acts` (KPlayer: save resume, stop, then
  pause or power off),
  `speed_out_of_range_is_err` (0.4, 2.1),
  `volume_clamps_to_100`,
  `resume_saved_every_10_s_and_on_stop` (F048),
  `idle_releases_engine_after_120_s` (`shutdown` called once).
  `resume.rs`: `video_history_keeps_32`, `video_resets_at_95_percent`,
  `video_below_5_s_not_resumed`, `corrupt_file_loads_empty`,
  `drop_missing_removes_deleted_paths`.
  `server.rs` (real socket in a temp dir, `FakeEngine`):
  `two_clients_both_get_state_events`, `ninth_client_is_refused`,
  `overlong_line_closes_that_client_only`, `stale_socket_file_is_replaced`,
  `second_daemon_refuses_to_start` (like `archr-osd`'s `bind`).
- [ ] **Step 2: Run** `cargo test -p archr-playerd`. Expected: FAIL (missing items).
- [ ] **Step 3: Implement** `engine.rs` (trait + `FakeEngine`), `state.rs`,
  `resume.rs`, `sleep.rs`, `server.rs` (one thread, `poll(2)` over the
  listener and clients, engine polled with the remaining timeout; position
  events throttled to 4 per second), `main.rs` (`archr-playerd` serves;
  `archr-playerd send <json>` sends one command and prints the reply, for
  scripts and console tests).
- [ ] **Step 4: Run** `cargo test -p archr-playerd`. Expected: all pass.
- [ ] **Step 5: Commit** `feat(playerd): daemon state, socket server, resume and sleep timer`.

---

### Task 5: libmpv engine, equalizer, hwdec, service unit

**Files:**
- Create: `crates/archr-playerd/src/mpv/ffi.rs`, `crates/archr-playerd/src/mpv/mod.rs`, `crates/archr-playerd/src/eq.rs`, `crates/archr-playerd/src/gpu.rs`, `crates/archr-playerd/build.rs` (`cargo:rustc-link-lib=mpv`)
- Create: `session/archr-playerd.service`
- Test: `crates/archr-playerd/tests/eq.rs`, `crates/archr-playerd/tests/gpu.rs`, `crates/archr-playerd/tests/mpv_live.rs` (`#[ignore]`, runs on a console)

**Interfaces:**
- Consumes: `Engine` (Task 4), `spike-video.md` hwdec values (Task 1).
- Produces:
  ```rust
  pub struct Mpv { /* *mut mpv_handle, created lazily on first open */ }
  impl Engine for Mpv { .. }
  impl Mpv { pub fn new(hwdec: &'static str) -> Self; }
  // eq.rs: VLC 3's presets, ISO bands 31,63,125,250,500,1k,2k,4k,8k,16k Hz
  pub struct Preset { pub id: &'static str, pub preamp: f32, pub gains: [f32; 10] }
  pub const PRESETS: [Preset; 18];   // flat, classical, club, dance, fullbass, fullbasstreble,
                                     // fulltreble, headphones, largehall, live, party, pop,
                                     // reggae, rock, ska, soft, softrock, techno
  pub fn filter(id: &str) -> Option<Option<String>>;  // None = unknown id; Some(None) = flat (no filter)
  // gpu.rs
  pub enum GpuDriver { Panfrost, LibmaliRk3326, Rk3562 }
  pub fn detect(sys: &Path, dt_compatible: &str) -> GpuDriver; // /sys/module/panfrost + "rockchip,rk3562"
  pub fn hwdec_for(driver: GpuDriver) -> &'static str;          // values from spike-video.md
  ```
  mpv options set once at creation: `ao=pipewire`, `vo=gpu`, `gpu-context`
  as Task 1 measured, `idle=yes`, `force-window=no`, `keep-open=no`,
  `input-default-bindings=no`, `osc=no`, `terminal=no`, `config=no`,
  `cache=yes`, `demuxer-max-bytes=8MiB` (bounded). Per open:
  `Kind::Music` → `vid=no`, `audio-display=no`; `Kind::Video` → `vid=auto`,
  `hwdec=<hwdec_for>`. Equalizer: one labelled filter `@eq:lavfi=[...]`
  of ten `equalizer=f=<band>:t=o:w=1:g=<gain>` plus `volume=<preamp>dB`.

- [ ] **Step 1: Write the failing tests:** `eq.rs`:
  `eighteen_presets_with_unique_ids`, `flat_means_no_filter`,
  `rock_filter_has_ten_bands_and_preamp` (string contains `f=31` ... `f=16000`
  and the preamp from VLC's `equalizer_presets.h`, copied verbatim with its
  licence note), `unknown_preset_is_none`. `gpu.rs`:
  `panfrost_module_means_panfrost` (temp `sys/module/panfrost`),
  `rk3562_compatible_means_rk3562`, `hwdec_values_match_spike_doc` (reads
  `docs/arch-player/spike-video.md` and compares with `hwdec_for`).
  `mpv_live.rs` (`#[ignore]`): `music_with_cover_opens_no_window` (load a
  FLAC with an embedded picture; property `vo-configured` stays false),
  `video_reports_hwdec_from_table`, `eq_preset_applies` (property `af`
  contains `@eq`).
- [ ] **Step 2: Run** `cargo test -p archr-playerd --test eq --test gpu`. Expected: FAIL.
- [ ] **Step 3: Implement** `ffi.rs` (only: `mpv_create`, `mpv_initialize`,
  `mpv_set_option_string`, `mpv_command`, `mpv_set_property_string`,
  `mpv_get_property` for double/flag/string, `mpv_observe_property`,
  `mpv_wait_event`, `mpv_free`, `mpv_terminate_destroy`, the event structs
  they need; checked against `/usr/include/mpv/client.h` in the RK3326
  sysroot), `mod.rs` (safe wrapper, observes `time-pos`, `duration`,
  `audio-params`, `audio-bitrate`, `eof-reached`), `eq.rs`, `gpu.rs`.
  `main.rs` builds `Player<Mpv, Systemctl>`.
- [ ] **Step 4: Run** `cargo test -p archr-playerd`. Expected: all host tests pass.
- [ ] **Step 5: Write the unit** `session/archr-playerd.service`:
  `After=sway.service`, `Requires=sway.service`, `PartOf=sway.service`,
  `EnvironmentFile=/etc/profile`, `Environment=HOME=/storage`,
  `ExecStart=/usr/bin/archr-playerd`, `Restart=on-failure`, `RestartSec=1`,
  `MemoryMax=256M`, `WantedBy=archr.target`. (A system unit beside
  `archr-launcher-session.service`: the image has no systemd user manager;
  see the ledger.)
- [ ] **Step 6: Cross build and run on the consoles.** Build with the
  distribution's cargo (Task 18's package, or `cargo build --release
  --target aarch64-unknown-linux-gnu` with the sysroot from
  `build.ArchR-RK3326.aarch64`), back up nothing (new files only), copy
  `archr-playerd` and the test binary to `/storage/arch-player-test/` on .14
  and .16, mute, run `archr-playerd &` then
  `mpv_live -- --ignored`. Expected: 3 passed on each. Then
  `archr-playerd send '{"id":1,"cmd":"load","kind":"music","items":[{"path":"/storage/roms/music/<file>.flac"}],"start":0}'`
  and `get_state`: `playing: true`, `audio.rate` filled. Rollback: kill the
  process, `rm -r /storage/arch-player-test`.
- [ ] **Step 7: Commit** `feat(playerd): libmpv engine, VLC equalizer presets, hwdec per driver`.

---

### Task 6: Drawing kit in `archr-ui`

**Files:**
- Create: `crates/archr-ui/src/kit.rs`
- Modify: `crates/archr-ui/src/lib.rs` (`pub mod kit;`), `Cargo.toml` (workspace version 0.12.1 → 0.13.0)
- Test: `crates/archr-ui/tests/kit.rs`

**Interfaces:**
- Produces: `archr_ui::kit` re-exports, with no change of behaviour:
  the text cache (measure, draw, ellipsis, wrap), the rounded/shaded/ring
  primitives, `covers::CoverCache`, `status` (clock and battery), the
  theme colours and fonts for a `Theme`, `keyboard::Keyboard`,
  `input::{Repeat, map_event}`, `pad::Remap`, `sounds`. The exact names
  are those the modules already use; `kit` adds only `pub use` lines and,
  where a type is private, the smallest `pub` change to reach it.
- [ ] **Step 1: Write the failing test** `kit_draws_text_and_rect_offscreen`:
  SDL `dummy` video driver, software canvas 640x480, measure "Arch Player"
  with the default theme's font, draw it and a rounded rect, read back a
  pixel inside the rect equal to the theme accent.
- [ ] **Step 2: Run** `cargo test -p archr-ui --test kit`. Expected: FAIL (no `kit`).
- [ ] **Step 3: Add `kit.rs`.**
- [ ] **Step 4: Run** `cargo test -p archr-ui`. Expected: all pass (the
  launcher's own tests unchanged).
- [ ] **Step 5: Commit** `feat(ui): public drawing kit for Arch Player (0.13.0)`.

---

### Task 7: App shell: window, navigation, layout, theme, i18n, daemon link

**Files:**
- Create: `crates/archr-player/Cargo.toml` (`version = "0.1.0"`; deps `archr-ui`, `archr-config`, `archr-player-proto`, `sdl2`, `lofty`, `serde`, `serde_json`, `log`), `src/main.rs`, `src/app.rs`, `src/nav.rs`, `src/layout.rs`, `src/daemon.rs`
- Modify: `Cargo.toml` (members), `locales/*.toml` (first `player.*` keys: app name, tabs, footer hints from `maquetes/controls.js`)
- Test: `crates/archr-player/tests/nav.rs`, `crates/archr-player/tests/layout.rs`, `crates/archr-player/tests/captures.rs`, `crates/archr-ui/tests/i18n.rs` (extend: `player.` keys present in all six locales)

**Interfaces:**
- Consumes: `archr_ui::kit` (Task 6), `Client` / `Event` (Task 2).
- Produces:
  ```rust
  // nav.rs
  #[derive(Clone, Copy, PartialEq, Eq, Debug)]
  pub enum ScreenId { S07a, S07b, S07c, S07d, S07e, S07f, S07g, S07h, S07i,
                      S08a, S08b, S08c, S08d, S08e, S08f, S08g,
                      S09a, S09b, S09c, S09d, S09e, S09f, S09g,
                      S10b, S10c, S21 }   // plan 3 adds the rest
  pub enum Nav { Stay, Push(ScreenId), Pop, Replace(ScreenId), Exit }
  pub trait Screen {
    fn id(&self) -> ScreenId;
    fn input(&mut self, b: Button, cx: &mut Cx) -> Nav;
    fn draw(&mut self, f: &mut Frame, cx: &Cx) -> Result<(), String>;
    fn hints(&self) -> &'static [(Hint, &'static str)];   // label keys from controls.js
    fn dirty(&self) -> bool;                               // redraw only when true or animating
  }
  pub struct Stack { /* Vec<Box<dyn Screen>>, max depth 8 */ }
  // layout.rs: the three size classes of the mockups
  pub enum Class { Small, Square, Large }                  // 640x480, 720x720, 1024x768 (and nearest)
  pub struct Metrics { pub class: Class, pub pad: i32, pub row_h: i32, pub cover: i32, pub title_px: u16, pub body_px: u16, pub hint_px: u16, .. }
  pub fn metrics(w: u32, h: u32) -> Metrics;               // values from maquetes/tokens.css
  // app.rs
  pub struct Cx { pub i18n: I18n, pub theme: Theme, pub m: Metrics, pub now_playing: Option<Snapshot>, pub daemon: DaemonLink, pub library: LibraryHandle }
  // daemon.rs
  pub struct DaemonLink { /* command Client + events thread -> std::sync::mpsc */ }
  impl DaemonLink { pub fn start() -> Self; pub fn send(&mut self, cmd: Command) -> Result<(), String>; pub fn drain(&mut self) -> Option<Snapshot>; pub fn connected(&self) -> bool; }
  ```
  `main.rs` flags: `archr-player [--screen <id>]` (start screen, used by
  `start_archplayer.sh` with a file argument later),
  `--capture <id> --size WxH --out <png>` (offscreen render with fixture
  data, for Step 5), env `ARCH_PLAYER_FRAMES=1` logs ms/frame p50/p95 every
  10 s. The loop sleeps until input, a daemon event or an animation tick;
  no redraw when nothing is dirty. `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`
  is set before SDL init (the pad must reach the app while mpv's window is
  on top).

- [ ] **Step 1: Write the failing tests:** `nav.rs`:
  `push_pop_returns_to_previous`, `stack_depth_capped_at_8`,
  `b_on_root_exits`; `layout.rs`: `class_for_three_mockup_sizes`,
  `class_for_other_launcher_sizes` (480x320, 854x480, 960x544, 1280x720
  → nearest class, never panics), `text_sizes_never_below_minimum` (the
  mockups' minimum px per class, from `maquetes/lib.js` `minPx`);
  `captures.rs`: `every_registered_screen_captures_at_three_sizes`
  (offscreen, fixture data, PNG written to `target/arch-player-captures/`,
  and for each drawn text box: inside the screen and not clipped).
  Extend `crates/archr-ui/tests/i18n.rs`:
  `player_keys_exist_in_every_locale`.
- [ ] **Step 2: Run** `cargo test -p archr-player && cargo test -p archr-ui --test i18n`. Expected: FAIL.
- [ ] **Step 3: Implement** the shell with one placeholder screen
  registered (S07a empty state), the daemon link (reconnects every 2 s
  while the daemon is away, `connected()` false shows the empty state, no
  panic), theme from `archr_config` like the launcher, language from the
  system setting.
- [ ] **Step 4: Run** the same commands. Expected: pass.
- [ ] **Step 5: Add `tools/arch-player/compare.sh`:** runs `--capture` for
  every screen id at the three sizes and writes
  `target/arch-player-compare/index.html` putting each capture beside
  `docs/arch-player/maquetes/png/<id>-<WxH>.png` (rendered by
  `node build.js` if missing). Every screen task below ends with this
  comparison, looked at by the implementer, and by Douglas before Task 18
  publishes.
- [ ] **Step 6: Commit** `feat(player): app shell, navigation, layout classes, daemon link`.

---

### Task 8: Library scan, tags and index

**Files:**
- Create: `crates/archr-player/src/library/mod.rs`, `scan.rs`, `tags.rs`, `index.rs`
- Test: `crates/archr-player/tests/library_scan.rs`, `crates/archr-player/tests/fixtures/` (tiny generated files: MP3 ID3v2.3, ID3v1-only, FLAC, OGG, M4A, OPUS, WAV, MP4, MKV, each ≥ 50 KB; generated by `tests/fixtures/make.sh` with ffmpeg, committed)

**Interfaces:**
- Produces:
  ```rust
  pub const ROOTS: [&str; 7];        // F032, KPlayer's seven, Arch R paths (paridade.md S07)
  pub const MAX_DEPTH: usize = 8; pub const MIN_BYTES: u64 = 50 * 1024; pub const MAX_ITEMS: usize = 4096;
  pub const AUDIO: [&str; 7]; pub const VIDEO: [&str; 11];   // F033
  pub enum MediaKind { Audio, Video, Playlist }
  pub struct Entry { pub path: PathBuf, pub kind: MediaKind, pub size: u64, pub mtime: i64,
                     pub title: String, pub artist: Option<String>, pub album: Option<String>,
                     pub track: Option<u16>, pub duration: Option<u32>, pub has_picture: bool, pub has_lyrics: bool }
  pub fn scan(roots: &[PathBuf], previous: &Index, stop: &AtomicBool) -> Index;  // reuses unchanged entries (path+size+mtime)
  pub fn read_tags(path: &Path) -> Tags;   // lofty; falls back to the file name (F035)
  pub struct Index { pub entries: Vec<Entry> }
  impl Index {
    pub fn load(path: &Path) -> Self; pub fn save(&self, path: &Path) -> io::Result<()>;
    pub fn artists(&self) -> Vec<(&str, usize)>; pub fn albums(&self) -> Vec<AlbumRef<'_>>;
    pub fn album_tracks(&self, artist: &str, album: &str) -> Vec<usize>;
    pub fn search(&self, needle: &str) -> Vec<usize>;   // case-insensitive substring of name/title/artist/album
  }
  pub struct LibraryHandle { /* Arc<RwLock<Index>>, scan thread, generation counter */ }
  ```
  Index file: `/storage/.config/arch-player/library.json` (atomic save).
  Scan runs in a background thread at low priority (`nice 10`), started
  at app start and by Y (refresh).

- [ ] **Step 1: Write the failing tests:** `extensions_are_kplayer_list`,
  `skips_files_under_50_kb`, `stops_at_depth_8`,
  `stops_at_4096_items`, `does_not_follow_symlink_loops`,
  `non_utf8_name_is_kept_and_shown_lossy`,
  `id3v1_only_file_has_title` (F034), `flac_ogg_m4a_opus_tags_read`
  (improvement over KPlayer), `broken_tag_falls_back_to_file_name`,
  `rescan_reuses_unchanged_entries` (tag reader called 0 times on the
  second scan), `artists_and_albums_group_case_insensitively`,
  `search_matches_artist_and_title`, `m3u_listed_as_playlist`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test library_scan`. Expected: FAIL.
- [ ] **Step 3: Implement** with `walkdir`-free recursion (own stack, a
  visited `(dev, ino)` set for loops), lofty with
  `ParseOptions::new().read_picture(false)` for the scan (pictures are read
  only when shown, Task 9).
- [ ] **Step 4: Run** the same command. Expected: 13 passed.
- [ ] **Step 5: Commit** `feat(player): library scan and tag index`.

---

### Task 9: Covers, lyrics, favorites

**Files:**
- Create: `crates/archr-player/src/library/covers.rs`, `lrc.rs`, `favorites.rs`
- Test: `crates/archr-player/tests/covers.rs`, `tests/lrc.rs`, `tests/favorites.rs`

**Interfaces:**
- Produces:
  ```rust
  // covers.rs
  pub const MAX_PICTURE_BYTES: usize = 8 * 1024 * 1024;
  pub enum CoverSource { Sidecar(PathBuf), Embedded }
  pub fn find_cover(audio: &Path) -> Option<CoverSource>;  // F036: <name>.jpg/.png, then cover/folder/front.(jpg|png), then embedded
  pub fn load_cover(src: &CoverSource, audio: &Path, max_side: u32) -> Option<image::RgbaImage>; // decoded at display size
  pub struct CoverCache { /* LRU, 48 entries for Small/Square, 64 for Large; textures freed on evict */ }
  // lrc.rs
  pub struct Lyrics { pub lines: Vec<(Option<u32>, String)> }  // ms, None for plain
  pub fn parse_lrc(text: &str) -> Lyrics;                      // multi-stamps, [offset:], F037
  pub fn current_line(l: &Lyrics, pos_ms: u32) -> Option<usize>;
  pub fn find_lyrics(audio: &Path) -> Option<Lyrics>;          // .lrc beside the file, then embedded USLT/lyrics tag (F034)
  // favorites.rs
  pub const MAX_FAVORITES: usize = 2048;                       // F042
  pub struct Favorites { /* hashes of paths */ }
  impl Favorites { pub fn load(p: &Path) -> Self; pub fn toggle(&mut self, path: &Path) -> bool; pub fn contains(&self, path: &Path) -> bool; pub fn save(&self, p: &Path) -> io::Result<()>; }
  ```
  Cover decode happens off the render thread (a worker with a bounded
  request queue of 8; stale requests dropped when the focus moved on).

- [ ] **Step 1: Write the failing tests:** `sidecar_beats_embedded`,
  `folder_jpg_found`, `embedded_picture_from_flac_and_m4a`,
  `picture_over_8_mb_is_ignored`, `cover_decoded_at_display_size`
  (a 3000x3000 JPEG loads at ≤ `max_side`), `cache_never_exceeds_bound`;
  `lrc`: `multi_stamp_line_appears_twice`, `offset_shifts_times`,
  `current_line_at_boundaries`, `plain_text_has_no_times`,
  `latin1_and_utf16_lyrics_decoded`; `favorites`: `toggle_twice_removes`,
  `cap_2048_refuses_new`, `survives_reload`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test covers --test lrc --test favorites`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same command. Expected: pass.
- [ ] **Step 5: Commit** `feat(player): covers (sidecar and embedded), lrc lyrics, favorites`.

---

### Task 10: Library screens S07a-S07i

**Files:**
- Create: `crates/archr-player/src/screens/library.rs` (S07a-e, S07h), `screens/folders.rs` (S07f, S07g), `screens/search.rs` (S07i)
- Modify: `locales/*.toml`, `crates/archr-player/tests/captures.rs` (register the screens)
- Test: `crates/archr-player/tests/library_screens.rs`

**Interfaces:**
- Consumes: `Index`, `LibraryHandle`, `CoverCache`, `Favorites` (Tasks 8-9), `Stack`/`Screen` (Task 7), `Command::Load` (Task 2).
- Produces: `fn play_from(cx: &mut Cx, entries: &[usize], start: usize)`
  (builds the queue from the same folder and type, KPlayer `build_queue`,
  and sends `Load`; F011) used by Tasks 11 and 14.
  Tabs move with L1/R1 (and Left/Right where `controls.js` says); A plays
  or opens, B goes back, X opens the player, Y refreshes (rescan), SELECT
  opens Options › Music (S10c, Task 13). Locais (S07g) shows the five
  shortcuts with Arch R paths. Search (S07i) uses `archr_ui::kit::Keyboard`.
- [ ] **Step 1: Write the failing tests** (screens driven with `Button`s
  against a fixture `Index`, a fake `DaemonLink` that records commands):
  `a_on_track_loads_folder_queue_starting_there`,
  `l1_r1_cycle_tabs_in_mockup_order` (Músicas, Vídeos, Artistas, Álbuns,
  Pastas, Locais, Favoritas, Busca, as in the mockups),
  `album_opens_tracks_in_track_order`, `folder_b_goes_up_then_back`,
  `m3u_in_folder_loads_playlist` (F044, only local audio paths),
  `search_filters_as_typed`, `favorites_tab_lists_only_favorites`,
  `empty_library_shows_empty_state_not_panic`,
  `daemon_away_shows_toast_on_play`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test library_screens`. Expected: FAIL.
- [ ] **Step 3: Implement** the screens from the mockups
  (`maquetes/screens/media.js` for structure, `tokens.css` for sizes);
  lists keep a `ListMotion`-style scroll; only visible rows are laid out;
  covers requested only for visible rows.
- [ ] **Step 4: Run** the tests and `cargo test -p archr-player --test captures`. Expected: pass.
- [ ] **Step 5: Compare** `tools/arch-player/compare.sh s07` and fix every
  difference from the mockups (spacing, sizes, clipping, colours from the
  theme). Look at all 27 pairs.
- [ ] **Step 6: Commit** `feat(player): library screens (S07a-S07i)`.

---

### Task 11: Music player S08a-S08d

**Files:**
- Create: `crates/archr-player/src/screens/music.rs` (S08a now playing, S08b lyrics), `screens/queue.rs` (S08c queue, S08d folder)
- Modify: `locales/*.toml`, `tests/captures.rs`
- Test: `crates/archr-player/tests/music_screens.rs`

**Interfaces:**
- Consumes: `Snapshot`/`Event` via `Cx.now_playing`, `Lyrics`/`current_line`, `CoverCache`, `play_from`.
- Produces: `MusicScreen::open(cx: &mut Cx, tab: MusicTab) -> Box<dyn Screen>`,
  `enum MusicTab { NowPlaying, Lyrics, Queue, Folder }` (used by S07's X
  and by the mini-player's "open app" later).
  Controls exactly as `controls.js` `music`, `lyrics`, `musicQueue`,
  `musicFolder`: START/A pause, L1/R1 track, Left/Right ±10 s, X
  queue/folder, Y lyrics or remove (queue), L2/R2 move in queue (F039),
  SELECT options. Format, rate, channels, bitrate shown from
  `Snapshot.audio` (F038). Progress redraw at most 4 times per second.
- [ ] **Step 1: Write the failing tests:** `start_sends_toggle`,
  `l1_sends_prev_r1_sends_next`, `left_right_seek_10_s`,
  `queue_y_removes_selected_when_more_than_one` (and does nothing with one),
  `queue_l2_r2_move_selected` (sends `QueueMove`),
  `folder_a_plays_b_goes_up`, `lyrics_highlight_follows_position`
  (fixture `.lrc`, positions → highlighted line),
  `plain_lyrics_scroll_with_up_down`,
  `track_change_resets_lyrics_and_cover` (no stale cover shown),
  `no_redraw_when_position_unchanged` (`dirty()` false).
- [ ] **Step 2: Run** `cargo test -p archr-player --test music_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** tests and captures. Expected: pass.
- [ ] **Step 5: Compare** `tools/arch-player/compare.sh s08a s08b s08c s08d`; fix differences.
- [ ] **Step 6: Commit** `feat(player): music player, lyrics, queue and folder (S08a-S08d)`.

---

### Task 12: Visualizer with the real spectrum (S08e)

**Files:**
- Create: `crates/archr-player/src/viz/capture.rs`, `viz/spectrum.rs`, `viz/styles.rs`, `screens/visualizer.rs`
- Modify: `crates/archr-player/Cargo.toml` (`libpulse-simple-binding`, `libpulse-binding`), `locales/*.toml`, `tests/captures.rs`
- Test: `crates/archr-player/tests/spectrum.rs`, `tests/visualizer.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const BANDS: usize = 32;
  pub struct Spectrum { /* 1024-point real FFT (own radix-2, no crate), Hann window, log-spaced bands, peaks with decay */ }
  impl Spectrum { pub fn new(rate: u32) -> Self; pub fn push(&mut self, mono: &[f32]); pub fn bands(&self) -> &[f32; BANDS]; pub fn peaks(&self) -> &[f32; BANDS]; pub fn beat(&self) -> bool; }
  pub struct Capture { /* thread reading @DEFAULT_MONITOR@ at 22050 Hz mono s16 via pulse-simple */ }
  impl Capture { pub fn start() -> Option<Self>; pub fn latest(&self) -> [f32; BANDS]; } // drop = stop thread
  pub enum Style { Bars, Alchemy, Pulse, Plenitude, Cosmos, NeonTunnel, MatrixRain, Flame, Prism3d, SpiralGalaxy } // F052-F061
  pub fn draw(style: Style, f: &mut Frame, bands: &[f32; BANDS], peaks: &[f32; BANDS], t: f32);
  ```
  Capture runs only while S08e (and, in plan 3, S17) is on screen; the
  thread stops when the screen is left. KPlayer's synthetic generator
  (F051) stays as the fallback when `Capture::start()` is `None`.
- [ ] **Step 1: Write the failing tests:** `sine_1khz_peaks_in_its_band`,
  `silence_gives_zero_bands`, `peaks_decay_over_time`,
  `beat_on_kick_pattern`; `visualizer.rs`:
  `l1_r1_cycle_ten_styles`, `x_toggles_lyrics_y_clock` (per
  `controls.js` `viz`), `capture_absent_uses_synthetic_fallback`,
  `leaving_screen_stops_capture`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test spectrum --test visualizer`. Expected: FAIL.
- [ ] **Step 3: Implement**, ten styles with the names and looks of
  KPlayer (inventory section 2, visualizers), driven by `bands`/`peaks`.
- [ ] **Step 4: Run** tests and captures. Expected: pass.
- [ ] **Step 5: Measure on .14 and .16** with music playing: ms/frame p95
  of S08e for each style, CPU of the app; write them in
  `docs/arch-player/medidas-plano2.md`. A style whose p95 exceeds the
  frame time at 30 fps on the .14 gets fewer particles, not a lower
  frame rate (visual first; record the change).
- [ ] **Step 6: Compare** `compare.sh s08e`; fix differences.
- [ ] **Step 7: Commit** `feat(player): audio-reactive visualizer with ten styles (S08e)`.

---

### Task 13: Equalizer, sleep timer and the Music/Video options (S08f, S08g, S10b, S10c)

**Files:**
- Create: `crates/archr-player/src/screens/pickers.rs` (S08f, S08g, and the picker used by S09b-e), `screens/options.rs` (sections Vídeo and Música only)
- Create: `crates/archr-player/src/settings.rs` (persisted player settings)
- Modify: `locales/*.toml`, `tests/captures.rs`
- Test: `crates/archr-player/tests/options.rs`, `tests/settings.rs`

**Interfaces:**
- Consumes: `eq::PRESETS` ids (Task 5, mirrored as a `&[&str]` list in the
  app with translated names `player.eq.<id>`), `Command::{SetEq, SetSleep,
  SetSpeed, SetShuffle, SetRepeat}`.
- Produces:
  ```rust
  pub struct Settings { pub eq: String, pub speed: f32, pub shuffle: bool, pub repeat: Repeat, pub brightness: u8, pub sleep_action: SleepAction, .. }
  impl Settings { pub fn load(p: &Path) -> Self; pub fn save(&self, p: &Path) -> io::Result<()>; } // /storage/.config/arch-player/settings.json, atomic
  pub fn options_screen(section: Section) -> Box<dyn Screen>;   // Section::{Video, Music}; plan 3 adds the other seven
  ```
  Rows exactly as the mockups `s10b`/`s10c`. Rows whose feature belongs to
  plan 3 (screensaver, general settings) are shown and open nothing yet
  only if the mockup shows them; they get a `todo` note in `paridade.md`,
  never a hidden row. "Apagar tela (modo bolso)" (F079) and brightness
  (F146) use the launcher's brightness path (`archr-osd send brightness`
  is the display, the setter is the one the launcher's Settings uses).
- [ ] **Step 1: Write the failing tests:** `eq_picker_lists_18_and_applies`
  (sends `SetEq{"rock"}`), `sleep_picker_has_seven_values_and_action`,
  `speed_steps_quarter_from_half_to_double` (F047),
  `repeat_cycles_three_states`, `shuffle_toggle_sends_and_persists`,
  `settings_survive_restart`, `corrupt_settings_load_defaults`,
  `save_queue_as_playlist_row_opens_name_keyboard` (Task 14 handles the
  save).
- [ ] **Step 2: Run** `cargo test -p archr-player --test options --test settings`. Expected: FAIL.
- [ ] **Step 3: Implement.** Settings sent to the daemon at app start
  (the daemon is the source of truth while running; the app persists).
- [ ] **Step 4: Run** tests and captures. Expected: pass.
- [ ] **Step 5: Compare** `compare.sh s08f s08g s10b s10c`; fix.
- [ ] **Step 6: Commit** `feat(player): equalizer, sleep timer, music and video options`.

---

### Task 14: Playlists (S21)

**Files:**
- Create: `crates/archr-player/src/playlists.rs`, `screens/playlists.rs`
- Modify: `locales/*.toml`, `tests/captures.rs`
- Test: `crates/archr-player/tests/playlists.rs`

**Interfaces:**
- Produces:
  ```rust
  pub fn dir() -> PathBuf;                                   // /storage/roms/music/playlists (ledger ruling)
  pub fn save(name: &str, items: &[Item]) -> io::Result<PathBuf>;  // .m3u, #EXTM3U + #EXTINF, sanitized file name
  pub fn load(path: &Path) -> io::Result<Vec<Item>>;          // local audio paths only, relative to the file, max MAX_QUEUE (F044)
  pub fn list() -> Vec<PathBuf>; pub fn delete(path: &Path) -> io::Result<()>;
  ```
- [ ] **Step 1: Write the failing tests:** `save_then_load_round_trip`,
  `relative_paths_resolved_from_playlist_folder`,
  `urls_and_video_paths_skipped`, `name_with_slash_is_sanitized`,
  `missing_entries_kept_marked_missing_on_load` (the queue skips them,
  Task 3), `s21_a_loads_and_plays_y_deletes_after_confirm`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test playlists`. Expected: FAIL.
- [ ] **Step 3: Implement**; S21 per mockup `s21-playlists`.
- [ ] **Step 4: Run** tests and captures. Expected: pass.
- [ ] **Step 5: Compare** `compare.sh s21`; fix.
- [ ] **Step 6: Commit** `feat(player): saved playlists (S21)`.

---

### Task 15: Video player S09a-S09g on path B

Skip this task if Task 1 wrote `overlay = none`.

**Files:**
- Create: `crates/archr-player/src/video/controls.rs` (draws S09 into an offscreen target), `video/sink.rs`, `screens/video.rs`
- Modify (if `overlay = layer`): `crates/archr-player/Cargo.toml` (`smithay-client-toolkit` 0.19, as `archr-osd`)
- Modify: `locales/*.toml`, `tests/captures.rs`
- Test: `crates/archr-player/tests/video.rs`, `crates/archr-playerd/tests/mpv_live.rs` (add video cases)

**Interfaces:**
- Consumes: `Command::{Load{kind: Video}, Seek, SetSpeed, SetAspect, CycleTrack, AbLoop, Overlay, OverlayClear, Next, Prev}`, `ResumeStore::video_at` (via `Load.at`), picker screens (Task 13).
- Produces:
  ```rust
  pub struct ControlsFrame<'a> { pub w: u32, pub h: u32, pub stride: u32, pub bgra: &'a [u8], pub y: i32 }
  pub trait ControlsSink { fn show(&mut self, f: &ControlsFrame) -> Result<(), String>; fn hide(&mut self); }
  pub struct MpvOverlaySink;    // overlay = mpv: writes /dev/shm/archr-player-osd, sends Command::Overlay
  pub struct LayerSink;         // overlay = layer: own wl connection, zwlr_layer_shell_v1 surface, layer overlay
  ```
  Implement only the sink Task 1 chose. Controls are rendered by the same
  `archr_ui::kit` code as every screen into an SDL target texture, read
  back only when they changed (clock minute, progress second, focus,
  toast), and handed to the sink; hidden after ~3 s (F076), pinned while
  paused. Dock of 8 actions (F014) per mockup `s09a`; pickers S09b-e
  reuse Task 13's picker over the video. S09f (live: `dur = None`, "AO
  VIVO", L1/R1 change item) is used by plain streams now and by IPTV in
  plan 3. S09g lock: only X or SELECT unlock (F073). Leaving the video
  screen (B) sends `Stop`; the daemon's ownership rule covers a crash.
- [ ] **Step 1: Write the failing tests:** `b_stops_and_returns_to_origin`,
  `left_right_10_s_l2_r2_30_s` (F075), `dock_has_eight_actions_in_order`,
  `speed_picker_quarter_steps`, `aspect_cycles_three` (F068),
  `lock_ignores_all_but_x_and_select`, `controls_hide_after_3_s_unless_paused`,
  `controls_not_resent_when_unchanged` (sink `show` count),
  `resume_offered_from_history` (`Load.at` from store, F077),
  `live_shows_no_duration`, `playback_error_toasts_and_returns` (F080),
  `blank_screen_mode_any_key_wakes` (F079).
  `mpv_live.rs` (`#[ignore]`): `video_with_overlay_shows_and_clears`,
  `ab_loop_sets_both_points`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test video`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** tests and captures. Expected: pass.
- [ ] **Step 5: Measure on the consoles** (.14 libmali, .14 panfrost,
  .16): play the three video cases through the app with the controls shown
  and hidden; numbers into `medidas-plano2.md` beside the baseline row.
  Any row worse than the baseline (same rule as Task 1 Step 5): stop,
  ledger it, tell Douglas; mpv is not replaced (plan 4) until it passes.
- [ ] **Step 6: Compare** `compare.sh s09`; on the console, a person
  photographs or screenshots (`grim`) the real video with controls at each
  size class and compares with the mockups.
- [ ] **Step 7: Commit** `feat(player): video player with overlay controls (S09a-S09g)`.

---

### Task 16: Mini-player card in `archr-osd` (S24a)

**Files:**
- Create: `crates/archr-osd/src/mini.rs` (card layout and painting), `crates/archr-osd/src/pads.rs` (evdev: find pads, read L3/R3 and navigation, grab/ungrab), `crates/archr-osd/src/player_link.rs` (daemon client)
- Modify: `crates/archr-osd/src/main.rs` (poll set: pads + daemon), `crates/archr-osd/src/overlay.rs` (`Content::Mini`), `crates/archr-osd/Cargo.toml` (`archr-player-proto`), `Cargo.toml` (workspace version bump, minor)
- Test: `crates/archr-osd/src/mini.rs` and `pads.rs` unit tests (crate is a binary; tests live beside the code like the other modules)

**Interfaces:**
- Consumes: `Client`, `Command`, `Snapshot` (Task 2); `Look`/`Assets` for
  theme colours and fonts.
- Produces:
  ```rust
  pub enum Panel { Player, Radio, Tuya }        // only Player is reachable until plan 3 registers providers
  pub enum MiniRow { PlayPause, Next, Prev, Volume, Shuffle, Repeat, RadioMenu, TuyaMenu, Hide } // F136, 9 rows
  pub struct Mini { pub panel: Panel, pub row: usize, pub snapshot: Option<Snapshot>, pub toast: Option<(String, Instant)> }
  impl Mini { pub fn input(&mut self, k: PadKey) -> MiniAction; }  // MiniAction::{Send(Command), Close, Panel(Panel), None}
  pub trait PanelProvider { fn rows(&self) -> &[MiniRow]; }  // hook: plan 3 registers Radio and Tuya
  // pads.rs
  pub struct Pads { /* evdev fds, non-blocking, rescanned on hotplug (inotify /dev/input) */ }
  impl Pads { pub fn open() -> Self; pub fn read(&mut self) -> Vec<PadKey>; pub fn grab(&mut self, on: bool) -> io::Result<()>; pub fn grabbed(&self) -> bool; }
  pub enum PadKey { L3R3, Up, Down, Left, Right, A, B, Start, L2, R2 }
  ```
  L3+R3 (both down within 150 ms, debounce as KPlayer F139) opens the card
  and grabs the pads (`EVIOCGRAB`); every path that closes it ungrabs:
  B, Hide row, L3+R3 again, 30 s without input, daemon unreachable, pad
  removed, `archr-osd` exiting (Drop and SIGTERM handler). The Volume row
  sets the player's volume (`SetVolume`), not the system's. Layout per
  mockup `s24a` (604x348 reference card, scaled per output like the
  existing cards). Radio and Tuya rows (`RadioMenu`, `TuyaMenu`) are not
  shown until plan 3 registers a `PanelProvider` for them; S24b/S24c stay
  `todo`.
- [ ] **Step 1: Write the failing tests:** `l3r3_within_150ms_opens`,
  `l3_then_r3_late_does_not_open`, `b_closes_and_requests_ungrab`,
  `idle_30_s_closes`, `daemon_gone_closes_and_ungrabs`,
  `left_right_on_volume_steps_10` (F136), `rows_without_provider_hidden`,
  `grab_released_on_drop` (`Pads` over a `uinput`-free fake fd set that
  records ioctls).
- [ ] **Step 2: Run** `cargo test -p archr-osd`. Expected: FAIL.
- [ ] **Step 3: Implement.** The card is painted with the existing
  tiny-skia/ab_glyph path (`card.rs` style), only when its content changes.
- [ ] **Step 4: Run** `cargo test -p archr-osd`. Expected: pass.
- [ ] **Step 5: Console check (person presses buttons).** On .14 and .16:
  music playing from the app, start a game (RetroArch and one standalone
  emulator) and one port; a person presses L3+R3, uses the card, closes
  it. Expected: card over the game, the game does not react while open,
  the game responds normally after close, `grep -c grab` in the osd log
  balanced. List any game where the card does not appear (direct DRM) in
  `medidas-plano2.md`.
- [ ] **Step 6: Compare** the card with `s24a` at the three sizes.
- [ ] **Step 7: Commit** `feat(osd): Arch Player mini-player card on L3+R3 (S24a)`.

---

### Task 17 (optional): Launcher holds its theme music while Arch Player plays

**Files:**
- Modify: `crates/archr-launcher/src/audio.rs` (the existing `music_held` path), `crates/archr-launcher/Cargo.toml` (`archr-player-proto`), `Cargo.toml` (version bump, patch)
- Test: `crates/archr-launcher/tests/` (new case in the audio tests)

**Interfaces:**
- Consumes: `Client::subscribe` (Task 2).
- Produces: nothing new for other tasks.
- [ ] **Step 1: Write the failing test** `theme_music_held_while_player_plays`
  (fake event source: `State{playing: true}` holds, `playing: false`
  releases), `daemon_absent_changes_nothing`.
- [ ] **Step 2: Run**, expect FAIL. **Step 3:** implement with a background
  subscriber thread that only sends a bool over a channel (no polling per
  frame). **Step 4:** run, expect pass.
- [ ] **Step 5: Commit** `feat(launcher): hold theme music while Arch Player plays`.

---

### Task 18: Packaging, opt-in entry, console measures, parity

**Files:**
- Create: `/media/disco-local/ArchR/distribution/projects/ArchR/packages/multimedia/arch-player/package.mk`, `.../arch-player/scripts/start_archplayer.sh`
- Create: `docs/arch-player/teste.md`, `tools/arch-player/bench-player.sh`
- Modify: `docs/arch-player/medidas-plano2.md`, `docs/arch-player/paridade.md`, `docs/arch-player/raw/ledger-plan2.md`
- Test: `tools/arch-player/test_parity_plan2.sh` (asserts the rows below)

**Interfaces:**
- Consumes: every binary above; `bench-baseline.sh` format.
- Produces: package `arch-player` (installs `/usr/bin/archr-playerd`,
  `/usr/bin/archr-player`, `/usr/bin/start_archplayer.sh`,
  `archr-playerd.service` enabled in `archr.target`, licence with KPlayer
  credit), PKG_DEPENDS_TARGET `toolchain SDL2 SDL2_image SDL2_ttf mpv
  pulseaudio cargo:host rust:host`, source from the launcher checkout with
  the same `ARCHR_LAUNCHER_SOURCE_DIR` mechanism. `start_archplayer.sh
  [FILE]`: opens the app (with FILE, straight to the music or video
  player); `set_kill set "archr-player"` like `start_mplayer.sh`. gmu and
  mpv stay as they are (plan 4 switches the `music`/`mplayer` systems).
- [ ] **Step 1: Write the failing check** `test_parity_plan2.sh`: fails
  unless each row this plan covers (F011-F014, F028, F031, F032-F050,
  F052-F062, F067-F080, F136, F139, F146, F148, S07, S08, S09, S21, S24)
  is `done` with evidence naming a console, or `doing` with a reason in
  the ledger; and no row of another plan changed.
- [ ] **Step 2: Run it.** Expected: FAIL (rows still `todo`).
- [ ] **Step 3: Write the package and the script;** build the image
  packages for RK3326 and RK3562 under `systemd-run --user --scope -p
  MemoryMax=8G`. Expected: both `.pkg.tar.zst` built.
- [ ] **Step 4: Install on .14 and .16** (backup of nothing replaced; the
  rollback is `pacman -R arch-player`, written in `teste.md`). Opt-in
  entry: `teste.md` tells the tester to copy
  `/usr/share/arch-player/Arch Player (teste).sh` into
  `/storage/roms/ports/`; nothing appears for users who do not.
- [ ] **Step 5: Measure** with `tools/arch-player/bench-player.sh HOST`
  (same guards and cases as the baseline, driving the daemon socket, not
  buttons): music flac/mp3 start_ms (against mpv's audio rows), cpu_pct,
  rss_mb (daemon + app), video cases (Task 15), app ms/frame p50/p95 on
  S07a, S08a, S08e, S09a. RSS of daemon, app and `archr-osd` sampled every
  minute for 20 minutes of music with the app open, then 20 with it closed.
  Write all into `medidas-plano2.md` beside the baseline. A row worse than
  the baseline is a stop: ledger, tell Douglas.
- [ ] **Step 6: Console evidence for parity.** A person runs the checklist
  in `teste.md` on .14 and .16 (library tabs, tags and covers of each
  format, lyrics, queue edits, shuffle/repeat, EQ audible, sleep timer
  pause, resume after reboot, playlists, video dock and pickers, lock,
  mini-player over a game). Each row seen working → `done` with
  "2026-MM-DD .14/.16: <what was seen>". Rows not seen stay `doing`.
- [ ] **Step 7: Run** `bash tools/arch-player/test_parity_plan2.sh && python3 tools/arch-player/check_parity.py docs/arch-player/paridade.md`. Expected: both exit 0.
- [ ] **Step 8: Final comparison with Douglas:** the compare board for
  every screen of this plan (captures and console photos beside mockups).
  Nothing is published to repo-stable from this plan; when Douglas asks
  for a test update, the changelog rule of `CLAUDE.md` applies.
- [ ] **Step 9: Commit** (two repositories):
  ```bash
  git -C /media/disco-local/ArchR/archr-launcher add docs/arch-player tools/arch-player
  git -C /media/disco-local/ArchR/archr-launcher commit -m "docs: Arch Player plan 2 measures and parity"
  git -C /media/disco-local/ArchR/distribution add projects/ArchR/packages/multimedia/arch-player
  git -C /media/disco-local/ArchR/distribution commit -m "arch-player: new package (opt-in, test only)"
  ```
- [ ] **Step 10: Graph and vault.** `graphify update /media/disco-local/ArchR`
  and `graphify export obsidian --graph graphify-out/graph.json --dir archr-vault`.

---

## Left for later plans

- Plan 3 (spec phase 5-6): onboarding S00-S06, the other seven Options
  sections, screensaver S17, Radio S11 and the mini-player Radio panel
  S24b, IPTV/EPG S12 (S09f live mode is ready), adult gate S03c/S03d/S22,
  news, weather, scores, smart home and S24c, file manager, PDF, editor,
  Wi-Fi transfer, diagnostics/backup.
- Plan 4 (spec phase 7): `music` and `mplayer` systems switched to
  `start_archplayer.sh`, gmu out of the image, docs, site, changelog,
  update.

## Rulings made while writing this plan (for Douglas to check)

- The daemon runs as a system unit bound to `sway.service`, not a systemd
  user unit: the image has no user manager (`archr-launcher-session` and
  `archr-osd` run the same way).
- The socket API lives in its own small crate, so `archr-osd` and the
  launcher can use it without depending on the daemon.
- libmpv through a hand-written FFI of about a dozen functions, not a crate
  (fewer moving parts in the cross build).
- Task 1 measures two overlay mechanisms on path B: controls composited by
  mpv itself (`overlay-add`) and a layer-shell surface (archr-osd style);
  the first one that passes everywhere wins.
- The libmpv handle is created on first use and freed after 120 s idle, so
  the daemon costs little memory when nothing plays.
- Music opens with `vid=no` so embedded covers never open a window.
- Options › Vídeo and Options › Música (S10b, S10c) come in this plan,
  because the equalizer, timer, speed and playlist actions are reached
  through them; the other seven sections are plan 3.
- Visualizer capture through pipewire-pulse (`@DEFAULT_MONITOR@`), only
  while the visualizer is on screen.
- Player crates have their own SemVer from 0.1.0; launcher crates keep the
  workspace version (bumped when `archr-ui`, `archr-osd` or the launcher
  change).
- Playlists stored in `/storage/roms/music/playlists/` (visible from the PC
  share), player data in `/storage/.config/arch-player/`.
- Separate package `arch-player` built from the launcher checkout, so the
  launcher package does not gain a libmpv dependency.
