#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run on the console as root: bash -s MODE COLD RUNS < tools/arch-player/start-console.sh
# start-console.sh (medidas-plano3.md, Task 20): the app's start, no buttons.
# MODE first = no preferences.json (S00 splash, then S01 welcome on top);
# MODE warm = onboarding, tutorial and news already seen (S00, then S06a);
# MODE s07a = as warm, but `--screen S07a` (plan 2's entry, no splash).
# COLD yes drops the page cache before each run. Per run it prints the
# sway window time (polled every 20 ms) and a timeline of distinct screen images (grim at 1/4
# size, ~10 a second): "<ms> <md5>", kept in /tmp/ap-start/<run>/ to look
# at. preferences.json is put back as found (absent stays absent).
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire HOME=/storage
export SWAYSOCK=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -1)
mode=${1:-warm}; cold=${2:-no}; runs=${3:-5}
prefs=/storage/.config/arch-player/preferences.json
keep=/tmp/ap-start-prefs.keep
rm -f "$keep"; [ -e "$prefs" ] && cp -a "$prefs" "$keep"
restore() { pkill -x archr-player; if [ -e "$keep" ]; then cp -a "$keep" "$prefs"; else rm -f "$prefs"; fi; }
trap restore EXIT
ms() { echo $(( $(date +%s%N) / 1000000 )); }
inwin() { swaymsg -t get_tree 2>/dev/null | grep -q '"app_id": "archr-player"'; }
for r in $(seq "$runs"); do
  pkill -x archr-player; sleep 1.5
  if [ "$mode" != first ]; then
    printf '{"onboarding_done":true,"tutorial_done":true,"seen_version":"0.1.0"}\n' > "$prefs"
  else
    rm -f "$prefs"
  fi
  [ "$cold" = yes ] && { sync; echo 3 > /proc/sys/vm/drop_caches; sleep 1; }
  d=/tmp/ap-start/$mode-$cold-$r; rm -rf "$d"; mkdir -p "$d"
  t0=$(ms); win=timeout
  if [ "$mode" = s07a ]; then
    /usr/bin/archr-player --screen S07a >/dev/null 2>&1 &
  else
    /usr/bin/archr-player >/dev/null 2>&1 &
  fi
  pid=$!
  # the screen images on their own loop: grim takes ~0.4 s on the RK3326
  ( while [ $(( $(ms) - t0 )) -lt 6000 ]; do
      grim -s 0.25 -t ppm "$d/$(printf %05d $(( $(ms) - t0 ))).ppm" 2>/dev/null
    done ) &
  shots=$!
  # the window as plan 2 timed it (screens-console.sh: every 20 ms)
  while [ $(( $(ms) - t0 )) -lt 10000 ]; do
    inwin && { win=$(( $(ms) - t0 )); break; }
    sleep 0.02
  done
  wait $shots
  rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/$pid/status 2>/dev/null)
  kill $pid; wait $pid 2>/dev/null
  echo "run=$r mode=$mode cold=$cold window_ms=$win rss_mb_at_6s=${rss:-?} temp=$(( $(cat /sys/class/thermal/thermal_zone0/temp) / 1000 ))C"
  prev=; for f in "$d"/*.ppm; do m=$(md5sum < "$f" | cut -c1-8); [ "$m" != "$prev" ] && echo "  $(basename "$f" .ppm) $m"; prev=$m; done
done
