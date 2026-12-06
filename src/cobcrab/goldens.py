"""Golden cases for the ``cobol-decimal`` Rust crate, recorded from GnuCOBOL.

Each case is a MOVE or a COMPUTE into one target field. Its operands are
fields with their own PIC and VALUE, never bare literals, so ``cobc`` cannot
fold the expression at compile time. A ``raw-move`` case MOVEs between two
DISPLAY items whose source holds any bytes (a REDEFINES of ``PIC X``, its
VALUE in hex): spaces, letters, NULs, as real files do; it records the
target's bytes and the source's as the MOVE leaves them. An ``edit`` case
MOVEs a numeric item into a numeric-edited one (``-ZZZ,ZZZ,ZZZ.ZZ``,
``----9``, ``$$,$$9.99CR``) and records the edited bytes, and what
INITIALIZE leaves in the edited item first. A ``text-move`` case MOVEs an
alphanumeric item (``PIC X``, as ACCEPT FROM SYSIN fills one) into a
numeric item of any usage and records the target's bytes.

Cases are rendered in batches into one fixed-format program each,
compiled and run with GnuCOBOL (``cobc.run``, ``-std=ibm``). The recorded
display form, storage bytes (``FUNCTION HEX-OF``), and size-error flag
become the expected values the Rust tests replay.

    python -m cobcrab.goldens --n 4000 --seed 1 --raw 1000 --edit 1000 \
        --text 500 --out rust/cobol-decimal/tests/goldens.jsonl
    python -m cobcrab.goldens --n 4000 --seed 4 --sign ebcdic --raw 1000 \
        --edit 1000 --text 500 --out rust/cobol-decimal/tests/goldens-ebcdic.jsonl

``--sign ebcdic`` compiles with ``-fsign=EBCDIC``: signed DISPLAY fields then
carry the IBM overpunch letters (``{A-I}`` positive, ``}J-R`` negative), the
convention of data converted from a mainframe, such as CardDemo's.

Run it inside WSL (``scripts/wsl.sh``), where GnuCOBOL 3.2.0 lives.
"""

from __future__ import annotations

import argparse
import json
import random
from decimal import Decimal
from pathlib import Path
from typing import Any, Literal

from pydantic import BaseModel, ConfigDict

from cobcrab import cobc

Usage = Literal["display", "comp-3", "comp"]
Sign = Literal["ascii", "ebcdic"]
Expr = list[Any]  # ["v", index] | [op, left, right], op in + - * /

_USAGE_CLAUSE = {"display": "", "comp-3": " COMP-3", "comp": " COMP"}
SIGN_FLAGS: dict[str, tuple[str, ...]] = {
    "ascii": (),
    "ebcdic": ("-fsign=EBCDIC",),
}
_OPS = ("+", "-", "*", "/")
_INDENT = " " * 11
_WIDTH = 72


class Pic(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True)

    int_digits: int
    scale: int
    signed: bool
    usage: Usage

    def clause(self) -> str:
        text = ("S" if self.signed else "") + f"9({self.int_digits})"
        if self.scale:
            text += f"V9({self.scale})"
        return text + _USAGE_CLAUSE[self.usage]

    def max_value(self) -> Decimal:
        digits = self.int_digits + self.scale
        return Decimal(10**digits - 1).scaleb(-self.scale)

    def fits(self, value: Decimal) -> bool:
        if value < 0 and not self.signed:
            return False
        if abs(value) > self.max_value():
            return False
        return value == value.quantize(Decimal(1).scaleb(-self.scale))


class Operand(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True)

    pic: Pic
    value: str


class Case(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True)

    case_id: str
    kind: Literal["move", "compute", "raw-move", "edit", "text-move"]
    operands: list[Operand]
    expr: Expr
    target: Pic
    initial: str
    rounded: bool
    on_size_error: bool
    sign: Sign = "ascii"
    edited: str = ""  # edit: the target's numeric-edited picture


class Expected(BaseModel):
    model_config = ConfigDict(extra="forbid", frozen=True)

    display: str
    hex: str
    size_error: bool
    source_hex: str = ""  # raw-move: the source's bytes after the MOVE
    initialized_hex: str = ""  # edit: the target after INITIALIZE


class Golden(Case):
    expect: Expected


# --------------------------------------------------------------------------
# generation
# --------------------------------------------------------------------------


def _pic(rng: random.Random, max_int: int, max_scale: int) -> Pic:
    return Pic(
        int_digits=rng.randint(1, max_int),
        scale=rng.randint(0, max_scale),
        signed=rng.random() < 0.6,
        usage=rng.choice(("display", "comp-3", "comp")),
    )


def _value(rng: random.Random, pic: Pic, *, nonzero: bool = False) -> str:
    while True:
        int_digits = rng.randint(0, pic.int_digits)
        whole = rng.randrange(10**int_digits) if int_digits else 0
        fraction = rng.randrange(10**pic.scale) if pic.scale else 0
        if pic.scale and rng.random() < 0.3:
            # Bias towards ...5 endings, which exercise ROUNDED.
            fraction = fraction - fraction % 10 + 5
        value = Decimal(whole) + Decimal(fraction).scaleb(-pic.scale)
        if pic.signed and rng.random() < 0.5:
            value = -value
        if value == 0:
            value = Decimal(0)
        if nonzero and value == 0:
            continue
        quantum = Decimal(1).scaleb(-pic.scale)
        return format(value.quantize(quantum), "f")


def _tree(rng: random.Random, leaves: int, counter: list[int]) -> Expr:
    if leaves == 1:
        counter[0] += 1
        return ["v", counter[0] - 1]
    op = rng.choice(_OPS)
    if op == "/":
        left = _tree(rng, leaves - 1, counter)
        return [op, left, _tree(rng, 1, counter)]
    split = rng.randint(1, leaves - 1)
    left = _tree(rng, split, counter)
    return [op, left, _tree(rng, leaves - split, counter)]


def divisors(expr: Expr) -> list[int]:
    """Operand indices that appear as the right-hand side of a division."""

    if expr[0] == "v":
        return []
    found = divisors(expr[1]) + divisors(expr[2])
    if expr[0] == "/":
        found += [expr[2][1]]
    return found


def generate(n: int, seed: int, sign: Sign = "ascii") -> list[Case]:
    rng = random.Random(seed)
    cases: list[Case] = []
    for index in range(n):
        kind: Literal["move", "compute"] = "move" if rng.random() < 0.25 else "compute"
        leaves = 1 if kind == "move" else rng.randint(1, 4)
        expr = _tree(rng, leaves, [0])
        need_nonzero = set(divisors(expr))
        operands = []
        for position in range(leaves):
            pic = _pic(rng, max_int=7, max_scale=4)
            operands.append(
                Operand(
                    pic=pic,
                    value=_value(rng, pic, nonzero=position in need_nonzero),
                )
            )
        target = _pic(rng, max_int=9, max_scale=6)
        cases.append(
            Case(
                case_id=f"C{index:05d}",
                kind=kind,
                operands=operands,
                expr=expr,
                target=target,
                initial=_value(rng, target),
                rounded=kind == "compute" and rng.random() < 0.5,
                on_size_error=kind == "compute" and rng.random() < 0.4,
                sign=sign,
            )
        )
    return cases


# Bytes a DISPLAY item can hold in a real file: digits most of all, then
# spaces, NULs, the overpunch letters of both conventions, other text.
_RAW_BYTES = b"0123456789" * 6 + b"  \x00{ABCI}JKRpqy-+XZa."


def generate_raw(n: int, seed: int, sign: Sign = "ascii", first: int = 0) -> list[Case]:
    """``n`` raw-move cases, numbered from ``first``, from their own random
    stream (so adding them leaves the other cases of a seed unchanged)."""

    rng = random.Random(f"raw-{seed}")
    cases: list[Case] = []
    for index in range(first, first + n):
        source = Pic(
            int_digits=rng.randint(1, 12),
            scale=rng.randint(0, 4),
            signed=rng.random() < 0.6,
            usage="display",
        )
        if rng.random() < 0.4:
            target = source
        else:
            target = Pic(
                int_digits=rng.randint(1, 12),
                scale=rng.randint(0, 4),
                signed=rng.random() < 0.6,
                usage="display",
            )
        size = source.int_digits + source.scale
        raw = bytes(rng.choice(_RAW_BYTES) for _ in range(size))
        cases.append(
            Case(
                case_id=f"C{index:05d}",
                kind="raw-move",
                operands=[Operand(pic=source, value=raw.hex().upper())],
                expr=["v", 0],
                target=target,
                initial="0",
                rounded=False,
                on_size_error=False,
                sign=sign,
            )
        )
    return cases


def _edited_picture(rng: random.Random) -> str:
    """A numeric-edited picture cobc accepts: an integer part of 9s, or
    suppression (Z or *) then 9s, or a floating string (+, - or $), with
    commas and B, 0, / insertions; a decimal part; a fixed or trailing sign,
    CR or DB, or a fixed currency sign."""

    digits = rng.randint(1, 10)
    style = rng.choice(["9", "Z", "Z", "*", "float", "float"])
    if style == "float":
        floater = rng.choice("+-$")
        floating = rng.randint(2, digits + 1)
        body = [floater] * floating + ["9"] * (digits + 1 - floating)
    else:
        floater = ""
        suppressed = rng.randint(1, digits) if style != "9" else 0
        body = [style] * suppressed + ["9"] * (digits - suppressed)
    # Commas every three positions from the right, sometimes.
    if rng.random() < 0.5 and len(body) > 3:
        for at in range(len(body) - 3, 0, -3):
            body.insert(at, ",")
    if rng.random() < 0.15 and len(body) > 2:
        body.insert(rng.randint(1, len(body) - 1), rng.choice("B0/"))
    all_suppressed = style in ("Z", "*") and "9" not in body
    scale = rng.choice([0, 0, 1, 2, 2, 3])
    fraction = ""
    if scale:
        if all_suppressed and rng.random() < 0.5:
            fraction = "." + style * scale
        else:
            fraction = "." + "9" * scale
    text = "".join(body) + fraction
    signs = ["", "+", "-", "+", "-", "CR", "DB"]
    if floater in "+-" and floater:
        sign = ""  # the floating string is the sign
    else:
        sign = rng.choice(signs)
    if sign in ("CR", "DB"):
        text += sign
    elif sign and rng.random() < 0.5:
        text = sign + text if floater != "$" else text + sign
    elif sign:
        text += sign
    if not floater and not text.startswith(("+", "-")) and rng.random() < 0.2:
        text = "$" + text
    return text


def generate_edit(
    n: int, seed: int, sign: Sign = "ascii", first: int = 0
) -> list[Case]:
    """``n`` edit cases, numbered from ``first``, from their own random
    stream: a numeric item of any usage MOVEd to a numeric-edited one."""

    rng = random.Random(f"edit-{seed}")
    cases: list[Case] = []
    for index in range(first, first + n):
        usage: Usage = rng.choice(["display", "display", "comp-3", "comp"])
        source = Pic(
            int_digits=rng.randint(1, 12),
            scale=rng.randint(0, 4),
            signed=rng.random() < 0.6,
            usage=usage,
        )
        value = "0" if rng.random() < 0.15 else _value(rng, source)
        cases.append(
            Case(
                case_id=f"C{index:05d}",
                kind="edit",
                operands=[Operand(pic=source, value=value)],
                expr=["v", 0],
                target=source,
                initial="0",
                rounded=False,
                on_size_error=False,
                sign=sign,
                edited=_edited_picture(rng),
            )
        )
    return cases


def _text(rng: random.Random, size: int) -> bytes:
    """What a card or a PARM holds: blanks, a sign, digits, a decimal point,
    a comma; sometimes a letter or a tab; sometimes more digits than fit."""

    if rng.random() < 0.15:
        return bytes(rng.choice(b"0123456789  +-.,AZx\t") for _ in range(size))
    text = " " * rng.choice([0, 0, 0, 1, 3])
    text += rng.choice(["", "", "", "+", "-"])
    text += "".join(rng.choice("0123456789") for _ in range(rng.randint(0, 14)))
    if rng.random() < 0.3:
        text += "." + "".join(
            rng.choice("0123456789") for _ in range(rng.randint(0, 5))
        )
    if rng.random() < 0.05:
        text += rng.choice([",", "-", "A", "..", " 7"])
    return text.encode("ascii")[:size].ljust(size, b" ")


def generate_text(
    n: int, seed: int, sign: Sign = "ascii", first: int = 0
) -> list[Case]:
    """``n`` text-move cases, numbered from ``first``, from their own random
    stream: an alphanumeric item MOVEd to a numeric one of any usage."""

    rng = random.Random(f"text-{seed}")
    cases: list[Case] = []
    for index in range(first, first + n):
        target = _pic(rng, 12, 4)
        size = rng.randint(1, 20)
        source = Pic(int_digits=size, scale=0, signed=False, usage="display")
        cases.append(
            Case(
                case_id=f"C{index:05d}",
                kind="text-move",
                operands=[Operand(pic=source, value=_text(rng, size).hex().upper())],
                expr=["v", 0],
                target=target,
                initial="0",
                rounded=False,
                on_size_error=False,
                sign=sign,
            )
        )
    return cases


# --------------------------------------------------------------------------
# rendering and parsing
# --------------------------------------------------------------------------


def _target_name(case: Case) -> str:
    return "T" + case.case_id[1:]


def _operand_name(case: Case, position: int) -> str:
    return "A" + case.case_id[1:] + chr(ord("A") + position)


def _expr_tokens(case: Case, expr: Expr) -> list[str]:
    if expr[0] == "v":
        return [_operand_name(case, expr[1])]
    return [
        "(",
        *_expr_tokens(case, expr[1]),
        expr[0],
        *_expr_tokens(case, expr[2]),
        ")",
    ]


def _wrap(tokens: list[str]) -> list[str]:
    lines: list[str] = []
    current = _INDENT
    for token in tokens:
        candidate = current + ("" if current == _INDENT else " ") + token
        if len(candidate) > _WIDTH and current != _INDENT:
            lines.append(current)
            candidate = _INDENT + "    " + token
        current = candidate
    lines.append(current)
    return lines


def render(cases: list[Case]) -> str:
    data: list[str] = []
    procedure: list[str] = []
    for case in cases:
        target = _target_name(case)
        if case.kind == "edit":
            source = _operand_name(case, 0)
            operand = case.operands[0]
            data.append(f"       01 {target} PIC {case.edited}.")
            data.append(f"       01 {source} PIC {operand.pic.clause()}")
            data.append(f"           VALUE {operand.value}.")
            procedure += _wrap(["INITIALIZE", target])
            procedure += _wrap(
                ["DISPLAY", f'"{case.case_id}|"', "FUNCTION", f"HEX-OF({target})"]
                + ['"|I"']
            )
            procedure += _wrap(["MOVE", source, "TO", target])
            procedure += _wrap(
                ["DISPLAY", f'"{case.case_id}|"', "FUNCTION", f"HEX-OF({target})"]
                + ['"|E"']
            )
            continue
        data.append(f"       01 {target} PIC {case.target.clause()}")
        data.append(f"           VALUE {case.initial}.")
        if case.kind == "text-move":
            source = _operand_name(case, 0)
            text = case.operands[0]
            data.append(f"       01 {source} PIC X({text.pic.int_digits})")
            data.append(f"           VALUE X'{text.value}'.")
            procedure += _wrap(["MOVE", source, "TO", target])
            procedure += _wrap(
                ["DISPLAY", f'"{case.case_id}|"', "FUNCTION", f"HEX-OF({target})"]
                + ['"|E"']
            )
            continue
        if case.kind == "raw-move":
            source = _operand_name(case, 0)
            raw = case.operands[0]
            size = raw.pic.int_digits + raw.pic.scale
            data.append(f"       01 {source}X PIC X({size})")
            data.append(f"           VALUE X'{raw.value}'.")
            data.append(f"       01 {source} REDEFINES {source}X")
            data.append(f"           PIC {raw.pic.clause()}.")
            procedure += _wrap(["MOVE", source, "TO", target])
            procedure += _wrap(
                [
                    "DISPLAY",
                    f'"{case.case_id}|"',
                    "FUNCTION",
                    f"HEX-OF({target})",
                    '"|"',
                    "FUNCTION",
                    f"HEX-OF({source})",
                    '"|R"',
                ]
            )
            continue
        for position, operand in enumerate(case.operands):
            data.append(
                f"       01 {_operand_name(case, position)} PIC {operand.pic.clause()}"
            )
            data.append(f"           VALUE {operand.value}.")
        if case.kind == "move":
            tokens = ["MOVE", _operand_name(case, 0), "TO", target]
        else:
            tokens = ["COMPUTE", target]
            if case.rounded:
                tokens.append("ROUNDED")
            tokens += ["=", *_expr_tokens(case, case.expr)]
            if case.on_size_error:
                tokens += [
                    "ON",
                    "SIZE",
                    "ERROR",
                    "DISPLAY",
                    f'"S{case.case_id[1:]}"',
                    "END-COMPUTE",
                ]
        procedure += _wrap(tokens)
        procedure += _wrap(
            [
                "DISPLAY",
                f'"{case.case_id}|"',
                target,
                '"|"',
                "FUNCTION",
                f"HEX-OF({target})",
            ]
        )
    return "\n".join(
        [
            "       IDENTIFICATION DIVISION.",
            "       PROGRAM-ID. GOLDENS.",
            "       DATA DIVISION.",
            "       WORKING-STORAGE SECTION.",
            *data,
            "       PROCEDURE DIVISION.",
            *procedure,
            "           STOP RUN.",
            "",
        ]
    )


def parse(stdout: str, cases: list[Case]) -> list[Golden]:
    shown: dict[str, tuple[str, str]] = {}
    raw: dict[str, tuple[str, str]] = {}
    initialized: dict[str, str] = {}
    size_errors: set[str] = set()
    for line in stdout.splitlines():
        if line.startswith("S") and "|" not in line:
            size_errors.add("C" + line[1:].strip())
            continue
        parts = line.split("|")
        if len(parts) == 3 and parts[2].strip() == "I":
            initialized[parts[0]] = parts[1]
        elif len(parts) == 3 and parts[2].strip() == "E":
            shown[parts[0]] = ("", parts[1])
        elif len(parts) == 4 and parts[3].strip() == "R":
            raw[parts[0]] = (parts[1], parts[2])
        elif len(parts) == 3:
            shown[parts[0]] = (parts[1], parts[2].strip())
    for case_id, (target_hex, _) in raw.items():
        shown[case_id] = ("", target_hex)
    missing = [case.case_id for case in cases if case.case_id not in shown]
    if missing:
        raise ValueError(f"no output for {len(missing)} case(s): {missing[:5]}")
    return [
        Golden(
            **case.model_dump(),
            expect=Expected(
                display=shown[case.case_id][0],
                hex=shown[case.case_id][1],
                size_error=case.case_id in size_errors,
                source_hex=raw.get(case.case_id, ("", ""))[1],
                initialized_hex=initialized.get(case.case_id, ""),
            ),
        )
        for case in cases
    ]


def record(
    n: int,
    seed: int,
    batch: int = 200,
    sign: Sign = "ascii",
    raw: int = 0,
    edit: int = 0,
    text: int = 0,
) -> list[Golden]:
    """Generate ``n`` cases (then ``raw`` raw-move, ``edit`` edit and
    ``text`` text-move ones) and record their GnuCOBOL results."""

    cases = (
        generate(n, seed, sign)
        + generate_raw(raw, seed, sign, first=n)
        + generate_edit(edit, seed, sign, first=n + raw)
        + generate_text(text, seed, sign, first=n + raw + edit)
    )
    recorded: list[Golden] = []
    for start in range(0, len(cases), batch):
        chunk = cases[start : start + batch]
        result = cobc.run(render(chunk), flags=SIGN_FLAGS[sign])
        if not result.ok:
            raise RuntimeError(
                f"batch at {start} failed: exit={result.exit_code} "
                f"timed_out={result.timed_out} stderr={result.stderr[-500:]}"
            )
        recorded += parse(result.stdout, chunk)
    return recorded


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--n", type=int, default=4000)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--batch", type=int, default=200)
    parser.add_argument("--sign", choices=sorted(SIGN_FLAGS), default="ascii")
    parser.add_argument("--raw", type=int, default=0, help="raw-move cases")
    parser.add_argument("--edit", type=int, default=0, help="edit cases")
    parser.add_argument("--text", type=int, default=0, help="text-move cases")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    recorded = record(
        args.n, args.seed, args.batch, args.sign, args.raw, args.edit, args.text
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="\n") as handle:
        for golden in recorded:
            handle.write(json.dumps(golden.model_dump(), sort_keys=True) + "\n")
    print(f"wrote {len(recorded)} golden case(s) to {args.out}")


if __name__ == "__main__":
    main()
