# CBACT01C: translation brief

Port `cbl/CBACT01C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CBACT01C --out <here>`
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

No PARM and no USING.

CALLs: CEE3ABD, COBDATFT.

COBDATFT is not COBOL. The oracle runs a COBOL model of it (`routines/COBDATFT.cbl`, which cites the original it models), and the model logs each call: `COBDATFT|` and its arguments' bytes in hex, a line per call, in `CALLS`. The goldens compare that log like an output file. Translate the routine from its model into the port, and log each call before it runs with `CallLog::new(files.calls.clone()).log(...)`, which does nothing outside the gate.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ACCTFILE-FILE | ACCTFILE | indexed | sequential | INPUT | 300 | FD-ACCT-ID (0, 11) | ACCTFILE-STATUS | ACCOUNT-RECORD |
| OUT-FILE | OUTFILE | sequential | sequential | OUTPUT | 107 |  | OUTFILE-STATUS |  |
| ARRY-FILE | ARRYFILE | sequential | sequential | OUTPUT | 110 |  | ARRYFILE-STATUS |  |
| VBRC-FILE | VBRCFILE | sequential | sequential | OUTPUT | 80 |  | VBRCFILE-STATUS |  |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| FD-ACCTFILE-REC | cbl/CBACT01C.cbl:53 | FILE | 300 | `s.fd_acctfile_rec` |
| OUT-ACCT-REC | cbl/CBACT01C.cbl:57 | FILE | 107 | `s.out_acct_rec` |
| ARR-ARRAY-REC | cbl/CBACT01C.cbl:72 | FILE | 110 | `s.arr_array_rec` |
| VBR-REC | cbl/CBACT01C.cbl:85 | FILE | 80 | `s.vbr_rec` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| CODATECN-REC | cpy/CODATECN.cpy:17 | WORKING-STORAGE | 80 | `s.codatecn_rec` (raw: CODATECN-1MM is defined twice in CODATECN-REC) |
| ACCTFILE-STATUS | cbl/CBACT01C.cbl:91 | WORKING-STORAGE | 2 | `s.acctfile_status` |
| OUTFILE-STATUS | cbl/CBACT01C.cbl:94 | WORKING-STORAGE | 2 | `s.outfile_status` |
| ARRYFILE-STATUS | cbl/CBACT01C.cbl:97 | WORKING-STORAGE | 2 | `s.arryfile_status` |
| VBRCFILE-STATUS | cbl/CBACT01C.cbl:100 | WORKING-STORAGE | 2 | `s.vbrcfile_status` |
| IO-STATUS | cbl/CBACT01C.cbl:104 | WORKING-STORAGE | 2 | `s.io_status` |
| TWO-BYTES-BINARY | cbl/CBACT01C.cbl:107 | WORKING-STORAGE | 2 | `s.two_bytes_binary` |
| TWO-BYTES-ALPHA | cbl/CBACT01C.cbl:108 | WORKING-STORAGE | 2 | `s.two_bytes_alpha()`, a view of `two_bytes_binary` |
| IO-STATUS-04 | cbl/CBACT01C.cbl:111 | WORKING-STORAGE | 4 | `s.io_status_04` |
| APPL-RESULT | cbl/CBACT01C.cbl:115 | WORKING-STORAGE | 4 | `s.appl_result` |
| END-OF-FILE | cbl/CBACT01C.cbl:119 | WORKING-STORAGE | 1 | `s.end_of_file` |
| ABCODE | cbl/CBACT01C.cbl:120 | WORKING-STORAGE | 4 | `s.abcode` |
| TIMING | cbl/CBACT01C.cbl:121 | WORKING-STORAGE | 4 | `s.timing` |
| WS-RECD-LEN | cbl/CBACT01C.cbl:122 | WORKING-STORAGE | 4 | `s.ws_recd_len` |
| VBRC-REC1 | cbl/CBACT01C.cbl:123 | WORKING-STORAGE | 12 | `s.vbrc_rec1` |
| VBRC-REC2 | cbl/CBACT01C.cbl:126 | WORKING-STORAGE | 39 | `s.vbrc_rec2` |
| WS-ACCT-REISSUE-DATE | cbl/CBACT01C.cbl:131 | WORKING-STORAGE | 10 | `s.ws_acct_reissue_date` |
| WS-REISSUE-DATE | cbl/CBACT01C.cbl:137 | WORKING-STORAGE | 10 | `s.ws_reissue_date()`, a view of `ws_acct_reissue_date` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| (start) | cbl/CBACT01C.cbl:141-164 | `start` |
| 1000-ACCTFILE-GET-NEXT | cbl/CBACT01C.cbl:165-199 | `p1000_acctfile_get_next` |
| 1100-DISPLAY-ACCT-RECORD | cbl/CBACT01C.cbl:200-214 | `p1100_display_acct_record` |
| 1300-POPUL-ACCT-RECORD | cbl/CBACT01C.cbl:215-241 | `p1300_popul_acct_record` |
| 1350-WRITE-ACCT-RECORD | cbl/CBACT01C.cbl:242-252 | `p1350_write_acct_record` |
| 1400-POPUL-ARRAY-RECORD | cbl/CBACT01C.cbl:253-262 | `p1400_popul_array_record` |
| 1450-WRITE-ARRY-RECORD | cbl/CBACT01C.cbl:263-275 | `p1450_write_arry_record` |
| 1500-POPUL-VBRC-RECORD | cbl/CBACT01C.cbl:276-286 | `p1500_popul_vbrc_record` |
| 1550-WRITE-VB1-RECORD | cbl/CBACT01C.cbl:287-301 | `p1550_write_vb1_record` |
| 1575-WRITE-VB2-RECORD | cbl/CBACT01C.cbl:302-316 | `p1575_write_vb2_record` |
| 0000-ACCTFILE-OPEN | cbl/CBACT01C.cbl:317-333 | `p0000_acctfile_open` |
| 2000-OUTFILE-OPEN | cbl/CBACT01C.cbl:334-351 | `p2000_outfile_open` |
| 3000-ARRFILE-OPEN | cbl/CBACT01C.cbl:352-369 | `p3000_arrfile_open` |
| 4000-VBRFILE-OPEN | cbl/CBACT01C.cbl:370-387 | `p4000_vbrfile_open` |
| 9000-ACCTFILE-CLOSE | cbl/CBACT01C.cbl:388-404 | `p9000_acctfile_close` |
| 9999-ABEND-PROGRAM | cbl/CBACT01C.cbl:406-412 | `p9999_abend_program` |
| 9910-DISPLAY-IO-STATUS | cbl/CBACT01C.cbl:413-430 | `p9910_display_io_status` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
