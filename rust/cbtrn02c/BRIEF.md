# CBTRN02C: translation brief

Port `cbl/CBTRN02C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CBTRN02C --out <here>`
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

CALLs: CEE3ABD.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| DALYTRAN-FILE | DALYTRAN | sequential | sequential | INPUT | 350 |  | DALYTRAN-STATUS | DALYTRAN-RECORD |
| TRANSACT-FILE | TRANFILE | indexed | random | OUTPUT | 350 | FD-TRANS-ID (0, 16) | TRANFILE-STATUS | TRAN-RECORD |
| XREF-FILE | XREFFILE | indexed | random | INPUT | 50 | FD-XREF-CARD-NUM (0, 16) | XREFFILE-STATUS | CARD-XREF-RECORD |
| DALYREJS-FILE | DALYREJS | sequential | sequential | OUTPUT | 430 |  | DALYREJS-STATUS | REJECT-RECORD |
| ACCOUNT-FILE | ACCTFILE | indexed | random | I-O | 300 | FD-ACCT-ID (0, 11) | ACCTFILE-STATUS | ACCOUNT-RECORD |
| TCATBAL-FILE | TCATBALF | indexed | random | I-O | 50 | FD-TRAN-CAT-KEY (0, 17) | TCATBALF-STATUS | TRAN-CAT-BAL-RECORD |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| FD-TRAN-RECORD | cbl/CBTRN02C.cbl:67 | FILE | 350 | `s.fd_tran_record` |
| FD-TRANFILE-REC | cbl/CBTRN02C.cbl:72 | FILE | 350 | `s.fd_tranfile_rec` |
| FD-XREFFILE-REC | cbl/CBTRN02C.cbl:77 | FILE | 50 | `s.fd_xreffile_rec` |
| FD-REJS-RECORD | cbl/CBTRN02C.cbl:82 | FILE | 430 | `s.fd_rejs_record` |
| FD-ACCTFILE-REC | cbl/CBTRN02C.cbl:87 | FILE | 300 | `s.fd_acctfile_rec` |
| FD-TRAN-CAT-BAL-RECORD | cbl/CBTRN02C.cbl:92 | FILE | 50 | `s.fd_tran_cat_bal_record` |
| DALYTRAN-RECORD | cpy/CVTRA06Y.cpy:4 | WORKING-STORAGE | 350 | `s.dalytran_record` |
| DALYTRAN-STATUS | cbl/CBTRN02C.cbl:103 | WORKING-STORAGE | 2 | `s.dalytran_status` |
| TRAN-RECORD | cpy/CVTRA05Y.cpy:4 | WORKING-STORAGE | 350 | `s.tran_record` |
| TRANFILE-STATUS | cbl/CBTRN02C.cbl:108 | WORKING-STORAGE | 2 | `s.tranfile_status` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| XREFFILE-STATUS | cbl/CBTRN02C.cbl:113 | WORKING-STORAGE | 2 | `s.xreffile_status` |
| DALYREJS-STATUS | cbl/CBTRN02C.cbl:117 | WORKING-STORAGE | 2 | `s.dalyrejs_status` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| ACCTFILE-STATUS | cbl/CBTRN02C.cbl:122 | WORKING-STORAGE | 2 | `s.acctfile_status` |
| TRAN-CAT-BAL-RECORD | cpy/CVTRA01Y.cpy:4 | WORKING-STORAGE | 50 | `s.tran_cat_bal_record` |
| TCATBALF-STATUS | cbl/CBTRN02C.cbl:127 | WORKING-STORAGE | 2 | `s.tcatbalf_status` |
| IO-STATUS | cbl/CBTRN02C.cbl:131 | WORKING-STORAGE | 2 | `s.io_status` |
| TWO-BYTES-BINARY | cbl/CBTRN02C.cbl:134 | WORKING-STORAGE | 2 | `s.two_bytes_binary` |
| TWO-BYTES-ALPHA | cbl/CBTRN02C.cbl:135 | WORKING-STORAGE | 2 | `s.two_bytes_alpha()`, a view of `two_bytes_binary` |
| IO-STATUS-04 | cbl/CBTRN02C.cbl:138 | WORKING-STORAGE | 4 | `s.io_status_04` |
| APPL-RESULT | cbl/CBTRN02C.cbl:142 | WORKING-STORAGE | 4 | `s.appl_result` |
| END-OF-FILE | cbl/CBTRN02C.cbl:146 | WORKING-STORAGE | 1 | `s.end_of_file` |
| ABCODE | cbl/CBTRN02C.cbl:147 | WORKING-STORAGE | 4 | `s.abcode` |
| TIMING | cbl/CBTRN02C.cbl:148 | WORKING-STORAGE | 4 | `s.timing` |
| COBOL-TS | cbl/CBTRN02C.cbl:150 | WORKING-STORAGE | 21 | `s.cobol_ts` |
| DB2-FORMAT-TS | cbl/CBTRN02C.cbl:159 | WORKING-STORAGE | 26 | `s.db2_format_ts` |
| FILLER | cbl/CBTRN02C.cbl:160 | WORKING-STORAGE | 26 | `s.filler_160()`, a view of `db2_format_ts` |
| REJECT-RECORD | cbl/CBTRN02C.cbl:176 | WORKING-STORAGE | 430 | `s.reject_record` |
| WS-VALIDATION-TRAILER | cbl/CBTRN02C.cbl:180 | WORKING-STORAGE | 80 | `s.ws_validation_trailer` |
| WS-COUNTERS | cbl/CBTRN02C.cbl:184 | WORKING-STORAGE | 29 | `s.ws_counters` |
| WS-FLAGS | cbl/CBTRN02C.cbl:189 | WORKING-STORAGE | 1 | `s.ws_flags` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| (start) | cbl/CBTRN02C.cbl:194-235 | `start` |
| 0000-DALYTRAN-OPEN | cbl/CBTRN02C.cbl:236-253 | `p0000_dalytran_open` |
| 0100-TRANFILE-OPEN | cbl/CBTRN02C.cbl:254-272 | `p0100_tranfile_open` |
| 0200-XREFFILE-OPEN | cbl/CBTRN02C.cbl:273-290 | `p0200_xreffile_open` |
| 0300-DALYREJS-OPEN | cbl/CBTRN02C.cbl:291-308 | `p0300_dalyrejs_open` |
| 0400-ACCTFILE-OPEN | cbl/CBTRN02C.cbl:309-326 | `p0400_acctfile_open` |
| 0500-TCATBALF-OPEN | cbl/CBTRN02C.cbl:327-344 | `p0500_tcatbalf_open` |
| 1000-DALYTRAN-GET-NEXT | cbl/CBTRN02C.cbl:345-369 | `p1000_dalytran_get_next` |
| 1500-VALIDATE-TRAN | cbl/CBTRN02C.cbl:370-378 | `p1500_validate_tran` |
| 1500-A-LOOKUP-XREF | cbl/CBTRN02C.cbl:380-392 | `p1500_a_lookup_xref` |
| 1500-B-LOOKUP-ACCT | cbl/CBTRN02C.cbl:393-423 | `p1500_b_lookup_acct` |
| 2000-POST-TRANSACTION | cbl/CBTRN02C.cbl:424-444 | `p2000_post_transaction` |
| 2500-WRITE-REJECT-REC | cbl/CBTRN02C.cbl:446-466 | `p2500_write_reject_rec` |
| 2700-UPDATE-TCATBAL | cbl/CBTRN02C.cbl:467-502 | `p2700_update_tcatbal` |
| 2700-A-CREATE-TCATBAL-REC | cbl/CBTRN02C.cbl:503-525 | `p2700_a_create_tcatbal_rec` |
| 2700-B-UPDATE-TCATBAL-REC | cbl/CBTRN02C.cbl:526-544 | `p2700_b_update_tcatbal_rec` |
| 2800-UPDATE-ACCOUNT-REC | cbl/CBTRN02C.cbl:545-561 | `p2800_update_account_rec` |
| 2900-WRITE-TRANSACTION-FILE | cbl/CBTRN02C.cbl:562-581 | `p2900_write_transaction_file` |
| 9000-DALYTRAN-CLOSE | cbl/CBTRN02C.cbl:582-599 | `p9000_dalytran_close` |
| 9100-TRANFILE-CLOSE | cbl/CBTRN02C.cbl:600-618 | `p9100_tranfile_close` |
| 9200-XREFFILE-CLOSE | cbl/CBTRN02C.cbl:619-636 | `p9200_xreffile_close` |
| 9300-DALYREJS-CLOSE | cbl/CBTRN02C.cbl:637-654 | `p9300_dalyrejs_close` |
| 9400-ACCTFILE-CLOSE | cbl/CBTRN02C.cbl:655-673 | `p9400_acctfile_close` |
| 9500-TCATBALF-CLOSE | cbl/CBTRN02C.cbl:674-690 | `p9500_tcatbalf_close` |
| Z-GET-DB2-FORMAT-TIMESTAMP | cbl/CBTRN02C.cbl:692-705 | `z_get_db2_format_timestamp` |
| 9999-ABEND-PROGRAM | cbl/CBTRN02C.cbl:707-713 | `p9999_abend_program` |
| 9910-DISPLAY-IO-STATUS | cbl/CBTRN02C.cbl:714-731 | `p9910_display_io_status` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
