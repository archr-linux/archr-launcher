# SPDX-License-Identifier: GPL-2.0-or-later
"""Tests for check_parity.py (Arch Player parity checklist)."""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import check_parity  # noqa: E402


def table(rows):
    head = "| ID | Feature | Screen | Status | Evidence |\n|---|---|---|---|---|\n"
    return head + "".join(f"| {i} | f | s | {st} | {ev} |\n" for i, st, ev in rows)


def full(overrides=None):
    rows = {f"F{n:03d}": ("todo", "") for n in range(1, 168)}
    rows.update({f"S{n:02d}": ("todo", "") for n in range(0, 25)})
    rows.update(overrides or {})
    return table([(k, st, ev) for k, (st, ev) in rows.items()])


def run(tmp_path, text):
    p = tmp_path / "paridade.md"
    p.write_text(text)
    return check_parity.check(p)


def test_accepts_valid_table(tmp_path):
    assert run(tmp_path, full({"F001": ("done", "seen on .14"), "F002": ("replaced", "spec: themes")})) == []


def test_rejects_missing_id(tmp_path):
    text = full().replace("| F042 | f | s | todo |  |\n", "")
    assert any("F042" in e for e in run(tmp_path, text))


def test_rejects_unknown_status(tmp_path):
    assert any("F003" in e for e in run(tmp_path, full({"F003": ("almost", "")})))


def test_rejects_done_without_evidence(tmp_path):
    assert any("F004" in e for e in run(tmp_path, full({"F004": ("done", "")})))


def test_rejects_replaced_without_evidence(tmp_path):
    assert any("F005" in e for e in run(tmp_path, full({"F005": ("replaced", " ")})))
