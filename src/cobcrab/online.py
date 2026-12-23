"""X1: online (CICS) programs through the scaffold and the gate.

A batch program runs on input files; an online program runs in a session
(``cics``): the region's files and the terminal's inputs. This module is
the session side of what ``scenarios``, ``cover``, ``scaffold`` and
``gate`` do for batch programs:

- **sessions** are generated from the program model: the files it reads
  (records from the layouts it reads them into, ``scenarios.Values``), a
  start (its transaction on a clear screen, or the program started with a
  commarea built from the records it moves DFHCOMMAREA to, as an XCTL from
  outside the region would), then inputs with an AID key and fields typed
  into the maps it receives: keys the files hold, literals of the program,
  text, nothing;
- **explore** runs candidates on a ``-ftraceall`` build and keeps those
  that reach something no kept session reached (``cover.paths``). Most
  candidates are kept sessions with a few things changed; one change is to
  send back what the screen showed, as a terminal does with the fields a
  program sent;
- **goldens** are sessions with what the cobc build did: the model's log
  of every command and the files afterwards;
- **gate** builds the port, replays its goldens, and compares it with the
  cobc build on held-out sessions; coverage is measured on the original.

The session runs the program alone (and the programs it CALLs). An XCTL to
another program of the region works and ends the task, or is PGMIDERR in
the sessions whose region lacks them, in the original and the port alike.
"""

from __future__ import annotations

import json
import os
import random
import re
import shutil
import subprocess
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from . import cics, cover, estate, oracle
from .copybook import Field, Layout
from .program import ProgramSpec, compared_literals
from .scenarios import Values

SESSIONS = 24  # random sessions before exploring
BUDGET = 10_000  # explored candidates, at most
BATCH = 24
HELD_OUT_SEED = 1_000_003
_AIDS = ["ENTER"] * 6 + ["PF3", "PF4", "PF5", "PF7", "PF7", "PF8", "PF8", "PF12"]
_AIDS += ["CLEAR", "PA1"]
_OTHER_AIDS = ["PA2", *(f"PF{n}" for n in (1, 2, 6, *range(9, 12), *range(13, 25)))]


def _aid(rng: random.Random) -> str:
    return rng.choice(_OTHER_AIDS if rng.random() < 0.05 else _AIDS)


@dataclass
class Context:
    """What sessions for one program are made of."""

    spec: ProgramSpec
    region: cics.Region
    datasets: dict[str, Layout | None]  # FILE name -> the layout read into
    maps: list[cics.MapDef]  # maps it RECEIVEs
    transids: list[str]  # transactions that start it
    commarea: list[Layout]  # the records its commarea holds, end to end
    typed: set[str]  # the map fields whose input it uses
    literals: list[str]  # what it may compare a typed field with
    compared: dict[str, list[str]]  # what it does compare each with


class _Values(Values):
    """Records for an online program, whose screens edit what they hold: a
    name is mostly letters, a number digits, a date a date (whatever else
    its name says), a one-letter code one the program has."""

    def text(self, f: Field) -> bytes:
        roll = self.rng.random()
        if "DATE" in f.base and f.length == 10 and roll < 0.8:
            y, m, d = (self.rng.randint(*r) for r in ((1990, 2035), (1, 12), (1, 28)))
            return f"{y:04d}-{m:02d}-{d:02d}".encode()
        codes = [x for x in self.literals if len(x) == 1]
        if f.length == 1 and codes and roll < 0.6:
            return self.rng.choice(codes).encode("latin-1")
        if "NAME" in f.base and self.rng.random() < 0.7:
            letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz"
            n = self.rng.randint(1, f.length)
            name = "".join(self.rng.choice(letters) for _ in range(n))
            return name.ljust(f.length).encode()
        if "NUM" in f.base and self.rng.random() < 0.8:
            return self._pool(  # type: ignore[return-value]
                ("digits", f.length),
                lambda: "".join(self.rng.choices("0123456789", k=f.length)).encode(),
            )
        return super().text(f)


def _commarea(
    program: estate.Program, spec: ProgramSpec, passed: str | None
) -> list[Layout]:
    """The records the program moves DFHCOMMAREA to, in order (``MOVE
    DFHCOMMAREA(1:n) TO a``, ``MOVE DFHCOMMAREA(n + 1:m) TO b``), else the
    one it passes on."""

    text = [t.text if not t.literal else "" for t in program.tokens]
    names: list[str] = []
    for i, word in enumerate(text[:-1]):
        if word != "MOVE" or text[i + 1] != "DFHCOMMAREA":
            continue
        for j in range(i + 2, min(i + 24, len(text) - 1)):
            if text[j] == "TO":
                if text[j + 1] not in names:
                    names.append(text[j + 1])
                break
    if not names and passed:
        names = [passed]
    records = [spec.record(name) for name in names]
    return [r.layout for r in records if r and r.layout]


def context(scanned: estate.Estate, spec: ProgramSpec) -> Context:
    program = scanned.program(spec.name)
    assert program is not None
    region = cics.region(scanned)
    values = {d.name: d.value for d in program.data if d.value}
    t = cics.translate(spec.name, cics.strip_columns(program.source.text))
    datasets: dict[str, Layout | None] = {}
    maps: list[cics.MapDef] = []
    paths: dict[str, cics.PathDef] = {}
    passed: str | None = None

    def named(value: str | None) -> str:
        """A literal, or the VALUE of the item named."""

        text = cics._literal(value or "")
        if text is None:
            text = (values.get(value or "") or "").strip("'\"")
        return text.strip().upper()

    for c in t.commands:
        target = c.value("DATASET") or c.value("FILE")
        if target is not None:
            name = named(target)
            if name in region.paths:
                paths[name] = region.paths[name]
                name = paths[name].base
            if name in region.files:
                record = c.value("INTO") or c.value("FROM")
                r = spec.record(record) if record else None
                if datasets.get(name) is None:
                    datasets[name] = r.layout if r else None
        if c.name == "RECEIVE" and c.value("MAP"):
            m = region.maps.get(named(c.value("MAP")))
            if m and m not in maps:
                maps.append(m)
        if c.name in {"RETURN", "XCTL"} and passed is None:
            passed = c.value("COMMAREA")
    transids = sorted(t for t, p in region.transactions.items() if p == spec.name)
    # The session names only the maps the program receives: SEND MAP
    # needs no definition, the model logs the output area as it is.
    region = cics.Region(
        region.transactions,
        region.files,
        {m.name: m for m in maps},
        region.applid,
        region.sysid,
        paths,
        [p for p in region.programs if scanned.program(p)],
    )
    words = {w.text for w in program.tokens if not w.literal}
    typed = {f.name for m in maps for f in m.fields if f.name + "I" in words}
    literals = sorted(
        {w.value for w in program.tokens if w.literal and 0 < len(w.value) <= 2}
        | set(spec.literals)
    )
    compared = compared_literals(
        program.tokens, spec.records, [f"{name}I" for name in sorted(typed)], moves=2
    )
    return Context(
        spec,
        region,
        datasets,
        maps,
        transids,
        _commarea(program, spec, passed),
        typed or {f.name for m in maps for f in m.fields},
        literals,
        {name[:-1]: found for name, found in compared.items()},
    )


# --------------------------------------------------------------------------
# sessions
# --------------------------------------------------------------------------


def _records(ctx: Context, values: Values, rng: random.Random) -> dict[str, bytes]:
    """Records for each file the program uses; now and then a file is left
    out of the region, as a file closed or not defined is."""

    out = {}
    for name, layout in sorted(ctx.datasets.items()):
        if rng.random() < 0.05:
            continue
        f = ctx.region.files[name]
        rows: dict[bytes, bytes] = {}
        count = rng.choice([0, 1, 2, 3, 5, 8, 12, 15, 25])
        for n in range(count):
            if layout is None:
                row = bytes(rng.choice(b"ABC0123 ") for _ in range(f.reclen))
            else:
                row = values.record(layout, f.reclen)
            key = row[f.keyoff : f.keyoff + f.keylen]
            if key in rows and n < 1000:
                # A new record next to it: a list needs more records than
                # the few keys the other files ask for.
                key = key[:-3] + f"{n:03d}".encode()
                row = row[: f.keyoff] + key + row[f.keyoff + f.keylen :]
            rows.setdefault(key, row)
        out[name] = b"".join(rows[k] for k in sorted(rows))
    return out


def _held(ctx: Context, datasets: dict[str, bytes]) -> list[list[bytes]]:
    """What the files hold, for typing, record by record: its key, and
    every field of the layout the program reads it into."""

    out = []
    for name, data in datasets.items():
        f = ctx.region.files[name]
        layout = ctx.datasets.get(name)
        spans = {(f.keyoff, f.keylen)}
        if layout is not None:
            spans |= {
                (x.offset, x.length)
                for x in layout.fields()
                if not x.subscripts and x.length <= 80 and x.offset < f.reclen
            }
        for i in range(0, len(data), f.reclen):
            row = data[i : i + f.reclen]
            out.append([row[o : o + n] for o, n in sorted(spans)])
    return out


def _literal(rng: random.Random, literals: list[str], length: int) -> bytes:
    """One of them, a number now and then with its leading zeros."""

    value = rng.choice(literals)
    if value.isdigit() and rng.random() < 0.5:
        value = value.zfill(length)
    return value.encode("latin-1")[:length]


def _typed(
    ctx: Context, held: list[list[bytes]], values: Values, rng: random.Random
) -> dict[str, bytes]:
    """Fields typed into the maps: mostly what one record holds (its key
    and, say, the password it carries), else literals, numbers, text."""

    row = rng.choice(held) if held else []
    fields: dict[str, bytes] = {}
    for m in ctx.maps:
        for f in m.fields:
            if rng.random() < (0.3 if f.name in ctx.typed else 0.97):
                continue
            pick = rng.random()
            own = ctx.compared.get(f.name)
            fits = own or [x for x in ctx.literals if len(x) <= f.length]
            if fits and rng.random() < (0.6 if own else 0.2):
                fields[f.name] = _literal(rng, fits, f.length)
                continue
            if pick < 0.55 and row:
                fit = [v for v in row if len(v) == f.length]
                value = rng.choice(fit if fit and rng.random() < 0.8 else row).strip()
                if rng.random() < 0.2:
                    value = value.lower()
            elif pick < 0.65:
                value = b" " * rng.randint(1, f.length)
            elif pick < 0.8:
                value = str(rng.randint(0, 10 ** min(f.length, 9) - 1)).encode()
            else:
                n = rng.randint(1, f.length)
                value = bytes(rng.choice(b"ABCXYZ0129 -.") for _ in range(n))
            if value:  # nothing typed is a field not typed
                fields[f.name] = value[: f.length]
    return fields


def _set(area: bytearray, x: Field, value: bytes) -> None:
    area[x.offset : x.offset + x.length] = value[: x.length].ljust(x.length)


def _leaves(layout: Layout, length: int | None = None) -> list[Field]:
    return [
        x
        for x in layout.fields()
        if x.kind != "group"
        and not x.subscripts
        and x.offset + x.length <= (layout.length if length is None else length)
    ]


def _passed(
    ctx: Context, held: list[list[bytes]], values: Values, rng: random.Random
) -> bytes:
    """A commarea: each record from its layout, with fields that hold what a
    file's record holds, a literal of the program, or nothing yet (spaces or
    low-values). Now and then only the first record, as another program of
    the region passes the part it knows."""

    out = b""
    row = rng.choice(held) if held else []
    for layout in ctx.commarea:
        area = bytearray(values.record(layout, layout.length))
        for x in _leaves(layout):
            roll = rng.random()
            fit = [v for v in row if len(v) == x.length]
            lits = [v for v in ctx.spec.literals if len(v) == x.length]
            if fit and x.length > 4 and roll < 0.5:
                _set(area, x, rng.choice(fit))
            elif x.pic is None and lits and roll < 0.6:
                _set(area, x, rng.choice(lits).encode("latin-1"))
            elif x.pic is None and roll > 0.8:
                _set(area, x, rng.choice([b" ", b"\0"]) * x.length)
        out += bytes(area)
        if rng.random() < 0.25:
            break
    return out


def screens(events: list[str]) -> list[tuple[str, bytes] | None]:
    """The last map each task sent (its name and output area), task by
    task, from the model's log."""

    out: list[tuple[str, bytes] | None] = []
    for e in events:
        if re.match(r"task \d+ \S+ \S+ aid=", e):
            out.append(None)
        m = re.match(r'SEND MAP map=(\S+) .*? from="(.*)" resp=', e)
        if m and out:
            data = re.sub(
                r"\\x([0-9A-F]{2})", lambda x: chr(int(x.group(1), 16)), m.group(2)
            )
            out[-1] = (m.group(1), data.encode("latin-1"))
    return out


def _echo(ctx: Context, shown: tuple[str, bytes] | None) -> dict[str, bytes]:
    """What a terminal sends back from the screen ``shown`` if nothing is
    typed over: the text the program put in each field it reads."""

    if shown is None:
        return {}
    out = {}
    for m in ctx.maps:
        if m.name != shown[0]:
            continue
        for f in m.fields:
            value = shown[1][f.i : f.i + f.length].strip(b"\0").rstrip()
            if f.name in ctx.typed and value:
                out[f.name] = value
    return out


def _typed_over(
    ctx: Context,
    fields: dict[str, bytes],
    held: list[list[bytes]],
    values: Values,
    rng: random.Random,
) -> dict[str, bytes]:
    """The shown ``fields`` with something typed over them: a field the
    program compares corrected as a user would, to a value it compares it
    with or by one letter or digit, a few fields typed afresh, or nothing."""

    out = dict(fields)
    if rng.random() < 0.25:
        return out  # only a key pressed, as to confirm
    edited = [n for n in sorted(out) if ctx.compared.get(n)]
    if edited and rng.random() < 0.6:
        name = rng.choice(edited)
        if rng.random() < 0.5:
            # The field with the most values to choose from, a code.
            code = max(edited, key=lambda n: len(ctx.compared[n]))
            out[code] = rng.choice(ctx.compared[code]).encode("latin-1")
            if rng.random() < 0.5:
                return out
        text = bytearray(out[name])
        at = rng.randrange(len(text))
        digit = chr(text[at]).isdigit()
        text[at] = rng.choice(b"0123456789" if digit else b"ABCNXYZ ")
        out[name] = bytes(text)
        return out
    for name, value in _typed(ctx, held, values, rng).items():
        if rng.random() < 0.15:
            out[name] = value
    return out


def random_session(ctx: Context, rng: random.Random, sign: str) -> cics.Session:
    values = _Values(rng, sign, ctx.spec.literals)
    datasets = _records(ctx, values, rng)
    held = _held(ctx, datasets)
    inputs: list[cics.Input] = []
    if ctx.transids and (rng.random() < 0.3 or not ctx.commarea):
        inputs.append(cics.Input(rng.choice(ctx.transids), _aid(rng)))
    else:
        commarea = b""
        if rng.random() < 0.9:
            commarea = _passed(ctx, held, values, rng)
        aid = _aid(rng)
        typed = _typed(ctx, held, values, rng) if rng.random() < 0.5 else {}
        inputs.append(cics.Input(None, aid, typed, start=(ctx.spec.name, commarea)))
    for _ in range(rng.randint(0, 5)):
        typed = _typed(ctx, held, values, rng)
        transid = (
            rng.choice(ctx.transids) if ctx.transids and rng.random() < 0.05 else None
        )
        inputs.append(cics.Input(transid, _aid(rng), typed))
    return cics.Session(datasets, inputs, others=rng.random() < 0.7)


def mutate(
    ctx: Context,
    parent: cics.Session,
    rng: random.Random,
    sign: str,
    events: list[str] = (),
) -> cics.Session:
    """A copy of ``parent`` with one to three things changed (``_change``);
    ``events`` is what the original did in it."""

    s = parent
    for _ in range(rng.choice([1, 1, 2, 3])):
        s = _change(ctx, s, rng, sign, screens(events))
    return s


def _join(
    ctx: Context,
    datasets: dict[str, bytes],
    inputs: list[cics.Input],
    values: Values,
    rng: random.Random,
) -> None:
    """Give a file a record whose key (or alternate key) is a value another
    file's record holds, or one typed into a field, or one the commarea
    carries: a READ by that value finds it."""

    files = [ctx.region.files[name] for name in sorted(ctx.datasets)]
    keys = [(f.name, f.keyoff, f.keylen) for f in files]
    keys += [(p.base, p.keyoff, p.keylen) for p in ctx.region.paths.values()]
    if not keys:
        return
    name, off, length = rng.choice(sorted(keys))
    f, layout = ctx.region.files[name], ctx.datasets.get(name)
    others = {k: v for k, v in datasets.items() if k != name}
    found = [v for row in _held(ctx, others) for v in row if len(v) == length]
    typed = [v for i in inputs for v in i.fields.values() if v.strip()]
    found += [v for v in typed if len(v) == length] * 3
    found += [v.zfill(length) for v in typed if v.isdigit() and len(v) < length]
    for i in inputs:
        base = 0
        for part in ctx.commarea if i.start else []:
            area = i.start[1][base : base + part.length]
            found += [
                area[x.offset : x.offset + length]
                for x in _leaves(part, len(area))
                if x.length == length
            ]
            base += part.length
    if not found or layout is None:
        return
    data = datasets.get(name, b"")  # a file left out comes back
    rows = [data[i : i + f.reclen] for i in range(0, len(data), f.reclen)]
    row = bytearray(
        rng.choice(rows)
        if rows and rng.random() < 0.5
        else values.record(layout, f.reclen)
    )
    row[off : off + length] = rng.choice(found)

    def key(r: bytes) -> bytes:
        return bytes(r[f.keyoff : f.keyoff + f.keylen])

    kept = {key(r): r for r in rows} | {key(row): bytes(row)}
    datasets[name] = b"".join(kept[k] for k in sorted(kept))


def _change(
    ctx: Context,
    parent: cics.Session,
    rng: random.Random,
    sign: str,
    shown: list[tuple[str, bytes] | None],
) -> cics.Session:
    """A copy of ``parent`` with one thing changed: a record's field set to
    a literal of the program or a new value, a record some READ will find
    (``_join``), the files filled afresh, a
    field of the commarea it starts with, an input's AID key or what was
    typed into it, the screen before it sent back, a step on from a
    screen, or an input added or dropped."""

    values = _Values(rng, sign, ctx.spec.literals)
    datasets = dict(parent.datasets)
    inputs = [
        cics.Input(i.transid, i.aid, dict(i.fields), i.start) for i in parent.inputs
    ]
    held = _held(ctx, datasets)
    kinds = ["field", "field", "files", "aid", "typed", "one", "one", "add", "drop"]
    how = rng.choice(kinds + ["echo", "echo", "echo", "passed", "passed", "others"])
    roll = rng.random()
    if roll < 0.15:
        how = "join"
    elif roll < 0.35 and shown:
        how = "next"
    others = parent.others
    if how == "join":
        _join(ctx, datasets, inputs, values, rng)
    elif how == "others":
        others = not others
    elif how == "next":
        # The user goes on from the last screen, or from one before it and
        # what came after is dropped.
        n = len(shown) - 1
        if rng.random() < 0.5:
            n = rng.randrange(len(shown))
            del inputs[n + 1 :]
        fields = _typed_over(ctx, _echo(ctx, shown[n]), held, values, rng)
        inputs.append(cics.Input(None, _aid(rng), fields))
    elif how == "echo" and shown:
        # A task's input is the terminal's, one for one while no input
        # was added or dropped.
        n = rng.randrange(len(shown))
        fields = _echo(ctx, shown[n])
        if fields:
            fields = _typed_over(ctx, fields, held, values, rng)
            if n + 1 < len(inputs):
                inputs[n + 1].fields = fields
            else:
                inputs.append(cics.Input(None, _aid(rng), fields))
    elif how == "passed" and inputs and inputs[0].start and ctx.commarea:
        program, commarea = inputs[0].start
        area, base = bytearray(commarea), 0
        for layout in ctx.commarea:
            here = area[base : base + layout.length]
            if len(here) == layout.length and rng.random() < 0.7:
                x = rng.choice(_leaves(layout))
                fresh = _passed(ctx, held, values, rng)[base : base + layout.length]
                if len(fresh) == layout.length:
                    end = x.offset + x.length
                    here[x.offset : end] = fresh[x.offset : end]
                    area[base : base + layout.length] = here
            base += layout.length
        inputs[0].start = (program, bytes(area))
    elif how == "field" and datasets:
        name = rng.choice(sorted(datasets))
        f, layout = ctx.region.files[name], ctx.datasets.get(name)
        data = bytearray(datasets[name])
        rows = len(data) // f.reclen
        free = [
            x
            for x in (_leaves(layout, f.reclen) if layout else [])
            if x.offset >= f.keyoff + f.keylen or x.offset + x.length <= f.keyoff
        ]
        spans = [(x.offset, x.length) for x in free]
        fits = [
            lit
            for lit in values.literals
            if spans and len(lit) <= max(n for _, n in spans)
        ]
        if rows and free and (not fits or rng.random() < 0.6):
            x = rng.choice(free)
            fresh = values.record(layout, f.reclen)[x.offset : x.offset + x.length]
            at = rng.randrange(rows) * f.reclen + x.offset
            data[at : at + x.length] = fresh
            datasets[name] = bytes(data)
        elif rows and spans and fits:
            o, n = rng.choice(spans)
            lit = rng.choice([x for x in fits if len(x) <= n] or [""]).encode("latin-1")
            at = rng.randrange(rows) * f.reclen + o
            data[at : at + n] = lit.ljust(n)
            datasets[name] = bytes(data)
    elif how == "files":
        fresh = _records(ctx, values, rng)
        one = rng.choice(sorted(ctx.datasets)) if ctx.datasets else ""
        if rng.random() < 0.5 and one in fresh:
            datasets[one] = fresh[one]
        else:
            datasets = fresh
    elif how == "aid" and inputs:
        rng.choice(inputs).aid = _aid(rng)
    elif how == "typed" and inputs:
        i = rng.choice(inputs)
        i.fields = _typed(ctx, held, values, rng)
    elif how == "one" and inputs and held:
        # One field of one input typed afresh from the record another
        # field of that input came from, if any.
        i = rng.choice(inputs)
        rows = [r for r in held if any(v.strip() in i.fields.values() for v in r)]
        row = rng.choice(rows or held)
        fields = [f for m in ctx.maps for f in m.fields if f.name in ctx.typed]
        lits = [x for x in ctx.literals if fields]
        if lits and rng.random() < 0.35:
            f = rng.choice(fields)
            fit = ctx.compared.get(f.name) or [x for x in lits if len(x) <= f.length]
            if fit:
                i.fields[f.name] = _literal(rng, fit, f.length)
        elif fields:
            f = rng.choice(fields)
            fit = [v for v in row if len(v) == f.length] or row
            value = rng.choice(fit).strip()[: f.length]
            if value:
                i.fields[f.name] = value
    elif how == "add":
        inputs.insert(
            rng.randint(1, len(inputs)) if inputs else 0,
            cics.Input(None, _aid(rng), _typed(ctx, held, values, rng)),
        )
    elif how == "drop" and len(inputs) > 1:
        del inputs[rng.randint(1, len(inputs) - 1)]
    return cics.Session(datasets, inputs, parent.now, others)


def sessions(
    ctx: Context, sign: str = "ebcdic", count: int = SESSIONS, seed: int = 0
) -> list[cics.Session]:
    rng = random.Random(seed)
    return [random_session(ctx, rng, sign) for _ in range(count)]


# --------------------------------------------------------------------------
# runs and coverage
# --------------------------------------------------------------------------


def parse_trace(text: str, files: dict[str, str]) -> list[tuple[str, int]]:
    """(file, line) of every statement a trace shows ran, for the files
    ``files`` maps (a compiled file's name to its path in the estate). The
    translation keeps every line where it was, so its lines are the
    original's."""

    current: str | None = None
    out: list[tuple[str, int]] = []
    for line in text.splitlines():
        if line.startswith("Source:"):
            path = line.split("'")[1] if "'" in line else ""
            current = files.get(Path(path).name)
            continue
        number, bar, _ = line.partition("|")
        if bar and current is not None and number.strip().isdigit():
            out.append((current, int(number)))
    return out


def traced_files(scanned: estate.Estate, spec: ProgramSpec) -> dict[str, str]:
    program = scanned.program(spec.name)
    assert program is not None
    out = {Path(c.resolved).name: c.resolved for c in program.copies if c.resolved}
    out[f"{spec.name}.cbl"] = spec.path
    return out


def traced_run(
    b: cics.Build, ctx: Context, files: dict[str, str], s: cics.Session, run_dir: Path
) -> tuple[cics.Outcome, set[tuple]]:
    trace = run_dir.with_name(run_dir.name + ".trace")
    try:
        out = cics.run(b, ctx.region, s, run_dir, timeout=20, trace=trace)
    except subprocess.TimeoutExpired:
        out = cics.Outcome(["timed out"], {}, -1, b"")
    finally:
        shutil.rmtree(run_dir, ignore_errors=True)
    text = trace.read_text(errors="replace") if trace.exists() else ""
    trace.unlink(missing_ok=True)
    return out, cover.paths(parse_trace(text, files))


def _is_line(feature: tuple) -> bool:
    return len(feature) == 2 and isinstance(feature[1], int)


@dataclass
class Explored:
    sessions: list[cics.Session]
    report: cover.Report


def explore(
    scanned: estate.Estate,
    ctx: Context,
    work: Path,
    sign: str = "ebcdic",
    budget: int = BUDGET,
    seed: int = 0,
) -> Explored:
    """Random sessions, kept when they reach something new on the traced
    build of the original, until every reachable paragraph is entered or
    the budget is spent."""

    work = work.resolve()  # the trace file is named from the run directory
    b = cics.build(scanned, [ctx.spec.name], work / "traced", sign, ("-ftraceall",))
    files = traced_files(scanned, ctx.spec)
    rng = random.Random(seed)
    seen: set[tuple] = set()
    kept: list[cics.Session] = []
    logs: list[list[str]] = []  # what the original did in each
    ran: dict[tuple, list[int]] = {}  # a statement -> the kept that run it
    tried = 0

    def lines() -> cover.Lines:
        return {f for f in seen if _is_line(f)}

    def parent() -> int:
        """A kept session, mostly one that runs a statement few do: what is
        not reached yet is near there."""

        if rng.random() < 0.3:
            return rng.randrange(len(kept))
        near = list(ran)
        weights = [1 / len(ran[f]) ** 2 for f in near]
        return rng.choice(ran[rng.choices(near, weights)[0]])

    batch = sessions(ctx, sign, SESSIONS, seed)
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
        while batch:
            runs = list(
                pool.map(
                    lambda a, base=tried: traced_run(
                        b, ctx, files, a[1], work / f"try{base + a[0]}"
                    ),
                    enumerate(batch),
                )
            )
            tried += len(batch)
            for s, (out, features) in zip(batch, runs, strict=True):
                # A run that did not finish is no golden: nothing to compare.
                if out.exit_code == 0 and features - seen:
                    seen |= features
                    for f in sorted(f for f in features if _is_line(f)):
                        ran.setdefault(f, []).append(len(kept))
                    kept.append(s)
                    logs.append(out.events)
            if not cover.report(ctx.spec, lines()).missed or tried >= budget:
                break
            batch = []
            for _ in range(BATCH):
                if not kept or rng.random() < 0.15:
                    batch.append(random_session(ctx, rng, sign))
                    continue
                n = parent()
                batch.append(mutate(ctx, kept[n], rng, sign, logs[n]))
    return Explored(kept, cover.report(ctx.spec, lines()))


# --------------------------------------------------------------------------
# goldens
# --------------------------------------------------------------------------


def _latin1(data: bytes) -> str:
    return data.decode("latin-1")


def golden(
    name: str, ctx: Context, programs: list[str], s: cics.Session, out: cics.Outcome
) -> dict:
    return {
        "name": name,
        "session": cics.session_text(ctx.region, programs, s),
        "images": {k: _latin1(v) for k, v in s.datasets.items()},
        "events": out.events,
        "stdout": _latin1(out.stdout),
        "datasets": {k: _latin1(v) for k, v in out.datasets.items()},
    }


def record(
    scanned: estate.Estate,
    ctx: Context,
    found: list[cics.Session],
    work: Path,
    sign: str = "ebcdic",
    prefix: str = "session",
    b: cics.Build | None = None,
) -> list[dict]:
    b = b or cics.build(scanned, [ctx.spec.name], work / "build", sign)
    out = []
    for n, s in enumerate(found):
        o = cics.run(b, ctx.region, s, work / f"{prefix}-{n:03d}")
        out.append(golden(f"{prefix}-{n:03d}", ctx, b.programs, s, o))
    return out


def write_goldens(path: Path, goldens: list[dict]) -> None:
    path.write_text(
        "".join(json.dumps(g, sort_keys=True) + "\n" for g in goldens),
        encoding="utf-8",
        newline="\n",
    )


def record_goldens(
    scanned: estate.Estate, spec: ProgramSpec, crate: Path, work: Path, sign: str
) -> tuple[int, cover.Report]:
    ctx = context(scanned, spec)
    explored = explore(scanned, ctx, work / "explore", sign)
    goldens = record(scanned, ctx, explored.sessions, work / "record", sign)
    write_goldens(crate / "tests" / "goldens.jsonl", goldens)
    (crate / "COVERAGE.md").write_text(
        coverage_md(spec, len(goldens), explored.report),
        encoding="utf-8",
        newline="\n",
    )
    return len(goldens), explored.report


# --------------------------------------------------------------------------
# the port
# --------------------------------------------------------------------------


def run_port(
    binary: Path, ctx: Context, programs: list[str], s: cics.Session, run_dir: Path
) -> cics.Outcome:
    cics.prepare(run_dir, ctx.region, programs, s)
    try:
        ran = subprocess.run(
            [str(binary)], cwd=run_dir, capture_output=True, timeout=60
        )
    except subprocess.TimeoutExpired:
        return cics.Outcome(["the port did not finish"], {}, -1, b"")
    return cics.outcome(run_dir, s, ran)


def differences(want: dict, got: cics.Outcome) -> list[str]:
    out = []
    events = want["events"]
    for n, (a, b) in enumerate(zip(events, got.events, strict=False)):
        if a != b:
            out.append(f"event {n + 1}: cobc {a[:160]!r}, port {b[:160]!r}")
            break
    if len(events) != len(got.events) and not out:
        out.append(f"{len(events)} events from cobc, {len(got.events)} from the port")
    for name, data in want["datasets"].items():
        if got.datasets.get(name, b"").decode("latin-1") != data:
            out.append(f"{name} differs afterwards")
    if got.stdout.decode("latin-1") != want["stdout"]:
        out.append(f"DISPLAYed {got.stdout[:160]!r}, cobc {want['stdout'][:160]!r}")
    if got.exit_code != 0:
        tail = got.stderr.decode("latin-1", "replace").strip()[-200:]
        out.append(f"the port exited {got.exit_code}: {tail}")
    return out


# --------------------------------------------------------------------------
# the scaffold's files for an online program
# --------------------------------------------------------------------------


def lib_rs(spec: ProgramSpec) -> str:
    from .scaffold import _source_doc, paragraph_methods

    start = next(iter(spec.paragraphs), None)
    begin = (
        f"{start.name}, {start.file}:{start.start}" if start else "the first statement"
    )
    out = [
        f"//! {spec.name}, an online (CICS) program, ported to Rust from",
        f"//! `{spec.path}`.",
        "//!",
        "//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,",
        "//! `src/generated/` holds the records and storage (regenerated, never",
        "//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build",
        "//! of the original ran under the CICS model (`cobol-cics`). Each",
        "//! paragraph is a method below with its COBOL source; replace every",
        "//! `todo!()` with its translation. Each EXEC CICS is a call on",
        "//! `self.cics`; a command that ends the task (RETURN, an XCTL that",
        "//! works, ABEND, a condition not handled) returns `Err(Leave)`.",
        "",
        "// The scaffold's stubs; remove once every paragraph is translated.",
        "#![allow(dead_code, unreachable_code, unused_variables, unused_mut)]",
        "",
        "pub mod generated;",
        "",
        "pub use cobol_cics::{Abend, Cics, Leave};",
        "use generated::storage::Storage;",
        "",
        "/// The program in one task: the region, the commarea it was given",
        "/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.",
        "pub struct Program<'a> {",
        "    cics: &'a mut Cics,",
        "    commarea: Vec<u8>,",
        "    s: Storage,",
        "}",
        "",
        f"/// Run {spec.name} in a task: what the region calls.",
        "pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {",
        "    let mut program = Program {",
        "        cics,",
        "        commarea: commarea.to_vec(),",
        '        s: Storage::new(b""),',
        "    };",
        "    cobol_cics::finished(program.main())",
        "}",
        "",
        "impl Program<'_> {",
        f"    /// The task, from the PROCEDURE DIVISION (`{spec.path}:"
        f"{spec.procedure_line}`) to GOBACK",
        "    /// or a command that ends it.",
        "    fn main(&mut self) -> Result<(), Leave> {",
        f'        todo!("start at {begin}")',
        "    }",
    ]
    for p, method in paragraph_methods(spec):
        where = f"{p.file}:{p.start}-{p.end}"
        title = (
            "Statements before the first paragraph"
            if p.name == "(start)"
            else f"`{p.name}`"
        )
        out += [
            "",
            f"    /// {title} (`{where}`).",
            "    ///",
            *_source_doc(p.text),
            f"    fn {method}(&mut self) -> Result<(), Leave> {{",
            f'        todo!("{p.name}, {where}")',
            "    }",
        ]
    out += ["}", ""]
    return "\n".join(out)


def main_rs(spec: ProgramSpec, crate: str) -> str:
    return "\n".join(
        [
            f"//! `{crate}`: {spec.name} in the session in the working directory",
            "//! (`SESSION` and the images it names), as the cobc build of the",
            "//! original runs it; writes `EVENTS` and `<FILE>.OUT`.",
            "",
            "fn main() {",
            "    let programs: &[(&str, cobol_cics::Program)] =",
            f'        &[("{spec.name}", {crate}::run)];',
            "    std::process::exit(cobol_cics::main_with(programs));",
            "}",
            "",
        ]
    )


def goldens_rs(spec: ProgramSpec, crate: str) -> str:
    return f"""\
//! Replays `goldens.jsonl`: sessions with what the GnuCOBOL build of the
//! original {spec.name} did in each under the CICS model, recorded by
//! `python -m cobcrab.scaffold goldens`. Every command the port gives
//! the model, and what it got, must be the original's, in order; so must
//! what it DISPLAYs and the records the files hold afterwards.
//!
//! Generated by `cobcrab.scaffold`; do not edit.

use cobol_cics::{{run, Program, Session}};
use serde_json::Value;
use std::panic::{{catch_unwind, AssertUnwindSafe}};

fn latin1(value: &Value) -> Vec<u8> {{
    value
        .as_str()
        .unwrap_or_default()
        .chars()
        .map(|c| c as u32 as u8)
        .collect()
}}

fn replay(case: &Value) -> Vec<String> {{
    let images = &case["images"];
    let text = case["session"].as_str().unwrap_or_default();
    let session = Session::parse(text, &|file| {{
        let name = file.strip_suffix(".IMG").unwrap_or(file);
        Ok(latin1(&images[name]))
    }});
    let session = match session {{
        Ok(s) => s,
        Err(why) => return vec![format!("the session does not parse: {{why}}")],
    }};
    let find = |name: &str| (name == "{spec.name}").then_some({crate}::run as Program);
    let ran = catch_unwind(AssertUnwindSafe(|| run(session, &find)));
    let Ok(cics) = ran else {{
        return vec!["the port panicked".to_string()];
    }};
    let mut differences = Vec::new();
    let want: Vec<&str> = case["events"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if let Some(n) = (0..want.len().max(cics.log.len()))
        .find(|&n| want.get(n).copied() != cics.log.get(n).map(String::as_str))
    {{
        differences.push(format!(
            "event {{}}: cobc {{:?}}, port {{:?}}",
            n + 1,
            want.get(n),
            cics.log.get(n)
        ));
    }}
    let want = latin1(&case["stdout"]);
    if cics.displayed != want {{
        differences.push(format!(
            "DISPLAY: cobc {{:?}}, port {{:?}}",
            String::from_utf8_lossy(&want),
            String::from_utf8_lossy(&cics.displayed)
        ));
    }}
    let datasets = cics.datasets();
    if let Some(files) = case["datasets"].as_object() {{
        for (name, image) in files {{
            let got = datasets.iter().find(|(n, _)| n == name).map(|(_, d)| d);
            if got != Some(&latin1(image)) {{
                differences.push(format!("{{name}} differs afterwards"));
            }}
        }}
    }}
    differences
}}

#[test]
fn port_reproduces_the_recorded_gnucobol_sessions() {{
    let text = include_str!("goldens.jsonl");
    let cases: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        !cases.is_empty(),
        "no goldens: python -m cobcrab.scaffold goldens"
    );
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| {{
            let differences = replay(case);
            (!differences.is_empty())
                .then(|| format!("{{}}: {{}}", case["name"], differences.join(", ")))
        }})
        .collect();
    assert!(
        failed.is_empty(),
        "{{}} of {{}} sessions differ:\\n{{}}",
        failed.len(),
        cases.len(),
        failed.join("\\n")
    );
}}
"""


def coverage_md(spec: ProgramSpec, goldens: int, report: cover.Report) -> str:
    r = report
    out = [
        f"# What the goldens cover in {spec.name}",
        "",
        "Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the",
        f"CICS model, over the {goldens} golden sessions: generated from the",
        "files the program reads, the maps it receives and the commarea it",
        "passes, and kept when they took a path no earlier one took. The port",
        "is checked only where a golden goes.",
        "",
        f"- Paragraphs entered: {r.entered} of the {r.paragraphs} reachable ones"
        + (f" ({len(r.dead)} dead: {', '.join(r.dead)})" if r.dead else "")
        + ".",
        f"- Statements run: {r.covered} of {r.statements}.",
    ]
    if r.unentered:
        out += ["", "## Paragraphs no golden enters", ""]
        out += [f"- {u}" for u in r.unentered]
    if r.missed:
        out += [
            "",
            "## Statements no golden runs",
            "",
            "No golden checks these, so translate them with extra care.",
            "",
        ]
        for file, line in r.missed:
            p = spec.paragraph_at(file, line)
            text = p.text[line - p.start][6:72].strip() if p else ""
            where = f" ({p.name})" if p else ""
            out.append(f"- `{file}:{line}`{where}: `{text}`")
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------
# the gate
# --------------------------------------------------------------------------


def costs(
    b: cics.Build,
    binary: Path,
    ctx: Context,
    found: list[cics.Session],
    work: Path,
) -> tuple[float, float, float, float]:
    """CPU seconds and peak MiB of the cobc build and of the port over the
    sessions: (cobc CPU, cobc peak, port CPU, port peak)."""

    from . import measure

    totals = [0.0, 0.0, 0.0, 0.0]
    for n, s in enumerate(found):
        for k, (command, programs) in enumerate(
            ((b.executable, b.programs), (binary, [ctx.spec.name]))
        ):
            d = work / f"{n:04d}-{k}"
            cics.prepare(d, ctx.region, programs, s)
            if k == 0:
                shutil.copyfile(b.table, d / "CICS.TAB")
            env = oracle.environment(cics.cob_current_date(s))
            sample, _ = measure.timed([command], d, env)
            totals[2 * k] += sample.user + sample.sys
            totals[2 * k + 1] = max(totals[2 * k + 1], sample.rss_mib)
    return totals[0], totals[1], totals[2], totals[3]


def gate(
    scanned: estate.Estate,
    spec: ProgramSpec,
    crate: Path,
    work: Path,
    sign: str = "ebcdic",
    budget: int = BUDGET,
    seed: int = HELD_OUT_SEED,
):
    """The gate's checks for an online program: it builds clean, replays
    its goldens, does what the cobc build does on held-out sessions, and
    the sessions reach every paragraph; shadow runs need a terminal
    workload, which an estate's files do not record."""

    from .gate import BUDGET_CPU, BUDGET_RSS_MIB, Check, Verdict, _cargo, package_name

    work = work.resolve()
    target = work / "target"
    checks: list[Check] = []
    built = _cargo(crate, target, "build", "--quiet", "--release", "--bins")
    fmt = _cargo(crate, target, "fmt", "--check")
    clippy = _cargo(
        crate, target, "clippy", "--quiet", "--all-targets", "--", "-D", "warnings"
    )
    problems = [
        what
        for what, done in (("build", built), ("fmt", fmt), ("clippy", clippy))
        if done.returncode != 0
    ]
    checks.append(
        Check(
            "builds",
            not problems,
            "build, fmt and clippy clean"
            if not problems
            else f"{', '.join(problems)} failed: "
            + (built.stderr or fmt.stdout or clippy.stderr).strip()[-300:],
        )  # fmt: skip
    )
    if built.returncode != 0:
        return Verdict(spec.name, crate, checks)
    binary = target / "release" / package_name(crate)
    tested = _cargo(crate, target, "test", "--quiet", "--release")
    tail = (tested.stdout + tested.stderr).strip().splitlines()
    checks.append(
        Check(
            "goldens",
            tested.returncode == 0,
            "cargo test passes" if tested.returncode == 0 else (tail or ["failed"])[-1],
        )
    )

    ctx = context(scanned, spec)
    explored = explore(scanned, ctx, work / "explore", sign, budget, seed)
    b = cics.build(scanned, [spec.name], work / "cobc" / "build", sign)
    held_out = record(
        scanned, ctx, explored.sessions, work / "cobc", sign, "held-out", b
    )
    found: dict[str, list[str]] = {}
    for g, s in zip(held_out, explored.sessions, strict=True):
        got = run_port(binary, ctx, [spec.name], s, work / "port" / g["name"])
        diffs = differences(g, got)
        if diffs:
            found[g["name"]] = diffs
    first = next(iter(found.items()), None)
    checks.append(
        Check(
            "held out",
            not found,
            f"equal on {len(held_out)} new sessions"
            if not found
            else f"{len(found)} of {len(held_out)} differ; {first[0]}: {first[1][0]}",
        )  # fmt: skip
    )
    checks.append(
        Check(
            "shadow",
            None,
            "an online program's workload is its terminal sessions, "
            "which the estate does not record",
        )
    )
    r = explored.report
    checks.append(
        Check(
            "coverage",
            r.complete,
            r.line() + ("" if r.complete else f"; not entered: {r.unentered}"),
        )
    )
    cobc_cpu, cobc_rss, port_cpu, port_rss = costs(
        b, binary, ctx, explored.sessions, work / "timed"
    )
    ratio = port_cpu / cobc_cpu if cobc_cpu else 0.0
    within = ratio <= BUDGET_CPU and port_rss <= BUDGET_RSS_MIB
    checks.append(
        Check(
            "budget",
            within,
            f"CPU {port_cpu:.3f} s against cobc's {cobc_cpu:.3f} s "
            f"({ratio:.2f}x, budget {BUDGET_CPU}x); peak {port_rss:.1f} MiB "
            f"against {cobc_rss:.1f} (budget {BUDGET_RSS_MIB:.0f}); "
            f"{len(explored.sessions)} sessions, "
            "GnuCOBOL 3.2 on x86 with the CICS model",
        )
    )
    return Verdict(spec.name, crate, checks)


def brief_md(spec: ProgramSpec) -> str:
    """What the brief adds for an online program."""

    return f"""
## Online: {spec.name} runs on the CICS model

The original runs translated under cobc with the model `cobol-cics`
links in; the port runs on the same model, so every EXEC CICS is a call
on `self.cics` that logs what the original's would. The goldens compare
that log, command by command, what each DISPLAYed, and the files
afterwards.

- EXEC CICS `X` is the `Cics` method of its name (`read`, `send_map`,
  `return_`, `xctl`, ...), with the areas the command names; copy an
  output area back into its record (`as_bytes_mut()`).
- A command with RESP stores the code it returns (RESP2 is 0). One
  without RESP or NOHANDLE, under no HANDLE CONDITION for its code,
  abends the task: `self.cics.unhandled(resp)?`.
- RETURN, an XCTL that works and ABEND end the task: `Err(Leave::Ended)`
  after the call (`Err(self.cics.abend(code).into())` for ABEND).
- HANDLE ABEND LABEL is `self.cics.handle("ABEND LABEL")`; while it is
  active an abend goes to the label once: when a paragraph returns
  `Err(Leave::Abend(_))`, `main` asks `self.cics.take_abend_exit()` and
  if true runs the label's paragraph.
- A FILE that is the path of an alternate index is read as the original
  reads it: DUPKEY (15) when more than one record has the key.
- What the program reads of DFHCOMMAREA past EIBCALEN is low-values.
- EIBCALEN, EIBAID and the rest are `self.cics.eib`; DFHCOMMAREA is the
  `commarea` the task was given. FUNCTION CURRENT-DATE is
  `self.cics.current_date()`, the session's time.
- DISPLAY is `self.cics.display(&[..])`, a numeric item as
  `Field::display` gives it (a PIC S9(9) COMP item shows ten digits). EIBAID by name is
  `self.cics.eib.key()` (`"ENTER"`, `"PF3"`, ...).
- `cobol_record::runtime` has what screens keep asking for: `blank` (`=
  SPACES OR LOW-VALUES`), `before_space` (DELIMITED BY SPACE),
  `string_into` (STRING), `literal` (a numeric literal to MOVE). A
  commarea another program filled can hold anything: compare its numbers
  as `x_stored().whole()`, and compute with `x_stored().operand()`,
  which read such bytes as cobc does.
- SEND MAP and SEND TEXT name their flags in the order ERASE, ERASEAUP,
  CURSOR, FREEKB, ALARM, DATAONLY, MAPONLY, FRSET, as the model logs them.
- Each task starts from fresh storage, as the original does when the
  region CANCELs it after each task.
"""
