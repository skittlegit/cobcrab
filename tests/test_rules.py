"""H1: COBOL Archaeologist's rules run on the ports."""

from __future__ import annotations

import importlib.util
import shutil

import pytest

from cobcrab import cobc, oracle, rules, scaffold
from cobcrab.oracle import Golden, Outcome


def _have_engine() -> bool:
    try:
        rules.engine_root()
    except rules.EngineMissing:
        return False
    return True


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


HAVE_ENGINE = _have_engine()
HAVE_CORPUS = (
    HAVE_ENGINE
    and (scaffold.CARDDEMO / "cbl" / "CBACT04C.cbl").is_file()
    and (rules.engine_root() / "data" / "corpora" / "carddemo").is_dir()
)
needs_engine = pytest.mark.skipif(
    not HAVE_ENGINE, reason="the rule engine is not installed (../cobol)"
)
needs_cobc = pytest.mark.skipif(
    not (HAVE_CORPUS and _have_cobc()),
    reason="needs the rule engine, the CardDemo corpus in both checkouts, and cobc",
)
needs_everything = pytest.mark.skipif(
    not (HAVE_CORPUS and _have_cobc() and shutil.which("cargo")),
    reason="needs the rule engine, the CardDemo corpus, cobc and cargo",
)


@pytest.mark.skipif(
    importlib.util.find_spec("cobol_archaeologist") is not None,
    reason="the rule engine is installed",
)
def test_without_the_engine_the_error_says_how_to_get_it():
    with pytest.raises(rules.EngineMissing, match="pip install -e"):
        rules.engine_root()


@needs_engine
def test_signed_fields_convert_both_ways():
    from cobol_archaeologist.layout import fields

    source = (
        "       DATA DIVISION.\n"
        "       WORKING-STORAGE SECTION.\n"
        "       01  R.\n"
        "           05 NAME-X    PIC X(02).\n"
        "           05 AMOUNT    PIC S9(03)V99.\n"
        "           05 COUNT-N   PIC 9(02).\n"
        "           05 PAIR OCCURS 2.\n"
        "              10 P       PIC S9(02).\n"
        "           05 PACKED-N  PIC S9(03) COMP-3.\n"
        "       PROCEDURE DIVISION.\n"
    )
    layout = fields(source)["R"]
    #        NAME  AMOUNT   COUNT  P(1)  P(2)  COMP-3
    native = b"A10012s07150p\x12\x3d"
    ibm = b"A10012L071E0}\x12\x3d"
    assert rules.to_ibm_signs(native, layout) == ibm
    assert rules.to_native_signs(ibm, layout) == native
    # Bytes that are no sign of the other convention stay as they are.
    blank = b" " * layout.storage
    assert rules.to_ibm_signs(blank, layout) == blank
    assert rules.to_native_signs(blank, layout) == blank


@needs_engine
def test_every_sign_byte_converts_as_the_engine_reads_it():
    from cobol_archaeologist import files
    from cobol_archaeologist.layout import fields

    source = (
        "       DATA DIVISION.\n       01  R.\n"
        "           05 A PIC S9(02).\n       PROCEDURE DIVISION.\n"
    )
    layout = fields(source)["R"]
    for last in b"{ABCDEFGHI}JKLMNOPQR":
        record = b"4" + bytes([last])
        native = files.native_signs(record, layout)
        assert rules.to_native_signs(record, layout) == native
        assert rules.to_ibm_signs(native, layout) == record


@needs_engine
def test_programs_without_a_binding_to_files_are_not_bound():
    assert rules.bound("CBACT01C") is None  # no binding
    assert rules.bound("CLOSPEN1") is None  # bound through ACCEPT and DISPLAY


@needs_cobc
def test_scenarios_are_runs_of_the_program():
    b = rules.bound("CBTRN02C")
    assert (b.program, b.rule) == ("CBTRN02C", "over-limit-consent")
    assert b.cite
    cases = b.scenarios()
    assert [c.name for c in cases[:2]] == ["rule-0000", "rule-0001"]
    assert len({c.name for c in cases}) == len(cases)
    assert len({tuple(sorted(c.files.items())) for c in cases}) == len(cases)
    first = cases[0]
    assert set(first.files) == {"DALYTRAN", "XREFFILE", "ACCTFILE", "TCATBALF"}
    assert first.now == oracle.NOW
    accounts = first.files["ACCTFILE"]
    keys = [accounts[i : i + 11] for i in range(0, len(accounts), 300)]
    assert keys == sorted(keys) and len(keys) > 1
    # ACCT-CURR-BAL, S9(10)V99 at 12: every sign byte is IBM's.
    assert all(accounts[i + 23] in b"{ABCDEFGHI}JKLMNOPQR" for i in range(0, 1500, 300))
    assert b.scenarios() == cases


@needs_cobc
def test_the_rule_judges_what_a_run_left():
    b = rules.bound("CBTRN02C")
    over = next(
        c.name
        for c in b.scenarios()
        if b.inputs(c.name)["projected_balance"] > b.inputs(c.name)["credit_limit"]
    )
    posted = {"TRANFILE": b" " * 350, "DALYREJS": b"", "ACCTFILE": b"", "TCATBALF": b""}
    kept = {**posted, "TRANFILE": b"", "DALYREJS": b" " * 430}

    got = b.judge({over: Outcome(b"", 0, posted)})
    assert (got.runs, got.breaks, got.breaking) == (1, 1, [over])
    assert "posted=True" in got.example
    assert "breaks every reading" in got.line()

    got = b.judge({over: Golden(over, "", "", {}, b"", 4, kept)})
    assert (got.holds, got.breaks, got.example) == (1, 0, None)

    # An exit the binding does not allow, or no run at all, is no evidence.
    got = b.judge({over: Outcome(b"", 12, posted)})
    assert (got.abended, got.breaks) == (1, 0)
    assert b.judge({over: None}).abended == 1


@needs_everything
@pytest.mark.parametrize(
    ("name", "runs", "breaks"), [("CBTRN02C", 789, 2), ("CBACT04C", 1404, 577)]
)
def test_a_port_breaks_the_rule_where_the_original_does(name, runs, breaks, tmp_path):
    crate = scaffold.ROOT / "rust" / name.lower()
    got = rules.check(scaffold.CARDDEMO, name, crate, tmp_path)
    for judged in (got.original, got.port):
        assert (judged.runs, judged.breaks) == (runs, breaks)
        assert (judged.holds, judged.depends, judged.abended) == (runs - breaks, 0, 0)
    assert got.port.breaking == got.original.breaking
    assert got.differs == {}
    assert "compliant" not in got.text().lower()
