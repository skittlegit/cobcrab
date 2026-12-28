"""R6: the scaffold generator, the program model it reads, and the generic
oracle that records its goldens."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path

import pytest

from cobcrab import cobc, estate, oracle, pilot, program, scaffold, scenarios

FIXTURE = Path(__file__).parent / "data" / "estate"
HAVE_CORPUS = (scaffold.CARDDEMO / "cbl" / "CBACT04C.cbl").is_file()

# CardDemo's batch programs the oracle runs, and those cobc itself rejects.
RUNNABLE = {
    "CBACT01C",
    "CBACT02C",
    "CBACT03C",
    "CBACT04C",
    "CBCUS01C",
    "CBTRN01C",
    "CBTRN02C",
    "CBTRN03C",
    "COBSWAIT",
    "COBTUPDT",  # its Db2 tables on the model (X9)
    "CBPAUP0C",  # and these their IMS database (X18)
    "DBUNLDGS",
    "PAUDBLOD",
    "PAUDBUNL",
}
COBC_REJECTS = {"CBEXPORT", "CBIMPORT", "CBSTM03A"}


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


needs_corpus = pytest.mark.skipif(
    not HAVE_CORPUS, reason="CardDemo corpus missing (scripts/fetch_corpora.sh)"
)
needs_everything = pytest.mark.skipif(
    not (HAVE_CORPUS and _have_cobc() and shutil.which("cargo")),
    reason="needs the CardDemo corpus, cobc and cargo",
)


def test_paragraph_methods():
    assert scaffold.paragraph_method("(start)") == "start"
    assert scaffold.paragraph_method("1000-DALYTRAN-GET-NEXT") == (
        "p1000_dalytran_get_next"
    )
    assert scaffold.paragraph_method("MAIN-PARA") == "main_para"
    assert scaffold.paragraph_method("TYPE") == "type_"
    spec = program.load(FIXTURE, "MAINPGM")
    spec.paragraphs.append(spec.paragraphs[1])  # a second 1000-READ
    methods = [m for _, m in scaffold.paragraph_methods(spec)]
    assert methods[1] == "p1000_read" and methods[-1] == "p1000_read_2"


def test_field_encodings():
    assert scenarios.zoned(123, 3, True, "ebcdic") == b"12C"
    assert scenarios.zoned(-5, 3, True, "ebcdic") == b"00N"
    assert scenarios.zoned(-5, 3, True, "ascii") == b"00u"
    assert scenarios.zoned(7, 3, False, "ebcdic") == b"007"
    assert scenarios.packed(-123, 3, True) == bytes.fromhex("00123D")
    assert scenarios.packed(5, 2, False) == bytes.fromhex("005F")
    assert scenarios.binary(-2, 2, True) == b"\xff\xfe"


def test_the_program_model_reads_linkage_views_and_the_jcl_parm():
    spec = program.load(FIXTURE, "MAINPGM")
    (lk,) = [r for r in spec.records if r.section == "LINKAGE"]
    assert (lk.name, lk.layout.length) == ("LK-PARM", 12)
    assert spec.takes_parm and spec.using == ["LK-PARM"]
    assert (spec.parm, spec.parm_where) == ("2026", "jcl/LOAD.jcl:14")
    assert spec.file("IN-FILE").views == ["REC-LAYOUT"]
    assert "CALL SUBPGM: no stub, model or port" in spec.blockers


_REDEFINED = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. REDEF.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-TS                  PIC X(10) VALUE '2026-12-05'.
       01  FILLER REDEFINES WS-TS.
           05  WS-YEAR            PIC X(4).
           05  FILLER             PIC X(6).
       01  WS-HEAD REDEFINES WS-TS PIC X(4).
       01  WS-CENTURY REDEFINES WS-HEAD PIC X(2).
       PROCEDURE DIVISION.
           DISPLAY WS-YEAR
           GOBACK.
"""


def test_probe_source_names_filler_records_and_cuts_the_procedure(tmp_path):
    (tmp_path / "cbl").mkdir()
    (tmp_path / "cbl" / "REDEF.cbl").write_text(_REDEFINED)
    spec = program.of(estate.load(tmp_path), "REDEF")
    items = scaffold.slots(spec, "ebcdic")
    view = next(s for s in items if s.record.name == "FILLER")
    assert (view.ident, view.view_of) == ("filler_6", "ws_ts")
    # A redefinition of a redefinition shares the first one's bytes.
    assert [s.view_of for s in items] == [None] + ["ws_ts"] * 3
    source = scaffold.probe_source(spec, tmp_path, ["WS-TS", "F00006"])
    lines = source.splitlines()
    assert lines[5] == "       01  F00006 REDEFINES WS-TS."
    assert "DISPLAY WS-YEAR" not in source
    assert lines[-1] == "           GOBACK."
    assert all(len(line) <= 72 for line in lines)


def test_a_scaffold_without_cobc(tmp_path, monkeypatch):
    monkeypatch.setattr(scaffold, "probe", lambda *args: "not probed in this test")
    spec = program.load(FIXTURE, "MAINPGM")
    out = tmp_path / "mainpgm"
    scaffold.generate(spec, FIXTURE, out)
    lib = (out / "src" / "lib.rs").read_text()
    for method in ("p0000_main", "p1000_read", "p8000_dead", "p9000_also_dead"):
        assert f"fn {method}(&mut self)" in lib
    assert "READ IN-FILE INTO REC-LAYOUT" in lib
    assert "cbl/MAINPGM.cbl:41-44" in lib
    storage = (out / "src" / "generated" / "storage.rs").read_text()
    assert 'unprobed("WS-EOF")' in storage
    assert "parm_area(parm, 12)" in storage
    files = (out / "src" / "generated" / "files.rs").read_text()
    assert "SequentialFile::new(&files.infile, 20)" in files
    brief = (out / "BRIEF.md").read_text()
    assert "CALL SUBPGM: no stub, model or port" in brief
    assert "NEXT SENTENCE at cbl/MAINPGM.cbl:" in brief
    # Regenerating replaces the generated code and keeps the translator's.
    (out / "src" / "lib.rs").write_text("// translated\n")
    (out / "src" / "generated" / "stale.rs").write_text("")
    scaffold.generate(spec, FIXTURE, out)
    assert (out / "src" / "lib.rs").read_text() == "// translated\n"
    assert not (out / "src" / "generated" / "stale.rs").exists()


@needs_corpus
def test_scenarios_hold_whole_records_keys_in_order():
    spec = program.load(scaffold.CARDDEMO, "CBTRN02C")
    cases = scenarios.scenarios(spec, "ebcdic")
    assert len(cases) == 1 + len(oracle.inputs(spec)) + scenarios.SCENARIOS
    for case in cases:
        for f in oracle.inputs(spec):
            data = case.files.get(f.dd)
            if data is None:
                continue
            assert len(data) % f.record_len == 0
            rows = [
                data[i : i + f.record_len] for i in range(0, len(data), f.record_len)
            ]
            if f.key is not None:
                keys = [r[f.key.offset : f.key.offset + f.key.length] for r in rows]
            else:  # DALYTRAN: no transaction id twice
                keys = sorted(r[:16] for r in rows)
            assert keys == sorted(set(keys)), (case.name, f.dd)


@needs_corpus
def test_oracle_helpers_fit_fixed_format():
    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    for text in (
        oracle.loader_source(oracle.loaded(spec)),
        oracle.unloader_source(oracle.unloaded(spec)),
        oracle.driver_source(spec.name),
    ):
        for line in text.splitlines():
            assert len(line) <= 72 and line[:6] == "      ", line


@needs_corpus
def test_online_programs_run_on_the_cics_model():
    # X1: a program the translator takes is not blocked by CICS, nor by MQ
    # (X17) or DL/I (X19).
    for name in ("COSGN00C", "COACCT01", "COPAUS0C"):
        spec = program.load(scaffold.CARDDEMO, name)
        assert spec.online and spec.blockers == [], name


@pytest.fixture(scope="module")
def checked(tmp_path_factory) -> tuple[Path, dict[str, scaffold.Row]]:
    work = tmp_path_factory.mktemp("scaffold")
    return work, {r.name: r for r in scaffold.check(scaffold.CARDDEMO, work)}


@needs_everything
def test_every_batch_program_gets_a_scaffold_that_builds(checked):
    _, rows = checked
    # Not CSUTLDTC, which only CICS programs CALL: it runs in sessions (X8).
    assert len(rows) == 18 and "CSUTLDTC" not in rows
    assert [n for n, r in rows.items() if not r.built] == []
    assert [m for r in rows.values() for m in r.mismatches] == []
    assert {n for n, r in rows.items() if r.probe_error} == COBC_REJECTS
    recorded = {n: r.goldens for n, r in rows.items() if r.goldens is not None}
    assert set(recorded) == RUNNABLE
    assert min(recorded.values()) >= 25
    # COBTUPDT reads on for ever when its file does not open (X9), and CBPAUP0C
    # starts over after a checkpoint (X18).
    skipped = {n: r.skipped for n, r in rows.items() if r.skipped}
    assert skipped == {
        "COBTUPDT": ["missing-INPFILE"],
        "CBPAUP0C": ["random-016", "random-017"],
    }
    for name in RUNNABLE:
        done = rows[name].recorded
        assert done is not None and done.trace_differs == [], name
        # R7: the goldens enter every reachable paragraph of the original.
        assert done.explored.report.complete, (name, done.explored.report.unentered)
    work, _ = checked
    coverage = (work / "crates" / "cbact04c" / "COVERAGE.md").read_text()
    # The ELSE branch R4 found unreachable is listed as run by no golden.
    (line,) = [x for x in coverage.splitlines() if "cbl/CBACT04C.cbl:220 " in x]
    assert "PERFORM 1050-UPDATE-ACCOUNT" in line


@needs_everything
def test_the_r4_port_passes_the_generic_goldens(checked, tmp_path):
    """The R4 port equals cobc on R4's own 1,011 scenarios; on the generic
    oracle's goldens it must too, or the generic oracle is wrong."""

    work, _ = checked
    port = pilot.cargo_build() / "cbact04c"
    goldens = work / "crates" / "cbact04c" / "tests" / "goldens.jsonl"
    cases = [json.loads(line) for line in goldens.read_text().splitlines()]
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("DD_")}
    differ = []
    for case in cases:
        d = tmp_path / case["name"]
        d.mkdir()
        for dd, data in case["files"].items():
            (d / dd).write_bytes(data.encode("latin-1"))
        ran = subprocess.run(
            [str(port), case["parm"]],
            cwd=d,
            env={**env, "COB_CURRENT_DATE": case["now"]},
            capture_output=True,
        )
        got = {
            dd: (d / dd).read_bytes().decode("latin-1") if (d / dd).exists() else None
            for dd in case["outputs"]
        }
        if (
            ran.stdout.decode("latin-1") != case["stdout"]
            or ran.returncode & 0xFF != case["exit_code"]
            or got != case["outputs"]
        ):
            differ.append(case["name"])
    assert len(cases) >= 25 and differ == []


@needs_everything
def test_an_untranslated_scaffold_is_clean_and_fails_its_goldens(checked):
    work, _ = checked
    crate = work / "crates" / "cbtrn02c"
    env = {**os.environ, "CARGO_TARGET_DIR": str(work / "target")}

    def cargo(*args: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["cargo", *args], cwd=crate, env=env, capture_output=True, text=True
        )

    assert cargo("fmt", "--check").returncode == 0
    clippy = cargo("clippy", "--quiet", "--all-targets", "--", "-D", "warnings")
    assert clippy.returncode == 0, clippy.stderr[-2000:]
    test = cargo("test", "--quiet")
    assert test.returncode != 0
    assert "scenarios differ" in test.stdout + test.stderr


@needs_corpus
def test_modelled_routines_and_sysin_are_not_blockers():
    """R9: CBACT01C and COBSWAIT CALL assembler routines the oracle has COBOL
    models of; COBSWAIT ACCEPTs from SYSIN."""

    cbact01c = program.load(scaffold.CARDDEMO, "CBACT01C")
    assert cbact01c.blockers == []
    assert cbact01c.modelled == ["COBDATFT"] and cbact01c.sysin == []
    assert cbact01c.file("VBRC-FILE").varying == (10, 80, "WS-RECD-LEN")
    cobswait = program.load(scaffold.CARDDEMO, "COBSWAIT")
    assert cobswait.blockers == []
    assert cobswait.modelled == ["MVSWAIT"] and cobswait.sysin == ["PARM-VALUE"]
    assert oracle.output_names(cobswait) == [oracle.CALL_LOG]
    files = scaffold.files_rs(cobswait)
    assert "pub sysin: Option<PathBuf>," in files
    assert 'std::env::var_os("COBCRAB_CALLS")' in files
    made = scenarios.scenarios(cobswait, "ebcdic")
    assert made[0].files == {} and all(oracle.SYSIN in s.files for s in made[1:])
    assert oracle.stdin(cobswait, {}) == b""
    assert oracle.stdin(cbact01c, {oracle.SYSIN: b"1\n"}) is None


@needs_corpus
def test_blockers_say_what_no_port_can_get_around():
    cbstm03a = program.load(scaffold.CARDDEMO, "CBSTM03A")
    tab, blocks = cbstm03a.blockers[:2]
    assert tab.startswith("cpy/CUSTREC.cpy:6: a tab takes the code past column 72")
    assert "SET ADDRESS OF PSA-BLOCK TO PSAPTR (cbl/CBSTM03A.CBL:266)" in blocks


def test_accepted_lines_try_the_literals_the_program_compares_them_with(tmp_path):
    """H9: H7's gate refused a right port of SMLLIM3 because no generated
    line was ever its transaction type C."""

    (tmp_path / "cbl").mkdir()
    (tmp_path / "cbl" / "LIMITS.cbl").write_text(
        "\n".join(
            "       " + line
            for line in [
                "IDENTIFICATION DIVISION.",
                "PROGRAM-ID. LIMITS.",
                "DATA DIVISION.",
                "WORKING-STORAGE SECTION.",
                "01  WS-TYPE       PIC X(1).",
                "01  WS-AMOUNT     PIC 9(5).",
                "01  WS-FLAG       PIC X(1).",
                "    88  WS-YES    VALUE 'Y'.",
                "01  WS-MODE       PIC X(1).",
                "PROCEDURE DIVISION.",
                "1000-MAIN.",
                "    ACCEPT WS-TYPE",
                "    ACCEPT WS-AMOUNT",
                "    ACCEPT WS-FLAG",
                "    ACCEPT WS-MODE",
                "    IF WS-TYPE = 'C' OR 'd'",
                "       PERFORM 2000-CREDIT",
                "    END-IF",
                "    EVALUATE WS-MODE",
                "       WHEN 'A' DISPLAY 'NOT A VALUE'",
                "       WHEN 'B' CONTINUE",
                "    END-EVALUATE",
                "    STOP RUN.",
                "2000-CREDIT.",
                "    IF WS-YES DISPLAY WS-AMOUNT.",
            ]
        )
        + "\n"
    )
    spec = program.load(tmp_path, "LIMITS")
    assert spec.sysin == ["WS-TYPE", "WS-AMOUNT", "WS-FLAG", "WS-MODE"]
    assert spec.sysin_literals == {
        "WS-TYPE": ["C", "d"],
        "WS-AMOUNT": [],
        "WS-FLAG": ["Y"],
        "WS-MODE": ["A", "B"],
    }
    made = scenarios.scenarios(spec, "ebcdic")[1:]
    lines = [s.files[oracle.SYSIN].split(b"\n") for s in made]
    first = [run[0] for run in lines]
    assert first.count(b"C") >= 3 and first.count(b"d") >= 3
    assert any(b"C" not in run[:1] and b"d" not in run[:1] for run in lines)
