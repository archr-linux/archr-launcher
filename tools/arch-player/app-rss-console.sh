#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run on the console as root: bash -s < tools/arch-player/app-rss-console.sh (medidas-plano2.md, 0.14.1).
# app-rss-console.sh — (1) mpv vs the daemon on the 7.6 MB FLAC t7 (RSS after 20 s);
# (2) the app on S08a while the 14 songs change every 6 s (3 laps), default
# glibc vs fixed thresholds: RSS / anon / file after each lap. Speaker muted.
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire HOME=/storage
was=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
case "$was" in *MUTED*) ;; *) trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT ;; esac
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || { echo not-muted; exit 1; }
send() { archr-playerd send "$1" >/dev/null 2>&1; }
m() { awk '/VmRSS/{r=$2}/RssAnon/{a=$2}/RssFile/{f=$2} END{printf "rss=%d anon=%d file=%d", r/1024, a/1024, f/1024}' /proc/$1/status; }
pkill -x archr-player
for f in t7.flac t1.flac; do
  send '{"id":9,"cmd":"stop"}'; pkill -x mpv; sleep 1
  /usr/bin/start_mplayer.sh /storage/ap-mem/$f >/dev/null 2>&1 &
  sleep 20; p=$(pidof mpv | cut -d' ' -f1); echo "mpv $f $(m $p)"
  echo '{"command":["quit"]}' | socat - /tmp/mpvsocket >/dev/null 2>&1; sleep 2
  systemctl restart archr-playerd; sleep 1
  send "{\"id\":1,\"cmd\":\"load\",\"kind\":\"music\",\"items\":[{\"path\":\"/storage/ap-mem/$f\"}],\"start\":0,\"at\":0}"
  sleep 20; echo "archr-playerd $f $(m $(systemctl show -p MainPID --value archr-playerd))"
done
send '{"id":9,"cmd":"stop"}'
items=$(ls /storage/ap-mem/*.flac /storage/ap-mem/*.mp3 | awk '{printf "%s{\"path\":\"%s\"}", (NR>1?",":""), $0}')
for variant in default tuned; do
  pkill -x archr-player; sleep 2
  send "{\"id\":1,\"cmd\":\"load\",\"kind\":\"music\",\"items\":[$items],\"start\":0,\"at\":0}"
  if [ $variant = tuned ]; then
    GLIBC_TUNABLES=glibc.malloc.mmap_threshold=131072:glibc.malloc.trim_threshold=131072 /usr/bin/archr-player --screen S08a >/dev/null 2>&1 &
  else
    /usr/bin/archr-player --screen S08a >/dev/null 2>&1 &
  fi
  p=$!; sleep 6
  send '{"id":2,"cmd":"set_repeat","mode":"all"}'
  echo "$variant start $(m $p)"
  for lap in 1 2 3; do
    for i in $(seq 14); do send '{"id":3,"cmd":"next"}'; sleep 6; done
    echo "$variant lap$lap $(m $p)"
  done
  sleep 30; echo "$variant +30s $(m $p)"
  kill $p; wait $p 2>/dev/null
done
send '{"id":9,"cmd":"stop"}'
send '{"id":2,"cmd":"set_repeat","mode":"off"}'
