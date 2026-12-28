"""Copybook parsing and record layout."""

from __future__ import annotations

from pathlib import Path

import pytest

from cobcrab.copybook import Unsupported, _entries, parse, parse_entries, varies

SAMPLE = (Path(__file__).parent / "data" / "SAMPLE.cpy").read_text(encoding="utf-8")


def test_offsets_lengths_and_kinds():
    layout = parse(SAMPLE, source="SAMPLE.cpy")
    assert layout.name == "SAMPLE-RECORD"
    assert layout.length == 1 + 10 + 4 + 40 + 8
    by_name = {f.name: f for f in layout.fields()}
    assert by_name["REC-SEQ"].offset == 11
    assert by_name["REC-SEQ"].length == 4
    assert by_name["REC-SEQ"].pic.usage == "comp"
    assert by_name["REC-MONTH"].offset == 6
    assert by_name["ITEM-QTY"].offset == 15
    assert by_name["ITEM-QTY"].length == 3
    assert by_name["ITEM-PRICE"].offset == 18
    assert by_name["ITEM-PRICE"].length == 5
    assert by_name["ITEM-PRICE"].pic.scale == 2
    assert by_name["ITEM-TOTAL"].offset == 23
    assert by_name["ITEM-TOTAL"].pic.signed
    assert by_name["ITEM-TAG(2)"].offset == 34 + 6
    assert by_name["ITEM-WEIGHT(3)"].offset == 34 + 12 + 4
    assert by_name["ITEM-WEIGHT(3)"].length == 2
    assert by_name["REC-ITEM"].kind == "group"
    assert by_name["REC-ITEM"].length == 40


def test_redefines_chain_and_source_lines():
    layout = parse(SAMPLE, source="SAMPLE.cpy")
    by_name = {f.name: f for f in layout.fields()}
    assert by_name["ITEM-QTY"].views == ("REC-ITEM",)
    assert by_name["REC-BODY"].views == ("REC-BODY",)
    assert by_name["REC-SEQ"].views == ()
    assert by_name["REC-TYPE"].line == 3
    assert by_name["ITEM-PRICE"].line == 16


def test_condition_names_are_kept():
    layout = parse(SAMPLE, source="SAMPLE.cpy")
    rec_type = next(i for i in layout.root.children if i.name == "REC-TYPE")
    assert rec_type.conditions == {
        "REC-IS-ITEM": ["'I'"],
        "REC-IS-NOTE": ["'N'", "'M'"],
    }


def test_elementary_fields_cover_the_record_once_per_view():
    layout = parse(SAMPLE, source="SAMPLE.cpy")
    covered = [0] * layout.length
    for f in layout.fields():
        if f.kind != "group" and not f.views:
            for i in range(f.offset, f.offset + f.length):
                covered[i] += 1
    # Outside REDEFINES views, every byte belongs to exactly one field.
    shared = set(range(1, 11)) | set(range(15, 55))
    assert all(c == 1 for i, c in enumerate(covered) if i not in shared)


@pytest.mark.parametrize(
    "clause",
    [
        "PIC ZZ9.99",
        "PIC S9(5) SIGN LEADING SEPARATE",
        "PIC S9(5) SIGN TRAILING",
        "PIC 9(5) SIGN LEADING SEPARATE",
        "PIC 9(4) COMP-5",
        "PIC 9(3)PP",
        "OCCURS 1 TO 5 DEPENDING ON N PIC X",
    ],
)
def test_unsupported_clauses_are_reported_with_their_line(clause):
    text = f"       01  R.\n           05  A {clause}.\n"
    with pytest.raises(Unsupported, match=r"line 2"):
        parse(text, source="R.cpy")


def test_comments_sequence_area_and_free_text_columns_are_ignored():
    text = "\n".join(
        [
            "000100 01  R.".ljust(72) + "XXXXXXXX",
            "000200*    05  NOT-A-FIELD PIC X.",
            "000300     05  A           PIC X(02).".ljust(72) + "YYYYYYYY",
        ]
    )
    layout = parse(text, source="R.cpy")
    assert [f.name for f in layout.fields()] == ["R", "A"]
    assert layout.length == 2


def test_edited_pictures_are_laid_out_at_their_print_width():
    """R9: a numeric-edited item is text of its print width, and keeps its
    picture for the MOVE that edits into it."""

    text = """
       01  REPORT-LINE.
           05  AMOUNT        PIC -ZZZ,ZZZ,ZZ9.99.
           05  NAME          PIC X(5).
           05  TOTAL         PIC $$,$$9.99CR.
    """
    with pytest.raises(Unsupported):  # a record type has no edited items
        parse(text, source="X.cpy")
    (layout,) = parse_entries(_entries(text), "X.cpy", edited_as_text=True)
    by_name = {f.name: f for f in layout.fields()}
    assert (by_name["AMOUNT"].length, by_name["AMOUNT"].edited) == (
        15,
        "-ZZZ,ZZZ,ZZ9.99",
    )
    assert by_name["NAME"].edited is None
    assert by_name["TOTAL"].offset == 20 and by_name["TOTAL"].length == 11


def test_justified_items_are_laid_out():
    text = """
       01  R.
           05  A             PIC X(02) JUST RIGHT.
           05  B             PIC X(03) JUSTIFIED VALUE 'AB'.
           05  C             PIC X.
    """
    by_name = {f.name: f for f in parse(text, source="X.cpy").fields()}
    assert by_name["A"].justified and by_name["B"].justified
    assert not by_name["C"].justified and by_name["C"].offset == 5
    with pytest.raises(Unsupported, match="line 1: JUSTIFIED"):
        parse("       01  N PIC 9(3) JUST.", source="X.cpy")


def test_a_table_depending_on_a_count_is_laid_out_at_its_most():
    """X8: only where the caller asks, and only at the record's end."""

    text = """
       01  R.
           05  N             PIC S9(4) BINARY.
           05  T.
               10  C         PIC X OCCURS 0 TO 4 TIMES
                             DEPENDING ON N OF R.
    """
    (layout,) = parse_entries(_entries(text), "X.cpy", depending=True)
    assert layout.length == 6
    assert [f.name for f in layout.fields()][3:] == ["C(1)", "C(2)", "C(3)", "C(4)"]
    more = text + "           05  AFTER         PIC X.\n"
    with pytest.raises(Unsupported, match="follows an OCCURS DEPENDING ON"):
        parse_entries(_entries(more), "X.cpy", depending=True)
    with pytest.raises(Unsupported, match="OCCURS DEPENDING ON"):
        parse(text, source="X.cpy")


def test_a_separate_sign_is_laid_out_as_an_edited_item():
    """X10: it takes a byte of its own, before the digits or after them."""

    text = """
       01  R.
           05  A             PIC S9(8) SIGN LEADING SEPARATE.
           05  B             PIC S9(3)V99 SIGN IS TRAILING
                             SEPARATE CHARACTER.
           05  C             PIC X.
    """
    (layout,) = parse_entries(_entries(text), "X.cpy", edited_as_text=True)
    found = {f.name: (f.offset, f.length, f.edited) for f in layout.fields()}
    assert found["A"] == (0, 9, "+9(8)")
    assert found["B"] == (9, 6, "9(3)V99+")
    assert found["C"] == (15, 1, None)


def test_a_pointer_is_its_eight_bytes():
    text = """
       01  R.
           05  A             PIC X.
           05  P             POINTER.
           05  Q             USAGE IS POINTER.
    """
    by_name = {f.name: f for f in parse(text, source="X.cpy").fields()}
    assert (by_name["P"].offset, by_name["P"].length) == (1, 8)
    assert by_name["Q"].offset == 9 and by_name["Q"].pointer
    assert not by_name["A"].pointer


def test_floating_point_and_native_binary_only_in_a_program():
    text = """
       01  R.
           05  A             PIC X.
           05  F             COMP-1.
           05  D             USAGE IS COMPUTATIONAL-2.
           05  N             PIC S9(5) VALUE +4 COMP-5.
    """
    (layout,) = parse_entries(_entries(text), "X.cbl", edited_as_text=True)
    by_name = {f.name: f for f in layout.fields()}
    assert (by_name["F"].offset, by_name["F"].length) == (1, 4)
    assert (by_name["D"].offset, by_name["D"].length) == (5, 8)
    assert (by_name["N"].offset, by_name["N"].length) == (13, 4)
    kinds = [None, "COMP-1", "COMP-2", "COMP-5"]
    assert [by_name[n].floating for n in "AFDN"] == kinds
    with pytest.raises(Unsupported, match="line 4: USAGE COMP-1"):
        parse(text, source="X.cpy")


def test_an_occurs_depending_on_without_a_least_count():
    """X11: OCCURS 5 DEPENDING ON, laid out at its most as 1 TO 5 is."""

    text = "       01  R.\n           05  A PIC X(3) OCCURS 5 DEPENDING ON N.\n"
    (layout,) = parse_entries(_entries(text), "X.cpy", depending=True)
    assert layout.length == 15 and varies(layout.root)
    with pytest.raises(Unsupported, match="OCCURS DEPENDING ON"):
        parse(text, source="X.cpy")
