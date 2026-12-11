#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
# Run on the console as root: bash -s URL [SCREEN] < tools/arch-player/rss-radio-console.sh (medidas-plano3.md, Task 20).
# rss-radio-console.sh — RSS of daemon, app and archr-osd every minute: a
# radio station (Kind::Radio, URL) for 40 min; the app open on SCREEN
# (default S12c, the IPTV guide: lists and guide fetched as a user opening
# it) for the first 20, closed for the last 20 (radio keeps playing: it has
# no owner). The installed daemon, restarted at the start. Speaker muted
# for the whole run, put back as found.
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire HOME=/storage
url=$1; screen=${2:-S12c}
was=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
case "$was" in *MUTED*) ;; *) trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT ;; esac
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || { echo not-muted; exit 1; }
send() { archr-playerd send "$1" >/dev/null 2>&1; }
r() { [ -n "$1" ] && awk '/VmRSS/{r=$2}/RssAnon/{a=$2} END{printf "%d/%d", r/1024, a/1024}' /proc/$1/status 2>/dev/null || echo -; }
pkill -x archr-player
systemctl restart archr-playerd
for _ in $(seq 50); do archr-playerd send '{"id":0,"cmd":"get_state"}' >/dev/null 2>&1 && break; sleep 0.1; done
echo "fresh daemon idle: daemon=$(r $(systemctl show -p MainPID --value archr-playerd)) (rss/anon MB)"
send "{\"id\":1,\"cmd\":\"load\",\"kind\":\"radio\",\"items\":[{\"path\":\"$url\"}],\"start\":0,\"at\":0}"
/usr/bin/archr-player --screen "$screen" >/tmp/ap-radio-app.log 2>&1 &
apid=$!
for m in $(seq 0 39); do
  if [ $m = 20 ]; then kill $apid; wait $apid 2>/dev/null; apid=; fi
  js=$(archr-playerd send '{"id":5,"cmd":"get_state"}' 2>/dev/null)
  st=$(printf '%s' "$js" | sed -n 's/.*"kind":\([a-z"]*\).*"playing":\([a-z]*\).*/\1:\2/p')
  pos=$(printf '%s' "$js" | sed -n 's/.*"pos":\([0-9]*\).*/\1/p')
  osd=$(pgrep -x archr-osd | head -1)
  dpid=$(systemctl show -p MainPID --value archr-playerd)
  echo "min=$m app=$([ -n "$apid" ] && echo open || echo closed) daemon=$(r $dpid) app=$(r $apid) osd=$(r $osd) state=${st:-?} pos=${pos:-?} memavail=$(awk '/MemAvailable/{print int($2/1024)}' /proc/meminfo) temp=$(( $(cat /sys/class/thermal/thermal_zone0/temp) / 1000 ))"
  sleep 60
done
send '{"id":4,"cmd":"stop"}'
echo "daemon NRestarts=$(systemctl show -p NRestarts --value archr-playerd)"
