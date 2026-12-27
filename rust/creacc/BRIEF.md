# CREACC: translation brief

Port `src/base/cobol_src/CREACC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CREACC --out <here>`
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

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| SORTCODE | src/base/cobol_copy/SORTCODE.cpy:7 | WORKING-STORAGE | 6 | `s.sortcode` |
| SYSIDERR-RETRY | src/base/cobol_src/CREACC.cbl:46 | WORKING-STORAGE | 3 | `s.sysiderr_retry` |
| HOST-ACCOUNT-ROW | src/base/cobol_src/CREACC.cbl:54 | WORKING-STORAGE | 88 | `s.host_account_row` |
| SQLCODE-DISPLAY | src/base/cobol_src/CREACC.cbl:89 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| HOST-PROCTRAN-ROW | src/base/cobol_src/CREACC.cbl:98 | WORKING-STORAGE | 96 | `s.host_proctran_row` |
| HOST-CONTROL-ROW | src/base/cobol_src/CREACC.cbl:110 | WORKING-STORAGE | 76 | `s.host_control_row` |
| PROCTRAN-AREA | src/base/cobol_src/CREACC.cbl:121 | WORKING-STORAGE | 99 | `s.proctran_area` |
| PROCTRAN-RIDFLD | src/base/cobol_src/CREACC.cbl:124 | WORKING-STORAGE | 4 | `s.proctran_ridfld` |
| PROCTRAN-RETRY | src/base/cobol_src/CREACC.cbl:126 | WORKING-STORAGE | 3 | `s.proctran_retry` |
| WS-EXIT-RETRY-LOOP | src/base/cobol_src/CREACC.cbl:127 | WORKING-STORAGE | 1 | `s.ws_exit_retry_loop` |
| WS-CICS-WORK-AREA | src/base/cobol_src/CREACC.cbl:129 | WORKING-STORAGE | 17 | `s.ws_cics_work_area` |
| WS-CUSTOMER-NO-NUM | src/base/cobol_src/CREACC.cbl:135 | WORKING-STORAGE | 10 | `s.ws_customer_no_num` |
| FILE-RETRY | src/base/cobol_src/CREACC.cbl:138 | WORKING-STORAGE | 3 | `s.file_retry` |
| OUTPUT-DATA | src/base/cobol_src/CREACC.cbl:140 | WORKING-STORAGE | 98 | `s.output_data` |
| OUTPUTC-DATA | src/base/cobol_src/CREACC.cbl:143 | WORKING-STORAGE | 259 | `s.outputc_data` |
| RETURN-DATA | src/base/cobol_src/CREACC.cbl:146 | WORKING-STORAGE | 242 | `s.return_data` |
| CUSTOMER-KY | src/base/cobol_src/CREACC.cbl:154 | WORKING-STORAGE | 16 | `s.customer_ky` |
| ACCOUNT-KY | src/base/cobol_src/CREACC.cbl:158 | WORKING-STORAGE | 14 | `s.account_ky` |
| RANDOM-CUSTOMER | src/base/cobol_src/CREACC.cbl:162 | WORKING-STORAGE | 10 | `s.random_customer` |
| HIGHEST-CUST-NUMBER | src/base/cobol_src/CREACC.cbl:163 | WORKING-STORAGE | 10 | `s.highest_cust_number` |
| EXIT-VSAM-READ | src/base/cobol_src/CREACC.cbl:165 | WORKING-STORAGE | 1 | `s.exit_vsam_read` |
| EXIT-DB2-READ | src/base/cobol_src/CREACC.cbl:166 | WORKING-STORAGE | 1 | `s.exit_db2_read` |
| WS-V-RETRIED | src/base/cobol_src/CREACC.cbl:168 | WORKING-STORAGE | 1 | `s.ws_v_retried` |
| WS-D-RETRIED | src/base/cobol_src/CREACC.cbl:169 | WORKING-STORAGE | 1 | `s.ws_d_retried` |
| WS-ERROR | src/base/cobol_src/CREACC.cbl:171 | WORKING-STORAGE | 40 | `s.ws_error` |
| NCS-ACC-NO-STUFF | src/base/cobol_src/CREACC.cbl:176 | WORKING-STORAGE | 34 | `s.ncs_acc_no_stuff` |
| WS-DISP-CUST-NO-VAL | src/base/cobol_src/CREACC.cbl:194 | WORKING-STORAGE | 18 | `s.ws_disp_cust_no_val` |
| WS-ACC-REC-LEN | src/base/cobol_src/CREACC.cbl:196 | WORKING-STORAGE | 2 | `s.ws_acc_rec_len` |
| NCS-UPDATED | src/base/cobol_src/CREACC.cbl:198 | WORKING-STORAGE | 1 | `s.ncs_updated` |
| WS-U-TIME | src/base/cobol_src/CREACC.cbl:200 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/CREACC.cbl:201 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/CREACC.cbl:202 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| DONT-CARE | src/base/cobol_src/CREACC.cbl:209 | WORKING-STORAGE | 4 | `s.dont_care` |
| LEAP-YEAR | src/base/cobol_src/CREACC.cbl:210 | WORKING-STORAGE | 4 | `s.leap_year` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/CREACC.cbl:212 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-STDT-X | src/base/cobol_src/CREACC.cbl:219 | WORKING-STORAGE | 8 | `s.ws_stdt_x` |
| WS-STDT-9 | src/base/cobol_src/CREACC.cbl:220 | WORKING-STORAGE | 8 | `s.ws_stdt_9()`, a view of `ws_stdt_x` |
| WS-STDT-9-NUMERIC | src/base/cobol_src/CREACC.cbl:222 | WORKING-STORAGE | 8 | `s.ws_stdt_9_numeric` |
| WS-INTEGER | src/base/cobol_src/CREACC.cbl:224 | WORKING-STORAGE | 4 | `s.ws_integer` |
| WS-FUTURE-DATE | src/base/cobol_src/CREACC.cbl:226 | WORKING-STORAGE | 8 | `s.ws_future_date` |
| WS-FUT | src/base/cobol_src/CREACC.cbl:227 | WORKING-STORAGE | 8 | `s.ws_fut()`, a view of `ws_future_date` |
| WS-FUTURE-CONV | src/base/cobol_src/CREACC.cbl:232 | WORKING-STORAGE | 8 | `s.ws_future_conv` |
| NCS-ACC-NO-DISP | src/base/cobol_src/CREACC.cbl:239 | WORKING-STORAGE | 16 | `s.ncs_acc_no_disp` |
| STORED-SORTCODE | src/base/cobol_src/CREACC.cbl:241 | WORKING-STORAGE | 6 | `s.stored_sortcode` |
| STORED-CUSTNO | src/base/cobol_src/CREACC.cbl:242 | WORKING-STORAGE | 10 | `s.stored_custno` |
| STORED-ACCTYPE | src/base/cobol_src/CREACC.cbl:243 | WORKING-STORAGE | 8 | `s.stored_acctype` |
| STORED-LST-STMT | src/base/cobol_src/CREACC.cbl:244 | WORKING-STORAGE | 8 | `s.stored_lst_stmt` |
| STORED-NXT-STMT | src/base/cobol_src/CREACC.cbl:245 | WORKING-STORAGE | 8 | `s.stored_nxt_stmt` |
| STORED-ACCNO | src/base/cobol_src/CREACC.cbl:246 | WORKING-STORAGE | 8 | `s.stored_accno` |
| WS-EIBTASKN12 | src/base/cobol_src/CREACC.cbl:248 | WORKING-STORAGE | 12 | `s.ws_eibtaskn12` |
| ACCOUNT-KY3 | src/base/cobol_src/CREACC.cbl:250 | WORKING-STORAGE | 14 | `s.account_ky3` |
| ACCOUNT-KY3-BYTES | src/base/cobol_src/CREACC.cbl:254 | WORKING-STORAGE | 14 | `s.account_ky3_bytes()`, a view of `account_ky3` |
| INQCUST-COMMAREA | src/base/cobol_src/CREACC.cbl:256 | WORKING-STORAGE | 269 | `s.inqcust_commarea` |
| INQACCCU-COMMAREA | src/base/cobol_src/CREACC.cbl:259 | WORKING-STORAGE | 1985 | `s.inqacccu_commarea` |
| STORM-DRAIN-CONDITION | src/base/cobol_src/CREACC.cbl:263 | WORKING-STORAGE | 20 | `s.storm_drain_condition` |
| ACCOUNT-CONTROL | src/base/cobol_src/CREACC.cbl:265 | WORKING-STORAGE | 98 | `s.account_control` |
| WS-TIME-DATA | src/base/cobol_src/CREACC.cbl:269 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/CREACC.cbl:276 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/CREACC.cbl:278 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |
| DFHCOMMAREA | src/base/cobol_src/CREACC.cbl:282 | LINKAGE | 100 | `s.dfhcommarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/CREACC.cbl:287-287 | `premiere` |
| P010 | src/base/cobol_src/CREACC.cbl:288-379 | `p010` |
| P999 | src/base/cobol_src/CREACC.cbl:381-382 | `p999` |
| ENQ-NAMED-COUNTER | src/base/cobol_src/CREACC.cbl:385-385 | `enq_named_counter` |
| ENC010 | src/base/cobol_src/CREACC.cbl:386-401 | `enc010` |
| ENC999 | src/base/cobol_src/CREACC.cbl:403-404 | `enc999` |
| DEQ-NAMED-COUNTER | src/base/cobol_src/CREACC.cbl:407-407 | `deq_named_counter` |
| DNC010 | src/base/cobol_src/CREACC.cbl:408-423 | `dnc010` |
| DNC999 | src/base/cobol_src/CREACC.cbl:425-426 | `dnc999` |
| FIND-NEXT-ACCOUNT | src/base/cobol_src/CREACC.cbl:429-429 | `find_next_account` |
| FNA010 | src/base/cobol_src/CREACC.cbl:430-765 | `fna010` |
| FNA999 | src/base/cobol_src/CREACC.cbl:767-773 | `fna999` |
| WRITE-ACCOUNT-DB2 | src/base/cobol_src/CREACC.cbl:774-774 | `write_account_db2` |
| WAD010 | src/base/cobol_src/CREACC.cbl:775-914 | `wad010` |
| WAD999 | src/base/cobol_src/CREACC.cbl:916-917 | `wad999` |
| WRITE-PROCTRAN | src/base/cobol_src/CREACC.cbl:920-920 | `write_proctran` |
| WP010 | src/base/cobol_src/CREACC.cbl:921-923 | `wp010` |
| WP999 | src/base/cobol_src/CREACC.cbl:924-925 | `wp999` |
| WRITE-PROCTRAN-DB2 | src/base/cobol_src/CREACC.cbl:928-928 | `write_proctran_db2` |
| WPD010 | src/base/cobol_src/CREACC.cbl:929-1062 | `wpd010` |
| WPD999 | src/base/cobol_src/CREACC.cbl:1064-1065 | `wpd999` |
| GET-ME-OUT-OF-HERE | src/base/cobol_src/CREACC.cbl:1068-1068 | `get_me_out_of_here` |
| GMOFH010 | src/base/cobol_src/CREACC.cbl:1069-1074 | `gmofh010` |
| GMOFH999 | src/base/cobol_src/CREACC.cbl:1076-1077 | `gmofh999` |
| CUSTOMER-ACCOUNT-COUNT | src/base/cobol_src/CREACC.cbl:1080-1080 | `customer_account_count` |
| CAC010 | src/base/cobol_src/CREACC.cbl:1081-1092 | `cac010` |
| CAC999 | src/base/cobol_src/CREACC.cbl:1094-1095 | `cac999` |
| CALCULATE-DATES | src/base/cobol_src/CREACC.cbl:1098-1098 | `calculate_dates` |
| CD010 | src/base/cobol_src/CREACC.cbl:1099-1203 | `cd010` |
| CD999 | src/base/cobol_src/CREACC.cbl:1205-1206 | `cd999` |
| ACCOUNT-TYPE-CHECK | src/base/cobol_src/CREACC.cbl:1209-1209 | `account_type_check` |
| ATC010 | src/base/cobol_src/CREACC.cbl:1210-1225 | `atc010` |
| ATC999 | src/base/cobol_src/CREACC.cbl:1227-1228 | `atc999` |
| POPULATE-TIME-DATE2 | src/base/cobol_src/CREACC.cbl:1231-1231 | `populate_time_date2` |
| PTD2010 | src/base/cobol_src/CREACC.cbl:1232-1244 | `ptd2010` |
| PTD2999 | src/base/cobol_src/CREACC.cbl:1246-1247 | `ptd2999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs CREACC, so that is what the
goldens do, several to a session.

## The programs it LINKs to

`inqcust` (INQCUST), `abndproc` (ABNDPROC), `inqacccu` (INQACCCU), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: CREACC runs on the CICS model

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
| src/base/cobol_src/CREACC.cbl:444 | `SELECT CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR FROM CONTROL WHERE CONTROL_NAME = ?` | HV-CONTROL-NAME CHAR 32 | HV-CONTROL-NAME CHAR 32, HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-VALUE-STR CHAR 40 |
| src/base/cobol_src/CREACC.cbl:529 | `UPDATE CONTROL SET CONTROL_VALUE_NUM = ? WHERE (CONTROL_NAME = ?)` | HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-NAME CHAR 32 |  |
| src/base/cobol_src/CREACC.cbl:611 | `SELECT CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR FROM CONTROL WHERE CONTROL_NAME = ?` | HV-CONTROL-NAME CHAR 32 | HV-CONTROL-NAME CHAR 32, HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-VALUE-STR CHAR 40 |
| src/base/cobol_src/CREACC.cbl:694 | `UPDATE CONTROL SET CONTROL_VALUE_NUM = ? WHERE (CONTROL_NAME = ?)` | HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-NAME CHAR 32 |  |
| src/base/cobol_src/CREACC.cbl:826 | `INSERT INTO ACCOUNT (ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-ACCOUNT-EYECATCHER CHAR 4, HV-ACCOUNT-CUST-NO CHAR 10, HV-ACCOUNT-SORTCODE CHAR 6, HV-ACCOUNT-ACC-NO CHAR 8, HV-ACCOUNT-ACC-TYPE CHAR 8, HV-ACCOUNT-INT-RATE DECIMAL 6 2, HV-ACCOUNT-OPENED CHAR 10, HV-ACCOUNT-OVERDRAFT-LIM INTEGER, HV-ACCOUNT-LAST-STMT CHAR 10, HV-ACCOUNT-NEXT-STMT CHAR 10, HV-ACCOUNT-AVAIL-BAL DECIMAL 12 2, HV-ACCOUNT-ACTUAL-BAL DECIMAL 12 2 |  |
| src/base/cobol_src/CREACC.cbl:969 | `INSERT INTO PROCTRAN ( PROCTRAN_EYECATCHER, PROCTRAN_SORTCODE, PROCTRAN_NUMBER, PROCTRAN_DATE, PROCTRAN_TIME, PROCTRAN_REF, PROCTRAN_TYPE, PROCTRAN_DESC, PROCTRAN_AMOUNT ) VALUES ( ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-PROCTRAN-EYECATCHER CHAR 4, HV-PROCTRAN-SORT-CODE CHAR 6, HV-PROCTRAN-ACC-NUMBER CHAR 8, HV-PROCTRAN-DATE CHAR 10, HV-PROCTRAN-TIME CHAR 6, HV-PROCTRAN-REF CHAR 12, HV-PROCTRAN-TYPE CHAR 3, HV-PROCTRAN-DESC CHAR 40, HV-PROCTRAN-AMOUNT DECIMAL 12 2 |  |
