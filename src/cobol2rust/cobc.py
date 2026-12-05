"""Compile and run COBOL with GnuCOBOL, the behaviour oracle.

GnuCOBOL (``cobc``) is the reference for every Rust port: a port is correct
only where it produces the same output as the GnuCOBOL build of the original
program. 3.2.0 is the version of record and ``-std=ibm`` the dialect.

Each run happens in a fresh temporary directory: input files are written
there, the program runs with that directory as its working directory, and
every file present afterwards (other than the source and the executable) is
returned as an output file.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

STD = "ibm"
VERSION_OF_RECORD = "3.2.0"
_SOURCE = "prog.cbl"
_PROGRAM = "prog"


class CobcMissing(RuntimeError):
    """No usable ``cobc`` on this machine."""


@dataclass(frozen=True)
class Run:
    compiled: bool
    stdout: str = ""
    stderr: str = ""
    exit_code: int | None = None
    timed_out: bool = False
    files: dict[str, bytes] = field(default_factory=dict)

    @property
    def ok(self) -> bool:
        return self.compiled and self.exit_code == 0 and not self.timed_out


def find_cobc() -> str:
    found = os.environ.get("COBC") or shutil.which("cobc")
    if not found:
        raise CobcMissing("cobc not found; install GnuCOBOL 3.2.0 or set COBC")
    return found


def version() -> str:
    banner = subprocess.run(
        [find_cobc(), "--version"], capture_output=True, text=True, check=True
    ).stdout.splitlines()[0]
    return banner.split()[-1]


def run(
    source: str,
    *,
    stdin: str = "",
    files: dict[str, bytes] | None = None,
    env: dict[str, str] | None = None,
    copy_dirs: tuple[Path, ...] = (),
    flags: tuple[str, ...] = (),
    timeout: float = 30.0,
) -> Run:
    """Compile ``source`` as a standalone program and run it once.

    ``flags`` are extra ``cobc`` options, e.g. ``("-fsign=EBCDIC",)`` for data
    whose signed DISPLAY fields use the IBM overpunch letters.
    """

    cobc = find_cobc()
    with tempfile.TemporaryDirectory(prefix="cobc_") as name:
        work = Path(name)
        (work / _SOURCE).write_text(source, encoding="utf-8", newline="\n")
        inputs = dict(files or {})
        for relative, data in inputs.items():
            target = work / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(data)
        command = [cobc, "-x", f"-std={STD}", *flags, "-o", _PROGRAM, _SOURCE]
        for directory in copy_dirs:
            command[1:1] = ["-I", str(directory)]
        built = subprocess.run(
            command, cwd=work, capture_output=True, text=True, timeout=120
        )
        if built.returncode != 0:
            return Run(compiled=False, stderr=built.stderr)
        try:
            ran = subprocess.run(
                [str(work / _PROGRAM)],
                cwd=work,
                input=stdin.encode("utf-8"),
                capture_output=True,
                timeout=timeout,
                env={**os.environ, **(env or {})},
            )
        except subprocess.TimeoutExpired:
            return Run(compiled=True, timed_out=True)
        outputs = {
            path.relative_to(work).as_posix(): path.read_bytes()
            for path in sorted(work.rglob("*"))
            if path.is_file()
            and path.name not in {_SOURCE, _PROGRAM, _PROGRAM + ".exe"}
        }
        return Run(
            compiled=True,
            stdout=ran.stdout.decode("utf-8", errors="replace"),
            stderr=ran.stderr.decode("utf-8", errors="replace"),
            exit_code=ran.returncode,
            files=outputs,
        )
