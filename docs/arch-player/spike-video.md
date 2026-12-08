# Arch Player: video spike

08/12/2026. Spike: `spikes/arch-player-video/spike.c` (libmpv render API,
`MPV_RENDER_API_TYPE_OPENGL` on a GLES 2 SDL2 window under sway, a rectangle
drawn over the video every frame as the app's controls), measured with
`spikes/arch-player-video/run.sh`, same cases and measures as
`docs/arch-player/baseline.md`. Path B is the mpv binary as the system runs it
today (`start_mplayer.sh`, `--hwdec=auto-safe`), from the baseline.

| Console | Case | A cpu_pct | B cpu_pct | A drops | B drops | A rss_mb | B rss_mb |
|---|---|---|---|---|---|---|---|
| .14 (libmali) | h264-480p | 99 | 90 | 49 | 0 | 125 | 152 |
| .14 (libmali) | h264-720p | 178 | 117 | 65 | 332 | 156 | 181 |
| .14 (libmali) | h265-720p | 309 | 293 | 605 | 450 | 158 | 177 |
| .16 | h264-480p | 55 | 50 | 26 | 0 | 129 | 159 |
| .16 | h264-720p | 81 | 62 | 25 | 87 | 159 | 188 |
| .16 | h265-720p | 144 | 92 | 27 | 82 | 175 | 183 |

Findings:

- Neither path decodes in hardware today: mpv tries `h264-drm` and
  `h264-drm-copy`, "Could not create device", then software decoding; the
  spike reports `hwdec=no`. Hardware decoding (rkvdec/hantro through
  v4l2-request) is a separate improvement for both.
- mpv's own output is Vulkan (`vo=gpu`, context `waylandvk`, libplacebo);
  the spike renders through GLES. A costs more CPU in every case and drops
  frames at 480p where B drops none.

**Decision: path B.** Arch Player shows video in libmpv's own output
(`vo=gpu`, its own Wayland surface, as mpv does today) and draws its controls
as an overlay above it, not through the render API inside the SDL window.
Path A was not measured on panfrost: it already loses on libmali and on the
RK3562, and the rule is that A must win in every case on every driver.
