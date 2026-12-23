"""X1: sessions, exploration and the scaffold for online (CICS) programs."""

from __future__ import annotations

import random
import shutil
from pathlib import Path

import pytest

from cobcrab import cics, cobc, estate, online, program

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
    assert '&[("ONLINE", online::run)]' in online.main_rs(spec, "online")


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
    assert set(ctx.compared["CRDSTCD"]) >= {"*", "Y", "N"}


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
