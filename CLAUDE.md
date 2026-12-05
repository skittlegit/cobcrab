# CLAUDE.md: cobol2rust

## What this branch is

`main` is an experimental branch: a standalone project with no shared
history with `master`, which stays the default branch, frozen at COBOL
Archaeologist v2.0.0, and still deploys the old site. It is a framework a company points at its COBOL
estate: it assesses the code (what to cut, how to convert, what is missing),
pilots a small port to measure whether Rust is better, generates a scaffold
per program for an AI agent to fill in, and gates the agent's output
mechanically against the original under GnuCOBOL. `STATUS.md` has the five
steps and the task order.

## Where things are

| Path | What it is |
| --- | --- |
| `STATUS.md` | Every task, its state, and its result. Source of truth for project state. |
| `docs/tasks/<ID>.md` | One file per task: goal, approach, done-when, result. |
| `src/cobol2rust/` | Python: `cobc.py` (GnuCOBOL runner), `goldens.py` (recorded reference cases), `copybook.py` (layouts), `records.py` (Rust record generator and CardDemo check), `estate.py` (scanner: COBOL, COPY, JCL, procs, IDCAMS, CSD), `listing.py` (cobc symbol and cross-reference listing), `assess.py` (the assessment report), `filestatus.py` (file status codes recorded from cobc), `program.py` (one program's records, files, paragraphs, PARM, blockers), `oracle.py` (any batch program run under cobc: stubs, PARM driver, KSDS loader and unloader), `scaffold.py` (per-program crate, probed start-of-run storage, brief, generated scenarios and goldens), `pilot.py` (CBACT04C scenarios, differential check, goldens), `measure.py` (speed, memory, size of the port against the cobc build, output-gated). |
| `docs/assess/` | Generated assessment reports (`carddemo.md`); a test checks it is current. |
| `tests/data/estate/` | A small fixture estate for the assessment tests; its line numbers are asserted. |
| `rust/` | Cargo workspace: `cobol-decimal/` (numeric fields), `cobol-record/` (records, indexed and sequential files, EBCDIC, the runtime every port uses), `cbact04c/` (the pilot port; Apache-2.0 as a CardDemo derivative; its goldens replay cobc runs). |
| `scripts/wsl.sh` | Runs any command in WSL with the venv and cargo on PATH. |
| `scripts/fetch_corpora.sh` | Fetches AWS CardDemo at its pin into `data/corpora/` (never vendored). |

## Working rules

1. **One version of everything.** No `v2/`, `-old` or `sample` copies.
   Regenerating overwrites in place; git history is the archive.
2. **Tests first** for new behaviour. Before a commit: `pytest -q`,
   `ruff check .`, `ruff format --check .`, `cargo fmt --check`,
   `cargo clippy --all-targets -- -D warnings`, `cargo test` (all in WSL).
3. **Commit subjects start with the task ID**, e.g. `R2: copybook records`
   (`Plan:` for roadmap-only changes). Push straight to `main` with `git push -q`; no PRs.
   Update `STATUS.md` and the task file in the same commit.
4. **No ceremony.** No receipts, seals, sidecar hashes or evidence folders.
5. **No AI attribution** in commits, PRs or files.

## Correctness rules (non-negotiable)

- **GnuCOBOL is the behaviour oracle.** 3.2.0 with `-std=ibm` is the version
  of record. A Rust port is correct only where it reproduces the GnuCOBOL
  build's output; numbers come from the real toolchain, never a simulation.
- **Correctness is decided mechanically.** Claude writes the translations on
  this branch, so no model judges them: cobc differential runs, cargo tests,
  byte round-trips and (later) Kani proofs decide. Never relax a check to
  make it pass; record the failure in the task file instead.
- **Report the baseline honestly.** GnuCOBOL on x86 is not IBM Enterprise
  COBOL on z/OS; any speed or cost claim says which it measured.
- **Line fidelity.** Anything that points at COBOL source points at the
  original file and line.

## Who does what

Claude does all the work on this branch: code, translations, analysis. No
other model (no Luna, no Codex) is called.

## Commands

```bash
wsl -d Ubuntu -- bash scripts/wsl.sh python -m pytest -q
wsl -d Ubuntu -- bash scripts/wsl.sh cargo test --manifest-path rust/Cargo.toml
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.goldens \
    --n 4000 --seed 1 --out rust/cobol-decimal/tests/goldens.jsonl
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.records carddemo
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.assess carddemo   # rewrites docs/assess/carddemo.md
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.pilot check       # port vs cobc, 1,011 scenarios
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.pilot goldens     # re-record rust/cbact04c goldens
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.filestatus        # re-record file status fixture
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.measure           # R5 measurement, about 4 minutes
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.scaffold new carddemo CBTRN02C --out <dir>
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.scaffold goldens carddemo CBTRN02C --out <dir>
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.scaffold check carddemo   # every batch program, about 30 s
bash scripts/fetch_corpora.sh
```

Run GnuCOBOL and cargo inside WSL; native Windows GnuCOBOL can hang. Pass
output paths relative to the repo: Git Bash rewrites `/tmp/...` arguments.
