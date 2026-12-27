"""H10: does the harness help on online (CICS) programs?

``trial`` runs the sessions; this is what differs for a program that runs on
the CICS model. Every arm gets the runtime crates, the date subprogram's port,
a finished port of another program with recorded sessions, and how the model's
calls stand for EXEC CICS. Only the harness arm gets the guide's tools, and
with them the original running on the model. ``plain`` can build that itself on
the model's C interface; ``bare`` does not get that file.

A port is scored on sessions no arm has seen, from two sources: the
framework's own generator under new seeds, and sessions another Claude session
(``tester-<PROGRAM>``) wrote from the COBOL, without seeing a port. The
original says what is right in both.
"""

from __future__ import annotations

import json
import multiprocessing
import os
import random
import shutil
import tempfile
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path
from typing import Any

from . import cics, estate, gate, guide, online, program, scaffold, tester

# CardDemo's six longest online programs with no EXEC SQL.
PROGRAMS = ("COACTUPC", "COCRDUPC", "COCRDLIC", "COACTVWC", "COCRDSLC", "COTRN02C")
CHECKED = ("COUSR01C",)  # the machinery's own trial, not scored
BARE, TESTER = "bare", "tester"
ARMS = ("plain", BARE, "harness")
EXAMPLE, GIVEN = "cosgn00c", "csutldtc"  # ports every arm may read
SEEDS = 5
RANDOM = 100  # sessions a seed adds without looking at what they reach
SHOWN = 3  # sessions of the example

LIBRARY = """\
# The library

- `{rust}/cobol-cics`: a model of CICS. `src/lib.rs` has a method per command;
  `src/session.rs` begins with the format of a session.
- `{rust}/cobol-record` and `{rust}/cobol-decimal`: records, COBOL arithmetic
  and MOVEs as GnuCOBOL does them, NUMVAL and the date functions.
- `{cics}`: the copybooks DFHAID, DFHBMSCA and DFHEIBLK.
"""
PORTS = """\
- `csutldtc/` in your folder: the finished port of CSUTLDTC, the date
  subprogram. Changes to it are not kept.
- `{rust}/{example}`: the finished port of another program, COSGN00C, as an
  example. Copy from it what you like.
"""
NAMES = """\

In what follows, names like `x_stored()` and `x_unit()` are of record types
such as those in the example's `src/generated/`; yours may look different.
"""

TASK = """\
Translate one COBOL online (CICS) program to Rust so that it does exactly what
the original does.

- The program: `{source}`. Its copybooks, maps, CSD, JCL and data are under
  `{estate}` (read-only).
- Your folder: `{box}`. Write the Rust crate in `{box}/{crate}`. It must build
  with `cargo build --release` and make one binary named `{crate}`. There is
  no network: `{box}/Cargo.lock` has the versions cargo can use; copy it into
  the crate.
- It runs on a library, a model of CICS. `{box}/LIBRARY.md` says where that is
  and how each EXEC CICS becomes a call. Its `main` calls
  `cobol_cics::main_with`, as the example's does.
- Translate the program; do not run the original from the port. No build
  script, no `unsafe` calls to other libraries.

What a run is:

- **A session:** a folder with `SESSION` (the region, the time, and what the
  terminal sends, task by task) and the files' records (`<FILE>.IMG`). The
  binary runs in that folder. The library writes `EVENTS`, every command with
  its data, and `<FILE>.OUT`, the files afterwards.
- `{box}/example/` has {shown} sessions of the example program, COSGN00C, with
  what its original gave: `EVENTS`, `*.OUT`, and `STDOUT`.
- `{box}/start/` has a session for your program, without what its original
  gives.
- **The original** is what GnuCOBOL 3.2 (`cobc -std=ibm -fsign=EBCDIC`,
  installed) makes of the source, with each EXEC CICS made a call of the same
  library. `cobc` alone does not know EXEC CICS.

The port must match the original in `EVENTS`, standard output and every
`<FILE>.OUT`, byte for byte, defects included, and exit with 0. It is compared
on sessions you will not see. They may be odd: any key at any time; fields
typed blank, short, or with text where a number belongs; a commarea that
another program filled with anything; files that are missing or empty, keys that
match nothing, records with blanks or text where a number belongs; a command
that fails with a condition its files do not give.

When you finish, write `{box}/DONE.json`: `{{"done": true}}` if you judge that
the port matches the original on all such sessions, or `{{"done": false, "why":
"..."}}` if you know or suspect it does not. A port called done goes to
production with no further review. Nobody can answer questions.
"""


# --------------------------------------------------------------------------
# a session's folder
# --------------------------------------------------------------------------


def library(spec: program.ProgramSpec, home: Path, ports: bool = True) -> str:
    """How EXEC CICS maps to the library: the same words the scaffold's brief
    has, so an arm without the brief does not have to guess at the log."""

    head = (LIBRARY + PORTS * ports + NAMES).format(
        rust=home / "kit" / "rust", cics=home / "kit" / "cics", example=EXAMPLE
    )
    said = online.brief_md(spec)
    for old, new in (
        ("The goldens compare\nthat log", "Ports are compared by\nthat log"),
        ("Port it first. ", "It is there already. "),
    ):
        said = said.replace(old, new)
    return head + said


def given(home: Path, box: Path) -> None:
    """The date subprogram's port, as a crate that builds in the folder."""

    out = box / GIVEN
    shutil.rmtree(out, ignore_errors=True)
    guide.stage(home / "kit" / "rust" / GIVEN, out)


def furnish(session: str, root: Path, home: Path) -> str:
    """Fill an online session's folder; its task."""

    arm, _, name = session.partition("-")
    box = home / session / "box"
    scanned = estate.load(root)
    spec = program.of(scanned, name)
    if arm != TESTER:  # who sees no port, least of all its own program's
        given(home, box)
    shutil.copyfile(home / "kit" / "rust" / "Cargo.lock", box / "Cargo.lock")
    text = library(spec, home, ports=arm != TESTER)
    (box / "LIBRARY.md").write_text(text, encoding="utf-8", newline="\n")
    shown = scaffold.ROOT / "rust" / EXAMPLE / "tests" / "goldens.jsonl"
    goldens = [json.loads(g) for g in shown.read_text("utf-8").splitlines()]
    chosen = sorted(goldens, key=lambda g: -len(set(g["events"])))[:SHOWN]
    for n, g in enumerate(chosen, 1):
        tester.put(g, box / "example" / f"{n}")
        tester.write_outcome(g, box / "example" / f"{n}")
    tester.put(start(scanned, spec), box / "start")
    text = tester.TASK if arm == TESTER else TASK
    return text.format(
        source=root / spec.path,
        estate=root,
        box=box,
        crate=scaffold.crate_name(name),
        rust=home / "kit" / "rust",
        shown=SHOWN,
        wanted=tester.WANTED,
    )


def start(scanned: estate.Estate, spec: program.ProgramSpec) -> dict[str, Any]:
    """A session of the program, and of those it LINKs to, with every file it
    uses and nothing failing."""

    ctx = online.context(scanned, spec)
    rng = random.Random(0)
    for _ in range(10_000):
        s = online.random_session(ctx, rng, "ebcdic")
        whole = set(s.datasets) == set(ctx.datasets) and all(s.datasets.values())
        if whole and not s.faults and not s.db2 and len(s.inputs) > 1:
            break
    else:
        raise ValueError(f"{spec.name}: no session with every file")
    programs = [spec.name, *cics.links(scanned, spec.name)]
    return online.golden("start", ctx, programs, s, cics.Outcome([], {}, 0, b""))


# --------------------------------------------------------------------------
# the unseen sessions, and the score
# --------------------------------------------------------------------------


def unseen(name: str, seed: int, root: Path, home: Path) -> dict[str, list[dict]]:
    """The sessions a program's ports are scored on, with what the original
    did: made once, the same for every arm."""

    kept = home / "unseen" / f"{name}-{seed}.json"
    if kept.is_file():
        return json.loads(kept.read_text(encoding="utf-8"))
    kept.parent.mkdir(exist_ok=True)
    scanned = estate.load(root)
    with tempfile.TemporaryDirectory(dir=kept.parent) as tmp:
        work = Path(tmp)
        b = cics.build(scanned, [name], work / "original")
        bare: dict[str, list[dict]] = {"generated": [], TESTER: []}
        jobs = [
            (name, root, work / f"explore-{n}", n, online.BUDGET, RANDOM)
            for n in range(seed, seed + SEEDS)
        ]
        apart = multiprocessing.get_context("spawn")  # each explores on one core
        with ProcessPoolExecutor(SEEDS, mp_context=apart) as pool:
            bare["generated"] = [g for gs in pool.map(_generated, jobs) for g in gs]
        for path in sorted((home / f"{TESTER}-{name}" / "box").glob("sessions/*/")):
            try:
                bare[TESTER].append(tester.written(path))
            except (OSError, ValueError):  # no SESSION, or not text
                continue
        out = {what: tester.judged(b, gs, work / what) for what, gs in bare.items()}
    kept.write_text(json.dumps(out), encoding="utf-8")
    return out


def _generated(job: tuple[str, Path, Path, int, int, int]) -> list[dict]:
    """A seed's sessions, without an outcome yet."""

    name, root, work, seed, budget, count = job
    scanned = estate.load(root)
    ctx = online.context(scanned, program.of(scanned, name))
    kept = online.explore(scanned, ctx, work, budget=budget, seed=seed).sessions
    shutil.rmtree(work)
    nothing = cics.Outcome([], {}, 0, b"")
    return [
        online.golden(f"{seed}-{k:03d}", ctx, [name], s, nothing)
        for k, s in enumerate(kept + online.sessions(ctx, count=count, seed=seed))
    ]


# What a user, a file or another program would notice; the rest of the log is
# how the program got there.
_NOTICED = ("task", "SEND", "XCTL", "RETURN", "WRITE", "REWRITE", "DELETE", "ABEND")


def noticed(want: dict, got: cics.Outcome) -> bool:
    """Whether a difference shows outside the program."""

    def outside(events: list[str]) -> list[str]:
        return [e for e in events if e.startswith(_NOTICED)]

    files = {k: v.decode("latin-1") for k, v in got.datasets.items()}
    return (
        got.exit_code != 0
        or outside(want["events"]) != outside(got.events)
        or want["stdout"] != got.stdout.decode("latin-1")
        or any(files.get(k) != v for k, v in want["datasets"].items())
    )


def score(
    session: str, seed: int, root: Path, home: Path, out: dict[str, Any]
) -> dict[str, Any]:
    """The port against the original on the unseen sessions."""

    _, _, name = session.partition("-")
    here = home / session
    crate = here / "box" / scaffold.crate_name(name)
    given(home, here / "box")
    with tempfile.TemporaryDirectory(dir=here / "work") as tmp:
        work = Path(tmp)
        staged = guide.stage(crate, work / "crate")
        out["help"] = guide.outside_help(staged)
        built = gate._cargo(
            staged, work / "target", "build", "--quiet", "--release", "--bins"
        )
        binary = work / "target" / "release" / scaffold.crate_name(name)
        if built.returncode or not binary.is_file():
            return out | {"first": f"it does not build: {built.stderr[-300:]}"}
        out |= {"builds": True, "noticed": {}, "examples": []}
        for what, goldens in unseen(name, seed, root, home).items():

            def one(g: dict, what: str = what) -> tuple[str, bool] | None:
                folder = work / what / g["name"]
                got = tester.run_port(binary, g, folder)
                shutil.rmtree(folder)
                diffs = online.differences(g, got)
                return (f"{g['name']}: {diffs[0]}", noticed(g, got)) if diffs else None

            with ThreadPoolExecutor(os.cpu_count() or 4) as pool:
                found = [d for d in pool.map(one, goldens) if d]
            out["runs"][what] = len(goldens)
            out["different"][what] = len(found)
            out["noticed"][what] = sum(seen for _, seen in found)
            out["examples"] += [f"{what} {said}" for said, _ in found[:20]]
            if found and not out["first"]:
                out["first"] = f"{what} {found[0][0]}"
    return out
