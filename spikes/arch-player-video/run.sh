#!/bin/bash
# run.sh HOST BIN: path A (libmpv render API in an SDL GLES window) on the
# Task 2 video cases; same measures as bench-baseline.sh.
set -euo pipefail
host=192.168.3.$1 bin=$2
O=(-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
sshpass -e scp -q "${O[@]}" "$(dirname "$0")/${bin}" "root@${host}:/tmp/spike"
for c in h264-480p.mp4 h264-720p.mp4 h265-720p.mkv; do
  out=$(sshpass -e ssh "${O[@]}" "root@${host}" "bash -s ${c}" <<'R'
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1 SDL_VIDEODRIVER=wayland PIPEWIRE_RUNTIME_DIR=/run/pipewire
wpctl set-mute @DEFAULT_AUDIO_SINK@ 1; trap 'wpctl set-mute @DEFAULT_AUDIO_SINK@ 0' EXIT
before=$(pactl list short sink-inputs | awk '{printf "%s ", $1}')
t0=$(date +%s%N)
/tmp/spike /storage/roms/mplayer/bench/$1 33 >/tmp/spike.out 2>/tmp/spike.err &
new() { pactl list sink-inputs | awk -v old=" ${before} " '/^Sink Input #/{id=substr($3,2)} /Corked: no/ && index(old," "id" ")==0{f=1} END{exit !f}'; }
for i in $(seq 1 400); do new && break; sleep 0.02; done
t1=$(date +%s%N); pid=$(pidof spike)
a=$(awk '{print $14+$15}' /proc/$pid/stat); sleep 30; b=$(awk '{print $14+$15}' /proc/$pid/stat)
rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/$pid/status)
wait
echo "start_ms=$(( (t1-t0)/1000000 )) cpu_pct=$(( (b-a)*100/3000 )) rss_mb=$rss $(cat /tmp/spike.out) err=$(head -c 120 /tmp/spike.err | tr '\n' ' ')"
R
)
  echo "$1 A ${c%.*} ${out}"
done
