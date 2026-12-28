"""X1: the CICS translator, and CardDemo's online programs under the model."""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest

from cobcrab import cics, cobc, estate

ROOT = Path(__file__).resolve().parents[1]
CARDDEMO = ROOT / "data" / "corpora" / "carddemo" / "app"


def _have(tool: str) -> bool:
    if tool == "cobc":
        try:
            cobc.find_cobc()
        except cobc.CobcMissing:
            return False
        return True
    return shutil.which(tool) is not None


needs_carddemo = pytest.mark.skipif(
    not (CARDDEMO / "cbl").is_dir() or not _have("cobc") or not _have("cargo"),
    reason="CardDemo, cobc or cargo missing",
)


def _cobol(*lines: str) -> str:
    return "\n".join(
        ("       " + ln) if ln and not ln.startswith("*") else ln for ln in lines
    )


PROGRAM = _cobol(
    "IDENTIFICATION DIVISION.",
    "PROGRAM-ID. TINY.",
    "DATA DIVISION.",
    "WORKING-STORAGE SECTION.",
    "01  WS-RESP   PIC S9(9) COMP.",
    "01  WS-KEY    PIC X(8).",
    "01  WS-REC    PIC X(80).",
    "LINKAGE SECTION.",
    "01  DFHCOMMAREA PIC X(10).",
    "PROCEDURE DIVISION.",
    "    EXEC CICS HANDLE CONDITION PGMIDERR(NO-PROGRAM) END-EXEC",
    "    EXEC CICS READ DATASET('USRSEC')",
    "              INTO(WS-REC) LENGTH(LENGTH OF WS-REC)",
    "              RIDFLD(WS-KEY) RESP(WS-RESP)",
    "    END-EXEC",
    "    IF WS-RESP = DFHRESP(NOTFND)",
    "        EXEC CICS SEND MAP('MAP1') MAPSET('SET1') ERASE END-EXEC",
    "    END-IF",
    "    EXEC CICS XCTL PROGRAM('OTHER')",
    "    END-EXEC.",
    "NO-PROGRAM.",
    "    EXEC CICS RETURN END-EXEC.",
)


def test_commands_parse_with_nested_values():
    c = cics.parse_command(
        " XCTL PROGRAM (CDEMO-PGMNAME(WS-OPTION)) COMMAREA(CARDDEMO-COMMAREA) "
    )
    assert c.name == "XCTL"
    assert c.options == [
        ("PROGRAM", "CDEMO-PGMNAME(WS-OPTION)"),
        ("COMMAREA", "CARDDEMO-COMMAREA"),
    ]
    c = cics.parse_command("SEND TEXT FROM('A (b)') ERASE")
    assert c.options == [("TEXT", None), ("FROM", "'A (b)'"), ("ERASE", None)]


def test_the_translation_keeps_every_line_where_it_was():
    t = cics.translate("TINY", PROGRAM)
    before, after = PROGRAM.splitlines(), t.text.splitlines()
    assert len(after) == len(before)
    blocks = {10, *range(11, 15), 16, 18, 19, 21}
    changed = {7, 9, 15}  # LINKAGE SECTION, PROCEDURE DIVISION, DFHRESP
    for n, (b, a) in enumerate(zip(before, after, strict=True)):
        if n not in blocks | changed:
            assert a == b
    # The READ spans four lines: its CALL is on the first, the rest blank.
    read = after[11]
    assert read.startswith(
        "           CALL 'CICSCALL' USING DFHEIBLK BY CONTENT 'TINY    0002'"
    )
    assert "BY REFERENCE WS-REC BY CONTENT LENGTH OF WS-REC" in read
    assert "BY CONTENT LENGTH OF WS-REC BY REFERENCE WS-KEY" in read
    assert after[12:15] == [""] * 3
    assert "IF WS-RESP = 13" in after[15]
    assert after[9].endswith("PROCEDURE DIVISION USING DFHEIBLK DFHCOMMAREA.")
    assert after[7].endswith("LINKAGE SECTION. COPY DFHEIBLK.")


def test_the_table_has_literals_and_argument_numbers():
    t = cics.translate("TINY", PROGRAM)
    assert t.table == [
        "TINY    0001\tHANDLE\tCONDITION\tPGMIDERR='NO-PROGRAM'",
        "TINY    0002\tREAD\tDATASET='USRSEC'\tINTO=@0\tLENGTH=#2\tRIDFLD=@3\tRESP=@5",
        # SEND MAP without FROM sends the map's output area.
        "TINY    0003\tSEND\tMAP='MAP1'\tMAPSET='SET1'\tERASE\tFROM=@0"
        "\tHANDLED=PGMIDERR",
        "TINY    0004\tXCTL\tPROGRAM='OTHER'\tHANDLED=PGMIDERR",
        "TINY    0005\tRETURN\tHANDLED=PGMIDERR",
    ]
    lines = t.text.splitlines()
    assert "BY REFERENCE MAP1O BY CONTENT LENGTH OF MAP1O" in lines[16]
    # After HANDLE CONDITION, a command branches on the condition; XCTL
    # ends the program if it worked, RETURN always.
    assert lines[18].endswith(
        "'TINY    0004' IF EIBRESP = 27 GO TO NO-PROGRAM END-IF"
        " IF EIBRESP = 0 GOBACK END-IF."
    )
    assert lines[19] == ""
    assert lines[21].endswith("IF EIBRESP = 27 GO TO NO-PROGRAM END-IF GOBACK.")


def test_a_command_without_resp_may_go_to_the_abend_label():
    text = _cobol(
        "PROCEDURE DIVISION.",
        "    EXEC CICS HANDLE ABEND LABEL(ON-ABEND) END-EXEC",
        "    EXEC CICS SEND TEXT FROM(WS-REC) NOHANDLE END-EXEC",
        "    EXEC CICS XCTL PROGRAM('OTHER')",
        "    END-EXEC.",
        "ON-ABEND.",
        "    EXEC CICS RETURN END-EXEC.",
    )
    lines = cics.translate("TINY", text).text.splitlines()
    goes = "IF RETURN-CODE = 1 GO TO ON-ABEND END-IF"
    assert [goes in x for x in lines] == [False, False, False, True, False, False, True]
    with pytest.raises(cics.TranslationError, match="names 2 labels"):
        two = text + "\n" + _cobol("    EXEC CICS HANDLE ABEND LABEL(B) END-EXEC.")
        cics.translate("TINY", two)


def test_a_session_names_paths_and_the_programs_elsewhere(tmp_path):
    region = cics.Region(
        {"T001": "TINY"},
        {"BASE": cics.FileDef("BASE", "A.BASE", 10, 0, 4)},
        {},
        paths={"BYNAME": cics.PathDef("BYNAME", "BASE", 4, 3)},
        programs=["OTHER", "TINY"],
    )
    s = cics.Session({"BASE": b"0001ABC   "}, [cics.Input("T001")])
    text = cics.session_text(region, ["TINY"], s).splitlines()
    assert "path BYNAME BASE 4 3" in text
    assert not [x for x in text if x.startswith("elsewhere")]
    s.others = True
    text = cics.session_text(region, ["TINY"], s).splitlines()
    assert [x for x in text if x.startswith("elsewhere")] == ["elsewhere OTHER"]
    s.datasets["BASE"] = b"0001"
    with pytest.raises(ValueError, match="not whole records"):
        cics.prepare(tmp_path / "run", region, ["TINY"], s)


def test_the_main_program_passes_a_subprogram_its_items():
    """X8: one after another in the commarea, and hands them back."""

    text = cics.main_source(["PROG", "SUB"], ["OTHER"], {"SUB": [10, 80]})
    assert "CALL 'PROG' USING DFHEIBLK CICS-COMMAREA\n" in text
    call = text[text.index("CALL 'SUB' USING\n") :]
    assert "CICS-COMMAREA(1:10)\n" in call and "CICS-COMMAREA(11:80)\n" in call
    assert "MOVE 90 TO CICS-LENGTH" in call and "CALL 'CICSBACK'" in call
    # Fresh storage for the next run, in what the programs CALL too.
    assert text.count("CANCEL 'OTHER'") == 3  # and for each LINK
    assert all(len(line) <= 72 for line in text.splitlines())


def test_a_subprogram_run_alone_leaves_nothing_to_link_to():
    source = cics.main_source(["DATES"], linkage={"DATES": [10]})
    link = source.partition("PROGRAM-ID. CICSLINK")[2]
    assert "EVALUATE" not in link  # cobc takes no EVALUATE without a WHEN
    link = cics.main_source(["MENU"]).partition("PROGRAM-ID. CICSLINK")[2]
    assert "WHEN 'MENU'" in link


def test_columns_past_72_are_blanked():
    assert cics.strip_columns("x" * 72 + "00010000\n") == "x" * 72 + "\n"


def test_a_call_too_long_for_its_lines_is_an_error():
    names = " ".join(f"OPT{i}(DATA-ITEM-NUMBER-{i})" for i in range(9))
    one_line = _cobol("PROCEDURE DIVISION.", f"EXEC CICS SEND {names} END-EXEC.")
    with pytest.raises(cics.TranslationError, match="does not fit"):
        cics.translate("TINY", one_line)


def test_map_layouts_come_from_the_symbolic_map():
    text = _cobol(
        "01  M1I.",
        "    02  FILLER PIC X(12).",
        "    02  F1L    COMP  PIC  S9(4).",
        "    02  F1F    PICTURE X.",
        "    02  FILLER REDEFINES F1F.",
        "      03 F1A    PICTURE X.",
        "    02  FILLER   PICTURE X(4).",
        "    02  F1I  PIC X(8).",
        "01  M1O REDEFINES M1I.",
        "    02  FILLER PIC X(12).",
        "    02  FILLER PICTURE X(3).",
        "    02  F1C    PICTURE X.",
        "    02  F1P    PICTURE X.",
        "    02  F1H    PICTURE X.",
        "    02  F1V    PICTURE X.",
        "    02  F1O  PIC ZZ,ZZ9.99.",
    )
    maps = cics.map_defs(text, "M1.CPY")
    assert list(maps) == ["M1"]
    m = maps["M1"]
    assert (m.length, [(f.name, f.l, f.f, f.i, f.length) for f in m.fields]) == (
        27,
        [("F1", 12, 14, 19, 8)],
    )


@pytest.fixture(scope="module")
def signon(tmp_path_factory):
    scanned = estate.load(CARDDEMO)
    region = cics.region(scanned)
    b = cics.build(scanned, ["COSGN00C"], tmp_path_factory.mktemp("cics"))
    return scanned, region, b


def _user(uid: str, password: str, kind: str) -> bytes:
    text = uid.ljust(8) + "First".ljust(20) + "Last".ljust(20) + password.ljust(8)
    return (text + kind).ljust(80).encode()


@needs_carddemo
def test_carddemo_region_comes_from_its_csd_and_jcl():
    region = cics.region(estate.load(CARDDEMO))
    assert region.transactions["CC00"] == "COSGN00C"
    f = region.files["USRSEC"]
    assert (f.reclen, f.keyoff, f.keylen) == (80, 0, 8)
    assert [x.name for x in region.maps["COSGN0A"].fields][-3:] == [
        "USERID",
        "PASSWD",
        "ERRMSG",
    ]
    path = region.paths["CXACAIX"]  # card cross-references by account
    assert (path.base, path.keyoff, path.keylen) == ("CCXREF", 25, 11)
    assert "COMEN01C" in region.programs


@needs_carddemo
def test_carddemo_signon_runs_under_the_model(signon, tmp_path):
    _, region, b = signon
    users = _user("ADMIN001", "PASSWORD", "A") + _user("USER0001", "PASSWORD", "U")
    session = cics.Session(
        {"USRSEC": users},
        [
            cics.Input("CC00"),
            cics.Input(None, "ENTER", {"USERID": b"user0001", "PASSWD": b"WRONG"}),
            cics.Input(None, "ENTER", {"USERID": b"nobody", "PASSWD": b"x"}),
            cics.Input(None, "ENTER", {"USERID": b"admin001", "PASSWD": b"PASSWORD"}),
        ],
    )
    out = cics.run(b, region, session, tmp_path / "run")
    assert out.exit_code == 0, out.stderr
    reads = [e for e in out.events if e.startswith("READ")]
    assert reads == [
        'READ dataset=USRSEC ridfld="USER0001" resp=NORMAL',
        'READ dataset=USRSEC ridfld="NOBODY  " resp=NOTFND',
        'READ dataset=USRSEC ridfld="ADMIN001" resp=NORMAL',
    ]
    sends = [e for e in out.events if e.startswith("SEND MAP")]
    assert "Wrong Password. Try again ..." in sends[1]
    assert "User not found. Try again ..." in sends[2]
    # COADM01C is not in this region: XCTL to it fails, and COSGN00C has
    # no RESP on it, so the task abends.
    xctl = out.events[-2]
    assert xctl.startswith('XCTL program=COADM01C commarea="CC00COSGN00C')
    assert "ADMIN001A0" in xctl and xctl.endswith(" resp=PGMIDERR")
    assert out.events[-1] == "task 4 abended: condition PGMIDERR not handled"
    assert out.datasets["USRSEC"] == users


# --------------------------------------------------------------------------
# X10: programs that LINK to others
# --------------------------------------------------------------------------


def test_a_link_runs_its_program_and_its_abend_goes_up():
    text = _cobol(
        "PROCEDURE DIVISION USING DFHCOMMAREA.",
        "    EXEC CICS HANDLE ABEND LABEL(ON-ABEND) END-EXEC",
        "    EXEC CICS LINK PROGRAM('BELOW') COMMAREA(WS-AREA)",
        "              RESP(WS-RESP)",
        "    END-EXEC",
        "    EXEC CICS SYNCPOINT RESP(WS-RESP)",
        "    END-EXEC.",
        "ON-ABEND.",
        "    EXEC CICS RETURN END-EXEC.",
    )
    lines = cics.translate("TINY", text, commarea=True).text.splitlines()
    assert lines[0].endswith("PROCEDURE DIVISION USING DFHEIBLK DFHCOMMAREA.")
    link = " ".join(" ".join(lines[2:5]).split())
    runs = "IF RETURN-CODE = 3 CALL 'CICSLINK' USING DFHEIBLK WS-AREA END-IF"
    # An abend is no condition of LINK: RESP does not keep it from the exit.
    assert link.endswith(f"{runs} IF RETURN-CODE = 1 GO TO ON-ABEND END-IF")
    # In a program that is LINKed to, one may go to an exit further up.
    lines = cics.translate("TINY", text, True, linked=True).text.splitlines()
    link = " ".join(" ".join(lines[2:5]).split())
    assert link.endswith("GO TO ON-ABEND END-IF IF RETURN-CODE = 2 GOBACK END-IF")
    assert "RETURN-CODE = 2" not in " ".join(lines[5:7])  # RESP: no abend


@pytest.mark.parametrize(
    ("command", "why"),
    [
        ("EXEC CICS LINK PROGRAM('B') CHANNEL('C') END-EXEC.", "by COMMAREA"),
        ("IF X = DFHRESP(NOSUCH) GOBACK.", r"DFHRESP\(NOSUCH\)"),
        ("IF X = DFHVALUE(BUSY) GOBACK.", "DFHVALUE"),
    ],
)
def test_what_the_translator_lacks_has_its_line(command, why):
    text = _cobol("PROCEDURE DIVISION.", f"    {command}")
    with pytest.raises(cics.TranslationError, match=f"line 2: .*{why}"):
        cics.translate("TINY", text)


def test_a_csd_file_is_the_cluster_whose_name_an_install_fills_in():
    clusters = {"@HLQ@.CUSTOMER": (259, 0, 16), "@HLQ@.ABND": (681, 0, 12)}
    attrs = {"DSNAME": "MY.OWN.CUSTOMER", "RECORDSIZE": "259", "KEYLENGTH": "16"}

    def cluster(**more: str):
        entry = estate.CsdEntry("FILE", "CUSTOMER", attrs | more, "x.csd", 1)
        return cics._cluster(clusters, entry)

    assert cluster() == (259, 0, 16)
    assert cluster(KEYLENGTH="10") is None
    assert cluster(DSNAME="MY.OWN.OTHER") is None


def test_a_session_names_what_fails_and_what_a_rollback_undoes():
    region = cics.Region(
        {}, {"BASE": cics.FileDef("BASE", "A.BASE", 10, 0, 4, recoverable=True)}, {}
    )
    s = cics.Session({"BASE": b""}, [cics.Input(None, start=("TINY", b"x"))])
    s.faults = [("READ", 2, "IOERR"), ("SQL", 1, "-911"), ("LINK", 1, "ABEND AFCR")]
    text = cics.session_text(region, ["TINY"], s).splitlines()
    assert (
        text.index("recoverable BASE") == text.index("dataset BASE 10 0 4 BASE.IMG") + 1
    )
    for line in ("fault READ 2 IOERR", "db2 fault 1 -911", "abend LINK 1 AFCR"):
        assert line in text


def test_a_period_that_ends_nothing_is_left_out():
    # cobc leaves the lines up to such a period out of its count.
    code = ["GOBACK.", "", ".", ".", "B.", "MOVE 1 TO X", "."]
    head = ["       PROCEDURE DIVISION.", "      * ends here.", "           ."]
    text = "\n".join(head + [f"           {line}" for line in code])
    out = [line.strip() for line in cics._one_period(text.split("\n"))]
    assert out == ["PROCEDURE DIVISION.", "* ends here.", "", "GOBACK.", "", "", ""] + [
        "B.",
        "MOVE 1 TO X",
        ".",
    ]
