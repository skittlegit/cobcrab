"""The assessment, on a small estate built for it and on CardDemo."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest

from cobcrab import assess, cobc, estate, records, scaffold
from cobcrab.copybook import parse

ESTATE = Path(__file__).parent / "data" / "estate"
ROOT = Path(__file__).resolve().parents[1]
CARDDEMO = ROOT / "data" / "corpora" / "carddemo" / "app"


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


needs_cobc = pytest.mark.skipif(not _have_cobc(), reason="cobc not installed")


def _ebcdic(text: str) -> bytes:
    return text.encode("cp037")


def _zoned(digits: str, negative: bool) -> bytes:
    body = bytes(0xF0 | int(d) for d in digits[:-1])
    return body + bytes([(0xD0 if negative else 0xC0) | int(digits[-1])])


def _seed_records() -> bytes:
    """Three RECLAY records: +123.45, -0.50 and a LOW-VALUES amount."""

    return (
        _ebcdic("K001") + _zoned("0012345", False) + b"\x00\x7f" + _ebcdic("FIRST  ")
        + _ebcdic("K002") + _zoned("0000050", True) + b"\x01\x2f" + _ebcdic("SECOND ")
        + _ebcdic("K003") + b"\x00" * 7 + b"\x00\x0f" + _ebcdic("THIRD  ")
    )  # fmt: skip


@pytest.fixture(scope="module")
def small(tmp_path_factory) -> assess.Assessment:
    root = tmp_path_factory.mktemp("estate") / "estate"
    shutil.copytree(ESTATE, root)
    (root / "data").mkdir()
    (root / "data" / "TEST.SEED.PS").write_bytes(_seed_records())
    return assess.assess(root, "test estate")


def _program(a: assess.Assessment, name: str) -> assess.ProgramResult:
    return next(r for r in a.programs if r.name == name)


def test_scan_data_reads_signs_and_invalid_bytes(tmp_path):
    layout = parse((ESTATE / "cpy" / "RECLAY.cpy").read_text(), "RECLAY.cpy")
    path = tmp_path / "seed"
    path.write_bytes(_seed_records())
    result = assess.scan_data(path, layout, "TEST.SEED.PS")
    assert (result.records, result.encoding) == (3, "EBCDIC")
    assert result.signs == "zone C/D 2"
    assert result.invalid == ["REC-AMT: 1 record(s) low-values"]
    path.write_bytes(_seed_records()[:-1])
    assert "not a whole number" in assess.scan_data(path, layout, None).notes[0]


@needs_cobc
def test_routes_and_cut_list(small):
    routes = {r.name: r.route for r in small.programs}
    assert routes == {
        "MAINPGM": "scaffold",
        "ONLINE": "scaffold",
        "ORPHAN": "cut",
        "SUBPGM": "scaffold",
    }
    assert _program(small, "SUBPGM").run_by == ["called by MAINPGM"]
    assert _program(small, "ONLINE").run_by == ["transaction T001"]
    # It runs on the CICS model: translated, it compiles.
    assert {g.kind for g in _program(small, "ONLINE").gaps} == {"cics"}
    assert small.dead_copybooks == ["cpy/NOTUSED.cpy"]
    assert small.missing == ["GHOST: defined in csd/APP.csd:5; no source"]


@needs_cobc
def test_main_program_details(small):
    main = _program(small, "MAINPGM")
    assert main.compiled and main.compile_note == "" and main.checks == []
    assert main.dead_paragraphs == [
        "8000-DEAD (cbl/MAINPGM.cbl:45)",
        "9000-ALSO-DEAD (cbl/MAINPGM.cbl:47)",
    ]
    # IN-REC is never used either: READ ... INTO goes through the file.
    assert main.unused_items == [
        "IN-REC (cbl/MAINPGM.cbl:14)",
        "WS-UNUSED (cbl/MAINPGM.cbl:19)",
        "WS-FLAGS (cbl/MAINPGM.cbl:20)",
        "WS-DONE (cbl/MAINPGM.cbl:22)",
    ]
    assert main.removable == [
        "WS-UNUSED (cbl/MAINPGM.cbl:19, 10 bytes)",
        "WS-FLAGS (cbl/MAINPGM.cbl:20, 1 bytes)",
    ]
    assert [h.kind for h in main.hazards] == ["NEXT SENTENCE"]
    assert main.inputs == [
        "INFILE TEST.MASTER.KSDS [RECLAY]: REPRO (jcl/LOAD.jcl:5) of TEST.SEED.PS "
        "<- data file data/TEST.SEED.PS"
    ]
    assert main.needs == [
        "calls SUBPGM (call): port it too, or keep it callable",
        "take the JCL PARM as an argument ('2026' in jcl/LOAD.jcl:14; "
        "PROCEDURE DIVISION USING LK-PARM)",
        "read signed DISPLAY fields with SignStyle::Ebcdic: they carry IBM zone "
        "signs (data/TEST.SEED.PS)",
    ]
    assert [g.kind for g in main.gaps] == ["invalid-data"]
    assert small.copybook_fields == {"RECLAY": ["REC-KEY", "REC-NOTE", "REC-QTY"]}
    (data,) = small.data
    assert (data.file, data.layout, data.records) == ("data/TEST.SEED.PS", "RECLAY", 3)


@needs_cobc
def test_report_and_json_render(small):
    text = assess.report(small)
    for heading in (
        "## What can be cut",
        "## How each program converts",
        "## What is needed first",
        "## Translation hazards",
        "## Data",
        "## Pilot candidates",
    ):
        assert heading in text
    assert "1. MAINPGM:" in text
    assert '"route": "scaffold"' in assess.to_json(small)


# --------------------------------------------------------------------------
# CardDemo
# --------------------------------------------------------------------------

needs_carddemo = pytest.mark.skipif(
    not (CARDDEMO / "cbl").is_dir() or not _have_cobc(),
    reason="CardDemo corpus or cobc missing (scripts/fetch_corpora.sh)",
)


@pytest.fixture(scope="module")
def carddemo() -> assess.Assessment:
    return assess.assess(CARDDEMO, "AWS CardDemo")


@needs_carddemo
def test_committed_carddemo_report_is_current(carddemo):
    committed = (ROOT / "docs" / "assess" / "carddemo.md").read_text(encoding="utf-8")
    assert assess.report(carddemo) == committed, (
        "regenerate: python -m cobcrab.assess carddemo"
    )


@needs_carddemo
def test_carddemo_scanner_agrees_with_cobc(carddemo):
    compiled = [r for r in carddemo.programs if r.compiled]
    # 15 batch programs, the 17 online ones as the CICS model builds them, and
    # the 4 with Db2 tables as the model of Db2 does (X9), and the 6 with EXEC DLI
    # or MQ's copybooks (X17 to X20).
    assert len(compiled) == 42
    assert [(r.name, r.checks) for r in compiled if r.checks] == []


@needs_carddemo
def test_carddemo_findings(carddemo):
    assert [r.name for r in carddemo.programs if r.route == "cut"] == ["CBTRN01C"]
    report03 = next(r for r in carddemo.programs if r.name == "CBTRN03C")
    assert [(h.kind, h.where) for h in report03.hazards] == [
        ("NEXT SENTENCE", "cbl/CBTRN03C.cbl:177")
    ]
    assert carddemo.pilot[0].startswith("CBACT04C:")
    # X8: a right-justified field is no gap, and CEEDAYS has its model.
    assert all("JUSTIFIED" not in g.detail for r in carddemo.programs for g in r.gaps)
    dates = next(r for r in carddemo.programs if r.name == "CSUTLDTC")
    assert [
        (g.detail.split()[0], g.covered_by) for g in dates.gaps if "CEEDAYS" in g.detail
    ] == [("CEEDAYS", "X8")]


@needs_carddemo
def test_derived_layouts_match_r2(carddemo):
    """The layouts found through the JCL agree with R2's hand-made table.

    Where they name a different copybook, the two must lay the record out
    the same way, byte for byte.
    """

    derived = {Path(d.file).name: d.layout for d in carddemo.data if d.layout}
    library = CARDDEMO / "cpy"

    def shape(copybook: str):
        layout = parse(
            (library / f"{copybook}.cpy").read_text(encoding="latin-1"), copybook
        )
        return [
            (f.offset, f.length, f.kind, f.pic)
            for f in layout.fields()
            if f.kind != "group"
        ]

    compared = 0
    for data_set in records.CARDDEMO:
        for name in data_set.ebcdic:
            if name not in derived:
                continue
            compared += 1
            if derived[name] != data_set.copybook:
                assert shape(derived[name]) == shape(data_set.copybook), name
    assert compared == 11


# --------------------------------------------------------------------------
# CBSA (X10)
# --------------------------------------------------------------------------

CBSA = scaffold.ESTATES["cbsa"].root

needs_cbsa = pytest.mark.skipif(
    not (CBSA / "src").is_dir() or not _have_cobc(),
    reason="CBSA corpus or cobc missing (scripts/fetch_corpora.sh)",
)


@pytest.fixture(scope="module")
def cbsa() -> assess.Assessment:
    return assess.assess(CBSA, "IBM CBSA")


@needs_cbsa
def test_committed_cbsa_report_is_current(cbsa):
    committed = (ROOT / "docs" / "assess" / "cbsa.md").read_text(encoding="utf-8")
    assert assess.report(cbsa) == committed, "regenerate: python -m cobcrab.assess cbsa"


@needs_cbsa
def test_the_scanner_agrees_with_cobc_on_cbsa(cbsa):
    assert [(r.name, r.checks) for r in cbsa.programs if r.checks] == []


def test_an_estate_has_its_licence_and_its_ports():
    for name, known in scaffold.ESTATES.items():
        assert scaffold.known(known.root) == name
        assert (known.notice / "LICENSE").is_file()
        assert (known.notice / "NOTICE").is_file()
    assert scaffold.known(ROOT) is None


def test_a_tso_step_runs_programs_with_their_parm():
    """X11: CBSA's BANKDATA gets its PARM from the DSN command."""

    lines = [
        " DSN SYSTEM(DB2X)",
        " RUN PROGRAM(BANKDATA)  -",
        " PLAN(CBSA) -",
        " PARM('1,10000,1,1000000000000000') -",
        " LIB('CBSA.LOADLIB')",
        " RUN PROGRAM(OTHER) PLAN(CBSA)",
        " END",
    ]
    dd = estate.DD("SYSTSIN", instream=lines)
    step = estate.Step("J", "S", "j.jcl", 1, pgm="IKJEFT01", dds={"SYSTSIN": dd})
    assert assess.runs(step) == {
        "BANKDATA": "1,10000,1,1000000000000000",
        "OTHER": None,
    }
    assert assess.programs_run(step) == ["BANKDATA", "OTHER"]
