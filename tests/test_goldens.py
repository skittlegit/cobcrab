"""golden cases for the cobol-decimal crate, recorded from GnuCOBOL."""

from __future__ import annotations

import os
import shutil
from decimal import Decimal

import pytest

from cobol2rust import goldens
from cobol2rust.goldens import Case, Operand, Pic

needs_cobc = pytest.mark.skipif(
    not (os.environ.get("COBC") or shutil.which("cobc")), reason="cobc not found"
)


def test_pic_clause_and_limits():
    assert Pic(int_digits=3, scale=2, signed=True, usage="comp-3").clause() == (
        "S9(3)V9(2) COMP-3"
    )
    assert Pic(int_digits=4, scale=0, signed=False, usage="display").clause() == (
        "9(4)"
    )
    pic = Pic(int_digits=2, scale=1, signed=False, usage="comp")
    assert pic.max_value() == Decimal("99.9")
    assert pic.fits(Decimal("99.9")) and not pic.fits(Decimal("-1"))


def test_generate_is_deterministic_and_values_fit():
    first = goldens.generate(300, seed=7)
    assert first == goldens.generate(300, seed=7)
    assert first != goldens.generate(300, seed=8)
    kinds = {case.kind for case in first}
    assert kinds == {"move", "compute"}
    for case in first:
        assert case.target.fits(Decimal(case.initial))
        for operand in case.operands:
            assert operand.pic.fits(Decimal(operand.value))
        for divisor in goldens.divisors(case.expr):
            assert Decimal(case.operands[divisor].value) != 0


def test_render_is_fixed_format():
    cases = goldens.generate(50, seed=1)
    source = goldens.render(cases)
    for line in source.splitlines():
        assert len(line) <= 72, line
        if line.strip():
            assert line[:7] == " " * 7, line
    assert source.count("COMPUTE ") == sum(c.kind == "compute" for c in cases)


def test_parse_reads_display_hex_and_size_error():
    case = Case(
        case_id="C0001",
        kind="compute",
        operands=[
            Operand(
                pic=Pic(int_digits=3, scale=0, signed=False, usage="display"),
                value="999",
            )
        ],
        expr=["*", ["v", 0], ["v", 0]],
        target=Pic(int_digits=2, scale=0, signed=True, usage="display"),
        initial="5",
        rounded=False,
        on_size_error=True,
    )
    [golden] = goldens.parse("S0001\nC0001|05+|3035\n", [case])
    assert golden.expect.display == "05+"
    assert golden.expect.hex == "3035"
    assert golden.expect.size_error is True


def test_parse_rejects_missing_output():
    case = goldens.generate(1, seed=3)[0]
    with pytest.raises(ValueError):
        goldens.parse("", [case])


@needs_cobc
def test_record_small_batch_against_cobc():
    recorded = goldens.record(40, seed=11, batch=20)
    assert len(recorded) == 40
    assert all(g.expect.display for g in recorded)
