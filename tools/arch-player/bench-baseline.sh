#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# bench-baseline.sh HOST [RUNS] [PLAYERS]
#
# Arch Player baseline: how gmu and mpv do today on a console, the numbers
# Arch Player may not make worse. HOST is the last octet or a full address
# (root over SSH, password in SSHPASS). PLAYERS is "gmu mpv" by default.
# One line per case and run:
#   <host> <player> <case> start_ms=<n> cpu_pct=<n> rss_mb=<n> drops=<n>
# start_ms: launch to the player's stream playing (pipewire-pulse); cpu_pct: the player
# process over 30 s, in % of one core; rss_mb: its VmRSS after 30 s;
# drops: mpv frame-drop-count + decoder-frame-drop-count (video only).
# Refuses to run while the battery-calibration load test runs, and keeps
# the speaker muted during the measures.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
host=$1; runs=${2:-3}; players=${3:-"gmu mpv"}
[[ ${host} == *.* ]] || host=192.168.3.${host}
media=${here}/media
O=(-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
x() { sshpass -e ssh -n "${O[@]}" "root@${host}" "$@"; }
xin() { sshpass -e ssh "${O[@]}" "root@${host}" "$@"; }

mkdir -p "${media}"
gen() { [ -s "${media}/$1" ] || ffmpeg -loglevel error -y "${@:2}" "${media}/$1"; }
gen mp3-320k.mp3 -f lavfi -i "sine=f=440:d=60" -c:a libmp3lame -b:a 320k
gen flac.flac -f lavfi -i "sine=f=440:d=60" -c:a flac
gen h264-480p.mp4 -f lavfi -i "testsrc2=s=854x480:r=30:d=60" -f lavfi -i "sine=d=60" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -c:a aac -shortest
gen h264-720p.mp4 -f lavfi -i "testsrc2=s=1280x720:r=30:d=60" -f lavfi -i "sine=d=60" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -c:a aac -shortest
gen h265-720p.mkv -f lavfi -i "testsrc2=s=1280x720:r=30:d=60" -f lavfi -i "sine=d=60" \
  -c:v libx265 -preset veryfast -pix_fmt yuv420p -c:a aac -shortest

if x 'systemctl is-active -q battload || systemctl is-active -q battlog'; then
  echo "refused: battery calibration load test is running on ${host}" >&2
  exit 2
fi
x 'mkdir -p /storage/roms/mplayer/bench'
sshpass -e scp -q "${O[@]}" "${media}"/* "root@${host}:/storage/roms/mplayer/bench/"

remote=$(cat <<'EOF'
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1 SDL_VIDEODRIVER=wayland
export PIPEWIRE_RUNTIME_DIR=/run/pipewire
player=$1 file=/storage/roms/mplayer/bench/$2
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1
trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT
export XDG_RUNTIME_DIR
before=$(pactl list short sink-inputs 2>/dev/null | awk '{printf "%s ", $1}')
t0=$(date +%s%N)
if [ "${player}" = gmu ]; then
  printf '%s\n' "${file}" >/tmp/bench.m3u
  /usr/bin/start_gmu.sh /tmp/bench.m3u >/dev/null 2>&1 &
  name=gmu.bin
else
  /usr/bin/start_mplayer.sh "${file}" >/tmp/bench-mpv.log 2>&1 &
  name=mpv
fi
# The output stays open after a sound (issue #80), so the ALSA PCM says
# nothing: wait for a new stream (not there before the launch) that plays;
# pipewire-pulse lists SDL's and mpv's streams alike.
playing_new() {
  pactl list sink-inputs 2>/dev/null | awk -v old=" ${before} " '
    /^Sink Input #/ { id = substr($3, 2) } /Corked: no/ && index(old, " " id " ") == 0 { f = 1 }
    END { exit !f }'
}
for i in $(seq 1 400); do playing_new && break; sleep 0.02; done
t1=$(date +%s%N)
pid=$(pidof ${name} | cut -d' ' -f1)
ticks() { awk '{print $14+$15}' /proc/${pid}/stat; }
a=$(ticks); sleep 30; b=$(ticks)
rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/${pid}/status)
drops=0
if [ "${name}" = mpv ]; then
  q() { echo "{\"command\":[\"get_property\",\"$1\"]}" | socat - /tmp/mpvsocket | sed -n 's/.*"data":\([0-9]*\).*/\1/p'; }
  drops=$(( $(q frame-drop-count || echo 0) + $(q decoder-frame-drop-count || echo 0) ))
  echo '{"command":["quit"]}' | socat - /tmp/mpvsocket >/dev/null 2>&1
else
  kill -HUP ${pid}
fi
sleep 2
echo "start_ms=$(( (t1 - t0) / 1000000 )) cpu_pct=$(( (b - a) * 100 / 3000 )) rss_mb=${rss} drops=${drops}"
EOF
)

for run in $(seq 1 "${runs}"); do
  for p in ${players}; do
    for c in mp3-320k.mp3 flac.flac h264-480p.mp4 h264-720p.mp4 h265-720p.mkv; do
      [ "${p}" = gmu ] && [[ ${c} != *.mp3 && ${c} != *.flac ]] && continue
      echo "${host##*.} ${p} ${c%.*} $(xin "bash -s ${p} ${c}" <<<"${remote}" 2>/dev/null | tail -1)"
    done
  done
done
