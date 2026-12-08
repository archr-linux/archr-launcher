#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check the Arch Player parity table (docs/arch-player/paridade.md).

Every feature F001-F167 and screen S00-S24 has one row with a known status;
"done" and "replaced" need evidence. Exit 0 when valid, 1 listing problems.
"""
import pathlib
import re
import sys

STATUSES = {"todo", "doing", "done", "replaced"}
NEEDS_EVIDENCE = {"done", "replaced"}
IDS = [f"F{n:03d}" for n in range(1, 168)] + [f"S{n:02d}" for n in range(0, 25)]
ROW = re.compile(r"^\|\s*([FS]\d{2,3})\s*\|(.*)\|\s*$")


def check(path):
    rows, errors = {}, []
    for line in pathlib.Path(path).read_text(encoding="utf-8").splitlines():
        m = ROW.match(line)
        if not m:
            continue
        cells = [c.strip() for c in m.group(2).split("|")]
        if len(cells) != 4:
            errors.append(f"{m.group(1)}: expected 5 columns")
            continue
        if m.group(1) in rows:
            errors.append(f"{m.group(1)}: duplicated")
        rows[m.group(1)] = cells
    for i in IDS:
        if i not in rows:
            errors.append(f"{i}: missing")
            continue
        _, _, status, evidence = rows[i]
        if status not in STATUSES:
            errors.append(f"{i}: unknown status {status!r}")
        elif status in NEEDS_EVIDENCE and not evidence:
            errors.append(f"{i}: {status} without evidence")
    return errors


if __name__ == "__main__":
    problems = check(sys.argv[1])
    print("\n".join(problems))
    sys.exit(1 if problems else 0)
