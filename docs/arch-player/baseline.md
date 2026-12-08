# Arch Player: baseline (gmu and mpv today)

Measured 08/12/2026 with `tools/arch-player/bench-baseline.sh` (3 runs per case; median, with the range of the 3 runs), speaker checked muted, no battery-calibration load, leftover players killed before each case. .14 = R36S Soysauce (RK3326, 640x480) with libmali and, separately, with panfrost; .16 = RG43V PRO (RK3562, 1024x768). mpv 0.38 rev 4 (with libmpv) run as `start_mplayer.sh` runs it (`--hwdec=auto-safe`).

- start_ms: launch to the player's audio stream playing (the video's first frame is not measured separately). cpu_pct: the player process over 30 s, % of one core. rss_mb: VmRSS sampled once at 30 s. drops: mpv frame + decoder drops. hwdec / vo: what mpv reported.
- gmu: start_ms is `timeout`: gmu opens with the list but waits for a button before playing, and tests never inject buttons; its numbers are the open UI.

This is the "never slower" gate: Arch Player must match or beat each row, on each console and GPU driver.

## .14 libmali

| Player | Case | start_ms | cpu_pct (range) | rss_mb | drops (range) | hwdec | vo |
|---|---|---|---|---|---|---|---|
| gmu | flac | timeout | 13 (13-13) | 53 | 0 (0-0) | - | - |
| gmu | mp3-320k | timeout | 13 (13-13) | 53 | 0 (0-0) | - | - |
| mpv | flac | 1173 | 13 (13-13) | 54 | 0 (0-0) | none | none |
| mpv | h264-480p | 3271 | 91 (90-91) | 153 | 0 (0-0) | no | gpu |
| mpv | h264-720p | 3216 | 115 (114-115) | 181 | 322 (314-335) | no | gpu |
| mpv | h265-720p | 3909 | 286 (279-290) | 198 | 433 (398-460) | no | gpu |
| mpv | mp3-320k | 1238 | 13 (13-13) | 55 | 0 (0-0) | none | none |

## .14 panfrost

| Player | Case | start_ms | cpu_pct (range) | rss_mb | drops (range) | hwdec | vo |
|---|---|---|---|---|---|---|---|
| mpv | flac | 1179 | 13 (13-13) | 40 | 0 (0-0) | none | none |
| mpv | h264-480p | 1471 | 28 (27-28) | 90 | 0 (0-0) | drm | gpu |
| mpv | h264-720p | 1844 | 51 (51-51) | 95 | 0 (0-0) | drm | gpu |
| mpv | h265-720p | 2261 | 312 (312-314) | 94 | 389 (370-404) | no | gpu |
| mpv | mp3-320k | 1338 | 13 (13-14) | 41 | 0 (0-0) | none | none |

## .16

| Player | Case | start_ms | cpu_pct (range) | rss_mb | drops (range) | hwdec | vo |
|---|---|---|---|---|---|---|---|
| gmu | flac | timeout | 8 (8-8) | 59 | 0 (0-0) | - | - |
| gmu | mp3-320k | timeout | 8 (8-8) | 59 | 0 (0-0) | - | - |
| mpv | flac | 658 | 6 (6-6) | 56 | 0 (0-0) | none | none |
| mpv | h264-480p | 1893 | 51 (48-52) | 159 | 0 (0-0) | no | gpu |
| mpv | h264-720p | 1898 | 67 (9-70) | 188 | 97 (9-98) | no | gpu |
| mpv | h265-720p | 1921 | 32 (16-68) | 182 | 28 (15-61) | no | gpu |
| mpv | mp3-320k | 675 | 6 (6-6) | 56 | 0 (0-0) | none | none |

## Findings

- **Hardware decoding works only with panfrost.** On the .14 with panfrost mpv uses `hwdec=drm` for H.264: 720p at 51 % CPU and no dropped frames, against 115 % and ~320 drops with libmali (`h264-drm` "Could not create device"). H.265 is software on both drivers. Arch Player must keep `hwdec=drm` on panfrost and look for the libmali path separately.
- **.16 video runs are unstable:** in each 720p case one of the three runs shows a few % CPU and few drops (h264-720p 9 %, h265-720p 16-32 %), which looks like playback stalling rather than decoding cheaply. The medians stand, but plan 2 logs `time-pos` progress to tell a stall from real decoding before using these rows as a gate.

