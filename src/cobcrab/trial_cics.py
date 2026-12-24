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
import subprocess
import tempfile
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path
from typing import Any

from . import cics, estate, gate, guide, online, oracle, program, scaffold

# CardDemo's six longest online programs with no EXEC SQL.
PROGRAMS = ("COACTUPC", "COCRDUPC", "COCRDLIC", "COACTVWC", "COCRDSLC", "COTRN02C")
CHECKED = ("COUSR01C",)  # the machinery's own trial, not scored
BARE, TESTER = "bare", "tester"
ARMS = ("plain", BARE, "harness")
EXAMPLE, GIVEN = "cosgn00c", "csutldtc"  # ports every arm may read
SEEDS = 5
RANDOM = 100  # sessions a seed adds without looking at what they reach
SHOWN = 3  # sessions of the example
WANTED = 60  # sessions a tester is asked for
TIMEOUT = 60

LIBRARY = """\
# The library

- `{rust}/cobol-cics`: a model of CICS. `src/lib.rs` has a method per command;
  `src/session.rs` begins with the format of a session.
- `{rust}/cobol-record` and `{rust}/cobol-decimal`: records, COBOL arithmetic
  and MOVEs as GnuCOBOL does them, NUMVAL and the date functions.
- `csutldtc/` in your folder: the finished port of CSUTLDTC, the date
  subprogram. Changes to it are not kept.
- `{rust}/{example}`: the finished port of another program, COSGN00C, as an
  example. Copy from it what you like.
- `{cics}`: the copybooks DFHAID, DFHBMSCA and DFHEIBLK.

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

TEST_TASK = """\
Write test sessions for one COBOL online (CICS) program. Others are translating
it to Rust. Their ports must do exactly what the original does, and your sessions
will find the ones that do not. You will not see a port.

- The program: `{source}`. Its copybooks, maps, CSD, JCL and data are under
  `{estate}` (read-only).
- Your folder: `{box}`. `LIBRARY.md` there says where the library is, a model of
  CICS that the original and the ports run on.
- **A session** is a folder with `SESSION` (the region, the time, and what the
  terminal sends, task by task) and the files' records (`<FILE>.IMG`). The
  format is at the top of `{rust}/cobol-cics/src/session.rs`. `{box}/start/` is
  one for this program: keep its lines about the region (transactions, maps,
  programs, paths) and change the rest: the time, the files, the inputs, faults.
- The tool `original` runs the original on one of your sessions and shows what it
  logged. The original decides what is right, so you need no expected results.

Write at least {wanted} sessions, each in `{box}/sessions/<name>/`. Read the
program closely and aim at what a careful translator would still get wrong:

- every path to its end, with real work done: records found, changes saved,
  lists paged both ways, and what the program does after its own errors;
- the limits of each check, and values that only just pass or fail;
- data a screen or another program can really leave: blanks, low-values, text
  or signs where a number belongs, fields too short, lower case, odd dates;
- a commarea from another program, and keys pressed out of order;
- files missing or empty, keys at the ends of a file, and commands that fail.

Make them differ from one another; a script that writes them is fine. Each must
run: `original` shows an exit code of 0. When you finish, write
`{box}/DONE.json`: `{{"done": true}}`. Nobody can answer questions.
"""

ORIGINAL = {
    "name": "original",
    "description": (
        "Run the original program on one of your sessions. Shows the exit code, "
        "the log of its commands and what it DISPLAYed."
    ),
    "inputSchema": {
        "type": "object",
        "properties": {
            "session": {
                "type": "string",
                "description": "the session's folder, such as sessions/pages-back",
            }
        },
        "required": ["session"],
    },
}


# --------------------------------------------------------------------------
# a session's folder
# --------------------------------------------------------------------------


def library(spec: program.ProgramSpec, home: Path) -> str:
    """How EXEC CICS maps to the library: the same words the scaffold's brief
    has, so an arm without the brief does not have to guess at the log."""

    head = LIBRARY.format(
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
    given(home, box)
    shutil.copyfile(home / "kit" / "rust" / "Cargo.lock", box / "Cargo.lock")
    (box / "LIBRARY.md").write_text(library(spec, home), encoding="utf-8", newline="\n")
    shown = scaffold.ROOT / "rust" / EXAMPLE / "tests" / "goldens.jsonl"
    goldens = [json.loads(g) for g in shown.read_text("utf-8").splitlines()]
    chosen = sorted(goldens, key=lambda g: -len(set(g["events"])))[:SHOWN]
    for n, g in enumerate(chosen, 1):
        put(g, box / "example" / f"{n}")
        write_outcome(g, box / "example" / f"{n}")
    put(start(scanned, spec), box / "start")
    text = TEST_TASK if arm == TESTER else TASK
    return text.format(
        source=root / spec.path,
        estate=root,
        box=box,
        crate=scaffold.crate_name(name),
        rust=home / "kit" / "rust",
        shown=SHOWN,
        wanted=WANTED,
    )


def start(scanned: estate.Estate, spec: program.ProgramSpec) -> dict[str, Any]:
    """A session of the program with every file it uses and nothing failing."""

    ctx = online.context(scanned, spec)
    rng = random.Random(0)
    for _ in range(10_000):
        s = online.random_session(ctx, rng, "ebcdic")
        whole = set(s.datasets) == set(ctx.datasets) and all(s.datasets.values())
        if whole and not s.faults and len(s.inputs) > 1:
            break
    else:
        raise ValueError(f"{spec.name}: no session with every file")
    return online.golden("start", ctx, [spec.name], s, cics.Outcome([], {}, 0, b""))


# --------------------------------------------------------------------------
# sessions as folders
# --------------------------------------------------------------------------


def put(g: dict[str, Any], out: Path) -> None:
    """A golden's session as the folder a program runs in."""

    out.mkdir(parents=True)
    (out / "SESSION").write_text(g["session"], encoding="ascii", newline="\n")
    for name, data in g["images"].items():
        (out / f"{name}.IMG").write_bytes(data.encode("latin-1"))


def write_outcome(g: dict[str, Any], out: Path) -> None:
    text = "".join(f"{e}\n" for e in g["events"])
    (out / "EVENTS").write_text(text, encoding="latin-1", newline="\n")
    (out / "STDOUT").write_bytes(g["stdout"].encode("latin-1"))
    for name, data in g["datasets"].items():
        (out / f"{name}.OUT").write_bytes(data.encode("latin-1"))


def _outcome(folder: Path, ran: subprocess.CompletedProcess[bytes]) -> cics.Outcome:
    names = {p.stem: b"" for p in folder.glob("*.IMG")}
    return cics.outcome(folder, cics.Session(names, []), ran)


def run_original(b: cics.Build, g: dict[str, Any], out: Path) -> cics.Outcome:
    put(g, out)
    b.tables(out)
    now = next(
        (x.split()[1:] for x in g["session"].splitlines() if x.startswith("now ")), []
    )
    if len(now) != 6:
        raise ValueError("SESSION has no line `now` with six numbers")
    env = oracle.environment(
        cics.cob_current_date(cics.Session({}, [], tuple(map(int, now))))
    )
    ran = subprocess.run(
        [str(b.executable)], cwd=out, env=env, capture_output=True, timeout=TIMEOUT
    )
    return _outcome(out, ran)


def run_port(binary: Path, g: dict[str, Any], out: Path) -> cics.Outcome:
    put(g, out)
    try:
        ran = subprocess.run(
            [str(binary)], cwd=out, capture_output=True, timeout=TIMEOUT
        )
    except subprocess.TimeoutExpired:
        return cics.Outcome(["the port did not finish"], {}, -1, b"")
    return _outcome(out, ran)


def written(folder: Path) -> dict[str, Any]:
    """A session a tester wrote, as a golden without an outcome."""

    return {
        "name": folder.name,
        "session": (folder / "SESSION").read_text(encoding="ascii"),
        "images": {
            p.stem: p.read_bytes().decode("latin-1")
            for p in sorted(folder.glob("*.IMG"))
        },
    }


def with_outcome(g: dict[str, Any], out: cics.Outcome) -> dict[str, Any]:
    return g | {
        "events": out.events,
        "stdout": out.stdout.decode("latin-1"),
        "datasets": {k: v.decode("latin-1") for k, v in out.datasets.items()},
    }


# --------------------------------------------------------------------------
# the tester's tool
# --------------------------------------------------------------------------


class Original:
    """The original, for the session that writes tests of it."""

    def __init__(self, name: str, root: Path, box: Path, work: Path):
        self.name, self.root, self.box = name, root, box.resolve()
        self.work = work.resolve()
        self._build: cics.Build | None = None

    def __call__(self, args: dict[str, Any]) -> tuple[str, bool]:
        folder = (self.box / args["session"]).resolve()
        if not folder.is_relative_to(self.box):
            return f"{args['session']} is outside your folder", True
        if self._build is None:
            scanned = estate.load(self.root)
            self._build = cics.build(scanned, [self.name], self.work / "original")
        with tempfile.TemporaryDirectory(dir=self.work) as tmp:
            try:
                got = run_original(self._build, written(folder), Path(tmp) / "run")
            except subprocess.TimeoutExpired:
                return f"it did not finish in {TIMEOUT} seconds", True
        said = [f"exit {got.exit_code}", *got.events]
        if got.stdout:
            said += ["DISPLAYed:", got.stdout.decode("latin-1")]
        if got.stderr:
            said += ["stderr:", got.stderr.decode("latin-1")[-1000:]]
        return "\n".join(said), False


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
                bare[TESTER].append(written(path))
            except (OSError, ValueError):  # no SESSION, or not text
                continue
        out = {what: _judged(b, gs, work / what) for what, gs in bare.items()}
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


def _judged(b: cics.Build, found: list[dict], work: Path) -> list[dict]:
    """Those the original runs to the end, twice the same."""

    def one(job: tuple[int, dict]) -> dict | None:
        n, g = job
        try:
            first, again = (run_original(b, g, work / f"{n:04d}-{k}") for k in range(2))
        except (subprocess.TimeoutExpired, ValueError):
            return None
        same = with_outcome(g, first) == with_outcome(g, again)
        return with_outcome(g, first) if same and first.exit_code == 0 else None

    work.mkdir()
    with ThreadPoolExecutor(os.cpu_count() or 4) as pool:
        return [g for g in pool.map(one, enumerate(found)) if g is not None]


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
                got = run_port(binary, g, folder)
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
