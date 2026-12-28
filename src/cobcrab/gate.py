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
import runpy
import subprocess
from collections.abc import Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, replace
from pathlib import Path
from typing import TYPE_CHECKING

from . import cover, oracle, scenarios
from .copybook import Layout
from .oracle import Golden, Outcome
from .program import ProgramSpec
from .scenarios import _data_layout

if TYPE_CHECKING:
    from . import assess, estate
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
    steps = [
        s for job in e.jobs for s in job.steps if spec.name in assess.programs_run(s)
    ]
    if not steps:
        return None, [f"no JCL step runs {spec.name}"]
    step = steps[0]
    files, notes = {}, []
    inputs = oracle.inputs(spec)
    if inputs and all(f.organization == "table" for f in inputs):
        # The estate makes its tables empty, and this program fills them.
        return {f.dd: b"" for f in inputs}, ["empty tables"]
    if spec.ims:
        files, found = _own_database(spec, e)
        notes += found
    for f in (f for f in inputs if f.organization != "segment"):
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


def _own_database(spec: ProgramSpec, e) -> tuple[dict[str, bytes], list[str]]:
    """The estate's own IMS database, from the unload it is loaded from; an
    empty one for a program that loads it."""

    from . import ims

    assert spec.ims is not None
    segments = [f for f in spec.files if f.organization == "segment"]
    if not any(call in {"GN", "GHN"} for call, _ in spec.ims.calls):
        return {f.dd: b"" for f in segments}, ["an empty database"]
    dbd = Path(spec.ims.where).stem
    for path in e.data_files:
        if dbd not in path.name.upper():
            continue
        rows = ims.unloaded(path.read_bytes(), spec.ims.segments)
        if rows is None:
            continue
        files = {
            f.dd: from_ebcdic(rows[f.dd], f.record_len or 0, f.layout) for f in segments
        }
        return files, [f"{f.dd}: {path.name}" for f in segments]
    return {}, [f"no unload of {dbd}"]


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
        oracle.write_tables(spec, cobc_dir)
        args = [case.parm] if spec.takes_parm else []
        env = port_environment(case.now, spec)
        stdin = oracle.stdin(spec, case.files)
        samples = []
        for program, where in ((build.program, cobc_dir), (binary, port_dir)):
            sample, code = measure.timed([program, *args], where, env, stdin=stdin)
            if code != case.exit_code:  # it timed some other run
                raise RuntimeError(f"{case.name}: exit code {code} when timed")
            samples.append(sample)
        cobc, port = samples
        cobc_cpu += cobc.user + cobc.sys
        cobc_rss = max(cobc_rss, cobc.rss_mib)
        port_cpu += port.user + port.sys
        port_rss = max(port_rss, port.rss_mib)
    return Cost(cobc_cpu, cobc_rss), Cost(port_cpu, port_rss)


# --------------------------------------------------------------------------
# the gate
# --------------------------------------------------------------------------

# Not the scaffold's seed: scenarios the port never saw. An estate keeps
# its own (``--seed``) where the translator could read this one.
HELD_OUT_SEED = 1007
SHADOW_TIMEOUT = 300  # seconds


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


def shadow_check(
    binary: Path, spec: ProgramSpec, build: oracle.Build, root: Path, work: Path
) -> tuple[list[Golden], Check]:
    """The port against the original on the estate's own data and PARM."""

    files, notes = shadow_data(spec, root)
    if files is None:
        return [], Check("shadow", None, "; ".join(notes))
    case = scenarios.Scenario("estate-data", files, spec.parm or "")
    shadow, unfinished = oracle.record(build, [case], work / "shadow", SHADOW_TIMEOUT)
    if unfinished:  # nothing to compare is not equal
        why = f"the original did not finish in {SHADOW_TIMEOUT} s"
        return [], Check("shadow", False, why)
    found = differential(binary, spec, shadow, work / "port-shadow")
    sizes = ", ".join(_size(spec, dd, data) for dd, data in files.items())
    if spec.parm:
        sizes += f", PARM {spec.parm!r}"
    if found:
        return shadow, Check("shadow", False, _first(found))
    return shadow, Check("shadow", True, f"equal on the estate's data ({sizes})")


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


def approval(change: Change) -> Check:
    by = change.approved_by()
    return Check(
        "approved",
        by is not None,
        f"{by}: {change.why}" if by else f"nobody approved: {change.why}",
    )


def fix_checks(
    change: Change,
    was: list[Golden],
    now: list[Golden],
    cut: Sequence[str] = (),
    every: bool = True,
) -> list[Check]:
    """Whether the patch of a batch program's defect does what it is for, on the
    same scenarios run by the original (``was``) and the patched COBOL: the
    change's own check finds the defect in the original and in none of the
    patched runs, and nothing besides differs. ``cut``: the scenarios the original
    did not finish. If the patch says that this is what it is for (``ends``), one
    the patched COBOL finishes shows the defect; there is nothing to compare it
    with. Without ``every``, no such run need be among these.

    The check's ``apart(run)`` says which runs cannot be compared where the original
    shows no defect: a call that is made to fail is another one in the patched
    program. Those must only be without the defect."""

    path = change.path.parent / change.content["check"]["file"]
    judge = runpy.run_path(str(path))
    runs = {g.name: g for g in now}
    pairs = [(g, runs[g.name]) for g in was if g.name in runs]
    ends = change.content.get("ends")
    freed = [n for n in cut if n in runs] if ends else []
    left_out = len(was) + len(now) - 2 * len(pairs) - len(freed)
    had = {a.name: said for a, _ in pairs if (said := judge["defect"](a))}
    have = {b.name: said for _, b in pairs if (said := judge["defect"](b))}
    apart = judge.get("apart", lambda run: False)
    alone = [a.name for a, _ in pairs if a.name not in had and apart(a)]
    more: dict[str, list[str]] = {}
    for a, b in pairs:
        if a.name in had:
            besides = judge["besides"](a, b)
        elif a.name in alone:
            continue
        else:
            same = (a.stdout, a.exit_code, a.outputs) == (
                b.stdout,
                b.exit_code,
                b.outputs,
            )
            besides = [] if same else ["it differs, though the original has no defect"]
        if besides:
            more[a.name] = besides
    unfinished = f"; {left_out} finished in only one of them" if left_out else ""
    unseen = f"the original ends every run of {len(pairs)}, so nothing shows: {ends}"
    if freed:
        unfinished = (
            f"; {len(freed)} more never ended, and end in the patched COBOL{unfinished}"
        )
    return [
        Check(
            "fixed",
            bool(had) and not have and bool(freed or not ends or not every),
            f"{len(have)} of {len(pairs)} runs still have the defect; {_first(have)}"
            if have
            else unseen
            if ends and every and not freed
            else f"the original has the defect in {len(had)} of {len(pairs)} runs, "
            f"the patched COBOL in none{unfinished}",
        ),
        Check(
            "nothing else",
            not more,
            f"{len(more)} of {len(pairs)} runs differ in more; {_first(more)}"
            if more
            else "the patched COBOL differs from the original in nothing besides "
            f"the defect, over {len(pairs) - len(alone)} runs"
            + (f"; {len(alone)} more fail at a call of their own" if alone else ""),
        ),
    ]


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

    if change is not None and change.rule is None:
        if change.program != spec.name:
            raise ValueError(f"{change.path} changes {change.program}, not {spec.name}")
        if not spec.online and "check" not in change.content:
            raise ValueError(f"{change.path}: a batch program's defect needs a check")
    elif change is not None:
        if not hasattr(rules, "scenarios"):
            raise ValueError(f"an intended change needs its rule: {rules}")
        if (change.program, change.rule) != (spec.name, rules.rule):
            raise ValueError(
                f"{change.path} changes {change.program} for rule {change.rule}, "
                f"not {spec.name} for {rules.rule}"
            )
        if spec.online:
            raise ValueError("a change for a rule to an online program: not supported")

    if spec.online:
        from . import estate, online

        return online.gate(
            estate.load(root), spec, crate, work, sign, seed=seed, change=change
        )
    work = work.resolve()
    target = work / "target"
    checks: list[Check] = []
    if change is not None:
        from . import changes, guide, program, scaffold

        checks.append(approval(change))
        original, faulty = root, spec
        root = changes.baseline(change, root, work / "baseline")
        spec = program.load(root, spec.name)
        if change.rule is None:
            # Its goldens are the original's: a copy gets the patched COBOL's.
            crate = guide.stage(crate, work / "crate")
            scaffold.record_goldens(spec, root, crate, work / "goldens", sign)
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
    held_out, left_out = oracle.record(build, base + explored.added, work / "held-out")
    unfinished = f" ({len(left_out)} the original did not finish)" if left_out else ""
    found = differential(binary, spec, held_out, work / "port-held-out")
    checks.append(
        Check(
            "held out",
            bool(held_out) and not found,
            f"equal on {len(held_out)} new scenarios{unfinished}"
            if not found
            else f"{len(found)} of {len(held_out)} differ; {_first(found)}",
        )  # fmt: skip
    )

    shadow, checked = shadow_check(binary, spec, build, root, work)
    checks.append(checked)

    if change is not None and change.rule is None:
        first = oracle.build(faulty, original, work / "cobc-was", sign=sign)
        kept = oracle.read_goldens(crate / "tests" / "goldens.jsonl")
        cases = [replace(g, name=f"golden-{g.name}") for g in kept] + held_out
        was, cut = oracle.record(first, cases, work / "was")
        now, _ = oracle.record(build, cases, work / "now")
        checks += fix_checks(change, was, now, cut)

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
# which programs can have a port
# --------------------------------------------------------------------------


def _gap_text(gap) -> str:
    return f"{gap.kind}: {gap.detail}" if gap.detail else gap.kind


def route(r: assess.ProgramResult, scanned: estate.Estate) -> tuple[str, str]:
    """``cut``, ``blocked`` or ``port`` for a program of the assessment, and
    why."""

    from . import program

    if r.route == "cut":
        return "cut", "nothing runs it"
    if r.route == "blocked":
        blocking = [_gap_text(g) for g in r.gaps if g.blocking]
        return "blocked", "; ".join(blocking[:2])
    blockers = program.of(scanned, r.name).blockers
    return ("blocked", "; ".join(blockers[:2])) if blockers else ("port", "")


def main(argv: list[str] | None = None) -> int:
    import argparse
    import tempfile

    from . import changes, program
    from .scaffold import _estate_root

    parser = argparse.ArgumentParser(prog="cobcrab.gate")
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("check", help="gate one port")
    p.add_argument("estate", help="carddemo, cbsa or an estate's root directory")
    p.add_argument("program")
    p.add_argument("--crate", type=Path, required=True)
    p.add_argument("--seed", type=int, default=HELD_OUT_SEED, help="held-out seed")
    p.add_argument("--change", type=Path, help="an intended change (cobcrab.changes)")
    p.add_argument("--sign", default="ebcdic", choices=sorted(oracle.SIGN_FLAGS))
    p.add_argument("--work", type=Path)
    args = parser.parse_args(argv)
    root = _estate_root(args.estate)
    with tempfile.TemporaryDirectory() as tmp:
        v = gate(
            program.load(root, args.program),
            root,
            args.crate,
            args.work or Path(tmp),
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


if __name__ == "__main__":
    raise SystemExit(main())
