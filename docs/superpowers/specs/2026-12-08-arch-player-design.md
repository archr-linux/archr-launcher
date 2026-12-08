# Arch Player: design

Date: 2026-12-08. Owner: Douglas. Status: draft for approval.

## Intent and why

Arch R plays music with gmu and video with mpv, two programs with their own
looks, no library, no radio, no IPTV. KPlayer (kaiaum01, GPL-2.0, C + SDL2 +
libVLC) is a handheld media centre that users of R36S-class consoles like:
music library with covers and lyrics, video, internet radio, IPTV with EPG,
news, weather, football scores, smart-home control, a file manager with PDF
reader and text editor, and a mini-player over games. Its author did not
answer our request for an Arch R edition (KPlayer issue #2), and on Arch R it
crashes (its own libVLC looks for Debian plugin paths).

Douglas decided (08/12/2026) to recreate it in Rust as Arch R's own player,
named **Arch Player**, and to replace gmu and mpv with it.

Success: a person on an R36S, an R36 Plus (720x720) or an RG43V PRO can do
everything KPlayer does, with the controller only, in an app that looks like
part of Arch R and like Apple's Music/TV apps on macOS 27, and nothing is
slower than gmu/mpv today.

## Goals

- **Parity:** every feature of KPlayer v2.2.1 is present. The checklist is
  `/home/douglas/archr-build/tmp/archr-player/inventario-kplayer.md`
  (F001-F167, screens S00-S24, 54 options), to be copied into this repo as
  `docs/arch-player/paridade.md`. Each item is marked done only after it was
  seen working on a console.
- **Look:** Arch R's design language, aiming at the Apple Music/TV apps of
  macOS 27. Easy with a controller, the way KPlayer handles it (D-pad lists,
  shoulder buttons for tabs, START play/pause, SELECT options).
- **Every resolution flawless:** 640x480, 720x720 and 1024x768 (and the
  launcher's other supported sizes). No tiny text, no misaligned or clipped
  controls. Every screen gets a mockup approved by Douglas before it is
  coded (project rule: an approved mockup is a contract, the capture is
  compared with it before publishing).
- **System themes and languages:** the player follows the launcher's theme
  (store themes included) and the language set in Settings.
- **Improvements allowed:** e.g. real audio-reactive visualizers (KPlayer's
  are synthetic, seeded by the title), full translations (KPlayer issue #3).

## Non-goals

- Tracking KPlayer upstream. We keep the GPL-2.0 licence and credit
  kaiaum01 and KPlayer in the about screen, the README and the package.
- KPlayer's Web preview (React/server.ts) and Android app.

## Anti-goals (a failure even if it works)

- Shipping any pirate or unlicensed source: Saimo channel/movie catalogues
  (`canais-saimo.pages.dev`, `filmes-saimo.pages.dev`), the Ramys list, or
  restreams on loose IPs.
- The adult module reachable without consent.
- Writing to `/etc` or using `LD_PRELOAD` (KPlayer's `system_inject.py`).
- Video slower than mpv with hardware decoding; leaks (every cache
  bounded); a crash in the player taking the launcher down.

## Decided by Douglas

1. Recreate in Rust (not keep the C code). Name: Arch Player.
2. No KPlayer feature may be removed. Exceptions he made: KPlayer's 14
   themes (and 4 secret themes/layouts) are replaced by the system themes;
   languages are the system's.
3. No pirate URLs. Free-to-air channels with the broadcaster's own stream
   URL may ship.
4. Adult module stays, off by default; it turns on only after a consent
   screen and an 18+ declaration, like the Itch.io module.
5. `system_inject.py` is replaced by normal packaging.
6. Architecture B (below).

## Approaches considered

- **A. One program, like KPlayer.** Simple, but music stops or must hide a
  leftover process when the app closes, and the mini-player is a hack.
- **B. Playback service + app + overlay (chosen).** A playback daemon owns
  audio/video, queue, radio, IPTV and smart-home state; the app is only UI
  and sends commands; the L3+R3 mini-player lives in `archr-osd`, which
  already draws over the launcher and games (wlr-layer-shell). Music keeps
  playing when the app closes; the launcher can show "now playing".
- **C. Inside the launcher.** Opens instantly, but the launcher grows (it
  already nears 700 MB with cover lists) and a player bug takes it down.

## Architecture (B)

All in the `archr-launcher` workspace, so the UI reuses `archr-ui`
(rendering, theme, fonts, input, i18n, layout per resolution):

- `crates/archr-playerd`: systemd user-session service (started with the
  sway session, like `archr-osd`). Owns libmpv (hardware decoding, PipeWire
  output), the play queue, playlists, radio/IPTV streams, sleep timer,
  equalizer, Tuya session, resume positions. Local socket API (JSON lines,
  same style as `archr-osd send`), plus MPRIS on D-Bus if cheap. Audio-only
  playback never needs the app.
- `crates/archr-player`: the Arch Player app (SDL2 via `archr-ui`). Screens,
  library scan/index, network features (radio directory, IPTV/EPG, news,
  weather, scores, Tuya), file manager, PDF reader, text editor, Wi-Fi
  transfer, diagnostics/backup, onboarding. Talks to the daemon.
- `crates/archr-osd`: gains the mini-player card (Player, Radio and Tuya
  panels) toggled by L3+R3 over anything.
- Launcher: the `music` and `mplayer` systems start the app (new
  `start_archplayer.sh` replacing `start_gmu.sh` / `start_mplayer.sh`, via
  `runemu.sh`); `archr-game-save-exit` treats it like gmu today.
- Package: `packages/multimedia/arch-player` (or built with the launcher
  package), depends on mpv (libmpv), and on the tools some features need
  (PDF rendering, 7-Zip) packaged in the system instead of downloaded.

## Feature mapping (deviations from KPlayer only)

Everything not listed here is reproduced as the inventory describes it.

- **IPTV:** keeps all views and the "user IPTV" source (user M3U/URL, user
  responsibility). Built-in list: only broadcaster-published free streams
  (tested 08/12/2026: TV Câmara, TV Cultura, Rádio Câmara, France 24 EN/FR,
  DW, NASA TV), reviewed each release. Saimo and Ramys sources removed.
- **Movies & Series:** the screens and features stay, fed only by catalogues
  the user adds (see open question 1).
- **Adult module:** same features, gated by consent + 18+ (persisted), plus
  KPlayer's PIN.
- **Mini-player:** same panels and controls, drawn by `archr-osd` instead of
  `LD_PRELOAD`/`/dev/fb0`.
- **Updater:** KPlayer updates itself from GitHub; Arch Player updates with
  the system (repo-stable). The "check for updates" option opens the
  system's Updates screen. (Call: equivalent function, safer, no unsigned
  zips.)
- **Themes:** system themes; the player's colours come from the theme.
- **Languages:** the system's (today en, es, pt_BR, ru, de, zh_CN; KPlayer
  also had French, which comes in only if the system gains it).
- **Visualizers:** the 10 styles keep their names and looks, driven by the
  real audio spectrum (improvement).
- **Football scores (ESPN internal API), smart home (Home Assistant's
  public Tuya client id), news (user's NewsData key + RSS), weather
  (Open-Meteo):** kept as in KPlayer.

## Constraints

- Never slower: measure gmu/mpv first (start time, CPU during playback, RSS,
  video frame drops on the .14 and .16) and compare before replacing.
- Memory: every cache bounded; RSS watched for 20 min on the consoles before
  publishing.
- Launcher rules apply: SemVer bump on each change, `cargo fmt` only on the
  touched files, docs updated, changelog entry per published update.
- Controller only (no touch, no keyboard); on-screen keyboard from
  `archr-ui`.

## Phases

1. Parity checklist into the repo; baseline measurements of gmu/mpv.
2. Spike: libmpv video inside the SDL/`archr-ui` window on RK3326 (GLES,
   panfrost and libmali) and RK3562, measured against mpv. Decides how video
   is presented.
3. Mockups of every screen at 640x480, 720x720 and 1024x768, approved by
   Douglas.
4. `archr-playerd` + music + video + library + mini-player.
5. Radio, IPTV/EPG, adult gate, playlists, options, onboarding.
6. News, weather, scores, smart home, file manager, PDF, editor, Wi-Fi
   transfer, diagnostics/backup.
7. Replace gmu and mpv in the systems, docs, site, changelog, update.

## Calls made after the builder check (Claude's, for Douglas to check)

- **Mini-player input over games:** `archr-osd` reads the pads with evdev
  without grabbing; on L3+R3 it opens the card and grabs the pad
  (`EVIOCGRAB`) so the game does not see the navigation, and releases it on
  close. It works over any Wayland client; games that bypass sway (direct
  DRM) are listed during the spike.
- **Audio policy:** music and radio keep playing when a game starts (that is
  what the mini-player over games is for); video and IPTV stop when the app
  is left. One daemon per session; the VPU is used by one video at a time.
- **Scope of "replace gmu and mpv":** the `music` and `mplayer` systems move
  to Arch Player; gmu leaves the image once parity is reached; mpv stays as
  libmpv and for its other callers (ports, scripts, the launcher's own
  previews). The launcher's theme music is not gmu and is unchanged.
- **Video path:** libmpv render API on GLES inside the app window if the
  spike shows it is at least as fast as mpv today; otherwise mpv's own
  Wayland surface under the app's controls. Failing the "never slower" gate
  blocks replacing mpv (music can still move first).
- **Equalizer:** same 18 preset names and curves as VLC's, applied with
  libmpv's audio filters. Covers and tags read from every format (FLAC, OGG,
  M4A too): improvement over KPlayer's ID3-only reading.
- **Grey-zone services** (ESPN scores, Tuya via Home Assistant's client id,
  IP-API): kept as in KPlayer, because no feature may be removed; each has a
  clear error state if the service changes.
- **PDF and archives:** MuPDF (library) for PDF and 7-Zip packaged in the
  system; both only loaded when those screens open.
- **Licence:** KPlayer is GPL-2.0 and the launcher GPL-2.0-or-later, so its
  logic may be ported directly; its code is used as the specification, with
  credit to kaiaum01.

## Open questions for Douglas

1. Movies & Series: with the pirate catalogue gone, ship the module fed only
   by user-added sources (empty until the user adds one), or also offer
   public-domain catalogues (e.g. Internet Archive feature films)?
2. iptv-org's public lists (community-curated, mixed legality): offer them as
   an optional source the user turns on, or leave them out?

Until he answers, the default is: both offered as optional sources, off by
default, turned on by the user.
