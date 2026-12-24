"""The symbolic maps made from BMS mapsets, against copybooks an assembler
made: CardDemo keeps one for each of its mapsets, CBSA one."""

from pathlib import Path

import pytest

from cobcrab import bms, copybook

CORPORA = Path(__file__).resolve().parents[1] / "data" / "corpora"
APP = CORPORA / "carddemo" / "app"
CBSA = CORPORA / "cbsa" / "src" / "base"


def card(line: str, mark: str = " ") -> str:
    return f"{line:<71}{mark}\n"


SMALL = (
    "* A comment\n"
    + card("MSET     DFHMSD TYPE=&SYSPARM,LANG=COBOL,STORAGE=AUTO,TIOAPFX=YES,", "*")
    + card("               DSATTS=(COLOR,HILIGHT)")
    + card("MAP1     DFHMDI SIZE=(24,80)")
    + card("         DFHMDF POS=(1,1),LENGTH=9,INITIAL='It''s, a (", "*")
    + card("               label'")
    + card("ROWS     DFHMDF POS=(2,1),LENGTH=5,OCCURS=3  a remark")
    + card("AMT      DFHMDF POS=(6,1),LENGTH=7,PICOUT='9999.99'")
    + card("         DFHMSD TYPE=FINAL")
    + card("         END")
)


def layouts(text: str) -> dict[str, list[tuple]]:
    found = copybook.parse_all(text, "test", edited_as_text=True)
    return {
        x.name: [
            (f.name, f.offset, f.length, f.subscripts)
            for f in x.fields()
            if f.name != "FILLER"
        ]
        for x in found
    }


def test_a_small_mapset() -> None:
    name, text = bms.symbolic(SMALL)
    assert name == "MSET"
    found = layouts(text)
    row = 2 + 1 + 2 + 5
    assert ("ROWSI(1)", 12 + 5, 5, (1,)) in found["MAP1I"]
    assert ("ROWSI(3)", 12 + 2 * row + 5, 5, (3,)) in found["MAP1I"]
    assert ("ROWSC(1)", 12 + 3, 1, (1,)) in found["MAP1O"]
    assert ("AMTO", 12 + 3 * row + 5, 7, ()) in found["MAP1O"]
    assert "AMTO PIC 9999.99." in text


def test_what_it_refuses() -> None:
    with pytest.raises(bms.BmsError, match="GRPNAME"):
        bms.symbolic(SMALL.replace("OCCURS=3", "GRPNAME=G"))
    with pytest.raises(bms.BmsError, match="DSATTS"):
        bms.symbolic(SMALL.replace("HILIGHT", "SHAPE"))
    with pytest.raises(bms.BmsError, match="no DFHMSD"):
        bms.symbolic("* nothing\n")


@pytest.mark.skipif(not APP.exists(), reason="CardDemo not fetched")
def test_what_is_typed_goes_where_justify_or_num_says() -> None:
    mapset = """\
SET      DFHMSD TYPE=MAP
ONE      DFHMDI SIZE=(24,80)
A        DFHMDF POS=(1,1),LENGTH=5,ATTRB=(NORM,UNPROT)
B        DFHMDF POS=(2,1),LENGTH=5,ATTRB=(NORM,NUM)
C        DFHMDF POS=(3,1),LENGTH=5,ATTRB=(NORM,NUM),JUSTIFY=LEFT
D        DFHMDF POS=(4,1),LENGTH=5,JUSTIFY=(RIGHT)
E        DFHMDF POS=(5,1),LENGTH=5,JUSTIFY=(RIGHT,BLANK)
F        DFHMDF POS=(6,1),LENGTH=5,JUSTIFY=(ZERO)
G        DFHMDF POS=(7,1),LENGTH=5,JUSTIFY=(LEFT,ZERO)
H        DFHMDF POS=(8,1),LENGTH=5,JUSTIFY=(BLANK)
"""
    how = {field: how for (_, field), how in bms.justified(mapset).items()}
    assert how == {
        "B": "right0",
        "D": "right0",
        "E": "right",
        "F": "right0",
        "G": "left0",
    }


@pytest.mark.skipif(not APP.exists(), reason="CardDemo not fetched")
def test_carddemo_s_own_copybooks() -> None:
    mapsets = sorted((APP / "bms").glob("*.bms"))
    assert len(mapsets) == 17
    for path in mapsets:
        _, text = bms.symbolic(path.read_text(encoding="latin-1"))
        kept = (APP / "cpy-bms" / f"{path.stem}.CPY").read_text(encoding="latin-1")
        assert layouts(text) == layouts(copybook_columns(kept)), path.stem


def copybook_columns(text: str) -> str:
    return "\n".join(line[:72] for line in text.splitlines())


@pytest.mark.skipif(not CBSA.exists(), reason="CBSA not fetched")
def test_the_six_attributes_of_cbsa_s_mapsets() -> None:
    kept = (CBSA / "cobol_copy" / "BNK1DDM.cpy").read_text(encoding="latin-1")
    mapset = """\
BNK1DDM  DFHMSD TYPE=&SYSPARM,MODE=INOUT,LANG=COBOL,STORAGE=AUTO,      *
               CTRL=FREEKB,EXTATT=YES,TERM=3270-2,TIOAPFX=YES,         *
               MAPATTS=(COLOR,HILIGHT,OUTLINE,PS,SOSI),                *
               DSATTS=(COLOR,HILIGHT,OUTLINE,PS,SOSI)
BNK1DD   DFHMDI SIZE=(24,80)
COMPANY  DFHMDF POS=(1,15),LENGTH=56
MESSAGE  DFHMDF POS=(23,1),LENGTH=79
DUMMY    DFHMDF POS=(24,79),LENGTH=1
"""
    # The file's header is that of every mapset of CBSA.
    head = (CBSA / "bms_src" / "BNK1CDM.bms").read_text().split("BNK1CDM  ")[1]
    assert head.splitlines()[1:4] == mapset.splitlines()[1:4]
    assert layouts(bms.symbolic(mapset)[1]) == layouts(kept)
