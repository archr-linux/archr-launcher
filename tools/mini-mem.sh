#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
#
# mini-mem.sh: the memory of a launcher binary (and the full launcher's
# frame times) over fixed scenes, on the console, for the Clássico's
# budget (spec 2026-12-28-launcher-minimal-design.md, § memory) and for
# before/after checks of the full launcher.
#
# Each label runs in a sandbox root of its own (ARCHR_LAUNCHER_ROOT): the
# system and the console's settings are read through links, but the
# launcher's store, cache, run dir and ROMs are the sandbox's, with a
# system of 2 000 games. The console's last-played state, its library and
# its session's files are never touched, and a game "opened" by mistake
# only leaves a request in the sandbox's run dir. Scripts press no A on a
# game or an app anyway.
#
# As root, with the launcher session stopped (run-mem.sh below does that):
#   mini-mem.sh setup LABEL                  build the sandbox root
#   mini-mem.sh run LABEL KIND BINARY OUT SCENE...
# KIND is full or mini (the scripts differ). Scenes:
#   rest      60 s after opening, one sample a second
#   idle      20 minutes, one sample every 30 s (a leak shows as a slope)
#   scroll    into the 2 000 games and down and up them, by script
#   settings  every Settings page, by script (in and out, nothing changed)
#   search    a game's menu, Search, a few letters
# MEM_GAMES (2000) is the size of the sandbox's system, at setup.
# MEM_ARGS goes before the binary's other arguments: "--headless 1024x768"
# measures the Clássico at another screen size (no Wayland buffers; they
# add 2 × width × height × 4 bytes).
# Each scene writes OUT/LABEL-SCENE.csv (one line a sample) and appends a
# line to OUT/summary.csv; the full launcher's frame-stat lines (2 s each,
# ARCHR_FRAME_STATS) go to OUT/LABEL-SCENE.frames.
set -u

STORE=/storage/classico/mem
GAMES=${MEM_GAMES:-2000}
SYSTEM=gb

die() { echo "mini-mem: $*" >&2; exit 1; }

root_of() { echo "$STORE/root-$1"; }

setup() {
    label=$1
    r=$(root_of "$label")
    [ -d "$r" ] && return 0
    mkdir -p "$r" || die "cannot make $r"
    for d in usr etc bin lib sbin var sys proc dev tmp; do
        [ -e "/$d" ] && ln -s "/$d" "$r/$d"
    done
    # /run: the system's, but the launcher's own dir is the sandbox's.
    mkdir -p "$r/run/archr-launcher"
    for e in /run/*; do
        [ "$e" = /run/archr-launcher ] || ln -s "$e" "$r/run/${e##*/}"
    done
    # /storage: links, but for the ROMs, the cache and the two configs.
    mkdir -p "$r/storage/.config" "$r/storage/.cache" "$r/storage/roms/$SYSTEM"
    for e in /storage/* /storage/.[!.]*; do
        case "${e##*/}" in
            roms | .config | .cache | classico) ;;
            *) [ -e "$e" ] && ln -s "$e" "$r/storage/${e##*/}" ;;
        esac
    done
    for e in /storage/.config/* /storage/.config/.[!.]*; do
        case "${e##*/}" in
            system | archr-launcher) ;;
            *) [ -e "$e" ] && ln -s "$e" "$r/storage/.config/${e##*/}" ;;
        esac
    done
    mkdir -p "$r/storage/.config/system/configs" "$r/storage/.config/archr-launcher"
    cp /storage/.config/system/configs/system.cfg "$r/storage/.config/system/configs/"
    # The notices already seen, so nothing covers the first screen; no
    # store.toml (no last-played place) and no apps list.
    for f in error-reports-notice settings-0.8.seen; do
        [ -e "/storage/.config/archr-launcher/$f" ] &&
            cp "/storage/.config/archr-launcher/$f" "$r/storage/.config/archr-launcher/"
    done
    # A launcher type chosen, so the Clássico's first boot question stays out.
    : >"$r/storage/.config/archr-launcher/launcher-ui.chosen"
    i=1
    while [ "$i" -le "$GAMES" ]; do
        printf 'ROM%04d' "$i" >"$r/storage/roms/$SYSTEM/$(printf 'Game %04d' "$i").$SYSTEM"
        i=$((i + 1))
    done
}

# The pages the GPU driver holds in all, sway's included (4 KiB each).
gpu_pages() {
    awk 'NR == 1 { print $2 }' /sys/kernel/debug/mali0/gpu_memory 2>/dev/null || echo 0
}

# One CSV line: seconds, then kB.
sample() {
    t=$1 pid=$2
    awk -v t="$t" -v gpu="$(( ($(gpu_pages) - GPU_BASE) * 4 ))" '
        /^VmRSS:/ { rss = $2 } /^VmHWM:/ { hwm = $2 } /^RssAnon:/ { anon = $2 }
        /^RssFile:/ { file = $2 } /^RssShmem:/ { shmem = $2 }
        END { if (rss != "") printf "%s,%s,%s,%s,%s,%s,%s\n", t, rss, hwm, anon, file, shmem, gpu }
    ' "/proc/$pid/status" 2>/dev/null
}

# The script of SCENE for KIND, or nothing for a scene without one. Each
# was checked step by step with SNAPSHOT on the console (2026-12-28).
repeat() { n=$1 i=0 out=; while [ "$i" -lt "$n" ]; do out="$out$2,"; i=$((i + 1)); done; printf '%s' "$out"; }
script_of() {
    kind=$1 scene=$2
    case "$kind:$scene" in
        # The full launcher opens on its home with the only system of 2 000
        # in focus: A opens its grid (4 a row). R and L go to the next
        # system and back.
        full:scroll) echo "WAIT,WAIT,A,WAIT,WAIT,$(repeat 100 DOWN)$(repeat 3 R,WAIT)$(repeat 3 L,WAIT)$(repeat 40 UP)WAIT" ;;
        # START opens the Start menu; DOWN is its first shortcut, Settings.
        # Each category: in (A), down and up, out (B), the next one.
        full:settings) echo "WAIT,WAIT,START,WAIT,DOWN,WAIT,A,WAIT,WAIT,$(repeat 12 A,WAIT,DOWN,DOWN,UP,UP,B,WAIT,DOWN)WAIT" ;;
        # The game's menu (Y): Play has the focus, two down is Search.
        full:search) echo "WAIT,WAIT,A,WAIT,WAIT,Y,WAIT,DOWN,DOWN,A,WAIT,A,RIGHT,A,RIGHT,A,DOWN,A,WAIT,WAIT" ;;
        # The Clássico opens on its list: 3 apps, then the 2 000 games.
        # L and R are a page.
        mini:scroll) echo "WAIT,DOWN,DOWN,DOWN,A,WAIT,WAIT,$(repeat 60 DOWN)$(repeat 6 R,WAIT)$(repeat 6 L,WAIT)$(repeat 30 UP)WAIT" ;;
        # Y is the menu, its first line Settings; 11 categories.
        mini:settings) echo "Y,WAIT,A,WAIT,WAIT,$(repeat 11 A,WAIT,DOWN,DOWN,UP,UP,B,WAIT,DOWN)WAIT" ;;
        # The game's menu (Y): Core has the focus, two down is Search.
        mini:search) echo "WAIT,DOWN,DOWN,DOWN,A,WAIT,WAIT,Y,WAIT,DOWN,DOWN,A,WAIT,A,RIGHT,A,RIGHT,A,DOWN,A,WAIT,WAIT" ;;
    esac
}

run_scene() {
    label=$1 kind=$2 bin=$3 out=$4 scene=$5
    r=$(root_of "$label")
    csv="$out/$label-$scene.csv"
    frames="$out/$label-$scene.frames"
    log="$out/$label-$scene.log"
    rm -f "$r/run/archr-launcher/next"
    GPU_BASE=$(gpu_pages)
    echo "t_s,rss_kb,hwm_kb,anon_kb,file_kb,shmem_kb,gpu_kb" >"$csv"
    script=$(script_of "$kind" "$scene")
    case "$scene" in
        rest) secs=60 every=1 ;;
        idle) secs=1200 every=30 ;;
        *) [ -n "$script" ] || return 0; secs=32 every=1 ;;
    esac
    began=$(date +%s)
    if [ -n "$script" ]; then
        # shellcheck disable=SC2086 # MEM_ARGS: words of their own
        ARCHR_LAUNCHER_ROOT=$r ARCHR_FRAME_STATS=1 "$bin" ${MEM_ARGS:-} --windowed --script "$script" >"$log" 2>&1 &
    else
        # shellcheck disable=SC2086
        ARCHR_LAUNCHER_ROOT=$r ARCHR_FRAME_STATS=1 "$bin" ${MEM_ARGS:-} >"$log" 2>&1 &
    fi
    pid=$!
    t=0
    while [ "$t" -lt "$secs" ] && kill -0 "$pid" 2>/dev/null; do
        sleep "$every"
        t=$(( $(date +%s) - began ))
        sample "$t" "$pid" >>"$csv"
    done
    # The last word of a rest or idle run: mappings and fds (no Mali in the
    # Clássico).
    if kill -0 "$pid" 2>/dev/null; then
        {
            echo "# $label $scene $(date '+%F %T')"
            cat "/proc/$pid/smaps_rollup"
            echo "mali fds: $(ls -l "/proc/$pid/fd" 2>/dev/null | grep -c mali)"
            echo "threads: $(ls "/proc/$pid/task" | wc -l)"
        } >"$out/$label-$scene.rollup" 2>/dev/null
        kill "$pid" 2>/dev/null
        sleep 1
        kill -9 "$pid" 2>/dev/null
    fi
    wait "$pid" 2>/dev/null
    grep -a 'frame stats:' "$log" >"$frames" 2>/dev/null
    # summary: the end, the peak, the slope (kB/min, least squares) and the
    # frames (mean of the 2 s means weighted by n, worst p95, worst max).
    awk -F, -v label="$label" -v scene="$scene" -v frames="$frames" '
        NR > 1 { n++; x = $1 / 60; y = $2; sx += x; sy += y; sxy += x * y; sxx += x * x
                 end = $2; if ($2 > peak) peak = $2; hwm = $3; anon = $4; file = $5; gpu = $7
                 if ($7 > gpumax) gpumax = $7 }
        END {
            slope = (n > 1 && n * sxx - sx * sx) ? (n * sxy - sx * sy) / (n * sxx - sx * sx) : 0
            fn = 0; fsum = 0; p95 = 0; fmax = 0
            while ((getline line < frames) > 0) {
                if (match(line, /work n=[0-9]+ mean=[0-9.]+ p50=[0-9.]+ p95=[0-9.]+ max=[0-9.]+/)) {
                    split(substr(line, RSTART, RLENGTH), f, /[ =]/)
                    fn += f[3]; fsum += f[3] * f[5]
                    if (f[9] > p95) p95 = f[9]; if (f[11] > fmax) fmax = f[11]
                }
            }
            printf "%s,%s,%d,%s,%s,%s,%s,%s,%s,%s,%.1f,%d,%s,%s,%s\n", label, scene, n, end, peak, hwm,
                anon, file, gpu, gpumax, slope, fn, (fn ? sprintf("%.2f", fsum / fn) : ""),
                (fn ? p95 : ""), (fn ? fmax : "")
        }' "$csv" >>"$out/summary.csv"
}

case "${1:-}" in
    setup) [ $# -eq 2 ] || die "setup LABEL"; setup "$2" ;;
    script) [ $# -eq 3 ] || die "script KIND SCENE"; script_of "$2" "$3" ;;
    run)
        [ $# -ge 6 ] || die "run LABEL KIND BINARY OUT SCENE..."
        label=$2 kind=$3 bin=$4 out=$5
        shift 5
        mkdir -p "$out"
        [ -f "$out/summary.csv" ] || echo "label,scene,samples,rss_end_kb,rss_peak_kb,hwm_kb,anon_end_kb,file_end_kb,gpu_end_kb,gpu_peak_kb,slope_kb_per_min,frames,frame_mean_ms,frame_p95_ms,frame_max_ms" >"$out/summary.csv"
        setup "$label"
        for scene; do run_scene "$label" "$kind" "$bin" "$out" "$scene"; done
        ;;
    *) sed -n '3,30s/^# \{0,1\}//p' "$0" >&2; exit 2 ;;
esac
