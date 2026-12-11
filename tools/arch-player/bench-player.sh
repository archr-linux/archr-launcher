#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# bench-player.sh HOST [RUNS] [CASES]
#
# A case is a file of tools/arch-player/media, or NAME=KIND:URL for an
# online radio or channel (plan 3): KIND radio (Kind::Radio, no owner) or
# stream (IPTV, Kind::Stream, owned by the held connection) or video (a
# public-domain film, Kind::Video, as S12d plays it), e.g.
#   cultura=stream:https://player-tvcultura.stream.uol.com.br/live/tvcultura.m3u8
# URL cases wait up to 20 s for the sound (the network is in the start).
#
# Arch Player against the baseline (bench-baseline.sh): the same media,
# guards and output format, driving archr-playerd's socket (`archr-playerd
# send`), never buttons. HOST is the last octet or a full address (root
# over SSH, password in SSHPASS). One line per case and run:
#   <host> archr-playerd <case> start_ms=<n> cpu_pct=<n> rss_mb=<n> tpos=<s> ...
# start_ms: the Load request to a new playing stream in pipewire-pulse (as
# the baseline: audio for video files too); cpu_pct: the daemon (libmpv
# runs in it) over 30 s, % of one core; rss_mb: its VmRSS after 30 s;
# The Load is sent on a connection held open like the app's (socat), with
# at=0: the daemon would otherwise resume a video from its history (F077).
# tpos: the position after those 30 s (a stall shows as tpos far below
# 30); drops: not exposed by the daemon (n/a); video: codec WxH reported.
# The daemon is restarted before each case (fresh libmpv handle, as after
# its 120 s idle). Refuses to run while the battery-calibration load test
# runs, and keeps the speaker muted during the measures.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
host=$1; runs=${2:-3}
cases=${3:-"mp3-320k.mp3 flac.flac h264-480p.mp4 h264-720p.mp4 h265-720p.mkv"}
[[ ${host} == *.* ]] || host=192.168.3.${host}
media=${here}/media
O=(-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
x() { sshpass -e ssh -n "${O[@]}" "root@${host}" "$@"; }
xin() { sshpass -e ssh "${O[@]}" "root@${host}" "$@"; }

[ -s "${media}/flac.flac" ] || { echo "run bench-baseline.sh once first (it makes the media)" >&2; exit 2; }
if x 'systemctl is-active -q battload || systemctl is-active -q battlog'; then
  echo "refused: battery calibration load test is running on ${host}" >&2
  exit 2
fi
x 'command -v archr-playerd >/dev/null' || { echo "archr-playerd is not installed on ${host}" >&2; exit 2; }
x 'mkdir -p /storage/roms/mplayer/bench'
sshpass -e scp -q "${O[@]}" "${media}"/* "root@${host}:/storage/roms/mplayer/bench/"

remote=$(cat <<'EOF'
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1
export PIPEWIRE_RUNTIME_DIR=/run/pipewire
case "$1" in
  *=radio:*|*=stream:*|*=video:*) spec=${1#*=}; kind=${spec%%:*}; file=${spec#*:}; limit=20000 ;;
  *) file=/storage/roms/mplayer/bench/$1; limit=10000
     case "${file}" in *.mp3|*.flac) kind=music ;; *) kind=video ;; esac ;;
esac
fail() { echo "error=$1"; exit 1; }
if systemctl is-active -q battload || systemctl is-active -q battlog; then fail battery-load-test; fi
pkill -x mpv; pkill -x gmu.bin; pkill -x archr-player; sleep 0.5
# Cool-down (Task 1: back-to-back video cases heat the console and drift):
# wait up to 3 min for the SoC at <= 63 degrees.
for _ in $(seq 90); do [ "$(cat /sys/class/thermal/thermal_zone0/temp)" -le 63000 ] && break; sleep 2; done
was=$(wpctl get-volume @DEFAULT_AUDIO_SINK@)
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
case "${was}" in *MUTED*) ;; *) trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT ;; esac
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || fail not-muted
systemctl restart archr-playerd
for _ in $(seq 50); do archr-playerd send '{"id":0,"cmd":"get_state"}' >/dev/null 2>&1 && break; sleep 0.1; done
pid=$(systemctl show -p MainPID --value archr-playerd)
[ -n "${pid}" ] && [ "${pid}" != 0 ] || fail no-daemon
before=$(pactl list short sink-inputs 2>/dev/null | awk '{printf "%s ", $1}')
playing_new() {
  pactl list sink-inputs 2>/dev/null | awk -v old=" ${before} " '
    /^Sink Input #/ { id = substr($3, 2) } /Corked: no/ && index(old, " " id " ") == 0 { f = 1 }
    END { exit !f }'
}
t0=$(date +%s%N)
# The connection stays open as the app's would: the daemon stops a video
# whose owner went away (client_gone).
(printf '%s\n' "{\"id\":1,\"cmd\":\"load\",\"kind\":\"${kind}\",\"items\":[{\"path\":\"${file}\"}],\"start\":0,\"at\":0}"; sleep 45) \
  | socat - "UNIX-CONNECT:${XDG_RUNTIME_DIR}/archr-playerd.sock" >/tmp/bench-ap.reply 2>&1 &
holder=$!
start=timeout
while [ $(( ($(date +%s%N) - t0) / 1000000 )) -lt "${limit}" ]; do
  if playing_new; then start=$(( ($(date +%s%N) - t0) / 1000000 )); break; fi
  sleep 0.02
done
ticks() { awk '{print $14+$15}' /proc/${pid}/stat 2>/dev/null; }
a=$(ticks); sleep 30; b=$(ticks)
[ -n "${a}" ] && [ -n "${b}" ] || fail daemon-exited
rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/${pid}/status)
cpu="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)@$(( $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq) / 1000 ))MHz"
state=$(archr-playerd send '{"id":2,"cmd":"get_state"}' 2>/dev/null)
tpos=$(printf '%s' "${state}" | sed -n 's/.*"pos":\([0-9.]*\).*/\1/p' | cut -d. -f1)
video=$(printf '%s' "${state}" | sed -n 's/.*"video":{"codec":"\([^"]*\)","w":\([0-9]*\),"h":\([0-9]*\)}.*/\1_\2x\3/p')
playing=$(printf '%s' "${state}" | sed -n 's/.*"playing":\([a-z]*\).*/\1/p')
archr-playerd send '{"id":3,"cmd":"stop"}' >/dev/null 2>&1
pkill -P ${holder} 2>/dev/null; kill ${holder} 2>/dev/null; pkill -f "^socat - UNIX-CONNECT:${XDG_RUNTIME_DIR}/archr-playerd.sock"
sleep 2
temp=$(( $(cat /sys/class/thermal/thermal_zone0/temp) / 1000 ))
echo "start_ms=${start} cpu_pct=$(( (b - a) * 100 / 3000 )) rss_mb=${rss} drops=n/a tpos=${tpos:-?} playing=${playing:-?} video=${video:--} cpu=${cpu} temp=${temp}C"
EOF
)

for run in $(seq 1 "${runs}"); do
  for c in ${cases}; do
    case "${c}" in *=*) label=${c%%=*} ;; *) label=${c%.*} ;; esac
    echo "${host##*.} archr-playerd ${label} $(xin "bash -s '${c}'" <<<"${remote}" 2>>"${here}/bench-${host##*.}.err" | tail -1)"
  done
done
