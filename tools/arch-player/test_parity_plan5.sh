#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# test_parity_plan5.sh: the parity rows plan 5 covers are closed honestly.
# Each row below is `done` with evidence naming a console (.10, .14, .16,
# .22) or `doing` with its reason in docs/arch-player/raw/ledger-plan5.md
# (a line with the id and "doing"); F130 and F131 are `replaced` (PDF
# reader and text editor removed by the owner, 2026-12-16). Besides those,
# no other row may differ from BASE (the table when plan 5 started).
#
# STRICT=1 also fails every row still `doing` that waits for a console
# (the list the controller closes after the console steps of Task 18),
# except the Casa Smart rows, which stay `doing` until users' feedback
# after the release (the owner has no Smart Life account).
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
table=${here}/docs/arch-player/paridade.md
ledger=${here}/docs/arch-player/raw/ledger-plan5.md
base=${BASE:-c6e7018c}
rows="$(seq -f 'F%03g' 19 23) F025 F026 F027 $(seq -f 'F%03g' 107 129) F132 F133 F134
F138 F143 F144 F145 S13 S14 S15 S16 S18 S19 S20"
replaced="F130 F131"
# Rows that stay `doing` after the consoles: Casa Smart, validated by users.
users_only="F025 F117 F118 F119 F120 F121 F122 S18"

row() { grep -E "^\| $1 \|" "$2"; }
cell() { awk -F'|' -v n="$1" '{gsub(/^ +| +$/, "", $n); print $n}'; }
bad=0
for id in ${rows}; do
  line=$(row "${id}" "${table}") || { echo "${id}: missing"; bad=1; continue; }
  status=$(cell 5 <<<"${line}")
  evidence=$(cell 6 <<<"${line}")
  case "${status}" in
    done)
      grep -Eq '\.(10|14|16|22)\b' <<<"${evidence}" || { echo "${id}: done without a console in the evidence"; bad=1; } ;;
    doing)
      grep -E "\b${id}\b" "${ledger}" | grep -qi doing || { echo "${id}: doing without a reason in the ledger"; bad=1; }
      if [ "${STRICT:-0}" = 1 ] && ! grep -qw "${id}" <<<"${users_only}"; then
        echo "${id}: doing, waits for console evidence"; bad=1
      fi ;;
    *) echo "${id}: still ${status}"; bad=1 ;;
  esac
done
for id in ${replaced}; do
  line=$(row "${id}" "${table}") || { echo "${id}: missing"; bad=1; continue; }
  [ "$(cell 5 <<<"${line}")" = replaced ] || { echo "${id}: not replaced"; bad=1; }
  [ -n "$(cell 6 <<<"${line}")" ] || { echo "${id}: replaced without its reason"; bad=1; }
done
# Rows outside the plan stay as BASE had them.
old=$(git -C "${here}" show "${base}:docs/arch-player/paridade.md")
while IFS= read -r line; do
  id=$(cell 2 <<<"${line}")
  grep -qw "${id}" <<<"${rows} ${replaced}" && continue
  [ "$(row "${id}" "${table}")" = "${line}" ] || { echo "${id}: changed, but another plan covers it"; bad=1; }
done < <(grep -E '^\| [FS][0-9]+ \|' <<<"${old}")
[ "${bad}" = 0 ] && echo "parity plan 5: ok"
exit "${bad}"
