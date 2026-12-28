"""Read a COBOL estate: programs, copybooks, JCL, CICS definitions, data.

This is source scanning only, with no compiler. It says what is there, what
refers to what, and where (original file and line). ``assess`` adds what cobc
says about each program and turns both into a report.

Programs are read in IBM fixed format: sequence area in columns 1-6,
indicator in 7, code in 8-72. COPY statements (and ``EXEC SQL INCLUDE``) are
expanded with REPLACING applied, and every token keeps the file and line it
came from.
"""

from __future__ import annotations

import contextlib
import itertools
import re
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from . import bms

PROGRAM_SUFFIXES = {".cbl", ".cob"}
COPYBOOK_SUFFIXES = {".cpy", ".dcl"}  # DCLGEN members are SQL INCLUDEs
JCL_SUFFIXES = {".jcl"}
PROC_SUFFIXES = {".prc", ".proc"}
CSD_SUFFIXES = {".csd"}
MAPSET_SUFFIXES = {".bms"}
ASSEMBLER_SUFFIXES = {".asm"}
CONTROL_SUFFIXES = {".ctl"}
DDL_SUFFIXES = {".ddl"}  # Db2 table definitions
IMS_SUFFIXES = {".dbd", ".psb"}  # IMS databases and what programs may do to them
_NOT_DATA = {".md", ".gitkeep"}

# What an online program may use besides CICS: the CICS model has it.
ONLINE = {"CICS", "SQL", "MQ", "DLI"}
# The copybooks of a system an estate need not hold, that cobcrab does.
MODELS = Path(__file__).resolve().parents[2] / "cics"
# Copybooks and programs supplied by IBM products, never part of an estate.
SYSTEM_COPYBOOK = re.compile(r"^(DFH\w*|CMQ\w*|SQLCA|SQLDA|DSN\w*|CEEIGZCT)$")
SYSTEM_PROGRAM = re.compile(
    r"^(CEE\w+|MQ[A-Z0-9]+|CBLTDLI|AIBTDLI|DSNTIAUL|DSNTEP\w*|DSN\w*|ILBO\w+|IGZ\w+)$"
)
UTILITIES = {
    "IDCAMS": "VSAM and data set utility",
    "SORT": "sort",
    "ICEMAN": "sort",
    "SYNCSORT": "sort",
    "ICETOOL": "sort",
    "IEBGENER": "copy",
    "ICEGENER": "copy",
    "IEBCOPY": "copy",
    "IEFBR14": "allocate or delete",
    "IKJEFT01": "TSO batch (DB2)",
    "IKJEFT1B": "TSO batch (DB2)",
    "DFSRRC00": "IMS region",
    "DFHCSDUP": "CICS definitions",
    "SDSF": "operator commands",
    "FTP": "file transfer",
    "IEBUPDTE": "library update",
    "DSNUTILB": "DB2 utility",
}

# Words that may start in area A but never name a paragraph.
_NOT_PARAGRAPH = {
    "GOBACK",
    "EXIT",
    "STOP",
    "CONTINUE",
    "END-IF",
    "END-EVALUATE",
    "END-PERFORM",
    "END-EXEC",
    "DECLARATIVES",
    "END",
}
_DIVISIONS = ("IDENTIFICATION", "ID", "ENVIRONMENT", "DATA", "PROCEDURE")

_TOKEN = re.compile(
    r"""
    (?P<lit>[XxNnGgZz]?'(?:[^']|'')*'?|[XxNnGgZz]?"(?:[^"]|"")*"?)
  | (?P<pseudo>==)
  | (?P<num>[+-]?\d*\.\d+(?![\w-]))
  | (?P<word>[A-Za-z0-9][A-Za-z0-9_-]*)
  | (?P<punct>[.,;()=<>*/+:&-])
    """,
    re.X,
)


@dataclass(frozen=True)
class Token:
    text: str  # upper case; literals keep their quotes and case
    file: str
    line: int
    col: int  # 1-based source column
    literal: bool = False

    @property
    def value(self) -> str:
        """A literal's content without quotes (or the word itself)."""

        if not self.literal:
            return self.text
        body = self.text.lstrip("XxNnGgZz")
        quote = body[0]
        inner = body[1:-1] if len(body) > 1 and body.endswith(quote) else body[1:]
        return inner.replace(quote * 2, quote)

    def where(self) -> str:
        return f"{self.file}:{self.line}"


def _area(raw: str) -> tuple[str, str]:
    """(indicator, code area) of a fixed-format line."""

    raw = raw.expandtabs(8)
    return raw[6:7], raw[7:72]


def is_comment(indicator: str) -> bool:
    return indicator in {"*", "/", "D", "d"}


def tokenize(text: str, file: str) -> list[Token]:
    """Tokens of fixed-format COBOL text, comments and sequence areas dropped.

    A PICTURE string is kept as one token (``S9(9)V99``, ``-ZZ,ZZ9.99``).
    """

    tokens: list[Token] = []
    for number, raw in enumerate(text.splitlines(), 1):
        indicator, area = _area(raw)
        if is_comment(indicator):
            continue
        pos = 0
        while pos < len(area):
            if area[pos].isspace():
                pos += 1
                continue
            if area.startswith("*>", pos):
                break
            prev = tokens[-1].text if tokens else ""
            before = tokens[-2].text if len(tokens) > 1 else ""
            if prev in {"PIC", "PICTURE"} or (
                prev == "IS" and before in {"PIC", "PICTURE"}
            ):
                end = pos
                while end < len(area) and not area[end].isspace():
                    end += 1
                chunk = area[pos:end]
                trailing_period = chunk.endswith(".")
                if trailing_period:
                    chunk = chunk[:-1]
                tokens.append(Token(chunk.upper(), file, number, pos + 8))
                if trailing_period:
                    tokens.append(Token(".", file, number, end + 7))
                pos = end
                continue
            m = _TOKEN.match(area, pos)
            if not m:
                pos += 1
                continue
            text_ = m.group()
            literal = m.lastgroup == "lit"
            tokens.append(
                Token(
                    text_ if literal else text_.upper(), file, number, pos + 8, literal
                )
            )
            pos = m.end()
    return tokens


# --------------------------------------------------------------------------
# Files of the estate
# --------------------------------------------------------------------------


@dataclass
class SourceFile:
    path: Path
    rel: str  # relative to the estate root, with forward slashes
    text: str
    # Not a file of the estate: the symbolic map of the mapset ``rel`` (``bms``),
    # or cobcrab's own copybook of a system it models (``cics/CMQODV.cpy``).
    made: bool = False

    @property
    def ours(self) -> bool:
        """Whether it is one of cobcrab's own."""

        return self.path.parent == MODELS

    @property
    def stem(self) -> str:
        return self.path.stem.upper()

    @property
    def lines(self) -> int:
        return len(self.text.splitlines())

    @property
    def has_tabs(self) -> bool:
        return "\t" in self.text


def _read(path: Path, root: Path) -> SourceFile:
    return SourceFile(
        path, path.relative_to(root).as_posix(), path.read_text(encoding="latin-1")
    )


@dataclass(frozen=True)
class Copy:
    name: str
    file: str  # where the COPY statement is
    line: int
    resolved: str | None  # rel path of the copybook, None if missing
    sql: bool = False  # EXEC SQL INCLUDE

    @property
    def system(self) -> bool:
        return SYSTEM_COPYBOOK.match(self.name) is not None


def _replacements(tokens: list[Token]) -> list[tuple[str, str, bool]]:
    """REPLACING operands as (old, new, is_word) text pairs."""

    pairs: list[tuple[str, str, bool]] = []
    i = 0

    def operand(i: int) -> tuple[str, bool, int]:
        if tokens[i].text == "==":
            j = i + 1
            while j < len(tokens) and tokens[j].text != "==":
                j += 1
            return " ".join(t.text for t in tokens[i + 1 : j]), False, j + 1
        return tokens[i].text, True, i + 1

    while i < len(tokens):
        if tokens[i].text in {"LEADING", "TRAILING"}:
            i += 1
        old, word, i = operand(i)
        if i < len(tokens) and tokens[i].text == "BY":
            new, _, i = operand(i + 1)
            pairs.append((old, new, word))
        else:
            break
    return pairs


def _pseudo_pattern(text: str) -> str:
    """Pseudo-text as a regex: words need space between them, punctuation not."""

    parts = text.split()
    pattern = re.escape(parts[0]) if parts else ""
    for prev, part in zip(parts, parts[1:], strict=False):
        words = prev[-1:].isalnum() and part[:1].isalnum()
        pattern += (r"\s+" if words else r"\s*") + re.escape(part)
    return pattern


def _apply_replacing(text: str, pairs: list[tuple[str, str, bool]]) -> str:
    out = []
    for raw in text.splitlines():
        indicator, area = _area(raw)
        if not is_comment(indicator):
            for old, new, word in pairs:
                if word:
                    area = re.sub(
                        rf"(?<![\w-]){re.escape(old)}(?![\w-])", new, area, flags=re.I
                    )
                else:
                    area = re.sub(_pseudo_pattern(old), new, area, flags=re.I)
        # Keep the code area at columns 8+ (replacement may lengthen it).
        out.append(raw.expandtabs(8)[:6].ljust(6) + indicator.ljust(1) + area)
    return "\n".join(out)


class Library:
    """Copybooks by member name (first one found wins, as on a SYSLIB)."""

    def __init__(self, files: list[SourceFile]):
        self.files: dict[str, SourceFile] = {}
        self.duplicates: dict[str, list[str]] = defaultdict(list)
        for f in sorted(files, key=lambda f: f.rel):
            if f.stem in self.files:
                self.duplicates[f.stem].append(f.rel)
            else:
                self.files[f.stem] = f
        self._tokens: dict[str, list[Token]] = {}

    def tokens(self, name: str) -> list[Token] | None:
        f = self.files.get(name)
        if f is None:
            return None
        if name not in self._tokens:
            self._tokens[name] = tokenize(f.text, f.rel)
        return self._tokens[name]

    def expand(
        self, tokens: list[Token], copies: list[Copy], depth: int = 0
    ) -> list[Token]:
        """``tokens`` with COPY statements replaced by the copybook text."""

        out: list[Token] = []
        i = 0
        while i < len(tokens):
            t = tokens[i]
            if t.text == "COPY" and not t.literal and i + 1 < len(tokens):
                j = i + 1
                name = tokens[j].value.upper()
                j += 1
                while j < len(tokens) and tokens[j].text != ".":
                    j += 1
                clause = tokens[i + 2 : j]
                pairs = []
                if any(c.text == "REPLACING" for c in clause):
                    start = next(
                        k for k, c in enumerate(clause) if c.text == "REPLACING"
                    )
                    pairs = _replacements(clause[start + 1 :])
                source = self.files.get(name)
                copies.append(
                    Copy(name, t.file, t.line, source.rel if source else None)
                )
                if source is not None and depth < 10:
                    body = (
                        tokenize(_apply_replacing(source.text, pairs), source.rel)
                        if pairs
                        else self.tokens(name) or []
                    )
                    out.extend(self.expand(body, copies, depth + 1))
                i = j + 1
                continue
            if (
                t.text == "EXEC"
                and i + 2 < len(tokens)
                and tokens[i + 1].text == "SQL"
                and tokens[i + 2].text == "INCLUDE"
            ):
                name = tokens[i + 3].value.upper()
                source = self.files.get(name)
                copies.append(
                    Copy(name, t.file, t.line, source.rel if source else None, True)
                )
                j = i + 3
                while j < len(tokens) and tokens[j].text != "END-EXEC":
                    j += 1
                if source is not None and depth < 10:
                    out.extend(self.expand(self.tokens(name) or [], copies, depth + 1))
                i = j + 1
                if i < len(tokens) and tokens[i].text == ".":
                    i += 1
                continue
            out.append(t)
            i += 1
        return out


# --------------------------------------------------------------------------
# Programs
# --------------------------------------------------------------------------


@dataclass
class DataDef:
    level: int
    name: str
    file: str
    line: int
    section: str  # FILE, WORKING-STORAGE, LOCAL-STORAGE, LINKAGE
    value: str | None = None  # literal VALUE, if any
    fd: str | None = None  # the FD this record belongs to


@dataclass
class FileControl:
    name: str
    assign: str
    organization: str = "sequential"
    access: str = "sequential"
    record_key: str | None = None
    alternate_keys: list[str] = field(default_factory=list)
    status: str | None = None  # FILE STATUS item
    file: str = ""
    line: int = 0
    records: list[str] = field(default_factory=list)  # 01s under the FD
    opens: set[str] = field(default_factory=set)  # INPUT OUTPUT I-O EXTEND
    into: set[str] = field(default_factory=set)  # READ ... INTO / WRITE ... FROM
    # RECORD IS VARYING IN SIZE [FROM min] TO max DEPENDING ON item
    varying: tuple[int, int, str | None] | None = None


@dataclass
class Exec:
    kind: str  # CICS, SQL, DLI
    command: str
    file: str
    line: int
    words: list[Token]

    def option(self, name: str) -> Token | None:
        """The first token inside ``NAME(...)``."""

        for k, t in enumerate(self.words[:-2]):
            if t.text == name and self.words[k + 1].text == "(":
                return self.words[k + 2]
        return None


@dataclass(frozen=True)
class Call:
    target: str | None  # None when dynamic and unresolved
    via: str  # 'call', 'xctl', 'link', 'run' (RUN TRANSID)
    file: str
    line: int
    identifier: str | None = None


@dataclass
class Paragraph:
    name: str
    section: str | None
    file: str
    line: int
    is_section: bool = False
    performs: list[tuple[str, str | None]] = field(default_factory=list)
    gotos: list[str] = field(default_factory=list)
    mentions: list[str] = field(default_factory=list)
    falls_through: bool = True
    # The PERFORM that is its last sentence: if that never comes back, nor
    # does control go on from here.
    last_perform: tuple[str, str | None] | None = None
    exits: bool = False  # an EXIT PARAGRAPH, SECTION or PERFORM in it
    statements: int = 0
    declarative: bool = False


_ARITHMETIC = {"COMPUTE", "ADD", "SUBTRACT", "MULTIPLY", "DIVIDE"}
_VERBS = {
    "ACCEPT",
    "ADD",
    "ALTER",
    "CALL",
    "CANCEL",
    "CLOSE",
    "COMPUTE",
    "CONTINUE",
    "DELETE",
    "DISPLAY",
    "DIVIDE",
    "EVALUATE",
    "EXEC",
    "EXIT",
    "GO",
    "GOBACK",
    "IF",
    "INITIALIZE",
    "INSPECT",
    "MERGE",
    "MOVE",
    "MULTIPLY",
    "OPEN",
    "PERFORM",
    "READ",
    "RELEASE",
    "RETURN",
    "REWRITE",
    "SEARCH",
    "SET",
    "SORT",
    "START",
    "STOP",
    "STRING",
    "SUBTRACT",
    "UNSTRING",
    "WRITE",
}
_PHRASES = {"AT", "INVALID", "SIZE", "EXCEPTION", "OVERFLOW"}
_OPENERS = {"IF", "EVALUATE", "SEARCH"}
_CLOSERS = {"END-IF", "END-EVALUATE", "END-SEARCH", "END-PERFORM"}
_EDITED = re.compile(r"[ZB0/,.*+\-$]|CR|DB")


def is_edited(picture: str) -> bool:
    """An edited (report) picture: Z, B, 0, /, comma, period, *, +, -, CR, DB, $."""

    plain = re.sub(r"\(\d+\)", "", picture.upper())
    if "(" in plain or ")" in plain:
        return False  # malformed (e.g. cut at column 72), not a picture
    return bool(_EDITED.search(plain.replace("V", "")))


@dataclass
class Program:
    name: str
    source: SourceFile
    tokens: list[Token]
    copies: list[Copy]
    data: list[DataDef]
    files: dict[str, FileControl]
    execs: list[Exec]
    calls: list[Call]
    paragraphs: list[Paragraph]
    literals: set[str]
    verbs: dict[str, int]
    functions: set[str]
    features: dict[str, list[str]]  # feature -> locations
    using: list[str]  # PROCEDURE DIVISION USING
    scaled_arithmetic: int = 0  # MULTIPLY, DIVIDE, COMPUTE with * / or **

    @property
    def rel(self) -> str:
        return self.source.rel

    @property
    def kinds(self) -> list[str]:
        kinds = sorted({e.kind for e in self.execs})
        names = {c.target for c in self.calls if c.target}
        if any(n in {"CBLTDLI", "AIBTDLI"} for n in names) and "DLI" not in kinds:
            kinds.append("DLI")
        if any(n.startswith("MQ") for n in names):
            kinds.append("MQ")
        return kinds

    @property
    def online(self) -> bool:
        """Whether it is a CICS program the CICS model can run."""

        return "CICS" in self.kinds and set(self.kinds) <= ONLINE

    def definition(self, name: str) -> DataDef | None:
        for d in self.data:
            if d.name == name:
                return d
        return None


def _sentences(tokens: list[Token]) -> list[list[Token]]:
    out: list[list[Token]] = [[]]
    for t in tokens:
        if t.text == "." and not t.literal:
            if out[-1]:
                out.append([])
        else:
            out[-1].append(t)
    return [s for s in out if s]


def _ends_flow(sentence: list[Token]) -> bool:
    """Whether control never runs off the end of this (last) sentence.

    True only when the sentence's last statement is an unconditional
    GOBACK, STOP RUN, EXIT PROGRAM, GO TO, or EXEC CICS RETURN/XCTL/ABEND at
    nesting depth 0. Anything unclear counts as falling through, so a
    paragraph is never called dead on a guess.
    """

    last = _last_statement(sentence)
    if last is None:
        return False
    verb, rest = last
    rest_text = [t.text for t in rest]
    if verb == "GOBACK":
        return True
    if verb == "STOP":
        return rest_text[:1] == ["RUN"]
    if verb == "EXIT":
        return rest_text[:1] == ["PROGRAM"]
    if verb == "GO":
        return "DEPENDING" not in rest_text
    if verb == "EXEC":
        return rest_text[:2] in (
            ["CICS", "RETURN"],
            ["CICS", "XCTL"],
            ["CICS", "ABEND"],
        )
    return False


def _last_statement(sentence: list[Token]) -> tuple[str, list[Token]] | None:
    """A sentence's last statement if it is at nesting depth 0: its verb and
    the rest of it. None if anything is unclear."""

    texts = [t.text for t in sentence]
    if any(t in _PHRASES for t in texts):
        return None
    depth = 0
    last_verb = None
    i = 0
    while i < len(sentence):
        t = sentence[i]
        word = t.text
        if t.literal:
            i += 1
            continue
        if word == "EXEC":
            j = i
            while j < len(sentence) and sentence[j].text != "END-EXEC":
                j += 1
            if depth == 0:
                last_verb = ("EXEC", sentence[i + 1 : j])
            i = j + 1
            continue
        if word in _OPENERS:
            depth += 1
        elif word == "PERFORM":
            nxt = texts[i + 1] if i + 1 < len(texts) else ""
            if nxt in {"UNTIL", "VARYING", "WITH", "TEST"} or nxt.isdigit():
                depth += 1
        elif word in _CLOSERS:
            depth -= 1
        if word in _VERBS and depth == 0:
            last_verb = (word, sentence[i + 1 :])
        elif word in _VERBS:
            last_verb = None
        i += 1
    return last_verb if depth == 0 else None


def _split_divisions(tokens: list[Token]) -> dict[str, list[Token]]:
    marks: list[tuple[int, str]] = []
    for i, t in enumerate(tokens[:-1]):
        if t.text in _DIVISIONS and tokens[i + 1].text == "DIVISION":
            marks.append((i, "IDENTIFICATION" if t.text == "ID" else t.text))
    out: dict[str, list[Token]] = {}
    for k, (i, name) in enumerate(marks):
        end = marks[k + 1][0] if k + 1 < len(marks) else len(tokens)
        out.setdefault(name, tokens[i + 2 : end])
    return out


def _assign_name(raw: str) -> str:
    m = re.match(r"^(?:UT|DA)-[A-Z]-(.+)$", raw)
    return m.group(1) if m else raw


def _file_control(env: list[Token]) -> dict[str, FileControl]:
    files: dict[str, FileControl] = {}
    for sentence in _sentences(env):
        if not sentence or sentence[0].text != "SELECT":
            continue
        words = [t for t in sentence if t.text not in {"IS", "MODE", "ORGANIZATION"}]
        name_i = 2 if words[1].text == "OPTIONAL" else 1
        fc = FileControl(
            name=words[name_i].text,
            assign="",
            file=sentence[0].file,
            line=sentence[0].line,
        )
        texts = [t.text for t in sentence]
        for k, w in enumerate(texts):
            if w == "ASSIGN":
                target = sentence[k + 2] if texts[k + 1] == "TO" else sentence[k + 1]
                fc.assign = _assign_name(target.value.upper())
            elif w in {"INDEXED", "RELATIVE"}:
                fc.organization = w.lower()
            elif w == "LINE" and k + 1 < len(texts) and texts[k + 1] == "SEQUENTIAL":
                fc.organization = "line sequential"
            elif w == "ACCESS":
                rest = [x for x in texts[k + 1 : k + 4] if x not in {"MODE", "IS"}]
                fc.access = rest[0].lower() if rest else fc.access
            elif w == "KEY" and k > 0 and texts[k - 1] == "RECORD":
                rest = [x for x in texts[k + 1 : k + 3] if x != "IS"]
                if k > 1 and texts[k - 2] == "ALTERNATE":
                    fc.alternate_keys.append(rest[0])
                else:
                    fc.record_key = rest[0]
            elif w == "STATUS" and k > 0 and texts[k - 1] == "FILE":
                rest = [x for x in texts[k + 1 : k + 3] if x != "IS"]
                fc.status = rest[0] if rest else None
        files[fc.name] = fc
    return files


def _data_division(tokens: list[Token], files: dict[str, FileControl]) -> list[DataDef]:
    data: list[DataDef] = []
    section = ""
    fd: str | None = None
    for sentence in _sentences(tokens):
        head = sentence[0].text
        if len(sentence) == 2 and sentence[1].text == "SECTION":
            section = head
            fd = None
            continue
        if head in {"FD", "SD"} and len(sentence) > 1:
            fd = sentence[1].text
            if fd in files:
                files[fd].varying = _varying([t.text for t in sentence])
            continue
        if not head.isdigit():
            continue
        level = int(head)
        name = "FILLER"
        if len(sentence) > 1 and not sentence[1].literal:
            candidate = sentence[1].text
            if candidate not in {"PIC", "PICTURE", "VALUE", "REDEFINES", "OCCURS"}:
                name = candidate
        value = None
        texts = [t.text for t in sentence]
        if "VALUE" in texts:
            k = texts.index("VALUE")
            rest = [t for t in sentence[k + 1 :] if t.text not in {"IS", "ARE"}]
            if rest and rest[0].literal:
                value = rest[0].value
        d = DataDef(level, name, sentence[0].file, sentence[0].line, section, value)
        if section == "FILE" and fd:
            d.fd = fd
            if level == 1 and fd in files:
                files[fd].records.append(name)
        data.append(d)
    return data


def _varying(texts: list[str]) -> tuple[int, int, str | None] | None:
    """``RECORD IS VARYING IN SIZE [FROM min] TO max [DEPENDING ON item]``
    of an FD: (min, max, item)."""

    if "VARYING" not in texts:
        return None
    rest = texts[texts.index("VARYING") :]

    def after(word: str) -> str | None:
        if word not in rest:
            return None
        k = rest.index(word) + 1
        if k < len(rest) and rest[k] == "ON":
            k += 1
        return rest[k] if k < len(rest) else None

    low, high = after("FROM"), after("TO")
    if high is None or not high.isdigit():
        return None
    return (int(low) if low and low.isdigit() else 0, int(high), after("DEPENDING"))


def _procedure(
    tokens: list[Token],
) -> tuple[list[Paragraph], list[str]]:
    """Paragraphs (with references) and the PROCEDURE DIVISION USING list."""

    using: list[str] = []
    i = 0
    if tokens and tokens[0].text == "USING":
        i = 1
        while i < len(tokens) and tokens[i].text != ".":
            if tokens[i].text not in {"BY", "REFERENCE", "VALUE", "CONTENT"}:
                using.append(tokens[i].text)
            i += 1
    body = (
        tokens[i + 1 :]
        if i
        else tokens[1:]
        if tokens and tokens[0].text == "."
        else tokens
    )

    # Headers: a word in area A (columns 8-11) followed by '.' or SECTION '.'.
    headers: list[tuple[int, str, bool]] = []
    for k, t in enumerate(body):
        if t.literal or t.col > 11 or t.text in _NOT_PARAGRAPH:
            continue
        if k > 0 and body[k - 1].text != ".":
            continue  # a header follows a separator period
        nxt = body[k + 1].text if k + 1 < len(body) else ""
        if nxt == ".":
            headers.append((k, t.text, False))
        elif nxt == "SECTION":
            headers.append((k, t.text, True))

    paragraphs: list[Paragraph] = []
    starts = [h[0] for h in headers]
    if not headers or headers[0][0] > 0:
        first = body[0] if body else None
        paragraphs.append(
            Paragraph(
                "(start)", None, first.file if first else "", first.line if first else 0
            )
        )
        bounds = [(0, starts[0] if starts else len(body))]
    else:
        bounds = []
    section: str | None = None
    declarative = False
    for n, (k, name, is_section) in enumerate(headers):
        end = starts[n + 1] if n + 1 < len(starts) else len(body)
        if is_section:
            section = name
        p = Paragraph(name, section, body[k].file, body[k].line, is_section)
        paragraphs.append(p)
        bounds.append((k + (3 if is_section else 2), end))
    names = {p.name for p in paragraphs}
    for p, (a, b) in zip(paragraphs, bounds, strict=True):
        part = body[a:b]
        texts = [t.text for t in part]
        if "DECLARATIVES" in texts:
            declarative = True
        if declarative:
            p.declarative = True
            if "END" in texts and "DECLARATIVES" in texts[texts.index("END") :]:
                declarative = False
        p.statements = sum(1 for t in part if t.text in _VERBS and not t.literal)
        sentences = _sentences(part)
        p.falls_through = not (sentences and _ends_flow(sentences[-1]))
        if p.is_section and not sentences:
            p.falls_through = True
        p.exits = any(
            a.text == "EXIT" and b.text in {"PARAGRAPH", "SECTION", "PERFORM"}
            for a, b in itertools.pairwise(part)
        )
        verb, rest = (_last_statement(sentences[-1]) if sentences else None) or ("", [])
        match verb, *[t.text for t in rest]:
            case ["PERFORM", target] if target in names:
                p.last_perform = (target, None)
            case ["PERFORM", target, "THRU" | "THROUGH", thru] if target in names:
                p.last_perform = (target, thru)
        skip: set[int] = set()
        for j, t in enumerate(part):
            if t.literal or j in skip:
                continue
            if t.text == "PERFORM" and j + 1 < len(part) and part[j + 1].text in names:
                target = part[j + 1].text
                thru = None
                if j + 3 < len(part) and part[j + 2].text in {"THRU", "THROUGH"}:
                    thru = part[j + 3].text
                    skip.add(j + 3)
                p.performs.append((target, thru))
                skip.add(j + 1)
            elif t.text == "GO":
                j2 = j + 1
                if j2 < len(part) and part[j2].text == "TO":
                    j2 += 1
                while j2 < len(part) and part[j2].text in names:
                    p.gotos.append(part[j2].text)
                    skip.add(j2)
                    j2 += 1
            elif t.text in names and t.text != p.name:
                p.mentions.append(t.text)
    return paragraphs, using


def read_program(source: SourceFile, library: Library) -> Program:
    copies: list[Copy] = []
    tokens = library.expand(tokenize(source.text, source.rel), copies)
    divisions = _split_divisions(tokens)
    ident = divisions.get("IDENTIFICATION", [])
    name = source.stem
    for k, t in enumerate(ident[:-2]):
        if t.text == "PROGRAM-ID":
            nxt = ident[k + 2] if ident[k + 1].text == "." else ident[k + 1]
            name = nxt.value.upper()
            break
    files = _file_control(divisions.get("ENVIRONMENT", []))
    data = _data_division(divisions.get("DATA", []), files)
    procedure = divisions.get("PROCEDURE", [])
    paragraphs, using = _procedure(procedure)
    values = {d.name: d.value for d in data if d.value}

    execs: list[Exec] = []
    calls: list[Call] = []
    verbs: dict[str, int] = defaultdict(int)
    functions: set[str] = set()
    features: dict[str, list[str]] = defaultdict(list)
    scaled = 0
    i = 0
    while i < len(procedure):
        t = procedure[i]
        if t.literal:
            i += 1
            continue
        if t.text == "EXEC" and i + 1 < len(procedure):
            j = i + 1
            while j < len(procedure) and procedure[j].text != "END-EXEC":
                j += 1
            words = procedure[i + 1 : j]
            kind = words[0].text if words else ""
            command = " ".join(w.text for w in words[1:3] if not w.literal)
            if kind == "CICS":
                command = words[1].text if len(words) > 1 else ""
                if command in {"HANDLE", "IGNORE", "PUSH", "POP"} and len(words) > 2:
                    command += " " + words[2].text
            e = Exec(kind, command, t.file, t.line, words)
            execs.append(e)
            verbs["EXEC " + kind] += 1
            if kind == "CICS" and command in {"XCTL", "LINK"}:
                target = e.option("PROGRAM")
                if target is not None:
                    resolved = (
                        target.value.upper()
                        if target.literal
                        else values.get(target.text)
                    )
                    calls.append(
                        Call(
                            resolved.strip().upper() if resolved else None,
                            command.lower(),
                            t.file,
                            t.line,
                            None if target.literal else target.text,
                        )
                    )
            i = j + 1
            continue
        if t.text in _VERBS:
            verbs[t.text] += 1
        if t.text in {"MULTIPLY", "DIVIDE"}:
            scaled += 1
        elif t.text == "COMPUTE":
            j = i + 1
            while j < len(procedure) and (
                procedure[j].literal
                or procedure[j].text not in _VERBS | {".", "END-COMPUTE"}
            ):
                if not procedure[j].literal and procedure[j].text in {"*", "/"}:
                    scaled += 1
                    break
                j += 1
        if t.text == "CALL" and i + 1 < len(procedure):
            target = procedure[i + 1]
            if target.literal:
                calls.append(Call(target.value.upper(), "call", t.file, t.line))
            else:
                resolved = values.get(target.text)
                calls.append(
                    Call(
                        resolved.upper() if resolved else None,
                        "call",
                        t.file,
                        t.line,
                        target.text,
                    )
                )
        elif t.text == "FUNCTION" and i + 1 < len(procedure):
            functions.add(procedure[i + 1].text)
        elif t.text == "OPEN":
            mode = None
            j = i + 1
            while j < len(procedure):
                w = procedure[j].text
                if w in {"INPUT", "OUTPUT", "I-O", "EXTEND"}:
                    mode = w
                elif w in files and mode:
                    files[w].opens.add(mode)
                else:
                    break
                j += 1
        elif t.text in {"READ", "RETURN"} and i + 1 < len(procedure):
            f = procedure[i + 1].text
            j = i + 2
            while j < len(procedure) and j < i + 6:
                if procedure[j].text == "INTO" and f in files:
                    files[f].into.add(procedure[j + 1].text)
                    break
                j += 1
        elif t.text in {"WRITE", "REWRITE", "RELEASE"} and i + 1 < len(procedure):
            record = procedure[i + 1].text
            owner = next((fc for fc in files.values() if record in fc.records), None)
            j = i + 2
            while owner and j < len(procedure) and j < i + 6:
                if procedure[j].text == "FROM":
                    owner.into.add(procedure[j + 1].text)
                    break
                j += 1
        elif t.text == "ALTER":
            features["ALTER"].append(t.where())
        elif t.text == "SORT" or t.text == "MERGE":
            features[t.text + " statement"].append(t.where())
        elif t.text == "DEPENDING" and i > 0:
            features["GO TO DEPENDING"].append(t.where())
        i += 1

    data_texts = [t.text for t in divisions.get("DATA", [])]
    for word, feature in (
        ("COMP-1", "floating point (COMP-1)"),
        ("COMPUTATIONAL-1", "floating point (COMP-1)"),
        ("COMP-2", "floating point (COMP-2)"),
        ("COMPUTATIONAL-2", "floating point (COMP-2)"),
        ("COMP-5", "native binary (COMP-5)"),
        ("COMPUTATIONAL-5", "native binary (COMP-5)"),
        ("POINTER", "pointers"),
        ("SEPARATE", "SIGN SEPARATE"),
        ("RENAMES", "RENAMES"),
        ("JUSTIFIED", "JUSTIFIED"),
        ("JUST", "JUSTIFIED"),
        ("SYNC", "SYNCHRONIZED"),
        ("SYNCHRONIZED", "SYNCHRONIZED"),
    ):
        if word in data_texts:
            first = next(t for t in divisions["DATA"] if t.text == word)
            features[feature].append(first.where())
    in_file = False
    for sentence in _sentences(divisions.get("DATA", [])):
        texts = [t.text for t in sentence if not t.literal]
        if texts[1:2] == ["SECTION"]:
            in_file = texts[0] == "FILE"
        if "DEPENDING" in texts:
            if "OCCURS" in texts:
                kind = "OCCURS DEPENDING ON" + " in a file" * in_file
                features[kind].append(sentence[0].where())
            elif "VARYING" in texts:
                features["variable-length records"].append(sentence[0].where())
    for t in _pictures(divisions.get("DATA", [])):
        if is_edited(t.text):
            features["edited pictures"].append(t.where())
        if "P" in re.sub(r"\(\d+\)", "", t.text):
            features["P scaling"].append(t.where())

    literals = {t.value.upper() for t in tokens if t.literal}
    return Program(
        name,
        source,
        tokens,
        copies,
        data,
        files,
        execs,
        calls,
        paragraphs,
        literals,
        dict(verbs),
        functions,
        dict(features),
        using,
        scaled,
    )


def _pictures(data: list[Token]) -> list[Token]:
    """The picture-string tokens (each follows PIC or PICTURE [IS])."""

    out = []
    for k, t in enumerate(data):
        prev = data[k - 1].text if k else ""
        before = data[k - 2].text if k > 1 else ""
        if (
            prev in {"PIC", "PICTURE"}
            and t.text != "IS"
            or (prev == "IS" and before in {"PIC", "PICTURE"})
        ):
            out.append(t)
    return out


# --------------------------------------------------------------------------
# JCL
# --------------------------------------------------------------------------


@dataclass
class DD:
    name: str
    dsn: str | None = None  # without member or generation
    member: str | None = None
    generation: str | None = None
    disp: str = ""
    sysout: bool = False
    dummy: bool = False
    instream: list[str] = field(default_factory=list)
    line: int = 0


@dataclass
class Step:
    job: str
    name: str
    file: str
    line: int
    pgm: str | None = None
    proc: str | None = None  # the proc this step came from, if any
    parm: str | None = None
    dds: dict[str, DD] = field(default_factory=dict)
    job_file: str = ""

    @property
    def utility(self) -> str | None:
        return self.pgm if self.pgm in UTILITIES else None

    def where(self) -> str:
        """The step's line; a proc step also names the job that runs it."""

        if self.proc and self.job_file != self.file:
            return f"{self.file}:{self.line} via {self.job_file}"
        return f"{self.file}:{self.line}"


@dataclass
class Job:
    name: str
    file: str
    steps: list[Step] = field(default_factory=list)
    unresolved_procs: list[str] = field(default_factory=list)


@dataclass
class _Statement:
    name: str
    op: str
    operands: str
    line: int
    instream: list[str] = field(default_factory=list)


def _jcl_statements(text: str) -> list[_Statement]:
    statements: list[_Statement] = []
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        raw = lines[i][:72].rstrip()
        i += 1
        if not raw.startswith("//") or raw.startswith("//*"):
            continue
        m = re.match(r"//(\S*)\s+(\S+)\s*(.*)", raw)
        if not m:
            continue
        name, op, rest = m.group(1), m.group(2), m.group(3)
        operands = _operand_text(rest)
        line = i
        while operands.endswith(",") and i < len(lines):
            nxt = lines[i][:72].rstrip()
            if nxt.startswith("//*"):
                i += 1
                continue
            if not nxt.startswith("//"):
                break
            operands += _operand_text(nxt[2:].lstrip())
            i += 1
        st = _Statement(name.upper(), op.upper(), operands, line)
        if op.upper() == "DD" and re.match(r"^(\*|DATA)(,|$)", operands.upper()):
            while i < len(lines) and not lines[i].startswith(("//", "/*")):
                st.instream.append(lines[i][:72].rstrip())
                i += 1
        statements.append(st)
    return statements


def _operand_text(rest: str) -> str:
    """Operands up to the first space outside quotes."""

    out = []
    quoted = False
    for ch in rest:
        if ch == "'":
            quoted = not quoted
        if ch == " " and not quoted:
            break
        out.append(ch)
    return "".join(out)


def split_operands(text: str) -> list[str]:
    parts, depth, quoted, cur = [], 0, False, []
    for ch in text:
        if ch == "'":
            quoted = not quoted
        elif not quoted and ch == "(":
            depth += 1
        elif not quoted and ch == ")":
            depth -= 1
        if ch == "," and depth == 0 and not quoted:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    if cur:
        parts.append("".join(cur))
    return parts


def _keywords(text: str) -> tuple[list[str], dict[str, str]]:
    positional, keywords = [], {}
    for part in split_operands(text):
        if "=" in part and not part.startswith("'"):
            k, v = part.split("=", 1)
            keywords[k.upper()] = v
        else:
            positional.append(part)
    return positional, keywords


def _substitute(text: str, symbols: dict[str, str]) -> str:
    def repl(m: re.Match[str]) -> str:
        name = m.group(1).upper()
        if name not in symbols:
            return m.group(0)
        return symbols[name]

    return re.sub(r"(?<!&)&([A-Za-z#@$][A-Za-z0-9#@$]*)\.?", repl, text)


def _dd(name: str, operands: str, line: int, instream: list[str]) -> DD:
    positional, kw = _keywords(operands)
    dd = DD(name, line=line, instream=instream)
    dd.sysout = "SYSOUT" in kw
    dd.dummy = "DUMMY" in [p.upper() for p in positional] or (
        kw.get("DSN", kw.get("DSNAME", "")).upper() == "NULLFILE"
    )
    dsn = kw.get("DSN") or kw.get("DSNAME")
    if dsn and not dd.dummy:
        dsn = dsn.strip("'").upper()
        m = re.match(r"^([^()]+)(?:\(([^)]*)\))?$", dsn)
        if m:
            dd.dsn = m.group(1)
            inner = m.group(2)
            if inner and re.match(r"^[+-]?\d+$", inner):
                dd.generation = inner
            elif inner:
                dd.member = inner
        else:
            dd.dsn = dsn
    disp = kw.get("DISP", "")
    dd.disp = disp.strip("()").split(",")[0].upper() if disp else ""
    return dd


def _expand_steps(
    statements: list[_Statement],
    job: Job,
    file: str,
    symbols: dict[str, str],
    procs: dict[str, tuple[str, list[_Statement]]],
    depth: int = 0,
    proc_name: str | None = None,
) -> list[Step]:
    steps: list[Step] = []
    overrides: dict[str, dict[str, DD]] = defaultdict(dict)
    current: Step | None = None
    pending_proc: tuple[str, dict[str, str], int] | None = None

    def flush_proc() -> None:
        nonlocal pending_proc
        if pending_proc is None:
            return
        name, params, line = pending_proc
        pending_proc = None
        found = procs.get(name)
        if found is None or depth > 5:
            job.unresolved_procs.append(name)
            return
        proc_file, body = found
        defaults: dict[str, str] = {}
        if body and body[0].op == "PROC":
            defaults = {
                k: v.strip("'") for k, v in _keywords(body[0].operands)[1].items()
            }
            body = body[1:]
        inner_symbols = {**symbols, **defaults, **params}
        inner = _expand_steps(
            body, job, proc_file, inner_symbols, procs, depth + 1, name
        )
        for s in inner:
            for dd_name, dd in overrides.get(s.name, {}).items():
                s.dds[dd_name] = dd
        steps.extend(inner)
        overrides.clear()

    for st in statements:
        if st.op == "SET":
            for k, v in _keywords(st.operands)[1].items():
                symbols[k] = _substitute(v.strip("'"), symbols)
            continue
        if st.op in {
            "PROC",
            "PEND",
            "JOB",
            "JCLLIB",
            "OUTPUT",
            "INCLUDE",
            "IF",
            "ENDIF",
        }:
            continue
        operands = _substitute(st.operands, symbols)
        if st.op == "EXEC":
            flush_proc()
            positional, kw = _keywords(operands)
            if "PGM" in kw:
                current = Step(job.name, st.name, file, st.line, pgm=kw["PGM"].upper())
                current.proc = proc_name
                parm = kw.get("PARM")
                if parm:
                    current.parm = parm.strip("()").strip("'")
                steps.append(current)
            else:
                name = (kw.get("PROC") or (positional[0] if positional else "")).upper()
                params = {
                    k: v.strip("'")
                    for k, v in kw.items()
                    if k not in {"PROC", "COND", "REGION", "TIME", "PARM"}
                }
                pending_proc = (name, params, st.line)
                current = None
            continue
        if st.op == "DD":
            dd_name = st.name
            dd = _dd(dd_name, operands, st.line, st.instream)
            if "." in dd_name:
                step_name, inner_name = dd_name.split(".", 1)
                dd.name = inner_name
                overrides[step_name][inner_name] = dd
            elif current is not None and dd_name:
                current.dds[dd_name] = dd
            elif current is not None and not dd_name and current.dds:
                # A concatenation: keep the first data set of the DD.
                pass
    flush_proc()
    return steps


def read_jcl(source: SourceFile, procs: dict[str, tuple[str, list[_Statement]]]) -> Job:
    statements = _jcl_statements(source.text)
    job_name = next((s.name for s in statements if s.op == "JOB"), source.stem)
    job = Job(job_name, source.rel)
    # In-stream procs: //NAME PROC ... // PEND
    local = dict(procs)
    body: list[_Statement] = []
    k = 0
    while k < len(statements):
        st = statements[k]
        if st.op == "PROC" and st.name:
            end = k + 1
            while end < len(statements) and statements[end].op != "PEND":
                end += 1
            local[st.name] = (source.rel, statements[k:end])
            k = end + 1
            continue
        body.append(st)
        k += 1
    job.steps = _expand_steps(body, job, source.rel, {}, local)
    for step in job.steps:
        step.job_file = source.rel
    return job


def read_proc(source: SourceFile) -> tuple[str, list[_Statement]]:
    return source.rel, _jcl_statements(source.text)


# --------------------------------------------------------------------------
# IDCAMS control statements
# --------------------------------------------------------------------------


@dataclass
class Idcams:
    command: str  # REPRO, DEFINE CLUSTER, DEFINE ALTERNATEINDEX, ...
    params: dict[str, str]
    text: str


def read_idcams(lines: list[str]) -> list[Idcams]:
    text = []
    for raw in lines:
        raw = re.sub(r"/\*.*?\*/", " ", raw[:72])
        text.append(raw.rstrip())
    joined = ""
    for raw in text:
        stripped = raw.rstrip()
        if stripped.endswith("-"):
            joined += stripped[:-1] + " "
        else:
            joined += stripped + "\n"
    commands: list[Idcams] = []
    for chunk in joined.split("\n"):
        words = chunk.split()
        if not words:
            continue
        verb = words[0].upper()
        if verb == "IF" or verb == "SET":
            continue
        command = verb
        if verb == "DEFINE" and len(words) > 1:
            command += " " + words[1].upper().split("(")[0]
        params: dict[str, str] = {}
        for k, v in re.findall(r"([A-Za-z]+)\s*\(\s*([^()]*?)\s*\)", chunk):
            params.setdefault(k.upper(), v.strip().strip("'"))
        commands.append(Idcams(command, params, chunk.strip()))
    return commands


# --------------------------------------------------------------------------
# CICS resource definitions
# --------------------------------------------------------------------------


@dataclass
class CsdEntry:
    kind: str  # PROGRAM, TRANSACTION, FILE, MAPSET, ...
    name: str
    attrs: dict[str, str]
    file: str
    line: int


def read_csd(source: SourceFile) -> list[CsdEntry]:
    entries: list[CsdEntry] = []
    current: CsdEntry | None = None
    for number, raw in enumerate(source.text.splitlines(), 1):
        m = re.match(r"\s*DEFINE\s+(\w+)\((\w+)\)(.*)", raw, re.I)
        if m:
            current = CsdEntry(
                m.group(1).upper(), m.group(2).upper(), {}, source.rel, number
            )
            entries.append(current)
            raw = m.group(3)
        if current is not None:
            for k, v in re.findall(r"(\w+)\(([^)]*)\)", raw):
                current.attrs.setdefault(k.upper(), v.strip().upper())
    return entries


# --------------------------------------------------------------------------
# The estate
# --------------------------------------------------------------------------


@dataclass
class Estate:
    root: Path
    programs: list[Program]
    library: Library
    jobs: list[Job]
    procs: dict[str, tuple[str, list[_Statement]]]
    controls: dict[str, SourceFile]
    csd: list[CsdEntry]
    assembler: dict[str, SourceFile]
    data_files: list[Path]
    program_files: list[SourceFile]
    ddl: list[SourceFile] = field(default_factory=list)
    # The Java sources, whose string literals may name a program: a web
    # application LINKs to one that way (JCICS ``setName``).
    java: list[SourceFile] = field(default_factory=list)
    mapsets: list[SourceFile] = field(default_factory=list)  # BMS macros
    ims: list[SourceFile] = field(default_factory=list)  # DBDs and PSBs

    def program(self, name: str) -> Program | None:
        return next((p for p in self.programs if p.name == name), None)

    @property
    def copybook_dirs(self) -> list[Path]:
        return sorted({f.path.parent for f in self.library.files.values()})

    def data_file(self, dsn: str) -> Path | None:
        for path in self.data_files:
            if path.name.upper() == dsn.upper():
                return path
        return None

    def control_lines(self, dd: DD) -> list[str]:
        """In-stream data, or the library member a DD points at."""

        if dd.instream:
            return dd.instream
        if dd.member and dd.member.upper() in self.controls:
            return self.controls[dd.member.upper()].text.splitlines()
        return []


def _files(root: Path) -> list[Path]:
    return sorted(
        p
        for p in root.rglob("*")
        if p.is_file() and ".git" not in p.relative_to(root).parts
    )


def _names(p: Program, item: str) -> set[str]:
    """What a program can put into ``item``, as patterns: its VALUE, the
    literals MOVEd to it, and the STRINGs into it, where any item stands for
    one or more digits."""

    out = set()
    if (d := p.definition(item)) and d.value and d.value.strip():
        out.add(re.escape(d.value.strip()))
    tokens = _split_divisions(p.tokens).get("PROCEDURE", [])
    for i, t in enumerate(tokens):
        if t.literal or t.text not in {"MOVE", "STRING"}:
            continue
        end = next(
            (k for k in range(i, len(tokens)) if tokens[k].text in {"TO", "INTO"}),
            len(tokens),
        )
        if end + 1 >= len(tokens) or tokens[end + 1].text != item:
            continue
        parts = ""
        taken = True  # the word is what DELIMITED BY is about, or a delimiter
        for word in tokens[i + 1 : end]:
            if word.literal:
                parts += re.escape(word.value.strip())
            elif word.text == "DELIMITED":
                taken = False
            elif word.text in {"SIZE", "SPACE", "SPACES"}:
                taken = True
            elif taken and re.fullmatch(r"[A-Z0-9][A-Z0-9-]*", word.text):
                parts += r"\d+"
        out.add(parts)
    return out - {""}


def _runs(p: Program, transactions: dict[str, str]) -> list[Call]:
    """The programs of the transactions it starts with RUN TRANSID."""

    out = []
    for e in p.execs:
        if (e.kind, e.command) != ("CICS", "RUN") or not (t := e.option("TRANSID")):
            continue
        names = {re.escape(t.value.strip())} if t.literal else _names(p, t.text)
        found = sorted(
            {
                program
                for tran, program in transactions.items()
                if any(re.fullmatch(name, tran) for name in names)
            }
        )
        item = None if t.literal else t.text
        out += [Call(target, "run", e.file, e.line, item) for target in found or [None]]
    return out


def _symbolic_maps(
    paths: list[Path], root: Path, copybooks: list[SourceFile]
) -> list[SourceFile]:
    """The symbolic maps of the mapsets the estate has no copybook for: its
    build makes them."""

    there = {f.stem for f in copybooks}
    out = []
    for p in paths:
        if p.suffix.lower() in MAPSET_SUFFIXES and p.stem.upper() not in there:
            source = _read(p, root)
            with contextlib.suppress(bms.BmsError):  # the COPY stays unresolved
                name, text = bms.symbolic(source.text)
                if name == source.stem:
                    out.append(SourceFile(p, source.rel, text, made=True))
    return out


def _system_copybooks(
    programs: list[SourceFile], copybooks: list[SourceFile]
) -> list[SourceFile]:
    """MQ's copybooks, those the programs COPY and the estate does not hold."""

    asked = {
        name.upper()
        for f in programs
        for name in re.findall(r"\bCOPY\s+['\"]?(CMQ\w+)", f.text, re.I)
    }
    out = []
    for name in sorted(asked - {f.stem for f in copybooks}):
        p = MODELS / f"{name}.cpy"
        if p.is_file():
            text = p.read_text(encoding="latin-1")
            out.append(SourceFile(p, f"cics/{p.name}", text, made=True))
    return out


def load(root: Path) -> Estate:
    root = root.resolve()
    paths = _files(root)

    def suffixed(suffixes: set[str]) -> list[Path]:
        return [p for p in paths if p.suffix.lower() in suffixes]

    copybooks = [_read(p, root) for p in suffixed(COPYBOOK_SUFFIXES)]
    program_files = [_read(p, root) for p in suffixed(PROGRAM_SUFFIXES)]
    made = _symbolic_maps(paths, root, copybooks)
    made += _system_copybooks(program_files, copybooks)
    library = Library(copybooks + made)
    programs = [read_program(f, library) for f in program_files]
    procs = {}
    for p in suffixed(PROC_SUFFIXES):
        source = _read(p, root)
        procs[source.stem] = read_proc(source)
    jobs = [read_jcl(_read(p, root), procs) for p in suffixed(JCL_SUFFIXES)]
    controls = {s.stem: s for s in (_read(p, root) for p in suffixed(CONTROL_SUFFIXES))}
    csd = [e for p in suffixed(CSD_SUFFIXES) for e in read_csd(_read(p, root))]
    assembler = {
        s.stem: s for s in (_read(p, root) for p in suffixed(ASSEMBLER_SUFFIXES))
    }
    transactions = {
        e.name: e.attrs["PROGRAM"]
        for e in csd
        if e.kind == "TRANSACTION" and "PROGRAM" in e.attrs
    }
    for read in programs:
        read.calls += _runs(read, transactions)
    data_files = [
        p
        for p in paths
        if any(part.lower() == "data" for part in p.relative_to(root).parts[:-1])
        and p.suffix.lower() not in _NOT_DATA
        and p.suffix.lower() not in PROGRAM_SUFFIXES | COPYBOOK_SUFFIXES
    ]
    return Estate(
        root,
        programs,
        library,
        jobs,
        procs,
        controls,
        csd,
        assembler,
        data_files,
        program_files,
        [_read(p, root) for p in suffixed(DDL_SUFFIXES)],
        [_read(p, root) for p in suffixed({".java"})],
        [_read(p, root) for p in suffixed(MAPSET_SUFFIXES)],
        [_read(p, root) for p in suffixed(IMS_SUFFIXES)],
    )
