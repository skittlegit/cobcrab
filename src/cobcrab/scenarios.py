"""Generated scenarios: input files for a batch program, from its layouts.

A scenario is the input files of one run (DD name to bytes; indexed files
in key order), the PARM and the clock. They are made from the program
model alone:

- every input empty, then each input missing in turn;
- for a program that ACCEPTs from SYSIN, its lines (``SYSIN``): the
  literals it compares them with, numbers as control cards carry them,
  blanks, text;
- random estates: files read in sequence drive the run and are filled
  first; files read by key are lookups and get more records, mostly with
  the keys the driving records ask for (``Values``).

``cover`` mutates them, guided by what cobc's trace shows they reach.
"""

from __future__ import annotations

import random
import re
from dataclasses import dataclass

from . import ims, oracle, sql
from .copybook import Field, Item, Layout
from .program import FileSpec, ProgramSpec

SCENARIOS = 24  # random scenarios besides the special ones
SEED = 6

_ID_WORDS = re.compile(
    r"(^|-)(ID|NUM|NO|KEY|CD|CODE|TYPE|CAT|ACCT|CARD|CUST|GROUP|SEQ)(-|$)"
)
_TEXT = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789     "


def zoned(value: int, digits: int, signed: bool, sign: str) -> bytes:
    text = f"{abs(value):0{digits}d}"[-digits:] if digits else ""
    if not signed or not text:
        return text.encode()
    last = int(text[-1])
    if sign == "ebcdic":
        ch = ("{ABCDEFGHI" if value >= 0 else "}JKLMNOPQR")[last]
    else:  # GnuCOBOL's ASCII convention: negative sets 0x40 over the digit
        ch = chr(0x30 + last + (0x40 if value < 0 else 0))
    return (text[:-1] + ch).encode("latin-1")


def packed(value: int, length: int, signed: bool) -> bytes:
    digits = 2 * length - 1
    text = f"{abs(value):0{digits}d}"[-digits:]
    nibble = ("C" if value >= 0 else "D") if signed else "F"
    return bytes.fromhex(text + nibble)


def negative_zero(f: Field, sign: str) -> bytes | None:
    """Zero with a negative sign, as a signed zoned or packed item can hold
    it (``IF item >= 0`` holds for it); None for other items."""

    if f.pic is None or not f.pic.signed:
        return None
    if f.pic.usage == "comp-3":
        return bytes.fromhex("0" * (2 * f.length - 1) + "D")
    if f.pic.usage != "display":
        return None
    digits = f.pic.int_digits + f.pic.scale
    last = "}" if sign == "ebcdic" else chr(0x30 + 0x40)
    return ("0" * (digits - 1) + last).encode("latin-1")


def binary(value: int, length: int, signed: bool) -> bytes:
    if not signed:
        value = abs(value)
    return value.to_bytes(length, "big", signed=signed)


def _items(layout: Layout) -> dict[str, Item]:
    found: dict[str, Item] = {}
    stack = [layout.root]
    while stack:
        item = stack.pop()
        found.setdefault(item.name, item)
        stack.extend(item.children)
    return found


def _literal(token: str) -> str | None:
    if token[:1] in "'\"" and token[-1:] == token[:1] and len(token) >= 2:
        return token[1:-1]
    if re.fullmatch(r"[+-]?\d+", token):
        return token
    return None


class Values:
    """Field values for generated records.

    Identifiers (fields named ``...-ID``, ``-CD``, ``-NUM`` and the like)
    come from small pools per kind and length, seeded with the program's own
    literals that fit, and prefer values already used in the scenario: files
    are filled driving files first, so a lookup file mostly holds the keys
    the driving records ask for. Items with 88 levels mostly take one of
    their condition values; everything else is random digits and text."""

    def __init__(self, rng: random.Random, sign: str, literals: list[str] = ()):
        self.rng = rng
        self.sign = sign
        self.literals = list(literals)
        self.pools: dict[tuple, list] = {}
        self.used: dict[tuple, list] = {}

    def _pool(self, key: tuple, make) -> object:
        if key not in self.pools:
            pool = [make() for _ in range(3)]
            if key[0] == "x":
                n = key[1]
                pool += [
                    lit.ljust(n).encode("latin-1")
                    for lit in self.literals
                    if 2 <= len(lit) <= n
                ]
            self.pools[key] = pool
        used = self.used.setdefault(key, [])
        if used and self.rng.random() < 0.75:
            value = self.rng.choice(used)
        else:
            value = self.rng.choice(self.pools[key])
            used.append(value)
        return value

    def number(self, f: Field) -> int:
        assert f.pic is not None
        digits = f.pic.int_digits + f.pic.scale
        if digits == 0:
            return 0
        if _ID_WORDS.search(f.base):
            return self._pool(  # type: ignore[return-value]
                ("n", digits), lambda: self.rng.randint(1, 10 ** min(digits, 6) - 1)
            )
        if self.rng.random() < 0.2:
            return 0
        value = self.rng.randint(0, 10 ** self.rng.randint(1, digits) - 1)
        if f.pic.signed and self.rng.random() < 0.3:
            value = -value
        return value

    def text(self, f: Field) -> bytes:
        n = f.length
        if _ID_WORDS.search(f.base):
            return self._pool(  # type: ignore[return-value]
                ("x", n),
                lambda: "".join(
                    self.rng.choice("0123456789") for _ in range(n)
                ).encode(),
            )
        if "DATE" in f.base and n == 10:
            y, m, d = (
                self.rng.randint(2018, 2026),
                self.rng.randint(1, 12),
                self.rng.randint(1, 28),
            )
            return f"{y:04d}-{m:02d}-{d:02d}".encode()
        used = self.rng.randint(0, n)
        body = "".join(self.rng.choice(_TEXT) for _ in range(used))
        return body.ljust(n).encode()

    def field(self, f: Field, item: Item | None) -> bytes:
        if item is not None and item.conditions and self.rng.random() < 0.7:
            values = [
                v
                for vs in item.conditions.values()
                for v in map(_literal, vs)
                if v is not None
            ]
            if values:
                v = self.rng.choice(values)
                if f.pic is None:
                    return v.encode("latin-1")[: f.length].ljust(f.length)
                return self.encode(f, int(v))
        if f.pic is None:
            return self.text(f)
        return self.encode(f, self.number(f))

    def encode(self, f: Field, value: int) -> bytes:
        assert f.pic is not None
        digits = f.pic.int_digits + f.pic.scale
        sign = -1 if value < 0 else 1
        value = sign * (abs(value) % 10**digits) if digits else 0
        if f.pic.usage == "comp-3":
            return packed(value, f.length, f.pic.signed)
        if f.pic.usage == "comp":
            return binary(value, f.length, f.pic.signed)
        return zoned(value, digits, f.pic.signed, self.sign)

    def record(self, layout: Layout, length: int) -> bytes:
        data = bytearray(b" " * length)
        filled = [False] * length
        items = _items(layout)
        for f in layout.fields():
            if f.kind == "group" or f.base == "FILLER":
                continue
            span = range(f.offset, min(f.offset + f.length, length))
            if any(filled[i] for i in span):
                continue  # a REDEFINES view of bytes already filled
            value = self.field(f, items.get(f.base))
            data[span.start : span.stop] = value[: len(span)]
            for i in span:
                filled[i] = True
        return bytes(data)


def _data_layout(spec: ProgramSpec, f: FileSpec) -> Layout | None:
    """The layout a file's data is read with: a WORKING-STORAGE record it
    is read into (or written from) of its length, else its FD's longest; a
    table's rows have their own."""

    if f.layout is not None:
        return f.layout
    for name in f.views:
        r = spec.record(name)
        if r and r.layout and r.layout.length == f.record_len:
            return r.layout
    fd = [
        r.layout
        for r in spec.records
        if r.section == "FILE" and r.fd == f.select and r.layout
    ]
    return max(fd, key=lambda lay: lay.length, default=None)


def _file_data(spec: ProgramSpec, f: FileSpec, values: Values, count: int) -> bytes:
    layout = _data_layout(spec, f)
    assert f.record_len is not None
    rows: dict[bytes, bytes] = {}
    alternates: set[bytes] = set()
    # A file without a key still has records that name themselves: its
    # first field is unique, so (say) no transaction id is posted twice.
    first = next(
        (x for x in layout.fields() if x.kind != "group" and x.base != "FILLER"),
        None,
    ) if layout else None  # fmt: skip
    seen: set[bytes] = set()
    for _ in range(count * 4):
        if len(rows) >= count:
            break
        row = (
            values.record(layout, f.record_len)
            if layout
            else bytes(values.rng.choice(_TEXT.encode()) for _ in range(f.record_len))
        )
        if f.key is None:
            own = row[first.offset : first.offset + first.length] if first else b""
            if own and own in seen and f.layout is None:
                continue
            seen.add(own)
            rows[len(rows).to_bytes(4, "big")] = row
            continue
        key = row[f.key.offset : f.key.offset + f.key.length]
        alts = [row[k.offset : k.offset + k.length] for k in f.alternates]
        if key in rows or any(a in alternates for a in alts):
            continue
        rows[key] = row
        alternates.update(alts)
    return b"".join(rows[k] for k in sorted(rows))


def sysin_lines(
    rng: random.Random, count: int, spec: ProgramSpec, first: int = 0
) -> bytes:
    """What a program ACCEPTs from SYSIN, a line each, from its ``first``
    ACCEPT on: a literal the program compares that item with, if it has
    any; numbers as control cards carry them (zero-filled, short, signed,
    with a comment after), blanks, and text."""

    def line(n: int) -> str:
        if spec.sysin_cards and rng.random() < 0.8:
            return card_like(rng, spec.sysin_cards[n % len(spec.sysin_cards)])
        literals = spec.sysin_literals.get(spec.sysin[n % len(spec.sysin)])
        if literals and rng.random() < 0.5:
            return rng.choice(literals)
        digits = "".join(rng.choice("0123456789") for _ in range(rng.randint(1, 8)))
        return rng.choice(
            [
                digits.rjust(8, "0") + "      A COMMENT",
                digits.rjust(8, "0"),
                digits,
                " " + digits,
                "-" + digits,
                "",
                "        ",
                "".join(rng.choice(_TEXT) for _ in range(rng.randint(1, 12))),
            ]
        )

    return "".join(line(first + n) + "\n" for n in range(count)).encode("ascii")


def parm_like(rng: random.Random, parm: str) -> str:
    """A PARM of several parts (``1,10000,1``) with other numbers: one that
    was more than the one before it mostly still is, by a few, so that a
    range they give is a short one; now and then one that is zero, missing
    or no number."""

    pieces = re.split(r"([ ,]+)", parm)
    was = [int(p) if p.isdigit() else 0 for p in pieces[::2]]
    base = rng.choice([0, 0, 0, 10 ** rng.randint(2, 9) + rng.randint(0, 99)])
    now = 0
    for n, number in enumerate(was):
        grew = n > 0 and number > was[n - 1]
        if grew and rng.random() < 0.85:
            now += rng.randint(0, 12)
        else:
            now = rng.randint(1, 5) + (base if n == 0 else 0)
        pieces[2 * n] = str(now)
    if rng.random() < 0.3:
        n = rng.randrange(0, len(pieces), 2)
        pieces[n] = rng.choice(["0", "", "X", " 7", "00003"])
    if rng.random() < 0.2:
        pieces[1::2] = [rng.choice([" ", ",", ", "]) for _ in pieces[1::2]]
    if rng.random() < 0.1:
        del pieces[rng.randrange(1, len(pieces)) :]
    return "".join(pieces)


def card_like(rng: random.Random, card: str) -> str:
    """A control card of several fields (``00,00001,00001,Y``) with others in
    them, each as wide as it was: small numbers, blanks, no number, and Y or N
    for a letter."""

    def other(was: str) -> str:
        if rng.random() < 0.4:
            return was
        if not was.strip().isdigit():
            return rng.choice(["Y", "N", " ", "X"]) * len(was)
        number = str(rng.choice([0, 1, 2, 3, 5, 30, 10 ** len(was) - 1]))
        n = len(was)
        blank = [" " * n, number.ljust(n), number.rjust(n), "X" * n]
        return number.zfill(n) if rng.random() < 0.7 else rng.choice(blank)

    return ",".join(other(field) for field in card.rstrip().split(","))


def parts(parm: str) -> bool:
    """Whether a PARM has several, by its commas or blanks."""

    return len(re.split(r"[ ,]+", parm)) > 1


def possible(spec: ProgramSpec, files: dict[str, bytes]) -> dict[str, bytes]:
    """The inputs with tables Db2, or a database IMS, could hold."""

    if spec.sql:
        return sql.valid(spec.sql.tables, files)
    return ims.possible(spec.ims, files) if spec.ims else files


@dataclass
class Scenario:
    name: str
    files: dict[str, bytes]
    parm: str = ""
    now: str = oracle.NOW


def scenarios(spec: ProgramSpec, sign: str, count: int = SCENARIOS, seed: int = SEED):
    """Every input empty; each input missing in turn; then random ones.
    Files read in sequence drive the run and are filled first; files read
    by key are lookups and get more records, mostly with the keys used."""

    inputs = sorted(
        (f for f in oracle.inputs(spec) if f.record_len),
        key=lambda f: f.access != "sequential",
    )
    parm = spec.parm or ""
    rng = random.Random(f"{spec.name}-{seed}")

    def fill(driving: int) -> dict[str, bytes]:
        values = Values(rng, sign, spec.literals)
        sizes = {
            f.dd: driving if f.access == "sequential" else 3 * driving for f in inputs
        }
        files = {f.dd: _file_data(spec, f, values, sizes[f.dd]) for f in inputs}
        files = {f.dd: files[f.dd] for f in spec.files if f.dd in files}
        return possible(spec, files)

    def a_parm() -> str:
        return parm_like(rng, parm) if parts(parm) else parm

    def sysin(files: dict[str, bytes]) -> dict[str, bytes]:
        if spec.sysin:
            count = rng.randint(1, len(spec.sysin) + 1)
            files[oracle.SYSIN] = sysin_lines(rng, count, spec)
        return files

    out = [Scenario("empty", {f.dd: b"" for f in inputs}, a_parm())]
    for missing in inputs:
        files = fill(3)
        del files[missing.dd]
        out.append(Scenario(f"missing-{missing.dd}", sysin(files), a_parm()))
    for n in range(count):
        files = sysin(fill(rng.randint(1, 8)))
        if spec.ims and rng.random() < 0.15:
            files[ims.FAULTS] = ims.faults(rng, spec.ims)
        out.append(Scenario(f"random-{n:03d}", files, a_parm()))
    return out
