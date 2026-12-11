#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-or-later
#
# test_parity_plan3.sh: the parity rows plan 3 covers are closed honestly.
# Each row below is `done` with evidence naming a console (.10, .14, .16,
# .22) or `doing` with its reason in docs/arch-player/raw/ledger-plan3.md
# (a line with the id and "doing"); F157 and F158 are `replaced` (the
# system's languages); F142 is `replaced` (owner's decision 6). Besides
# those, only the rows plan 3 also touched (F015, F062, F078) may differ
# from BASE (the table when plan 3 was written).
set -euo pipefail
here=$(cd "$(dirname "$0")/../.." && pwd)
table=${here}/docs/arch-player/paridade.md
ledger=${here}/docs/arch-player/raw/ledger-plan3.md
base=${BASE:-6aa2d31e}
rows="$(seq -f 'F%03g' 1 9) F016 F017 F018 F024 F029 $(seq -f 'F%03g' 63 66)
$(seq -f 'F%03g' 80 106) F113 F114 F115 F116 F137 F153 F154 F156 F159 F161
F162 F166 S00 S01 S02 S03 S04 S05 S06 S10 S11 S12 S17 S22 F015 F062 F078"
replaced="F142 F157 F158"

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
[ "${bad}" = 0 ] && echo "parity plan 3: ok"
exit "${bad}"
