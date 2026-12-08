# Arch Player: baseline (gmu and mpv today)

Measured 08/12/2026 with `tools/arch-player/bench-baseline.sh` (3 runs each, medians), speaker muted, no battery-calibration load. .14 = R36S Soysauce (RK3326, 640x480, libmali), .16 = RG43V PRO (RK3562, 1024x768). mpv 0.38 as `start_mplayer.sh` runs it (`--hwdec=auto-safe`), system archr 127 / 119.

- start_ms: launch to the player's audio stream playing. cpu_pct: the player process over 30 s, % of one core. rss_mb: VmRSS after 30 s. drops: mpv frame + decoder drops over the first ~33 s.
- gmu: start_ms is not measured. gmu opens with the list but waits for a button before playing, and tests never inject buttons; its numbers are the open UI, not playback.

This is the "never slower" gate: Arch Player must match or beat each row on both consoles.

## .14

| Player | Case | start_ms | cpu_pct | rss_mb | drops |
|---|---|---|---|---|---|
| gmu | flac | n/a | 13 | 53 | 0 |
| gmu | mp3-320k | n/a | 13 | 53 | 0 |
| mpv | flac | 1090 | 13 | 54 | 0 |
| mpv | h264-480p | 3260 | 90 | 152 | 0 |
| mpv | h264-720p | 3347 | 117 | 181 | 332 |
| mpv | h265-720p | 3932 | 293 | 177 | 450 |
| mpv | mp3-320k | 1216 | 13 | 55 | 0 |

## .16

| Player | Case | start_ms | cpu_pct | rss_mb | drops |
|---|---|---|---|---|---|
| gmu | flac | n/a | 8 | 61 | 0 |
| gmu | mp3-320k | n/a | 8 | 59 | 0 |
| mpv | flac | 595 | 6 | 56 | 0 |
| mpv | h264-480p | 1987 | 50 | 159 | 0 |
| mpv | h264-720p | 1887 | 62 | 188 | 87 |
| mpv | h265-720p | 1961 | 92 | 183 | 82 |
| mpv | mp3-320k | 646 | 6 | 56 | 0 |

Notes: on the .14 mpv drops frames on 720p H.264 (~330) and H.265 (~450, ~290% CPU): RK3326 decodes those in software today. On the .16 the 720p cases also drop (55-99 H.264, 31-93 H.265).
