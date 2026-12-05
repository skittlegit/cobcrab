"""What cobc says about a program: its listing with symbols and cross-reference.

``cobc -t <file> -X -ftsymbols`` writes a listing whose symbol table gives
every data item's size, type, level and picture, and whose cross-reference
gives every data item's and paragraph's defining line and referencing lines.
This module runs it and parses it. It is the authority for "is this item
ever used"; the estate scanner's own reading is cross-checked against it.
"""

from __future__ import annotations

import re
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

from . import cobc

_SYMBOL = re.compile(
    r"^(?P<size>\d+)?\s+(?P<type>[A-Z][A-Z-]*)\s+(?:(?P<level>\d\d)\s+)?"
    r"(?P<name>[^\s,]+)(?:,\s*REDEFINES\s+(?P<redefines>\S+))?"
    r"(?:\s+(?P<picture>\S.*?))?\s*$"
)
_XREF = re.compile(r"^(?P<name>\S+)\s+(?P<defined>\d+)\s*(?P<rest>.*)$")
_LABEL = re.compile(
    r"^(?P<kind>[EPS]) (?P<name>\S+)\s+(?P<defined>\d+)\s*(?P<rest>.*)$"
)
_EXTERNAL = re.compile(
    r"^(?P<kind>[A-Z]) (?P<name>\S+)\s+(?P<type>[A-Z]+)\s*(?P<rest>.*)$"
)
_HEADERS = {
    "SIZE": "symbols",
    "NAME": "xref",
    "LABEL": "labels",
    "FUNCTION": "externals",
}


@dataclass
class Symbol:
    name: str
    type: str  # GROUP, NUMERIC, ALPHANUMERIC, FILE, CONDITIONAL, ...
    level: int | None
    size: int | None
    picture: str
    section: str
    redefines: str | None = None
    defined: int = 0  # filled from the cross-reference
    refs: list[int] = field(default_factory=list)
    modified: list[int] = field(default_factory=list)
    status: str = ""  # referenced, not referenced, referenced by parent, ...

    @property
    def referenced(self) -> bool:
        return self.status != "not referenced"


@dataclass
class Label:
    kind: str  # E entry, S section, P paragraph
    name: str
    defined: int
    refs: list[int]


@dataclass
class Listing:
    symbols: list[Symbol]
    labels: list[Label]
    externals: dict[str, list[int]]
    warnings: list[str]


def _references(rest: str) -> tuple[list[int], list[int]]:
    refs, modified = [], []
    for word in rest.split():
        m = re.fullmatch(r"(\*)?(\d+)", word)
        if m:
            refs.append(int(m.group(2)))
            if m.group(1):
                modified.append(int(m.group(2)))
    return refs, modified


def parse(text: str) -> Listing:
    symbols: list[Symbol] = []
    xref: list[tuple[str, int, str]] = []
    labels: list[Label] = []
    externals: dict[str, list[int]] = {}
    mode = None
    section = "FILE"
    last: list | None = None  # the entry continuation lines extend
    for raw in text.splitlines():
        line = raw.rstrip()
        if not line or line.startswith("GnuCOBOL ") or line.startswith("LINE "):
            if line.startswith("LINE "):
                mode = "source"
            continue
        first = line.split()[0]
        if first in _HEADERS and line.split()[1:2] in (
            ["TYPE"],
            ["DEFINED"],
        ):
            mode = _HEADERS[first]
            continue
        if re.match(r"^\d+ (warnings?|errors?) in compilation group", line):
            mode = None
            continue
        if mode == "symbols":
            m = re.match(r"^\s+(\S+(?: \S+)?) SECTION$", line)
            if m:
                section = m.group(1)
                continue
            m = _SYMBOL.match(line)
            if m:
                symbols.append(
                    Symbol(
                        m.group("name"),
                        m.group("type"),
                        int(m.group("level")) if m.group("level") else None,
                        int(m.group("size")) if m.group("size") else None,
                        (m.group("picture") or "").strip(),
                        section,
                        m.group("redefines"),
                    )
                )
        elif mode == "xref":
            if line.startswith(" "):
                if last is not None:
                    last[2] += " " + line
                continue
            m = _XREF.match(line)
            if m:
                last = [m.group("name"), int(m.group("defined")), m.group("rest")]
                xref.append(last)  # type: ignore[arg-type]
        elif mode == "labels":
            if line.startswith(" "):
                if labels:
                    labels[-1].refs.extend(_references(line)[0])
                continue
            m = _LABEL.match(line)
            if m:
                labels.append(
                    Label(
                        m.group("kind"),
                        m.group("name"),
                        int(m.group("defined")),
                        _references(m.group("rest"))[0],
                    )
                )
        elif mode == "externals":
            if line.startswith(" "):
                continue
            m = _EXTERNAL.match(line)
            if m:
                externals[m.group("name")] = _references(m.group("rest"))[0]

    # The cross-reference lists the symbol table's items in order: every
    # named item, and a FILLER only when it has a condition name under it.
    pairs = []
    j = 0
    for symbol in symbols:
        if j < len(xref) and xref[j][0] == symbol.name:
            pairs.append((symbol, xref[j]))
            j += 1
        elif symbol.name != "FILLER":
            got = xref[j][0] if j < len(xref) else "nothing"
            raise ValueError(f"listing: symbol {symbol.name} against xref {got}")
    if j != len(xref):
        raise ValueError(f"listing: {len(xref) - j} cross-reference entries left over")
    for symbol, (_name, defined, rest) in pairs:
        symbol.defined = defined
        symbol.refs, symbol.modified = _references(rest)
        words = rest.split()
        if "not referenced" in rest:
            symbol.status = "not referenced"
        elif "referenced by" in rest:
            symbol.status = rest[rest.index("referenced by") :].split()[2]
            symbol.status = "referenced by " + symbol.status
        elif words:
            symbol.status = "referenced"
        else:
            symbol.status = "not referenced"
    return Listing(symbols, labels, externals, [])


@dataclass
class Compiled:
    ok: bool
    listing: Listing | None
    errors: list[str]
    flags: tuple[str, ...]


def compile_listing(
    source: Path, copy_dirs: list[Path], flags: tuple[str, ...] = ()
) -> Compiled:
    """Syntax-check ``source`` under ``-std=ibm`` and parse its listing."""

    with tempfile.TemporaryDirectory(prefix="listing_") as name:
        out = Path(name) / "program.lst"
        command = [
            cobc.find_cobc(),
            f"-std={cobc.STD}",
            "-fsyntax-only",
            *flags,
            "-t",
            str(out),
            "-X",
            "-ftsymbols",
            "-fno-ttimestamp",
        ]
        for d in copy_dirs:
            command += ["-I", str(d)]
        command.append(str(source))
        run = subprocess.run(command, capture_output=True, text=True, timeout=300)
        messages = [m for m in run.stderr.splitlines() if m.strip()]
        errors = [m for m in messages if ": error:" in m]
        warnings = [m for m in messages if ": warning:" in m]
        if run.returncode != 0:
            return Compiled(False, None, errors or messages[:5], flags)
        listing = parse(out.read_text(encoding="latin-1"))
        listing.warnings = warnings
        return Compiled(True, listing, [], flags)
