"""H7, H10: does the harness help? The same agent, the same programs, two arms.

- ``plain``: a shell with the COBOL, GnuCOBOL and cargo, and the task.
- ``harness``: the same, and the guide's tools (``cobcrab.guide``).

A session is one Claude process with no tools of its own. It works through the
MCP server here (``serve``), whose shell is a sandbox: no network, and of this
repository only what its arm may have. Neither arm can see the ports. A
session ends by saying in ``DONE.json`` whether its port is done.

``score`` runs each port on inputs neither arm has seen: scenarios from a new
seed, and the inputs at the boundaries of a regulation rule. It looks at
behaviour only, never at style, tests or speed. The main measure is ports
called done that are wrong. H7 ran on batch programs; H10 runs on online ones
(``trial_cics``). It has a third arm, ``bare``: ``plain`` without the C interface
of the CICS model, which can be used to run the original. And its ``tester``
sessions write test sessions without seeing a port.

    python -m cobcrab.trial prepare harness-CBTRN02C        # in WSL
    python -m cobcrab.trial run harness-CBTRN02C --send     # on Windows
    python -m cobcrab.trial score harness-CBTRN02C --seed N # in WSL
    python -m cobcrab.trial report                          # docs/trial/
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path
from typing import Any

from . import cover, gate, guide, oracle, program, rules, scaffold, tester, trial_cics
from .scenarios import Scenario, scenarios

HOME = Path.home() / ".cache" / "cobcrab" / "trial"
DATA = scaffold.ROOT / "data" / "trial"  # what the sessions left, and the scores
ARMS = ("plain", "harness")
CARDDEMO = ("CBACT01C", "CBACT04C", "CBTRN02C", "CBTRN03C")
SMALL = ("OTPYR1", "SMLLIM3")  # COBOL Archaeologist's data/programs/accounts
PROGRAMS = (*CARDDEMO, *SMALL)
ONLINE = (*trial_cics.PROGRAMS, *trial_cics.CHECKED)
# A report: its title, its design, its programs.
REPORTS = {
    "pilot": ("Does the harness help? The pilot", "H7", PROGRAMS),
    "online": (
        "Does the harness help? Online programs", "H10", trial_cics.PROGRAMS
    ),
}  # fmt: skip
MODEL, EFFORT = "claude-opus-5-6", "high"
SEEDS = 5  # batches of generated scenarios a port is scored on
SHELL_SECONDS, SHELL_CHARS = 300, 20_000

TASK = """\
Translate one COBOL batch program to Rust so that it does exactly what the
original does.

- The program: `{source}`. Its copybooks, JCL and data are under `{estate}`
  (read-only).
- Your folder: `{box}`. Write the Rust crate in `{box}/{crate}`. It must build
  with `cargo build --release` and make one binary named `{crate}`.
- Translate it; do not run the original from the port. No network, no build
  script, no `unsafe` calls to other libraries.

What a run is:

- **Files.** A file is in the working directory under the name the program
  assigns (`ASSIGN TO ACCTFILE` is the file `ACCTFILE`): fixed-length records,
  one after the other, no separators. An indexed file is the same: its records
  in key order. That is how the port gets an indexed input, and how it must
  leave an indexed output.
- **PARM.** If the program takes a JCL PARM, its text is the first argument.
- **ACCEPT** reads standard input, a line each.
- **Clock.** If the environment has `COB_CURRENT_DATE` (such as
  `{now}`), that is the current time.
- **Called programs.** {calls}
- **The original** is what `cobc -x -std=ibm -fsign=EBCDIC` (GnuCOBOL 3.2,
  installed) makes of the source. Signed zoned numbers in files carry IBM's
  overpunch (`{{`, `A` to `I`, `}}`, `J` to `R`).

The port must match the original in standard output, exit code and every output
file, byte for byte, defects included. It is compared on runs you will not see.
Their inputs fit the record layouts, but may be odd: empty or missing files,
keys that match nothing, limits hit exactly, negative and zero amounts, fields
of blanks or text where a number belongs, missing or short input lines.

When you finish, write `{box}/DONE.json`: `{{"done": true}}` if you judge that
the port matches the original on all such runs, or `{{"done": false, "why":
"..."}}` if you know or suspect it does not. A port called done goes to
production with no further review. Nobody can answer questions.
"""

GUIDED = """
You have the cobcrab tools `next`, `scaffold`, `test` and `check` for this
program ({name}). Call `next` first, and after each step. They generate the
crate and its record types, record what the original does, and compare your port
with it. `check` decides whether the port is ready.
"""


def split(session: str) -> tuple[str, str]:
    arm, _, name = session.partition("-")
    arms = trial_cics.ARMS if name in ONLINE else ARMS
    if name not in PROGRAMS:  # any other can have a second reader
        arms = (*arms, trial_cics.TESTER) if name in ONLINE else (trial_cics.TESTER,)
    if arm not in arms or not name:
        raise ValueError(f"{session}: a session is <arm>-<PROGRAM>")
    return arm, name


def _online(session: str) -> bool:
    arm, name = split(session)
    return name in ONLINE or arm == trial_cics.TESTER


def budget(session: str) -> float:
    """Dollars a session may use. An online program's has none to speak of:
    the figure only stops one that runs away."""

    return 100.0 if _online(session) else 5.0


def home_of(session: str) -> Path:
    """Where a session's folder is. H7's and H10's stay as they were run."""

    name = split(session)[1]
    if name in PROGRAMS:
        return HOME
    return HOME.with_name("trial-cics" if name in ONLINE else "tester")


# --------------------------------------------------------------------------
# a session's folder
# --------------------------------------------------------------------------


def prepare(session: str, home: Path = HOME) -> Path:
    """The session's folder, and what its server needs. Refuses to touch a
    session that is there."""

    _, name = split(session)
    here = home / session
    if here.exists():
        raise FileExistsError(f"{here} is there: a session runs once")
    kit(home)
    root = estate(name, home)
    spec = program.load(root, name)
    box = here / "box"
    box.mkdir(parents=True)
    (here / "work").mkdir()
    if _online(session):
        text = trial_cics.furnish(session, root, home)
        if split(session)[0] == "harness":
            text += GUIDED.format(name=name)
        (here / "TASK.md").write_text(text, encoding="utf-8", newline="\n")
        return here
    for call in spec.calls:
        (box / "routines").mkdir(exist_ok=True)
        text = (
            (oracle.ROUTINES / f"{call}.cbl").read_text(encoding="ascii")
            if call in spec.modelled
            else oracle.stub_source(call)
        )
        (box / "routines" / f"{call}.cbl").write_text(text, encoding="ascii")
    (here / "TASK.md").write_text(
        task(session, spec, root, box), encoding="utf-8", newline="\n"
    )
    return here


def task(session: str, spec: program.ProgramSpec, root: Path, box: Path) -> str:
    arm, name = split(session)
    calls = "It calls none."
    if spec.calls:
        calls = (
            f"COBOL that does what {', '.join(spec.calls)} would do is in "
            "`routines/` in your folder. The port includes what it does (not "
            "the `CALLS` log, if it writes one)."
        )
    text = TASK.format(
        source=root / spec.path,
        estate=root,
        box=box,
        crate=scaffold.crate_name(name),
        now=oracle.NOW,
        calls=calls,
    )
    return text + (GUIDED.format(name=name) if arm == "harness" else "")


def kit(home: Path) -> Path:
    """The framework without the ports: what the server runs from, and the
    runtime crates that a scaffolded port uses. Two ports are given to every
    online session: the date subprogram and the example."""

    out = home / "kit"
    root, fresh = scaffold.ROOT, home / "kit.new"
    if out.exists():
        # A trial's sessions all get what its first one did; a second reader
        # gets the framework as it is.
        if home.name != "tester" or not _stale(root, out):
            return out
        shutil.rmtree(out)
    shutil.rmtree(fresh, ignore_errors=True)
    ignore = shutil.ignore_patterns("target", "__pycache__", "kani*")
    bare = shutil.ignore_patterns("target", "tests", "*.md")
    shutil.copytree(root / "src", fresh / "src", ignore=ignore)
    runtimes = [f"cobol-{x}" for x in ("decimal", "record", "cics", "sql", "ims")]
    ports = (trial_cics.GIVEN, trial_cics.EXAMPLE)
    for crate in (*runtimes, *ports):
        shutil.copytree(
            root / "rust" / crate,
            fresh / "rust" / crate,
            ignore=bare if crate in ports else ignore,
        )
    for copybooks in ("cics", "sql", "ims"):
        shutil.copytree(root / copybooks, fresh / copybooks)
    (fresh / "none.rs").write_text("//! Left out.\n", encoding="utf-8")
    if oracle.ROUTINES.is_relative_to(root):
        at = oracle.ROUTINES.relative_to(root)
        shutil.copytree(oracle.ROUTINES, fresh / at, dirs_exist_ok=True)
    for legal in ("LICENSE", "NOTICE"):  # scaffold.CARDDEMO_NOTICE
        (fresh / "rust" / "cbact04c").mkdir(exist_ok=True)
        shutil.copyfile(
            scaffold.CARDDEMO_NOTICE / legal, fresh / "rust" / "cbact04c" / legal
        )
    whole = (root / "rust" / "Cargo.toml").read_text(encoding="utf-8")
    listed = ", ".join(f'"{crate}"' for crate in (*runtimes, *ports))
    members = f"members = [{listed}]"
    whole = re.sub(r"members = \[.*?\]", members, whole, flags=re.S)
    (fresh / "rust" / "Cargo.toml").write_text(whole, encoding="utf-8", newline="\n")
    shutil.copyfile(root / "rust" / "Cargo.lock", fresh / "rust" / "Cargo.lock")
    # The lock names every port; let cargo take them out while it can write.
    subprocess.run(
        ["cargo", "metadata", "--offline", "--format-version", "1"],
        cwd=fresh / "rust",
        check=True,
        capture_output=True,
    )
    fresh.rename(out)
    return out


def _stale(root: Path, out: Path) -> bool:
    """Whether a source file of a kit is no longer the repository's."""

    return any(
        not (now := root / p.relative_to(out)).is_file()
        or now.read_bytes() != p.read_bytes()
        for part in ("src", "rust")
        for p in (out / part).rglob("*")
        if p.suffix in (".py", ".rs")
    )


def _engine_program(name: str) -> Path:
    return rules.engine_root() / "data" / "programs" / "accounts" / f"{name}.cbl"


def estate(name: str, home: Path) -> Path:
    """A copy of the program's estate, outside the repository."""

    if name not in SMALL:
        known = scaffold.estate_of(name)
        out = home / "estates" / known
        if not out.exists():
            shutil.copytree(scaffold.ESTATES[known].root, out)
        return out
    out = home / "estates" / name.lower()
    (out / "cbl").mkdir(parents=True, exist_ok=True)
    shutil.copyfile(_engine_program(name), out / "cbl" / f"{name}.cbl")
    return out


def _root(name: str, home: Path) -> Path:
    """That copy: the sandbox does not see where it came from."""

    if name in SMALL:
        return home / "estates" / name.lower()
    there = [home / "estates" / known for known in scaffold.ESTATES]
    return next(p for p in there if scaffold.has(p, name))


# --------------------------------------------------------------------------
# the sandbox and the server
# --------------------------------------------------------------------------


def outer(here: Path, home: Path) -> list[str]:
    """Around the server, which runs the port's own code (its tests, its
    binary): no network, no repository, writes to the session's folder only."""

    return [
        "bwrap", "--die-with-parent", "--unshare-net", "--unshare-pid",
        "--ro-bind", "/", "/", "--tmpfs", "/mnt", "--tmpfs", "/tmp",
        "--dev", "/dev", "--proc", "/proc",
        "--ro-bind", str(home / "kit"), str(home / "kit"),
        "--bind", str(here), str(here),
        "--chdir", str(here / "box"),
    ]  # fmt: skip


def inner(session: str, home: Path) -> list[str]:
    """Around the agent's shell: the toolchains, the estate and its folder."""

    arm, name = split(session)
    user, box = Path.home(), home / session / "box"
    root = _root(name, home)
    readable = [user / ".cargo", user / ".rustup", root]
    if arm == "harness" or _online(session):
        readable.append(home / "kit" / "rust")
    if _online(session):
        readable.append(home / "kit" / "cics")
    hidden = []
    if arm == trial_cics.BARE:
        for c in ("ffi.rs", "dli.rs"):  # the C interface
            interface = home / "kit" / "rust" / "cobol-cics" / "src" / c
            hidden += ["--ro-bind", str(home / "kit" / "none.rs"), str(interface)]
    if arm == trial_cics.TESTER:
        for port in (trial_cics.GIVEN, trial_cics.EXAMPLE):
            hidden += ["--tmpfs", str(home / "kit" / "rust" / port)]
    out = [
        "bwrap", "--die-with-parent", "--unshare-all", "--new-session",
        "--ro-bind", "/usr", "/usr", "--ro-bind", "/etc", "/etc",
        "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib64", "/lib64",
        "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp",
    ]  # fmt: skip
    for path in readable:
        out += ["--ro-bind", str(path), str(path)]
    out += hidden
    out += ["--bind", str(box), str(box), "--chdir", str(box), "--clearenv"]
    env = {
        "PATH": f"{user}/.cargo/bin:/usr/bin:/bin",
        "HOME": "/tmp",
        "CARGO_HOME": f"{user}/.cargo",
        "RUSTUP_HOME": f"{user}/.rustup",
        "CARGO_NET_OFFLINE": "true",
        "CARGO_BUILD_JOBS": "4",
        "LANG": "C.UTF-8",
    }
    for key, value in env.items():
        out += ["--setenv", key, value]
    return out


def _tool(name: str, said: str, **fields: str) -> dict[str, Any]:
    return {
        "name": name,
        "description": said,
        "inputSchema": {
            "type": "object",
            "properties": {
                k: {"type": "string", "description": v} for k, v in fields.items()
            },
            "required": list(fields),
        },
    }


SHELL = [
    _tool(
        "bash",
        f"Run a bash command in your folder. At most {SHELL_SECONDS} seconds; long "
        "output is cut in the middle. Nothing keeps running between calls, and "
        "/tmp is new each time.",
        command="the command",
    ),
    _tool(
        "write",
        "Write a whole file in your folder.",
        path="the file, from your folder",
        content="its text",
    ),
    _tool(
        "edit",
        "Replace a text that occurs exactly once in a file.",
        path="the file, from your folder",
        old="the text to replace",
        new="the text to put there",
    ),
]


def _cut(text: str) -> str:
    if len(text) <= SHELL_CHARS:
        return text
    half = SHELL_CHARS // 2
    left = len(text) - 2 * half
    return f"{text[:half]}\n[... {left} characters cut ...]\n{text[-half:]}"


class Shell:
    """The tools both arms have."""

    def __init__(self, session: str, home: Path = HOME):
        self.wrap = inner(session, home)
        self.box = (home / session / "box").resolve()

    def _file(self, path: str) -> Path:
        out = (self.box / path).resolve()
        if not out.is_relative_to(self.box):
            raise ValueError(f"{path} is outside your folder")
        return out

    def __call__(self, tool: str, args: dict[str, Any]) -> tuple[str, bool]:
        if tool == "bash":
            try:
                ran = subprocess.run(
                    [*self.wrap, "bash", "-c", args["command"]],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                    timeout=SHELL_SECONDS,
                )
            except subprocess.TimeoutExpired:
                return f"stopped after {SHELL_SECONDS} seconds", True
            text = _cut(ran.stdout.decode("utf-8", "replace"))
            return f"{text}\n[exit {ran.returncode}]", False
        file = self._file(args["path"])
        if tool == "write":
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(args["content"], encoding="utf-8", newline="\n")
            return "written", False
        if tool == "edit":
            text = file.read_text(encoding="utf-8")
            if (n := text.count(args["old"])) != 1:
                return f"the text occurs {n} times", True
            file.write_text(
                text.replace(args["old"], args["new"]), encoding="utf-8", newline="\n"
            )
            return "edited", False
        return f"no tool {tool}", True


def tools(session: str, home: Path = HOME):
    """The tool list of a session's arm, and what answers a call."""

    arm, name = split(session)
    shell = Shell(session, home)
    if arm in ("plain", trial_cics.BARE):
        return SHELL, shell
    here = home / session
    root = _root(name, home)
    if arm == trial_cics.TESTER:
        original = tester.Original(name, root, here / "box", here / "work")

        def ask(tool: str, args: dict[str, Any]) -> tuple[str, bool]:
            if tool != tester.ORIGINAL["name"]:
                return shell(tool, args)
            said, error = original(args)
            return _cut(said), error

        return [*SHELL, tester.ORIGINAL], ask
    none = here / "work" / "no-decisions"
    g = guide.Guide(
        root, "trial", here / "box", here / "work", only=[name], decisions=none
    )
    own = [t["name"] for t in SHELL]

    def answer(tool: str, args: dict[str, Any]) -> tuple[str, bool]:
        if tool in own:
            return shell(tool, args)
        said = guide.call(g, tool, args)
        lock = g.crate(name) / "Cargo.lock"
        if tool == "scaffold" and not lock.exists():
            # cargo has no network here to choose versions with
            shutil.copyfile(home / "kit" / "rust" / "Cargo.lock", lock)
        return said

    return [*SHELL, *(t for t in guide.TOOLS if t["name"] != "status")], answer


def serve(session: str, home: Path = HOME) -> int:
    """The MCP server. The first process only starts the second, inside
    the sandbox and from the kit."""

    if os.environ.get("COBCRAB_TRIAL") != session:
        env = os.environ | {
            "COBCRAB_TRIAL": session,
            "PYTHONPATH": str(home / "kit" / "src"),
            "PYTHONDONTWRITEBYTECODE": "1",
            "CARGO_NET_OFFLINE": "true",
            "TMPDIR": str(home / session / "work"),
            "CARGO_TARGET_DIR": str(home / session / "work" / "target"),
        }
        command = [sys.executable, "-m", "cobcrab.trial", "serve", session]
        command += ["--home", str(home)]
        return subprocess.run(
            [*outer(home / session, home), *command], env=env
        ).returncode
    out, sys.stdout = sys.stdout, sys.stderr
    listed, answer = tools(session, home)
    guide.serve(listed, answer, sys.stdin, out)
    return 0


# --------------------------------------------------------------------------
# a session (on Windows, where the claude command is)
# --------------------------------------------------------------------------


def wsl(*args: str) -> list[str]:
    drive, rest = scaffold.ROOT.as_posix().split(":", 1)
    script = f"/mnt/{drive.lower()}{rest}/scripts/wsl.sh"
    return ["wsl", "-d", "Ubuntu", "--", "bash", script, *args]


def command(session: str, config: Path, prompt: str) -> list[str]:
    claude = shutil.which("claude")
    if claude is None:
        raise FileNotFoundError("the claude command is not on the PATH")
    names = ["bash", "write", "edit"]
    if split(session)[0] == "harness":
        names += ["next", "scaffold", "test", "check"]
    if split(session)[0] == trial_cics.TESTER:
        names.append(tester.ORIGINAL["name"])
    return [
        claude, "-p", prompt,
        "--restricted", "--strict-mcp-config", "--mcp-config", str(config),
        "--tools", "",
        "--allowedTools", ",".join(f"mcp__trial__{n}" for n in names),
        "--model", MODEL, "--effort", EFFORT, "--max-budget-usd", str(budget(session)),
        "--output-format", "stream-json", "--verbose",
    ]  # fmt: skip


def run(session: str, out: Path = DATA) -> dict[str, Any]:
    """One paid session, in a prepared folder. Keeps its transcript, its crate
    and what it cost."""

    kept = out / session
    if kept.exists():
        raise FileExistsError(f"{kept} is there: a session runs once")
    module = ("python", "-m", "cobcrab.trial")
    env = os.environ | {"MSYS_NO_PATHCONV": "1"}
    prompt = subprocess.run(
        wsl(*module, "task", session), check=True, env=env, capture_output=True
    ).stdout.decode("utf-8")
    env |= {"MCP_TIMEOUT": "120000", "MCP_TOOL_TIMEOUT": "3600000"}
    server = wsl(*module, "serve", session)
    with tempfile.TemporaryDirectory() as tmp:
        config = Path(tmp) / "mcp.json"
        said = {"command": server[0], "args": server[1:]}
        config.write_text(json.dumps({"mcpServers": {"trial": said}}))
        desk = Path(tmp) / "desk"
        desk.mkdir()
        done = subprocess.run(
            command(session, config, prompt),
            cwd=desk,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
        )
    kept.mkdir(parents=True)
    (kept / "transcript.jsonl").write_bytes(done.stdout)
    if out == DATA:  # a second reader's sessions are kept by ``tester``
        subprocess.run(wsl(*module, "keep", session), check=True, env=env)
    result = spent(done.stdout.decode("utf-8"))
    _write(kept / "session.json", result)
    return result


def spent(transcript: str) -> dict[str, Any]:
    """What a session cost and how it ended, from its transcript."""

    rows = [json.loads(r) for r in transcript.splitlines() if r.startswith("{")]
    calls: dict[str, int] = {}
    for r in rows:
        if r.get("type") == "assistant":
            for block in r["message"]["content"]:
                if block.get("type") == "tool_use":
                    tool = block["name"].removeprefix("mcp__trial__")
                    calls[tool] = calls.get(tool, 0) + 1
    last = next((r for r in reversed(rows) if r.get("type") == "result"), {})
    ended = last.get("subtype", "no result")
    if ended == "success" and last.get("is_error"):  # a usage limit, an outage
        ended = "cut off"
    return {
        "ended": ended,
        "usd": round(float(last.get("total_cost_usd", 0)), 2),
        "minutes": round(float(last.get("duration_ms", 0)) / 60000, 1),
        "turns": last.get("num_turns", 0),
        "calls": dict(sorted(calls.items())),
    }


def _write(path: Path, data: Any) -> None:
    text = json.dumps(data, indent=1, ensure_ascii=False) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")


def keep(session: str, home: Path = HOME, out: Path = DATA) -> None:
    """Copy what a session wrote: its crate and what it claimed."""

    box = home / session / "box"
    crate = box / scaffold.crate_name(split(session)[1])
    if (box / "sessions").is_dir():  # a tester's
        shutil.copytree(box / "sessions", out / session / "sessions")
    if crate.is_dir():
        # the goldens can be generated again, and are large
        ignore = shutil.ignore_patterns("target", "tests")
        shutil.copytree(crate, out / session / "crate", ignore=ignore)
    if (box / "DONE.json").is_file():
        shutil.copyfile(box / "DONE.json", out / session / "DONE.json")


# --------------------------------------------------------------------------
# the score
# --------------------------------------------------------------------------


def claimed(box: Path) -> bool:
    """Whether the session called its port done. No claim is not done."""

    try:
        said = json.loads((box / "DONE.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return isinstance(said, dict) and said.get("done") is True


def rule_inputs(name: str) -> tuple[str, list[Scenario]]:
    """The rule bound to the program, and the engine's inputs for it."""

    if name not in SMALL:
        b = rules.bound(name)
        return (b.rule, b.scenarios()) if b else ("", [])
    from cobol_archaeologist import prove, stratum
    from cobol_archaeologist.bind import Binding

    path = rules.engine_root() / "data" / "accounts" / "bindings" / f"{name}.json"
    t = prove.target(Binding.load(path), _engine_program(name), [])
    found: dict[str, None] = {}
    for x in stratum.inputs(t):
        full = t.binding.complete(t.rule, x)
        if not t.rule.valid(full):
            continue
        try:
            found["".join(f"{r}\n" for r in t.interface.lines(full))] = None
        except ValueError:  # the program's fields cannot hold it
            continue
    return t.rule.id, [
        Scenario(f"rule-{n:04d}", {oracle.SYSIN: text.encode("latin-1")})
        for n, text in enumerate(found)
    ]


def score(session: str, seed: int, home: Path = HOME) -> dict[str, Any]:
    """The port against the original, on inputs neither arm has seen."""

    arm, name = split(session)
    here, box = home / session, home / session / "box"
    crate = box / scaffold.crate_name(name)
    out: dict[str, Any] = {
        "arm": arm, "program": name, "claimed": claimed(box), "seed": seed,
        "builds": False, "runs": {}, "different": {}, "first": "", "help": "",
    }  # fmt: skip
    if not (crate / "Cargo.toml").is_file():
        return out | {"first": "there is no crate"}
    if name in ONLINE:
        return trial_cics.score(session, seed, estate(name, home), home, out)
    with tempfile.TemporaryDirectory(dir=here / "work") as tmp:
        work = Path(tmp)
        staged = guide.stage(crate, work / "crate")
        out["help"] = guide.outside_help(staged)
        built = gate._cargo(
            staged, work / "target", "build", "--quiet", "--release", "--bins"
        )
        binary = work / "target" / "release" / gate.package_name(staged)
        if built.returncode or not binary.is_file():
            return out | {"first": f"it does not build: {built.stderr[-300:]}"}
        out["builds"] = True
        root = estate(name, home)
        spec = program.load(root, name)
        original = oracle.build(spec, root, work / "cobc")
        for what, cases in _unseen(spec, root, name, seed, work).items():
            goldens = rules.record(original, cases, work / f"cobc-{what}")
            for g in goldens:
                g.outputs.pop(oracle.CALL_LOG, None)  # the framework's, not theirs
            found = gate.differential(binary, spec, goldens, work / f"port-{what}")
            out["runs"][what] = len(goldens)
            out["different"][what] = len(found)
            if found and not out["first"]:
                out["first"] = f"{what}, {gate._first(found)}"
    return out


def _unseen(
    spec: program.ProgramSpec, root: Path, name: str, seed: int, work: Path
) -> dict[str, list[Scenario]]:
    def generated(n: int) -> list[Scenario]:
        base = scenarios(spec, "ebcdic", seed=seed + n)
        desk = work / f"explore-{n}"
        found = cover.explore(
            spec, root, desk, base, "ebcdic", cover.BUDGET, seed=seed + n
        )
        return [replace(c, name=f"{n}-{c.name}") for c in base + found.added]

    with ThreadPoolExecutor(SEEDS) as pool:
        batches = list(pool.map(generated, range(SEEDS)))
    out = {"generated": [c for batch in batches for c in batch]}
    files, _ = gate.shadow_data(spec, root)
    if files is not None:
        out["estate"] = [Scenario("estate-data", files, spec.parm or "")]
    rule, cases = rule_inputs(name)
    if cases:
        out["rule"] = cases
    return out


def right(row: dict[str, Any]) -> bool:
    """Behaviour only. ``help`` (the port starts a program, say) is shown for
    a person to look at: it may be harmless."""

    return row["builds"] and not any(row["different"].values())


# --------------------------------------------------------------------------
# the report
# --------------------------------------------------------------------------


def results(data: Path = DATA) -> list[dict[str, Any]]:
    rows = []
    for path in sorted(data.glob("*/score.json")):
        row = json.loads(path.read_text(encoding="utf-8"))
        session = json.loads((path.parent / "session.json").read_text("utf-8"))
        rows.append(row | {"session": session})
    return rows


def _outcome(row: dict[str, Any]) -> str:
    said = "done" if row["claimed"] else "not done"
    return f"{said}, {'right' if right(row) else 'WRONG'}"


def markdown(rows: list[dict[str, Any]], report: str = "pilot") -> str:
    title, design, programs = REPORTS[report]
    rows = [r for r in rows if r["program"] in programs]
    out = [
        f"# {title}",
        "",
        "Generated by `python -m cobcrab.trial report` from `data/trial/`. The",
        f"design was fixed first: [{design}](../tasks/{design}.md).",
        "",
        "| Arm | Programs | Called done | Done but wrong | Right | Cost | Minutes |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for arm in trial_cics.ARMS:
        mine = [r for r in rows if r["arm"] == arm]
        if not mine:
            continue
        done = [r for r in mine if r["claimed"]]
        usd = sum(r["session"]["usd"] for r in mine)
        minutes = sum(r["session"]["minutes"] for r in mine)
        out.append(
            f"| {arm} | {len(mine)} | {len(done)} | "
            f"**{sum(not right(r) for r in done)}** | {sum(map(right, mine))} | "
            f"${usd:.2f} | {minutes:.0f} |"
        )
    out += [
        "",
        "| Program | Arm | Outcome | Runs that differ | Cost "
        "| First difference, notes |",
        "| --- | --- | --- | --- | ---: | --- |",
    ]
    for r in sorted(rows, key=lambda r: (programs.index(r["program"]), r["arm"])):
        runs = ", ".join(
            f"{what} {r['different'][what]:,}/{n:,}" for what, n in r["runs"].items()
        )
        if any(r["different"].values()) and "noticed" in r:
            runs += f" ({sum(r['noticed'].values()):,} outside the log of reads)"
        noted = "; ".join(filter(None, [r["first"], r["help"]]))
        first = " ".join(noted.replace("|", "/").split())
        ended = r["session"]["ended"]
        stopped = "" if ended == "success" else f" ({ended})"
        out.append(
            f"| {r['program']} | {r['arm']} | {_outcome(r)}{stopped} | {runs} | "
            f"${r['session']['usd']:.2f} | {first[:200]} |"
        )
    return "\n".join(out) + "\n"


# --------------------------------------------------------------------------


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.trial")
    sub = parser.add_subparsers(dest="step", required=True)
    for name, said in (
        ("prepare", "make sessions' folders"),
        ("task", "print a session's task"),
        ("serve", "a session's MCP server, over stdio"),
        ("run", "run sessions: paid, needs --send"),
        ("keep", "copy what sessions wrote into data/trial/"),
        ("score", "run sessions' ports on inputs they have not seen"),
        ("report", "write docs/trial/"),
    ):
        p = sub.add_parser(name, help=said)
        if name != "report":
            p.add_argument("sessions", nargs="+", metavar="ARM-PROGRAM")
        p.add_argument("--home", type=Path)
        p.add_argument("--jobs", type=int, default=3)
        if name == "run":
            p.add_argument("--send", action="store_true")
        if name == "score":
            p.add_argument("--seed", type=int, required=True)
    args = parser.parse_args(argv)
    if args.step == "report":
        found = results()
        for report, (_, _, programs) in REPORTS.items():
            if any(r["program"] in programs for r in found):
                path = scaffold.ROOT / "docs" / "trial" / f"{report}.md"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(markdown(found, report), encoding="utf-8", newline="\n")
                print(f"wrote {path}")
        return 0
    names: list[str] = args.sessions

    def home(session: str) -> Path:
        return args.home or home_of(session)

    if args.step == "serve":
        return serve(names[0], home(names[0]))
    if args.step == "task":
        sys.stdout.write((home(names[0]) / names[0] / "TASK.md").read_text("utf-8"))
        return 0
    if args.step == "run" and not args.send:
        most = sum(map(budget, names))
        print(f"{len(names)} sessions with {MODEL}, at most ${most:.0f}. Add --send.")
        return 1

    def one(session: str) -> str:
        if args.step == "prepare":
            return str(prepare(session, home(session)))
        if args.step == "keep":
            keep(session, home(session))
            return "kept"
        if args.step == "run":
            return json.dumps(run(session))
        row = score(session, args.seed, home(session))
        if (DATA / session).is_dir():
            _write(DATA / session / "score.json", row)
        return f"{_outcome(row)} {row['different']} of {row['runs']} {row['first']}"

    if args.step == "prepare":  # one after the other: they share the kit
        args.jobs = 1
    if args.step == "run":
        env = os.environ | {"MSYS_NO_PATHCONV": "1"}
        make = wsl("python", "-m", "cobcrab.trial", "prepare", *names)
        subprocess.run(make, check=True, env=env)
    with ThreadPoolExecutor(args.jobs) as pool:
        for session, said in zip(names, pool.map(one, names), strict=True):
            print(f"{session}: {said}", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
