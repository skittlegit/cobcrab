"""R6: run any batch program the program model describes under GnuCOBOL.

The behaviour oracle for every scaffold, as R4 built it for CBACT04C:

- the program is compiled with cobc (``-std=ibm`` and the estate's sign
  convention) together with stubs for the LE services it CALLs
  (``CEE3ABD``: end the run with the abend code as the return code) and
  the COBOL models of the assembler routines it CALLs (``routines/``);
  each model appends a line per call to the call log (``CALLS``), which is
  an output of the run like any file;
- what the program ACCEPTs from SYSIN is the ``SYSIN`` input, given to it
  on standard input as libcob reads it;
- a program run with a JCL PARM gets a driver that passes it the way z/OS
  does (a halfword length, then the text);
- every indexed file it reads is built from its unloaded form
  (``<DD>.IMG``, records in key order) by a generated loader that declares
  the same keys, IDCAMS REPRO's job; sequential inputs are used as they are;
- a program with EXEC SQL is compiled from its translation (``sql``) with
  the model of Db2 linked in; its tables are files of their rows in key
  order, read when it starts and written when it ends;
- a program with DL/I runs under a generated main program that gives it its
  PCBs (``ims``), with the model of IMS linked in; each segment type is such
  a file too;
- afterwards every indexed file it writes is unloaded in key order to
  ``<DD>.OUT``, so outputs compare as plain bytes.

A run is a directory: the input files in, the outputs, stdout and the exit
code out. ``COB_CURRENT_DATE`` fixes FUNCTION CURRENT-DATE.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from . import cobc, ims, sql
from .program import ROUTINES, FileSpec, ProgramSpec

NOW = "2022/07/19 01:02:03.00"  # the fraction makes cobc's hundredths 00
SIGN_FLAGS = {"ebcdic": ("-fsign=EBCDIC",), "ascii": ()}
CALL_LOG = "CALLS"  # where the routine models log their calls
SYSIN = "SYSIN"  # the input a program ACCEPTs, a line per ACCEPT
TRACE_FORMAT = "%L|%S"  # each traced line: its number, then what ran

_STUBS = {
    "CEE3ABD": """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CEE3ABD.
      * LE's abend service: end the run now, the abend code as the return
      * code. libcob closes the open files at STOP RUN.
       DATA DIVISION.
       LINKAGE SECTION.
       01  LK-ABCODE             PIC S9(9) BINARY.
       01  LK-TIMING             PIC S9(9) BINARY.
       PROCEDURE DIVISION USING LK-ABCODE LK-TIMING.
           MOVE LK-ABCODE TO RETURN-CODE
           STOP RUN.
""",
    "CEEGMT": """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CEEGMT.
      * LE's CEEGMT: Greenwich Mean Time, as the Lilian day (1 is 15
      * October 1582) and the seconds since the day before it began. The
      * run's clock is taken for GMT, and has no hundredths.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-NOW.
           05  WS-DATE           PIC 9(8).
           05  WS-HH             PIC 99.
           05  WS-MI             PIC 99.
           05  WS-SS             PIC 99.
           05  FILLER            PIC X(7).
       01  WS-SECONDS            PIC 9(14).
       LINKAGE SECTION.
       01  LK-LILIAN             PIC S9(8) BINARY.
       01  LK-SECONDS            COMP-2.
       01  LK-FC                 PIC X(12).
       PROCEDURE DIVISION USING LK-LILIAN LK-SECONDS LK-FC.
           MOVE FUNCTION CURRENT-DATE TO WS-NOW
           COMPUTE LK-LILIAN = FUNCTION INTEGER-OF-DATE(WS-DATE) + 6653
           COMPUTE WS-SECONDS = LK-LILIAN * 86400 + WS-HH * 3600
                                + WS-MI * 60 + WS-SS
           MOVE WS-SECONDS TO LK-SECONDS
           MOVE LOW-VALUES TO LK-FC
           GOBACK.
""",
    "CEEDATM": """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CEEDATM.
      * LE's CEEDATM: CEEGMT's seconds as text, by a picture; this one
      * alone.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-SECONDS            PIC 9(14).
       01  WS-DAY                PIC 9(8).
       01  WS-REST               PIC 9(8).
       01  WS-OUT.
           05  WS-DATE           PIC 9(8).
           05  WS-HH             PIC 99.
           05  WS-MI             PIC 99.
           05  WS-SS             PIC 99.
       LINKAGE SECTION.
       01  LK-SECONDS            COMP-2.
       01  LK-PICTURE.
           05  LK-LENGTH         PIC S9(4) BINARY.
           05  LK-TEXT           PIC X(14).
       01  LK-OUT                PIC X(80).
       01  LK-FC                 PIC X(12).
       PROCEDURE DIVISION USING LK-SECONDS LK-PICTURE LK-OUT LK-FC.
           IF LK-LENGTH NOT = 14 OR LK-TEXT NOT = 'YYYYMMDDHHMISS'
               DISPLAY 'CEEDATM: picture not in the model: ' LK-TEXT
                   UPON SYSERR
               STOP RUN RETURNING 99
           END-IF
           MOVE LK-SECONDS TO WS-SECONDS
           DIVIDE WS-SECONDS BY 86400 GIVING WS-DAY REMAINDER WS-REST
           COMPUTE WS-DATE = FUNCTION DATE-OF-INTEGER(WS-DAY - 6653)
           DIVIDE WS-REST BY 3600 GIVING WS-HH REMAINDER WS-REST
           DIVIDE WS-REST BY 60 GIVING WS-MI REMAINDER WS-SS
           MOVE WS-OUT TO LK-OUT
           MOVE LOW-VALUES TO LK-FC
           GOBACK.
""",
}


def driver_source(program: str) -> str:
    return f"""\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. PARMDRV.
      * The JCL PARM as z/OS passes it: a halfword length, the text.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  ARG-TEXT              PIC X(100) VALUE SPACES.
       01  PARM-AREA.
           05  PARM-LEN          PIC S9(4) COMP.
           05  PARM-TEXT         PIC X(100).
       PROCEDURE DIVISION.
           ACCEPT ARG-TEXT FROM ARGUMENT-VALUE
           MOVE ARG-TEXT TO PARM-TEXT
           MOVE FUNCTION LENGTH(FUNCTION TRIM(ARG-TEXT TRAILING))
             TO PARM-LEN
           CALL '{program}' USING PARM-AREA
           STOP RUN.
"""


def stub_source(name: str) -> str:
    return _STUBS[name]


def loaded(spec: ProgramSpec) -> list[FileSpec]:
    """Indexed files the program reads: the loader builds them."""

    return [
        f
        for f in spec.files
        if f.organization == "indexed" and f.opens & {"INPUT", "I-O"}
    ]


def unloaded(spec: ProgramSpec) -> list[FileSpec]:
    """Indexed files the program writes: the unloader dumps them."""

    return [
        f
        for f in spec.files
        if f.organization == "indexed" and f.opens & {"OUTPUT", "I-O", "EXTEND"}
    ]


def inputs(spec: ProgramSpec) -> list[FileSpec]:
    return [f for f in spec.files if f.opens & {"INPUT", "I-O", "EXTEND"}]


def outputs(spec: ProgramSpec) -> list[FileSpec]:
    return [f for f in spec.files if f.opens & {"OUTPUT", "I-O", "EXTEND"}]


def output_names(spec: ProgramSpec) -> list[str]:
    """What a run's outputs are named: each output file's DD, then the
    call log if the program calls a modelled routine."""

    return [f.dd for f in outputs(spec)] + ([CALL_LOG] if spec.modelled else [])


def stdin(spec: ProgramSpec, files: dict[str, bytes]) -> bytes | None:
    """Standard input for a run: SYSIN, for a program that ACCEPTs it."""

    return files.get(SYSIN, b"") if spec.sysin else None


def _record_fields(prefix: str, f: FileSpec) -> list[str]:
    """FD entries laying out the keys at their offsets, FILLER between."""

    assert f.key is not None and f.record_len is not None
    keys = sorted(
        [("K", f.key)] + [(f"A{i}", k) for i, k in enumerate(f.alternates)],
        key=lambda item: item[1].offset,
    )
    lines, at = [], 0
    for suffix, key in keys:
        if key.offset > at:
            lines.append(f"           05  FILLER PIC X({key.offset - at}).")
        if key.offset < at:
            raise ValueError(f"{f.select}: overlapping keys")
        lines.append(f"           05  {prefix}-{suffix} PIC {key.picture}.")
        at = key.offset + key.length
    if f.record_len > at:
        lines.append(f"           05  FILLER PIC X({f.record_len - at}).")
    return lines


def _select(prefix: str, f: FileSpec, access: str) -> list[str]:
    lines = [
        f"           SELECT {prefix} ASSIGN TO '{f.dd}'",
        "               ORGANIZATION IS INDEXED",
        f"               ACCESS MODE IS {access}",
        f"               RECORD KEY IS {prefix}-K",
    ]
    lines += [
        f"               ALTERNATE RECORD KEY IS {prefix}-A{i}"
        for i in range(len(f.alternates))
    ]
    lines.append(f"               FILE STATUS IS {prefix}-S.")
    return lines


def _program(
    name: str, select: list[str], fd: list[str], ws: list[str], proc: list[str]
):
    return "\n".join(
        [
            "       IDENTIFICATION DIVISION.",
            f"       PROGRAM-ID. {name}.",
            "       ENVIRONMENT DIVISION.",
            "       INPUT-OUTPUT SECTION.",
            "       FILE-CONTROL.",
            *select,
            "       DATA DIVISION.",
            "       FILE SECTION.",
            *fd,
            "       WORKING-STORAGE SECTION.",
            *ws,
            "       PROCEDURE DIVISION.",
            *proc,
            "           STOP RUN.",
            "",
        ]
    )


def loader_source(files: list[FileSpec]) -> str:
    """IDCAMS REPRO for each file: ``<DD>.IMG`` (sequential) into ``<DD>``."""

    select, fd, ws, proc = [], [], ["       01  EOF PIC X."], []
    for n, f in enumerate(files, 1):
        i, o = f"I{n}", f"O{n}"
        select += [
            f"           SELECT {i} ASSIGN TO '{f.dd}.IMG'",
            "               ORGANIZATION IS SEQUENTIAL",
            f"               FILE STATUS IS {i}-S.",
            *_select(o, f, "RANDOM"),
        ]
        fd += [
            f"       FD  {i}.",
            f"       01  {i}-REC PIC X({f.record_len}).",
            f"       FD  {o}.",
            f"       01  {o}-REC.",
            *_record_fields(o, f),
        ]
        ws += [f"       01  {i}-S PIC XX.", f"       01  {o}-S PIC XX."]
        proc += [
            f"           OPEN INPUT {i}",
            f"           IF {i}-S = '00'",
            f"               OPEN OUTPUT {o}",
            "               MOVE 'N' TO EOF",
            "               PERFORM UNTIL EOF = 'Y'",
            f"                   READ {i}",
            "                       AT END MOVE 'Y' TO EOF",
            "                       NOT AT END",
            f"                         WRITE {o}-REC FROM {i}-REC",
            f"                         IF {o}-S NOT = '00'",
            f"                           DISPLAY 'LOAD {f.dd} ' {o}-S",
            "                           MOVE 8 TO RETURN-CODE",
            "                         END-IF",
            "                   END-READ",
            "               END-PERFORM",
            f"               CLOSE {i} {o}",
            "           END-IF",
        ]
    return _program("LOADKSDS", select, fd, ws, proc)


def unloader_source(files: list[FileSpec]) -> str:
    """REPRO back out: each file in key order to ``<DD>.OUT``."""

    select, fd, ws, proc = [], [], ["       01  EOF PIC X."], []
    for n, f in enumerate(files, 1):
        a, u = f"A{n}", f"U{n}"
        select += [
            *_select(a, f, "SEQUENTIAL"),
            f"           SELECT {u} ASSIGN TO '{f.dd}.OUT'",
            "               ORGANIZATION IS SEQUENTIAL.",
        ]
        fd += [
            f"       FD  {a}.",
            f"       01  {a}-REC.",
            *_record_fields(a, f),
            f"       FD  {u}.",
            f"       01  {u}-REC PIC X({f.record_len}).",
        ]
        ws += [f"       01  {a}-S PIC XX."]
        proc += [
            f"           OPEN INPUT {a}",
            f"           IF {a}-S = '00'",
            f"               OPEN OUTPUT {u}",
            "               MOVE 'N' TO EOF",
            "               PERFORM UNTIL EOF = 'Y'",
            f"                   READ {a} NEXT",
            "                       AT END MOVE 'Y' TO EOF",
            f"                       NOT AT END WRITE {u}-REC FROM {a}-REC",
            "                   END-READ",
            "               END-PERFORM",
            f"               CLOSE {a} {u}",
            "           END-IF",
        ]
    return _program("UNLOAD", select, fd, ws, proc)


def compile_executable(
    work: Path, out: str, sources: list[Path], flags: tuple[str, ...]
) -> Path:
    command = [cobc.find_cobc(), "-x", *flags, "-o", out, *map(str, sources)]
    built = subprocess.run(
        command, cwd=work, capture_output=True, text=True, errors="replace"
    )
    if built.returncode != 0:
        raise RuntimeError(f"cobc {out} failed:\n{built.stderr[-2000:]}")
    return work / out


@dataclass
class Build:
    spec: ProgramSpec
    program: Path
    loader: Path | None
    unloader: Path | None


def build(
    spec: ProgramSpec,
    root: Path,
    work: Path,
    sign: str = "ebcdic",
    name: str | None = None,
    extra: tuple[str, ...] = (),
) -> Build:
    """Compile the program, its driver and stubs, the loader and unloader."""

    if spec.blockers:
        raise ValueError(f"{spec.name} cannot run under the oracle: {spec.blockers}")
    work = work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    flags = ("-std=ibm", *SIGN_FLAGS[sign])
    includes = tuple(
        arg for d in spec.include_dirs for arg in ("-I", str((root / d).resolve()))
    )
    sources = [(root / spec.path).resolve()]
    model: list[Path] = []
    if spec.translated:
        from . import cics

        dirs = [(root / d).resolve() for d in spec.include_dirs]
        sources = [sql.source_files(spec.translated, spec.name, dirs, work)]
        includes = ("-I", str(work / "copy"), *sql.FLAGS)
        includes += ("-lpthread", "-ldl", "-lm")
        model = [cics.staticlib()]
    for call in spec.calls:
        if call in spec.modelled:
            sources.append(ROUTINES / f"{call}.cbl")
            continue
        stub = work / f"{call}.cbl"
        stub.write_text(stub_source(call), encoding="ascii", newline="\n")
        sources.append(stub)
    linking = ("-fstatic-call",) if spec.calls or spec.translated else ()
    if spec.takes_parm:
        driver = work / "PARMDRV.cbl"
        driver.write_text(driver_source(spec.name), encoding="ascii", newline="\n")
        sources.insert(0, driver)
        linking = ("-fstatic-call",)
    if spec.ims:
        driver = work / "DLIDRV.cbl"
        text = ims.driver_source(spec.name, spec.ims)
        driver.write_text(text, encoding="ascii", newline="\n")
        sources.insert(0, driver)
    program = compile_executable(
        work,
        name or spec.name.lower(),
        [*sources, *model],
        (*flags, *extra, *linking, *includes),
    )

    def helper(out: str, text: str) -> Path:
        (work / f"{out}.cbl").write_text(text, encoding="ascii", newline="\n")
        return compile_executable(work, out, [work / f"{out}.cbl"], ("-std=ibm",))

    load = loaded(spec)
    unload = unloaded(spec)
    return Build(
        spec,
        program,
        helper("loadksds", loader_source(load)) if load else None,
        helper("unload", unloader_source(unload)) if unload else None,
    )


def write_tables(spec: ProgramSpec, where: Path) -> None:
    """What the models of Db2 and IMS read the program's statements from."""

    if spec.sql:
        _sql_tables(spec.sql, where)
    if spec.ims:
        ims.write_tables(spec.ims, where)


def _sql_tables(prepared: sql.Prepared, where: Path) -> None:

    text = "".join(line + "\n" for line in prepared.table)
    (where / "SQL.TAB").write_text(text, encoding="latin-1", newline="\n")
    text = sql.definitions(prepared.tables)
    (where / "TABLES").write_text(text, encoding="ascii", newline="\n")


@dataclass
class Outcome:
    stdout: bytes
    exit_code: int
    outputs: dict[str, bytes | None]  # DD name to its bytes after the run


def environment(now: str = NOW) -> dict[str, str]:
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("DD_")}
    env["COB_CURRENT_DATE"] = now
    return env


def _read(path: Path) -> bytes | None:
    return path.read_bytes() if path.exists() else None


def run(
    b: Build,
    files: dict[str, bytes],
    run_dir: Path,
    parm: str | None = None,
    now: str = NOW,
    timeout: int = 60,
    trace: Path | None = None,
) -> Outcome:
    """Run on ``files`` (DD name to bytes; indexed ones in key order).

    ``trace``: where a build compiled with ``-ftraceall`` writes the line
    of every statement it runs (``TRACE_FORMAT``)."""

    run_dir.mkdir(parents=True)
    env = environment(now)
    if trace is not None:
        env.update(
            COB_SET_TRACE="Y", COB_TRACE_FILE=str(trace), COB_TRACE_FORMAT=TRACE_FORMAT
        )
    for f in b.spec.files:
        env.pop(f.dd, None)
    indexed = {f.dd for f in loaded(b.spec)}
    for dd, data in files.items():
        (run_dir / (f"{dd}.IMG" if dd in indexed else dd)).write_bytes(data)
    if b.loader is not None:
        done = subprocess.run(
            [str(b.loader)], cwd=run_dir, capture_output=True, timeout=timeout
        )
        if done.returncode != 0 or done.stdout.strip():
            raise RuntimeError(f"load failed: {done.stdout!r}")
        for dd in indexed & set(files):
            (run_dir / f"{dd}.IMG").unlink()
    write_tables(b.spec, run_dir)
    command = [str(b.program)] + ([parm or ""] if b.spec.takes_parm else [])
    ran = subprocess.run(
        command,
        cwd=run_dir,
        env=env,
        input=stdin(b.spec, files),
        capture_output=True,
        timeout=timeout,
    )
    if missing := re.search(rb"module '\S+' not found", ran.stderr):
        raise RuntimeError(f"{b.spec.name}: {missing[0].decode()}")
    if b.unloader is not None:
        subprocess.run([str(b.unloader)], cwd=run_dir, check=True, capture_output=True)
    written = {f.dd for f in unloaded(b.spec)}
    result = {}
    for f in outputs(b.spec):
        if f.dd in written:
            result[f.dd] = _read(run_dir / f"{f.dd}.OUT")
        else:
            result[f.dd] = _read(run_dir / f.dd)
    if b.spec.modelled:
        result[CALL_LOG] = _read(run_dir / CALL_LOG)
    return Outcome(ran.stdout, ran.returncode, result)


# --------------------------------------------------------------------------
# goldens: a scenario and what the original did on it
# --------------------------------------------------------------------------


def _latin1(data: bytes | None) -> str | None:
    return None if data is None else data.decode("latin-1")


def _bytes(text: str | None) -> bytes | None:
    return None if text is None else text.encode("latin-1")


@dataclass
class Golden:
    name: str
    parm: str
    now: str
    files: dict[str, bytes]  # inputs, DD name to bytes
    stdout: bytes
    exit_code: int  # as the shell sees it, 0-255
    outputs: dict[str, bytes | None]  # None: the run left no such file

    def to_json(self) -> str:
        """One line of a crate's ``tests/goldens.jsonl`` (bytes as latin-1)."""

        return json.dumps(
            {
                "name": self.name,
                "parm": self.parm,
                "now": self.now,
                "files": {dd: _latin1(d) for dd, d in self.files.items()},
                "stdout": _latin1(self.stdout),
                "exit_code": self.exit_code,
                "outputs": {dd: _latin1(d) for dd, d in self.outputs.items()},
            },
            sort_keys=True,
        )

    @classmethod
    def from_json(cls, line: str) -> Golden:
        case = json.loads(line)
        return cls(
            case["name"],
            case["parm"],
            case["now"],
            {dd: _bytes(d) or b"" for dd, d in case["files"].items()},
            _bytes(case["stdout"]) or b"",
            case["exit_code"],
            {dd: _bytes(d) for dd, d in case["outputs"].items()},
        )


def read_goldens(path: Path) -> list[Golden]:
    text = path.read_text(encoding="utf-8") if path.exists() else ""
    return [Golden.from_json(line) for line in text.splitlines() if line.strip()]


def write_goldens(path: Path, goldens: list[Golden]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = "".join(g.to_json() + "\n" for g in goldens)
    path.write_text(text, encoding="utf-8", newline="\n")


def record(
    b: Build, cases, work: Path, timeout: int = 30
) -> tuple[list[Golden], list[str]]:
    """Run each scenario (``name``, ``files``, ``parm``, ``now``); a run
    that does not finish in ``timeout`` seconds is left out and named."""

    goldens, skipped = [], []
    for case in cases:
        try:
            ran = run(
                b, case.files, work / case.name, parm=case.parm, now=case.now,
                timeout=timeout,
            )  # fmt: skip
        except subprocess.TimeoutExpired:
            skipped.append(case.name)
            continue
        goldens.append(
            Golden(
                case.name,
                case.parm,
                case.now,
                dict(case.files),
                ran.stdout,
                ran.exit_code & 0xFF,
                ran.outputs,
            )  # fmt: skip
        )
    return goldens, skipped
