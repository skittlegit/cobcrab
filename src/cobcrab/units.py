"""X2: unit classes of numeric items, from how an estate's programs use them.

Two numeric items are in one unit class when a program
- MOVEs one to the other;
- names both in one ADD or SUBTRACT (GIVING included);
- COMPUTEs one as a sum or difference of terms where the other is a term,
  alone or scaled by literals (``X / 1200``). A product or quotient of two
  items is a new unit and links nothing (``BAL * RATE``);
- compares one with the other (IF, UNTIL, WHEN).

Literals and figurative constants link nothing. Every numeric item a
program uses in one of these ways is in some class, alone if nothing links
it (CBACT04C's DIS-INT-RATE is only ever multiplied).

The classes are taken over the whole estate. An item of a copybook is one
item in every program that copies it, so one program's postings and
another's interest put their balances in one class.

A class is named after its most linked member. The scaffold generates a
Rust newtype per class (``units.rs``) with typed accessors on the records,
so a port that adds, compares or moves across classes does not compile.
Nothing here knows what a unit *means*: the classes are what the code
does, not money or days.

    python -m cobcrab.units carddemo      # the estate's classes
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from . import estate, program
from .estate import Token
from .program import ProgramSpec

_NAME = re.compile(r"[A-Z0-9][A-Z0-9-]*")
_NUMBER = re.compile(r"[+-]?\d*\.?\d+")
_STOP = estate._VERBS | {
    ".",
    "ELSE",
    "WHEN",
    "ON",
    "NOT",
    "SIZE",
    "THEN",
    "OTHERWISE",
    "END-ADD",
    "END-SUBTRACT",
    "END-COMPUTE",
    "END-IF",
    "END-EVALUATE",
    "END-PERFORM",
}
_WORDS = {"TO", "FROM", "GIVING", "BY", "INTO", "ROUNDED", "OF", "IN", "=", "EQUAL"}
_FIGURATIVE = {"ZERO", "ZEROS", "ZEROES", "SPACE", "SPACES", "HIGH-VALUES"}
_FIGURATIVE |= {"LOW-VALUES", "HIGH-VALUE", "LOW-VALUE", "QUOTE", "QUOTES", "ALL"}
_RELATIONS = {">", "<", "=", "GREATER", "LESS", "EQUAL"}
_CONDITION_STARTS = {"IF", "UNTIL", "WHEN", "AND", "OR", "NOT", "("}
_ARITHMETIC = {"+", "-", "*", "/", "**"}


@dataclass(frozen=True, order=True)
class Item:
    """A numeric data item: where its record's 01 is, its entry's line."""

    file: str
    line: int
    name: str

    def __str__(self) -> str:
        return f"{self.name} ({self.file}:{self.line})"


@dataclass(frozen=True)
class Link:
    a: Item
    b: Item
    where: str  # the statement's file:line
    how: str  # MOVE, ADD, SUBTRACT, COMPUTE or a comparison


@dataclass
class UnitClass:
    name: str  # the member it is named after
    items: list[Item]
    links: list[Link] = field(default_factory=list)


def _items(spec: ProgramSpec) -> dict[str, list[tuple[str, set[str], Item]]]:
    """Numeric items by name: (record, the names it contains, item)."""

    out: dict[str, list[tuple[str, set[str], Item]]] = defaultdict(list)
    for r in spec.records:
        if r.layout is None:
            continue
        fields = r.layout.fields()
        names = {f.base for f in fields}
        seen: set[str] = set()
        for f in fields:
            if f.kind != "numeric" or f.pic is None or f.base in seen:
                continue
            seen.add(f.base)
            out[f.base].append((r.name, names, Item(r.file, f.line, f.base)))
    return out


class _Program:
    """One program's statements, read for links."""

    def __init__(self, spec: ProgramSpec, procedure: list[Token]):
        self.spec = spec
        self.tokens = procedure
        self.items = _items(spec)
        self.links: list[Link] = []
        self.used: set[Item] = set()

    def text(self, i: int) -> str:
        if 0 <= i < len(self.tokens) and not self.tokens[i].literal:
            return self.tokens[i].text
        return ""

    def where(self, i: int) -> str:
        t = self.tokens[i]
        return f"{t.file}:{t.line}"

    def resolve(self, name: str, qualifier: str | None) -> Item | None:
        found = {
            item
            for record, names, item in self.items.get(name, [])
            if qualifier is None or qualifier == record or qualifier in names
        }
        return found.pop() if len(found) == 1 else None

    def ref(self, i: int) -> tuple[Item | None, int] | None:
        """A data reference at i: its numeric item (None if it is not one,
        or is reference-modified) and the index after it."""

        t = self.text(i)
        if not t or t in _STOP or t in _WORDS or t in _FIGURATIVE:
            return None
        if _NUMBER.fullmatch(t) or not _NAME.fullmatch(t):
            return None
        k, qualifier = i + 1, None
        while self.text(k) in {"OF", "IN"}:
            qualifier = qualifier or self.text(k + 1)
            k += 2
        modified = False
        if self.text(k) == "(":
            depth, j = 0, k
            while j < len(self.tokens):
                if self.text(j) == "(":
                    depth += 1
                elif self.text(j) == ")":
                    depth -= 1
                    if depth == 0:
                        break
                elif self.text(j) == ":":
                    modified = True
                j += 1
            k = j + 1
        item = None if modified else self.resolve(t, qualifier)
        return item, k

    def link(self, a: Item | None, b: Item | None, i: int, how: str) -> None:
        for x in (a, b):
            if x is not None:
                self.used.add(x)
        if a is not None and b is not None and a != b:
            self.links.append(Link(a, b, self.where(i), how))

    def read(self) -> None:
        i = 0
        while i < len(self.tokens):
            verb = self.text(i)
            if verb == "MOVE":
                i = self.move(i)
            elif verb in {"ADD", "SUBTRACT"}:
                i = self.add(i)
            elif verb == "COMPUTE":
                i = self.compute(i)
            elif verb in {"MULTIPLY", "DIVIDE"}:
                i = self.mark(i + 1, len(self.tokens))
            else:
                if verb in _RELATIONS:
                    self.compare(i)
                i += 1

    def move(self, i: int) -> int:
        if self.text(i + 1) in {"CORRESPONDING", "CORR"}:
            return i + 2
        source = self.ref(i + 1)
        j = source[1] if source else i + 2
        if self.text(j) != "TO":
            return i + 1
        j += 1
        while (target := self.ref(j)) is not None:
            if source is not None and source[0] is not None:
                self.link(source[0], target[0], i, "MOVE")
            j = target[1]
        return j

    def add(self, i: int) -> int:
        if self.text(i + 1) in {"CORRESPONDING", "CORR"}:
            return i + 2
        operands: list[Item] = []
        j = i + 1
        while j < len(self.tokens) and self.text(j) not in _STOP:
            got = self.ref(j)
            if got is None:
                j += 1
                continue
            if got[0] is not None:
                operands.append(got[0])
            j = got[1]
        for x in operands:
            self.link(operands[0], x, i, self.text(i))
        return j

    def compute(self, i: int) -> int:
        targets: list[Item] = []
        j = i + 1
        while self.text(j) not in {"=", "EQUAL", ""}:
            got = self.ref(j)
            if got is None:
                j += 1
                continue
            if got[0] is not None:
                targets.append(got[0])
            j = got[1]
        start = j + 1
        end = start
        while end < len(self.tokens) and (
            self.tokens[end].literal or self.text(end) not in _STOP
        ):
            end += 1
        for x in targets:
            self.link(targets[0], x, i, "COMPUTE")
            self.used.add(x)
        self.mark(start, end)
        if targets:
            for term in self.terms(start, end):
                self.link(targets[0], term, i, "COMPUTE")
        return end

    def mark(self, start: int, end: int) -> int:
        """Every item named from start up to the end of the statement is
        used (in a product it is a class of its own); the index after."""

        j = start
        while j < end and (self.tokens[j].literal or self.text(j) not in _STOP):
            got = self.ref(j)
            if got is None:
                j += 1
                continue
            if got[0] is not None:
                self.used.add(got[0])
            j = got[1]
        return j

    def terms(self, start: int, end: int) -> list[Item]:
        """The items of start..end that carry the expression's unit."""

        parts: list[tuple[int, int]] = []
        depth, first = 0, start
        for k in range(start, end):
            t = self.text(k)
            depth += t == "("
            depth -= t == ")"
            if depth == 0 and t in {"+", "-"} and k > first:
                parts.append((first, k))
                first = k + 1
            elif depth == 0 and t in {"+", "-"}:
                first = k + 1  # a sign
        parts.append((first, end))
        out: list[Item] = []
        for a, b in parts:
            out += self.term(a, b)
        return out

    def term(self, start: int, end: int) -> list[Item]:
        factors: list[tuple[int, int]] = []
        depth, first = 0, start
        for k in range(start, end):
            t = self.text(k)
            depth += t == "("
            depth -= t == ")"
            if depth == 0 and t == "**":
                return []
            if depth == 0 and t in {"*", "/"}:
                factors.append((first, k))
                first = k + 1
        factors.append((first, end))
        carriers: list[tuple[int, int]] = []
        for a, b in factors:
            if b - a == 1 and (
                self.tokens[a].literal or _NUMBER.fullmatch(self.text(a))
            ):
                continue  # a literal scales
            carriers.append((a, b))
        if len(carriers) != 1:
            return []  # a product of items, or literals alone
        a, b = carriers[0]
        if self.text(a) == "(" and self.text(b - 1) == ")":
            return self.terms(a + 1, b - 1)
        if self.text(a) == "FUNCTION":
            return []
        got = self.ref(a)
        if got is None or got[1] != b or got[0] is None:
            return []
        return [got[0]]

    def compare(self, i: int) -> None:
        start, end = i, i + 1
        if self.text(i) in {">", "<"} and self.text(i + 1) == "=":
            end = i + 2
        elif self.text(i) in {"GREATER", "LESS"}:
            end += self.text(end) == "THAN"
            if self.text(end) == "OR" and self.text(end + 1) == "EQUAL":
                end += 2
                end += self.text(end) == "TO"
        elif self.text(i) == "EQUAL":
            end += self.text(end) == "TO"
        if self.text(start - 1) == "NOT":
            start -= 1
        if self.text(start - 1) == "IS":
            start -= 1
        left = self.backward(start - 1)
        if left is None:
            return
        a, first = left
        if self.text(first - 1) not in _CONDITION_STARTS:
            return  # not a condition (COMPUTE X = ...)
        if self.text(first - 1) == "(" and self.text(first - 2) in _ARITHMETIC:
            return
        right = self.ref(end)
        if right is None or self.text(right[1]) in _ARITHMETIC:
            return
        self.link(a, right[0], i, "comparison")

    def backward(self, i: int) -> tuple[Item | None, int] | None:
        """The reference ending at i: its item and its first index."""

        if self.text(i) == ")":
            k = i
            while k > 0 and self.text(k) != "(":
                k -= 1
            i = k - 1
        k = i
        while self.text(k - 1) in {"OF", "IN"} and self.text(k - 2):
            k -= 2
        got = self.ref(k)
        if got is None:
            return None
        return got[0], k


def links_of(spec: ProgramSpec, procedure: list[Token]) -> tuple[list[Link], set[Item]]:
    """One program's links, and every numeric item it uses in them."""

    p = _Program(spec, procedure)
    p.read()
    return p.links, p.used


def classes(scanned: estate.Estate) -> list[UnitClass]:
    """The estate's unit classes, largest first."""

    parent: dict[Item, Item] = {}

    def find(x: Item) -> Item:
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    links: list[Link] = []
    for found in scanned.programs:
        spec = program.of(scanned, found.name)
        procedure = estate._split_divisions(found.tokens).get("PROCEDURE", [])
        got, used = links_of(spec, procedure)
        for x in used:
            find(x)
        for link in got:
            parent[find(link.a)] = find(link.b)
        links += got
    members: dict[Item, list[Item]] = defaultdict(list)
    for x in list(parent):
        members[find(x)].append(x)
    degree: dict[Item, int] = defaultdict(int)
    by_root: dict[Item, list[Link]] = defaultdict(list)
    for link in links:
        degree[link.a] += 1
        degree[link.b] += 1
        by_root[find(link.a)].append(link)
    out = []
    for root, items in members.items():
        items.sort()
        named = max(items, key=lambda x: (degree[x], -len(x.name), x.name[::-1]))
        out.append(UnitClass(named.name, items, by_root[root]))
    out.sort(key=lambda c: (-len(c.items), c.name, c.items[0]))
    return out


def unit_of(classes_: list[UnitClass]) -> dict[Item, UnitClass]:
    return {x: c for c in classes_ for x in c.items}


def report(classes_: list[UnitClass]) -> str:
    lines = []
    for c in classes_:
        lines.append(f"{c.name}: {len(c.items)} item(s), {len(c.links)} link(s)")
        for x in c.items:
            lines.append(f"    {x}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.units", description=__doc__)
    parser.add_argument("estate", help="carddemo or a path to an estate")
    args = parser.parse_args(argv)
    root = Path(args.estate)
    if not root.exists():
        root = Path("data/corpora") / args.estate / "app"
    print(report(classes(estate.load(root))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
