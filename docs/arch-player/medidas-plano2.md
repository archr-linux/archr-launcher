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
