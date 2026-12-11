# Arch Player, plan 3: measurements

## Rádio Online, the daemon (Task 8, step 6)

2026-12-11, .14 (R36S Soysauce, RK3326), audio muted. A test copy of
`archr-playerd` 0.15.6 (release, `--features mpv`) on its own socket in
`/storage/ap-t8` (removed afterwards; the installed daemon untouched),
driven over the socket with `archr-playerd send`, no buttons. Stations:
the first three of the Brasil tab as Radio Browser listed them that night
(`bycountrycodeexact/BR`, clickcount order), each loaded as `Kind::Radio`.

"To playing" = from the `load` request to the first `get_state` whose
`pos` is above 0 (sound flowing), polled every 100 ms; a fresh daemon each
run (mpv not warmed up).

| Station | Stream | Run 1 | Run 2 | Run 3 |
|---|---|---|---|---|
| Rádio Jovem Pan 100.9 FM | AAC 128k (zeno.fm, HTTPS) | 2650 ms | 2430 ms | 2380 ms |
| Smooth Jazz Lounge | MP3 128k (HTTPS) | 2170 ms | 1740 ms | 1720 ms |
| Rádio Mix 106.3 FM | AAC+ 64k (streamtheworld redirect) | 3150 ms | 2660 ms | 1920 ms |

Five minutes of play each (after 10 s), RSS sampled every 10 s, CPU from
`/proc/PID/stat` over the 5 minutes:

| Station | RSS at end | RSS max | CPU (one core) |
|---|---|---|---|
| Rádio Jovem Pan 100.9 FM | 30.9 MB | 30.9 MB | 9.6 % |
| Smooth Jazz Lounge | 27.6 MB | 30.1 MB | 9.8 % |
| Rádio Mix 106.3 FM | 31.2 MB | 31.2 MB | 11.4 % |

No drop and no reconnect in any run. .16 not measured (in use).

## IPTV (Task 11, step 6)

2026-12-11, .14 (R36S Soysauce, RK3326, libmali), audio muted, no
buttons. A test copy of `archr-playerd` 0.15.9 (release, `--features mpv`)
on its own socket in `/storage/ap-t11` (removed afterwards; the installed
daemon untouched), each built-in TV channel loaded as `Kind::Stream` on a
connection held open as the app's, then the same URL through the system's
mpv (`start_mplayer.sh`: what users have today). start = the request to a
new playing stream in pipewire-pulse (the plan-2 baseline method, 20 s
limit); CPU over 60 s (% of one core); RSS max over the minute; tpos = the
position after the minute; drops = mpv's counters (the daemon does not
expose them). The SoC cooled to 63 °C before each run; both players chose
the same HLS variant.

| Channel | Video | Player | Start | CPU | RSS max | tpos | Drops |
|---|---|---|---|---|---|---|---|
| TV Câmara | ? | archr-playerd | **4981 ms** | 97 % | **235 MB** | 24 (stream ended) | n/a |
| | | mpv | 5476 ms | (ended) | 260 MB | ended at 36 s | 833 at 36 s |
| TV Cultura | H.264 960x540 | archr-playerd | 5247 ms | **109 %** | **153 MB** | 60 | n/a |
| | | mpv | 5198 ms | 118 % | 174 MB | 60 | 136 |
| France 24 English | H.264 1920x1080 | archr-playerd | **5524 ms** | **307 %** | **232 MB** | 55 | n/a |
| | | mpv | 6330 ms | 311 % | 305 MB | 55 | 1145 |
| France 24 Français | H.264 1920x1080 | archr-playerd | **3437 ms** | **281 %** | **232 MB** | 60 | n/a |
| | | mpv | 5400 ms | 314 % | 304 MB | 57 | 1177 |
| DW English | H.264 1920x1080 | archr-playerd | no sound in 20 s | **209 %** | **279 MB** | 31 (stream ended) | n/a |
| | | mpv | no sound in 20 s | 251 % | 331 MB | ended at 36 s | 1288 |
| NASA TV | - | archr-playerd | did not play | - | 46 MB | 0 | - |
| | | mpv | did not play | - | - | - | - |

No row is worse than its baseline (TV Cultura's start is 49 ms behind mpv,
within the run-to-run spread). The 1080p channels are beyond the RK3326's
software decoding for both players (mpv drops ~20 frames a second;
hwdec none); TV Câmara and DW end after ~30 s in both; NASA TV's master
playlist answers (200) but neither player plays it: the first entry of
`oficiais.m3u` to recheck (teste.md row 22). Temperatures reached 86 °C.

The guide, measured by `tests/iptv_live.rs` (`--ignored`, cross-built,
release) on .14 through the player's own fetch layer and `epg::load`, as
the IPTV screen's worker runs it, the network forced (Y), two runs:

| Part | Run 1 | Run 2 |
|---|---|---|
| Lists: built-in (7) + iptv-org br/por (378 after the merge) | 745 ms | 655 ms |
| Guide: a list's url-tvg (epgshare01 FR1, 3.1 MB gzip) + KPlayer's BR1 (0.9 MB) | 6489 ms | 6191 ms |
| Programmes kept / channels with a programme now | 1343 / 61 | 1343 / 61 |
| Peak RSS growth while the guide loads (VmHWM) | +8.8 MB | +8.9 MB |

The test process itself peaked at 12 MB. The whole app's RSS with S12
open was not measured here (`archr-player --screen s12a` on .14 would put
the app over the launcher); it is part of Task 20's 20-minute RSS watch.
.16 not measured (the owner's console).

## Movies and Series (Task 12, step 6)

2026-12-11, .14 (R36S Soysauce, RK3326, libmali), audio muted (as found),
no buttons. Metropolis is the first Destaques title; the file the app
picks for the RK3326 (`vod::best_file`, at most 720 lines) is
`Metropolis 1927.ia.mp4` (H.264 704x528, the archive's own derivative),
found by `tests/vod_live.rs` (`--ignored`) through the player's fetch
layer: the catalogue's 42 movies and 4 series confirmed public domain in
854 ms and 652 ms, Metropolis' file list (48 KB) in 1002 ms (PC, same
network). On .14 the file played as `Kind::Video` on a test copy of
`archr-playerd` on its own socket in `/storage/ap-t12` (removed after;
the installed daemon untouched), the connection held open as the app's,
then the same URL through the system's mpv (`--hwdec=auto-safe`, what
users have today). start = the `load` to the first position above 0
(the download from archive.org included); CPU over 60 s (% of one core);
RSS max over the minute; tpos = the position after the minute. The SoC
at 60-63 °C before each run. The test daemon is 0.15.9's release build
(Task 11's package): Task 12 changes only its resume file (the list of
videos watched to the end), not playback.

| Run | Player | Start | CPU | RSS max | tpos | Drops |
|---|---|---|---|---|---|---|
| 1 | archr-playerd | 6977 ms | 62 % | 173 MB | 60 | n/a |
| 1 | mpv | 8047 ms | 70 % | 270 MB | 60 | 0 |
| 2 | archr-playerd | 8668 ms | 62 % | 173 MB | 60 | n/a |
| 2 | mpv | 7492 ms | 74 % | 313 MB | 60 | 0 |

Beside the local-file baselines on the same console (baseline.md,
libmali): h264-480p 3271 ms, 91 %, 153 MB, 0 drops; h264-720p 3216 ms,
115 %, 181 MB, 322 drops. The 528-line film decodes in software below
both baselines' CPU and with no drop in mpv; the start is the network's
(the file comes from archive.org; the local rows have no download). A run
between these two started in 28 ms at 60 s: the daemon's resume (F077)
took the URL up where run 1 stopped; its file was cleared before run 2.
.16 not measured (the owner's console).

## The screensaver (Task 17, step 6)

2026-12-11, .14 (R36S Soysauce, RK3326, libmali), speaker muted (as
found), no buttons. A test copy of `archr-player` 0.15.15 (release,
cross-built with the distribution's RK3326 toolchain) in `/storage/ap-t17`
(removed after; the installed app untouched), music (`/storage/ap-mem/m1.mp3`,
repeat one) loaded through the installed daemon's socket, each screen
opened with `--screen`, `ARCH_PLAYER_FRAMES=1`, 20 s per run: the two
10 s windows' frames and p50/p95 ms per frame, the app's CPU over 10.5 s
(% of one core), RSS at the end. The style came from a test
`preferences.json` written between runs (none was there before; removed
after). The SoC at 60-63 °C.

| Screen | Frames / 10 s | p50 | p95 | CPU | RSS |
|---|---|---|---|---|---|
| S08a (Tocando, the idle screen S17 replaces) | 34-37 | 5.8-6.8 ms | 8.8-10.9 ms | 3 % | 55 MB |
| S10c (Opções) | 38 | 5.8 ms | 8.5 ms | 1 % | 53 MB |
| S08e (visualizer, style 1, for reference) | 287-291 | 3.8-3.9 ms | 6.3-6.5 ms | 16 % | 54 MB |
| S17 Automático (styles 1-2 in 20 s) | 288-290 | 2.8 ms | 4.2-4.3 ms | 13 % | 55 MB |
| S17 1 Barras e Ondas | 287-290 | 2.7 ms | 4.1 ms | 12 % | 54 MB |
| S17 2 Alquimia | 288-291 | 3.2 ms | 4.6-4.7 ms | 14 % | 54 MB |
| S17 3 Bateria / Pulso | 288-290 | 3.0-3.1 ms | 4.1-4.5 ms | 13 % | 54 MB |
| S17 4 Espectro | 288-290 | 2.3-2.4 ms | 3.4-3.8 ms | 11 % | 54 MB |
| S17 5 Plenitude | 288-291 | 3.5 ms | 4.8-4.9 ms | 14 % | 55 MB |
| S17 6 Ambience / Cosmos | 289-291 | 3.0-3.1 ms | 4.4-4.5 ms | 13 % | 55 MB |
| S17 7 Túnel Neon | 288-290 | 2.5-2.6 ms | 3.8-4.3 ms | 12 % | 54 MB |
| S17 8 Chuva Matrix | 289-291 | 3.2-3.4 ms | 4.8 ms | 14 % | 54 MB |
| S17 9 Chama / Fogo | 288-291 | 3.6-3.7 ms | 4.9-5.2 ms | 15 % | 55 MB |
| S17 10 Prisma 3D | 288-291 | 2.7-2.8 ms | 3.8-4.3 ms | 12 % | 54 MB |
| S17 11 Galáxia Espiral | 288-290 | 3.9-4.1 ms | 5.4-5.6 ms | 15 % | 54 MB |

Every style holds the 30 frames a second it asks for (`visualizer::FPS`)
with p95 under 6 ms, so none needs fewer particles (plan 2's 33 ms rule);
S17 costs less per frame than S08e (no cover wash) and 11-15 % of one core
against S08a's 3 % (an animated screen against one drawn 4 times a
second: what the screensaver is; KPlayer's drew every frame too). It starts
only with music or radio playing and never over the video or the pocket
mode, and the loop is not woken for it otherwise. This closes plan 2's open
per-style measurement (Task 12 step 5) for .14 libmali; .14 panfrost and
.16 were not measured (the brief: .14 only).

## 0.15.17 on .14 and .16 (Task 20, 2026-12-11)

The package `arch-player-0.git20261211T103442.c5bf775-1` (c5bf775e,
0.15.17) installed by `pacman -U` on both consoles; `archr-playerd`
restarted, still `WantedBy=sway.service`/`PartOf=sway.service`, sway not
restarted (`EGL vendor: ARM` in `/var/log/sway.log` on both). The
player's `archr-osd` 0.15.17 replaced the launcher's on .14 only. No
buttons; the speaker muted for every playback (.14 was muted, .16 was
not: muted only during its short runs and put back). Raw lines in
`raw/player-01517-*.txt`, `raw/start-01517.txt`, `raw/screens-01517.txt`.
.16 is the owner's console: only short runs there (start, screens with no
playback, two music cases and one radio, passive RSS sampling).

### The daemon against plan 2 (bench-player.sh, median of 3; .16 one or two runs)

| Case | .14 0.14.1 | .14 0.15.17 | .16 0.14.1 | .16 0.15.17 |
|---|---|---|---|---|
| mp3-320k start_ms | 286 | 290 (first run 820: files just copied) | 153 | 165 (first run 303, same reason) |
| mp3-320k cpu / rss | 8 / 23 | 8 / 23 | 3 / 23 | 3 / 23 |
| flac start_ms | 272 | 278 | 161 | 167 |
| flac cpu / rss | 8 / 22 | 7-8 / 22 | 3 / 22 | 3 / 22 |
| h264-480p start_ms | 2597 | 2540 | 1351 | - |
| h264-480p cpu / rss | 89 / 142 | 89 / 142-143 | 47 / 149 | - |
| h264-720p start_ms | 2614 | 2634 | 1428 | - |
| h264-720p cpu / rss | 115 / 172 | 115-116 / 171-172 | 65 / 179 | - |
| h265-720p start_ms | 2631 (2607-2735) | 2748 (2689-2765) | 1397 | - |
| h265-720p cpu / rss | 275 / 190 | 277-282 / 169-191 | 123 / 175 | - |

Every row is within plan 2's run-to-run spread (h265's ranges overlap);
the system's mpv on the same files is 1173-3909 ms on .14 (baseline).

### Radio, channels and a film through the installed daemon (.14, median of 3)

`NAME=KIND:URL` cases of `bench-player.sh` (start = the load to a new
playing stream in pipewire, 20 s limit; CPU and RSS after 30 s):

| Case | Kind | start_ms (runs) | cpu | rss | tpos at 30 s | Reference |
|---|---|---|---|---|---|---|
| Rádio Jovem Pan (zeno.fm AAC 128k) | radio | 2126 (2359, 2126, 2062) | 9 | 25 | 30 | Task 8, 0.15.6: 2380-2650, 9.6 % |
| Rádio Câmara (official) | radio | 982 (1057, 506, 982) | 6-7 | 24 | 30 | - |
| TV Cultura (H.264 960x540) | stream | 5735 (5735, 4433, 5776) | 92-106 | 153-155 | 30 | Task 11: 5247, 109 %, 153 MB; mpv 5198, 118 % |
| France 24 Français (1080p) | stream | 3528 (3528, 3496, 3583) | 88-299 | 231 | 10 / 29 / 30 | Task 11: 3437, 281 %; mpv 5400, 314 % |
| Metropolis (archive.org, 704x528) | video | 7325 (7180, 8463, 7325) | 61-62 | 171-172 | 30 | Task 12: 6977 / 8668; mpv 8047 / 7492 |

.16: Rádio Câmara 809 ms, 3 %, 24 MB (one run). The network is most of
every start here (TV Cultura's runs span 4.4-5.8 s, Task 11's single run
falls inside); CPU and RSS are at or below Tasks 8, 11 and 12. France 24
in 1080p is still beyond the RK3326's software decoding (the first run
stalled at 10 s; Task 11 saw the same in mpv).

### The app's start (start-console.sh)

Window = the app's window in sway's tree, polled every 20 ms (plan 2's
"app window"); the screen grabbed with grim (~0.4 s per image on the
RK3326, so it only confirms what is on screen). "warm" = onboarding,
tutorial and news already seen (S00, then S06a); "first" = no
`preferences.json`; `s07a` = `--screen S07a`, plan 2's entry; "cold" =
page cache dropped first. `preferences.json` put back as found.

| Start | .14 window ms | .14 on screen at the first image | .16 window ms | .16 on screen |
|---|---|---|---|---|
| warm, cached (5) | 639-709 (median 660) | S06a at 858-909 | 421-434 (428) | S06a at 585-599 |
| first run, cached | 688, 740 | S01 at 875-918 | 459 | S01 at 595 |
| `--screen S07a`, cached (5) | 661-703 (694) | S07a | 461-500 (476) | S07a |
| warm, cold cache | 1998-2215 (2093) | S06a | 1248-1322 (1267) | S06a |
| first run, cold cache | 2026 (one run at 78 °C: 4843) | S01 | - | - |
| `--screen S07a`, cold cache | 1983-2054 (2025) | S07a | 1239-1331 (1270) | S07a |

Plan 2's app window: 668 ms on .14 (S07a), 456 ms on .16. The home
with its splash comes up as fast as the plan-2 entry screen: the splash
lasts a frame or two (the warm-ups only read kept files), no image ever
caught it. Cold, both pay the same ~1.3 s (.14) / ~0.8 s (.16) of
reading libraries and fonts from the card.

### The app per screen (screens-console.sh; window, CPU, RSS, ms/frame)

Plan 2's screens, three passes on .14, beside 0.14.1:

| Screen | .14 0.14.1 window | .14 0.15.17 window | cpu | rss | ms/frame p50 / p95 (0.14.1 → 0.15.17) |
|---|---|---|---|---|---|
| S07a | 668 | 669-681 | 0 | 52 | - |
| S08a | 773 | 761-816 | 2-3 | 55 | 5.1-5.8 / 9.0-9.7 → 5.2-6.9 / 8.3-11.8 |
| S08e | 827 | 852-899 | 17 | 54 | 3.8 / 6.1-6.7 → 3.9-4.2 / 6.2-6.6 |
| S09a | 508 | 492-542 | 0-1 | 58-59 | - |
| S10c | 681 | 692-718 | 3 | 53-54 | 6.4 / 8.3-9.5 → 6.0-6.3 / 8.2-9.6 |

The windows are 0-70 ms later than 0.14.1's single runs of the day
before, so both apps ran interleaved on .14, five starts each, same
daemon, music playing (0.14.2 extracted from its package to a test
folder, removed after):

| Screen | 0.14.2 window ms (median) | 0.15.17 (median) |
|---|---|---|
| S08e | 817-913 (861) | 862-910 (888) |
| S08a | 638-701 (669) | 676-718 (706) |
| S10c | 659-758 (664) | 675-735 (702) |
| S07a | 658-682 (663) | 663-712 (674) |

So 11-38 ms later per start (a 6.6 MB binary against 5.0 MB: radio,
IPTV, guide, notices, options, first run), inside the 10-50 ms the plan
lets go; ms per frame and RSS unchanged.

Plan 3's screens (one pass; .16 without S17, which needs music):

| Screen | .14 window | .14 cpu / rss | .14 ms/frame | .16 window | .16 rss | .16 ms/frame |
|---|---|---|---|---|---|---|
| S06a | 755 | 0 / 54 | - (still) | 461 | 57 | - |
| S10a | 718 | 0 / 53 | - | 491 | 58 | - |
| S11a | 690 | 0 / 55 | - | 501 | 59 | 11 frames, 3.5 / 33.4 (logos arriving) |
| S12a | 715 | 0 / 57 | - | 430 | 61 | - |
| S12c | 729 | 0 / 56 | 6 frames, 12.3 / 44.0 (the guide arriving) | 466 | 59 | - |
| S12d | 769 | 0 / 57 | - | 462 | 61 | 14 frames, 3.3 / 33.4 (posters) |
| S17 (music) | 892 | 13 / 54 | 287-290 frames, 2.8 / 4.5-4.6 | - | - | - |

The lists, guide and posters come from the network on workers; the
frames drawn while they arrive stay under 45 ms and the screens are still
afterwards. On .16 the app's files (`cache/`, `radio-panel.json`) written
by these runs were removed after, leaving its folder as found.

### RSS over time (rss-radio-console.sh; MB, rss/anon)

.14: Rádio Jovem Pan as `Kind::Radio` through the installed daemon
(restarted), the app open on S12c (the IPTV guide, lists and guide
fetched by the app) for 20 minutes, then the app closed and the radio on
for 20 more. Raw: `raw/rss-radio-14-01517.txt`.

| Moment | daemon | app | archr-osd 0.15.17 | MemAvailable |
|---|---|---|---|---|
| fresh daemon, idle | 36/12 | - | 4/1 | - |
| radio, app open, min 1-5 | 26-30 / 19-23 | 58-60 / 14-15 | 4/1 | 554-572 |
| radio, app open, min 6-13 | 30/23 | 60-62 / 15-17 | 4/1 | 554-575 |
| radio, app open, min 14-19 | 30/23 | **63/17 flat** | 4/1 | 549-564 |
| radio, app closed, min 20-39 | 30-31 / 23-24 | - | 4/1 | 571-615 |

Radio played the whole 40 minutes (the position grew 60 s a minute; no
reconnect, `NRestarts=0`) and kept playing when the app closed, as the
audio policy wants. The daemon on radio is flat at 30-31 MB, below its
music level of plan 2 (32-34) and mpv's 54-55. The app with the guide
open grows 58 → 63 MB over the first 14 minutes (anon 14 → 17) and is
then flat; plan 2's app on S08a ended at 62-64 MB (0.14.2). Not a stop;
the 5 MB are worth a look in a later plan if they keep growing over
hours (the guide's now/next refresh is the only work on that screen).

.16 (the owner's console, passive only: nothing started, one line a
minute for 40 minutes; raw `raw/rss-passive-16-01517.txt`): daemon 36 MB
idle after the restart, 19 MB after its idle release, 22-24 MB while the
owner played a station and then music himself (min 25-27); `archr-osd`
(launcher 0.13.2's) 10 MB; the app was not opened in that time, so its
20-minute watch on .16 is left for when the owner is not using it.

### 0.15.18: the playback speed (2026-12-11)

The owner saw radio, IPTV and films play in slow motion on .16 after
choosing 0.5x in a video's Velocidade picker: the daemon kept the speed
for every item loaded after it (its state on .16 read `speed 0.5`). Those
slow streams were this bug, not decoding. 0.15.18 (2a502166) resets the
speed to 1x on every new Load; it is installed on .14 and .16 and was
checked on .14 over the socket (no buttons): a video set to 0.5, then a
radio loaded → `speed 1.0`. The second half of the fix, refusing another
speed for live playback, does not hold on the console: it tests
`dur == null`, but mpv reports a growing duration for a radio stream (the
buffered part: 2.5 s, 5.5 s, 11.5 s in the first seconds), and
`set_speed 0.5` on Rádio Câmara was accepted. None of this section's
measures used a speed other than 1x (the bench restarts the daemon before
each case).

## Qualidade on .14 (0.16.2, 2026-12-11)

DW English's official master playlist (1080p, 720p, 540p, 360p and 270p,
all 50 fps, H.264, audio muxed) on the R36S Soysauce (.14, libmali,
`hwdec=no`: software decoding), the size chosen in mpv's `on_preloaded`
hook exactly as the daemon chooses it (`tracks::hls_variants` and
`choose`), through `mpv_live hls_cap_frame_rate` (libmpv in the test
process: the socket API has no drop counts); the installed daemon and app
were not touched. 30 s measured after the first frame and 10 s more;
median of 5 runs (4 for Até 720p: one run of the first binary met nine
unnamed sizes at the hook and chose nothing, the case the bitrate budget
fixes). Raw lines: `raw/quality-14.txt`. France 24's official URLs are
single media playlists (`master_5000`; no master is reachable): one size,
Qualidade greyed, nothing to measure.

| Cap (what plays) | shown fps of 50 | drops / 30 s | CPU (% of one core) | RSS MB | first frame |
|---|---|---|---|---|---|
| none: before Qualidade (1080p50) | 23.7 | 789 | 266 | 389 | 22.1 s |
| Até 720p (720p50) | 13.2 | 1107 | 223 | 306 | 23.5 s |
| Até 480p, and Automática on the 480-line screen (360p50) | 50.0 | 1 | 110 | 246 | 22.8 s |

Até 480p holds the stream's full 50 fps (0 to 28 drops in 30 s) at less
than half the CPU and 140 MB less than today's 1080p, which shows half
its frames. 720p50 is worse than 1080p here (the SoC heats past 80 °C on
back-to-back runs and throttles; DW's 720p is 4 Mb/s at 50 fps): on the
R36S "Até 720p" is for 25/30 fps channels and films, and the device
default stays "Até 480p". The first frame takes 22-23 s whatever the
size: FFmpeg probes every variant of the master before the hook (one
opening in four, 33 s). DW has no 480p: the cap plays its 360p (540p is
taller than 480).
