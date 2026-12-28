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
  passes it), what it ACCEPTs from SYSIN, CALLed programs, the subsystems
  it talks to.

``blockers`` lists what stops the generic oracle from running the program
under cobc; a scaffold is still generated, with the blockers in its brief.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field, replace
from functools import partial
from pathlib import Path

from . import assess, estate, ims, mq, sql
from .copybook import Field, Layout, Unsupported, parse_entries
from .estate import Program, Token

# Programs the oracle provides a stub for (see ``oracle``).
STUBBED_CALLS = {"CEE3ABD", "CEEGMT", "CEEDATM"}

# What the CICS model provides: Language Environment services
# (``cobol_cics::le``), Db2's message routine and MQ's calls.
SERVICES = {"CEEDAYS", "CEELOCT", "DSNTIAC", *mq.CALLS}

# COBOL models of the estate's assembler routines, one per file: the
# oracle links them in, and each logs its calls (``oracle.CALL_LOG``).
ROUTINES = Path(__file__).resolve().parents[2] / "routines"


def modelled_calls() -> set[str]:
    return {p.stem for p in ROUTINES.glob("*.cbl")}


# Subsystems a batch run under cobc does not have.
_SUBSYSTEMS = {
    "CICS": "EXEC CICS: an online program, needs a CICS runtime",
    "DLI": "IMS DL/I calls: needs IMS",
    "MQ": "MQ calls: needs IBM MQ",
}

_HAZARDS = {
    "ALTER": "paragraph targets change at run time",
    "GO TO DEPENDING": "computed jump",
    "SORT statement": "needs a sort with COBOL collation and its procedures",
    "MERGE statement": "needs a merge with COBOL collation",
    "edited pictures": (
        "a MOVE of a number into it edits: `move_x` from a DISPLAY item, "
        "`edit_x` from any; `set_x` is an alphanumeric MOVE"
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
    # RECORD IS VARYING IN SIZE FROM min TO max DEPENDING ON item
    varying: tuple[int, int, str] | None = None
    # A Db2 table (organization "table") or an IMS segment type
    # ("segment"): its rows' layout.
    layout: Layout | None = None
    # How far into its record the views' own first byte is.
    shift: int = 0


@dataclass
class ParagraphSpec:
    name: str  # "(start)" for the statements before the first paragraph
    file: str
    start: int
    end: int
    text: list[str]  # the source lines start..end


@dataclass(frozen=True)
class KeyPart:
    """Bytes of a keyed file's record that a MOVE fills before a READ.

    The value is a literal, or the bytes of a field of another file's
    record (the program reads that file into the record the field is in).
    """

    offset: int  # in the keyed file's record
    target: Field
    literal: str | None = None
    source_dd: str | None = None
    source_offset: int | None = None  # in the source file's record


@dataclass
class KeyJoin:
    """The key a READ (or START) looks up, as the MOVEs before it build it."""

    dd: str
    where: str  # the READ's file:line
    parts: tuple[KeyPart, ...]


@dataclass(frozen=True)
class Operand:
    """Bytes of an input file's record that a condition compares."""

    dd: str
    offset: int  # in the file's record
    length: int
    field: Field  # the item named (``whole`` False: reference-modified)
    whole: bool = True


@dataclass
class Comparison:
    """A relational condition on data an input file supplies: a field
    against a field of the same or another file, or against a literal."""

    where: str  # the statement's file:line
    op: str  # as written, e.g. ">=" or "NOT ="
    field: Operand
    other: Operand | None = None
    literal: str | None = None  # "0", "Y", " " (SPACES), ...


@dataclass
class ProgramSpec:
    name: str
    path: str  # relative to the estate root
    records: list[Record]
    files: list[FileSpec]
    paragraphs: list[ParagraphSpec]
    using: list[str]  # PROCEDURE DIVISION USING items
    calls: list[str]  # CALLed program names (stubbed or modelled)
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
    # Every statement's file and line: what a coverage trace can reach.
    statements: list[tuple[str, int]] = field(default_factory=list)
    dead: list[str] = field(default_factory=list)  # paragraphs nothing reaches
    joins: list[KeyJoin] = field(default_factory=list)
    comparisons: list[Comparison] = field(default_factory=list)
    modelled: list[str] = field(default_factory=list)  # calls with a model
    sysin: list[str] = field(default_factory=list)  # items ACCEPTed from SYSIN
    # The literals the program compares each of them with.
    sysin_literals: dict[str, list[str]] = field(default_factory=dict)
    # What a JCL step gives it there, for an item of several fields.
    sysin_cards: list[str] = field(default_factory=list)
    # A CICS program, or a subprogram only CICS programs CALL: it runs on
    # the CICS model (``cics``), in sessions.
    online: bool = False
    # The estate's subprograms it CALLs, each a port of its own.
    linked: list[str] = field(default_factory=list)
    # Those it LINKs to, and those they do: they run in its sessions.
    links: list[str] = field(default_factory=list)
    # Its EXEC SQL, translated, and its Db2 tables as files are described.
    sql: sql.Prepared | None = None
    # Its region, PCBs and database, its EXEC DLI translated.
    ims: ims.Prepared | None = None
    tables: list[FileSpec] = field(default_factory=list)
    # An online program that only a LINK runs, the estate's or one from
    # outside it: what it leaves in DFHCOMMAREA is what that gets.
    given_back: bool = False

    @property
    def subprogram(self) -> bool:
        """An online subprogram: CALLed, not started by a transaction."""

        return self.online and bool(self.using)

    @property
    def linkage(self) -> list[Record]:
        """The records of PROCEDURE DIVISION USING, in its order."""

        return [r for name in self.using if (r := self.record(name))]

    @property
    def reachable(self) -> list[ParagraphSpec]:
        return [p for p in self.paragraphs if p.name not in self.dead]

    def paragraph_at(self, file: str, line: int) -> ParagraphSpec | None:
        for p in self.paragraphs:
            if p.file == file and p.start <= line <= p.end:
                return p
        return None

    def record(self, name: str) -> Record | None:
        return next((r for r in self.records if r.name == name), None)

    @property
    def takes_parm(self) -> bool:
        """Run by JCL with a PARM: one USING item, a halfword length first."""

        return len(self.using) == 1 and not self.callers and not self.ims

    @property
    def translated(self) -> sql.Prepared | ims.Prepared | None:
        """Its source as cobc gets it, if that is not the estate's own."""

        return self.sql or self.ims

    def file(self, select: str) -> FileSpec | None:
        return next((f for f in self.files if f.select == select), None)


def _without_exec(tokens: list[Token]) -> list[Token]:
    """An EXEC SQL needs no period: without one it would hide the 01 after it."""

    out, inside = [], False
    for t in tokens:
        inside = inside or t.text == "EXEC"
        if not inside:
            out.append(t)
        inside = inside and t.text != "END-EXEC"
    return out


def _records(program: Program) -> tuple[list[Record], list[str], str]:
    """Its records, what blocks it, and where its LOCAL-STORAGE is."""

    data = _without_exec(estate._split_divisions(program.tokens).get("DATA", []))
    groups: list[tuple[str, str | None, list[list[Token]]]] = []
    blockers: list[str] = []
    section = ""
    fd: str | None = None
    local = ""
    for sentence in estate._sentences(data):
        head = sentence[0].text
        if len(sentence) == 2 and sentence[1].text == "SECTION":
            section, fd = head, None
            if section == "LOCAL-STORAGE":
                # Set up at each run of the program, as WORKING-STORAGE is at
                # the first: the same in a program that nothing CALLs.
                section = "WORKING-STORAGE"
                local = f"LOCAL-STORAGE SECTION ({sentence[0].file}:{sentence[0].line})"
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
            (layout,) = parse_entries(
                entries,
                first.file,
                edited_as_text=True,
                depending=section in {"WORKING-STORAGE", "LINKAGE"},
            )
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
    return records, blockers, local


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
        varying = None
        if fc.varying is not None:
            # Supported: a sequential file only written, its length from a
            # DEPENDING ON item (cobc's 4-byte record headers).
            low, high, item = fc.varying
            where = f"{fc.file}:{fc.line}"
            if item is None:
                blockers.append(
                    f"{fc.name}: variable-length records without DEPENDING ON ({where})"
                )
            elif fc.organization != "sequential" or fc.opens - {"OUTPUT", "EXTEND"}:
                blockers.append(f"{fc.name}: variable-length records read ({where})")
            else:
                varying = (low, high, item)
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
                varying=varying,
            )
        )
    return specs, blockers


def _root(program: Program) -> Path:
    """The estate's root, which ``rel`` paths start from."""

    return program.source.path.parents[len(Path(program.source.rel).parts) - 1]


def _paragraphs(program: Program, procedure_line: int) -> list[ParagraphSpec]:
    """The program's paragraphs in order, those its copybooks bring with
    them. A paragraph ends before the next one of the same file."""

    texts = {program.source.rel: program.source.text.splitlines()}

    def lines_of(rel: str) -> list[str]:
        if rel not in texts:
            path = _root(program) / rel
            texts[rel] = path.read_text(encoding="latin-1").splitlines()
        return texts[rel]

    out = []
    for i, p in enumerate(program.paragraphs):
        lines = lines_of(p.file)
        after = (q.line - 1 for q in program.paragraphs[i + 1 :] if q.file == p.file)
        end = next(after, len(lines))
        while end > p.line and not lines[end - 1][6:72].strip():
            end -= 1
        start = procedure_line + 1 if p.name == "(start)" else p.line
        out.append(ParagraphSpec(p.name, p.file, start, end, lines[start - 1 : end]))
    return out


def _statements(procedure: list[Token]) -> list[tuple[str, int]]:
    """The lines statements start on (cobc's trace reports each one). An
    EXEC is one, whatever its lines start with (SET, DELETE, CANCEL)."""

    out = set()
    inside = False
    for t in procedure:
        if t.literal:
            continue
        if t.text in _VERBS and not inside:
            out.add((t.file, t.line))
        if t.text == "EXEC":
            inside = True
        elif t.text == "END-EXEC":
            inside = False
    return sorted(out)


def _tabs(program: Program) -> list[str]:
    """Fixed-form lines a tab pushes past column 72: cobc expands a tab to
    the next multiple of 8 columns, so such a line loses its end and cobc
    rejects the program. The first such line of each file."""

    root = _root(program)
    rels = [program.source.rel] + [c.resolved for c in program.copies if c.resolved]
    found = []
    for rel in dict.fromkeys(rels):
        if not (root / rel).is_file():
            continue  # a copybook of the model, no file of the estate
        text = (root / rel).read_text(encoding="latin-1")
        for n, line in enumerate(text.splitlines(), 1):
            if "\t" in line and len(line.expandtabs(8).rstrip()) > 72:
                found.append(
                    f"{rel}:{n}: a tab takes the code past column 72"
                    " (cobc expands tabs to 8 columns and rejects the program)"
                )
                break
    return found


def _control_blocks(procedure: list[Token]) -> list[str]:
    """``SET ADDRESS OF item TO pointer`` from a pointer nothing sets: it
    holds address 0, where z/OS keeps its PSA, so the program walks z/OS
    control blocks (PSA, TCB, TIOT) that no other system has."""

    texts = [t.text for t in procedure]
    set_targets = {texts[i + 1] for i, t in enumerate(texts[:-1]) if t == "SET"}
    for i, t in enumerate(procedure[:-5]):
        if texts[i : i + 3] == ["SET", "ADDRESS", "OF"] and texts[i + 4] == "TO":
            source = texts[i + 5]
            if source not in set_targets:
                return [
                    f"reads z/OS control blocks: SET ADDRESS OF {texts[i + 3]} TO"
                    f" {source} ({t.file}:{t.line}), and nothing sets {source}:"
                    " address 0, the PSA on z/OS, no storage under GnuCOBOL"
                ]
    return []


def _sysin(procedure: list[Token]) -> list[str]:
    """Items ACCEPTed from SYSIN (``ACCEPT x`` or ``ACCEPT x FROM SYSIN``):
    libcob reads them from standard input, a line each."""

    items = []
    for i, t in enumerate(procedure[:-1]):
        if t.text != "ACCEPT" or t.literal:
            continue
        rest = procedure[i + 2 : i + 4]
        source = rest[1].text if len(rest) == 2 and rest[0].text == "FROM" else None
        if source in (None, "SYSIN"):
            items.append(procedure[i + 1].text)
    return items


def _moved_to(procedure: list[Token], name: str) -> list[str]:
    """The first item each ``MOVE name [OF record] [(subscript)] TO item``
    moves to, and the one the first word of an ``UNSTRING name DELIMITED BY
    SPACE INTO item`` goes to: what that is compared with, ``name`` may
    begin with."""

    out = []
    for i, t in enumerate(procedure[:-6]):
        words = [w.text for w in procedure[i : i + 7]]
        if words[:3] == ["UNSTRING", name, "DELIMITED"] and not t.literal:
            words.remove("BY") if "BY" in words else None
            if words[3] in {"SPACE", "SPACES"} and words[4] == "INTO":
                out.append(words[5])
        if t.text != "MOVE" or t.literal or procedure[i + 1].text != name:
            continue
        j = i + 2
        if procedure[j].text in {"OF", "IN"}:
            j += 2
        if procedure[j].text == "(":
            while j + 1 < len(procedure) and procedure[j].text != ")":
                j += 1
            j += 1
        if j + 1 < len(procedure) and procedure[j].text == "TO":
            out.append(procedure[j + 1].text)
    return sorted(set(out) - {name})


def compared_literals(
    procedure: list[Token], records: list[Record], items: list[str], moves: int = 0
) -> dict[str, list[str]]:
    """What the program compares each item with: the literals after its
    name in a condition (``IF X = 'C' OR 'D'``, ``X(1:3) = 'ISA'``), the
    WHENs of an EVALUATE of it, and its 88 levels. A value is followed through
    ``moves`` MOVEs to other items, and not through a computation."""

    if moves:
        targets = {name: _moved_to(procedure, name) for name in items}
        further = sorted({t for found in targets.values() for t in found})
        there = compared_literals(procedure, records, further, moves - 1)
        here = compared_literals(procedure, records, items)
        return {
            name: list(
                dict.fromkeys(here[name] + [v for t in targets[name] for v in there[t]])
            )
            for name in items
        }

    skip = {"IS", "NOT", "=", "<", ">", "<=", ">=", "EQUAL", "EQUALS", "TO", "OR"}
    skip |= {"GREATER", "LESS", "THAN", "SPACES", "SPACE", "LOW-VALUES"}
    out: dict[str, list[str]] = {name: [] for name in items}

    def literal(t: Token) -> str | None:
        if t.literal:
            return t.value
        return t.text if re.fullmatch(r"[+-]?\d+(\.\d+)?", t.text) else None

    def add(name: str, value: str | None) -> None:
        if value and value not in out[name]:
            out[name].append(value)

    for i, t in enumerate(procedure):
        if t.literal or t.text not in out:
            continue
        before = procedure[i - 1].text if i else ""
        if before == "EVALUATE":
            for j in range(i + 1, len(procedure) - 1):
                word = procedure[j]
                if word.text == "END-EVALUATE" and not word.literal:
                    break
                if word.text == "WHEN" and not word.literal:
                    add(t.text, literal(procedure[j + 1]))
        elif before in _CONDITION_STARTS:
            rest = i + 1
            if procedure[rest].text in {"OF", "IN"}:
                rest += 2
            if procedure[rest].text == "(":  # a subscript, or its first bytes
                end = rest
                while procedure[end].text != ")":
                    end += 1
                inside = "".join(w.text for w in procedure[rest + 1 : end])
                if ":" in inside and not inside.startswith("1:"):
                    continue
                rest = end + 1
            for word in procedure[rest:]:
                value = literal(word)
                if value is None and (word.literal or word.text not in skip):
                    break
                add(t.text, value)
    for name, found in _conditions(records):
        if name in out:
            for v in found:
                add(name, v)
    return out


def _conditions(records: list[Record]) -> list[tuple[str, list[str]]]:
    """Every item with condition names, and the literals they are."""

    out = []
    stack = [r.layout.root for r in records if r.layout]
    while stack:
        item = stack.pop()
        stack.extend(item.children)
        found = []
        for v in (v for values in item.conditions.values() for v in values):
            quoted = v[:1] in "'\"" and v[-1:] == v[:1] and len(v) >= 2
            if quoted or v.isdigit():
                found.append(v[1:-1] if quoted else v)
        if found:
            out.append((item.name, found))
    return out


def condition_values(records: list[Record]) -> dict[int, list[str]]:
    """The literals of every condition name (tables of codes, flags), by
    length."""

    out: dict[int, dict[str, None]] = {}
    for _, found in _conditions(records):
        for v in found:
            out.setdefault(len(v), {})[v] = None
    return {n: sorted(values) for n, values in sorted(out.items())}


Part = tuple[str, int]  # an item, and how many of its bytes


def joined(
    procedure: list[Token], records: list[Record], items: dict[str, int]
) -> list[tuple[list[Part], list[str]]]:
    """The items (names and lengths) the program checks together: strung end
    to end, each whole or its first bytes (``STRING A B(1:2) DELIMITED BY
    SIZE INTO C``), into an item with condition names. With them, the
    literals those are. A value is followed through one MOVE."""

    source = {to: name for name in items for to in _moved_to(procedure, name)}
    source |= {name: name for name in items}
    tables = dict(_conditions(records))
    texts = [t.text for t in procedure]
    out = []
    for i, t in enumerate(procedure):
        if t.text != "STRING" or t.literal or "INTO" not in texts[i:]:
            continue
        into = texts.index("INTO", i)
        words = " ".join(texts[i + 1 : into])
        m = re.fullmatch(r"(.*?) DELIMITED (?:BY )?SIZE", words)
        if m is None or texts[into + 1] not in tables:
            continue
        found = re.findall(r"([^\s()]+)(?: \( 1 : (\d+) \))?", m[1])
        if len(found) < 2 or not all(name in source for name, _ in found):
            continue
        parts = [
            (source[name], int(length or items[source[name]])) for name, length in found
        ]
        total = sum(length for _, length in parts)
        values = [v for v in tables[texts[into + 1]] if len(v) == total]
        if values:
            out.append((parts, values))
    return out


def forms(procedure: list[Token], items: dict[str, int]) -> dict[str, list[str]]:
    """The form the program tests each item (a name and its length) for,
    byte by byte: the bytes it accepts there, "" where it tests none. Read
    from class tests and comparisons of the item, whole or by reference
    modification: ``IF X(5:1) NOT = '-'``, ``WHEN X (2:8) NOT NUMERIC``,
    ``X(1:1) NOT EQUAL '-' AND '+'``. An item no such test names is left
    out."""

    texts = [t.text for t in procedure]
    out: dict[str, list[str]] = {}
    for i, t in enumerate(procedure[:-1]):
        if t.literal or t.text not in items or texts[i - 1] not in _CONDITION_STARTS:
            continue
        rest = i + 1
        if texts[rest] in {"OF", "IN"}:
            rest += 2
        start, length = 1, items[t.text]
        if texts[rest] == "(":
            end = texts.index(")", rest)
            span = "".join(texts[rest + 1 : end])
            if not re.fullmatch(r"\d+:\d+", span):
                continue
            start, length = map(int, span.split(":"))
            rest = end + 1
        rest += texts[rest] == "IS"
        if texts[rest] != "NOT":
            continue
        rest += 1
        accepts = [""] * length
        if texts[rest] == "NUMERIC":
            accepts = ["0123456789"] * length
        elif texts[rest] in {"=", "EQUAL"}:
            rest += 1 + (texts[rest + 1] == "TO")
            while procedure[rest].literal:
                value = procedure[rest].value.ljust(length)[:length]
                accepts = [a + v for a, v in zip(accepts, value, strict=True)]
                if texts[rest + 1] != "AND":
                    break
                rest += 2
        if not any(accepts) or start - 1 + length > items[t.text]:
            continue
        form = out.setdefault(t.text, [""] * items[t.text])
        for at, accepted in enumerate(accepts, start - 1):
            form[at] = form[at] or accepted
    return out


_VERBS = estate._VERBS
_NAME = re.compile(r"[A-Z0-9][A-Z0-9-]*")
_NOT_NAMES = _VERBS | {"TO", "OF", "IN", "ELSE", "WHEN", "THEN", "NOT", "AT", "END"}
_Holder = tuple[str, "FileSpec | None", Field]  # record, the file it holds, field


def _holders(records: list[Record], files: list[FileSpec]) -> dict[str, list[_Holder]]:
    """Every field by name, with the file whose records its record holds:
    the FD's own records, and the records it is read into or written from
    (no longer than the FD's record: a READ INTO a shorter one moves the
    record's first bytes to the same offsets)."""

    holds: dict[str, FileSpec] = {}
    for f in files:
        for r in records:
            if r.layout is None:
                continue
            if (r.section == "FILE" and r.fd == f.select) or (
                r.name in f.views and r.layout.length <= (f.record_len or 0) - f.shift
            ):
                holds.setdefault(r.name, f)
    out: dict[str, list[_Holder]] = {}
    for r in records:
        if r.layout is None:
            continue
        f = holds.get(r.name)
        shift = f.shift if f else 0
        for x in r.layout.fields():
            if not x.subscripts:
                x = replace(x, offset=x.offset + shift) if shift else x
                out.setdefault(x.base, []).append((r.name, f, x))
    return out


def _same_bytes(a: Field, b: Field) -> bool:
    """Whether MOVE a TO b copies a's bytes unchanged."""

    if a.length != b.length:
        return False
    if a.pic is None or b.pic is None:
        other = a.pic or b.pic
        return other is None or (
            other.usage == "display" and not other.signed and not other.scale
        )
    pa, pb = a.pic, b.pic
    return (pa.int_digits, pa.scale, pa.signed, pa.usage) == (
        pb.int_digits,
        pb.scale,
        pb.signed,
        pb.usage,
    )


def _joins(
    procedure: list[Token], records: list[Record], files: list[FileSpec]
) -> list[KeyJoin]:
    """For each keyed READ or START: the key the MOVEs before it build.

    A MOVE into a key field of a keyed file's FD record is remembered (the
    last one per field, in source order) until that file is read; a MOVE
    whose value cannot be followed (computed, converted, from storage no
    file fills) forgets the field. Source order stands in for run order,
    which is what an IF/ELSE fallback READ needs: the fields the fallback
    does not set keep the values moved before the first READ. A value
    moved through other storage first is followed back to its file."""

    holders = _holders(records, files)
    contains = {
        r.name: {x.base for x in r.layout.fields()} for r in records if r.layout
    }
    keyed = {f.select: f for f in files if f.key is not None}
    fd_records = {r.name for r in records if r.section == "FILE"}

    def lookup(name: str, qualifier: str | None) -> _Holder | None:
        found = [
            h
            for h in holders.get(name, [])
            if qualifier is None or h[0] == qualifier or qualifier in contains[h[0]]
        ]
        places = {(h[1].dd if h[1] else None, h[2].offset) for h in found}
        return found[0] if len(places) == 1 else None

    def ref(j: int) -> tuple[str, str | None, int] | None:
        if j >= len(procedure):
            return None
        t = procedure[j]
        if t.literal or t.text in _NOT_NAMES or not _NAME.fullmatch(t.text):
            return None
        k, qualifier = j + 1, None
        if k + 1 < len(procedure) and procedure[k].text in {"OF", "IN"}:
            qualifier, k = procedure[k + 1].text, k + 2
        if k < len(procedure) and procedure[k].text == "(":
            return None  # subscripted or reference-modified
        return t.text, qualifier, k

    def in_key(f: FileSpec, x: Field) -> bool:
        return any(
            k.offset <= x.offset and x.offset + x.length <= k.offset + k.length
            for k in [f.key, *f.alternates]
            if k is not None
        )

    pending: dict[str, dict[int, KeyPart]] = {}
    moved: dict[str, _Holder] = {}  # a field to where its value came from
    out: list[KeyJoin] = []
    i = 0
    while i < len(procedure):
        t = procedure[i]
        if t.literal or t.text not in {"MOVE", "READ", "START"}:
            i += 1
            continue
        if t.text in {"READ", "START"}:
            target = procedure[i + 1].text if i + 1 < len(procedure) else ""
            f = keyed.get(target)
            if f is not None and pending.get(f.select):
                parts = sorted(pending[f.select].values(), key=lambda p: p.offset)
                out.append(KeyJoin(f.dd, f"{t.file}:{t.line}", tuple(parts)))
            i += 1
            continue
        # MOVE source TO target ...
        literal: str | None = None
        source: _Holder | None = None
        j = i + 1
        if j < len(procedure) and procedure[j].literal:
            literal, j = procedure[j].value, j + 1
        elif j < len(procedure) and re.fullmatch(r"\d+", procedure[j].text):
            literal, j = procedure[j].text, j + 1
        elif (r := ref(j)) is not None:
            source, j = moved.get(r[0]) or lookup(r[0], r[1]), r[2]
        else:
            i += 1
            continue
        if j >= len(procedure) or procedure[j].text != "TO":
            i += 1
            continue
        j += 1
        while (r := ref(j)) is not None:
            j = r[2]
            if source is not None and source[1] is not None:
                moved[r[0]] = source
            else:
                moved.pop(r[0], None)
            for record, f, x in holders.get(r[0], []):
                if record not in fd_records or f is None:
                    continue
                if f.select not in keyed or not in_key(f, x):
                    continue
                if x.offset >= (f.record_len or 0):
                    continue
                parts = pending.setdefault(f.select, {})
                if literal is not None:
                    parts[x.offset] = KeyPart(x.offset, x, literal=literal)
                elif (
                    source is not None
                    and source[1] is not None
                    and source[1].select != f.select
                    and _same_bytes(source[2], x)
                ):
                    parts[x.offset] = KeyPart(
                        x.offset,
                        x,
                        source_dd=source[1].dd,
                        source_offset=source[2].offset,
                    )
                else:
                    parts.pop(x.offset, None)
        i = j
    return out


_RELATIONS = {">", "<", "=", "GREATER", "LESS", "EQUAL"}
_FIGURATIVE = {"ZERO": "0", "ZEROS": "0", "ZEROES": "0", "SPACE": " ", "SPACES": " "}
_CONDITION_STARTS = {"IF", "UNTIL", "WHEN", "AND", "OR", "NOT", "("}


def _comparisons(
    procedure: list[Token], records: list[Record], files: list[FileSpec]
) -> list[Comparison]:
    """Every relational condition (in IF, UNTIL, WHEN), and every WHEN of an
    EVALUATE of an item, comparing bytes an
    input file supplies (a field of its FD record or of a record it is
    read into) with another such field or a literal. Conditions on
    computed values or on storage no file fills are not listed."""

    holders = _holders(records, files)
    statements = _statements(procedure)
    n = len(procedure)

    def text(i: int) -> str:
        return procedure[i].text if 0 <= i < n and not procedure[i].literal else ""

    def operand(name: str, qualifier: str | None, mod) -> Operand | None:
        found = [
            h
            for h in holders.get(name, [])
            if h[1] is not None and (qualifier is None or h[0] == qualifier)
        ]
        places = {(h[1].dd, h[2].offset) for h in found}  # type: ignore[union-attr]
        if len(places) != 1:
            return None
        _, f, x = found[0]
        assert f is not None
        offset, length = x.offset, x.length
        if mod is not None:
            start, size = mod
            offset += start - 1
            length = size if size is not None else x.length - start + 1
            if start < 1 or length < 1 or start - 1 + length > x.length:
                return None
        if offset + length > (f.record_len or 0):
            return None
        return Operand(f.dd, offset, length, x, whole=mod is None)

    def refmod(i: int) -> tuple[tuple[int, int | None] | None, int] | None:
        """``( a : b )`` at i: the start and length, and the index after."""

        if text(i) != "(":
            return None, i
        if not (re.fullmatch(r"\d+", text(i + 1)) and text(i + 2) == ":"):
            return None
        if re.fullmatch(r"\d+", text(i + 3)) and text(i + 4) == ")":
            return (int(text(i + 1)), int(text(i + 3))), i + 5
        if text(i + 3) == ")":
            return (int(text(i + 1)), None), i + 4
        return None

    def forward(i: int):
        """The operand starting at i: (operand or None, literal or None, end)."""

        if i >= n:
            return None
        t = procedure[i]
        if t.literal:
            return None, t.value, i + 1
        if re.fullmatch(r"[+-]?\d+(\.\d+)?", t.text):
            return None, t.text, i + 1
        if t.text in _FIGURATIVE:
            return None, _FIGURATIVE[t.text], i + 1
        if t.text in _NOT_NAMES or not _NAME.fullmatch(t.text):
            return None
        k, qualifier = i + 1, None
        if text(k) in {"OF", "IN"}:
            qualifier, k = text(k + 1), k + 2
        got = refmod(k)
        if got is None:
            return None
        mod, k = got
        return operand(t.text, qualifier, mod), None, k

    def backward(i: int):
        """The operand ending at i: (operand or None, its first index)."""

        mod = None
        if text(i) == ")":
            k = i
            while k > 0 and text(k) != "(":
                k -= 1
            got = refmod(k)
            if got is None or got[0] is None or got[1] != i + 1:
                return None
            mod, i = got[0], k - 1
        t = procedure[i] if 0 <= i < n else None
        if t is None or t.literal or not _NAME.fullmatch(t.text):
            return None
        if t.text in _NOT_NAMES:
            return None
        name, qualifier, first = t.text, None, i
        if text(i - 1) in {"OF", "IN"} and _NAME.fullmatch(text(i - 2)):
            name, qualifier, first = text(i - 2), t.text, i - 2
        return operand(name, qualifier, mod), first

    out: list[Comparison] = []
    i = 0
    while i < n:
        if text(i) not in _RELATIONS:
            i += 1
            continue
        start, end = i, i + 1  # the relational operator's tokens
        if text(i) in {">", "<"} and text(i + 1) == "=":
            end = i + 2
        elif text(i) in {"GREATER", "LESS"}:
            end += text(end) == "THAN"
            if text(end) == "OR" and text(end + 1) == "EQUAL":
                end += 2
                end += text(end) == "TO"
        elif text(i) == "EQUAL":
            end += text(end) == "TO"
        if text(start - 1) == "NOT":
            start -= 1
        left_end = start - 1 - (text(start - 1) == "IS")
        left = backward(left_end)
        right = forward(end)
        i = end
        if left is None or right is None:
            continue
        a, first = left
        if text(first - 1) not in _CONDITION_STARTS:
            continue  # not a condition (COMPUTE X = ...)
        b, literal, _ = right
        if a is None or (b is None and literal is None):
            continue
        t = procedure[first]
        at = max(
            (s for s in statements if s[0] == t.file and s[1] <= t.line),
            default=(t.file, t.line),
        )
        op = " ".join(text(k) for k in range(start, end)).replace("> =", ">=")
        op = op.replace("< =", "<=")
        out.append(Comparison(f"{at[0]}:{at[1]}", op, a, b, literal))
    for i in range(n - 1):  # EVALUATE item WHEN literal is item = literal
        got = forward(i + 1) if text(i) == "EVALUATE" else None
        if got is None or got[0] is None:
            continue
        a, _, k = got
        depth = 0
        for j in range(k, n - 1):
            depth += (text(j) == "EVALUATE") - (text(j) == "END-EVALUATE")
            if depth < 0:
                break
            if depth == 0 and text(j) == "WHEN":
                case = forward(j + 1)
                if case is not None and case[1] is not None:
                    where = f"{procedure[i].file}:{procedure[i].line}"
                    out.append(Comparison(where, "=", a, None, case[1]))
    return out


def spec(
    program: Program,
    callers: list[str] | None = None,
    parm: tuple[str, str] | None = None,
    called_online: bool = False,
    linked: dict[str, list[str]] | None = None,
    prepared: sql.Prepared | str | None = None,
    linked_to: bool = False,
    links: dict[str, list[str]] | None = None,
    dli: ims.Prepared | str | None = None,
    cards: list[str] | None = None,
) -> ProgramSpec:
    """``parm``: the PARM a JCL step passes, and where that step is.
    ``called_online``: CICS programs CALL it, and no other. ``linked``: the
    estate's subprograms it CALLs, with what blocks each. ``prepared``: its
    EXEC SQL, or why the model of Db2 does not take it. ``linked_to``: only
    a LINK runs it, the estate's or one from outside it. ``links``: the
    estate's programs it LINKs to, with what blocks each. ``dli``: what its
    DL/I runs on, or why the model of IMS does not take it. ``cards``: the
    in-stream SYSIN of its JCL step."""

    callers, linked, links = callers or [], linked or {}, links or {}
    records, blockers, local = _records(program)
    # A program whose subsystems the CICS model has runs on it (X1),
    # and so does a subprogram that uses none and that only those CALL (X8).
    called_online = called_online and not program.kinds and bool(program.using)
    online = program.online or called_online
    if online and not called_online:
        area = next((r for r in records if r.name == "DFHCOMMAREA" and r.layout), None)
        linked_to = linked_to and area is not None
        records = [
            r for r in records if r.section != "LINKAGE" or (linked_to and r is area)
        ]
        text = cics_text(program, prepared or dli)
        blockers = _cics_blockers(program, text) + blockers
    blockers = [
        _SUBSYSTEMS[k]
        for k in program.kinds
        if k in _SUBSYSTEMS and not online and not (k == "DLI" and dli)
    ] + blockers
    if isinstance(dli, str):
        blockers = [f"DL/I the model does not take: {dli}"] + blockers
        dli = None
    if isinstance(prepared, str):
        blockers = [f"EXEC SQL the model does not take: {prepared}"] + blockers
        prepared = None
    if prepared and not online and "CEE3ABD" in {c.target for c in program.calls}:
        blockers += ["CALL 'CEE3ABD' with EXEC SQL: an abend's rollback"]
    if not prepared and not online and _draws(program):
        # The models' FUNCTION RANDOM (``cob_intr_random``) comes with Db2's.
        blockers += ["FUNCTION RANDOM without EXEC SQL: cobc's own sequence"]
    tables = [_table_file(t) for t in prepared.tables] if prepared else []
    files, file_blockers = _files(program, records)
    blockers += file_blockers
    if dli and not online:
        _unloads(files, dli)
        files += _segment_files(dli)
    procedure = estate._split_divisions(program.tokens).get("PROCEDURE", [])
    procedure_line = procedure[0].line - 1 if procedure else 0
    for t in program.tokens:
        if t.text == "PROCEDURE" and t.file == program.source.rel:
            procedure_line = t.line
            break
    # XCTL and LINK name programs the CICS model runs, not ones linked in.
    calls = sorted({c.target for c in program.calls if c.target and c.via == "call"})
    for call in program.calls:
        if call.target is None and call.via == "call":
            blockers.append(f"dynamic CALL ({call.file}:{call.line})")
    models = modelled_calls()
    known = models | (SERVICES if online else STUBBED_CALLS)
    if dli:  # the model's, not a stub of the oracle's
        calls = [c for c in calls if c != "CBLTDLI"]
    for target in calls:
        if online and target in linked:
            blockers += [f"CALL {target}: {why}" for why in linked[target]]
        elif target not in known:
            blockers.append(f"CALL {target}: no stub, model or port")
    if online:
        blockers += [f"LINK {q}: {why}" for q, found in links.items() for why in found]
    if local and called_online:
        blockers.append(f"{local} in a program others CALL")
    using = [u for u in program.using if u != ","]
    if called_online:
        blockers += _linkage_blockers(using, records)
    elif online:
        using = []  # DFHCOMMAREA, which every CICS program has: no CALL
    elif using and callers:
        blockers.append(
            f"a subprogram (USING {', '.join(using)}), called by {', '.join(callers)}:"
            " port it with its caller"
        )
    elif len(using) > 1 and not dli:
        blockers.append(f"PROCEDURE DIVISION USING {len(using)} items: a subprogram")
    hazards = [
        (h.kind, h.detail, h.where) for h in assess.next_sentence_hazards(program)
    ]
    for feature, why in _HAZARDS.items():
        hazards += [
            (feature, why, place) for place in program.features.get(feature, [])
        ]
    blockers = _tabs(program) + _control_blocks(procedure) + blockers
    for r in records:
        if r.layout is None:
            blockers.append(f"{r.name} ({r.file}:{r.line}): {r.unsupported}")
    if not online:
        files += tables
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
            {
                lit
                for lit in (x.strip() for x in program.literals)
                if re.fullmatch(r"[A-Z0-9][A-Z0-9-]*", lit)
            }
        ),
        statements=_statements(procedure),
        dead=[p.name for p in assess.dead_paragraphs(program.paragraphs)],
        joins=_joins(procedure, records, files),
        comparisons=_comparisons(procedure, records, files),
        modelled=[c for c in calls if c in models],
        sysin=_sysin(procedure),
        sysin_literals=compared_literals(procedure, records, _sysin(procedure)),
        online=online,
        linked=[c for c in calls if online and c in linked],
        links=list(links) if online else [],
        sysin_cards=cards or [],
        sql=prepared,
        ims=dli,
        tables=tables,
        given_back=online and not called_online and linked_to,
    )


def _table_file(t: sql.Table) -> FileSpec:
    """A table as the oracle's scenarios see it: a keyed file of its rows."""

    start, length = t.key_span
    return FileSpec(
        select=t.name,
        dd=t.short,
        organization="table",
        access="random",
        opens={"I-O"},
        record=None,
        record_len=t.layout.length,
        status=None,
        key=Key(" ".join(t.key), start, length, f"X({length})"),
        alternates=[],
        file=t.where,
        line=1,
        layout=t.layout,
    )


def _segment_files(prepared: ims.Prepared) -> list[FileSpec]:
    """The database as the oracle's scenarios see it: a keyed file per
    segment type; and the data set of each GSAM PCB."""

    root, child = prepared.segments
    walked = any(call in {"GN", "GHN"} for call, _ in prepared.calls)
    keys = [
        (root, "sequential" if walked else "random", root.start, root.key_len, 0),
        (child, "dynamic", 0, root.key_len + child.key_len, root.key_len),
    ]
    if child.start:
        raise ims.ImsError(f"the key of {child.name} is not at its start")
    files = [
        FileSpec(
            select=s.name,
            dd=s.name,
            organization="segment",
            access=access,
            opens={"I-O" if prepared.updates else "INPUT"},
            record=None,
            record_len=shift + s.length,
            status=None,
            key=Key(s.key, start, length, f"X({length})"),
            alternates=[],
            file=prepared.where,
            line=1,
            views=[prepared.records[s.name]],
            layout=prepared.layouts[s.name],
            shift=shift,
        )
        for s, access, start, length, shift in keys
    ]
    files += [
        FileSpec(
            select=p.dbd.name,
            dd=p.dbd.gsam[0],
            organization="gsam",
            access="sequential",
            opens={"OUTPUT"},
            record=None,
            record_len=p.dbd.gsam[1],
            status=None,
            key=None,
            alternates=[],
            file=p.dbd.file,
            line=1,
        )
        for p in prepared.pcbs
        if p.dbd and p.dbd.gsam
    ]
    return files


def _unloads(files: list[FileSpec], prepared: ims.Prepared) -> None:
    """The files it loads the database from: their records are segments,
    which an FD of ``PIC X`` does not say."""

    layouts = {layout.length: layout for layout in prepared.layouts.values()}
    for f in files:
        if f.organization == "sequential" and "INPUT" in f.opens:
            f.layout = layouts.get(f.record_len or 0)


def cics_text(
    program: Program, prepared: sql.Prepared | ims.Prepared | str | None
) -> str:
    """What the CICS translator gets: the source without its EXEC SQL or
    EXEC DLI."""

    from . import cics

    if isinstance(prepared, sql.Prepared | ims.Prepared):
        return prepared.source
    return cics.strip_columns(program.source.text)


def _cics_blockers(program: Program, text: str) -> list[str]:
    """What stops the CICS translator (``cics``) taking the program."""

    from . import cics  # cics needs oracle, which needs this module

    try:
        cics.translate(program.name, text, cics.commarea(program))
    except cics.TranslationError as error:
        return [f"EXEC CICS the translator cannot take: {error}"]
    return []


def _linkage_blockers(using: list[str], records: list[Record]) -> list[str]:
    named = {r.name for r in records if r.section == "LINKAGE"}
    return [f"USING {u}: no LINKAGE record" for u in using if u not in named]


def _draws(program: estate.Program) -> bool:
    words = [t.text for t in program.tokens]
    return ("FUNCTION", "RANDOM") in zip(words, words[1:], strict=False)


def callers_of(scanned: estate.Estate, name: str) -> list[str]:
    return sorted(
        {p.name for p in scanned.programs for c in p.calls if c.target == name}
    )


def parm_of(scanned: estate.Estate, name: str) -> tuple[str, str] | None:
    """The PARM the first JCL step that runs ``name`` passes it, itself or
    in a DSN command's ``RUN PROGRAM(...) PARM('...')``."""

    for job in scanned.jobs:
        for step in job.steps:
            if step.pgm == name and step.parm is not None:
                return step.parm, f"{step.file}:{step.line}"
            if (parm := assess.runs(step).get(name)) is not None:
                return parm, f"{step.file}:{step.line}"
    return None


def _cards(scanned: estate.Estate, p: Program) -> list[str]:
    """What the first JCL step that runs it has in-stream for the SYSIN it
    ACCEPTs, where that is an item of several fields."""

    asked = _sysin(estate._split_divisions(p.tokens).get("PROCEDURE", []))
    groups = {r.name for r in _records(p)[0] if r.layout and r.layout.root.children}
    if not asked or not set(asked) <= groups:
        return []
    for job in scanned.jobs:
        for step in job.steps:
            if p.name in assess.programs_run(step) and "SYSIN" in step.dds:
                return step.dds["SYSIN"].instream
    return []


def of(scanned: estate.Estate, name: str, alone: bool = False) -> ProgramSpec:
    """``alone``: what its LINKs run is left out."""

    from . import cics  # cics needs oracle, which needs this module

    found = scanned.program(name)
    if found is None:
        raise KeyError(f"no program {name} under {scanned.root}")
    callers = callers_of(scanned, name)
    online = [p.online for p in scanned.programs if p.name in callers]
    linked = {}
    for target in {c.target for c in found.calls if c.via == "call" and c.target}:
        callee = scanned.program(target)
        if callee is not None and callee.using and target != name:
            linked[target] = of(scanned, target).blockers
    prepared: sql.Prepared | str | None = None
    if sql.uses(found):
        try:
            prepared = sql.prepare(scanned, found)
        except sql.SqlError as error:
            prepared = str(error)
    dli: ims.Prepared | str | None = None
    if ims.uses(found):
        try:
            dli = ims.prepare(scanned, found)
        except (ims.ImsError, cics.TranslationError) as error:
            dli = str(error)
    return spec(
        found,
        callers,
        parm_of(scanned, name),
        bool(online) and all(online),
        linked,
        prepared,
        not any(
            c.target == name and c.via != "link"
            for p in scanned.programs
            for c in p.calls
        )
        and all(e.attrs.get("PROGRAM") != name for e in scanned.csd),
        {}
        if alone
        else {q: of(scanned, q, True).blockers for q in cics.links(scanned, name)},
        dli,
        _cards(scanned, found),
    )


def load(root: Path, name: str) -> ProgramSpec:
    return of(estate.load(root), name)
