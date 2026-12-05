"""File status codes recorded from GnuCOBOL, for ``cobol_record::files``.

Each script below is a sequence of file operations. ``record`` turns a
script into a COBOL program, runs it under cobc, and writes the status of
every operation (and the record a successful READ returned) to
``rust/cobol-record/tests/file_status.txt``. The Rust tests run the same
scripts against ``IndexedFile`` and ``SequentialFile`` and must get the same
lines, so the codes come from the toolchain, not from the standard.

    python -m cobol2rust.filestatus      # re-record the fixture
"""

from __future__ import annotations

import argparse
import sys
from dataclasses import dataclass
from pathlib import Path

from . import cobc

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "rust" / "cobol-record" / "tests" / "file_status.txt"
RECORD_LEN = 12  # K-KEY X(4), K-ALT X(4), K-DATA X(4)


@dataclass(frozen=True)
class Script:
    organization: str  # indexed | sequential
    access: str  # random | sequential
    ops: tuple[str, ...]
    initial: str = ""  # file contents before the program runs

    @property
    def header(self) -> str:
        head = f"== {self.organization} {self.access}"
        return head + (f" initial={self.initial}" if self.initial else "")


SCRIPTS = (
    Script(
        "indexed",
        "random",
        (
            "open-input",
            "open-io",
            "close",
            "open-output",
            "open-output",
            "write K002A002D002",
            "write K001A001D001",
            "write K001A009D009",
            "write K003A001D003",
            "read K001",
            "rewrite K001A001XXXX",
            "close",
            "open-input",
            "write K004A004D004",
            "rewrite K001A001XXXX",
            "read K002",
            "close",
            "open-io",
            "read K009",
            "read K001",
            "read-alt A002",
            "read-alt A009",
            "rewrite K009A009XXXX",
            "rewrite K001A001XXXX",
            "rewrite K001A002XXXX",
            "rewrite K001A005YYYY",
            "read-alt A005",
            "write K000A000D000",
            "close",
            "open-io",
            "read K000",
            "read K001",
            "close",
            "close",
        ),
    ),
    Script(
        "indexed",
        "sequential",
        (
            "open-output",
            "write K002A002D002",
            "write K001A001D001",
            "write K003A003D003",
            "write K003A004D004",
            "write K005A005D005",
            "close",
            "open-input",
            "next",
            "next",
            "next",
            "next",
            "next",
            "close",
            "open-input",
            "close",
        ),
    ),
    Script(
        "sequential",
        "sequential",
        (
            "open-input",
            "open-output",
            "write AAAABBBBCCCC",
            "write DDDDEEEEFFFF",
            "close",
            "open-input",
            "next",
            "next",
            "next",
            "next",
            "close",
        ),
    ),
    Script(
        "sequential",
        "sequential",
        ("open-input", "next", "next", "next", "close"),
        initial="AAAABBBBCCCCDDDD",
    ),
)

_PROLOGUE = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. FSTATUS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT KF ASSIGN TO KFILE
{select}
                  FILE STATUS IS KS.
       DATA DIVISION.
       FILE SECTION.
       FD KF.
       01 K-REC.
          05 K-KEY PIC X(4).
          05 K-ALT PIC X(4).
          05 K-DATA PIC X(4).
       WORKING-STORAGE SECTION.
       01 KS PIC XX.
       PROCEDURE DIVISION.
"""


def program(script: Script) -> str:
    if script.organization == "indexed":
        select = [
            "                  ORGANIZATION IS INDEXED",
            f"                  ACCESS MODE IS {script.access.upper()}",
            "                  RECORD KEY IS K-KEY",
        ]
        if script.access == "random":
            select.append("                  ALTERNATE RECORD KEY IS K-ALT")
    else:
        select = ["                  ORGANIZATION IS SEQUENTIAL"]
    lines = [_PROLOGUE.format(select="\n".join(select))]
    for op in script.ops:
        verb, _, arg = op.partition(" ")
        body = {
            "open-input": ["OPEN INPUT KF"],
            "open-output": ["OPEN OUTPUT KF"],
            "open-io": ["OPEN I-O KF"],
            "close": ["CLOSE KF"],
            "write": [f"MOVE '{arg}' TO K-REC", "WRITE K-REC"],
            "rewrite": [f"MOVE '{arg}' TO K-REC", "REWRITE K-REC"],
            "read": [f"MOVE '{arg}' TO K-KEY", "READ KF"],
            "read-alt": [f"MOVE '{arg}' TO K-ALT", "READ KF KEY IS K-ALT"],
            "next": ["READ KF NEXT"],
        }[verb]
        lines += [f"           {statement}" for statement in body]
        lines.append("           DISPLAY KS '|' K-REC")
    lines.append("           STOP RUN.")
    return "\n".join(lines) + "\n"


def run(script: Script) -> list[str]:
    files = {"KFILE": script.initial.encode("ascii")} if script.initial else {}
    result = cobc.run(program(script), files=files)
    if not result.ok:
        raise RuntimeError(f"cobc failed for {script.header}: {result.stderr[-800:]}")
    out = result.stdout.splitlines()
    if len(out) != len(script.ops):
        raise RuntimeError(
            f"{script.header}: {len(out)} lines for {len(script.ops)} ops"
        )
    lines = []
    for op, line in zip(script.ops, out, strict=True):
        status, _, record = line.partition("|")
        reads = op.split()[0] in {"read", "read-alt", "next"}
        shown = record if reads and status.startswith("0") else ""
        lines.append(f"{op} | {status} | {shown}".rstrip())
    return lines


def fixture() -> str:
    out = [
        f"# File status codes from GnuCOBOL {cobc.version()} (-std={cobc.STD}),",
        "# recorded by `python -m cobol2rust.filestatus`; do not edit.",
    ]
    for script in SCRIPTS:
        out.append(script.header)
        out += run(script)
    return "\n".join(out) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="compare, do not write")
    args = parser.parse_args(argv)
    text = fixture()
    if args.check:
        current = FIXTURE.read_text(encoding="utf-8") if FIXTURE.exists() else ""
        if current != text:
            print("fixture differs from a fresh recording", file=sys.stderr)
            return 1
        return 0
    FIXTURE.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {FIXTURE}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
