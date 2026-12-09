#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# run.sh HOST [RUNS] [MODES] [HWDEC]
#
# Path B with an overlay: libmpv vo=gpu (mpv's own window) with the app's
# controls above it, as overlay.c draws them (plain = no overlay, mpvosd =
# composited by mpv with overlay-add, layer = a wlr-layer-shell surface).
# Builds overlay.c for the host's SoC with the distribution toolchain, then
# per case and mode, RUNS times (3 by default), prints one line in
# bench-baseline.sh's format plus mode= and tpos=:
#   <host> <mode> <case> start_ms=<n> cpu_pct=<n> rss_mb=<n> drops=<n> hwdec=<h> ... tpos=<t10>/<t30>
# tpos is mpv's time-pos 10 s and 30 s after playback started: a stall shows
# as less than ~20 s between them.
# Guards (from bench-baseline.sh): refuses while the battery-calibration
# load test runs, refuses unless the speaker is already muted, kills
# leftover players before each case. Thermal guard: before each case waits
# (up to 10 min) for every thermal zone to be at or below COOL (m°C, 66000
# by default) and the CPU cap to be back at its maximum, so back-to-back
# video cases do not measure a throttled chip; temp= is the hottest zone at
# the start of the case. The mode order rotates every run.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
host=$1; runs=${2:-3}; modes=${3:-"plain mpvosd layer"}; hwdec=${4:-auto-safe}; cool=${COOL:-66000}
[[ ${host} == *.* ]] || host=192.168.3.${host}
media=${here}/../../tools/arch-player/media
O=(-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5)
x() { sshpass -e ssh -n "${O[@]}" "root@${host}" "$@"; }
xin() { sshpass -e ssh "${O[@]}" "root@${host}" "$@"; }

if x 'systemctl is-active -q battload || systemctl is-active -q battlog'; then
  echo "refused: battery calibration load test is running on ${host}" >&2
  exit 2
fi
if ! x 'PIPEWIRE_RUNTIME_DIR=/run/pipewire wpctl get-volume @DEFAULT_AUDIO_SINK@' | grep -q MUTED; then
  echo "refused: sink not muted"
  exit 1
fi

# Build for the host's SoC.
if x 'grep -q rk3562 /proc/device-tree/compatible'; then
  build=/home/douglas/archr-build/rk3562/build.ArchR-RK3562.aarch64; soc=rk3562
else
  build=/media/disco-local/ArchR/distribution/build.ArchR-RK3326.aarch64; soc=rk3326
fi
out=${here}/out/${soc}
mkdir -p "${out}"
if [ ! -x "${out}/overlay" ] || [ "${here}/overlay.c" -nt "${out}/overlay" ]; then
  sys=${build}/toolchain/aarch64-archr-linux-gnu/sysroot
  xml=$(find "${build}/build" -maxdepth 3 -name wlr-layer-shell-unstable-v1.xml | head -1)
  xdg=${sys}/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml
  wayland-scanner client-header "${xml}" "${out}/wlr-layer-shell-unstable-v1-client-protocol.h"
  wayland-scanner private-code "${xml}" "${out}/layer-shell.c"
  wayland-scanner client-header "${xdg}" "${out}/xdg-shell-client-protocol.h"
  wayland-scanner private-code "${xdg}" "${out}/xdg-shell.c"
  "${build}/toolchain/bin/aarch64-archr-linux-gnu-gcc" -O2 -Wall -I"${out}" \
    -o "${out}/overlay" "${here}/overlay.c" "${out}/layer-shell.c" "${out}/xdg-shell.c" \
    -lmpv -lwayland-client
fi

x 'mkdir -p /storage/roms/mplayer/bench'
sshpass -e scp -q "${O[@]}" "${media}"/h26* "root@${host}:/storage/roms/mplayer/bench/"
sshpass -e scp -q "${O[@]}" "${out}/overlay" "root@${host}:/tmp/archr-overlay"

remote=$(cat <<'EOF'
. /etc/profile >/dev/null 2>&1
export XDG_RUNTIME_DIR=/var/run/0-runtime-dir WAYLAND_DISPLAY=wayland-1 PIPEWIRE_RUNTIME_DIR=/run/pipewire
mode=$1 hwdec=$2 file=/storage/roms/mplayer/bench/$3 cool=$4
fail() { echo "error=$1"; exit 1; }
if systemctl is-active -q battload || systemctl is-active -q battlog; then fail battery-load-test; fi
wpctl get-volume @DEFAULT_AUDIO_SINK@ | grep -q MUTED || fail not-muted
pkill -x mpv; pkill -x gmu.bin; pkill -x archr-overlay; sleep 0.5
hot() { sort -n /sys/class/thermal/thermal_zone*/temp | tail -1; }
capped() { [ "$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq)" -lt "$(cat /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq)" ]; }
for i in $(seq 1 120); do [ "$(hot)" -le "${cool}" ] && ! capped && break; sleep 5; done
temp=$(hot)
w=$(fbwidth) h=$(fbheight)
before=$(pactl list short sink-inputs 2>/dev/null | awk '{printf "%s ", $1}')
t0=$(date +%s%N)
/tmp/archr-overlay "${mode}" "${hwdec}" "${w}" "${h}" "${file}" >/tmp/archr-overlay.out 2>/tmp/archr-overlay.err &
pid=$!
playing_new() {
  pactl list sink-inputs 2>/dev/null | awk -v old=" ${before} " '
    /^Sink Input #/ { id = substr($3, 2) } /Corked: no/ && index(old, " " id " ") == 0 { f = 1 }
    END { exit !f }'
}
start=timeout
while [ $(( ($(date +%s%N) - t0) / 1000000 )) -lt 10000 ]; do
  if playing_new; then start=$(( ($(date +%s%N) - t0) / 1000000 )); break; fi
  sleep 0.02
done
ticks() { awk '{print $14+$15}' /proc/${pid}/stat 2>/dev/null; }
a=$(ticks); sleep 30; b=$(ticks)
[ -n "${a}" ] && [ -n "${b}" ] || fail "player-exited:$(head -c 80 /tmp/archr-overlay.err | tr '\n ' '__')"
rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/${pid}/status)
cpu="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)@$(( $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq) / 1000 ))MHz"
wait ${pid}
o=$(cat /tmp/archr-overlay.out)
v() { printf '%s\n' "${o}" | tr ' ' '\n' | sed -n "s/^$1=//p"; }
echo "start_ms=${start} cpu_pct=$(( (b - a) * 100 / 3000 )) rss_mb=${rss} drops=$(v drops) hwdec=$(v hwdec) vo=gpu ctx=$(v ctx) cpu=${cpu} sends=$(v sends) tpos=$(v tpos10)/$(v tpos30) temp=${temp}"
EOF
)

set -- ${modes}
for run in $(seq 1 "${runs}"); do
  order=("$@")
  for _ in $(seq 2 "${run}"); do order=("${order[@]:1}" "${order[0]}"); done
  for m in "${order[@]}"; do
    for c in h264-480p.mp4 h264-720p.mp4 h265-720p.mkv; do
      echo "${host##*.} ${m} ${c%.*} $(xin "bash -s ${m} ${hwdec} ${c} ${cool}" <<<"${remote}" 2>>"${here}/out/run-${host##*.}.err" | tail -1) hwdec_req=${hwdec}"
    done
  done
done
