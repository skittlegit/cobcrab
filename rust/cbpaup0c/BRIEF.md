# CBPAUP0C: translation brief

Port `app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CBPAUP0C --out <here>`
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

Run in an IMS region, USING IO-PCB-MASK, PGM-PCB-MASK: see DL/I.

ACCEPTs from SYSIN: PRM-INFO. libcob reads a line of standard input per ACCEPT and MOVEs it to the item (a single space at the end of the input): `Sysin::open(files.sysin.as_deref())?.accept(item)`. The goldens give it as the `SYSIN` input; the gate's shadow run takes the JCL's in-stream data.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| PAUTSUM0 | PAUTSUM0 | segment | sequential | I-O | 100 | ACCNTID (0, 6) |  | PENDING-AUTH-SUMMARY |
| PAUTDTL1 | PAUTDTL1 | segment | dynamic | I-O | 206 | PAUT9CTS (0, 14) |  | PENDING-AUTH-DETAILS |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-VARIABLES | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:41 | WORKING-STORAGE | 93 | `s.ws_variables` |
| WS-IMS-VARIABLES | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:79 | WORKING-STORAGE | 13 | `s.ws_ims_variables` |
| PRM-INFO | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:98 | WORKING-STORAGE | 17 | `s.prm_info` |
| PENDING-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:116 | WORKING-STORAGE | 100 | `s.pending_auth_summary` |
| PENDING-AUTH-DETAILS | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:120 | WORKING-STORAGE | 200 | `s.pending_auth_details` |
| IO-PCB-MASK | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:128 | LINKAGE | 1 | `s.io_pcb_mask` |
| PGM-PCB-MASK | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:129 | LINKAGE | 1 | `s.pgm_pcb_mask` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| MAIN-PARA | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:136-182 | `main_para` |
| 1000-INITIALIZE | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:183-211 | `p1000_initialize` |
| 1000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:212-215 | `p1000_exit` |
| 2000-FIND-NEXT-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:216-242 | `p2000_find_next_auth_summary` |
| 2000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:243-247 | `p2000_exit` |
| 3000-FIND-NEXT-AUTH-DTL | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:248-272 | `p3000_find_next_auth_dtl` |
| 3000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:273-276 | `p3000_exit` |
| 4000-CHECK-IF-EXPIRED | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:277-298 | `p4000_check_if_expired` |
| 4000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:299-302 | `p4000_exit` |
| 5000-DELETE-AUTH-DTL | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:303-323 | `p5000_delete_auth_dtl` |
| 5000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:324-327 | `p5000_exit` |
| 6000-DELETE-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:328-347 | `p6000_delete_auth_summary` |
| 6000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:348-351 | `p6000_exit` |
| 9000-TAKE-CHECKPOINT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:352-372 | `p9000_take_checkpoint` |
| 9000-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:373-376 | `p9000_exit` |
| 9999-ABEND | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:377-384 | `p9999_abend` |
| 9999-EXIT | app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:385-386 | `p9999_exit` |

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
| 2 | DBPAUTP0 | AP | PGM-PCB-MASK |

- `CALL 'CBLTDLI' USING function pcb area ssa` is `self.ims.call(function, n,
  mask, area, Some(ssa))?`, each the item's own bytes, the mask the whole
  LINKAGE record of PCB `n`; an ISRT to a GSAM PCB has no SSA (`None`).
  Fill each mask with `self.ims.pcb(n, mask)` before the first statement.
- `EXEC DLI` is `self.ims.command(name, n, &[path], area)?`, `path` a
  `cobol_ims::Ssa`: `Ssa::all(segment)`, or `Ssa::of(segment, key)` with WHERE.
  It returns DIBSTAT. CHKP has PCB 0, no path and no area.
- `Err(code)` is an abend: `Stop::Abend(code)`. The model has backed out.
- The database is written when `Program` is dropped, whatever RETURN-CODE is.

| Command | Options |
| --- | --- |
| GN | `PCB=@0`, `SEGMENT='PAUTSUM0'`, `INTO=@2` |
| GNP | `PCB=@0`, `SEGMENT='PAUTDTL1'`, `INTO=@2` |
| DLET | `PCB=@0`, `SEGMENT='PAUTDTL1'`, `FROM=@2` |
| DLET | `PCB=@0`, `SEGMENT='PAUTSUM0'`, `FROM=@2` |
| CHKP | `ID=@0` |
