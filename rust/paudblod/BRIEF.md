# PAUDBLOD: translation brief

Port `app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> PAUDBLOD --out <here>`
  and `... goldens ...`.
- Numbers go through `cobol_record::cobol_decimal` (`Field`, `compute`,
  `Store`), never floats. MOVE and arithmetic truncate high-order digits
  unless the source says ROUNDED or ON SIZE ERROR.
- A MOVE between numeric DISPLAY items copies bytes, whatever they hold:
  `target.move_x(&mut source.y_stored())` (and put a signed source back
  with `set_y_stored` when the pictures differ). Reading a value
  (`x()`, a `Field`) is for arithmetic and comparisons only.
- Arithmetic and comparisons on numeric items go through their unit
  classes (`src/generated/units.rs`): `x_unit()`, `set_x_unit()` and
  `cobol_record::units::Unit` (`add`, `subtract`, `compare`). A class
  is what the estate's code adds, compares or moves together; mixing
  two does not compile. A product or quotient (COMPUTE with `*`, `/`)
  uses the fields, `.0`.
- INITIALIZE of a record is its `initialize()`; READ into an FD area
  is `file.read(record.as_bytes_mut())`.
- Files go through `cobol_record::files`; status codes are GnuCOBOL's.
- DISPLAY writes through `self.display`; FUNCTION CURRENT-DATE is
  `self.clock.now()`; CALL 'CEE3ABD' is `Err(Stop::Abend(code))`.
- A MOVE of an alphanumeric item to a numeric one is
  `cobol_record::cobol_decimal::move_alphanumeric(bytes, &mut field)`.
- Done when `cargo test`, `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check` pass. Never weaken a test to pass it; if the
  port cannot match, say where and why.

## Can the oracle run it

Yes: `tests/goldens.jsonl` holds its recorded runs. `COVERAGE.md` says which paragraphs and statements of the original they run; no golden checks the statements it lists, so translate those with extra care. Passing the goldens is not the end: `cobcrab.gate` also runs the port on scenarios it has never seen and on the estate's own data.

## Hazards

None found.

## Interface

Run in an IMS region, USING IO-PCB-MASK, PAUTBPCB: see DL/I.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| INFILE1 | INFILE1 | sequential | sequential | INPUT | 100 |  | WS-INFIL1-STATUS |  |
| INFILE2 | INFILE2 | sequential | sequential | INPUT | 206 |  | WS-INFIL2-STATUS |  |
| PAUTSUM0 | PAUTSUM0 | segment | random | I-O | 100 | ACCNTID (0, 6) |  | PENDING-AUTH-SUMMARY |
| PAUTDTL1 | PAUTDTL1 | segment | dynamic | I-O | 206 | PAUT9CTS (0, 14) |  | PENDING-AUTH-DETAILS |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| INFIL1-REC | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:44 | FILE | 100 | `s.infil1_rec` |
| INFIL2-REC | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:46 | FILE | 206 | `s.infil2_rec` |
| WS-VARIABLES | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:53 | WORKING-STORAGE | 100 | `s.ws_variables` |
| WS-IMS-VARIABLES | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:94 | WORKING-STORAGE | 3 | `s.ws_ims_variables` |
| ROOT-QUAL-SSA | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:113 | WORKING-STORAGE | 26 | `s.root_qual_ssa` |
| ROOT-UNQUAL-SSA | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:121 | WORKING-STORAGE | 9 | `s.root_unqual_ssa` |
| CHILD-UNQUAL-SSA | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:125 | WORKING-STORAGE | 9 | `s.child_unqual_ssa` |
| PRM-INFO | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:129 | WORKING-STORAGE | 17 | `s.prm_info` |
| FUNC-CODES | app-authorization-ims-db2-mq/cpy/IMSFUNCS.cpy:17 | WORKING-STORAGE | 40 | `s.func_codes` |
| PENDING-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:148 | WORKING-STORAGE | 100 | `s.pending_auth_summary` |
| PENDING-AUTH-DETAILS | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:152 | WORKING-STORAGE | 200 | `s.pending_auth_details` |
| IO-PCB-MASK | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:160 | LINKAGE | 1 | `s.io_pcb_mask` |
| PAUTBPCB | app-authorization-ims-db2-mq/cpy/PAUTBPCB.CPY:17 | LINKAGE | 291 | `s.pautbpcb` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| MAIN-PARA | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:169-189 | `main_para` |
| 1000-INITIALIZE | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:190-217 | `p1000_initialize` |
| 1000-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:218-221 | `p1000_exit` |
| 2000-READ-ROOT-SEG-FILE | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:222-237 | `p2000_read_root_seg_file` |
| 2000-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:239-240 | `p2000_exit` |
| 2100-INSERT-ROOT-SEG | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:242-263 | `p2100_insert_root_seg` |
| 2100-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:264-268 | `p2100_exit` |
| 3000-READ-CHILD-SEG-FILE | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:269-289 | `p3000_read_child_seg_file` |
| 3000-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:290-291 | `p3000_exit` |
| 3100-INSERT-CHILD-SEG | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:292-314 | `p3100_insert_child_seg` |
| 3100-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:315-317 | `p3100_exit` |
| 3200-INSERT-IMS-CALL | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:318-336 | `p3200_insert_ims_call` |
| 3200-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:338-340 | `p3200_exit` |
| 4000-FILE-CLOSE | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:341-356 | `p4000_file_close` |
| 4000-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:357-359 | `p4000_exit` |
| 9999-ABEND | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:360-367 | `p9999_abend` |
| 9999-EXIT | app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:368-369 | `p9999_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## DL/I

The original's DL/I runs on `cobol-ims`, a model of IMS that says what of it is
there; the port runs on the same one, `self.ims`. The JCL runs it in a
BMP region with the PSB PSBPAUTB. Its PCBs, by number:

| PCB | Database | PROCOPT | The program's |
| ---: | --- | --- | --- |
| 1 | the I/O PCB |  | IO-PCB-MASK |
| 2 | DBPAUTP0 | AP | PAUTBPCB |

- `CALL 'CBLTDLI' USING function pcb area ssa` is `self.ims.call(function, n,
  mask, area, Some(ssa))?`, each the item's own bytes, the mask the whole
  LINKAGE record of PCB `n`; an ISRT to a GSAM PCB has no SSA (`None`).
  Fill each mask with `self.ims.pcb(n, mask)` before the first statement.
- `EXEC DLI` is `self.ims.command(name, n, &[path], area)?`, `path` a
  `cobol_ims::Ssa`: `Ssa::all(segment)`, or `Ssa::of(segment, key)` with WHERE.
  It returns DIBSTAT. CHKP has PCB 0, no path and no area.
- `Err(code)` is an abend: `Stop::Abend(code)`. The model has backed out.
- The database is written when `Program` is dropped, whatever RETURN-CODE is.
