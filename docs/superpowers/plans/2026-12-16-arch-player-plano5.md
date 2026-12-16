# Archer Player, plan 5 (phase 6): news, scores, weather, smart home, files, Wi-Fi transfer, diagnostics

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The four home cards and the Options rows that still say "Em breve"
open real screens: Notícias (S13a, S13b), Placar (S14a-S14c), the whole
Clima (S15a-S15c), Casa Smart (S18a-S18d and the mini-player's Casa panel
S24c), Arquivos as a file manager (S16a, S16b, S16d, S16f-S16k), Wi-Fi
Transfer (S19) and Diagnóstico e backup (S20), drawn as the approved
mock-ups at 640x480, 720x720 and 1024x768, fed only by legitimate sources.

**Architecture:** Same Architecture B as plans 2-4. Network features live
in the app behind plan 3's `net.rs` (`Net`, `Jobs`, bounded disk cache,
stale-on-error) plus one new keyed HTTP client (`archr_scraper::keyed`,
grown from plan 4's `webapi::CurlApi`) for services that need a key in a
header. Service keys are the user's own, entered through plan 4's LAN page
(QR + PIN) or the on-screen keyboard, kept 0600 under
`/storage/.config/arch-player/`. Tuya traffic goes through `archr-playerd`
only (one owner of the rotating tokens; the mini-player's Casa panel in
`archr-osd` asks the daemon). File operations run on a job thread with
progress and cancel; archives use the system `7z` (p7zip, packaged).
Diagnostics read sysfs/procfs through readers moved from the launcher into
`archr-ui`.

**Tech Stack:** Rust 2021 (workspace `archr-launcher`), sdl2 0.38 via
`archr-ui`, `quick-xml` 0.37 (RSS 2.0, RSS 1.0/RDF, Atom), `serde_json`,
`zip` 2 (deflate only: compress and backup), `hmac` 0.12 + `sha2` 0.10
(Tuya signing), `archr_scraper::http` and the new `archr_scraper::keyed`
(system `curl`), system `7z` (p7zip), `qrcodegen` through `archr-ui`,
tiny-skia (`archr-osd`), libpulse (server name only), bash.

**Spec:** `docs/superpowers/specs/2026-12-08-arch-player-design.md`
(phase 6, "Feature mapping", constraints) as amended by the owner's
decisions of 2026-12-16 below. Also binding: plan 3's and plan 4's
Global Constraints and ledger rulings (`docs/arch-player/raw/ledger-plan3.md`,
`ledger-plan4.md`), `docs/arch-player/paridade.md` (rows F019-F027,
F107-F134, F138, F143-F145, S13-S20; KPlayer feature text in its
sections S13-S20 and 2.6-2.15), the mock-ups `docs/arch-player/maquetes/`
(`screens/online.js` for S13-S15, `screens/tools.js` for S16-S20 and S24c,
`controls.js` for every footer), KPlayer's source
(https://github.com/kaiaum01/KPlayer, read-only, GPL-2.0, credit kaiaum01)
as the behavioural reference. `api.md` documents every protocol change.

## Owner's decisions (Douglas, 2026-12-16) — binding, they override the tasks below

1. Phase 6 scope: Notícias, Placar, Clima completo, Casa Smart/Tuya,
   Arquivos (file manager only), Wi-Fi Transfer, Diagnóstico.
2. **Out:** the PDF reader and the text editor (mock-ups s16c, s16e, s16l,
   s16m, s16n). The file manager offers no "Abrir PDF", "Abrir no
   PdfCraft", "Abrir no editor" or "Editar texto" action. Parity rows
   F130, F131 and the editor/PDF parts of F022, F023, F133 are written
   `replaced` with "removed by owner 2026-12-16".
3. Sources must be official, public or free APIs; no pirate URL; whatever
   KPlayer used that is unlicensed is replaced by a legitimate source.
   Weather keeps Open-Meteo (already in `weather.rs`).
4. Mock-ups are contracts: each screen task ends with a capture compared
   with its mock-up at the three sizes.

## Calls made for this plan (Claude's; Task 1 asks Douglas to confirm)

- **News:** KPlayer read NewsData.io (user's key) and, without a key, five
  Globo RSS feeds (G1/GE: free to read, but Globo's terms do not license
  reuse in an app). Replacement: public RSS of public broadcasters/agencies,
  credited on every item: **Agência Brasil (EBC)** for pt_BR (its texts are
  published under a Creative Commons attribution licence; feeds checked
  2026-12-16: `rss/ultimasnoticias`, `internacional`, `justica`,
  `cultura`, `esportes` answer 200) and **DW (Deutsche Welle)** for the
  other five languages (`rss.dw.com/rdf/rss-{en,sp,br,ru,de,chi}-all`
  answer 200; DW offers its feeds for personal use with attribution).
  NewsData.io stays as KPlayer had it: optional, the user's own key (F107).
- **Scores:** KPlayer used ESPN's undocumented internal API (grey). No
  key-less legitimate API gives KPlayer's parity (10 leagues, live, stats,
  events, lineups): football-data.org's free tier has delayed scores and no
  lineups/stats; TheSportsDB's free key returns 3 events a day and no
  live. Replacement: **API-Football (api-sports.io, v3)** with the user's
  own free key (100 requests/day, every endpoint): one request lists the
  day for all ten leagues, one opens a match. Whether the free plan serves
  the current season is checked in Task 5 step 1 with a free key; if not,
  football-data.org's free key is the fallback and Douglas decides.
- **Smart home:** KPlayer impersonated Home Assistant's Tuya sharing
  client id (grey). Replacement: **Tuya's documented OpenAPI** with the
  user's own Tuya IoT project (Access ID, Access Secret, data centre),
  the Smart Life account linked to that project by the user. This changes
  S18c/S18d (no "user code" QR flow): Task 1 redraws them for approval;
  Tasks 15-17 wait for it.
- Wi-Fi Transfer binds the LAN address only (plan 4's `lan_ip`), never
  `0.0.0.0`, and receives files only.

## Global Constraints

- No KPlayer feature may be removed except by the spec's `replaced` rows
  and decision 2 above. No pirate URLs anywhere (code, tests, fixtures,
  docs). Allowed network hosts in this plan, exact:
  `agenciabrasil.ebc.com.br`, `rss.dw.com`, `newsdata.io`,
  `v3.football.api-sports.io`, `media.api-sports.io` (logos),
  `api.open-meteo.com`, `geocoding-api.open-meteo.com`, `ipwho.is`,
  `ip-api.com` (plan 3), `openapi.tuyaus.com`, `openapi-ueaz.tuyaus.com`,
  `openapi.tuyaeu.com`, `openapi-weaz.tuyaeu.com`, `openapi.tuyacn.com`,
  `openapi.tuyain.com`; article/thumbnail/video URLs come from the feeds
  and pass `net::public_url` (Task 3).
- Secrets (NewsData key, API-Football key, Tuya Access Secret and tokens,
  archive passwords, the Wi-Fi Transfer PIN): only in
  `/storage/.config/arch-player/keys.json` and `tuya.json` (mode 0600,
  directory 0700, written to a temp file then renamed) or in memory.
  Never in argv, URLs, logs, journald, panic texts, `{:?}`, captures,
  test fixtures, backups, the Diagnóstico screen or `archr-report`
  (which must keep not reading `/storage/.config/arch-player/`). Keys and
  tokens travel to curl through its config on stdin (plan 4's rule).
- Wi-Fi Transfer: listens only while S19 is open, on the LAN address of
  the default route, first free port of 8080-8089; every request but
  `GET /` needs the 6-digit PIN shown on screen (header `X-Pin`); writes
  only into the six category folders; never lists, reads or deletes any
  file. Five wrong PINs draw a new PIN; each wrong PIN costs 1 s.
- Diagnóstico shows only what the system reports now; an unreadable value
  is "—", never a guess or a fixture number outside captures.
- Visual first: approved mock-up = contract at 640x480, 720x720 and
  1024x768 (`tools/arch-player/compare.sh <prefix>`, `Fixture::Mockups`,
  `fixture::pose`). Never slower: app start, home frame time and plan 2-4
  rows are measured before and after on .14 and .16, interleaved, in
  Task 18; nothing on the home fetches news, scores or Tuya at start.
- Every cache has a `const` bound (entries and bytes) next to it. App,
  daemon and `archr-osd` RSS watched ≥ 20 min on .14 and .16 before
  anything is published (Task 18).
- Languages are the system's (en, es, pt_BR, ru, de, zh_CN); strings
  under `player.` in all six `locales/*.toml`; zh_CN only with glyphs in
  `fonts/cjk/ArchR-UI-SC.otf` or a subset rebuilt with
  `tools/subset-cjk.py` in the same task.
- Controller only; A confirms, B goes back; footers from `controls.js`;
  L2/R2 through `Screen::trigger`. The commands screen S04 lists every
  binding (plan 3 decision 8): a screen that gains or loses a binding
  updates S04 in its task.
- SemVer: Task 1 sets the workspace version `0.17.0` (from `0.16.20`);
  every later task that changes code bumps the patch. A bump changes
  `[workspace.package] version` in `Cargo.toml`, the `archr-*` crate
  entries of `Cargo.lock`, and the "hoje X.Y.Z" line of `docs/modulos.md`.
- `rustfmt --edition 2021 <touched files>` only; never `cargo fmt` on the
  workspace or with `-p`.
- Every cargo command runs as
  `flock -o /tmp/archr-build.lock systemd-run --user --scope -q -p MemoryMax=20G cargo ...`
  (written `$C cargo ...` below); `compare.sh` under
  `flock -o /tmp/archr-build.lock`. Tests run on the PC.
- graphify before exploring
  (`/media/disco-local/ArchR/.tools/graphify/bin/graphify query "<q>" --graph /media/disco-local/ArchR/graphify-out/graph.json`;
  cross-repo links may be false: confirm in code); after merging,
  `graphify update` and `graphify export obsidian`.
- Consoles only in Task 18: .14 (R36S, 640x480) and .16 (RG43V, 1024x768)
  over SSH; mute first (`wpctl set-mute @DEFAULT_AUDIO_SINK@ 1`), backup
  and written rollback, never inject button presses; what needs hands or a
  phone goes to `docs/arch-player/teste.md`.
- Player data in `/storage/.config/arch-player/`; user-visible folders
  under `/storage/roms/`. Commits: no AI attribution, no Co-Authored-By.
  Nothing to repo-stable without Douglas.

## Review Focus

- **Hostile or odd remote data**: a captive portal answering HTML to a
  feed or to API-Football, a 20 MB feed, RSS 1.0/RDF vs RSS 2.0 vs Atom,
  CDATA with `<script>`, entities, a date in RFC 822 with a named zone, a
  thumbnail URL to `http://192.168.0.1/` or `file:`, a Tuya answer with
  500 devices. Expected: limits hold, private/loopback/link-local and
  non-http(s) URLs are dropped, text is plain, nothing panics, the screen
  says what failed. Tests in Tasks 3, 5 and 15.
- **The file manager on dangerous targets**: moving a folder into its own
  child, copying a file onto itself, a symlink loop, `/storage` full
  mid-copy, a cancel mid-move across filesystems, a name with `/` or
  `..`, a FAT/exFAT card refusing `:`. Expected: no data loss (a move
  deletes the source only after the whole copy succeeded), partial
  targets removed, protected paths refused with a message. Tests in
  Task 9.
- **Wi-Fi Transfer abuse**: a LAN neighbour with no PIN, PIN guessing,
  `filename=../../etc/passwd`, `Content-Length` of 4 GB, a client that
  sends one byte a minute, `/storage` filling up, two uploads of the same
  name, the app killed while a file is half received. Expected: refused,
  bounded, `.part` removed, names never escape their folder, the port
  closes with the screen or the process. Tests in Task 13.
- **Secrets leaking**: keys in `ps`, logs, panic messages, `{:?}`,
  captures, backups, the error report; an archive password in `7z`'s
  argv. Expected: none of them ever holds a secret. Tests in Tasks 2, 9,
  13, 14 and 15.
- **Quota and session expiry**: API-Football's 100/day used up (HTTP 200
  with `errors.requests`), 429, a Tuya token expired or refreshed by the
  daemon while the app sends a command, the Tuya trial project expired,
  Wi-Fi gone while a screen waits. Expected: cached data with a "usando
  cache" toast, a clear message for quota/expiry, no retry loop, one
  refresh at a time. Tests in Tasks 5 and 15.

---

## File structure

- `crates/archr-scraper/src/keyed.rs` (new): `Secret`, `KeyedHttp`,
  `CurlKeyed` (headers in, status + headers + body out, exact host list,
  secrets on stdin). `crates/archr-player/src/spotify/webapi.rs` uses it.
- `crates/archr-player/src/keys.rs` (new): `keys.json` (NewsData,
  API-Football).
- `crates/archr-player/src/lan.rs` (new): `lan_ip`, `listen`, `draw_pin`,
  `same`, `spaced` moved out of `spotify/pair.rs` (shared with transfer).
- `crates/archr-player/src/news/` (new): `mod.rs`, `feeds.rs`,
  `newsdata.rs`.
- `crates/archr-player/src/scores/` (new): `mod.rs`, `apifootball.rs`.
- `crates/archr-player/src/weather.rs`: full forecast and city search.
- `crates/archr-ui/src/sysinfo.rs` (new): readers moved from
  `crates/archr-launcher/src/settings/info.rs` (launcher calls them).
- `crates/archr-player/src/files/` (new): `mod.rs` (listing, kinds,
  protection, shortcuts), `ops.rs` (jobs), `archive.rs` (`7z`), `run.rs`
  (script handoff).
- `crates/archr-player/src/transfer.rs` (new), `diag.rs` (new),
  `backup.rs` (new).
- `crates/archr-playerd/src/tuya/` (new): `mod.rs`, `sign.rs`, `api.rs`;
  `crates/archr-player-proto/src/lib.rs`: Tuya commands and rows.
- `crates/archr-player/src/screens/`: `keys.rs` (S10l, S10m), `news.rs`
  (S13), `scores.rs` (S14), `weather.rs` (S15), `files.rs` (S16a, S16f-j),
  `archive.rs` (S16b), `medialist.rs` (S16d), `run.rs` (S16k),
  `transfer.rs` (S19), `diag.rs` (S20), `smart.rs` (S18).
- `crates/archr-osd/src/tuya_panel.rs` (new), `mini.rs` (panel, mini-off
  flag).
- Packaging (worktree `/home/douglas/archr-build/ap-pkg`, branch
  `feat/arch-player-pkg`): `package.mk` (depends on `p7zip`),
  `scripts/start_archplayer.sh` (exit 43 handoff).
- Docs: `api.md`, `paridade.md`, `teste.md`, `docs/arch-player/medidas-plano5.md`
  (new), `raw/ledger-plan5.md` (new), `tools/arch-player/test_parity_plan5.sh` (new).

---

### Task 1: Version 0.17.0, mock-up changes, out-of-scope rows, the owner's gate

**Files:**
- Modify: `docs/arch-player/maquetes/screens/tools.js`, `screens/online.js`, `controls.js`, `index.html`, `check.txt`, `png/*`
- Modify: `docs/arch-player/paridade.md`, `crates/archr-player/src/screens/onboarding.rs` (S04 pages), `crates/archr-player/tests/onboarding.rs`, `locales/*.toml`
- Modify: `Cargo.toml` (`0.17.0`), `Cargo.lock`, `docs/modulos.md`
- Create: `docs/arch-player/raw/ledger-plan5.md`

**Interfaces:**
- Produces mock-up ids (no screen is coded without an approved one):
  - `s16f-acoes` redrawn: items Copiar, Mover, Colar, Compactar em .zip,
    Renomear, Criar pasta, Atalhos de pastas, Mostrar ocultos, Apagar
    (no Abrir PDF / Abrir no PdfCraft), Copiar focused.
  - `s16k-executar` redrawn: Executar com Mini-Player, Executar sem
    Mini-Player, Cancelar.
  - s16c, s16e, s16l, s16m, s16n removed from `module.exports` and
    `png/`; `controls.js` loses `editor` and `pdf`.
  - `s10l-opcoes-contas` (Options › Contas e chaves: rows "Notícias
    (NewsData, opcional)", "Placar (API-Football)", "Casa Smart (Tuya)",
    each with Configurada/Não configurada; `options` controls).
  - `s10m-chave` (a service key by the phone: s31b's look, QR + address +
    PIN, "ou digite" with A opening the keyboard; `keyPage` controls =
    s31b's).
  - `s14d-placar-sem-chave` (S14a's tabs and chips, empty state "O Placar
    usa uma chave gratuita da API-Football", button "Configurar chave").
  - `s18c-codigo` → `s18c-vincular` (Tuya project: Access ID, Access
    Secret, data centre by the phone page, s10m's look) and `s18d-qr` →
    `s18d-vincular-app` (steps: "No site da Tuya, abra o projeto › Devices
    › Link App Account e escaneie com o Smart Life", spinner "Aguardando
    dispositivos"); controls `smartCode`/`smartQr` updated.
- S04 pages follow the new `controls.js` (`s04_follows_controls_js`
  green).

- [ ] **Step 1: Write the views and controls tables**, reusing `qr`,
  `fmScreen`, `menu`, `L.keyboard`, s31b's helpers from `spotify.js`.
- [ ] **Step 2: Render.** Run: `cd docs/arch-player/maquetes && node build.js s10l s10m s14d s16f s16k s18c s18d`. Expected: `ok` at three sizes each; `check.txt` has no s16c/e/l/m/n.
- [ ] **Step 3: Run** `$C cargo test -p archr-player --test onboarding`. Expected: FAIL in `s04_follows_controls_js` (editor/pdf rows gone, new tables).
- [ ] **Step 4: Update S04's pages** (`COMMAND_PAGES` and texts in six locales) and the version bump.
- [ ] **Step 5: Run** the same. Expected: PASS.
- [ ] **Step 6: Parity rows.** F130 and F131 → `replaced` "removed by
  owner 2026-12-16 (PDF reader and text editor out of the player)";
  F022/F023/F133 keep their other parts and say which part was removed;
  F108 (Globo RSS → Agência Brasil/DW RSS), F111 (ESPN → API-Football,
  user's key), F117 (HA sharing client id → Tuya OpenAPI, user's
  project) noted "source replaced 2026-12-16 (owner's rule: legitimate
  sources)". Run `python3 tools/arch-player/check_parity.py docs/arch-player/paridade.md`. Expected: exit 0.
- [ ] **Step 7: Commit** `0.17.0: plan 5 mock-ups, S04 pages, out-of-scope rows`.
- [ ] **Step 8: Ask Douglas** (gallery artifact, Telegram link only after
  it is live): the seven mock-ups and the three source calls above. Record
  the answers in `ledger-plan5.md`. Tasks 2-4, 7-14 do not wait; Tasks 5-6
  wait for the scores answer, Tasks 15-17 for the Tuya answer.

---

### Task 2: Keyed client, service keys and their entry screens (S10l, S10m)

**Files:**
- Create: `crates/archr-scraper/src/keyed.rs`, `crates/archr-player/src/keys.rs`, `crates/archr-player/src/lan.rs`, `crates/archr-player/src/screens/keys.rs`
- Modify: `crates/archr-scraper/src/lib.rs`, `crates/archr-player/src/spotify/{webapi.rs,pair.rs}`, `src/nav.rs` (`S10l`, `S10m`), `src/screens/{mod.rs,options.rs}`, `src/fixture.rs`, `src/logging.rs`, `locales/*.toml`, version files
- Test: `crates/archr-scraper/tests/keyed.rs`, `crates/archr-player/tests/keys.rs`, `tests/spotify_pair.rs` (new cases), `tests/logging.rs` (new case)

**Interfaces:**
- Produces:
  ```rust
  // archr_scraper::keyed
  pub struct Secret(String);              // Debug/Display "<secret>"; bytes zeroed on Drop
  impl Secret { pub fn new(s: String) -> Self; pub fn expose(&self) -> &str; }
  pub enum Method { Get, Post }
  pub struct Req<'a> { pub method: Method, pub url: &'a str, pub headers: &'a [(&'a str, &'a Secret)],
                       pub plain_headers: &'a [(&'a str, &'a str)], pub body: Option<&'a [u8]>, pub limit: u64 }
  pub struct Resp { pub status: u16, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
  pub trait KeyedHttp: Send + Sync { fn send(&self, req: &Req, cancel: &AtomicBool) -> Result<Resp, NetError>; }
  pub struct CurlKeyed { /* hosts, tmp dir, timeout */ }
  impl CurlKeyed { pub fn new(hosts: &'static [&'static str], tmp: PathBuf, timeout: Duration) -> Self; }
  // archr_player::keys
  pub const KEYS_PATH: &str = "/storage/.config/arch-player/keys.json";
  pub enum Service { NewsData, ApiFootball }
  pub struct Keys { pub newsdata: Option<Secret>, pub apifootball: Option<Secret> }
  impl Keys { pub fn load(p: &Path) -> Self; pub fn save(&self, p: &Path) -> io::Result<()>;   // 0600, dir 0700
              pub fn get(&self, s: Service) -> Option<&Secret>; pub fn set(&mut self, s: Service, v: Option<Secret>); }
  pub fn looks_valid(s: Service, v: &str) -> bool;   // NewsData: "pub_" + 20-60 [A-Za-z0-9]; API-Football: 32 hex
  // pair.rs
  pub enum Form { SoloistKey, ClientId, Service(Service), Tuya }          // Tuya: three fields
  pub enum Received { /* existing */ ServiceKey(Service, Secret), Tuya(TuyaCreds) }
  pub struct TuyaCreds { pub access_id: String, pub secret: Secret, pub region: String } // parsed again by playerd::tuya::Region
  ```
  `CurlKeyed` = plan 4's `webapi::CurlApi` generalised (same rules: URL,
  headers and body in curl's config on stdin, zeroed after; `env_clear`;
  no redirects; https and exact hosts; body and header files 0600 under
  `tmp`, removed after). `webapi` keeps its behaviour through it.
  S10l rows as `s10l`; A on a row opens S10m with the service; S10m runs
  the page (`Form::Service`/`Form::Tuya`) or the keyboard (`Mode::Key`);
  a saved key toasts "Chave salva" and the row reads Configurada; Y on a
  configured row asks "Apagar a chave?".

- [ ] **Step 1: Write the failing tests:** keyed `no_secret_in_argv`
  (fake curl on PATH records argv and env: no secret), `refuses_unlisted_host`,
  `refuses_http_and_redirects`, `body_over_limit_refused`,
  `response_headers_returned` (`x-ratelimit-requests-remaining: 97`),
  `temp_files_removed_and_0600`; keys `round_trip_mode_0600`,
  `broken_file_is_empty_keys`, `debug_never_shows_a_key`,
  `looks_valid_rules`; pair `service_page_hands_the_key_once`,
  `tuya_page_needs_three_fields`; logging `secret_values_never_logged`
  (a log line with a saved key's value is written as `<removed>`);
  `spotify_webapi` stays green.
- [ ] **Step 2: Run** `$C cargo test -p archr-scraper --test keyed && $C cargo test -p archr-player --test keys --test spotify_pair --test logging --test spotify_webapi`. Expected: FAIL (no modules).
- [ ] **Step 3: Implement** (move the LAN helpers into `lan.rs`, pair.rs re-uses them).
- [ ] **Step 4: Run** the same and `$C cargo test -p archr-player --test captures`. Expected: PASS.
- [ ] **Step 5: Compare** `flock -o /tmp/archr-build.lock tools/arch-player/compare.sh s10l s10m`. Expected: 6 pairs match (look at each); ledger differences.
- [ ] **Step 6: Commit** `0.17.1: player keyed client, service keys, Options › Contas (S10l, S10m)`.

---

### Task 3: News data: public feeds, NewsData, filters

**Files:**
- Create: `crates/archr-player/src/news/{mod.rs,feeds.rs,newsdata.rs}`
- Modify: `crates/archr-player/src/net.rs` (`public_url`), `src/art.rs` (uses it), `src/lib.rs`, version files
- Test: `crates/archr-player/tests/news.rs`, fixtures `tests/fixtures/news/{agenciabrasil.xml,dw-rdf.xml,atom.xml,newsdata.json,portal.html}` (recorded 2026-12-16+, trimmed to 5 items each)

**Interfaces:**
- Consumes: `Net::get`, `Jobs`, `Keys`, `KeyedHttp`.
- Produces:
  ```rust
  pub enum Filter { All, Breaking, World, Crime, Entertainment, Sports }   // FILTERS, s13a chip order (F110)
  pub const FILTERS: [Filter; 6];
  pub const MAX_ARTICLES: usize = 60;          // F109
  pub const FEED_LIMIT: u64 = 2 * 1024 * 1024;
  pub const NEWS_TTL: Duration = Duration::from_secs(10 * 60);
  pub const BODY_CHARS: usize = 1300;          // reader text (KPlayer)
  pub struct Article { pub title: String, pub source: String, pub published: Option<SystemTime>,
                       pub body: String, pub link: String, pub image: Option<String>, pub video: Option<String>,
                       pub filter: Filter, pub breaking: bool }
  pub struct FeedSource { pub filter: Filter, pub url: &'static str, pub name: &'static str }
  pub fn sources(lang: &str) -> &'static [FeedSource];
  pub fn parse_feed(body: &[u8], filter: Filter, source: &str) -> Result<Vec<Article>, String>;  // RSS 2.0, RSS 1.0/RDF, Atom
  pub fn parse_newsdata(body: &[u8]) -> Result<Vec<Article>, String>;
  pub struct News { pub articles: Vec<Article>, pub stale: bool }
  pub fn fetch(net: &Net, keyed: &dyn KeyedHttp, keys: &Keys, lang: &str, f: Filter, refresh: bool, cancel: &AtomicBool) -> Result<News, String>;
  // net.rs
  pub fn public_url(url: &str) -> bool;   // http/https only; host not localhost/*.local; IP literals not private, loopback, link-local, CGNAT, ULA
  ```
  Sources: pt_BR = Agência Brasil `https://agenciabrasil.ebc.com.br/rss/<x>/feed.xml` with Breaking =
  `ultimasnoticias`, World = `internacional`, Crime = `justica`,
  Entertainment = `cultura`, Sports = `esportes`; en/es/ru/de/zh_CN =
  DW `https://rss.dw.com/rdf/rss-<en|sp|ru|de|chi>-all` for All plus
  the DW section feeds that answer for that language (Step 1 records
  which); a filter with no feed in a language keeps the items of `All`
  whose link path names the section (`/sports/`, `/culture/` ... table in
  feeds.rs) and otherwise shows S13a's empty state. All = the union of the
  language's feeds, deduplicated by link, newest first, `MAX_ARTICLES`.
  With a NewsData key: `https://newsdata.io/api/1/latest?language=<xx>`
  (+`country=br` for pt_BR) `&category=` KPlayer's mapping, key in the
  `X-ACCESS-KEY` header; errors fall back to the feeds (F108). `breaking`
  = NewsData `breaking` or Breaking feed items younger than 2 h (the red
  "Urgente" tag of s13a). Video: an enclosure or `media:content` with a
  `video/*` type or a `.mp4/.m3u8/.webm/.mov/.ts` path that passes
  `public_url`. Text is plain (tags stripped, entities decoded, control
  characters dropped). Thumbnails go through `RemoteArt` (its caps:
  2 MB, 64 textures) only for rows on screen: F109's "30 per round, 80
  cached" becomes RemoteArt's bounds (ruling in the ledger).

- [ ] **Step 1: Record fixtures** from each source (curl on the PC,
  trimmed); try every DW section feed for the five languages and write
  the working list into `feeds.rs`'s table and the ledger.
- [ ] **Step 2: Write the failing tests:** `agencia_brasil_items_parse`
  (title, source "Agência Brasil", date, image), `dw_rdf_parses`,
  `atom_parses`, `newsdata_parses_and_maps_categories`,
  `html_portal_is_an_error_not_items`, `all_is_union_dedup_newest_first`,
  `at_most_60`, `body_cut_at_1300_chars_on_a_char_boundary`,
  `script_and_tags_stripped`, `private_and_file_urls_dropped`
  (`http://192.168.0.1/x.jpg`, `file:///etc/passwd`, `http://[fd00::1]/`),
  `video_detected_by_type_and_extension`, `breaking_flag_rules`,
  `stale_copy_when_network_fails`, `newsdata_error_falls_back_to_feeds`,
  `key_only_in_header` (fake KeyedHttp sees no key in the URL).
- [ ] **Step 3: Run** `$C cargo test -p archr-player --test news`. Expected: FAIL.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** the same and `$C cargo test -p archr-player --test art --test net`. Expected: PASS.
- [ ] **Step 6: Commit** `0.17.2: player news from public feeds and NewsData (F107, F108, F109)`.

---

### Task 4: News screens (S13a, S13b) and the home card

**Files:**
- Create: `crates/archr-player/src/screens/news.rs`
- Modify: `src/nav.rs` (`S13a`, `S13b`), `src/screens/{mod.rs,home.rs}`, `src/fixture.rs` (s13 fixtures from the mock-up's NEWS list), `locales/*.toml`, version files
- Test: `crates/archr-player/tests/news_screens.rs`

**Interfaces:**
- Consumes: `news::{fetch, Filter, FILTERS, Article}`, `RemoteArt`, daemon `Load` with `Kind::Stream` (owned: stops when the app leaves).
- Produces: `pub struct NewsScreen` (S13a list, S13b reader as one screen
  whose id follows the view); `home::card_target(Card::NewsScores) ==
  Some(ScreenId::S13a)`. Controls (`news`): Up/Down move; Left/Right or X
  change filter; A opens the reader; START plays the item's video (S09a,
  B returns to S13a); Y refreshes; L1/R1 go to S14a; B back.
  (`reader`): Up/Down scroll (0 to 14 lines at the smallest size, as
  KPlayer); L1/R1 and Left/Right previous/next article; X video; Y
  refresh; B list. Row subtitle "<source> · há 12 min" (relative time
  from the catalog), red "Urgente" when `breaking`; reader header
  "<source> · 8 dez 2026, 14:05" and a play pill "Vídeo" when a video
  exists. Empty and offline states as plan 3's (`empty_state.rs`).

- [ ] **Step 1: Write the failing tests:** `home_news_card_opens_s13a`,
  `filters_cycle_with_x_and_left_right`, `a_opens_reader_b_returns`,
  `reader_l1r1_moves_between_articles`, `start_plays_video_as_owned_stream`,
  `start_without_video_does_nothing`, `l1r1_switches_to_scores`,
  `offline_with_cache_toasts_stale`, `offline_without_cache_shows_empty_state`,
  `fetch_never_runs_on_the_render_thread` (Jobs only).
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test news_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS (`home::phase6_cards_toast_soon` now expects only Files and SmartHome to toast).
- [ ] **Step 5: Compare** `compare.sh s13`. Expected: 6 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.3: player news screens (S13a, S13b; F019, F110)`.

---

### Task 5: Scores data (API-Football) — after Task 1's scores answer

**Files:**
- Create: `crates/archr-player/src/scores/{mod.rs,apifootball.rs}`
- Modify: `src/lib.rs`, version files
- Test: `crates/archr-player/tests/scores.rs`, fixtures `tests/fixtures/scores/{day.json,fixture-live.json,fixture-done.json,prediction.json,quota.json}` (recorded with a free key, names kept: public sports data)

**Interfaces:**
- Consumes: `KeyedHttp`, `Keys::get(Service::ApiFootball)`, `Net`'s cache dir (cache files named by SHA-256 of the path, as `net.rs`).
- Produces:
  ```rust
  pub enum Region { SouthAmerica, Europe }
  pub struct League { pub id: u32, pub key: &'static str, pub region: Region }
  pub const LEAGUES: [League; 10] = [/* 71 Brasileirão A, 72 B, 73 Copa do Brasil, 13 Libertadores, 11 Sul-Americana,
                                        39 Premier League, 140 La Liga, 135 Serie A, 78 Bundesliga, 2 Champions League */];
  pub enum Filter { All, Live, Brazil, Europe }        // s14a chips; Brazil = Region::SouthAmerica
  pub const MAX_MATCHES: usize = 150; pub const PER_LEAGUE: usize = 18; pub const MAX_EVENTS: usize = 40;
  pub const LIST_TTL: Duration = 10 min; pub const LIVE_TTL: Duration = 60 s;
  pub const DONE_DETAIL_TTL: Duration = 24 h; pub const DETAILS_KEPT: usize = 8; pub const QUOTA_FLOOR: u32 = 5;
  pub enum Status { Scheduled { kickoff: SystemTime }, Live { minute: u8 }, HalfTime, Finished, Postponed }
  pub struct Team { pub id: u32, pub name: String, pub logo: Option<String> }
  pub struct Match { pub id: u64, pub league: u32, pub round: String, pub home: Team, pub away: Team,
                     pub goals: Option<(u8, u8)>, pub status: Status }
  pub struct Stat { pub key: &'static str, pub home: String, pub away: String, pub share: (f32, f32) }
  pub enum EventKind { Goal, OwnGoal, Penalty, MissedPenalty, Yellow, Red, Sub, Var }
  pub struct Event { pub minute: u16, pub extra: Option<u8>, pub kind: EventKind, pub home: bool, pub player: String, pub assist: String }
  pub struct Lineup { pub formation: String, pub start: Vec<(u8, String)>, pub subs: Vec<(u8, String)>, pub coach: String }
  pub struct Detail { pub venue: String, pub city: String, pub attendance: Option<u32>, pub referee: String,
                      pub stats: Vec<Stat>, pub events: Vec<Event>, pub lineups: Option<[Lineup; 2]>, pub form: [String; 2] }
  pub enum ScoresError { NoKey, BadKey, Quota, Season, Network, Format }
  pub struct Day { pub matches: Vec<Match>, pub stale: bool, pub remaining: Option<u32> }
  pub fn parse_day(body: &[u8]) -> Result<Vec<Match>, ScoresError>;          // keeps LEAGUES only; live, finished, scheduled order
  pub fn parse_detail(fixture: &[u8], prediction: Option<&[u8]>) -> Result<Detail, ScoresError>;
  pub fn day(api: &dyn KeyedHttp, key: &Secret, cache: &Path, date: NaiveDate, tz: &str, refresh: bool, cancel: &AtomicBool) -> Result<Day, ScoresError>;
  pub fn detail(api: &dyn KeyedHttp, key: &Secret, cache: &Path, id: u64, live: bool, cancel: &AtomicBool) -> Result<Detail, ScoresError>;
  ```
  Requests: `GET https://v3.football.api-sports.io/fixtures?date=YYYY-MM-DD&timezone=<IANA>`
  (one per refresh, every league); `GET /fixtures?id=<id>` (events,
  lineups, statistics in one answer); `GET /predictions?fixture=<id>`
  only for `form` (last five, `teams.*.league.form`), once per match,
  cached 24 h. Key in `x-apisports-key`. Stats in KPlayer's order:
  posse, finalizações, no gol, escanteios, faltas, amarelos, vermelhos,
  defesas, impedimentos, passes certos (`share` from the numbers; "%" kept).
  The list TTL is `LIVE_TTL` while a match is live, else `LIST_TTL`;
  `remaining` from `x-ratelimit-requests-remaining`; at or below
  `QUOTA_FLOOR` only Y fetches and S14 toasts it. HTTP 200 with
  `errors.requests`/`errors.token`/`errors.plan` maps to Quota/BadKey/Season.
  Attendance shows only when the source gives it (API-Football does not:
  "Público" is left out; ledger ruling).

- [ ] **Step 1: Check the free plan** with a free key (Douglas's or one
  made for the project, read from `~/.archr/credentials.env` with `sed`,
  never committed): today's date and a live match. Record fixtures; if
  the answer is `errors.plan` for the current season, stop and ask
  Douglas (fallback football-data.org free key: fewer leagues, delayed,
  no details) before going on. Ledger.
- [ ] **Step 2: Write the failing tests:** `day_keeps_only_the_ten_leagues`,
  `order_live_finished_scheduled`, `at_most_18_per_league_and_150`,
  `live_minute_and_halftime`, `detail_stats_in_kplayer_order`,
  `detail_events_at_most_40`, `lineups_eleven_and_formation`,
  `form_from_prediction`, `quota_error_maps_and_no_retry`,
  `bad_key_maps`, `season_error_maps`, `ttl_shorter_while_live`
  (fake clock: second call within 60 s → 0 requests; 90 s → 1),
  `stale_copy_on_network_error`, `quota_floor_blocks_auto_refresh`,
  `key_never_in_url_or_cache_name`.
- [ ] **Step 3: Run** `$C cargo test -p archr-player --test scores`. Expected: FAIL.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** the same. Expected: PASS.
- [ ] **Step 6: Commit** `0.17.4: player scores from API-Football (F111, F112)`.

---

### Task 6: Scores screens (S14a, S14b, S14c, S14d)

**Files:**
- Create: `crates/archr-player/src/screens/scores.rs`
- Modify: `src/nav.rs` (`S14a`, `S14b`, `S14c`, `S14d`), `src/screens/{mod.rs,news.rs}`, `src/fixture.rs` (the mock-up's matches), `locales/*.toml`, version files
- Test: `crates/archr-player/tests/scores_screens.rs`

**Interfaces:**
- Consumes: `scores::*` (Task 5), S10m (Task 2).
- Produces: `pub struct ScoresScreen` (ids S14a list, S14d no key) and
  `pub struct MatchScreen` (S14b Estatísticas, S14b's Eventos tab drawn
  with s14b's look, S14c Escalações). Controls (`scores`): Up/Down;
  Left/Right or X filter; A details; Y refresh; L1/R1 to S13a; B back.
  (`match`): X or Left/Right tab; Up/Down scroll; Y refresh; B back.
  Rows as s14a: status column ("Fim", "67'" in red while live, kickoff
  "17:00" local), names, score, crest (team logo through RemoteArt, else
  a neutral circle with the initials), league headers "Brasileirão ·
  38ª rodada". S14d (no key) A opens S10m for API-Football; a key saved
  there returns to S14a. Errors: Quota → toast "Limite diário da
  API-Football atingido; volta amanhã" with the cached day; BadKey →
  S14d with "A chave foi recusada".

- [ ] **Step 1: Write the failing tests:** `no_key_opens_s14d`,
  `s14d_a_opens_key_page_and_returns`, `filters_live_brazil_europe`,
  `l1r1_back_to_news`, `a_opens_match_tabs_cycle_with_x`,
  `live_status_red_and_minute`, `kickoff_in_local_time`,
  `quota_toast_keeps_list`, `bad_key_goes_to_s14d`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test scores_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s14`. Expected: 12 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.5: player scores screens (S14a-S14d; F020)`.

---

### Task 7: The whole weather (S15a, S15b, S15c) and S10f's rows

**Files:**
- Create: `crates/archr-player/src/screens/weather.rs`
- Modify: `crates/archr-player/src/weather.rs`, `src/nav.rs` (`S15a`, `S15b`, `S15c`), `src/screens/{mod.rs,home.rs,options.rs}`, `src/fixture.rs`, `locales/*.toml`, version files
- Test: `crates/archr-player/tests/weather.rs` (new cases), `tests/weather_screens.rs`, fixtures `tests/fixtures/weather/{full.json,geocode.json}`

**Interfaces:**
- Consumes: plan 3's `Location`, `LocSource`, `WeatherStore`, `locate_by_ip`, `condition_key`, `now`.
- Produces:
  ```rust
  pub const FULL_TTL: Duration = Duration::from_secs(10 * 60);   // KPlayer's 10 min
  pub const SEARCH_RESULTS: usize = 8;
  pub struct Day { pub weekday: u8 /* 0 = Sunday */, pub code: u8, pub lo: i16, pub hi: i16 }
  pub struct Full { pub now: Now, pub feels_c: i16, pub humidity: u8, pub wind_kmh: u16, pub pressure_hpa: u16,
                    pub uv: f32, pub sunrise: (u8, u8), pub sunset: (u8, u8), pub hours: [Hour; 6], pub days: [Day; 5] }
  pub struct Place { pub name: String, pub admin: String, pub country: String, pub lat: f64, pub lon: f64, pub tz: String }
  pub fn full_url(at: &Location) -> String;   // current (temperature_2m, apparent_temperature, relative_humidity_2m,
                                              // wind_speed_10m, surface_pressure, weather_code, uv_index), hourly
                                              // (temperature_2m, weather_code), daily (weather_code, temperature_2m_max,
                                              // temperature_2m_min, sunrise, sunset), timezone=auto, forecast_days=7,
                                              // lat/lon with 2 decimals
  pub fn parse_full(body: &[u8]) -> Option<Full>;
  pub fn full(net: &Net, at: &Location, refresh: bool, cancel: &AtomicBool) -> Result<Full, String>;
  pub fn search(net: &Net, query: &str, lang: &str, cancel: &AtomicBool) -> Result<Vec<Place>, String>;  // count=8, language=<system>
  pub fn uv_key(uv: f32) -> &'static str;   // WHO bands: 0-2 baixo, 3-5 moderado, 6-7 alto, 8-10 muito alto, 11+ extremo
  ```
  `now()` and its URL stay as they are (the home's request does not
  change). S15a: "Usar a localização do meu IP" (subtitle the saved or
  located city) and "Pesquisar cidade"; A confirms. S15b: plan 3's search
  keyboard (`Mode::Search`), START/Buscar searches, results grid of up to
  8 ("Belo Horizonte / Minas Gerais, Brasil"), A on a result saves it
  (`LocSource::Manual`) and opens S15c. S15c as s15c (hero, six metrics,
  6 hours from "Agora", 5 days with range bars); A or X refresh; Y back
  to S15a; B back. Entry: home X and the weather card → S15c (S15a when
  nothing is saved); S10f "Abrir o Clima" → S15c, "Pesquisar cidade" →
  S15b. Names translated from the WMO groups (all six languages; KPlayer
  showed Portuguese only — improvement).

- [ ] **Step 1: Write the failing tests:** weather `full_parse_fixture`
  (27°, sensação 29, 62 %, 12 km/h, 1014 hPa, UV 7 → "alto", 5:17,
  18:38, six hours from the current hour, five days), `search_parse_and_cap_8`,
  `search_empty_query_no_request`, `now_url_unchanged` (string equal to
  plan 3's), screens `home_x_opens_s15c_or_s15a`, `s15a_ip_locates_and_opens_s15c`,
  `s15b_result_saved_manual`, `s15c_y_returns_to_s15a`,
  `s10f_rows_no_longer_soon`, `offline_shows_cached_forecast_with_toast`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test weather --test weather_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s15 s10f`. Expected: 12 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.6: player weather app (S15a-S15c; F021, F113, F114)`.

---

### Task 8: System readers shared by the launcher and the player

**Files:**
- Create: `crates/archr-ui/src/sysinfo.rs`
- Modify: `crates/archr-ui/src/lib.rs`, `crates/archr-launcher/src/settings/info.rs` (calls the moved functions), version files
- Test: `crates/archr-ui/tests/sysinfo.rs` (fake `/sys` and `/proc` trees in a temp dir); `crates/archr-launcher/tests/settings.rs` stays green

**Interfaces:**
- Produces (every reader takes `root` so tests use a fake tree; `Path::new("/")` on the console):
  ```rust
  pub fn filesystem_usage(path: &Path) -> Option<(u64, u64)>;   // (used, total), moved as is
  pub fn filesystem_free(path: &Path) -> Option<(u64, u64)>;    // (available to the user, total)
  pub fn default_interface(routes: &str) -> &str;               // moved
  pub fn ssid(interface: &str) -> String;                       // moved (SIOCGIWESSID)
  pub fn cpu_mhz(root: &Path) -> Option<u32>;                   // policy0/scaling_cur_freq
  pub fn cpu_temp_c(root: &Path) -> Option<f32>;                // thermal_zone0/temp, ≤ 200 °C
  pub fn backlight_percent(root: &Path) -> Option<u8>;          // first /sys/class/backlight/*: brightness*100/max
  pub fn battery_volts(root: &Path) -> Option<f32>;             // power_supply battery voltage_now (µV)
  ```

- [ ] **Step 1: Write the failing tests:** `free_space_of_tmp_is_some`,
  `cpu_mhz_from_khz`, `temp_over_200_is_none`, `backlight_percent_rounds`,
  `no_backlight_is_none`, `battery_volts_from_microvolts`,
  `default_interface_needs_up_and_gateway_flags`.
- [ ] **Step 2: Run** `$C cargo test -p archr-ui --test sysinfo`. Expected: FAIL.
- [ ] **Step 3: Implement** (move, not copy: `info.rs` keeps no duplicate).
- [ ] **Step 4: Run** `$C cargo test -p archr-ui --test sysinfo && $C cargo test -p archr-launcher --test settings`. Expected: PASS.
- [ ] **Step 5: Commit** `0.17.7: system readers in archr-ui for the launcher and the player`.

---

### Task 9: File operations engine

**Files:**
- Create: `crates/archr-player/src/files/{mod.rs,ops.rs,archive.rs}`
- Modify: `crates/archr-player/Cargo.toml` (`zip = { version = "2", default-features = false, features = ["deflate"] }`), `src/lib.rs`, version files
- Test: `crates/archr-player/tests/files_ops.rs` (temp dirs; a fake `7z` script on PATH for argv/stdin checks; real `7z` cases `#[ignore]` unless `ARCHR_TEST_7Z=1`)

**Interfaces:**
- Produces:
  ```rust
  // files/mod.rs
  pub enum Kind { Dir, Archive, Script, Exec, Pdf, Playlist, Station, Text, Audio, Video, Image, Other }
  pub struct Entry { pub name: String, pub path: PathBuf, pub kind: Kind, pub size: u64, pub modified: Option<SystemTime>, pub hidden: bool }
  pub struct Listing { pub entries: Vec<Entry>, pub truncated: bool }
  pub const MAX_ENTRIES: usize = 4096; pub const JUMP: usize = 8;
  pub const SHORTCUTS: [&str; 8] = ["/", "/storage/roms", "/storage/roms/ports", "/storage/roms/music",
                                    "/storage/roms/videos", "/roms2", "/home", "/storage/.config/arch-player"];
  pub fn list(dir: &Path, show_hidden: bool) -> io::Result<Listing>;  // folders first, then name (case-insensitive, natural numbers)
  pub fn kind_of(path: &Path, meta: &fs::Metadata) -> Kind;          // KPlayer's extension table (paridade 2.10) + exec bit/ELF magic
  pub fn protected(p: &Path) -> bool;      // exact: / /bin /boot /dev /etc /lib /lib64 /proc /root /run /sbin /sys /usr /var
                                           //   /storage /storage/roms /storage/.config /flash /roms /roms2 /home
                                           // and anything under /proc /sys /dev /run /boot /flash /usr /etc /bin /sbin /lib /lib64
  pub fn writable(p: &Path) -> bool;       // under /storage, /roms, /roms2, /home, /media, /tmp and not protected
  pub fn free_name(dir: &Path, name: &str) -> PathBuf;   // "Fotos 2025 (1).zip": never overwrites
  pub fn valid_name(name: &str) -> bool;   // not empty, no '/', no NUL, not "." or "..", ≤ 255 bytes, no FAT-forbidden <>:"\|?* under /storage/roms (exFAT)
  // files/ops.rs
  pub const BLOCK: usize = 256 * 1024; pub const PROGRESS_EVERY: Duration = Duration::from_millis(90);
  pub enum Op { Copy { from: Vec<PathBuf>, to: PathBuf }, Move { from: Vec<PathBuf>, to: PathBuf }, Delete(Vec<PathBuf>),
                Zip { from: Vec<PathBuf>, to: PathBuf }, Extract { archive: PathBuf, to: PathBuf, password: Option<Secret> },
                Mkdir(PathBuf), Rename { from: PathBuf, name: String } }
  pub struct Progress { pub bytes: u64, pub total: u64, pub items: u32, pub total_items: u32, pub current: String,
                        pub speed: u64 /* bytes/s, moving average 2 s */, pub eta: Option<Duration> }
  pub enum OpError { Protected(PathBuf), IntoItself, NoSpace, NotFound, NameInvalid, BadArchive, WrongPassword, Io(String) }
  pub enum Outcome { Done { items: u32 }, Cancelled, Failed(OpError), NeedsPassword }
  pub struct Job { /* thread, Arc<Mutex<Progress>>, cancel flag */ }
  impl Job { pub fn start(op: Op) -> Job; pub fn progress(&self) -> Progress; pub fn cancel(&self); pub fn outcome(&self) -> Option<Outcome>; }
  // files/archive.rs
  pub const SEVEN_ZIP: &str = "/usr/bin/7z";
  pub const ARCHIVE_EXT: [&str; 13] = ["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "tbz2", "txz", "cbz", "cbr", "iso"];
  pub const MAX_ARCHIVE_ENTRIES: usize = 20_000;
  pub struct ArchiveEntry { pub path: String, pub size: u64, pub dir: bool, pub encrypted: bool }
  pub fn list_archive(p: &Path, password: Option<&Secret>) -> Result<Vec<ArchiveEntry>, OpError>;  // `7z l -slt -ba`
  ```
  Copy: block copy, mtime kept, symlinks copied as links (never
  followed), directories recursively with a visited set (loop-proof).
  Move: `rename` when on one filesystem; else copy all, verify sizes,
  then delete sources; cancel or failure removes what was written and
  keeps the sources. Delete refuses protected paths, recursive with
  progress. Zip: deflate level 6 (F126), written to `<name>.part` then
  renamed. Extract: `7z x -o<staging> -y` into `.ap7z_<pid>` beside the
  target, moved into place only on success ("aqui" = the archive's folder,
  "em subpasta" = a folder named after the archive, `free_name`); the
  password reaches 7z on stdin (`-p` never in argv); exit code 2 with
  "Wrong password" → `WrongPassword`. Disk space checked before a copy
  (total + 16 MiB). Every operation refuses a target that is not
  `writable`.

- [ ] **Step 1: Write the failing tests:** `folders_first_natural_order`,
  `hidden_toggle`, `listing_caps_at_4096_and_says_truncated`,
  `kinds_from_extension_and_exec_bit`, `protected_paths_refused_for_delete_rename_move`,
  `system_dirs_not_writable`, `copy_never_overwrites`, `copy_into_itself_refused`,
  `move_across_fs_deletes_sources_only_after_success` (fake second fs:
  a target dir on `/dev/shm` when present, else `#[ignore]`),
  `cancel_mid_copy_removes_partial_keeps_source`, `no_space_refused_before_start`
  (fake `free` hook), `symlink_loop_terminates`, `zip_is_deflate_and_part_renamed`,
  `extract_password_only_on_stdin` (fake 7z records argv/stdin),
  `wrong_password_maps`, `archive_listing_caps`, `fat_names_refused_on_roms`,
  `progress_has_speed_and_eta`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test files_ops`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same (and once with `ARCHR_TEST_7Z=1` on the PC with p7zip). Expected: PASS.
- [ ] **Step 5: Commit** `0.17.8: player file operations engine (F123-F128)`.

---

### Task 10: File manager screens (S16a, S16f, S16g, S16h, S16i, S16j) and the home card

**Files:**
- Create: `crates/archr-player/src/screens/files.rs`
- Modify: `src/nav.rs` (`S16a`, `S16f`, `S16g`, `S16h`, `S16i`, `S16j`), `src/screens/{mod.rs,home.rs}`, `src/fixture.rs` (the mock-up's FILES list in a temp tree), `crates/archr-ui/src/keyboard.rs` (`Mode::FileName`: s16h's ABC / #+= / espaço / OK), `locales/*.toml`, version files
- Test: `crates/archr-player/tests/files_screens.rs`

**Interfaces:**
- Consumes: `files::{list, Entry, Kind, SHORTCUTS, protected, valid_name}`, `ops::{Job, Op, Outcome}`.
- Produces: `pub struct FilesScreen` (S16a; modals S16f actions, S16g
  confirm delete, S16h name keyboard, S16i progress, S16j shortcuts as
  overlays whose id follows the modal); `home::card_target(Card::Files)
  == Some(ScreenId::S16a)`. Controls (`files`): Up/Down, L2/R2 jump 8; A
  opens (folder enters; archive → S16b; `.sh`/ELF → S16k; playlist or
  station file → S16d; audio/video → plays (Task 11); other → S16f);
  B goes up (at `/` back to the home); X actions; Y marks and moves down
  (the path bar's pill "2 marcados"); L1 shortcuts; R1 pastes (with no
  clipboard: back to the active player, as KPlayer); SELECT Options.
  S16f items (new mock-up): Copiar, Mover, Colar (when a clipboard
  exists), Compactar em .zip, Renomear, Criar pasta, Atalhos de pastas,
  Mostrar/Ocultar ocultos, Apagar (red); on an archive also Descompactar
  aqui / em subpasta (Task 11). No PDF or editor action exists (owner).
  S16g "Apagar 2 itens?" with the names, Apagar focused red. S16i: title
  "Copiando 2 itens", percent, bar, "418 MB de 652 MB", "12,4 MB/s · 19
  s", current file; B cancels. Shortcuts that do not exist on this
  console are hidden. Listing runs on a worker; the screen keeps drawing.

- [ ] **Step 1: Write the failing tests:** `home_files_card_opens_s16a_at_storage_roms`,
  `b_at_root_returns_home`, `y_marks_and_moves_down`, `l2r2_jump_8`,
  `actions_menu_has_no_pdf_or_editor_items`, `copy_then_r1_pastes_with_progress`,
  `delete_asks_with_names`, `protected_delete_toasts_and_does_nothing`,
  `rename_keyboard_keeps_extension_hint`, `invalid_name_refused`,
  `shortcuts_hide_missing_dirs`, `progress_b_cancels`, `r1_without_clipboard_returns_to_player`,
  `listing_4096_keeps_frame_time` (draw of a 4096-entry folder within
  plan 2's S07a frame budget on the PC, measured both before and after).
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test files_screens`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS (`phase6_cards_toast_soon` now expects only SmartHome to toast).
- [ ] **Step 5: Compare** `compare.sh s16a s16f s16g s16h s16i s16j`. Expected: 18 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.9: player file manager (S16a, S16f-S16j; F022, F023, F129)`.

---

### Task 11: Archive view (S16b), media lists (S16d), playing from the manager

**Files:**
- Create: `crates/archr-player/src/screens/{archive.rs,medialist.rs}`
- Modify: `src/nav.rs` (`S16b`, `S16d`), `src/screens/{mod.rs,files.rs}`, `src/fixture.rs`, `locales/*.toml`, version files
- Test: `crates/archr-player/tests/files_media.rs`

**Interfaces:**
- Consumes: `archive::list_archive`, `ops::Op::Extract`, `playlists::{load, stations}`, `radio::user` parsers, daemon `Load`.
- Produces: `ArchiveScreen` (S16b: path bar "Fotos 2025.zip / raiz", pill
  "ZIP · 312 MB", folders open inside the archive's tree, B up then back;
  X actions: Descompactar aqui, Descompactar em subpasta, Cancelar; an
  encrypted archive asks the password with `Mode::Secret` and the
  password lives only in the job); `MediaListScreen` (S16d: `.m3u .m3u8
  .pls .tsv .xspf` items as rows with logo/initials, "6 itens · M3U", A
  plays the item: local files as music/video, `http(s)` as radio (Kind
  Radio) or stream). Playing from the manager remembers the folder: when
  that playback stops, B from the player returns to S16a at the same
  focus (F134).

- [ ] **Step 1: Write the failing tests:** `archive_tree_navigation`,
  `extract_here_and_subfolder_names`, `encrypted_asks_password_once`,
  `wrong_password_toasts_and_asks_again`, `medialist_parses_five_formats`,
  `medialist_drops_non_http_urls` (`file:`, `rtmp:` dropped as plan 3's rule),
  `a_plays_local_and_remote`, `back_from_player_returns_to_folder_focus`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test files_media`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s16b s16d`. Expected: 6 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.10: player archives and media lists in Arquivos (S16b, S16d; F127, F132, F134)`.

---

### Task 12: Running a script or program (S16k) with or without the mini-player

**Files:**
- Create: `crates/archr-player/src/files/run.rs`, `crates/archr-player/src/screens/run.rs`
- Modify: `src/nav.rs` (`S16k`), `src/screens/{mod.rs,files.rs}`, `src/main.rs` (exit code), `crates/archr-osd/src/mini.rs` (mini-off flag), packaging `scripts/start_archplayer.sh` (ap-pkg worktree), `locales/*.toml`, version files
- Test: `crates/archr-player/tests/files_run.rs`, `crates/archr-osd/src/mini.rs` (unit test), `tools/arch-player/test_start_script.sh` (new: runs the script with a fake `archr-player` and fake target)

**Interfaces:**
- Produces:
  ```rust
  pub const RUN_FILE: &str = "archer-player-run.json";        // in $XDG_RUNTIME_DIR, 0600
  pub const MINI_OFF_FILE: &str = "archer-player-mini-off";   // in $XDG_RUNTIME_DIR
  pub const EXIT_RUN: i32 = 43;                               // KPlayer's handoff code
  pub struct RunRequest { pub path: PathBuf, pub mini: bool }
  pub fn request(req: &RunRequest, runtime: &Path) -> io::Result<()>;   // only Kind::Script or Kind::Exec, regular file
  // archr-osd mini.rs
  pub fn mini_suppressed(runtime: &Path) -> bool;   // the flag file exists: L3+R3 opens nothing
  ```
  S16k items: Executar com Mini-Player (default), Executar sem
  Mini-Player, Cancelar. A on a run item writes the request and the app
  exits with 43 (music and radio keep playing: audio policy).
  `start_archplayer.sh` on 43: reads the JSON with `jq`-free bash
  parsing of two fixed keys, checks the path is a regular file and
  (`.sh` or executable), `touch` the mini-off flag when `mini` is false,
  `cd` to the file's folder, runs `bash <file>` or the binary, removes
  the flag and the request, exits 0 (back to the launcher). Any other
  exit code behaves as today.

- [ ] **Step 1: Write the failing tests:** `only_scripts_and_executables_accepted`,
  `request_file_is_0600_and_app_exits_43`, `menu_has_three_items_no_editor`,
  osd `flag_suppresses_l3r3`, script `runs_target_in_its_folder`,
  `mini_off_flag_present_during_run_and_removed_after`,
  `missing_or_odd_target_refused` (a directory, a symlink to `/etc`).
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test files_run && $C cargo test -p archr-osd mini && bash tools/arch-player/test_start_script.sh`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s16k`. Expected: 3 pairs match.
- [ ] **Step 6: Commit** `0.17.11: player runs scripts from Arquivos (S16k; F133)` and, in ap-pkg, `arch-player: start script runs Arquivos' handoff (test only)`.

---

### Task 13: Wi-Fi Transfer (S19)

**Files:**
- Create: `crates/archr-player/src/transfer.rs`, `crates/archr-player/src/screens/transfer.rs`, `crates/archr-player/assets/transfer.html` (`include_str!`, strings filled from the catalog)
- Modify: `src/nav.rs` (`S19`), `src/screens/{mod.rs,options.rs}` (`Opt::WifiTransfer` opens S19), `src/fixture.rs`, `locales/*.toml`, version files
- Test: `crates/archr-player/tests/transfer.rs` (server on 127.0.0.1 with a test `Bind`)

**Interfaces:**
- Consumes: `lan::{lan_ip, listen, draw_pin, same, spaced}`, `pair::Bind`, `archr_ui` QR drawer, `sysinfo::filesystem_free`.
- Produces:
  ```rust
  pub const MAX_FILE: u64 = 512 * 1024 * 1024;           // F143
  pub const SPACE_RESERVE: u64 = 64 * 1024 * 1024;
  pub const IDLE_STOP: Duration = Duration::from_secs(30 * 60);   // no upload: stops, S19 says so, A starts again
  pub const SLOW_READ: Duration = Duration::from_secs(30);        // no byte for 30 s: the upload is dropped
  pub const RECEIVED_SHOWN: usize = 5;
  pub const EXTENSIONS: [&str; 26] = ["mp3","flac","ogg","wav","m4a","aac","opus","wma","mp4","mkv","avi","mov",
                                      "webm","ts","m4v","3gp","pdf","m3u","m3u8","pls","lrc","srt","vtt","jpg","jpeg","png"];
  pub enum Category { Music, Videos, Documents, Playlists, Iptv, Radios }
  pub fn category_dir(c: Category, roms: &Path) -> PathBuf;  // music, videos, documents, music/playlists, iptv, radios under roms
  pub fn clean_name(raw: &str) -> Option<String>;            // basename only, controls dropped, not hidden, ≤ 180 bytes keeping the extension, extension in EXTENSIONS
  pub enum TransferEvent { Received { name: String, bytes: u64, category: Category }, WrongPin, NewPin(String),
                           Refused { name: String, why: TransferError }, Stopped }
  pub enum TransferError { Extension, TooBig, NoSpace, Name, Io }
  pub struct TransferServer { pub addr: SocketAddr, pub pin: String /* "482 917" */, /* thread, stop flag, rx */ }
  impl TransferServer { pub fn start(lang: &str, roms: &Path) -> io::Result<Self>;
                        pub fn start_with(lang: &str, roms: &Path, bind: Bind) -> io::Result<Self>;
                        pub fn url(&self) -> String;          // http://<ip>:<port>/#p=482917 (PIN in the fragment: never sent in a request line)
                        pub fn new_pin(&mut self) -> String;  // S19's A
                        pub fn poll(&mut self) -> Vec<TransferEvent>; }   // Drop closes the port at once
  ```
  Routes: `GET /` the page (no PIN needed; it reads the fragment or asks
  for the PIN); `GET /status` (`X-Pin` needed) `{"ok":true,"count":N}`;
  `POST /upload?category=<c>&name=<n>` with `X-Pin` and a raw body of
  exactly `Content-Length` bytes, written to `<dir>/.<name>.part` then
  renamed to `free_name(dir, name)` (never overwrites: improvement on
  KPlayer, ledger); anything else 404. One request at a time; a wrong
  PIN waits 1 s; five wrong PINs draw a new PIN. Headers ≤ 4 KiB, read
  timeout 5 s for the head, `SLOW_READ` for the body. The page has a
  strict CSP (`default-src 'self'; script-src 'self' 'unsafe-inline'`),
  no external resources, and is in the system's language. S19 as s19:
  QR, address, PIN, Recebidos (last five, size); A new PIN; B stops and
  goes back. No network: S19 shows "Conecte o Wi-Fi" (plan 4's S33n
  look) and A tries again.

- [ ] **Step 1: Write the failing tests:** `binds_given_ip_only` (not
  `0.0.0.0`), `index_without_pin_ok_status_without_pin_401`,
  `upload_needs_pin`, `wrong_pin_delay_and_new_pin_after_five`,
  `traversal_names_cleaned` (`../../etc/passwd` → `passwd` refused by
  extension; `../a.mp3` → `a.mp3` in music), `unknown_category_refused`,
  `over_512_mib_refused_before_reading` (header only),
  `no_space_refused_before_reading`, `slow_client_dropped_and_part_removed`,
  `same_name_twice_gets_suffix`, `drop_closes_port`, `idle_stop_after_30_min`
  (test bind with 200 ms), `pin_never_in_logs`, `page_has_csp_and_no_external_urls`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test transfer`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS.
- [ ] **Step 5: Compare** `compare.sh s19`. Expected: 3 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.12: player Wi-Fi Transfer (S19; F026, F143)`.

---

### Task 14: Diagnóstico, sound test, backup and restore (S20)

**Files:**
- Create: `crates/archr-player/src/{diag.rs,backup.rs}`, `crates/archr-player/src/screens/diag.rs`
- Modify: `src/nav.rs` (`S20`), `src/screens/{mod.rs,options.rs}` (`Opt::Diagnostics` and `Opt::Backup` open S20), `src/fixture.rs`, `locales/*.toml`, version files
- Test: `crates/archr-player/tests/diag.rs`, `tests/backup.rs`

**Interfaces:**
- Consumes: `archr_ui::sysinfo::*`, `archr_ui::status::read_battery`, `lan::lan_ip`, `archr_osd::mini::SWITCH_FILE` semantics (prefs `mini_in_games`), libpulse server info, `zip`.
- Produces:
  ```rust
  // diag.rs
  pub enum MiniState { Active, SwitchOff, NotRunning }   // archr-osd in /proc/*/comm and the prefs switch
  pub struct Status { pub mini: MiniState, pub audio: Option<String>, pub wifi: Option<(String, IpAddr)>,
                      pub battery: Option<(u8, Option<f32>)>, pub cpu: Option<(u32, Option<f32>)>,
                      pub brightness: Option<u8>, pub free: Option<(u64, u64)> }
  pub fn read(root: &Path, prefs: &Prefs) -> Status;     // every field from the system or None ("—")
  pub fn audio_backend(server_name: &str) -> String;     // "PulseAudio (on PipeWire 1.4.2)" → "PipeWire"
  pub fn tone(rate: u32) -> Vec<i16>;                    // 1 s stereo: 0.5 s 440 Hz left, 0.5 s right, −12 dBFS, 10 ms fades
  // backup.rs
  pub const BACKUP_DIR: &str = "/storage/roms/backups/archer-player";
  pub const BACKUP_FILES: [&str; 9] = ["preferences.json", "settings.json", "favorites.cfg", "iptv-favorites.cfg",
      "radio-favorites.tsv", "radio-panel.json", "resume.json", "weather.json", "tuya-panel.json"];
  pub const BACKUP_DIRS: [&str; 3] = ["music/playlists", "radios", "iptv"];     // under /storage/roms, list files only
  pub const LIST_EXT: [&str; 7] = ["m3u", "m3u8", "pls", "xspf", "asx", "tsv", "txt"];
  pub const NEVER: [&str; 4] = ["keys.json", "tuya.json", "spotify", "cache"];
  pub const MAX_RESTORE_ENTRIES: usize = 512; pub const MAX_RESTORE_BYTES: u64 = 20 * 1024 * 1024;
  pub fn create(cfg: &Path, roms: &Path, out: &Path, now: SystemTime) -> io::Result<PathBuf>;  // archer-player-AAAAMMDD-HHMMSS.zip
  pub fn latest(out: &Path) -> Option<PathBuf>;
  pub enum RestoreError { None, TooMany, TooBig, Outside(String), Corrupt, Io(String) }
  pub fn restore(zip: &Path, cfg: &Path, roms: &Path) -> Result<u32, RestoreError>;  // only allowed names, each temp + rename
  ```
  S20 rows as s20 (Mini-Player, Áudio, Wi-Fi "SSID · IP", Bateria "87 %
  · 3,98 V", CPU "1296 MHz · 52 °C", Brilho, Espaço livre "21,4 de 58
  GB"), read on a worker when S20 opens and on "Atualizar". Buttons: Teste
  de som (plays `tone` through SDL mixer at the system volume), Atualizar,
  Criar backup (toast with the file name), Restaurar (asks "Restaurar o
  backup de <data>?" in s21b's dialog style, then reloads prefs, weather,
  favourites in place; the daemon reads `resume.json` at its next start —
  ledger). Restore never touches keys, Tuya or Spotify files.

- [ ] **Step 1: Write the failing tests:** diag `fields_from_fake_tree`
  (fake `/sys`, `/proc`: 87 %, 3.98 V, 1296 MHz, 52 °C, 80 %),
  `missing_values_are_none_not_zero`, `audio_backend_names`,
  `mini_states`, `tone_length_and_peak`; backup `create_has_only_listed_files`,
  `never_contains_secrets` (keys.json and tuya.json present in cfg: not
  in the zip), `restore_refuses_traversal_and_unlisted`, `restore_caps_entries_and_size`,
  `restore_round_trip`, `latest_by_name`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test diag --test backup`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS (`options` tests: no `player.soon` left for these rows).
- [ ] **Step 5: Compare** `compare.sh s20`. Expected: 3 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.13: player diagnostics and backup (S20; F027, F144, F145)`.

---

### Task 15: Tuya OpenAPI in the daemon — after Task 1's Tuya answer

**Files:**
- Create: `crates/archr-playerd/src/tuya/{mod.rs,sign.rs,api.rs}`
- Modify: `crates/archr-playerd/Cargo.toml` (`hmac = "0.12"`, `sha2`, `archr-scraper`), `src/{lib.rs,server.rs,main.rs}`, `crates/archr-player-proto/src/lib.rs`, `tests/proto.rs`, `docs/arch-player/api.md`, version files
- Test: `crates/archr-playerd/tests/tuya.rs`, fixtures `tests/fixtures/tuya/*.json` (recorded with Douglas's project, ids/names replaced, no secret)

**Interfaces:**
- Produces:
  ```rust
  // archr_playerd::tuya
  pub enum Region { Us, UsEast, Eu, EuWest, Cn, In }  impl Region { pub fn host(self) -> &'static str; pub fn parse(s: &str) -> Option<Self>; }
  pub struct Creds { pub access_id: String, pub secret: Secret, pub region: Region }
  pub const TUYA_PATH: &str = "/storage/.config/arch-player/tuya.json";     // creds + tokens, 0600
  pub const PANEL_PATH: &str = "/storage/.config/arch-player/tuya-panel.json"; // hidden ids (F122), not secret
  pub const MAX_DEVICES: usize = 48; pub const RENEW_BEFORE: Duration = Duration::from_secs(60);
  pub const LIST_TTL: Duration = Duration::from_secs(30);
  pub fn sign(c: &Creds, access_token: Option<&str>, t_ms: u64, nonce: &str, method: &str, path_query: &str, body: &[u8]) -> String;
      // HMAC-SHA256 hex upper of client_id + [access_token] + t + nonce + (method \n sha256(body) \n \n path_query)
  pub enum Category { Light, Plug, Climate, Sensor, Other }
  pub fn classify(tuya_category: &str) -> Category;   // KPlayer's lists (paridade 2.9)
  pub struct Device { pub id: String, pub name: String, pub room: String, pub category: Category, pub online: bool,
                      pub power_code: Option<String>, pub on: Option<bool>, pub bright: Option<u16>, pub color_temp: Option<u16>,
                      pub ac_set: Option<u8>, pub ac_now: Option<i16>, pub countdown: Option<u32>, pub sensor: Option<String> }
  pub enum Set { Power(bool), Bright(u16), ColorTemp(u16), AcTemp(u8), Timer(u32) }
  pub fn commands(d: &Device, s: Set) -> Option<serde_json::Value>;   // codes: switch_led/switch_1/switch/Power/power (detected),
      // bright_value_v2 100..=1000 step 100, temp_value_v2 0..=1000, temp_set 16..=30, countdown_1 0/900/1800/3600/7200
  pub enum TuyaError { NoCreds, BadCreds, NotLinked, Expired, Quota, Network, Api(i64) }
  pub struct Session { /* creds, token, KeyedHttp */ }
  impl Session { pub fn devices(&mut self, cancel: &AtomicBool) -> Result<Vec<Device>, TuyaError>;
                 pub fn set(&mut self, id: &str, s: Set, cancel: &AtomicBool) -> Result<(), TuyaError>; }
  // proto (serde(default), skipped when empty)
  pub struct TuyaRow { pub id: String, pub name: String, pub room: String, pub category: TuyaCategory, pub online: bool,
                       pub on: Option<bool>, pub bright: Option<u16>, pub color_temp: Option<u16>, pub ac_set: Option<u8>,
                       pub countdown: Option<u32>, pub hidden: bool, pub state: String /* "80%", "23 °C" */ }
  pub enum Command { /* existing */ TuyaList { refresh: bool }, TuyaSet { id: String, set: TuyaSet }, TuyaForget }
  pub struct Snapshot { /* existing */ pub tuya: Option<TuyaInfo> }   // TuyaInfo { state: TuyaState, rows: Vec<TuyaRow> }
  pub enum TuyaState { NotLinked, Loading, Ready, Failed(TuyaFail) }
  ```
  Endpoints (Step 1 confirms each against Tuya's docs and the recording):
  `GET /v1.0/token?grant_type=1`, `GET /v1.0/token/{refresh_token}`,
  `GET /v2.0/cloud/thing/device?page_size=20` (paged to `MAX_DEVICES`),
  `GET /v1.0/iot-03/devices/{id}/status`, `POST /v1.0/iot-03/devices/{id}/commands`.
  The daemon owns the only `Session` (worker thread, never the socket
  loop); token renewed `RENEW_BEFORE` the end or on codes 1010/1011,
  one renewal at a time; `tuya.json` rewritten after each renewal.
  `TuyaForget` deletes `tuya.json` (S18a's R2 "Sair da conta"). Nothing
  Tuya runs while no app or card asked within `LIST_TTL` (no polling with
  everything closed).

- [ ] **Step 1: Record** with Douglas's Tuya project (Access ID/Secret
  from `~/.archr/credentials.env` read with `sed`): token, device list,
  status of a light, a plug and the A/C if present, one command, an
  expired token, a wrong secret. Replace ids, names, `uid`, IP fields;
  grep fixtures for the secret and token prefixes: nothing. Ledger.
- [ ] **Step 2: Write the failing tests:** `sign_matches_tuya_doc_example`
  (the worked example of Tuya's signing page), `classify_kplayer_lists`,
  `power_code_detected`, `commands_ranges_clamped` (bright 1050 → 1000,
  AcTemp 31 → 30, Timer 600 → None), `devices_cap_48`,
  `token_renewed_before_expiry_once` (two concurrent `set`s → one renewal),
  `code_1010_renews_and_retries_once`, `bad_secret_maps_bad_creds`,
  `trial_expired_maps_expired`, `no_secret_in_logs_or_debug`,
  `forget_removes_file`, proto `tuya_on_the_wire`, `old_snapshot_decodes_without_tuya`.
- [ ] **Step 3: Run** `$C cargo test -p archr-playerd --test tuya && $C cargo test -p archr-player-proto`. Expected: FAIL.
- [ ] **Step 4: Implement.**
- [ ] **Step 5: Run** `$C cargo test -p archr-playerd && $C cargo test -p archr-player-proto`. Expected: PASS.
- [ ] **Step 6: Commit** `0.17.14: playerd Tuya OpenAPI session (F117-F121)`.

---

### Task 16: Casa Smart screens (S18a, S18b, S18c, S18d) and the home card

**Files:**
- Create: `crates/archr-player/src/screens/smart.rs`
- Modify: `src/nav.rs` (`S18a`, `S18b`, `S18c`, `S18d`), `src/screens/{mod.rs,home.rs}`, `src/fixture.rs` (the mock-up's DEV list), `locales/*.toml`, version files
- Test: `crates/archr-player/tests/smart.rs`

**Interfaces:**
- Consumes: proto `TuyaList`, `TuyaSet`, `TuyaForget`, `Snapshot.tuya` (Task 15); pair `Form::Tuya` (Task 2); `PANEL_PATH`.
- Produces: `SmartScreen` (S18a grid; S18b device), `SmartLink` (S18c
  credentials by the phone or keyboard, writes `tuya.json` 0600 through
  `tuya::Creds`; S18d waits for the first device list, every 3 s, at
  most 10 min); `home::card_target(Card::SmartHome) == Some(S18a)`
  (S18c when `NotLinked`). Controls (`smart`): D-pad grid (3 columns, 2 on
  square); A toggles power; X device settings (S18b; with no devices S18c);
  Y refresh; L1/R1 filter (Todos, Luzes, Tomadas, Clima, Sensores); L2
  S18c; R2 asks "Sair da conta?" then `TuyaForget`; B back. (`device`):
  rows Ligada, Brilho (A/C: Temperatura 16-30), Cor da luz (temperature
  of colour), Desligar em (0, 15, 30, 60, 120 min), Mostrar no
  Mini-Player (F122, saved in `PANEL_PATH`); Left/Right adjust; rows the
  device lacks are hidden. A command shows its new state at once and
  reverts with a toast if the daemon reports failure.

- [ ] **Step 1: Write the failing tests:** `home_card_opens_s18a_or_s18c`,
  `filters_by_category`, `a_toggles_power_via_daemon`, `optimistic_state_reverts_on_failure`,
  `device_rows_follow_capabilities`, `brightness_steps_of_10_percent`,
  `timer_values_cycle`, `hide_in_mini_player_saved`, `r2_forgets_after_confirm`,
  `link_page_writes_tuya_json_0600`, `s18d_waits_and_opens_s18a_when_devices_arrive`,
  `expired_trial_message`.
- [ ] **Step 2: Run** `$C cargo test -p archr-player --test smart`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-player`. Expected: PASS (`phase6_cards_toast_soon` deleted: no home card toasts now; any `player.soon` use left in `crates/archr-player/src` is listed in the ledger with its reason).
- [ ] **Step 5: Compare** `compare.sh s18`. Expected: 12 pairs match; ledger.
- [ ] **Step 6: Commit** `0.17.15: player Casa Smart (S18a-S18d; F025, F118, F119, F122)`.

---

### Task 17: Mini-player Casa panel (S24c)

**Files:**
- Create: `crates/archr-osd/src/tuya_panel.rs`
- Modify: `crates/archr-osd/src/{mini.rs,main.rs}` (register the provider: `MiniRow::TuyaMenu`, `Panel::Tuya`), version files
- Test: `crates/archr-osd/src/tuya_panel.rs` (unit tests), `crates/archr-osd/tests/` capture of s24c if the crate has capture tests (as plan 3 Task 19 did for S24b)

**Interfaces:**
- Consumes: proto `TuyaList`, `TuyaSet`, `Snapshot.tuya` (`hidden` rows left out), plan 3's `PanelProvider`.
- Produces: `pub struct TuyaPanel` implementing `PanelProvider`; rows as
  s24c (device rows with a toggle, Atualizar, Ocultar painel); controls
  `miniTuya`: Up/Down, A toggles, Y refresh, B back to the Player panel.
  The Casa tab and the Player panel's "Casa Smart" row exist only when
  `Snapshot.tuya` is `Ready` with at least one visible device.

- [ ] **Step 1: Write the failing tests:** `panel_absent_when_not_linked`,
  `hidden_devices_left_out`, `a_sends_tuya_set_power`, `y_sends_refresh`,
  `b_returns_to_player_panel`, `rows_cap_fit_the_card` (six device rows
  at 640x480, as s24c).
- [ ] **Step 2: Run** `$C cargo test -p archr-osd tuya_panel`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `$C cargo test -p archr-osd`. Expected: PASS.
- [ ] **Step 5: Compare** the s24c capture with `png/s24c-mini-casa-*.png` at three sizes. Expected: match; ledger.
- [ ] **Step 6: Commit** `0.17.16: osd mini-player Casa panel (S24c; F138)`.

---

### Task 18: Packaging, console measures, parity, owner's checklist

**Files:**
- Modify (ap-pkg worktree): `projects/ArchR/packages/multimedia/arch-player/package.mk` (`PKG_DEPENDS_TARGET` + `p7zip`; `CREDITS` gains Agência Brasil, DW, API-Football, Tuya, Open-Meteo lines)
- Create: `docs/arch-player/medidas-plano5.md`, `tools/arch-player/test_parity_plan5.sh`
- Modify: `docs/arch-player/paridade.md`, `teste.md`, `raw/ledger-plan5.md`, `docs/arch-player/api.md`, `tools/arch-player/bench-player.sh` (cases: home start, S16a on a 4096-entry folder, S13a/S14a open)

**Interfaces:**
- Produces: `test_parity_plan5.sh` checks F019-F023, F025-F027,
  F107-F134 (F130/F131 `replaced`), F138, F143-F145, S13-S16, S18-S20:
  each `done` with a console in the evidence, `replaced` as Task 1 wrote,
  or `doing` with a reason in `ledger-plan5.md`; no other row changes.

- [ ] **Step 1: Write the failing check** `test_parity_plan5.sh` (same structure as `test_parity_plan3.sh`, BASE = this plan's first commit). Run it. Expected: FAIL (rows `todo`).
- [ ] **Step 2: Build** both packages (RK3326, RK3562) under `$C` with the
  package's features. Expected: two `.pkg.tar.zst`; `7z` present in the
  image or pulled by the dependency (check `pacman -Qi p7zip` on .14/.16).
- [ ] **Step 3: Measure the old package first** on .14 and .16 (no
  buttons, `bench-player.sh`): app start to the home, home ms/frame, plan
  2-4 rows; then install the new one (backup in `/storage/ap/`, rollback
  in teste.md) and measure the same rows, then old again, then new
  (interleaved, two rounds). Add: S16a with 4096 entries (ms/frame),
  S13a/S14a/S15c open time, a 600 MB copy (MB/s against `cp` on the
  console), Wi-Fi Transfer of a 200 MB file from the PC (MB/s against
  `scp`), app/daemon/`archr-osd` RSS every minute for 20 min with S13a,
  S14a, S16a opened in turn and radio playing, then 20 min app closed.
  A row worse than its reference is a stop: ledger, tell Douglas.
- [ ] **Step 4: Security checks on the consoles:** `ss -ltnp` with S19
  open (only the LAN address, one port) and closed (nothing);
  `ps -eo args` during a scores refresh, a Tuya command and a password
  extraction (no secret); `stat -c %a` of `keys.json` and `tuya.json`
  (600); `journalctl --user` and the player log grepped for the keys
  (nothing); `archr-report` zip listing (no arch-player config file).
- [ ] **Step 5: Owner's checklist** in `teste.md` (section "Plano 5",
  numbered after plan 4's last row): news filters, reader, a video
  article; scores with Douglas's key (filters, a live match's tabs);
  weather by IP and by typed city; Casa Smart linking from the phone, a
  light on/off, brightness, timer, hide in mini-player, S24c over a game;
  Arquivos: copy/move/delete/rename/new folder/zip/extract with password,
  shortcuts, hidden files, media list, a script with and without the
  mini-player; Wi-Fi Transfer from a phone (each category, wrong PIN);
  Diagnóstico values against the system (battery, CPU, Wi-Fi), sound
  test, backup then restore.
- [ ] **Step 6: Evidence.** Rows seen working → `done` "2026-MM-DD
  .14/.16: ..."; others `doing` with the ledger reason. Run `bash tools/arch-player/test_parity_plan5.sh && python3 tools/arch-player/check_parity.py docs/arch-player/paridade.md`. Expected: both exit 0.
- [ ] **Step 7: Compare board** for Douglas (captures and console photos
  beside every mock-up of this plan) as an artifact; Telegram link only
  after it is live.
- [ ] **Step 8: Commit** (two repositories):
  ```bash
  git -C /media/disco-local/ArchR/archr-launcher add docs/arch-player tools/arch-player
  git -C /media/disco-local/ArchR/archr-launcher commit -m "docs(player): plan 5 measures, parity and owner's checklist"
  git -C /home/douglas/archr-build/ap-pkg add projects/ArchR/packages/multimedia/arch-player
  git -C /home/douglas/archr-build/ap-pkg commit -m "arch-player: plan 5 dependencies and credits (test only)"
  ```
  Nothing to repo-stable without Douglas; when he asks for an update,
  the site changelog rule of `CLAUDE.md` applies.
- [ ] **Step 9: Graph and vault.** `graphify update /media/disco-local/ArchR` and `graphify export obsidian --graph graphify-out/graph.json --dir archr-vault`.

---

## Left for later plans

- Phase 7: replacing gmu and mpv in the `music` and `mplayer` systems,
  docs, site, changelog, update.
- KPlayer features newer than v2.2.1 (podcasts, YouTube) are not in the
  parity inventory and are not planned.
