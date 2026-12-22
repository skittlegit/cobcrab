"""X4: the silent-fix benchmark's patches still fit the ports they patch."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest

from cobcrab import bench, gate, scaffold


@pytest.mark.parametrize("fix", bench.FIXES, ids=lambda f: f"{f.program}-{f.fix}")
def test_every_patch_applies_exactly_once(fix, tmp_path: Path):
    crate = tmp_path / "crate"
    shutil.copytree(scaffold.ROOT / "rust" / fix.program.lower(), crate)
    lib = crate / "src" / "lib.rs"
    before = lib.read_text()
    bench.apply(fix, lib)
    assert lib.read_text() != before


def test_a_patch_that_no_longer_fits_is_an_error(tmp_path: Path):
    lib = tmp_path / "lib.rs"
    lib.write_text("fn main() {}\n")
    with pytest.raises(ValueError, match="found 0x"):
        bench.apply(bench.FIXES[0], lib)


def test_a_blown_budget_alone_catches_nothing():
    checks = [gate.Check("held out", True, ""), gate.Check("budget", False, "")]
    verdict = gate.Verdict("X", Path("."), checks)
    assert not bench.Outcome(bench.FIXES[0], verdict).caught


def test_the_report_says_which_check_caught_each_fix():
    def verdict(failed: set[str]) -> gate.Verdict:
        names = ["builds", "goldens", "held out", "shadow", "coverage", "budget"]
        checks = [gate.Check(n, n not in failed, f"{n} detail") for n in names]
        return gate.Verdict("X", Path("."), checks)

    outcomes = [
        bench.Outcome(bench.FIXES[0], verdict({"held out"})),
        bench.Outcome(bench.FIXES[1], verdict(set())),
    ]
    text = bench.report(outcomes)
    assert "**1 of 2 silent fixes are caught.**" in text
    assert "| passes | **fails** | passes | not run | yes |" in text
    assert "| passes | passes | passes | not run | **no** |" in text
    assert "  - held out: held out detail" in text
