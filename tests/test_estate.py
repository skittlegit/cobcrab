"""The estate scanner: tokens, COPY expansion, control flow, JCL, IDCAMS, CSD."""

from __future__ import annotations

from pathlib import Path

from cobcrab import estate
from cobcrab.assess import dead_paragraphs, next_sentence_hazards, programs_run
from cobcrab.estate import SourceFile, Step

ESTATE = Path(__file__).parent / "data" / "estate"


def _fixed(*lines: str) -> str:
    return "\n".join("       " + line if line else "" for line in lines) + "\n"


def test_tokens_drop_comments_and_sequence_areas_and_keep_pictures():
    code = "01  AMOUNT        PIC S9(7)V99 VALUE -1.5."
    text = (
        f"000100 {code:65}SEQ00001\n"  # columns 73-80 hold a sequence number
        "000200*    a comment line\n"
        "000300     MOVE 'IT''S' TO NAME.\n"
    )
    tokens = estate.tokenize(text, "x.cbl")
    texts = [t.text for t in tokens]
    assert texts == [
        "01", "AMOUNT", "PIC", "S9(7)V99", "VALUE", "-1.5", ".",
        "MOVE", "'IT''S'", "TO", "NAME", ".",
    ]  # fmt: skip
    assert tokens[8].literal and tokens[8].value == "IT'S"
    assert (tokens[1].line, tokens[1].col) == (1, 12)
    assert (tokens[7].line, tokens[7].col) == (3, 12)


def test_edited_pictures():
    assert estate.is_edited("-ZZ,ZZ9.99")
    assert estate.is_edited("9(4)/99")
    assert not estate.is_edited("S9(9)V99")
    assert not estate.is_edited("X(10)")
    assert not estate.is_edited("X(0")  # cut at column 72, not a picture


def test_copy_replacing_applies_partial_pseudo_text(tmp_path):
    (tmp_path / "SETATTR.cpy").write_text(
        _fixed("IF FLG-(VAR)-BAD", "    MOVE 1 TO (VAR)-ATTR", "END-IF"),
        encoding="latin-1",
    )
    library = estate.Library(
        [
            SourceFile(
                tmp_path / "SETATTR.cpy",
                "SETATTR.cpy",
                (tmp_path / "SETATTR.cpy").read_text(),
            )
        ]
    )
    copies: list[estate.Copy] = []
    tokens = estate.tokenize(
        _fixed("COPY SETATTR REPLACING ==(VAR)== BY ==ACCT-STATUS==.", "GOBACK."),
        "p.cbl",
    )
    out = library.expand(tokens, copies)
    texts = [t.text for t in out]
    assert "FLG-ACCT-STATUS-BAD" in texts and "ACCT-STATUS-ATTR" in texts
    assert texts[-2:] == ["GOBACK", "."]
    assert copies == [estate.Copy("SETATTR", "p.cbl", 1, "SETATTR.cpy")]
    assert {t.file for t in out[:-2]} == {"SETATTR.cpy"}


def _ends(text: str) -> bool:
    return estate._ends_flow(estate.tokenize(_fixed(text), "x")[:-1])


def test_a_paragraph_ends_only_on_an_unconditional_transfer():
    assert _ends("GOBACK.")
    assert _ends("DISPLAY 'X' STOP RUN.")
    assert _ends("IF A = 1 MOVE 1 TO B END-IF GO TO 9000-EXIT.")
    assert _ends("EXEC CICS RETURN TRANSID('X') END-EXEC.")
    assert not _ends("IF A = 1 GOBACK.")
    assert not _ends("IF A = 1 GOBACK END-IF.")
    assert not _ends("READ F AT END GOBACK.")
    assert not _ends("GO TO A B C DEPENDING ON N.")
    assert not _ends("PERFORM UNTIL X = 1 GOBACK END-PERFORM DISPLAY 'Y'.")
    assert not _ends("EXIT.")


def test_jcl_steps_symbols_continuations_and_procs(tmp_path):
    proc = SourceFile(
        tmp_path / "COPYIT.prc",
        "proc/COPYIT.prc",
        "//COPYIT PROC LIB=DEFAULT.LIB\n"
        "//PRC001 EXEC PGM=IDCAMS\n"
        "//FILEIN  DD DISP=SHR,DSN=NULLFILE\n"
        "//SYSIN   DD DISP=SHR,DSN=&LIB(CARDS)\n"
        "// PEND\n",
    )
    procs = {"COPYIT": estate.read_proc(proc)}
    job = estate.read_jcl(
        SourceFile(
            tmp_path / "J.jcl",
            "jcl/J.jcl",
            "//MYJOB JOB 'X',CLASS=A,\n"
            "//   MSGCLASS=0\n"
            "//   SET HLQ=PROD.APP\n"
            "//S1 EXEC PROC=COPYIT,LIB=MY.CNTL\n"
            "//PRC001.FILEIN DD DISP=SHR,\n"
            "//         DSN=&HLQ..INPUT(+1)\n"
            "//S2 EXEC PGM=DFSRRC00,PARM='BMP,IMSPGM,PSB1'\n"
            "//S3 EXEC PGM=IKJEFT01\n"
            "//SYSTSIN DD *\n"
            "  DSN SYSTEM(DB2P)\n"
            "  RUN PROGRAM(DB2PGM) PLAN(P)\n"
            "/*\n",
        ),
        procs,
    )
    assert job.name == "MYJOB"
    s1, s2, s3 = job.steps
    assert (s1.name, s1.pgm, s1.proc, s1.file) == (
        "PRC001",
        "IDCAMS",
        "COPYIT",
        "proc/COPYIT.prc",
    )
    assert (
        s1.dds["FILEIN"].dsn == "PROD.APP.INPUT" and s1.dds["FILEIN"].generation == "+1"
    )
    assert (s1.dds["SYSIN"].dsn, s1.dds["SYSIN"].member) == ("MY.CNTL", "CARDS")
    assert s1.where() == "proc/COPYIT.prc:2 via jcl/J.jcl"
    assert programs_run(s2) == ["IMSPGM"]
    assert programs_run(s3) == ["DB2PGM"]
    assert programs_run(Step("J", "S", "f", 1, pgm="IEFBR14")) == []


def test_idcams_commands():
    commands = estate.read_idcams(
        [
            "/* load the master */",
            "   DEFINE CLUSTER (NAME(A.B.KSDS) -",
            "          KEYS(11 0) RECORDSIZE(300 300) INDEXED) -",
            "          DATA (NAME(A.B.KSDS.DATA))",
            "   REPRO INFILE(IN) OUTFILE(OUT)",
            "   IF MAXCC LE 08 THEN SET MAXCC = 0",
        ]
    )
    assert [c.command for c in commands] == ["DEFINE CLUSTER", "REPRO"]
    assert commands[0].params["NAME"] == "A.B.KSDS"  # not the DATA component's
    assert commands[0].params["KEYS"] == "11 0"
    assert commands[1].params == {"INFILE": "IN", "OUTFILE": "OUT"}


def test_csd_definitions():
    entries = estate.read_csd(
        SourceFile(
            ESTATE / "csd" / "APP.csd",
            "csd/APP.csd",
            (ESTATE / "csd" / "APP.csd").read_text(),
        )
    )
    assert [(e.kind, e.name) for e in entries] == [
        ("TRANSACTION", "T001"),
        ("PROGRAM", "ONLINE"),
        ("PROGRAM", "GHOST"),
    ]
    assert entries[0].attrs["PROGRAM"] == "ONLINE"


def test_load_reads_programs_files_and_jobs():
    e = estate.load(ESTATE)
    assert sorted(p.name for p in e.programs) == [
        "MAINPGM",
        "ONLINE",
        "ORPHAN",
        "SUBPGM",
    ]
    main = e.program("MAINPGM")
    assert main is not None
    assert main.kinds == [] and e.program("ONLINE").kinds == ["CICS"]
    assert [c.target for c in main.calls] == ["SUBPGM"]
    assert [(c.name, c.resolved) for c in main.copies] == [("RECLAY", "cpy/RECLAY.cpy")]
    fc = main.files["IN-FILE"]
    assert (fc.assign, fc.organization, fc.opens, fc.into, fc.records) == (
        "INFILE", "sequential", {"INPUT"}, {"REC-LAYOUT"}, ["IN-REC"],
    )  # fmt: skip
    assert main.using == ["LK-PARM"]
    assert main.scaled_arithmetic == 1
    assert [p.name for p in main.paragraphs] == [
        "0000-MAIN", "1000-READ", "8000-DEAD", "9000-ALSO-DEAD",
    ]  # fmt: skip
    rec = main.definition("REC-AMT")
    assert rec is not None and (rec.file, rec.line) == ("cpy/RECLAY.cpy", 3)
    (job,) = e.jobs
    assert [(s.name, s.pgm, s.parm) for s in job.steps] == [
        ("STEP01", "IDCAMS", None),
        ("STEP02", "MAINPGM", "2026"),
    ]
    assert job.steps[0].dds["SEED"].dsn == "TEST.SEED.PS"


def test_dead_paragraphs_follow_perform_goto_and_fall_through():
    main = estate.load(ESTATE).program("MAINPGM")
    assert main is not None
    # 9000 is PERFORMed, but only from 8000, which nothing reaches.
    assert [p.name for p in dead_paragraphs(main.paragraphs)] == [
        "8000-DEAD",
        "9000-ALSO-DEAD",
    ]


def test_fall_through_and_sections_keep_paragraphs_alive():
    tokens = estate.tokenize(
        _fixed(
            "PROCEDURE DIVISION.",
            "MAIN-PARA.",
            "    PERFORM WORK-SEC.",
            "    GO TO LAST-PARA.",
            "NEVER-PARA.",
            "    DISPLAY 'X'.",
            "WORK-SEC SECTION.",
            "WORK-A.",
            "    DISPLAY 'A'.",
            "WORK-B.",
            "    DISPLAY 'B'.",
            "LAST-PARA.",
            "    DISPLAY 'C'.",
            "AFTER-LAST.",
            "    STOP RUN.",
        ),
        "x",
    )
    paragraphs, _ = estate._procedure(tokens[3:])
    assert [p.name for p in dead_paragraphs(paragraphs)] == ["NEVER-PARA"]


def test_a_paragraph_only_after_the_end_of_a_perform_is_dead():
    # LAST-PARA is behind an EXIT that is only reached inside its PERFORM.
    def para(name: str, line: int, **more) -> estate.Paragraph:
        return estate.Paragraph(name, None, "cbl/X.cbl", line, **more)

    paragraphs = [
        para("MAIN", 1, performs=[("WORK", "WORK-EXIT")], falls_through=False),
        para("WORK", 2, gotos=["WORK-EXIT"]),
        para("WORK-EXIT", 3),
        para("LAST-PARA", 4),
    ]
    assert [p.name for p in dead_paragraphs(paragraphs)] == ["LAST-PARA"]
    paragraphs[0].gotos.append("WORK")  # reached outside the PERFORM too
    assert dead_paragraphs(paragraphs) == []


def test_next_sentence_inside_a_loop_is_a_hazard():
    main = estate.load(ESTATE).program("MAINPGM")
    assert main is not None
    (hazard,) = next_sentence_hazards(main)
    assert hazard.where == "cbl/MAINPGM.cbl:33"
    assert "leaves the loop" in hazard.detail and "line 36" in hazard.detail


def test_a_variable_length_fd_says_its_sizes_and_length_item():
    """R9: RECORD IS VARYING IN SIZE [FROM min] TO max DEPENDING ON item."""

    from cobcrab.estate import _varying

    words = "VBRC-FILE RECORDING MODE IS V RECORD IS VARYING IN SIZE FROM 10 TO 80"
    assert _varying([*words.split(), "DEPENDING", "ON", "WS-RECD-LEN"]) == (
        10,
        80,
        "WS-RECD-LEN",
    )
    assert _varying("F RECORD IS VARYING TO 80".split()) == (0, 80, None)
    assert _varying("F RECORD CONTAINS 80 CHARACTERS".split()) is None


def _dead(*lines: str) -> list[str]:
    tokens = estate.tokenize(_fixed("PROCEDURE DIVISION.", *lines), "x")
    paragraphs, _ = estate._procedure(tokens[3:])
    return [p.name for p in dead_paragraphs(paragraphs)]


def test_nothing_goes_on_after_a_perform_that_never_comes_back():
    """X10: CBSA ends its tasks in a paragraph it PERFORMs."""

    ends = [
        "MAIN-PARA.",
        "    DISPLAY 'A'.",
        "    PERFORM GET-OUT.",
        "AFTER-IT.",
        "    DISPLAY 'B'.",
        "GET-OUT.",
        "    GOBACK.",
    ]
    assert _dead(*ends) == ["AFTER-IT"]
    # It may come back: by falling out of its end, or by an EXIT.
    assert _dead(*ends[:-1], "    DISPLAY 'C'.") == []
    maybe = "    IF A = 1 EXIT PARAGRAPH END-IF GOBACK."
    assert _dead(*ends[:-1], maybe) == []
    # Under a condition the PERFORM is not all that may happen.
    assert _dead(*ends[:2], "    IF A = 1 PERFORM GET-OUT END-IF.", *ends[3:]) == []


def test_a_perform_that_only_goes_on_to_the_end_does_not_come_back_either():
    assert _dead(
        "MAIN-PARA.",
        "    PERFORM FIRST-WAY.",
        "AFTER-IT.",
        "    DISPLAY 'B'.",
        "FIRST-WAY.",
        "    PERFORM GET-OUT.",
        "GET-OUT.",
        "    GOBACK.",
    ) == ["AFTER-IT"]
