"""R7: coverage of the original, coverage-guided scenarios, and the gate.
R8: comparison boundaries, and a second port through the gate.
R9: every runnable CardDemo batch program ported and through the gate.
H2: the inputs of a bound regulation rule, and intended changes."""

from __future__ import annotations

import random
import shutil
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from types import SimpleNamespace

import pytest

from cobcrab import (
    changes,
    cobc,
    cover,
    gate,
    oracle,
    pilot,
    program,
    rules,
    scaffold,
    scenarios,
)
from cobcrab.oracle import Golden, Outcome

FIXTURE = Path(__file__).parent / "data" / "estate"
HAVE_CORPUS = (scaffold.CARDDEMO / "cbl" / "CBACT04C.cbl").is_file()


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


def test_a_trace_names_statements_by_estate_file_and_line(tmp_path):
    (tmp_path / "cbl").mkdir()
    main = (tmp_path / "cbl" / "MAIN.cbl").resolve()
    text = "\n".join(
        [
            "Source: '/elsewhere/PARMDRV.cbl'",  # the driver: not the estate's
            "Program-Id:  PARMDRV",
            "    14|           CALL",
            f"Source: '{main}'",
            "Program-Id:  MAIN",
            "     7|Paragraph: A-PARA",
            "     8|           IF",
            "     9|           PERFORM",
            "     8|           IF",
        ]
    )
    lines = cover.parse_trace(text, tmp_path)
    assert lines == [("cbl/MAIN.cbl", n) for n in (7, 8, 9, 8)]
    seen = cover.paths(lines)
    assert ("cbl/MAIN.cbl", 8) in seen
    assert (("cbl/MAIN.cbl", 8), ("cbl/MAIN.cbl", 9)) in seen  # a branch taken
    assert ("runs", ("cbl/MAIN.cbl", 8), 2) in seen  # how often, bucketed


def test_the_model_lists_statements_and_dead_paragraphs():
    spec = program.load(FIXTURE, "MAINPGM")
    assert spec.dead == ["8000-DEAD", "9000-ALSO-DEAD"]
    assert ("cbl/MAINPGM.cbl", 42) in spec.statements
    assert all(f == "cbl/MAINPGM.cbl" for f, _ in spec.statements)
    want = cover.target(spec)
    dead = [p for p in spec.paragraphs if p.name in spec.dead]
    assert not any(p.start <= n <= p.end for _, n in want for p in dead)


def test_a_copybook_brings_its_paragraphs(tmp_path):
    (tmp_path / "cbl").mkdir()
    (tmp_path / "cpy").mkdir()

    def fixed(*lines: str) -> str:
        return "".join(f"       {line}\n" for line in lines)

    (tmp_path / "cbl" / "P.cbl").write_text(
        fixed(
            "IDENTIFICATION DIVISION.",
            "PROGRAM-ID. P.",
            "PROCEDURE DIVISION.",
            "MAIN-PARA.",
            "    PERFORM KEYS THRU KEYS-EXIT.",
            "    STOP RUN.",
            "COPY SHARED.",
            "LAST-PARA.",
            "    DISPLAY 'L'.",
        )
    )
    (tmp_path / "cpy" / "SHARED.cpy").write_text(
        fixed("KEYS.", "    DISPLAY 'K'.", "KEYS-EXIT.", "    EXIT.", "", "")
    )
    spec = program.load(tmp_path, "P")
    assert [(p.name, p.file, p.start, p.end) for p in spec.paragraphs] == [
        ("MAIN-PARA", "cbl/P.cbl", 4, 7),
        ("KEYS", "cpy/SHARED.cpy", 1, 2),
        ("KEYS-EXIT", "cpy/SHARED.cpy", 3, 4),
        ("LAST-PARA", "cbl/P.cbl", 8, 9),
    ]
    assert spec.paragraphs[1].text[1].strip() == "DISPLAY 'K'."
    assert "LAST-PARA" in spec.dead
    assert cover.report(spec, {("cpy/SHARED.cpy", 2)}).unentered[0].startswith("MAIN")


@needs_corpus
def test_the_model_follows_the_moves_that_build_each_key():
    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    joins = {j.where: j for j in spec.joins}
    by_group = joins["cbl/CBACT04C.cbl:416"]
    assert by_group.dd == "DISCGRP"
    assert [(p.target.base, p.source_dd, p.source_offset) for p in by_group.parts] == [
        ("FD-DIS-ACCT-GROUP-ID", "ACCTFILE", 112),  # ACCT-GROUP-ID
        ("FD-DIS-TRAN-TYPE-CD", "TCATBALF", 11),
        ("FD-DIS-TRAN-CAT-CD", "TCATBALF", 13),
    ]
    fallback = joins["cbl/CBACT04C.cbl:444"]
    assert fallback.parts[0].literal == "DEFAULT"
    # CBTRN01C moves the card number into storage first, then into the key.
    spec = program.load(scaffold.CARDDEMO, "CBTRN01C")
    (xref,) = [j for j in spec.joins if j.dd == "XREFFILE"]
    assert [(p.source_dd, p.source_offset) for p in xref.parts] == [("DALYTRAN", 262)]


@needs_corpus
def test_join_every_makes_every_lookup_hit():
    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    import random

    m = cover.Mutator(spec, "ebcdic", random.Random(1))
    base = next(
        s for s in scenarios.scenarios(spec, "ebcdic") if s.name == "random-003"
    )
    case = m.split(base)
    m._join_every(case)
    joined = m.join(case, "joined")
    rows = m.split(joined).rows
    accounts = {r[:11] for r in rows["ACCTFILE"]}
    groups = {r[:16] for r in rows["DISCGRP"]}
    for balance in rows["TCATBALF"]:
        assert balance[:11] in accounts
        assert b"DEFAULT   " + balance[11:17] in groups


@needs_corpus
def test_the_model_lists_comparisons_on_input_data():
    spec = program.load(scaffold.CARDDEMO, "CBTRN02C")
    found = {
        (c.where, c.field.field.base, c.field.dd, c.field.offset, c.op): c
        for c in spec.comparisons
    }
    at = ("cbl/CBTRN02C.cbl:414", "ACCT-EXPIRAION-DATE", "ACCTFILE", 58, ">=")
    expiry = found[at]
    other = expiry.other
    assert other is not None
    # DALYTRAN-ORIG-TS (1:10): reference modification narrows the operand.
    assert (other.dd, other.offset, other.length, other.whole) == (
        "DALYTRAN",
        278,
        10,
        False,
    )
    amount = found[("cbl/CBTRN02C.cbl:548", "DALYTRAN-AMT", "DALYTRAN", 132, ">=")]
    assert amount.literal == "0"
    # The credit limit is compared with WS-TEMP-BAL, a computed value: out
    # of reach of input data, so not listed. Status checks are not either.
    assert len(spec.comparisons) == 2
    # CBTRN03C's date range: both ends, from a parameter record read INTO a
    # record shorter than the file's.
    spec = program.load(scaffold.CARDDEMO, "CBTRN03C")
    assert [(c.op, c.other.dd, c.other.offset) for c in spec.comparisons] == [
        (">=", "DATEPARM", 0),
        ("<=", "DATEPARM", 11),
    ]


@needs_corpus
def test_boundary_puts_a_joined_record_on_the_comparison():
    import random

    spec = program.load(scaffold.CARDDEMO, "CBTRN02C")
    m = cover.Mutator(spec, "ebcdic", random.Random(3))
    base = scenarios.scenarios(spec, "ebcdic")[5]
    for _ in range(200):
        case = m.split(base)
        m.landed = set()
        m._boundary(case)
        if ("cbl/CBTRN02C.cbl:414", ">=", "equal") in m.landed:
            break
    else:
        raise AssertionError("never landed the expiry comparison")
    rows = m.split(m.join(case, "x")).rows
    cards = {r[0:16]: r[25:36] for r in rows["XREFFILE"]}  # card -> account
    expiry = {r[0:11]: r[58:68] for r in rows["ACCTFILE"]}
    landed = [
        t
        for t in rows["DALYTRAN"]
        if expiry.get(cards.get(t[262:278], b"")) == t[278:288]
    ]
    assert landed  # a transaction made on its account's expiry day


def test_negative_zero_is_encoded_for_signed_zoned_and_packed_items():
    from cobcrab.copybook import parse

    layout = parse(
        "\n".join(
            " " * 7 + line
            for line in [
                "01 R.",
                "   05 A PIC S9(3)V99.",
                "   05 B PIC S9(3) COMP-3.",
                "   05 C PIC 9(3).",
                "   05 D PIC S9(4) COMP.",
            ]
        ),
        source="R.cpy",
    )
    a, b, c, d = [f for f in layout.fields() if f.kind != "group"]
    assert scenarios.negative_zero(a, "ebcdic") == b"0000}"
    assert scenarios.negative_zero(a, "ascii") == b"0000p"
    assert scenarios.negative_zero(b, "ebcdic") == b"\x00\x0d"
    assert scenarios.negative_zero(c, "ebcdic") is None
    assert scenarios.negative_zero(d, "ebcdic") is None


@needs_corpus
def test_ebcdic_data_converts_as_r2_does():
    layout = pilot.layout("CVTRA01Y")  # TRAN-CAT-BAL-RECORD: zoned, signed
    record = bytearray(b"\x40" * 50)
    record[0:11] = "00000000001".encode("cp037")
    record[17:28] = b"\xf0" * 10 + b"\xd5"  # -...5 overpunched: 'N'
    converted = gate.from_ebcdic(bytes(record), 50, layout)
    assert converted[0:11] == b"00000000001"
    assert converted[17:28] == b"0000000000N"
    assert converted[30:] == b" " * 20


@needs_corpus
def test_differences_name_the_record_and_field():
    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    record = b"1" * 350
    want = Golden("x", "", oracle.NOW, {}, b"A\nB\n", 0, {"TRANSACT": record * 2})
    changed = record[:16] + b"02" + record[18:]
    got = Outcome(b"A\nC\n", 4, {"TRANSACT": record + changed})
    found = gate.differences(spec, want, got)
    assert found[0] == "exit code: cobc 0, port 4"
    assert found[1] == "stdout line 2: cobc b'B', port b'C'"
    # Named from TRAN-RECORD, the record the program writes TRANSACT from.
    assert found[2].startswith("TRANSACT record 2 TRAN-TYPE-CD (offset 16)")


# --------------------------------------------------------------------------
# with cobc and cargo
# --------------------------------------------------------------------------

# The R4 port with one plausible translation mistake: the defect R4 found
# (the last account never updated) quietly "fixed".
LAST_ACCOUNT_FIXED = (
    "        self.p9000_tcatbalf_close()?;",
    "        if self.ws_first_time != b'Y' {\n"
    "            self.p1050_update_account()?;\n"
    "        }\n"
    "        self.p9000_tcatbalf_close()?;",
)


@pytest.fixture(scope="module")
def mutant(tmp_path_factory) -> Path:
    rust = tmp_path_factory.mktemp("mutant") / "rust"
    shutil.copytree(
        scaffold.ROOT / "rust", rust, ignore=shutil.ignore_patterns("target")
    )
    lib = rust / "cbact04c" / "src" / "lib.rs"
    old, new = LAST_ACCOUNT_FIXED
    text = lib.read_text()
    assert text.count(old) == 1
    lib.write_text(text.replace(old, new))
    return rust / "cbact04c"


@needs_everything
def test_the_r4_port_passes_the_gate(tmp_path):
    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    v = gate.gate(
        spec, scaffold.CARDDEMO, scaffold.ROOT / "rust" / "cbact04c", tmp_path
    )
    checks = {c.name: c for c in v.checks}
    assert list(checks) == [
        "builds", "goldens", "held out", "shadow", "coverage", "budget"
    ]  # fmt: skip
    assert v.ready, [(c.name, c.detail) for c in v.checks]
    assert "TCATBALF 50" in checks["shadow"].detail  # CardDemo's own data


@needs_everything
def test_the_gate_rejects_a_port_that_fixes_a_defect(mutant, tmp_path):
    """Its own goldens are R4's 35 scenarios, which do catch it; the gate's
    held-out scenarios must too, without them. CardDemo's own data does not:
    on it, updating the last account changes no byte."""

    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    v = gate.gate(spec, scaffold.CARDDEMO, mutant, tmp_path)
    checks = {c.name: c for c in v.checks}
    assert set(v.failed()) == {"goldens", "held out"}, [
        (c.name, c.detail) for c in v.checks
    ]
    assert "ACCTFILE record" in checks["held out"].detail
    assert checks["shadow"].passed


@needs_everything
def test_the_r8_port_passes_the_gate(tmp_path):
    """CBTRN02C, ported on its scaffold with no generated file edited."""

    spec = program.load(scaffold.CARDDEMO, "CBTRN02C")
    v = gate.gate(
        spec, scaffold.CARDDEMO, scaffold.ROOT / "rust" / "cbtrn02c", tmp_path
    )
    assert v.ready, [(c.name, c.detail) for c in v.checks]


# The R8 port with a mistake statement coverage cannot see: a transaction
# made on the account's expiry day itself rejected (`<=` for `<`).
EXPIRY_DAY_REJECTED = ("if expiry < origin {", "if expiry <= origin {")


@needs_everything
def test_boundary_goldens_catch_an_off_by_one_comparison(tmp_path):
    rust = tmp_path / "rust"
    shutil.copytree(
        scaffold.ROOT / "rust", rust, ignore=shutil.ignore_patterns("target")
    )
    lib = rust / "cbtrn02c" / "src" / "lib.rs"
    old, new = EXPIRY_DAY_REJECTED
    text = lib.read_text()
    assert text.count(old) == 1
    lib.write_text(text.replace(old, new))
    tested = gate._cargo(
        rust / "cbtrn02c", tmp_path / "target", "test", "--quiet", "--test", "goldens"
    )
    assert tested.returncode != 0
    assert "scenarios differ" in tested.stdout + tested.stderr
    # Every golden that catches it puts that comparison on its boundary.
    coverage = (scaffold.ROOT / "rust" / "cbtrn02c" / "COVERAGE.md").read_text()
    assert "cbl/CBTRN02C.cbl:414: `ACCT-EXPIRAION-DATE >= DALYTRAN-ORIG-TS`" in coverage


@needs_everything
def test_explored_goldens_catch_what_generated_ones_miss(mutant, tmp_path):
    """R6's goldens, made from layouts alone, never let the last account
    complete a run, so a port that "fixes" it passes them; R7's explored
    ones catch it."""

    spec = program.load(scaffold.CARDDEMO, "CBACT04C")
    base = scenarios.scenarios(spec, "ebcdic")
    explored = cover.explore(spec, scaffold.CARDDEMO, tmp_path / "explore", base)
    assert explored.base_report.complete  # every paragraph entered either way
    build = oracle.build(spec, scaffold.CARDDEMO, tmp_path / "cobc")
    goldens, _ = oracle.record(build, base + explored.added, tmp_path / "runs")
    names = {s.name for s in base}
    target = tmp_path / "target"
    built = gate._cargo(mutant, target, "build", "--quiet", "--release", "--bins")
    assert built.returncode == 0, built.stderr
    binary = target / "release" / "cbact04c"
    generated = [g for g in goldens if g.name in names]
    assert gate.differential(binary, spec, generated, tmp_path / "a") == {}
    caught = gate.differential(binary, spec, goldens, tmp_path / "b")
    assert caught and set(caught) <= {s.name for s in explored.added}


R9_PORTS = ["CBACT01C", "CBACT02C", "CBACT03C", "CBCUS01C", "CBTRN03C", "COBSWAIT"]


@needs_everything
@pytest.mark.parametrize("name", R9_PORTS)
def test_the_r9_ports_pass_the_gate(name, tmp_path):
    spec = program.load(scaffold.CARDDEMO, name)
    crate = scaffold.ROOT / "rust" / name.lower()
    v = gate.gate(spec, scaffold.CARDDEMO, crate, tmp_path)
    assert v.ready, [(c.name, c.detail) for c in v.checks]
    if name == "COBSWAIT":  # the JCL's in-stream SYSIN, its one card
        shadow = next(c for c in v.checks if c.name == "shadow")
        assert "SYSIN 1 line(s)" in shadow.detail


# --------------------------------------------------------------------------
# H2: rule inputs and intended changes
# --------------------------------------------------------------------------


class FakeRule:
    """A rule the original breaks on ``breaks`` of its two inputs."""

    program, rule, cite = "X", "a-rule", "para 1"

    def __init__(self, breaks: int):
        self.breaks = breaks

    def scenarios(self):
        return []

    def judge(self, outcomes):
        assert set(outcomes) == {"rule-0000", "rule-0001"}
        return SimpleNamespace(
            breaks=self.breaks, line=lambda: f"a-rule: {self.breaks} break it"
        )


def _rule_checks(monkeypatch, breaks, found=None, changed=False):
    cases = [
        Golden(f"rule-000{n}", "", "", {}, b"", 0, {"OUT": b"1"}) for n in range(2)
    ]
    monkeypatch.setattr(rules, "record", lambda *a, **k: cases)
    monkeypatch.setattr(gate, "differential", lambda *a, **k: found or {})
    return gate.rule_checks(None, None, None, Path(), FakeRule(breaks), changed)


def test_a_rule_the_original_breaks_is_for_a_person_to_decide(monkeypatch):
    same, rule = _rule_checks(monkeypatch, breaks=1)
    assert (same.mark, rule.mark) == ("pass", "decide")
    assert rule.detail == "a-rule: 1 break it (para 1)"
    v = gate.Verdict("X", Path(), [same, rule])
    assert v.ready and v.undecided() == ["rule"]


def test_after_an_intended_change_the_rule_must_hold(monkeypatch):
    assert _rule_checks(monkeypatch, breaks=1, changed=True)[1].mark == "FAIL"
    assert _rule_checks(monkeypatch, breaks=0, changed=True)[1].mark == "pass"


def test_a_port_that_differs_on_a_rule_input_fails_and_is_not_judged(monkeypatch):
    same, rule = _rule_checks(monkeypatch, breaks=0, found={"rule-0001": ["OUT: x"]})
    assert same.mark == "FAIL" and "1 of 2 differ" in same.detail
    assert rule.mark == "n/a"


def test_a_change_for_another_program_is_refused():
    spec = SimpleNamespace(name="X", online=False)
    change = SimpleNamespace(program="Y", rule="a-rule", path="Y.json")
    with pytest.raises(ValueError, match="not X for a-rule"):
        gate.gate(spec, None, None, Path(), rules=FakeRule(0), change=change)
    with pytest.raises(ValueError, match="needs its rule"):
        gate.gate(spec, None, None, Path(), rules="none bound", change=change)
    defect = SimpleNamespace(program="Y", rule=None, path="Y.json", content={})
    with pytest.raises(ValueError, match="changes Y, not X"):
        gate.gate(spec, None, None, Path(), rules="none bound", change=defect)
    defect.program = "X"
    with pytest.raises(ValueError, match="needs a check"):
        gate.gate(spec, None, None, Path(), rules="none bound", change=defect)


def _ran(name: str, out: bytes, stdout: bytes = b"") -> Golden:
    return Golden(name, "", "", {}, stdout, 0, {"OUT": out})


def test_a_batch_fix_is_judged_by_its_own_check(tmp_path):
    """The defect: an X in the file. Beside it the fix may change nothing."""

    (tmp_path / "P.check.py").write_text(
        "def defect(run):\n"
        "    return ['an X'] if b'X' in run.outputs['OUT'] else []\n"
        "def besides(was, now):\n"
        "    same = was.outputs['OUT'].replace(b'X', b'') == now.outputs['OUT']\n"
        "    return [] if same else ['more']\n"
    )
    change = SimpleNamespace(
        path=tmp_path / "P.json", content={"check": {"file": "P.check.py"}}
    )

    def marks(was, now, cut=()):
        return [c.mark for c in gate.fix_checks(change, was, now, cut)]

    bad, good, other = _ran("a", b"1X2"), _ran("a", b"12"), _ran("b", b"3")
    assert marks([bad, other], [good, other]) == ["pass", "pass"]
    assert marks([bad, other], [bad, other]) == ["FAIL", "FAIL"]  # still there
    assert marks([good], [good]) == ["FAIL", "pass"]  # nothing to fix
    assert marks([bad], [_ran("a", b"13")]) == ["pass", "FAIL"]
    # A run without the defect must stay as it was, DISPLAYs included.
    assert marks([bad, other], [good, _ran("b", b"3", b"hi")]) == ["pass", "FAIL"]
    # A run the original never ended, and the patched COBOL does.
    change.content["ends"] = "goes on for ever"
    assert marks([bad], [good, other], ["b"]) == ["pass", "pass"]
    assert marks([bad], [good], ["b"]) == ["FAIL", "pass"]
    # One that cannot be compared has to be without the defect, no more.
    del change.content["ends"]
    judge = tmp_path / "P.check.py"
    judge.write_text(judge.read_text() + "def apart(run): return run.name == 'b'\n")
    differs, worse = _ran("b", b"4"), _ran("b", b"X")
    assert marks([bad, other], [good, differs]) == ["pass", "pass"]
    assert marks([bad, other], [good, worse]) == ["FAIL", "pass"]


def test_a_program_without_a_rule_says_so():
    (check,) = gate.rule_checks(None, None, None, Path(), "no rule is bound", False)
    assert check.mark == "n/a" and "no rule is bound" in check.detail


CHANGED = ["CBTRN02C", "CBACT04C"]


@pytest.fixture(scope="module")
def h2(tmp_path_factory):
    """Each program's gate four ways, run side by side: the faithful port and
    the port with the Rust side of the change, each with and without the
    change on record."""

    if not (HAVE_CORPUS and _have_cobc() and shutil.which("cargo")):
        pytest.skip("needs the CardDemo corpus, cobc and cargo")
    work = tmp_path_factory.mktemp("h2")
    shutil.copytree(
        scaffold.ROOT / "rust", work / "rust", ignore=shutil.ignore_patterns("target")
    )
    where = scaffold.ROOT / "changes" / "carddemo"
    calls, records = {}, {}
    for name in CHANGED:
        rule = gate.bound_rule(scaffold.CARDDEMO, name)
        if isinstance(rule, str):
            pytest.skip(rule)
        fixed = work / "rust" / name.lower()
        changes.apply_port(where / f"{name}.port.diff", fixed)
        change = records[name] = changes.load(where / f"{name}.json")
        faithful = scaffold.ROOT / "rust" / name.lower()
        for port, crate in (("faithful", faithful), ("fixed", fixed)):
            for on_record in (change, None):
                calls[name, port, on_record is not None] = (crate, rule, on_record)

    def run(key):
        crate, rule, change = calls[key]
        spec = program.load(scaffold.CARDDEMO, key[0])
        out = work / "-".join(map(str, key))
        return gate.gate(spec, scaffold.CARDDEMO, crate, out, rules=rule, change=change)

    with ThreadPoolExecutor(4) as pool:
        verdicts = dict(zip(calls, pool.map(run, calls), strict=True))
    return verdicts, records


def _said(v):
    return [(c.name, c.mark, c.detail) for c in v.checks]


@pytest.mark.parametrize("name", CHANGED)
def test_an_intended_change_moves_the_baseline(h2, name):
    """The fixed port equals the patched original and keeps the rule; it is
    ready once somebody has approved the change, and only then."""

    verdicts, records = h2
    v = verdicts[name, "fixed", True]
    assert v.failed() == ([] if records[name].approved_by() else ["approved"]), _said(v)
    assert next(c for c in v.checks if c.name == "rule").passed


@pytest.mark.parametrize("name", CHANGED)
def test_the_faithful_port_is_not_the_patched_original(h2, name):
    """CBACT04C's patch also pays the last account its interest, which any
    scenario with some shows; in CardDemo's data the last account has none."""

    v = h2[0][name, "faithful", True]
    also = {"held out"} if name == "CBACT04C" else set()
    assert set(v.failed()) - {"approved"} == {"rule inputs"} | also, _said(v)


@pytest.mark.parametrize("name", CHANGED)
def test_the_same_fix_without_a_change_is_caught(h2, name):
    v = h2[0][name, "fixed", False]
    assert "rule inputs" in v.failed(), _said(v)


@pytest.mark.parametrize("name", CHANGED)
def test_a_faithful_port_is_ready_with_a_decision_to_make(h2, name):
    v = h2[0][name, "faithful", False]
    assert v.ready and v.undecided() == ["rule"], _said(v)


def test_a_parm_of_several_parts_varies_and_mostly_keeps_its_order():
    """X11: a range, a step and a seed, as CBSA's BANKDATA has them."""

    rng = random.Random(1)
    assert scenarios.parts("1,10000,1") and not scenarios.parts("2022071800")
    many = [scenarios.parm_like(rng, "1,10000,1,99").split(",") for _ in range(300)]
    whole = [
        [int(p) for p in m] for m in many if len(m) == 4 and all(p.isdigit() for p in m)
    ]
    ranges = [end - start for start, end, *_ in whole]
    assert len(whole) > 100 and len(set(map(tuple, whole))) > 50
    assert sum(0 <= r <= 12 for r in ranges) > len(ranges) * 0.6
    assert min(ranges) < 0


def test_a_run_the_original_did_not_finish_is_not_equal(monkeypatch, tmp_path):
    """X11: with nothing to compare the shadow run once passed."""

    monkeypatch.setattr(gate, "shadow_data", lambda *_: ({"IN": b""}, []))
    monkeypatch.setattr(oracle, "record", lambda *_: ([], ["estate-data"]))
    spec = SimpleNamespace(parm=None)
    shadow, check = gate.shadow_check(None, spec, None, tmp_path, tmp_path)
    assert (shadow, check.passed) == ([], False)
    assert "did not finish" in check.detail
