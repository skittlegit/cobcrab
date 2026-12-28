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

A subprogram that only CICS programs CALL has sessions of its own: each
task CALLs it once, on items its callers could pass, and its RETURN-CODE and
the items afterwards are logged (``cics.main_source``).

The session runs the program alone (and the programs it CALLs). An XCTL to
another program of the region works and ends the task, or is PGMIDERR in
the sessions whose region lacks them, in the original and the port alike.
"""

from __future__ import annotations

import calendar
import functools
import json
import os
import random
import re
import runpy
import shutil
import subprocess
from collections import Counter
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import TYPE_CHECKING

from . import cics, cover, estate, ims, mq, oracle, sql
from .copybook import Field, Layout
from .program import (
    SERVICES,
    ProgramSpec,
    cics_text,
    compared_literals,
    condition_values,
    forms,
    joined,
    of,
)
from .scenarios import Values

if TYPE_CHECKING:
    from collections.abc import Callable

    from .changes import Change

SESSIONS = 24  # random sessions before exploring
BUDGET = 10_000  # explored candidates, at most
BATCH = 24
FAIR = 2_000  # candidates before giving up for want of anything new
STALE = 8  # batches one session is gone on from without anything new
TOGETHER = 3  # fields a correction changes at most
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
    # The form it tests a typed field for (``program.forms``), and the
    # values of its condition names, by length.
    forms: dict[str, list[str]] = field(default_factory=dict)
    conditions: dict[int, list[str]] = field(default_factory=dict)
    # The fields it checks together (``program.joined``).
    joined: list[tuple[list[tuple[str, int]], list[str]]] = field(default_factory=list)
    # A subprogram: the literals its callers pass as each of its items.
    given: list[list[str]] = field(default_factory=list)
    # It subtracts from 999999999: a time is kept as its complement.
    complements: bool = False
    # The fields of a list's rows (``_overlaid``), with the item of each.
    rows: dict[str, str] = field(default_factory=dict)
    # The commands it and the programs it LINKs to give, with the conditions
    # one may fail with (``cics.Session.faults``).
    faults: dict[str, list[str]] = field(default_factory=dict)
    # Those of them that lead to code of the program's own: what exploring
    # tries. ``failed`` makes the others fail too.
    handled: dict[str, list[str]] = field(default_factory=dict)
    # What it compares each item of its commarea with, and the one-word
    # literals it has.
    passes: dict[str, list[str]] = field(default_factory=dict)
    words: list[str] = field(default_factory=list)
    # The containers it GETs, a child task: the channel, the name, and the
    # record each is read into.
    containers: list[tuple[str, str, Layout]] = field(default_factory=list)
    # The queues it names, and what it takes a message for.
    queues: list[str] = field(default_factory=list)
    messages: mq.Form | None = None


class _Values(Values):
    """Records for an online program, whose screens edit what they hold: a
    name is mostly letters, a number digits, a date a date (whatever else
    its name says), a one-letter code one the program has."""

    def text(self, f: Field) -> bytes:
        roll = self.rng.random()
        dated = "DATE" in f.base or "YYYY" in f.base
        if dated and f.length == 10 and roll < 0.8:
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
    """DFHCOMMAREA itself if the program gives it back; the records it moves
    DFHCOMMAREA to, in order (``MOVE DFHCOMMAREA(1:n) TO a``, ``MOVE
    DFHCOMMAREA(n + 1:m) TO b``); else the one it passes on."""

    if spec.given_back:
        area = spec.record("DFHCOMMAREA")
        return [area.layout] if area and area.layout else []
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


def _value(program: estate.Program, name: str) -> list[str]:
    """The literals the program may put in an item: its VALUE, those MOVEd
    to it, and the VALUE of an item MOVEd to it."""

    values = {d.name: d.value for d in program.data if d.value}
    found = [values.get(name)]
    text = program.tokens
    for i, t in enumerate(text[:-3]):
        if t.literal or t.text != "MOVE":
            continue
        source, j = text[i + 1], i + 2
        while text[j].text in {"OF", "IN"}:
            j += 2
        if text[j].text != "TO":
            continue
        for target in text[j + 1 :]:
            if target.literal or target.text in estate._VERBS:
                break
            if target.text == name:
                found.append(
                    source.value if source.literal else values.get(source.text)
                )
    return sorted({v for v in found if v and v.strip()})


def _given(scanned: estate.Estate, spec: ProgramSpec) -> list[list[str]]:
    """What the callers of a subprogram pass as each item."""

    out: list[set[str]] = [set() for _ in spec.using]
    for name in spec.callers:
        caller = scanned.program(name)
        assert caller is not None
        text = caller.tokens
        for i, t in enumerate(text[:-2]):
            if t.text != "CALL" or text[i + 1].value != spec.name:
                continue
            passed = [w.text for w in text[i + 3 : i + 3 + 2 * len(out)]]
            for k, item in enumerate([w for w in passed if w != ","][: len(out)]):
                out[k].update(_value(caller, item))
    return [sorted(v) for v in out]


def _overlaid(
    spec: ProgramSpec, maps: list[cics.MapDef], words: set[str]
) -> dict[str, str]:
    """The map fields the program knows by its own names, field -> item: a
    list screen's map redefined as rows that OCCUR."""

    out = {}
    for m in maps:
        at = {(f.i, f.length): f.name for f in m.fields}
        for r in spec.records:
            if r.layout is None or r.layout.root.redefines != f"{m.name}I":
                continue
            if r.name == f"{m.name}O":  # the map's own output
                continue
            for x in r.layout.fields():
                if x.kind != "group" and x.base in words and (x.offset, x.length) in at:
                    out[at[x.offset, x.length]] = x.base
    return out


def subprogram_context(scanned: estate.Estate, spec: ProgramSpec) -> Context:
    """A subprogram runs alone, on its items: no file, no terminal."""

    return Context(
        spec,
        cics.Region({}, {}, {}),
        {},
        [],
        [],
        [r.layout for r in spec.linkage if r.layout],
        set(),
        list(spec.literals),
        {},
        given=_given(scanned, spec),
    )


# What a command may fail with whatever the session's files hold: an I/O
# error, a file closed or full, a region or a Db2 that does not answer. All of
# them whether or not the program looks at the response: a port that forgets
# the abend of one that does not is wrong too (X12).
_FILE = ["ILLOGIC", "IOERR", "NOTOPEN", "SYSIDERR"]
_FAULTS = {
    "READ": _FILE,
    "WRITE": [*_FILE, "NOSPACE"],
    "REWRITE": _FILE,
    "DELETE": _FILE,
    "STARTBR": _FILE,
    "READNEXT": _FILE,
    "READPREV": _FILE,
    "ENDBR": ["INVREQ", "SYSIDERR"],
    "LINK": ["INVREQ", "PGMIDERR", "SYSIDERR"],
    "SYNCPOINT": ["INVREQ"],
    "DELAY": ["INVREQ"],
    "ENQ": ["INVREQ", "SYSIDERR"],
    "DEQ": ["INVREQ", "SYSIDERR"],
    "SEND": ["INVREQ"],
    "RECEIVE": ["INVREQ"],
    "RETURN": ["INVREQ", "LENGERR"],
    "INQUIRE": ["INVREQ"],
    "SET": ["INVREQ"],
    "RUN": ["INVREQ", "TRANSIDERR"],
    "PUT": ["CHANNELERR", "CONTAINERERR"],
    "GET": ["CHANNELERR", "CONTAINERERR", "LENGERR"],
    "FETCH": ["INVREQ"],
    "RETRIEVE": ["ENDDATA", "IOERR", "LENGERR"],
}
# These fail for a reason outside the program: without RESP, the abend is all
# that comes of it.
_ABEND_ONLY = {
    "SEND", "RECEIVE", "RETURN", "INQUIRE", "SET", "RUN", "PUT", "GET", "FETCH"
}  # fmt: skip
# How a child task ends that does not end as it would (``CHILD``, of the nth
# RUN TRANSID), whatever its program is.
_CHILD = ["LATE", "LATE", "SECERROR", "AICA"]
_SQL_FAULTS = ["-904", "-911"]  # a resource not available; a deadlock


def _labels(commands: list[cics.Command]) -> dict[str, list[str]]:
    """The conditions HANDLE CONDITION has a label for, by the commands that
    can go there: any without a response of its own, not only the one the
    program had in mind."""

    found = [
        name
        for c in commands
        if c.name == "HANDLE" and c.has("CONDITION")
        for name, label in c.options
        if label
    ]
    bare = {c.name for c in commands if not (c.has("RESP") or c.has("NOHANDLE"))}
    return dict.fromkeys(sorted(bare & set(_FAULTS)), found) if found else {}


def _faults(
    commands: list[cics.Command], text: str, spec: ProgramSpec, codes: list[str]
) -> dict[str, list[str]]:
    """The conditions the program tests for count most. ``codes``: the abend
    codes its exit tests for, which a program it LINKs to can end with."""

    tested = set(re.findall(r"\bDFHRESP\s*\(\s*(\w+)\s*\)", text, re.I))
    out = {}
    labels = _labels(commands)
    given = {c.name for c in commands if c.name != "RETURN" or c.has("TRANSID")}
    for name in sorted(given & set(_FAULTS)):
        ours = [c for c in _FAULTS[name] if c in tested]
        out[name] = _FAULTS[name] + ours * 3
        if name in labels:
            out[name] += labels[name] * len(out[name])
    if any(c.name == "RUN" for c in commands):
        out["CHILD"] = _CHILD
    out |= {name: how for name, how in mq.FAULTS.items() if name in spec.calls}
    if codes and spec.links:
        out["LINK"] += [f"ABEND {code}" for code in [*codes, "AICA"]]
    if spec.sql:
        out["SQL"] = _SQL_FAULTS
    if spec.ims:
        out |= ims.online_faults(spec.ims)
    return out


def _calls(scanned: estate.Estate) -> list[estate.Call]:
    return [c for p in scanned.programs for c in p.calls]


def _moved(program: estate.Program, value: str) -> str:
    """A name a command gives: a literal, or the one MOVEd to the item."""

    text = cics._literal(value)
    if text is None:
        text = next(iter(_value(program, value)), "")
    return text.strip().upper()


def context(scanned: estate.Estate, spec: ProgramSpec) -> Context:
    if spec.subprogram:
        return subprogram_context(scanned, spec)
    program = scanned.program(spec.name)
    assert program is not None
    region = cics.region(scanned)
    values = {d.name: d.value for d in program.data if d.value}
    text = cics_text(program, spec.translated)
    t = cics.translate(spec.name, text, cics.commarea(program))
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
    containers = []
    if any(c.target == spec.name and c.via == "run" for c in _calls(scanned)):
        for c in t.commands:
            into = spec.record(c.value("INTO") or "") if c.name == "GET" else None
            if into and into.layout:
                channel, name = (
                    _moved(program, c.value(option) or "")
                    for option in ("CHANNEL", "CONTAINER")
                )
                containers.append((channel, name, into.layout))
    transids = sorted(t for t, p in region.transactions.items() if p == spec.name)
    codes = [c.value("ABCODE") for c in t.commands if c.name == "ASSIGN"]
    tested = compared_literals(program.tokens, spec.records, [c for c in codes if c])
    faults = _faults(
        t.commands,
        text,
        spec,
        sorted({v for found in tested.values() for v in found}),
    )
    asked = {c.name for c in t.commands if c.has("RESP")} | set(_labels(t.commands))
    asked |= set(mq.FAULTS)
    handled = {k: v for k, v in faults.items() if k in asked or k not in _ABEND_ONLY}
    # A Db2 table is a file of its rows, by its primary key.
    tables = {t.short: t for t in (spec.sql.tables if spec.sql else [])}
    dli = spec.ims
    complements = False
    # The programs it LINKs to run in its sessions, on their files and tables.
    for below in cics.links(scanned, spec.name):
        theirs = context(scanned, of(scanned, below))
        for name, layout in theirs.datasets.items():
            datasets[name] = datasets.get(name) or layout
        tables |= theirs.region.tables
        dli = dli or theirs.region.ims
        complements = complements or theirs.complements
        faults = theirs.faults | faults
        handled = theirs.handled | handled
    rows = {
        name: cics.FileDef(name, t.name, t.layout.length, *t.key_span)
        for name, t in tables.items()
    }
    datasets |= {name: t.layout for name, t in tables.items()}
    if dli:  # a segment type is one too, the dependent's by its root's key first
        root, child = dli.segments
        for s, start, length in (
            (root, root.start, root.key_len),
            (child, 0, root.key_len + child.key_len),
        ):
            layout = dli.layouts[s.name]
            rows[s.name] = cics.FileDef(s.name, s.name, layout.length, start, length)
            datasets[s.name] = layout
    # The session names only the maps the program receives: SEND MAP
    # needs no definition, the model logs the output area as it is.
    region = cics.Region(
        region.transactions,
        region.files | rows,
        {m.name: m for m in maps},
        region.applid,
        region.sysid,
        paths,
        [p for p in region.programs if scanned.program(p)],
        tables,
        dli,
        region.uctran,
    )
    # The symbolic map declares every field; the procedure names those used.
    text = [w.text for w in program.tokens]
    procedure = program.tokens[text.index("PROCEDURE") :]
    words = {w.text for w in procedure if not w.literal}
    in_rows = _overlaid(spec, maps, words)
    items = {
        f.name: f"{f.name}I" for m in maps for f in m.fields if f.name + "I" in words
    } | in_rows
    typed = set(items)
    literals = sorted(
        {w.value for w in program.tokens if w.literal and 0 < len(w.value) <= 2}
        | set(spec.literals)
    )
    compared = compared_literals(
        program.tokens, spec.records, sorted(set(items.values())), moves=2
    )
    compared = {f"{f}I": compared[i] for f, i in sorted(items.items()) if i in compared}
    # What it compares most fields with stands for nothing typed: no value
    # of any of them.
    counts = Counter(v for found in compared.values() for v in found)
    common = {v for v, n in counts.items() if n > max(3, len(compared) / 2)}
    lengths = {f"{f.name}I": f.length for m in maps for f in m.fields}
    messages = mq.form(procedure, spec.records) if "MQGET" in spec.calls else None
    commarea = messages.layouts if messages else _commarea(program, spec, passed)
    leaves = sorted({x.base for part in commarea for x in _leaves(part)})
    passes = compared_literals(program.tokens, spec.records, leaves, moves=2)
    return Context(
        spec,
        region,
        datasets,
        maps,
        transids,
        commarea,
        typed or {f.name for m in maps for f in m.fields},
        literals,
        {
            name[:-1]: [v for v in found if v not in common]
            for name, found in compared.items()
        },
        {name[:-1]: form for name, form in forms(program.tokens, lengths).items()},
        condition_values(spec.records),
        [
            ([(name[:-1], length) for name, length in parts], values)
            for parts, values in joined(program.tokens, spec.records, lengths)
        ],
        complements=complements or any(re.fullmatch("9{6,}", w) for w in words),
        rows=in_rows,
        faults=faults,
        handled=handled,
        passes={name: found for name, found in passes.items() if found},
        words=sorted(
            {
                w.value.strip()
                for w in program.tokens
                if w.literal and re.fullmatch("[A-Z][A-Za-z]{1,11} *", w.value)
            }
        ),
        containers=containers,
        queues=mq.queues(program.tokens) if set(mq.CALLS) & set(spec.calls) else [],
        messages=messages,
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
                if ctx.region.ims and name == ctx.region.ims.segments[1].name:
                    area = bytearray(row)
                    _stamped(ctx, area, layout, values, rng)
                    row = bytes(area)
            key = row[f.keyoff : f.keyoff + f.keylen]
            if not f.keylen:  # a table without a key keeps every row
                key = b"%06d" % n
            elif key in rows and n < 1000:
                # A new record next to it: a list needs more records than
                # the few keys the other files ask for.
                key = key[:-3] + f"{n:03d}".encode()[-len(key) :]
                row = row[: f.keyoff] + key + row[f.keyoff + f.keylen :]
            rows.setdefault(key, row)
        out[name] = b"".join(rows[k] for k in sorted(rows))
    _under(ctx, out, rng)
    return out


def _under(ctx: Context, datasets: dict[str, bytes], rng: random.Random) -> None:
    """Give the dependents of an IMS database roots it has: most of them one
    root's, for a list to have more than a page of."""

    if ctx.region.ims is None:
        return
    root, child = ctx.region.ims.segments
    roots, rows = datasets.get(root.name), datasets.get(child.name)
    if not roots or not rows:
        return
    keys = [
        roots[i + root.start : i + root.start + root.key_len]
        for i in range(0, len(roots), root.length)
    ]
    first, n = rng.choice(keys), root.key_len + child.length
    moved = {}
    for i in range(0, len(rows), n):
        key = first if rng.random() < 0.7 else rng.choice(keys)
        row = key + rows[i + root.key_len : i + n]
        moved.setdefault(row[: root.key_len + child.key_len], row)
    datasets[child.name] = b"".join(moved[k] for k in sorted(moved))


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
                if not x.subscripts
                and x.length <= 80
                and x.offset < f.reclen
                # The length of a table's VARCHAR is nothing anyone sees.
                and not (name in ctx.region.tables and x.base.endswith("-LEN"))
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


def _formed(form: list[str], rng: random.Random) -> bytes:
    """A value of the form a program tests a field for; where that is a
    date's, YYYY-MM-DD by any separator, mostly a date."""

    digit = "0123456789"
    text = "".join(rng.choice(accepted) if accepted else " " for accepted in form)
    if [n for n, accepted in enumerate(form) if accepted != digit] == [4, 7]:
        if len(form) == 10:
            return _date(f"YYYY{text[4]}MM{text[7]}DD", rng)
    return text.encode("latin-1")


def _said(ctx: Context, shown: tuple[str, bytes]) -> str:
    """What a screen says in the fields nothing is typed into."""

    said = [
        shown[1][f.i : f.i + f.length].strip(b"\0 ")
        for m in ctx.maps
        if m.name == shown[0]
        for f in m.fields
        if f.name not in ctx.typed
    ]
    return b"\n".join(filter(None, said)).decode("latin-1")


def _place(ctx: Context, shown: tuple[str, bytes] | None) -> tuple[str, str] | None:
    """Where a user is: the field the cursor is on, and what the screen
    says, digits (the clock) aside."""

    cursor = _cursor(ctx, shown)
    if cursor is None or shown is None:
        return None
    return cursor.name, re.sub(r"\d", "", _said(ctx, shown))


def _found(events: list[str]) -> int:
    """How many files and tables a session read a record of, 0 if its last
    READ (or SELECT) of one found none: what is typed on after that is about
    no record at all."""

    last = {}
    for e in events:
        if m := re.match(r"READ dataset=(\S+) .*resp=(\w+)$", e):
            last[m[1]] = m[2] == "NORMAL"
        elif m := re.match(
            r"SQL SELECT (?!COUNT).* FROM (?!SYSIBM)(\S+).* sqlcode=(-?\d+)$", e
        ):
            last[m[1]] = m[2] == "0"
        elif m := re.match(r"DLI\.GU (\S+) .*status=(\w+)$", e):
            last[m[1]] = m[2] == "ok"
    return len(last) if last and all(last.values()) else 0


def _just_read(events: list[str]) -> bool:
    """Whether its last task read a record: the screen shows it as it is,
    with nothing typed over it yet."""

    last = max((n for n, e in enumerate(events) if e.startswith("task ")), default=0)
    return any(
        e.startswith(("READ ", "SQL SELECT ", "DLI.G")) and "SYSIBM." not in e
        for e in events[last:]
    )


def _further(ctx: Context, before: list[str], after: list[str]) -> bool:
    """Whether a step loses nothing: not the records the session was about,
    nor what the form had, as CLEAR and a key that reads the record again
    do. A correction changes a field, or a few checked together."""

    shown, now = ((screens(e) or [None])[-1] for e in (before, after))
    was, still = _echo(ctx, shown), _echo(ctx, now)
    kept = sum(still.get(name) == value for name, value in was.items())
    return _found(after) >= _found(before) and kept >= len(was) - TOGETHER


def _correct(
    ctx: Context,
    fields: dict[str, bytes],
    f: cics.MapField,
    held: list[list[bytes]],
    rng: random.Random,
) -> dict[str, bytes]:
    """The shown ``fields`` with the one the cursor is on typed afresh and,
    now and then, those the program checks together with it."""

    out = dict(fields)
    together = [
        found for found in ctx.joined if f.name in {name for name, _ in found[0]}
    ]
    if together and rng.random() < 0.4:
        parts, values = rng.choice(together)
        value = rng.choice(values).encode("latin-1")
        for name, length in parts:
            out[name] = value[:length] + out.get(name, b"")[length:]
            value = value[length:]
    else:
        out[f.name] = _corrected(ctx, f, held, rng)
    return {name: value for name, value in out.items() if value}


def _corrected(
    ctx: Context, f: cics.MapField, held: list[list[bytes]], rng: random.Random
) -> bytes:
    """What a user types in the field a program put the cursor on, as it
    does on the one at fault: a value of the form it wants, one it compares
    the field with or a condition name has, a number that fills the field, a
    small one, a word, what a record holds, or a part of it (the year of a
    date: screens show dates and telephone numbers in parts)."""

    if f.name in ctx.forms and rng.random() < 0.5:
        return _formed(ctx.forms[f.name], rng)
    pools = [ctx.compared.get(f.name, []), ctx.conditions.get(f.length, [])]
    pools = [p for p in pools if p]
    pools.append([str(rng.randint(10 ** (f.length - 1), 10**f.length - 1))])
    pools.append([str(rng.randint(1, 12)).zfill(f.length)])
    letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    pools.append(["".join(rng.choices(letters, k=rng.randint(1, f.length)))])
    values = [v.decode("latin-1") for row in held for v in row if v.strip(b"\0 ")]
    parts = [part for v in values for part in re.split(r"[^A-Za-z0-9]+", v)]
    for found in ([v for v in vs if len(v) == f.length] for vs in (values, parts)):
        if found:
            pools.append(found)
    return rng.choice(rng.choice(pools)).encode("latin-1")[: f.length]


def _typed(
    ctx: Context, held: list[list[bytes]], values: Values, rng: random.Random
) -> dict[str, bytes]:
    """Fields typed into the maps: mostly what one record holds (its key
    and, say, the password it carries), else literals, numbers, text."""

    row = rng.choice(held) if held else []
    fields: dict[str, bytes] = {}
    # Now and then every field, each in the form the program wants.
    filled = rng.random() < 0.2
    for m in ctx.maps:
        for f in m.fields:
            if rng.random() < (0.3 if f.name in ctx.typed else 0.97):
                if not filled or f.name not in ctx.typed:
                    continue
            form = ctx.forms.get(f.name)
            if form and rng.random() < (0.9 if filled else 0.3):
                value = _formed(form, rng)
                if value:
                    fields[f.name] = value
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
    if ctx.spec.subprogram:
        return _items(ctx, values, rng)
    for layout in ctx.commarea:
        area = bytearray(values.record(layout, layout.length))
        for x in _leaves(layout):
            roll = rng.random()
            fit = [v for v in row if len(v) == x.length]
            if x.pic is not None and rng.random() < 0.95:  # a number is digits
                fit = [v for v in fit if v[:-1].isdigit()]
            lits = [v for v in ctx.spec.literals if len(v) == x.length]
            known = [v for v in ctx.passes.get(x.base, []) if len(v) <= x.length]
            if known and rng.random() < 0.5:
                value = rng.choice(known)
                if x.pic is None:
                    _set(area, x, value.encode("latin-1"))
                elif re.fullmatch(r"[+-]?\d+", value):
                    _set(area, x, values.encode(x, int(value) * 10**x.pic.scale))
            elif x.pic is None and x.length > 12 and ctx.words and 0.6 < roll < 0.7:
                # A text whose first word is one the program knows: a title.
                rest = bytes(area[x.offset : x.offset + x.length])
                _set(area, x, rng.choice(ctx.words).encode("latin-1") + b" " + rest)
            elif fit and x.length > 4 and roll < 0.5:
                _set(area, x, rng.choice(fit))
            elif x.pic is None and lits and roll < 0.6:
                _set(area, x, rng.choice(lits).encode("latin-1"))
            elif x.pic is None and roll > 0.8:
                _set(area, x, rng.choice([b" ", b"\0"]) * x.length)
        _dated(area, layout, rng)
        out += bytes(area)
        if rng.random() < 0.25:
            break
    return out


_DATE_PARTS = {"DAY": 2, "DD": 2, "MONTH": 2, "MM": 2, "YEAR": 4, "YYYY": 4}


def _dated(area: bytearray, layout: Layout, rng: random.Random) -> None:
    """Mostly a date where the record has a day, a month and a year in a
    row, in any order: one a person living may be born on, a hundred years
    more, or one to come."""

    parts = []
    for x in sorted(_leaves(layout), key=lambda x: x.offset):
        part = x.base.rpartition("-")[2]
        if x.pic and x.pic.usage == "display" and _DATE_PARTS.get(part) == x.length:
            parts.append(("Y" if x.length == 4 else part[0], x))
    for three in zip(parts, parts[1:], parts[2:], strict=False):
        ends = [x.offset + x.length for _, x in three]
        joined = [x.offset for _, x in three][1:] == ends[:2]
        if {part for part, _ in three} != {"D", "M", "Y"} or not joined:
            continue
        if rng.random() < 0.15:
            continue
        year = rng.choice([rng.randint(1925, 2005)] * 3 + [rng.randint(1600, 2100)])
        date = {"Y": year, "M": rng.randint(1, 12), "D": rng.randint(1, 28)}
        if rng.random() < 0.1:  # the last of a month, or the day after it
            date["D"] = rng.randint(29, 32)
        for part, x in three:
            area[x.offset : x.offset + x.length] = b"%0*d" % (x.length, date[part])


def _stamped(
    ctx: Context, area: bytearray, layout: Layout, values: Values, rng: random.Random
) -> None:
    """Mostly the dates and times a record has: YYMMDD, and HHMMSS with its
    thousandths, as its complement where the program keeps it so."""

    for x in _leaves(layout):
        size = x.pic.int_digits if x.pic else x.length
        if size < 6 or rng.random() < 0.1:
            continue
        if x.base.endswith("DATE") and size == 6:
            text = f"{rng.randint(0, 99):02d}{rng.randint(1, 12):02d}"
            text += f"{rng.randint(1, 28):02d}"
        elif "TIME" in x.base:
            text = f"{rng.randint(0, 23):02d}{rng.randint(0, 59):02d}"
            text += f"{rng.randint(0, 59):02d}{rng.randint(0, 999):03d}"
            text = text[:size].ljust(size, "0")
            if x.pic and ctx.complements:  # so that the latest comes first
                text = "".join(str(9 - int(c)) for c in text)
        else:
            continue
        end = x.offset + x.length
        area[x.offset : end] = values.encode(x, int(text)) if x.pic else text.encode()


def _linked(
    ctx: Context,
    held: list[list[bytes]],
    values: Values,
    rng: random.Random,
    inputs: list[cics.Input],
) -> None:
    """One more LINK to the program: with a commarea of its own, mostly with
    the dates and times one has, or with one of those before it, a field
    changed now and then."""

    before = [i.start[1] for i in inputs if i.start]
    fresh = _passed(ctx, held, values, rng)
    [layout] = ctx.commarea
    area = bytearray(fresh)
    _stamped(ctx, area, layout, values, rng)
    if before and rng.random() < 0.6:
        area = bytearray(rng.choice(before))
        if rng.random() < 0.6:
            x = rng.choice(_leaves(layout))
            end = x.offset + x.length
            area[x.offset : end] = fresh[x.offset : end]
    inputs.append(cics.Input(None, "ENTER", start=(ctx.spec.name, bytes(area))))


def _child(
    ctx: Context, held: list[list[bytes]], values: Values, rng: random.Random
) -> cics.Input:
    """The program started as a child task: with its containers, now and
    then without one, or with one that is too long or too short."""

    given = []
    for channel, name, layout in ctx.containers:
        roll = rng.random()
        if roll < 0.1:
            continue
        data = values.record(layout, layout.length)
        if roll < 0.2:
            data = (data + b"MORE")[: rng.choice([layout.length // 2, len(data) + 4])]
        given.append((channel, name, data))
    if not given and rng.random() < 0.5:  # the channel, without the container
        given = [(channel, "OTHER", b"?") for channel, _, _ in ctx.containers[:1]]
    return cics.Input(rng.choice(ctx.transids), containers=given)


def _items(ctx: Context, values: Values, rng: random.Random) -> bytes:
    """What a subprogram is CALLed with: what its callers pass, where that
    is a literal, a date written as a date picture among those says, or
    anything its record can hold."""

    given = [
        rng.choice(lits) if lits and rng.random() < 0.95 else None for lits in ctx.given
    ]
    picture = next((g for g in given if g and set("YMD") <= set(g)), None)
    out = b""
    for r, layout, lit in zip(ctx.spec.linkage, ctx.commarea, given, strict=True):
        if lit is not None:
            item = lit.encode("latin-1")
        elif "DATE" in r.name and picture and rng.random() < 0.9:
            item = _date(picture, rng)
        else:
            item = values.record(layout, layout.length)
        out += item[: layout.length].ljust(layout.length)
    return out


def _date(picture: str, rng: random.Random) -> bytes:
    """A date by a YYYY, MM, DD picture: any, or one with a year, month or
    day the calendar or the picture does not have, cut short, or blank."""

    roll = rng.random()
    if roll < 0.05:
        return b""
    year = rng.choice([rng.randint(1900, 2099), rng.randint(0, 9999), 1582])
    month, day = rng.randint(1, 12), rng.randint(1, 28)
    if roll < 0.4:
        month, day = rng.randint(0, 13), rng.randint(0, 32)
    text = picture.replace("YYYY", f"{year:04d}")
    text = text.replace("MM", f"{month:02d}").replace("DD", f"{day:02d}")
    if roll > 0.9:
        text = text[: rng.randrange(len(text))]
    elif roll > 0.8:
        at = rng.randrange(len(text))
        text = text[:at] + rng.choice("A -/0\0") + text[at + 1 :]
    return text.encode("latin-1")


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


def _cursor(ctx: Context, shown: tuple[str, bytes] | None) -> cics.MapField | None:
    """The field the program put the cursor on (a length of -1) in the
    screen ``shown``, if it reads it."""

    for m in ctx.maps:
        if shown is not None and m.name == shown[0]:
            for f in m.fields:
                if f.name in ctx.typed and shown[1][f.l : f.l + 2] == b"\xff\xff":
                    return f
    return None


def _protected(shown: tuple[str, bytes], f: cics.MapField) -> bool:
    """Whether the program protected a field in the screen ``shown``: no
    terminal types into one. The attribute is its 3270 character, whose
    EBCDIC code has the bit; low-values leave the map's own attribute, and so
    does MAPONLY, which sends no data."""

    a = shown[1][f.f] if shown[1] else 0
    return a != 0 and bool(chr(a).encode("cp037")[0] & 0x20)


def _retyped(
    ctx: Context,
    shown: tuple[str, bytes] | None,
    held: list[list[bytes]],
    values: Values,
    rng: random.Random,
) -> dict[str, bytes]:
    """The screen ``shown`` sent back with something typed over it. Protected
    fields come back as they were, but for one session in ten: a program
    cannot count on it."""

    fields = _echo(ctx, shown)
    out = _typed_over(ctx, fields, _cursor(ctx, shown), held, values, rng)
    if shown is None or rng.random() < 0.1:
        return out
    fixed = {
        f.name
        for m in ctx.maps
        if m.name == shown[0]
        for f in m.fields
        if _protected(shown, f)
    }
    out = {name: value for name, value in out.items() if name not in fixed}
    return out | {name: v for name, v in fields.items() if name in fixed}


def _chosen(ctx: Context, fields: dict[str, bytes], rng: random.Random) -> bool:
    """A row of the list chosen, by a code typed next to it."""

    codes = [n for n in sorted(ctx.rows) if ctx.compared.get(n)]
    if codes:
        name = rng.choice(codes)
        fields[name] = _literal(rng, ctx.compared[name], 1)
    return bool(codes)


def _typed_over(
    ctx: Context,
    fields: dict[str, bytes],
    cursor: cics.MapField | None,
    held: list[list[bytes]],
    values: Values,
    rng: random.Random,
) -> dict[str, bytes]:
    """The shown ``fields`` with something typed over them: the one the
    ``cursor`` is on typed afresh (``_corrected``), a field the program
    compares corrected as a user would, to a value it compares it
    with or by one letter or digit, a few fields typed afresh, or nothing."""

    out = dict(fields)
    if rng.random() < 0.25:
        return out  # only a key pressed, as to confirm
    if rng.random() < 0.3 and _chosen(ctx, out, rng):
        return out
    if cursor is not None and rng.random() < 0.5:
        return _correct(ctx, out, cursor, held, rng)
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
    return _possible(ctx, _random_session(ctx, rng, sign))


def _possible(ctx: Context, s: cics.Session) -> cics.Session:
    """The session with tables Db2 could hold, and a database IMS could."""

    if ctx.region.tables:
        s.datasets = sql.valid(list(ctx.region.tables.values()), s.datasets)
    if ctx.region.ims:
        s.datasets = ims.possible(ctx.region.ims, s.datasets)
    return s


def _failures(
    ctx: Context, rng: random.Random, events: list[str] = ()
) -> list[tuple[str, int, str]]:
    """One or two commands of a session that fail, or none; mostly some the
    original gave in it (``events``)."""

    given = Counter(e.split(" ", 1)[0] for e in events if e != "RETURN")
    given["CHILD"] = given["RUN"]
    given = {command: given[command] for command in ctx.handled if given[command]}
    out = {}
    for _ in range(rng.choice([1, 1, 1, 2]) if ctx.handled else 0):
        if given and rng.random() < 0.8:
            command = rng.choice(sorted(given))
            last = given[command]
            n = last if rng.random() < 0.5 else rng.randint(1, last)
        else:
            command = rng.choice(sorted(ctx.handled))
            n = rng.choice([1, 1, 1, 2, 2, 3, 4, 5])
        out[command, n] = rng.choice(ctx.handled[command])
    return [(command, n, how) for (command, n), how in sorted(out.items())]


def _command(event: str) -> str:
    """An event without the data in it: a command, what it is on and what it
    gave back."""

    if event.startswith("task "):
        return "task"
    bare = re.sub(r'(?:\s\w+=)?"(?:[^"\\]|\\.)*"', "", event)
    # A child task and its channel are numbered as they start.
    bare = re.sub(r"\b(CHILD|REPLY)\d+", r"\1", bare)
    return re.sub(r"(?<![\w-])(?<!sqlcode=)(?<!reason=)-?\d[\d.]*(?!\w)", "", bare)


def failed(
    ctx: Context, kept: list[cics.Session], logs: list[list[str]], rng: random.Random
) -> list[cics.Session]:
    """Every command the original gave (``logs``) once more, failing. What it
    comes after tells two of the same kind apart, as the log has no lines.
    Chance alone may never make the one fail that a port gets wrong."""

    where: dict[tuple[str, str], tuple[int, str, int]] = {}
    size = [sum(map(len, s.datasets.values())) + len(s.inputs) for s in kept]
    for k, events in enumerate(logs):
        given: Counter[str] = Counter()
        before = ""
        for event in events:
            command, said = event.split(" ", 1)[0], _command(event)
            # RETURN without TRANSID does not fail.
            if command in ctx.faults and event != "RETURN":
                given[command] += 1
                at = (before, re.split(" resp=| sqlcode=| compcode=| status=", said)[0])
                if at not in where or size[k] < size[where[at][0]]:
                    where[at] = (k, command, given[command])
            before = said
    out = []
    for k, command, n in where.values():
        known = {(c, m): how for c, m, how in kept[k].faults}
        if (command, n) in known:
            continue
        known[command, n] = rng.choice(ctx.faults[command])
        faults = [(c, m, how) for (c, m), how in sorted(known.items())]
        out.append(replace(kept[k], faults=faults))
    return out


def _numbers(layout: Layout) -> list[Field]:
    usages = {"display", "comp-3"}
    return [x for x in _leaves(layout) if x.pic and x.pic.usage in usages]


def _uses(
    program: estate.Program, spec: ProgramSpec
) -> dict[str, list[tuple[str, int]]]:
    """The statements that name each item, (file, line)."""

    out: dict[str, list[tuple[str, int]]] = {}
    for t in program.tokens:
        before = [s for s in spec.statements if s[0] == t.file and s[1] <= t.line]
        if not t.literal and before and max(before) not in out.setdefault(t.text, []):
            out[t.text].append(max(before))
    return out


def _odd(x: Field, value: bytes, rng: random.Random) -> list[bytes]:
    """What a number's item may hold that is no number: nothing yet, or text;
    if it is signed, digits with a last byte that has no sign, or is none of
    cobc's, or a first one that libcob takes for LOW- or HIGH-VALUES."""

    out = [rng.choice([b" ", b"\0", b"\xff", b"A", b"?"]) * x.length]
    if x.pic and x.pic.usage == "comp-3":  # a digit past 9, a sign of any kind
        at = rng.randrange(x.length)
        out.append(value[:-1] + bytes([value[-1] & 0xF0 | rng.randrange(16)]))
        out.append(value[:at] + bytes([rng.randrange(256)]) + value[at + 1 :])
        return out
    if x.pic and x.pic.signed:
        digits = value[:-1] if value[:-1].isdigit() else b"0" * (x.length - 1)
        out.append(digits + bytes([rng.choice(b"\0zu*?\xff")]))
        out.append(rng.choice([b"\0", b"\xff"]) + digits[1:] + value[-1:])
        out.append(digits + bytes([rng.choice(b"05 ")]))
    return out


def odd(
    ctx: Context,
    kept: list[cics.Session],
    ran: dict[tuple, list[int]],
    uses: dict[str, list[tuple[str, int]]],
    rng: random.Random,
) -> list[cics.Session]:
    """Every number the program is passed, and every one in a file's record,
    once more as something that is none, in a session that runs a statement
    that names it (``ran``, ``uses``). A comparison alone can change such an
    item (``Stored::read``), and the one LINKed from sees it. A table's
    column holds what its type allows."""

    sound = {k for k, s in enumerate(kept) if not s.faults and not s.db2}
    name = ctx.spec.name
    out = []

    def tries(x: Field, fit: list[int]) -> list[tuple[int, cics.Session]]:
        """Which of ``_odd``, and the session it goes into."""

        there = []
        for at in uses.get(x.base, []):
            here = [k for k in ran.get(at, []) if k in fit]
            there.append([k for k in here if k in sound] or here)
        there = [ks for ks in there if ks]
        rng.shuffle(there)
        kinds = len(_odd(x, b"0" * x.length, rng))
        if not there:  # it is only passed on
            fit = [k for k in fit if k in sound] or fit
            return [(rng.randrange(kinds), kept[rng.choice(fit)])] if fit else []
        return [
            (n % kinds, kept[rng.choice(there[n % len(there)])])
            for n in range(max(kinds, min(len(there), 6)))
        ]

    def passed(s: cics.Session, size: int) -> list[int]:
        return [
            n
            for n, i in enumerate(s.inputs)
            if i.start and i.start[0] == name and len(i.start[1]) >= size
        ]

    def given(s: cics.Session, n: int, area: bytes) -> cics.Session:
        inputs = [*s.inputs]
        inputs[n] = replace(inputs[n], start=(name, area))
        return replace(s, inputs=inputs)

    base = 0
    for layout in ctx.commarea:
        for x in _numbers(layout):
            at, end = base + x.offset, base + x.offset + x.length
            fit = [k for k, s in enumerate(kept) if passed(s, end)]
            for kind, s in tries(x, fit):
                # In every LINK: which of them gets that far is not known.
                for k in passed(s, end):
                    area = s.inputs[k].start[1]
                    value = _odd(x, area[at:end], rng)[kind]
                    s = given(s, k, area[:at] + value + area[end:])
                out.append(s)
        base += layout.length
    out += _odd_messages(ctx, kept, tries, rng)
    fit = [k for k in sorted(sound) if passed(kept[k], 2)]
    if ctx.spec.given_back and fit:  # a LINK with less than the program knows
        for size in (0, rng.randrange(1, base)):
            s = kept[rng.choice(fit)]
            k = rng.choice(passed(s, 2))
            out.append(given(s, k, s.inputs[k].start[1][:size]))
    for file, layout in sorted(ctx.datasets.items()):
        f = ctx.region.files[file]
        fit = [k for k, s in enumerate(kept) if s.datasets.get(file)]
        if layout is None or file in ctx.region.tables:
            continue
        for x in _numbers(layout):
            end = x.offset + x.length
            key = x.offset < f.keyoff + f.keylen and end > f.keyoff
            if key or end > f.reclen:
                continue
            for kind, s in tries(x, fit):
                rows = bytearray(s.datasets[file])
                for row in range(0, len(rows), f.reclen):
                    span = slice(row + x.offset, row + end)
                    rows[span] = _odd(x, bytes(rows[span]), rng)[kind]
                out.append(replace(s, datasets=s.datasets | {file: bytes(rows)}))
    return out


def _odd_messages(
    ctx: Context,
    kept: list[cics.Session],
    tries: Callable[[Field, list[int]], list[tuple[int, cics.Session]]],
    rng: random.Random,
) -> list[cics.Session]:
    """The same of the numbers in its messages, if they are a record, and of
    each once more with only its first byte none (X17)."""

    if ctx.messages is None or ctx.messages.parts:
        return []
    queue = f"{ctx.transids[0]}.REQUEST"
    out = []
    base = 0
    for layout in ctx.messages.layouts:
        for x in _numbers(layout):
            at, end = base + x.offset, base + x.offset + x.length

            def holds(s: cics.Session, end: int = end) -> bool:
                return any(len(m.data) >= end for m in s.queues.get(queue, []))

            chosen = tries(x, [k for k, s in enumerate(kept) if holds(s)])
            for kind, s in [*chosen, *((-1, s) for _, s in chosen[:1])]:
                found = []
                for m in s.queues[queue]:
                    value = m.data[at:end]
                    if len(m.data) >= end:
                        cut = rng.choice([b"\0", b"\xff"]) + value[1:]
                        value = cut if kind < 0 else _odd(x, value, rng)[kind]
                    found.append(replace(m, data=m.data[:at] + value + m.data[end:]))
                out.append(replace(s, queues=s.queues | {queue: found}))
        base += layout.length
    return out


def _refailed(
    ctx: Context,
    before: list[tuple[str, int, str]],
    rng: random.Random,
    events: list[str],
) -> list[tuple[str, int, str]]:
    """One more failure on top of those before it, others, or none."""

    roll = rng.random()
    if before and roll < 0.2:
        return []
    more = _failures(ctx, rng, events)
    if roll < 0.6:
        known = {(command, n): how for command, n, how in [*before, *more]}
        return [(command, n, how) for (command, n), how in sorted(known.items())]
    return more


def _now(rng: random.Random) -> tuple[int, int, int, int, int, int]:
    """A time for the session: leap years and month ends among them."""

    year = rng.choice([2000, 2022, 2023, 2024, 2100])
    month = rng.choice([1, 2, 2, 3, 4, 6, 7, 9, 11, 12])
    last = calendar.monthrange(year, month)[1]
    day = rng.choice([1, last, rng.randint(1, last)])
    return year, month, day, rng.randrange(24), rng.randrange(60), rng.randrange(60)


def _db2(ctx: Context, rng: random.Random) -> str:
    """Now and then another application locks the tables, or Db2 is down."""

    if not ctx.region.tables or rng.random() > 0.1:
        return ""
    return rng.choice(["locked", "locked", "down"])


def _orphan(ctx: Context, s: cics.Session, rng: random.Random) -> None:
    """Now and then no row, or only the first, refers to another table's:
    a row with none that refers to it can be deleted."""

    children = sorted(t.short for t in ctx.region.tables.values() if t.foreign)
    if children and rng.random() < 0.15:
        name = rng.choice(children)
        if name in s.datasets:
            kept = rng.choice([0, 1]) * ctx.region.files[name].reclen
            s.datasets[name] = s.datasets[name][:kept]


def _random_session(ctx: Context, rng: random.Random, sign: str) -> cics.Session:
    values = _Values(rng, sign, ctx.spec.literals)
    datasets = _records(ctx, values, rng)
    held = _held(ctx, datasets)
    inputs: list[cics.Input] = []
    if ctx.spec.subprogram:
        for _ in range(rng.randint(1, 4)):
            items = _items(ctx, values, rng)
            inputs.append(cics.Input(None, "ENTER", start=(ctx.spec.name, items)))
        return cics.Session({}, inputs)
    if ctx.containers:
        for _ in range(rng.randint(1, 3)):
            inputs.append(_child(ctx, held, values, rng))
        failing = _failures(ctx, rng) if rng.random() < 0.5 else []
        return cics.Session(datasets, inputs, faults=failing)
    if ctx.messages:
        return _queued(ctx, datasets, held, values, rng)
    if ctx.spec.given_back:
        for _ in range(rng.randint(1, 4)):
            _linked(ctx, held, values, rng, inputs)
        failing = _failures(ctx, rng) if rng.random() < 0.3 else []
        return cics.Session(datasets, inputs, db2=_db2(ctx, rng), faults=failing)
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
    others = rng.random() < 0.7
    failing = _failures(ctx, rng) if rng.random() < 0.05 else []
    db2 = _db2(ctx, rng)
    return cics.Session(datasets, inputs, others=others, db2=db2, faults=failing)


def _message(
    ctx: Context, held: list[list[bytes]], values: Values, rng: random.Random
) -> mq.Message:
    """A request: what the program takes a message for, now and then cut
    short, longer than the program has room for, empty or some text."""

    assert ctx.messages is not None
    data = ctx.messages.message(_passed(ctx, held, values, rng)).rstrip()
    roll = rng.random()
    if roll < 0.05:
        data = data[: rng.randrange(len(data) + 1)]
    elif roll < 0.1:
        data = data.ljust(rng.choice([500, 501, 1000, 1001, 1500]))
    elif roll < 0.12:
        data = rng.choice([b"", b"HELLO"])
    reply = rng.choice([*ctx.queues, f"{ctx.transids[0]}.REPLY"])
    kind = rng.choice([mq.REQUEST] * 4 + [mq.DATAGRAM])
    if kind == mq.DATAGRAM and rng.random() < 0.5:
        reply = ""
    ids = [bytes(rng.choices(b"ABCDEF0123456789", k=24)) for _ in range(2)]
    return mq.Message(kind, ids[0], rng.choice([b"", ids[1]]), reply, data)


def _begun(ctx: Context, rng: random.Random) -> cics.Input:
    """The transaction as MQ's trigger monitor begins it; now and then for a
    queue that is not there, with nothing or half a message, or typed at a
    terminal."""

    transid = rng.choice(ctx.transids)
    data = mq.trigger(f"{ctx.transids[0]}.REQUEST", transid)
    roll = rng.random()
    if roll < 0.03:
        return cics.Input(transid)
    if roll < 0.06:
        data = mq.trigger("NO.SUCH.QUEUE", transid)
    elif roll < 0.09:
        data = rng.choice([b"", data[:56], data + b"MORE"])
    return cics.Input(transid, data=data)


def _queued(
    ctx: Context,
    datasets: dict[str, bytes],
    held: list[list[bytes]],
    values: Values,
    rng: random.Random,
) -> cics.Session:
    """Messages on the queue the program is begun for, and one task or a few."""

    queues = {name: [] for name in [*ctx.queues, f"{ctx.transids[0]}.REPLY"]}
    if rng.random() < 0.05:
        del queues[rng.choice(sorted(queues))]
    count = rng.choice([0, 1, 1, 2, 3, 5])
    queues[f"{ctx.transids[0]}.REQUEST"] = [
        _message(ctx, held, values, rng) for _ in range(count)
    ]
    inputs = [_begun(ctx, rng) for _ in range(rng.choice([1, 1, 1, 2, 3]))]
    failing = _failures(ctx, rng) if rng.random() < 0.3 else []
    return cics.Session(
        datasets, inputs, _now(rng), db2=_db2(ctx, rng), faults=failing, queues=queues
    )


def _requeued(
    ctx: Context,
    parent: cics.Session,
    rng: random.Random,
    sign: str,
    events: list[str],
) -> cics.Session:
    """A copy of a session with messages with one thing changed: a record a
    message asks for is there, a message, a task, a queue, or what fails."""

    values = _Values(rng, sign, ctx.spec.literals)
    held = _held(ctx, parent.datasets)
    asked = _asked(ctx, events)
    queues = {name: [*found] for name, found in parent.queues.items()}
    requests = queues.setdefault(f"{ctx.transids[0]}.REQUEST", [])
    roll = rng.random()
    if asked and roll < 0.35:
        datasets = dict(parent.datasets)
        _supply(ctx, datasets, rng.choice(asked), values, rng)
        return replace(parent, datasets=datasets)
    if roll < 0.6:
        fresh = _message(ctx, held, values, rng)
        if requests and rng.random() < 0.6:
            requests[rng.randrange(len(requests))] = fresh
        elif len(requests) > 1 and rng.random() < 0.3:
            requests.pop(rng.randrange(len(requests)))
        else:
            requests.append(fresh)
        return replace(parent, queues=queues)
    if roll < 0.75:
        return replace(parent, faults=_refailed(ctx, parent.faults, rng, events))
    if roll < 0.8:
        name = rng.choice([*ctx.queues, f"{ctx.transids[0]}.REPLY"])
        if queues.pop(name, None) is None:
            queues[name] = []
        return replace(parent, queues=queues)
    if roll < 0.87:
        inputs = [*parent.inputs, _begun(ctx, rng)]
        return replace(parent, inputs=inputs[-3:])
    return _change(ctx, parent, rng, sign, events)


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
    if ctx.spec.subprogram:
        return random_session(ctx, rng, sign)
    if ctx.containers:
        fresh = random_session(ctx, rng, sign)
        if rng.random() < 0.5:
            return replace(s, faults=_refailed(ctx, s.faults, rng, events))
        return replace(s, inputs=fresh.inputs, datasets=fresh.datasets)
    if ctx.messages:
        for _ in range(rng.choice([1, 1, 2])):
            s = _requeued(ctx, s, rng, sign, events)
        return _possible(ctx, s)
    if ctx.spec.given_back:
        for _ in range(rng.choice([1, 1, 2])):
            s = _relinked(ctx, s, rng, sign, events)
        return _possible(ctx, s)
    for _ in range(rng.choice([1, 1, 2, 3])):
        s = _change(ctx, s, rng, sign, events)
    _orphan(ctx, s, rng)
    return _possible(ctx, s)


def onward(
    ctx: Context, parent: cics.Session, rng: random.Random, sign: str, events: list[str]
) -> cics.Session:
    """``parent`` one step further, as its user would go on: the field the
    cursor is on in its last screen corrected and all of it sent again, or
    a key pressed, now and then one the screen names ("Press F5 to save").
    Nobody can correct a protected field: there the record it comes from is
    another one. A correction takes the place of what was typed last, so a
    form filled in field by field stays one short session."""

    return _possible(ctx, _onward(ctx, parent, rng, sign, events))


def _onward(
    ctx: Context, parent: cics.Session, rng: random.Random, sign: str, events: list[str]
) -> cics.Session:
    last = screens(events)[-1] if events else None
    cursor = _cursor(ctx, last)
    if cursor is None:
        return mutate(ctx, parent, rng, sign, events)
    inputs = [replace(i, fields=dict(i.fields)) for i in parent.inputs]
    fields = _echo(ctx, last)
    asked = re.search(r"\bPress P?F(\d+)", _said(ctx, last)) if last else None
    if ctx.rows and asked and rng.random() < 0.5:
        aid = f"PF{int(asked[1])}"
        return replace(parent, inputs=[*inputs, cics.Input(None, aid, fields)])
    if ctx.rows and rng.random() < 0.3 and _chosen(ctx, fields, rng):
        return replace(parent, inputs=[*inputs, cics.Input(None, "ENTER", fields)])
    protected = last is not None and _protected(last, cursor)
    named = re.findall(r"\bP?F([1-9]|1\d|2[0-4])\b", _said(ctx, last))
    if named and rng.random() < (0.6 if protected else 0.25):
        aid = f"PF{rng.choice(sorted(set(named)))}"
        inputs.append(cics.Input(None, aid, fields))
        return replace(parent, inputs=inputs)
    aid = "ENTER" if rng.random() < 0.7 else _aid(rng)
    if not protected and rng.random() < 0.7:
        held = _held(ctx, parent.datasets)
        fields = _correct(ctx, fields, cursor, held, rng)
        if len(inputs) > 1 and len(inputs[-1].fields) > 1 and rng.random() < 0.8:
            inputs.pop()
    datasets = dict(parent.datasets)
    if protected and not named and rng.random() < 0.7:
        value = _amend(ctx, datasets, cursor, fields.get(cursor.name, b""), rng)
        for i in inputs:
            if len(i.fields) > 1:
                i.fields[cursor.name] = value
        return replace(parent, datasets=datasets, inputs=inputs)
    inputs.append(cics.Input(None, aid, fields))
    return replace(parent, datasets=datasets, inputs=inputs)


def _amend(
    ctx: Context,
    datasets: dict[str, bytes],
    f: cics.MapField,
    shown: bytes,
    rng: random.Random,
) -> bytes:
    """Correct what the field ``f`` shows in a record that holds it, or an
    empty item of its length: a program may show "*" for nothing.
    The value, which the forms sent back show too."""

    held = _held(ctx, datasets)
    spots, empty = [], []
    for name, data in sorted(datasets.items()):
        file, layout = ctx.region.files[name], ctx.datasets.get(name)
        for x in _leaves(layout) if layout is not None else []:
            in_key = x.offset < file.keyoff + file.keylen
            in_key = in_key and file.keyoff < x.offset + x.length
            if x.length != f.length or in_key:
                continue
            for at in range(x.offset, len(data), file.reclen):
                value = data[at : at + x.length].strip(b"\0 ")
                if value == shown.strip():
                    spots.append((name, at))
                elif not value:
                    empty.append((name, at))
    value = _corrected(ctx, f, held, rng)
    if spots := spots or empty:
        name, at = rng.choice(spots)
        data = datasets[name]
        datasets[name] = data[:at] + value.ljust(f.length) + data[at + f.length :]
    return value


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
    files = [f for f in files if f.keylen]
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


_READ = re.compile(r'READ dataset=(\w+) ridfld="(.*?)".* resp=NOTFND')
_QUERY = re.compile(
    r"SQL (?:OPEN (?P<cursor>[\w-]+) FOR )?(?:SELECT|UPDATE|DELETE)\b.*?"
    r"\b(?:FROM|UPDATE) (?P<table>[\w.]+).* WHERE (?P<where>.*) sqlcode=(?P<code>\S+)"
)
_SEGMENT = re.compile(r'DLI\.G\w+ (\w+)(?: key="(.*?)")? status=(\w+)$')
_EQUAL = re.compile(r'([\w.]+) = (?:"((?:[^"\\]|\\.)*)"|(-?[\d.]+))')


def _shown(text: str) -> bytes:
    """The bytes the model's log shows as ``text``."""

    return re.sub(
        rb'\\(x[0-9A-F]{2}|["\\])',
        lambda m: bytes.fromhex(m[1][1:].decode()) if len(m[1]) == 3 else m[1],
        text.encode("latin-1"),
    )


def _asked(ctx: Context, events: list[str]) -> list[tuple[str, dict[str, object]]]:
    """What the original looked for in vain: a file and a key ("": all of
    it, or its start), or a table and what its columns must equal."""

    out: list[tuple[str, dict[str, object]]] = []
    empty = {e.split()[2] for e in events if re.match(r"SQL FETCH .*=100$", e)}
    root = b""  # the key of the IMS segment it is under
    for e in events:
        if m := _READ.match(e):
            out.append((m[1], {"": _shown(m[2])}))
        elif m := _SEGMENT.match(e):
            key = _shown(m[2] or "")
            if e.startswith("DLI.GNP"):
                key = root + key
            elif m[3] == "ok":
                root = key
            if m[3] == "GE":
                out.append((m[1], {"": key}))
        elif m := _QUERY.match(e):
            if m["cursor"] and m["cursor"] not in empty:
                continue
            if m["code"] != ("0" if m["cursor"] else "100"):
                continue
            wanted = {
                column.rpartition(".")[2]: _shown(text) if text else (number or b"")
                for column, text, number in _EQUAL.findall(m["where"])
            }
            out.append((m["table"].rpartition(".")[2], wanted))
    return [(name, wanted) for name, wanted in out if name in ctx.datasets]


def _supply(
    ctx: Context,
    datasets: dict[str, bytes],
    asked: tuple[str, dict[str, object]],
    values: Values,
    rng: random.Random,
) -> None:
    """Give a file the record asked for; a table one or more such rows."""

    name, wanted = asked
    path = ctx.region.paths.get(name)
    f, layout = ctx.region.files[path.base if path else name], ctx.datasets[name]
    if layout is None:
        return
    table = ctx.region.tables.get(name)
    segments = ctx.region.ims.segments if ctx.region.ims else []
    under = bool(segments) and name == segments[1].name
    if under and segments[0].name in datasets:
        keys = {"": next(iter(wanted.values()))}
        wanted = keys if keys[""] else wanted
    spans = {x.base: x for x in layout.fields()}
    data = datasets.get(name, b"")
    rows = [data[i : i + f.reclen] for i in range(0, len(data), f.reclen)]
    held = {r[f.keyoff : f.keyoff + f.keylen] for r in rows}
    for n in range(rng.choice([1, 1, 2, 5, 25]) if table or under else 1):
        row = bytearray(values.record(layout, f.reclen))
        # Another row: the key's end tells them apart.
        if n and f.keylen and not under:
            end = f.keyoff + f.keylen
            row[end - 3 : end] = f"{n:03d}".encode()
        for column, value in wanted.items():
            if not column:
                # The first has all of the key asked for, the rest its root's.
                part = value[: segments[0].key_len] if under and n else value
                row[f.keyoff : f.keyoff + len(part)] = part
            elif x := spans.get(column.replace("_", "-")):
                if x.pic is not None:
                    value = values.encode(
                        x, int(float(str(value)) * 10**x.pic.scale) if value else 0
                    )
                row[x.offset : x.offset + x.length] = value.ljust(x.length)
        key = bytes(row[f.keyoff : f.keyoff + f.keylen])
        if f.keylen and key in held:
            continue
        held.add(key)
        rows.append(bytes(row))
    if f.keylen:
        rows.sort(key=lambda r: r[f.keyoff : f.keyoff + f.keylen])
    datasets[name] = b"".join(rows)


def _relinked(
    ctx: Context,
    parent: cics.Session,
    rng: random.Random,
    sign: str,
    events: list[str],
) -> cics.Session:
    """A copy of a session of LINKs with one thing changed: what the
    original looked for in vain is there, another LINK, what fails, or
    what ``_change`` does to files and commareas."""

    values = _Values(rng, sign, ctx.spec.literals)
    asked = _asked(ctx, events)
    roll = rng.random()
    if asked and roll < 0.45:
        datasets = dict(parent.datasets)
        for wanted in rng.sample(asked, min(len(asked), rng.choice([1, 1, 2, 4]))):
            _supply(ctx, datasets, wanted, values, rng)
        return replace(parent, datasets=datasets)
    if roll < 0.6 and len(parent.inputs) < 8:
        inputs = list(parent.inputs)
        _linked(ctx, _held(ctx, parent.datasets), values, rng, inputs)
        return replace(parent, inputs=inputs)
    if roll < 0.75:
        return replace(parent, faults=_refailed(ctx, parent.faults, rng, events))
    if roll < 0.8:
        return replace(parent, db2=_db2(ctx, rng))
    if roll < 0.85:
        return replace(parent, now=_now(rng))
    return _change(ctx, parent, rng, sign, events)


def _change(
    ctx: Context,
    parent: cics.Session,
    rng: random.Random,
    sign: str,
    events: list[str],
) -> cics.Session:
    """A copy of ``parent`` with one thing changed: a record's field set to
    a literal of the program or a new value, a record some READ will find
    (``_join``), the files filled afresh, a
    field of the commarea it starts with, an input's AID key or what was
    typed into it, the screen before it sent back, a step on from a
    screen, or an input added or dropped."""

    values = _Values(rng, sign, ctx.spec.literals)
    datasets = dict(parent.datasets)
    inputs = [replace(i, fields=dict(i.fields)) for i in parent.inputs]
    held = _held(ctx, datasets)
    shown = screens(events)
    asked = _asked(ctx, events)
    kinds = ["field", "field", "files", "aid", "typed", "one", "one", "add", "drop"]
    kinds += ["echo", "echo", "echo", "passed", "passed", "others"]
    if ctx.spec.given_back:
        kinds, shown = ["field", "field", "files", "drop", "passed", "passed"], []
    if ctx.messages:
        kinds, shown = ["field", "field", "files"], []
    how = rng.choice(kinds)
    roll = rng.random()
    if roll < 0.15:
        how = "join"
    elif roll < 0.35 and shown:
        how = "next"
    others, db2, failing = parent.others, parent.db2, parent.faults
    if rng.random() < 0.06:
        how = "fault"
    if how == "fault":
        failing = _refailed(ctx, failing, rng, events)
    elif how == "join" and asked and rng.random() < 0.7:
        _supply(ctx, datasets, rng.choice(asked), values, rng)
    elif how == "join":
        _join(ctx, datasets, inputs, values, rng)
    elif how == "others":
        others = not others
        db2 = _db2(ctx, rng)
    elif how == "next":
        # The user goes on from the last screen, or from one before it and
        # what came after is dropped.
        n = len(shown) - 1
        if rng.random() < 0.5:
            n = rng.randrange(len(shown))
            del inputs[n + 1 :]
        fields = _retyped(ctx, shown[n], held, values, rng)
        inputs.append(cics.Input(None, _aid(rng), fields))
    elif how == "echo" and shown:
        # A task's input is the terminal's, one for one while no input
        # was added or dropped.
        n = rng.randrange(len(shown))
        if _echo(ctx, shown[n]):
            fields = _retyped(ctx, shown[n], held, values, rng)
            if n + 1 < len(inputs):
                inputs[n + 1].fields = fields
            else:
                inputs.append(cics.Input(None, _aid(rng), fields))
    elif how == "passed" and inputs and inputs[0].start and ctx.commarea:
        changed = rng.choice([i for i in inputs if i.start])
        program, commarea = changed.start
        area, base = bytearray(commarea), 0
        for layout in ctx.commarea:
            here = area[base : base + layout.length]
            if len(here) == layout.length and rng.random() < 0.7:
                leaves = _leaves(layout)
                keys = [x for x in leaves if x.base in ctx.passes]
                x = rng.choice(keys if keys and rng.random() < 0.4 else leaves)
                fresh = _passed(ctx, held, values, rng)[base : base + layout.length]
                if len(fresh) == layout.length:
                    end = x.offset + x.length
                    here[x.offset : end] = fresh[x.offset : end]
                    area[base : base + layout.length] = here
            base += layout.length
        changed.start = (program, bytes(area))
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
    return replace(
        parent,
        datasets=datasets,
        inputs=inputs,
        others=others,
        db2=db2,
        faults=failing,
    )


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
    """The program's source and copybooks, and those of the programs it LINKs
    to: a session that gets further in one of those is worth keeping, though
    only the program's own statements count as covered."""

    out = {}
    for name in (spec.name, *spec.links):
        program = scanned.program(name)
        assert program is not None
        out |= {Path(c.resolved).name: c.resolved for c in program.copies if c.resolved}
        out[f"{name}.cbl"] = program.source.rel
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
    start: list[cics.Session] | None = None,
) -> Explored:
    """Random sessions, kept when they reach something new on the traced
    build of the original, until they run every reachable statement, the
    budget is spent, or three quarters of a fair try found nothing new.
    ``start``: sessions to try first."""

    work = work.resolve()  # the trace file is named from the run directory
    b = cics.build(scanned, [ctx.spec.name], work / "traced", sign, ("-ftraceall",))
    files = traced_files(scanned, ctx.spec)
    rng = random.Random(seed)
    seen: set[tuple] = set()
    kept: list[cics.Session] = []
    logs: list[list[str]] = []  # what the original did in each
    ran: dict[tuple, list[int]] = {}  # a statement -> the kept that run it
    tried = last = 0  # sessions so far, and at the last statement gained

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

    # The session ``onward`` goes on from, what the original did in it, the
    # places (``_place``) on the way there, and how many batches
    # have not got it further: after a few, a kept one is gone on from,
    # mostly one that has just found the records it asked for, or again the
    # one that got furthest.
    front: tuple[cics.Session, list[str]] | None = None
    been: set[tuple[str, str]] = set()
    best: tuple[cics.Session, list[str]] | None = None
    best_been: set[tuple[str, str]] = set()
    rank = (0, 0)
    stale = 0

    def candidate() -> tuple[cics.Session, bool]:
        roll = rng.random()
        if not kept or roll < 0.15:
            return random_session(ctx, rng, sign), False
        if roll < 0.65 and front is not None:
            return onward(ctx, front[0], rng, sign, front[1]), True
        n = parent()
        return mutate(ctx, kept[n], rng, sign, logs[n]), False

    batch = [(s, False) for s in sessions(ctx, sign, SESSIONS, seed) + (start or [])]
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
        while batch:
            runs = list(
                pool.map(
                    lambda a, base=tried: traced_run(
                        b, ctx, files, a[1][0], work / f"try{base + a[0]}"
                    ),
                    enumerate(batch),
                )
            )
            tried += len(batch)
            stale += 1
            furthest = None
            for (s, went_on), (out, features) in zip(batch, runs, strict=True):
                # A run that did not finish is no golden: nothing to compare.
                new = features - seen
                at = _place(ctx, (screens(out.events) or [None])[-1])
                if went_on and at and front is not None and furthest is None:
                    if at not in been and out.exit_code == 0:
                        if _further(ctx, front[1], out.events):
                            furthest = (s, out.events, at)
                if out.exit_code == 0 and new:
                    last = tried if any(map(_is_line, new)) else last
                    seen |= features
                    for f in sorted(f for f in features if _is_line(f)):
                        ran.setdefault(f, []).append(len(kept))
                    kept.append(s)
                    logs.append(out.events)
            if not cover.report(ctx.spec, lines()).missed or tried >= budget:
                break
            if tried >= max(FAIR, 4 * last):
                break
            if furthest is not None:
                front, stale = furthest[:2], 0
                been = been | {furthest[2]}
                reached = (_found(front[1]), len(been))
                if reached >= rank:
                    best, best_been, rank = front, been, reached
            elif kept and (stale >= STALE or front is None) and ctx.maps:
                stale = 0
                if best is not None and best is not front and rng.random() < 0.5:
                    front, been = best, best_been
                else:
                    n = parent()
                    if rng.random() < 0.7:
                        found = [(_found(log), _just_read(log)) for log in logs]
                        most = max(found)
                        n = rng.choice([i for i, k in enumerate(found) if k == most])
                    front = (kept[n], logs[n])
                    at = _place(ctx, (screens(logs[n]) or [None])[-1])
                    been = {at} if at else set()
            batch = [candidate() for _ in range(BATCH)]
    # What the exploration reached, with each command failing in turn, and
    # each number as something that is none.
    program = scanned.program(ctx.spec.name)
    assert program is not None
    tries = failed(ctx, kept, logs, rng)
    tries += odd(ctx, kept, ran, _uses(program, ctx.spec), rng)
    with ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
        done = pool.map(
            lambda a: traced_run(b, ctx, files, a[1], work / f"fail{a[0]}"),
            enumerate(tries),
        )
        for s, (out, features) in zip(tries, done, strict=True):
            if out.exit_code == 0:
                seen |= features
                kept.append(s)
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


def _subprogram_entry(spec: ProgramSpec) -> list[str]:
    """``call``, what a caller's port uses, and ``run``, which a session
    that runs the subprogram alone does."""

    from .scaffold import _ident

    items = [
        (_ident(r.name), r.name, r.layout.length) for r in spec.linkage if r.layout
    ]
    total = sum(n for _, _, n in items)
    out = [
        f"/// {spec.name} in one CALL: the region, its storage, and RETURN-CODE.",
        "pub struct Program<'a> {",
        "    cics: &'a mut Cics,",
        "    s: &'a mut Storage,",
        "    return_code: i32,",
        "}",
        "",
        f"/// `CALL '{spec.name}' USING` {', '.join(n for _, n, _ in items)}: its",
        "/// RETURN-CODE. Each item is as long as the LINKAGE SECTION says, so a",
        "/// caller that passes a shorter one passes what follows it in storage",
        "/// too. `s` is the program's storage, which it keeps from one CALL to",
        '/// the next: `Storage::new(b"")` when the caller\'s task starts.',
        "pub fn call(",
        "    cics: &mut Cics,",
        "    s: &mut Storage,",
        *[f"    {ident}: &mut [u8; {n}]," for ident, _, n in items],
        ") -> Result<i32, Abend> {",
        *[
            f"    s.{ident}.as_bytes_mut().copy_from_slice({ident});"
            for ident, _, _ in items
        ],
        "    let mut program = Program {",
        "        cics,",
        "        s,",
        "        return_code: 0,",
        "    };",
        "    let ended = program.main();",
        "    let code = program.return_code;",
        *[
            f"    {ident}.copy_from_slice(s.{ident}.as_bytes());"
            for ident, _, _ in items
        ],
        "    cobol_cics::finished(ended).map(|()| code)",
        "}",
        "",
        f"/// Run {spec.name} alone: a task that CALLs it on the bytes given.",
        "pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {",
        f"    let mut items = cobol_cics::passed::<{total}>(commarea);",
        "    let rest = &mut items[..];",
    ]
    for ident, _, n in items[:-1]:
        out.append(f"    let ({ident}, rest) = rest.split_at_mut({n});")
    out += [f"    let {items[-1][0]} = rest;", '    let whole = "as long as split";']
    args = "".join(
        f"        {ident}.try_into().expect(whole),\n" for ident, _, _ in items
    ).rstrip("\n")
    out += [
        "    let code = call(",
        "        cics,",
        '        &mut Storage::new(b""),',
        args,
        "    )?;",
        f'    cics.returned(b"{spec.name}", code, &items);',
        "    Ok(())",
        "}",
    ]
    return out


def lib_rs(spec: ProgramSpec) -> str:
    from .scaffold import _source_doc, crate_name, paragraph_methods

    start = next(iter(spec.paragraphs), None)
    begin = (
        f"{start.name}, {start.file}:{start.start}" if start else "the first statement"
    )
    entry = [
        "/// The program in one task: the region, the commarea it was given",
        "/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.",
        "pub struct Program<'a> {",
        "    cics: &'a mut Cics,",
        "    commarea: Vec<u8>,",
        "    s: Storage,",
        *[
            f"    /// {name}'s storage, kept from one CALL to the next." + ""
            f"\n    {crate_name(name)}: {crate_name(name)}::Storage,"
            for name in spec.linked
        ],
        "}",
        "",
        f"/// Run {spec.name} in a task: what the region calls.",
        "pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {",
        "    let mut program = Program {",
        "        cics,",
        "        commarea: commarea.to_vec(),",
        '        s: Storage::new(b""),',
        *[
            f'        {crate_name(name)}: {crate_name(name)}::Storage::new(b""),'
            for name in spec.linked
        ],
        "    };",
        *(
            [
                "    program.s.dfhcommarea = DFHCOMMAREA;",
                "    let ended = cobol_cics::finished(program.main());",
                "    // The program that LINKs to it gets the commarea back, abend or",
                "    // not.",
                "    let given_back = program.s.dfhcommarea.as_bytes();",
                f'    program.cics.returned(b"{spec.name}", 0, given_back);',
                "    ended",
            ]
            if spec.given_back
            else ["    cobol_cics::finished(program.main())"]
        ),
        "}",
    ]
    if spec.given_back:
        record = spec.record("DFHCOMMAREA")
        assert record is not None and record.layout is not None
        area = f"cobol_cics::passed::<{record.layout.length}>(commarea)"
        kept = f'Dfhcommarea::from_bytes(&{area}).expect("its length")'
        entry = [line.replace("DFHCOMMAREA;", f"{kept};") for line in entry]
    what = (
        "a subprogram of online (CICS) programs"
        if spec.subprogram
        else "an online (CICS) program"
    )
    out = [
        f"//! {spec.name}, {what}, ported to Rust from",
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
        *(
            ["use generated::records::dfhcommarea::Dfhcommarea;"]
            if spec.given_back
            else []
        ),
        ("pub " if spec.subprogram else "") + "use generated::storage::Storage;",
        "",
        *(_subprogram_entry(spec) if spec.subprogram else entry),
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
    from .scaffold import crate_name

    others = [f'        ("{name}", {crate_name(name)}::run),' for name in spec.links]
    return "\n".join(
        [
            f"//! `{crate}`: {spec.name} in the session in the working directory",
            "//! (`SESSION` and the images it names), as the cobc build of the",
            "//! original runs it; writes `EVENTS` and `<FILE>.OUT`.",
            "",
            "fn main() {",
            "    let programs: &[(&str, cobol_cics::Program)] = &[",
            f'        ("{spec.name}", {crate}::run),',
            *others,
            "    ];",
            "    std::process::exit(cobol_cics::main_with(programs));",
            "}",
            "",
        ]
    )


def goldens_rs(spec: ProgramSpec, crate: str) -> str:
    from .scaffold import crate_name

    find = f'(name == "{spec.name}").then_some({crate}::run as Program)'
    if spec.links:  # a session runs those too
        arms = "".join(
            f'        "{name}" => Some({crate_name(name)}::run as Program),\n'
            for name in spec.links
        )
        find = (
            f'match name {{\n        "{spec.name}" => Some({crate}::run as Program),\n'
            f"{arms}        _ => None,\n    }}"
        )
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
    let find = |name: &str| {find};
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
            ((b.executable, b.programs), (binary, b.programs))
        ):
            d = work / f"{n:04d}-{k}"
            cics.prepare(d, ctx.region, programs, s)
            if k == 0:
                b.tables(d)
            env = oracle.environment(cics.cob_current_date(s))
            sample, _ = measure.timed([command], d, env)
            totals[2 * k] += sample.user + sample.sys
            totals[2 * k + 1] = max(totals[2 * k + 1], sample.rss_mib)
    return totals[0], totals[1], totals[2], totals[3]


def _logged(event: str) -> tuple[str, list[bytes]]:
    """An event of the model's log without the areas it shows, and those."""

    areas = [
        re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), a).encode("latin-1")
        for a in re.findall(r'"([^"]*)"', event)
    ]
    return re.sub(r'"[^"]*"', '""', event), areas


def _swapped(was: bytes, now: bytes, pairs: set[tuple[bytes, bytes]]) -> bool:
    """Whether ``now`` is ``was`` with some of the first of ``pairs`` replaced by
    the second, and nothing else."""

    if len(was) != len(now):
        return False
    done = 0  # equal, or explained, up to here
    while was[done:] != now[done:]:
        first = next(n for n in range(done, len(was)) if was[n] != now[n])
        # The two may share their first bytes, so the item can start earlier.
        ends = [
            at + len(old)
            for old, new in pairs
            for at in range(max(done, first - len(old) + 1), first + 1)
            if (was[at : at + len(old)], now[at : at + len(old)]) == (old, new)
        ]
        if not ends:
            return False
        done = max(ends)
    return True


def _written(g: dict, file: str) -> list[tuple[bytes, bytes]]:
    """The records a session REWRITEs in ``file``, each with the key of the READ
    for update before it: the program may have put another key in the record."""

    out, key = [], b""
    for e in g["events"]:
        if e.startswith(f"READ dataset={file} ") and " update " in e:
            key = _logged(e)[1][0]
        elif e.startswith(f"REWRITE dataset={file} "):
            out.append((key, _logged(e)[1][0]))
    return out


def _typed_in(session: str) -> list[str]:
    """What each input of a session types: ``typed AMT="1.239" SIGN="+"``, cut off
    where the field ends."""

    out: list[str] = []
    size = dict(re.findall(r"^field \S+ (\S+) \d+ \d+ \d+ (\d+)", session, re.M))
    for line in session.splitlines():
        word, *rest = line.split()
        if word in ("input", "start"):
            out.append("typed")
        elif word == "type" and out:
            text = "".join(
                chr(c) if 32 <= c < 127 and c not in (34, 92) else f"\\x{c:02X}"
                for c in bytes.fromhex(rest[1] if len(rest) > 1 else "")[
                    : int(size.get(rest[0], 1 << 20))
                ]
            )
            out[-1] += f' {rest[0]}="{text}"'
    return out


def broken(g: dict, never: dict[str, str]) -> int | None:
    """How many events come before a session does what it must ``never`` do; None
    if it does not. Within one task, no event matches ``then`` once one has
    matched ``after``, unless one between them matches ``unless``. What was typed
    counts as part of a task's first event (``_typed_in``), and ``then`` may name
    a group of ``after``: ``{given}`` is what ``(?P<given>...)`` matched."""

    after, then, unless = (never.get(k) for k in ("after", "then", "unless"))
    # A task the program starts itself has a number too, but no input.
    typed = iter(_typed_in(g["session"]))
    since, found = None, {}
    for n, event in enumerate(g["events"]):
        if re.match(r"task \d+ ", event):
            since = None
        if re.match(r"task \d+ \S+ \S+ (aid|data)=", event):
            event += " " + next(typed, "")
        wanted = then
        for name, text in found.items():
            wanted = wanted.replace("{" + name + "}", re.escape(text or ""))
        if (since is not None or not after) and re.search(wanted, event):
            return n if since is None else since + 1
        if unless and re.search(unless, event):
            since = None
        if after and since is None and (m := re.search(after, event)):
            since, found = n, m.groupdict()
    return None


def logged(event: str) -> dict[str, bytes]:
    """The areas an event of the model's log shows, by name."""

    return {
        name: _logged(f'"{shown}"')[1][0]
        for name, shown in re.findall(r'(\w+)[=>]"([^"]*)"', event)
    }


def fix_checks(
    ctx: Context,
    patch: dict,
    was: list[dict],
    now: list[dict],
    checks: Sequence[Path] = (),
    cut: Sequence[str] = (),
    every: bool = True,
):
    """A change that fixes a defect, judged on the same sessions of the original
    (``was``) and of the patched COBOL (``now``). The patch says what the defect is:

    - ``keeps``: an item of a file that a REWRITE must leave as the record had it;
      ``also`` names items beside it that the fix sets right too;
    - ``never``: what no session may do (``broken``);
    - ``check``: Python files (``checks``, their paths), which say so of a session
      where a pattern cannot: ``DEFECTS``, and ``defects(session)``. What one looks
      at itself, its ``normal(event)`` and ``normal_file(name, data)`` take out;
    - ``ends``: that the original does not get to the end of some sessions, ``cut``.
      One that the patched COBOL ends shows the defect, and has nothing to be
      compared with.

    With ``every``, each kind of defect must show in some session.

    The original does it in some session and the patched COBOL in none. The two are
    the same but for those items; only where the original does what it must never
    do may they part, and not before that point."""

    from .gate import Check

    keeps, nevers = patch.get("keeps"), patch.get("never", [])
    judges = [runpy.run_path(str(path)) for path in checks]

    def normal(event: str) -> str:
        for judge in judges:
            event = judge.get("normal", lambda event: event)(event)
        return event

    def normal_file(name: str, data: str) -> str:
        for judge in judges:
            data = judge.get("normal_file", lambda _, data: data)(name, data)
        return data

    file = keeps["file"] if keeps else ""
    names = [keeps["item"], *keeps.get("also", [])] if keeps else []
    slices = []
    for item in names:
        layout = ctx.datasets[file]
        found = [x for x in layout.fields() if x.name == item] if layout else []
        if len(found) != 1:
            raise ValueError(f"{file}: {len(found)} items named {item}")
        slices.append(slice(found[0].offset, found[0].offset + found[0].length))

    def lost(g: dict) -> list[tuple[bytes, bytes]]:
        """What the record had, and what is written, where they differ."""

        if not keeps:
            return []
        data = g["images"].get(file, "").encode("latin-1")
        # A reader's session may give the file another length of record.
        told = re.search(rf"^dataset {file} (\d+) (\d+) (\d+) ", g["session"], re.M)
        if told is None:
            return []
        size, start, length = map(int, told.groups())
        key = slice(start, start + length)
        rows = [data[n : n + size] for n in range(0, len(data), size)]
        had = {r[key]: r[slices[0]] for r in rows}
        out = [
            (had.get(read, had.get(r[key], b"")), r[slices[0]])
            for read, r in _written(g, file)
        ]
        return [(a, b) for a, b in out if a != b]

    @functools.cache
    def found(which: int, name: str) -> dict[str, int | None]:
        """The defects a session shows, each with the events before it, or None
        if the check's ``normal`` takes it out of the events compared."""

        g = (old, new)[which][name]
        out = {x["then"]: n for x in nevers if (n := broken(g, x)) is not None}
        for judge in judges:
            out |= judge["defects"](g)
        return out

    def does(which: int, name: str) -> int | None:
        """How many events come before it does what it must never do."""

        at = [n for n in found(which, name).values() if n is not None]
        return min(at, default=None)

    def pairs(a: dict, b: dict) -> set[tuple[bytes, bytes]]:
        out = {(wrote, had) for had, wrote in lost(a)}
        for (_, x), (_, y) in zip(_written(a, file), _written(b, file), strict=False):
            out |= {(x[s], y[s]) for s in slices[1:] if x[s] != y[s]}
        return out

    def alike(a: dict, b: dict, upto: int | None = None) -> bool:
        swaps = pairs(a, b) if keeps else set()
        if upto is None and (
            len(a["events"]) != len(b["events"])
            or a["stdout"] != b["stdout"]
            or a["datasets"].keys() != b["datasets"].keys()
            or not all(
                _swapped(
                    normal_file(n, d).encode("latin-1"),
                    normal_file(n, b["datasets"][n]).encode("latin-1"),
                    swaps,
                )
                for n, d in a["datasets"].items()
            )
        ):
            return False
        ours = [_logged(normal(e)) for e in a["events"][:upto]]
        theirs = [_logged(normal(e)) for e in b["events"][:upto]]
        return len(ours) == len(theirs) and all(
            x[0] == y[0]
            and len(x[1]) == len(y[1])
            and all(_swapped(p, q, swaps) for p, q in zip(x[1], y[1], strict=True))
            for x, y in zip(ours, theirs, strict=True)
        )

    old, new = {g["name"]: g for g in was}, {g["name"]: g for g in now}
    broke = {n: does(0, n) for n, g in old.items() if lost(g) or found(0, n)}
    still = [n for n, g in new.items() if lost(g) or found(1, n)]
    shown = {x for n in old for x in found(0, n)}
    kinds = [x["then"] for x in nevers] + [x for j in judges for x in j["DEFECTS"]]
    freed = {n for n in cut if n in new} if patch.get("ends") else set()
    if patch.get("ends"):
        kinds.append(patch["ends"])
        shown |= {patch["ends"]} if freed else set()
    never_shown = [x for x in kinds if x not in shown] if every else []
    more, parted = sorted((old.keys() ^ new.keys()) - freed), 0
    for n in old.keys() & new.keys():
        if alike(old[n], new[n]):
            continue
        at = broke.get(n)
        if at is not None and alike(old[n], new[n], at):
            parted += 1
        else:
            more.append(n)
    good = ""
    if keeps:
        writes = sum(bool(_written(g, file)) for g in now)
        good = f"{names[0]} is kept in all {writes} sessions that write to {file}; "
    what = "loses it" if keeps and not kinds else "has the defect"
    ended = f", and does not end {len(freed)} more" if freed else ""
    only = f"in {' and '.join(names)} only" if names else "only where the defect shows"
    if parted:
        only = (
            f"in nothing before the defect shows, in {parted} sessions of {len(broke)}"
        )
    return [
        Check(
            "fixed",
            bool(broke or freed) and not still and not never_shown,
            f"{len(still)} sessions still have the defect, first {still[0]}"
            if still
            else f"no session of {len(old)} shows the defect in the original"
            if not broke and not freed
            else f"no session of the original shows: {never_shown[0]}"
            if never_shown
            else f"{good}the original {what} in {len(broke)} of {len(old)} sessions"
            f"{ended}, the patched COBOL in none",
        ),
        Check(
            "nothing else",
            not more,
            f"the patched COBOL differs from the original {only}, "
            f"over {len(old)} sessions"
            if not more
            else f"{len(more)} of {len(old)} sessions differ in more, "
            f"first {sorted(more)[0]}",
        ),
    ]


def gate(
    scanned: estate.Estate,
    spec: ProgramSpec,
    crate: Path,
    work: Path,
    sign: str = "ebcdic",
    budget: int = BUDGET,
    seed: int = HELD_OUT_SEED,
    change: Change | None = None,
):
    """The gate's checks for an online program: it builds clean, replays
    its goldens, does what the cobc build does on held-out sessions and on
    those a second reader of the source wrote (``tester``), if any, and the
    held-out sessions reach every paragraph; shadow runs need a terminal
    workload, which an estate's files do not record.

    With an intended ``change`` the port must equal the patched COBOL instead,
    and the patch itself is judged (``fix_checks``)."""

    from . import changes, guide, program, scaffold, tester
    from .gate import (
        BUDGET_CPU,
        BUDGET_RSS_MIB,
        Check,
        Verdict,
        _cargo,
        approval,
        package_name,
    )

    work = work.resolve()
    target = work / "target"
    checks: list[Check] = []
    original = scanned
    if change is not None:
        checks.append(approval(change))
        scanned = estate.load(changes.baseline(change, scanned.root, work / "baseline"))
        spec = program.of(scanned, spec.name)
        # Its goldens are the original's: a copy gets the patched COBOL's.
        crate = guide.stage(crate, work / "crate")
        record_goldens(scanned, spec, crate, work / "goldens", sign)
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
    start = None
    if change is not None:
        # Patched COBOL that stops where the original went on is harder to get
        # through: what new sessions the original's own exploration finds come first.
        start = explore(
            original,
            context(original, program.of(original, spec.name)),
            work / "explore-was",
            sign,
            budget,
            seed,
        ).sessions
    explored = explore(scanned, ctx, work / "explore", sign, budget, seed, start)
    b = cics.build(scanned, [spec.name], work / "cobc" / "build", sign)
    held_out = record(
        scanned, ctx, explored.sessions, work / "cobc", sign, "held-out", b
    )
    found: dict[str, list[str]] = {}
    for g, s in zip(held_out, explored.sessions, strict=True):
        got = run_port(binary, ctx, b.programs, s, work / "port" / g["name"])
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
    kept = tester.path(scaffold.known(original.root) or "", spec.name)
    checks.append(
        Check("second reader", *tester.check(kept, b, binary, work / "second"))
    )
    if change is not None:
        asked = held_out + tester.load(kept) if kept.is_file() else held_out
        asked = asked + changes.sessions(change)
        was = cics.build(original, [spec.name], work / "was" / "build", sign)
        cut: list[str] = []
        before = tester.judged(was, asked, work / "was" / "runs", cut)
        after = tester.judged(b, asked, work / "now")
        judges = changes.check_paths(change)
        checks += fix_checks(ctx, change.content, before, after, judges, cut)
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


def _calls_md(spec: ProgramSpec) -> str:
    """What the brief says of a subprogram, or of the ones CALLed."""

    from .scaffold import crate_name

    out = ""
    if spec.subprogram:
        out += f"""
## A subprogram

{spec.name} is CALLed by {", ".join(spec.callers)}. `call` is what their
ports call; keep its signature. RETURN-CODE is `self.return_code`. The
goldens CALL it alone, a task a CALL, and compare its RETURN-CODE and the
items as it leaves them (`run`).
"""
    for name in spec.linked:
        crate = crate_name(name)
        out += f"""
## CALL '{name}'

It is a port of its own, `{crate}`, which this crate depends on:
`{crate}::call(self.cics, &mut self.{crate}, ...)` gives its RETURN-CODE.
Port it first. It takes each item at the length its LINKAGE SECTION says:
where that is more than the item this program passes, pass the bytes that
follow the item in storage too.
"""
    if spec.given_back:
        out += f"""
## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs {spec.name}, so that is what the
goldens do, several to a session.
"""
    if spec.links:
        crates = ", ".join(f"`{crate_name(name)}` ({name})" for name in spec.links)
        out += f"""
## The programs it LINKs to

{crates}, and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.
"""
    if set(mq.CALLS) & set(spec.calls):
        out += """
## MQ

MQ's calls run on a model of a queue manager (`cobol_cics::mq`, which says what
it is written from), on the queues and messages the session has:
`self.cics.mqopen`, `mqclose`, `mqget`, `mqput` and `mqput1`. Each logs what it
was given and returns `comp_code` and `reason`, which the original has in its
CompCode and Reason items.

- Give them the record's own bytes, 01 level and all: `MQOD`, `MQMD`, `MQGMO`
  and `MQPMO` are read and written where IBM has their fields.
- The buffer is as long as BufferLength says. MQGET leaves what is past a shorter
  message's end as it was, and so must the port.
- A MQMD keeps what MQGET put in it until the program changes it: a reply put
  with the same one carries the request's MsgType, Expiry and ReplyToQ.
- `self.cics.retrieve(&mut area)` is RETRIEVE: its RESP and the data's length.
- Some sessions make a call fail with a reason of the queue manager's.
"""
    # DSNTIAC is Db2's: ``scaffold.sql_md`` has it.
    services = [
        c for c in spec.calls if c in SERVICES and c not in {"DSNTIAC", *mq.CALLS}
    ]
    for name in services:
        out += f"""
## CALL '{name}'

A Language Environment service, in the model (`cobol_cics::le`, which says
what it is written from): `self.cics.{name.lower()}(...)` logs the CALL, as
the original's does.
"""
    return out


def brief_md(spec: ProgramSpec) -> str:
    """What the brief adds for an online program."""

    return (
        _calls_md(spec)
        + f"""
## Online: {spec.name} runs on the CICS model

The original runs translated under cobc with the model `cobol-cics`
links in; the port runs on the same model, so every EXEC CICS is a call
on `self.cics` that logs what the original's would. The goldens compare
that log, command by command, what each DISPLAYed, and the files
afterwards.

- EXEC CICS `X` is the `Cics` method of its name (`read`, `send_map`,
  `return_`, `xctl`, ...), with the areas the command names; copy an
  output area back into its record (`as_bytes_mut()`).
- A command with RESP stores the code it returns; RESP2 is 0. EIBRESP is
  `self.cics.eib.resp()`, EIBRESP2 `resp2()`, EIBTASKN `taskn()`. Some
  sessions make a command, a LINK or an SQL statement fail with a condition
  its files do not give (an I/O error, a deadlock): keep what the original
  does then. A command without RESP or NOHANDLE, under no HANDLE CONDITION for its code,
  abends the task: `self.cics.unhandled(resp)?`.
- A RETURN or an XCTL that works and ABEND end the task: `Err(Leave::Ended)`
  after the call (`Err(self.cics.abend(code).into())` for ABEND).
- RETURN TRANSID can fail as any command can. Without RESP it is
  `self.cics.return_(Some(id), area)?`: the `?` is the abend. With RESP, NOHANDLE or
  IMMEDIATE it is `return_resp`, which gives the code, and the program goes on
  if that is not NORMAL.
- HANDLE ABEND LABEL is `self.cics.handle("ABEND LABEL")`; while it is
  active an abend goes to the label once: when a paragraph returns
  `Err(Leave::Abend(_))`, `main` asks `self.cics.take_abend_exit()` and
  if true runs the label's paragraph. ABEND CANCEL is `abend_cancel`,
  which no exit gets.
- READ UPDATE, REWRITE and DELETE with TOKEN are `read_token` and
  `delete_token`; ASSIGN is `assign("ABCODE", &mut item)`; FUNCTION RANDOM
  is `random(seed)`, the model's own sequence and not IBM's.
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
- Reading a signed DISPLAY item as a number rewrites its last byte if that is
  no sign of cobc's. In a commarea or a record others see it: after a
  comparison or a COMPUTE do `Stored::read`, after a MOVE to an item that is
  not DISPLAY `Stored::moved`, and put the item back with `set_x_stored`.
- A COMP-3 item another program filled is `runtime::packed_operand` of its
  bytes in a COMPUTE.
- STRING INTO a number's item copies bytes; it is no numeric MOVE.
- `cobol_record::functions` has NUMVAL, NUMVAL-C, their TEST functions,
  INTEGER-OF-DATE and DATE-OF-INTEGER as cobc computes them.
- A MOVE of text to a PIC 9 item is `runtime::digits(text, len)`; of a
  DISPLAY number to a COMP-3 one, sign as stored, `x_stored().packed(len)`.
- SEND MAP and SEND TEXT name their flags in the order ERASE, ERASEAUP,
  CURSOR, FREEKB, ALARM, DATAONLY, MAPONLY, FRSET, as the model logs them.
- Each task starts from fresh storage, as the original does when the
  region CANCELs it after each task.
"""
    )
