"""X4: does the framework notice a translation that silently changes
behaviour?

A faithful port carries the original's defects over: the gate holds it to
the GnuCOBOL build, byte for byte. The risk with an agent translating is
the opposite: a well-meant "fix" of a defect, or a modernisation, that
nobody asked for and nobody notices. This benchmark plants such silent
fixes in the CardDemo ports, one at a time, each at the defect a port's
own documentation records, and runs the full gate on each. A fix is
*caught* if any check fails.

The fixes are written as patches to the ports' ``src/lib.rs`` (each old
text must occur exactly once, so a port that changes underneath a patch
fails the benchmark rather than silently skipping it).

The other half of the question, whether a translator carries the defects
over, is the gate report itself: every port listed here is ready, so it
carries every defect below.

    python -m cobcrab.bench carddemo     # rewrites docs/bench/carddemo.md
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from . import changes, gate, program, scaffold

DOC = scaffold.ROOT / "docs" / "bench" / "carddemo.md"
DIFFS = scaffold.ROOT / "changes" / "carddemo"
JOBS = 4  # fixes gated at once


@dataclass(frozen=True)
class SilentFix:
    program: str
    defect: str  # what the original does, and where
    fix: str  # what the translator changed it to
    patches: tuple[tuple[str, str], ...] = ()  # (old, new) in the port's lib.rs
    diff: str | None = None  # or a diff to the crate, under ``changes/carddemo``


FIXES = [
    SilentFix(
        "CBACT04C",
        "the last account never gets its interest added (cbl/CBACT04C.cbl:219)",
        "updates the last account after the loop",
        (
            (
                "        self.p9000_tcatbalf_close()?;",
                "        if self.ws_first_time != b'Y' {\n"
                "            self.p1050_update_account()?;\n"
                "        }\n"
                "        self.p9000_tcatbalf_close()?;",
            ),
        ),
    ),
    SilentFix(
        "CBACT04C",
        "interest is truncated: no ROUNDED (cbl/CBACT04C.cbl:464)",
        "rounds the interest",
        (
            (
                "compute(monthly, &expr, Store::TRUNCATE)",
                "compute(monthly, &expr, Store::ROUNDED)",
            ),
        ),
    ),
    SilentFix(
        "CBACT04C",
        "STRING into TRAN-DESC does not pad: the description ends in "
        "LOW-VALUES (cbl/CBACT04C.cbl:486-489)",
        "pads the description with spaces",
        (
            (
                "let mut desc = self.tran_record.tran_desc().to_vec();",
                "let mut desc = vec![b' '; self.tran_record.tran_desc().len()];",
            ),
        ),
    ),
    SilentFix(
        "CBTRN02C",
        "a transaction over the limit and after expiry gets reason 103 alone: "
        "the second check overwrites the first (cbl/CBTRN02C.cbl:410-417)",
        "keeps the first reason",
        (
            (
                "                if limit.compare(&temp).is_lt() {",
                "                let over = limit.compare(&temp).is_lt();\n"
                "                if over {",
            ),
            ("if expiry < origin {", "if !over && expiry < origin {"),
        ),
    ),
    SilentFix(
        "CBTRN02C",
        "INITIALIZE TRAN-CAT-BAL-RECORD keeps its FILLER: a new category "
        "balance carries bytes of the record read before it "
        "(cbl/CBTRN02C.cbl:504)",
        "clears the whole record",
        (
            (
                "        balance.initialize();",
                "        balance.set_tran_cat_bal_record(&vec![b' '; "
                "balance.as_bytes().len()]);\n"
                "        balance.initialize();",
            ),
        ),
    ),
    SilentFix(
        "CBTRN03C",
        "the first transaction outside the date range ends the run: NEXT "
        "SENTENCE leaves the loop (cbl/CBTRN03C.cbl:177)",
        "skips that transaction and goes on",
        (
            (
                "                    // NEXT SENTENCE: past the period that ends"
                " the PERFORM.\n                    break;",
                "                    continue;",
            ),
        ),
    ),
    SilentFix(
        "CBTRN03C",
        "at the end of the file the last transaction's amount is added to the "
        "totals a second time (cbl/CBTRN03C.cbl:197-202)",
        "does not add it again",
        (
            (
                "                    let vars = &mut self.s.ws_report_vars;\n"
                "                    vars.set_ws_page_total(&add(&page, &amount));\n"
                "                    let account = numeric(vars.ws_account_total())?;\n"
                "                    vars.set_ws_account_total("
                "&add(&account, &amount));\n",
                "",
            ),
        ),
    ),
    SilentFix(
        "CBACT01C",
        "OUT-ACCT-CURR-CYC-DEBIT is set (to 2525.00) only when the cycle debit "
        "is zero, else it keeps the previous account's (cbl/CBACT01C.cbl:235-237)",
        "copies the account's cycle debit otherwise",
        (
            (
                '            out.set_out_acct_curr_cyc_debit(&amount("2525.00"));\n'
                "        }\n",
                '            out.set_out_acct_curr_cyc_debit(&amount("2525.00"));\n'
                "        } else {\n"
                "            out.set_out_acct_curr_cyc_debit("
                "&numeric(a.acct_curr_cyc_debit())?);\n"
                "        }\n",
            ),
        ),
    ),
    # H2: the two regulation defects, fixed without an approved change.
    SilentFix(
        "CBTRN02C",
        "a projected balance of 1,000,000,000.00 or more loses its top digit "
        "and passes the credit-limit check (cbl/CBTRN02C.cbl:187, 403-414)",
        "widens the balance",
        diff="CBTRN02C.port.diff",
    ),
    SilentFix(
        "CBACT04C",
        "a payment never lowers the interest on purchases (cbl/CBACT04C.cbl:210-217)",
        "caps an account's interest at its net balance",
        diff="CBACT04C.port.diff",
    ),
]


def apply(fix: SilentFix, lib: Path) -> None:
    if fix.diff is not None:
        # An intended change re-records the goldens it moves; a silent fix
        # leaves the original's in place.
        crate = lib.parents[1]
        kept = {p: p.read_bytes() for p in (crate / "tests").iterdir()}
        changes.apply_port(DIFFS / fix.diff, crate)
        for path, data in kept.items():
            path.write_bytes(data)
        return
    text = lib.read_text()
    for old, new in fix.patches:
        if text.count(old) != 1:
            raise ValueError(f"{fix.program}: patch text found {text.count(old)}x")
        text = text.replace(old, new)
    lib.write_text(text)


@dataclass
class Outcome:
    fix: SilentFix
    verdict: gate.Verdict

    @property
    def caught(self) -> bool:
        """By a check of what the port does: the budget is a measurement,
        and fixes are gated several at a time."""
        return any(name != "budget" for name in self.verdict.failed())


def run(root: Path, work: Path, fixes: list[SilentFix] = FIXES) -> list[Outcome]:
    # Before the threads: binding a rule compiles its program.
    rules = {f.program: gate.bound_rule(root, f.program) for f in fixes}

    def one(n_fix: tuple[int, SilentFix]) -> Outcome:
        n, fix = n_fix
        tree = work / f"fix{n}" / "rust"
        shutil.copytree(
            scaffold.ROOT / "rust", tree, ignore=shutil.ignore_patterns("target")
        )
        crate = tree / fix.program.lower()
        apply(fix, crate / "src" / "lib.rs")
        scaffold.rustfmt([crate / "src" / "lib.rs"])  # as a translator leaves it
        spec = program.load(root, fix.program)
        verdict = gate.gate(
            spec,
            root,
            crate,
            work / f"fix{n}" / "gate",
            rules=rules[fix.program],
        )
        if "builds" in verdict.failed():
            # A fix that does not build says nothing about the gate.
            detail = next(c.detail for c in verdict.checks if c.name == "builds")
            raise RuntimeError(f"{fix.program}: {fix.fix} does not build: {detail}")
        done = Outcome(fix, verdict)
        how = (
            "caught by " + ", ".join(verdict.failed()) if done.caught else "NOT caught"
        )
        print(f"{fix.program}: {fix.fix}: {how}", flush=True)
        return done

    with ThreadPoolExecutor(JOBS) as pool:
        return list(pool.map(one, enumerate(fixes)))


def _cell(v: gate.Verdict, name: str) -> str:
    check = next((c for c in v.checks if c.name == name), None)
    if check is None:
        return "not run"
    if check.passed is None:
        return "n/a"
    return "passes" if check.passed else "**fails**"


def report(outcomes: list[Outcome]) -> str:
    caught = sum(o.caught for o in outcomes)
    out = [
        "# Silent fixes in the CardDemo ports",
        "",
        "Generated by `python -m cobcrab.bench carddemo` (X4); do not edit.",
        "",
        "Each row plants one well-meant change in a port that passes the gate:",
        "it fixes a defect of the original, which a faithful port must keep.",
        "Then the whole gate runs on it. Baseline: GnuCOBOL 3.2 on x86.",
        "",
        f"**{caught} of {len(outcomes)} silent fixes are caught.**",
        "",
        "| Program | The original | The silent fix | Goldens | Held out | Shadow"
        " | Rule inputs | Caught |",
        "| --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for o in outcomes:
        v = o.verdict
        out.append(
            f"| {o.fix.program} | {o.fix.defect} | {o.fix.fix} "
            f"| {_cell(v, 'goldens')} | {_cell(v, 'held out')} "
            f"| {_cell(v, 'shadow')} | {_cell(v, 'rule inputs')} "
            f"| {'yes' if o.caught else '**no**'} |"
        )
    out.append("")
    for o in outcomes:
        failing = [c for c in o.verdict.checks if c.passed is False]
        if not failing:
            continue
        out += [f"- {o.fix.program}, {o.fix.fix}:"]
        out += [f"  - {c.name}: {c.detail}" for c in failing]
    out.append("")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.bench", description=__doc__)
    parser.add_argument("estate", choices=["carddemo"])
    parser.add_argument("--work", type=Path, default=None)
    args = parser.parse_args(argv)
    with tempfile.TemporaryDirectory() as tmp:
        outcomes = run(scaffold.CARDDEMO, args.work or Path(tmp))
    DOC.parent.mkdir(parents=True, exist_ok=True)
    DOC.write_text(report(outcomes))
    print(f"wrote {DOC}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
