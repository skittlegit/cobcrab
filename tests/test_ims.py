"""X18: DBDs, PSBs and EXEC DLI, an IMS database's images, and programs under
the model of IMS (``rust/cobol-ims``, whose own tests are the model's)."""

from __future__ import annotations

import random
import shutil

import pytest

from cobcrab import (
    changes,
    cobc,
    estate,
    gate,
    ims,
    online,
    oracle,
    program,
    scaffold,
)

DBD = """\
* a shop's orders, by customer
      DBD     NAME=SHOPDB,ACCESS=(HIDAM,VSAM)
DS01  DATASET DD1=SHOPDD,SIZE=(4096)
      SEGM    NAME=BUYER,PARENT=0,BYTES=8,                             C
               RULES=(,HERE)
      FIELD   NAME=(BUYERNO,SEQ,U),START=3,BYTES=2,TYPE=C
      SEGM    NAME=ORDER,PARENT=((BUYER,SNGL)),BYTES=(6)
      FIELD   NAME=(ORDERNO,SEQ,U),START=1,BYTES=3,TYPE=C
      DBDGEN
"""

LIST = """\
      DBD     NAME=SHOPLIST,ACCESS=(GSAM,BSAM)
      DATASET DD1=LISTIN,DD2=LISTOUT,RECFM=F,RECORD=8
      DBDGEN
"""

PSB = """\
      PCB     TYPE=DB,DBDNAME=SHOPDB,PROCOPT=AP,KEYLEN=5
      SENSEG  NAME=BUYER,PARENT=0
      PCB     TYPE=GSAM,DBDNAME=SHOPLIST,PROCOPT=LS
      PSBGEN  LANG=COBOL,PSBNAME=SHOPPSB
"""

JCL = """\
//SHOP     JOB (1)
//STEP1    EXEC PGM=DFSRRC00,PARM='BMP,SHOPPER,SHOPPSB'
//SYSPRINT DD SYSOUT=*
"""

# It lists each buyer's orders, deletes those of nothing, and commits.
PROGRAM = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. SHOPPER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-WANTED            PIC X(2) VALUE 'B2'.
       01  BUYER-REC.
           05  FILLER           PIC X(2).
           05  BUYER-NO         PIC X(2).
           05  BUYER-NAME       PIC X(4).
       01  ORDER-REC.
           05  ORDER-NO         PIC X(3).
           05  ORDER-WHAT       PIC X(3).
       LINKAGE SECTION.
       01  IO-PCB               PIC X(12).
       01  DB-PCB               PIC X(41).
       PROCEDURE DIVISION USING IO-PCB DB-PCB.
           EXEC DLI GU USING PCB(2)
                SEGMENT(BUYER) INTO(BUYER-REC)
                WHERE (BUYERNO = WS-WANTED)
           END-EXEC
           DISPLAY DIBSTAT ' ' BUYER-NO ' ' BUYER-NAME
           PERFORM UNTIL DIBSTAT NOT = SPACES
              EXEC DLI GNP USING PCB(2)
                   SEGMENT(ORDER) INTO(ORDER-REC)
              END-EXEC
              DISPLAY DIBSTAT ' ' ORDER-NO ' ' ORDER-WHAT
              IF DIBSTAT = SPACES AND ORDER-WHAT = SPACES
                 EXEC DLI DLET USING PCB(2)
                      SEGMENT(ORDER) FROM(ORDER-REC)
                 END-EXEC
              END-IF
           END-PERFORM
           EXEC DLI CHKP ID(WS-WANTED) END-EXEC
           DISPLAY DIBSTAT
           GOBACK.
"""

ORDERS = {
    "BUYER": b"  A1Anna  B2Bill",
    "ORDER": b"A1001penB2001cupB2002   B2003tea",
}


@pytest.fixture
def shop(tmp_path):
    for name, text in {
        "cbl/SHOPPER.cbl": PROGRAM,
        "ims/SHOPDB.dbd": DBD,
        "ims/SHOPLIST.dbd": LIST,
        "ims/SHOPPSB.psb": PSB,
        "jcl/SHOP.jcl": JCL,
    }.items():
        path = tmp_path / "shop" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="latin-1", newline="\n")
    return tmp_path / "shop"


def _prepared(root) -> ims.Prepared:
    scanned = estate.load(root)
    (p,) = scanned.programs
    return ims.prepare(scanned, p)


def test_macros_go_on_past_column_71_and_end_at_a_blank():
    found = ims.macros(DBD)
    assert [m.name for m in found] == [
        "DBD", "DATASET", "SEGM", "FIELD", "SEGM", "FIELD", "DBDGEN",
    ]  # fmt: skip
    assert found[2].operands == {
        "NAME": "BUYER",
        "PARENT": "0",
        "BYTES": "8",
        "RULES": "(,HERE)",
    }
    assert found[2].line == 4 and found[3].line == 6


def test_the_region_its_pcbs_and_database_come_from_the_estate(shop):
    prepared = _prepared(shop)
    assert prepared.definition.splitlines() == [
        "region bmp",
        "segment BUYER 8 BUYERNO 2 2",
        "segment ORDER 6 ORDERNO 0 3",
        "pcb io",
        "pcb db SHOPDB AP",
        "pcb gsam SHOPLIST LS LISTOUT 8",
    ]
    assert prepared.records == {"BUYER": "BUYER-REC", "ORDER": "ORDER-REC"}
    order = prepared.layouts["ORDER"]
    assert [(i.name, i.offset, i.length) for i in order.root.children] == [
        ("BUYER-NO", 0, 2),
        ("ORDER-REC", 2, 6),
    ]
    assert order.length == 8


def test_a_dli_region_has_no_io_pcb_unless_the_psb_asks(shop):
    jcl = shop / "jcl/SHOP.jcl"
    jcl.write_text(JCL.replace("BMP", "DLI"), encoding="ascii", newline="\n")
    assert [p.kind for p in _prepared(shop).pcbs] == ["db", "gsam"]
    psb = shop / "ims/SHOPPSB.psb"
    text = PSB.replace("PSBGEN  ", "PSBGEN  CMPAT=YES,")
    psb.write_text(text, encoding="ascii", newline="\n")
    assert [p.kind for p in _prepared(shop).pcbs] == ["io", "db", "gsam"]


def test_the_translation_keeps_every_line_where_it_was(shop):
    prepared = _prepared(shop)
    was, now = PROGRAM.splitlines(), prepared.source.splitlines()
    assert len(was) == len(now)
    for a, b in zip(was, now, strict=True):
        if "DISPLAY" in a or "PERFORM" in a or "GOBACK" in a:
            assert a.rstrip() == b.rstrip()
    assert prepared.table == [
        "SHOPPER 0001\tGU\tPCB='2'\tSEGMENT='BUYER'\tINTO=@0\tWHERE=@2",
        "SHOPPER 0002\tGNP\tPCB='2'\tSEGMENT='ORDER'\tINTO=@0",
        "SHOPPER 0003\tDLET\tPCB='2'\tSEGMENT='ORDER'\tFROM=@0",
        "SHOPPER 0004\tCHKP\tID=@0",
    ]
    assert prepared.calls == [
        ("GU", True),
        ("GNP", True),
        ("DLET", True),
        ("CHKP", True),
    ]


@pytest.mark.parametrize(
    ("was", "now", "why"),
    [
        ("GU USING", "GHU USING", "EXEC DLI GHU"),
        ("SEGMENT(BUYER)", "SEGMENT(SELLER)", "SEGMENT\\(SELLER\\)"),
        ("(BUYERNO = WS", "(NAME = WS", "not its key"),
        ("(BUYERNO = WS", "(BUYERNO < WS", "not its key"),
        ("(ORDER) INTO", "(ORDER) WHERE (ORDERNO > WS-WANTED) INTO", "GU of the root"),
        ("INTO(ORDER-REC)", "INTO(BUYER-REC)", "no record of SHOPPER"),
        ("USING IO-PCB DB-PCB", "USING IO-PCB DB-PCB A B", "USING 4 PCBs"),
    ],
)
def test_dli_the_model_lacks_is_an_error(shop, was, now, why):
    assert was in PROGRAM
    path = shop / "cbl/SHOPPER.cbl"
    path.write_text(PROGRAM.replace(was, now, 1), encoding="ascii", newline="\n")
    with pytest.raises(ims.ImsError, match=why):
        _prepared(shop)


def test_a_gu_may_ask_for_the_first_root_past_a_key(shop):
    path = shop / "cbl/SHOPPER.cbl"
    text = PROGRAM.replace("BUYERNO = WS", "BUYERNO > WS")
    path.write_text(text, encoding="ascii", newline="\n")
    assert _prepared(shop).table[0].endswith("\tINTO=@0\tPAST=@2")


def test_a_key_that_is_not_unique_is_an_error(shop):
    dbd = shop / "ims/SHOPDB.dbd"
    dbd.write_text(DBD.replace("(ORDERNO,SEQ,U)", "(ORDERNO,SEQ,M)"), "ascii")
    with pytest.raises(ims.ImsError, match="not unique"):
        _prepared(shop)


def test_an_order_without_its_buyer_cannot_be(shop):
    lost = ORDERS | {"ORDER": ORDERS["ORDER"] + b"C3001pie", "OTHER": b"x"}
    assert ims.possible(_prepared(shop), lost) == ORDERS | {"OTHER": b"x"}


def test_a_call_fails_as_its_kind_can(shop):
    prepared, rng = _prepared(shop), random.Random(1)
    said = {ims.faults(rng, prepared).decode("ascii") for _ in range(400)}
    seen = {(line.split()[0], line.split()[2]) for line in said}
    assert {s for call, s in seen if call == "CHKP"} == {"FH", "AO"}
    assert {s for call, s in seen if call == "GNP"} == {"BA", "FH", "AO"}


def _unload(rows: list[tuple[str, bytes]]) -> bytes:
    """As IMS's HD unload writes it: a header, the segments, a trailer."""

    out = b"\x00\x20\x00\x00" + bytes(28)
    for name, data in rows:
        lengths = (35).to_bytes(2, "big") + len(data).to_bytes(2, "big")
        head = bytes(2) + lengths + name.ljust(8).encode("cp037") + bytes(21)
        record = head + data
        record += bytes(len(record) % 2)
        out += (len(record) + 4).to_bytes(2, "big") + bytes(2) + record
    return out + b"\x00\x20\x00\x00" + bytes(28)


def test_an_unload_gives_the_segments_back(shop):
    segments = _prepared(shop).segments
    rows = [
        ("BUYER", b"  A1Anna"),
        ("ORDER", b"001pen"),
        ("BUYER", b"  B2Bill"),
        ("ORDER", b"001cup"),
        ("ORDER", b"002   "),
        ("ORDER", b"003tea"),
    ]
    assert ims.unloaded(_unload(rows), segments) == ORDERS
    assert ims.unloaded(b"  A1Anna", segments) is None
    assert ims.unloaded(_unload(rows)[:-30], segments) is None


def _needs_cobc():
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        pytest.skip("cobc missing")


needs_cargo = pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo missing")


@needs_cargo
def test_a_program_runs_on_the_model(shop, tmp_path):
    _needs_cobc()
    spec = program.load(shop, "SHOPPER")
    assert spec.blockers == []
    build = oracle.build(spec, shop, tmp_path / "build")
    run = oracle.run(build, dict(ORDERS), tmp_path / "all")
    assert run.stdout.decode().splitlines() == [
        "   B2 Bill",
        "   001 cup",
        "   002    ",
        "   003 tea",
        "GE 003 tea",
        "  ",
    ]
    assert run.outputs["BUYER"] == ORDERS["BUYER"]
    assert run.outputs["ORDER"] == b"A1001penB2001cupB2003tea"
    # An I/O error at the checkpoint ends it, and backs out what it deleted.
    failing = ORDERS | {ims.FAULTS: b"CHKP 1 AO\n"}
    run = oracle.run(build, failing, tmp_path / "failing")
    assert run.stdout.decode().splitlines()[-1] == "GE 003 tea"
    assert run.exit_code != 0
    assert run.outputs["ORDER"] == ORDERS["ORDER"]


# --------------------------------------------------------------------------
# CardDemo's programs
# --------------------------------------------------------------------------

needs_corpus = pytest.mark.skipif(
    not (scaffold.CARDDEMO / "app-authorization-ims-db2-mq").is_dir(),
    reason="CardDemo corpus missing (scripts/fetch_corpora.sh)",
)
BATCH = ("CBPAUP0C", "DBUNLDGS", "PAUDBLOD", "PAUDBUNL")


@pytest.fixture(scope="module")
def carddemo():
    return estate.load(scaffold.CARDDEMO)


@needs_corpus
def test_carddemos_dli_batch_programs_have_no_blockers(carddemo):
    for name in BATCH:
        spec = program.of(carddemo, name)
        assert spec.blockers == [], name
        assert spec.ims is not None
        assert [s.name for s in spec.ims.segments] == ["PAUTSUM0", "PAUTDTL1"]


@needs_corpus
def test_carddemo_has_its_own_database(carddemo):
    files, notes = gate._own_database(program.of(carddemo, "PAUDBUNL"), carddemo)
    assert notes and "IMSDATA" in notes[0]
    roots = len(files["PAUTSUM0"]) // 100
    assert roots and len(files["PAUTSUM0"]) % 100 == 0
    assert files["PAUTDTL1"] and len(files["PAUTDTL1"]) % 206 == 0
    accounts = [files["PAUTSUM0"][i : i + 6] for i in range(0, 100 * roots, 100)]
    assert accounts[0] == b"\0\0\0\0\0\x1c" and accounts == sorted(accounts)
    # Every dependent has its root: the reader kept them together.
    spec = program.of(carddemo, "PAUDBUNL")
    assert ims.possible(spec.ims, files) == files


@needs_corpus
@needs_cargo
def test_what_one_unloads_the_other_loads(carddemo, tmp_path):
    """CardDemo's own database through PAUDBUNL's files and PAUDBLOD is the
    same database: two programs, one model, and nobody's port. All but its last
    root: that account is blanks, and PAUDBUNL passes over one that is not a
    number."""

    _needs_cobc()
    unload = program.of(carddemo, "PAUDBUNL")
    files, _ = gate._own_database(unload, carddemo)
    build = oracle.build(unload, scaffold.CARDDEMO, tmp_path / "unload")
    out = oracle.run(build, dict(files), tmp_path / "unloaded").outputs
    load = program.of(carddemo, "PAUDBLOD")
    build = oracle.build(load, scaffold.CARDDEMO, tmp_path / "load")
    given = {
        "PAUTSUM0": b"",
        "PAUTDTL1": b"",
        "INFILE1": out["OUTFIL1"],
        "INFILE2": out["OUTFIL2"],
    }
    run = oracle.run(build, given, tmp_path / "loaded")
    assert run.exit_code == 0
    roots, junk = files["PAUTSUM0"][:-100], files["PAUTSUM0"][-100:]
    assert junk[:6] == b"\x40" * 6
    assert run.outputs["PAUTSUM0"] == roots
    assert run.outputs["PAUTDTL1"] == files["PAUTDTL1"]


@needs_corpus
@needs_cargo
@pytest.mark.parametrize(
    ("name", "files_to"),
    [("PAUDBUNL", ("OUTFIL1", "OUTFIL2")), ("DBUNLDGS", ("PASFILOP", "PADFILOP"))],
)
def test_the_fixed_unloads_lose_nothing(carddemo, tmp_path, name, files_to):
    """X21: with their fixes both unloads give back all of CardDemo's own database,
    the account of blanks too, through PAUDBLOD with its fix."""

    _needs_cobc()

    def patched(program_name):
        change = changes.load(changes.CHANGES / "carddemo" / f"{program_name}.json")
        base = changes.baseline(change, scaffold.CARDDEMO, tmp_path / program_name)
        spec = program.load(base, program_name)
        return spec, oracle.build(spec, base, tmp_path / f"{program_name}-built")

    spec, build = patched(name)
    files, _ = gate._own_database(spec, carddemo)
    out = oracle.run(build, dict(files), tmp_path / "unloaded").outputs
    given = {"PAUTSUM0": b"", "PAUTDTL1": b""}
    given |= {f"INFILE{n}": out[dd] for n, dd in enumerate(files_to, 1)}
    run = oracle.run(patched("PAUDBLOD")[1], given, tmp_path / "loaded")
    assert run.exit_code == 0
    assert run.outputs == files


@needs_corpus
@needs_cargo
def test_the_fixed_purge_ends_after_a_checkpoint(carddemo, tmp_path):
    """X21: the original starts again at the first account after each checkpoint
    it takes, and never ends. With its fix it goes once through CardDemo's own
    database, whatever the number of checkpoints, and leaves the same."""

    _needs_cobc()
    change = changes.load(changes.CHANGES / "carddemo" / "CBPAUP0C.json")
    base = changes.baseline(change, scaffold.CARDDEMO, tmp_path / "base")
    spec = program.load(base, "CBPAUP0C")
    build = oracle.build(spec, base, tmp_path / "built")
    files, _ = gate._own_database(spec, carddemo)
    now, left = "2026/01/05 01:02:03.00", []
    for every in (b"99999", b"00001"):
        card = {"SYSIN": b"00," + every + b",00001,N".ljust(66)}
        where = tmp_path / every.decode()
        run = oracle.run(build, files | card, where, now=now, timeout=30)
        assert run.exit_code == 0, run.stdout[-500:]
        taken = run.stdout.count(b"CHKP SUCCESS")
        assert taken > 3 if every == b"00001" else taken == 1, taken
        left.append(run.outputs)
    assert left[0] == left[1]
    assert left[0] != {dd: files[dd] for dd in left[0]}


# X19 and X20: the same database in a CICS region.

ONLINE = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. SHOPSCRN.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-PSB               PIC X(8) VALUE 'SHOPPSB'.
       01  WS-RESP              PIC S9(9) COMP.
       01  WS-WANTED            PIC X(2).
       01  BUYER-REC.
           05  FILLER           PIC X(2).
           05  BUYER-NO         PIC X(2).
           05  BUYER-NAME       PIC X(4).
       01  ORDER-REC.
           05  ORDER-NO         PIC X(3).
           05  ORDER-WHAT       PIC X(3).
       LINKAGE SECTION.
       01  DFHCOMMAREA          PIC X(2).
       PROCEDURE DIVISION.
           EXEC DLI SCHD PSB((WS-PSB)) NODHABEND END-EXEC
           MOVE DFHCOMMAREA TO WS-WANTED
           EXEC DLI GU USING PCB(1)
                SEGMENT(BUYER) INTO(BUYER-REC)
                WHERE (BUYERNO = WS-WANTED)
           END-EXEC
           EXEC DLI ISRT USING PCB(1)
                SEGMENT(BUYER) WHERE (BUYERNO = WS-WANTED)
                SEGMENT(ORDER) FROM(ORDER-REC)
           END-EXEC
           EXEC DLI TERM END-EXEC
           EXEC CICS RETURN END-EXEC.
"""


@pytest.fixture
def screen(shop):
    (shop / "cbl/SHOPPER.cbl").unlink()
    (shop / "cbl/SHOPSCRN.cbl").write_text(ONLINE, "ascii", newline="\n")
    return shop


def test_a_cics_program_schedules_its_psb_itself(screen):
    prepared = _prepared(screen)
    assert prepared.online and prepared.psb == "SHOPPSB"
    # CICS gives no I/O PCB, so its PCB(1) is the database's.
    assert [p.kind for p in prepared.pcbs] == ["db", "gsam"]
    assert prepared.records == {"BUYER": "BUYER-REC", "ORDER": "ORDER-REC"}
    assert [name for name, _ in prepared.calls] == ["SCHD", "GU", "ISRT", "TERM"]
    assert prepared.table[0].startswith("SHOPSCRN0001\tSCHD\tPSB=")
    assert len(prepared.source.splitlines()) == len(ONLINE.splitlines())


def test_a_psb_nothing_names_is_an_error(screen):
    path = screen / "cbl/SHOPSCRN.cbl"
    path.write_text(ONLINE.replace(" VALUE 'SHOPPSB'", ""), "ascii", newline="\n")
    with pytest.raises(ims.ImsError, match="PSBs the model can name"):
        _prepared(screen)


def test_dli_under_an_abend_exit_is_an_error(screen):
    path = screen / "cbl/SHOPSCRN.cbl"
    exit_ = "PROCEDURE DIVISION.\n           EXEC CICS HANDLE ABEND CANCEL END-EXEC\n"
    path.write_text(
        ONLINE.replace("PROCEDURE DIVISION.\n", exit_), "ascii", newline="\n"
    )
    with pytest.raises(ims.ImsError, match="abend exit"):
        _prepared(screen)


def test_a_session_has_the_database_it_holds(screen):
    lines = ims.session_lines(_prepared(screen), {"BUYER"})
    assert lines == [
        "dli psb SHOPPSB",
        "dli segment BUYER 8 BUYERNO 2 2",
        "dli image BUYER BUYER.IMG",
        "dli segment ORDER 6 ORDERNO 0 3",
        "dli pcb db SHOPDB AP",
        "dli pcb gsam SHOPLIST LS LISTOUT 8",
    ]


def test_online_a_call_fails_as_its_kind_can(screen):
    assert ims.online_faults(_prepared(screen)) == {
        "DLI.SCHD": ["TE", "TL", "TJ"],
        "DLI.GU": ["BA", "FH", "AO"],
        "DLI.ISRT": ["BA", "FH", "AO", "II"],
    }


@needs_corpus
def test_a_sessions_database_has_a_root_for_every_dependent(carddemo):
    ctx = online.context(carddemo, program.of(carddemo, "COPAUS1C"))
    root, child = ctx.region.ims.segments
    # COPAUS2C, which it LINKs to, keeps a time as its complement and puts
    # the authorization in Db2, which takes only a date there is.
    assert ctx.complements and "SQL" in ctx.faults
    rng = random.Random(3)
    dated = 0
    for _ in range(40):
        s = online.random_session(ctx, rng, "ebcdic")
        roots, rows = s.datasets.get(root.name), s.datasets.get(child.name)
        if not roots or not rows:
            continue
        keys = {roots[i : i + 6] for i in range(0, len(roots), root.length)}
        n = root.key_len + child.length
        for i in range(0, len(rows), n):
            row = rows[i : i + n]
            assert row[:6] in keys
            date = row[14:20]
            dated += date.isdigit() and 1 <= int(date[2:4]) <= 12
    assert dated > 50


@needs_corpus
def test_carddemos_online_dli_programs_have_no_blockers(carddemo):
    for name in ("COPAUA0C", "COPAUS0C", "COPAUS1C"):
        spec = program.of(carddemo, name)
        assert spec.blockers == [] and spec.online, name
        assert spec.ims.online and spec.ims.psb == "PSBPAUTB"
