"""R7: what the goldens reach in the original, and scenarios until they
reach every reachable paragraph.

Coverage is measured on the original under GnuCOBOL, not on the port: the
program is built a second time with ``-ftraceall``, and the trace names the
line of every statement each run executes. A golden set is only as good as
the paths it drives the original down; a port is checked only where some
golden goes.

Scenarios generated from layouts alone (``scenarios``) reach the common
paths. ``explore`` adds scenarios, guided by the trace, until every
statement of every reachable paragraph has run or the budget is spent. Each
new scenario is a parent from the corpus with one to four mutations:

- **join**: insert a record into a keyed file whose key is the one a READ
  of the program builds (``ProgramSpec.joins``), from the fields of other
  files' records, or the literal it moves, so lookups hit (a DEFAULT
  disclosure group with a balance's type and category);
- **join all**: one driving record, and every lookup record it needs, each
  READ's key built from the records before it; **join every**: that for
  every driving record, so every lookup of the run hits;
- **field**: set a field to a value another record holds in a field of
  the same length, a literal of the program, or a new value;
- **clone**, **add**, **delete**: a record copied and changed, a new one,
  one fewer;
- **drop**: an input file missing or empty; **truncate**: its last record
  cut short;
- **parm**: a shorter PARM;
- **boundary**: put a comparison of the program on its boundary
  (``ProgramSpec.comparisons``): a field equal to the literal it is
  compared with, one unit or one byte below or above it, or negative zero;
  a field equal to (or just off) the field of the record the program
  compares it with, found by following the joins from the driving record.

A scenario is kept if it reaches a statement no kept scenario reached, or
lands a comparison on a boundary no kept scenario landed while running
that comparison: statement coverage alone cannot tell ``<`` from ``<=``.
Runs are deterministic, so the kept set is the same for the same seed.
"""

from __future__ import annotations

import os
import random
import shutil
import subprocess
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from decimal import Decimal, InvalidOperation
from pathlib import Path

from . import ims, oracle
from .copybook import Field
from .program import (
    Comparison,
    FileSpec,
    KeyJoin,
    Operand,
    ParagraphSpec,
    ProgramSpec,
)
from .scenarios import (
    SEED,
    Scenario,
    Values,
    _data_layout,
    _items,
    negative_zero,
    parm_like,
    parts,
    possible,
    sysin_lines,
)

BUDGET = 600  # mutated runs per program, at most
MAX_ROWS = 40  # records per file in a mutated scenario
Lines = set[tuple[str, int]]


# --------------------------------------------------------------------------
# traces
# --------------------------------------------------------------------------


def parse_trace(
    text: str, root: Path, names: dict[str, str] | None = None
) -> list[tuple[str, int]]:
    """(file, line) of every statement a ``TRACE_FORMAT`` trace shows ran,
    in the order they ran, with files relative to the estate root (others,
    such as the PARM driver and stubs, are left out). ``names``: a compiled
    file's name to its path in the estate, for a program translated first
    (every line kept where it was)."""

    root = root.resolve()
    current: str | None = None
    out: list[tuple[str, int]] = []
    for line in text.splitlines():
        if line.startswith("Source:"):
            path = line.split("'")[1] if "'" in line else ""
            if names is not None:
                current = names.get(Path(path).name)
                continue
            try:
                current = Path(path).resolve().relative_to(root).as_posix()
            except ValueError:
                current = None
            continue
        number, bar, _ = line.partition("|")
        if bar and current is not None and number.strip().isdigit():
            out.append((current, int(number)))
    return out


def paths(lines: list[tuple[str, int]]) -> set[tuple]:
    """What a run did, for telling runs apart: every statement, every pair
    of statements that ran one after the other (a branch taken), and how
    often each statement ran, in AFL's buckets (1, 2, 3, 4-7, 8-15, ...):
    a run that loops over more records is new."""

    counts = Counter(lines)
    buckets = {
        ("runs", line, min(n, 3) if n < 4 else 1 << (n.bit_length() - 1))
        for line, n in counts.items()
    }
    return set(counts) | set(zip(lines, lines[1:], strict=False)) | buckets


def traced_build(
    spec: ProgramSpec, root: Path, work: Path, sign: str = "ebcdic"
) -> oracle.Build:
    return oracle.build(
        spec, root, work, sign=sign, name="traced", extra=("-ftraceall",)
    )


def traced_run(
    build: oracle.Build, case: Scenario, root: Path, run_dir: Path, timeout: int = 10
) -> tuple[oracle.Outcome, Lines] | None:
    """Run ``case``; None if it does not finish within ``timeout``."""

    trace = run_dir.with_name(run_dir.name + ".trace")
    try:
        outcome = oracle.run(
            build,
            case.files,
            run_dir,
            parm=case.parm,
            now=case.now,
            timeout=timeout,
            trace=trace,
        )
    except subprocess.TimeoutExpired:
        return None
    finally:
        shutil.rmtree(run_dir, ignore_errors=True)
    text = trace.read_text(errors="replace") if trace.exists() else ""
    trace.unlink(missing_ok=True)
    names = None
    if build.spec.translated:
        names = {Path(f).name: f for f, _ in build.spec.statements}
        names[f"{build.spec.name}.cbl"] = build.spec.path
    return outcome, paths(parse_trace(text, root, names))


# --------------------------------------------------------------------------
# what a set of runs covers
# --------------------------------------------------------------------------


@dataclass
class Report:
    statements: int  # in reachable paragraphs
    covered: int
    paragraphs: int  # reachable ones with statements
    entered: int
    missed: list[tuple[str, int]]  # statements no run reached
    # "NAME (file:line)"; not those that only EXIT, which do nothing
    unentered: list[str]
    dead: list[str]

    @property
    def complete(self) -> bool:
        return not self.unentered

    def line(self) -> str:
        return (
            f"{self.entered}/{self.paragraphs} paragraphs, "
            f"{self.covered}/{self.statements} statements"
        )


def target(spec: ProgramSpec) -> Lines:
    """The statements of the paragraphs control can reach."""

    out: Lines = set()
    for file, line in spec.statements:
        p = spec.paragraph_at(file, line)
        if p is None or p.name not in spec.dead:
            out.add((file, line))
    return out


def _only_exits(p: ParagraphSpec) -> bool:
    """Whether there is nothing in the paragraph but EXIT."""

    code = [line[7:72] for line in p.text if line[6:7] not in ("*", "/")]
    words = " ".join(code).upper().replace(".", " ").split()
    return [w for w in words if w not in {p.name, "SECTION"}] == ["EXIT"]


def report(spec: ProgramSpec, covered: Lines) -> Report:
    want = target(spec)
    missed = sorted(want - covered)
    paragraphs = entered = 0
    unentered = []
    for p in spec.reachable:
        mine = {(f, n) for f, n in want if f == p.file and p.start <= n <= p.end}
        if not mine:
            continue
        paragraphs += 1
        if mine & covered:
            entered += 1
        elif not _only_exits(p):
            unentered.append(f"{p.name} ({p.file}:{p.start})")
    return Report(
        len(want), len(want & covered), paragraphs, entered, missed, unentered,
        list(spec.dead),
    )  # fmt: skip


# --------------------------------------------------------------------------
# mutations
# --------------------------------------------------------------------------


@dataclass
class _Case:
    rows: dict[str, list[bytes]]  # DD to records; a missing DD: file missing
    parm: str
    now: str
    tails: dict[str, bytes] = field(default_factory=dict)  # a partial record


class Mutator:
    def __init__(self, spec: ProgramSpec, sign: str, rng: random.Random):
        self.spec = spec
        self.rng = rng
        self.values = Values(rng, sign, spec.literals)
        self.inputs: dict[str, FileSpec] = {
            f.dd: f for f in oracle.inputs(spec) if f.record_len
        }
        self.layouts = {
            dd: _data_layout(spec, f) for dd, f in self.inputs.items()
        }  # fmt: skip
        self.leaves: dict[str, list[Field]] = {
            dd: [
                x
                for x in lay.fields()
                if x.kind != "group" and x.base != "FILLER"
                and x.offset + x.length <= self.inputs[dd].record_len
            ]
            for dd, lay in self.layouts.items()
            if lay is not None
        }  # fmt: skip
        self.items = {
            dd: _items(lay) for dd, lay in self.layouts.items() if lay is not None
        }
        self.joins: list[KeyJoin] = [j for j in spec.joins if j.dd in self.inputs]
        self.comparisons: list[Comparison] = [
            c
            for c in spec.comparisons
            if c.field.dd in self.inputs
            and (c.other is None or c.other.dd in self.inputs)
        ]
        self.sign = sign
        # Boundaries the last ``mutate`` put a comparison on: (where, op, how).
        self.landed: set[tuple[str, str, str]] = set()
        # Files without which the program never ends: not dropped.
        self.needed: set[str] = set()

    # scenarios <-> records

    def split(self, case: Scenario) -> _Case:
        rows, tails = {}, {}
        for dd, data in case.files.items():
            f = self.inputs.get(dd)
            if f is None or f.record_len is None:
                tails[dd] = data  # SYSIN: kept whole
                continue
            n = f.record_len
            whole = len(data) - len(data) % n
            rows[dd] = [data[i : i + n] for i in range(0, whole, n)]
            if whole < len(data):
                tails[dd] = data[whole:]
        return _Case(rows, case.parm, case.now, tails)

    def join(self, case: _Case, name: str) -> Scenario:
        files = {}
        for dd in self.inputs:
            if dd in case.rows:
                files[dd] = self._assemble(self.inputs[dd], case.rows[dd])
                files[dd] += case.tails.get(dd, b"")
        ordered = {f.dd: files[f.dd] for f in self.spec.files if f.dd in files}
        ordered = possible(self.spec, ordered)
        ordered |= {dd: d for dd, d in case.tails.items() if dd not in self.inputs}
        return Scenario(name, ordered, case.parm, case.now)

    def _assemble(self, f: FileSpec, rows: list[bytes]) -> bytes:
        rows = rows[:MAX_ROWS]
        if f.key is None:
            return b"".join(rows)
        k = f.key
        kept: dict[bytes, bytes] = {}
        alternates: set[bytes] = set()
        for row in rows:  # the first record with a key wins
            key = row[k.offset : k.offset + k.length]
            alts = [row[a.offset : a.offset + a.length] for a in f.alternates]
            if key in kept or any(a in alternates for a in alts):
                continue
            kept[key] = row
            alternates.update(alts)
        return b"".join(kept[key] for key in sorted(kept))

    # the mutations

    def mutate(self, parent: Scenario, name: str) -> Scenario:
        case = self.split(parent)
        case.rows = {dd: list(rows) for dd, rows in case.rows.items()}
        self.landed = set()
        ops = []
        if self.inputs:
            ops += [self._field, self._field, self._clone, self._add, self._delete]
            ops.append(self._drop)
        if self.joins:
            ops += [self._join, self._join, self._join_all, self._join_every]
        if self.comparisons:
            ops += [self._boundary, self._boundary]
        if any(f.key is None for f in self.inputs.values()):
            ops.append(self._truncate)
        if self.spec.takes_parm and case.parm:
            ops.append(self._parm)
        if self.spec.sysin:
            ops += [self._sysin, self._sysin]
        if self.spec.ims:
            ops.append(self._fault)
        for _ in range(self.rng.randint(1, 4) if ops else 0):
            self.rng.choice(ops)(case)
        return self.join(case, name)

    def _some_rows(self, case: _Case) -> str | None:
        choices = [dd for dd, rows in case.rows.items() if rows and dd in self.leaves]
        return self.rng.choice(choices) if choices else None

    def _value_for(self, case: _Case, x: Field, dd: str) -> bytes:
        roll = self.rng.random()
        if roll < 0.5:  # a value some record holds in a field this long
            seen = [
                row[y.offset : y.offset + y.length]
                for other, rows in case.rows.items()
                for y in self.leaves.get(other, [])
                if y.length == x.length
                for row in rows[:8]
            ]
            if seen:
                return self.rng.choice(seen)
        return self.values.field(x, self.items[dd].get(x.base))

    def _set(self, case: _Case, dd: str, row: bytes) -> bytes:
        x = self.rng.choice(self.leaves[dd])
        value = self._value_for(case, x, dd)[: x.length].ljust(x.length, b" ")
        return row[: x.offset] + value + row[x.offset + x.length :]

    def _field(self, case: _Case) -> None:
        dd = self._some_rows(case)
        if dd is None:
            return self._add(case)
        rows = case.rows[dd]
        i = self.rng.randrange(len(rows))
        rows[i] = self._set(case, dd, rows[i])

    def _clone(self, case: _Case) -> None:
        dd = self._some_rows(case)
        if dd is None:
            return self._add(case)
        rows = case.rows[dd]
        rows.insert(
            self.rng.randrange(len(rows) + 1),
            self._set(case, dd, self.rng.choice(rows)),
        )

    def _fresh(self, dd: str) -> bytes:
        f = self.inputs[dd]
        layout = self.layouts[dd]
        assert f.record_len is not None
        if layout is None:
            return bytes(self.rng.choice(b"ABC012 ") for _ in range(f.record_len))
        return self.values.record(layout, f.record_len)

    def _add(self, case: _Case) -> None:
        dd = self.rng.choice(sorted(self.inputs))
        rows = case.rows.setdefault(dd, [])
        rows.insert(self.rng.randrange(len(rows) + 1), self._fresh(dd))

    def _delete(self, case: _Case) -> None:
        dd = self._some_rows(case)
        if dd is not None:
            rows = case.rows[dd]
            del rows[self.rng.randrange(len(rows))]

    def _drop(self, case: _Case) -> None:
        dd = self.rng.choice(sorted(self.inputs))
        if self.rng.random() < 0.5 and dd not in self.needed:
            case.rows.pop(dd, None)
        else:
            case.rows[dd] = []

    def _sysin(self, case: _Case) -> None:
        """New SYSIN lines, or one of them changed, or none at all."""

        roll = self.rng.random()
        old = case.tails.get(oracle.SYSIN, b"").split(b"\n")[:-1]
        if roll < 0.1:
            case.tails.pop(oracle.SYSIN, None)
        elif roll < 0.5 and old:
            n = self.rng.randrange(len(old))
            old[n] = sysin_lines(self.rng, 1, self.spec, n)[:-1]
            case.tails[oracle.SYSIN] = b"".join(line + b"\n" for line in old)
        else:
            count = self.rng.randint(1, len(self.spec.sysin) + 1)
            case.tails[oracle.SYSIN] = sysin_lines(self.rng, count, self.spec)

    def _fault(self, case: _Case) -> None:
        """Another DL/I call that fails, or none."""

        assert self.spec.ims is not None
        case.tails.pop(ims.FAULTS, None)
        if self.rng.random() < 0.7:
            case.tails[ims.FAULTS] = ims.faults(self.rng, self.spec.ims)

    def _truncate(self, case: _Case) -> None:
        """A sequential input whose last record is cut short."""

        dd = self.rng.choice(sorted(d for d, f in self.inputs.items() if f.key is None))
        n = self.inputs[dd].record_len or 1
        case.tails[dd] = self._fresh(dd)[: self.rng.randrange(1, n)]

    def _parm(self, case: _Case) -> None:
        if case.parm and parts(case.parm) and self.rng.random() < 0.8:
            case.parm = parm_like(self.rng, case.parm)
        elif case.parm:
            case.parm = case.parm[: self.rng.randrange(len(case.parm))]

    def _join(self, case: _Case) -> None:
        """A record one keyed READ finds (``_link``)."""

        self._link(case, self.rng.choice(self.joins), {})

    def _join_all(self, case: _Case) -> None:
        """Every record one driving record needs: each keyed READ in source
        order, all from the same records, so a lookup that takes its key
        from an earlier lookup's record (a balance's account, then the
        account's disclosure group) finds it too."""

        chosen: dict[str, bytes] = {}
        for j in self.joins:
            self._link(case, j, chosen)

    def _join_every(self, case: _Case) -> None:
        """``_join_all`` for every record of every file read in sequence
        that a key is built from: every lookup of the run hits."""

        driving = sorted(
            {
                p.source_dd
                for j in self.joins
                for p in j.parts
                if p.source_dd in self.inputs
                and self.inputs[p.source_dd].access == "sequential"
            }
        )
        for dd in driving:
            for row in list(case.rows.get(dd, []))[:MAX_ROWS]:
                chosen = {dd: row}
                for j in self.joins:
                    self._link(case, j, chosen)

    def _link(self, case: _Case, j: KeyJoin, chosen: dict[str, bytes]) -> None:
        """Insert a record the READ at ``j.where`` finds: its key built as
        the program builds it, from one record of each file it takes fields
        from (``chosen``, else one picked now, else a new one)."""

        f = self.inputs[j.dd]
        rows = case.rows.setdefault(j.dd, [])
        row = bytearray(self.rng.choice(rows) if rows else self._fresh(j.dd))
        for part in j.parts:
            n = part.target.length
            if part.literal is not None:
                if part.target.pic is None:
                    value = part.literal.encode("latin-1")[:n].ljust(n, b" ")
                else:
                    value = self.values.encode(part.target, int(part.literal))
            else:
                dd = part.source_dd
                assert dd is not None and part.source_offset is not None
                if dd not in chosen:
                    have = case.rows.get(dd) or []
                    if not have and dd in self.inputs:
                        have = case.rows.setdefault(dd, [])
                        have.append(self._fresh(dd))
                    chosen[dd] = self.rng.choice(have) if have else b""
                at = part.source_offset
                value = chosen[dd][at : at + n]
                if len(value) != n:
                    continue
            row[part.offset : part.offset + n] = value
        assert f.record_len is not None
        new = bytes(row[: f.record_len])
        rows.insert(0, new)
        chosen[j.dd] = new

    def _boundary(self, case: _Case) -> None:
        """Put one comparison on (or just off) its boundary."""

        c = self.rng.choice(self.comparisons)
        a = c.field
        if c.other is None:
            assert c.literal is not None
            how, value = self.rng.choice(self._near_literal(a, c.literal))
            rows = case.rows.setdefault(a.dd, [])
            if not rows:
                rows.append(self._fresh(a.dd))
            i = self.rng.randrange(len(rows))
            rows[i] = _put(rows[i], a, value)
            self.landed.add((c.where, c.op, how))
            return
        b = c.other
        driving = {dd for dd, f in self.inputs.items() if f.access == "sequential"}
        if b.dd in driving and a.dd not in driving:
            a, b = b, a  # follow the lookups from the record read in sequence
        rows = case.rows.setdefault(a.dd, [])
        if not rows:
            rows.append(self._fresh(a.dd))
        i = self.rng.randrange(len(rows))
        chosen = {a.dd: rows[i]}
        if b.dd != a.dd:
            for j in self.joins:
                self._link(case, j, chosen)
        if b.dd not in chosen:
            have = case.rows.setdefault(b.dd, [])
            if not have:
                have.append(self._fresh(b.dd))
            chosen[b.dd] = self.rng.choice(have)
        target = chosen[b.dd]
        value = chosen[a.dd][a.offset : a.offset + a.length]
        value = value[: b.length].ljust(b.length, b" ")
        hows = [("equal", value)]
        if not (a.whole and a.field.pic) and not (b.whole and b.field.pic):
            hows += [("below", _nudge(value, -1)), ("above", _nudge(value, 1))]
        how, value = self.rng.choice(hows)
        rows = case.rows[b.dd]
        k = next(k for k, r in enumerate(rows) if r is target)
        rows[k] = _put(target, b, value)
        self.landed.add((c.where, c.op, how))

    def _near_literal(self, x: Operand, literal: str) -> list[tuple[str, bytes]]:
        """The literal as ``x`` holds it, and the values just off it."""

        f = x.field
        if x.whole and f.pic is not None:
            try:
                units = int(Decimal(literal).scaleb(f.pic.scale))
            except (InvalidOperation, ValueError):
                return [("equal", literal.encode("latin-1")[: x.length])]
            near = [
                ("equal", self.values.encode(f, units)),
                ("below", self.values.encode(f, units - 1)),
                ("above", self.values.encode(f, units + 1)),
            ]
            zero = negative_zero(f, self.sign) if units == 0 else None
            return near + ([("negative zero", zero)] if zero else [])
        value = literal.encode("latin-1")[: x.length].ljust(x.length, b" ")
        return [
            ("equal", value),
            ("below", _nudge(value, -1)),
            ("above", _nudge(value, 1)),
        ]


def _put(row: bytes, x: Operand, value: bytes) -> bytes:
    if x.offset + x.length > len(row):
        return row
    return row[: x.offset] + value[: x.length] + row[x.offset + x.length :]


def _nudge(value: bytes, step: int) -> bytes:
    """One collating position below or above: the last byte moved by one."""

    if not value:
        return value
    last = max(0, min(255, value[-1] + step))
    return value[:-1] + bytes([last])


# --------------------------------------------------------------------------
# explore
# --------------------------------------------------------------------------


@dataclass
class Explored:
    added: list[Scenario]  # the scenarios that took a path none before had
    covered: Lines  # statements the base scenarios and the added ones ran
    runs: int  # mutated scenarios tried
    timed_out: int
    report: Report
    base_report: Report  # what the base scenarios alone reached
    outcomes: dict[str, oracle.Outcome] = field(default_factory=dict)  # traced
    # Comparison boundaries landed while the comparison ran: (where, op, how).
    boundaries: list[tuple[str, str, str]] = field(default_factory=list)


def _lines(features: set[tuple]) -> Lines:
    return {x for x in features if len(x) == 2 and isinstance(x[1], int)}


def explore(
    spec: ProgramSpec,
    root: Path,
    work: Path,
    base: list[Scenario],
    sign: str = "ebcdic",
    budget: int = BUDGET,
    seed: int = SEED,
    jobs: int | None = None,
) -> Explored:
    """Add to ``base`` every mutated scenario that runs a statement, or a
    pair of statements one after the other, that no scenario before it
    ran, until ``budget`` mutated runs are spent."""

    build = traced_build(spec, root, work / "traced", sign)
    rng = random.Random(f"{spec.name}-explore-{seed}")
    mutator = Mutator(spec, sign, rng)
    jobs = jobs or min(8, os.cpu_count() or 1)
    counter = iter(range(10**9))
    outcomes: dict[str, oracle.Outcome] = {}

    def run(case: Scenario) -> tuple[oracle.Outcome, set[tuple]] | None:
        return traced_run(build, case, root, work / "runs" / f"{next(counter):06d}")

    seen: set[tuple] = set()
    corpus: list[Scenario] = []
    timed_out = 0
    with ThreadPoolExecutor(jobs) as pool:
        for case, got in zip(base, pool.map(run, base), strict=True):
            if got is None:
                timed_out += 1
                mutator.needed |= mutator.inputs.keys() - case.files.keys()
                continue
            outcomes[case.name] = got[0]
            corpus.append(case)
            seen |= got[1]
        base_report = report(spec, _lines(seen))
        added: list[Scenario] = []
        runs = 0
        while runs < budget and corpus:
            batch, landed = [], []
            for _ in range(jobs):
                recent = corpus[-8:] if rng.random() < 0.5 else corpus
                batch.append(mutator.mutate(rng.choice(recent), "candidate"))
                landed.append(mutator.landed)
            runs += len(batch)
            for case, lands, got in zip(
                batch, landed, pool.map(run, batch), strict=True
            ):
                if got is None:
                    timed_out += 1
                    continue
                features = got[1] | {
                    ("boundary", where, op, how)
                    for where, op, how in lands
                    if _at(where) in got[1]
                }
                if features - seen:
                    case.name = f"cover-{len(added):03d}"
                    added.append(case)
                    corpus.append(case)
                    outcomes[case.name] = got[0]
                    seen |= features
    covered = _lines(seen)
    boundaries = sorted(x[1:] for x in seen if x[0] == "boundary")
    return Explored(
        added,
        covered,
        runs,
        timed_out,
        report(spec, covered),
        base_report,
        outcomes,
        boundaries,
    )


def _at(where: str) -> tuple[str, int]:
    file, line = where.rsplit(":", 1)
    return file, int(line)
