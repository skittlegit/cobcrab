"""X12: a second reader. Sessions written from the COBOL by a Claude session
that never sees the port, and that the gate then runs the port on.

The generator's sessions share its author's blind spots with the ports. In
H10 a reader of the source found in six programs of six what the generator,
the gate and a review had missed.

    python -m cobcrab.tester run COUSR02C --send   # on Windows: a paid session
    python -m cobcrab.tester keep COUSR02C         # in WSL: ``run`` does it

The sessions are kept in ``testers/<estate>/<PROGRAM>.jsonl``, not in the port's
crate, whose author must not see what decides. No outcome is kept with them:
the original decides, each time the gate runs. ``trial`` runs the session, in
its sandbox.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

from . import cics, estate, oracle, scaffold

KEPT = scaffold.ROOT / "testers"
WANTED = 60  # sessions a tester is asked for
TIMEOUT = 60

TASK = """\
Write test sessions for one COBOL online (CICS) program. Others are translating
it to Rust. Their ports must do exactly what the original does, and your sessions
will find the ones that do not. You will not see a port.

- The program: `{source}`. Its copybooks, maps, CSD, JCL and data are under
  `{estate}` (read-only).
- Your folder: `{box}`. `LIBRARY.md` there says where the library is, a model of
  CICS that the original and the ports run on.
- **A session** is a folder with `SESSION` (the region, the time, and what the
  terminal sends, task by task) and the records of the files, Db2 tables and IMS
  segments (`<NAME>.IMG`). The format is at the top of
  `{rust}/cobol-cics/src/session.rs`, MQ's queues and messages with it, that of
  the Db2 lines at `Db::parse` in `{rust}/cobol-sql/src/lib.rs`, and that of the
  IMS database at `Database::new` and `load` in `{rust}/cobol-ims/src/lib.rs`.
  `{box}/start/` is one for this program: keep its lines about the
  region (transactions, maps, programs, paths) and change the rest: the time, the
  files, the inputs, faults.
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
- files missing or empty, keys at the ends of a file, and commands that fail;
- if it LINKs to programs or starts tasks: what they give back, all they can.
  They run in your session (its `program` lines), on the same files.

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


def judged(
    b: cics.Build, found: list[dict], work: Path, cut: list[str] | None = None
) -> list[dict]:
    """Those the original runs to the end, twice the same. ``cut`` gets the names
    of those it does not end: it crashes, or goes on for ever."""

    def one(job: tuple[int, dict]) -> dict | None:
        n, g = job
        try:
            first, again = (run_original(b, g, work / f"{n:04d}-{k}") for k in range(2))
        except subprocess.TimeoutExpired:
            if cut is not None:
                cut.append(g["name"])
            return None
        except ValueError:
            return None
        if cut is not None and first.exit_code and again.exit_code:
            cut.append(g["name"])
        same = with_outcome(g, first) == with_outcome(g, again)
        return with_outcome(g, first) if same and first.exit_code == 0 else None

    work.mkdir(parents=True)
    with ThreadPoolExecutor(os.cpu_count() or 4) as pool:
        return [g for g in pool.map(one, enumerate(found)) if g is not None]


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
# the sessions that are kept
# --------------------------------------------------------------------------


def path(estate_name: str, name: str) -> Path:
    return KEPT / estate_name / f"{name}.jsonl"


def save(out: Path, by: dict[str, Any], found: list[dict[str, Any]]) -> None:
    """Who wrote them (``by``) and the files' records, each once, on the
    first line; then a session a line."""

    images: dict[str, str] = {}
    rows = []
    for g in found:
        named = {}
        for file, data in g["images"].items():
            key = hashlib.sha256(data.encode("latin-1")).hexdigest()[:16]
            images[key] = data
            named[file] = key
        rows.append({"name": g["name"], "session": g["session"], "images": named})
    out.parent.mkdir(parents=True, exist_ok=True)
    head = {"by": by, "images": images}
    text = "".join(json.dumps(r, sort_keys=True) + "\n" for r in (head, *rows))
    out.write_text(text, encoding="utf-8", newline="\n")


def load(kept: Path) -> list[dict[str, Any]]:
    head, *rows = map(json.loads, kept.read_text(encoding="utf-8").splitlines())
    return [
        r | {"images": {f: head["images"][key] for f, key in r["images"].items()}}
        for r in rows
    ]


def keep(name: str, box: Path, by: dict[str, Any]) -> str:
    """Keep the sessions in a tester's folder that the original runs to the
    end, twice the same; how many."""

    estate_name = scaffold.estate_of(name)
    scanned = estate.load(scaffold.ESTATES[estate_name].root)
    found, no = [], 0
    for folder in sorted(box.glob("sessions/*/")):
        try:
            found.append(written(folder))
        except (OSError, ValueError):  # no SESSION, or not text
            no += 1
    with tempfile.TemporaryDirectory(dir=box.parent / "work") as tmp:
        b = cics.build(scanned, [name], Path(tmp) / "original")
        good = judged(b, found, Path(tmp) / "runs")
    if not good:
        raise ValueError(f"{name}: no session the original runs to the end")
    save(path(estate_name, name), by, good)
    return f"{name}: {len(good)} sessions kept, {no + len(found) - len(good)} not"


def check(
    kept: Path, b: cics.Build, binary: Path, work: Path
) -> tuple[bool | None, str]:
    """The port on a tester's sessions: whether it is equal, and what to say.
    A session the original no longer finishes counts as nothing."""

    from . import online

    if not kept.is_file():
        return None, "no second reader has written sessions for this program"
    found = load(kept)
    goldens = judged(b, found, work / "cobc")

    def one(g: dict[str, Any]) -> str:
        diffs = online.differences(g, run_port(binary, g, work / "port" / g["name"]))
        return f"{g['name']}: {diffs[0]}" if diffs else ""

    with ThreadPoolExecutor(os.cpu_count() or 4) as pool:
        bad = [d for d in pool.map(one, goldens) if d]
    if not goldens:
        return False, f"the original finishes none of {len(found)} sessions"
    if bad:
        return False, f"{len(bad)} of {len(goldens)} differ; {bad[0]}"
    left = f" ({len(found) - len(goldens)} left out)" * (len(goldens) < len(found))
    return True, f"equal on {len(goldens)} sessions written from the COBOL{left}"


def main(argv: list[str] | None = None) -> int:
    from . import trial

    parser = argparse.ArgumentParser(prog="cobcrab.tester")
    sub = parser.add_subparsers(dest="step", required=True)
    p = sub.add_parser("run", help="a tester's session a program: paid, needs --send")
    p.add_argument("programs", nargs="+", metavar="PROGRAM")
    p.add_argument("--send", action="store_true")
    p.add_argument("--jobs", type=int, default=3)
    p = sub.add_parser("keep", help="keep what a tester wrote, in testers/")
    p.add_argument("program", metavar="PROGRAM")
    p.add_argument("--by", type=json.loads, default={})
    args = parser.parse_args(argv)
    if args.step == "keep":
        session = f"{trial.trial_cics.TESTER}-{args.program}"
        print(keep(args.program, trial.home_of(session) / session / "box", args.by))
        return 0
    if not args.send:
        print(f"{len(args.programs)} sessions with {trial.MODEL}. Add --send.")
        return 1
    env = os.environ | {"MSYS_NO_PATHCONV": "1"}
    sessions = [f"{trial.trial_cics.TESTER}-{p}" for p in args.programs]
    make = trial.wsl("python", "-m", "cobcrab.trial", "prepare", *sessions)
    subprocess.run(make, check=True, env=env)

    def one(name: str) -> str:
        session = f"{trial.trial_cics.TESTER}-{name}"
        with tempfile.TemporaryDirectory() as tmp:
            spent = trial.run(session, Path(tmp))
        if spent["ended"] != "success":
            return f"{name}: {json.dumps(spent)}"
        by = {"model": trial.MODEL} | {k: spent[k] for k in ("usd", "minutes")}
        ask = ["python", "-m", "cobcrab.tester", "keep", name, "--by", json.dumps(by)]
        done = subprocess.run(trial.wsl(*ask), env=env, capture_output=True, text=True)
        said = (done.stdout or done.stderr).strip().splitlines()
        return f"{said[-1] if said else name} {json.dumps(spent)}"

    with ThreadPoolExecutor(args.jobs) as pool:
        for said in pool.map(one, args.programs):
            print(said, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
