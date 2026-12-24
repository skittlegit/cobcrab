"""The symbolic map copybook of a BMS mapset.

A program COPYs its screens' layouts from copybooks an assembly of the
mapset with ``TYPE=DSECT`` makes. An estate whose build makes them has the
mapsets and not the copybooks; this makes them. The forms are those of the
copybooks CardDemo and CBSA keep, checked field by field in the tests:

- every labelled field has ``L`` (its length), ``F`` and ``A`` (its
  attribute), a filler for the extended attributes, and ``I``; the output
  map redefines it, with ``C P H V U M T`` where the mapset has them, and
  ``O``;
- ``EXTATT=YES`` gives colour, programmed symbols, highlighting and
  validation, and ``DSATTS`` adds its own (``BNK1DDM.cpy`` has the six of
  CBSA's mapsets, which name both);
- a field with OCCURS is a table of all of these.

What no mapset here has is refused: GRPNAME, and two maps that share
storage.
"""

from __future__ import annotations

import re
from dataclasses import dataclass


class BmsError(ValueError):
    pass


# The extended attributes, in the order they have in a symbolic map.
_ORDER = "CPHVUMT"
_ATTRIBUTES = {
    "COLOR": "C",
    "PS": "P",
    "HILIGHT": "H",
    "VALIDN": "V",
    "OUTLINE": "U",
    "SOSI": "M",
    "TRANSP": "T",
}


@dataclass
class Macro:
    label: str
    name: str
    operands: dict[str, str]
    line: int


def _statements(text: str) -> list[tuple[int, str]]:
    """The assembler statements: a character in column 72 continues one at
    column 16 of the next line."""

    out: list[tuple[int, str]] = []
    going = False
    for n, line in enumerate(text.splitlines(), 1):
        if not going and (line.startswith("*") or not line.strip()):
            continue
        body = line[:71]
        if going:
            first, before = out[-1]
            out[-1] = (first, before + body[15:])
        else:
            out.append((n, body))
        going = len(line) > 71 and line[71] != " "
        # Blanks before column 72 are the text's only inside quotes.
        if not going or out[-1][1].count("'") % 2 == 0:
            out[-1] = (out[-1][0], out[-1][1].rstrip())
    return out


def _operands(text: str, line: int) -> dict[str, str]:
    """``A=1,B=(X,Y),C='text'``, up to a blank outside quotes: what follows
    is a remark."""

    parts, current, depth, quoted = [], "", 0, False
    for c in text:
        if c == "'":
            quoted = not quoted
        elif not quoted:
            depth += (c == "(") - (c == ")")
            if c == " ":
                break
            if c == "," and depth == 0:
                parts.append(current)
                current = ""
                continue
        current += c
    if quoted or depth:
        raise BmsError(f"line {line}: cannot read {text!r}")
    named = (p.partition("=") for p in [*parts, current] if p)
    return {key.upper(): value for key, _, value in named}


def macros(text: str) -> list[Macro]:
    """The mapset's DFHMSD, DFHMDI and DFHMDF macros."""

    out = []
    for line, statement in _statements(text):
        m = re.match(r"(\S*)\s+(DFHM\w\w)\s+(.*)", statement)
        if m:
            operands = _operands(m[3], line)
            out.append(Macro(m[1].upper(), m[2].upper(), operands, line))
    return out


def _listed(value: str) -> list[str]:
    return [v.strip().upper() for v in value.strip("()").split(",") if v.strip()]


def _attributes(*levels: Macro) -> str:
    """The extended attributes a map's fields have in the symbolic map."""

    letters = ""
    for macro in levels:
        if macro.operands.get("EXTATT", "NO").upper() == "YES":
            letters += "CPHV"
        for name in _listed(macro.operands.get("DSATTS", "")):
            if name not in _ATTRIBUTES:
                raise BmsError(f"line {macro.line}: DSATTS {name}")
            letters += _ATTRIBUTES[name]
    return "".join(a for a in _ORDER if a in letters)


def _picture(field: Macro, option: str) -> str:
    given = field.operands.get(option)
    return given.strip("'") if given else f"X({field.operands['LENGTH']})"


def _input(f: Macro, attributes: str, level: int) -> list[str]:
    at = f"{level:02d}  {f.label}"
    out = [f"{at}L COMP PIC S9(4).", f"{at}F PICTURE X."]
    out.append(f"{level:02d}  FILLER REDEFINES {f.label}F.")
    out.append(f"  {level + 1:02d} {f.label}A PICTURE X.")
    if attributes:
        out.append(f"{level:02d}  FILLER PICTURE X({len(attributes)}).")
    return [*out, f"{at}I PIC {_picture(f, 'PICIN')}."]


def _output(f: Macro, attributes: str, level: int) -> list[str]:
    out = [f"{level:02d}  FILLER PICTURE X(3)."]
    out += [f"{level:02d}  {f.label}{a} PICTURE X." for a in attributes]
    return [*out, f"{level:02d}  {f.label}O PIC {_picture(f, 'PICOUT')}."]


def justified(text: str) -> dict[tuple[str, str], str]:
    """How RECEIVE MAP puts what is typed into a field, by map and field,
    where it is not from the left with blanks after it: ``right`` or
    ``left``, and ``0`` if zeros fill the rest. JUSTIFY, or the NUM
    attribute without it, says (CICS TS, *BMS macros*, DFHMDF)."""

    out, screen = {}, ""
    for macro in macros(text):
        if macro.name == "DFHMDI":
            screen = macro.label
        elif macro.name == "DFHMDF" and macro.label:
            says = _listed(macro.operands.get("JUSTIFY", ""))
            if not says and "NUM" in _listed(macro.operands.get("ATTRB", "")):
                says = ["RIGHT"]
            right = "RIGHT" in says or "ZERO" in says and "LEFT" not in says
            zero = "ZERO" in says or "RIGHT" in says and "BLANK" not in says
            if right or zero:
                how = ("right" if right else "left") + "0" * zero
                out[screen, macro.label] = how
    return out


def symbolic(text: str) -> tuple[str, str]:
    """The mapset's name and its symbolic map copybook, in COBOL."""

    found = macros(text)
    if not found or found[0].name != "DFHMSD":
        raise BmsError("no DFHMSD")
    mapset = found[0]
    prefix = mapset.operands.get("TIOAPFX", "NO").upper() == "YES"
    maps: list[tuple[Macro, list[Macro]]] = []
    for macro in found[1:]:
        if macro.name == "DFHMDI":
            maps.append((macro, []))
        elif macro.name == "DFHMDF" and maps and macro.label:
            if "GRPNAME" in macro.operands:
                raise BmsError(f"line {macro.line}: GRPNAME")
            if "LENGTH" not in macro.operands:
                raise BmsError(f"line {macro.line}: {macro.label} without LENGTH")
            maps[-1][1].append(macro)
    if len(maps) > 1 and mapset.operands.get("STORAGE", "").upper() != "AUTO":
        raise BmsError("maps that share storage")
    lines: list[str] = []
    for screen, fields in maps:
        attributes = _attributes(mapset, screen)
        for side, body in (("I", _input), ("O", _output)):
            over = "" if side == "I" else f" REDEFINES {screen.label}I"
            lines.append(f"01  {screen.label}{side}{over}.")
            if prefix:
                lines.append("    02  FILLER PIC X(12).")
            for f in fields:
                times = f.operands.get("OCCURS")
                if times:
                    table = f"{f.label}D" if side == "I" else "FILLER"
                    lines.append(f"    02  {table} OCCURS {times} TIMES.")
                level = 3 if times else 2
                lines += ["    " + s for s in body(f, attributes, level)]
    text = "".join(" " * 7 + line + "\n" for line in lines)
    return mapset.label, text
