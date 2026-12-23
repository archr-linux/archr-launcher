#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# test_start_script.sh: start_archplayer.sh and start_archfiles.sh
# (package arch-player of the distribution's packages tree) carry out
# Arquivos' run request (Task 12, F133, S16k; Task 21) with a fake
# archr-player and a fake runtime folder. START_SCRIPT points at another
# copy of the player's script; start_archfiles.sh and run-request.sh are
# taken from its folder unless START_FILES_SCRIPT / RUN_REQUEST_LIB say.
set -uo pipefail
script=${START_SCRIPT:-/media/disco-local/.archr-rel331/3326/builder/projects/ArchR/packages/multimedia/arch-player/scripts/start_archplayer.sh}
files_script=${START_FILES_SCRIPT:-${script%/*}/start_archfiles.sh}
lib=${RUN_REQUEST_LIB:-${script%/*}/run-request.sh}
for f in "${script}" "${files_script}" "${lib}"; do
  [ -f "${f}" ] || { echo "no script at ${f}"; exit 1; }
  bash -n "${f}" || { echo "bash -n ${f} failed"; exit 1; }
done

work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/run" "${work}/files"
# The fake system: set_kill (logged), systemctl (is-active answers
# $FAKE_ACTIVE, every call logged), and an archr-player that writes
# $FAKE_REQUEST as the request when set (else each test writes it
# beforehand) and exits with the code in $FAKE_CODE.
printf 'set_kill() { echo "$@" >>"%s/set-kill"; }\n' "${work}" >"${work}/profile"
printf '#!/bin/sh\necho "$@" >>"%s/systemctl-log"\n[ "$1" = is-active ] && exit "${FAKE_ACTIVE:-0}"\nexit 0\n' "${work}" >"${work}/bin/systemctl"
cat >"${work}/bin/archr-player" <<EOF
#!/bin/sh
echo "\$@" >>"${work}/player-args"
if [ -n "\${FAKE_REQUEST:-}" ]; then
  printf '%s\\n' "\${FAKE_REQUEST}" >"${work}/run/archer-player-run.json"
  chmod 600 "${work}/run/archer-player-run.json"
fi
exit "\${FAKE_CODE:-0}"
EOF
chmod +x "${work}/bin/systemctl" "${work}/bin/archr-player"

fails=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1: $2"; fails=$((fails + 1)); }

reset() { rm -rf "${work}/run/"* "${work}/files/"* "${work}/player-args" "${work}/out"* "${work}/systemctl-log" "${work}/set-kill"; }

# json_line PATH MINI: the request line as the app writes it (" and \
# escaped); json writes it where the app does.
json_line() {
  local p=$1 bs='\' q='"'
  p=${p//"${bs}"/"${bs}${bs}"}
  p=${p//"${q}"/"${bs}${q}"}
  printf '{"path":"%s","mini":%s}' "${p}" "$2"
}
json() {
  printf '%s\n' "$(json_line "$1" "$2")" >"${work}/run/archer-player-run.json"
  chmod 600 "${work}/run/archer-player-run.json"
}

# run_script SCRIPT CODE [ARGS...]: runs a start script as the launcher
# does, the fake player exiting with CODE; sets RC.
run_script() {
  local s=$1 code=$2
  shift 2
  FAKE_CODE=${code} ARCHR_PROFILE="${work}/profile" ARCHR_PLAYER_BIN="${work}/bin/archr-player" \
    ARCHR_RUN_REQUEST_LIB="${lib}" XDG_RUNTIME_DIR="${work}/run" PATH="${work}/bin:${PATH}" \
    bash "${s}" "$@" >"${work}/out.log" 2>&1
  RC=$?
}

# start [CODE]: the player's script (start_archplayer.sh).
start() { run_script "${script}" "${1:-43}"; }

# start_files CODE [DIR]: start_archfiles.sh.
start_files() { run_script "${files_script}" "$@"; }

flag="${work}/run/archer-player-mini-off"
req="${work}/run/archer-player-run.json"

# runs_target_in_its_folder
reset
t="${work}/files/it.sh"
printf 'pwd -P >"%s/out"\necho "$0" >>"%s/out"\n' "${work}" "${work}" >"${t}"
json "${t}" true
start
[ "${RC}" = 0 ] || bad runs_target_in_its_folder "exit ${RC}"
if [ "$(sed -n 1p "${work}/out" 2>/dev/null)" = "$(cd "${work}/files" && pwd -P)" ] \
  && [ "$(sed -n 2p "${work}/out")" = "${t}" ]; then
  ok runs_target_in_its_folder
else
  bad runs_target_in_its_folder "got: $(cat "${work}/out" 2>/dev/null)"
fi
{ [ ! -e "${req}" ] && [ ! -e "${flag}" ]; } || bad runs_target_in_its_folder "request or flag left"

# a binary (executable, not .sh) runs as itself, with the Mini-Player on
reset
t="${work}/files/prog"
printf '#!/bin/sh\necho ran >"%s/out"\n' "${work}" >"${t}"
chmod +x "${t}"
json "${t}" true
start
if [ "${RC}" = 0 ] && [ "$(cat "${work}/out" 2>/dev/null)" = ran ]; then ok runs_an_executable; else bad runs_an_executable "rc ${RC}"; fi

# mini_off_flag_present_during_run_and_removed_after
reset
t="${work}/files/mini.sh"
printf 'if [ -f "%s" ]; then echo present >"%s/out"; else echo absent >"%s/out"; fi\n' "${flag}" "${work}" "${work}" >"${t}"
json "${t}" false
start
if [ "$(cat "${work}/out")" = present ] && [ ! -e "${flag}" ] && [ ! -e "${req}" ]; then
  ok mini_off_flag_present_during_run_and_removed_after
else
  bad mini_off_flag_present_during_run_and_removed_after "out=$(cat "${work}/out") flag=$([ -e "${flag}" ] && echo left)"
fi
# with the Mini-Player on the flag is never there
reset
printf 'if [ -f "%s" ]; then echo present >"%s/out"; else echo absent >"%s/out"; fi\n' "${flag}" "${work}" "${work}" >"${t}"
json "${t}" true
start
if [ "$(cat "${work}/out")" = absent ]; then ok mini_on_has_no_flag; else bad mini_on_has_no_flag "flag was there"; fi

# the flag goes away when the program fails or is killed
for how in 'exit 7' 'kill -9 $$' 'kill -TERM $PPID; sleep 1'; do
  reset
  t="${work}/files/crash.sh"
  printf '%s\n' "${how}" >"${t}"
  json "${t}" false
  start
  if [ ! -e "${flag}" ]; then ok "flag_removed_after: ${how}"; else bad "flag_removed_after: ${how}" "flag left"; fi
done

# a stale flag (an earlier run killed with SIGKILL) is cleared at start
reset
: >"${flag}"
start 0
if [ ! -e "${flag}" ]; then ok stale_flag_cleared; else bad stale_flag_cleared "flag left"; fi

# odd names: the path is one argument, never a shell string
reset
for name in 'with space.sh' "it's.sh" 'say "hi".sh' 'semi;colon.sh' 'dollar$(touch pwned).sh' 'back\slash.sh' 'tick`touch pwned2`.sh' 'ação ✓.sh' '-dash.sh' 'a&b|c.sh'; do
  rm -f "${work}/out" "${work}/files/"*
  t="${work}/files/${name}"
  printf 'echo ran >"%s/out"\n' "${work}" >"${t}"
  json "${t}" false
  start
  if [ "$(cat "${work}/out" 2>/dev/null)" = ran ] && [ ! -e "${work}/files/pwned" ] && [ ! -e "${work}/files/pwned2" ] && [ ! -e "${flag}" ]; then
    ok "odd_name: ${name}"
  else
    bad "odd_name: ${name}" "out=$(cat "${work}/out" 2>/dev/null)"
  fi
done
# a folder with spaces and quotes in the middle of the path
reset
dir="${work}/files/my \"dir\"; \$HOME"
mkdir -p "${dir}"
t="${dir}/x.sh"
printf 'pwd -P >"%s/out"\n' "${work}" >"${t}"
json "${t}" true
start
if [ "$(cat "${work}/out" 2>/dev/null)" = "$(cd "${dir}" && pwd -P)" ]; then ok odd_folder; else bad odd_folder "got: $(cat "${work}/out" 2>/dev/null)"; fi

# missing_or_odd_target_refused: nothing runs, the script still exits 0 and
# the request is gone
refuse() {
  # $1 label; the request is already written
  start
  if [ "${RC}" = 0 ] && [ ! -e "${work}/out" ] && [ ! -e "${req}" ] && [ ! -e "${flag}" ]; then
    ok "refused: $1"
  else
    bad "refused: $1" "rc=${RC} out=$(cat "${work}/out" 2>/dev/null)"
  fi
}
ran_sh() { printf 'echo ran >"%s/out"\n' "${work}" >"$1"; }
reset
json "${work}/files/not-there.sh" true; refuse missing
reset
mkdir "${work}/files/dir.sh"; json "${work}/files/dir.sh" true; refuse directory
reset
ln -s /etc "${work}/files/etc.sh"; json "${work}/files/etc.sh" false; refuse symlink_to_etc
reset
ran_sh "${work}/files/real.sh"
ln -s "${work}/files/real.sh" "${work}/files/link.sh"; json "${work}/files/link.sh" false; refuse symlink_to_script
reset
ran_sh "${work}/files/plain.txt"
json "${work}/files/plain.txt" true; refuse not_a_script_not_executable
reset
ran_sh "${work}/files/real.sh"
json "files/real.sh" true; refuse relative_path
reset
printf 'garbage\n' >"${req}"; refuse garbage_request
reset
ran_sh "${work}/files/real.sh"
printf '{ "path": "%s/files/real.sh", "mini": true }\n' "${work}" >"${req}"; refuse other_json_shape
reset
ran_sh "${work}/files/real.sh"
printf '{"path":"%s/files/real.sh","mini":"yes"}\n' "${work}" >"${req}"; refuse bad_mini_value
reset
ran_sh "${work}/files/real.sh"
ln -s "${work}/files/real.sh" "${work}/run/target"
ln -s "${work}/run/target" "${req}"; refuse request_is_a_symlink

# only code 43 reads the request; any other code behaves as before
reset
ran_sh "${work}/files/no.sh"
json "${work}/files/no.sh" true
start 0
if [ "${RC}" = 0 ] && [ ! -e "${work}/out" ]; then ok other_code_runs_nothing; else bad other_code_runs_nothing "ran"; fi
reset
start 5
if [ "${RC}" = 5 ]; then ok other_code_is_passed_on; else bad other_code_is_passed_on "rc ${RC}"; fi
reset
start 143
if [ "${RC}" = 0 ]; then ok signal_code_is_zero; else bad signal_code_is_zero "rc ${RC}"; fi

# ---- start_archfiles.sh (Task 21) ----

# archfiles_runs_request_once: the player writes the request and exits 43;
# the script runs it once and exits 0
reset
t="${work}/files/once.sh"
printf 'echo ran >>"%s/out"\n' "${work}" >"${t}"
FAKE_REQUEST=$(json_line "${t}" true) start_files 43
if [ "${RC}" = 0 ] && [ "$(cat "${work}/out" 2>/dev/null)" = ran ] && [ ! -e "${req}" ]; then
  ok archfiles_runs_request_once
else
  bad archfiles_runs_request_once "rc=${RC} out=$(cat "${work}/out" 2>/dev/null) req=$([ -e "${req}" ] && echo left)"
fi
if [ "$(cat "${work}/player-args" 2>/dev/null)" = --arquivos ]; then ok archfiles_args; else bad archfiles_args "got: $(cat "${work}/player-args" 2>/dev/null)"; fi
if [ "$(cat "${work}/set-kill" 2>/dev/null)" = "set archr-player" ]; then ok archfiles_set_kill; else bad archfiles_set_kill "got: $(cat "${work}/set-kill" 2>/dev/null)"; fi

# with the Mini-Player off, the flag is there during the run and gone after
reset
t="${work}/files/mini.sh"
printf 'if [ -f "%s" ]; then echo present >"%s/out"; else echo absent >"%s/out"; fi\n' "${flag}" "${work}" "${work}" >"${t}"
FAKE_REQUEST=$(json_line "${t}" false) start_files 43
if [ "$(cat "${work}/out" 2>/dev/null)" = present ] && [ ! -e "${flag}" ]; then ok archfiles_mini_off; else bad archfiles_mini_off "out=$(cat "${work}/out" 2>/dev/null)"; fi

# a refused request (a link) runs nothing and still exits 0
reset
ran_sh "${work}/files/real.sh"
ln -s "${work}/files/real.sh" "${work}/files/link.sh"
FAKE_REQUEST=$(json_line "${work}/files/link.sh" true) start_files 43
if [ "${RC}" = 0 ] && [ ! -e "${work}/out" ] && [ ! -e "${req}" ]; then ok archfiles_refuses_link; else bad archfiles_refuses_link "rc=${RC}"; fi

# DIR: an existing folder goes as --dir; a missing one is left out
reset
mkdir -p "${work}/files/my dir"
start_files 0 "${work}/files/my dir"
if [ "${RC}" = 0 ] && [ "$(cat "${work}/player-args" 2>/dev/null)" = "--arquivos --dir ${work}/files/my dir" ]; then ok archfiles_dir; else bad archfiles_dir "got: $(cat "${work}/player-args" 2>/dev/null)"; fi
reset
start_files 0 "${work}/files/not-there"
if [ "$(cat "${work}/player-args" 2>/dev/null)" = --arquivos ]; then ok archfiles_missing_dir; else bad archfiles_missing_dir "got: $(cat "${work}/player-args" 2>/dev/null)"; fi

# only 43 reads the request; signal codes become 0, others are passed on
reset
ran_sh "${work}/files/no.sh"
json "${work}/files/no.sh" true
start_files 0
if [ "${RC}" = 0 ] && [ ! -e "${work}/out" ]; then ok archfiles_other_code_runs_nothing; else bad archfiles_other_code_runs_nothing "ran"; fi
for code in 129 130 143; do
  reset
  start_files "${code}"
  if [ "${RC}" = 0 ]; then ok "archfiles_signal_${code}_is_zero"; else bad "archfiles_signal_${code}_is_zero" "rc ${RC}"; fi
done
reset
start_files 5
if [ "${RC}" = 5 ]; then ok archfiles_other_code_is_passed_on; else bad archfiles_other_code_is_passed_on "rc ${RC}"; fi

# the daemon is started only when it is not active
reset
FAKE_ACTIVE=3 start_files 0
if grep -qx 'start archr-playerd' "${work}/systemctl-log" 2>/dev/null; then ok archfiles_starts_daemon; else bad archfiles_starts_daemon "log: $(cat "${work}/systemctl-log" 2>/dev/null)"; fi
reset
FAKE_ACTIVE=0 start_files 0
if ! grep -q '^start' "${work}/systemctl-log" 2>/dev/null; then ok archfiles_daemon_running; else bad archfiles_daemon_running "started again"; fi

# a stale flag is cleared at start
reset
: >"${flag}"
start_files 0
if [ ! -e "${flag}" ]; then ok archfiles_stale_flag_cleared; else bad archfiles_stale_flag_cleared "flag left"; fi

if [ "${fails}" = 0 ]; then echo "all ok"; exit 0; fi
echo "${fails} failed"
exit 1
