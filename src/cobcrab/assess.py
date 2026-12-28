"""Assess a COBOL estate: what can be cut, how each program converts, what is missing.

    python -m cobcrab.assess carddemo
    python -m cobcrab.assess --root PATH --name NAME --out FILE.md [--json FILE]

The estate scanner (``estate``) reads every program, copybook, JCL job,
proc, IDCAMS control card, CICS definition and data file. cobc compiles each
program with a cross-reference listing (``listing``), which decides which
data items are unused and confirms the scanner's paragraph references. The
data files are checked against the copybooks the programs read them with.

Every claim in the report points at the original file and line. Anything the
analysis cannot settle is left in, never cut on a guess: a paragraph counts
as dead only if no PERFORM, GO TO, fall-through or other mention can reach it.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tempfile
from collections import defaultdict, deque
from dataclasses import asdict, dataclass, field
from pathlib import Path

from . import cobc, estate
from .copybook import Layout, Unsupported, parse
from .estate import UTILITIES, Estate, Paragraph, Program, Step
from .listing import Compiled, compile_listing

ROOT = Path(__file__).resolve().parents[2]
_TAB_WIDTH_RETRY = 4

# Gap kinds, what they block, and which planned task covers them.
_GAP_TEXT = {
    "cics": ("CICS online program: runs on the CICS model", False, "framework", "X1"),
    "cics-untranslated": (
        "EXEC CICS the translator cannot take",
        True,
        "framework",
        None,
    ),
    "sql": ("DB2 (EXEC SQL): runs on the model of Db2", False, "framework", "X9"),
    "sql-untranslated": ("EXEC SQL the model cannot take", True, "framework", None),
    "dli": ("IMS DL/I: runs on the model of IMS", False, "framework", "X18"),
    "dli-untranslated": ("DL/I the model cannot take", True, "framework", None),
    "mq": ("MQ calls: run on the CICS model's queues", False, "framework", "X17"),
    "mq-batch": ("MQ calls in a batch program", True, "framework", None),
    "compile": ("does not compile under cobc -std=ibm", True, "estate", None),
    "missing-copybook": ("copybook not in the estate", True, "estate", None),
    "missing-program": (
        "calls a program that is not in the estate",
        True,
        "estate",
        None,
    ),
    "indexed-files": ("indexed (VSAM KSDS) files", False, "framework", "R4"),
    "relative-files": ("relative (VSAM RRDS) files", False, "framework", None),
    "le-service": ("Language Environment callable service", False, "framework", "R4"),
    "assembler": ("calls an assembler routine", False, "framework", None),
    "edited-pictures": ("edited (report) pictures", False, "framework", None),
    "sort-statement": ("SORT or MERGE statement", False, "framework", None),
    "alter": ("ALTER (control flow changed at run time)", False, "framework", None),
    "data-feature": ("data description not supported yet", False, "framework", None),
    "record-layout": (
        "record copybook the generator cannot lay out",
        False,
        "framework",
        None,
    ),
    "no-test-data": (
        "input with no data and no producer in the estate",
        False,
        "estate",
        None,
    ),
    "invalid-data": ("input data with invalid numeric bytes", False, "estate", "R4"),
    "tabs": ("tabs in fixed-format source", False, "estate", None),
}
_LE_COVERED = {"CEE3ABD": "R4", "CEEDAYS": "X8", "CEELOCT": "X11", "DSNTIAC": "X9"}
_LE_COVERED |= {"CEEGMT": "X11", "CEEDATM": "X11"}
# Features that are no gap: the scaffold takes them.
_HANDLED = {
    "GO TO DEPENDING",
    "variable-length records",
    "JUSTIFIED",
    "OCCURS DEPENDING ON",
    "SIGN SEPARATE",
    "pointers",
}


@dataclass
class Gap:
    kind: str
    detail: str
    where: list[str] = field(default_factory=list)

    @property
    def blocking(self) -> bool:
        return _GAP_TEXT[self.kind][1]

    @property
    def owner(self) -> str:
        return _GAP_TEXT[self.kind][2]

    @property
    def covered_by(self) -> str | None:
        if self.kind == "le-service":
            return _LE_COVERED.get(self.detail.split()[0])
        return _GAP_TEXT[self.kind][3]


@dataclass
class Hazard:
    kind: str
    detail: str
    where: str


@dataclass
class ProgramResult:
    name: str
    file: str
    lines: int
    kinds: list[str]
    run_by: list[str]
    live: bool
    route: str = ""
    compiled: bool = False
    compile_note: str = ""
    paragraphs: int = 0
    dead_paragraphs: list[str] = field(default_factory=list)
    data_items: int = 0
    unused_items: list[str] = field(default_factory=list)
    removable: list[str] = field(default_factory=list)
    arithmetic: int = 0
    scaled_arithmetic: int = 0  # MULTIPLY, DIVIDE, COMPUTE with * / or **
    statements: int = 0
    gaps: list[Gap] = field(default_factory=list)
    hazards: list[Hazard] = field(default_factory=list)
    needs: list[str] = field(default_factory=list)  # what the scaffold must set
    inputs: list[str] = field(
        default_factory=list
    )  # where each input's data comes from
    checks: list[str] = field(default_factory=list)  # scanner/cobc disagreements


@dataclass
class DataResult:
    file: str
    data_set: str | None
    layout: str | None
    records: int = 0
    encoding: str = ""
    signs: str = ""
    invalid: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)


@dataclass
class JobResult:
    name: str
    file: str
    programs: list[str]
    utilities: list[str]


@dataclass
class Assessment:
    name: str
    cobc_version: str
    programs: list[ProgramResult]
    copybooks: int
    dead_copybooks: list[str]
    copybook_fields: dict[str, list[str]]
    jobs: list[JobResult]
    unused_procs: list[str]
    transactions: int
    data: list[DataResult]
    unlinked_data: list[str]
    duplicates: list[list[str]]
    missing: list[str]
    pilot: list[str]


# --------------------------------------------------------------------------
# Programs: who runs what
# --------------------------------------------------------------------------


def runs(step: Step) -> dict[str, str | None]:
    """What the DSN commands of a TSO step RUN: program to its PARM."""

    dd = step.dds.get("SYSTSIN")
    if step.pgm not in {"IKJEFT01", "IKJEFT1B"} or dd is None:
        return {}
    text = re.sub(r"[-+][ \t]*(\n|$)", " ", "\n".join(dd.instream))  # continued lines
    out: dict[str, str | None] = {}
    for m in re.finditer(r"\bRUN\s+PROGRAM\s*\(\s*(\w+)[^\n]*", text, re.I):
        parm = re.search(r"\bPARMS?\s*\(\s*'([^']*)'", m[0], re.I)
        out.setdefault(m[1].upper(), parm[1] if parm else None)
    return out


def programs_run(step: Step) -> list[str]:
    """Programs a JCL step runs: PGM=, an IMS region's PARM, or DB2 RUN."""

    if step.pgm == "DFSRRC00" and step.parm:
        parts = [p.strip() for p in step.parm.split(",")]
        return [parts[1].upper()] if len(parts) > 1 and parts[1] else []
    if step.pgm in {"IKJEFT01", "IKJEFT1B"}:
        return list(runs(step))
    if step.pgm and step.pgm not in UTILITIES:
        return [step.pgm]
    return []


def _is_system(name: str) -> bool:
    return estate.SYSTEM_PROGRAM.match(name) is not None or name.startswith("DFS")


@dataclass
class Graph:
    entries: dict[str, list[str]]  # program -> what runs it
    steps: dict[str, list[Step]]  # program -> JCL steps that run it
    edges: dict[str, set[str]]  # program -> programs it calls or names
    live: set[str]
    missing: list[str]


def _graph(e: Estate) -> Graph:
    names = {p.name for p in e.programs}
    entries: dict[str, list[str]] = defaultdict(list)
    steps: dict[str, list[Step]] = defaultdict(list)
    missing: dict[str, list[str]] = defaultdict(list)
    for job in e.jobs:
        for step in job.steps:
            for prog in programs_run(step):
                via = f" (proc {step.proc})" if step.proc else ""
                entries[prog].append(f"{job.file} {step.name}{via}")
                steps[prog].append(step)
                if prog not in names and not _is_system(prog):
                    missing[prog].append(f"run by {step.where()}")
    for d in e.csd:
        if d.kind == "TRANSACTION" and "PROGRAM" in d.attrs:
            entries[d.attrs["PROGRAM"]].append(f"transaction {d.name}")
            if d.attrs["PROGRAM"] not in names:
                missing[d.attrs["PROGRAM"]].append(
                    f"transaction {d.name} ({d.file}:{d.line})"
                )
        if d.kind == "PROGRAM" and d.name not in names and not _is_system(d.name):
            missing[d.name].append(f"defined in {d.file}:{d.line}")
    for f in e.java:
        code = re.sub(r"/\*.*?\*/|^\s*//.*?$", "", f.text, flags=re.S | re.M)
        for name in sorted(set(re.findall(r'"([A-Z][A-Z0-9]{0,7})"', code)) & names):
            entries[name].append(f"Java {f.path.name}")
    edges: dict[str, set[str]] = defaultdict(set)
    known = names | set(e.assembler)
    for p in e.programs:
        targets = {c.target for c in p.calls if c.target} | (p.literals & known)
        edges[p.name] = {t for t in targets if t != p.name}
    live: set[str] = set()
    queue = deque(n for n in entries if n in names)
    while queue:
        n = queue.popleft()
        if n in live:
            continue
        live.add(n)
        queue.extend(t for t in edges[n] if t in names)
    lost = [f"{n}: {', '.join(why)}; no source" for n, why in sorted(missing.items())]
    return Graph(entries, steps, edges, live, lost)


# --------------------------------------------------------------------------
# Paragraphs: reachability
# --------------------------------------------------------------------------


def dead_paragraphs(paragraphs: list[Paragraph]) -> list[Paragraph]:
    """Paragraphs that no path of control reaches.

    Control enters at the first paragraph (and declaratives). A paragraph
    falls through to the next one unless it ends in GOBACK, STOP RUN, GO TO
    and the like, or is the last of the PERFORM that control is in: there
    control goes back. PERFORM starts at its target, and ends at the end of
    it, of its THRU or of the section; a GO TO inside stays in the PERFORM.
    Any other mention of a paragraph name (CICS HANDLE LABEL, SORT
    procedures) counts as a jump in no PERFORM. Control does not go on from
    a paragraph that ends in a PERFORM of one that never comes back, such as
    one that ends the CICS task.
    """

    index: dict[str, int] = {}
    for i, p in enumerate(paragraphs):
        index.setdefault(p.name, i)
    members: dict[str, list[int]] = defaultdict(list)
    for i, p in enumerate(paragraphs):
        if p.section:
            members[p.section].append(i)

    def last(name: str) -> int:
        i = index[name]
        return max([i, *members[name]]) if paragraphs[i].is_section else i

    def span(target: str, thru: str | None) -> tuple[int, int]:
        return index[target], last(thru if thru in index else target)

    back: set[tuple[int, int]] = set()  # the PERFORMs that may come back

    def goes_on(p: Paragraph) -> bool:
        ends = p.last_perform and span(*p.last_perform) not in back
        return p.exits or (p.falls_through and not ends)

    def comes_back(start: int, end: int) -> bool:
        seen, todo = {start}, [start]
        while todo:
            i = todo.pop()
            if i == end and goes_on(paragraphs[i]):
                return True
            further = [index[g] for g in paragraphs[i].gotos if g in index]
            if goes_on(paragraphs[i]) and i + 1 < len(paragraphs):
                further.append(i + 1)
            todo += [n for n in further if n not in seen]
            seen.update(further)
        return False

    spans = {span(t, u) for p in paragraphs for t, u in p.performs if t in index}
    while new := {s for s in spans - back if comes_back(*s)}:
        back |= new

    # (paragraph, the last paragraph of the PERFORM control is in, if any)
    reached: set[tuple[int, int | None]] = set()
    queue: deque[tuple[int, int | None]] = deque()

    def mark(i: int, end: int | None) -> None:
        if (i, end) not in reached:
            reached.add((i, end))
            queue.append((i, end))

    if paragraphs:
        mark(0, None)
    for i, p in enumerate(paragraphs):
        if p.declarative:
            mark(i, None)
    while queue:
        i, end = queue.popleft()
        p = paragraphs[i]
        for target, thru in p.performs:
            if target in index:
                mark(*span(target, thru))
        for name in p.gotos:
            if name in index:
                mark(index[name], end)
        for name in p.mentions:
            if name in index:
                mark(index[name], None)
        if goes_on(p) and i != end and i + 1 < len(paragraphs):
            mark(i + 1, end)
    live = {i for i, _ in reached}
    return [p for i, p in enumerate(paragraphs) if i not in live]


# --------------------------------------------------------------------------
# Translation hazards found by the scanner
# --------------------------------------------------------------------------


_OPEN_SCOPE = {"IF", "EVALUATE", "SEARCH"}
_CLOSE_SCOPE = {"END-IF": "IF", "END-EVALUATE": "EVALUATE", "END-SEARCH": "SEARCH"}


def next_sentence_hazards(program: Program) -> list[Hazard]:
    """NEXT SENTENCE that jumps further than an agent would assume.

    NEXT SENTENCE goes to after the next separator period, ignoring scope
    terminators. Inside an inline PERFORM it leaves the loop; inside an
    END-IF scope it skips whatever follows the END-IF in that sentence.
    """

    hazards: list[Hazard] = []
    tokens = [t for t in program.tokens if not t.literal]
    proc_start = next(
        (
            k
            for k in range(len(tokens) - 1)
            if tokens[k].text == "PROCEDURE" and tokens[k + 1].text == "DIVISION"
        ),
        len(tokens),
    )
    stack: list[str] = []
    for k in range(proc_start, len(tokens) - 1):
        w = tokens[k].text
        if w == ".":
            stack.clear()
        elif w in _OPEN_SCOPE:
            stack.append(w)
        elif w == "PERFORM":
            nxt = tokens[k + 1].text
            if nxt in {"UNTIL", "VARYING", "WITH", "TEST"} or nxt.isdigit():
                stack.append("PERFORM")
        elif w == "END-PERFORM" and "PERFORM" in stack:
            while stack and stack.pop() != "PERFORM":
                pass
        elif w in _CLOSE_SCOPE and _CLOSE_SCOPE[w] in stack:
            while stack and stack.pop() != _CLOSE_SCOPE[w]:
                pass
        elif w == "NEXT" and tokens[k + 1].text == "SENTENCE" and stack:
            depth = len(stack)
            level = depth
            skipped = []
            leaves_loop = False
            j = k + 2
            while j < len(tokens) and tokens[j].text != ".":
                t = tokens[j].text
                if t in _OPEN_SCOPE:
                    level += 1
                elif t in _CLOSE_SCOPE or t == "END-PERFORM":
                    level -= 1
                    if level < depth and t == "END-PERFORM" and "PERFORM" in stack:
                        leaves_loop = True
                elif level < depth and t in estate._VERBS:
                    skipped.append(tokens[j])
                j += 1
            end = tokens[j] if j < len(tokens) else tokens[-1]
            where = tokens[k].where()
            if leaves_loop:
                hazards.append(
                    Hazard(
                        "NEXT SENTENCE",
                        "inside an inline PERFORM: control leaves the loop "
                        f"(continues after the period at line {end.line}), "
                        "not at the next iteration",
                        where,
                    )
                )
            elif skipped:
                hazards.append(
                    Hazard(
                        "NEXT SENTENCE",
                        f"skips {len(skipped)} statement(s) after the END-IF "
                        f"(continues after the period at line {end.line})",
                        where,
                    )
                )
    return hazards


# --------------------------------------------------------------------------
# Data sets: lineage and layouts
# --------------------------------------------------------------------------


@dataclass
class DataSetInfo:
    dsn: str
    file: Path | None = None
    rel: str = ""  # the data file, relative to the estate root
    sources: list[tuple[str, str, str, bool]] = field(default_factory=list)
    # (source dsn, how, where, same record layout)
    writers: list[tuple[str, str]] = field(default_factory=list)  # (program, where)
    readers: list[tuple[str, str]] = field(default_factory=list)
    layouts: set[str] = field(default_factory=set)
    cluster: dict[str, str] = field(default_factory=dict)


def _record_copybook(p: Program, fc: estate.FileControl) -> str | None:
    for name in [*sorted(fc.into), *fc.records]:
        d = next((x for x in p.data if x.name == name and x.level == 1), None)
        if d is not None and d.file != p.rel:
            return Path(d.file).stem.upper()
    return None


def _lineage(e: Estate) -> tuple[dict[str, DataSetInfo], dict[tuple[str, str], list]]:
    """Data sets, what produces them, and each program step's inputs."""

    sets: dict[str, DataSetInfo] = {}

    def info(dsn: str) -> DataSetInfo:
        if dsn not in sets:
            path = e.data_file(dsn)
            rel = path.relative_to(e.root).as_posix() if path else ""
            sets[dsn] = DataSetInfo(dsn, path, rel)
        return sets[dsn]

    program_inputs: dict[tuple[str, str], list] = defaultdict(list)
    aix_base: dict[str, str] = {}
    for job in e.jobs:
        for step in job.steps:
            where = step.where()
            dsn = {n: dd.dsn for n, dd in step.dds.items() if dd.dsn}
            program = e.program(step.pgm) if step.pgm else None
            if program is not None:
                for dd_name, name in dsn.items():
                    fc = next(
                        (f for f in program.files.values() if f.assign == dd_name), None
                    )
                    if fc is None:
                        continue
                    modes = fc.opens or {"INPUT"}
                    layout = _record_copybook(program, fc)
                    if layout:
                        info(name).layouts.add(layout)
                    if modes & {"INPUT", "I-O"}:
                        info(name).readers.append((program.name, where))
                        program_inputs[(program.name, where)].append(
                            (dd_name, name, fc)
                        )
                    if modes & {"OUTPUT", "EXTEND", "I-O"}:
                        info(name).writers.append((program.name, where))
                continue
            if step.pgm == "IDCAMS" and "SYSIN" in step.dds:
                for cmd in estate.read_idcams(e.control_lines(step.dds["SYSIN"])):
                    params = cmd.params
                    src = dsn.get(params.get("INFILE", "")) or params.get("INDATASET")
                    dst = dsn.get(params.get("OUTFILE", "")) or params.get("OUTDATASET")
                    if cmd.command in {"REPRO", "BLDINDEX"} and src and dst:
                        same = cmd.command == "REPRO"
                        _add_source(info(dst), (src.upper(), cmd.command, where, same))
                        info(src.upper())
                    elif cmd.command == "DEFINE CLUSTER" and "NAME" in params:
                        info(params["NAME"].upper()).cluster = {
                            k: v
                            for k, v in params.items()
                            if k in {"KEYS", "RECORDSIZE"}
                        }
                        kind = next(
                            (
                                w
                                for w in ("INDEXED", "NONINDEXED", "NUMBERED", "LINEAR")
                                if re.search(rf"\b{w}\b", cmd.text, re.I)
                            ),
                            "INDEXED",
                        )
                        info(params["NAME"].upper()).cluster["TYPE"] = kind
                    elif cmd.command in {"DEFINE ALTERNATEINDEX", "DEFINE AIX"}:
                        if "NAME" in params and "RELATE" in params:
                            aix_base[params["NAME"].upper()] = params["RELATE"].upper()
                    elif cmd.command == "DEFINE PATH" and "NAME" in params:
                        aix = params.get("PATHENTRY", "").upper()
                        base = aix_base.get(aix, aix)
                        _add_source(
                            info(params["NAME"].upper()), (base, "PATH", where, True)
                        )
                continue
            if step.pgm in {"SORT", "ICEMAN", "SYNCSORT"}:
                out = dsn.get("SORTOUT")
                for n, name in dsn.items():
                    if n.startswith("SORTIN") and out:
                        _add_source(info(out), (name, "SORT", where, True))
                continue
            if step.pgm in {"IEBGENER", "ICEGENER"}:
                if "SYSUT1" in dsn and "SYSUT2" in dsn:
                    _add_source(
                        info(dsn["SYSUT2"]), (dsn["SYSUT1"], "copy", where, True)
                    )
                continue
    # CICS programs reach VSAM files through the CSD's FILE definitions.
    csd_files = {
        d.name: d.attrs["DSNAME"]
        for d in e.csd
        if d.kind == "FILE" and "DSNAME" in d.attrs
    }
    for program in e.programs:
        values = {d.name: d.value for d in program.data if d.value}
        for x in program.execs:
            if x.kind != "CICS" or x.command not in _CICS_FILE_COMMANDS:
                continue
            target = x.option("DATASET") or x.option("FILE")
            if target is None:
                continue
            name = target.value if target.literal else values.get(target.text, "")
            dsn = csd_files.get(name.strip().upper())
            if not dsn:
                continue
            where = f"{x.file}:{x.line}"
            record = x.option("INTO") or x.option("FROM")
            if record is not None:
                d = next(
                    (y for y in program.data if y.name == record.text and y.level == 1),
                    None,
                )
                if d is not None and d.file != program.rel:
                    info(dsn).layouts.add(Path(d.file).stem.upper())
            if x.command in {"WRITE", "REWRITE", "DELETE"}:
                info(dsn).writers.append((program.name, where))
            else:
                info(dsn).readers.append((program.name, where))
    # Layouts flow along copies that keep the record format.
    changed = True
    while changed:
        changed = False
        for s in list(sets.values()):
            for src, _how, _where, same in s.sources:
                if not same or src not in sets:
                    continue
                for a, b in ((sets[src], s), (s, sets[src])):
                    if not a.layouts <= b.layouts:
                        b.layouts |= a.layouts
                        changed = True
    return sets, program_inputs


def _add_source(s: DataSetInfo, source: tuple[str, str, str, bool]) -> None:
    if source not in s.sources:
        s.sources.append(source)


_CICS_FILE_COMMANDS = {
    "READ",
    "READNEXT",
    "READPREV",
    "STARTBR",
    "WRITE",
    "REWRITE",
    "DELETE",
}


def _origins(
    dsn: str, sets: dict[str, DataSetInfo], seen: frozenset = frozenset()
) -> tuple[list[tuple[str, str]], list[str]]:
    """Where a data set's content comes from.

    Returns the chains that end in a data file of the estate, each with the
    data set holding that file, and the programs that write the data set or
    anything upstream of it.
    """

    s = sets.get(dsn)
    if s is None or dsn in seen:
        return [], []
    seeds: list[tuple[str, str]] = []
    writers = [f"{program} ({where})" for program, where in s.writers]
    if s.file is not None:
        seeds.append((f"data file {s.rel}", dsn))
    for src, how, where, _same in s.sources:
        up_seeds, up_writers = _origins(src, sets, seen | {dsn})
        seeds += [
            (f"{how} ({where}) of {src} <- {chain}", seed) for chain, seed in up_seeds
        ]
        writers += [w for w in up_writers if w not in writers]
    return seeds, writers


# --------------------------------------------------------------------------
# Data files: checks against their layouts
# --------------------------------------------------------------------------

_EBCDIC_SPACE, _ASCII_SPACE = 0x40, 0x20


def _zoned_state(raw: bytes, signed: bool, ebcdic: bool) -> tuple[str, str]:
    """('ok'|'low-values'|'spaces'|'invalid', sign form of the last byte)."""

    if all(b == 0 for b in raw):
        return "low-values", ""
    if all(b in (_EBCDIC_SPACE, _ASCII_SPACE) for b in raw):
        return "spaces", ""
    body, last = raw[:-1], raw[-1]
    if ebcdic:
        if any(b >> 4 != 0xF or b & 0xF > 9 for b in body) or last & 0xF > 9:
            return "invalid", ""
        zone = last >> 4
        if zone == 0xF:
            return "ok", "plain"
        if signed and zone in (0xC, 0xD):
            return "ok", "zone C/D"
        return "invalid", ""
    if any(not 0x30 <= b <= 0x39 for b in body):
        return "invalid", ""
    if 0x30 <= last <= 0x39:
        return "ok", "plain"
    if signed and (last in b"{}" or 0x41 <= last <= 0x52):
        return "ok", "overpunch {A-R}"
    if signed and 0x70 <= last <= 0x79:
        return "ok", "ASCII p-y"
    return "invalid", ""


def _packed_ok(raw: bytes) -> bool:
    nibbles = [n for b in raw for n in (b >> 4, b & 0xF)]
    return all(n <= 9 for n in nibbles[:-1]) and nibbles[-1] in (
        0xA,
        0xB,
        0xC,
        0xD,
        0xE,
        0xF,
    )


def scan_data(path: Path, layout: Layout, data_set: str | None) -> DataResult:
    result = DataResult(str(path), data_set, Path(layout.source).stem.upper())
    raw = path.read_bytes()
    size = layout.length
    if not raw or len(raw) % size:
        result.notes.append(
            f"{len(raw)} bytes is not a whole number of {size}-byte records"
        )
        return result
    records = [raw[i : i + size] for i in range(0, len(raw), size)]
    result.records = len(records)
    fields = [f for f in layout.fields() if f.kind != "group"]
    plain = [f for f in fields if not f.views]
    text = [f for f in plain if f.kind == "alnum"]
    spaces = {_EBCDIC_SPACE: 0, _ASCII_SPACE: 0}
    for r in records:
        for f in text:
            for b in r[f.offset : f.offset + f.length]:
                if b in spaces:
                    spaces[b] += 1
    ebcdic = spaces[_EBCDIC_SPACE] >= spaces[_ASCII_SPACE]
    result.encoding = "EBCDIC" if ebcdic else "ASCII"
    sign_forms: dict[str, int] = defaultdict(int)
    for f in plain:
        if f.kind != "numeric" or f.pic is None:
            continue
        bad: dict[str, int] = defaultdict(int)
        for r in records:
            b = r[f.offset : f.offset + f.length]
            if f.pic.usage == "display":
                state, form = _zoned_state(b, f.pic.signed, ebcdic)
                if state != "ok":
                    bad[state] += 1
                elif f.pic.signed:
                    sign_forms[form] += 1
            elif f.pic.usage == "comp-3":
                if all(x == 0 for x in b):
                    bad["low-values"] += 1
                elif not _packed_ok(b):
                    bad["invalid"] += 1
            else:
                value = int.from_bytes(b, "big", signed=f.pic.signed)
                if abs(value) >= 10 ** (f.pic.int_digits + f.pic.scale):
                    bad["binary value wider than the picture"] += 1
        for state, count in sorted(bad.items()):
            result.invalid.append(f"{f.name}: {count} record(s) {state}")
    if sign_forms:
        result.signs = ", ".join(f"{k} {v}" for k, v in sorted(sign_forms.items()))
    views = sorted({v for f in fields for v in f.views})
    if views:
        binary = any(
            f.views and f.pic is not None and f.pic.usage != "display" for f in fields
        )
        result.notes.append(
            f"{sum(1 for f in fields if f.views)} fields in REDEFINES views "
            f"({', '.join(views[:6])}{'...' if len(views) > 6 else ''}) not checked"
            + (
                "; the views mix binary and text, so code page conversion needs a "
                "per-record selector"
                if binary
                else ""
            )
        )
    return result


def _ibm_signs(d: DataResult) -> bool:
    return "zone C/D" in d.signs or "overpunch" in d.signs


# --------------------------------------------------------------------------
# The assessment
# --------------------------------------------------------------------------


def _compile(p: Program, e: Estate) -> Compiled:
    if p.online or p.kinds == ["SQL"] or (p.kinds == ["DLI"] and p.execs):
        online = _compile_online(p, e)
        if online is not None:
            return online
    dirs = e.copybook_dirs
    first = compile_listing(p.source.path, dirs)
    if first.ok:
        return first
    tabs = p.source.has_tabs or any(
        e.library.files[c.name].has_tabs for c in p.copies if c.resolved
    )
    if tabs:
        retry = compile_listing(
            p.source.path, dirs, (f"-ftab-width={_TAB_WIDTH_RETRY}",)
        )
        if retry.ok:
            retry.errors = first.errors
            return retry
    return first


def _no_sql(p: Program, e: Estate) -> str:
    """The source without its EXEC SQL and EXEC DLI, columns past 72 blank."""

    from . import cics, ims, sql

    if ims.uses(p):
        try:
            return ims.prepare(e, p).source
        except (ims.ImsError, cics.TranslationError):
            return cics.strip_columns(p.source.text)
    if not sql.uses(p):
        return cics.strip_columns(p.source.text)
    try:
        return sql.prepare(e, p).source
    except sql.SqlError:
        return cics.strip_columns(p.source.text)


def _unmodelled(p: Program, e: Estate) -> str:
    """Why the model of Db2 cannot take a program."""

    from . import sql

    try:
        sql.prepare(e, p)
    except sql.SqlError as error:
        return str(error)
    return ""


def _no_database(p: Program, e: Estate) -> str:
    """Why the model of IMS cannot take a program."""

    from . import cics, ims

    try:
        ims.prepare(e, p)
    except (ims.ImsError, cics.TranslationError) as error:
        return str(error)
    return ""


def _untranslated(p: Program, e: Estate) -> str:
    from . import cics

    try:
        cics.translate(p.name, _no_sql(p, e), cics.commarea(p))
    except cics.TranslationError as error:
        return str(error)
    return ""


def _translates(p: Program, e: Estate) -> bool:
    """A CICS program the translator takes; one that also uses IMS or MQ is
    blocked by those."""

    return not _untranslated(p, e)


def _compile_online(p: Program, e: Estate) -> Compiled | None:
    """A CICS or DB2 program as the models compile it: translated (every
    line kept where it was), in variable format. None if the translator
    cannot take it."""

    from . import cics, ims, sql  # cics needs oracle, oracle program, and that this

    with tempfile.TemporaryDirectory(prefix="online_") as tmp:
        try:
            source, copies = cics.translated_source(e, p, Path(tmp))
        except (cics.TranslationError, sql.SqlError, ims.ImsError):
            return None
        compiled = compile_listing(source, [copies], sql.FLAGS)
    compiled.flags = ()  # not a retry: the format every such program is built in
    return compiled


def _message(message: str, e: Estate) -> str:
    """A cobc message with its path rewritten to the estate file it names."""

    m = re.match(r"^(?P<path>[^:]+):(?P<line>\d+):\s*(?P<rest>.*)$", message.strip())
    if not m:
        return message.strip()
    return f"{_estate_path(m.group('path'), e)}:{m.group('line')}: {m.group('rest')}"


def _estate_path(path: str, e: Estate) -> str:
    stem = Path(path).stem.upper()
    if stem in e.library.files:
        return e.library.files[stem].rel
    program = next((f for f in e.program_files if f.stem == stem), None)
    return program.rel if program else Path(path).name


def _abend_labels(p: Program, e: Estate) -> set[str]:
    """The labels a CICS program's HANDLE ABEND commands name: the
    translation drops them, as the CICS model ends a task that abends."""

    from . import cics

    try:
        t = cics.translate(p.name, _no_sql(p, e), cics.commarea(p))
    except cics.TranslationError:
        return set()
    return {
        value.strip("'")
        for c in t.commands
        if c.name == "HANDLE" and c.has("ABEND")
        for option, value in c.options
        if option == "LABEL" and value
    }


def _check_labels(p: Program, c: Compiled, e: Estate) -> list[str]:
    """Disagreements between the scanner's paragraphs and cobc's labels."""

    assert c.listing is not None
    issues = []
    mine = {x.name: x for x in p.paragraphs if x.name != "(start)"}
    referenced: set[str] = set()
    for x in p.paragraphs:
        for target, thru in x.performs:
            referenced.add(target)
            if thru:
                referenced.add(thru)
        referenced.update(x.gotos)
        referenced.update(x.mentions)
    abend_labels = _abend_labels(p, e) if "CICS" in p.kinds else set()
    for label in c.listing.labels:
        if label.kind not in "PS" or label.name.startswith("L$"):
            continue
        name = label.name
        if name not in mine:
            match = [
                n for n in mine if n.startswith(name) and mine[n].line == label.defined
            ]
            if len(match) != 1:
                issues.append(
                    f"cobc label {name} (line {label.defined}) not found by scanner"
                )
                continue
            name = match[0]
        if not label.refs and name in abend_labels:
            continue  # the CICS model never branches to a HANDLE ABEND label
        if bool(label.refs) != (name in referenced):
            issues.append(
                f"{name}: cobc says {'referenced' if label.refs else 'unreferenced'}, "
                "scanner disagrees"
            )
    labels = {
        n
        for n in (lb.name for lb in c.listing.labels if lb.kind in "PS")
        if not n.startswith("L$")
    }
    for n in mine:
        if n not in labels and not any(n.startswith(lb) for lb in labels):
            issues.append(f"scanner paragraph {n} not in cobc's labels")
    next_sentences = sum(
        1
        for k, t in enumerate(p.tokens[:-1])
        if t.text == "NEXT" and not t.literal and p.tokens[k + 1].text == "SENTENCE"
    )
    cobc_jumps = sum(
        len(lb.refs) for lb in c.listing.labels if lb.name.startswith("L$")
    )
    if next_sentences != cobc_jumps:
        issues.append(
            f"{next_sentences} NEXT SENTENCE found by scanner, {cobc_jumps} by cobc"
        )
    return issues


def _data_usage(p: Program, c: Compiled) -> tuple[int, list[str], list[str]]:
    """(named items, unused items, removable WORKING-STORAGE records)."""

    assert c.listing is not None
    symbols = [s for s in c.listing.symbols if s.type != "FILE" and s.name != "FILLER"]

    def where(name: str, line: int) -> str:
        for d in p.data:
            if d.line == line and (d.name == name or d.name.startswith(name)):
                return f"{d.file}:{d.line}"
        return f"line {line}"

    unused = [
        f"{s.name} ({where(s.name, s.defined)})"
        for s in symbols
        if s.status == "not referenced"
    ]
    removable = []
    all_symbols = c.listing.symbols
    for i, s in enumerate(all_symbols):
        if s.level not in (1, 77) or s.section not in {
            "WORKING-STORAGE",
            "LOCAL-STORAGE",
        }:
            continue
        group = [s]
        for t in all_symbols[i + 1 :]:
            if t.level in (1, 77) or t.type == "FILE" or t.section != s.section:
                break
            group.append(t)
        named = [g for g in group if g.name != "FILLER"]
        if named and all(g.status == "not referenced" for g in named):
            removable.append(
                f"{s.name} ({where(s.name, s.defined)}, {s.size or 0} bytes)"
            )
    return len(symbols), unused, removable


def assess(root: Path, name: str) -> Assessment:
    e = estate.load(root)
    g = _graph(e)
    callers: dict[str, list[str]] = defaultdict(list)
    for src, targets in g.edges.items():
        for t in targets:
            callers[t].append(src)
    sets, program_inputs = _lineage(e)
    data_results, scanned, unlinked = _scan_data_sets(e, sets)
    digests: dict[str, list[str]] = defaultdict(list)
    for path in e.data_files:
        digests[hashlib.sha256(path.read_bytes()).hexdigest()].append(
            path.relative_to(e.root).as_posix()
        )
    duplicates = sorted(sorted(v) for v in digests.values() if len(v) > 1)

    used_live = {
        c.name for p in e.programs if p.name in g.live for c in p.copies if c.resolved
    }
    dead_copybooks = []
    for stem, f in sorted(e.library.files.items()):
        if stem in used_live or f.ours:
            continue
        users = sorted({p.name for p in e.programs for c in p.copies if c.name == stem})
        note = f" (copied only by {', '.join(users)})" if users else ""
        dead_copybooks.append(f"{f.rel}{note}")

    results: list[ProgramResult] = []
    named_fields: dict[str, dict[str, bool]] = defaultdict(dict)
    for p in sorted(e.programs, key=lambda p: p.rel):
        run_by = list(g.entries.get(p.name, []))
        run_by += [
            f"called by {c}" for c in sorted(callers.get(p.name, [])) if c in g.live
        ]
        r = ProgramResult(
            p.name, p.rel, p.source.lines, p.kinds, run_by, p.name in g.live
        )
        r.paragraphs = sum(1 for x in p.paragraphs if x.name != "(start)")
        r.statements = sum(p.verbs.values())
        r.arithmetic = sum(p.verbs.get(v, 0) for v in estate._ARITHMETIC)
        r.scaled_arithmetic = p.scaled_arithmetic
        c = _compile(p, e)
        r.compiled = c.ok
        if c.ok:
            r.compile_note = " ".join(c.flags)
            if c.flags:
                first = _message(c.errors[0], e)
                r.gaps.append(
                    Gap(
                        "tabs",
                        f"compiles only with {' '.join(c.flags)}; at cobc's default "
                        f"tab width 8 it fails: {first}",
                    )
                )
            r.checks = _check_labels(p, c, e)
            r.data_items, r.unused_items, r.removable = _data_usage(p, c)
            if r.live:
                _record_named_fields(p, c, named_fields)
        else:
            r.compile_note = _message(c.errors[0], e) if c.errors else "failed"
        r.dead_paragraphs = [
            f"{x.name} ({x.file}:{x.line})" for x in dead_paragraphs(p.paragraphs)
        ]
        r.hazards = next_sentence_hazards(p)
        for where in p.features.get("ALTER", []):
            r.hazards.append(
                Hazard("ALTER", "paragraph targets change at run time", where)
            )
        for where in p.features.get("GO TO DEPENDING", []):
            r.hazards.append(Hazard("GO TO DEPENDING", "computed jump", where))
        _gaps(r, p, c, e)
        for step in g.steps.get(p.name, []):
            if p.using and step.parm:
                r.needs.append(
                    f"take the JCL PARM as an argument ('{step.parm}' in "
                    f"{step.where()}; PROCEDURE DIVISION USING {', '.join(p.using)})"
                )
        _inputs(r, p, program_inputs, sets, scanned)
        results.append(r)

    compiled = {r.name for r in results if r.compiled}
    copybook_fields: dict[str, list[str]] = {}
    for stem, status in sorted(named_fields.items()):
        if stem in e.library.files and e.library.files[stem].ours:
            continue
        # A program cobc cannot compile counts any word in it as a use.
        words = {
            t.text
            for p in e.programs
            if p.name in g.live
            and p.name not in compiled
            and any(c.name == stem for c in p.copies)
            for t in p.tokens
            if not t.literal
        }
        never = sorted(n for n, used in status.items() if not used and n not in words)
        if never:
            copybook_fields[stem] = never

    routes = {}
    for r in results:
        if not r.live:
            r.route = "cut"
        elif any(gap.blocking for gap in r.gaps):
            r.route = "blocked"
        else:
            r.route = "scaffold"
        routes[r.name] = r.route
    for r in results:
        callers_of = [x for x in callers.get(r.name, []) if x in g.live]
        if r.route == "scaffold" and not g.entries.get(r.name) and callers_of:
            if all(routes.get(x) == "blocked" for x in callers_of):
                r.needs.append(
                    f"only blocked programs call it ({', '.join(sorted(callers_of))}): "
                    "port it with them"
                )

    jobs = []
    for job in e.jobs:
        run = {p for s in job.steps for p in programs_run(s)}
        progs = sorted(x for x in run if not _is_system(x))
        utilities = sorted(
            {s.pgm for s in job.steps if s.pgm in UTILITIES}
            | {x for x in run if _is_system(x)}
        )
        jobs.append(JobResult(job.name, job.file, progs, utilities))
    used_procs = {s.proc for j in e.jobs for s in j.steps if s.proc}
    unused_procs = sorted(
        rel for stem, (rel, _) in e.procs.items() if stem not in used_procs
    )
    return Assessment(
        name,
        cobc.version(),
        results,
        sum(1 for f in e.library.files.values() if not f.ours),
        dead_copybooks,
        copybook_fields,
        jobs,
        unused_procs,
        sum(1 for d in e.csd if d.kind == "TRANSACTION"),
        data_results,
        unlinked,
        duplicates,
        g.missing,
        _pilot(results),
    )


def _record_named_fields(
    p: Program, c: Compiled, named: dict[str, dict[str, bool]]
) -> None:
    """For each copybook field: does this program name it (directly)?"""

    assert c.listing is not None
    for s in c.listing.symbols:
        if s.type in {"GROUP", "FILE", "CONDITIONAL"} or s.name == "FILLER":
            continue
        d = next((x for x in p.data if x.line == s.defined and x.name == s.name), None)
        if d is None or d.file == p.rel:
            continue
        stem = Path(d.file).stem.upper()
        named[stem][s.name] = named[stem].get(s.name, False) or s.status == "referenced"


def _scan_data_sets(
    e: Estate, sets: dict[str, DataSetInfo]
) -> tuple[list[DataResult], dict[str, DataResult], list[str]]:
    """Check every data file a job loads against the layout programs read it with."""

    results: list[DataResult] = []
    scanned: dict[str, DataResult] = {}
    layouts: dict[str, Layout | str] = {}

    def layout_of(copybook: str) -> Layout | str:
        if copybook not in layouts:
            source = e.library.files.get(copybook)
            if source is None:
                layouts[copybook] = "copybook not in the estate"
            else:
                try:
                    layouts[copybook] = parse(source.text, source.rel)
                except (Unsupported, ValueError) as err:
                    layouts[copybook] = str(err)
        return layouts[copybook]

    linked: set[Path] = set()
    for s in sorted(sets.values(), key=lambda s: s.dsn):
        if s.file is None:
            continue
        linked.add(s.file)
        rel = s.file.relative_to(e.root).as_posix()
        if len(s.layouts) != 1:
            r = DataResult(rel, s.dsn, None)
            r.notes.append(
                "no program reads it"
                if not s.layouts
                else f"read with several layouts: {', '.join(sorted(s.layouts))}"
            )
        else:
            copybook = next(iter(s.layouts))
            layout = layout_of(copybook)
            if isinstance(layout, str):
                r = DataResult(rel, s.dsn, copybook)
                r.notes.append(f"layout not checked: {layout}")
            else:
                r = scan_data(s.file, layout, s.dsn)
                r.file = rel
        results.append(r)
        scanned[s.dsn] = r
    unlinked = sorted(
        path.relative_to(e.root).as_posix()
        for path in e.data_files
        if path not in linked
    )
    return results, scanned, unlinked


def _gaps(r: ProgramResult, p: Program, c: Compiled, e: Estate) -> None:
    for kind in p.kinds:
        first = next((x for x in p.execs if x.kind == kind), None)
        where = [f"{first.file}:{first.line}"] if first else []
        key = kind.lower()
        if key == "cics" and not _translates(p, e):
            r.gaps.append(Gap("cics-untranslated", _untranslated(p, e), where))
            continue
        if key == "sql" and (why := _unmodelled(p, e)):
            r.gaps.append(Gap("sql-untranslated", why, where))
            continue
        if key == "dli" and (why := _no_database(p, e)):
            r.gaps.append(Gap("dli-untranslated", why, where))
            continue
        if key == "mq" and "CICS" not in p.kinds:
            key = "mq-batch"
        r.gaps.append(Gap(key, _GAP_TEXT[key][0], where))
    if not c.ok:
        r.gaps.append(Gap("compile", r.compile_note))
    for copy in p.copies:
        if copy.resolved is None and not copy.system:
            r.gaps.append(
                Gap("missing-copybook", copy.name, [f"{copy.file}:{copy.line}"])
            )
    names = {x.name for x in e.programs}
    seen: set[str] = set()
    for call in p.calls:
        target = call.target
        if target is None or target in seen:
            continue
        seen.add(target)
        where = [f"{call.file}:{call.line}"]
        if target in names:
            r.needs.append(
                f"calls {target} ({call.via}): port it too, or keep it callable"
            )
        elif target in e.assembler:
            r.gaps.append(
                Gap(
                    "assembler",
                    f"{target} ({e.assembler[target].rel}): rewrite in Rust",
                    where,
                )
            )
        elif target.startswith("CEE"):
            r.gaps.append(Gap("le-service", f"{target}", where))
        elif not _is_system(target):
            r.gaps.append(Gap("missing-program", target, where))
    organizations = defaultdict(list)
    for fc in p.files.values():
        organizations[fc.organization].append(f"{fc.name} ({fc.file}:{fc.line})")
    if organizations.get("indexed"):
        r.gaps.append(Gap("indexed-files", ", ".join(organizations["indexed"])))
    if organizations.get("relative"):
        r.gaps.append(Gap("relative-files", ", ".join(organizations["relative"])))
    feature_gaps = {
        "edited pictures": "edited-pictures",
        "SORT statement": "sort-statement",
        "MERGE statement": "sort-statement",
        "ALTER": "alter",
    }
    for feature, locations in sorted(p.features.items()):
        kind = feature_gaps.get(feature)
        if kind is None and feature in _HANDLED:
            continue
        r.gaps.append(
            Gap(
                kind or "data-feature",
                feature if kind is None else f"{len(locations)} place(s)",
                locations[:3],
            )
        )
    for fc in p.files.values():
        layout = _record_copybook(p, fc)
        if layout and layout in e.library.files:
            try:
                parse(e.library.files[layout].text, e.library.files[layout].rel)
            except (Unsupported, ValueError) as err:
                r.gaps.append(Gap("record-layout", f"{layout} for {fc.name}: {err}"))


def _inputs(
    r: ProgramResult,
    p: Program,
    program_inputs: dict[tuple[str, str], list],
    sets: dict[str, DataSetInfo],
    scanned: dict[str, DataResult],
) -> None:
    seen = set()
    signed: list[str] = []
    for (name, where), inputs in sorted(program_inputs.items()):
        if name != p.name:
            continue
        for dd_name, dsn, fc in inputs:
            if (dd_name, dsn) in seen:
                continue
            seen.add((dd_name, dsn))
            seeds, writers = _origins(dsn, sets)
            seeds = [
                (c, d)
                for k, (c, d) in enumerate(seeds)
                if d not in {x for _, x in seeds[:k]}
            ]
            writers = [w for w in writers if not w.startswith(p.name + " ")]
            layout = _record_copybook(p, fc) or "layout in the program"
            text = "; ".join(c for c, _ in seeds) or "no data file"
            if writers:
                text += f"; also written by {', '.join(writers)}"
            r.inputs.append(f"{dd_name} {dsn} [{layout}]: {text}")
            if not seeds and not writers:
                r.gaps.append(Gap("no-test-data", f"{dd_name} {dsn}", [where]))
                continue
            for _chain, seed in seeds:
                data = scanned.get(seed)
                if data is None:
                    continue
                if data.invalid:
                    gap = Gap(
                        "invalid-data",
                        f"{dd_name} can be loaded from {data.file}: "
                        f"{'; '.join(data.invalid[:3])}",
                        [where],
                    )
                    if all(g.detail != gap.detail for g in r.gaps):
                        r.gaps.append(gap)
                if _ibm_signs(data):
                    signed.append(data.file)
    if signed:
        r.needs.append(
            "read signed DISPLAY fields with SignStyle::Ebcdic: they carry IBM zone "
            f"signs ({', '.join(sorted(set(signed)))})"
        )


def _pilot(results: list[ProgramResult]) -> list[str]:
    """Batch programs that can go first.

    Ranked by: fewest gaps no task covers yet; then most multiplications and
    divisions (where intermediate precision makes a naive port drift, R1);
    then most other arithmetic; then fewest lines.
    """

    candidates = [
        r for r in results if r.route == "scaffold" and r.compiled and not r.kinds
    ]
    candidates.sort(
        key=lambda r: (
            len({g.kind for g in r.gaps if g.covered_by is None}),
            -r.scaled_arithmetic,
            -r.arithmetic,
            r.lines,
        )
    )
    out = []
    for r in candidates[:5]:
        open_gaps = sorted({g.kind for g in r.gaps if g.covered_by is None})
        planned = sorted({f"{g.kind} ({g.covered_by})" for g in r.gaps if g.covered_by})
        out.append(
            f"{r.name}: {r.scaled_arithmetic} multiply/divide, {r.arithmetic} "
            f"arithmetic statements in all, {r.lines} lines; gaps planned: "
            f"{', '.join(planned) or 'none'}; "
            f"not planned: {', '.join(open_gaps) or 'none'}"
        )
    return out


# --------------------------------------------------------------------------
# Report
# --------------------------------------------------------------------------


def _table(header: list[str], rows: list[list[str]]) -> list[str]:
    out = [
        "| " + " | ".join(header) + " |",
        "| " + " | ".join("---" for _ in header) + " |",
    ]
    out += [
        "| " + " | ".join(c.replace("|", "\\|") for c in row) + " |" for row in rows
    ]
    return out


def _gap_label(g: Gap) -> str:
    text = _GAP_TEXT[g.kind][0]
    if g.kind == "data-feature":
        return f"{text}: {g.detail}"
    if g.kind in {"le-service", "assembler"}:
        return f"{text}: {g.detail.split()[0]}"
    return text


def report(a: Assessment) -> str:
    progs = a.programs
    live = [r for r in progs if r.live]
    lines = [
        f"# Assessment: {a.name}",
        "",
        f"Generated by `python -m cobcrab.assess` with GnuCOBOL {a.cobc_version} "
        "(`-std=ibm`). Locations are the original files and lines, relative to the "
        "estate root.",
        "",
        "## Summary",
        "",
    ]
    by_route = defaultdict(list)
    for r in progs:
        by_route[r.route].append(r)
    lines += _table(
        ["", "Count"],
        [
            ["Programs", str(len(progs))],
            ["Lines of COBOL (programs only)", f"{sum(r.lines for r in progs):,}"],
            ["Copybooks", str(a.copybooks)],
            ["JCL jobs", str(len(a.jobs))],
            ["CICS transactions", str(a.transactions)],
            ["Programs something runs", str(len(live))],
            [
                "Programs cobc compiles as they are",
                str(sum(1 for r in progs if r.compiled and not r.compile_note)),
            ],
            ["Route: scaffold now", str(len(by_route["scaffold"]))],
            ["Route: blocked", str(len(by_route["blocked"]))],
            ["Route: cut", str(len(by_route["cut"]))],
        ],
    )

    lines += ["", "## What can be cut", ""]
    lines += ["### Programs nothing runs", ""]
    cut = [r for r in progs if not r.live]
    if cut:
        lines += [
            "No JCL step, CICS transaction, CALL, XCTL or LINK (from a program "
            "that runs) reaches these; no literal in a running program names them.",
            "",
        ]
        lines += [f"- {r.name} ({r.file}, {r.lines} lines)" for r in cut]
    else:
        lines.append("None.")
    lines += ["", "### Copybooks nothing copies", ""]
    lines += [f"- {c}" for c in a.dead_copybooks] or ["None."]
    lines += ["", "### Dead paragraphs", ""]
    dead = [r for r in live if r.dead_paragraphs]
    if dead:
        lines.append(
            "Not reachable by PERFORM, GO TO or fall-through from the program's "
            "entry; programs cobc cannot compile are marked (scanner only)."
        )
        lines.append("")
        for r in dead:
            mark = "" if r.compiled else " (scanner only)"
            lines.append(f"- {r.name}{mark}: {', '.join(r.dead_paragraphs)}")
    else:
        lines.append("None in programs that run.")
    lines += ["", "### Unused data", ""]
    lines.append(
        "From cobc's cross-reference: items never referenced, directly or through "
        "a parent or child. A removable record is a WORKING-STORAGE 01 none of "
        "whose items is referenced."
    )
    lines.append("")
    rows = []
    for r in live:
        if r.compiled and (r.unused_items or r.removable):
            rows.append(
                [
                    r.name,
                    f"{len(r.unused_items)} of {r.data_items}",
                    "; ".join(r.removable) or "none",
                ]
            )
    lines += (
        _table(["Program", "Unused items", "Removable records"], rows)
        if rows
        else ["None."]
    )
    if a.copybook_fields:
        lines += [
            "",
            "Record fields no running program names (the bytes stay; a generated "
            "record type needs no accessor for them):",
            "",
        ]
        for stem, names in a.copybook_fields.items():
            lines.append(f"- {stem}: {', '.join(names)}")
    lines += ["", "### Jobs and procs", ""]
    utility_only = [j for j in a.jobs if not j.programs]
    lines.append(
        f"{len(a.jobs) - len(utility_only)} jobs run programs. {len(utility_only)} "
        "run only utilities (data set setup, copies, sorts, CICS file control, "
        "transfers); they need an equivalent in the target's operations, not a "
        "translation:"
    )
    lines.append("")
    lines.append(
        ", ".join(f"{j.name} ({'/'.join(j.utilities)})" for j in utility_only) or "none"
    )
    if a.unused_procs:
        lines += ["", f"Procs no job uses: {', '.join(a.unused_procs)}."]
    if a.duplicates:
        lines += ["", "### Identical data files", ""]
        lines += [f"- {' = '.join(d)}" for d in a.duplicates]

    lines += ["", "## How each program converts", ""]
    lines.append(
        "Route **scaffold**: compiles under cobc and needs nothing that blocks a "
        "port; its open gaps are framework work. **blocked**: needs something first "
        "(listed). **cut**: nothing runs it."
    )
    lines.append("")
    rows = []
    for r in sorted(
        progs, key=lambda r: ({"scaffold": 0, "blocked": 1, "cut": 2}[r.route], r.name)
    ):
        kinds = "/".join(r.kinds) or "batch"
        run_by = r.run_by[0] if r.run_by else "-"
        if len(r.run_by) > 1:
            run_by += f" (+{len(r.run_by) - 1})"
        gaps = ", ".join(sorted({g.kind for g in r.gaps})) or "-"
        rows.append([r.name, kinds, str(r.lines), run_by, r.route, gaps])
    lines += _table(["Program", "Kind", "Lines", "Run by", "Route", "Gaps"], rows)

    lines += ["", "## What is needed first", ""]
    for owner, title in (
        ("framework", "### Framework work (what cobcrab must still provide)"),
        ("estate", "### Estate work (what the owner must supply or decide)"),
    ):
        lines += [title, ""]
        grouped: dict[str, list[tuple[ProgramResult, Gap]]] = defaultdict(list)
        for r in live:
            for g in r.gaps:
                if g.owner == owner:
                    grouped[_gap_label(g)].append((r, g))
        rows = []
        for label, items in sorted(
            grouped.items(), key=lambda kv: (-len({r.name for r, _ in kv[1]}), kv[0])
        ):
            covered = items[0][1].covered_by or "not planned"
            blocking = "yes" if items[0][1].blocking else "no"
            names = sorted({r.name for r, _ in items})
            rows.append([label, blocking, covered, ", ".join(names)])
        lines += (
            _table(["Gap", "Blocks", "Planned in", "Programs"], rows)
            if rows
            else ["None."]
        )
        lines.append("")
    if a.missing:
        lines += ["Programs referenced but not in the estate:", ""]
        lines += [f"- {m}" for m in a.missing]
        lines.append("")

    lines += ["## Programs ready for a scaffold", ""]
    for r in sorted(live, key=lambda r: r.name):
        if r.route != "scaffold":
            continue
        lines += [f"### {r.name}", ""]
        lines.append(
            f"{r.file}, {r.lines} lines, {r.paragraphs} paragraphs, "
            f"{r.statements} statements ({r.arithmetic} arithmetic). "
            f"Run by: {'; '.join(r.run_by) or 'nothing'}."
        )
        lines.append("")
        if r.inputs:
            lines.append("Inputs:")
            lines += [f"- {i}" for i in r.inputs]
            lines.append("")
        if r.needs:
            lines.append("The scaffold must:")
            lines += [f"- {n}" for n in r.needs]
            lines.append("")
        if r.gaps:
            lines.append("Gaps:")
            for g in r.gaps:
                where = f" ({', '.join(g.where)})" if g.where else ""
                plan = f" [{g.covered_by}]" if g.covered_by else " [not planned]"
                lines.append(f"- {g.kind}: {g.detail}{where}{plan}")
            lines.append("")

    lines += ["## Translation hazards", ""]
    lines.append(
        "Constructs whose COBOL meaning differs from the obvious translation. "
        "The gate's fixtures must exercise each one."
    )
    lines.append("")
    rows = [[r.name, h.kind, h.where, h.detail] for r in live for h in r.hazards]
    lines += (
        _table(["Program", "Construct", "Where", "Why it matters"], rows)
        if rows
        else ["None."]
    )

    lines += ["", "## Data", ""]
    lines.append(
        "Each data file a job loads or reads, checked against the copybook the "
        "programs read it with (found through the JCL: program DD, IDCAMS REPRO, "
        "SORT, copies). Fields inside REDEFINES views are not checked."
    )
    lines.append("")
    rows = []
    for d in a.data:
        rows.append(
            [
                d.file,
                d.layout or "-",
                str(d.records),
                d.encoding or "-",
                d.signs or "-",
                "; ".join(d.invalid) or "none",
                "; ".join(d.notes) or "",
            ]
        )
    lines += _table(
        [
            "File",
            "Layout",
            "Records",
            "Code",
            "Signed values",
            "Invalid numeric",
            "Notes",
        ],
        rows,
    )
    if any(_ibm_signs(d) for d in a.data):
        lines += [
            "",
            "Signed DISPLAY values carry IBM zone signs (C/D). Converted to ASCII "
            "with cp037 they become `{`/`A`-`I` and `}`/`J`-`R`; plain "
            "`cobc -std=ibm` reads that convention wrongly without an error "
            "(`0000003250{` as -325.11). Ports must read it with "
            "`SignStyle::Ebcdic`; a GnuCOBOL rehost needs `-fsign=EBCDIC`.",
        ]
    if a.unlinked_data:
        lines += [
            "",
            "Data files no job reads or loads (not checked; supply their layouts to "
            f"check them): {', '.join(a.unlinked_data)}.",
        ]

    lines += ["", "## Pilot candidates", ""]
    lines.append(
        "Batch programs on the scaffold route, ranked by: fewest gaps no task "
        "covers yet; then most multiplications and divisions (COMPUTE with `*` or "
        "`/`, MULTIPLY, DIVIDE: where intermediate precision makes a naive port "
        "drift, see R1); then most other arithmetic; then fewest lines."
    )
    lines.append("")
    lines += [f"1. {p}" for p in a.pilot] or ["None."]

    checks = [(r.name, c) for r in progs for c in r.checks]
    lines += ["", "## Analysis checks", ""]
    lines.append(
        "The scanner's paragraphs and references are compared with cobc's label "
        "cross-reference for every program cobc compiles."
    )
    lines.append("")
    if checks:
        lines += [f"- {n}: {c}" for n, c in checks]
    else:
        compiled = sum(1 for r in progs if r.compiled)
        lines.append(
            f"No disagreements in the {compiled} programs cobc compiles "
            "(paragraph names, which are referenced, and NEXT SENTENCE jumps)."
        )
    return "\n".join(lines) + "\n"


def to_json(a: Assessment) -> str:
    def default(obj: object) -> object:
        if isinstance(obj, Path):
            return str(obj)
        raise TypeError(type(obj))

    data = asdict(a)
    for r, raw in zip(a.programs, data["programs"], strict=True):
        for g, rg in zip(r.gaps, raw["gaps"], strict=True):
            rg.update(blocking=g.blocking, owner=g.owner, covered_by=g.covered_by)
    return json.dumps(data, indent=1, default=default)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    from .scaffold import ESTATES  # which needs this module

    parser.add_argument("preset", nargs="?", choices=list(ESTATES))
    parser.add_argument("--root", type=Path)
    parser.add_argument("--name")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--json", type=Path)
    args = parser.parse_args(argv)
    if args.preset:
        known = ESTATES[args.preset]
        args.root = args.root or known.root
        args.name = args.name or known.title
        args.out = args.out or ROOT / "docs" / "assess" / f"{args.preset}.md"
    if args.root is None:
        parser.error("give a preset or --root")
    a = assess(args.root, args.name or args.root.name)
    text = report(a)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {args.out}")
    else:
        sys.stdout.write(text)
    if args.json:
        args.json.write_text(to_json(a), encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
