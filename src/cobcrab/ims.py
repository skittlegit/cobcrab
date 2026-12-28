"""X18, X19: programs that use IMS databases (DL/I).

``CALL 'CBLTDLI'`` and ``EXEC DLI`` go to the model in ``rust/cobol-ims``, which
the cobc build of the original and the port share. This module reads what they
run on from the estate:

- the **databases**, from their DBDs: the segment types, their lengths and
  sequence fields; a GSAM database is a sequential data set;
- the **PCBs**, from the PSB the JCL step names (``PARM='BMP,PROGRAM,PSB'``),
  in the order the program gets them: the I/O PCB first in a BMP region or
  with ``CMPAT=YES``;
- the **commands**: each ``EXEC DLI`` becomes ``CALL 'DLICALL'``, on its own
  lines, and its options a line of ``DLI.TAB``.

A segment type is a file to the oracle: ``PAUTSUM0`` holds the root segments,
``PAUTDTL1`` the dependents, each after its root's key, both in key order. A
dependent whose root is not there cannot be (``possible``). A run can make a
call fail: ``DLIFAULT``, a line ``GNP 2 AO`` each.

A CICS program names its PSB itself (``EXEC DLI SCHD``). Its commands go to the
same model as part of a CICS region (``cobol_cics::psb``), and the segments are
data sets of its sessions.
"""

from __future__ import annotations

import random
import re
from dataclasses import dataclass, field, replace
from pathlib import Path

from . import estate
from .copybook import Item, Layout

IMS = Path(__file__).resolve().parents[2] / "ims"  # DLZDIB
FAULTS = "DLIFAULT"
MAX_ARGS = 10
PCB_AREA = 512  # ``cobol_cics::dli``'s SLOT

_GETS = {"GU", "GN", "GNP", "GHU", "GHN", "GHNP"}
_COMMANDS = {"GU", "GN", "GNP", "ISRT", "REPL", "DLET"}
_BATCH = {"CHKP", "ROLB"}
_ONLINE = {"SCHD", "TERM"}


class ImsError(ValueError):
    """DL/I the model does not take."""


# --------------------------------------------------------------------------
# DBDs and PSBs
# --------------------------------------------------------------------------


@dataclass
class Macro:
    name: str
    operands: dict[str, str]
    line: int


def macros(text: str) -> list[Macro]:
    """An assembler source's macro calls: one goes on where column 72 has
    something, and its operands end at a blank."""

    out: list[Macro] = []
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        first, line = i, lines[i]
        i += 1
        if line.startswith("*") or not line.strip():
            continue
        statement = line[:71]
        while len(line) > 71 and line[71] != " " and i < len(lines):
            statement = statement.rstrip()
            line = lines[i]
            statement += line[:71].lstrip()
            i += 1
        words = statement.split(None, 1) if statement[0] == " " else (
            statement.split(None, 2)[1:]
        )  # fmt: skip
        if not words:
            continue
        rest = words[1].split(" ", 1)[0] if len(words) > 1 else ""
        operands = {}
        for part in _split(rest):
            name, eq, value = part.partition("=")
            if eq:
                operands[name.upper()] = value
        out.append(Macro(words[0].upper(), operands, first + 1))
    return out


def _split(text: str) -> list[str]:
    """At the commas outside parentheses."""

    parts, depth, at = [], 0, 0
    for i, c in enumerate(text):
        depth += (c == "(") - (c == ")")
        if c == "," and depth == 0:
            parts.append(text[at:i])
            at = i + 1
    return [*parts, text[at:]]


def _first(value: str) -> str:
    """The first name in an operand, in parentheses or not."""

    return re.split(r"[(),]", value.lstrip("("))[0]


@dataclass
class Segment:
    name: str
    parent: str | None
    length: int
    key: str = ""
    start: int = 0
    key_len: int = 0


@dataclass
class Dbd:
    name: str
    file: str
    segments: list[Segment] = field(default_factory=list)
    gsam: tuple[str, int] | None = None  # its output DD, and its records' length


def _sources(scanned: estate.Estate, suffix: str) -> dict[str, estate.SourceFile]:
    return {f.stem: f for f in scanned.ims if f.path.suffix.lower() == suffix}


def read_dbd(source: estate.SourceFile) -> Dbd:
    dbd = Dbd(source.stem, source.rel)
    gsam = False
    for m in macros(source.text):
        if m.name == "DBD":
            dbd.name = m.operands["NAME"]
            gsam = _first(m.operands.get("ACCESS", "")) == "GSAM"
        elif m.name == "DATASET" and gsam:
            length = int(_first(m.operands["RECORD"]))
            dbd.gsam = (m.operands["DD2"], length)
        elif m.name == "SEGM":
            parent = _first(m.operands.get("PARENT", "0"))
            segment = Segment(
                m.operands["NAME"],
                None if parent == "0" else parent,
                int(_first(m.operands["BYTES"])),
            )
            dbd.segments.append(segment)
        elif m.name == "FIELD" and ",SEQ" in m.operands["NAME"]:
            segment = dbd.segments[-1]
            segment.key = _first(m.operands["NAME"])
            segment.start = int(m.operands["START"]) - 1
            segment.key_len = int(m.operands["BYTES"])
            if ",U)" not in m.operands["NAME"]:
                raise ImsError(f"{source.rel}:{m.line}: a key that is not unique")
    return dbd


@dataclass
class Pcb:
    kind: str  # io, db, gsam
    dbd: Dbd | None = None
    procopt: str = ""

    @property
    def updates(self) -> bool:
        return self.kind == "db" and self.procopt.startswith("A")

    @property
    def line(self) -> str:
        """As ``cobol_ims::Database::new`` reads it."""

        if self.dbd is None:
            return "pcb io"
        line = f"pcb {self.kind} {self.dbd.name} {self.procopt}"
        if self.dbd.gsam:
            line += " {} {}".format(*self.dbd.gsam)
        return line


def read_psb(scanned: estate.Estate, name: str, bmp: bool) -> list[Pcb]:
    """The PCBs a program gets, in order."""

    source = _sources(scanned, ".psb").get(name)
    if source is None:
        raise ImsError(f"no PSB {name}")
    dbds = _sources(scanned, ".dbd")
    pcbs: list[Pcb] = []
    for m in macros(source.text):
        if m.name == "PCB":
            dbd = m.operands["DBDNAME"]
            if dbd not in dbds:
                raise ImsError(f"{source.rel}:{m.line}: no DBD {dbd}")
            kind = "gsam" if m.operands["TYPE"] == "GSAM" else "db"
            pcbs.append(Pcb(kind, read_dbd(dbds[dbd]), m.operands["PROCOPT"]))
        elif m.name == "PSBGEN" and (bmp or m.operands.get("CMPAT") == "YES"):
            pcbs.insert(0, Pcb("io"))
    return pcbs


def region(scanned: estate.Estate, name: str) -> tuple[bool, str, estate.Step]:
    """Whether the JCL runs the program in a BMP region, its PSB, the step."""

    for job in scanned.jobs:
        for step in job.steps:
            parts = [p.strip().upper() for p in (step.parm or "").split(",")]
            if step.pgm == "DFSRRC00" and len(parts) > 2 and parts[1] == name:
                return parts[0] == "BMP", parts[2], step
    raise ImsError(f"no JCL step runs {name} in an IMS region")


# --------------------------------------------------------------------------
# the program
# --------------------------------------------------------------------------


@dataclass
class Prepared:
    """What runs a batch program: its translation, region and database."""

    source: str  # in cobc's variable format, columns past 72 blank
    copybooks: dict[str, str]  # those translated: none
    table: list[str]  # ``DLI.TAB``
    bmp: bool
    psb: str
    pcbs: list[Pcb]
    segments: list[Segment]  # the root, and its dependent
    layouts: dict[str, Layout]  # each segment as its file has it
    records: dict[str, str]  # each segment's I/O area in the program
    calls: list[tuple[str, bool]]  # what it issues, and whether EXEC DLI
    where: str  # the DBD
    online: bool = False  # in a CICS region

    @property
    def definition(self) -> str:
        """``DLIPSB``, as ``cobol_ims::Ims::open`` reads it."""

        lines = [f"region {'bmp' if self.bmp else 'dli'}"]
        for s in self.segments:
            lines.append(f"segment {s.name} {s.length} {s.key} {s.start} {s.key_len}")
        return "".join(f"{line}\n" for line in [*lines, *(p.line for p in self.pcbs)])

    @property
    def updates(self) -> bool:
        return any(p.updates for p in self.pcbs)


def uses(p: estate.Program) -> bool:
    return "DLI" in p.kinds


def prepare(scanned: estate.Estate, p: estate.Program) -> Prepared:
    """Raises ImsError, or the translator's error."""

    online = "CICS" in p.kinds
    if online:
        bmp, psb = False, _scheduled(p)
        # Without SYSSERVE a CICS program gets no I/O PCB.
        pcbs = [q for q in read_psb(scanned, psb, bmp) if q.kind != "io"]
    else:
        bmp, psb, _ = region(scanned, p.name)
        pcbs = read_psb(scanned, psb, bmp)
    databases = {q.dbd.name: q.dbd for q in pcbs if q.kind == "db" and q.dbd}
    if len(databases) != 1:
        raise ImsError(f"{psb} has {len(databases)} databases, the model takes 1")
    (dbd,) = databases.values()
    segments = dbd.segments
    if [s.parent for s in segments] != [None, segments[0].name]:
        raise ImsError(f"{dbd.name} is not a root and one dependent")
    using = [u for u in p.using if u != ","]
    if not online and not 0 < len(using) <= len(pcbs):
        raise ImsError(f"USING {len(using)} PCBs, {psb} has {len(pcbs)}")
    source, table, issued, areas = translate(p, segments, online)
    return Prepared(
        source,
        {},
        table,
        bmp,
        psb,
        pcbs,
        segments,
        _layouts(p, segments, areas),
        areas,
        issued,
        dbd.file,
        online,
    )


def _scheduled(p: estate.Program) -> str:
    """The PSB a CICS program schedules: a name, or an item's VALUE."""

    from . import cics

    lines = cics.strip_columns(p.source.text).splitlines()
    found = [cics.parse_command(b.text, b.first + 1) for b in cics.blocks(lines, "DLI")]
    names = {c.value("PSB") for c in found if c.name == "SCHD"}
    values = {d.name: d.value for d in p.data if d.value}
    psbs = {
        values.get(name[1:-1].strip(), "").strip() if name[:1] == "(" else name
        for name in names
        if name
    }
    if len(psbs) != 1 or "" in psbs:
        raise ImsError(f"{p.rel} schedules {len(psbs)} PSBs the model can name")
    return psbs.pop()


def translate(
    p: estate.Program, segments: list[Segment], online: bool = False
) -> tuple[str, list[str], list[tuple[str, bool]], dict[str, str]]:
    """Its source without EXEC DLI, ``DLI.TAB``, what it issues, and the
    record it has each segment in."""

    from . import cics

    lines = cics.strip_columns(p.source.text).splitlines()
    named = {s.name: s for s in segments}
    table: list[str] = []
    issued: dict[tuple[str, bool], None] = {}
    areas: dict[str, str] = {}
    for n, b in enumerate(cics.blocks(lines, "DLI"), 1):
        c = cics.parse_command(b.text, b.first + 1)
        if c.name not in _COMMANDS | (_ONLINE if online else _BATCH):
            raise ImsError(f"{p.rel}:{c.line}: EXEC DLI {c.name}")
        issued[c.name, True] = None
        if online and re.search(r"\bHANDLE\s+ABEND\b", "\n".join(lines)):
            raise ImsError(f"{p.rel}:{c.line}: EXEC DLI with an abend exit")
        entry, args = command(p, c, named)
        path = [v for k, v in c.options if k == "SEGMENT" and v]
        if path and (area := c.value("INTO") or c.value("FROM")):
            areas.setdefault(path[-1], area)
        ident = f"{p.name:<8.8}{n:04d}"
        table.append("\t".join([ident, c.name, *entry]))
        call = f"CALL 'DLICALL' USING DLZDIB '{ident}'"
        cics._place(lines, b, " ".join([call, *args]))
    if table:
        at = next(
            i
            for i, line in enumerate(lines)
            if re.search(r"\bWORKING-STORAGE\s+SECTION\s*\.", line)
            and not cics._is_comment(line)
        )
        lines[at] += " COPY DLZDIB."
    values = {d.name: d.value for d in p.data if d.value}
    for function, area, ssa in _calls(p):
        name = values.get(function, function).strip()
        issued[name, False] = None
        if ssa is not None:
            segment = _named_by(p, ssa)
            if segment not in named:
                raise ImsError(f"{p.rel}: the SSA {ssa} names no segment")
            areas.setdefault(segment, area)
    return "\n".join(lines) + "\n", table, list(issued), areas


def command(p: estate.Program, c, named: dict[str, Segment]) -> tuple[list, list]:
    """A command's options for ``DLI.TAB``, and the CALL's arguments."""

    from . import cics

    entry: list[str] = []
    args: list[str] = []

    def item(option: str, name: str) -> None:
        entry.append(f"{option}=@{len(args)}")
        args.extend([f"BY REFERENCE {name}", f"BY CONTENT LENGTH OF {name}"])

    last = ""
    for option, value in c.options:
        where = f"{p.rel}:{c.line}: {c.name} {option}"
        if option == "USING":
            continue
        if option == "NODHABEND":
            entry.append(option)
            continue
        if value is None:
            raise ImsError(where)
        if option == "PSB":
            if value[:1] == "(":
                item(option, value[1:-1].strip())
            else:
                entry.append(f"PSB='{value}'")
            continue
        if option == "SEGMENT":
            if value not in named:
                raise ImsError(f"{where}({value})")
            last = value
            entry.append(f"SEGMENT='{value}'")
        elif option == "WHERE":
            m = re.fullmatch(r"([A-Z0-9]+) ([=>]) ([A-Z][A-Z0-9-]*)", value, re.I)
            if m is None or m[1].upper() != named[last].key:
                raise ImsError(f"{where}({value}), not its key")
            if m[2] == ">" and (c.name != "GU" or named[last].parent):
                raise ImsError(f"{where}({value}), but for a GU of the root")
            item("PAST" if m[2] == ">" else option, m[3])
        elif option == "PCB" and cics._literal(value) is not None:
            entry.append(f"PCB='{value}'")
        elif option in {"PCB", "INTO", "FROM", "ID"}:
            item(option, value)
        elif option != "SEGLENGTH":  # the area's whole length
            raise ImsError(where)
    if len(args) > MAX_ARGS:
        raise ImsError(f"{p.rel}:{c.line}: {len(args)} arguments")
    return entry, args


def _calls(p: estate.Program) -> list[tuple[str, str, str | None]]:
    """Every ``CALL 'CBLTDLI'``: its function code, I/O area and SSA."""

    tokens = estate._split_divisions(p.tokens).get("PROCEDURE", [])
    out = []
    for i, t in enumerate(tokens[:-2]):
        if t.text != "CALL" or not tokens[i + 1].literal:
            continue
        if tokens[i + 1].value != "CBLTDLI" or tokens[i + 2].text != "USING":
            continue
        names = []
        for word in tokens[i + 3 :]:
            if word.text in estate._VERBS or word.text in {".", "END-CALL"}:
                break
            names.append(word.text)
        if len(names) not in {3, 4}:
            raise ImsError(f"{t.file}:{t.line}: CBLTDLI with {len(names)} arguments")
        out.append((names[0], names[2], names[3] if len(names) == 4 else None))
    return out


def _named_by(p: estate.Program, ssa: str) -> str:
    """The segment an SSA names: the VALUE of its first item."""

    at = next((i for i, d in enumerate(p.data) if d.name == ssa), None)
    if at is None or at + 1 == len(p.data):
        raise ImsError(f"{p.rel}: no SSA {ssa}")
    return (p.data[at + 1].value or "").strip()


def _layouts(
    p: estate.Program, segments: list[Segment], areas: dict[str, str]
) -> dict[str, Layout]:
    """Each segment's file as the program sees it: the root as it is, the
    dependent after its root's key."""

    from . import program

    records = {r.name: r for r in program._records(p)[0]}
    found = []
    for s in segments:
        r = records.get(areas.get(s.name, ""))
        if r is None or r.layout is None or r.layout.length != s.length:
            raise ImsError(f"no record of {p.name} has the segment {s.name}")
        found.append(r.layout)
    root, child = segments
    key = next(
        (
            i
            for i in found[0].root.children
            if (i.offset, i.length) == (root.start, root.key_len)
        ),
        None,
    )
    if key is None:
        raise ImsError(f"no item of {found[0].name} is the key {root.key}")
    whole = Item(1, child.name, key.line, length=root.key_len + child.length)
    whole.children = [
        replace(key, offset=0),
        replace(found[1].root, level=5, offset=root.key_len),
    ]
    return {root.name: found[0], child.name: Layout(whole, found[1].source)}


# --------------------------------------------------------------------------
# building and running it
# --------------------------------------------------------------------------


def driver_source(program: str, prepared: Prepared) -> str:
    """The region: it gives the program its PCBs, those it asks for."""

    areas = [f"PCB-{n}" for n in range(1, len(prepared.pcbs) + 1)]
    declared = "\n".join(f"           05  {a:<10} PIC X({PCB_AREA})." for a in areas)
    return f"""\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. DLIDRV.
      * An IMS batch region: the database, then the program with its PCBs.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  PCBS.
{declared}
       PROCEDURE DIVISION.
           CALL 'DLISTART' USING PCBS
           CALL '{program}' USING {" ".join(areas)}
           STOP RUN.
"""


def write_tables(prepared: Prepared, where: Path) -> None:
    """What the model reads the commands and PCBs from."""

    text = "".join(line + "\n" for line in prepared.table)
    (where / "DLI.TAB").write_text(text, encoding="latin-1", newline="\n")
    (where / "DLIPSB").write_text(prepared.definition, encoding="ascii", newline="\n")


def possible(prepared: Prepared, files: dict[str, bytes]) -> dict[str, bytes]:
    """The inputs with a database that can be: no dependent without its
    root."""

    root, child = prepared.segments
    if root.name not in files or child.name not in files:
        return files
    n = root.length
    roots = files[root.name]
    keys = {
        roots[i + root.start : i + root.start + root.key_len]
        for i in range(0, len(roots), n)
    }
    n = root.key_len + child.length
    rows = files[child.name]
    rows_kept = [rows[i : i + n] for i in range(0, len(rows), n)]
    kept = [r for r in rows_kept if r[: root.key_len] in keys]
    return files | {child.name: b"".join(kept)}


def online_faults(prepared: Prepared) -> dict[str, list[str]]:
    """What each command of a CICS program may fail with, whatever the
    database holds, for a session's ``faults``. The program gets BA and FH;
    AO, an I/O error, abends its task. II is another task's segment, there
    first."""

    statuses = ["BA", "FH", "AO"]
    out = {}
    for name, _ in prepared.calls:
        if name in _COMMANDS:
            out[f"DLI.{name}"] = statuses + (["II"] if name == "ISRT" else [])
        elif name == "SCHD":
            out["DLI.SCHD"] = ["TE", "TL", "TJ"]
    return out


def session_lines(prepared: Prepared, held: set[str]) -> list[str]:
    """The region's database, for ``cics.session_text``. ``held``: the segment
    types the session has an image of."""

    lines = [f"dli psb {prepared.psb}"]
    for s in prepared.segments:
        lines.append(f"dli segment {s.name} {s.length} {s.key} {s.start} {s.key_len}")
        lines += [f"dli image {s.name} {s.name}.IMG"] if s.name in held else []
    return lines + [f"dli {p.line}" for p in prepared.pcbs]


def faults(rng: random.Random, prepared: Prepared) -> bytes:
    """A call to fail, and how. AO is an I/O error, GG what a program that
    reads without integrity can meet, BA a database that went away; a
    command gives the program the last of those, and FH, but not AO."""

    call, command = rng.choice([c for c in prepared.calls if c[0] != "ROLB"])
    if command:
        statuses = ["FH", "AO"] if call == "CHKP" else ["BA", "FH", "AO"]
    else:
        statuses = ["AO"]
        if call in _GETS and any("GOT" in p.procopt for p in prepared.pcbs):
            statuses.append("GG")
    nth = rng.choice([1, 1, 2, 2, 3, 4, 6])
    return f"{call} {nth} {rng.choice(statuses)}\n".encode("ascii")


# --------------------------------------------------------------------------
# the estate's own database
# --------------------------------------------------------------------------


def unloaded(data: bytes, segments: list[Segment]) -> dict[str, bytes] | None:
    """The segments in a data set IMS's HD unload (``DFSURGU0``) wrote, in
    EBCDIC: records with a length first; a segment's has the lengths of its
    prefix and of the segment, its name in the prefix, and a byte more to be
    even. None if it is no such data set."""

    named = {s.name.encode("cp037").ljust(8, b"\x40"): s for s in segments}
    root, child = segments
    out = {s.name: b"" for s in segments}
    at, key = 0, b""
    while at + 4 <= len(data):
        n = int.from_bytes(data[at : at + 2], "big")
        record = data[at : at + n]
        if n < 4 or len(record) < n:
            return None
        at += n
        s = named.get(record[10:18])
        start = 4 + int.from_bytes(record[6:8], "big")
        if s is None or int.from_bytes(record[8:10], "big") != s.length:
            continue  # the header and the trailer, which count
        segment = record[start : start + s.length]
        if len(segment) != s.length:
            return None
        if s is root:
            key = segment[root.start : root.start + root.key_len]
            out[root.name] += segment
        else:
            out[child.name] += key + segment
    return out if out[root.name] and at == len(data) else None
