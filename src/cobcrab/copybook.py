"""Parse COBOL record copybooks into byte layouts.

A layout gives every data item of one ``01`` record its offset, length,
kind and picture, with REDEFINES views and OCCURS tables expanded. Record
code generation, data-file checks and (later) the estate assessment are
built on it, so anything it cannot lay out exactly is refused with the
copybook line rather than guessed: edited pictures, ``P`` scaling,
COMP-5/COMP-1/COMP-2, SYNC, OCCURS DEPENDING ON and RENAMES. A signed item
with SIGN SEPARATE holds what an edited one does (``PIC S9(8) SIGN LEADING
SEPARATE`` is ``+9(8)``), and goes with those. A POINTER is its eight bytes in
GnuCOBOL; Enterprise COBOL's has four. (A program's own items may be COMP-1 or
COMP-2, or COMP-5, their bytes as cobc keeps them: z/OS has another floating
point and byte order, so in a file they are refused. A program's own WORKING-STORAGE and
LINKAGE may end a record with an OCCURS DEPENDING ON table,
``parse_entries(depending=True)``: laid out at its most, as cobc stores it.)

Sizes follow GnuCOBOL 3.2 ``-std=ibm``: DISPLAY one byte per digit, COMP-3
``digits // 2 + 1`` bytes, COMP/BINARY 2, 4 or 8 bytes for up to 4, 9 or 18
digits (``binary-size: 2-4-8``).
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Literal

from cobcrab.goldens import Pic

Kind = Literal["group", "alnum", "numeric"]

_TOKEN = re.compile(r"'[^']*'|\"[^\"]*\"|\S+")
_USAGES = {
    "DISPLAY": "display",
    "COMP": "comp",
    "COMPUTATIONAL": "comp",
    "COMP-4": "comp",
    "COMPUTATIONAL-4": "comp",
    "BINARY": "comp",
    "COMP-3": "comp-3",
    "COMPUTATIONAL-3": "comp-3",
    "PACKED-DECIMAL": "comp-3",
}
_FLOATING = {
    "COMP-1": ("COMP-1", 4),
    "COMP-2": ("COMP-2", 8),
    "COMPUTATIONAL-1": ("COMP-1", 4),
    "COMPUTATIONAL-2": ("COMP-2", 8),
}
_NATIVE = {"COMP-5", "COMPUTATIONAL-5"}
_UNSUPPORTED_USAGES = {
    "COMP-6",
    "COMP-X",
    "INDEX",
    "NATIONAL",
}
_UNSUPPORTED_CLAUSES = {
    "SYNC": "SYNCHRONIZED",
    "SYNCHRONIZED": "SYNCHRONIZED",
    "BLANK": "BLANK WHEN ZERO",
    "DEPENDING": "OCCURS DEPENDING ON",
    "RENAMES": "RENAMES",
}
_CLAUSE_WORDS = (
    {"PIC", "PICTURE", "USAGE", "OCCURS", "REDEFINES", "VALUE", "VALUES", "INDEXED"}
    | {"ASCENDING", "DESCENDING", "GLOBAL", "EXTERNAL", "JUST", "JUSTIFIED"}
    | {"SIGN", "LEADING", "TRAILING", "SEPARATE", "POINTER"}
    | set(_USAGES)
    | set(_FLOATING)
    | _NATIVE
    | _UNSUPPORTED_USAGES
    | set(_UNSUPPORTED_CLAUSES)
)


POINTER = 8  # its bytes under GnuCOBOL on a 64-bit machine


class Unsupported(ValueError):
    """A copybook construct the layout cannot reproduce exactly."""


@dataclass
class Item:
    """One data description entry (levels 01-49)."""

    level: int
    name: str
    line: int
    pic: Pic | None = None
    alnum: int | None = None
    usage: str = "display"
    occurs: int = 1
    redefines: str | None = None
    conditions: dict[str, list[str]] = field(default_factory=dict)
    children: list[Item] = field(default_factory=list)
    edited: str | None = None  # a numeric-edited picture, laid out as text
    justified: bool = False  # JUSTIFIED RIGHT
    pointer: bool = False  # USAGE POINTER, laid out as text
    floating: str | None = None  # COMP-1, -2 or -5, laid out as its bytes
    depending: str | None = None  # OCCURS DEPENDING ON this item
    offset: int = 0  # relative to the parent's start
    length: int = 0  # bytes of one occurrence

    @property
    def kind(self) -> Kind:
        if self.children:
            return "group"
        return "numeric" if self.pic is not None else "alnum"


@dataclass(frozen=True)
class Field:
    """One item occurrence at its absolute place in the record."""

    name: str  # with subscripts, e.g. ``ITEM-TAG(2)``
    base: str
    level: int
    kind: Kind
    offset: int
    length: int
    pic: Pic | None
    views: tuple[str, ...]  # REDEFINES bases and views this item lies in
    line: int
    subscripts: tuple[int, ...] = ()
    edited: str | None = None  # a numeric-edited picture, laid out as text
    justified: bool = False  # JUSTIFIED RIGHT
    pointer: bool = False  # USAGE POINTER, laid out as text
    floating: str | None = None  # COMP-1 or COMP-2, laid out as its bytes


@dataclass
class Layout:
    root: Item
    source: str

    @property
    def name(self) -> str:
        return self.root.name

    @property
    def length(self) -> int:
        return self.root.length

    def fields(self) -> list[Field]:
        """Every item, groups included, OCCURS expanded, in record order."""

        out: list[Field] = []
        _flatten(self.root, 0, (), (), out)
        return out


def _flatten(
    item: Item,
    base: int,
    subscripts: tuple[int, ...],
    views: tuple[str, ...],
    out: list[Field],
) -> None:
    redefined = {c.redefines for c in item.children if c.redefines}
    for occurrence in range(1, item.occurs + 1):
        subs = subscripts + ((occurrence,) if item.occurs > 1 else ())
        start = base + item.offset + (occurrence - 1) * item.length
        name = item.name + (f"({','.join(map(str, subs))})" if subs else "")
        out.append(
            Field(
                name=name,
                base=item.name,
                level=item.level,
                kind=item.kind,
                offset=start,
                length=item.length,
                pic=item.pic,
                views=views,
                line=item.line,
                subscripts=subs,
                edited=item.edited,
                justified=item.justified,
                pointer=item.pointer,
                floating=item.floating,
            )
        )
        for child in item.children:
            in_view = child.redefines is not None or child.name in redefined
            child_views = views + ((child.name,) if in_view else ())
            _flatten(child, start, subs, child_views, out)


# --------------------------------------------------------------------------
# reading
# --------------------------------------------------------------------------


def _entries(text: str) -> list[tuple[int, list[str]]]:
    """Split fixed-format source into period-terminated entries."""

    entries: list[tuple[int, list[str]]] = []
    current: list[str] = []
    start = 0
    for number, raw in enumerate(text.splitlines(), start=1):
        if len(raw) > 6 and raw[6] in "*/":
            continue
        area = raw[7:72]
        for token in _TOKEN.findall(area):
            if not current:
                start = number
            ends = token.endswith(".") and not token.startswith(("'", '"'))
            if ends:
                token = token[:-1]
            if token:
                current.append(token)
            if ends:
                entries.append((start, current))
                current = []
    if current:
        entries.append((start, current))
    return entries


def _expand(picture: str) -> str:
    return re.sub(
        r"(.)\((\d+)\)", lambda m: m.group(1) * int(m.group(2)), picture.upper()
    )


def _picture(
    text: str, where: str, edited_as_text: bool = False
) -> tuple[Pic | None, int | None]:
    """A numeric ``Pic`` (usage filled in later) or an alphanumeric length.

    With ``edited_as_text``, an edited picture is laid out as text of its
    print width: right for its storage, but a MOVE into it must still edit.
    """

    expanded = _expand(text)
    if set(expanded) <= {"X", "A", "9"} and set(expanded) & {"X", "A"}:
        return None, len(expanded)
    if "P" in expanded:
        raise Unsupported(f"{where}: P scaling in PIC {text}")
    match = re.fullmatch(r"(S?)(9*)(?:V(9*))?", expanded)
    if not match or not (match.group(2) or match.group(3)):
        if edited_as_text and re.fullmatch(r"[-+9ZXAB0/.,*$CRDBV]+", expanded):
            return None, len(expanded.replace("V", ""))
        raise Unsupported(f"{where}: edited or unknown PIC {text}")
    int_digits = len(match.group(2))
    scale = len(match.group(3) or "")
    return (
        Pic(
            int_digits=int_digits,
            scale=scale,
            signed=bool(match.group(1)),
            usage="display",
        ),
        None,
    )


def _byte_length(pic: Pic) -> int:
    digits = pic.int_digits + pic.scale
    if pic.usage == "display":
        return digits
    if pic.usage == "comp-3":
        return digits // 2 + 1
    if digits > 18:
        raise ValueError("binary field over 18 digits")
    return 2 if digits <= 4 else 4 if digits <= 9 else 8


def _parse_entry(
    line: int, tokens: list[str], where: str
) -> tuple[int, str, dict[str, object]]:
    level = int(tokens[0])
    if level == 66 or not (1 <= level <= 49 or level in (77, 88)):
        raise Unsupported(f"{where}: level {level:02d}")
    rest = tokens[1:]
    name = "FILLER"
    if rest and rest[0].upper() not in _CLAUSE_WORDS:
        name = rest.pop(0).upper()
    clauses: dict[str, object] = {}
    i = 0

    def take(*optional: str) -> str:
        nonlocal i
        while i < len(rest) and rest[i].upper() in optional:
            i += 1
        if i >= len(rest):
            raise Unsupported(f"{where}: clause ends early: {' '.join(tokens)}")
        value = rest[i]
        i += 1
        return value

    while i < len(rest):
        word = rest[i].upper()
        i += 1
        if level == 88:
            if word in ("VALUE", "VALUES"):
                values = []
                while i < len(rest):
                    if rest[i].upper() in ("IS", "ARE"):
                        i += 1
                        continue
                    values.append(rest[i])
                    i += 1
                clauses["values"] = values
            continue
        if word in ("PIC", "PICTURE"):
            clauses["picture"] = take("IS")
        elif word == "USAGE":
            usage = take("IS").upper()
            if usage == "POINTER":
                clauses["pointer"] = True
                continue
            if usage in _NATIVE:
                clauses["native"] = True
                continue
            if usage in _FLOATING:
                clauses["floating"] = usage
                continue
            if usage not in _USAGES:
                raise Unsupported(f"{where}: USAGE {usage}")
            clauses["usage"] = _USAGES[usage]
        elif word in _USAGES:
            clauses["usage"] = _USAGES[word]
        elif word == "POINTER":
            clauses["pointer"] = True
        elif word in _FLOATING:
            clauses["floating"] = word
        elif word in _NATIVE:
            clauses["native"] = True
        elif word in {"SIGN", "LEADING", "TRAILING"}:
            place = take("IS").upper() if word == "SIGN" else word
            if place not in {"LEADING", "TRAILING"}:
                raise Unsupported(f"{where}: SIGN {place}")
            if i >= len(rest) or rest[i].upper() != "SEPARATE":
                raise Unsupported(f"{where}: SIGN {place} not SEPARATE")
            i += 1
            if i < len(rest) and rest[i].upper() == "CHARACTER":
                i += 1
            clauses["sign"] = place
        elif word in _UNSUPPORTED_USAGES:
            raise Unsupported(f"{where}: USAGE {word}")
        elif word == "DEPENDING" and "most" in clauses:
            clauses["depending"] = take("ON").upper()
            while i + 1 < len(rest) and rest[i].upper() in ("OF", "IN"):
                i += 2
        elif word in _UNSUPPORTED_CLAUSES:
            raise Unsupported(f"{where}: {_UNSUPPORTED_CLAUSES[word]}")
        elif word == "OCCURS":
            count = take()
            if i < len(rest) and rest[i].upper() == "TO":
                i += 1
                clauses["most"] = int(take())
            clauses["occurs"] = int(count)
            if i < len(rest) and rest[i].upper() == "TIMES":
                i += 1
            if i < len(rest) and rest[i].upper() == "DEPENDING":
                clauses.setdefault("most", int(count))  # OCCURS 5 is 1 TO 5
        elif word == "REDEFINES":
            clauses["redefines"] = take().upper()
        elif word in ("VALUE", "VALUES"):
            if take("IS", "ARE", "ALL") in {"+", "-"}:
                i += 1  # the scanner has the sign of an integer apart
        elif word in ("INDEXED", "ASCENDING", "DESCENDING"):
            # Index and key names until the next clause.
            while i < len(rest) and rest[i].upper() not in _CLAUSE_WORDS:
                i += 1
        elif word in ("JUST", "JUSTIFIED"):
            clauses["justified"] = True
            if i < len(rest) and rest[i].upper() == "RIGHT":
                i += 1
        elif word in ("GLOBAL", "EXTERNAL", "IS"):
            continue
        else:
            raise Unsupported(f"{where}: unknown clause {rest[i - 1]}")
    return level, name, clauses


def parse_all(text: str, source: str, edited_as_text: bool = False) -> list[Layout]:
    """Every ``01`` record in a copybook."""

    return parse_entries(_entries(text), source, edited_as_text)


def parse_entries(
    entries: list[tuple[int, list[str]]],
    source: str,
    edited_as_text: bool = False,
    depending: bool = False,
) -> list[Layout]:
    """Every ``01`` record in period-terminated entries ``(line, tokens)``,
    such as a program's own data descriptions with COPY already expanded.
    77-level items are laid out as one-item records."""

    roots: list[Item] = []
    stack: list[Item] = []
    last: Item | None = None
    for line, tokens in entries:
        where = f"{source} line {line}"
        if not tokens[0].isdigit():
            raise Unsupported(f"{where}: not a data description: {' '.join(tokens)}")
        level, name, clauses = _parse_entry(line, tokens, where)
        if level == 88:
            if last is None:
                raise Unsupported(f"{where}: 88 level without an item")
            last.conditions[name] = list(clauses.get("values", []))
            continue
        item = Item(level=level, name=name, line=line)
        if "pointer" in clauses:
            item.alnum, item.pointer = POINTER, True
        if usage := clauses.get("floating"):
            if not edited_as_text:
                raise Unsupported(f"{where}: USAGE {usage}")
            item.floating, item.alnum = _FLOATING[str(usage)]
        if "picture" in clauses:
            picture = str(clauses["picture"])
            if sign := clauses.get("sign"):
                if picture[:1].upper() != "S":
                    raise Unsupported(f"{where}: SIGN of an item without one")
                rest = picture[1:]
                picture = f"+{rest}" if sign == "LEADING" else f"{rest}+"
            item.pic, item.alnum = _picture(picture, where, edited_as_text)
            upper = picture.upper()
            if item.alnum is not None and not re.search(r"[XA]", upper):
                item.edited = upper
        if "native" in clauses:
            if not edited_as_text or item.pic is None:
                raise Unsupported(f"{where}: USAGE COMP-5")
            binary = item.pic.model_copy(update={"usage": "comp"})
            item.floating, item.alnum = "COMP-5", _byte_length(binary)
            item.pic = None
        if "justified" in clauses:
            if item.alnum is None or item.edited:
                raise Unsupported(f"{where}: JUSTIFIED on an item not alphanumeric")
            item.justified = True
        item.occurs = int(clauses.get("occurs", 1))  # type: ignore[arg-type]
        if "most" in clauses:
            if not depending or "depending" not in clauses:
                raise Unsupported(f"{where}: OCCURS DEPENDING ON")
            item.occurs = int(clauses["most"])  # type: ignore[call-overload]
            item.depending = str(clauses["depending"])
        item.redefines = clauses.get("redefines")  # type: ignore[assignment]
        item.usage = str(clauses.get("usage", "display"))
        while stack and stack[-1].level >= level:
            stack.pop()
        if level == 77:
            stack.clear()
            item.level = level = 1
        if level == 1 or not stack:
            if level != 1:
                raise Unsupported(f"{where}: level {level:02d} outside a record")
            roots.append(item)
        else:
            parent = stack[-1]
            if parent.pic is not None or parent.alnum is not None:
                raise Unsupported(f"{where}: {parent.name} has a PIC and children")
            if "usage" not in clauses:
                item.usage = parent.usage
            parent.children.append(item)
        stack.append(item)
        last = item
    for root in roots:
        _assign(root, source)
    return [Layout(root=root, source=source) for root in roots]


def parse(text: str, source: str) -> Layout:
    """The one ``01`` record in a copybook."""

    layouts = parse_all(text, source)
    if len(layouts) != 1:
        raise Unsupported(f"{source}: {len(layouts)} records, expected one")
    return layouts[0]


def varies(item: Item) -> bool:
    """Whether its length depends on an OCCURS DEPENDING ON table in it."""

    return item.depending is not None or any(varies(c) for c in item.children)


def _assign(item: Item, source: str) -> None:
    where = f"{source} line {item.line}"
    if item.children:
        if item.pic is not None or item.alnum is not None:
            raise Unsupported(f"{where}: group with a PIC")
        cursor = 0
        extent = 0
        placed: dict[str, Item] = {}
        for child in item.children:
            if any(varies(c) for c in placed.values()):
                raise Unsupported(
                    f"{source} line {child.line}: follows an OCCURS DEPENDING ON table"
                )
            _assign(child, source)
            if child.redefines:
                target = placed.get(child.redefines)
                if target is None:
                    raise Unsupported(
                        f"{source} line {child.line}: REDEFINES {child.redefines} "
                        "is not an earlier sibling"
                    )
                child.offset = target.offset
            else:
                child.offset = cursor
                cursor += child.length * child.occurs
            extent = max(extent, child.offset + child.length * child.occurs)
            placed[child.name] = child
        item.length = extent
        return
    if item.alnum is not None:
        if item.usage != "display":
            raise Unsupported(f"{where}: alphanumeric item with USAGE {item.usage}")
        item.length = item.alnum
        return
    if item.pic is None:
        raise Unsupported(f"{where}: elementary item without PIC")
    item.pic = item.pic.model_copy(update={"usage": item.usage})
    try:
        item.length = _byte_length(item.pic)
    except ValueError as error:
        raise Unsupported(f"{where}: {error}") from None
