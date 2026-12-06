"""R5: the CBACT04C port measured against the GnuCOBOL build.

Both programs run on the same generated estates, scaled from CardDemo's
size (50 accounts) up to 10,000 times that, with wall time, CPU time and
peak memory (``wait4``) taken for each run. A build's numbers count only if
its stdout, exit code, TRANSACT and final ACCTFILE equal the GnuCOBOL
build's byte for byte; a difference is printed in place of the numbers.

What is timed is the program alone. The indexed files are built before the
clock starts, as they exist before a z/OS step starts: GnuCOBOL's as
Berkeley DB files by the R4 loader, the port's as the unloaded images it
indexes at OPEN (so the port's time includes reading every record once).

Separately, CBACT04C's interest arithmetic runs in a loop with no I/O
(``ARITH`` below, and ``cobol-decimal``'s ``interest_loop`` example), to
see the arithmetic apart from the files.

The baseline is GnuCOBOL 3.2 on x86-64 Linux (WSL2), not IBM Enterprise
COBOL on z/OS; nothing here measures mainframe cost.

    python -m cobcrab.measure                          # all scales
    python -m cobcrab.measure --scales 1 100 --reps 3
"""

from __future__ import annotations

import argparse
import filecmp
import functools
import os
import platform
import random
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from decimal import Decimal
from pathlib import Path

from . import cobc, oracle, pilot

BASE_ACCOUNTS = 50  # CardDemo's ACCTDATA and TCATBALF: 50 accounts, 50 balances
SCALES = (1, 100, 1000, 10000)
SEED = 5
ARITH_N = 10_000_000
TYPES = ("01", "02", "03")
CATEGORIES = ("0001", "0002")

ARITH = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ARITH.
      * CBACT04C's interest arithmetic (lines 464-467) in a loop.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 ARG                PIC X(9).
       01 N                  PIC 9(9).
       01 BAL                PIC S9(09)V99 VALUE 1234.56.
       01 RATE               PIC S9(04)V99 VALUE 15.25.
       01 MONTHLY            PIC S9(09)V99 VALUE 0.
       01 TOTAL              PIC S9(09)V99 VALUE 0.
       PROCEDURE DIVISION.
           ACCEPT ARG FROM ARGUMENT-VALUE
           MOVE FUNCTION NUMVAL(ARG) TO N
           PERFORM N TIMES
               ADD 0.37 TO BAL
               COMPUTE MONTHLY = (BAL * RATE) / 1200
               ADD MONTHLY TO TOTAL
           END-PERFORM
           DISPLAY BAL
           DISPLAY TOTAL
           GOBACK.
"""


# --------------------------------------------------------------------------
# Workload
# --------------------------------------------------------------------------


def _money(rng: random.Random) -> Decimal:
    cents = rng.randint(0, 10_000_000)
    return Decimal(-cents if rng.random() < 0.05 else cents).scaleb(-2)


def scaled_estate(scale: int, seed: int = SEED) -> pilot.Estate:
    """CardDemo's shape, ``scale`` times over: accounts with one to three
    category balances, one card each, and a disclosure group that has rates
    (CardDemo's own accounts all miss theirs; see R4)."""

    rng = random.Random(f"{seed}-{scale}")
    estate = pilot.Estate()
    combos = [(t, c) for t in TYPES for c in CATEGORIES]
    for group in (*pilot.GROUPS, "DEFAULT"):
        for t, c in combos:
            rate = 0 if group == "ZEROAPR" else rng.randint(500, 2999)
            estate.discgrp[(group, t, c)] = Decimal(rate).scaleb(-2)
    for i in range(1, BASE_ACCOUNTS * scale + 1):
        acct = f"{i:011d}"
        estate.xref[f"{4_000_000_000_000_000 + i:016d}"] = (f"{i:09d}", acct)
        estate.accounts[acct] = {
            "status": "Y",
            "bal": _money(rng),
            "limit": _money(rng),
            "cash": _money(rng),
            "credit": _money(rng),
            "debit": _money(rng),
            "zip": "",
            "group": rng.choice(pilot.GROUPS),
        }
        for t, c in rng.sample(combos, rng.randint(1, 3)):
            estate.tcatbal[(acct, t, c)] = _money(rng)
    return estate


def scenario(scale: int, seed: int = SEED) -> pilot.Scenario:
    images = scaled_estate(scale, seed).images(random.Random(seed))
    return pilot.Scenario(f"{scale}x", images, note=f"{scale}x CardDemo's size")


# --------------------------------------------------------------------------
# Builds
# --------------------------------------------------------------------------


@dataclass
class Program:
    name: str
    path: Path
    cobol: bool


@dataclass
class Builds:
    tools: pilot.Tools
    programs: list[Program]  # CBACT04C; the first is the reference
    arith: list[Program]  # the arithmetic loop; the first is the reference


def build(work: Path) -> Builds:
    work = work.resolve()
    tools = pilot.build(work)
    optimised = pilot.build_oracle(work / "O2", "cbact04c-cobc-O2", ("-O2",)).program
    (work / "ARITH.cbl").write_text(ARITH, encoding="ascii", newline="\n")
    flags = ("-std=ibm", *oracle.SIGN_FLAGS[pilot.SIGN])
    arith = [
        oracle.compile_executable(work, "arith", [work / "ARITH.cbl"], flags),
        oracle.compile_executable(
            work, "arith-O2", [work / "ARITH.cbl"], (*flags, "-O2")
        ),
    ]
    subprocess.run(
        ["cargo", "build", "--release", "--quiet", "-p", "cobol-decimal"]
        + ["--example", "interest_loop", "--manifest-path", str(pilot.WORKSPACE)],
        check=True,
    )
    interest_loop = tools.port.parent / "examples" / "interest_loop"
    return Builds(
        tools,
        [
            Program("GnuCOBOL", tools.oracle, True),
            Program("GnuCOBOL -O2", optimised, True),
            Program("Rust", tools.port, False),
        ],
        [
            Program("GnuCOBOL", arith[0], True),
            Program("GnuCOBOL -O2", arith[1], True),
            Program("Rust", interest_loop, False),
        ],
    )


# --------------------------------------------------------------------------
# Timing
# --------------------------------------------------------------------------


@dataclass
class Sample:
    wall: float  # seconds
    user: float
    sys: float
    rss_mib: float  # peak resident set


# A process forked from Python inherits Python's peak RSS, and Linux keeps
# it across exec, so the program is started by this small C helper instead
# and its own wait4 figures are reported.
_RUSAGE_C = r"""
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

int main(int argc, char **argv) {
    struct timespec start, end;
    struct rusage ru;
    int status;
    FILE *out;
    pid_t pid;
    if (argc < 3) return 2;
    clock_gettime(CLOCK_MONOTONIC, &start);
    pid = fork();
    if (pid == 0) {
        execvp(argv[2], argv + 2);
        _exit(127);
    }
    if (pid < 0 || wait4(pid, &status, 0, &ru) < 0) return 2;
    clock_gettime(CLOCK_MONOTONIC, &end);
    out = fopen(argv[1], "w");
    if (!out) return 2;
    fprintf(out, "%d %.6f %ld.%06ld %ld.%06ld %ld\n",
            WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status),
            (end.tv_sec - start.tv_sec) + (end.tv_nsec - start.tv_nsec) / 1e9,
            (long)ru.ru_utime.tv_sec, (long)ru.ru_utime.tv_usec,
            (long)ru.ru_stime.tv_sec, (long)ru.ru_stime.tv_usec, ru.ru_maxrss);
    return fclose(out) != 0 ? 2 : 0;
}
"""


@functools.cache
def _rusage_helper() -> Path:
    work = Path(tempfile.mkdtemp(prefix="rusage_"))
    (work / "rusage.c").write_text(_RUSAGE_C, encoding="ascii")
    subprocess.run(
        ["cc", "-O2", "-o", str(work / "rusage"), str(work / "rusage.c")], check=True
    )
    return work / "rusage"


def timed(
    command: list,
    cwd: Path,
    env: dict[str, str] | None,
    stdout: Path | None = None,
    stdin: bytes | None = None,
) -> tuple[Sample, int]:
    """Run ``command`` (``stdin`` on its standard input, else none); return
    its wall time, CPU time, peak RSS and exit code."""

    with tempfile.NamedTemporaryFile(prefix="rusage_", suffix=".txt") as figures:
        with open(stdout or os.devnull, "wb") as out:
            subprocess.run(
                [str(_rusage_helper()), figures.name, *map(str, command)],
                cwd=cwd,
                env=env,
                input=stdin or b"",
                stdout=out,
                stderr=subprocess.DEVNULL,
                check=True,
            )
        status, wall, user, system, rss_kib = Path(figures.name).read_text().split()
    sample = Sample(float(wall), float(user), float(system), int(rss_kib) / 1024)
    return sample, int(status)


def median(values: list[float]) -> float:
    return statistics.median(values)


def reps_for(scale: int) -> int:
    return 5 if scale <= 100 else 3


# --------------------------------------------------------------------------
# CBACT04C
# --------------------------------------------------------------------------


@dataclass
class Run:
    """The outputs of one run, left on disk (they can be hundreds of MB)."""

    stdout: Path
    status: int
    transact: Path
    acctfile: Path


@dataclass
class Row:
    workload: str
    build: str
    balances: int
    transactions: int
    wall: float
    cpu: float
    rss_mib: float
    differences: list[str] = field(default_factory=list)


def _same(a: Path, b: Path) -> bool:
    if a.exists() != b.exists():
        return False
    return not a.exists() or filecmp.cmp(a, b, shallow=False)


def _bytes(path: Path) -> bytes | None:
    return path.read_bytes() if path.exists() else None


def compare_runs(want: Run, got: Run) -> list[str]:
    if (
        want.status == got.status
        and _same(want.stdout, got.stdout)
        and _same(want.transact, got.transact)
        and _same(want.acctfile, got.acctfile)
    ):
        return []
    return pilot.differences(
        pilot.Outcome(
            want.stdout.read_bytes(),
            want.status,
            _bytes(want.transact),
            _bytes(want.acctfile),
        ),
        pilot.Outcome(
            got.stdout.read_bytes(),
            got.status,
            _bytes(got.transact),
            _bytes(got.acctfile),
        ),
    )


def measure_scenario(
    builds: Builds, scen: pilot.Scenario, work: Path, reps: int
) -> list[Row]:
    work.mkdir(parents=True)
    images = work / "images"
    images.mkdir()
    loaded = work / "loaded"
    loaded.mkdir()
    for dd, data in scen.files.items():
        (images / dd).write_bytes(data)
        (loaded / f"{dd}.IMG").write_bytes(data)
    pilot.check_inputs(scen)
    subprocess.run(
        [str(builds.tools.loader)], cwd=loaded, check=True, capture_output=True
    )
    for dd in scen.files:
        (loaded / f"{dd}.IMG").unlink()
    env = pilot.environment(scen)
    balances = len(scen.files.get("TCATBALF", b"")) // 50
    reference: Run | None = None
    rows = []
    for number, program in enumerate(builds.programs):
        samples = []
        first = None
        for rep in range(reps):
            d = work / f"run{number}-{rep}"
            shutil.copytree(loaded if program.cobol else images, d)
            sample, status = timed(
                [program.path, scen.parm],
                d,
                env,
                stdout=work / f"run{number}-{rep}.out",
            )
            samples.append(sample)
            if first is None:
                first = (d, status)
            else:
                shutil.rmtree(d)
        d, status = first
        if program.cobol:
            subprocess.run(
                [str(builds.tools.unloader)], cwd=d, check=True, capture_output=True
            )
        run = Run(
            work / f"run{number}-0.out",
            status,
            d / "TRANSACT",
            d / ("ACCTFILE.OUT" if program.cobol else "ACCTFILE"),
        )
        transact = run.transact.stat().st_size if run.transact.exists() else 0
        if reference is None:
            reference, differences = run, []
        else:
            differences = compare_runs(reference, run)
            shutil.rmtree(d)
        rows.append(
            Row(
                scen.name,
                program.name,
                balances,
                transact // pilot.TRANSACT_LEN,
                median([s.wall for s in samples]),
                median([s.user + s.sys for s in samples]),
                median([s.rss_mib for s in samples]),
                differences,
            )
        )
    shutil.rmtree(work)
    return rows


def measure_scale(
    builds: Builds, scale: int, work: Path, reps: int | None = None
) -> list[Row]:
    return measure_scenario(builds, scenario(scale), work, reps or reps_for(scale))


# --------------------------------------------------------------------------
# Arithmetic alone
# --------------------------------------------------------------------------


@dataclass
class ArithRow:
    build: str
    iterations: int
    wall: float
    cpu: float
    differences: list[str] = field(default_factory=list)

    @property
    def ns_per_iteration(self) -> float:
        return self.cpu / self.iterations * 1e9


def measure_arith(builds: Builds, n: int, work: Path, reps: int = 3) -> list[ArithRow]:
    work.mkdir(parents=True)
    rows = []
    reference = None
    for number, program in enumerate(builds.arith):
        out = work / f"arith{number}.out"
        samples = []
        for _ in range(reps):
            sample, status = timed([program.path, str(n)], work, None, stdout=out)
            if status != 0:
                raise RuntimeError(f"{program.name} arithmetic loop exited {status}")
            samples.append(sample)
        text = out.read_bytes()
        differences = []
        if reference is not None and text != reference:
            differences = [f"output: GnuCOBOL {reference!r} {program.name} {text!r}"]
        reference = reference or text
        rows.append(
            ArithRow(
                program.name,
                n,
                median([s.wall for s in samples]),
                median([s.user + s.sys for s in samples]),
                differences,
            )
        )
    shutil.rmtree(work)
    return rows


# --------------------------------------------------------------------------
# Size and machine
# --------------------------------------------------------------------------

# Libraries every Linux program gets; not counted against either build.
_SYSTEM = re.compile(
    r"^(linux-vdso|ld-linux|libc\.|libm\.|libgcc_s\.|libpthread|libdl|librt)"
)


def shared_libraries(path: Path) -> list[Path]:
    listed = subprocess.run(["ldd", str(path)], capture_output=True, text=True).stdout
    found = []
    for line in listed.splitlines():
        match = re.match(r"\s*(\S+) => (\S+)", line)
        if match and not _SYSTEM.match(match.group(1)):
            found.append(Path(match.group(2)))
    return found


@dataclass
class Size:
    build: str
    program: int
    libraries: list[Path]

    @property
    def total(self) -> int:
        return self.program + sum(p.resolve().stat().st_size for p in self.libraries)


def sizes(builds: Builds) -> list[Size]:
    return [
        Size(p.name, p.path.stat().st_size, shared_libraries(p.path))
        for p in builds.programs
    ]


def machine() -> dict[str, str]:
    cpu = "unknown"
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.exists():
        for line in cpuinfo.read_text().splitlines():
            if line.startswith("model name"):
                cpu = line.split(":", 1)[1].strip()
                break
    version = subprocess.run(
        [cobc.find_cobc(), "--version"], capture_output=True, text=True
    ).stdout.splitlines()[0]
    rustc = subprocess.run(
        ["rustc", "--version"], capture_output=True, text=True
    ).stdout
    return {
        "CPU": f"{cpu}, {os.cpu_count()} logical CPUs",
        "OS": f"{platform.system()} {platform.release()}",
        "cobc": version,
        "rustc": rustc.strip(),
    }


# --------------------------------------------------------------------------
# Report
# --------------------------------------------------------------------------


def _mib(n: float) -> str:
    return f"{n / 2**20:.1f} MiB"


def report(
    rows: list[Row], arith: list[ArithRow], size: list[Size], info: dict[str, str]
) -> str:
    out = ["| | |", "| --- | --- |", *(f"| {k} | {v} |" for k, v in info.items()), ""]
    out += [
        "| Workload | Build | Balances | Transactions | Wall s | CPU s | Peak RSS MiB "
        "| vs GnuCOBOL (CPU) |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    reference: dict[str, Row] = {}
    for r in rows:
        reference.setdefault(r.workload, r)
        if r.differences:
            out.append(
                f"| {r.workload} | {r.build} | {r.balances} | {r.transactions} "
                f"| differs: {'; '.join(r.differences[:3])} | | | |"
            )
            continue
        base = reference[r.workload]
        # Below a millisecond, getrusage's resolution makes a ratio noise.
        ratio = (
            f"{base.cpu / r.cpu:.2f}x"
            if min(base.cpu, r.cpu) >= 0.001
            else "n/a (under 1 ms)"
        )
        out.append(
            f"| {r.workload} | {r.build} | {r.balances:,} | {r.transactions:,} "
            f"| {r.wall:.3f} | {r.cpu:.3f} | {r.rss_mib:.1f} | {ratio} |"
        )
    if arith:
        out += [
            "",
            "| Arithmetic loop | Iterations | CPU s | ns per iteration | vs GnuCOBOL |",
            "| --- | ---: | ---: | ---: | ---: |",
        ]
        base = arith[0]
        for a in arith:
            if a.differences:
                out.append(
                    f"| {a.build} | {a.iterations:,} "
                    f"| differs: {a.differences[0]} | | |"
                )
                continue
            out.append(
                f"| {a.build} | {a.iterations:,} | {a.cpu:.3f} "
                f"| {a.ns_per_iteration:.0f} | {base.cpu / a.cpu:.2f}x |"
            )
    if size:
        out += [
            "",
            "| Build | Program | With its shared libraries | Libraries |",
            "| --- | ---: | ---: | --- |",
        ]
        for s in size:
            names = ", ".join(p.name for p in s.libraries) or "none beyond libc"
            out.append(f"| {s.build} | {_mib(s.program)} | {_mib(s.total)} | {names} |")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--scales", type=int, nargs="+", default=list(SCALES))
    parser.add_argument("--reps", type=int, help="runs per build (default: by scale)")
    parser.add_argument("--arith-n", type=int, default=ARITH_N)
    parser.add_argument("--no-carddemo", action="store_true")
    parser.add_argument("--work", type=Path)
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory(prefix="measure_") as name:
        work = (args.work or Path(name)).resolve()
        builds = build(work / "build")
        rows = []
        if not args.no_carddemo:
            carddemo = pilot.carddemo(builds.tools, work / "build")
            rows += measure_scenario(
                builds, carddemo, work / "carddemo", args.reps or reps_for(1)
            )
        for scale in args.scales:
            print(f"measuring {scale}x", file=sys.stderr, flush=True)
            rows += measure_scale(builds, scale, work / f"x{scale}", args.reps)
        arith = measure_arith(builds, args.arith_n, work / "arith", args.reps or 3)
        print(report(rows, arith, sizes(builds), machine()))
        return 1 if any(r.differences for r in rows + arith) else 0


if __name__ == "__main__":
    sys.exit(main())
