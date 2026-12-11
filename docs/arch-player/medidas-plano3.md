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
