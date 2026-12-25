"""H8: the estate's report says what was checked, decided and not checked."""

from __future__ import annotations

from pathlib import Path

from cobcrab import gate, guide, report
from cobcrab.gate import Check
from cobcrab.guide import State


def _verdict(*checks: Check) -> gate.Verdict:
    return gate.Verdict("X", Path("."), list(checks))


SAME = Check("held out", True, "equal on 40 new scenarios")
INPUTS = Check("rule inputs", True, "equal on 1404 inputs of rule interest-base")
COVER = Check("coverage", True, "23/23 paragraphs, 238/294 statements")


def _rule(breaks: int, **more) -> Check:
    said = f"interest-base: {breaks} of 1404 runs break every reading (para 23(6))"
    return Check("rule", None if breaks else True, said, bool(breaks), **more)


STATES = [
    State("OLD", "cut", "nothing runs it"),
    State("DB", "blocked", "sql: DB2 | IMS"),
    State("NEW", "scaffold", "it has no crate yet"),
    State("PLAIN", "ready", "", verdict=_verdict(SAME, COVER)),
    State(
        "FIXED",
        "ready",
        "",
        decision="fix, approved by A. Person, 2026-12-22",
        verdict=_verdict(SAME, INPUTS, _rule(577), COVER),
        changed=_verdict(INPUTS, _rule(0)),
    ),
    State("ASK", "decide", "", verdict=_verdict(SAME, INPUTS, _rule(577))),
    State(
        "WRONG", "fix", "", verdict=_verdict(Check("held out", False, "1 of 40 differ"))
    ),
]
KNOWN = report.Rules(
    ["RBI rules"], ["interest-base", "late-charge"], ["late-charge"], 755, 30
)


def _row(text: str, program: str) -> list[str]:
    line = next(r for r in text.splitlines() if r.startswith(f"| {program} |"))
    return [c.strip() for c in line.strip("|").split("|")]


def test_each_program_has_its_state_rule_finding_and_decision():
    text = report.markdown(STATES, "Small", KNOWN, {"NEW": "9/16 paragraphs"})
    assert _row(text, "PLAIN")[2:] == ["yes, on 40 runs", "none", "", ""]
    fixed = _row(text, "FIXED")
    assert fixed[2] == "yes, on 1,444 runs" and fixed[3] == "interest-base"
    assert fixed[4] == "broken on 577 of 1,404 inputs; with the fix, on 0 of 1,404"
    assert "A. Person" in fixed[5]
    assert _row(text, "ASK")[1] == "decide" and _row(text, "ASK")[5] == ""
    assert _row(text, "WRONG")[2] == "**no**: held out"
    assert _row(text, "DB")[2] == "sql: DB2 / IMS"
    assert _row(text, "NEW")[2] == "goldens reach 9/16 paragraphs"


def test_each_program_is_checked_in_its_own_process(tmp_path):
    """X11: in threads the report ran out of memory on 44 programs."""

    root = tmp_path / "estate"
    root.mkdir()
    g = guide.Guide(root, "small", tmp_path / "ports", tmp_path / "work")
    g.__dict__["_routes"] = {"OLD": ("cut", "x"), "DB": ("blocked", "sql: IMS")}
    text = report.build(g, "Small", jobs=2)
    assert _row(text, "OLD")[1] == "cut"
    assert _row(text, "DB")[1:] == ["blocked", "sql: IMS"]


def test_it_says_what_was_not_checked():
    text = report.markdown(STATES, "Small", KNOWN)
    missing = text.split("## What was not checked")[1].split("\n## ")[0]
    assert "Ported programs with no rule:** PLAIN, WRONG" in missing
    assert "1 of 2 in RBI rules: late-charge" in missing
    assert "725 of 755" in missing
    assert "no person has approved:** 1 of 2" in missing
    assert "PLAIN 56 of 294" in missing and "z/OS" in missing
    none = report.markdown(STATES, "Small", report.Rules(missing="no engine"))
    assert "No rule was checked:** no engine" in none


def test_it_says_which_ports_no_second_reader_tested():
    none = Check("second reader", None, "no second reader has written sessions")
    read = Check("second reader", True, "equal on 60 sessions written from the COBOL")
    states = [
        State("ALONE", "ready", "", verdict=_verdict(SAME, none, COVER)),
        State("READ", "ready", "", verdict=_verdict(SAME, read, COVER)),
    ]
    text = report.markdown(states, "Small", KNOWN)
    assert "**Online ports with no second reader:** ALONE." in text
    assert _row(text, "READ")[2] == "yes, on 100 runs"
    assert "second reader" not in report.markdown(STATES, "Small", KNOWN)


def test_no_report_calls_a_program_compliant():
    committed = Path(__file__).parents[1] / "docs" / "gate" / "carddemo.md"
    for text in (
        report.markdown(STATES, "Small", KNOWN),
        committed.read_text(encoding="utf-8"),
    ):
        assert "complian" not in text.lower()
