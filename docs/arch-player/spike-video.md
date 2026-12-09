# Arch Player: video spike

08/12/2026. Spike: `spikes/arch-player-video/spike.c` (libmpv render API,
`MPV_RENDER_API_TYPE_OPENGL` on a GLES 2 SDL2 window under sway, a rectangle
drawn over the video every frame as the app's controls), measured with
`spikes/arch-player-video/run.sh`, same cases and measures as
`docs/arch-player/baseline.md`. Path B is the mpv binary as the system runs it
today (`start_mplayer.sh`, `--hwdec=auto-safe`), from the baseline.

| Console | Case | A cpu_pct | B cpu_pct | A drops | B drops | A rss_mb | B rss_mb | A start_ms | B start_ms |
|---|---|---|---|---|---|---|---|---|---|
| .14 (libmali) | h264-480p | 99 | 90 | 49 | 0 | 125 | 152 | 603 | 3260 |
| .14 (libmali) | h264-720p | 178 | 117 | 65 | 332 | 156 | 181 | 545 | 3347 |
| .14 (libmali) | h265-720p | 309 | 293 | 605 | 450 | 158 | 177 | 886 | 3932 |
| .16 | h264-480p | 55 | 50 | 26 | 0 | 129 | 159 | 356 | 1987 |
| .16 | h264-720p | 81 | 62 | 25 | 87 | 159 | 188 | 345 | 1887 |
| .16 | h265-720p | 144 | 92 | 27 | 82 | 175 | 183 | 387 | 1961 |

Findings:

- Neither path decodes in hardware today: mpv tries `h264-drm` and
  `h264-drm-copy`, "Could not create device", then software decoding; the
  spike reports `hwdec=no`. Hardware decoding (rkvdec/hantro through
  v4l2-request) is a separate improvement for both.
- mpv's own output is Vulkan (`vo=gpu`, context `waylandvk`, libplacebo);
  the spike renders through GLES. A costs more CPU in every case and drops
  frames at 480p where B drops none.
- The trade-off is not one-sided: at 720p A drops far fewer frames than B in
  4 of the 6 cases (65 vs 332, 25 vs 87, 27 vs 82; H.265 on the .14 is worse
  on A), and A starts sooner (345-886 ms against 1887-3932 ms; A's start has
  no app window to bring up, B's includes mpv's own startup).
- B was measured as the plain mpv binary (rev 3, before libmpv), with no
  app and no overlay above it. The overlay's compositing cost on a Mali-G31
  is not in these numbers: plan 2 measures libmpv `vo=gpu` with an
  archr-osd-style overlay before building on B. Panfrost was not measured
  for either path; the baseline adds panfrost rows for mpv.

**Decision: path B.** Arch Player shows video in libmpv's own output
(`vo=gpu`, its own Wayland surface, as mpv does today) and draws its controls
as an overlay above it, not through the render API inside the SDL window.
Path A was not measured on panfrost: it already loses on libmali and on the
RK3562, and the rule is that A must win in every case on every driver.

## Path B with an overlay

08/12/2026 (night). Spike: `spikes/arch-player-overlay/overlay.c` (libmpv,
`vo=gpu` on mpv's own fullscreen Wayland window, as `start_mplayer.sh`), run by
`spikes/arch-player-overlay/run.sh`, three modes: `plain` (no overlay, the
control), `mpvosd` (a 100 %-wide, 28 %-high BGRA bar in `/dev/shm` composited
by mpv with `overlay-add`), `layer` (the same bar as a `zwlr_layer_shell_v1`
surface, layer overlay, anchored bottom, `wl_shm`, as archr-osd draws). The bar
is repainted and re-sent once per second and 10 times per second in a 5 s
burst every 20 s. 3 runs per case, medians (range). `tpos` = mpv `time-pos`
advance between 10 s and 30 s after playback started (20 s = no stall). Before
each case the console cooled to <= 66 °C with its CPU cap back at maximum (a
first run without that guard reached ~80 °C and a 408-600 MHz cap on the .16
and was discarded); the mode order rotates each run. Raw:
`raw/overlay-14-libmali.txt`, `raw/overlay-14-panfrost.txt`,
`raw/overlay-16.txt`; the mpv binary re-measured the same night with
`bench-baseline.sh`: `raw/overlay-14-libmali-mpvbin.txt`, `raw/overlay-16-mpvbin.txt`.

Rule (plan 2, Task 1): a mode passes a case when median cpu_pct <= baseline
median + max(3, baseline range), median drops <= baseline upper range, rss_mb
<= baseline + 10 and tpos advanced >= 18 s. hwdec `auto-safe` unless noted.

### .14 libmali (baseline: `baseline.md`)

| Mode | Case | start_ms | cpu_pct | rss_mb | drops | tpos | Pass |
|---|---|---|---|---|---|---|---|
| plain | h264-480p | 2413 | 82 (82-82) | 146 | 0 (0-0) | 20.0 | yes |
| mpvosd | h264-480p | 2408 | 86 (86-87) | 157 | 1 (0-1) | 20.0 | no: drops 1 > 0 |
| layer | h264-480p | 2344 | 82 (82-82) | 147 | 0 (0-0) | 20.0 | yes |
| plain | h264-720p | 2464 | 107 (105-107) | 175 | 340 (327-348) | 19.9 | no: drops 340 > 335 |
| mpvosd | h264-720p | 2383 | 112 (111-114) | 185 | 343 (343-348) | 20.0 | no: drops 343 > 335 |
| layer | h264-720p | 2472 | 108 (108-109) | 176 | 345 (339-346) | 20.0 | no: drops 345 > 335 |
| plain | h265-720p | 2529 | 272 (266-272) | 192 | 405 (395-415) | 20.0 | yes |
| mpvosd | h265-720p | 2480 | 276 (268-278) | 202 | 428 (419-433) | 20.0 | yes |
| layer | h265-720p | 2498 | 268 (267-269) | 193 | 418 (415-425) | 20.0 | yes |
| plain, hwdec=no | h264-480p / 720p / h265 | 2322 / 2485 / 2539 | 82 / 107 / 271 | 147 / 175 / 192 | 0 / 341 / 418 | 20.0 | 720p drops |

mpv binary the same night: h264-480p 3390 ms, 91 %, 0 drops; h264-720p 3251 ms,
122 % (115-127), 348 drops (326-359); h265-720p 3973 ms, 294 %, 520 drops
(425-555). Reported hwdec `no` everywhere, context `waylandvk`.

### .14 panfrost (baseline: `baseline.md`)

| Mode | Case | start_ms | cpu_pct | rss_mb | drops | tpos | Pass |
|---|---|---|---|---|---|---|---|
| plain | h264-480p | 686 | 20 (20-20) | 85 | 0 (0-0) | 19.9 | yes |
| mpvosd | h264-480p | 632 | 23 (23-23) | 95 | 0 (0-3) | 20.0 | yes |
| layer | h264-480p | 664 | 20 (20-20) | 85 | 0 (0-0) | 20.0 | yes |
| plain | h264-720p | 1053 | 42 (42-42) | 96 | 0 (0-0) | 20.0 | yes |
| mpvosd | h264-720p | 1050 | 45 (44-45) | 99 | 0 (0-0) | 20.0 | yes |
| layer | h264-720p | 1010 | 42 (42-42) | 96 | 0 (0-0) | 20.0 | yes |
| plain | h265-720p | 1334 | 309 (300-310) | 95 | 288 (273-300) | 20.0 | yes |
| mpvosd | h265-720p | 1351 | 306 (303-311) | 98 | 316 (303-318) | 20.0 | yes |
| layer | h265-720p | 1391 | 306 (306-310) | 95 | 291 (285-318) | 20.0 | yes |
| plain, hwdec=no | h264-480p / 720p / h265 | 1020 / 1127 / 1248 | 85 / 163 / 309 | 80 / 94 / 94 | 0 / 38 / 341 | 20.0 | 480p, 720p cpu |

Reported hwdec `drm` for H.264, `no` for H.265; context `wayland` (GL).

### .16 RK3562 (baseline: `baseline.md`)

| Mode | Case | start_ms | cpu_pct | rss_mb | drops | tpos | Pass |
|---|---|---|---|---|---|---|---|
| plain | h264-480p | 1454 | 48 (48-48) | 153 | 0 (0-0) | 20.0 | yes |
| mpvosd | h264-480p | 1423 | 51 (51-52) | 176 | 0 (0-0) | 20.0 | no: rss 176 > 169 |
| layer | h264-480p | 1409 | 48 (48-48) | 154 | 0 (0-0) | 20.0 | yes |
| plain | h264-720p | 1434 | 65 (65-65) | 183 | 99 (98-100) | 20.0 | no: drops 99 > 98 |
| mpvosd | h264-720p | 1452 | 68 (68-68) | 205 | 116 (116-117) | 20.0 | no: drops, rss |
| layer | h264-720p | 1446 | 66 (65-66) | 183 | 111 (110-112) | 19.9 | no: drops 111 > 98 |
| plain | h265-720p | 1422 | 123 (123-124) | 177 | 113 (113-115) | 20.0 | no: cpu 123 > 84, drops 113 > 61 |
| mpvosd | h265-720p | 1438 | 127 (126-127) | 201 | 134 (133-134) | 20.0 | no: cpu, drops, rss |
| layer | h265-720p | 1471 | 124 (123-124) | 178 | 126 (125-127) | 20.0 | no: cpu 124 > 84, drops 126 > 61 |
| plain, hwdec=no | h264-480p / 720p / h265 | 1449 / 1426 / 1452 | 47 / 65 / 124 | 153 / 183 / 177 | 0 / 98 / 115 | 20.0 | h265 |

mpv binary the same night: h264-480p 1924 ms, 51 %, 1 drop; h264-720p 30 %
(5, 30, 50), 45 drops (5-72); h265-720p 57 % (19-74), 51 drops (15-73).
Context `waylandvk`.

Findings:

- **Neither overlay passes the rule everywhere, so the rule gives `none`.**
  Panfrost passes every mode in every case (and starts 2-3x sooner than the
  mpv binary). On libmali `layer` misses by drops on h264-720p (345 against
  335); on the .16 `layer` misses h264-720p (111 drops against 98) and
  h265-720p.
- **The control fails the same gate.** `plain` is libmpv playing exactly as
  the mpv binary does, without any overlay, and it fails the same rows
  (libmali h264-720p drops 340; .16 h264-720p 99 drops, h265-720p 123 % and
  113 drops). The mpv binary itself, re-measured the same night, fails them
  too (libmali h264-720p 348 drops; .16 720p runs at 5-74 % CPU, which with
  ~20 s of progress in libmpv's runs means mpv's own runs stall). The .16
  720p baseline rows and the libmali h264-720p drop range do not reproduce;
  the gate there measures the baseline's noise, not the overlay.
- **Overlay cost against the control:** `layer` costs 0-1 % CPU and +0-1 MB
  everywhere; its drops match the control except .16 h264-720p (+12, a real
  cost: 110-112 against 98-100 in every run) and h265 (+13). `mpvosd` costs
  more: +3-5 % CPU, +10-24 MB RSS (mpv's OSD textures), more drops.
- Against the mpv binary measured the same night, `layer` is never slower on
  libmali (cpu 108 vs 122, start 2.5 s vs 3.3 s, drops 345 vs 348) nor on
  panfrost; on the .16 the binary's 720p numbers are stalls.
- hwdec: `auto-safe` and `no` decode the same way on libmali and the RK3562
  (both report `no`); start_ms differs by 5-20 ms (noise). On panfrost only
  `auto-safe` (= `drm` for H.264) keeps the baseline.

Decision by the rule was `none`. Douglas overruled it on 2026-12-09
(Telegram, "Sim, então pra vídeo também"): the video player draws its
controls on the `layer` path, with the numbers above (0-1 % CPU over the
plain video, the same drops except the .16 at 720p, +12/+13).

```
overlay = layer
hwdec.libmali = no
hwdec.panfrost = auto-safe
hwdec.rk3562 = auto-safe
```
