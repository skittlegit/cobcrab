"""X1: CICS online programs under the oracle.

GnuCOBOL cannot compile ``EXEC CICS``. This module does what IBM's CICS
translator does, for a model of CICS instead of CICS:

- each ``EXEC CICS ... END-EXEC`` becomes
  ``CALL 'CICSCALL' USING DFHEIBLK BY CONTENT '<id>' <arguments>``, on the
  same source lines, so every line keeps its number; literals go to the
  command table (``CICS.TAB``) and data items are passed with their
  lengths. RETURN and ABEND are followed by GOBACK, and XCTL by GOBACK if
  it worked. A HANDLE CONDITION makes the commands after it branch to its
  label on that condition (in source order: the translator does not
  follow the flow of control). After HANDLE ABEND LABEL, the model says
  (RETURN-CODE 1) when an abend goes to the label;
- ``DFHRESP(NAME)`` becomes its number;
- the LINKAGE SECTION gets DFHEIBLK, and the PROCEDURE DIVISION takes
  ``USING DFHEIBLK DFHCOMMAREA``.

The translated text is compiled in cobc's variable format (columns 8 to
250), so a CALL longer than the command it replaces still fits on its
lines; columns 73 to 80 of every source and copybook, sequence numbers in
CardDemo, are blanked first. A program's EXEC SQL is translated before its
EXEC CICS (``sql``), and its Db2 tables are part of the region.

A subprogram the programs CALL is linked in as it is, and CANCELed after
each task with the program that CALLed it. A session can also run one
alone: ``CICSMAIN`` CALLs it on the bytes of the commarea and logs what it
gave back.

A build links every translated program with a generated main program
(``CICSMAIN``) and the CICS model, ``rust/cobol-cics``, as a static
library. The same model runs a Rust port, so the original and the port
differ only where the programs do. A run is a session: the region's
definitions (transactions from the CSD, files from the CSD and the
IDCAMS clusters, maps from the symbolic map copybooks), the files'
records, and the terminal's inputs. Its outcome is the model's log of
every command and the files afterwards.
"""

from __future__ import annotations

import contextlib
import json
import re
import shutil
import subprocess
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from . import bms, copybook, estate, ims, mq, oracle, program, sql

ROOT = Path(__file__).resolve().parents[2]
CICS = ROOT / "cics"  # DFHEIBLK, DFHAID, DFHBMSCA
AREA_END = 250  # the last column of variable format
MAX_ARGS = 24  # CICSCALL's arguments after the id
TRACE_KB = 65_536  # a traced run's files, at most

# DFHRESP's numbers, as IBM's tables of EXEC CICS response codes give them.
RESP = {
    "NORMAL": 0,
    "ERROR": 1,
    "EOF": 4,
    "TERMIDERR": 11,
    "FILENOTFOUND": 12,
    "NOTFND": 13,
    "DUPREC": 14,
    "DUPKEY": 15,
    "INVREQ": 16,
    "IOERR": 17,
    "NOSPACE": 18,
    "NOTOPEN": 19,
    "ENDFILE": 20,
    "ILLOGIC": 21,
    "LENGERR": 22,
    "PGMIDERR": 27,
    "TRANSIDERR": 28,
    "ENDDATA": 29,
    "MAPFAIL": 36,
    "SYSIDERR": 53,
    "CONTAINERERR": 110,
    "NOTFINISHED": 113,
    "CHANNELERR": 122,
}
# DFHVALUE's, as IBM's table of CVDAs gives them.
CVDA = {
    "UCTRAN": 450,
    "NOUCTRAN": 451,
    "TRANIDONLY": 452,
    "ABEND": 900,
    "NORMAL": 1016,
    "SECERROR": 1214,
}

# Options whose value is a procedure name, not data.
_LABELS = {"LABEL"} | set(RESP)
# Commands after which the program does not go on.
_ENDS = {"RETURN": "GOBACK", "ABEND": "GOBACK", "XCTL": "IF EIBRESP = 0 GOBACK END-IF"}


_LINK = {"PROGRAM", "COMMAREA", "LENGTH", "RESP", "RESP2", "NOHANDLE", "SYNCONRETURN"}


class TranslationError(ValueError):
    pass


# --------------------------------------------------------------------------
# the translator
# --------------------------------------------------------------------------


def strip_columns(text: str) -> str:
    """Columns 1 to 72 of every line: what fixed format reads."""

    return "\n".join(line[:72].rstrip() for line in text.splitlines()) + "\n"


def _is_comment(line: str) -> bool:
    return len(line) > 6 and line[6] in "*/Dd"  # D: only in debugging mode


@dataclass
class Command:
    name: str
    options: list[tuple[str, str | None]]  # (option, value), in order
    line: int  # where EXEC CICS is, 1-based

    def value(self, option: str) -> str | None:
        return next((v for k, v in self.options if k == option), None)

    def has(self, option: str) -> bool:
        return any(k == option for k, _ in self.options)


def parse_command(text: str, line: int = 0) -> Command:
    """The words between ``EXEC CICS`` and ``END-EXEC``."""

    words: list[tuple[str, str | None]] = []
    i, n = 0, len(text)
    while i < n:
        if text[i].isspace():
            i += 1
            continue
        m = re.match(r"[A-Z0-9][A-Z0-9-]*", text[i:], re.I)
        if not m:
            raise TranslationError(f"line {line}: cannot read {text[i:]!r}")
        word = m.group().upper()
        i += m.end()
        while i < n and text[i].isspace():
            i += 1
        value = None
        if i < n and text[i] == "(":
            depth, j, quote = 0, i, None
            while j < n:
                c = text[j]
                if quote:
                    if c == quote:
                        quote = None
                elif c in "'\"":
                    quote = c
                elif c == "(":
                    depth += 1
                elif c == ")":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            value = " ".join(text[i + 1 : j].split())
            i = j + 1
        words.append((word, value))
    if not words:
        raise TranslationError(f"line {line}: an empty EXEC CICS")
    name, first = words[0]
    if first is not None:
        raise TranslationError(f"line {line}: {name} takes no value")
    return Command(name, words[1:], line)


@dataclass
class Block:
    first: int  # 0-based line index of EXEC CICS
    last: int  # 0-based line index of END-EXEC
    prefix: str  # area text before EXEC CICS
    suffix: str  # area text after END-EXEC
    text: str  # between them


def _quoted(before: str) -> bool:
    """Whether what follows is in a literal."""

    quote = ""
    for c in before:
        if quote:
            quote = "" if c == quote else quote
        elif c in "'\"":
            quote = c
    return bool(quote)


def blocks(lines: list[str], kind: str = "CICS") -> list[Block]:
    """Every ``EXEC kind`` ... ``END-EXEC``."""

    out: list[Block] = []
    i = 0
    while i < len(lines):
        line = lines[i]
        area = line[7:]
        m = None if _is_comment(line) else re.search(rf"\bEXEC\s+{kind}\b", area, re.I)
        if not m or _quoted(area[: m.start()]):
            i += 1
            continue
        prefix, rest, first = area[: m.start()], area[m.end() :], i
        body: list[str] = []
        while True:
            end = re.search(r"\bEND-EXEC\b", rest, re.I)
            if end:
                body.append(rest[: end.start()])
                out.append(Block(first, i, prefix, rest[end.end() :], " ".join(body)))
                break
            body.append(rest)
            i += 1
            while i < len(lines) and _is_comment(lines[i]):
                i += 1
            if i >= len(lines):
                raise TranslationError(
                    f"line {first + 1}: EXEC {kind} without END-EXEC"
                )
            rest = lines[i][7:]
        i += 1
    return out


def _literal(value: str) -> str | None:
    if len(value) >= 2 and value[0] in "'\"" and value[-1] == value[0]:
        return value[1:-1]
    if re.fullmatch(r"[+-]?\d+", value):
        return value
    return None


@dataclass
class Translation:
    text: str  # the program, translated
    table: list[str]  # its CICS.TAB lines
    commands: list[Command]


def _one_period(lines: list[str]) -> list[str]:
    """Without the periods alone on a line after a sentence that has ended:
    they end nothing, and cobc leaves the lines up to them out of its count,
    so its trace would name wrong lines from there on."""

    ended = False
    out = []
    for line in lines:
        code = "" if _is_comment(line) else line[7:].strip()
        if code == "." and ended:
            line = line.replace(".", " ")
        elif code:
            ended = code.endswith(".")
        out.append(line)
    return out


def translate(
    program: str, text: str, commarea: bool = False, linked: bool = False
) -> Translation:
    """Translate one program's source (columns past 72 already blank).
    ``commarea``: a copybook declares its DFHCOMMAREA. ``linked``: others
    LINK to it, so an abend in it may go to an exit of theirs."""

    lines = _one_period(text.splitlines())
    table: list[str] = []
    commands: list[Command] = []
    handled: dict[str, str] = {}  # condition -> label
    found = blocks(lines)
    parsed = [parse_command(b.text, b.first + 1) for b in found]
    exits = {
        c.value("LABEL")
        for c in parsed
        if c.name == "HANDLE" and c.has("ABEND") and c.has("LABEL")
    }
    if len(exits) > 1:
        raise TranslationError(f"HANDLE ABEND names {len(exits)} labels")
    for n, (b, c) in enumerate(zip(found, parsed, strict=True), 1):
        commands.append(c)
        ident = f"{program:<8.8}{n:04d}"
        args: list[str] = []
        entry = [ident, c.name]
        options = list(c.options)
        for default, suffix in (("FROM", "O"), ("INTO", "I")):
            wanted = (c.name, default) in {("SEND", "FROM"), ("RECEIVE", "INTO")}
            if wanted and c.has("MAP") and not c.has(default) and not c.has("MAPONLY"):
                map_name = _literal(c.value("MAP") or "")
                if map_name is None:
                    raise TranslationError(f"line {c.line}: MAP is not a literal")
                options.append((default, map_name + suffix))
        for option, value in options:
            if value is None:
                entry.append(option)
            elif (lit := _literal(value)) is not None or option in _LABELS:
                entry.append(f"{option}='{lit if lit is not None else value}'")
            elif value.upper().startswith("LENGTH OF "):
                entry.append(f"{option}=#{len(args)}")
                args.append(f"BY CONTENT {value}")
            else:
                entry.append(f"{option}=@{len(args)}")
                args += [f"BY REFERENCE {value}", f"BY CONTENT LENGTH OF {value}"]
        if len(args) > MAX_ARGS:
            raise TranslationError(f"line {c.line}: {len(args)} arguments")
        if c.name == "HANDLE" and c.has("CONDITION"):
            for option, value in c.options:
                if option in RESP:
                    if value:
                        handled[option] = value
                    else:
                        handled.pop(option, None)
        statement = [f"CALL 'CICSCALL' USING DFHEIBLK BY CONTENT '{ident}'", *args]
        if handled and c.name != "HANDLE" and not (c.has("RESP") or c.has("NOHANDLE")):
            entry.append("HANDLED=" + ",".join(sorted(handled)))
            statement += [
                f"IF EIBRESP = {RESP[cond]} GO TO {label} END-IF"
                for cond, label in sorted(handled.items())
            ]
        abends = c.name != "HANDLE" and not (c.has("RESP") or c.has("NOHANDLE"))
        if c.name == "LINK":
            if any(option not in _LINK for option, _ in c.options):
                raise TranslationError(f"line {c.line}: LINK other than by COMMAREA")
            area = c.value("COMMAREA") or "OMITTED"
            statement.append(
                f"IF RETURN-CODE = 3 CALL 'CICSLINK' USING DFHEIBLK {area} END-IF"
            )
            abends = True  # an abend of the program is no condition of LINK
        if c.name == "RUN":
            child = "IF RETURN-CODE = 3 CALL 'CICSLINK' USING DFHEIBLK OMITTED END-IF"
            statement.append(child)
        if exits and abends:
            (label,) = exits
            statement.append(f"IF RETURN-CODE = 1 GO TO {label} END-IF")
        if linked and abends and c.name not in _ENDS:
            statement.append("IF RETURN-CODE = 2 GOBACK END-IF")
        if c.name in _ENDS:
            ends = _ENDS[c.name]
            if c.name == "RETURN" and c.has("RESP"):
                ends = _ENDS["XCTL"]
            statement.append(ends)
        table.append("\t".join(entry))
        _place(lines, b, " ".join(statement))
    for i, line in enumerate(lines):
        if not _is_comment(line):
            lines[i] = _conditions(line, i + 1)
    _linkage(lines, commarea)
    return Translation("\n".join(lines) + "\n", table, commands)


def _conditions(line: str, number: int) -> str:
    """DFHRESP(NAME) and DFHVALUE(NAME) as their numbers."""

    def value(m: re.Match[str]) -> str:
        function, name = m[1].upper(), m[2].upper()
        known = RESP if function == "DFHRESP" else CVDA
        if name not in known:
            raise TranslationError(f"line {number}: {function}({name})")
        return str(known[name])

    pattern = r"\b(DFHRESP|DFHVALUE)\s*\(\s*([A-Z0-9]+)\s*\)"
    return re.sub(pattern, value, line, flags=re.I)


def _place(lines: list[str], b: Block, statement: str) -> None:
    """Put ``statement`` where the block was, on its lines."""

    code = [i for i in range(b.first, b.last + 1) if not _is_comment(lines[i])]
    width = AREA_END - 7
    words = statement.split(" ")
    filled: list[str] = []
    current = b.prefix.rstrip() if b.prefix.strip() else b.prefix
    for word in words:
        candidate = f"{current} {word}" if current.strip() else current + word
        if len(candidate) > width and current:
            filled.append(current)
            current = "    " + word
        else:
            current = candidate
    current += b.suffix.rstrip() if b.suffix.strip() in {"", "."} else " " + b.suffix
    filled.append(current)
    if len(filled) > len(code):
        raise TranslationError(f"line {b.first + 1}: the CALL does not fit its lines")
    for k, i in enumerate(code):
        head = lines[i][:7].ljust(7)
        lines[i] = (head + filled[k]).rstrip() if k < len(filled) else head.rstrip()


def _linkage(lines: list[str], commarea: bool) -> None:
    code = [(i, line) for i, line in enumerate(lines) if not _is_comment(line)]
    linkage = next(
        (i for i, ln in code if re.search(r"\bLINKAGE\s+SECTION\b", ln)), None
    )
    procedure = next(
        (i for i, ln in code if re.search(r"\bPROCEDURE\s+DIVISION\b", ln)), None
    )
    if procedure is None:
        raise TranslationError("no PROCEDURE DIVISION")
    commarea = commarea or any(
        re.search(r"\b0?1\s+DFHCOMMAREA\b", ln) for _, ln in code if not _is_comment(ln)
    )
    head = lines[procedure]
    # IBM's translator adds USING DFHEIBLK DFHCOMMAREA, or the first of them
    # to a USING DFHCOMMAREA the program has.
    own = r"(\s+USING\s+DFHCOMMAREA)?"
    if not re.search(rf"\bPROCEDURE\s+DIVISION{own}\s*\.", head):
        raise TranslationError("PROCEDURE DIVISION USING in a CICS program")
    lines[procedure] = re.sub(
        rf"\bPROCEDURE\s+DIVISION{own}\s*\.",
        "PROCEDURE DIVISION USING DFHEIBLK DFHCOMMAREA.",
        head,
    )
    if linkage is not None:
        own = "" if commarea else " 01 DFHCOMMAREA PIC X."  # as IBM's adds
        lines[linkage] = re.sub(
            r"(\bLINKAGE\s+SECTION\s*\.)",
            rf"\1 COPY DFHEIBLK.{own}",
            lines[linkage],
        )
    else:
        extra = "LINKAGE SECTION. COPY DFHEIBLK. 01 DFHCOMMAREA PIC X. "
        lines[procedure] = re.sub(
            r"\bPROCEDURE\s+DIVISION", extra + "PROCEDURE DIVISION", lines[procedure]
        )


# --------------------------------------------------------------------------
# the region: what the CSD, the IDCAMS clusters and the maps define
# --------------------------------------------------------------------------


@dataclass
class FileDef:
    name: str  # the CICS FILE name programs use
    dsn: str
    reclen: int
    keyoff: int
    keylen: int
    recoverable: bool = False  # SYNCPOINT ROLLBACK backs it out


@dataclass
class PathDef:
    """The path of an alternate index, defined as a FILE: a base file's
    records by another key."""

    name: str
    base: str  # the base cluster's FILE name
    keyoff: int
    keylen: int


@dataclass
class MapField:
    name: str
    l: int  # noqa: E741 - BMS's names: L (length), F (flag), I (input)
    f: int
    i: int
    length: int
    justify: str = ""  # ``bms.justified``; from the left with blanks if not


@dataclass
class MapDef:
    name: str
    length: int
    fields: list[MapField]
    source: str


@dataclass
class Region:
    transactions: dict[str, str]  # TRANSID -> program
    files: dict[str, FileDef]
    maps: dict[str, MapDef]
    applid: str = "CARDDEMO"
    sysid: str = "CICS"
    paths: dict[str, PathDef] = field(default_factory=dict)
    programs: list[str] = field(default_factory=list)  # every one defined
    tables: dict[str, sql.Table] = field(default_factory=dict)  # Db2's, by image
    ims: ims.Prepared | None = None  # the IMS database its programs use
    # The terminal translates what is typed to upper case: so an estate has
    # it that switches it off (SET TERMINAL UCTRANST).
    uctran: bool = False


def _clusters(scanned: estate.Estate) -> dict[str, tuple[int, int, int]]:
    """DSN -> (record length, key offset, key length) of each KSDS."""

    out: dict[str, tuple[int, int, int]] = {}
    for job in scanned.jobs:
        for step in job.steps:
            if step.pgm != "IDCAMS" or "SYSIN" not in step.dds:
                continue
            lines = scanned.control_lines(step.dds["SYSIN"])
            for cmd in estate.read_idcams(lines):
                p = cmd.params
                if cmd.command != "DEFINE CLUSTER" or "KEYS" not in p:
                    continue
                keylen, keyoff = (int(x) for x in re.split(r"[\s,]+", p["KEYS"])[:2])
                reclen = int(re.split(r"[\s,]+", p.get("RECORDSIZE", "0"))[-1])
                out[p["NAME"].upper()] = (reclen, keyoff, keylen)
    return out


def _cluster(
    clusters: dict[str, tuple[int, int, int]], entry: estate.CsdEntry
) -> tuple[int, int, int] | None:
    """The cluster a CSD FILE's data set is. An estate's jobs may name it
    with a placeholder an install fills in (``@PREFIX@.CUSTOMER``): the same
    name but for that, and the same lengths."""

    dsn = entry.attrs.get("DSNAME", "")
    if dsn in clusters:
        return clusters[dsn]
    lengths = (entry.attrs.get("RECORDSIZE"), entry.attrs.get("KEYLENGTH"))
    found = [
        c
        for name, c in clusters.items()
        if "@" in name
        and re.fullmatch(re.sub(r"@\w+@", ".+", re.sub(r"\.", r"\.", name)), dsn)
        and lengths == (str(c[0]), str(c[2]))
    ]
    return found[0] if len(found) == 1 else None


def _paths(scanned: estate.Estate) -> dict[str, tuple[str, int, int]]:
    """A path's DSN -> (its base cluster's DSN, key offset, key length)."""

    indexes: dict[str, tuple[str, int, int]] = {}
    entries: dict[str, str] = {}
    for job in scanned.jobs:
        for step in job.steps:
            if step.pgm != "IDCAMS" or "SYSIN" not in step.dds:
                continue
            for cmd in estate.read_idcams(scanned.control_lines(step.dds["SYSIN"])):
                p = cmd.params
                if cmd.command == "DEFINE ALTERNATEINDEX" and "KEYS" in p:
                    keylen, off = (int(x) for x in re.split(r"[\s,]+", p["KEYS"])[:2])
                    indexes[p["NAME"].upper()] = (p["RELATE"].upper(), off, keylen)
                elif cmd.command == "DEFINE PATH":
                    entries[p["NAME"].upper()] = p["PATHENTRY"].upper()
    return {path: indexes[index] for path, index in entries.items() if index in indexes}


def map_defs(text: str, source: str) -> dict[str, MapDef]:
    """The input maps (``<map>I``) of a symbolic map copybook."""

    out: dict[str, MapDef] = {}
    for layout in copybook.parse_all(text, source, edited_as_text=True):
        if not layout.name.endswith("I") or layout.root.redefines:
            continue
        fields = {f.name: f for f in layout.fields() if not f.subscripts}
        mapped: list[MapField] = []
        for f in layout.fields():
            if f.subscripts or not f.name.endswith("I") or f.name == layout.name:
                continue
            base = f.name[:-1]
            if base + "L" in fields and base + "F" in fields:
                mapped.append(
                    MapField(
                        base,
                        fields[base + "L"].offset,
                        fields[base + "F"].offset,
                        f.offset,
                        f.length,
                    )
                )
        name = layout.name[:-1]
        out[name] = MapDef(name, layout.length, mapped, source)
    return out


def region(scanned: estate.Estate) -> Region:
    transactions = {
        e.name: e.attrs["PROGRAM"]
        for e in scanned.csd
        if e.kind == "TRANSACTION" and "PROGRAM" in e.attrs
    }
    clusters = _clusters(scanned)
    files = {}
    for e in scanned.csd:
        if e.kind == "FILE" and (cluster := _cluster(clusters, e)):
            reclen, keyoff, keylen = cluster
            undo = e.attrs.get("RECOVERY", "NONE") != "NONE"
            dsn = e.attrs["DSNAME"]
            files[e.name] = FileDef(e.name, dsn, reclen, keyoff, keylen, undo)
    bases = {f.dsn: f.name for f in files.values()}
    indexes = _paths(scanned)
    paths = {}
    for e in scanned.csd:
        dsn = e.attrs.get("DSNAME", "").upper()
        if e.kind == "FILE" and dsn in indexes and indexes[dsn][0] in bases:
            base, keyoff, keylen = indexes[dsn]
            paths[e.name] = PathDef(e.name, bases[base], keyoff, keylen)
    programs = sorted({e.name for e in scanned.csd if e.kind == "PROGRAM"})
    maps: dict[str, MapDef] = {}
    for f in scanned.library.files.values():
        made = f.made and not f.rel.startswith("cics/")
        if made or "cpy-bms" in f.rel.lower().split("/"):
            maps.update(map_defs(f.text, f.rel))
    for f in scanned.mapsets:
        with contextlib.suppress(bms.BmsError):  # one of another assembler's
            for (name, label), how in bms.justified(f.text).items():
                for x in maps[name].fields if name in maps else []:
                    if x.name == label:
                        x.justify = how
    uctran = any(
        e.kind == "CICS" and e.command == "SET" and e.option("UCTRANST")
        for p in scanned.programs
        for e in p.execs
    )
    return Region(
        transactions, files, maps, paths=paths, programs=programs, uctran=uctran
    )


# --------------------------------------------------------------------------
# building and running
# --------------------------------------------------------------------------

MAIN = "CICSMAIN"


def _back(length: int, code: str) -> str:
    """Tell the model what the program leaves in what it was given."""

    return f"""\
                       MOVE {code} TO CICS-CODE
                       MOVE {length} TO CICS-LENGTH
                       CALL 'CICSBACK' USING CICS-PROGRAM CICS-COMMAREA
                           CICS-LENGTH CICS-CODE
"""


def main_source(
    programs: list[str],
    linked: Sequence[str] = (),
    linkage: Mapping[str, list[int]] | None = None,
    given_back: Mapping[str, int] | None = None,
) -> str:
    """``linked``: the subprograms the programs CALL. ``linkage``: the
    lengths of the items each of ``programs`` that is a subprogram takes.
    ``given_back``: the length of the commarea of each that others LINK to."""

    calls = levels = ""
    for p in programs:
        lengths = (linkage or {}).get(p)
        calls += f"                   WHEN '{p}'\n"
        if lengths is None:
            calls += f"                       CALL '{p}' USING DFHEIBLK CICS-COMMAREA\n"
            if p in (given_back or {}):
                calls += _back((given_back or {})[p], "0")
        else:
            calls += f"                       CALL '{p}' USING\n"
            at = 1
            for n in lengths:
                calls += f"                           CICS-COMMAREA({at}:{n})\n"
                at += n
            calls += _back(at - 1, "RETURN-CODE")
        for name in (p, *linked):
            calls += f"                       CANCEL '{name}'\n"
        if lengths is None:
            levels += f"""\
               WHEN '{p}'
                   CALL '{p}' USING LINK-EIB LINK-COMMAREA
"""
            for name in (p, *linked):
                levels += f"                   CANCEL '{name}'\n"
    if levels:  # a subprogram run alone LINKs to none
        levels = f"""\
           EVALUATE LINK-PROGRAM
{levels}           END-EVALUATE
"""
    return f"""\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. {MAIN}.
      * Generated by cobcrab.cics: run the program the CICS model names,
      * then CANCEL it, so its next run starts with fresh storage.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY DFHEIBLK.
       01  CICS-COMMAREA         PIC X(32767).
       01  CICS-PROGRAM          PIC X(8) VALUE 'START'.
       01  CICS-LENGTH           PIC S9(9) COMP-5.
       01  CICS-CODE             PIC S9(9) COMP-5.
       PROCEDURE DIVISION.
           PERFORM UNTIL CICS-PROGRAM = SPACES
               CALL 'CICSNEXT' USING DFHEIBLK CICS-COMMAREA CICS-PROGRAM
               EVALUATE CICS-PROGRAM
{calls}               END-EVALUATE
           END-PERFORM
           STOP RUN.
       END PROGRAM {MAIN}.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. CICSLINK IS RECURSIVE.
      * A LINKed program, on a copy of its commarea, at its own level.
       DATA DIVISION.
       LOCAL-STORAGE SECTION.
       01  LINK-EIB              PIC X(85).
       01  LINK-COMMAREA         PIC X(32767).
       01  LINK-PROGRAM          PIC X(8).
       LINKAGE SECTION.
       01  ITS-EIB               PIC X(85).
       01  ITS-COMMAREA          PIC X.
       PROCEDURE DIVISION USING ITS-EIB OPTIONAL ITS-COMMAREA.
           CALL 'CICSDOWN' USING LINK-EIB LINK-COMMAREA LINK-PROGRAM
{levels}           CALL 'CICSUP' USING ITS-EIB LINK-COMMAREA ITS-COMMAREA
           GOBACK.
       END PROGRAM CICSLINK.
"""


def staticlib() -> Path:
    """Build ``rust/cobol-cics`` and return its static library."""

    rust = ROOT / "rust"
    metadata = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=rust,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    target = Path(json.loads(metadata)["target_directory"])
    subprocess.run(
        ["cargo", "build", "--quiet", "--release", "-p", "cobol-cics"],
        cwd=rust,
        check=True,
    )
    return target / "release" / "libcobol_cics.a"


def commarea(p: estate.Program) -> bool:
    """Whether the program, with its copybooks, declares DFHCOMMAREA."""

    linkage = estate._split_divisions(p.tokens).get("DATA", [])
    return any(t.text == "DFHCOMMAREA" for t in linkage)


def linked_to(scanned: estate.Estate, p: estate.Program) -> bool:
    """Whether a program goes back to another: one LINKs to it, or runs it as
    a child task."""

    calls = (c for q in scanned.programs for c in q.calls)
    return any(c.target == p.name and c.via in {"link", "run"} for c in calls)


def links(scanned: estate.Estate, name: str) -> list[str]:
    """The estate's programs a program LINKs to or runs as child tasks, and
    those they do."""

    out: list[str] = []
    queue = [name]
    while queue:
        p = scanned.program(queue.pop(0))
        for c in p.calls if p else []:
            linked = c.via in {"link", "run"}
            if linked and c.target and c.target not in (*out, name):
                if scanned.program(c.target):
                    out.append(c.target)
                    queue.append(c.target)
    return out


def _translated(
    scanned: estate.Estate, p: estate.Program, copies: Path, copied: dict[str, str]
) -> tuple[Translation, dict[str, list[str]]]:
    """The program translated, and its lines of ``SQL.TAB`` and ``DLI.TAB``;
    its copybooks into ``copies``, columns past 72 blanked: the translated
    source is compiled in variable format. Raises TranslationError, SqlError
    and ImsError."""

    prepared = sql.prepare(scanned, p) if sql.uses(p) else None
    dli = ims.prepare(scanned, p) if ims.uses(p) else None
    if prepared and dli:
        raise ims.ImsError(f"{p.rel}: EXEC DLI and EXEC SQL in one program")
    text = (prepared or dli).source if prepared or dli else ""
    text = text or strip_columns(p.source.text)
    done = Translation(text, [], [])
    if any(e.kind == "CICS" for e in p.execs):
        done = translate(p.name, text, commarea(p), linked_to(scanned, p))
    for c in p.copies:
        if c.resolved is None:
            continue
        source = scanned.library.files[c.name]
        name = f"{c.name}.cpy" if source.made else source.path.name
        if copied.setdefault(name, c.resolved) != c.resolved:
            raise ValueError(f"two copybooks named {name}")
        (copies / name).write_text(strip_columns(source.text), encoding="latin-1")
    if prepared:
        sql.copybook_files(prepared, copies)
    tables = {"SQL.TAB": prepared.table if prepared else []}
    return done, tables | {"DLI.TAB": dli.table if dli else []}


def translated_source(
    scanned: estate.Estate, p: estate.Program, work: Path
) -> tuple[Path, Path]:
    """The program translated, and its copybooks, under ``work``, for cobc
    with ``sql.FLAGS`` and ``-I <copybooks>``: (source, copybook directory).
    Raises TranslationError, SqlError and ImsError."""

    copies = work / "copy"
    copies.mkdir(parents=True, exist_ok=True)
    for f in [*CICS.iterdir(), *ims.IMS.iterdir()]:
        shutil.copyfile(f, copies / f.name)
    t, _ = _translated(scanned, p, copies, {})
    source = work / f"{p.name}.cbl"
    source.write_text(t.text, encoding="latin-1", newline="\n")
    return source, copies


@dataclass
class Build:
    executable: Path
    programs: list[str]  # those a session runs: its own, and those they LINK to
    table: Path
    translations: dict[str, Translation] = field(default_factory=dict)

    def tables(self, run_dir: Path) -> None:
        """Put what the model reads the commands from in a run's directory."""

        for name in ("CICS.TAB", "SQL.TAB", "DLI.TAB"):
            if (self.table.parent / name).exists():
                shutil.copyfile(self.table.parent / name, run_dir / name)


def build(
    scanned: estate.Estate,
    programs: list[str],
    work: Path,
    sign: str = "ebcdic",
    extra: tuple[str, ...] = (),
) -> Build:
    """Translate and compile ``programs`` (and the programs they CALL)
    into one executable with the CICS model; those they LINK to too."""

    programs = [*programs]
    for name in list(programs):
        programs += [q for q in links(scanned, name) if q not in programs]
    work = work.resolve()
    copies = work / "copy"
    copies.mkdir(parents=True, exist_ok=True)
    for f in [*CICS.iterdir(), *ims.IMS.iterdir()]:
        shutil.copyfile(f, copies / f.name)
    copied: dict[str, str] = {}
    sources: list[Path] = []
    translations: dict[str, Translation] = {}
    table: list[str] = []
    statements: dict[str, list[str]] = {}
    seen: set[str] = set()
    queue = list(programs)
    while queue:
        name = queue.pop(0)
        if name in seen:
            continue
        seen.add(name)
        p = scanned.program(name)
        if p is None:
            raise ValueError(f"{name} is not in the estate")
        t, found = _translated(scanned, p, copies, copied)
        for tab, lines in found.items():
            statements.setdefault(tab, []).extend(lines)
        if t.commands:
            translations[name] = t
            table += t.table
        # In a folder of its own: cobc looks for a copybook where it runs
        # first, and COPY INQACC would be the program of that name.
        out = work / "cbl" / f"{name}.cbl"
        out.parent.mkdir(exist_ok=True)
        out.write_text(t.text, encoding="latin-1", newline="\n")
        sources.append(out)
        queue += [
            c.target
            for c in p.calls
            if c.via == "call" and c.target and c.target not in program.SERVICES
        ]
    specs = [program.of(scanned, name) for name in programs]
    linkage = {
        s.name: [r.layout.length for r in s.linkage if r.layout]
        for s in specs
        if s.name not in translations
    }
    given_back = {
        s.name: area.layout.length
        for s in specs
        if s.given_back and (area := s.record("DFHCOMMAREA")) and area.layout
    }
    linked = sorted(seen - set(programs))
    (work / f"{MAIN}.cbl").write_text(
        main_source(programs, linked, linkage, given_back), encoding="ascii"
    )
    (work / "CICS.TAB").write_text("\n".join(table) + "\n", encoding="latin-1")
    for tab, lines in statements.items():
        if lines:
            (work / tab).write_text("\n".join(lines) + "\n", encoding="latin-1")
    flags = (
        "-std=ibm",
        *oracle.SIGN_FLAGS[sign],
        *sql.FLAGS,
        "-fstatic-call",
        "-I",
        str(copies),
        *extra,
    )
    lib = staticlib()
    executable = oracle.compile_executable(
        work,
        "cicsrun",
        [work / f"{MAIN}.cbl", *sources, lib],
        (*flags, "-lpthread", "-ldl", "-lm"),
    )
    return Build(executable, list(programs), work / "CICS.TAB", translations)


@dataclass
class Input:
    """A terminal input: the transaction typed (None: the one the last
    task named), the AID key, and the fields typed (map field name to
    text)."""

    transid: str | None = None
    aid: str = "ENTER"
    fields: dict[str, bytes] = field(default_factory=dict)
    # A program started directly with a commarea, as an XCTL from outside
    # the region would start it.
    start: tuple[str, bytes] | None = None
    # The containers a parent task gives its child: (channel, name, data).
    containers: list[tuple[str, str, bytes]] = field(default_factory=list)
    # The transaction is begun without a terminal, with this data, as START or
    # MQ's trigger monitor does.
    data: bytes | None = None


@dataclass
class Session:
    # CICS FILE name, Db2 table or IMS segment type -> records, end to end; a
    # file left out is not in the region, a table left out is stopped, and
    # without a segment type the database is not there.
    datasets: dict[str, bytes]
    inputs: list[Input]
    now: tuple[int, int, int, int, int, int] = (2022, 7, 19, 1, 2, 3)
    # Whether the region has the programs defined in it: if not, an XCTL to
    # any but the session's own is PGMIDERR.
    others: bool = False
    # What else is going on in Db2: "", "locked" by another application, or
    # Db2 is "down" (``cobol_sql::Around``).
    db2: str = ""
    # What fails: (a command, which of them, counted from 1, its condition),
    # or ("SQL", which statement, its SQLCODE), or ("LINK", which of them,
    # "ABEND" and the code its program abends with), or ("CHILD", which task
    # RUN TRANSID starts, "LATE", "SECERROR" or the code it abends with).
    faults: list[tuple[str, int, str]] = field(default_factory=list)
    # The queue manager's local queues, with the messages on each.
    queues: dict[str, list[mq.Message]] = field(default_factory=dict)


def session_text(reg: Region, programs: list[str], s: Session) -> str:
    lines = [
        "now " + " ".join(str(v) for v in s.now),
        f"applid {reg.applid}",
        f"sysid {reg.sysid}",
    ]
    lines += ["uctran"] if reg.uctran else []
    lines += [f"program {p}" for p in programs]
    if s.others:
        lines += [f"elsewhere {p}" for p in reg.programs if p not in programs]
    lines += [f"transaction {t} {p}" for t, p in sorted(reg.transactions.items())]
    segments = {x.name for x in reg.ims.segments} if reg.ims else set()
    for name in sorted(s.datasets.keys() - reg.tables.keys() - segments):
        f = reg.files[name]
        lines.append(f"dataset {name} {f.reclen} {f.keyoff} {f.keylen} {name}.IMG")
        lines += [f"recoverable {name}"] if f.recoverable else []
    for p in sorted(reg.paths.values(), key=lambda p: p.name):
        lines.append(f"path {p.name} {p.base} {p.keyoff} {p.keylen}")
    for name, t in sorted(reg.tables.items()):
        image = f"{name}.IMG" if name in s.datasets else "-"
        lines += t.definition(image).splitlines()
    if reg.ims:
        lines += ims.session_lines(reg.ims, segments & s.datasets.keys())
    if s.db2:
        lines.append(f"db2 {s.db2}")
    for command, n, how in s.faults:
        what = "db2 fault" if command == "SQL" else f"fault {command}"
        if how.startswith("ABEND "):  # the program a LINK runs abends
            what, how = f"abend {command}", how.removeprefix("ABEND ")
        elif command == "CHILD":  # the task of the nth RUN TRANSID
            what = "child"
        lines.append(f"{what} {n} {how}")
    for m in sorted(reg.maps.values(), key=lambda m: m.name):
        lines.append(f"map {m.name} {m.length}")
        lines += [
            f"field {m.name} {f.name} {f.l} {f.f} {f.i} {f.length} {f.justify}".strip()
            for f in m.fields
        ]
    for queue, messages in sorted(s.queues.items()):
        lines += [f"queue {queue}", *(m.line(queue) for m in messages)]
    for i in s.inputs:
        if i.data is not None:
            lines.append(f"begin {i.transid} {i.data.hex().upper() or '-'}")
        elif i.start:
            program, commarea = i.start
            lines.append(f"start {program} {i.aid} {commarea.hex().upper() or '-'}")
        else:
            lines.append(f"input {i.transid or '-'} {i.aid}")
        for channel, name, data in i.containers:
            lines.append(f"container {channel} {name} {data.hex().upper()}")
        for k, v in i.fields.items():
            if not v:
                raise ValueError(f"nothing typed into {k}: leave it out")
            lines.append(f"type {k} {v.hex().upper()}")
    return "\n".join(lines) + "\n"


def cob_current_date(s: Session) -> str:
    """The session's time as ``COB_CURRENT_DATE``, for FUNCTION CURRENT-DATE."""

    y, mo, d, h, mi, sec = s.now
    return f"{y:04d}/{mo:02d}/{d:02d} {h:02d}:{mi:02d}:{sec:02d}.00"


@dataclass
class Outcome:
    events: list[str]
    datasets: dict[str, bytes]
    exit_code: int
    stderr: bytes
    stdout: bytes = b""  # what the programs DISPLAYed


def prepare(run_dir: Path, reg: Region, programs: list[str], s: Session) -> None:
    """The session's files in ``run_dir``, for the cobc build or a port."""

    run_dir.mkdir(parents=True)
    for name, records in s.datasets.items():
        if len(records) % reg.files[name].reclen:
            raise ValueError(f"{name}: {len(records)} bytes, not whole records")
        (run_dir / f"{name}.IMG").write_bytes(records)
    (run_dir / "SESSION").write_text(session_text(reg, programs, s), encoding="ascii")


def outcome(
    run_dir: Path, s: Session, ran: subprocess.CompletedProcess[bytes]
) -> Outcome:
    events_file = run_dir / "EVENTS"
    events = (
        events_file.read_text(encoding="latin-1").splitlines()
        if events_file.exists()
        else []
    )
    datasets = {
        name: (run_dir / f"{name}.OUT").read_bytes()
        for name in s.datasets
        if (run_dir / f"{name}.OUT").exists()
    }
    return Outcome(events, datasets, ran.returncode, ran.stderr, ran.stdout)


def run(
    b: Build,
    reg: Region,
    s: Session,
    run_dir: Path,
    timeout: int = 60,
    trace: Path | None = None,
) -> Outcome:
    """Run the session on the cobc build. ``trace``: where a build compiled
    with ``-ftraceall`` writes the statements it runs."""

    prepare(run_dir, reg, b.programs, s)
    b.tables(run_dir)
    env = oracle.environment(cob_current_date(s))
    if trace is not None:
        env.update(
            COB_SET_TRACE="Y",
            COB_TRACE_FILE=str(trace),
            COB_TRACE_FORMAT=oracle.TRACE_FORMAT,
        )
    command = [str(b.executable)]
    if trace is not None:  # a program in a loop must not fill the disk
        command = ["bash", "-c", f'ulimit -f {TRACE_KB}; exec "$0"', *command]
    ran = subprocess.run(
        command, cwd=run_dir, env=env, capture_output=True, timeout=timeout
    )
    return outcome(run_dir, s, ran)
