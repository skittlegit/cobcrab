"""Record code generation: Rust record types and the cobc dump program."""

from __future__ import annotations

import os
import shutil
from pathlib import Path

import pytest

from cobol2rust import records
from cobol2rust.copybook import parse

ROOT = Path(__file__).resolve().parents[1]
SAMPLE_CPY = ROOT / "tests" / "data" / "SAMPLE.cpy"
SAMPLE_RS = ROOT / "rust" / "cobol-record" / "tests" / "sample" / "mod.rs"
CORPUS = ROOT / "data" / "corpora" / "carddemo" / "app"

SELECTORS = {
    "REC-BODY": records.SelectorSpec(
        field="REC-TYPE", cases={"I": "REC-ITEM", "N": "REC-BODY"}
    )
}


def sample():
    return parse(SAMPLE_CPY.read_text(encoding="utf-8"), source="SAMPLE.cpy")


def test_rust_names():
    assert records.type_name("ACCOUNT-RECORD") == "AccountRecord"
    assert records.method_name("ACCT-CURR-BAL") == "acct_curr_bal"
    assert records.method_name("TYPE") == "type_"


def test_generated_sample_module_is_up_to_date():
    # The committed module is what the Rust tests compile against; regenerate
    # it with `python -m cobol2rust.records sample` after changing the generator.
    generated = records.rust_module(sample(), sign="ebcdic", selectors=SELECTORS)
    assert SAMPLE_RS.read_text(encoding="utf-8") == generated


def test_rust_module_has_specs_accessors_and_tables():
    code = records.rust_module(sample(), sign="ebcdic", selectors=SELECTORS)
    assert "pub struct SampleRecord" in code
    assert "pub const LEN: usize = 63;" in code
    assert "pub fn item_price(&self) -> Result<Field, RecordError>" in code
    assert "pub fn set_item_price(&mut self, value: &Field)" in code
    assert "pub fn item_tag(&self, i1: usize) -> &[u8]" in code
    assert "pub fn rec_stamp_r(&self) -> &[u8]" in code
    assert "SignStyle::Ebcdic" in code
    assert '"SAMPLE.cpy:16"' not in code  # lines are numbers, not strings
    assert "line: 16" in code
    assert "fn filler" not in code


def test_selector_must_name_real_items():
    bad = {"REC-BODY": records.SelectorSpec(field="NOPE", cases={"I": "REC-ITEM"})}
    with pytest.raises(ValueError, match="NOPE"):
        records.rust_module(sample(), sign="ebcdic", selectors=bad)


def test_cobol_dump_program_is_fixed_format_and_guards_views():
    source = records.cobol_dump(
        sample(),
        copybook="SAMPLE",
        path="in.dat",
        organization="line",
        selectors=SELECTORS,
    )
    for line in source.splitlines():
        assert len(line) <= 72, line
    assert "COPY SAMPLE." in source
    assert "ORGANIZATION LINE SEQUENTIAL" in source
    assert "IF REC-TYPE = 'I'" in source
    assert "FUNCTION HEX-OF(ITEM-TAG(2))" in source
    assert "FILLER" not in source.split("PROCEDURE DIVISION")[1]


def test_parse_cobc_dump_decodes_the_packed_value():
    line = "000001|ITEM-QTY|00123D|-00123|000000000000000123000000000D"
    assert records.parse_dump_line(line) == (1, "ITEM-QTY", "00123D", "-00123", "-123")
    rust = "1|ITEM-QTY|00123D|-00123|-123"
    assert records.parse_dump_line(rust, rust=True) == records.parse_dump_line(line)
    text = "7|REC-TYPE|49"
    assert records.parse_dump_line(text, rust=True) == (7, "REC-TYPE", "49", None, None)


needs_toolchain = pytest.mark.skipif(
    not (
        CORPUS.is_dir()
        and shutil.which("cargo")
        and (os.environ.get("COBC") or shutil.which("cobc"))
    ),
    reason="needs the CardDemo corpus, cargo and cobc",
)


@needs_toolchain
def test_carddemo_records_match_cobc(tmp_path):
    results = records.check_carddemo(CORPUS, tmp_path)
    by_file = {r.file: r for r in results}
    assert len(by_file) == 22
    assert sum(r.items for r in results) > 25_000
    # The only differences: the INIT record holds LOW-VALUES in numeric
    # items, which cobc reads as zero and the Rust types reject as invalid.
    init = by_file.pop("AWS.M2.CARDDEMO.DALYTRAN.PS.INIT")
    assert {r.file: r.differences for r in by_file.values() if r.differences} == {}
    rust_only = sorted(d for d in init.differences if d.startswith("rust only"))
    assert [d.split("'")[1] for d in rust_only] == [
        "DALYTRAN-AMT",
        "DALYTRAN-CAT-CD",
        "DALYTRAN-MERCHANT-ID",
    ]
    assert all("'ERR', 'ERR'" in d for d in rust_only)
