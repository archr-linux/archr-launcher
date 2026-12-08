# Arch Player, plan 1 (phases 1-3): parity, baseline, video spike, mockups

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lock what Arch Player must do (parity list), what it must beat
(gmu/mpv numbers), how video will be shown (measured spike), and how every
screen looks (mockups approved by Douglas), before any product code.

**Architecture:** Docs and tools only, plus one throwaway spike binary and a
packaging change (libmpv). Product crates (`archr-playerd`, `archr-player`,
mini-player in `archr-osd`) come in plan 2, written from what this plan
produces.

**Tech Stack:** Markdown, bash, Python 3 (host checks), Rust + sdl2 0.38 +
libmpv render API (spike), mpv 0.38 meson build, HTML mockup board.

**Spec:** `docs/superpowers/specs/2026-12-08-arch-player-design.md`
(approved by Douglas 08/12/2026 10:57). Inventory:
`/home/douglas/archr-build/tmp/archr-player/inventario-kplayer.md`.

## Global Constraints

- No KPlayer feature may be removed; exceptions only: system themes replace
  KPlayer's themes, system languages replace KPlayer's.
- No pirate URLs anywhere (Saimo, Ramys, restreams on loose IPs).
- Never slower than gmu/mpv today; every cache bounded.
- Screens: 640x480, 720x720, 1024x768; no tiny text, nothing clipped.
- Every screen mocked up and approved before it is coded; approved mockup is
  a contract. No explanatory text inside mockups.
- Console tests: mute first (`wpctl set-mute @DEFAULT_AUDIO_SINK@ 1`), backup
  and rollback, never inject button presses, test consoles .14 (640x480) and
  .16 (1024x768) over SSH.
- Commits: no AI attribution; `cargo fmt` only on touched files, never
  `cargo fmt -p`.

## Review Focus

- A parity item without a status or with a status but no evidence: the
  checker must reject both (Task 1 test).
- Baseline taken with sound on or with a background load running (the
  battload test made the .10 hot today): the bench must check that no
  battload/battlog service runs and that the sink is muted (Task 2).
- libmpv enabled but the `mpv` binary behaving differently (hwdec, wayland):
  Task 3 re-runs the mpv baseline with the new package.
- Spike measured only on one GPU driver: RK3326 has panfrost and libmali;
  Task 4 must measure both and the RK3562.
- A mockup that fits 640x480 but clips at 720x720 (square) or looks sparse
  at 1024x768: Task 5 requires all three per screen.

---

### Task 1: Parity checklist in the repo

**Files:**
- Create: `docs/arch-player/paridade.md` (from the inventory: sections 1-7
  kept, plus a status table)
- Create: `tools/arch-player/check_parity.py`
- Test: `tools/arch-player/test_check_parity.py`

**Interfaces:**
- Produces: `docs/arch-player/paridade.md` with a table
  `| ID | Feature | Screen | Status | Evidence |`, one row per F001-F167 and
  per screen S00-S24; Status in {`todo`, `doing`, `done`, `replaced`};
  `replaced` only for the two decided exceptions (themes, languages) and the
  spec's mapped deviations (updater → system updates, mini-player → archr-osd,
  pirate sources → public-domain/user sources). `done` and `replaced` need a
  non-empty Evidence cell.
- Produces: `check_parity.py PATH` exit 0 when valid, 1 with one line per
  problem.

- [ ] **Step 1: Write the failing tests** in `test_check_parity.py`
  (pytest, temp files): `test_accepts_valid_table`,
  `test_rejects_missing_id` (F001..F167 must all exist),
  `test_rejects_unknown_status`, `test_rejects_done_without_evidence`,
  `test_rejects_replaced_without_evidence`.
- [ ] **Step 2:** Run `python3 -m pytest tools/arch-player -q`; expected 5
  failures (module missing).
- [ ] **Step 3:** Implement `check_parity.py` (parse the markdown table,
  stdlib only).
- [ ] **Step 4:** Write `paridade.md`: copy the inventory, add the table with
  every ID `todo`, and the deviations marked `replaced` with the spec section
  as evidence. Run `python3 tools/arch-player/check_parity.py
  docs/arch-player/paridade.md`; expected exit 0. Run the tests; expected
  5 passed.
- [ ] **Step 5:** Commit `docs: Arch Player parity checklist`.

### Task 2: Baseline of gmu and mpv on the consoles

**Files:**
- Create: `tools/arch-player/bench-baseline.sh`
- Create: `docs/arch-player/baseline.md`

**Interfaces:**
- Produces: `bench-baseline.sh HOST` (SSH as root, password from
  `SSHPASS`), prints one line per measure:
  `<host> <player> <case> start_ms=<n> cpu_pct=<n> rss_mb=<n> drops=<n>`.
- Produces: `baseline.md`, a table per console (.14, .16) used as the
  "never slower" gate in plan 2.

Cases (media files copied to `/storage/roms/mplayer/bench/` by the script,
from `tools/arch-player/media/`, generated with ffmpeg on the host: 60 s
MP3 320k, 60 s FLAC, 60 s H.264 480p 30 fps, 60 s H.264 720p 30 fps,
60 s H.265 720p): start = time from launch to first audio/first frame
(mpv `--term-playing-msg`, gmu log), CPU and RSS averaged over 30 s from
`/proc`, drops from mpv `--term-status-msg=${frame-drop-count}`.

- [ ] **Step 1:** Write the script; preflight in it: refuse to run if
  `systemctl is-active battload battlog` reports active on the host, mute
  the sink before and unmute after (trap).
- [ ] **Step 2:** Run on .14 and .16, 3 runs each; expected: one line per
  case per run, no refusal.
- [ ] **Step 3:** Write `baseline.md` with medians; commit
  `docs: Arch Player baseline (gmu, mpv)`.

### Task 3: libmpv in the system mpv package

Repo: `/media/disco-local/ArchR/distribution` (branch `feat/vulkan-3.1`) and
the RK3562 tree `/home/douglas/archr-build/rk3562` (commit stays local).

**Files:**
- Modify: `projects/ArchR/packages/multimedia/mpv/package.mk` (add
  `-Dlibmpv=true` to `PKG_MESON_OPTS_TARGET`, bump `PKG_REV`), both trees.

**Interfaces:**
- Produces: `/usr/lib/libmpv.so.2`, `/usr/include/mpv/{client,render,render_gl}.h`
  and `mpv.pc` in the sysroot for plan 2's crates.

- [ ] **Step 1:** Build with `flock -o /tmp/archr-build.lock systemd-run
  --user --scope -q -p MemoryMax=20G make docker-package PACKAGE=mpv
  DEVICE=RK3326`, then `rm -f .env`; expected `libmpv.so.2` in
  `build.ArchR-RK3326.aarch64/install_pkg/mpv-*/usr/lib/`. Same for RK3562.
- [ ] **Step 2:** Install on .14 and .16 with backup of the old package
  (`/storage/backup-player/`), re-run Task 2's mpv cases; expected: numbers
  within the run-to-run spread of the baseline (no regression from the
  shared library build).
- [ ] **Step 3:** Commit `mpv: build libmpv (Arch Player)` in both trees
  (push only the RK3326 tree). Not published as an update in this plan.

### Task 4: Video spike (throwaway)

**Files:**
- Create: `spikes/arch-player-video/` (own `Cargo.toml`, not a workspace
  member; deleted or kept out of the build after the decision)
- Create: `docs/arch-player/spike-video.md`

**Interfaces:**
- Consumes: Task 3's libmpv.
- Produces: `spike-video.md` with the decision: path A (libmpv render API on
  GLES inside the SDL window, controls drawn by the app) or path B (mpv's
  own Wayland surface, app controls as an overlay), with numbers.

The spike opens an SDL2 window with a GLES 2/3 context (as `archr-ui` does),
creates `mpv_render_context` with `MPV_RENDER_API_TYPE_OPENGL` and
`SDL_GL_GetProcAddress`, plays a file with `hwdec=auto-safe`, and draws a
rectangle over the video each frame (stand-in for controls). Path B is the
plain `mpv` binary with the same file.

- [ ] **Step 1:** Build for aarch64 against the RK3326 sysroot; run both
  paths on .14 with libmali, on .14 with panfrost (GPU driver switch per
  `/usr/bin/gpudriver`, restore after), and on .16; Task 2's video cases.
- [ ] **Step 2:** Record start, CPU, RSS, drops, and whether hwdec engaged
  (mpv log `Using hardware decoding`). Expected output: a filled table and a
  decision line; path A only if it is at least as good as path B in every
  case on every driver.
- [ ] **Step 3:** Commit `docs: Arch Player video spike` (the spike code in
  the same commit, under `spikes/`).

### Task 5: Mockups of every screen, three resolutions

**Files:**
- Create: `docs/arch-player/maquetes/` (the generator and PNG exports)
- Board: a new Arch Player page on the mockup board (artifact, owner
  Douglas), one section per screen, 640x480 / 720x720 / 1024x768 side by
  side.

Screens: the inventory's S00-S24 mapped to Arch Player (splash, welcome,
terms, consent screens incl. 18+, tutorial, what's new, home, library and
sub-views, music player with visualizer and lyrics, video player OSD,
options (9 sections), radio, IPTV (5 views), news + reader, scores + match,
weather (3 views), files (5 views, 9 modals), screensaver, smart home
(4 views), Wi-Fi transfer, diagnostics/backup, saved playlists, PIN modal,
on-screen keyboard, mini-player card (Player, Radio, Tuya panels) over a
game). Style: Arch R theme colours (default theme), Apple Music/TV macOS 27
look, controller hints in the footer, no explanatory text.

- [ ] **Step 1:** Write the generator (same approach as the existing board:
  HTML/SVG at the exact pixel sizes, theme tokens from the launcher's
  default theme, real fonts) and render every screen at the three sizes.
- [ ] **Step 2:** Self-check each PNG: no text under 14 px at 640x480
  (scale up proportionally), nothing clipped, focus visible, footer hints
  match the controls table (inventory section 3). Expected: 0 issues listed.
- [ ] **Step 3:** Publish the board page, send Douglas the link on Telegram,
  and resolve his comments until he approves every screen.
- [ ] **Step 4:** Commit `docs: Arch Player mockups (approved)` with the
  generator and the exports; mark each approved screen in `paridade.md`
  Evidence column as `mockup approved <date>` (status stays `todo`).

## After this plan

Plan 2 (written from `paridade.md`, `baseline.md`, `spike-video.md` and the
approved mockups): `archr-playerd`, the app's music/video/library, the
mini-player in `archr-osd`. Plans 3-4: the remaining features, then the
switch of the `music`/`mplayer` systems and the update.
