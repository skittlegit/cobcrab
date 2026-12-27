# DELCUS: translation brief

Port `src/base/cobol_src/DELCUS.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> DELCUS --out <here>`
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
| SYSIDERR-RETRY | src/base/cobol_src/DELCUS.cbl:48 | WORKING-STORAGE | 3 | `s.sysiderr_retry` |
| FILE-RETRY | src/base/cobol_src/DELCUS.cbl:49 | WORKING-STORAGE | 3 | `s.file_retry` |
| WS-EXIT-RETRY-LOOP | src/base/cobol_src/DELCUS.cbl:50 | WORKING-STORAGE | 1 | `s.ws_exit_retry_loop` |
| HOST-PROCTRAN-ROW | src/base/cobol_src/DELCUS.cbl:59 | WORKING-STORAGE | 96 | `s.host_proctran_row` |
| WS-CICS-WORK-AREA | src/base/cobol_src/DELCUS.cbl:75 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| EXIT-BROWSE-LOOP | src/base/cobol_src/DELCUS.cbl:79 | WORKING-STORAGE | 1 | `s.exit_browse_loop` |
| OUTPUT-DATA | src/base/cobol_src/DELCUS.cbl:81 | WORKING-STORAGE | 98 | `s.output_data` |
| OUTPUT-CUST-DATA | src/base/cobol_src/DELCUS.cbl:84 | WORKING-STORAGE | 259 | `s.output_cust_data` |
| PROCTRAN-AREA | src/base/cobol_src/DELCUS.cbl:87 | WORKING-STORAGE | 99 | `s.proctran_area` |
| PROCTRAN-RIDFLD | src/base/cobol_src/DELCUS.cbl:90 | WORKING-STORAGE | 4 | `s.proctran_ridfld` |
| PROCTRAN-RETRY | src/base/cobol_src/DELCUS.cbl:91 | WORKING-STORAGE | 3 | `s.proctran_retry` |
| ACCOUNT-ACT-BAL-STORE | src/base/cobol_src/DELCUS.cbl:93 | WORKING-STORAGE | 12 | `s.account_act_bal_store` |
| RETURNED-DATA | src/base/cobol_src/DELCUS.cbl:95 | WORKING-STORAGE | 98 | `s.returned_data` |
| ACCTCUST-DESIRED-KEY | src/base/cobol_src/DELCUS.cbl:110 | WORKING-STORAGE | 8 | `s.acctcust_desired_key` |
| DB2-DATE-REFORMAT | src/base/cobol_src/DELCUS.cbl:112 | WORKING-STORAGE | 10 | `s.db2_date_reformat` |
| DB2-EXIT-LOOP | src/base/cobol_src/DELCUS.cbl:119 | WORKING-STORAGE | 1 | `s.db2_exit_loop` |
| FETCH-DATA-CNT | src/base/cobol_src/DELCUS.cbl:120 | WORKING-STORAGE | 2 | `s.fetch_data_cnt` |
| WS-CUST-ALT-KEY-LEN | src/base/cobol_src/DELCUS.cbl:121 | WORKING-STORAGE | 2 | `s.ws_cust_alt_key_len` |
| WS-EIBTASKN12 | src/base/cobol_src/DELCUS.cbl:123 | WORKING-STORAGE | 12 | `s.ws_eibtaskn12` |
| WS-CNT | src/base/cobol_src/DELCUS.cbl:125 | WORKING-STORAGE | 2 | `s.ws_cnt` |
| CUSTOMER-KY | src/base/cobol_src/DELCUS.cbl:127 | WORKING-STORAGE | 6 | `s.customer_ky` |
| WS-ACC-KEY-LEN | src/base/cobol_src/DELCUS.cbl:133 | WORKING-STORAGE | 2 | `s.ws_acc_key_len` |
| WS-ACC-NUM | src/base/cobol_src/DELCUS.cbl:134 | WORKING-STORAGE | 2 | `s.ws_acc_num` |
| WS-CUST-KEY-LEN | src/base/cobol_src/DELCUS.cbl:136 | WORKING-STORAGE | 2 | `s.ws_cust_key_len` |
| WS-CUST-NUM | src/base/cobol_src/DELCUS.cbl:137 | WORKING-STORAGE | 2 | `s.ws_cust_num` |
| DESIRED-KEY-ACCTCUST | src/base/cobol_src/DELCUS.cbl:139 | WORKING-STORAGE | 16 | `s.desired_key_acctcust` |
| DESIRED-KEY | src/base/cobol_src/DELCUS.cbl:143 | WORKING-STORAGE | 16 | `s.desired_key` |
| WS-U-TIME | src/base/cobol_src/DELCUS.cbl:147 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/DELCUS.cbl:148 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/DELCUS.cbl:149 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/DELCUS.cbl:156 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| REMIX-STMT-DATE | src/base/cobol_src/DELCUS.cbl:163 | WORKING-STORAGE | 8 | `s.remix_stmt_date` |
| WS-APPLID | src/base/cobol_src/DELCUS.cbl:165 | WORKING-STORAGE | 8 | `s.ws_applid` |
| VAR-REMIX | src/base/cobol_src/DELCUS.cbl:167 | WORKING-STORAGE | 6 | `s.var_remix` |
| WS-STOREDC-CUSTOMER | src/base/cobol_src/DELCUS.cbl:175 | WORKING-STORAGE | 263 | `s.ws_storedc_customer` |
| WS-NONE-LEFT | src/base/cobol_src/DELCUS.cbl:187 | WORKING-STORAGE | 1 | `s.ws_none_left` |
| WS-EXIT-FETCH | src/base/cobol_src/DELCUS.cbl:189 | WORKING-STORAGE | 1 | `s.ws_exit_fetch` |
| SQLCODE-DISPLAY | src/base/cobol_src/DELCUS.cbl:191 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| DELACC-COMMAREA | src/base/cobol_src/DELCUS.cbl:194 | WORKING-STORAGE | 126 | `s.delacc_commarea` |
| WS-TOKEN | src/base/cobol_src/DELCUS.cbl:216 | WORKING-STORAGE | 4 | `s.ws_token` |
| WS-INDEX | src/base/cobol_src/DELCUS.cbl:217 | WORKING-STORAGE | 4 | `s.ws_index` |
| INQACCCU-PROGRAM | src/base/cobol_src/DELCUS.cbl:219 | WORKING-STORAGE | 8 | `s.inqacccu_program` |
| INQACCCU-COMMAREA | src/base/cobol_src/DELCUS.cbl:220 | WORKING-STORAGE | 1985 | `s.inqacccu_commarea` |
| STORM-DRAIN-CONDITION | src/base/cobol_src/DELCUS.cbl:223 | WORKING-STORAGE | 20 | `s.storm_drain_condition` |
| INQCUST-PROGRAM | src/base/cobol_src/DELCUS.cbl:224 | WORKING-STORAGE | 8 | `s.inqcust_program` |
| INQCUST-COMMAREA | src/base/cobol_src/DELCUS.cbl:225 | WORKING-STORAGE | 269 | `s.inqcust_commarea` |
| WS-TIME-DATA | src/base/cobol_src/DELCUS.cbl:228 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/DELCUS.cbl:235 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/DELCUS.cbl:237 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |
| DFHCOMMAREA | src/base/cobol_src/DELCUS.cbl:241 | LINKAGE | 261 | `s.dfhcommarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/DELCUS.cbl:246-246 | `premiere` |
| A010 | src/base/cobol_src/DELCUS.cbl:247-292 | `a010` |
| A999 | src/base/cobol_src/DELCUS.cbl:294-295 | `a999` |
| DELETE-ACCOUNTS | src/base/cobol_src/DELCUS.cbl:298-298 | `delete_accounts` |
| DA010 | src/base/cobol_src/DELCUS.cbl:299-316 | `da010` |
| DA999 | src/base/cobol_src/DELCUS.cbl:318-319 | `da999` |
| GET-ACCOUNTS | src/base/cobol_src/DELCUS.cbl:322-322 | `get_accounts` |
| GAC010 | src/base/cobol_src/DELCUS.cbl:323-337 | `gac010` |
| GAC999 | src/base/cobol_src/DELCUS.cbl:339-340 | `gac999` |
| DEL-CUST-VSAM | src/base/cobol_src/DELCUS.cbl:343-343 | `del_cust_vsam` |
| DCV010 | src/base/cobol_src/DELCUS.cbl:344-580 | `dcv010` |
| DCV999 | src/base/cobol_src/DELCUS.cbl:582-583 | `dcv999` |
| WRITE-PROCTRAN-CUST | src/base/cobol_src/DELCUS.cbl:586-586 | `write_proctran_cust` |
| WPC010 | src/base/cobol_src/DELCUS.cbl:587-592 | `wpc010` |
| WPC999 | src/base/cobol_src/DELCUS.cbl:593-594 | `wpc999` |
| WRITE-PROCTRAN-CUST-DB2 | src/base/cobol_src/DELCUS.cbl:597-597 | `write_proctran_cust_db2` |
| WPCD010 | src/base/cobol_src/DELCUS.cbl:598-731 | `wpcd010` |
| WPCD999 | src/base/cobol_src/DELCUS.cbl:733-734 | `wpcd999` |
| GET-ME-OUT-OF-HERE | src/base/cobol_src/DELCUS.cbl:737-737 | `get_me_out_of_here` |
| GMOFH010 | src/base/cobol_src/DELCUS.cbl:738-740 | `gmofh010` |
| GMOFH999 | src/base/cobol_src/DELCUS.cbl:742-743 | `gmofh999` |
| POPULATE-TIME-DATE | src/base/cobol_src/DELCUS.cbl:746-746 | `populate_time_date` |
| PTD010 | src/base/cobol_src/DELCUS.cbl:747-758 | `ptd010` |
| PTD999 | src/base/cobol_src/DELCUS.cbl:760-761 | `ptd999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs DELCUS, so that is what the
goldens do, several to a session.

## The programs it LINKs to

`inqcust` (INQCUST), `delacc` (DELACC), `inqacccu` (INQACCCU), `abndproc` (ABNDPROC), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: DELCUS runs on the CICS model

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
| src/base/cobol_src/DELCUS.cbl:636 | `INSERT INTO PROCTRAN ( PROCTRAN_EYECATCHER, PROCTRAN_SORTCODE, PROCTRAN_NUMBER, PROCTRAN_DATE, PROCTRAN_TIME, PROCTRAN_REF, PROCTRAN_TYPE, PROCTRAN_DESC, PROCTRAN_AMOUNT ) VALUES ( ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-PROCTRAN-EYECATCHER CHAR 4, HV-PROCTRAN-SORT-CODE CHAR 6, HV-PROCTRAN-ACC-NUMBER CHAR 8, HV-PROCTRAN-DATE CHAR 10, HV-PROCTRAN-TIME CHAR 6, HV-PROCTRAN-REF CHAR 12, HV-PROCTRAN-TYPE CHAR 3, HV-PROCTRAN-DESC CHAR 40, HV-PROCTRAN-AMOUNT DECIMAL 12 2 |  |
