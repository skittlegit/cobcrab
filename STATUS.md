# Status

## The product

A framework a company points at its COBOL estate. Agents do the
translating; the framework decides what to translate, hands each agent a
scaffold, and proves the result behaves like the original:

1. **Assess**: inventory the estate. Say what can be cut (dead programs,
   paragraphs, copybooks, fields), how each program can be converted, and
   what is missing before it can be (copybooks, test data, runtime support).
2. **Pilot**: port a small, representative part, verify it against the
   original, and measure whether Rust is actually better for this estate.
3. **Scaffold**: per program, a Rust crate with record types, exact COBOL
   arithmetic, stubs carrying the COBOL source, recorded fixtures and an
   agent brief.
4. **Gate**: mechanical checks on whatever the agent wrote: builds,
   differential tests against the original under GnuCOBOL, shadow runs on
   real data, coverage, performance budget.
5. **Report**: per program ready, blocked (and why), or cut; the measured
   gains, with the baseline stated.

## Tasks

Tasks run in this order; each depends on the ones before it unless noted.

| ID | Task | Step | State | Result |
| --- | --- | --- | --- | --- |
| R1 | `cobol-decimal`: COBOL numeric fields in Rust | 3 | done | Matches GnuCOBOL 3.2.0 on 44,000/44,000 recorded MOVE/COMPUTE cases (20,000 held out). [R1](docs/tasks/R1.md) |
| R2 | Copybook records: Rust record types that round-trip CardDemo data files byte for byte | 3 | done | 22 CardDemo data files (ASCII and EBCDIC, 5-view EXPORT included): 26,465 of 26,468 items read identically to cobc, and every record round-trips. The 3 that differ are LOW-VALUES numeric items, a recorded difference. Found that plain `cobc -std=ibm` silently misreads CardDemo's sign convention. [R2](docs/tasks/R2.md) |
| R3 | `assess`: inventory, cut list, conversion routes and gaps for an estate, run on CardDemo | 1 | done | CardDemo: 44 programs routed (11 scaffold, 32 blocked, 1 cut), plus dead copybooks, paragraphs, data and procs; data lineage through IDCAMS/SORT/CSD to the copybook each file is read with; R2's sign and LOW-VALUES findings found again from the data; a NEXT SENTENCE loop exit in CBTRN03C:177. Scanner agrees with cobc's cross-reference on all 15 compiled programs. Pilot: CBACT04C. [R3](docs/tasks/R3.md), [report](docs/assess/carddemo.md) |
| R4 | Pilot port of CBACT04C (interest calculator), checked against cobc output | 2 | done | Port equals the GnuCOBOL build (stdout, exit code, TRANSACT, ACCTFILE, byte for byte) on 1,011 of 1,011 scenarios: CardDemo's data, 10 path scenarios, 1,000 random estates. Indexed and sequential files in `cobol-record` with status codes recorded from cobc. Plausible translation mistakes (ROUNDED, space padding, "fixing" a defect) each change 32–40 of 51 scenarios. Found: the last account is never updated (line 219 is unreachable), and every CardDemo account falls back to the DEFAULT rate. [R4](docs/tasks/R4.md) |
| R5 | Pilot measurement: speed, memory, size of the port against the GnuCOBOL build | 2 | done | Output gated byte-equal at every scale. From 100× to 10,000× CardDemo's size (1M balances) the port is within 3–12% of GnuCOBOL's CPU time: a draw. It starts 6× faster on small jobs and ships as one 0.7 MiB binary instead of 4.8 MiB of shared libraries, but peaks at 710 MiB against 7 MiB at 10,000× (in-memory indexed files, X6). Measuring found an O(n²) alternate-key lookup (34× slower at 1,000×) and moved `cobol-decimal` onto 256-bit integers (3.1× faster, re-checked on 84,000 cobc cases). Its arithmetic is still 1.9× slower than libcob's. Baseline is GnuCOBOL on x86, not z/OS. [R5](docs/tasks/R5.md) |
| R6 | `scaffold`: generate the per-program crate and agent brief (generalises R4) | 3 | done | All 14 CardDemo batch programs get a crate that builds, is rustfmt- and clippy-clean, and starts its storage from bytes probed under cobc: every layout's length equals cobc's. The 7 the oracle runs have goldens: 197 recorded runs. The other 7 say why in their briefs; cobc itself rejects 3 originals (a RECORD KEY outside its FD in CBEXPORT/CBIMPORT, tabs in CUSTREC.cpy). The R4 port passes the generic CBACT04C goldens, and an untranslated scaffold fails them. The pilot now runs on the same generic oracle. Generated scenarios are shallow on deep paths (CBACT04C completes in 1 of 29). [R6](docs/tasks/R6.md) |
| R7 | `gate`: differential fixtures, shadow runner, coverage (and scenarios added until every reachable paragraph runs), perf budget, cutover report | 4–5 | done | Coverage of the original from cobc's statement trace; scenarios explored AFL-style, with mutations that build each lookup's key the way the program does. Goldens now enter every reachable paragraph of all 7 runnable programs (245 goldens, was 197). Of 8 plausible mistakes planted in the CBACT04C port, R6's goldens miss one (the COBOL defect silently fixed); R7's catch all 8. The gate (builds, goldens, held-out scenarios, shadow run on the estate's data, coverage, CPU and memory budget) passes the R4 port, and fails that mutant on held-out scenarios. CardDemo's own data does not catch it. Cutover report: 1 ready, 5 to translate, 37 blocked, 1 cut. [R7](docs/tasks/R7.md), [report](docs/gate/carddemo.md) |
| R8 | End to end on a second program with no hand edits to the scaffold or gates | 1–5 | done | CBTRN02C (daily posting, 27 paragraphs, 6 files) ported on its scaffold with no generated file edited; the gate passes it (held-out scenarios, CardDemo's data, 0.47× cobc's CPU). Five framework gaps found and fixed in the framework: mutable record areas, INITIALIZE, comparison boundaries (goldens could not tell `<` from `<=`), MOVE of non-digit bytes (cobc copies them; `move_display` matches cobc on 2,000 recorded cases), READ INTO a shorter record. Of 9 planted mistakes the goldens catch 7, up from 6; the 2 left are a computed-value boundary and a change no byte shows. Cutover: 2 ready, 4 to translate. [R8](docs/tasks/R8.md) |
| R9 | Estate run: every CardDemo batch program through assess → scaffold → translate → gate | 1–5 | done | Every batch program the oracle can run is ported on its scaffold and through the gate: 8 ready (CBACT01C, CBACT02C, CBACT03C, CBCUS01C, CBTRN03C, COBSWAIT added), none left to translate, 35 blocked, 1 cut. Seven framework gaps fixed and tested: numeric-edited MOVEs (2,000 recorded cases), variable-length records, COBOL models of the assembler routines with a call log the goldens compare, SYSIN, the alphanumeric-to-numeric MOVE (1,000 cases), INITIALIZE under `-fsign=EBCDIC` (cobc writes no overpunch; found by CBACT01C's goldens), and blocker reasons. The goldens caught the one translation mistake (CBACT03C). What is left needs z/OS control blocks (CBSTM03A), CICS, IMS or DB2, or is defective as written (CBEXPORT/CBIMPORT). [R9](docs/tasks/R9.md), [report](docs/gate/carddemo.md) |

## Later (optional, not on the critical path)

| ID | Task | State | Result |
| --- | --- | --- | --- |
| X1 | CICS online programs: interpreter or service stubs, cross-checked against cobc first | todo |  |
| X2 | Unit types (`Days`, `Money`, `RatePct`) in scaffolds, rejecting unit mix-ups at compile time | done | `cobcrab.units` infers classes from the estate's MOVEs, sums and comparisons (products make new units): 174 in CardDemo, money one class of 39 items across 11 programs, the cash credit limit its own. Each class is a generated type with typed accessors; CBTRN02C uses them and still passes the gate. Of 5 cross-class mix-ups planted in CBTRN02C the types reject all 5 at compile time; the goldens miss one (credit check against the cash limit), which the held-out and shadow runs catch. Classes say what the code does, not what it means; MOVEs stay untyped. [X2](docs/tasks/X2.md) |
| X3 | Kani proofs that a translated slice equals a reference for all inputs | done (failed) | Harnesses for CBACT04C's interest and CBTRN02C's credit check against an integer reference, checked on boundaries and 10,000 samples under `cargo test`. Kani does not finish the CBACT04C proof: 45 minutes, timed out in CBMC on `num-bigint`'s conversion loops (formatting already stubbed; before that, 30+ minutes in `Debug` alone). The reference codec's own round-trip proof does not finish in 20 minutes either, so nothing is proven for all inputs. A fixed-width `i128` path in `cobol-decimal` is what proofs would need. [X3](docs/tasks/X3.md) |
| X4 | Translation benchmark: does an agent carry bugs over or silently change behaviour? | todo |  |
| X5 | WASM demo of the crate and an assessment report | todo |  |
| X6 | Disk-backed indexed files in `cobol-record`: a key index in memory, records read and rewritten in place, so memory no longer grows with file size (R5: 710 MiB at 10,000×) | done | Records stay on disk; a flat sorted key array is the index. At 10,000× the pilot port peaks at 57 MiB (R5: 710; GnuCOBOL: 7) and runs at 1.69× GnuCOBOL's speed (R5: 1.06×), outputs byte-equal; 1.5–1.7× from 100× up. Memory still grows with the keys, 19–27 bytes per record here. Baseline GnuCOBOL with BDB on x86, not z/OS. [X6](docs/tasks/X6.md) |
