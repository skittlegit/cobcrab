"""R7: the gate. Mechanical checks on a port, whoever wrote it.

A port passes when every check below holds; nothing in it is judged by a
model or a reviewer:

1. **builds**: ``cargo build``, ``cargo fmt --check`` and ``cargo clippy
   -D warnings`` are clean;
2. **goldens**: the crate's own tests pass (``cargo test``: its goldens
   replayed in process);
3. **held out**: the port binary equals the GnuCOBOL build of the original
   on scenarios it was never shown (another seed, explored again), so a
   port cannot pass by knowing its goldens;
4. **shadow**: on the estate's own data, where the estate has data for
   every input the program reads, the two runs are equal;
5. **coverage**: the held-out scenarios enter every reachable paragraph of
   the original (``cover``), so the comparison reaches the whole program;
6. **budget**: the port's CPU time over all those runs is within
   ``BUDGET_CPU`` times the GnuCOBOL build's, and its peak memory within
   ``BUDGET_RSS_MIB`` (measured on GnuCOBOL on x86, not on z/OS).

Two more run when a regulation rule is bound to the program (H2,
``rules``). **rule inputs**: the port equals the build on the inputs at the
rule's boundaries too, which held-out scenarios can miss. **rule**: whether
the program breaks the rule there. A faithful port breaks it where the
original does, and a person decides what to do. A decision to fix is an
intended change (``changes``): the baseline becomes the patched original, the
change must be **approved**, and the rule may no longer be broken.

"Equal" is byte for byte: stdout, the exit code, and every output file
(indexed ones in key order). A difference is reported down to the record
and the field.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING

from . import cover, oracle, scenarios
from .copybook import Layout
from .oracle import Golden, Outcome
from .program import ProgramSpec
from .scenarios import _data_layout

if TYPE_CHECKING:
    from .changes import Change
    from .rules import Bound

# --------------------------------------------------------------------------
# running a port
# --------------------------------------------------------------------------


def port_environment(now: str, spec: ProgramSpec | None = None) -> dict[str, str]:
    """The oracle's environment; a port of a program that calls a modelled
    routine also logs its calls where the model would (``COBCRAB_CALLS``)."""

    env = oracle.environment(now)
    if spec is not None and spec.modelled:
        env["COBCRAB_CALLS"] = oracle.CALL_LOG
    return env


def run_port(
    binary: Path, spec: ProgramSpec, case: Golden, run_dir: Path, timeout: int = 60
) -> Outcome | None:
    """Run the port as its JCL step runs (files by DD name in the working
    directory, the PARM as its argument); None if it does not finish."""

    run_dir.mkdir(parents=True)
    for dd, data in case.files.items():
        (run_dir / dd).write_bytes(data)
    command = [str(binary)] + ([case.parm] if spec.takes_parm else [])
    try:
        ran = subprocess.run(
            command,
            cwd=run_dir,
            env=port_environment(case.now, spec),
            input=oracle.stdin(spec, case.files),
            capture_output=True,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return None
    outputs = {
        dd: (run_dir / dd).read_bytes() if (run_dir / dd).exists() else None
        for dd in case.outputs
    }
    return Outcome(ran.stdout, ran.returncode & 0xFF, outputs)


# --------------------------------------------------------------------------
# differences
# --------------------------------------------------------------------------


def _field_at(layout: Layout | None, offset: int) -> str | None:
    if layout is None:
        return None
    found = [
        f
        for f in layout.fields()
        if f.kind != "group" and f.offset <= offset < f.offset + f.length
    ]
    return found[-1].name if found else None


def _file_difference(
    dd: str, want: bytes | None, got: bytes | None, size: int, layout: Layout | None
) -> str:
    if want is None or got is None:

        def says(d: bytes | None) -> str:
            return "no file" if d is None else f"{len(d)} bytes"

        return f"{dd}: cobc {says(want)}, port {says(got)}"
    for start in range(0, max(len(want), len(got)), size):
        a, b = want[start : start + size], got[start : start + size]
        if a == b:
            continue
        record = start // size + 1
        if not a or not b:
            return f"{dd}: cobc {len(want) // size} records, port {len(got) // size}"
        at = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), None)
        if at is None:
            return f"{dd} record {record}: cobc {len(a)} bytes, port {len(b)}"
        name = _field_at(layout, at)
        where = f" {name}" if name else ""
        return (
            f"{dd} record {record}{where} (offset {at}): "
            f"cobc {a[at : at + 20]!r}, port {b[at : at + 20]!r}"
        )
    return f"{dd}: differs"


def differences(spec: ProgramSpec, want: Golden, got: Outcome | None) -> list[str]:
    """Every way ``got`` is not what the original did, one line each."""

    if got is None:
        return ["the port did not finish"]
    out = []
    if got.exit_code != want.exit_code:
        out.append(f"exit code: cobc {want.exit_code}, port {got.exit_code}")
    if got.stdout != want.stdout:
        a, b = want.stdout.splitlines(), got.stdout.splitlines()
        n = next(
            (i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b))
        )
        line_a = a[n] if n < len(a) else b"(none)"
        line_b = b[n] if n < len(b) else b"(none)"
        out.append(f"stdout line {n + 1}: cobc {line_a!r}, port {line_b!r}")
    for dd, data in want.outputs.items():
        have = got.outputs.get(dd)
        if have == data:
            continue
        f = next((f for f in spec.files if f.dd == dd), None)
        size = (f.record_len if f else None) or max(len(data or b""), 1)
        layout = _data_layout(spec, f) if f else None
        out.append(_file_difference(dd, data, have, size, layout))
    return out


def differential(
    binary: Path,
    spec: ProgramSpec,
    goldens: list[Golden],
    work: Path,
    jobs: int | None = None,
) -> dict[str, list[str]]:
    """Each golden the port does not reproduce, with its differences."""

    jobs = jobs or min(8, os.cpu_count() or 1)

    def one(i_case: tuple[int, Golden]) -> list[str]:
        i, case = i_case
        return differences(
            spec, case, run_port(binary, spec, case, work / f"{i:05d}-{case.name}")
        )

    with ThreadPoolExecutor(jobs) as pool:
        found = list(pool.map(one, enumerate(goldens)))
    return {g.name: d for g, d in zip(goldens, found, strict=True) if d}


# --------------------------------------------------------------------------
# shadow: the estate's own data
# --------------------------------------------------------------------------


def _raw_bytes(layout: Layout | None, length: int) -> list[bool]:
    """The bytes of packed and binary fields: copied as they are, while
    every other byte (text, zoned digits and their sign) is cp037."""

    raw = [False] * length
    if layout is None:
        return raw
    for f in layout.fields():
        if (
            f.kind != "group"
            and f.pic is not None
            and f.pic.usage in {"comp-3", "comp"}
        ):
            for i in range(f.offset, min(f.offset + f.length, length)):
                raw[i] = True
    return raw


def from_ebcdic(data: bytes, length: int, layout: Layout | None) -> bytes:
    """An EBCDIC data set as GnuCOBOL holds it with ``-fsign=EBCDIC``:
    what R2's ``Record::from_ebcdic`` does, record by record."""

    raw = _raw_bytes(layout, length)
    text = data.decode("cp037").encode("latin-1")
    return bytes(data[i] if raw[i % length] else text[i] for i in range(len(data)))


def shadow_data(
    spec: ProgramSpec, root: Path
) -> tuple[dict[str, bytes] | None, list[str]]:
    """Every input of the program as the estate's own data, found through
    R3's lineage from the JCL step that runs it (a data file the data set
    is loaded or copied from); else None and what is missing."""

    from . import assess, estate

    e = estate.load(root)
    sets, _ = assess._lineage(e)
    steps = [s for job in e.jobs for s in job.steps if s.pgm == spec.name]
    if not steps:
        return None, [f"no JCL step runs {spec.name}"]
    step = steps[0]
    files, notes = {}, []
    for f in oracle.inputs(spec):
        dd = step.dds.get(f.dd)
        if dd is None or not dd.dsn:
            notes.append(f"{f.dd}: no data set in {step.file}:{step.line}")
            continue
        seeds, _ = assess._origins(dd.dsn, sets)
        found = None
        for chain, seed in seeds:
            path = sets[seed].file
            if (
                path is not None
                and f.record_len
                and path.stat().st_size % f.record_len == 0
            ):
                found = (chain, path)
                break
        if found is None:
            notes.append(f"{f.dd}: no data file for {dd.dsn}")
            continue
        assert f.record_len is not None
        data = from_ebcdic(found[1].read_bytes(), f.record_len, _data_layout(spec, f))
        if f.key is not None:  # loaded by key: in key order, as REPRO needs
            n, k = f.record_len, f.key
            rows = [data[i : i + n] for i in range(0, len(data), n)]
            data = b"".join(
                sorted(rows, key=lambda r: r[k.offset : k.offset + k.length])
            )
        files[f.dd] = data
        notes.append(f"{f.dd}: {found[0]}")
    if len(files) < len(oracle.inputs(spec)):
        return None, notes
    files = {f.dd: files[f.dd] for f in spec.files if f.dd in files}
    if spec.sysin:
        dd = step.dds.get(oracle.SYSIN)
        if dd is None or not dd.instream:
            notes.append(f"SYSIN: no in-stream data in {step.file}:{step.line}")
            return None, notes
        files[oracle.SYSIN] = "".join(f"{line}\n" for line in dd.instream).encode()
        notes.append(f"SYSIN: in-stream, {len(dd.instream)} line(s)")
    return files, notes


# --------------------------------------------------------------------------
# the budget
# --------------------------------------------------------------------------

BUDGET_CPU = 1.5  # the port's CPU time, at most this times the cobc build's
BUDGET_RSS_MIB = 64.0  # the port's peak memory on any run


@dataclass
class Cost:
    cpu: float  # seconds, user + system, summed over the runs
    rss_mib: float  # the largest peak


def costs(
    build: oracle.Build,
    binary: Path,
    spec: ProgramSpec,
    cases: list[Golden],
    work: Path,
) -> tuple[Cost, Cost]:
    """CPU time and peak memory of the cobc build's program (its files
    loaded beforehand, not counted) and of the port, over ``cases``."""

    from . import measure

    cobc_cpu = port_cpu = cobc_rss = port_rss = 0.0
    for i, case in enumerate(cases):
        d = work / f"{i:05d}"
        cobc_dir, port_dir = d / "cobc", d / "port"
        cobc_dir.mkdir(parents=True)
        port_dir.mkdir(parents=True)
        indexed = {f.dd for f in oracle.loaded(spec)}
        for dd, data in case.files.items():
            (cobc_dir / (f"{dd}.IMG" if dd in indexed else dd)).write_bytes(data)
            (port_dir / dd).write_bytes(data)
        if build.loader is not None:
            subprocess.run(
                [str(build.loader)], cwd=cobc_dir, check=True, capture_output=True
            )
        args = [case.parm] if spec.takes_parm else []
        env = port_environment(case.now, spec)
        stdin = oracle.stdin(spec, case.files)
        sample, _ = measure.timed([build.program, *args], cobc_dir, env, stdin=stdin)
        cobc_cpu += sample.user + sample.sys
        cobc_rss = max(cobc_rss, sample.rss_mib)
        sample, _ = measure.timed([binary, *args], port_dir, env, stdin=stdin)
        port_cpu += sample.user + sample.sys
        port_rss = max(port_rss, sample.rss_mib)
    return Cost(cobc_cpu, cobc_rss), Cost(port_cpu, port_rss)


# --------------------------------------------------------------------------
# the gate
# --------------------------------------------------------------------------

# Not the scaffold's seed: scenarios the port never saw. An estate keeps
# its own (``--seed``) where the translator could read this one.
HELD_OUT_SEED = 1007


@dataclass
class Check:
    name: str
    passed: bool | None  # None: not applicable (no estate data)
    detail: str
    decide: bool = False  # not a failure: a person has to decide something

    @property
    def mark(self) -> str:
        if self.decide:
            return "decide"
        return {True: "pass", False: "FAIL", None: "n/a"}[self.passed]


@dataclass
class Verdict:
    program: str
    crate: Path
    checks: list[Check]

    @property
    def ready(self) -> bool:
        return all(c.passed is not False for c in self.checks)

    def failed(self) -> list[str]:
        return [c.name for c in self.checks if c.passed is False]

    def undecided(self) -> list[str]:
        return [c.name for c in self.checks if c.decide]


def _cargo(crate: Path, target: Path, *args: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["cargo", *args],
        cwd=crate,
        env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        capture_output=True,
        text=True,
    )


def package_name(crate: Path) -> str:
    for line in (crate / "Cargo.toml").read_text(encoding="utf-8").splitlines():
        m = re.match(r'\s*name\s*=\s*"([^"]+)"', line)
        if m:
            return m.group(1)
    raise ValueError(f"{crate}/Cargo.toml has no package name")


def _first(found: dict[str, list[str]]) -> str:
    name, diffs = next(iter(found.items()))
    return f"{name}: {diffs[0]}"


def rule_checks(
    binary: Path,
    spec: ProgramSpec,
    build: oracle.Build,
    work: Path,
    rules: Bound | str,
    changed: bool,
) -> list[Check]:
    """H2: the port on the inputs at the boundaries of the regulation rule
    bound to the program, and whether what it does there breaks the rule.

    The held-out scenarios can enter every paragraph and still miss a rule's
    boundary, so these inputs count for a faithful port too. ``rules`` is
    why there are none, when there are none. A rule the original breaks is
    not the port's failure: a person decides, and a fix is an intended
    change (``changed``), after which no input may break the rule."""

    from . import rules as engine

    if isinstance(rules, str):
        return [Check("rule inputs", None, f"not checked: {rules}")]
    cases = engine.record(build, rules.scenarios(), work / "rule-cobc")
    found = differential(binary, spec, cases, work / "port-rules")
    same = Check(
        "rule inputs",
        not found,
        f"equal on {len(cases)} inputs of rule {rules.rule}"
        if not found
        else f"{len(found)} of {len(cases)} differ; {_first(found)}",
    )
    if found:
        return [same, Check("rule", None, "not judged: the port differs")]
    judged = rules.judge({c.name: c for c in cases})
    line = f"{judged.line()} ({rules.cite})"
    if changed:
        return [same, Check("rule", not judged.breaks, line)]
    return [
        same,
        Check("rule", None if judged.breaks else True, line, bool(judged.breaks)),
    ]


def bound_rule(root: Path, name: str) -> Bound | str:
    """The rule bound to the program, or why there is none to check."""

    from . import rules as engine
    from .scaffold import CARDDEMO

    if root != CARDDEMO:
        return "rules are bound to CardDemo's programs only"
    try:
        return engine.bound(name) or "no rule is bound to this program"
    except engine.EngineMissing as exc:
        return str(exc)


def gate(
    spec: ProgramSpec,
    root: Path,
    crate: Path,
    work: Path,
    sign: str = "ebcdic",
    budget: int = cover.BUDGET,
    seed: int = HELD_OUT_SEED,
    rules: Bound | str | None = None,
    change: Change | None = None,
) -> Verdict:
    """Every check on the port in ``crate``; stops after the build checks
    if it does not build.

    ``rules``: the rule bound to the program, or why there is none to check;
    None leaves the rule checks out. With an intended ``change`` the baseline
    is the original with the change's COBOL patch applied. The checks stay the
    same: the port must equal it."""

    if change is not None and not hasattr(rules, "scenarios"):
        raise ValueError(f"an intended change needs its rule: {rules}")
    if change is not None and (change.program, change.rule) != (spec.name, rules.rule):
        raise ValueError(
            f"{change.path} changes {change.program} for rule {change.rule}, "
            f"not {spec.name} for {rules.rule}"
        )
    if change is not None and spec.online:
        raise ValueError("an intended change to an online program: not supported")

    if spec.online:
        from . import estate, online

        return online.gate(estate.load(root), spec, crate, work, sign, seed=seed)
    work = work.resolve()
    target = work / "target"
    checks: list[Check] = []
    if change is not None:
        from . import changes, program

        by = change.approved_by()
        checks.append(
            Check(
                "approved",
                by is not None,
                f"{by}: {change.why}" if by else f"nobody approved: {change.why}",
            )
        )
        root = changes.baseline(change, root, work / "baseline")
        spec = program.load(root, spec.name)
    package = package_name(crate)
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
    binary = target / "release" / package
    tested = _cargo(crate, target, "test", "--quiet", "--release")
    tail = (tested.stdout + tested.stderr).strip().splitlines()
    checks.append(
        Check(
            "goldens",
            tested.returncode == 0,
            "cargo test passes" if tested.returncode == 0 else (tail or ["failed"])[-1],
        )
    )

    build = oracle.build(spec, root, work / "cobc", sign=sign)
    base = scenarios.scenarios(spec, sign, seed=seed)
    explored = cover.explore(
        spec, root, work / "explore", base, sign, budget, seed=seed
    )
    held_out, _ = oracle.record(build, base + explored.added, work / "held-out")
    found = differential(binary, spec, held_out, work / "port-held-out")
    checks.append(
        Check(
            "held out",
            not found,
            f"equal on {len(held_out)} new scenarios"
            if not found
            else f"{len(found)} of {len(held_out)} differ; {_first(found)}",
        )  # fmt: skip
    )

    files, notes = shadow_data(spec, root)
    shadow: list[Golden] = []
    if files is None:
        checks.append(Check("shadow", None, "; ".join(notes)))
    else:
        shadow_case = scenarios.Scenario("estate-data", files, spec.parm or "")
        shadow, _ = oracle.record(build, [shadow_case], work / "shadow")
        found = differential(binary, spec, shadow, work / "port-shadow")
        sizes = ", ".join(_size(spec, dd, data) for dd, data in files.items())
        checks.append(
            Check(
                "shadow",
                not found,
                f"equal on the estate's data ({sizes})" if not found else _first(found),
            )  # fmt: skip
        )

    if rules is not None:
        checks += rule_checks(binary, spec, build, work, rules, change is not None)

    r = explored.report
    checks.append(
        Check(
            "coverage",
            r.complete,
            r.line() + ("" if r.complete else f"; not entered: {r.unentered}"),
        )
    )

    cobc_cost, port_cost = costs(build, binary, spec, held_out + shadow, work / "timed")
    ratio = port_cost.cpu / cobc_cost.cpu if cobc_cost.cpu else 0.0
    within = ratio <= BUDGET_CPU and port_cost.rss_mib <= BUDGET_RSS_MIB
    checks.append(
        Check(
            "budget",
            within,
            f"CPU {port_cost.cpu:.3f} s against cobc's {cobc_cost.cpu:.3f} s "
            f"({ratio:.2f}x, budget {BUDGET_CPU}x); peak {port_cost.rss_mib:.1f} MiB "
            f"against {cobc_cost.rss_mib:.1f} (budget {BUDGET_RSS_MIB:.0f}); "
            f"{len(held_out) + len(shadow)} runs, GnuCOBOL 3.2 on x86",
        )
    )
    return Verdict(spec.name, crate, checks)


def _size(spec: ProgramSpec, dd: str, data: bytes) -> str:
    if dd == oracle.SYSIN:
        return f"{dd} {len(data.splitlines())} line(s)"
    return f"{dd} {len(data) // (spec_len(spec, dd) or 1)} records"


def spec_len(spec: ProgramSpec, dd: str) -> int | None:
    return next((f.record_len for f in spec.files if f.dd == dd), None)


# --------------------------------------------------------------------------
# the cutover report
# --------------------------------------------------------------------------


@dataclass
class Row:
    name: str
    state: str  # ready, failing, to translate, blocked, cut
    detail: str
    verdict: Verdict | None = None


def _gap_text(gap) -> str:
    return f"{gap.kind}: {gap.detail}" if gap.detail else gap.kind


def cutover(
    root: Path, ports: Path, work: Path, sign: str = "ebcdic", name: str = "estate"
) -> list[Row]:
    """Every program of the estate: cut, blocked (and why), to translate (a
    scaffold and goldens are ready; how far the goldens reach), or ported
    and through the gate (ready) or not (failing, and which checks).

    A port of ``PROGRAM`` is the crate ``ports/<program in lower case>``."""

    from . import assess, estate, program
    from .scaffold import crate_name

    a = assess.assess(root, name)
    scanned = estate.load(root)
    rows = []
    for r in sorted(a.programs, key=lambda r: r.name):
        if r.route == "cut":
            rows.append(Row(r.name, "cut", "nothing runs it"))
            continue
        if r.route == "blocked":
            blocking = [_gap_text(g) for g in r.gaps if g.blocking]
            rows.append(Row(r.name, "blocked", "; ".join(blocking[:2])))
            continue
        spec = program.of(scanned, r.name)
        if spec.blockers:
            rows.append(Row(r.name, "blocked", "; ".join(spec.blockers[:2])))
            continue
        crate = ports / crate_name(r.name)
        if (crate / "Cargo.toml").exists():
            v = gate(
                spec, root, crate, work / r.name, sign, rules=bound_rule(root, r.name)
            )
            if v.ready:
                detail = "every check passes" + (
                    "; the original breaks a regulation rule, to be decided"
                    if v.undecided()
                    else ""
                )
                rows.append(Row(r.name, "ready", detail, v))
            else:
                rows.append(Row(r.name, "failing", ", ".join(v.failed()), v))
            continue
        if spec.online:
            from . import online

            ctx = online.context(scanned, spec)
            reached = online.explore(scanned, ctx, work / r.name / "explore", sign)
            rows.append(
                Row(r.name, "to translate", f"goldens reach {reached.report.line()}")
            )
            continue
        base = scenarios.scenarios(spec, sign)
        explored = cover.explore(spec, root, work / r.name / "explore", base, sign)
        rows.append(
            Row(
                r.name,
                "to translate",
                f"goldens reach {explored.report.line()}",
            )
        )
    return rows


_ORDER = ["ready", "failing", "to translate", "blocked", "cut"]


def cutover_md(rows: list[Row], estate_name: str) -> str:
    counts = {s: sum(1 for r in rows if r.state == s) for s in _ORDER}
    out = [
        f"# Cutover: {estate_name}",
        "",
        "Generated by `python -m cobcrab.gate report`. Every program of the",
        "estate, and how far it is from running in Rust. A port is *ready*",
        "when every gate check passes (`cobcrab.gate`): it builds clean, its",
        "goldens pass, it equals the GnuCOBOL build of the original on held-out",
        "scenarios and on the estate's own data, those scenarios enter every",
        "reachable paragraph, and it stays within the CPU and memory budget.",
        "Where a regulation rule is bound to the program, the port also equals",
        "the build on the inputs at the rule's boundaries. *decide* marks a rule",
        "the original breaks, and so the port: a person decides whether to fix",
        "it (`cobcrab.changes`). No finding does not mean compliant: only the",
        "rule named was checked.",
        "Speed and memory are measured against GnuCOBOL 3.2 on x86, not",
        "IBM Enterprise COBOL on z/OS.",
        "",
        "| State | Programs |",
        "| --- | ---: |",
        *[f"| {s} | {counts[s]} |" for s in _ORDER],
        "",
        "| Program | State | Detail |",
        "| --- | --- | --- |",
    ]
    for r in sorted(rows, key=lambda r: (_ORDER.index(r.state), r.name)):
        out.append(f"| {r.name} | {r.state} | {r.detail.replace('|', '/')} |")
    for r in rows:
        if r.verdict is None:
            continue
        out += ["", f"## {r.name}", "", "| Check | Passed | Detail |"]
        out.append("| --- | --- | --- |")
        for c in r.verdict.checks:
            passed = {"pass": "yes", "FAIL": "**no**"}.get(c.mark, c.mark)
            out.append(f"| {c.name} | {passed} | {c.detail.replace('|', '/')} |")
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    import argparse
    import tempfile

    from .scaffold import CARDDEMO, ROOT, _estate_root

    parser = argparse.ArgumentParser(prog="cobcrab.gate")
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("check", help="gate one port")
    p.add_argument("estate", help="carddemo, or an estate's root directory")
    p.add_argument("program")
    p.add_argument("--crate", type=Path, required=True)
    p.add_argument("--seed", type=int, default=HELD_OUT_SEED, help="held-out seed")
    p.add_argument("--change", type=Path, help="an intended change (cobcrab.changes)")
    p = sub.add_parser("report", help="the cutover report for every program")
    p.add_argument("estate")
    p.add_argument("--ports", type=Path, help="where the port crates are")
    p.add_argument("--out", type=Path)
    for p in sub.choices.values():
        p.add_argument("--sign", default="ebcdic", choices=sorted(oracle.SIGN_FLAGS))
        p.add_argument("--work", type=Path)
    args = parser.parse_args(argv)
    root = _estate_root(args.estate)
    carddemo = root == CARDDEMO
    with tempfile.TemporaryDirectory() as tmp:
        work = args.work or Path(tmp)
        if args.command == "check":
            from . import changes, program

            spec = program.load(root, args.program)
            v = gate(
                spec,
                root,
                args.crate,
                work,
                args.sign,
                seed=args.seed,
                rules=bound_rule(root, args.program),
                change=changes.load(args.change) if args.change else None,
            )
            for c in v.checks:
                print(f"{c.mark:6}  {c.name}: {c.detail}")
            print("ready" if v.ready else f"not ready: {', '.join(v.failed())}")
            if v.ready and v.undecided():
                print(f"to be decided: {', '.join(v.undecided())}")
            return 0 if v.ready else 1
        ports = args.ports or (ROOT / "rust" if carddemo else root)
        out = args.out or (ROOT / "docs" / "gate" / "carddemo.md" if carddemo else None)
        name = "AWS CardDemo" if carddemo else root.name
        text = cutover_md(cutover(root, ports, work, args.sign, name), name)
        if out:
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text(text, encoding="utf-8", newline="\n")
            print(f"wrote {out}")
        else:
            sys.stdout.write(text)
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
