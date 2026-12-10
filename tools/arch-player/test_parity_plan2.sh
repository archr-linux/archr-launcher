#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# test_parity_plan2.sh: the parity rows plan 2 covers are closed honestly.
# Each row below is `done` with evidence naming a console (.10, .14, .16,
# .22) or `doing` with its reason in docs/arch-player/raw/ledger-plan2.md
# (a line with the id and "doing"); no other row differs from BASE (the
# table before Task 18; rows of other plans are not this plan's to change).
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
table=${here}/docs/arch-player/paridade.md
ledger=${here}/docs/arch-player/raw/ledger-plan2.md
base=${BASE:-2323ee2c}
rows="F011 F012 F013 F014 F028 F031 $(seq -f 'F%03g' 32 50) $(seq -f 'F%03g' 52 62)
$(seq -f 'F%03g' 67 80) F136 F139 F146 F148 S07 S08 S09 S21 S24"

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
      grep -E "\b${id}\b" "${ledger}" | grep -qi doing || { echo "${id}: doing without a reason in the ledger"; bad=1; } ;;
    *) echo "${id}: still ${status}"; bad=1 ;;
  esac
done
# Rows outside the plan stay as BASE had them.
old=$(git -C "${here}" show "${base}:docs/arch-player/paridade.md")
while IFS= read -r line; do
  id=$(cell 2 <<<"${line}")
  grep -qw "${id}" <<<"${rows}" && continue
  [ "$(row "${id}" "${table}")" = "${line}" ] || { echo "${id}: changed, but another plan covers it"; bad=1; }
done < <(grep -E '^\| [FS][0-9]+ \|' <<<"${old}")
[ "${bad}" = 0 ] && echo "parity plan 2: ok"
exit "${bad}"
