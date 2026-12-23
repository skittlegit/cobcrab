# COBTUPDT: translation brief

Port `app-transaction-type-db2/cbl/COBTUPDT.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COBTUPDT --out <here>`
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

- edited pictures at app-transaction-type-db2/cbl/COBTUPDT.cbl:65: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| TR-RECORD | INPFILE | sequential | sequential | INPUT | 53 |  | WS-INF-STATUS | WS-INPUT-REC |
| CARDDEMO.TRANSACTION_TYPE | TRANSACTION_TYPE | table | random | I-O | 54 | TR_TYPE (0, 2) |  |  |
| CARDDEMO.TRANSACTION_TYPE_CATEGORY | TRANSACTION_TYPE_CATEGORY | table | random | I-O | 58 | TRC_TYPE_CODE TRC_TYPE_CATEGORY (0, 6) |  |  |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-INPUT-VARS | app-transaction-type-db2/cbl/COBTUPDT.cbl:40 | FILE | 53 | `s.ws_input_vars` |
| DCLTRANSACTION-TYPE | app-transaction-type-db2/dcl/DCLTRTYP.dcl:35 | WORKING-STORAGE | 54 | `s.dcltransaction_type` |
| FLAGS | app-transaction-type-db2/cbl/COBTUPDT.cbl:57 | WORKING-STORAGE | 1 | `s.flags` |
| WORKING-VARIABLES | app-transaction-type-db2/cbl/COBTUPDT.cbl:60 | WORKING-STORAGE | 80 | `s.working_variables` |
| WS-MISC-VARS | app-transaction-type-db2/cbl/COBTUPDT.cbl:64 | WORKING-STORAGE | 5 | `s.ws_misc_vars` |
| WS-INF-STATUS | app-transaction-type-db2/cbl/COBTUPDT.cbl:67 | WORKING-STORAGE | 2 | `s.ws_inf_status` |
| WS-INPUT-REC | app-transaction-type-db2/cbl/COBTUPDT.cbl:71 | WORKING-STORAGE | 53 | `s.ws_input_rec` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0001-OPEN-FILES | app-transaction-type-db2/cbl/COBTUPDT.cbl:82-89 | `p0001_open_files` |
| 1001-READ-NEXT-RECORDS | app-transaction-type-db2/cbl/COBTUPDT.cbl:91-99 | `p1001_read_next_records` |
| 1002-READ-RECORDS | app-transaction-type-db2/cbl/COBTUPDT.cbl:100-107 | `p1002_read_records` |
| 1003-TREAT-RECORD | app-transaction-type-db2/cbl/COBTUPDT.cbl:109-130 | `p1003_treat_record` |
| 10031-INSERT-DB | app-transaction-type-db2/cbl/COBTUPDT.cbl:132-164 | `p10031_insert_db` |
| 10032-UPDATE-DB | app-transaction-type-db2/cbl/COBTUPDT.cbl:166-195 | `p10032_update_db` |
| 10033-DELETE-DB | app-transaction-type-db2/cbl/COBTUPDT.cbl:196-226 | `p10033_delete_db` |
| 9999-ABEND | app-transaction-type-db2/cbl/COBTUPDT.cbl:230-233 | `p9999_abend` |
| 2001-CLOSE-STOP | app-transaction-type-db2/cbl/COBTUPDT.cbl:234-236 | `p2001_close_stop` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## EXEC SQL

The original's EXEC SQL runs on `cobol-sql`, a model of Db2 for z/OS that
says what of it is there; the port runs on the same one. `self.db.sql(text,
hosts, into)` runs a statement: `text` as below, a `?` for each host
variable, with those it reads in `hosts` and those it sets in `into`, in
order, each its item's bytes as the type below (`Host::char(bytes)`,
`Into::char(bytes)`, `varchar`, `smallint`, `integer`,
`decimal(bytes, digits, scale)`; a VARCHAR's bytes are its group's, the
halfword length first). It returns SQLCODE. A host variable keeps what it
had when the row is not there, or the statement fails.

- The SQLCA is `self.db.db.sqlca`: `code()`, `errm()` (the 72 bytes of
  SQLERRM), `errd(n)`, `state()`.
- The database commits and writes its tables when `Program` is dropped.
- After a statement RETURN-CODE is 0, whatever it was before.

| At | Statement | Reads | Sets |
| --- | --- | --- | --- |
| app-transaction-type-db2/cbl/COBTUPDT.cbl:137 | `INSERT INTO CARDDEMO.TRANSACTION_TYPE ( TR_TYPE, TR_DESCRIPTION ) VALUES ( ?, ? )` | INPUT-REC-NUMBER CHAR 2, INPUT-REC-DESC CHAR 50 |  |
| app-transaction-type-db2/cbl/COBTUPDT.cbl:171 | `UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?` | INPUT-REC-DESC CHAR 50, INPUT-REC-NUMBER CHAR 2 |  |
| app-transaction-type-db2/cbl/COBTUPDT.cbl:201 | `DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?` | INPUT-REC-NUMBER CHAR 2 |  |
