# Arch Player, plan 3 (phase 5): radio, IPTV with guide, notices and 18+ gate, options, first run

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give Arch Player its online half and its front door: Rádio
Online (S11) and the mini-player's Radio panel (S24b), IPTV with
programme guide, public-domain movies and series and the user's own lists
(S12), the transparency notices and the 18+ gate (S03, S22), the seven
Options sections plan 2 left (S10a, S10d-S10i), the screensaver (S17), the
home (S06) that leads to all of it, and the first run (S00, S01, S02, S04,
S05). Spotify is plan 4.

**Architecture:** Same Architecture B as plan 2. `archr-playerd` gains a
`radio` kind (an audio stream with no owner, so it outlives the app and
plays over games), stream titles and the reconnect policy; IPTV stays the
owned `stream` kind (stops when the app goes). Everything that talks to
the network lives in the app behind one fetch layer (`net.rs`: the system
`curl` through `archr_scraper::http`, a bounded disk cache with
stale-on-error, worker threads, never the render thread). The app's
screens follow the approved mock-ups; `archr-osd` gains the Radio panel
and reads the "Mini-Player nos jogos" switch.

**Tech Stack:** Rust 2021 (workspace `archr-launcher`), sdl2 0.38 via
`archr-ui`, libmpv (daemon), `serde_json`, `quick-xml` 0.37 (XMLTV, ASX),
`flate2` (gzip guide files), `sha2` (PIN hash), `archr_scraper::http`
(`Http` trait, `Curl`), `qrcodegen` through `archr-ui`, tiny-skia
(`archr-osd`), bash, the distribution's cargo cross build.

**Spec:** `docs/superpowers/specs/2026-12-08-arch-player-design.md`
(phase 5, "Feature mapping", "Calls made after the builder check",
"Answers from Douglas"). Also binding: plan 2's ledger
`.superpowers/sdd/2026-12-08-arch-player-plano2/progress.md` (its rulings
stand: system tools on the tools thread, glass panes as `Frame::panel`,
zh_CN only with glyphs in the CJK subset or a rebuilt subset, picker
behaviour, L2/R2 through `Screen::trigger`, captures and poses),
`docs/arch-player/paridade.md` (rows F0xx/S0x), `docs/arch-player/api.md`,
the mock-ups `docs/arch-player/maquetes/` (`node build.js`; ids = screen
ids; `controls.js` = button table), KPlayer's source
(https://github.com/kaiaum01/KPlayer, read-only, GPL-2.0, credit kaiaum01)
as the behavioural reference for every F row.

## Owner's decisions (Douglas, 2026-12-10 22:11, Telegram 973) — binding, they override the tasks below

1. Home S06 and basic weather in this plan: approved.
2. Transparency notices once per version of their text: approved.
3. PIN with KPlayer's 4 directions and default, stored salted: approved.
4. Mini-player switch on by default, no reboot: approved.
5. Key sounds: the system's (theme) sounds. Approved as planned.
6. **No update page in the player.** The player is updated with the system; Options › Atualização (S10g) and its "Atualizações do sistema" row/shortcut are dropped, and so is the launcher request file. Task 16 keeps only Sobre (S10i) and the credits page (S10j). F142's update part becomes `replaced` ("comes with the system's updates").
7. User lists in `/storage/roms/radios/` and `/storage/roms/iptv/`: approved.
8. **The controls screen shows every command** — every button of every screen (library, music, video, radio, IPTV, guide, pickers, keyboards, mini-player L3+R3), so nothing is left without saying how to use it. Right on a channel opens the guide, and the controls screen says so. Task 18's S04 lists them all (paged/scrolling as the mock-up's style allows) and its test checks that every binding in the input maps appears in S04's text.
9. **Empty movie/series categories are not hidden**: Animes, Doramas, Novelas stay as tabs and show an empty state that says what can be added (the user's own lists). Task 12's `empty_categories_hidden` becomes `empty_categories_show_their_empty_state`.
10. Soloist runs only while the app is open or Spotify plays: approved (plan 4).
11. Spotify over games is the user's choice (plan 4).
12. Library login relay on arch-r.io: approved (plan 4).

## Global Constraints

- No KPlayer feature may be removed. Exceptions only as `replaced` rows in
  `paridade.md` citing the spec (system themes, system languages, packaging,
  system updates).
- No pirate URLs anywhere (code, tests, fixtures, docs, built-in lists):
  no Saimo (`canais-saimo.pages.dev`, `filmes-saimo.pages.dev`), no Ramys
  list, no restreams on loose IPs. Allowed sources: broadcasters' own
  official free streams (tested 08/12: TV Câmara, TV Cultura, Rádio
  Câmara, France 24 EN/FR, DW, NASA TV), the public iptv-org lists,
  public-domain catalogues (Internet Archive), the Radio Browser directory,
  and sources the user adds (their responsibility).
- Adult module off by default; reachable only after the S03c consent and
  the S03d 18+ declaration (persisted), plus the optional 4-direction PIN.
  No adult item may appear in any other tab, search, favourite, resume,
  mini-player panel or capture fixture.
- Visual first: the approved mock-up is a contract at 640x480, 720x720 and
  1024x768 (`tools/arch-player/compare.sh <prefix>`; captures with
  `Fixture::Mockups` and `fixture::pose`). 10-50 ms do not matter; nothing
  may get slower than users have today: anything on a hot path (app start,
  music start, video start, frame time of plan 2's screens) is measured
  before and after on .14 and .16 in Task 20.
- Every cache has a fixed bound (entries and bytes), written as a `const`
  next to it. App and daemon RSS are watched ≥ 20 min on .14 and .16
  before anything is published.
- `archr-playerd` never pulls sway up (unit in `sway.service.wants`,
  `After=`/`PartOf=sway.service`); nothing in this plan changes that.
- Audio policy: music and radio keep playing when the app closes and when
  a game starts; video and IPTV stop when the app is left or dies.
- Network: every fetch runs off the render thread through `net.rs`; HTTPS
  where the service offers it; only `http`/`https` stream URLs are played
  (never `file:`, `rtmp:` or others from remote lists); every response has
  a byte limit and a timeout; no URL carrying a secret is ever logged.
- Languages are the system's (the launcher's choice; en, es, pt_BR, ru,
  de, zh_CN). Strings under `player.` in `locales/*.toml`, all six. zh_CN
  uses glyphs in `fonts/cjk/ArchR-UI-SC.otf`; a new glyph means rebuilding
  the subset with `tools/subset-cjk.py` (plan 2 follow-up (d) procedure)
  in the same task.
- Controller only. A confirms, B goes back (`maquetes/controls.js`). L2/R2
  reach screens through `Screen::trigger`.
- SemVer: the workspace version in `Cargo.toml` (`[workspace.package]`) is
  `0.14.2` today. Task 2 sets `0.15.0`; every later task that changes code
  bumps the patch (`0.15.1`, `0.15.2` ...), docs-only tasks do not. Each
  bump also updates the "hoje X.Y.Z" line in `docs/modulos.md`.
- `rustfmt --edition 2021 <touched files>` only; never `cargo fmt` on the
  workspace or with `-p`.
- Builds, tests and graphify on the PC under
  `systemd-run --user --scope -p MemoryMax=8G`.
- Before exploring code: `graphify query "<q>" --graph
  /media/disco-local/ArchR/graphify-out/graph.json` (cross-repo links may
  be false: confirm in code). After merging: `graphify update` and
  `graphify export obsidian`.
- Console tests: .14 (R36S Soysauce, 640x480, libmali/panfrost) and .16
  (RG43V PRO, RK3562, 1024x768) over SSH; 720x720 by capture only. Mute
  first (`wpctl set-mute @DEFAULT_AUDIO_SINK@ 1`), backup and a written
  rollback before installing, never inject button presses: what needs a
  person with buttons goes to `docs/arch-player/teste.md` (Task 20).
- Commits: no AI attribution, no Co-Authored-By lines, no mention of
  Claude or Anthropic.
- Parity rows become `done` only with console evidence ("2026-MM-DD
  .14/.16: what was seen"). Nothing goes to repo-stable without Douglas;
  when he asks for a test update, the changelog rule in `CLAUDE.md`
  applies.
- Player data: `/storage/.config/arch-player/` (JSON written to a temp
  file then renamed). User sources visible from the PC share:
  `/storage/roms/iptv/` (lists, `playlists.txt`), `/storage/roms/radios/`
  (station files), `/storage/roms/music/playlists/` (plan 2). Built-in
  lists ship in the package under `/usr/share/arch-player/`.

## Review Focus

- The network fails while a screen waits (no Wi-Fi, a captive portal that
  answers HTML, one Radio Browser host down, a list that times out at
  6.9 s). Expected: the cached copy is shown with a "usando cache" toast,
  a failed host is skipped for the next, the UI keeps drawing at its
  normal frame time, and with nothing cached a clear empty state with
  "Tentar de novo". Tests in Tasks 3, 4 and 8.
- Hostile remote data: an M3U with 100 000 entries or 4 MB lines, a
  guide file that gunzips to gigabytes, malformed XML, non-UTF-8 names,
  `javascript:`/`file:`/`rtmp:` URLs, a 50 MB logo, an ICY title full of
  control characters. Expected: every bound holds (entries, bytes,
  decoded size), bad entries are dropped one by one, nothing panics.
  Tests in Tasks 4, 9, 10 and 12.
- Adult content through a side door: iptv-org channels in an "XXX" or
  "Adult" group, a user list with such groups, a favourite or resume
  entry made while unlocked, then the section locked again. Expected: such
  items only in the +18 tab and only while unlocked; locking hides them
  everywhere at once. Tests in Tasks 9 and 13.
- Ownership across kinds: radio started from the app, then the app
  killed; IPTV started, then a game launched; radio → IPTV → radio in one
  session. Expected: radio survives the app and games, IPTV dies with its
  owner, a new load replaces the old one cleanly. Tests in Task 2.
- First run interrupted (power cut on S01 or S02) or `preferences.json`
  truncated. Expected: onboarding starts again, notices are asked again,
  the adult section stays locked; never a crash, never a skipped consent.
  Tests in Tasks 7 and 18.

---

## File structure

- `crates/archr-player-proto/src/lib.rs`: `Kind::Radio`,
  `Snapshot.stream_title`, `Snapshot.reconnect`, `Item.headers`.
- `crates/archr-playerd/src/reconnect.rs` (new): the reconnect policy;
  `state.rs` and `mpv/mod.rs` use it and report stream titles.
- `crates/archr-player/src/net.rs` (new): fetch layer, disk cache, jobs.
- `crates/archr-player/src/art.rs` (new): textures from URLs (station
  logos, channel logos, posters), bounded.
- `crates/archr-player/src/prefs.rs` (new): `preferences.json`
  (onboarding, notices, adult gate, PIN, home layout, screensaver,
  switches).
- `crates/archr-player/src/radio/` (new): `browser.rs`, `user.rs`,
  `favorites.rs`, `mod.rs` (Station, tabs, filter, panel file).
- `crates/archr-player/src/iptv/` (new): `m3u.rs`, `sources.rs`,
  `user.rs`, `favorites.rs`, `epg.rs`, `vod.rs` (Internet Archive),
  `adult.rs`, `mod.rs` (Channel, groups, adult filter).
- `crates/archr-player/src/weather.rs` (new): location (IP, manual) and
  current conditions for the home, S10f and S17.
- `crates/archr-player/src/screens/`: `home.rs` (S06), `notices.rs`
  (S03a-S03f), `radio.rs` (S11), `iptv.rs` (S12a-c, f, g, search),
  `vod.rs` (S12d, S12e), `adult.rs` (S12h and the unlocked tab), `pin.rs`
  (S22), `onboarding.rs` (S00, S01, S02, S04, S05), `screensaver.rs`
  (S17), `options.rs` (all nine sections), `text_page.rs` (S02's page
  view, reused by "Créditos e licenças").
- `crates/archr-ui/src/keyboard.rs`: `Mode::Url` (s12g).
- `crates/archr-osd/src/radio_panel.rs` (new), `mini.rs`: Radio panel
  (S24b) and the "Mini-Player nos jogos" switch.
- Package data: `/usr/share/arch-player/iptv/oficiais.m3u`,
  `/usr/share/arch-player/vod/dominio-publico.toml`,
  `/usr/share/arch-player/novidades.toml`, `CREDITS`.
- Docs: `api.md`, `paridade.md`, `teste.md`, new
  `docs/arch-player/medidas-plano3.md`, `raw/ledger-plan3.md`.

---

### Task 1: Mock-ups for the screens this plan needs and the board does not have

**Files:**
- Modify: `docs/arch-player/maquetes/screens/online.js`, `screens/tools.js`, `screens/media.js`, `controls.js`
- Modify: `docs/arch-player/maquetes/png/*` (rendered), `check.txt`, `index.html`
- Create: `docs/arch-player/raw/ledger-plan3.md`

**Interfaces:**
- Produces mock-up ids later tasks register as screens (rule: no screen
  is coded without an approved mock-up):
  - `s12i-iptv-18-provedor`: the unlocked +18 tab, provider picker
    (PornHub, XVideos) in the `.dialog`/list style of the IPTV tabs
    (F018), with the `iptv` controls table.
  - `s12j-iptv-18-itens`: categories and items of a provider (list with
    thumbnails, `iptvItems` controls, no pictures that show adult content:
    grey thumbnail placeholders in the mock-up).
  - `s12k-iptv-busca`: IPTV search, `L.KB_ALPHA` plus espaço/Limpar/Buscar
    like s11c, results as channel rows (F099).
  - `s22b-pin-definir`: s22 with title "Defina o PIN" and, as a second
    state in the same file's name list, "Confirme o PIN" (F103).
  - `s10j-creditos`: "Créditos e licenças" in s02's page style (KPlayer
    and kaiaum01, GPL-2.0, libmpv/FFmpeg, iptv-org, Radio Browser,
    Internet Archive, Open-Meteo), `terms` controls.
- `node build.js` writes them at three sizes with 0 issues.

- [ ] **Step 1: Write the five views** reusing `lib.js` helpers
  (`L.tabs(IPTV_TABS, 4)`, `L.keyboard`, `L.ask`-style `.dialog`,
  s02's `.tm` page), footers from `controls.js` tables (add none unless a
  hint has no table; `build.js` refuses a hint missing from its table).
- [ ] **Step 2: Render.** Run: `cd docs/arch-player/maquetes && node build.js s10j s12i s12j s12k s22b`
  Expected: `check.txt` lists each id at 640x480, 720x720, 1024x768 as `ok`.
- [ ] **Step 3: Commit** `docs(player): mock-ups s10j, s12i-k, s22b for plan 3`.
- [ ] **Step 4: Ask Douglas.** Publish the five (gallery artifact, link
  by Telegram only after the artifact is live). Record his answer in
  `raw/ledger-plan3.md`. Tasks 11 (search), 13 (PIN define), 14 (adult
  content) and 16 (credits) use only approved ids; the other tasks do not
  wait.

---

### Task 2: Daemon: radio kind, stream titles, reconnect

**Files:**
- Modify: `crates/archr-player-proto/src/lib.rs`, `crates/archr-player-proto/tests/proto.rs`
- Create: `crates/archr-playerd/src/reconnect.rs`
- Modify: `crates/archr-playerd/src/{state.rs,server.rs,resume.rs,engine.rs,mpv/mod.rs,lib.rs}`, `crates/archr-playerd/tests/{state.rs,mpv_live.rs}`
- Modify: `docs/arch-player/api.md`, `Cargo.toml` (workspace `0.15.0`), `docs/modulos.md`

**Interfaces:**
- Produces (proto, all new fields `serde(default)` and skipped when empty,
  so older apps/daemons interoperate):
  ```rust
  pub enum Kind { Music, Video, Stream, Radio }   // Radio: audio stream, no owner (F089 policy)
  pub struct Header { pub name: String, pub value: String }   // only "Referer", "User-Agent" accepted
  pub struct Item { /* existing */ #[serde(default, skip_serializing_if = "Vec::is_empty")] pub headers: Vec<Header> }
  pub struct Reconnect { pub attempt: u8, pub of: u8 }        // "Tentativa 1 de 3" (s11b)
  pub struct Snapshot { /* existing */
      pub stream_title: Option<String>,   // ICY/now-playing, cleaned, <= 256 chars (F088)
      pub reconnect: Option<Reconnect>,   // Some while waiting to reconnect
  }
  ```
- Produces (daemon):
  ```rust
  // reconnect.rs
  pub const DELAYS: [Duration; 3] = [3s, 6s, 12s];   // F089
  pub const STABLE: Duration = 30s;                   // counter reset
  pub struct Policy { /* attempts, playing_since */ }
  impl Policy { pub fn on_drop(&mut self, now: Instant) -> Option<Instant>; // next try, None = give up
                pub fn on_playing(&mut self, now: Instant); pub fn tick(&mut self, now: Instant); }
  // engine.rs
  trait Engine { /* existing */ fn stream_title(&mut self) -> Option<String>; }
  ```
  `Kind::Radio` items are never owned (survive `client_gone`), and the
  resume store keeps the last radio station (`kind: radio`) so "Retomar
  mídia" can restart it. `Kind::Stream` keeps plan 2's ownership. A radio
  or stream load sets mpv `network-timeout=7`, `cache=yes`,
  `demuxer-max-bytes=4MiB` (bounded) and passes `headers` as
  `http-header-fields` only for the two names above.
- Consumes: `Engine`, `Player`, `ResumeStore` (plan 2).

- [ ] **Step 1: Write the failing tests.**
  proto: `radio_kind_is_radio_on_the_wire` (`encode(&Kind::Radio)` ==
  `"\"radio\""`), `snapshot_without_new_fields_decodes` (plan 2's state
  line from api.md decodes, `stream_title == None`, `reconnect == None`),
  `headers_absent_when_empty`.
  state (FakeEngine): `radio_survives_its_client_going` (load radio from
  client 1, drop client 1, `snapshot().playing == true`),
  `stream_still_stops_when_its_owner_goes`,
  `reconnect_waits_3_6_12_then_errors` (fake drops at t=0: retries at 3 s,
  then 9 s, then 21 s; a fourth drop sends `Event::Error` and `ended`;
  `snapshot().reconnect` reads 1/3, 2/3, 3/3 meanwhile),
  `reconnect_count_resets_after_30_s_stable` (drop, recover, play 30 s,
  drop: next wait is 3 s again), `stream_title_reaches_snapshot_cleaned`
  (`"Djavan\u{7} - Flor de Lis"` → `"Djavan - Flor de Lis"`, 300 chars →
  256), `only_referer_and_user_agent_headers_pass`,
  `resume_keeps_last_radio_station`, `radio_then_stream_then_radio_replaces_cleanly`.
- [ ] **Step 2: Run** `cargo test -p archr-player-proto -p archr-playerd`. Expected: FAIL (no `Kind::Radio`, no module `reconnect`).
- [ ] **Step 3: Implement** the proto fields, `reconnect.rs`, the policy
  in `Player::tick`, `stream_title` in the mpv engine (property
  `metadata/by-key/icy-title`, falling back to `media-title` when it
  differs from the URL; read on mpv's `metadata-update` event, so no
  polling), and api.md (kinds, new fields, headers rule).
- [ ] **Step 4: Run** the same command. Expected: PASS (plan 2's 49+ tests too).
- [ ] **Step 5: Console (no buttons).** `mpv_live.rs` (`#[ignore]`):
  `radio_stream_reports_icy_title` (Rádio Câmara's official stream URL
  from `oficiais.m3u`, title within 15 s) and
  `radio_survives_the_app` on .14 and .16 with `--features mpv`.
  Expected: 2 passed on each; ledger line with date and console.
- [ ] **Step 6: Commit** `0.15.0: playerd radio kind, stream titles and reconnect (F088, F089)`.

---

### Task 3: Fetch layer, disk cache, remote art

**Files:**
- Create: `crates/archr-player/src/net.rs`, `crates/archr-player/src/art.rs`
- Modify: `crates/archr-player/Cargo.toml` (`archr-scraper` for `http`), `src/lib.rs`, `src/app.rs` (`Cx.net`, `Cx.art`, jobs polled once per frame)
- Test: `crates/archr-player/tests/net.rs`, `tests/art.rs`

**Interfaces:**
- Consumes: `archr_scraper::http::{Http, Curl, NetError, Response}`.
- Produces:
  ```rust
  // net.rs
  pub const CACHE_BUDGET: u64 = 32 * 1024 * 1024;   // whole disk cache, oldest out
  pub const TIMEOUT: Duration = Duration::from_secs(7);
  pub struct Fetched { pub body: Vec<u8>, pub stale: bool, pub age: Duration }
  pub struct Net { /* Arc<dyn Http>, cache dir, budget */ }
  impl Net {
      pub fn new(http: Arc<dyn Http>, dir: PathBuf, budget: u64) -> Self;
      /// Cache hit younger than `ttl` → no network; else GET; on failure a
      /// cached copy of any age comes back with `stale = true` (F100).
      pub fn get(&self, url: &str, ttl: Duration, limit: u64, refresh: bool, cancel: &AtomicBool) -> Result<Fetched, NetError>;
  }
  pub struct Jobs<T> { /* 2 worker threads, bounded queue of 16 */ }
  impl<T: Send + 'static> Jobs<T> { pub fn spawn(&self, key: u64, f: impl FnOnce() -> T + Send + 'static);
                                     pub fn poll(&self) -> Vec<(u64, T)>; pub fn cancel_all(&self); }
  // art.rs
  pub const ART_ENTRIES: usize = 64; pub const ART_BYTES: usize = 16 * 1024 * 1024;
  pub const ART_MAX_DOWNLOAD: u64 = 2 * 1024 * 1024; pub const ART_MAX_SIDE: u32 = 2048;  // F088
  pub struct RemoteArt<T> { /* LRU of textures keyed by (url, side) */ }
  impl<T> RemoteArt<T> { pub fn get(&mut self, url: &str, side: u32) -> Option<&Texture>; // asks once, None until ready
                         pub fn poll(&mut self, creator: &TextureCreator<T>) -> bool; }  // <= 2 uploads per poll
  ```
  Cache file names are the SHA-256 of the URL; the URL itself is never
  written to the log. JPEG and PNG only; decode through plan 2's capped
  decoder (`covers::decode_job`, 64 MB cap, `malloc_trim` after).

- [ ] **Step 1: Write the failing tests** (fake `Http` counting calls):
  `fresh_cache_is_used_without_network` (two gets within ttl → 1 call),
  `stale_served_when_network_fails` (`stale == true`, body equal),
  `refresh_forces_network`, `body_over_limit_is_refused`
  (`NetError::Failed`), `cache_never_exceeds_budget_oldest_out` (budget
  1 MiB, five 300 KiB bodies → files on disk ≤ 1 MiB, the first gone),
  `jobs_queue_is_bounded` (17th spawn while 16 wait is dropped and
  reported), art: `art_refuses_over_2_mb_and_non_images`,
  `art_evicts_oldest_past_64_entries`, `art_uploads_two_per_poll`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test net --test art`. Expected: FAIL.
- [ ] **Step 3: Implement.** `Cx.net` built with `Curl` at
  `/storage/.config/arch-player/cache`; tests and captures use a fake.
- [ ] **Step 4: Run** the same. Expected: PASS; `cargo test -p archr-player` all green.
- [ ] **Step 5: Commit** `0.15.1: player fetch layer, bounded disk cache and remote art`.

---

### Task 4: Radio data: Radio Browser, user stations, favourites, search

**Files:**
- Create: `crates/archr-player/src/radio/{mod.rs,browser.rs,user.rs,favorites.rs}`
- Test: `crates/archr-player/tests/radio_data.rs`, fixtures `tests/fixtures/radio/{topclick.json,bad.json,user.pls,user.asx,user.m3u8}`

**Interfaces:**
- Consumes: `Net` (Task 3).
- Produces:
  ```rust
  pub struct Station { pub uuid: Option<String>, pub name: String, pub url: String, pub tags: String,
                       pub country: String, pub codec: String, pub bitrate: u32, pub favicon: Option<String> }
  pub enum RadioTab { Regional, Top, Pop, Rock, News, Mine, Favorites }      // s11a order, then search
  pub const MAX_STATIONS: usize = 40;                                       // per tab (F082)
  pub const HOSTS: [&str; 4] = ["all.api.radio-browser.info", "de1.api.radio-browser.info",
                                "de2.api.radio-browser.info", "at1.api.radio-browser.info"]; // F084
  pub const LIST_LIMIT: u64 = 512 * 1024;                                    // F084
  pub fn region_code(lang: &str) -> &'static str;   // pt_BR BR, en US, es ES, ru RU, de DE, zh_CN CN (F081, F159)
  pub fn tab_path(tab: RadioTab, cc: &str) -> Option<String>;   // None for Mine/Favorites
  pub fn parse_stations(json: &[u8]) -> Vec<Station>;           // url_resolved else url; http(s) only
  pub fn fetch_tab(net: &Net, tab: RadioTab, cc: &str, refresh: bool, cancel: &AtomicBool) -> Result<(Vec<Station>, bool), String>; // bool = stale
  pub fn click(net: &Net, uuid: &str);                           // GET /json/url/<uuid>, result ignored (F083)
  pub fn matches(s: &Station, query: &str) -> bool;              // name, tags, country; case- and accent-folded (F087)
  // user.rs (F085)
  pub const USER_FILE_MAX: u64 = 64 * 1024;
  pub fn load_dir(dir: &Path) -> Vec<Station>;   // .pls .asx .m3u .m3u8, codec "STREAM", tags from the folder name
  // favorites.rs (F086)
  pub const MAX_FAVORITES: usize = 40;
  pub struct RadioFavorites { /* radio-favorites.tsv: name\turl */ }
  impl RadioFavorites { pub fn load(p: &Path) -> Self; pub fn toggle(&mut self, s: &Station) -> Toggle; pub fn contains(&self, url: &str) -> bool; pub fn save(&self, p: &Path) -> io::Result<()>; }
  pub enum Toggle { Added, Removed, Full }
  ```
  Paths, exact (F081, F082): Regional and the fixed Brasil list
  `/json/stations/bycountrycodeexact/<CC>?hidebroken=true&order=clickcount&reverse=true&limit=40`;
  Top `/json/stations/topclick/40?hidebroken=true`; Pop/Rock/News
  `/json/stations/bytagexact/{pop,rock,news}?hidebroken=true&order=clickcount&reverse=true&limit=40`.
  HTTPS, `User-Agent: ArchPlayer/<version> (Arch R)`, list TTL 1 h,
  hosts tried in order, a failed host skipped for 10 min. The fetched
  lists are read back from the cache on start (KPlayer wrote
  `radio-cache.tsv` and never read it: F090, improvement).

- [ ] **Step 1: Write the failing tests:** `region_codes_follow_the_system_language`
  (six pairs above, unknown → "US"), `tab_paths_are_exact` (the four
  strings above with CC=BR), `parse_takes_resolved_url_and_drops_non_http`
  (fixture: 3 good, one `rtmp://`, one missing url → 3),
  `parse_caps_at_40`, `malformed_json_gives_empty_not_panic`,
  `second_host_used_when_first_fails`, `stale_list_flagged`,
  `user_pls_asx_m3u_parsed` (fixtures: 2 + 1 + 3 stations), `user_file_over_64_kb_skipped`,
  `favorites_toggle_and_40_cap` (41st → `Toggle::Full`), `favorites_round_trip_tsv`,
  `search_matches_name_tags_country_accent_folded` ("radio camara" finds
  "Rádio Câmara").
- [ ] **Step 2: Run** `cargo test -p archr-player --test radio_data`. Expected: FAIL.
- [ ] **Step 3: Implement.** Port the behaviour of KPlayer `radio.h`
  (lines cited in paridade.md §2.3); JSON through serde, not by hand.
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Commit** `0.15.2: player radio directory, user stations and favourites (F081-F087, F090, F159)`.

---

### Task 5: Weather data and Options › Clima (S10f)

**Files:**
- Create: `crates/archr-player/src/weather.rs`
- Modify: `crates/archr-player/src/screens/options.rs` (`Section::Weather`, rows of s10f), `src/nav.rs` (`S10f`), `src/screens/mod.rs` (register), `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/weather.rs`, `tests/options.rs` (new cases)

**Interfaces:**
- Consumes: `Net`, plan 2's `Options` (`Section`, `Opt`, rows, pickers).
- Produces:
  ```rust
  pub enum LocSource { Ip, Manual }
  pub struct Location { pub city: String, pub lat: f64, pub lon: f64, pub tz: String, pub source: LocSource }
  pub struct Hour { pub hour: u8, pub code: u8, pub temp_c: i16 }
  pub struct Now { pub temp_c: i16, pub code: u8, pub hi: i16, pub lo: i16, pub hours: [Hour; 4], pub at: SystemTime }
  pub struct WeatherStore { pub location: Option<Location>, pub in_status_bar: bool }   // weather.json (F114, F116)
  pub fn locate_by_ip(net: &Net) -> Result<Location, String>;      // ipwho.is, then ip-api.com (F114)
  pub fn now(net: &Net, at: &Location) -> Result<Now, String>;      // Open-Meteo forecast, TTL 30 min (F113 subset)
  pub fn condition_key(code: u8) -> &'static str;                   // WMO code → player.weather.wmo_<group> (F113)
  ```
  Only what the home (S06), the screensaver (S17) and S10f need; the
  weather app S15 (6 hours, 5 days, search screen) is phase 6 and builds on
  this module. S10f rows (mock-up order): "Abrir o Clima" (opens nothing
  until S15 exists: shown, toast `player.soon`), "Usar localização do meu
  IP" (A: locate, toast with the city), "Pesquisar cidade" (value = saved
  city; A opens nothing until S15b: toast `player.soon`), "Cidade na barra
  de status" (toggle, F116: the city before the clock in the top bar),
  "Limpar localização salva" (A: clears weather.json, toast).
- `--screen s10f` and captures register S10f.

- [ ] **Step 1: Write the failing tests:** `ip_falls_back_to_second_service`,
  `open_meteo_parse_fixture` (fixture JSON → temp 27, code 2, hi 29, lo 18,
  four hours), `wmo_codes_map_to_groups` (0 clear, 2 partly cloudy, 61
  rain, 95 storm, 255 unknown), `store_round_trip_and_clear`,
  options: `s10f_rows_follow_the_mockup` (five rows, labels from
  pt_BR equal to s10f's), `status_bar_city_toggle_saved`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test weather --test options`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same and `cargo test -p archr-player --test captures`. Expected: PASS.
- [ ] **Step 5: Compare** `tools/arch-player/compare.sh s10f`. Expected: three pairs match (look at each).
- [ ] **Step 6: Commit** `0.15.3: player weather location and Options › Clima (S10f; F114, F116)`.

---

### Task 6: Home (S06a, S06b)

**Files:**
- Create: `crates/archr-player/src/screens/home.rs`
- Modify: `src/nav.rs` (`S06a`, `S06b`), `src/screens/mod.rs` (register; root is S06a unless `--open`/`--screen`), `src/app.rs` (root screen), `src/prefs.rs` (create: `home_inverted`), `src/screens/library.rs` (B on the library's first level pops to home), `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/home.rs`

**Interfaces:**
- Consumes: `weather::{now, condition_key, WeatherStore}`, `Cx.now_playing`, `LibraryHandle` counts, `RadioFavorites`.
- Produces:
  ```rust
  pub enum Card { Library, Files, Radio, Iptv, NewsScores, SmartHome }   // s06a order (F009)
  pub fn card_target(card: Card) -> Option<ScreenId>;   // Library S07a, Radio S11a, Iptv S12a; others None until phase 6
  pub fn greeting_key(now: Option<&weather::Now>, hour: u8) -> &'static str;  // F115, 9 groups
  // prefs.rs (created here, grown by later tasks)
  pub struct Prefs { pub home_inverted: bool, /* later tasks add fields */ }
  impl Prefs { pub fn load(p: &Path) -> Self; pub fn save(&self, p: &Path) -> io::Result<()>; }
  ```
  Cards keep the mock-up's look; the subtitles come from real data (track
  and video counts, the favourite station, the last channel). Cards whose
  screens are phase 6 (Arquivos, Notícias e Placar, Casa Smart) draw their
  title and icon, no subtitle, and A toasts `player.soon`. Controls (`home`
  table): D-pad navigates (3x2, 2x3 on square), A opens, X opens weather
  (S15: `player.soon` until phase 6), Y and SELECT open Options › Geral
  (S10a, Task 15; S10c until then), L1/R1 go back to the active player
  (S08a for music/radio, S09a/S09f for video) when something is open. B
  exits the app. The weather card hides its temperature row when no
  location is saved and shows "Configurar o clima" (A → S10f).
  S06b: `prefs.home_inverted` (F154; the switch lives in S10a, Task 15).

- [ ] **Step 1: Write the failing tests:** `six_cards_in_mockup_order`,
  `a_on_radio_and_iptv_opens_their_screens` (S11a, S12a once registered;
  until then the build falls back to S07a as plan 2's `build` does),
  `phase6_cards_toast_soon`, `l1r1_returns_to_active_player`
  (now_playing music → S08a; nothing open → Stay),
  `greeting_follows_weather_groups` (code 61 at 15 h → `player.home.greet_rain_afternoon`),
  `inverted_layout_from_prefs`, `library_b_at_first_level_returns_home`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test home`. Expected: FAIL.
- [ ] **Step 3: Implement.** The app opens on S06a; `--open FILE` and
  `start_archplayer.sh FILE` still open straight on the player (B there
  returns to S06a, not out of the app).
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS (plan 2 navigation tests updated only where B now lands on S06a).
- [ ] **Step 5: Compare** `compare.sh s06`. Expected: 6 pairs match.
- [ ] **Step 6: Commit** `0.15.4: player home (S06a, S06b; F009, F115, F154)`.

---

### Task 7: Preferences and the transparency notices (S03a, S03b)

**Files:**
- Modify: `crates/archr-player/src/prefs.rs`, `src/screens/home.rs`
- Create: `crates/archr-player/src/screens/notices.rs`
- Modify: `src/nav.rs` (`S03a`, `S03b`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/notices.rs`, `tests/prefs.rs`

**Interfaces:**
- Consumes: `Prefs` (Task 6), `ui::ask` metrics (plan 2), home body (Task 6) drawn under the scrim.
- Produces:
  ```rust
  pub const NOTICE_VERSION: u32 = 1;   // bump when the notice text changes: asked again
  pub struct Prefs { pub home_inverted: bool, pub notice_radio: u32, pub notice_iptv: u32 }
  // later tasks add, each with serde(default): adult: AdultPrefs (13), mini_player, ui_sounds,
  // display: Display (15), screensaver: SaverPrefs (17), onboarding_done, tutorial_done, seen_version (18)
  pub enum Notice { Radio, Iptv, Adult, MiniOn, MiniOff }               // S03a, S03b, S03c, S03e, S03f
  pub fn notice_screen(n: Notice, then: ScreenId) -> Box<dyn Screen>;   // A accepts and replaces itself with `then`
  pub fn gate(cx: &mut Cx, n: Notice, then: ScreenId) -> Nav;           // Push(notice) or Push(then) when accepted
  ```
  Controls `notice` table: A Aceitar (saves `notice_* = NOTICE_VERSION`,
  opens Radio/IPTV), B Voltar (to home), Y Termos (S02 at page 2, Task 18;
  `player.soon` until then). KPlayer asked every run (not persisted);
  Arch Player asks once per notice version (F004, ruling in the ledger).
  `Prefs::load` of a missing, truncated or foreign file gives defaults
  (everything not accepted, adult locked); saving is temp file + rename.

- [ ] **Step 1: Write the failing tests:** `radio_card_asks_first_time_only`,
  `iptv_card_asks_first_time_only`, `b_on_notice_returns_home_nothing_saved`,
  `new_notice_version_asks_again` (saved 0, const 1 → asked),
  `truncated_prefs_give_defaults` (file `{"notice_radio":` → defaults,
  `adult.unlocked == false`), `prefs_saved_atomically` (no temp file left,
  old file intact when the write fails on a read-only dir).
- [ ] **Step 2: Run** `cargo test -p archr-player --test notices --test prefs`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s03a s03b`. Expected: 6 pairs match.
- [ ] **Step 6: Commit** `0.15.5: player transparency notices before Radio and IPTV (S03a, S03b; F004)`.

---

### Task 8: Radio screens (S11a, S11b, S11c), Options › Rádio (S10e), radio lists in S21

**Files:**
- Create: `crates/archr-player/src/screens/radio.rs`
- Modify: `src/screens/options.rs` (`Section::Radio`, s10e rows), `src/screens/playlists.rs` (stations count, A plays as radio), `src/playlists.rs`, `src/nav.rs` (`S11a`, `S11b`, `S11c`, `S10e`), `src/screens/mod.rs`, `src/fixture.rs` (stations of the mock-up, poses), `locales/*.toml`
- Test: `crates/archr-player/tests/radio_screens.rs`

**Interfaces:**
- Consumes: `radio::*` (Task 4), `Net`, `RemoteArt`, `Kind::Radio`, `Snapshot.stream_title`, `Snapshot.reconnect` (Task 2), `gate(Notice::Radio)` (Task 7), plan 2 `Search` keyboard `Mode::Search` (s11c is s07i's keyboard).
- Produces:
  ```rust
  pub struct RadioScreen { tab: RadioTab, list: Vec<Station>, focus: usize, query: String }
  pub fn play_station(cx: &mut Cx, list: &[Station], index: usize) -> Command;  // Load{kind: Radio, items: stations as Items, start: index}
  ```
  Behaviour (s11a, `radio` controls): L1/R1 and Left/Right change tab
  (search is the eighth tab, s11c); A plays/pauses the focused station;
  X favourites (F086, toast added/removed/full); Y reloads (forces the
  network); L2/R2 previous/next station (daemon Prev/Next over the loaded
  tab); B back; START pause; SELECT S10e. The side card shows the logo
  (F088, `RemoteArt`), "AO VIVO", the station and `stream_title`. While
  the daemon reports `reconnect` or the first `playing` has not come, the
  screen is S11b (spinner, "Tentativa n de 3", `radioBusy`: only START and
  SELECT act, F089). A failure toasts and stays on S11a with the cached
  list (F080). A station whose stream has a video track (the daemon's
  `Snapshot.video` is Some) reloads as `Kind::Stream` and opens S09f
  (KPlayer `radio.h:780`). S10e rows as s10e: Favoritar estação atual,
  Categoria (stepper over the 7 tabs), Atualizar estações, Apagar tela,
  Brilho, Protetor de tela (S10h, Task 17), Timer de sono, Termos de uso
  (S02 page 2), Configurações gerais (S10a). S21: a list whose lines are
  all http(s) URLs shows "N estações" and A loads it as `Kind::Radio`
  (plan 2 Task 14 ruling: the radio row).

- [ ] **Step 1: Write the failing tests:** `tabs_in_mockup_order_with_search_last`,
  `a_loads_tab_as_radio_from_focus` (Load kind Radio, start = focus),
  `x_toggles_favorite_and_toasts`, `y_refreshes_with_network`,
  `l2_r2_send_prev_next`, `busy_blocks_all_but_start_select` (reconnect
  Some: A, B, X ignored; START sends Toggle), `stream_title_shown_on_side_card`,
  `video_station_moves_to_s09f`, `failure_toasts_and_keeps_list`,
  `search_tab_filters_loaded_lists`, `s10e_rows_follow_the_mockup`,
  `s21_radio_list_counts_stations_and_plays_as_radio`,
  `notice_asked_before_first_radio`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test radio_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.** Fixture stations are the mock-up's names
  (logos drawn as the mock-up's lettered tiles: no remote fetch in
  captures).
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s11 s10e s21`. Expected: every pair matches (S21 now with its radio row).
- [ ] **Step 6: Console (no buttons).** On .14 and .16 drive the daemon
  socket: load the Brasil tab's first three stations as radio; RSS and
  CPU of the daemon for 5 min each; start time to `playing` (3 runs).
  Numbers into `medidas-plano3.md`.
- [ ] **Step 7: Commit** `0.15.6: player Radio Online (S11a-S11c, S10e; F016, F080, F085-F089)`.

---

### Task 9: IPTV data: M3U, built-in and public lists, groups, user sources, favourites

**Files:**
- Create: `crates/archr-player/src/iptv/{mod.rs,m3u.rs,sources.rs,user.rs,favorites.rs}`
- Create: `crates/archr-player/data/iptv/oficiais.m3u` (installed as `/usr/share/arch-player/iptv/oficiais.m3u`)
- Test: `crates/archr-player/tests/iptv_data.rs`, fixtures `tests/fixtures/iptv/{small.m3u,huge-line.m3u,adult-groups.m3u,playlists.txt}`

**Interfaces:**
- Consumes: `Net` (Task 3).
- Produces:
  ```rust
  pub struct Channel { pub name: String, pub url: String, pub logo: Option<String>, pub group: String,
                       pub tvg_id: Option<String>, pub source: Source, pub adult: bool }
  pub enum Source { Official, IptvOrg, User(String) }          // User(list label)
  pub const MAX_CHANNELS: usize = 20_000;  pub const MAX_LINE: usize = 8 * 1024;  pub const LIST_LIMIT: u64 = 16 * 1024 * 1024;
  pub fn parse_m3u(text: &[u8], source: Source) -> Vec<Channel>;   // tvg-id, tvg-logo, group-title, name; http(s) only (F093); header url-tvg kept
  pub fn header_epg_urls(text: &[u8]) -> Vec<String>;              // url-tvg / x-tvg-url
  pub fn is_adult_group(group: &str) -> bool;                       // "XXX", "Adult", "+18", "Adulto", case-folded
  pub fn iptv_org_urls(cc: &str, lang3: &str) -> [String; 2];       // countries/<cc>.m3u, languages/<lang3>.m3u (iptv-org.github.io/iptv)
  pub fn merge(lists: Vec<Vec<Channel>>) -> Vec<Channel>;           // dedupe by folded name + url host; Official wins
  pub struct Group { pub key: String, pub label: String, pub count: usize }
  pub fn groups(chs: &[Channel], favorites: &IptvFavorites) -> Vec<Group>;  // Favoritos first, then group-titles by size, then "Mundial", "Todos" (F092)
  // user.rs (F097)
  pub const USER_DIR: &str = "/storage/roms/iptv";
  pub struct UserList { pub label: String, pub origin: String, pub count: usize }   // s12f rows
  pub fn user_lists(dir: &Path, net: &Net) -> Vec<(UserList, Vec<Channel>)>;  // .m3u .m3u8 .txt + playlists.txt (label\turl, TTL 15 min)
  pub fn add_url(dir: &Path, label: &str, url: &str) -> Result<(), String>;  // appends to playlists.txt; http(s) only, <= 2048 chars
  // favorites.rs (F098)
  pub const MAX_FAVORITES: usize = 128;
  pub struct IptvFavorites { /* iptv-favorites.cfg, one URL per line */ }
  ```
  Built-in `oficiais.m3u` holds only broadcaster-published free streams
  tested on 08/12 (TV Câmara, TV Cultura, Rádio Câmara as radio, France 24
  EN/FR, DW, NASA TV), each line with a comment naming where the
  broadcaster publishes it; it is reviewed each release (teste.md row).
  Lists cached 1 h (F100), stale on error. Adult channels (`adult == true`)
  are dropped from every result unless the gate is open (Task 13 passes
  `Prefs.adult.unlocked`); with it open they appear only in the +18 tab.

- [ ] **Step 1: Write the failing tests:** `m3u_reads_attributes_and_name`,
  `m3u_drops_non_http_and_overlong_lines` (fixture `huge-line.m3u`: one
  9 KB line dropped, others kept), `m3u_caps_at_20000`,
  `m3u_non_utf8_names_lossy_not_panic`, `header_epg_urls_read`,
  `adult_groups_flagged` (fixture groups "XXX", "Adult", "+18",
  "Adult Contemporary Hits": the first three flagged, the fourth not; the
  match is on the whole folded group name), `merge_dedupes_official_wins`, `groups_order_favorites_first_then_size`,
  `user_dir_lists_files_and_playlists_txt`, `add_url_refuses_file_and_rtmp`,
  `favorites_cap_128_round_trip`, `builtin_list_has_only_reviewed_hosts`
  (every URL host in `oficiais.m3u` is in a const allowlist in the test;
  no IP-literal host).
- [ ] **Step 2: Run** `cargo test -p archr-player --test iptv_data`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Commit** `0.15.7: player IPTV lists, groups, user sources and favourites (F091-F093, F097, F098, F100)`.

---

### Task 10: Programme guide (XMLTV)

**Files:**
- Create: `crates/archr-player/src/iptv/epg.rs`
- Test: `crates/archr-player/tests/epg.rs`, fixtures `tests/fixtures/iptv/{guide.xml,guide.xml.gz,bomb.xml.gz,bad.xml}`

**Interfaces:**
- Consumes: `Net`, `Channel` (Task 9), `quick-xml` 0.37, `flate2`.
- Produces:
  ```rust
  pub const EPG_TTL: Duration = 3 * 3600 s;                // F094
  pub const EPG_DOWNLOAD: u64 = 32 * 1024 * 1024;          // F094
  pub const EPG_INFLATED: u64 = 128 * 1024 * 1024;         // gunzip stops here
  pub const EPG_WINDOW: Duration = 24 h;  pub const EPG_MAX_PROGRAMMES: usize = 50_000;
  pub struct Programme { pub start: SystemTime, pub stop: SystemTime, pub title: String }
  pub struct Guide { /* channel key → programmes sorted, only channels of the list */ }
  impl Guide {
      pub fn parse(reader: impl BufRead, wanted: &HashSet<String>, now: SystemTime) -> Result<Guide, String>; // streaming
      pub fn now_next(&self, ch: &Channel, at: SystemTime) -> (Option<&Programme>, Option<&Programme>);
      pub fn window(&self, ch: &Channel, from: SystemTime, to: SystemTime) -> &[Programme]; // s12c rows
  }
  pub fn key_for(ch: &Channel) -> Vec<String>;   // folded tvg-id, then folded name (KPlayer's matching order)
  pub fn sources(list_header_urls: &[String]) -> Vec<String>;   // the list's url-tvg first, then KPlayer's two BR files
  ```
  KPlayer's sources stay (epgshare01 BR1 and open-epg brazil1, URLs in
  paridade.md §2.4) after the list's own `url-tvg`. Times converted with
  the console's time zone. The guide is parsed on a worker, only the
  channels of the loaded lists and only `now - 2 h .. now + 24 h` are
  kept; requests for now/next of a focused channel are spaced ≥ 350 ms
  (KPlayer). The full grid (s12c) is an improvement over KPlayer's
  now/next.

- [ ] **Step 1: Write the failing tests:** `parses_fixture_now_next`
  (fixture at a fixed `now`: "Cartão Verde" 14:00-15:00, then "Roda
  Viva"), `matches_by_tvg_id_then_name`, `keeps_only_wanted_channels_and_window`,
  `gzip_read_streaming`, `gzip_bomb_stops_at_128_mb` (error, RSS of the
  test process grows < 64 MB: read `/proc/self/status` VmHWM before/after),
  `malformed_xml_gives_partial_guide_not_panic`, `programmes_capped_at_50000`,
  `timezone_offsets_applied` (`20261208140000 -0300` → 17:00 UTC).
- [ ] **Step 2: Run** `cargo test -p archr-player --test epg`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Commit** `0.15.8: player XMLTV programme guide, bounded and streaming (F094)`.

---

### Task 11: IPTV screens (S12a, S12b, S12c, S12f, S12g, S12k), live channel changes, Options › IPTV (S10d)

**Files:**
- Create: `crates/archr-player/src/screens/iptv.rs`
- Modify: `crates/archr-ui/src/keyboard.rs` (`Mode::Url`, the s12g rows), `crates/archr-player/src/screens/video.rs` (S09f channel logo, L1/R1 over the channel list), `src/screens/options.rs` (`Section::Iptv`, s10d rows except the two +18 rows, Task 13), `src/nav.rs` (`S12a`, `S12b`, `S12c`, `S12f`, `S12g`, `S12k`, `S10d`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/iptv_screens.rs`, `crates/archr-ui` keyboard test `url_layout_follows_the_player_mockup`

**Interfaces:**
- Consumes: Tasks 3, 9, 10; `gate(Notice::Iptv)` (Task 7); plan 2's video screens (S09f live mode).
- Produces:
  ```rust
  pub enum IptvTab { Channels, Movies, Series, Mine, Adult }   // s12 tabs; search is the sixth
  pub struct IptvScreen { tab: IptvTab, view: View /* Groups, Items(group), Guide, Search, Url */ }
  pub fn watch(cx: &mut Cx, chs: &[Channel], index: usize) -> Command;   // Load{kind: Stream, items, start}; S09f shows the logo
  // archr-ui keyboard.rs
  Mode::Url   // rows of s12g: https:// http:// .m3u8 .m3u .txt | / : . - _ 1-5 | q-p | a-l 6 | z-m 7 8 9 | Apagar Limpar Voltar Salvar
  ```
  s12a: groups with the side preview (four channel logos of the focused
  group); A opens the group (s12b); s12b: channels with now and next from
  the guide and the preview card (logo, progress of the current
  programme); Y in s12b refreshes lists and guide (forces the network);
  X favourites (F098, pinned at the top). Right on a channel of s12b
  opens the guide (s12c) at that channel (no mock-up key names it; the
  ledger records the choice); the guide uses the `epg` controls: Up/Down
  channel, Left/Right programme, A watches the channel, B back to s12b. s12f lists "Adicionar endereço" then the user
  lists; A on it opens s12g; START saves (Task 9 `add_url`). s12k (Task 1
  approval required) searches channels, items and episodes (F099, max 63
  chars). L1/R1 and Left/Right change the source tab (`iptv`). Live
  playback (S09f): L1/R1 previous/next channel of the opened group
  (F078); leaving the video returns to the screen it came from (F080 for
  failures). s10d rows as the mock-up: Pesquisar canais (→ s12k),
  Limpar pesquisa, Fonte (stepper over the tabs), Atualizar listas e guia,
  Adicionar lista M3U (→ s12g), Seção +18 and PIN da seção +18 (Task 13),
  Termos de uso, Configurações gerais.
- The launcher's own keyboards are untouched by `Mode::Url` (archr-ui
  change: covered by this task's version bump).

- [ ] **Step 1: Write the failing tests:** `tabs_in_mockup_order_search_last`,
  `group_opens_channels_with_now_next`, `a_watches_as_owned_stream_and_opens_s09f`,
  `l1r1_in_s09f_moves_channel`, `x_pins_favorite_at_top`,
  `y_refreshes_lists_and_guide`, `guide_moves_by_channel_and_programme`,
  `user_tab_first_row_adds_url`, `url_keyboard_saves_with_start`,
  `search_finds_channels_by_folded_name` (needs s12k approved; otherwise
  `#[ignore]` with the ledger line), `adult_channels_never_listed_while_locked`,
  `s10d_rows_follow_the_mockup`, `notice_asked_before_first_iptv`,
  keyboard: `url_layout_follows_the_player_mockup` (six rows, the key
  labels of s12g in order).
- [ ] **Step 2: Run** `cargo test -p archr-player --test iptv_screens && cargo test -p archr-ui keyboard`. Expected: FAIL.
- [ ] **Step 3: Implement.** Fixture channels are the mock-up's eight
  (lettered logos, fixed guide at 14:32).
- [ ] **Step 4: Run** `cargo test -p archr-player -p archr-ui`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s12a s12b s12c s12f s12g s12k s09f s10d`. Expected: every pair matches; S09f now shows the channel logo.
- [ ] **Step 6: Console (no buttons).** Through the socket on .14 and
  .16: each built-in TV channel 60 s as `stream` (start time, CPU, drops,
  RSS) beside the video baseline rows; guide parse time and peak RSS of
  the app while the guide loads (a real `url-tvg` and epgshare01 BR1).
  Numbers into `medidas-plano3.md`; a row worse than its baseline stops
  the task (ledger, tell Douglas).
- [ ] **Step 7: Commit** `0.15.9: player IPTV with guide (S12a-c, S12f, S12g, S12k, S10d; F017, F078, F092-F099)`.

---

### Task 12: Movies and Series from public-domain catalogues (S12d, S12e)

**Files:**
- Create: `crates/archr-player/src/iptv/vod.rs`, `crates/archr-player/src/screens/vod.rs`
- Create: `crates/archr-player/data/vod/dominio-publico.toml` (installed in `/usr/share/arch-player/vod/`)
- Modify: `src/nav.rs` (`S12d`, `S12e`), `src/screens/iptv.rs` (tabs 2 and 3), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/vod.rs`, fixtures `tests/fixtures/vod/{search.json,metadata-movie.json,metadata-serial.json}`

**Interfaces:**
- Consumes: `Net`, `RemoteArt` (posters), `watch`-like load as `Kind::Video` (VOD has a duration: plan 2's S09a, resume F077).
- Produces:
  ```rust
  pub struct Title { pub id: String, pub title: String, pub year: Option<u16>, pub genres: Vec<String>,
                     pub runtime: Option<u32>, pub poster: String, pub collection: String }
  pub struct Episode { pub title: String, pub n: u16, pub url: String, pub runtime: Option<u32> }
  pub enum Shelf { Highlights, Category(String), Genre(String), AZ(char) }       // F095
  pub fn search_url(collection: &str, page: u32) -> String;   // archive.org/advancedsearch.php, rows=50, sort downloads desc
  pub fn parse_search(json: &[u8]) -> Vec<Title>;
  pub fn best_file(metadata: &[u8], max_height: u32) -> Option<String>;  // h.264 MP4 derivative <= 720p (RK3326) / 1080p (RK3562)
  pub fn episodes(metadata: &[u8]) -> Vec<Episode>;           // a serial's items in order (F096)
  pub struct Catalog { /* dominio-publico.toml: collections for movies, curated series ids, categories */ }
  ```
  Sources: Internet Archive (`feature_films`, `silent_films`,
  `animationandcartoons` for Kids, `film_noir`, curated series ids such as
  Flash Gordon 1936) plus movie/series lists the user adds (M3U groups
  under "Minhas listas"). Posters `https://archive.org/services/img/<id>`.
  KPlayer's DUB-before-LEG order becomes: a title's file in the user's
  language first when the item has several (F096). Categories with no
  public-domain content (Animes, Doramas, Novelas) are shown only when a
  user list fills them. Catalogue TTL 1 h; posters through `RemoteArt`.

- [ ] **Step 1: Write the failing tests:** `search_url_exact` (collection
  `feature_films`, page 2 → the expected URL string with `rows=50` and
  `sort[]=downloads desc` encoded), `parse_search_fixture` (6 titles,
  Metropolis 1927 first), `best_file_picks_720p_h264_not_ogv`,
  `best_file_respects_max_height`, `serial_episodes_in_order` (13
  chapters), `empty_categories_hidden`, `user_vod_lists_fill_categories`,
  screens: `s12d_shelf_a_plays_as_video_with_resume`,
  `s12e_episode_list_marks_watched` (history ≥ 95 % → check mark, F077).
- [ ] **Step 2: Run** `cargo test -p archr-player --test vod`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s12d s12e`. Expected: 6 pairs match.
- [ ] **Step 6: Console (no buttons).** On .14 and .16 play Metropolis'
  chosen file 60 s through the socket (start, CPU, drops) beside the
  h264-480p/720p baseline rows; into `medidas-plano3.md`.
- [ ] **Step 7: Commit** `0.15.10: player public-domain movies and series (S12d, S12e; F095, F096)`.

---

### Task 13: The 18+ gate (S03c, S03d, S22, S22b, S12h) and its Options rows

**Files:**
- Create: `crates/archr-player/src/screens/pin.rs`, `crates/archr-player/src/screens/adult.rs`
- Modify: `src/prefs.rs` (`AdultPrefs`, `PinHash`), `src/screens/notices.rs` (S03c, S03d), `src/screens/options.rs` (s10d rows "Seção +18", "PIN da seção +18"), `src/iptv/mod.rs` (filter reads the gate), `src/nav.rs` (`S03c`, `S03d`, `S22`, `S22b`, `S12h`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/adult_gate.rs`

**Interfaces:**
- Consumes: `Prefs`, `Notice::Adult` (Task 7), `ui::ask`, `IptvScreen` tabs (Task 11), `is_adult_group` (Task 9).
- Produces:
  ```rust
  pub struct AdultPrefs { pub unlocked: bool, pub declared_18: bool, pub declared_at: Option<u64>,
                          pub pin: Option<PinHash>, pub pin_on_open: bool }
  pub struct PinHash { pub salt: [u8; 16], pub sha256: [u8; 32] }   // salt random per console (getrandom), replaces KPlayer's fixed-salt FNV
  pub enum Dir { Up, Down, Left, Right }
  pub const DEFAULT_PIN: [Dir; 4] = [Dir::Up, Dir::Up, Dir::Down, Dir::Down];   // KPlayer's, accepted only when no PIN is set (F103)
  pub fn hash_pin(pin: &[Dir; 4], salt: [u8; 16]) -> PinHash;
  pub fn check_pin(p: &AdultPrefs, entered: &[Dir; 4]) -> bool;
  pub fn adult_visible(cx: &Cx) -> bool;   // unlocked && declared_18 (and PIN passed this session when pin_on_open)
  ```
  Flow (F005, F102, F103): s12h (+18 tab locked, `iptvLocked`) → A →
  S03c consent (A Continuar, Y Termos page 5, B back) → S03d (toggle
  "Tenho 18 anos ou mais" must be on for Confirmar; "Pedir PIN ao abrir"
  toggle) → when the PIN toggle is on, S22b define then confirm (Task 1
  approval) → unlocked, saved. With `pin_on_open`, opening the +18 tab
  asks S22 once per app session (4 directions, auto-confirm on the
  fourth, X deletes, B cancels; three wrong entries close the tab for
  30 s). s10d "Seção +18": value Bloqueada/Liberada; A when unlocked
  locks again (no question), when locked starts the flow. "PIN da seção
  +18": toggle; on → define (S22b), off → asks the current PIN first.
  Locking hides adult channels, favourites and resume entries everywhere
  at once (they stay on disk, shown again only when unlocked).

- [ ] **Step 1: Write the failing tests:** `locked_by_default`,
  `confirm_needs_the_18_toggle` (A with toggle off does nothing; toast),
  `consent_then_declaration_unlocks_and_persists`, `pin_defined_twice_must_match`,
  `pin_hash_salted_per_console` (same PIN, two salts → two hashes),
  `default_pin_only_without_a_pin`, `three_wrong_pins_lock_30_s`,
  `pin_asked_once_per_session_when_on`, `locking_hides_adult_everywhere`
  (adult channel in favourites and resume: not in S12b, search, S06
  subtitle, S24b panel file, "Retomar mídia"), `no_adult_in_capture_fixtures`
  (every `Fixture::Mockups` list has `adult == false`).
- [ ] **Step 2: Run** `cargo test -p archr-player --test adult_gate`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s03c s03d s22 s12h` (and `s22b` once approved). Expected: every pair matches.
- [ ] **Step 6: Commit** `0.15.11: player 18+ gate with consent, age declaration and PIN (S03c, S03d, S22, S12h; F005, F029, F102, F103)`.

---

### Task 14: The +18 section's content (needs Task 1's s12i and s12j approved)

**Files:**
- Create: `crates/archr-player/src/iptv/adult.rs`
- Modify: `src/screens/adult.rs` (unlocked tab: provider picker, categories, items), `src/nav.rs` (`S12i`, `S12j`), `src/screens/mod.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/adult_content.rs`, fixtures `tests/fixtures/adult/{ph-categories.json,ph-search.json,xv-tags.html,xv-video.html}` (text only, no media; names replaced by neutral words)

**Interfaces:**
- Consumes: `adult_visible` (Task 13), `Net`, `Item.headers` (Task 2), S09a/S09f.
- Produces:
  ```rust
  pub enum Provider { PornHub, XVideos }                                   // F018
  pub const ALLOWED_HOSTS: [&str; 5] = ["pornhub.com", "phncdn.com", "xvideos.com", "xvideos-cdn.com", "xnxx-cdn.com"]; // F106
  pub fn allowed(url: &str) -> bool;   // https only, host or subdomain of ALLOWED_HOSTS, no IP literal, no private range
  pub struct AdultItem { pub title: String, pub page: String, pub thumb: Option<String>, pub runtime: Option<u32> }
  pub fn ph_categories(net: &Net) -> Result<Vec<(String, String)>, String>;   // webmasters API (F104)
  pub fn ph_search(net: &Net, query: &str, order: PhOrder) -> Result<Vec<AdultItem>, String>;
  pub fn xv_list(net: &Net, path: XvPath) -> Result<Vec<AdultItem>, String>;   // tags, best, new, search (F105)
  pub fn resolve(net: &Net, item: &AdultItem) -> Result<(String, Vec<Header>), String>;  // stream URL + Referer/User-Agent (F101)
  ```
  Same behaviour as KPlayer's `iptv_fetch.py` adult paths (search ≤ 80
  chars, page 1 only, quality picked for the console: ≤ 480p on RK3326,
  ≤ 720p on RK3562). Every URL passes `allowed`; nothing of this module is
  called unless `adult_visible(cx)`. Thumbnails are fetched only when the
  item is on screen; history of these items is kept apart and dropped when
  the section is locked.

- [ ] **Step 1: Write the failing tests:** `nothing_runs_while_locked`
  (a fake `Http` records zero calls after opening the tab locked),
  `allowed_rejects_http_ip_and_foreign_hosts`, `ph_parse_fixture`,
  `xv_parse_fixture`, `resolve_picks_quality_by_soc`,
  `headers_only_referer_and_user_agent`, `search_over_80_chars_cut`,
  `locking_drops_history`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test adult_content`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s12i s12j`. Expected: 6 pairs match.
- [ ] **Step 6: Commit** `0.15.12: player +18 section content behind the gate (S12i, S12j; F018, F101, F104-F106)`.

---

### Task 15: Options › Geral (S10a), the mini-player switch (S03e, S03f), screen fit and key sounds

**Files:**
- Modify: `crates/archr-player/src/screens/options.rs` (`Section::General`, s10a rows; "Configurações gerais" of S10b-S10e opens it), `src/screens/notices.rs` (S03e, S03f), `src/layout.rs` (`Display`), `src/app.rs` (viewport per `Display`; key sounds), `src/prefs.rs`, `src/nav.rs` (`S10a`, `S03e`, `S03f`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Modify: `crates/archr-osd/src/mini.rs`, `crates/archr-osd/src/main.rs` (read the switch on L3+R3)
- Test: `crates/archr-player/tests/options.rs` (new cases), `crates/archr-player/tests/display.rs`, `crates/archr-osd` unit tests

**Interfaces:**
- Consumes: plan 2 `Options`, `Tools` (brightness), `archr_ui::sounds` (the theme's navigation sounds), `Prefs`.
- Produces:
  ```rust
  pub enum Display { Auto, Fill, Classic43 }    // F153: Auto = per-resolution layout (today), Fill = 640x480 layout stretched to the screen, Classic43 = 640x480 layout in a centred 4:3 viewport
  pub fn viewport(d: Display, w: u32, h: u32) -> (Rect, Metrics);
  // archr-osd
  pub const SWITCH_FILE: &str = "/storage/.config/arch-player/preferences.json";   // key "mini_player", default true
  pub fn mini_enabled(path: &Path) -> bool;    // read on each L3+R3 (stat + small read), missing/garbled → true
  ```
  s10a rows in mock-up order: Brilho da tela (plan 2's stepper), Timer de
  sono, Ação do timer de sono, Adaptação de tela (Display, F153), Layout
  da tela inicial (F154), Mini-Player nos jogos (toggle → S03e to turn on,
  S03f to turn off; F006; no reboot: archr-osd reads the switch),
  Sons das teclas (F156: the theme's navigation sounds through
  `archr_ui::sounds`, never while media plays, default on), Idioma and Tema
  (value "Sistema"; A toasts `player.options.system_owned`: they change in
  Arch R's Settings), Clima e localização (S10f), Transferir via Wi-Fi,
  Diagnóstico do sistema, Backup e restauração (phase 6: toast
  `player.soon`), Rever comandos (S04, Task 18), Termos de uso (S02,
  Task 18), Sair (closes the app; music and radio keep playing).

- [ ] **Step 1: Write the failing tests:** `s10a_rows_follow_the_mockup`
  (16 rows, pt_BR labels equal to s10a), `general_reached_from_every_section`,
  `mini_switch_asks_s03e_then_saves`, `mini_switch_off_asks_s03f`,
  `display_classic43_centres_640x480_on_720x720` (viewport 720x540 at
  y=90), `display_fill_scales_640x480_to_1024x768`, `display_auto_is_today`,
  `key_sounds_silent_while_media_plays`, `sair_leaves_music_playing`,
  osd: `l3r3_does_nothing_when_switch_off`, `missing_switch_file_means_on`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test options --test display && cargo test -p archr-osd`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s10a s03e s03f`. Expected: every pair matches.
- [ ] **Step 6: Commit** `0.15.13: player Options › Geral, mini-player switch, screen fit, key sounds (S10a, S03e, S03f; F006, F153, F156)`.

---

### Task 16: Options › Atualização (S10g) and Sobre (S10i), credits page (S10j)

**Files:**
- Create: `crates/archr-player/src/screens/text_page.rs`
- Modify: `src/screens/options.rs` (`Section::Update`, `Section::About`), `src/nav.rs` (`S10g`, `S10i`, `S10j`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Modify: `crates/archr-launcher/src/main.rs` (open Settings › Updates when asked on return, see below), `Cargo.toml`
- Create: `crates/archr-player/data/CREDITS` (installed in `/usr/share/arch-player/`)
- Test: `crates/archr-player/tests/options.rs`, `crates/archr-launcher/tests/` (new case `open_updates_request_honoured_once`)

**Interfaces:**
- Consumes: plan 2 `Options`; launcher `settings.open_updates()`.
- Produces:
  ```rust
  pub struct TextPage { pages: Vec<(String, Vec<String>)>, page: usize, scroll: usize }   // S02 and S10j
  pub const OPEN_REQUEST: &str = "archr-launcher.open";   // in $XDG_RUNTIME_DIR, content "updates"; read and removed by the launcher when it gets the screen back
  ```
  s10g rows: Atualizações do sistema (writes the request, closes the app;
  the launcher opens Settings › Updates: F142 `replaced`, equivalent
  function), Versão instalada (the `archr-player` crate version), Pacote
  (`arch-player`). s10i rows: Arch Player version, Baseado no KPlayer
  (kaiaum01), Licença GPL-2.0, Créditos e licenças (→ S10j, Task 1
  approval; the text of `CREDITS`).

- [ ] **Step 1: Write the failing tests:** `s10g_rows_follow_the_mockup`,
  `updates_row_writes_request_and_exits`, `s10i_rows_follow_the_mockup`,
  `credits_page_scrolls_and_pages`, launcher:
  `open_updates_request_honoured_once` (file present → Updates opened,
  file removed; absent → nothing).
- [ ] **Step 2: Run** `cargo test -p archr-player --test options && cargo test -p archr-launcher open_updates`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s10g s10i s10j`. Expected: every pair matches.
- [ ] **Step 6: Commit** `0.15.14: player Options › Atualização and Sobre, credits (S10g, S10i, S10j; F142)`.

---

### Task 17: Screensaver (S10h, S17)

**Files:**
- Create: `crates/archr-player/src/screens/screensaver.rs`
- Modify: `src/screens/visualizer.rs` (shared stage and styles), `src/screens/options.rs` (`Section::Screensaver`; "Protetor de tela" rows of S10b, S10c, S10e open it), `src/app.rs` (idle timer: any key resets it, F166), `src/prefs.rs` (`SaverPrefs`), `src/nav.rs` (`S10h`, `S17`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/screensaver.rs`

**Interfaces:**
- Consumes: plan 2 `viz` (11 styles with Espectro, capture, synthetic spectrum F051), `lrc`, `weather::Now`, `Snapshot`.
- Produces:
  ```rust
  pub struct SaverPrefs { pub after: Option<Duration>, pub style: Option<usize>, pub clock: bool, pub lyrics: bool }
  pub const AFTER_CHOICES: [Option<u32>; 5] = [None, Some(30), Some(60), Some(120), Some(300)];   // F065; default Some(30)
  pub const AUTO_EVERY: Duration = Duration::from_secs(18);                                       // F062
  pub fn should_start(prefs: &SaverPrefs, idle: Duration, snap: Option<&Snapshot>) -> bool;      // audio or radio playing, not paused
  ```
  S17 per the mock-up: clock and long date top-left, weather badge
  top-right (only when a location is saved), the current lyric line in the
  middle (F064), strip with cover, title/artist or "Rádio Online • Ao
  vivo", eq bars and "n/11 · name" (F024, F063). Controls (S17 has no
  footer): L1/R1 change style and save, X lyrics on/off, Y clock/date/
  weather on/off, START pause, any other key leaves. Defaults: after 30 s,
  style Auto, clock on, lyrics on (KPlayer's). s10h rows: Tempo para
  ativar (stepper), Visualizador (Automático + the 11 names), Relógio,
  data e clima (toggle), Letras sobre o visualizador (toggle), Iniciar
  agora (opens S17: plan 2's S08e entry ruling, F066).

- [ ] **Step 1: Write the failing tests:** `starts_after_30_s_idle_with_music`,
  `never_starts_when_paused_or_video`, `starts_with_radio`, `any_key_resets_idle`,
  `auto_changes_style_every_18_s`, `l1r1_cycles_and_saves`, `x_and_y_toggle_overlays`,
  `other_key_leaves_to_previous_screen`, `s10h_rows_follow_the_mockup`,
  `iniciar_agora_opens_s17`, `weather_badge_hidden_without_location`.
- [ ] **Step 2: Run** `cargo test -p archr-player --test screensaver`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s10h s17`. Expected: every pair matches.
- [ ] **Step 6: Console (no buttons).** ms/frame p50/p95 of S17 on .14 and
  .16 for each style (`ARCH_PLAYER_FRAMES=1 archr-player --screen s17`
  with music loaded through the socket; style changed through the prefs
  file between runs): plan 2's open measurement (Task 12 step 5) closes
  here. Into `medidas-plano3.md`.
- [ ] **Step 7: Commit** `0.15.15: player screensaver (S10h, S17; F024, F063-F066, F166)`.

---

### Task 18: First run: splash, welcome, terms, controls, what's new (S00, S01, S02, S04, S05)

**Files:**
- Create: `crates/archr-player/src/screens/onboarding.rs`
- Create: `crates/archr-player/data/novidades.toml` (installed in `/usr/share/arch-player/`)
- Modify: `src/app.rs` (start sequence), `src/prefs.rs`, `src/screens/text_page.rs` (S02's five pages), `src/nav.rs` (`S00`, `S01`, `S02`, `S04`, `S05`), `src/screens/mod.rs`, `src/fixture.rs`, `locales/*.toml`
- Test: `crates/archr-player/tests/onboarding.rs`

**Interfaces:**
- Consumes: `Prefs`, `TextPage` (Task 16), the library index load, `radio::fetch_tab` and `iptv` list warm-ups (cache only, never waiting for the network).
- Produces:
  ```rust
  pub enum Step { Splash, Welcome, Tutorial, WhatsNew, Home }
  pub fn first_screens(p: &Prefs, version: &str, open_file: bool) -> Vec<ScreenId>;  // the sequence below
  pub const SPLASH_CAP: Duration = Duration::from_secs(3);    // splash never longer; warm-ups go on in the background
  pub struct WhatsNew { pub version: String, pub date: String, pub items: Vec<(String /*icon*/, String /*catalog key*/)> }
  ```
  Sequence: `--open FILE` → straight to the player (no splash). Otherwise
  S00 (no minimum time: it stays while the index loads and the warm-ups
  run, at most 3 s; chips Biblioteca, Rádio, IPTV, Placar light as each
  warm-up ends, Placar with the last until scores exist in phase 6; stage
  texts as KPlayer's, F001) → S01 when `!onboarding_done` (F002: Idioma
  and Tema rows show the system's values, A on them toasts
  `player.options.system_owned`, no picker; A Começar marks it done;
  Y opens S02) → S04 when `!tutorial_done` (nine rows of the mock-up incl.
  L3+R3; any of A/B/X/Y continues; from S10a "Rever comandos" it returns to
  Options; F007) → S05 when `seen_version != version` (rows from
  `novidades.toml` for this version, Up/Down scroll, A/B close and save;
  F008, F162) → S06a. S02: five pages (Sobre o aplicativo; Transparência:
  IPTV e Rádio; Seus arquivos e preferências; Licenças e avisos; Seção +18
  (opcional)), Left/Right page (cyclic), B/Y back to where it came from
  (F003); opened from S01, S03a/b (page 2), S03c (page 5), S10a, S10d,
  S10e.

- [ ] **Step 1: Write the failing tests:** `first_run_goes_splash_welcome_tutorial_whatsnew_home`,
  `second_run_goes_splash_home`, `new_version_shows_whatsnew_once`,
  `open_file_skips_everything`, `splash_never_longer_than_3_s` (warm-up
  fake sleeping 10 s → home at 3 s, warm-up still running),
  `splash_chips_light_as_warmups_end`, `welcome_has_no_language_or_theme_picker`
  (A on Idioma → toast, settings unchanged), `terms_five_pages_cyclic`,
  `terms_returns_to_caller`, `tutorial_from_options_returns_to_options`,
  `power_cut_during_welcome_asks_again` (prefs not saved before Começar).
- [ ] **Step 2: Run** `cargo test -p archr-player --test onboarding`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s00 s01 s02 s04 s05`. Expected: every pair matches (S01 shows "Sistema" values where the mock-up shows names: the ledger notes it).
- [ ] **Step 6: Console (no buttons).** On .14 and .16: app start to the
  first interactive frame (home), cold and warm, 5 runs each, beside plan
  2's "app window" numbers (460-827 ms on .14, 370-540 on .16). More than
  1 s slower is a stop (ledger, tell Douglas).
- [ ] **Step 7: Commit** `0.15.16: player first run (S00, S01, S02, S04, S05; F001-F003, F007, F008, F161, F162)`.

---

### Task 19: Mini-player Radio panel (S24b)

**Files:**
- Create: `crates/archr-osd/src/radio_panel.rs`
- Modify: `crates/archr-osd/src/mini.rs` (register the Radio provider; header tabs Player/Rádio), `crates/archr-osd/src/main.rs`
- Modify: `crates/archr-player/src/radio/mod.rs` (writes the panel file)
- Test: `crates/archr-osd` unit tests in `radio_panel.rs`, `crates/archr-player/tests/radio_data.rs` (panel file cases)

**Interfaces:**
- Consumes: `Mini`, `PanelProvider`, `MiniRow::RadioMenu` (plan 2 Task 16); `Station`, `RadioFavorites` (Task 4).
- Produces:
  ```rust
  // archr-player radio/mod.rs
  pub const PANEL_FILE: &str = "radio-panel.json";   // in /storage/.config/arch-player/
  pub const PANEL_MAX: usize = 64;                    // KPlayer's 64 stations
  pub fn write_panel(dir: &Path, all: &[Station], favorites: &RadioFavorites, mine: &[Station], brasil: &[Station]) -> io::Result<()>;
  // archr-osd radio_panel.rs
  pub enum RadioFilter { All, Favorites, Mine, Brasil }    // F137, s24b chips
  pub struct RadioPanel { filter: RadioFilter, row: usize, stations: Vec<PanelStation> }
  impl RadioPanel { pub fn load(path: &Path) -> Option<Self>; pub fn input(&mut self, k: PadKey) -> MiniAction; }
  ```
  The panel appears (row "Rádio" in S24a and the Rádio tab) only when the
  file exists and holds stations; adult items never reach it. Left/Right
  change filter, A plays (`Load{kind: Radio}` of the filtered list from
  that station), L2/R2 previous/next station, B back to the Player panel.
  Logos: lettered tiles as the mock-up (no network from archr-osd).

- [ ] **Step 1: Write the failing tests:** osd: `radio_row_hidden_without_file`,
  `filters_cycle_in_mockup_order`, `a_loads_filtered_list_from_station`,
  `l2r2_change_station`, `b_returns_to_player_panel`, `garbled_file_hides_panel`;
  player: `panel_file_caps_at_64_and_has_no_adult`.
- [ ] **Step 2: Run** `cargo test -p archr-osd && cargo test -p archr-player --test radio_data`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** the card with `s24a` (now with the Rádio row and tab) and `s24b` at the three sizes (`ARCHR_OSD_CAPTURE_DIR`, plan 2's method).
- [ ] **Step 6: Commit** `0.15.17: osd mini-player Radio panel (S24b; F137)`.

---

### Task 20: Packaging, console measures, parity, owner's checklist

**Files:**
- Modify (distribution, worktree `/home/douglas/archr-build/ap-pkg`, branch `feat/arch-player-pkg`): `projects/ArchR/packages/multimedia/arch-player/package.mk` (install `data/iptv/oficiais.m3u`, `data/vod/dominio-publico.toml`, `data/novidades.toml`, `data/CREDITS` under `/usr/share/arch-player/`; create nothing in `/storage` at install)
- Create: `docs/arch-player/medidas-plano3.md`, `tools/arch-player/test_parity_plan3.sh`
- Modify: `docs/arch-player/paridade.md`, `docs/arch-player/teste.md`, `docs/arch-player/raw/ledger-plan3.md`, `tools/arch-player/bench-player.sh` (radio and IPTV cases)

**Interfaces:**
- Consumes: everything above; `bench-player.sh`, `app-rss-console.sh`, `screens-console.sh` (plan 2).
- Produces: packages `arch-player-*.pkg.tar.zst` for RK3326 and RK3562
  from the current `feat/arch-player` head (pin in the ap-pkg worktree);
  `test_parity_plan3.sh` checks these rows: F001-F009, F016, F017, F018,
  F024, F029, F063-F066, F080-F106 (F090 included), F113 (subset), F114,
  F115, F116, F137, F153, F154, F156, F159, F161, F162, F166, S00-S06,
  S10, S11, S12, S17, S22 — each `done` with a console in the evidence or
  `doing` with its reason in `raw/ledger-plan3.md`; F157 and F158 become
  `replaced` (spec: the system's languages); no other row changes.

- [ ] **Step 1: Write the failing check** `test_parity_plan3.sh` (same
  structure as `test_parity_plan2.sh`, BASE = this plan's first commit).
- [ ] **Step 2: Run it.** Expected: FAIL (rows `todo`).
- [ ] **Step 3: Build** both packages under `systemd-run --user --scope -p
  MemoryMax=8G` with the package's features (`--features mpv` for the
  daemon). Expected: two `.pkg.tar.zst`.
- [ ] **Step 4: Install on .14 and .16** (`pacman -U`, backup of the
  previous package in `/storage/ap/`, rollback written in teste.md; the
  player's `archr-osd` beside it as plan 2 did).
- [ ] **Step 5: Measure (no buttons)** with `bench-player.sh` and the
  plan 2 scripts: plan 2's rows again (music start, video start, CPU, RSS,
  ms/frame of S07a/S08a/S08e/S09a/S10c) to prove nothing got slower;
  radio start to `playing`, radio CPU/RSS, IPTV channels (Task 11), VOD
  (Task 12), guide load, app start (Task 18); RSS of daemon, app and
  `archr-osd` every minute for 20 min with radio playing and the IPTV
  guide open, then 20 min with the app closed and radio on. All into
  `medidas-plano3.md` beside the references. A row worse than its
  reference is a stop: ledger, tell Douglas.
- [ ] **Step 6: Append the owner's checklist** to `teste.md` (new section
  "Plano 3", rows numbered from 22): first run (S00-S05 order, terms
  pages); home cards and L1/R1 back to the player; radio notice, tabs,
  play/pause, favourites, search, L2/R2, reconnect after pulling Wi-Fi for
  20 s, radio through a game and after closing the app; S24b panel over a
  game; IPTV notice, groups, channels with now/next, guide, watch, L1/R1
  channel, leave stops; movies and series (resume, check marks); my lists
  (add URL by keyboard); 18+ flow (consent, declaration, PIN define,
  wrong PIN x3, lock again hides everything); +18 content (only after the
  gate); Options sections a-j (each row acts as described); screen fit
  (three modes on .16); key sounds; mini-player switch off then L3+R3
  does nothing; screensaver (idle 30 s, styles, X/Y, any key leaves);
  review of `oficiais.m3u` (each channel still official and live).
- [ ] **Step 7: Console evidence.** Rows seen working by the person →
  `done` with "2026-MM-DD .14/.16: ..."; others stay `doing` with a
  ledger reason. Run `bash tools/arch-player/test_parity_plan3.sh && python3 tools/arch-player/check_parity.py docs/arch-player/paridade.md`. Expected: both exit 0.
- [ ] **Step 8: Compare board with Douglas:** every screen of this plan
  (captures and console photos beside the mock-ups), published as an
  artifact, link by Telegram after it is live.
- [ ] **Step 9: Commit** (two repositories):
  ```bash
  git -C /media/disco-local/ArchR/archr-launcher add docs/arch-player tools/arch-player
  git -C /media/disco-local/ArchR/archr-launcher commit -m "docs(player): plan 3 measures, parity and owner's checklist"
  git -C /home/douglas/archr-build/ap-pkg add projects/ArchR/packages/multimedia/arch-player
  git -C /home/douglas/archr-build/ap-pkg commit -m "arch-player: plan 3 data files (test only)"
  ```
  Nothing to repo-stable without Douglas.
- [ ] **Step 10: Graph and vault.** `graphify update /media/disco-local/ArchR`
  and `graphify export obsidian --graph graphify-out/graph.json --dir archr-vault`.

---

## Left for later plans

- Plan 4: Spotify through Soloist (s30a-s35).
- Phase 6: news (S13), scores (S14), the weather app (S15) on Task 5's
  module, files/PDF/editor (S16), smart home (S18, S24c), Wi-Fi transfer
  (S19), diagnostics/backup (S20), the home cards and S10a rows that toast
  `player.soon` until then, F135 (ports handoff), F141.
- Phase 7: `music`/`mplayer` systems switched, gmu out, docs, site,
  changelog, update.

## Rulings made while writing this plan (for Douglas to check)

- Radio is a new `radio` kind with no owner, so it outlives the app and
  plays over games as the spec's audio policy says; IPTV stays `stream`,
  owned, stopping with the app (Task 2).
- A home screen (S06) is built in this plan: Radio and IPTV need a way
  in, the notices are drawn over it, and plan 2 opened on the library.
  Cards for phase-6 features draw and toast "em breve" (Task 6).
- Enough weather for the home card, the greeting, S10f and the S17 badge
  (location by IP or saved city, current conditions and four hours) comes
  in this plan; the weather app is still phase 6 (Task 5).
- Transparency notices are asked once per notice text version, not every
  run as KPlayer did (Task 7).
- The PIN keeps KPlayer's 4 directions and default Up Up Down Down, with a
  per-console random salt and SHA-256 instead of a fixed-salt FNV (Task 13).
- The +18 content (PornHub API, XVideos pages) is implemented only after
  Douglas approves its two mock-ups; until then the tab ends at the gate
  (Tasks 1, 14).
- "Mini-Player nos jogos" is on by default and needs no reboot: archr-osd
  reads the switch at each L3+R3 (Task 15).
- Adaptação de tela: Auto is today's per-resolution layout; Preencher and
  Clássico 4:3 draw the 640x480 layout stretched or centred (Task 15).
- Key sounds are the theme's navigation sounds, not KPlayer's five
  synthesised clicks (themes replace looks and sounds) (Task 15).
- "Atualizações do sistema" closes the app and asks the launcher to open
  its Updates page through a request file (Task 16).
- The splash has no minimum time and a 3 s cap; `--open FILE` skips it
  (Task 18).
- User station files live in `/storage/roms/radios/`, user IPTV lists in
  `/storage/roms/iptv/` (s12f's path).
- The radio search and the IPTV search use s07i's keyboard; the IPTV URL
  keyboard is a new `archr-ui` layout (`Mode::Url`) drawn as s12g.
- Movies and series come from Internet Archive collections listed in a
  shipped TOML; categories without public-domain titles show only when a
  user list fills them (Task 12).
- The guide (s12c) opens with Right on a channel of s12b: no mock-up or
  controls table names its key (Task 11).
- The guide keeps KPlayer's two Brazilian XMLTV files after the list's own
  `url-tvg`, keeps only the listed channels and a 26 h window (Task 10).
