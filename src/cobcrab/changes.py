"""H2: intended changes to a program's behaviour.

A port must do what the original does. An *intended change* is the one
exception: a record saying that this program is meant to differ, in exactly
this way, because the original breaks a rule. The gate is not relaxed for
it. The change is a patch to the COBOL, and the port must equal the patched
COBOL (the *baseline*) byte for byte.

A record (``changes/<estate>/<PROGRAM>.json``) holds:

- ``program``, ``rule``, ``cite``, ``why``: what changes and the rule it is for;
- ``patch``: the COBOL patch, a path in the rule engine's checkout. The
  engine's own patch gate must have passed it;
- ``patch_sha256``: the patch the record was written for (:func:`digest`);
- ``approved``: null, or who approved that patch and when. An approval
  names the hash of the patch, so changing the patch voids it.

A change can also fix a **defect** that breaks no rule (X15). Its ``rule``
and ``cite`` are null, and its patch is a file next to the record,
``<PROGRAM>.patch.json``. No rule judges it, so the patch says what the defect
is. For an online program ``keeps`` names an item of a file that the program must
never change, ``never`` what no session may do. ``check`` names a Python file next
to the patch, by its sha256. For a batch program its ``defect(run)`` says what is
wrong with a run, ``besides(was, now)`` what else differs in one that has it, and
``apart(run)``, if there, which of the others cannot be compared. For an
online program ``DEFECTS`` are its defects in words, and ``defects(session)`` gives
those a session shows, each with how many events come before it; what its
``normal(event)`` takes out of both runs' events is None there; its ``check`` can be a
list of files, as programs share defects. Sessions made for the fix can stand next to
it, in ``<PROGRAM>.sessions.jsonl``. ``ends`` says, in words, that the original does not
get to the end of some runs: it goes on for ever, or crashes. The gate then runs the
original and the patched COBOL and checks that the patched one never does it and changes
nothing else (``online.fix_checks``, ``gate.fix_checks``).

    python -m cobcrab.changes show changes/carddemo/CBTRN02C.json
    python -m cobcrab.changes approve changes/carddemo/CBTRN02C.json --by NAME
    python -m cobcrab.changes baseline changes/carddemo/CBTRN02C.json \\
        --estate carddemo --out <dir>    # the estate with the patch applied

A person can also decide to **keep** what the original does. That is a record
too (``changes/<estate>/<PROGRAM>.keep.json``), for that rule and that COBOL
source; if either changes it no longer counts.

    python -m cobcrab.changes keep carddemo CBTRN02C --by NAME --why "..."

A record is a file, so whoever can edit files can forge one. It documents a
decision; it does not authenticate one. The guide (``cobcrab.guide``) reads
records from this folder only, never from the folder an agent works in.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import shutil
import subprocess
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from .rules import EngineMissing, engine_root

CHANGES = Path(__file__).resolve().parents[2] / "changes"
FIELDS = {"program", "rule", "cite", "why", "patch", "patch_sha256", "approved"}


def digest(patch: dict[str, Any]) -> str:
    """sha256 of a patch's content, whatever its layout and line endings."""

    text = json.dumps(patch, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(text.encode("ascii")).hexdigest()


@dataclass(frozen=True)
class Change:
    program: str
    rule: str | None  # None: a defect that breaks no rule
    cite: str | None
    why: str
    patch: str  # in the engine's checkout; without a rule, next to the record
    patch_sha256: str
    approved: dict[str, str] | None
    path: Path  # of the record
    content: dict[str, Any]  # the patch itself

    def approved_by(self) -> str | None:
        """Who approved this patch, and when; None if nobody did, or what
        they approved was another version of it."""

        a = self.approved or {}
        if a.get("patch_sha256") != self.patch_sha256:
            return None
        if not (a.get("by") and a.get("on")):
            return None
        return f"{a['by']}, {a['on']}"


def _read(path: Path, what: str) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"{path}: {what} is not JSON: {exc}") from exc


def load(path: Path, engine: Path | None = None) -> Change:
    """The change recorded in ``path``; ValueError if its patch is missing,
    is not the one recorded, or has not passed the engine's patch gate."""

    path = Path(path)
    record = _read(path, "the record")
    if set(record) != FIELDS:
        raise ValueError(f"{path}: fields must be {', '.join(sorted(FIELDS))}")
    defect = record["rule"] is None
    home = (path.parent if defect else engine or engine_root()).resolve()
    where = (home / record["patch"]).resolve()
    if not where.is_relative_to(home):
        raise ValueError(
            f"{path}: patch {record['patch']} is outside "
            + ("the record's folder" if defect else "the rule engine")
        )
    if not where.is_file():
        raise ValueError(f"{path}: no patch {record['patch']} in {home}")
    patch = _read(where, "the patch")
    if patch.get("program") != record["program"]:
        raise ValueError(
            f"{path}: patch {record['patch']} is for {patch.get('program')}, "
            f"not {record['program']}"
        )
    if digest(patch) != record["patch_sha256"]:
        raise ValueError(
            f"{path}: patch {record['patch']} has changed since it was recorded"
        )
    if defect:
        keeps, nevers = patch.get("keeps"), patch.get("never", [])
        judge, ends = patch.get("check"), patch.get("ends")
        if ends is not None and not (isinstance(ends, str) and ends.strip()):
            raise ValueError(f"{path}: ends needs the words for what never ends")
        if not (keeps or nevers or judge or ends):
            raise ValueError(
                f"{path}: no rule judges this change, so its patch must say what "
                "the program keeps, what it never does, or which check judges it"
            )
        for one in judge if isinstance(judge, list) else [judge] if judge else []:
            if set(one) != {"file", "sha256"} or Path(one["file"]).parts[1:]:
                raise ValueError(f"{path}: check needs a file next to it, and sha256")
            named = home / one["file"]
            if not named.is_file() or source_digest(named) != one["sha256"]:
                raise ValueError(
                    f"{path}: check {one['file']} is missing, or has changed "
                    "since the patch was written"
                )
        said = [(keeps, {"file", "item"}, {"also"})] if keeps else []
        said += [(x, {"then", "why"}, {"after", "unless"}) for x in nevers]
        for x, needs, may in said:
            if not needs <= set(x) <= needs | may:
                raise ValueError(f"{path}: {x} needs {', '.join(sorted(needs))}")
        return Change(**record, path=path, content=patch)
    results = home / "data" / "fix" / "results.json"
    rows = _read(results, "the patch gate's results") if results.is_file() else []
    if not any(r["program"] == record["program"] and r["pass"] is True for r in rows):
        raise ValueError(
            f"{path}: the rule engine's patch gate has not passed {record['program']}"
        )
    return Change(**record, path=path, content=patch)


def check_paths(change: Change) -> list[Path]:
    """The Python files that judge the change, which its patch names."""

    judge = change.content.get("check") or []
    judges = judge if isinstance(judge, list) else [judge]
    return [change.path.parent / one["file"] for one in judges]


def sessions(change: Change) -> list[dict[str, Any]]:
    """The sessions made for the change, if there are any."""

    from . import tester

    own = change.path.with_name(f"{change.program}.sessions.jsonl")
    return tester.load(own) if own.is_file() else []


def approve(
    path: Path, by: str, engine: Path | None = None, on: str | None = None
) -> Change:
    """Record that ``by`` approves the change as it stands. Only a person
    decides this: nothing in the framework calls it."""

    if not by.strip():
        raise ValueError("say who approves the change")
    change = load(path, engine)
    record = _read(Path(path), "the record")
    record["approved"] = {
        "by": by.strip(),
        "on": on or dt.date.today().isoformat(),
        "patch_sha256": change.patch_sha256,
    }
    text = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
    Path(path).write_text(text, encoding="utf-8", newline="\n")
    return load(path, engine)


@dataclass(frozen=True)
class Keep:
    """A person's decision to leave a broken rule broken."""

    program: str
    rule: str
    why: str
    by: str
    on: str
    source_sha256: str


def source_digest(source: Path) -> str:
    """sha256 of a source, whatever its line endings."""

    return hashlib.sha256(source.read_bytes().replace(b"\r\n", b"\n")).hexdigest()


def keep_path(estate: str, name: str, folder: Path | None = None) -> Path:
    return (folder or CHANGES) / estate / f"{name.upper()}.keep.json"


def kept(path: Path, rule: str, source: Path) -> Keep | None:
    """The decision in ``path`` to keep breaking ``rule``; None if there is
    none, or it was made about another rule or another version of the source."""

    if not path.is_file():
        return None
    try:
        k = Keep(**_read(path, "the decision"))
    except TypeError as exc:
        raise ValueError(f"{path}: {exc}") from exc
    if not (k.by.strip() and k.on and k.why.strip()):
        return None
    return k if (k.rule, k.source_sha256) == (rule, source_digest(source)) else None


def keep(path: Path, name: str, rule: str, source: Path, by: str, why: str) -> Keep:
    """Record that ``by`` keeps the original's behaviour. Only a person
    decides this: nothing in the framework calls it."""

    if not by.strip() or not why.strip():
        raise ValueError("say who decided, and why")
    k = Keep(
        name.upper(),
        rule,
        why.strip(),
        by.strip(),
        dt.date.today().isoformat(),
        source_digest(source),
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(asdict(k), indent=2, ensure_ascii=False) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")
    return k


def _edit(source: Path, edits: list[dict[str, Any]]) -> None:
    """Apply line edits to ``source``, keeping its bytes and line endings
    everywhere else."""

    text = source.read_bytes().decode("latin-1")  # any byte survives
    newline = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(newline)
    last = len(lines) + 1
    for e in sorted(edits, key=lambda e: -e["line"]):  # bottom up
        start, end = e["line"], e["end"]
        if end >= last:
            raise ValueError(f"{source.name} line {start}: two edits overlap")
        here = [line.rstrip() for line in lines[start - 1 : end]]
        want = [line.rstrip() for line in e["before"].split("\n")]
        if here != want:
            raise ValueError(
                f"{source.name} line {start}: the patch was written for other source"
            )
        lines[start - 1 : end] = e["after"].split("\n")
        last = start
    source.write_bytes(newline.join(lines).encode("latin-1"))


def baseline(change: Change, root: Path, out: Path) -> Path:
    """A copy of the estate ``root`` at ``out`` (which must not exist) with
    the change's COBOL patch applied: what a port with this change must
    equal."""

    unsupported = {"add", "binding"} & set(change.content)
    if unsupported:
        raise ValueError(
            f"{change.program}: the patch has {', '.join(sorted(unsupported))} "
            "(new files, or new inputs), which a baseline does not support"
        )
    by_file: dict[str, list[dict[str, Any]]] = {}
    for e in change.content["edits"]:
        by_file.setdefault(e["file"], []).append(e)
    out = Path(out)
    shutil.copytree(root, out, ignore=shutil.ignore_patterns(".git"))
    files = [p for p in out.rglob("*") if p.is_file()]
    for name, edits in by_file.items():
        found = [p for p in files if p.name.upper() == name.upper()]
        if len(found) != 1:
            raise ValueError(f"the estate has {len(found)} files named {name}")
        _edit(found[0], edits)
    return out


def apply_port(diff: Path, crate: Path) -> None:
    """Apply a git diff (paths from the crate's root) to a copy of a crate.
    All of it applies, or ValueError and nothing changes."""

    crate = Path(crate).resolve()
    # Inside a repository git takes paths from its top and silently skips
    # the rest; the ceiling keeps it from finding one above the crate.
    env = {**os.environ, "GIT_CEILING_DIRECTORIES": str(crate.parent)}
    done = subprocess.run(
        ["git", "apply", "--whitespace=nowarn", str(Path(diff).resolve())],
        cwd=crate,
        env=env,
        capture_output=True,
        text=True,
    )
    if done.returncode != 0:
        raise ValueError(f"{diff} does not apply: {done.stderr.strip()}")


def describe(change: Change) -> str:
    by = change.approved_by()
    return "\n".join(
        [
            f"{change.program}: {change.rule} ({change.cite})"
            if change.rule
            else f"{change.program}: a defect; no rule is broken",
            change.why,
            f"patch: {change.patch}, {len(change.content['edits'])} edits, "
            f"sha256 {change.patch_sha256[:12]}",
            f"approved by {by}" if by else "not approved",
        ]
    )


def main(argv: list[str] | None = None) -> int:
    from .scaffold import _estate_root

    parser = argparse.ArgumentParser(prog="cobcrab.changes")
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("show", help="what changes, why, and who approved it")
    p.add_argument("file", type=Path)
    p = sub.add_parser("approve", help="record a person's approval")
    p.add_argument("file", type=Path)
    p.add_argument("--by", required=True, help="who approves it")
    p = sub.add_parser("baseline", help="write the estate with the patch applied")
    p.add_argument("file", type=Path)
    p.add_argument("--estate", required=True, help="carddemo, or a root directory")
    p.add_argument("--out", type=Path, required=True)
    p = sub.add_parser("keep", help="record a person's decision to change nothing")
    p.add_argument("estate", choices=["carddemo"])
    p.add_argument("program")
    p.add_argument("--by", required=True, help="who decided it")
    p.add_argument("--why", required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "keep":
            from . import gate, program

            root = _estate_root(args.estate)
            rule = gate.bound_rule(root, args.program)
            if isinstance(rule, str):
                raise ValueError(rule)
            source = root / program.load(root, args.program).path
            path = keep_path(args.estate, args.program)
            k = keep(path, args.program, rule.rule, source, args.by, args.why)
            print(f"{k.program}: {k.rule} is kept as it is, by {k.by}, {k.on}")
        elif args.command == "approve":
            print(describe(approve(args.file, args.by)))
        elif args.command == "show":
            print(describe(load(args.file)))
        else:
            out = baseline(load(args.file), _estate_root(args.estate), args.out)
            print(f"wrote {out}")
    except (ValueError, EngineMissing, FileExistsError) as exc:
        print(exc, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
