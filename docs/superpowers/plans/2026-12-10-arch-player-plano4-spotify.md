# Arch Player, plan 4: Spotify through Spotify Soloist

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person with Spotify Premium sets Spotify up once on the
console (key sent from the phone, Soloist downloaded from Spotify's own
server), then plays their Spotify on the console from the phone's Spotify
app or from Arch Player's Spotify tab, with the now-playing screen, the
optional library (playlists, liked songs, search) and the mini-player
over games, exactly as the approved mock-ups s30a-s35 draw it.

**Architecture:** `archr-playerd` supervises Spotify Soloist (the official
Spotify Connect receiver) as a child process and talks to its local
WebSocket API, translating it into the daemon's own protocol (new kind
`spotify` in the same `Snapshot`), so the app, the mini-player in
`archr-osd` and the launcher see one player. Soloist plays straight to
PipeWire (not through libmpv); the daemon arbitrates: one source plays at
a time. Installing and renewing the Soloist build is a library in
`archr-playerd` used by the app (first setup, with progress) and by the
daemon (automatic renewal). The key reaches the console through a small
page the app serves on the LAN while the setup screen is open (QR + PIN),
or the on-screen keyboard. The optional library uses the Spotify Web API
with the user's own Client ID (PKCE).

**Tech Stack:** Rust 2021 (workspace `archr-launcher`), `tungstenite`
(WebSocket client, no TLS features; loopback only), `archr_scraper::http`
(system `curl`) for downloads and the Web API, system `tar`, `sha2` and
`getrandom` (PKCE, PIN), `qrcodegen` through `archr-ui`, sdl2 0.38 via
`archr-ui`, tiny-skia (`archr-osd`), serde/serde_json.

**Spec:** `docs/superpowers/specs/2026-12-08-arch-player-design.md`
(architecture B, audio policy, constraints) and the Spotify request of
09/12/2026 with its approved mock-ups (s30a-s35, commit `f54604bf` on
`feat/arch-player`, `docs/arch-player/maquetes/screens/spotify.js`;
gallery artifact SnzyzmErYAzRWY37Z4niNq). Research behind them:
`/home/douglas/archr-build/tmp/spotify-research/relatorio.md`. Model
code: spotifast (https://github.com/crmne/spotifast, Rust, MIT) for the
key walkthrough, pairing, build renewal and the Web API library. Plan 2's
ledger rulings and plan 3's constraints bind this plan too.

## Owner's decisions (Douglas, 2026-12-10 22:11, Telegram 973) — binding, they override the tasks below

- Soloist runs only while the app is open or Spotify plays: approved.
- **Spotify during games is the user's choice:** a setting in Options › Spotify, "Continuar tocando nos jogos", with a note that it can affect game performance (about 73 MB of RAM and ~8 % of a core while playing). Default: off — Spotify pauses (and Soloist may stop) when a game starts; on — it keeps playing and the s35 card works over the game. Task 3's supervisor and Task 9's card follow the setting; Task 7 adds the row and its note (mock-up row in Task 1).
- Library login through a relay page on arch-r.io (like Itch.io): approved; the site/nginx change is part of this plan.
- Key sounds are the system's; the controls screen lists every command, Spotify's included (plan 3 decision 8).

## Global Constraints

- librespot (and spotifyd, go-librespot) is out: since 11/2025 Spotify
  gives no audio keys to new accounts; nothing in this plan may depend on
  it.
- Soloist is a closed aarch64 Linux binary that may not be redistributed:
  never in the image, the package, the repository or repo-stable. The
  console downloads it from Spotify's server at setup
  (`https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz`)
  and keeps it under `/storage/.config/arch-player/spotify/`.
- A Soloist build expires every 90 days (exit code `10` when expired);
  renewal is automatic, never needs the user, and keeps the key and the
  pairing.
- Each user creates their own app and key on developer.spotify.com
  (`/dashboard/soloist`) with a Premium account. No Arch R key or Client ID
  exists or ships. The key is personal: it travels phone → console page →
  `soloist setup-api-key` (stdin) and nowhere else: never in argv, logs,
  error reports, captures or test fixtures.
- Key entry: the phone through a QR code + 6-digit PIN to a page the
  console serves on the LAN while S31b (or S33d) is open; the on-screen
  keyboard (S31c) as the alternative.
- Soloist's WebSocket has no authentication: bind `127.0.0.1` only.
- Measured on the R36S (09/12): idle ~46 MB and 0 % CPU; playing ~73 MB
  (2 processes) and ~8 % of one core; cache `-z 100` (MB). These are the
  reference rows for Task 10; worse is a stop.
- After the console's Wi-Fi reconnects, a running Soloist stops answering
  discovery: the daemon restarts it on every network change.
- Spotify brand rules (mock-up header comment): the official Spotify logo
  (white monochrome on dark, ≥ 70 px wide with the name; icon ≥ 21 px)
  where the mock-ups draw the dashed circle; covers never cropped,
  covered, blurred or recoloured, 8 px corners; plain background on the
  Spotify screens (no cover wash); metadata may be truncated on screen.
  No co-branding of "Arch Player" with the Spotify mark.
- The optional library uses the Web API with the user's own Client ID:
  owner Premium, ≤ 5 users, refresh token valid 6 months from the first
  login, search ≤ 10 results per page. It is marked optional.
- Audio policy (spec): Spotify is music: it keeps playing when the app
  closes and when a game starts (s35 is the card over a game); one source
  plays at a time (Spotify, or mpv's music/radio/video).
- `archr-playerd` never pulls sway up (unit in `sway.service.wants`,
  `After=`/`PartOf=sway.service`); Soloist is its child and dies with it
  (`PR_SET_PDEATHSIG`).
- Visual first: the approved mock-up is a contract at 640x480, 720x720 and
  1024x768 (`compare.sh <prefix>`). Nothing may get slower than today:
  plan 2's and plan 3's rows are measured again in Task 10. Every cache
  bounded; RSS of daemon, Soloist, app and `archr-osd` watched ≥ 20 min
  on .14 and .16 before anything is published.
- Languages are the system's; strings under `player.spotify.` in all six
  `locales/*.toml`; zh_CN glyphs from the subset or a rebuilt subset.
  The console page (HTML) is served in the system's language.
- SemVer: the task that starts this plan bumps the workspace minor from
  whatever plan 3 left (`0.15.x` → `0.16.0`); every later code task bumps
  the patch and the "hoje X.Y.Z" line of `docs/modulos.md`.
- `rustfmt --edition 2021 <touched files>` only; never `cargo fmt` on the
  workspace or with `-p`. Builds under
  `systemd-run --user --scope -p MemoryMax=8G`.
- graphify before exploring (`graphify query ... --graph
  /media/disco-local/ArchR/graphify-out/graph.json`), update after merges.
- Console tests: .14 (640x480) and .16 (1024x768); 720x720 by capture.
  Mute first, backup and rollback, never inject button presses; what
  needs a person (pairing from a phone, Premium/free accounts) goes to
  `teste.md`. Douglas's own key for console tests lives in
  `~/.archr/credentials.env` (`SOLOIST_KEY`): read it with `sed`, send it
  over SSH stdin, delete it from the console after the test.
- Commits: no AI attribution, no Co-Authored-By lines. If spotifast code
  is copied, its MIT notice goes into `CREDITS`.
- Nothing goes to repo-stable without Douglas.

## Review Focus

- The network changes under a running Soloist (Wi-Fi drops and comes
  back, the IP changes, the console sleeps and wakes). Expected: Soloist
  restarted once per change, no restart loop while offline (backoff), the
  phone sees the console again; S34d while offline. Tests in Task 3.
- The build expires or the download breaks (exit `10` while playing or
  with the app closed; CDN 404/timeout; a truncated or hostile tarball
  with `../` paths or links; not enough space on `/storage`). Expected:
  the old build is kept until a new one runs `--version`, renewal retries
  with backoff, S34c shows progress, nothing half-installed is ever used.
  Tests in Task 4.
- The key and tokens leak: argv (`ps`), daemon/app logs, journald, the
  automatic error reports, capture fixtures; a LAN neighbour guessing the
  page PIN. Expected: none of these ever holds the key; five wrong PINs
  change the PIN; the page exists only while its screen is open. Tests in
  Tasks 4 and 5.
- Two sources at once: the phone starts Spotify while the app's music
  plays; the app loads a song while Spotify plays; the mini-player's rows
  while Spotify is active. Expected: one source plays, the other pauses,
  the card and the app follow the active one. Tests in Task 3.
- Soloist's own failures (crash, hang without WS answer, memory growth
  over hours, a free account, a Family account's `session_access_denied`).
  Expected: a crash restarts it with backoff, a hang is detected by a
  missed `get_state` and restarted, RSS above the ceiling while idle
  restarts it, account errors map to s34a/s34b or a toast. Tests in Tasks
  2 and 3.

---

## File structure

- `crates/archr-player-proto/src/lib.rs`: `Kind::Spotify`,
  `Snapshot.spotify`, Spotify commands.
- `crates/archr-playerd/src/spotify/` (new): `ws.rs` (Soloist messages ⇄
  proto), `supervisor.rs` (process, restarts, network watch, idle stop,
  arbitration), `install.rs` (download, verify, swap, expiry, key setup;
  `pub` for the app), `mod.rs`.
- `crates/archr-player/src/spotify/` (new): `pair.rs` (LAN page with
  PIN), `webapi.rs` (PKCE, tokens, library calls), `mod.rs` (state the
  screens read).
- `crates/archr-player/src/screens/spotify.rs` (new): S30a-S35's app
  screens.
- `crates/archr-player/assets/spotify/` (new): the official icon, after
  Task 1's approval.
- `crates/archr-ui/src/keyboard.rs` (`Mode::Key`, s31c), `kit.rs` (QR
  drawer re-exported from `render/apps.rs`).
- `crates/archr-osd/src/mini.rs`: the Spotify look of the Player panel
  (s35).
- Distribution: `archr-error-report` scrubs Spotify secrets; package
  depends on what Soloist needs (`libatomic`).
- Site (`archr-website`): `/spotify/callback/` relay page and the nginx
  location, only after Douglas says yes (Task 8).
- Docs: `api.md`, `teste.md`, new `docs/arch-player/medidas-plano4.md`,
  `raw/ledger-plan4.md`.

---

### Task 1: Mock-up gaps and the official icon

**Files:**
- Modify: `docs/arch-player/maquetes/screens/spotify.js`, `controls.js`, `png/*`, `check.txt`, `index.html`
- Create: `docs/arch-player/raw/ledger-plan4.md`

**Interfaces:**
- Produces mock-up ids later tasks use (no screen without an approved
  mock-up):
  - `s30b-spotify-saiba-mais` (S30a's Y "Saiba mais": what Soloist is,
    Premium, the download from Spotify; `.dialog` style).
  - `s31f-spotify-termos` (S31a's Y "Termos do Spotify": the sentence
    "By using Spotify Soloist, you accept the Spotify Terms and Conditions
    of Use" in the user's language and a QR to Spotify's terms page).
  - `s32c-spotify-renomear` (S32a's X "Renomear": name keyboard, s21c's
    pattern, default "Arch R (<model>)").
  - `s10k-opcoes-spotify` (SELECT on the Spotify screens: Options with
    rows Nome no Spotify, Biblioteca (conectada/desconectar), Renovar
    agora, Versão do Soloist (vale até), Esquecer chave e desligar).
- Douglas's answer on the official Spotify icon (fetched from Spotify's
  design guidelines page, white monochrome) recorded in the ledger.

- [ ] **Step 1: Write the four views** with `spotify.js` helpers
  (`SPOT`, `steps`, `qr`, `L.keyboard`, `L.ask`) and existing controls
  tables (add `spOpts` = `options`'s labels only if needed).
- [ ] **Step 2: Render.** Run: `cd docs/arch-player/maquetes && node build.js s10k s30b s31f s32c`. Expected: `ok` at three sizes each.
- [ ] **Step 3: Commit** `docs(player): Spotify mock-ups s10k, s30b, s31f, s32c`.
- [ ] **Step 4: Ask Douglas** (gallery artifact, link by Telegram after it
  is live) for the four mock-ups and for using the official icon; ledger
  the answers. Tasks 6, 7 and 9 draw the icon only once he said yes (the
  dashed circle of the mock-up until then, never published that way).

---

### Task 2: Protocol and the Soloist WebSocket bridge

**Files:**
- Modify: `crates/archr-player-proto/src/lib.rs`, `tests/proto.rs`
- Create: `crates/archr-playerd/src/spotify/{mod.rs,ws.rs}`
- Modify: `crates/archr-playerd/Cargo.toml` (`tungstenite` without TLS), `src/lib.rs`, `Cargo.toml` (workspace minor bump), `docs/modulos.md`, `docs/arch-player/api.md`
- Test: `crates/archr-playerd/tests/spotify_ws.rs`, fixtures `tests/fixtures/soloist/*.json` (recorded in step 1, scrubbed)

**Interfaces:**
- Produces (proto; new fields `serde(default)`, skipped when empty):
  ```rust
  pub enum Kind { Music, Video, Stream, Radio, Spotify }
  pub enum SpotifyState { Off, NotInstalled, Starting, Waiting, Active, Elsewhere,
                          Renewing { pct: u8 }, Offline, Failed { error: SpotifyError } }
  pub enum SpotifyError { NoPremium, BadKey, AccessDenied, Download, Crashed }
  pub struct SpotifyInfo { pub state: SpotifyState, pub device: String, pub controller: Option<String>,
                           pub cover: Option<String>, pub album: Option<String>, pub year: Option<u16>,
                           pub valid_until: Option<u64>, pub repeat_context: bool }
  pub struct Snapshot { /* existing */ pub spotify: Option<SpotifyInfo> }
  pub enum Command { /* existing */
      SpotifyEnable { on: bool },          // start/stop the supervisor (setup done)
      SpotifyPlay { uri: String },          // spotify:playlist:/album:/track: URIs only
      SpotifyHere,                          // "Tocar aqui": activate this device
      SpotifyRename { name: String },       // <= 64 chars, restarts Soloist with -n
      SpotifyRenew,                         // "Renovar agora"
  }
  ```
  With `kind == Spotify`, the existing `Toggle`, `Play`, `Pause`, `Next`,
  `Prev`, `Seek`, `SetVolume`, `SetShuffle`, `SetRepeat` go to Soloist
  (`Repeat::All` → `set_repeat_context`, `Repeat::One` →
  `set_repeat_track`).
- Produces (daemon):
  ```rust
  pub enum Out { Cmd(serde_json::Value) }                         // one Soloist command
  pub fn to_soloist(cmd: &Command, snap: &Snapshot) -> Option<Out>;
  pub struct Bridge { /* last playback_state, position with timestamp_ms and speed */ }
  impl Bridge { pub fn on_message(&mut self, text: &str) -> Vec<Change>;   // auth_state, playback_state, track_changed,
                                                                           // playback_changed, volume_changed, device_changed,
                                                                           // position_sync, error ...
                pub fn snapshot(&self, now_ms: u64) -> Snapshot; }        // position interpolated (speed)
  pub enum Change { State, Track, Position, Error(SpotifyError), ControllerElsewhere(String) }
  ```

- [ ] **Step 1: Record real messages** on .14 with Douglas's key (stdin
  over SSH, data dir under `/storage/ap/soloist-rec/`, deleted after):
  start, pair from the phone (Douglas), play, pause, next, seek, volume,
  shuffle, repeat, another phone takes over, Wi-Fi off. Save each message
  type once in `tests/fixtures/soloist/`, with device names, user names
  and URLs replaced by neutral text; grep the fixtures for the key prefix
  and Douglas's account: nothing. Ledger the Soloist version.
- [ ] **Step 2: Write the failing tests:** proto `spotify_kind_on_the_wire`,
  `old_snapshot_decodes_without_spotify`, `spotify_play_accepts_only_spotify_uris`;
  bridge (fixtures) `playback_state_fills_snapshot` (title, artist,
  album, cover URL of size `large`, duration, playing),
  `position_interpolates_with_speed` (sync at 10 000 ms, speed 1, +2.5 s →
  12.5), `track_changed_updates_item`, `other_controller_is_elsewhere`,
  `auth_errors_map` (fixture codes → NoPremium/BadKey/AccessDenied),
  `commands_translate` (Toggle while playing → `pause`; Next →
  `skip_next`; Seek 30 relative at 10 s → `seek` 40 000 ms; Repeat All →
  `set_repeat_context` true; SetVolume 70 → `set_volume` 70),
  `unknown_message_ignored`.
- [ ] **Step 3: Run** `cargo test -p archr-player-proto -p archr-playerd --test spotify_ws`. Expected: FAIL.
- [ ] **Step 4: Implement** (field names from the recorded fixtures and
  Soloist's README; api.md documents the new kind, fields and commands).
- [ ] **Step 5: Run** the same plus `cargo test -p archr-playerd`. Expected: PASS.
- [ ] **Step 6: Commit** `0.16.0: playerd Spotify protocol and Soloist bridge`.

---

### Task 3: Soloist supervisor in the daemon

**Files:**
- Create: `crates/archr-playerd/src/spotify/supervisor.rs`
- Modify: `crates/archr-playerd/src/{state.rs,server.rs,main.rs}`, `src/spotify/mod.rs`
- Test: `crates/archr-playerd/tests/spotify_supervisor.rs` (fake Soloist: a small test binary `tests/bin/fake_soloist.rs` that writes `ws.port`, serves the recorded fixtures over WebSocket and exits with the code it is told)

**Interfaces:**
- Consumes: `Bridge`, `to_soloist` (Task 2); `install::current()` (Task 4,
  stubbed by a path in tests); `Player` (plan 2).
- Produces:
  ```rust
  pub const IDLE_STOP: Duration = 120 s;            // no app connected and not playing → stop (as libmpv's idle release)
  pub const RESTART_BACKOFF: [Duration; 4] = [2s, 5s, 15s, 60s];
  pub const RSS_CEILING: u64 = 200 * 1024 * 1024;   // idle above it for 60 s → restart; playing above it → log once
  pub const STATE_PING: Duration = 10 s;            // get_state; no answer in 5 s → hung → restart
  pub struct Supervisor { /* child, ws, bridge, net watch, backoff */ }
  impl Supervisor {
      pub fn new(dir: PathBuf, device: String) -> Self;
      pub fn tick(&mut self, now: Instant, app_connected: bool) -> Vec<Change>;
      pub fn send(&mut self, cmd: &Command) -> Result<(), String>;
  }
  pub fn net_signature() -> u64;   // hash of the default route's interface, its IPv4/IPv6 addresses and link state (/proc/net/route + getifaddrs), read every 5 s
  ```
  Command line: `soloist -n <device> -D <dir>/data -C <dir>/cache -z 100
  --ws 127.0.0.1:0 -i <volume>`; the WS port read from the data dir;
  `PR_SET_PDEATHSIG(SIGTERM)` and its own process group; stdout/stderr to
  the daemon log through a filter that drops any line containing the key
  file's contents or `Authorization`. Runs while Spotify is enabled and
  (the app is connected or Spotify is playing); after `IDLE_STOP` it
  stops (the console then leaves the phone's device list until the app
  opens again). A network signature change after an outage restarts it
  (no restart while there is no route: state `Offline`). Exit `10` →
  `install::renew` (Task 4) then start again. Arbitration: when Soloist
  reports playing, the daemon pauses mpv; a `Load`/`Play` for mpv sends
  `pause` to Soloist first; `Snapshot.kind` is the active source.

- [ ] **Step 1: Write the failing tests:** `starts_with_exact_arguments`
  (argv equals the list above, no key in it), `restarts_once_per_network_change`,
  `no_restart_loop_while_offline` (signature with no route for 60 s → 0
  restarts, state Offline), `crash_restarts_with_backoff` (exits at 0, 2,
  7 s → restarts at 2, 5 later), `hung_ws_detected_and_restarted`,
  `idle_stop_after_120_s_without_app`, `keeps_running_while_playing_without_app`,
  `exit_10_triggers_renewal_then_start`, `spotify_playing_pauses_mpv`,
  `mpv_load_pauses_spotify`, `dies_with_the_daemon` (a helper process owns
  the Supervisor; `kill -9` of the helper: the fake Soloist is gone within
  1 s), `rss_ceiling_restarts_when_idle`.
- [ ] **Step 2: Run** `cargo test -p archr-playerd --test spotify_supervisor`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-playerd`. Expected: PASS.
- [ ] **Step 5: Console (no buttons).** .14 and .16 with the real Soloist
  (Douglas's key by stdin): turn Wi-Fi off and on with `iwctl`; expected
  one restart and Soloist answering discovery again (`avahi-browse` or
  Soloist's `device_changed`); kill -9 the daemon: Soloist gone. Ledger.
- [ ] **Step 6: Commit** `0.16.1: playerd supervises Soloist (network restarts, idle stop, arbitration)`.

---

### Task 4: Installing and renewing Soloist; keeping the key secret

**Files:**
- Create: `crates/archr-playerd/src/spotify/install.rs`
- Modify (distribution, worktree `/home/douglas/archr-build/ap-pkg`): `projects/ArchR/packages/archr/sources/scripts/archr-error-report` (scrub Spotify secrets), `projects/ArchR/packages/multimedia/arch-player/package.mk` (runtime dependency providing `libatomic.so.1` if the image lacks it)
- Test: `crates/archr-playerd/tests/spotify_install.rs`, fixtures built by the test (tarballs: good, with `../x`, with an absolute path, with a symlink out, truncated)

**Interfaces:**
- Consumes: `archr_scraper::http::Http` (download with progress), system `tar`.
- Produces:
  ```rust
  pub const CDN: &str = "https://soloist-builds.spotifycdn.com/soloist_release_arm64.tar.gz";
  pub const MAX_DOWNLOAD: u64 = 64 * 1024 * 1024;
  pub const VALID_FOR: Duration = 90 days;  pub const RENEW_AT: Duration = 80 days;
  pub struct Build { pub dir: PathBuf, pub version: String, pub fetched: SystemTime }   // valid_until = fetched + 90 d
  pub fn current(root: &Path) -> Option<Build>;            // root = /storage/.config/arch-player/spotify
  pub fn install(root: &Path, http: &dyn Http, progress: &mut dyn FnMut(u8), cancel: &AtomicBool) -> Result<Build, InstallError>;
  pub fn renew_due(b: &Build, now: SystemTime) -> bool;
  pub fn set_key(root: &Path, key: &str) -> Result<(), InstallError>;   // `soloist setup-api-key -D <data>` with the key on stdin
  pub fn forget(root: &Path) -> io::Result<()>;                         // key, pairing, builds, cache
  pub fn key_looks_valid(key: &str) -> bool;                           // trimmed; [A-Za-z0-9_-], 8..=128 chars
  pub enum InstallError { Network, TooBig, BadArchive, WontRun, NoSpace, Cancelled }
  ```
  Steps: download to `<root>/tmp/` (space check first: 3× the size), list
  the archive (`tar -tzf`): only relative paths, no `..`, no links leaving
  it; extract to `<root>/builds/<stamp>.tmp`, run `soloist --version`
  there (10 s timeout, exit 0), rename to `<root>/builds/<stamp>` and
  point `<root>/current` at it; the previous build is removed only after
  the new one started once. The supervisor renews in the background at
  80 days when nothing plays, and at once on exit `10`.
  `archr-error-report` gains the Soloist key (read from the data dir) and
  the Web API tokens (Task 8's file) in its redaction list (beside the
  cheevos and scraper users at its line ~155), and never attaches files
  under `/storage/.config/arch-player/spotify/`.

- [ ] **Step 1: Write the failing tests:** `good_archive_installs_and_swaps`,
  `dotdot_absolute_and_symlink_out_refused` (`BadArchive`, nothing in
  `builds/`), `truncated_download_keeps_old_build`, `wont_run_keeps_old_build`
  (fake `soloist` exiting 1), `no_space_refused_before_download`,
  `renew_due_at_80_days`, `set_key_uses_stdin_not_argv` (fake `soloist`
  records argv and stdin: key only in stdin), `key_never_in_logs`
  (capture the log during install and set_key: key absent),
  `forget_removes_everything`, `key_validation` (12-char hex ok, with a
  space inside → refused, 200 chars → refused).
  Distribution: a case in the report script's tests that a fake data dir
  key is redacted.
- [ ] **Step 2: Run** `cargo test -p archr-playerd --test spotify_install`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Console (no buttons).** On .14 and .16: real download and
  install from the CDN (time, size), `ldd` of the binary shows every
  library found (else add the dependency to package.mk), `--version`
  output ledgered.
- [ ] **Step 6: Commit** `0.16.2: playerd installs and renews Soloist from Spotify's server, secrets scrubbed`
  (and in ap-pkg: `archr: error reports scrub Spotify secrets`).

---

### Task 5: The console's key page (QR + PIN) and the QR drawer

**Files:**
- Create: `crates/archr-player/src/spotify/{mod.rs,pair.rs}`
- Modify: `crates/archr-ui/src/kit.rs` (re-export `draw_qr` from `render/apps.rs`), `crates/archr-ui/src/render/apps.rs` (move the QR body into a shared fn), `locales/*.toml` (page strings)
- Test: `crates/archr-player/tests/spotify_pair.rs`

**Interfaces:**
- Consumes: `install::{set_key, key_looks_valid}` (Task 4).
- Produces:
  ```rust
  pub const PORTS: std::ops::RangeInclusive<u16> = 8080..=8089;   // first free one (s31b shows 8080)
  pub const PAGE_LIFETIME: Duration = 600 s;  pub const MAX_BODY: usize = 2048;  pub const MAX_WRONG_PINS: u8 = 5;
  pub enum Form { SoloistKey, ClientId }                          // S31b, S33d
  pub struct PairServer { pub addr: SocketAddr, pub pin: String /* "482 917" */ }
  impl PairServer {
      pub fn start(form: Form, lang: &str) -> io::Result<Self>;   // LAN address from the default route
      pub fn poll(&mut self) -> Option<Received>;                  // non-blocking, from the server thread
      pub fn url(&self) -> String;                                  // http://<ip>:<port>/?p=<pin digits> (the QR)
  }
  pub enum Received { Key(String), ClientId(String), WrongPin, NewPin(String) }
  // archr-ui kit
  pub fn draw_qr(canvas: &mut WindowCanvas, text: &str, rect: Rect, ink: Rgba, paper: Rgba) -> Result<(), String>;
  ```
  The page is one inline HTML document (no external assets), in the
  system language, with one field and "Enviar"; `POST /` with
  `pin` + value (`application/x-www-form-urlencoded`, ≤ 2 KB); a wrong
  PIN counts; at five a new PIN is drawn (S31b updates); the server stops
  when its screen closes or after 10 min. Values are handed over in
  memory and never logged.

- [ ] **Step 1: Write the failing tests:** `serves_page_with_form`,
  `right_pin_delivers_key_once`, `wrong_pin_refused_and_counted`,
  `five_wrong_pins_change_pin`, `body_over_2_kb_refused`,
  `stops_after_lifetime`, `port_falls_back_when_8080_busy`,
  `url_has_pin_without_spaces`, `nothing_logged` (log capture holds no
  posted value), archr-ui: `qr_draws_modules_for_text` (offscreen canvas,
  version from the text length, quiet zone 4 modules).
- [ ] **Step 2: Run** `cargo test -p archr-player --test spotify_pair && cargo test -p archr-ui qr`. Expected: FAIL.
- [ ] **Step 3: Implement** (std `TcpListener`, one thread, one request at
  a time, 5 s read timeout).
- [ ] **Step 4: Run** the same and `cargo test -p archr-launcher` (the
  launcher's QR screens unchanged). Expected: PASS.
- [ ] **Step 5: Commit** `0.16.3: player LAN key page with PIN and QR for Spotify setup`.

---

### Task 6: Setup screens (S30a, S30b, S31a-S31f, S34a, S34b) and the Spotify tab

**Files:**
- Create: `crates/archr-player/src/screens/spotify.rs`
- Modify: `crates/archr-ui/src/keyboard.rs` (`Mode::Key`, s31c rows), `crates/archr-player/src/screens/library.rs` (eighth tab "Spotify" before search, tab padding as the mock-up), `src/nav.rs` (`S30a`, `S30b`, `S31a`-`S31f`, `S34a`, `S34b`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/spotify_setup.rs`, archr-ui `key_layout_follows_the_player_mockup`

**Interfaces:**
- Consumes: Tasks 4 and 5; `SpotifyInfo` (Task 2); `draw_qr`.
- Produces:
  ```rust
  pub enum SetupStep { Requirements, Key, Download, Done }   // the four dots of s31a-e
  pub struct SpotifySetup { step: SetupStep, server: Option<PairServer>, kb: Option<Keyboard>, progress: u8 }
  pub fn spotify_tab(cx: &Cx) -> ScreenId;   // NotInstalled/no key → S30a; library linked → S33a; else S33d (Task 8)
  Mode::Key   // s31c: 1-0 | q-p | a-l - | aA z-m ⌫ | Limpar Salvar
  ```
  Flow (controls `spOff`, `spSetup`, `spKeyQr`, `spKeyKb`, `spDone`,
  `progress`, `spPremium`, `spBadKey`): S30a A → S31a (Y → S31f terms)
  → A → S31b (QR + address + PIN, spinner; A new PIN; Y → S31c keyboard,
  START saves) → key received → `set_key` → S31d (download from the CDN
  with progress; B cancels) → S31e ("Nome no Spotify", "vale até
  <date>", "Renovação automática", "Biblioteca opcional"; A "Conectar pelo
  celular" → S32a) and `SpotifyEnable{on: true}`. Soloist's account
  errors: NoPremium → S34a over S31b (A "Outra chave" back to S31b),
  BadKey → S34b (A "Enviar de novo", Y keyboard). S30a's Y → S30b.

- [ ] **Step 1: Write the failing tests:** `tab_is_eighth_before_search`
  (and plan 2's tab tests updated for 8 tabs), `tab_opens_s30a_when_not_configured`,
  `setup_walks_four_steps`, `key_from_page_goes_to_download`,
  `keyboard_saves_with_start_and_validates`, `download_progress_drawn_and_cancel_cleans`,
  `no_premium_shows_s34a_and_returns_to_key`, `bad_key_shows_s34b`,
  `done_enables_spotify`, `terms_and_learn_more_open_their_dialogs`,
  keyboard: `key_layout_follows_the_player_mockup`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test spotify_setup && cargo test -p archr-ui keyboard`. Expected: FAIL.
- [ ] **Step 3: Implement.** Fixture: the mock-ups' PIN, address, date.
- [ ] **Step 4: Run** `cargo test -p archr-player -p archr-ui`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s30 s31 s34a s34b` (and the S07 tabs again: the eighth tab must not break s07a-s07i). Expected: every pair matches.
- [ ] **Step 6: Commit** `0.16.4: player Spotify setup (S30a, S30b, S31a-S31f, S34a, S34b)`.

---

### Task 7: Connecting and playing (S32a, S32b, S32c, S34c, S34d, S34e, S10k)

**Files:**
- Modify: `crates/archr-player/src/screens/spotify.rs`, `src/screens/options.rs` (`Section::Spotify`, s10k rows), `src/app.rs` (Spotify covers through `RemoteArt`, plan 3 Task 3), `src/nav.rs` (`S32a`, `S32b`, `S32c`, `S34c`, `S34d`, `S34e`, `S10k`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/spotify_play.rs`

**Interfaces:**
- Consumes: `Snapshot.spotify`, the Spotify commands (Task 2), `RemoteArt`, plan 2's music screen pieces (transport, progress, volume).
- Produces:
  ```rust
  pub fn spotify_screen_for(info: &SpotifyInfo, playing_here: bool) -> ScreenId;
  // Waiting → S32a; Active → S32b; Elsewhere → S34e; Renewing → S34c; Offline → S34d
  ```
  S32b (controls `spMusic`): START/A pause, L1/R1 track, Left/Right ±10 s,
  X queue (Soloist `get_queue`: a list in S08c's style, no mock-up of its
  own: the ledger notes it reuses S08c), Y library (S33a), B back, SELECT
  S10k. The cover keeps its whole picture with 8 px corners on the plain
  background (no wash), the Spotify mark and "· no <device>" line, album ·
  year. S34e: "Tocar aqui" sends `SpotifyHere`. S34d: A retries (the
  supervisor's next start). S32a's X renames (S32c, `SpotifyRename`).
  S10k rows: Nome no Spotify, Biblioteca, Renovar agora (`SpotifyRenew`),
  Versão do Soloist (vale até), Esquecer chave e desligar (asks with
  `ui::ask`, then `install::forget` and `SpotifyEnable{on:false}`).

- [ ] **Step 1: Write the failing tests:** `state_picks_screen`
  (five states → five ids), `start_toggles_through_daemon`,
  `l1r1_skip_and_lr_seek_10_s`, `cover_never_cropped` (drawn rect keeps
  the cover's aspect inside its box, corner radius 8 px scaled),
  `no_wash_on_spotify_screens`, `tocar_aqui_sends_here`,
  `rename_validates_and_sends`, `renewing_shows_progress_from_snapshot`,
  `forget_asks_then_clears`, `s10k_rows_follow_the_mockup`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test spotify_play`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s32 s34c s34d s34e s10k`. Expected: every pair matches.
- [ ] **Step 6: Commit** `0.16.5: player Spotify connect and now playing (S32a-c, S34c-e, S10k)`.

---

### Task 8: The optional library through the Web API (S33a-S33d)

**Files:**
- Create: `crates/archr-player/src/spotify/webapi.rs`
- Modify: `crates/archr-player/src/screens/spotify.rs`, `src/nav.rs` (`S33a`-`S33d`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Modify (only after Douglas says yes, step 1): `archr-website` relay page `/spotify/callback/` and the nginx location `/api/spotify-login/<state>` (the Itch.io pattern of 27/11: static page PUTs `code`/`error`, WebDAV in /tmp, 1 KB, 409 on the second PUT, deleted after 10 min, rate-limited)
- Test: `crates/archr-player/tests/spotify_webapi.rs`, fixtures `tests/fixtures/webapi/{playlists.json,liked.json,search.json,token.json,429.json}`

**Interfaces:**
- Consumes: `PairServer` (`Form::ClientId`), `Net`/`Http`, `SpotifyPlay`.
- Produces:
  ```rust
  pub const REDIRECT: &str = "https://arch-r.io/spotify/callback/";
  pub const SCOPES: &str = "playlist-read-private playlist-read-collaborative user-library-read";
  pub const SEARCH_LIMIT: u32 = 10;  pub const PAGE: u32 = 50;  pub const TOKEN_LIFE: Duration = 182 days;
  pub struct Tokens { pub access: String, pub refresh: String, pub expires_at: u64, pub first_login: u64 }  // spotify/webapi.json, 0600
  pub fn authorize_url(client_id: &str, state: &str, challenge: &str) -> String;   // PKCE S256
  pub fn exchange(http: &dyn Http, client_id: &str, code: &str, verifier: &str) -> Result<Tokens, ApiError>;
  pub fn refresh(http: &dyn Http, client_id: &str, t: &Tokens) -> Result<Tokens, ApiError>;   // invalid_grant → Relink
  pub fn playlists(..) -> Result<Vec<Playlist>, ApiError>;  pub fn liked(..) -> Result<Vec<Track>, ApiError>;
  pub fn search(.., q: &str) -> Result<Vec<Hit>, ApiError>;  // tracks, albums, artists; 10 each
  pub enum ApiError { Relink, RateLimited { retry_after: u32 }, Network, Other(u16) }
  ```
  S33d (controls `spLink`): QR + address + PIN of the Client ID page
  (Task 5, `Form::ClientId`); the page explains adding `REDIRECT` to the
  app on developer.spotify.com, takes the Client ID, then sends the phone
  to Spotify's login; the console polls the relay every 3 s (10 min max)
  and exchanges the code with its verifier. B "Agora não" → S32a.
  S33a (`spLib`): "Músicas curtidas" first, then playlists with 2x2
  mosaics (covers through `RemoteArt`), side card; A opens, Y search
  (S33c, `Mode::Search` + START Buscar), X player. S33b (`spList`): A
  plays from that track (`SpotifyPlay` of the playlist/collection URI with
  offset), Y shuffle play. 429 waits `Retry-After`; `Relink` after six
  months goes back to S33d with a toast.

- [ ] **Step 1: Ask Douglas** whether the relay on arch-r.io may be added
  (a site and server change, deployed only with his yes); ledger it. If
  no: the redirect becomes `http://127.0.0.1:8888/callback` and the page
  asks the user to paste the final address from the phone's address bar
  (a worse flow; mock-up change first).
- [ ] **Step 2: Write the failing tests:** `authorize_url_exact` (client
  `abc`, state, challenge → expected string with `code_challenge_method=S256`
  and the three scopes), `pkce_challenge_matches_verifier`,
  `exchange_and_refresh_fixture`, `invalid_grant_means_relink`,
  `rate_limited_waits_retry_after`, `search_caps_at_10`,
  `playlists_paged_by_50`, `tokens_file_mode_0600_and_never_logged`,
  screens: `s33a_liked_first_then_playlists`, `s33b_a_plays_from_track`,
  `s33c_search_shows_tracks_albums_artists`, `s33d_b_goes_to_s32a`,
  `tab_shows_s33a_when_linked`.
- [ ] **Step 3: Run** `cargo test -p archr-player --test spotify_webapi`. Expected: FAIL.
- [ ] **Step 4: Implement** (and, if Douglas said yes, the site page and
  nginx location in `archr-website`, committed without push; the push is a
  redeploy and waits for him).
- [ ] **Step 5: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 6: Compare** `compare.sh s33`. Expected: 12 pairs match.
- [ ] **Step 7: Commit** `0.16.6: player Spotify library with the user's Client ID (S33a-S33d)`.

---

### Task 9: Mini-player over games with Spotify (s35)

**Files:**
- Modify: `crates/archr-osd/src/mini.rs` (Spotify look: mark, cover box 120/176, Repeat value "Playlist"), `crates/archr-osd/src/cover.rs` (thumb from a URL)
- Modify: `crates/archr-player/src/main.rs` (`--thumb-url <url> --side <px> --out <png>`), `src/library/covers.rs` (`write_thumbnail_from_bytes`)
- Test: `crates/archr-osd` unit tests, `crates/archr-player/tests/covers.rs` (new case)

**Interfaces:**
- Consumes: `Snapshot.kind == Spotify`, `SpotifyInfo.cover` (Task 2); plan 2's `Thumbs` helper.
- Produces: `archr-player --thumb-url` (https only, host `i.scdn.co` or
  the cover host Soloist reports, ≤ 2 MB, killed after 5 s like
  `--thumb`); the card shows the Spotify mark above the title, Next/Prev
  and Volume go to Soloist through the daemon's routing, Repeat cycles
  Off / Playlist / Faixa.

- [ ] **Step 1: Write the failing tests:** osd `spotify_card_shows_mark_and_cover_box`,
  `repeat_row_reads_playlist`, `rows_route_to_daemon_unchanged`;
  player `thumb_url_refuses_http_and_foreign_hosts`, `thumb_url_caps_2_mb`.
- [ ] **Step 2: Run** `cargo test -p archr-osd && cargo test -p archr-player --test covers`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** the card with `s35` at three sizes (`ARCHR_OSD_CAPTURE_DIR`).
- [ ] **Step 6: Commit** `0.16.7: osd mini-player shows Spotify (s35)`.

---

### Task 10: Packaging, console measures, owner's checklist

**Files:**
- Modify (ap-pkg worktree, branch `feat/arch-player-pkg`): `projects/ArchR/packages/multimedia/arch-player/package.mk` (new daemon feature set, `libatomic` if Task 4 needed it; nothing of Soloist inside)
- Create: `docs/arch-player/medidas-plano4.md`
- Modify: `docs/arch-player/teste.md`, `docs/arch-player/raw/ledger-plan4.md`

**Interfaces:**
- Consumes: everything above; plan 2/3 measuring scripts.
- Produces: packages for RK3326 and RK3562; `medidas-plano4.md`; teste.md
  section "Plano 4 (Spotify)".

- [ ] **Step 1: Check the package holds no Soloist.** Run:
  `tar -tf arch-player-*.pkg.tar.zst | grep -i soloist`. Expected: no output.
- [ ] **Step 2: Build and install** on .14 and .16 (backup, rollback in
  teste.md: `pacman -U` of plan 3's package; `rm -rf
  /storage/.config/arch-player/spotify` removes Soloist and the key).
- [ ] **Step 3: Measure (no buttons; Douglas's key by stdin, playback
  started from his phone or with `SpotifyPlay` of a playlist URI):**
  Soloist idle and playing RSS and CPU (reference 46 MB/0 %, 73 MB/8 %),
  RSS every minute for 20 min playing with the app open, 20 with it
  closed, 20 over a running game; daemon and app RSS beside plan 3's;
  start of playback after `SpotifyPlay`; plan 2/3 rows again (music,
  video, radio start, ms/frame of S07a/S08a). Into `medidas-plano4.md`.
  Worse than the reference is a stop (ledger, tell Douglas).
- [ ] **Step 4: Append the owner's checklist** to teste.md (rows numbered
  after plan 3's): setup from zero with a Premium account (QR page on the
  phone, key sent, download, S31e); the keyboard path; a free account's
  key (S34a); a mangled key (S34b); pairing from the phone's Spotify app;
  console buttons on S32b; another phone takes over (S34e) and "Tocar
  aqui"; Wi-Fi off 30 s and back (S34d, then the phone sees the console
  again without touching it); library link (relay, Client ID), playlists,
  liked, search, play from a track; mini-player over a game (s35);
  music from the library starts while Spotify plays (Spotify pauses);
  "Renovar agora"; "Esquecer chave" leaves nothing in
  `/storage/.config/arch-player/spotify`; after 90 days (or a forced
  expiry: the build's date set back in `build.json`) renewal happens alone.
- [ ] **Step 5: Compare board with Douglas** (captures and console photos
  beside s30a-s35), artifact link by Telegram after it is live.
- [ ] **Step 6: Commit** (two repositories):
  ```bash
  git -C /media/disco-local/ArchR/archr-launcher add docs/arch-player
  git -C /media/disco-local/ArchR/archr-launcher commit -m "docs(player): Spotify measures and owner's checklist"
  git -C /home/douglas/archr-build/ap-pkg add projects/ArchR/packages
  git -C /home/douglas/archr-build/ap-pkg commit -m "arch-player: Spotify support (Soloist downloaded on the console, test only)"
  ```
  Nothing to repo-stable without Douglas; when he asks for an update, the
  changelog rule in `CLAUDE.md` applies.
- [ ] **Step 7: Graph and vault** (`graphify update`, `graphify export obsidian`).

---

## Rulings made while writing this plan (for Douglas to check)

- Soloist is the daemon's child, not a systemd unit of its own: exit code
  `10`, restarts and the WebSocket all live in one place, and it dies with
  the daemon (`PR_SET_PDEATHSIG`). Memory is watched by the supervisor
  (200 MB ceiling while idle) instead of a cgroup limit.
- Soloist runs while the app is open or Spotify plays, and stops 120 s
  after both end: the console is then not listed in the phone's Spotify
  app until Arch Player opens. Always-on would cost ~46 MB all the time on
  1 GB consoles.
- Spotify keeps playing over games (s35 and the audio policy), against
  the research report's "never during games"; measured 73 MB playing.
- Renewal starts at 80 days in the background (10 days before expiry) and
  at once on exit `10`; the "vale até" date is the download date + 90 days.
- The key page is served by the app (only while S31b/S33d is open), on
  the first free port from 8080 to 8089, with a 6-digit PIN that changes
  after five wrong tries.
- The library's login goes through a relay page on arch-r.io (as Itch.io
  does), because Spotify accepts only HTTPS or loopback redirect
  addresses; it needs Douglas's yes (Task 8).
- The Spotify tab is the library's eighth tab, before search (s30a); with
  Spotify set up and the library not linked, the tab shows S33d.
- S32b's X "Fila" reuses S08c's look for Soloist's queue (no mock-up of
  its own).
- The official Spotify icon replaces the mock-ups' dashed circle only
  after Douglas approves using it (Task 1).
