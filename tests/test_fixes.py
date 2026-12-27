"""X15, X16: every recorded fix of a defect that breaks no rule, on the real
programs: the patched COBOL has the defect no more and changes nothing else, and
only the fixed port equals it."""

import json
import shutil
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest

from cobcrab import (
    changes,
    cics,
    estate,
    gate,
    guide,
    online,
    oracle,
    program,
    scaffold,
    tester,
)

FIXES = sorted(
    (path.parent.name, path.stem)
    for path in changes.CHANGES.glob("*/*.json")
    if path.name.count(".") == 1 and json.loads(path.read_text("utf-8"))["rule"] is None
)


def _ports(name: str, estate_: str, work: Path) -> list[tuple[bool, Path]]:
    """The faithful port and the fixed one, built."""

    out = []
    crate = guide.stage(scaffold.ROOT / "rust" / scaffold.crate_name(name), work / "c")
    for fixed in (False, True):
        if fixed:
            changes.apply_port(changes.CHANGES / estate_ / f"{name}.port.diff", crate)
        built = gate._cargo(crate, work / "target", "build", "--quiet", "--release")
        assert built.returncode == 0, built.stderr
        binary = work / "target" / "release" / gate.package_name(crate)
        out.append((fixed, shutil.copy2(binary, work / f"port-{fixed}")))
    return out


def _online(change, root, spec, work):
    """On the second reader's sessions, which nobody made for the fix."""

    kept = tester.path(estate_ := change.path.parent.name, change.program)
    asked = tester.load(kept)
    patched = estate.load(changes.baseline(change, root, work / "base"))
    builds, runs = [], []
    for n, scanned in enumerate((estate.load(root), patched)):
        b = cics.build(scanned, [change.program], work / f"b{n}", "ebcdic")
        builds.append(b)
        runs.append(tester.judged(b, asked, work / f"r{n}"))
    ctx = online.context(patched, program.of(patched, change.program))
    # What only the exploration shows is the whole gate's to find.
    content = dict(change.content)
    if "never" in content:
        content["never"] = [
            x
            for x in content["never"]
            if any(online.broken(g, x) is not None for g in runs[0])
        ]
    checks = online.fix_checks(ctx, content, *runs)
    same = {
        fixed: tester.check(kept, builds[1], binary, work / f"p{fixed}")
        for fixed, binary in _ports(change.program, estate_, work)
    }
    return checks, same


def _batch(change, root, spec, work):
    """On the scenarios of the port's goldens."""

    crate = scaffold.ROOT / "rust" / scaffold.crate_name(change.program)
    cases = oracle.read_goldens(crate / "tests" / "goldens.jsonl")
    base = changes.baseline(change, root, work / "base")
    runs = []
    for n, where in enumerate((root, base)):
        b = oracle.build(program.load(where, change.program), where, work / f"b{n}")
        runs.append(oracle.record(b, cases, work / f"r{n}")[0])
    checks = gate.fix_checks(change, *runs)
    same = {}
    for fixed, binary in _ports(change.program, change.path.parent.name, work):
        found = gate.differential(binary, spec, runs[1], work / f"p{fixed}")
        same[fixed] = (not found, str(found)[:300])
    return checks, same


@pytest.fixture(scope="module")
def judged(tmp_path_factory):
    if not all(shutil.which(x) for x in ("cobc", "cargo", "git")):
        pytest.skip("needs cobc, cargo and git")
    missing = [n for n, _ in FIXES if not scaffold.ESTATES[n].root.is_dir()]
    if missing:
        pytest.skip(f"corpus missing: {missing[0]} (scripts/fetch_corpora.sh)")
    work = tmp_path_factory.mktemp("fixes")

    def one(fix):
        estate_, name = fix
        change = changes.load(changes.CHANGES / estate_ / f"{name}.json")
        root = scaffold.ESTATES[estate_].root
        spec = program.load(root, name)
        how = _online if spec.online else _batch
        try:
            return how(change, root, spec, work / name)
        except Exception as exc:  # one fix's trouble is that fix's failure
            return exc

    with ThreadPoolExecutor(4) as pool:
        return dict(zip(FIXES, pool.map(one, FIXES), strict=True))


@pytest.mark.parametrize("fix", FIXES, ids="/".join)
def test_a_recorded_fix_does_what_it_says(judged, fix):
    done = judged[fix]
    if isinstance(done, Exception):
        raise done
    checks, same = done
    assert [c.mark for c in checks] == ["pass", "pass"], checks
    assert same[True][0], same[True][1]
    assert not same[False][0], "the faithful port equals the patched COBOL"
