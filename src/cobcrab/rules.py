"""H1: regulation rules run on a port.

The rules, their bindings to a program's files and the inputs at their
boundaries come from COBOL Archaeologist (the *rule engine*), an optional
package that is never copied here. It must be an editable install of a
checkout, because its bindings and patches live beside its source.

A rule says, for each reasonable reading of a clause, which outputs are
allowed. A run *breaks* it only when its output is outside every reading;
outside some of them, it *depends* on the reading. That no run breaks a
rule says nothing about the clauses with no rule, or the inputs not run.

The engine keeps signed DISPLAY numbers as GnuCOBOL's ASCII build does
(``p`` to ``y`` for minus); ports and ``-fsign=EBCDIC`` builds keep IBM's
overpunch (``{A-I``, ``}J-R``). Records are converted on the way in and out.

    python -m cobcrab.rules check carddemo CBTRN02C --crate rust/cbtrn02c
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from decimal import Decimal
from functools import cached_property
from pathlib import Path
from typing import TYPE_CHECKING, Any

from . import oracle, program
from .oracle import Golden, Outcome
from .program import ProgramSpec
from .scenarios import Scenario

if TYPE_CHECKING:
    from cobol_archaeologist.layout import Item
    from cobol_archaeologist.prove import Target


class EngineMissing(RuntimeError):
    """COBOL Archaeologist is not installed from a checkout."""


def engine_root() -> Path:
    """The rule engine's checkout; EngineMissing if there is none."""

    try:
        from cobol_archaeologist import detect
    except ImportError as exc:
        raise EngineMissing(
            "the rule engine is not installed: clone skittlegit/cobol next to "
            "this repository and `pip install -e` it"
        ) from exc
    root = Path(detect.ROOT)
    if not (root / "data" / "bindings").is_dir():
        raise EngineMissing(f"{root} holds no bindings: install a checkout with -e")
    return root


# --------------------------------------------------------------------------
# signs
# --------------------------------------------------------------------------

_NATIVE = b"0123456789pqrstuvwxy"  # +0 to +9, -0 to -9
_IBM = b"{ABCDEFGHI}JKLMNOPQR"
_TO_IBM = dict(zip(_NATIVE, _IBM, strict=True))
_TO_NATIVE = dict(zip(_IBM, _NATIVE, strict=True))


def _sign_bytes(layout: Item) -> list[int]:
    """Offset of the sign byte of every signed DISPLAY number in a record."""

    found: list[int] = []

    def walk(item: Item, at: int) -> None:
        if item.pic is not None:
            if item.pic.kind == "9" and item.pic.signed and item.usage == "DISPLAY":
                found.extend(
                    at + (n + 1) * item.storage - 1 for n in range(item.occurs)
                )
            return
        for child in item.children:
            if child.redefines is None:
                for n in range(child.occurs if child.children else 1):
                    walk(child, at + n * child.storage)
                at += child.storage * child.occurs

    walk(layout, 0)
    return found


def _convert(record: bytes, layout: Item, table: dict[int, int]) -> bytes:
    out = bytearray(record)
    for at in _sign_bytes(layout):
        if at < len(out):
            out[at] = table.get(out[at], out[at])
    return bytes(out)


def to_ibm_signs(record: bytes, layout: Item) -> bytes:
    """``record`` with GnuCOBOL's ASCII signs made IBM's overpunch."""

    return _convert(record, layout, _TO_IBM)


def to_native_signs(record: bytes, layout: Item) -> bytes:
    """The inverse of :func:`to_ibm_signs`."""

    return _convert(record, layout, _TO_NATIVE)


# --------------------------------------------------------------------------
# a program bound to a rule
# --------------------------------------------------------------------------


@dataclass
class Judgement:
    """What a rule says of a set of runs."""

    rule: str
    runs: int = 0
    holds: int = 0
    depends: int = 0  # breaks some readings of the clause, not all
    breaks: int = 0  # breaks every reading, or an invariance
    abended: int = 0  # stopped, or refused its input: nothing to judge
    breaking: list[str] = field(default_factory=list)  # scenario names
    example: str | None = None  # the first of them, in the rule's terms

    def line(self) -> str:
        said = f"{self.rule}: {self.breaks} of {self.runs} runs breaks every reading"
        if self.breaks != 1:
            said = said.replace("breaks every", "break every")
        if self.depends:
            said += f", {self.depends} depend on the reading"
        if self.abended:
            said += f", {self.abended} gave nothing to judge"
        return said + (f"; {self.example}" if self.example else "")


def _said(values: dict[str, Any]) -> str:
    return ", ".join(f"{k}={v}" for k, v in values.items())


@dataclass
class Bound:
    """A CardDemo batch program bound to a rule through its files."""

    program: str
    rule: str  # its id
    cite: str
    target: Target = field(repr=False)  # the engine's

    @cached_property
    def _cases(self) -> dict[str, tuple[dict[str, Any], list[str]]]:
        """Scenario name to the rule's inputs and the records they become.
        Two inputs with the same records are the same run: one is kept."""

        from cobol_archaeologist import fix, stratum

        t = self.target
        found: dict[tuple[str, ...], dict[str, Any]] = {}
        for x in [
            *stratum.inputs(t),
            *fix.known_inputs(self.program, t.rule),
        ]:
            full = t.binding.complete(t.rule, x)
            if not t.rule.valid(full):
                continue
            try:
                lines = t.interface.lines(full)
            except ValueError:  # the program's fields cannot hold it
                continue
            found.setdefault(tuple(lines), full)
        return {
            f"rule-{n:04d}": (x, list(lines))
            for n, (lines, x) in enumerate(found.items())
        }

    def inputs(self, name: str) -> dict[str, Any]:
        """The rule's inputs behind a scenario."""

        return dict(self._cases[name][0])

    def _layout(self, select: str) -> Item | None:
        interface = self.target.interface
        if select in interface.layouts:
            return interface.layouts[select]
        try:
            return interface.corpus.layout(interface.defs[select].assign)
        except KeyError:  # the engine lays out only the files with sample data
            return None

    def _data(self, select: str, rows: list[bytes]) -> bytes:
        """A data set as a port reads it: whole records with IBM signs, an
        indexed file's in key order."""

        defn, layout = self.target.interface.defs[select], self._layout(select)
        rows = [r.ljust(defn.length)[: defn.length] for r in rows]
        if layout is not None:
            rows = [to_ibm_signs(r, layout) for r in rows]
        if defn.organization == "indexed":
            at, size = defn.key.offset, defn.key.length
            rows.sort(key=lambda r: r[at : at + size])
        return b"".join(rows)

    @cached_property
    def _scenarios(self) -> list[Scenario]:
        from .scaffold import CARDDEMO

        interface = self.target.interface
        spec = interface.corpus.spec["batch"].get(self.program, {})
        reads = {f.dd for f in oracle.inputs(program.load(CARDDEMO, self.program))}
        selects = {s: d for s, d in interface.defs.items() if d.assign in reads}
        bound_files = self.target.binding.records
        shipped = {
            d.assign: self._data(s, interface.shipped.get(s, []))
            for s, d in selects.items()
            if s not in bound_files
        }
        out = []
        for name, (_, lines) in self._cases.items():
            rows: dict[str, list[bytes]] = {s: [] for s in bound_files}
            for line in lines:
                select, _, text = line.partition(":")
                rows[select].append(text.encode("latin-1"))
            files = shipped | {
                selects[s].assign: self._data(s, r)
                for s, r in rows.items()
                if s in selects
            }
            out.append(Scenario(name, files, spec.get("parm", "")))
        return out

    def scenarios(self) -> list[Scenario]:
        """Every distinct input the engine has for the rule: its sweep of
        the boundaries, its random inputs and those that showed a defect."""

        return list(self._scenarios)

    def _outputs(self, ran: Outcome | Golden) -> dict[str, Any] | None:
        """The rule's outputs, read from the files a run left; None if one
        does not read as a number."""

        from cobol_archaeologist.bind import _mapped
        from cobol_archaeologist.layout import load

        interface = self.target.interface
        found: dict[str, Any] = {}
        for name, out in self.target.binding.outputs.items():
            select = out["file"]
            defn = interface.defs[select]
            data = ran.outputs.get(defn.assign) or b""
            rows = [data[i : i + defn.length] for i in range(0, len(data), defn.length)]
            value: Any = len(rows)
            if not out.get("count"):
                at, size = interface.offsets[select][out["sum"].upper()]
                item = interface.fields[select][out["sum"].upper()]
                layout = interface.layouts[select]
                try:
                    value = sum(
                        (
                            load(item, to_native_signs(r, layout)[at : at + size])
                            for r in rows
                        ),
                        Decimal(0),
                    )
                except ValueError:
                    return None
            found[name] = _mapped(out, value)
        return found

    def judge(self, outcomes: dict[str, Outcome | Golden | None]) -> Judgement:
        """The rule on what each scenario's run did (None: it did not
        finish), by scenario name."""

        from cobol_archaeologist import fix, prove

        t = self.target
        seen: dict[str, prove.Observation] = {}
        for name, ran in outcomes.items():
            x, lines = self._cases[name]
            y: dict[str, Any] | None = None
            if ran is not None and (ran.exit_code & 0xFF) in t.binding.exits:
                if not t.interface.rejected(ran.stdout.decode("latin-1")):
                    y = self._outputs(ran)
            seen[name] = prove.Observation(x, lines, y or {}, abended=not y)
        varied = fix.variant_runs(t.rule, list(seen.values()))
        got = Judgement(self.rule, runs=len(seen))
        for name, o in seen.items():
            if o.abended:
                got.abended += 1
            elif t.rule.breaks_every_reading(o.x, o.outputs) or fix._key(o) in varied:
                got.breaks += 1
                got.breaking.append(name)
            elif t.rule.broken(o.x, o.outputs):
                got.depends += 1
            else:
                got.holds += 1
        if got.breaking:
            o = seen[got.breaking[0]]
            got.example = f"{got.breaking[0]}: {_said(o.x)} gives {_said(o.outputs)}"
        return got


def bound(name: str) -> Bound | None:
    """CardDemo's program ``name`` bound to its rule; None if the engine has
    no binding for it, or one through ACCEPT and DISPLAY."""

    path = engine_root() / "data" / "bindings" / f"{name.upper()}.json"
    if not path.is_file():
        return None
    from cobol_archaeologist import fix
    from cobol_archaeologist.bind import Binding
    from cobol_archaeologist.corpus import Corpus

    if Binding.load(path).corpus != "carddemo":
        return None
    if not Corpus("carddemo").available():
        raise EngineMissing(
            f"the rule engine has no CardDemo: run {engine_root()}"
            "/scripts/fetch_corpora.sh"
        )
    t = fix.original(name.upper())
    return Bound(name.upper(), t.rule.id, t.rule.cite, t)


# --------------------------------------------------------------------------
# runs
# --------------------------------------------------------------------------


def _jobs(jobs: int | None) -> int:
    return jobs or min(8, os.cpu_count() or 1)


def run_all(
    run: Callable[[Scenario | Golden, Path], Outcome | None],
    cases: list,
    work: Path,
    jobs: int | None = None,
) -> dict[str, Outcome | None]:
    """``run`` on every case, each in its own directory, which is removed
    after it: a rule has over a thousand cases."""

    work.mkdir(parents=True, exist_ok=True)

    def one(case: Scenario | Golden) -> Outcome | None:
        run_dir = work / case.name
        try:
            return run(case, run_dir)
        finally:
            shutil.rmtree(run_dir, ignore_errors=True)

    with ThreadPoolExecutor(_jobs(jobs)) as pool:
        return {c.name: o for c, o in zip(cases, pool.map(one, cases), strict=True)}


def record(
    build: oracle.Build, cases: list[Scenario], work: Path, jobs: int | None = None
) -> list[Golden]:
    """What a cobc build does on each case. A run that does not finish is an
    error, not a case left out."""

    def run(case: Scenario, run_dir: Path) -> Outcome:
        try:
            return oracle.run(
                build, case.files, run_dir, parm=case.parm, now=case.now, timeout=30
            )
        except subprocess.TimeoutExpired as exc:
            raise RuntimeError(f"{case.name}: the cobc build did not finish") from exc

    ran = run_all(run, cases, work, jobs)
    return [
        Golden(
            c.name,
            c.parm,
            c.now,
            dict(c.files),
            ran[c.name].stdout,
            ran[c.name].exit_code & 0xFF,
            ran[c.name].outputs,
        )
        for c in cases
    ]


def run_ports(
    binary: Path,
    spec: ProgramSpec,
    goldens: list[Golden],
    work: Path,
    jobs: int | None = None,
) -> dict[str, Outcome | None]:
    """The port on each golden's inputs; None where it does not finish."""

    from . import gate

    return run_all(
        lambda case, run_dir: gate.run_port(binary, spec, case, run_dir),
        goldens,
        work,
        jobs,
    )


# --------------------------------------------------------------------------
# the check
# --------------------------------------------------------------------------


@dataclass
class Checked:
    bound: Bound
    original: Judgement
    port: Judgement
    differs: dict[str, list[str]]  # scenario name to its differences

    def text(self) -> str:
        b, runs = self.bound, self.original.runs
        out = [
            f"{b.program}: rule {b.rule} ({b.cite})",
            f"  original  {self.original.line()}",
            f"  port      {self.port.line()}",
            f"  the port equals the original on {runs - len(self.differs)} of {runs}"
            " runs, byte for byte",
        ]
        if self.differs:
            name, diffs = next(iter(self.differs.items()))
            out.append(f"  first difference, {name}: {diffs[0]}")
        out.append("  Only this rule was checked, on these inputs.")
        return "\n".join(out)


def check(
    root: Path, name: str, crate: Path, work: Path, jobs: int | None = None
) -> Checked:
    """Build the port in ``crate`` and run it and the original on the rule's
    inputs. ValueError if the program has no binding or does not build."""

    from . import gate

    b = bound(name)
    if b is None:
        raise ValueError(f"{name}: the rule engine has no binding to its files")
    work = work.resolve()
    built = gate._cargo(
        crate, work / "target", "build", "--quiet", "--release", "--bins"
    )
    if built.returncode != 0:
        raise ValueError(f"{crate} does not build: {built.stderr.strip()[-500:]}")
    binary = work / "target" / "release" / gate.package_name(crate)
    spec = program.load(root, b.program)
    build = oracle.build(spec, root, work / "cobc", sign="ebcdic")
    goldens = record(build, b.scenarios(), work / "original", jobs)
    ran = run_ports(binary, spec, goldens, work / "port", jobs)
    differs = {
        g.name: d for g in goldens if (d := gate.differences(spec, g, ran[g.name]))
    }
    return Checked(b, b.judge({g.name: g for g in goldens}), b.judge(ran), differs)


def main(argv: list[str] | None = None) -> int:
    from .scaffold import CARDDEMO

    parser = argparse.ArgumentParser(prog="cobcrab.rules")
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("check", help="a program's rule on the original and its port")
    p.add_argument("estate", choices=["carddemo"])
    p.add_argument("program")
    p.add_argument("--crate", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=None)
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory() as tmp:
        try:
            got = check(CARDDEMO, args.program, args.crate, Path(tmp), args.jobs)
        except (EngineMissing, ValueError) as exc:
            print(exc, file=sys.stderr)
            return 2
    print(got.text())
    return 1 if got.differs else 0


if __name__ == "__main__":
    raise SystemExit(main())
