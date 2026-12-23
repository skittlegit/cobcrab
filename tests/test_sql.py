"""X9: the EXEC SQL translator, the tables' images, and a program under the
model of Db2 (``rust/cobol-sql``, whose own tests are the model's)."""

from __future__ import annotations

import random
import shutil
from pathlib import Path

import pytest

from cobcrab import cobc, copybook, estate, online, oracle, program, scaffold, sql

DDL = """\
-- The prices of things.
CREATE TABLE SHOP.KIND
  (KD_CODE  CHAR(2)      NOT NULL,
   KD_NAME  VARCHAR(10)  NOT NULL,
   PRIMARY KEY(KD_CODE)) IN DB.TS;
CREATE TABLE SHOP.PRICE
  (PR_KIND  CHAR(2)      NOT NULL,
   PR_ITEM  CHAR(4)      NOT NULL,
   PR_COST  DECIMAL(5,2),
   PRIMARY KEY(PR_KIND, PR_ITEM));
ALTER TABLE SHOP.PRICE FOREIGN KEY OFKIND (PR_KIND)
  REFERENCES SHOP.KIND (KD_CODE) ON DELETE RESTRICT;
"""

DCL = """\
       01  DCLKIND.
           10 KD-CODE              PIC X(2).
           10 KD-NAME.
              49 KD-NAME-LEN       PIC S9(4) COMP.
              49 KD-NAME-TEXT      PIC X(10).
"""

PROGRAM = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. KINDS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-COUNT     PIC S9(4) COMP-3 VALUE -720.
       01  WS-CODE      PIC ----9.
           EXEC SQL INCLUDE SQLCA END-EXEC.
           EXEC SQL INCLUDE DCLKIND END-EXEC.
           EXEC SQL
                DECLARE C-KINDS CURSOR FOR
                SELECT KD_CODE, KD_NAME FROM SHOP.KIND
                 WHERE KD_CODE >= :KD-CODE ORDER BY KD_CODE
           END-EXEC
       01  WS-AFTER     PIC X(3) VALUE 'yes'.
       PROCEDURE DIVISION.
       0000-MAIN.
           MOVE 'B' TO KD-CODE
           EXEC SQL OPEN C-KINDS END-EXEC
           PERFORM UNTIL SQLCODE NOT = 0
              EXEC SQL FETCH C-KINDS
                       INTO :KD-CODE, :KD-NAME
              END-EXEC
              MOVE SQLCODE TO WS-CODE
              DISPLAY WS-CODE ' ' KD-CODE ' '
                      KD-NAME-TEXT(1:KD-NAME-LEN)
           END-PERFORM
           EXEC SQL CLOSE C-KINDS END-EXEC
           MOVE 'A' TO KD-CODE
           EXEC SQL
                DELETE FROM SHOP.KIND WHERE KD_CODE = :KD-CODE
           END-EXEC
           MOVE SQLCODE TO WS-CODE
           DISPLAY WS-CODE
           EXEC SQL
                SELECT COUNT(1) INTO :WS-COUNT FROM SHOP.KIND
           END-EXEC
           EVALUATE KD-CODE
              WHEN 'A' DISPLAY WS-AFTER
              WHEN 'Q' DISPLAY 'Q'
           END-EVALUATE
           GOBACK.
"""


TYPES = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. TYPES.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-FILE ASSIGN TO INFILE.
       DATA DIVISION.
       FILE SECTION.
       FD  IN-FILE.
       01  IN-REC.
           05  IN-TYPE  PIC X.
           05  IN-REST  PIC X(9).
       WORKING-STORAGE SECTION.
       01  WS-N         PIC 9.
       PROCEDURE DIVISION.
           OPEN INPUT IN-FILE
           READ IN-FILE AT END MOVE 1 TO WS-N END-READ
           EVALUATE IN-TYPE
              WHEN 'A'
                 EVALUATE WS-N WHEN 1 DISPLAY 'ONE' END-EVALUATE
              WHEN 'D' DISPLAY 'D'
              WHEN OTHER DISPLAY 'OTHER'
           END-EVALUATE
           CLOSE IN-FILE
           GOBACK.
"""


@pytest.fixture
def shop(tmp_path) -> Path:
    for name, text in {
        "ddl/SHOP.ddl": DDL,
        "dcl/DCLKIND.dcl": DCL,
        "cbl/KINDS.cbl": PROGRAM,
    }.items():
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text(text)
    return tmp_path


def _kind(code: bytes, name: bytes) -> bytes:
    return code + len(name).to_bytes(2, "big") + name.ljust(10)


def test_tables_come_from_the_ddl(shop):
    kind, price = sql.tables(estate.load(shop)).values()
    assert (kind.name, kind.short, kind.key) == ("SHOP.KIND", "KIND", ["KD_CODE"])
    assert [c.type for c in kind.columns] == ["CHAR 2", "VARCHAR 10"]
    assert (kind.layout.length, kind.key_length) == (14, 2)
    assert price.foreign == [("OFKIND", ["PR_KIND"], "SHOP.KIND", ["KD_CODE"])]
    assert price.key_length == 6
    assert price.definition("-").splitlines() == [
        "table SHOP.PRICE -",
        "column PR_KIND CHAR 2 key",
        "column PR_ITEM CHAR 4 key",
        "column PR_COST DECIMAL 5 2 null",
        "foreign OFKIND PR_KIND SHOP.KIND KD_CODE",
    ]


def test_a_delete_rule_the_model_lacks_is_an_error():
    ddl = DDL.replace("RESTRICT", "CASCADE")
    with pytest.raises(sql.SqlError, match="CASCADE"):
        sql._tables(ddl.partition("\n")[2], "SHOP.ddl")


def test_the_translation_keeps_every_line_where_it_was(shop):
    scanned = estate.load(shop)
    done = sql.prepare(scanned, scanned.program("KINDS"))
    lines, was = done.source.splitlines(), PROGRAM.splitlines()
    assert len(lines) == len(was)
    for n, line in enumerate(was):
        if "SQL" not in line and "DISPLAY" in line:
            assert lines[n].rstrip() == line
    assert "EXEC" not in done.source and "COPY DCLKIND." in done.source
    opened, fetched, closed, deleted, counted = done.statements
    assert was[opened.line - 1].strip().startswith("EXEC SQL OPEN")
    assert opened.text == (
        "OPEN C-KINDS FOR SELECT KD_CODE, KD_NAME FROM SHOP.KIND"
        " WHERE KD_CODE >= ? ORDER BY KD_CODE"
    )
    assert (opened.hosts, opened.into) == (["KD-CODE"], [])
    assert (fetched.text, fetched.into) == ("FETCH C-KINDS", ["KD-CODE", "KD-NAME"])
    assert closed.text == "CLOSE C-KINDS"
    assert deleted.text == "DELETE FROM SHOP.KIND WHERE KD_CODE = ?"
    assert counted.text == "SELECT COUNT(1) FROM SHOP.KIND"
    assert done.types["KD-NAME"] == "VARCHAR 10"
    assert done.types["WS-COUNT"] == "DECIMAL 4 0"
    # A delete of a KIND looks for the PRICEs that refer to it.
    assert [t.short for t in done.tables] == ["KIND", "PRICE"]


@pytest.mark.parametrize(
    ("statement", "why"),
    [
        ("SELECT A INTO :X FROM T JOIN U ON A = B", "JOIN"),
        ("SELECT SUM(A) INTO :X FROM T", "SUM"),
        ("SELECT A FROM T", "without INTO"),
        ("FETCH C INTO :X :XI", "indicator"),
        ("FETCH C INTO :X:XI, :Y", "indicator"),
        ("UPDATE T SET A = :X:XI", "indicator"),
        ("OPEN D", "no DECLARE CURSOR"),
        ("MERGE INTO T", "MERGE"),
    ],
)
def test_sql_the_model_lacks_is_an_error(statement, why):
    with pytest.raises(sql.SqlError, match=why):
        sql._read(statement, {})


def test_a_program_with_sql_the_model_lacks_is_blocked(shop):
    at = shop / "cbl" / "KINDS.cbl"
    at.write_text(PROGRAM.replace("COUNT(1)", "MAX(KD_CODE)"))
    (blocker,) = program.load(shop, "KINDS").blockers
    assert "EXEC SQL the model does not take" in blocker and "MAX" in blocker


def test_the_program_model_sees_tables_as_files(shop):
    spec = program.load(shop, "KINDS")
    assert spec.blockers == []
    assert [(f.dd, f.organization, f.key.length) for f in spec.files] == [
        ("KIND", "table", 2),
        ("PRICE", "table", 6),
    ]
    # An EXEC SQL without a period does not hide the 01 after it.
    names = [r.name for r in spec.records]
    assert names[-1] == "WS-AFTER" and "DCLKIND" in names
    # A statement is one line, whatever words are in it.
    text = PROGRAM.splitlines()
    starts = [text[line - 1].split()[0] for _, line in spec.statements]
    assert starts.count("EXEC") == 5 and "DELETE" not in starts


def test_the_images_are_ones_db2_could_hold(shop):
    tables = list(sql.tables(estate.load(shop)).values())
    a, b = _kind(b"A ", b"apple"), _kind(b"B ", b"bean")
    lone = b"Z " + b"item" + b"\x12\x34\x5c"
    bad = b"B " + b"item" + b"jun"
    images = {"KIND": b + a + a, "PRICE": lone + bad}
    out = sql.valid(tables, images)
    assert out["KIND"] == a + b  # one a key, in order
    assert out["PRICE"] == b"A item\x12\x34\x5c" + b"B item\x00\x00\x0c"
    # A table that is stopped stays away.
    assert sql.valid(tables, {"PRICE": lone}).keys() == {"PRICE"}


def test_a_value_may_have_its_sign():
    text = "       01  A.\n           05  B PIC S9(4) COMP VALUE -720.\n"
    (layout,) = copybook.parse_all(text, "A")
    assert layout.length == 2


def test_an_evaluate_of_an_item_compares_it_with_its_whens(tmp_path):
    (tmp_path / "cbl").mkdir()
    (tmp_path / "cbl" / "TYPES.cbl").write_text(TYPES)
    found = program.load(tmp_path, "TYPES").comparisons
    assert [(c.op, c.field.field.base, c.literal) for c in found] == [
        ("=", "IN-TYPE", "A"),
        ("=", "IN-TYPE", "D"),
    ]


@pytest.mark.skipif(shutil.which("cargo") is None, reason="cargo missing")
def test_a_batch_program_runs_on_the_model(shop, tmp_path):
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        pytest.skip("cobc missing")
    build = oracle.build(program.load(shop, "KINDS"), shop, tmp_path / "build")
    kinds = _kind(b"A ", b"apple") + _kind(b"B ", b"bean") + _kind(b"C ", b"corn")
    price = b"A item\x12\x34\x5c"
    run = oracle.run(build, {"KIND": kinds, "PRICE": price}, tmp_path / "kept")
    assert run.stdout.decode().splitlines() == [
        "    0 B  bean",
        "    0 C  corn",
        "  100 C  corn",
        " -532",
        "yes",
    ]
    run = oracle.run(build, {"KIND": kinds, "PRICE": b""}, tmp_path / "gone")
    assert run.stdout.decode().splitlines()[3] == "    0"
    assert run.outputs["KIND"] == kinds[14:]


# --------------------------------------------------------------------------
# CardDemo's programs
# --------------------------------------------------------------------------

needs_corpus = pytest.mark.skipif(
    not (scaffold.CARDDEMO / "app-transaction-type-db2").is_dir(),
    reason="CardDemo corpus missing (scripts/fetch_corpora.sh)",
)


@pytest.fixture(scope="module")
def carddemo():
    return estate.load(scaffold.CARDDEMO)


@needs_corpus
def test_carddemos_db2_programs_have_no_blockers(carddemo):
    for name in ("COBTUPDT", "COPAUS2C", "COTRTLIC", "COTRTUPC"):
        assert program.of(carddemo, name).blockers == [], name
    # COPAUS2C is LINKed to: its caller gets its commarea back.
    assert program.of(carddemo, "COPAUS2C").given_back
    assert not program.of(carddemo, "COTRTLIC").given_back


@needs_corpus
def test_a_list_of_rows_is_typed_into_by_its_row(carddemo):
    ctx = online.context(carddemo, program.of(carddemo, "COTRTLIC"))
    assert set(ctx.region.tables) == {"TRANSACTION_TYPE", "TRANSACTION_TYPE_CATEGORY"}
    assert ctx.rows["TRTSEL1"] == ctx.rows["TRTSEL7"] == "TRTSELI"
    assert set(ctx.compared["TRTSEL7"]) == {"D", "U", " "}


@needs_corpus
def test_sessions_can_delete_a_row_and_lock_a_table(carddemo):
    ctx = online.context(carddemo, program.of(carddemo, "COTRTLIC"))
    rng = random.Random(3)
    child = "TRANSACTION_TYPE_CATEGORY"
    parent = next(
        s
        for s in online.sessions(ctx, "ebcdic", 40, 1)
        if len(s.datasets.get(child, b"")) > 200
    )
    made = [online.mutate(ctx, parent, rng, "ebcdic") for _ in range(200)]
    assert any(s.datasets.get(child) == b"" for s in made)
    assert {s.db2 for s in made} >= {"", "locked"}


@needs_corpus
def test_a_program_linked_to_starts_with_what_is_passed(carddemo):
    ctx = online.context(carddemo, program.of(carddemo, "COPAUS2C"))
    for s in online.sessions(ctx, "ebcdic", 6, 1):
        assert s.inputs and all(i.start[0] == "COPAUS2C" for i in s.inputs)
        assert all(not i.fields for i in s.inputs)
