"""R6: one batch program as the scaffold and the oracle need it.

Built from the estate scanner's expanded tokens (COPY and REPLACING
applied, every token keeping its file and line), so a program's own data
descriptions and its copybooks are laid out by the same parser, and every
item still points at the line it came from:

- every FILE SECTION, WORKING-STORAGE and LINKAGE ``01``/``77`` record,
  laid out byte for byte (edited pictures as text of their print width), or
  the reason it cannot be;
- every file: its DD name, organization, access, open modes, FD record
  length, FILE STATUS item, keys at their offsets in the FD record and the
  WORKING-STORAGE records its data is read into or written from;
- every paragraph with its source lines;
- what the program needs from outside: the JCL PARM (and the step that
  passes it), CALLed programs, the subsystems it talks to.

``blockers`` lists what stops the generic oracle from running the program
under cobc; a scaffold is still generated, with the blockers in its brief.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from functools import partial
from pathlib import Path

from . import assess, estate
from .copybook import Layout, Unsupported, parse_entries
from .estate import Program, Token

# Programs the oracle provides a stub for (see ``oracle``).
STUBBED_CALLS = {"CEE3ABD"}

# Subsystems a batch run under cobc does not have.
_SUBSYSTEMS = {
    "CICS": "EXEC CICS: an online program, needs a CICS runtime",
    "SQL": "EXEC SQL: needs DB2",
    "DLI": "IMS DL/I calls: needs IMS",
    "MQ": "MQ calls: needs IBM MQ",
}

_HAZARDS = {
    "ALTER": "paragraph targets change at run time",
    "GO TO DEPENDING": "computed jump",
    "SORT statement": "needs a sort with COBOL collation and its procedures",
    "MERGE statement": "needs a merge with COBOL collation",
    "edited pictures": (
        "a MOVE into it edits the number; the record setter only stores text"
    ),
}


@dataclass
class Record:
    """A FILE SECTION, WORKING-STORAGE or LINKAGE ``01`` (or ``77``) item."""

    name: str
    section: str  # FILE, WORKING-STORAGE or LINKAGE
    fd: str | None  # the FD it belongs to, in the FILE SECTION
    file: str  # where the 01 is
    line: int
    layout: Layout | None
    unsupported: str | None = None  # why there is no layout
    files: tuple[str, ...] = ()  # every source file its entries come from


@dataclass(frozen=True)
class Key:
    name: str
    offset: int
    length: int
    picture: str  # as a loader declares it: X(n), 9(n) or the numeric PIC


@dataclass
class FileSpec:
    select: str
    dd: str
    organization: str  # sequential, indexed, relative, line sequential
    access: str  # sequential, random, dynamic
    opens: set[str]
    record: str | None  # the first FD record
    record_len: int | None
    status: str | None
    key: Key | None
    alternates: list[Key]
    file: str
    line: int
    views: list[str] = field(default_factory=list)  # READ INTO / WRITE FROM


@dataclass
class ParagraphSpec:
    name: str  # "(start)" for the statements before the first paragraph
    file: str
    start: int
    end: int
    text: list[str]  # the source lines start..end


@dataclass
class ProgramSpec:
    name: str
    path: str  # relative to the estate root
    records: list[Record]
    files: list[FileSpec]
    paragraphs: list[ParagraphSpec]
    using: list[str]  # PROCEDURE DIVISION USING items
    calls: list[str]  # CALLed program names
    procedure_line: int
    callers: list[str] = field(default_factory=list)  # programs that CALL it
    parm: str | None = None  # the PARM a JCL step passes it
    parm_where: str | None = None  # that step's file:line
    include_dirs: list[str] = field(default_factory=list)  # copybook directories
    blockers: list[str] = field(default_factory=list)
    hazards: list[tuple[str, str, str]] = field(
        default_factory=list
    )  # kind, why, where
    literals: list[str] = field(default_factory=list)  # identifier-like ones

    def record(self, name: str) -> Record | None:
        return next((r for r in self.records if r.name == name), None)

    @property
    def takes_parm(self) -> bool:
        """Run by JCL with a PARM: one USING item, a halfword length first."""

        return len(self.using) == 1 and not self.callers

    def file(self, select: str) -> FileSpec | None:
        return next((f for f in self.files if f.select == select), None)


def _records(program: Program) -> tuple[list[Record], list[str]]:
    data = estate._split_divisions(program.tokens).get("DATA", [])
    groups: list[tuple[str, str | None, list[list[Token]]]] = []
    blockers: list[str] = []
    section = ""
    fd: str | None = None
    for sentence in estate._sentences(data):
        head = sentence[0].text
        if len(sentence) == 2 and sentence[1].text == "SECTION":
            section, fd = head, None
            if section not in {"FILE", "WORKING-STORAGE", "LINKAGE"}:
                blockers.append(
                    f"{head} SECTION ({sentence[0].file}:{sentence[0].line})"
                )
            continue
        if head in {"FD", "SD"}:
            fd = sentence[1].text if len(sentence) > 1 else None
            continue
        if not head.isdigit() or section not in {"FILE", "WORKING-STORAGE", "LINKAGE"}:
            continue
        level = int(head)
        if level in (1, 77):
            groups.append((section, fd if section == "FILE" else None, []))
        if groups:
            groups[-1][2].append(sentence)
    records = []
    for section, fd, sentences in groups:
        first = sentences[0][0]
        lines = [(s[0].file, s[0].line) for s in sentences]
        entries = [(i, [t.text for t in s]) for i, s in enumerate(sentences)]
        name = sentences[0][1].text if len(sentences[0]) > 1 else "FILLER"
        files = tuple(dict.fromkeys(f for f, _ in lines))
        try:
            (layout,) = parse_entries(entries, first.file, edited_as_text=True)
        except (Unsupported, ValueError) as error:
            # The parser counts entries; say which source line it meant.
            why = re.sub(r"\S+ line (\d+)", partial(_where, lines), str(error))
            records.append(
                Record(name, section, fd, first.file, first.line, None, why, files)
            )
            continue
        _relocate(layout, lines)
        records.append(
            Record(
                layout.name, section, fd, first.file, first.line, layout, None, files
            )
        )
    return records, blockers


def _where(lines: list[tuple[str, int]], m: re.Match[str]) -> str:
    return "{}:{}".format(*lines[int(m.group(1))])


def _relocate(layout: Layout, lines: list[tuple[str, int]]) -> None:
    """Entry indices back to the source line each entry starts on."""

    stack = [layout.root]
    while stack:
        item = stack.pop()
        item.line = lines[item.line][1]
        stack.extend(item.children)


def _picture(layout: Layout, name: str) -> Key | None:
    for f in layout.fields():
        if f.base != name or f.subscripts:
            continue
        if f.pic is None:
            picture = f"X({f.length})"
        elif f.pic.usage == "display" and not f.pic.signed and not f.pic.scale:
            picture = f"9({f.pic.int_digits})"
        else:
            picture = (
                ("S" if f.pic.signed else "")
                + (f"9({f.pic.int_digits})" if f.pic.int_digits else "")
                + (f"V9({f.pic.scale})" if f.pic.scale else "")
                + {"display": "", "comp-3": " COMP-3", "comp": " COMP"}[f.pic.usage]
            )
        return Key(name, f.offset, f.length, picture)
    return None


def _files(program: Program, records: list[Record]) -> tuple[list[FileSpec], list[str]]:
    specs, blockers = [], []
    for fc in program.files.values():
        layouts = [
            r.layout for r in records if r.fd == fc.name and r.layout is not None
        ]
        record = fc.records[0] if fc.records else None
        length = max((lay.length for lay in layouts), default=None)
        if layouts and len({lay.length for lay in layouts}) > 1:
            blockers.append(
                f"{fc.name}: records of different lengths (variable-length)"
            )
        key, alternates = None, []
        if fc.record_key:
            key = next(
                (k for lay in layouts if (k := _picture(lay, fc.record_key))), None
            )
            if key is None:
                blockers.append(f"{fc.name}: RECORD KEY {fc.record_key} not in its FD")
        for alt in fc.alternate_keys:
            found = next((k for lay in layouts if (k := _picture(lay, alt))), None)
            if found is None:
                blockers.append(f"{fc.name}: ALTERNATE KEY {alt} not in its FD")
            else:
                alternates.append(found)
        if fc.organization not in {"sequential", "indexed"}:
            blockers.append(f"{fc.name}: {fc.organization.upper()} organization")
        if fc.access == "dynamic":
            blockers.append(f"{fc.name}: ACCESS DYNAMIC")
        specs.append(
            FileSpec(
                select=fc.name,
                dd=fc.assign,
                organization=fc.organization,
                access=fc.access,
                opens=set(fc.opens),
                record=record,
                record_len=length,
                status=fc.status,
                key=key,
                alternates=alternates,
                file=fc.file,
                line=fc.line,
                views=sorted(fc.into),
            )
        )
    return specs, blockers


def _paragraphs(program: Program, procedure_line: int) -> list[ParagraphSpec]:
    texts: dict[str, list[str]] = {}

    def lines_of(rel: str) -> list[str]:
        if rel not in texts:
            source = program.source if rel == program.source.rel else None
            texts[rel] = (source.text if source else "").splitlines()
        return texts[rel]

    main = [p for p in program.paragraphs if p.file == program.source.rel]
    out = []
    for i, p in enumerate(main):
        lines = lines_of(p.file)
        end = main[i + 1].line - 1 if i + 1 < len(main) else len(lines)
        while end > p.line and not lines[end - 1][6:72].strip():
            end -= 1
        start = procedure_line + 1 if p.name == "(start)" else p.line
        out.append(ParagraphSpec(p.name, p.file, start, end, lines[start - 1 : end]))
    return out


def spec(
    program: Program,
    callers: list[str] | None = None,
    parm: tuple[str, str] | None = None,
) -> ProgramSpec:
    """``parm``: the PARM a JCL step passes, and where that step is."""

    callers = callers or []
    records, blockers = _records(program)
    blockers = [_SUBSYSTEMS[k] for k in program.kinds if k in _SUBSYSTEMS] + blockers
    files, file_blockers = _files(program, records)
    blockers += file_blockers
    procedure = estate._split_divisions(program.tokens).get("PROCEDURE", [])
    procedure_line = procedure[0].line - 1 if procedure else 0
    for t in program.tokens:
        if t.text == "PROCEDURE" and t.file == program.source.rel:
            procedure_line = t.line
            break
    calls = sorted({c.target for c in program.calls if c.target})
    for call in program.calls:
        if call.target is None:
            blockers.append(f"dynamic CALL ({call.file}:{call.line})")
    for target in calls:
        if target not in STUBBED_CALLS:
            blockers.append(f"CALL {target}: no stub or port")
    using = [u for u in program.using if u != ","]
    if using and callers:
        blockers.append(
            f"a subprogram (USING {', '.join(using)}), called by {', '.join(callers)}:"
            " port it with its caller"
        )
    elif len(using) > 1:
        blockers.append(f"PROCEDURE DIVISION USING {len(using)} items: a subprogram")
    for place in program.features.get("variable-length records", []):
        blockers.append(f"variable-length records ({place})")
    hazards = [
        (h.kind, h.detail, h.where) for h in assess.next_sentence_hazards(program)
    ]
    for feature, why in _HAZARDS.items():
        hazards += [
            (feature, why, place) for place in program.features.get(feature, [])
        ]
    for r in records:
        if r.layout is None:
            blockers.append(f"{r.name} ({r.file}:{r.line}): {r.unsupported}")
    return ProgramSpec(
        name=program.name,
        path=program.source.rel,
        records=records,
        files=files,
        paragraphs=_paragraphs(program, procedure_line),
        using=using,
        calls=calls,
        procedure_line=procedure_line,
        callers=callers,
        parm=parm[0] if parm else None,
        parm_where=parm[1] if parm else None,
        include_dirs=sorted(
            {
                str(Path(c.resolved).parent.as_posix())
                for c in program.copies
                if c.resolved
            }
        ),
        blockers=blockers,
        hazards=hazards,
        literals=sorted(
            lit for lit in program.literals if re.fullmatch(r"[A-Z0-9][A-Z0-9-]*", lit)
        ),
    )


def callers_of(scanned: estate.Estate, name: str) -> list[str]:
    return sorted(
        {p.name for p in scanned.programs for c in p.calls if c.target == name}
    )


def parm_of(scanned: estate.Estate, name: str) -> tuple[str, str] | None:
    """The PARM the first JCL step that runs ``name`` passes it."""

    for job in scanned.jobs:
        for step in job.steps:
            if step.pgm == name and step.parm is not None:
                return step.parm, f"{step.file}:{step.line}"
    return None


def of(scanned: estate.Estate, name: str) -> ProgramSpec:
    found = scanned.program(name)
    if found is None:
        raise KeyError(f"no program {name} under {scanned.root}")
    return spec(found, callers_of(scanned, name), parm_of(scanned, name))


def load(root: Path, name: str) -> ProgramSpec:
    return of(estate.load(root), name)
