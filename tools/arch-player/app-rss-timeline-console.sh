#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run on the console as root: bash -s < tools/arch-player/app-rss-timeline-console.sh
# (medidas-plano2.md, 0.14.2). The app open on S08a the whole run (MINUTES,
# 20) with music: the installed daemon restarted, the 14 songs of
# /storage/ap-mem on repeat all, `next` every 30 s (a lap every ~6 min with
# the songs' own ends). RSS of daemon, app and archr-osd every minute.
# Speaker muted for the whole run.
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire HOME=/storage
was=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
case "$was" in *MUTED*) ;; *) trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT ;; esac
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || { echo not-muted; exit 1; }
send() { archr-playerd send "$1" >/dev/null 2>&1; }
pkill -x archr-player
systemctl restart archr-playerd
for _ in $(seq 50); do archr-playerd send '{"id":0,"cmd":"get_state"}' >/dev/null 2>&1 && break; sleep 0.1; done
dpid=$(systemctl show -p MainPID --value archr-playerd)
r() { [ -n "$1" ] && awk '/VmRSS/{print int($2/1024)}' /proc/$1/status 2>/dev/null || echo -; }
echo "fresh daemon idle: daemon=$(r $dpid)"
items=$(ls /storage/ap-mem/*.flac /storage/ap-mem/*.mp3 | awk '{printf "%s{\"path\":\"%s\"}", (NR>1?",":""), $0}')
send "{\"id\":1,\"cmd\":\"load\",\"kind\":\"music\",\"items\":[$items],\"start\":0,\"at\":0}"
ARCH_PLAYER_FRAMES=0 /usr/bin/archr-player --screen S08a >/tmp/ap-timeline-app.log 2>&1 &
apid=$!
# The app sends its own settings (repeat off) when it connects: repeat all after it.
sleep 5
send '{"id":2,"cmd":"set_repeat","mode":"all"}'
for m in $(seq 0 ${MINUTES:-20}); do
  js=$(archr-playerd send '{"id":5,"cmd":"get_state"}' 2>/dev/null)
  st=$(printf '%s' "$js" | sed -n 's/.*"playing":\([a-z]*\).*/\1/p')/$(printf '%s' "$js" | sed -n 's/.*"repeat":"\([a-z]*\)".*/\1/p')/$(printf '%s' "$js" | sed -n 's/.*"index":\([0-9]*\).*/\1/p')
  osd=$(pgrep -x archr-osd | head -1)
  dpid=$(systemctl show -p MainPID --value archr-playerd)
  echo "min=$m app=$([ -n "$apid" ] && echo open || echo closed) daemon=$(r $dpid) app_rss=$(r $apid) osd=$(r $osd) playing=${st:-?} memavail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) temp=$(( $(cat /sys/class/thermal/thermal_zone0/temp) / 1000 ))"
  [ $m = ${MINUTES:-20} ] && break
  sleep 30; send '{"id":3,"cmd":"next"}'; sleep 30; send '{"id":3,"cmd":"next"}'
done
kill $apid; wait $apid 2>/dev/null
send '{"id":4,"cmd":"stop"}'
send '{"id":2,"cmd":"set_repeat","mode":"off"}'
echo "daemon NRestarts=$(systemctl show -p NRestarts --value archr-playerd) pid_now=$(systemctl show -p MainPID --value archr-playerd)"
