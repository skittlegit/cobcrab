# CLAUDE.md: cobol2rust

## What this branch is

`main` is a standalone project with no shared history with `master` (which
holds COBOL Archaeologist up to v2.0.0). It builds the scaffolds and the
mechanical gates for moving COBOL batch programs to Rust. Banks will use some
AI to translate; this project checks every translated unit against the
original program's behaviour under GnuCOBOL, and it makes Rust ports
practical (`cobol-decimal` reproduces GnuCOBOL arithmetic exactly).

## Where things are

| Path | What it is |
| --- | --- |
| `STATUS.md` | Every task, its state, and its result. Source of truth for project state. |
| `docs/tasks/<ID>.md` | One file per task: goal, approach, done-when, result. |
| `src/cobol2rust/` | Python: `cobc.py` (GnuCOBOL runner), `goldens.py` (recorded reference cases). |
| `rust/` | Cargo workspace; `cobol-decimal/` is the numeric-field crate. |
| `scripts/wsl.sh` | Runs any command in WSL with the venv and cargo on PATH. |
| `scripts/fetch_corpora.sh` | Fetches AWS CardDemo at its pin into `data/corpora/` (never vendored). |

## Working rules

1. **One version of everything.** No `v2/`, `-old` or `sample` copies.
   Regenerating overwrites in place; git history is the archive.
2. **Tests first** for new behaviour. Before a commit: `pytest -q`,
   `ruff check .`, `ruff format --check .`, `cargo fmt --check`,
   `cargo clippy --all-targets -- -D warnings`, `cargo test` (all in WSL).
3. **Commit subjects start with the task ID**, e.g. `R2: copybook records`.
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
bash scripts/fetch_corpora.sh
```

Run GnuCOBOL and cargo inside WSL; native Windows GnuCOBOL can hang. Pass
output paths relative to the repo: Git Bash rewrites `/tmp/...` arguments.
