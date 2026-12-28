"""X1: sessions, exploration and the scaffold for online (CICS) programs."""

from __future__ import annotations

import random
import shutil
from pathlib import Path
from types import SimpleNamespace

import pytest

from cobcrab import (
    cics,
    cobc,
    estate,
    online,
    program,
    scaffold,
)

ROOT = Path(__file__).resolve().parents[1]
CARDDEMO = ROOT / "data" / "corpora" / "carddemo" / "app"
FIXTURE = ROOT / "tests" / "data" / "estate"


def _have(tool: str) -> bool:
    if tool == "cobc":
        try:
            cobc.find_cobc()
        except cobc.CobcMissing:
            return False
        return True
    return shutil.which(tool) is not None


has_carddemo = pytest.mark.skipif(
    not (CARDDEMO / "cbl").is_dir(), reason="CardDemo not fetched"
)
runs_carddemo = pytest.mark.skipif(
    not (CARDDEMO / "cbl").is_dir() or not _have("cobc") or not _have("cargo"),
    reason="CardDemo, cobc or cargo missing",
)


def test_traces_map_to_the_estate_files():
    trace = "\n".join(
        [
            "Source: '/w/CICSMAIN.cbl'",
            "    11|           CALL",
            "Source: '/w/COSGN00C.cbl'",
            "    73|Paragraph: MAIN-PARA",
            "    75|           SET",
            "Source: '/w/copy/CSSTRPFY.cpy'",
            "    12|           MOVE",
        ]
    )
    files = {"COSGN00C.cbl": "cbl/COSGN00C.cbl", "CSSTRPFY.cpy": "cpy/CSSTRPFY.cpy"}
    assert online.parse_trace(trace, files) == [
        ("cbl/COSGN00C.cbl", 73),
        ("cbl/COSGN00C.cbl", 75),
        ("cpy/CSSTRPFY.cpy", 12),
    ]


def test_nothing_typed_is_not_a_field_typed():
    region = cics.Region({}, {}, {})
    s = cics.Session({}, [cics.Input("T001", "ENTER", {"USERID": b""})])
    with pytest.raises(ValueError, match="nothing typed into USERID"):
        cics.session_text(region, ["X"], s)


def test_the_scaffold_of_an_online_program():
    spec = program.of(estate.load(FIXTURE), "ONLINE")
    assert spec.online and not spec.blockers
    lib = online.lib_rs(spec)
    assert "pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend>" in lib
    assert "fn p0000_main(&mut self) -> Result<(), Leave>" in lib
    goldens = online.goldens_rs(spec, "online")
    assert '(name == "ONLINE").then_some(online::run as Program)' in goldens
    assert '("ONLINE", online::run)' in online.main_rs(spec, "online")


@pytest.fixture(scope="module")
def signon():
    scanned = estate.load(CARDDEMO)
    spec = program.of(scanned, "COSGN00C")
    return scanned, spec, online.context(scanned, spec)


@has_carddemo
def test_the_sign_on_context(signon):
    _, spec, ctx = signon
    assert spec.online and not spec.blockers
    assert {k: v.name for k, v in ctx.datasets.items() if v} == {
        "USRSEC": "SEC-USER-DATA"
    }
    assert [m.name for m in ctx.maps] == ["COSGN0A"]
    assert list(ctx.region.maps) == ["COSGN0A"]  # sessions name only these
    assert ctx.transids == ["CC00"]
    assert [x.name for x in ctx.commarea] == ["CARDDEMO-COMMAREA"]


@has_carddemo
def test_the_context_of_a_program_with_its_own_commarea():
    # COCRDUPC names its map and file through VALUE items, and moves
    # DFHCOMMAREA to two records, one after the other.
    scanned = estate.load(CARDDEMO)
    ctx = online.context(scanned, program.of(scanned, "COCRDUPC"))
    assert list(ctx.datasets) == ["CARDDAT"]
    assert [m.name for m in ctx.maps] == ["CCRDUPA"]
    assert [x.name for x in ctx.commarea] == [
        "CARDDEMO-COMMAREA",
        "WS-THIS-PROGCOMMAREA",
    ]
    assert set(ctx.compared["CRDSTCD"]) >= {"Y", "N"}
    # "*" stands for nothing typed in every field: a value of none of them.
    assert "*" not in ctx.compared["CRDSTCD"] and "*" in ctx.literals


@has_carddemo
def test_the_screen_a_program_sent_goes_back_as_its_next_input(signon):
    _, _, ctx = signon
    m = ctx.maps[0]
    area = bytearray(m.length)
    user = next(f for f in m.fields if f.name == "USERID")
    area[user.i : user.i + 4] = b"ANNA"
    shown = "".join(f"\\x{b:02X}" if b < 32 else chr(b) for b in area)
    events = [
        'task 1 CC00 COSGN00C aid=ENTER commarea=""',
        f'SEND MAP map=COSGN0A mapset=COSGN00 flags= from="{shown}" resp=NORMAL',
        'RETURN transid="CC00" commarea=""',
        'task 2 CC00 COSGN00C aid=PF3 commarea=""',
    ]
    screens = online.screens(events)
    assert screens == [("COSGN0A", bytes(area)), None]
    assert online._echo(ctx, screens[0]) == {"USERID": b"ANNA"}
    assert online._echo(ctx, screens[1]) == {}


@has_carddemo
def test_a_read_finds_the_record_joined_for_it(signon):
    _, _, ctx = signon
    rng = random.Random(1)
    values = online._Values(rng, "ebcdic", ctx.spec.literals)
    datasets: dict[str, bytes] = {}
    inputs = [cics.Input(None, "ENTER", {"USERID": b"ANNA0001"})]
    online._join(ctx, datasets, inputs, values, rng)
    assert datasets["USRSEC"].startswith(b"ANNA0001") and len(datasets["USRSEC"]) == 80


@has_carddemo
def test_sessions_type_only_map_fields_and_mutants_keep_their_start(signon):
    _, _, ctx = signon
    names = {f.name for m in ctx.maps for f in m.fields}
    rng = random.Random(5)
    found = online.sessions(ctx, count=40, seed=5)
    for s in found:
        cics.session_text(ctx.region, ["COSGN00C"], s)  # none typed empty
        for i in s.inputs:
            assert set(i.fields) <= names
        child = online.mutate(ctx, s, rng, "ebcdic")
        first, was = child.inputs[0], s.inputs[0]
        assert first.transid == was.transid
        assert (first.start or (None,))[0] == (was.start or (None,))[0]
        for name, data in child.datasets.items():
            assert len(data) % ctx.region.files[name].reclen == 0
    # Some sessions type a user id and the password its record holds.
    held = [
        s
        for s in found
        for i in s.inputs
        if i.fields.get("USERID") and i.fields.get("PASSWD")
    ]
    assert held


CHECKS = """
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CHECKS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-PLACE.
           05  WS-STATE-ZIP         PIC X(4).
               88  VALID-PLACE      VALUES 'NY10' 'NJ07'.
           05  WS-FLAG              PIC X.
               88  FLAG-ON          VALUE 'Y'.
           05  WS-STATE             PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE STATEI OF MAPI TO WS-STATE
           STRING WS-STATE ZIPI(1:2) DELIMITED BY SIZE
               INTO WS-STATE-ZIP
           END-STRING
           IF AMOUNTI(1:1) NOT EQUAL '-' AND '+'
              OR AMOUNTI(2:3) NOT NUMERIC
               CONTINUE
           END-IF
           GOBACK.
"""


def test_what_a_program_checks_its_fields_for(tmp_path):
    """X8: the form of a field, the values of condition names, and the
    fields checked together as one item."""

    (tmp_path / "cbl").mkdir()
    (tmp_path / "cbl" / "CHECKS.cbl").write_text(CHECKS, encoding="ascii")
    scanned = estate.load(tmp_path)
    spec, tokens = program.of(scanned, "CHECKS"), scanned.program("CHECKS").tokens
    lengths = {"STATEI": 2, "ZIPI": 5, "AMOUNTI": 5}
    digits = "0123456789"
    assert program.forms(tokens, lengths) == {
        "AMOUNTI": ["-+", digits, digits, digits, ""]
    }
    assert program.condition_values(spec.records) == {1: ["Y"], 4: ["NJ07", "NY10"]}
    assert program.joined(tokens, spec.records, lengths) == [
        ([("STATEI", 2), ("ZIPI", 2)], ["NY10", "NJ07"])
    ]


@pytest.fixture(scope="module")
def update():
    scanned = estate.load(CARDDEMO)
    return online.context(scanned, program.of(scanned, "COACTUPC"))


def _screen(ctx, cursor: str, **shown: bytes) -> tuple[str, bytes]:
    m = ctx.maps[0]
    area = bytearray(m.length)
    for f in m.fields:
        if f.name == cursor:
            area[f.l : f.l + 2] = b"\xff\xff"
        text = shown.get(f.name, b"")
        area[f.i : f.i + len(text)] = text
    return m.name, bytes(area)


@has_carddemo
def test_the_field_the_cursor_is_on_is_corrected(update):
    """X8: a form is filled in as its messages ask, one field at a time."""

    ctx = update
    assert "*" not in ctx.compared["ACSTTUS"]  # compared with every field
    assert set(ctx.compared["ACSPFLG"]) >= {"Y", "N"}
    (joined,) = ctx.joined
    assert joined[0] == [("ACSSTTE", 2), ("ACSZIPC", 2)] and "NY10" in joined[1]

    shown = _screen(ctx, "ACSSTTE", ACSSTTE=b"XX", ACSZIPC=b"99123", ERRMSG=b"No 1")
    cursor = online._cursor(ctx, shown)
    assert cursor is not None and cursor.name == "ACSSTTE"
    assert online._place(ctx, shown) == ("ACSSTTE", "No ")
    assert online._cursor(ctx, _screen(ctx, "")) is None

    rng = random.Random(3)
    fields = online._echo(ctx, shown)
    places = set()
    for _ in range(200):
        out = online._correct(ctx, fields, cursor, [], rng)
        assert set(out) <= {"ACSSTTE", "ACSZIPC"}
        if out.get("ACSZIPC") != b"99123":
            assert out["ACSZIPC"][2:] == b"123"
            places.add((out["ACSSTTE"] + out["ACSZIPC"][:2]).decode())
    assert places and places <= set(joined[1])


def _sent(name: str, area: bytes) -> str:
    text = "".join(f"\\x{b:02X}" if not 32 <= b < 127 else chr(b) for b in area)
    return f'SEND MAP map={name} mapset=COACTUP flags= from="{text}" resp=NORMAL'


@has_carddemo
def test_a_step_that_loses_the_form_is_none(update):
    task = 'task 1 CAUP COACTUPC aid=ENTER commarea=""'
    read = 'READ dataset=ACCTDAT ridfld="1" resp=NORMAL'

    def log(**shown: bytes) -> list[str]:
        return [task, read, _sent(*_screen(update, "ACSTTUS", **shown))]

    typed = {"ACSTTUS": b"Y", "OPNYEAR": b"2020", "OPNMON": b"13", "OPNDAY": b"1"}
    form = log(**typed)
    corrected = log(**{**typed, "OPNMON": b"12"})
    cleared = log(**dict.fromkeys(typed, b"*"))
    assert online._further(update, form, corrected)
    assert not online._further(update, form, cleared)
    lost = [e for e in corrected if e != read]
    assert not online._further(update, form, lost)


@has_carddemo
def test_nobody_types_into_a_protected_field(update):
    """X8: COACTUPC protects the account number once it has the account."""

    m = update.maps[0]
    name, area = _screen(update, "ACCTSID", ACCTSID=b"00000000011")
    f = next(f for f in m.fields if f.name == "ACCTSID")
    was = {}
    for a in (0, *b"A &H/-0"):  # DFHBMPRF, DFHBMPRO and DFHBMASK protect
        shown = area[: f.f] + bytes([a]) + area[f.f + 1 :]
        was[chr(a)] = online._protected((name, shown), f)
    assert [a for a, p in was.items() if p] == ["/", "-", "0"]
    assert not online._protected((name, b""), f)  # MAPONLY sends no data

    events = ['task 1 CAUP COACTUPC aid=ENTER commarea=""', _sent(name, shown)]
    parent = cics.Session({}, [cics.Input("CAUP", "ENTER")])
    rng = random.Random(5)
    went = [online.onward(update, parent, rng, "ebcdic", events) for _ in range(50)]
    assert {s.inputs[-1].fields.get("ACCTSID", b"00000000011") for s in went} == {
        b"00000000011"
    }

    values = online._Values(rng, "ebcdic", [])
    went = [online._retyped(update, (name, shown), [], values, rng) for _ in range(200)]
    kept = sum(fields.get("ACCTSID") == b"00000000011" for fields in went)
    assert 150 < kept < 200  # a tampered terminal, now and then

    # It checks the customer's country and protects that too: the record is
    # what has to change.
    name, area = _screen(update, "ACSCTRY", ACSCTRY=b"4X1")
    f = next(f for f in m.fields if f.name == "ACSCTRY")
    events[1] = _sent(name, area[: f.f] + b"/" + area[f.f + 1 :])
    customer = b"000000007".ljust(236) + b"4X1".ljust(264)
    form = {"ACSTTUS": b"Y", "ACSCTRY": b"4X1"}
    inputs = [cics.Input("CAUP", "ENTER"), cics.Input(None, "ENTER", form)]
    parent = cics.Session({"CUSTDAT": customer}, inputs)
    went = [online.onward(update, parent, rng, "ebcdic", events) for _ in range(50)]
    now = {s.datasets["CUSTDAT"] for s in went}
    assert len(now) > 5 and {len(c) for c in now} == {500}
    assert {c[:236] + c[239:] for c in now} == {customer[:236] + customer[239:]}
    for s in went:  # the form sent back showed what the record has
        shown = s.datasets["CUSTDAT"][236:239].rstrip()
        assert s.inputs[1].fields == {"ACSTTUS": b"Y", "ACSCTRY": shown}
    # "*" is what it shows for an empty one.
    data = {"CUSTDAT": b"9" * 236 + b"   " + b"9" * 261}
    value = online._amend(update, data, f, b"*", rng)
    assert value and data["CUSTDAT"][236:239].rstrip() == value


def test_a_session_found_its_records():
    """X8: its last READ of each file did, else it is about none."""

    read = 'READ dataset={} ridfld="1" {}resp={}'.format
    account, customer = read("ACCT", "", "NORMAL"), read("CUST", "update ", "NORMAL")
    missing = read("ACCT", "", "NOTFND")
    assert online._found([account, customer, account]) == 2
    assert online._found([missing, customer, account]) == 2
    assert online._found([account, customer, missing]) == 0
    assert online._found(["RECEIVE MAP map=M mapset=S resp=NORMAL"]) == 0

    task = 'task {} T P aid=ENTER commarea=""'.format
    assert online._just_read([task(1), account, "RETURN"])
    assert not online._just_read([task(1), account, "RETURN", task(2), "RETURN"])


@has_carddemo
def test_a_walk_replaces_what_was_typed_last(update):
    ctx = update
    shown = _screen(ctx, "ACSFNAM", ACSTTUS=b"Y", ACSFNAM=b"4NNA")
    events = ['task 1 CAUP COACTUPC aid=ENTER commarea=""', _sent(*shown)]
    typed = {"ACSTTUS": b"Y", "ACSFNAM": b"4NNA"}
    inputs = [cics.Input("CAUP", "ENTER"), cics.Input(None, "ENTER", typed)]
    parent = cics.Session({}, inputs)
    rng = random.Random(4)
    went = [online.onward(ctx, parent, rng, "ebcdic", events) for _ in range(100)]
    assert {len(s.inputs) for s in went} == {2, 3}
    assert all(s.inputs[-1].fields["ACSTTUS"] == b"Y" for s in went)
    assert {s.inputs[-1].aid for s in went} > {"ENTER"}  # a key now and then
    assert parent.inputs[1].fields == typed  # the parent is not changed

    # A key the screen names is pressed, with the form as it is shown.
    named = _screen(ctx, "ACSFNAM", ACSTTUS=b"Y", INFOMSG=b"Press F5 to save")
    events[1] = _sent(*named)
    went = [online.onward(ctx, parent, rng, "ebcdic", events) for _ in range(200)]
    saved = [s.inputs for s in went if s.inputs[-1].aid == "PF5" and len(s.inputs) == 3]
    assert len(saved) > 25
    assert sum(i[-1].fields == {"ACSTTUS": b"Y"} for i in saved) > 25


@has_carddemo
def test_a_subprogram_runs_on_what_its_callers_pass():
    """X8: CSUTLDTC, which only CICS programs CALL."""

    scanned = estate.load(CARDDEMO)
    spec = program.of(scanned, "CSUTLDTC")
    assert spec.subprogram and spec.online and not spec.blockers
    ctx = online.context(scanned, spec)
    assert [x.name for x in ctx.commarea] == [
        "LS-DATE",
        "LS-DATE-FORMAT",
        "LS-RESULT",
    ]
    assert "YYYY-MM-DD" in ctx.given[1] and not ctx.forms
    found = online.sessions(ctx, count=30, seed=2)
    items = [i.start[1] for s in found for i in s.inputs]
    assert {len(x) for x in items} == {100}
    assert sum(x[10:20] == b"YYYY-MM-DD" for x in items) > len(items) / 3
    assert any(x[4:5] == b"-" and x[:4].isdigit() for x in items)

    lib = online.lib_rs(spec)
    assert "ls_result: &mut [u8; 80]," in lib and "pub use generated" in lib
    caller = online.lib_rs(program.of(scanned, "COTRN02C"))
    assert "    csutldtc: csutldtc::Storage," in caller


@runs_carddemo
def test_exploring_the_sign_on_reaches_every_paragraph(signon, tmp_path):
    scanned, _, ctx = signon
    found = online.explore(scanned, ctx, tmp_path, budget=3000)
    assert found.report.complete, found.report.unentered
    assert found.report.covered >= 70


def test_what_is_displayed_is_compared():
    want = {"events": ["E"], "stdout": "RESP:12\n", "datasets": {}}
    same = cics.Outcome(["E"], {}, 0, b"", b"RESP:12\n")
    assert online.differences(want, same) == []
    (one,) = online.differences(want, cics.Outcome(["E"], {}, 0, b""))
    assert one == "DISPLAYed b'', cobc 'RESP:12\\n'"


# --------------------------------------------------------------------------
# X10: programs that LINK, on a small estate of two
# --------------------------------------------------------------------------

UPPER = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. UPPER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-RESP      PIC S9(8) COMP.
       LOCAL-STORAGE SECTION.
       01  LS-CODE      PIC X(4).
       01  LS-TIMES     PIC 9 VALUE 0.
       LINKAGE SECTION.
       01  DFHCOMMAREA.
           COPY AREA1.
       PROCEDURE DIVISION USING DFHCOMMAREA.
       MAIN-PARA.
           EXEC CICS HANDLE ABEND LABEL(ON-ABEND) END-EXEC
           ADD 1 TO LS-TIMES
           EXEC CICS LINK PROGRAM('LOWER   ') COMMAREA(DFHCOMMAREA)
                RESP(WS-RESP)
           END-EXEC
           IF WS-RESP NOT = DFHRESP(NORMAL)
              MOVE 'N' TO AR-FOUND
           END-IF
           DISPLAY 'TIMES ' LS-TIMES
           PERFORM GET-OUT.
       NEVER-HERE.
           EXIT.
       ON-ABEND.
           EXEC CICS ASSIGN ABCODE(LS-CODE) END-EXEC
           IF LS-CODE = 'LOWR'
              MOVE 'A' TO AR-FOUND
           END-IF
           PERFORM GET-OUT.
       GET-OUT.
           EXEC CICS RETURN END-EXEC.
"""

LOWER = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. LOWER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-RESP      PIC S9(8) COMP.
       01  WS-REC.
           05 REC-KEY   PIC 9(6).
           05 REC-NAME  PIC X(10).
       LINKAGE SECTION.
       01  DFHCOMMAREA.
           COPY AREA1.
       PROCEDURE DIVISION USING DFHCOMMAREA.
       MAIN-PARA.
           EXEC CICS READ FILE('NAMES') INTO(WS-REC)
                RIDFLD(AR-KEY) RESP(WS-RESP)
           END-EXEC
           IF WS-RESP = DFHRESP(NOTFND)
              MOVE 'N' TO AR-FOUND
              GOBACK
           END-IF
           IF WS-RESP NOT = DFHRESP(NORMAL)
              EXEC CICS ABEND ABCODE('LOWR') END-EXEC
           END-IF
           MOVE REC-NAME TO AR-NAME
           MOVE 'Y' TO AR-FOUND
           GOBACK.
"""

AREA1 = """\
           05 AR-KEY    PIC 9(6).
           05 AR-NAME   PIC X(10).
           05 AR-FOUND  PIC X.
           05 AR-PTR    POINTER.
"""

NAMES_CSD = """\
 DEFINE FILE(NAMES) GROUP(G) DSNAME(MY.NAMES) RECORDSIZE(16) KEYLENGTH(6)
        RECOVERY(BACKOUTONLY)
 DEFINE PROGRAM(ELSE1) GROUP(G)
"""

NAMES_JCL = """\
//DEFINE   JOB
//STEP     EXEC PGM=IDCAMS
//SYSIN    DD *
 DEFINE CLUSTER (NAME(@HLQ@.NAMES) INDEXED KEYS(6 0) RECORDSIZE(16 16))
/*
"""


@pytest.fixture(scope="module")
def pair(tmp_path_factory):
    root = tmp_path_factory.mktemp("pair")
    for name, text in {
        "cbl/UPPER.cbl": UPPER,
        "cbl/LOWER.cbl": LOWER,
        "cpy/AREA1.cpy": AREA1,
        "csd/NAMES.csd": NAMES_CSD,
        "jcl/DEFINE.jcl": NAMES_JCL,
    }.items():
        (root / name).parent.mkdir(exist_ok=True)
        (root / name).write_text(text)
    return estate.load(root)


def test_a_program_that_links_runs_the_other_in_its_sessions(pair):
    upper, lower = program.of(pair, "UPPER"), program.of(pair, "LOWER")
    assert upper.blockers == lower.blockers == []
    assert upper.links == ["LOWER"] and lower.links == []
    # Neither has a transaction: both give the commarea back.
    assert upper.given_back and lower.given_back
    ctx = online.context(pair, upper)
    # LOWER's file is there, and it is what fails; UPPER's exit knows LOWR.
    assert list(ctx.datasets) == ["NAMES"]
    assert ctx.region.files["NAMES"].recoverable
    assert "READ" in ctx.faults and "ABEND LOWR" in ctx.faults["LINK"]
    # What a session gets LOWER to do guides the exploration of UPPER.
    assert online.traced_files(pair, upper) == {
        "UPPER.cbl": "cbl/UPPER.cbl",
        "LOWER.cbl": "cbl/LOWER.cbl",
        "AREA1.cpy": "cpy/AREA1.cpy",
    }
    lib, main = online.lib_rs(upper), online.main_rs(upper, "upper")
    assert 'program.cics.returned(b"UPPER", 0, given_back);' in lib
    assert '("LOWER", lower::run),' in main
    brief = online.brief_md(upper)
    assert "The programs it LINKs to" in brief and "`lower` (LOWER)" in brief
    assert "The programs it LINKs to" not in online.brief_md(lower)


def test_a_program_is_blocked_by_what_blocks_the_one_it_links_to(tmp_path):
    for name, text in {
        "cbl/UPPER.cbl": UPPER,
        "cbl/LOWER.cbl": LOWER.replace("GOBACK.", "CALL 'NOSUCH' GOBACK."),
        "cpy/AREA1.cpy": AREA1,
    }.items():
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text(text)
    found = program.load(tmp_path, "UPPER").blockers
    assert any(b.startswith("LINK LOWER: CALL NOSUCH") for b in found)


def test_a_comparison_of_an_items_first_bytes_counts():
    """CBSA's CREACC knows its account types only by those."""

    text = "IF X OF A(1:3) = 'ISA' OR 'LON' OR Y(I) = 'B' OR X(2:1) = 'Q' GOBACK."
    tokens = estate.tokenize(f"           {text}\n", "x")
    found = program.compared_literals(tokens, [], ["X", "Y"])
    assert found == {"X": ["ISA", "LON"], "Y": ["B"]}


def test_what_was_looked_for_in_vain_is_supplied(pair):
    ctx = online.context(pair, program.of(pair, "UPPER"))
    values = online._Values(random.Random(1), "ebcdic", ctx.spec.literals)
    miss = 'READ dataset=NAMES ridfld="000042" into="" resp=NOTFND'
    hit = 'READ dataset=NAMES ridfld="000043" into="" resp=NORMAL'
    asked = online._asked(ctx, [miss, hit])
    assert asked == [("NAMES", {"": b"000042"})]
    held = {"NAMES": b"000050" + b"x" * 10}
    online._supply(ctx, held, asked[0], values, random.Random(1))
    assert len(held["NAMES"]) == 32 and held["NAMES"].startswith(b"000042")


def test_a_failure_is_mostly_of_a_command_the_session_gave(pair):
    ctx = online.context(pair, program.of(pair, "UPPER"))
    events = ["LINK program=LOWER", "READ dataset=NAMES", "RETURN"]
    rng = random.Random(4)
    made = [f for _ in range(300) for f in online._failures(ctx, rng, events)]
    assert {command for command, _, _ in made} == {"LINK", "READ"}
    assert sum(n == 1 for _, n, _ in made) > len(made) / 2
    assert {how for command, _, how in made if command == "READ"} >= {"IOERR"}


@has_carddemo
def test_a_command_the_program_does_not_check_fails_too(signon):
    """X12: that a program has no RESP on a command is no reason to spare it."""

    _, _, ctx = signon
    assert {"RETURN", "SEND", "READ"} <= set(ctx.faults)
    # Exploring looks for code the program has for a failure.
    assert "READ" in ctx.handled and "RETURN" not in ctx.handled


@has_carddemo
def test_a_handled_condition_can_come_from_any_command():
    """COADM01C handles PGMIDERR for its XCTL; a SEND that fails with it goes
    to the same label. Its RECEIVE has a RESP and does not."""

    scanned = estate.load(CARDDEMO)
    ctx = online.context(scanned, program.of(scanned, "COADM01C"))
    assert "PGMIDERR" in ctx.handled["SEND"] and "PGMIDERR" in ctx.handled["RETURN"]
    assert "PGMIDERR" not in ctx.faults["RECEIVE"]


def test_a_place_is_a_command_without_its_data():
    same = [
        'READ dataset=USRSEC ridfld="A\\"1" resp=NOTFND',
        'READ dataset=USRSEC ridfld="B2" resp=NOTFND',
    ]
    assert len({online._command(e) for e in same}) == 1
    row = 'SQL FETCH C-1 "0759" 9.15 "2022-07-19" -436 sqlcode=0'
    other = 'SQL FETCH C-1 "07" 878.38 "2023-07-19" 0 sqlcode=0'
    assert online._command(row).split() == online._command(other).split()
    assert online._command(row).split() == ["SQL", "FETCH", "C-1", "sqlcode=0"]
    got = "GET CONTAINER container=CIPA channel=REPLY0000000000{} resp=NORMAL"
    assert online._command(got.format(1)) == online._command(got.format(7))
    assert "CIPA channel=REPLY" in online._command(got.format(1))
    end = "SQL FETCH C-1 sqlcode=-904"
    assert online._command(end) == end
    assert online._command('task 12 CC00 COSGN00C aid=PF3 commarea=""') == "task"


@has_carddemo
def test_each_command_fails_once_where_the_original_gives_it(signon):
    _, _, ctx = signon
    sent = 'SEND MAP map=COSGN0A mapset=COSGN00 flags=ERASE from="{}" resp=NORMAL'
    back = 'RETURN transid="CC00" commarea="{}"'
    logs = [
        ["task 1", sent.format("a"), back.format("a"), "GOBACK"]
        + ["task 2", 'READ dataset=USRSEC ridfld="A" resp=NOTFND']
        + [sent.format("b"), back.format("b"), "GOBACK"],
        ["task 1", sent.format("c"), back.format("c"), "GOBACK"],
        ["task 1", "RETURN", "GOBACK"],  # no TRANSID: nothing to fail
    ]
    big = cics.Session({"USRSEC": b"x" * 80}, [cics.Input(None)] * 2)
    small = cics.Session({}, [cics.Input(None)])
    made = online.failed(ctx, [big, small, small], logs, random.Random(1))
    # After the task's start both sessions send; the smaller one is taken.
    # What each command follows makes it another: 2 SENDs, 1 READ, 1 RETURN.
    assert [(s.datasets != {}, s.faults[0][:2]) for s in made] == [
        (False, ("SEND", 1)),
        (False, ("RETURN", 1)),
        (True, ("READ", 1)),
        (True, ("SEND", 2)),
    ]
    assert all(s.faults[0][2] in ctx.faults[s.faults[0][0]] for s in made)
    # On top of what fails in it already.
    before = online.replace(small, faults=[("SEND", 1, "INVREQ")])
    (again,) = online.failed(ctx, [before], logs[1:2], random.Random(1))
    assert [f[:2] for f in again.faults] == [("RETURN", 1), ("SEND", 1)]


@pytest.mark.skipif(
    not _have("cobc") or not _have("cargo"), reason="cobc or cargo missing"
)
def test_a_link_under_the_model(pair, tmp_path):
    """The commarea comes back, an abend below goes to the exit above, and
    LOCAL-STORAGE is fresh in each run."""

    ctx = online.context(pair, program.of(pair, "UPPER"))
    b = cics.build(pair, ["UPPER"], tmp_path / "build", "ebcdic")
    assert b.programs == ["UPPER", "LOWER"]
    names = b"000042" + b"Ada       "

    def run(name: str, key: bytes, *faults) -> tuple[bytes, list[str]]:
        start = ("UPPER", key + b" " * 11 + bytes(8))
        s = cics.Session({"NAMES": names}, [cics.Input(None, start=start)] * 2)
        s.faults = list(faults)
        out = cics.run(b, ctx.region, s, tmp_path / name)
        assert out.exit_code == 0, out.stderr
        assert set(out.stdout.split(b"\n")) <= {b"TIMES 1", b""}
        return out.events

    def found(events: list[str]) -> list[str]:
        back = [e for e in events if e.startswith("UPPER returned")]
        return [e.split('"')[1][16:17] for e in back]

    assert found(run("there", b"000042")) == ["Y", "Y"]
    assert found(run("not", b"000043")) == ["N", "N"]
    assert found(run("ioerr", b"000042", ("READ", 1, "IOERR"))) == ["A", "Y"]
    assert found(run("gone", b"000042", ("LINK", 2, "PGMIDERR"))) == ["Y", "N"]
    assert found(run("abend", b"000042", ("LINK", 1, "ABEND LOWR"))) == ["A", "Y"]


def test_a_fields_first_word_is_compared():
    """X11: CBSA's BNK1DCS checks the title a customer's name begins with."""

    text = """
           MOVE NAMEI TO WS-NAME
           UNSTRING WS-NAME DELIMITED BY SPACE INTO WS-TITLE
           EVALUATE WS-TITLE WHEN 'Mr  ' CONTINUE WHEN 'Lady' CONTINUE
           END-EVALUATE. MOVE A TO B.
    """
    tokens = estate.tokenize(text, "x")
    found = program.compared_literals(tokens, [], ["NAMEI"], moves=2)
    assert found == {"NAMEI": ["Mr  ", "Lady"]}


@pytest.mark.skipif(
    not (scaffold.ESTATES["cbsa"].root / "src").is_dir(), reason="CBSA missing"
)
def test_each_number_passed_is_once_something_that_is_none():
    """X13: XFRFUN's caller sees what a comparison does to such an amount."""

    scanned = estate.load(scaffold.ESTATES["cbsa"].root)
    ctx = online.context(scanned, program.of(scanned, "XFRFUN"))
    area = b"0000000198765400000002987654" + b"00000000100{" * 5 + b"0N"
    start = cics.Input(None, start=("XFRFUN", area))
    session = cics.Session({}, [start])
    faulty = cics.Session({}, [start], faults=[("LINK", 1, "INVREQ")])
    uses = online._uses(scanned.program("XFRFUN"), ctx.spec)
    compared = next(s for s in uses["COMM-AMT"] if s[1] == 289)
    ran = {compared: [1, 2]}  # the first does not get to it
    idle = cics.Session({}, [cics.Input(None)])
    made = online.odd(ctx, [idle, session, faulty], ran, uses, random.Random(1))
    assert not any(s.faults for s in made)
    areas = [s.inputs[0].start[1] for s in made]
    short = [a for a in areas if len(a) < len(area)]
    assert b"" in short and len(short) == 2
    changed = [
        [n for n in range(90) if a[n] != area[n]] for a in areas if len(a) == len(area)
    ]
    # The amount in each of four ways, the numbers it only sets in one.
    amount = [at for at in changed if at and 28 <= at[0] < 40]
    assert len(changed) == 8 + 4 and len(amount) == 4
    assert amount.count([39]) == 2 and [28] in amount


@has_carddemo
def test_a_packed_number_passed_is_once_something_that_is_none():
    """X14: COPAUS2C computes with a time another program packed."""

    scanned = estate.load(CARDDEMO)
    ctx = online.context(scanned, program.of(scanned, "COPAUS2C"))
    [layout] = ctx.commarea
    time = next(x for x in online._numbers(layout) if x.base == "PA-AUTH-TIME-9C")
    rng = random.Random(1)
    whole, sign, byte = online._odd(time, b"\x01\x23\x45\x67\x8c", rng)
    assert len(set(whole)) == 1 and len(whole) == 5
    assert sign[:4] == b"\x01\x23\x45\x67" and sign[4] >> 4 == 8
    assert sum(a != b for a, b in zip(byte, b"\x01\x23\x45\x67\x8c", strict=True)) == 1


# ------------------------------------------------- a change that fixes a defect


def _saved(written: bytes, commarea: bytes, said: str = "") -> dict:
    """A session that rewrites record K1, whose item A (bytes 2-4) holds 123."""

    def show(b: bytes) -> str:
        return "".join(chr(c) if 32 <= c < 127 else f"\\x{c:02X}" for c in b)

    return {
        "name": "s",
        "session": "now 2022 7 19 1 2 3\ndataset F 6 0 2 F.IMG\n",
        "images": {"F": "K1123xK2456y"},
        "events": [
            'READ dataset=F ridfld="K1" update resp=NORMAL',
            f'REWRITE dataset=F from="{show(written)}" resp=NORMAL',
            f'RETURN transid="T" commarea="{show(commarea)}"',
        ],
        "stdout": said,
        "datasets": {"F": (written + b"K2456y").decode("latin-1")},
    }


def _fix_checks(was, now, never=None):
    items = [SimpleNamespace(name="A", offset=2, length=3)]
    ctx = SimpleNamespace(datasets={"F": SimpleNamespace(fields=lambda: items)})
    patch = {"keeps": {"file": "F", "item": "A"}} if never is None else {"never": never}
    return [c.mark for c in online.fix_checks(ctx, patch, was, now)]


def test_a_fix_keeps_the_item_and_changes_nothing_else():
    lost, kept = _saved(b"K1   z", b"..   \0"), _saved(b"K1123z", b"..123\0")
    assert _fix_checks([lost], [kept]) == ["pass", "pass"]
    # Another item changed with it, in the file or in what it passes on.
    assert _fix_checks([lost], [_saved(b"K1123w", b"..123\0")]) == ["pass", "FAIL"]
    assert _fix_checks([lost], [_saved(b"K1123z", b"!.123\0")]) == ["pass", "FAIL"]
    assert _fix_checks([lost], [_saved(b"K1123z", b"..123\0", said="hi")])[1] == "FAIL"
    # It still loses it, or writes another value.
    assert _fix_checks([lost], [lost])[0] == "FAIL"
    assert _fix_checks([lost], [_saved(b"K1999z", b"..999\0")])[0] == "FAIL"
    # The original never lost it, so there is nothing to fix.
    assert _fix_checks([kept], [kept]) == ["FAIL", "pass"]
    # The file has records of another length in this session.
    short = {"session": "dataset F 5 0 2 F.IMG\n", "images": {"F": "K1123K2456"}}
    assert _fix_checks([lost | short], [kept | short]) == ["pass", "pass"]
    # A session only one of them finishes.
    assert _fix_checks([lost, kept | {"name": "t"}], [kept])[1] == "FAIL"


def _does(*events: str, typed: str = "", name: str = "s") -> dict:
    return {
        "name": name,
        "session": f"input T1 ENTER\ntype AMT {typed.encode().hex()}\ninput T1 PF3\n",
        "images": {},
        "events": list(events),
        "stdout": "",
        "datasets": {},
    }


def test_what_a_session_must_never_do():
    paid = {"after": "READ .* resp=NOTFND", "then": "^WRITE", "unless": "ROLLBACK"}
    lookup, write = "READ dataset=X resp=NOTFND", "WRITE dataset=T resp=NORMAL"
    task = "task 1 T1 P aid=ENTER"
    assert online.broken(_does(task, lookup, "SEND", write), paid) == 2
    assert online.broken(_does(task, lookup, "SYNCPOINT ROLLBACK", write), paid) is None
    assert (
        online.broken(_does(task, lookup, "task 2 T1 P aid=PF3", write), paid) is None
    )
    assert online.broken(_does(task, write, lookup), paid) is None
    decimals = {"after": r'typed AMT="\d+\.\d{3}', "then": "^WRITE"}
    assert online.broken(_does(task, write, typed="1.239"), decimals) == 1
    assert online.broken(_does(task, write, typed="1.23"), decimals) is None
    short = _does(task, write, typed="1.239")
    short["session"] = "field M AMT 1 2 3 4\n" + short["session"]
    assert online.broken(short, decimals) is None  # the field has four characters
    # A task the program starts has a number, and is no input.
    child = [f"task 2 T2 C {how}" for how in ("started", "ended")]
    later = _does(task, *child, task.replace("1", "3", 1), write)
    later["session"] = "input T1 ENTER\n" + _does(typed="1.239")["session"]
    assert online.broken(later, decimals) == 4


def test_what_must_never_follow_may_name_what_came_before():
    lost = {"after": 'got="(?P<it>.{2})', "then": '^RETURN "(?!{it})'}
    assert online.broken(_does('got="a."', 'RETURN "a."'), lost) is None
    assert online.broken(_does('got="a."', 'RETURN "ab"'), lost) == 1


def test_a_fix_may_part_only_where_the_defect_shows():
    never = [{"after": "NOTFND", "then": "^WRITE"}]
    task, no, write = "task 1 T1 P aid=ENTER", "READ resp=NOTFND", "WRITE resp=NORMAL"
    bad, good = _does(task, no, write, "RETURN"), _does(task, no, "RETURN")
    assert _fix_checks([bad], [good], never) == ["pass", "pass"]
    assert _fix_checks([bad], [bad], never)[0] == "FAIL"
    # It parts before the defect shows, or in a session that does not show it.
    early = _does(task, "ASKTIME", no, "RETURN")
    assert _fix_checks([bad], [early], never)[1] == "FAIL"
    calm, other = _does(task, "RETURN", name="t"), _does(task, "SEND", name="t")
    assert _fix_checks([bad, calm], [good, other], never)[1] == "FAIL"
    # One of the defects it names is in no session.
    more = [*never, {"then": "^DELETE"}]
    assert _fix_checks([bad], [good], more)[0] == "FAIL"


def test_a_fix_can_be_judged_by_a_file_of_its_own(tmp_path):
    """A defect a pattern cannot say, one that ``normal`` leaves out of the
    comparison, and sessions the original never ends."""

    check = tmp_path / "X.check.py"
    check.write_text(
        "import re\n"
        "DEFECTS = ('two sends', 'a long reply')\n"
        "def defects(g):\n"
        "    ends = [n for n, e in enumerate(g['events']) if e == 'SEND']\n"
        "    out = {'two sends': ends[1]} if len(ends) > 1 else {}\n"
        "    if any(e.endswith('length=64') for e in g['events']):\n"
        "        out['a long reply'] = None\n"
        "    return out\n"
        "def normal(event):\n"
        "    return re.sub('length=6[34]', 'length', event)\n"
    )

    def marks(was, now, cut=(), ends=None, **more):
        patch = {"ends": ends} if ends else {}
        found = online.fix_checks(None, patch, was, now, [check], cut, **more)
        return [c.mark for c in found]

    long, short = "MQPUT length=64", "MQPUT length=63"
    bad, good = _does(long, "SEND", "SEND"), _does(short, "SEND", "RETURN")
    assert marks([bad], [good]) == ["pass", "pass"]
    assert marks([bad], [bad])[0] == "FAIL"
    # Only the reply was long: the rest must still be the same.
    lone = _does(long, "RETURN", name="t")
    same, other = (_does(short, x, name="t") for x in ("RETURN", "SEND"))
    assert marks([bad, lone], [good, same]) == ["pass", "pass"]
    assert marks([bad, lone], [good, other]) == ["pass", "FAIL"]
    # One kind of the two shows; that is enough only if not all are asked for.
    assert marks([lone], [same]) == ["FAIL", "pass"]
    assert marks([lone], [same], every=False) == ["pass", "pass"]
    # The original does not end "u".
    ended = _does(short, "RETURN", name="u")
    assert marks([bad], [good, ended], ["u"], "never ends") == ["pass", "pass"]
    assert marks([bad], [good, ended], ["u"]) == ["pass", "FAIL"]
    assert marks([bad], [good], ["u"], "never ends")[0] == "FAIL"


def test_a_swap_may_share_bytes_with_what_it_replaces():
    pairs = {(b"100", b"123")}
    assert online._swapped(b"a100b100", b"a123b100", pairs)
    assert not online._swapped(b"a100b100", b"a123b101", pairs)
    assert not online._swapped(b"a100", b"a1230", pairs)
