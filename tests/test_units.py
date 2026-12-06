"""X2: unit classes of numeric items, and the types the scaffold makes of
them."""

from __future__ import annotations

from pathlib import Path

import pytest

from cobcrab import estate, program, scaffold, units

HAVE_CORPUS = (scaffold.CARDDEMO / "cbl" / "CBACT04C.cbl").is_file()

COPYBOOK = """\
       01  ACCT-REC.
           05  ACCT-NUM           PIC 9(6).
           05  ACCT-BAL           PIC S9(7)V99.
           05  ACCT-LIMIT         PIC S9(7)V99.
           05  ACCT-NAME          PIC X(10).
"""

POSTING = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. POSTING.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY ACCTREC.
       01  WS.
           05  WS-AMT             PIC S9(7)V99.
           05  WS-RATE            PIC S9(3)V99.
           05  WS-INT             PIC S9(7)V99.
           05  WS-COUNT           PIC 9(5).
           05  WS-OTHER           PIC 9(6).
           05  WS-TEXT            PIC X(6).
       PROCEDURE DIVISION.
           ADD WS-AMT TO ACCT-BAL
           ADD 1 TO WS-COUNT
           COMPUTE WS-INT = (ACCT-BAL * WS-RATE) / 1200
           IF ACCT-BAL > ACCT-LIMIT
               MOVE ZERO TO WS-COUNT
           END-IF
           MOVE WS-TEXT(1:6) TO WS-OTHER
           GOBACK.
"""

INTEREST = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. INTEREST.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY ACCTREC.
       01  WS.
           05  WS-TOTAL           PIC S9(9)V99.
           05  WS-MONTHLY         PIC S9(9)V99.
           05  WS-ID              PIC 9(6).
       PROCEDURE DIVISION.
           COMPUTE WS-TOTAL = WS-TOTAL + WS-MONTHLY / 12
           MOVE ACCT-NUM TO WS-ID
           COMPUTE ACCT-BAL ROUNDED = ACCT-BAL - (WS-TOTAL * 2)
           GOBACK.
"""


@pytest.fixture
def toy(tmp_path: Path) -> estate.Estate:
    (tmp_path / "cbl").mkdir()
    (tmp_path / "cpy").mkdir()
    (tmp_path / "cpy" / "ACCTREC.cpy").write_text(COPYBOOK)
    (tmp_path / "cbl" / "POSTING.cbl").write_text(POSTING)
    (tmp_path / "cbl" / "INTEREST.cbl").write_text(INTEREST)
    return estate.load(tmp_path)


def _names(c: units.UnitClass) -> set[str]:
    return {x.name for x in c.items}


def _class_of(classes: list[units.UnitClass], name: str) -> set[str]:
    (found,) = [c for c in classes if name in _names(c)]
    return _names(found)


def test_sums_moves_and_comparisons_link_and_products_do_not(toy):
    classes = units.classes(toy)
    # POSTING adds WS-AMT to the balance and compares it with the limit;
    # INTEREST adds WS-MONTHLY / 12 to WS-TOTAL and WS-TOTAL * 2 to the
    # balance (a literal scales). The copybook's balance is one item in
    # both programs, so the classes join.
    assert _class_of(classes, "ACCT-BAL") == {
        "ACCT-BAL",
        "ACCT-LIMIT",
        "WS-AMT",
        "WS-TOTAL",
        "WS-MONTHLY",
    }
    # A product of two items is a unit of its own; WS-RATE is only ever a
    # factor, and still gets a class.
    assert _class_of(classes, "WS-INT") == {"WS-INT"}
    assert _class_of(classes, "WS-RATE") == {"WS-RATE"}
    assert _class_of(classes, "ACCT-NUM") == {"ACCT-NUM", "WS-ID"}
    # Literals, figurative constants and reference modification link nothing.
    assert _class_of(classes, "WS-COUNT") == {"WS-COUNT"}
    assert not any("WS-OTHER" in _names(c) for c in classes)
    assert not any("ACCT-NAME" in _names(c) for c in classes)


def test_every_link_says_where(toy):
    classes = units.classes(toy)
    money = next(c for c in classes if "ACCT-BAL" in _names(c))
    assert money.name == "ACCT-BAL"  # the most linked member
    wheres = {(link.how, link.where) for link in money.links}
    assert ("ADD", "cbl/POSTING.cbl:14") in wheres
    assert ("comparison", "cbl/POSTING.cbl:17") in wheres
    assert ("COMPUTE", "cbl/INTEREST.cbl:11") in wheres


def test_the_scaffold_types_each_class(toy):
    classes = scaffold.estate_units.__wrapped__(toy.root)
    spec = program.of(toy, "POSTING")
    items = scaffold.slots(spec, "ascii")
    text = scaffold.units_rs(spec, items, classes, "posting")
    assert "pub struct AcctBal;" in text
    assert "pub struct WsRate;" in text
    assert "pub fn acct_bal_unit(&self) -> Result<AcctBal, RecordError>" in text
    assert "pub fn ws_amt_unit(&self) -> Result<AcctBal, RecordError>" in text
    assert "pub fn set_ws_rate_unit(&mut self, value: &WsRate)" in text
    assert "acct_name_unit" not in text
    # The doctests: one class adds to itself, not to another.
    assert "```compile_fail" in text
    assert "use posting::generated::units::{AcctBal, " in text


@pytest.mark.skipif(not HAVE_CORPUS, reason="needs the CardDemo corpus")
def test_carddemo_money_is_one_class_and_rates_and_ids_are_not():
    classes = list(scaffold.estate_units(scaffold.CARDDEMO))
    money = _class_of(classes, "ACCT-CURR-BAL")
    assert {
        "ACCT-CREDIT-LIMIT",
        "ACCT-CURR-CYC-CREDIT",
        "ACCT-CURR-CYC-DEBIT",
        "TRAN-AMT",
        "TRAN-CAT-BAL",
        "DALYTRAN-AMT",
        "WS-MONTHLY-INT",
        "WS-TOTAL-INT",
        "WS-TEMP-BAL",
    } <= money
    assert not money & {"DIS-INT-RATE", "ACCT-ID", "ACCT-CASH-CREDIT-LIMIT"}
    assert _class_of(classes, "DIS-INT-RATE") == {"DIS-INT-RATE"}
    assert {"ACCT-ID", "XREF-ACCT-ID", "TRANCAT-ACCT-ID"} <= _class_of(
        classes, "XREF-ACCT-ID"
    )
