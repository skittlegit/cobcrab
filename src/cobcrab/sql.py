"""X9: EXEC SQL under the oracle.

GnuCOBOL cannot compile ``EXEC SQL``. This module does what Db2's
precompiler does, for a model of Db2 (``rust/cobol-sql``) instead of Db2:

- ``INCLUDE x`` becomes ``COPY x`` (SQLCA is ``sql/SQLCA.cpy``), and a
  DECLARE of a table or a cursor goes away;
- every other statement becomes ``CALL 'SQLCALL' USING SQLCA BY CONTENT
  '<id>' BY REFERENCE <host variables>``, on the same source lines, so
  every line keeps its number. The statement itself, a ``?`` for each host
  variable, and the host variables' types go to the statement table
  (``SQL.TAB``). OPEN gets its cursor's query from its DECLARE;
- a copybook with EXEC SQL in it (a DCLGEN member, shared paragraphs) is
  translated the same way;
- a CALL that names DSNTIAC through an item becomes a CALL of the literal,
  which the linker needs.

The CALL returns 0, so RETURN-CODE is 0 after each statement. Programmers
report the same of Db2's interface on z/OS; IBM's manuals do not say.

The tables come from the estate's DDL (``CREATE TABLE``, ``ALTER TABLE ...
FOREIGN KEY``). A table's image is its rows in key order, each as its DCLGEN
declaration holds it (``Table.layout``), so that everything that makes,
changes and compares the records of a file does so for a table too.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from . import copybook, estate
from .copybook import Item, Layout

SQL = Path(__file__).resolve().parents[2] / "sql"  # SQLCA
MAX_HOSTS = 32  # SQLCALL's host variables
DUMMY = "SYSIBM.SYSDUMMY1"  # a table of one row, Db2's own
KINDS = (["CICS"], ["CICS", "SQL"])  # what the CICS model runs
# How cobc takes what is translated: columns 8 to 250, DCLGEN members too.
FLAGS = ("-fformat=variable", "-ext", "dcl")

_VERBS = {"SELECT", "INSERT", "UPDATE", "DELETE", "OPEN", "FETCH", "CLOSE"}
_VERBS |= {"COMMIT", "ROLLBACK"}
_FUNCTIONS = {"COUNT", "TRIM", "TIMESTAMP_FORMAT"}
_NOT_MODELLED = {"JOIN", "GROUP", "HAVING", "UNION", "BETWEEN", "IN", "EXISTS"}
_NOT_MODELLED |= {
    "DISTINCT",
    "WITH",
    "CURRENT_TIMESTAMP",
    "CASE",
    "ESCAPE",
    "INDICATOR",
}


class SqlError(ValueError):
    pass


# --------------------------------------------------------------------------
# tables
# --------------------------------------------------------------------------


@dataclass
class Column:
    name: str
    type: str  # as the model reads it: CHAR 2, DECIMAL 12 2, ...
    nullable: bool = True


@dataclass
class Table:
    name: str  # with its schema
    columns: list[Column]
    key: list[str]
    # (name, columns, parent table, its columns)
    foreign: list[tuple[str, list[str], str, list[str]]] = field(default_factory=list)
    where: str = ""

    @property
    def short(self) -> str:
        """What it is called without its schema: its image's name."""

        return self.name.rpartition(".")[2]

    @property
    def layout(self) -> Layout:
        lines = [f"       01  {_cobol(self.short)}."]
        for c in self.columns:
            words, name = c.type.split(), _cobol(c.name)
            if words[0] == "VARCHAR":
                lines += [
                    f"           10  {name}.",
                    f"               49  {name}-LEN PIC S9(4) COMP.",
                    f"               49  {name}-TEXT PIC X({words[1]}).",
                ]
            else:
                lines.append(f"           10  {name} {_picture(words)}.")
        (layout,) = copybook.parse_all("\n".join(lines) + "\n", self.where)
        return layout

    @property
    def key_span(self) -> tuple[int, int]:
        """Where its rows' key is in its image's records, and how long; a
        table without one has none, and may have two rows alike."""

        if not self.key:
            return 0, 0
        names = [c.name for c in self.columns]
        first = names.index(self.key[0])
        if names[first : first + len(self.key)] != self.key:
            raise SqlError(f"{self.name}: its key's columns are not side by side")
        spans = {x.base: x for x in self.layout.fields()}
        start, last = spans[_cobol(self.key[0])], spans[_cobol(self.key[-1])]
        return start.offset, last.offset + last.length - start.offset

    def definition(self, image: str) -> str:
        """What ``cobol_sql::Db::parse`` reads; ``image``: "-" if stopped."""

        lines = [f"table {self.name} {image}"]
        for c in self.columns:
            how = "null" if c.nullable else "required"
            how = "key" if c.name in self.key else how
            lines.append(f"column {c.name} {c.type} {how}")
        for name, columns, parent, parents in self.foreign:
            lines.append(
                f"foreign {name} {','.join(columns)} {parent} {','.join(parents)}"
            )
        return "\n".join(lines) + "\n"


def _cobol(name: str) -> str:
    return name.replace("_", "-")


def _picture(words: list[str]) -> str:
    if words[0] == "DECIMAL":
        whole, scale = int(words[1]) - int(words[2]), int(words[2])
        return f"PIC S9({whole})" + (f"V9({scale})" if scale else "") + " COMP-3"
    fixed = {
        "SMALLINT": "PIC S9(4) COMP",
        "INTEGER": "PIC S9(9) COMP",
        "DATE": "PIC X(10)",
        "TIMESTAMP": "PIC X(26)",
    }
    return fixed.get(words[0]) or f"PIC X({words[1]})"


def _split(text: str) -> list[str]:
    """At the commas outside parentheses."""

    out, depth = [""], 0
    for c in text:
        depth += (c == "(") - (c == ")")
        if c == "," and depth == 0:
            out.append("")
        else:
            out[-1] += c
    return [" ".join(part.split()) for part in out]


def _type(text: str) -> str:
    m = re.match(r"(\w+)(?: ?\( ?(\d+)(?: ?, ?(\d+))? ?\))?", text)
    kind = m[1] if m else ""
    kind = {"DEC": "DECIMAL", "INT": "INTEGER", "CHARACTER": "CHAR"}.get(kind, kind)
    if m and kind in {"CHAR", "VARCHAR"}:
        return f"{kind} {int(m[2] or 1)}"
    if m and kind == "DECIMAL":
        return f"{kind} {int(m[2] or 5)} {int(m[3] or 0)}"
    if m and kind in {"SMALLINT", "INTEGER", "DATE", "TIMESTAMP"}:
        return kind
    raise SqlError(f"column type {text}")


_FOREIGN = re.compile(
    r"FOREIGN KEY ?([\w-]+)? ?\(([^)]*)\) ?REFERENCES ([\w.]+) ?\(([^)]*)\)"
    r"(?: ON DELETE (\w+(?: ACTION| NULL)?))?"
)


def _foreign(text: str, table: str) -> tuple[str, list[str], str, list[str]]:
    m = _FOREIGN.search(text)
    if m is None or (m[5] or "RESTRICT") not in {"RESTRICT", "NO ACTION"}:
        raise SqlError(f"{table}: {text}")
    columns, parents = _split(m[2]), _split(m[4])
    # Db2 names a key that has no name after its first column.
    return m[1] or columns[0], columns, m[3], parents


def _tables(text: str, where: str) -> dict[str, Table]:
    out: dict[str, Table] = {}
    text = re.sub(r"--.*|/\*.*?\*/", " ", text, flags=re.S if "/*" in text else 0)
    for statement in text.upper().split(";"):
        s = " ".join(statement.split())
        if m := re.search(r"\bCREATE TABLE ([\w.]+) ?\((.*)\)", s):
            table = Table(m[1], [], [], where=where)
            for part in _split(m[2]):
                if k := re.match(r"PRIMARY KEY ?\((.*)\)", part):
                    table.key = _split(k[1])
                elif part.startswith(("FOREIGN KEY", "CONSTRAINT")):
                    table.foreign.append(_foreign(part, table.name))
                else:
                    name, _, rest = part.partition(" ")
                    table.columns.append(
                        Column(name, _type(rest), "NOT NULL" not in rest)
                    )
            out[table.name] = table
        elif m := re.search(r"\bALTER TABLE ([\w.]+) .*FOREIGN KEY", s):
            if m[1] in out:
                out[m[1]].foreign.append(_foreign(s, m[1]))
    return out


_UNIQUE = re.compile(r"\bCREATE UNIQUE INDEX [\w.]+ ON ([\w.]+) ?\(([^)]*)\)")


def _unique(text: str) -> list[tuple[str, list[str]]]:
    """The unique indexes: their tables, and their columns."""

    found = _UNIQUE.findall(" ".join(text.upper().split()))
    return [(m[0], [c.split(" ")[0] for c in _split(m[1])]) for m in found]


def _statements(scanned: estate.Estate) -> list[tuple[str, str]]:
    """Every member that may define tables, and where it is: DDL members,
    control statements, and those in a job's stream."""

    out = [(f.text, f.rel) for f in [*scanned.ddl, *scanned.controls.values()]]
    for job in scanned.jobs:
        for step in job.steps:
            for dd in step.dds.values():
                if dd.instream:
                    out.append(("\n".join(dd.instream), f"{step.file}:{step.line}"))
    return [(_uncommented(text), where) for text, where in out]


def tables(scanned: estate.Estate) -> dict[str, Table]:
    """The estate's tables by name: from its DDL members, else from the
    control statements a job gives Db2. A table without a primary key has
    that of a unique index, which keeps its rows apart as one would."""

    out: dict[str, Table] = {}
    found = _statements(scanned)
    for text, where in found:
        if "CREATE TABLE" in text.upper():
            for name, table in _tables(text, where).items():
                out.setdefault(name, table)
    for text, _ in found:
        for name, columns in _unique(text):
            if name in out and not out[name].key:
                out[name].key = columns
    return out


def _uncommented(text: str) -> str:
    """Columns 1 to 72, comments blank."""

    lines = (line[:72] for line in text.splitlines())
    return "\n".join(re.sub(r"--.*|/\*.*\*/", "", line) for line in lines)


def valid(found: list[Table], images: dict[str, bytes]) -> dict[str, bytes]:
    """``images`` with every table's image (by its short name) one that Db2
    could hold: whole values, one row a key, in key order, and a parent for
    each foreign key."""

    out = dict(images)
    order = sorted(found, key=lambda t: len(t.foreign))  # parents first
    for table in order:
        if table.short not in out:
            continue
        layout = table.layout
        spans = {x.base: x for x in layout.fields()}
        rows: dict[bytes, bytes] = {}
        data = out[table.short]
        for n, at in enumerate(range(0, len(data), layout.length)):
            row = bytearray(data[at : at + layout.length])
            for c in table.columns:
                x = spans[_cobol(c.name)]
                here = slice(x.offset, x.offset + x.length)
                row[here] = _value(c.type, bytes(row[here]))
            for _, columns, parent, parents in table.foreign:
                _follow(row, n, spans, columns, parents, order, parent, out)
            start, length = table.key_span
            key = bytes(row[start : start + length]) or n.to_bytes(8, "big")
            rows.setdefault(key, bytes(row))
        out[table.short] = b"".join(rows[k] for k in sorted(rows))
    return out


def _follow(row, n, spans, columns, parents, found, parent, images) -> None:
    """Point a row whose parent is not there at one that is."""

    table = next(t for t in found if t.name == parent)
    layout = table.layout
    theirs = {x.base: x for x in layout.fields()}
    data = images.get(table.short, b"")
    keys = []
    for at in range(0, len(data), layout.length):
        x = [theirs[_cobol(p)] for p in parents]
        keys.append([data[at + f.offset : at + f.offset + f.length] for f in x])
    mine = [spans[_cobol(c)] for c in columns]
    if not keys or [bytes(row[f.offset : f.offset + f.length]) for f in mine] in keys:
        return  # with no parent at all there is no row to keep: see below
    for f, value in zip(mine, keys[n % len(keys)], strict=True):
        row[f.offset : f.offset + f.length] = value


def _value(type_: str, data: bytes) -> bytes:
    words = type_.split()
    if words[0] == "VARCHAR":
        length, text = int.from_bytes(data[:2], "big"), data[2:]
        if length > len(text):
            length = len(text.rstrip(b" \0"))
        return length.to_bytes(2, "big") + text[:length].ljust(len(text))
    if words[0] == "DECIMAL":
        digits = data.hex()
        if not digits[:-1].isdigit() or digits[-1] not in "abcdef":
            return bytes(len(data) - 1) + b"\x0c"
    if words[0] in {"DATE", "TIMESTAMP"}:
        form = b"2022-07-19-01.02.03.000000"[: len(data)]
        shape = re.sub(rb"\d", rb"\\d", re.sub(rb"([-.])", rb"[\1]", form))
        return data if re.fullmatch(shape, data) else form
    return data


# --------------------------------------------------------------------------
# the translator
# --------------------------------------------------------------------------


@dataclass
class Statement:
    ident: str
    text: str  # a ? for each host variable
    hosts: list[str]  # the items it reads
    into: list[str]  # the items it sets
    file: str
    line: int


@dataclass
class Prepared:
    """A program without its EXEC SQL, and what runs it."""

    source: str  # in cobc's variable format, columns past 72 blank
    copybooks: dict[str, str]  # file name -> text, those translated
    statements: list[Statement]
    types: dict[str, str]  # host variable -> its type
    tables: list[Table]  # those it uses, and those a change of them checks

    @property
    def table(self) -> list[str]:
        """Its lines of ``SQL.TAB``."""

        def types(names: list[str]) -> str:
            return ";".join(self.types[n] for n in names)

        return [
            "\t".join([s.ident, s.text, types(s.hosts), types(s.into)])
            for s in self.statements
        ]


def host_types(records) -> dict[str, str]:
    """Every item a host variable can be, and its SQL type."""

    out: dict[str, str] = {}
    stack: list[Item] = [r.layout.root for r in records if r.layout]
    while stack:
        item = stack.pop()
        stack.extend(item.children)
        length = item.pic.int_digits + item.pic.scale if item.pic else 0
        kids = item.children
        if len(kids) == 2 and [k.level for k in kids] == [49, 49]:
            out.setdefault(item.name, f"VARCHAR {kids[1].length}")
        elif item.pic is None and not kids:
            out.setdefault(item.name, f"CHAR {item.length}")
        elif item.pic and item.pic.usage == "comp-3":
            out.setdefault(item.name, f"DECIMAL {length} {item.pic.scale}")
        elif item.pic and item.pic.usage == "comp" and item.length in {2, 4}:
            kind = {2: "SMALLINT", 4: "INTEGER"}[item.length]
            out.setdefault(item.name, kind)
    return out


_HOST = r":\s*([A-Z0-9][A-Z0-9-]*)"
_HOSTS = rf"{_HOST}(?:\s*,\s*{_HOST})*"
_PARTS = re.compile(rf"('(?:[^']|'')*')|{_HOST}|(\s+)")


def _plain(text: str) -> str:
    """Upper case and single blanks, outside strings."""

    parts = re.split(r"('(?:[^']|'')*')", text)
    return "".join(
        p if n % 2 else re.sub(r"\s+", " ", p.upper()) for n, p in enumerate(parts)
    ).strip()


def _marked(text: str) -> tuple[str, list[str]]:
    """``text`` with a ? for each host variable, and their names."""

    hosts: list[str] = []

    def mark(m: re.Match[str]) -> str:
        if m[2] is None:
            return m[0]
        hosts.append(m[2])
        return "?"

    return _PARTS.sub(mark, text), hosts


def _read(text: str, cursors: dict[str, str]) -> tuple[str, list[str], list[str]]:
    """One statement for the model: its text, and its host variables."""

    verb = text.partition(" ")[0]
    if verb not in _VERBS:
        raise SqlError(f"EXEC SQL {verb}")
    into: list[str] = []
    if verb in {"SELECT", "FETCH"}:
        m = re.search(rf"\bINTO ?({_HOSTS}) ?", text)
        if m is None:
            raise SqlError(f"{verb} without INTO")
        into = re.findall(_HOST, m[1])
        if text[m.end() :].startswith(":"):
            raise SqlError(f"{verb} with an indicator")
        text = (text[: m.start()] + text[m.end() :]).strip()
    if verb == "OPEN":
        name = text.split(" ")[1]
        if name not in cursors:
            raise SqlError(f"OPEN {name}: no DECLARE CURSOR")
        text = f"OPEN {name} FOR {cursors[name]}"
    # What changes nothing here: every cursor is read only, or not used to
    # change a row; WORK is a word COMMIT may have.
    text = re.sub(r" FOR (?:FETCH|READ) ONLY$", "", text)
    text = re.sub(r"^(COMMIT|ROLLBACK) WORK$", r"\1", text)
    text = re.sub(r"^FETCH (?:NEXT )?FROM ", "FETCH ", text)
    text, hosts = _marked(text)
    words = set(re.findall(r"[A-Z][A-Z0-9_]*", re.sub(r"'[^']*'", "", text)))
    called = set(re.findall(r"\b([A-Z][A-Z0-9_]*) ?\(", re.sub(r"'[^']*'", "", text)))
    called -= {"AND", "OR", "NOT", "WHERE", "VALUES"}
    if verb == "INSERT":
        called -= {text.split(" ")[2].rpartition(".")[2]}
    unknown = sorted(words & _NOT_MODELLED | called - _FUNCTIONS)
    # An indicator follows its host variable with no comma between.
    if unknown or re.search(r":|\? ?\?", re.sub(r"'[^']*'", "", text)):
        raise SqlError(f"{verb} with {', '.join(unknown) or 'an indicator'}")
    return text, hosts, into


_SQLDA = re.compile(r"\b(?:SQLDA|SQLDAID|SQLDABC|SQLN|SQLD|SQLVAR)\b", re.I)
_CURSOR = re.compile(r"DECLARE ([A-Z0-9-]+) CURSOR FOR (SELECT .*)")


def _translate(
    member: str, file: str, text: str, cursors: dict[str, str]
) -> tuple[str, list[Statement]]:
    """One source file (columns past 72 already blank)."""

    from . import cics

    lines = text.splitlines()
    out: list[Statement] = []
    procedure = next(
        (
            n
            for n, line in enumerate(lines)
            if re.search(r"\bPROCEDURE\s+DIVISION\b", line)
            and not cics._is_comment(line)
        ),
        None,
    )
    for b in cics.blocks(lines, "SQL"):
        statement = _plain(b.text)
        if m := re.match(r"INCLUDE ([A-Z0-9]+)$", statement):
            if b.suffix.strip() == ".":
                b.suffix = ""
            call = f"COPY {m[1]}."
            if m[1] == "SQLDA":  # for dynamic SQL, which is not modelled
                if len(_SQLDA.findall(text)) > 1:
                    raise SqlError(f"{file}:{b.first + 1}: a use of SQLDA")
                call = ""
        elif re.match(r"DECLARE .* TABLE\b", statement) or _CURSOR.match(statement):
            here = procedure is not None and b.first > procedure
            call = "CONTINUE" if here else ""
            if not here and b.suffix.strip() == ".":
                b.suffix = ""
        else:
            ident = f"{member:<8.8}{len(out) + 1:04d}"
            try:
                marked, hosts, into = _read(statement, cursors)
            except SqlError as error:
                raise SqlError(f"{file}:{b.first + 1}: {error}") from None
            if len(hosts) + len(into) > MAX_HOSTS:
                raise SqlError(f"{file}:{b.first + 1}: more than {MAX_HOSTS} hosts")
            out.append(Statement(ident, marked, hosts, into, file, b.first + 1))
            call = f"CALL 'SQLCALL' USING SQLCA BY CONTENT '{ident}'"
            if hosts or into:
                call += " BY REFERENCE " + " ".join(hosts + into)
        cics._place(lines, b, call)
    return "\n".join(lines) + "\n", out


def uses(p: estate.Program) -> bool:
    return "SQL" in p.kinds


def prepare(scanned: estate.Estate, p: estate.Program) -> Prepared:
    """Raises SqlError for SQL the model does not take."""

    from . import cics, program

    texts = {p.source.rel: p.source.text}
    for c in p.copies:
        if c.resolved and c.resolved not in texts:
            texts[c.resolved] = scanned.library.files[c.name].text
    texts = {
        rel: cics.strip_columns(text)
        for rel, text in texts.items()
        if rel == p.source.rel or re.search(r"\bEXEC\s+SQL\b", text, re.I)
    }
    cursors: dict[str, str] = {}
    for text in texts.values():
        for b in cics.blocks(text.splitlines(), "SQL"):
            if m := _CURSOR.match(_plain(b.text)):
                cursors[m[1]] = m[2]
    translated: dict[str, str] = {}
    statements: list[Statement] = []
    for rel, text in texts.items():
        done, found = _translate(Path(rel).stem.upper(), rel, text, cursors)
        translated[rel] = done
        statements += found
    source = translated.pop(p.source.rel)
    for call in p.calls:
        if call.target == "DSNTIAC" and call.identifier:
            literal = re.compile(rf"\bCALL\s+{re.escape(call.identifier)}(?![\w-])")
            source = literal.sub("CALL 'DSNTIAC'", source)
            translated = {
                rel: literal.sub("CALL 'DSNTIAC'", text)
                for rel, text in translated.items()
            }
    types = host_types(program._records(p)[0])
    for s in statements:
        for name in s.hosts + s.into:
            if name not in types:
                raise SqlError(f"{s.file}:{s.line}: no host variable {name}")
    known = tables(scanned)
    for s in statements:
        s.text = _TABLE.sub(lambda m: m[1] + _qualified(m[2], known), s.text)
    return Prepared(
        source,
        {Path(rel).name: text for rel, text in translated.items()},
        statements,
        types,
        _used(known, statements),
    )


def definitions(found: list[Table]) -> str:
    """The tables for ``cobol_sql::Database``: each a file of its rows, by
    its short name."""

    return "".join(t.definition(t.short) for t in found)


_TABLE = re.compile(r"\b(FROM |INSERT INTO |^UPDATE )([\w.]+)")


def _qualified(name: str, known: dict[str, Table]) -> str:
    """A table's whole name: one without its schema gets it from the BIND's
    QUALIFIER, here from the one table called that."""

    found = [t.name for t in known.values() if t.short == name]
    return found[0] if "." not in name and len(found) == 1 else name


def _used(known: dict[str, Table], statements: list[Statement]) -> list[Table]:
    """The tables the statements name, those with a foreign key to one, and
    the parents of any."""

    names: list[str] = []
    for s in statements:
        for _, name in _TABLE.findall(s.text):
            if name != DUMMY and name not in names:
                names.append(name)
                if name not in known:
                    raise SqlError(f"{s.file}:{s.line}: no CREATE TABLE {name}")
    for t in known.values():
        if t.name not in names and any(f[2] in names for f in t.foreign):
            names.append(t.name)
    for name in names:
        names += [f[2] for f in known[name].foreign if f[2] not in names]
    return [known[name] for name in names]


def source_files(p: Prepared, name: str, dirs: list[Path], work: Path) -> Path:
    """The translated source and every copybook it may COPY, under ``work``,
    for cobc with ``FLAGS`` and ``-I <work>/copy``: the source, in a folder
    of its own, or cobc would take it for a copybook of its name."""

    from . import cics

    copies = work / "copy"
    copies.mkdir(parents=True, exist_ok=True)
    for f in (f for d in reversed(dirs) for f in d.iterdir() if f.is_file()):
        text = cics.strip_columns(f.read_text(encoding="latin-1"))
        (copies / f.name).write_text(text, encoding="latin-1", newline="\n")
    copybook_files(p, copies)
    source = work / "cbl" / f"{name}.cbl"
    source.parent.mkdir(exist_ok=True)
    source.write_text(p.source, encoding="latin-1", newline="\n")
    return source


def copybook_files(p: Prepared, copies: Path) -> None:
    """The copybooks translated, and SQLCA, into the directory a build
    COPYs from."""

    for name, text in p.copybooks.items():
        (copies / name).write_text(text, encoding="latin-1", newline="\n")
    for f in SQL.glob("*.cpy"):
        (copies / f.name).write_text(f.read_text(encoding="ascii"), encoding="ascii")
