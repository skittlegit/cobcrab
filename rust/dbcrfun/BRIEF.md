# DBCRFUN: translation brief

Port `src/base/cobol_src/DBCRFUN.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> DBCRFUN --out <here>`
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

- edited pictures at src/base/cobol_src/DBCRFUN.cbl:176: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| SORTCODE | src/base/cobol_copy/SORTCODE.cpy:7 | WORKING-STORAGE | 6 | `s.sortcode` |
| SYSIDERR-RETRY | src/base/cobol_src/DBCRFUN.cbl:52 | WORKING-STORAGE | 3 | `s.sysiderr_retry` |
| HOST-ACCOUNT-ROW | src/base/cobol_src/DBCRFUN.cbl:60 | WORKING-STORAGE | 88 | `s.host_account_row` |
| HOST-PROCTRAN-ROW | src/base/cobol_src/DBCRFUN.cbl:81 | WORKING-STORAGE | 96 | `s.host_proctran_row` |
| WS-CICS-WORK-AREA | src/base/cobol_src/DBCRFUN.cbl:97 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| FILE-RETRY | src/base/cobol_src/DBCRFUN.cbl:103 | WORKING-STORAGE | 3 | `s.file_retry` |
| WS-EXIT-RETRY-LOOP | src/base/cobol_src/DBCRFUN.cbl:104 | WORKING-STORAGE | 1 | `s.ws_exit_retry_loop` |
| DB2-DATE-REFORMAT | src/base/cobol_src/DBCRFUN.cbl:106 | WORKING-STORAGE | 10 | `s.db2_date_reformat` |
| DATA-STORE-TYPE | src/base/cobol_src/DBCRFUN.cbl:113 | WORKING-STORAGE | 1 | `s.data_store_type` |
| WS-ACC-DATA | src/base/cobol_src/DBCRFUN.cbl:118 | WORKING-STORAGE | 98 | `s.ws_acc_data` |
| WS-EIBTASKN12 | src/base/cobol_src/DBCRFUN.cbl:121 | WORKING-STORAGE | 12 | `s.ws_eibtaskn12` |
| WS-SQLCODE-DISP | src/base/cobol_src/DBCRFUN.cbl:122 | WORKING-STORAGE | 9 | `s.ws_sqlcode_disp` |
| DESIRED-ACC-KEY | src/base/cobol_src/DBCRFUN.cbl:124 | WORKING-STORAGE | 14 | `s.desired_acc_key` |
| NEW-ACCOUNT-AVAILABLE-BALANCE | src/base/cobol_src/DBCRFUN.cbl:128 | WORKING-STORAGE | 12 | `s.new_account_available_balance` |
| NEW-ACCOUNT-ACTUAL-BALANCE | src/base/cobol_src/DBCRFUN.cbl:129 | WORKING-STORAGE | 12 | `s.new_account_actual_balance` |
| WS-ACC-REC-LEN | src/base/cobol_src/DBCRFUN.cbl:130 | WORKING-STORAGE | 2 | `s.ws_acc_rec_len` |
| WS-U-TIME | src/base/cobol_src/DBCRFUN.cbl:133 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/DBCRFUN.cbl:134 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/DBCRFUN.cbl:135 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/DBCRFUN.cbl:142 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| PROCTRAN-AREA | src/base/cobol_src/DBCRFUN.cbl:149 | WORKING-STORAGE | 99 | `s.proctran_area` |
| WS-PASSED-DATA | src/base/cobol_src/DBCRFUN.cbl:152 | WORKING-STORAGE | 13 | `s.ws_passed_data` |
| PROCTRAN-RIDFLD | src/base/cobol_src/DBCRFUN.cbl:166 | WORKING-STORAGE | 4 | `s.proctran_ridfld` |
| SQLCODE-DISPLAY | src/base/cobol_src/DBCRFUN.cbl:168 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| MY-ABEND-CODE | src/base/cobol_src/DBCRFUN.cbl:171 | WORKING-STORAGE | 4 | `s.my_abend_code` |
| WS-STORM-DRAIN | src/base/cobol_src/DBCRFUN.cbl:173 | WORKING-STORAGE | 1 | `s.ws_storm_drain` |
| STORM-DRAIN-CONDITION | src/base/cobol_src/DBCRFUN.cbl:174 | WORKING-STORAGE | 20 | `s.storm_drain_condition` |
| NUMERIC-AMOUNT-DISPLAY | src/base/cobol_src/DBCRFUN.cbl:176 | WORKING-STORAGE | 14 | `s.numeric_amount_display` |
| WS-TIME-DATA | src/base/cobol_src/DBCRFUN.cbl:178 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/DBCRFUN.cbl:185 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/DBCRFUN.cbl:187 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |
| WS-SUFFICIENT-FUNDS | src/base/cobol_src/DBCRFUN.cbl:190 | WORKING-STORAGE | 1 | `s.ws_sufficient_funds` |
| WS-DIFFERENCE | src/base/cobol_src/DBCRFUN.cbl:191 | WORKING-STORAGE | 12 | `s.ws_difference` |
| DFHCOMMAREA | src/base/cobol_src/DBCRFUN.cbl:194 | LINKAGE | 92 | `s.dfhcommarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/DBCRFUN.cbl:199-199 | `premiere` |
| A010 | src/base/cobol_src/DBCRFUN.cbl:200-229 | `a010` |
| A999 | src/base/cobol_src/DBCRFUN.cbl:231-232 | `a999` |
| UPDATE-ACCOUNT-DB2 | src/base/cobol_src/DBCRFUN.cbl:235-235 | `update_account_db2` |
| UAD010 | src/base/cobol_src/DBCRFUN.cbl:236-441 | `uad010` |
| UAD999 | src/base/cobol_src/DBCRFUN.cbl:443-444 | `uad999` |
| WRITE-TO-PROCTRAN | src/base/cobol_src/DBCRFUN.cbl:447-447 | `write_to_proctran` |
| WTP010 | src/base/cobol_src/DBCRFUN.cbl:448-454 | `wtp010` |
| WTP999 | src/base/cobol_src/DBCRFUN.cbl:456-457 | `wtp999` |
| WRITE-TO-PROCTRAN-DB2 | src/base/cobol_src/DBCRFUN.cbl:460-460 | `write_to_proctran_db2` |
| WTPD010 | src/base/cobol_src/DBCRFUN.cbl:461-652 | `wtpd010` |
| WTPD999 | src/base/cobol_src/DBCRFUN.cbl:654-655 | `wtpd999` |
| GET-ME-OUT-OF-HERE | src/base/cobol_src/DBCRFUN.cbl:658-658 | `get_me_out_of_here` |
| GMOOH010 | src/base/cobol_src/DBCRFUN.cbl:659-662 | `gmooh010` |
| GMOOH999 | src/base/cobol_src/DBCRFUN.cbl:664-665 | `gmooh999` |
| CHECK-FOR-STORM-DRAIN-DB2 | src/base/cobol_src/DBCRFUN.cbl:668-668 | `check_for_storm_drain_db2` |
| CFSDD010 | src/base/cobol_src/DBCRFUN.cbl:669-692 | `cfsdd010` |
| CFSDD999 | src/base/cobol_src/DBCRFUN.cbl:694-700 | `cfsdd999` |
| ABEND-HANDLING | src/base/cobol_src/DBCRFUN.cbl:701-701 | `abend_handling` |
| AH010 | src/base/cobol_src/DBCRFUN.cbl:702-840 | `ah010` |
| AH999 | src/base/cobol_src/DBCRFUN.cbl:842-843 | `ah999` |
| POPULATE-TIME-DATE | src/base/cobol_src/DBCRFUN.cbl:846-846 | `populate_time_date` |
| PTD10 | src/base/cobol_src/DBCRFUN.cbl:847-858 | `ptd10` |
| PTD999 | src/base/cobol_src/DBCRFUN.cbl:860-861 | `ptd999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs DBCRFUN, so that is what the
goldens do, several to a session.

## The programs it LINKs to

`abndproc` (ABNDPROC), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: DBCRFUN runs on the CICS model

The original runs translated under cobc with the model `cobol-cics`
links in; the port runs on the same model, so every EXEC CICS is a call
on `self.cics` that logs what the original's would. The goldens compare
that log, command by command, what each DISPLAYed, and the files
afterwards.

- EXEC CICS `X` is the `Cics` method of its name (`read`, `send_map`,
  `return_`, `xctl`, ...), with the areas the command names; copy an
  output area back into its record (`as_bytes_mut()`).
- A command with RESP stores the code it returns; RESP2 is 0. EIBRESP is
  `self.cics.eib.resp()`, EIBRESP2 `resp2()`, EIBTASKN `taskn()`. Some
  sessions make a command, a LINK or an SQL statement fail with a condition
  its files do not give (an I/O error, a deadlock): keep what the original
  does then. A command without RESP or NOHANDLE, under no HANDLE CONDITION for its code,
  abends the task: `self.cics.unhandled(resp)?`.
- A RETURN or an XCTL that works and ABEND end the task: `Err(Leave::Ended)`
  after the call (`Err(self.cics.abend(code).into())` for ABEND).
- RETURN TRANSID can fail as any command can. Without RESP it is
  `self.cics.return_(Some(id), area)?`: the `?` is the abend. With RESP, NOHANDLE or
  IMMEDIATE it is `return_resp`, which gives the code, and the program goes on
  if that is not NORMAL.
- HANDLE ABEND LABEL is `self.cics.handle("ABEND LABEL")`; while it is
  active an abend goes to the label once: when a paragraph returns
  `Err(Leave::Abend(_))`, `main` asks `self.cics.take_abend_exit()` and
  if true runs the label's paragraph. ABEND CANCEL is `abend_cancel`,
  which no exit gets.
- READ UPDATE, REWRITE and DELETE with TOKEN are `read_token` and
  `delete_token`; ASSIGN is `assign("ABCODE", &mut item)`; FUNCTION RANDOM
  is `random(seed)`, the model's own sequence and not IBM's.
- A FILE that is the path of an alternate index is read as the original
  reads it: DUPKEY (15) when more than one record has the key.
- What the program reads of DFHCOMMAREA past EIBCALEN is low-values.
- EIBCALEN, EIBAID and the rest are `self.cics.eib`; DFHCOMMAREA is the
  `commarea` the task was given. FUNCTION CURRENT-DATE is
  `self.cics.current_date()`, the session's time.
- DISPLAY is `self.cics.display(&[..])`, a numeric item as
  `Field::display` gives it (a PIC S9(9) COMP item shows ten digits). EIBAID by name is
  `self.cics.eib.key()` (`"ENTER"`, `"PF3"`, ...).
- `cobol_record::runtime` has what screens keep asking for: `blank` (`=
  SPACES OR LOW-VALUES`), `before_space` (DELIMITED BY SPACE),
  `string_into` (STRING), `literal` (a numeric literal to MOVE). A
  commarea another program filled can hold anything: compare its numbers
  as `x_stored().whole()`, and compute with `x_stored().operand()`,
  which read such bytes as cobc does.
- Reading a signed DISPLAY item as a number rewrites its last byte if that is
  no sign of cobc's. In a commarea or a record others see it: after a
  comparison or a COMPUTE do `Stored::read`, after a MOVE to an item that is
  not DISPLAY `Stored::moved`, and put the item back with `set_x_stored`.
- A COMP-3 item another program filled is `runtime::packed_operand` of its
  bytes in a COMPUTE.
- STRING INTO a number's item copies bytes; it is no numeric MOVE.
- `cobol_record::functions` has NUMVAL, NUMVAL-C, their TEST functions,
  INTEGER-OF-DATE and DATE-OF-INTEGER as cobc computes them.
- A MOVE of text to a PIC 9 item is `runtime::digits(text, len)`; of a
  DISPLAY number to a COMP-3 one, sign as stored, `x_stored().packed(len)`.
- SEND MAP and SEND TEXT name their flags in the order ERASE, ERASEAUP,
  CURSOR, FREEKB, ALARM, DATAONLY, MAPONLY, FRSET, as the model logs them.
- Each task starts from fresh storage, as the original does when the
  region CANCELs it after each task.

## EXEC SQL

The original's EXEC SQL runs on `cobol-sql`, a model of Db2 for z/OS that
says what of it is there; the port runs on the same one. `self.cics.sql(text,
hosts, into)` runs a statement: `text` as below, a `?` for each host
variable, with those it reads in `hosts` and those it sets in `into`, in
order, each its item's bytes as the type below (`Host::char(bytes)`,
`Into::char(bytes)`, `varchar`, `smallint`, `integer`,
`decimal(bytes, digits, scale)`; a VARCHAR's bytes are its group's, the
halfword length first). It returns SQLCODE. A host variable keeps what it
had when the row is not there, or the statement fails.

- The SQLCA is `self.cics.sqlca()`: `code()`, `errm()` (the 72 bytes
  of SQLERRM), `errd(n)`, `state()`; the program's INITIALIZE of it is not
  modelled, and none is needed: every statement sets it.
- A program that ends its task commits, one that abends rolls back, and
  SYNCPOINT does as it says; `self.cics` does all three.
- `CALL 'DSNTIAC'` is `self.cics.dsntiac(length)`: the four bytes from the
  item the original passes as the length on, whatever the item's own size.
- After a statement RETURN-CODE is 0, whatever it was before.

| At | Statement | Reads | Sets |
| --- | --- | --- | --- |
| src/base/cobol_src/DBCRFUN.cbl:245 | `SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT WHERE (ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?)` | HV-ACCOUNT-SORTCODE CHAR 6, HV-ACCOUNT-ACC-NO CHAR 8 | HV-ACCOUNT-EYECATCHER CHAR 4, HV-ACCOUNT-CUST-NO CHAR 10, HV-ACCOUNT-SORTCODE CHAR 6, HV-ACCOUNT-ACC-NO CHAR 8, HV-ACCOUNT-ACC-TYPE CHAR 8, HV-ACCOUNT-INT-RATE DECIMAL 6 2, HV-ACCOUNT-OPENED CHAR 10, HV-ACCOUNT-OVERDRAFT-LIM INTEGER, HV-ACCOUNT-LAST-STMT CHAR 10, HV-ACCOUNT-NEXT-STMT CHAR 10, HV-ACCOUNT-AVAIL-BAL DECIMAL 12 2, HV-ACCOUNT-ACTUAL-BAL DECIMAL 12 2 |
| src/base/cobol_src/DBCRFUN.cbl:392 | `UPDATE ACCOUNT SET ACCOUNT_EYECATCHER = ?, ACCOUNT_CUSTOMER_NUMBER = ?, ACCOUNT_SORTCODE = ?, ACCOUNT_NUMBER = ?, ACCOUNT_TYPE = ?, ACCOUNT_INTEREST_RATE = ?, ACCOUNT_OPENED = ?, ACCOUNT_OVERDRAFT_LIMIT = ?, ACCOUNT_LAST_STATEMENT = ?, ACCOUNT_NEXT_STATEMENT = ?, ACCOUNT_AVAILABLE_BALANCE = ?, ACCOUNT_ACTUAL_BALANCE = ? WHERE (ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?)` | HV-ACCOUNT-EYECATCHER CHAR 4, HV-ACCOUNT-CUST-NO CHAR 10, HV-ACCOUNT-SORTCODE CHAR 6, HV-ACCOUNT-ACC-NO CHAR 8, HV-ACCOUNT-ACC-TYPE CHAR 8, HV-ACCOUNT-INT-RATE DECIMAL 6 2, HV-ACCOUNT-OPENED CHAR 10, HV-ACCOUNT-OVERDRAFT-LIM INTEGER, HV-ACCOUNT-LAST-STMT CHAR 10, HV-ACCOUNT-NEXT-STMT CHAR 10, HV-ACCOUNT-AVAIL-BAL DECIMAL 12 2, HV-ACCOUNT-ACTUAL-BAL DECIMAL 12 2, HV-ACCOUNT-SORTCODE CHAR 6, HV-ACCOUNT-ACC-NO CHAR 8 |  |
| src/base/cobol_src/DBCRFUN.cbl:524 | `INSERT INTO PROCTRAN ( PROCTRAN_EYECATCHER, PROCTRAN_SORTCODE, PROCTRAN_NUMBER, PROCTRAN_DATE, PROCTRAN_TIME, PROCTRAN_REF, PROCTRAN_TYPE, PROCTRAN_DESC, PROCTRAN_AMOUNT ) VALUES ( ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-PROCTRAN-EYECATCHER CHAR 4, HV-PROCTRAN-SORT-CODE CHAR 6, HV-PROCTRAN-ACC-NUMBER CHAR 8, HV-PROCTRAN-DATE CHAR 10, HV-PROCTRAN-TIME CHAR 6, HV-PROCTRAN-REF CHAR 12, HV-PROCTRAN-TYPE CHAR 3, HV-PROCTRAN-DESC CHAR 40, HV-PROCTRAN-AMOUNT DECIMAL 12 2 |  |
