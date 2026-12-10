# Arch Player, plan 2: measurements

## S08e, visualizer (Task 12)

### Analysis cost (FFT + bands + peaks + beat), per 1/30 s of audio

Measured 2026-12-09 on the PC (release build, AMD Ryzen 9 5900X): one
`Spectrum::push` of 735 samples (1024-point real FFT through a 512-point
complex transform, 32 bands, peaks, kick detector) takes 5.0 µs (p50 over
20 x 1000 pushes; min 4.9, max 5.9). It runs on the capture thread, 30
times a second, never in the frame.

Estimate for the RK3326 (Cortex-A35, in-order, 1.3-1.5 GHz): 15-25 x the
PC's time (about 3 x for the clock, 5-8 x for the narrow in-order core),
so 75-125 µs per push and 2-4 ms of CPU per second, about 0.3 % of one
core. To be replaced by the console numbers below.

### On the consoles (pending)

Step 5 of Task 12: with music playing, ms/frame p50/p95 of S08e for each
style (`ARCH_PLAYER_FRAMES=1`) and the app's CPU, on .14 (libmali and
panfrost) and .16. A style whose p95 exceeds 33 ms on the .14 gets fewer
particles, not a lower frame rate.

| Style | .14 libmali p95 | .14 panfrost p95 | .16 p95 | app CPU |
|---|---|---|---|---|
| 1 Barras e Ondas | | | | |
| 2 Alquimia | | | | |
| 3 Bateria / Pulso | | | | |
| 4 Plenitude | | | | |
| 5 Ambience / Cosmos | | | | |
| 6 Túnel Neon | | | | |
| 7 Chuva Matrix | | | | |
| 8 Chama / Fogo | | | | |
| 9 Prisma 3D | | | | |
| 10 Galáxia Espiral | | | | |

## Task 18: package and console measures (.10, 2026-12-09)

Console: .10, R36S (RK3326, libmali g29p1, 640x480), image 20261127 with
archr 20261209-136. Packages built from `feat/arch-player` (RK3326):
`arch-player` (c530d7c, then 030bae7 for the `--open` title), `mpv` rev 4
(libmpv) and `archr-launcher` at 2323ee2c for `archr-osd` only (installed
as a binary, the launcher left as it was). Speaker muted for every run.
The .14, .16 and every RK3562 row are pending (consoles busy).

### Daemon against the baseline (median of 3; range in raw/)

`tools/arch-player/bench-player.sh 10 3` against
`bench-baseline.sh 10 3` the same night (`raw/baseline2-10.txt`,
`raw/player2-10.txt`). Arch Player's numbers are the daemon alone (libmpv
runs in it); the app adds its own row below.

| Case | Player | start_ms | cpu_pct | rss_mb | drops / tpos |
|---|---|---|---|---|---|
| mp3-320k | gmu | timeout (waits for a button) | 12 | 53 | 0 |
| mp3-320k | mpv | 1138 | 13 | 55 | 0 |
| mp3-320k | archr-playerd | **313** | **7** | **51** | tpos 30 |
| flac | gmu | timeout | 12 | 53 | 0 |
| flac | mpv | 1134 | 13 | 54 | 0 |
| flac | archr-playerd | **305** | **7** | **50** | tpos 30 |
| h264-480p | mpv | 3086 | 86 | 152 | 0 |
| h264-480p | archr-playerd | **2287** | **77** | 156 (+4) | tpos 30 |
| h264-720p | mpv | 3155 | 109 | 181 | 312 |
| h264-720p | archr-playerd | **2310** | **100** | 186 (+5) | tpos 30 |
| h265-720p | mpv | 3311 | 220 | 176 | 320-341 |
| h265-720p | archr-playerd | **2398** | **215** | 181 (+5) | tpos 30 |

Every video kept time (tpos 30 after 30 s, codec and size reported). The
daemon does not expose mpv's drop counters, so drops are not compared;
720p on libmali drops with mpv too (software decoding, `hwdec.libmali =
no`). Video RSS is 4-5 MB above mpv's (Task 1's rule allows +10). Daemon
idle after a restart: 40 MB.

### The app (archr-player) per screen

`ARCH_PLAYER_FRAMES=1`, 20 s per screen, started by script (no buttons):
window on screen = launch to the window in sway's tree.

| Screen | window_ms | app cpu_pct | app rss_mb | ms/frame p50 / p95 | frames in 10 s |
|---|---|---|---|---|---|
| S07a (idle, no playback) | 584 | 0 | 55 | - (nothing redrawn) | 0 |
| S08a (FLAC playing) | 658-681 | 2 | 56 | 5.6 / 9.1 | 34-37 |
| S08e (style 1, FLAC playing) | 764 | 15 | 54 | 3.9 / 5.8 | 288-291 |
| S09a (MKV playing, controls shown) | 460 | 0-1 | 58 | 13.4-14.0 / 17.5-22.8 | 9-10 |
| S10c | 619 | 2 | 53 | 5.4 / 9.1 | 33-37 |

The other ten visualizer styles, and S07a scrolling, need L1/R1 or the
D-pad: in the owner's checklist.

### RSS over time (music, app open 20 min, then closed 20 min)

**Worse than the baseline: the daemon's memory.** `raw/rss-timeline-10.txt`
(music on repeat over three tracks, the app on S08a for 20 min, then
closed for 20 min; the daemon had played the S09a video just before) and
`raw/rss-daemon-10.txt` (a fresh daemon):

| Moment | daemon | app | archr-osd | MemAvailable |
|---|---|---|---|---|
| fresh daemon, idle | 36 | - | 4 | - |
| fresh daemon, music 30 s / 3 min / 6 min | 60 / 82 / 98 | - | - | - |
| after one video, music, app open (min 0-19) | 111 -> 137-143 | 55-59 | 4 | 549-575 |
| same, app closed (min 20-40) | 137-144 | - | 4 | 563-588 |
| video playing | 188 | - | - | - |
| stopped, 130 s later (libmpv released: 2 threads) | 143 | - | - | - |

- With music only the daemon grows at every track change (60 -> 98 MB in
  6 min, not flat yet); after any video it sits at ~140 MB for as long as
  music plays. mpv plays the same songs in 54-55 MB and gmu in 53 MB.
- The 120 s idle release (Task 5's ruling) destroys the libmpv handle
  (threads 2) but gives nothing back: RssAnon 89 MB stays (glibc heap
  not returned) and RssFile 57 MB (libmali and the libraries libmpv
  loaded stay mapped).
- The app is flat (55-59 MB over 20 min) and archr-osd 4 MB.
- Per the plan this row stops the task here: ledger, Douglas told.
  Proposals (not applied): `malloc_trim(0)` after `mpv_terminate_destroy`
  and after each `loadfile` of music; find what grows per track (the
  queue's cover? `audio-display=no` is set; demuxer cache is 8+2 MiB);
  or let the daemon exit when idle (systemd restarts it on the next
  socket use, a socket-activated unit) so a played video never stays
  resident.
- Fixed by follow-up (n) (862dd2d): see "Follow-ups n-q" below
  (.14: music 23-33 MB flat over 20 min, 33-46 after a video, 20 idle).

### Cover thumbnail for the mini-player card (`archr-player --thumb`)

As archr-osd runs it (nice 10, `--side 288`), 3 runs each; "game" = with
RetroArch (mGBA, a test ROM at 64 % CPU) running.

| Cover | idle ms | idle peak RSS | game ms | game peak RSS | PNG |
|---|---|---|---|---|---|
| 600x600 JPEG in a FLAC | 103-107 | 6 MB | 107-157 | 6 MB | 31 KB |
| 3000x3000 JPEG in a 24-bit FLAC | 906-918 | 31 MB | 922-957 | 31 MB | 126 KB |

The 64 MB cap is not reached by a 3000x3000 cover; the helper is short
(< 1 s) and the game kept running. Its effect on the game's frame time was
not measured (needs the card open, a person).

### Console tests run on .10

- `archr-playerd` `mpv_live --ignored`: 7 passed (music without window,
  hwdec from the table, EQ preset, overlay add/clear, A-B loop, tracks,
  `flac_reports_bit_depth`).
- `archr-player` `video --ignored`: `layer_sink_shows_and_hides` passed
  (wlr-layer-shell over the session).
- `archr-player` `pocket`: 6 passed on the console (SIGTERM, SIGINT, panic,
  close, wake, reconnect).
- Pocket restore with the real `archr-levels`: a client armed with
  `Pocket{level:73}` at backlight 5, then killed with SIGKILL: the daemon
  set 73 back within 1.5 s; the same with a client that just disconnects.
- `archr-player` on archr-osd's PATH: archr-osd runs with
  `PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin` and the package
  installs `/usr/bin/archr-player`.

### Captures on .10 against the mock-ups (640x480, raw/captures-10/)

- S07a: layout, tabs, list, side card and footer match. The mini chip
  (bottom left) shows the last item the daemon had (a bench video, blue
  square, no cover) although nothing plays: a stopped queue still shows.
- S08a: matches (album · year, title, artist, pills, controls, footer);
  with `--open` before the fix the title was the file name and the artist
  "Artista desconhecido" (fixed in 030bae7).
- S08e: matches the layout (badge, title block, footer); style 1 opens as
  ruled (the capture fixture opens style 4).
- S09a: top bar, progress, dock and footer drawn over the video by the
  layer, as the mock-up; the dark gradients behind them are faint over a
  bright picture (mock-up: clearly darker top and bottom). The embedded
  subtitle track was not shown (not selected by default).
- S10c: matches (values differ only by state: shuffle off, EQ off).
- Not captured (need buttons): S07b-i, S08b-d, S08f-g, S09b-g, S10b,
  S21, S21b-c, S24a over a game.

## Follow-ups n-q (.14 and .16, 2026-12-09/10)

Package: `arch-player-0.git20261210T040022.862dd2d-1` (RK3326), in
`/home/douglas/archr-build/tmp/pkg-ap-fu3-rk3326/out/`, from
`feat/arch-player` at 862dd2d (binaries built with the distribution's
RK3326 toolchain and sysroot, `cargo build --locked --release`, same
features as `package.mk`; packed by `scripts/repo/gen-pacman-repo` from
the `feat/arch-player-pkg` worktree, pin 862dd2d). Installed on .14.
Speaker muted for every run.

### (n) The daemon's memory (.14, R36S Soysauce, libmali)

Cause: glibc's dynamic mmap threshold. After the first large block is
freed it rises (up to 32 MiB), and from then on mpv's demuxer caches,
cover art and frames come from the malloc arenas of the threads each
file starts, and stay there. Not the daemon's own state (snapshot,
queue, observers: all bounded or drained).

glibc variants under the Task-18 daemon, 14 songs, a track every 10 s,
5 min (`raw/rss-malloc-variants-14.txt`; GLIBC_TUNABLES / MALLOC_ARENA_MAX):

| Variant | RSS after 1 min | after 5 min |
|---|---|---|
| glibc defaults | 59 | 82, rising |
| one arena | 62 | 63 |
| mmap + trim threshold fixed at 128 KiB | 55 | 57 (53-57) |
| both | 62 | 62 |

Fix (862dd2d): the fixed thresholds at start (`mem::tune`), and
`Engine::release_memory` 5 s after a file opens or closes and right after
the idle release: `malloc_trim(0)`, then, unless a video is open,
`MADV_DONTNEED` on the read-only executable file mappings (clean page
cache, faulted back as needed; never RELRO or writable mappings).

One daemon process, the 14 songs on repeat, `next` every 20 s for 20 min,
then a 30 s video (h264-480p), music 5 min, stop, idle 3 min
(`full.sh`; `raw/rss-timeline-14-before.txt`, `raw/rss-timeline-14-after.txt`).
MB, RSS (anon / file):

| Moment | Task-18 daemon (030bae7) | follow-up daemon (862dd2d) | target |
|---|---|---|---|
| fresh, idle | 36 (12 / 23) | 36 (12 / 23) | |
| music, 1 min | 59 (26 / 32) | 28 (20 / 7) | |
| music, 5-20 min | 79-80 (46-47 / 33), flat after a jump at 4-5 min | 23-33 (16-26 / 6-8), flat | <= mpv's 54-55, flat |
| video playing | 179 (94 / 84) | 135 (60 / 74) | |
| music after the video, 5 min | 138-148 (80-91 / 57) | 33-46 (26-37 / 6-8) | <= 54-55 |
| stopped, 30-60 s | 135 (79 / 55) | 25 (23 / 1) | |
| after the 120 s idle release | 135 (79 / 55) | 20 (19 / 0) | <= ~40 |

The Task-18 daemon on .14 jumps where the 3000x3000-cover songs play and
stays; on .10, with real albums, it was still rising at 98 MB.

Speed (`bench-player.sh 14`, `raw/bench-fu-14.txt`; never slower):

| Case | start_ms old / new | cpu_pct old / new | rss_mb old / new |
|---|---|---|---|
| mp3-320k (median of 3) | 312 / 308 | 8 / 8 | 51 / 23 |
| h264-480p (4-way rotation, rounds 1-2) | 2657, 2620 / 2602, 2566 | 88-89 / 88-93 | 157 / 143 |
| h264-720p (interleaved, median of 3) | 2766 / 2791 | 123 / 123 | 186 / 172 |

Interleaved old-then-new pairs first showed 480p ~120 ms slower; a
release 2 s after the open fell inside the video's start (~2.5 s), so it
moved to 5 s and skips the code pages under a video; the 4-way rotation
(old, no tune, 1 MiB threshold, new) then put the new daemon at or below
the old one. Round 3 of that run lost the new daemon to a system OOM
(below).

Console tests: `mpv_live --ignored` 10 passed on .16 (RK3562) with the
final build, `track_changes_keep_the_heap_flat` and
`memory_comes_back_after_a_video_and_when_idle` also on .14 with the
release-at-2 s build, where a build with `mem` turned into no-ops failed
both (anon 19 -> 46 MiB; music after a video 131 MB against 58).

Not ours, seen on .14 at 00:58: another session switched the launcher's
theme to `archr-linux-archr-theme-canvas` and restarted
`archr-launcher-session`; the launcher then reaches 640-780 MB within
30 s of every start and the kernel's OOM killer takes other processes
(archr-playerd at 00:58:30 and 00:59:47, sshd sessions), in a loop.
Moving the bench media out of `/storage/roms/mplayer` did not change it.
The S07a/S09a captures and the last tests ran on .16 because of it.

### (o) S07a's chip when nothing plays

`Snapshot.stopped` (optional on the wire) set when the daemon halts, and
the footer's chip shows the item only while it is open (playing or
paused). `raw/captures-fu/S07a-16-stopped.png` (.16, 1024x768, the
daemon stopped after a video whose app went away, `"stopped":true`):
footer as the mock-up's empty-library state, no chip.

### (p) S09a's scrims

Our bands were already `.vtop`/`.vbot`'s numbers (sampled on the .10
capture: 40 % at y 62 down to 13 % at y 100, the bottom 59 % at y 410),
but a 16:9 video between black bars only meets their weak half, where
the times and the progress bar sit. Each band now holds its full alpha
over the half next to the edge and fades over the other.
`raw/captures-fu/S09a-16-paused.png` (bright colour bars, paused: the
title over a black band, times, progress and dock over a dark band) and
`raw/captures-fu/s09a-fixture-640x480.png` against
`maquetes/png/s09a-video-640x480.png`.

### (q) Subtitles by default

Ruling: a track in the app's language, even under audio in that
language; else the file's default or forced track; else none (S09d's
mock-up picks Português). `raw/captures-fu/S09-16-subtitle.png`:
tracks-480p.mkv (por audio default, por subtitle not flagged default)
shows "Legenda de teste" with the controls hidden; the daemon reports
`{"track":"sub","id":1,"lang":"por","selected":true}`. With the controls
shown the dock covers the bottom band where mpv draws the subtitle.


## 0.14.1 on .14 and .16 (Task 18 step 5, 2026-12-10)

Package `arch-player-0.git20261210T095347.83d7623-1` (83d76230, the unit
in `sway.service.wants`), built for RK3326 and RK3562 with each tree's
toolchain and sysroot (`cargo build --locked --release`, `package.mk`'s
features), packed by `gen-pacman-repo` from the `feat/arch-player-pkg`
worktree (pin 51656f37a6): `/home/douglas/archr-build/tmp/pkg-ap0141-rk3326/out/`
and `.../pkg-ap0141-rk3562/out/`. Installed with `pacman -U` on .14 (R36S
Soysauce, RK3326, libmali, 640x480; it had 862dd2d) and .16 (RG43V PRO,
RK3562, 1024x768; first install). Both: mpv rev 4, archr-osd from the
launcher 0.13.2 package (no player card). Speaker muted for every run.

### Daemon against the baseline (median of 3)

`bench-player.sh 14 3` / `16 3` (`raw/player-0141-14.txt`,
`raw/player-0141-16.txt`) against `baseline.md` (08/12). On .16 mpv was
measured again this morning (`raw/baseline-mpv-16-20261210.txt`).

| Case | .14 mpv (base) | .14 archr-playerd | .16 mpv (base / today) | .16 archr-playerd |
|---|---|---|---|---|
| mp3-320k start_ms | 1238 | **286** | 675 / 674 | **153** |
| mp3-320k cpu / rss | 13 / 55 | **8 / 23** | 6 / 56 | **3 / 23** |
| flac start_ms | 1173 | **272** | 658 / 636 | **161** |
| flac cpu / rss | 13 / 54 | **8 / 22** | 6 / 56 | **3 / 22** |
| h264-480p start_ms | 3271 | **2597** | 1893 / 1850 | **1351** |
| h264-480p cpu / rss | 91 / 153 | **89 / 142** | 51 / 159 (today 15-52) | 47 / 149 |
| h264-720p start_ms | 3216 | **2614** | 1898 / 1827 | **1428** |
| h264-720p cpu / rss | 115 / 181 | 115 / **172** | 67 / 188 (stalls) | 65 / 179 |
| h265-720p start_ms | 3909 | **2631** | 1921 / 1898 | **1397** |
| h265-720p cpu / rss | 286 / 198 | **275 / 190** | 32 / 182 (stalls; today 91) | 123 / 175 |

Every daemon run kept time (tpos 30 after 30 s). The .16 h265-720p CPU
(123 %) is above mpv's numbers only because mpv does not keep time there:
its 720p runs play 6-19 s of video in 30 s of wall clock (time-pos read
over mpv's IPC, 4 runs of h265 and 1 of h264-720p; 480p kept time at
52 % CPU), as `baseline.md` already suspected ("looks like playback
stalling"). Not a row worse than the baseline. The daemon still exposes
no drop counters.

### The app per screen

`raw/screens-0141.txt` (`tools/arch-player/screens-console.sh`), same method as .10 (`ARCH_PLAYER_FRAMES=1`, 20 s
per screen, started by script; window = launch to the window in sway's
tree). .10 is the Task-18 app on another R36S, for reference.

| Screen | .10 window_ms | .14 window_ms | .16 window_ms | .14 / .16 app cpu | .14 / .16 app rss | .14 ms/frame p50 / p95 | .16 ms/frame p50 / p95 |
|---|---|---|---|---|---|---|---|
| S07a (idle) | 584 | 668 | 456 | 0 / 0 | 52 / 55 | - (nothing redrawn) | - |
| S08a (FLAC) | 658-681 | 773 | 493 | 2 / 1 | 56 / 61 | 5.1-5.8 / 9.0-9.7 | 2.2-2.3 / 4.5 |
| S08e (style 1) | 764 | 827 | 540 | 16 / 8 | 55 / 59 | 3.8 / 6.1-6.7 | 1.7 / 2.2-2.3 |
| S09a (MKV) | 460 | 508 | 370 | 1 / 0 | 58 / 72 | - (controls hid at 3 s) | - |
| S10c | 619 | 681 | 504 | 2 / 1 | 53 / 56 | 6.4 / 8.3-9.5 | 2.6 / 2.9-3.4 |

The .14 windows are 50-100 ms slower than .10's; interleaved on .14, the
follow-up app (862dd2d) and 0.14.1 are equal (S08a 733-768 vs 688-733 ms,
S07a 631-654 vs 637-685 ms): the console, not the build. S09a's ms/frame
needs the controls shown (a button): in the owner's checklist with the
other ten visualizer styles.

### RSS over time (music, app open 20 min, then closed 20 min)

`raw/rss-timeline-14-0141.txt`, `raw/rss-timeline-16-0141.txt` (`tools/arch-player/rss-timeline-console.sh`): the
installed daemon restarted, the 14 songs of `/storage/ap-mem` on repeat
(t7/t8: 7.6 MB FLACs with 3000x3000 covers), `next` every 60 s, each
sample right after a track change (before the daemon's 5 s release).

| Moment | .14 daemon | .14 app | .16 daemon | .16 app | archr-osd |
|---|---|---|---|---|---|
| fresh daemon, idle | 36 | - | 37 | - | 4 |
| music, app open, min 0-5 | 23-33 | 54-60 | 23-34 | 76-85 | 4 |
| t7/t8 just opened | 55-61 | 73-90 | 55-61 | 93-115 | 4 |
| music, app open, min 8-19 | 32-34 (55-60 at t7/t8) | **90 flat** | 33-34 (55-60 at t7/t8) | **114-115 flat** | 4 |
| music, app closed, min 20-39 | 32-34 (55-61 at t7/t8) | - | 33-34 (55-61 at t7/t8) | - | 4 |
| MemAvailable | 531-601 | | 484-512 | | |

- The daemon is flat over 40 min and goes back to 32-34 MB after each
  large file (t7 alone: 28 MB 20 s after the open, where mpv takes
  416-427 MB on the same file: `raw/app-rss-0141.txt`). No restart
  (NRestarts 0).
- **Worse than the reference: the app's memory.** It climbs at track
  changes until the covers of the queue have been decoded (.14 54 -> 90,
  .16 76 -> 115) and stays there, against .10's 55-59 flat (three songs).
  Bounded (flat for 12 min and three more laps), but not returned. Cause,
  checked (`raw/app-rss-0141.txt`, `tools/arch-player/app-rss-console.sh`, the 14 songs changed every 6 s for
  three laps): glibc's dynamic mmap threshold again, as the daemon's
  follow-up (n). The cover thread's decode buffers stay in its malloc
  arena: anon 42-45 MB with the defaults; with the daemon's fixed
  thresholds (`GLIBC_TUNABLES` mmap and trim at 128 KiB) anon stays
  12-16 MB and RSS 57-60 (.14) / 68-70 (.16). One big cover alone does
  not do it (t7 then t1: 54-58 MB). Not fixed here (stop rule):
  proposal, the daemon's `mem::tune` at the app's start too, and a
  `malloc_trim(0)` after each decode in the covers thread.
- The app ignored a first SIGTERM once on .14 (a `pkill -x archr-player`
  while the daemon was being restarted; the next `kill`, under a minute later, ended
  it in under 3 s); not reproduced in 25 other kills of these runs.
- Not measured: .14 with panfrost (switching the driver needs a reboot,
  not done with nobody at home); S24a's card over a game (needs L3+R3 and
  the player's archr-osd); the eleven visualizer styles one by one.

## 0.14.2: the app gives its cover memory back (2026-12-10)

Fix (a3a94455): `archr_player::tune_memory()` (the daemon's `mem::tune`,
fixed mmap and trim thresholds at 128 KiB) first thing in `main`, and
`covers::decode_job` (the cover thread's job) calls `malloc_trim(0)`
after each decode. Test `tests/cover_memory.rs`: 12 JPEG covers of
1000-2400 px decoded three times on a thread of their own; on the PC the
anon RSS goes 13 -> 39 MiB with both calls as no-ops (fails, limit
+16) and passes with them. Package
`arch-player-0.git20261210T123749.a3a9445-1` (ap-pkg pin e898c5555e),
`/home/douglas/archr-build/tmp/pkg-ap0142-rk3326/out/` and
`.../pkg-ap0142-rk3562/out/`, installed with `pacman -U` on .14 and .16.

App open on S08a for 20 min with music, `next` every 30 s (three laps of
the 14 songs, t7/t8 with 3000x3000 covers;
`tools/arch-player/app-rss-timeline-console.sh`,
`raw/rss-timeline-14-0142.txt`, `raw/rss-timeline-16-0142.txt`), and the
fast laps (`raw/app-rss-0142.txt`):

| | .14 0.14.1 | .14 0.14.2 | .16 0.14.1 | .16 0.14.2 |
|---|---|---|---|---|
| app, min 0-5 | 54-60 | 53-59 | 76-85 | 58-68 |
| app at t7/t8 | 73-90 | 74 (min 6), then back | 93-115 | 70-73 |
| app, min 8-20 | **90 flat** | **62-64 flat** (from min 14) | **114-115 flat** | **70-73 flat** (73 from min 14) |
| fast laps (14 songs every 6 s), after 3 laps: rss / anon | 88-90 / 42-44 | 59-60 / 13-14 | 99-101 / 44-46 | 67-68 / 15 |
| daemon | 32-34 | 28-29 (55-56 at t7/t8 opens) | 33-34 | 28-29 (55-56) |

- The anon part is back where the `GLIBC_TUNABLES` run had it (12-16 MB);
  the build and the build with the tunables on top read the same.
- .14 sits inside the reference (~55-70); .16 settles at 73 MB, 3 over:
  its file-backed part is 52-55 MB against .14's 45-46 (1024x768: the GPU
  driver's and the Large class cover cache's budget, 24 MB against 12),
  the anon part is the same 13-15 MB. Flat from min 14 to 20.
