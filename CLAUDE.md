# CLAUDE.md: cobcrab

## What this is

A framework a company points at its COBOL estate: it assesses the code
(what to cut, how to convert, what is missing), pilots a small port to
measure whether Rust is better, generates a scaffold per program for an AI
agent to fill in, and gates the agent's output mechanically against the
original under GnuCOBOL. `STATUS.md` has the five steps and the task order.

## Where things are

| Path | What it is |
| --- | --- |
| `STATUS.md` | Every task, its state, and its result. Source of truth for project state. |
| `docs/tasks/<ID>.md` | One file per task: goal, approach, done-when, result. |
| `src/cobcrab/` | Python: `cobc.py` (GnuCOBOL runner), `goldens.py` (recorded reference cases), `copybook.py` (layouts), `records.py` (Rust record generator and CardDemo check), `estate.py` (scanner: COBOL, COPY, JCL, procs, IDCAMS, CSD), `listing.py` (cobc symbol and cross-reference listing), `assess.py` (the assessment report), `filestatus.py` (file status codes recorded from cobc), `program.py` (one program's records, files, paragraphs, PARM, blockers), `oracle.py` (any batch program run under cobc: stubs, routine models and their call log, PARM driver, SYSIN, KSDS loader and unloader), `scenarios.py` (input files generated from the layouts), `cover.py` (what the goldens run in the original under `cobc -ftraceall`; coverage-guided scenarios, comparison boundaries), `units.py` (unit classes of numeric items, from the estate's MOVEs, sums and comparisons), `scaffold.py` (per-program crate, probed start-of-run storage, unit types, brief, goldens, COVERAGE.md), `gate.py` (the checks a port must pass, shadow runs on estate data), `guide.py` (H6: each program's state and next step, from checks it ran; also MCP tools for an agent), `report.py` (H8: the estate's report, from the guide), `trial.py` (H7: the same agent with and without the guide, in a sandbox, scored on unseen inputs; paid sessions need `--send`), `trial_cics.py` (H10: the same for online programs, with a third arm and tester sessions), `tester.py` (X12: a second reader of an online program's COBOL writes sessions without seeing the port; the gate runs the port on them; paid sessions need `--send`), `pilot.py` (CBACT04C scenarios, differential check, goldens), `measure.py` (speed, memory, size of the port against the cobc build, output-gated), `bench.py` (silent fixes planted in the ports, run through the gate), `cics.py` (EXEC CICS translated to calls on the CICS model, lines kept; the region from the CSD, IDCAMS and BMS maps; the cobc build and its runs), `bms.py` (X11: the copybook of a map made from its BMS source), `sql.py` (X9: EXEC SQL translated to calls on the model of Db2, lines kept; the tables from the estate's DDL), `mq.py` (X17: what a session of a program with MQ is made of), `ims.py` (X18, X19: EXEC DLI translated to calls on the model of IMS, lines kept; the database and PCBs from the estate's DBDs, PSBs and JCL; IMS unloads read), `online.py` (an online program's sessions, exploration, goldens, scaffold files and gate), `web.py` (the demo page), `rules.py` (a regulation rule run on a port; needs COBOL Archaeologist, the rule engine, checked out next to this repository), `changes.py` (intended changes: the record, its approval, the patched baseline), `regulations.py` (H4: a document to a pack of rules; runs the rule engine's steps; only a person settles, corrects or approves). |
| `changes/<estate>/` | One record per intended change (`<PROGRAM>.json`) and its Rust side (`<PROGRAM>.port.diff`). A fix for a defect that breaks no rule has its COBOL patch here too (`<PROGRAM>.patch.json`, X15), a batch program's also the check that tells the defect in a run (`<PROGRAM>.check.py`, X16; the patch names its hash, so rerun the hash after formatting it). Since X21 an online program's patch can name such a check too, several of them since X22, `ends` says that the original never finishes some runs, and `<PROGRAM>.sessions.jsonl` holds sessions made for a fix. `tests/test_fixes.py` runs every one. `<PROGRAM>.keep.json` records a decision to keep a broken rule. Only a person decides; never run `cobcrab.changes approve` or `keep` on your own. |
| `testers/<estate>/` | X12 to X14: the sessions a second reader wrote, one file per program, without outcomes: the original decides each time. Not for whoever writes the port. |
| `docs/assess/` | Generated assessment reports (`carddemo.md`, `cbsa.md`); a test checks they are current. |
| `docs/gate/` | Generated cutover reports (`carddemo.md`, `cbsa.md`; needs cobc and cargo, so no test checks it is current). |
| `docs/bench/` | Generated silent-fix benchmark (`carddemo.md`; needs cobc and cargo). |
| `tests/data/estate/` | A small fixture estate for the assessment tests; its line numbers are asserted. |
| `rust/` | Cargo workspace: `cobol-decimal/` (numeric fields), `cobol-record/` (records, indexed and sequential files, EBCDIC, the runtime every port uses, and `functions.rs`: NUMVAL and the date functions as cobc computes them), `cbact04c/` (the pilot port, written by hand), and the ports written on their scaffolds: `cbtrn02c/` (R8), `cbact01c/`, `cbact02c/`, `cbact03c/`, `cbcus01c/`, `cbtrn03c/`, `cobswait/` (R9), and the online ones, `cosgn00c/` (X1) and `coactvwc/`, `cobil00c/`, `cocrdlic/`, `cocrdslc/`, `cocrdupc/`, `cotrn00c/`, `cotrn01c/`, `cousr00c/` to `cousr03c/` (X7), `coactupc/`, `coadm01c/`, `comen01c/`, `corpt00c/`, `cotrn02c/` and their date subprogram `csutldtc/` (X8), and those with Db2 tables, `cotrtlic/`, `cotrtupc/`, `copaus2c/` and the batch `cobtupdt/` (X9), those with MQ, `codate01/` and `coacct01/` (X17), and with IMS, the batch `paudbunl/`, `paudblod/`, `dbunldgs/` and `cbpaup0c/` (X18), the screens `copaus0c/` and `copaus1c/` (X19) and `copaua0c/`, which uses MQ too (X20). From IBM's CBSA (X10): `getcompy/`, `getscode/`, `abndproc/`, `inqacc/`, `inqacccu/`, `inqcust/`, `updacc/`, `updcust/`, `delacc/`, `delcus/`, `creacc/`, `dbcrfun/`, `xfrfun/`, and `cbsa/`, what those share; and (X11) the screens `bnkmenu/`, `bnk1cac/`, `bnk1cca/`, `bnk1ccs/`, `bnk1cra/`, `bnk1dac/`, `bnk1dcs/`, `bnk1tfn/`, `bnk1uac/`, `crecust/` with its child tasks `crdtagy1/` to `crdtagy5/`, and the batch loader `bankdata/`. `cobol-cics/` is the CICS model, linked into the cobc build of an online program and used by its port (`le.rs` models CEEDAYS, from IBM's documentation: nothing here can measure it; `mq.rs` models MQ, and `psb.rs` DL/I in a task, both from IBM's documentation only); `cobol-ims/` is the model of an IMS database, for batch programs and for `cobol-cics`, from IBM's documentation only; `cobol-sql/` is the model of Db2, used by both sides the same way and also written from IBM's documentation only; `cobol-wasm/` is `cobol-decimal` for the demo page. The ports of CardDemo are Apache-2.0, those of CBSA and `cbsa/` EPL-2.0, as derivatives; their goldens replay cobc runs. |
| `cics/` | The model's copybooks (`DFHEIBLK`, `DFHAID`, `DFHBMSCA`, and MQ's `CMQ*`), for the translated originals. |
| `sql/` | `SQLCA.cpy`, for the translated originals. |
| `ims/` | `DLZDIB.cpy`, the DL/I interface block, for the translated originals. |
| `web/` | The demo page (`index.html`; the module is built, not committed). |
| `routines/` | COBOL models of the estate's assembler routines (`COBDATFT.cbl`, `MVSWAIT.cbl`), citing the lines they model; the oracle links them in and each logs its calls. |
| `scripts/wsl.sh` | Runs any command in WSL with the venv and cargo on PATH. |
| `scripts/fetch_corpora.sh` | Fetches AWS CardDemo and IBM CBSA at their pins into `data/corpora/` (never vendored). |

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
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.goldens \
    --n 4000 --seed 1 --raw 1000 --edit 1000 --text 500 \
    --out rust/cobol-decimal/tests/goldens.jsonl
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.records carddemo
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.assess carddemo   # rewrites docs/assess/carddemo.md
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.pilot check       # port vs cobc, 1,011 scenarios
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.pilot goldens     # re-record rust/cbact04c goldens
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.filestatus        # re-record file status fixture
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.measure           # R5 measurement, about 4 minutes
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.units carddemo   # the estate's unit classes
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.scaffold new carddemo CBTRN02C --out <dir>
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.scaffold goldens carddemo CBTRN02C --out <dir>
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.scaffold check carddemo   # every batch program, about a minute
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.gate check carddemo CBACT04C --crate rust/cbact04c
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.gate check carddemo CBTRN02C --crate rust/cbtrn02c   # any port: rust/<program>
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.rules check carddemo CBTRN02C --crate rust/cbtrn02c   # its regulation rule
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.changes show changes/carddemo/CBTRN02C.json
python -m cobcrab.regulations            # H4: a document to a pack of rules; the Claude steps need `claude` on the PATH, so run them from Windows
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.guide next carddemo CBTRN02C --check   # its state and next step, after the gate
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.report carddemo   # rewrites docs/gate/carddemo.md, about 15 minutes alone, with TMPDIR on a disk (/tmp fills up); then rerun cobcrab.web
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.bench carddemo    # rewrites docs/bench/carddemo.md, about 3 minutes
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.web              # rewrites web/index.html, builds web/cobol_wasm.wasm
wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.scaffold goldens carddemo COSGN00C --out rust/cosgn00c   # online: sessions on the CICS model
wsl -d Ubuntu -- bash scripts/wsl.sh bash -c 'cd rust && cargo kani -p cobol-decimal -Z function-contracts -Z stubbing'   # X3's harnesses, one at a time (CBMC can take all of WSL's memory); only the four_digits contract proves
python -m cobcrab.tester run COUSR02C --send    # X12: a second reader's paid session, from Windows; keeps its sessions in testers/
bash scripts/fetch_corpora.sh
```

Run GnuCOBOL and cargo inside WSL; native Windows GnuCOBOL can hang. Pass
output paths relative to the repo: Git Bash rewrites `/tmp/...` arguments.
