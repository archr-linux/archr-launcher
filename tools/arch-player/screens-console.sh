#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run on the console as root: bash -s [plan3] < tools/arch-player/screens-console.sh (medidas-plano2.md, 0.14.1;
# with plan3: plan 3's screens, medidas-plano3.md).
# screens-console.sh — on the console: the installed app per screen, as the .10 rows
# (ARCH_PLAYER_FRAMES=1, 20 s per screen, started by script, no buttons).
# Prints one line per screen. Speaker muted during the run.
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire HOME=/storage
export SWAYSOCK=$(ls /var/run/0-runtime-dir/sway-ipc.*.sock | head -1)
was=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
case "$was" in *MUTED*) ;; *) trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT ;; esac
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || { echo not-muted; exit 1; }
FLAC=/storage/ap-mem/t1.flac
MKV=/storage/arch-player-test/tracks-480p.mkv
send() { archr-playerd send "$1" >/dev/null 2>&1; }
inwin() { swaymsg -t get_tree 2>/dev/null | grep -q '"app_id": "archr-player"'; }
one() { # label, music(yes/no), args...
  local label=$1 music=$2; shift 2
  pkill -x archr-player; sleep 1
  send '{"id":9,"cmd":"stop"}'
  if [ "$music" = yes ]; then
    send "{\"id\":1,\"cmd\":\"load\",\"kind\":\"music\",\"items\":[{\"path\":\"$FLAC\"}],\"start\":0,\"at\":0}"
    send '{"id":2,"cmd":"set_repeat","mode":"one"}'
    sleep 2
  fi
  local log=/tmp/ap-scr-$label.log t0 win=timeout
  t0=$(date +%s%N)
  ARCH_PLAYER_FRAMES=1 /usr/bin/archr-player "$@" >"$log" 2>&1 &
  local pid=$!
  while [ $(( ($(date +%s%N) - t0) / 1000000 )) -lt 10000 ]; do
    if inwin; then win=$(( ($(date +%s%N) - t0) / 1000000 )); break; fi
    sleep 0.02
  done
  sleep 10
  local a b
  a=$(awk '{print $14+$15}' /proc/$pid/stat); sleep 10.5; b=$(awk '{print $14+$15}' /proc/$pid/stat)
  local rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/$pid/status)
  local fr=$(grep 'frames:' "$log" | tail -2 | sed 's/.*frames: //' | tr '\n' ';')
  kill $pid; wait $pid 2>/dev/null
  echo "$label window_ms=$win app_cpu_pct=$(( (b - a) * 100 / 1050 )) app_rss_mb=$rss frames=[$fr] temp=$(( $(cat /sys/class/thermal/thermal_zone0/temp) / 1000 ))C"
}
if [ "${1:-plan2}" = plan3 ]; then
  # plan 3's screens (medidas-plano3.md, Task 20): the lists come from the
  # network or the player's cache, as a user opening them.
  one S06a no --screen S06a
  one S10a no --screen S10a
  one S11a no --screen S11a
  one S12a no --screen S12a
  one S12c no --screen S12c
  one S12d no --screen S12d
  [ "${NOPLAY:-}" = 1 ] || one S17 yes --screen S17   # NOPLAY=1: no playback at all
else
  one S07a no --screen S07a
  one S08a no --open "$FLAC"
  one S08e yes --screen S08e
  one S09a no --open "$MKV"
  one S10c yes --screen S10c
fi
pkill -x archr-player
send '{"id":9,"cmd":"stop"}'
send '{"id":2,"cmd":"set_repeat","mode":"off"}'
