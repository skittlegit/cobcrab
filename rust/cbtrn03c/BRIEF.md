# CBTRN03C: translation brief

Port `cbl/CBTRN03C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CBTRN03C --out <here>`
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

- NEXT SENTENCE at cbl/CBTRN03C.cbl:177: inside an inline PERFORM: control leaves the loop (continues after the period at line 206), not at the next iteration
- edited pictures at cpy/CVTRA07Y.cpy:30: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy/CVTRA07Y.cpy:54: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy/CVTRA07Y.cpy:60: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy/CVTRA07Y.cpy:66: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

CALLs: CEE3ABD.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TRANSACT-FILE | TRANFILE | sequential | sequential | INPUT | 350 |  | TRANFILE-STATUS | TRAN-RECORD |
| XREF-FILE | CARDXREF | indexed | random | INPUT | 50 | FD-XREF-CARD-NUM (0, 16) | CARDXREF-STATUS | CARD-XREF-RECORD |
| TRANTYPE-FILE | TRANTYPE | indexed | random | INPUT | 60 | FD-TRAN-TYPE (0, 2) | TRANTYPE-STATUS | TRAN-TYPE-RECORD |
| TRANCATG-FILE | TRANCATG | indexed | random | INPUT | 60 | FD-TRAN-CAT-KEY (0, 6) | TRANCATG-STATUS | TRAN-CAT-RECORD |
| REPORT-FILE | TRANREPT | sequential | sequential | OUTPUT | 133 |  | TRANREPT-STATUS |  |
| DATE-PARMS-FILE | DATEPARM | sequential | sequential | INPUT | 80 |  | DATEPARM-STATUS | WS-DATEPARM-RECORD |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| FD-TRANFILE-REC | cbl/CBTRN03C.cbl:62 | FILE | 350 | `s.fd_tranfile_rec` |
| FD-CARDXREF-REC | cbl/CBTRN03C.cbl:68 | FILE | 50 | `s.fd_cardxref_rec` |
| FD-TRANTYPE-REC | cbl/CBTRN03C.cbl:73 | FILE | 60 | `s.fd_trantype_rec` |
| FD-TRAN-CAT-RECORD | cbl/CBTRN03C.cbl:78 | FILE | 60 | `s.fd_tran_cat_record` |
| FD-REPTFILE-REC | cbl/CBTRN03C.cbl:85 | FILE | 133 | `s.fd_reptfile_rec` |
| FD-DATEPARM-REC | cbl/CBTRN03C.cbl:88 | FILE | 80 | `s.fd_dateparm_rec` |
| TRAN-RECORD | cpy/CVTRA05Y.cpy:4 | WORKING-STORAGE | 350 | `s.tran_record` |
| TRANFILE-STATUS | cbl/CBTRN03C.cbl:94 | WORKING-STORAGE | 2 | `s.tranfile_status` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| CARDXREF-STATUS | cbl/CBTRN03C.cbl:99 | WORKING-STORAGE | 2 | `s.cardxref_status` |
| TRAN-TYPE-RECORD | cpy/CVTRA03Y.cpy:4 | WORKING-STORAGE | 60 | `s.tran_type_record` |
| TRANTYPE-STATUS | cbl/CBTRN03C.cbl:104 | WORKING-STORAGE | 2 | `s.trantype_status` |
| TRAN-CAT-RECORD | cpy/CVTRA04Y.cpy:4 | WORKING-STORAGE | 60 | `s.tran_cat_record` |
| TRANCATG-STATUS | cbl/CBTRN03C.cbl:109 | WORKING-STORAGE | 2 | `s.trancatg_status` |
| REPORT-NAME-HEADER | cpy/CVTRA07Y.cpy:4 | WORKING-STORAGE | 115 | `s.report_name_header` |
| TRANSACTION-DETAIL-REPORT | cpy/CVTRA07Y.cpy:15 | WORKING-STORAGE | 114 | `s.transaction_detail_report` |
| TRANSACTION-HEADER-1 | cpy/CVTRA07Y.cpy:33 | WORKING-STORAGE | 114 | `s.transaction_header_1` |
| TRANSACTION-HEADER-2 | cpy/CVTRA07Y.cpy:48 | WORKING-STORAGE | 133 | `s.transaction_header_2` |
| REPORT-PAGE-TOTALS | cpy/CVTRA07Y.cpy:50 | WORKING-STORAGE | 112 | `s.report_page_totals` |
| REPORT-ACCOUNT-TOTALS | cpy/CVTRA07Y.cpy:56 | WORKING-STORAGE | 112 | `s.report_account_totals` |
| REPORT-GRAND-TOTALS | cpy/CVTRA07Y.cpy:62 | WORKING-STORAGE | 112 | `s.report_grand_totals` |
| TRANREPT-STATUS | cbl/CBTRN03C.cbl:114 | WORKING-STORAGE | 2 | `s.tranrept_status` |
| DATEPARM-STATUS | cbl/CBTRN03C.cbl:118 | WORKING-STORAGE | 2 | `s.dateparm_status` |
| WS-DATEPARM-RECORD | cbl/CBTRN03C.cbl:122 | WORKING-STORAGE | 21 | `s.ws_dateparm_record` |
| WS-REPORT-VARS | cbl/CBTRN03C.cbl:127 | WORKING-STORAGE | 190 | `s.ws_report_vars` |
| IO-STATUS | cbl/CBTRN03C.cbl:139 | WORKING-STORAGE | 2 | `s.io_status` |
| TWO-BYTES-BINARY | cbl/CBTRN03C.cbl:142 | WORKING-STORAGE | 2 | `s.two_bytes_binary` |
| TWO-BYTES-ALPHA | cbl/CBTRN03C.cbl:143 | WORKING-STORAGE | 2 | `s.two_bytes_alpha()`, a view of `two_bytes_binary` |
| IO-STATUS-04 | cbl/CBTRN03C.cbl:146 | WORKING-STORAGE | 4 | `s.io_status_04` |
| APPL-RESULT | cbl/CBTRN03C.cbl:150 | WORKING-STORAGE | 4 | `s.appl_result` |
| END-OF-FILE | cbl/CBTRN03C.cbl:154 | WORKING-STORAGE | 1 | `s.end_of_file` |
| ABCODE | cbl/CBTRN03C.cbl:155 | WORKING-STORAGE | 4 | `s.abcode` |
| TIMING | cbl/CBTRN03C.cbl:156 | WORKING-STORAGE | 4 | `s.timing` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| (start) | cbl/CBTRN03C.cbl:160-219 | `start` |
| 0550-DATEPARM-READ | cbl/CBTRN03C.cbl:220-247 | `p0550_dateparm_read` |
| 1000-TRANFILE-GET-NEXT | cbl/CBTRN03C.cbl:248-273 | `p1000_tranfile_get_next` |
| 1100-WRITE-TRANSACTION-REPORT | cbl/CBTRN03C.cbl:274-292 | `p1100_write_transaction_report` |
| 1110-WRITE-PAGE-TOTALS | cbl/CBTRN03C.cbl:293-305 | `p1110_write_page_totals` |
| 1120-WRITE-ACCOUNT-TOTALS | cbl/CBTRN03C.cbl:306-317 | `p1120_write_account_totals` |
| 1110-WRITE-GRAND-TOTALS | cbl/CBTRN03C.cbl:318-323 | `p1110_write_grand_totals` |
| 1120-WRITE-HEADERS | cbl/CBTRN03C.cbl:324-342 | `p1120_write_headers` |
| 1111-WRITE-REPORT-REC | cbl/CBTRN03C.cbl:343-359 | `p1111_write_report_rec` |
| 1120-WRITE-DETAIL | cbl/CBTRN03C.cbl:361-375 | `p1120_write_detail` |
| 0000-TRANFILE-OPEN | cbl/CBTRN03C.cbl:376-393 | `p0000_tranfile_open` |
| 0100-REPTFILE-OPEN | cbl/CBTRN03C.cbl:394-411 | `p0100_reptfile_open` |
| 0200-CARDXREF-OPEN | cbl/CBTRN03C.cbl:412-429 | `p0200_cardxref_open` |
| 0300-TRANTYPE-OPEN | cbl/CBTRN03C.cbl:430-447 | `p0300_trantype_open` |
| 0400-TRANCATG-OPEN | cbl/CBTRN03C.cbl:448-465 | `p0400_trancatg_open` |
| 0500-DATEPARM-OPEN | cbl/CBTRN03C.cbl:466-483 | `p0500_dateparm_open` |
| 1500-A-LOOKUP-XREF | cbl/CBTRN03C.cbl:484-493 | `p1500_a_lookup_xref` |
| 1500-B-LOOKUP-TRANTYPE | cbl/CBTRN03C.cbl:494-503 | `p1500_b_lookup_trantype` |
| 1500-C-LOOKUP-TRANCATG | cbl/CBTRN03C.cbl:504-513 | `p1500_c_lookup_trancatg` |
| 9000-TRANFILE-CLOSE | cbl/CBTRN03C.cbl:514-531 | `p9000_tranfile_close` |
| 9100-REPTFILE-CLOSE | cbl/CBTRN03C.cbl:532-550 | `p9100_reptfile_close` |
| 9200-CARDXREF-CLOSE | cbl/CBTRN03C.cbl:551-568 | `p9200_cardxref_close` |
| 9300-TRANTYPE-CLOSE | cbl/CBTRN03C.cbl:569-586 | `p9300_trantype_close` |
| 9400-TRANCATG-CLOSE | cbl/CBTRN03C.cbl:587-604 | `p9400_trancatg_close` |
| 9500-DATEPARM-CLOSE | cbl/CBTRN03C.cbl:605-621 | `p9500_dateparm_close` |
| 9999-ABEND-PROGRAM | cbl/CBTRN03C.cbl:626-632 | `p9999_abend_program` |
| 9910-DISPLAY-IO-STATUS | cbl/CBTRN03C.cbl:633-649 | `p9910_display_io_status` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
