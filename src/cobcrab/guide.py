"""H6: the guide. What state each program is in, and what to do next.

A state is worked out from the original and from checks this process ran on
the port as it is now. Nothing is read back from a status file, so there is
none to edit: a port nobody checked says ``check``, and a port edited after
its check says so again.

| State | Next step | Who |
| --- | --- | --- |
| ``cut`` | nothing: nothing runs the program | |
| ``blocked`` | what stops it | a person |
| ``scaffold`` | generate the crate and its goldens | the agent |
| ``translate`` | fill in the paragraphs, from ``BRIEF.md`` | the agent |
| ``check`` | run the gate on it | the agent |
| ``fix`` | the check that failed, and the first difference | the agent |
| ``decide`` | the original breaks a rule: keep that, or fix it | a person |
| ``change`` | an approved fix is not in the port yet | the agent |
| ``ready`` | nothing | |

An agent works in a folder of port crates. The gate judges a copy of its
crate in which the generated code and the goldens are the guide's own, so
editing them changes nothing; the scenarios that decide were never in the
folder. Decisions are read from ``changes/`` in this repository, not from
there, and no tool records one.

    python -m cobcrab.guide status carddemo            # every program
    python -m cobcrab.guide status carddemo --check    # and gate every port
    python -m cobcrab.guide next carddemo CBTRN02C --check
    python -m cobcrab.guide serve carddemo --ports <dir>   # MCP over stdio

``serve`` gives an agent (Claude Code, say) these as tools: ``status``,
``next``, ``scaffold``, ``test`` and ``check``.

What this does not stop: a port is a program, and the gate runs it as this
user. An agent that can also write outside its folder can write a decision.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sys
import tempfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from functools import cached_property
from pathlib import Path
from threading import Lock
from typing import IO, Any

from . import assess, changes, estate, gate, program, scaffold
from .program import ProgramSpec

STATES = {
    "cut": "",
    "blocked": "a person",
    "scaffold": "the agent",
    "translate": "the agent",
    "check": "the agent",
    "fix": "the agent",
    "change": "the agent",
    "decide": "a person",
    "ready": "",
}


@dataclass(frozen=True)
class State:
    program: str
    state: str
    why: str
    next: str = ""
    decision: str = ""  # a person's, about a rule the original breaks
    verdict: gate.Verdict | None = None  # of the faithful port
    changed: gate.Verdict | None = None  # of the port with an approved change

    @property
    def who(self) -> str:
        return STATES[self.state]


def digest(folder: Path) -> str:
    """Of every file in a crate but its build output."""

    h = hashlib.sha256()
    for p in sorted(folder.rglob("*")):
        inside = p.relative_to(folder)
        if p.is_file() and "target" not in inside.parts:
            h.update(f"{inside.as_posix()}\0{p.stat().st_size}\0".encode())
            h.update(p.read_bytes())
    return h.hexdigest()


def built_from(crate: Path) -> str:
    """Of a crate and the crates it takes by path: the runtime, and the port
    of a program it CALLs. A verdict holds for exactly these."""

    toml = (crate / "Cargo.toml").read_text(encoding="utf-8")
    linked = sorted(re.findall(r'path\s*=\s*"([^"]+)"', toml))
    parts = [crate, *((crate / x).resolve() for x in linked)]
    found = "".join(digest(p) for p in parts if p.is_dir())
    return hashlib.sha256(found.encode()).hexdigest()


# A port computes; it does not start programs or build itself with others.
_NOT_A_PORT = re.compile(r"process\s*::\s*(Command|\{[^}]*Command)|extern\s+\"C\"")


def outside_help(crate: Path) -> str | None:
    """What makes a crate something other than a translation; None if nothing."""

    for name in ("build.rs", ".cargo"):
        if (crate / name).exists():
            return f"{name} is not allowed in a port"
    if re.search(r"^\s*build\s*=", (crate / "Cargo.toml").read_text("utf-8"), re.M):
        return "Cargo.toml: a build script is not allowed in a port"
    for p in sorted((crate / "src").rglob("*.rs")):
        if _NOT_A_PORT.search(p.read_text(encoding="utf-8")):
            where = p.relative_to(crate).as_posix()
            return f"{where}: a port may not start programs or call foreign code"
    return None


def untranslated(crate: Path) -> list[str]:
    """The methods whose body is still the scaffold's ``todo!()``."""

    found, method = [], "?"
    for line in (crate / "src" / "lib.rs").read_text(encoding="utf-8").splitlines():
        if m := re.match(r"\s*(?:pub )?fn (\w+)", line):
            method = m[1]
        if re.search(r"\b(todo|unimplemented)!\s*\(", line.split("//")[0]):
            found.append(method)
    return found


def stage(crate: Path, out: Path) -> Path:
    """A copy of a crate that builds anywhere: its own workspace, with
    absolute paths to the runtime and what it inherited from its old one."""

    def absolute(text: str, start: Path) -> str:
        return re.sub(
            r'path\s*=\s*"([^"]+)"',
            lambda m: f'path = "{(start / m[1]).resolve().as_posix()}"',
            text,
        )

    shutil.copytree(crate, out, ignore=shutil.ignore_patterns("target"))
    toml, above = out / "Cargo.toml", crate.resolve().parent
    text = absolute(toml.read_text(encoding="utf-8"), crate)
    if "[workspace]" not in text:
        text += "\n[workspace]\n"
        if (above / "Cargo.toml").is_file():
            whole = (above / "Cargo.toml").read_text(encoding="utf-8")
            kept = [
                table
                for table in re.split(r"^(?=\[)", whole, flags=re.M)
                if table.startswith(("[workspace.", "[profile."))
            ]
            text += absolute("".join(kept), above)
    toml.write_text(text, encoding="utf-8", newline="\n")
    if not (out / "Cargo.lock").exists() and (above / "Cargo.lock").is_file():
        shutil.copyfile(above / "Cargo.lock", out / "Cargo.lock")
    return out


class Guide:
    """An estate, a folder of ports, and the checks run in this process."""

    def __init__(
        self,
        root: Path,
        name: str,
        ports: Path,
        work: Path,
        sign: str = "ebcdic",
        seed: int = gate.HELD_OUT_SEED,
        only: list[str] | None = None,
        decisions: Path | None = None,
    ):
        self.root, self.name, self.ports = Path(root), name, Path(ports)
        self.work, self.sign, self.seed = Path(work).resolve(), sign, seed
        self.only = [p.upper() for p in only or []]
        self.decisions = Path(decisions or changes.CHANGES)
        self._verdicts: dict[tuple[str, str], gate.Verdict] = {}
        self._lock, self._n = Lock(), 0

    def told(self, work: Path) -> dict:
        """What makes the same guide in another process, with its own ``work``."""

        same = ("root", "name", "ports", "sign", "seed", "only", "decisions")
        return {"work": work} | {k: getattr(self, k) for k in same}

    # -- the original ------------------------------------------------------

    @cached_property
    def _scanned(self) -> estate.Estate:
        return estate.load(self.root)

    @cached_property
    def _specs(self) -> dict[str, ProgramSpec]:
        return {}

    def spec(self, name: str) -> ProgramSpec:
        with self._lock:
            if name not in self._specs:
                self._specs[name] = program.of(self._scanned, name)
            return self._specs[name]

    @cached_property
    def _routes(self) -> dict[str, tuple[str, str]]:
        """Program to ``cut``, ``blocked`` or ``port``, and why."""

        if self.only:  # named programs need no assessment of the estate
            out = {}
            for name in self.only:
                blockers = self.spec(name).blockers
                out[name] = (
                    ("blocked", "; ".join(blockers)) if blockers else ("port", "")
                )
            return out
        return {
            r.name: gate.route(r, self._scanned)
            for r in assess.assess(self.root, self.name).programs
        }

    def programs(self) -> list[str]:
        return sorted(self._routes)

    def crate(self, name: str) -> Path:
        return self.ports / scaffold.crate_name(name)

    def _desk(self, what: str) -> Path:
        with self._lock:
            self._n += 1
            return self.work / f"{self._n:03d}-{what}"

    # -- the port ----------------------------------------------------------

    def _known(self, name: str) -> dict[str, gate.Verdict | None]:
        """The verdicts on the crate exactly as it is now."""

        now = built_from(self.crate(name))
        change = self._change(name)
        mark = f"{now}+{self._mark(change)}" if change else ""
        return {
            "faithful": self._verdicts.get((name, now)),
            "changed": self._verdicts.get((name, mark)),
        }

    def _change(self, name: str) -> changes.Change | None:
        path = self.decisions / self.name / f"{name}.json"
        return changes.load(path) if path.is_file() else None

    def _port_diff(self, name: str) -> Path:
        return self.decisions / self.name / f"{name}.port.diff"

    def _mark(self, change: changes.Change) -> str:
        diff = self._port_diff(change.program)
        text = diff.read_bytes() if diff.is_file() else b""
        by = change.approved_by() or ""
        return hashlib.sha256(f"{change.patch_sha256}{by}".encode() + text).hexdigest()

    def scaffold(self, name: str) -> str:
        """Write the crate, its goldens and its brief; an agent's own files
        are left alone if they are there."""

        spec, out = self.spec(name), self.crate(name)
        if self._routes[name][0] != "port":
            raise ValueError(
                f"{name} is {self._routes[name][0]}: {self._routes[name][1]}"
            )
        self._generate(spec, out)
        return (
            f"{out.name}: {len(spec.paragraphs)} paragraphs to translate in "
            f"{out.name}/src/lib.rs. Read {out.name}/BRIEF.md first."
        )

    def _generate(self, spec: ProgramSpec, out: Path) -> None:
        work = self._desk(f"scaffold-{spec.name}")
        scaffold.generate(spec, self.root, out, self.sign, work=work)
        if spec.online:
            from . import online

            online.record_goldens(self._scanned, spec, out, work, self.sign)
        else:
            scaffold.record_goldens(spec, self.root, out, work, self.sign)

    def _judged(self, name: str, desk: Path) -> Path:
        """What the gate judges: the agent's crate, with this process's own
        generated code and goldens in place of whatever is there."""

        crate = stage(self.crate(name), desk / "crate")
        if (crate / "src" / "generated").is_dir():
            fresh = desk / "fresh"
            self._generate(self.spec(name), fresh)
            for part in ("src/generated", "tests"):
                shutil.rmtree(crate / part, ignore_errors=True)
                shutil.copytree(fresh / part, crate / part)
        return crate

    def check(self, name: str) -> State:
        """Run the gate on the port as it is, and on the port with its
        approved change if it has one."""

        before = self.state(name)
        if before.state in ("cut", "blocked", "scaffold", "translate"):
            return before
        now = built_from(self.crate(name))
        change = self._change(name)
        rule = gate.bound_rule(self.root, name)
        jobs: dict[str, Callable[[], gate.Verdict]] = {}

        def faithful() -> gate.Verdict:
            desk = self._desk(f"gate-{name}")
            crate = self._judged(name, desk)
            return gate.gate(
                self.spec(name),
                self.root,
                crate,
                desk / "gate",
                self.sign,
                seed=self.seed,
                rules=rule,
            )

        def changed() -> gate.Verdict:
            desk = self._desk(f"change-{name}")
            crate = stage(self.crate(name), desk / "crate")
            diff = self._port_diff(name)
            if diff.is_file():
                changes.apply_port(diff, crate)
            return gate.gate(
                self.spec(name),
                self.root,
                crate,
                desk / "gate",
                self.sign,
                seed=self.seed,
                rules=rule,
                change=change,
            )

        jobs[now] = faithful
        judged = change is not None and (
            change.rule is None or not isinstance(rule, str)
        )
        if judged and change.approved_by():
            jobs[f"{now}+{self._mark(change)}"] = changed
        with ThreadPoolExecutor(2) as pool:
            for key, done in {k: pool.submit(run) for k, run in jobs.items()}.items():
                self._verdicts[name, key] = done.result()
        return self.state(name)

    # -- the state ---------------------------------------------------------

    def state(self, name: str) -> State:
        """Where a program stands, from what is known now. Runs no check."""

        name = name.upper()
        if name not in self._routes:
            raise ValueError(f"no program {name}; there are: {', '.join(self._routes)}")
        route, why = self._routes[name]
        if route != "port":
            step = "" if route == "cut" else "Remove what blocks it, or leave it."
            return State(name, route, why, step)
        crate = self.crate(name)
        if not (crate / "Cargo.toml").is_file():
            return State(
                name, "scaffold", "it has no crate yet", "Generate its scaffold."
            )
        if left := untranslated(crate):
            return State(
                name,
                "translate",
                f"{len(left)} methods still say todo!(): {', '.join(left[:8])}"
                + (" ..." if len(left) > 8 else ""),
                f"Read {crate.name}/BRIEF.md, then translate them in "
                f"{crate.name}/src/lib.rs. Test as you go; check when done.",
            )
        if why := outside_help(crate):
            return State(name, "fix", why, "Take it out.")
        known = self._known(name)
        verdict = known["faithful"]
        if verdict is None:
            return State(
                name,
                "check",
                "this version of the port has not been checked",
                "Check it.",
            )
        if not verdict.ready:
            bad = [c for c in verdict.checks if c.passed is False]
            return State(
                name,
                "fix",
                "; ".join(f"{c.name}: {c.detail}" for c in bad),
                "Find why the port differs from the COBOL there, and correct "
                "the port. The original is right by definition, defects included.",
                verdict=verdict,
            )
        change = self._change(name)
        if change is not None and change.approved_by():
            fixes_a_rule = change.rule is not None and verdict.undecided()
            if fixes_a_rule or change.rule is None:
                return self._fixed(name, change, verdict, known["changed"])
        if verdict.undecided():
            return self._undecided(name, change, verdict)
        waits = change is not None and change.rule is None
        return State(
            name,
            "ready",
            "every check passes",
            decision="a fix for a defect is recorded and nobody has approved it"
            if waits
            else "",
            verdict=verdict,
        )

    def _fixed(
        self,
        name: str,
        change: changes.Change,
        verdict: gate.Verdict,
        changed: gate.Verdict | None,
    ) -> State:
        """A faithful port, and a change to it that a person approved."""

        decision = f"fix, approved by {change.approved_by()}"
        if changed is None or not changed.ready:
            failed = (
                "it has not been checked"
                if changed is None
                else ", ".join(changed.failed())
            )
            return State(
                name,
                "change",
                f"the approved change is not in the port: {failed}",
                "Translate the change into the port and keep the difference "
                f"in {self._port_diff(name).name}.",
                decision,
                verdict,
                changed,
            )
        does = "keeps the rule" if change.rule else "has the defect no more"
        return State(
            name,
            "ready",
            f"every check passes, and with the approved change it {does}",
            "",
            decision,
            verdict,
            changed,
        )

    def _undecided(
        self, name: str, change: changes.Change | None, verdict: gate.Verdict
    ) -> State:
        """A faithful port whose original breaks a rule, and no approved fix."""

        rule = gate.bound_rule(self.root, name)
        assert not isinstance(rule, str)
        said = next(c.detail for c in verdict.checks if c.decide)
        path = changes.keep_path(self.name, name, self.decisions)
        kept = changes.kept(path, rule.rule, self.root / self.spec(name).path)
        if kept:
            return State(
                name,
                "ready",
                "every check passes; the original's behaviour is kept",
                "",
                f"keep, by {kept.by}, {kept.on}: {kept.why}",
                verdict,
            )
        return State(
            name,
            "decide",
            f"the port is faithful, and the original breaks a rule. {said}",
            "A person decides whether to fix it (cobcrab.changes approve) or "
            "keep it (cobcrab.changes keep). Stop here and ask.",
            "a fix is recorded and nobody has approved it" if change else "",
            verdict,
        )

    def survey(self, check: bool = False, jobs: int = 5) -> list[State]:
        """Every program's state; with ``check``, after gating every port."""

        names = self.programs()  # assessed once, before the threads
        with ThreadPoolExecutor(jobs) as pool:
            return list(pool.map(self.check if check else self.state, names))


# --------------------------------------------------------------------------
# text
# --------------------------------------------------------------------------


def line(s: State) -> str:
    return f"{s.program:9} {s.state:9} {s.why}"


def text(s: State) -> str:
    out = [f"{s.program}: {s.state}", s.why]
    if s.decision:
        out.append(f"Decision: {s.decision}")
    if s.next:
        out.append(f"Next ({s.who}): {s.next}")
    if s.verdict:
        out += ["", *(f"{c.mark:6}  {c.name}: {c.detail}" for c in s.verdict.checks)]
    if s.changed:
        out += ["", "With the approved change:"]
        out += [f"{c.mark:6}  {c.name}: {c.detail}" for c in s.changed.checks]
    return "\n".join(out)


# --------------------------------------------------------------------------
# MCP
# --------------------------------------------------------------------------

_PROGRAM = {
    "type": "object",
    "properties": {"program": {"type": "string", "description": "PROGRAM-ID"}},
    "required": ["program"],
}
TOOLS: list[dict[str, Any]] = [
    {
        "name": "status",
        "description": "The state of every program, one line each.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "next",
        "description": (
            "One program: its state, the next step and who takes it. Start here."
        ),
        "inputSchema": _PROGRAM,
    },
    {
        "name": "scaffold",
        "description": (
            "Generate the program's Rust crate: record types, files, one method "
            "per paragraph with its COBOL, recorded runs of the original, and "
            "BRIEF.md. Never overwrites your translation."
        ),
        "inputSchema": _PROGRAM,
    },
    {
        "name": "test",
        "description": (
            "Build the crate and replay the recorded runs of the original. Quick; "
            "use it while translating."
        ),
        "inputSchema": _PROGRAM,
    },
    {
        "name": "check",
        "description": (
            "Run the gate: build, format, lints, recorded runs, and new runs of "
            "the original that are not in the crate. Takes about a minute. Only "
            "this makes a program ready."
        ),
        "inputSchema": _PROGRAM,
    },
]


def call(guide: Guide, tool: str, args: dict[str, Any]) -> tuple[str, bool]:
    """A tool's answer, and whether it is an error."""

    if tool == "status":
        return "\n".join(line(s) for s in guide.survey()), False
    name = str(args.get("program", "")).upper()
    state = guide.state(name)
    if tool == "next":
        return text(state), False
    if tool == "scaffold":
        return guide.scaffold(name), False
    if tool == "check":
        return text(guide.check(name)), False
    if tool == "test":
        if state.state in ("cut", "blocked", "scaffold"):
            return text(state), True
        done = gate._cargo(
            guide.crate(name).resolve(), guide.work / "test-target", "test", "--quiet"
        )
        said = (done.stdout + done.stderr).strip()[-6000:]
        return f"{'passed' if done.returncode == 0 else 'failed'}\n{said}", False
    return f"no tool {tool}", True


def handle(
    message: dict[str, Any],
    tools: list[dict[str, Any]],
    answer: Callable[[str, dict[str, Any]], tuple[str, bool]],
) -> dict[str, Any] | None:
    """The response to one JSON-RPC message; None for a notification."""

    if message.get("id") is None:
        return None
    reply: dict[str, Any] = {"jsonrpc": "2.0", "id": message["id"]}
    method, params = message.get("method"), message.get("params") or {}
    if method == "initialize":
        reply["result"] = {
            "protocolVersion": params.get("protocolVersion", "2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "cobcrab", "version": "1"},
        }
    elif method == "ping":
        reply["result"] = {}
    elif method == "tools/list":
        reply["result"] = {"tools": tools}
    elif method == "tools/call":
        try:
            said, error = answer(params.get("name", ""), params.get("arguments") or {})
        except Exception as exc:  # the agent reads it; the server goes on
            said, error = f"{type(exc).__name__}: {exc}", True
        reply["result"] = {
            "content": [{"type": "text", "text": said}],
            "isError": error,
        }
    else:
        reply["error"] = {"code": -32601, "message": f"no method {method}"}
    return reply


def serve(
    tools: list[dict[str, Any]],
    answer: Callable[[str, dict[str, Any]], tuple[str, bool]],
    stdin: IO[str],
    stdout: IO[str],
) -> None:
    """MCP over stdio: one JSON-RPC message a line."""

    for raw in stdin:
        try:
            message = json.loads(raw)
        except json.JSONDecodeError:
            continue
        reply = handle(message, tools, answer)
        if reply is not None:
            stdout.write(json.dumps(reply) + "\n")
            stdout.flush()


# --------------------------------------------------------------------------


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.guide")
    sub = parser.add_subparsers(dest="command", required=True)
    for name, said in (
        ("status", "every program's state"),
        ("next", "one program's state and next step"),
        ("serve", "the guide as MCP tools, over stdio"),
    ):
        p = sub.add_parser(name, help=said)
        p.add_argument("estate", help="carddemo, cbsa or an estate's root directory")
        if name == "next":
            p.add_argument("program")
        if name != "serve":
            p.add_argument("--check", action="store_true", help="run the gate first")
        p.add_argument("--ports", type=Path, help="the folder of port crates")
        p.add_argument("--seed", type=int, default=gate.HELD_OUT_SEED)
        p.add_argument("--only", nargs="+", metavar="PROGRAM")
        p.add_argument("--sign", default="ebcdic", choices=["ebcdic", "ascii"])
    args = parser.parse_args(argv)
    root = scaffold._estate_root(args.estate)
    known = scaffold.known(root)
    ports = args.ports or (scaffold.ROOT / "rust" if known else root)
    with tempfile.TemporaryDirectory() as tmp:
        guide = Guide(
            root,
            known or root.name,
            ports,
            Path(tmp),
            args.sign,
            args.seed,
            args.only or ([args.program] if args.command == "next" else None),
        )
        if args.command == "serve":
            out, sys.stdout = sys.stdout, sys.stderr  # only the protocol on stdout
            serve(TOOLS, lambda tool, given: call(guide, tool, given), sys.stdin, out)
        elif args.command == "next":
            run = guide.check if args.check else guide.state
            print(text(run(args.program.upper())))
        else:
            print("\n".join(line(s) for s in guide.survey(args.check)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
