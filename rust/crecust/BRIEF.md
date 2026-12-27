# CRECUST: translation brief

Port `src/base/cobol_src/CRECUST.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CRECUST --out <here>`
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

CALLs: CEEDAYS, CEELOCT.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| SORTCODE | src/base/cobol_copy/SORTCODE.cpy:7 | WORKING-STORAGE | 6 | `s.sortcode` |
| SYSIDERR-RETRY | src/base/cobol_src/CRECUST.cbl:59 | WORKING-STORAGE | 3 | `s.sysiderr_retry` |
| HOST-PROCTRAN-ROW | src/base/cobol_src/CRECUST.cbl:67 | WORKING-STORAGE | 96 | `s.host_proctran_row` |
| PROCTRAN-AREA | src/base/cobol_src/CRECUST.cbl:83 | WORKING-STORAGE | 99 | `s.proctran_area` |
| PROCTRAN-RIDFLD | src/base/cobol_src/CRECUST.cbl:86 | WORKING-STORAGE | 4 | `s.proctran_ridfld` |
| WS-CICS-WORK-AREA | src/base/cobol_src/CRECUST.cbl:88 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| WS-CUSTOMER-NO-NUM | src/base/cobol_src/CRECUST.cbl:92 | WORKING-STORAGE | 10 | `s.ws_customer_no_num` |
| WS-TIME-DATA | src/base/cobol_src/CRECUST.cbl:94 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/CRECUST.cbl:101 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/CRECUST.cbl:102 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |
| FILE-RETRY | src/base/cobol_src/CRECUST.cbl:106 | WORKING-STORAGE | 3 | `s.file_retry` |
| WS-EXIT-RETRY-LOOP | src/base/cobol_src/CRECUST.cbl:107 | WORKING-STORAGE | 1 | `s.ws_exit_retry_loop` |
| OUTPUT-DATA | src/base/cobol_src/CRECUST.cbl:109 | WORKING-STORAGE | 259 | `s.output_data` |
| RETURN-DATA | src/base/cobol_src/CRECUST.cbl:112 | WORKING-STORAGE | 242 | `s.return_data` |
| CUSTOMER-KY | src/base/cobol_src/CRECUST.cbl:120 | WORKING-STORAGE | 16 | `s.customer_ky` |
| RANDOM-CUSTOMER | src/base/cobol_src/CRECUST.cbl:124 | WORKING-STORAGE | 10 | `s.random_customer` |
| HIGHEST-CUST-NUMBER | src/base/cobol_src/CRECUST.cbl:125 | WORKING-STORAGE | 10 | `s.highest_cust_number` |
| EXIT-VSAM-READ | src/base/cobol_src/CRECUST.cbl:127 | WORKING-STORAGE | 1 | `s.exit_vsam_read` |
| EXIT-DB2-READ | src/base/cobol_src/CRECUST.cbl:128 | WORKING-STORAGE | 1 | `s.exit_db2_read` |
| WS-V-RETRIED | src/base/cobol_src/CRECUST.cbl:130 | WORKING-STORAGE | 1 | `s.ws_v_retried` |
| WS-D-RETRIED | src/base/cobol_src/CRECUST.cbl:131 | WORKING-STORAGE | 1 | `s.ws_d_retried` |
| SQLCODE-DISPLAY | src/base/cobol_src/CRECUST.cbl:133 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| NCS-CUST-NO-STUFF | src/base/cobol_src/CRECUST.cbl:140 | WORKING-STORAGE | 34 | `s.ncs_cust_no_stuff` |
| WS-DISP-CUST-NO-VAL | src/base/cobol_src/CRECUST.cbl:156 | WORKING-STORAGE | 18 | `s.ws_disp_cust_no_val` |
| WS-CUST-REC-LEN | src/base/cobol_src/CRECUST.cbl:158 | WORKING-STORAGE | 2 | `s.ws_cust_rec_len` |
| NCS-UPDATED | src/base/cobol_src/CRECUST.cbl:161 | WORKING-STORAGE | 1 | `s.ncs_updated` |
| WS-U-TIME | src/base/cobol_src/CRECUST.cbl:163 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/CRECUST.cbl:164 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/CRECUST.cbl:165 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/CRECUST.cbl:172 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| STORED-SORTCODE | src/base/cobol_src/CRECUST.cbl:179 | WORKING-STORAGE | 6 | `s.stored_sortcode` |
| STORED-CUSTNO | src/base/cobol_src/CRECUST.cbl:180 | WORKING-STORAGE | 10 | `s.stored_custno` |
| STORED-NAME | src/base/cobol_src/CRECUST.cbl:181 | WORKING-STORAGE | 60 | `s.stored_name` |
| STORED-DOB | src/base/cobol_src/CRECUST.cbl:182 | WORKING-STORAGE | 10 | `s.stored_dob` |
| WS-EIBTASKN12 | src/base/cobol_src/CRECUST.cbl:184 | WORKING-STORAGE | 12 | `s.ws_eibtaskn12` |
| PROCTRAN-RETRY | src/base/cobol_src/CRECUST.cbl:185 | WORKING-STORAGE | 3 | `s.proctran_retry` |
| CUSTOMER-KY2 | src/base/cobol_src/CRECUST.cbl:187 | WORKING-STORAGE | 16 | `s.customer_ky2` |
| CUSTOMER-KY2-BYTES | src/base/cobol_src/CRECUST.cbl:191 | WORKING-STORAGE | 16 | `s.customer_ky2_bytes()`, a view of `customer_ky2` |
| HIGHEST-CUST-NUMBER | src/base/cobol_src/CRECUST.cbl:194 | WORKING-STORAGE | 10 | `s.highest_cust_number_194` |
| WS-CC-CNT | src/base/cobol_src/CRECUST.cbl:195 | WORKING-STORAGE | 1 | `s.ws_cc_cnt` |
| WS-FINISHED-FETCHING | src/base/cobol_src/CRECUST.cbl:196 | WORKING-STORAGE | 1 | `s.ws_finished_fetching` |
| WS-RETRIEVED-CNT | src/base/cobol_src/CRECUST.cbl:197 | WORKING-STORAGE | 1 | `s.ws_retrieved_cnt` |
| WS-CHANNEL-NAME | src/base/cobol_src/CRECUST.cbl:198 | WORKING-STORAGE | 16 | `s.ws_channel_name` |
| WS-CREDIT-CHECK-ERROR | src/base/cobol_src/CRECUST.cbl:199 | WORKING-STORAGE | 1 | `s.ws_credit_check_error` |
| WS-ACTUAL-CS-SCR | src/base/cobol_src/CRECUST.cbl:200 | WORKING-STORAGE | 6 | `s.ws_actual_cs_scr` |
| WS-TOTAL-CS-SCR | src/base/cobol_src/CRECUST.cbl:201 | WORKING-STORAGE | 6 | `s.ws_total_cs_scr` |
| WS-CHILD-TOKENS | src/base/cobol_src/CRECUST.cbl:203 | WORKING-STORAGE | 32 | `s.ws_child_tokens` |
| WS-ANY-CHILD-FETCH-CHAN | src/base/cobol_src/CRECUST.cbl:207 | WORKING-STORAGE | 16 | `s.ws_any_child_fetch_chan` |
| WS-ANY-CHILD-FETCH-ABCODE | src/base/cobol_src/CRECUST.cbl:208 | WORKING-STORAGE | 4 | `s.ws_any_child_fetch_abcode` |
| WS-CHILD-ISSUED-CNT | src/base/cobol_src/CRECUST.cbl:209 | WORKING-STORAGE | 1 | `s.ws_child_issued_cnt` |
| WS-CHILD-ARRAY | src/base/cobol_src/CRECUST.cbl:211 | WORKING-STORAGE | 288 | `s.ws_child_array` |
| WS-CHILD-RECEIVED-CNT | src/base/cobol_src/CRECUST.cbl:216 | WORKING-STORAGE | 1 | `s.ws_child_received_cnt` |
| WS-RECEIVE-CHILD-ARRAY | src/base/cobol_src/CRECUST.cbl:217 | WORKING-STORAGE | 144 | `s.ws_receive_child_array` |
| WS-CHILD-FETCH-COMPST | src/base/cobol_src/CRECUST.cbl:221 | WORKING-STORAGE | 4 | `s.ws_child_fetch_compst` |
| WS-CHILD-DATA | src/base/cobol_src/CRECUST.cbl:223 | WORKING-STORAGE | 261 | `s.ws_child_data` |
| WS-CONTAINER-NAME | src/base/cobol_src/CRECUST.cbl:245 | WORKING-STORAGE | 16 | `s.ws_container_name` |
| WS-CHILD-CONTAINER-LEN | src/base/cobol_src/CRECUST.cbl:246 | WORKING-STORAGE | 4 | `s.ws_child_container_len` |
| WS-RUN-TRANSID | src/base/cobol_src/CRECUST.cbl:248 | WORKING-STORAGE | 4 | `s.ws_run_transid` |
| CICSTSLEVEL | src/base/cobol_src/CRECUST.cbl:250 | WORKING-STORAGE | 6 | `s.cicstslevel` |
| WS-CICSTS-LEVEL-DATA | src/base/cobol_src/CRECUST.cbl:252 | WORKING-STORAGE | 6 | `s.ws_cicsts_level_data` |
| WS-CURRENT-DATE-DATA | src/base/cobol_src/CRECUST.cbl:259 | WORKING-STORAGE | 20 | `s.ws_current_date_data` |
| WS-CURRENT-DATE-9 | src/base/cobol_src/CRECUST.cbl:271 | WORKING-STORAGE | 8 | `s.ws_current_date_9` |
| WS-TODAY-INT | src/base/cobol_src/CRECUST.cbl:272 | WORKING-STORAGE | 8 | `s.ws_today_int` |
| WS-REVIEW-DATE-ADD | src/base/cobol_src/CRECUST.cbl:273 | WORKING-STORAGE | 2 | `s.ws_review_date_add` |
| WS-NEW-REVIEW-DATE-INT | src/base/cobol_src/CRECUST.cbl:274 | WORKING-STORAGE | 8 | `s.ws_new_review_date_int` |
| WS-NEW-REVIEW-YYYYMMDD | src/base/cobol_src/CRECUST.cbl:275 | WORKING-STORAGE | 8 | `s.ws_new_review_yyyymmdd` |
| WS-PUT-CONT-NAME | src/base/cobol_src/CRECUST.cbl:276 | WORKING-STORAGE | 16 | `s.ws_put_cont_name` |
| WS-PUT-CONT-LEN | src/base/cobol_src/CRECUST.cbl:277 | WORKING-STORAGE | 4 | `s.ws_put_cont_len` |
| WS-SEED | src/base/cobol_src/CRECUST.cbl:280 | WORKING-STORAGE | 8 | `s.ws_seed` |
| STORM-DRAIN-CONDITION | src/base/cobol_src/CRECUST.cbl:282 | WORKING-STORAGE | 20 | `s.storm_drain_condition` |
| WS-DATE-OF-BIRTH-ERROR | src/base/cobol_src/CRECUST.cbl:284 | WORKING-STORAGE | 1 | `s.ws_date_of_birth_error` |
| WS-DATE-OF-BIRTH-LILLIAN | src/base/cobol_src/CRECUST.cbl:285 | WORKING-STORAGE | 4 | `s.ws_date_of_birth_lillian` |
| DATE-OF-BIRTH-FORMAT | src/base/cobol_src/CRECUST.cbl:287 | WORKING-STORAGE | 10 | `s.date_of_birth_format` |
| DATE-OF-BIRTH-FOR-CEEDAYS | src/base/cobol_src/CRECUST.cbl:293 | WORKING-STORAGE | 10 | `s.date_of_birth_for_ceedays` |
| FC | src/base/cobol_src/CRECUST.cbl:301 | WORKING-STORAGE | 12 | `s.fc` |
| WS-TODAY-LILLIAN | src/base/cobol_src/CRECUST.cbl:315 | WORKING-STORAGE | 4 | `s.ws_today_lillian` |
| WS-TODAY-SECONDS | src/base/cobol_src/CRECUST.cbl:316 | WORKING-STORAGE | 8 | `s.ws_today_seconds` |
| WS-TODAY-GREGORIAN | src/base/cobol_src/CRECUST.cbl:317 | WORKING-STORAGE | 17 | `s.ws_today_gregorian` |
| CHRDATE | src/base/cobol_src/CRECUST.cbl:326 | WORKING-STORAGE | 258 | `s.chrdate` |
| PICSTR | src/base/cobol_src/CRECUST.cbl:333 | WORKING-STORAGE | 258 | `s.picstr` |
| LILIAN | src/base/cobol_src/CRECUST.cbl:340 | WORKING-STORAGE | 4 | `s.lilian` |
| WS-CUSTOMER-AGE | src/base/cobol_src/CRECUST.cbl:342 | WORKING-STORAGE | 4 | `s.ws_customer_age` |
| CUSTOMER-CONTROL | src/base/cobol_src/CRECUST.cbl:344 | WORKING-STORAGE | 259 | `s.customer_control` |
| WS-UNSTR-TITLE | src/base/cobol_src/CRECUST.cbl:347 | WORKING-STORAGE | 9 | `s.ws_unstr_title` |
| WS-TITLE-VALID | src/base/cobol_src/CRECUST.cbl:348 | WORKING-STORAGE | 1 | `s.ws_title_valid` |
| DFHCOMMAREA | src/base/cobol_src/CRECUST.cbl:352 | LINKAGE | 261 | `s.dfhcommarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/CRECUST.cbl:357-357 | `premiere` |
| P010 | src/base/cobol_src/CRECUST.cbl:358-475 | `p010` |
| P999 | src/base/cobol_src/CRECUST.cbl:477-478 | `p999` |
| POPULATE-TIME-DATE | src/base/cobol_src/CRECUST.cbl:481-481 | `populate_time_date` |
| PTD010 | src/base/cobol_src/CRECUST.cbl:482-493 | `ptd010` |
| PTD999 | src/base/cobol_src/CRECUST.cbl:495-496 | `ptd999` |
| ENQ-NAMED-COUNTER | src/base/cobol_src/CRECUST.cbl:499-499 | `enq_named_counter` |
| ENC010 | src/base/cobol_src/CRECUST.cbl:500-515 | `enc010` |
| ENC999 | src/base/cobol_src/CRECUST.cbl:517-518 | `enc999` |
| DEQ-NAMED-COUNTER | src/base/cobol_src/CRECUST.cbl:521-521 | `deq_named_counter` |
| DNC010 | src/base/cobol_src/CRECUST.cbl:522-540 | `dnc010` |
| DNC999 | src/base/cobol_src/CRECUST.cbl:542-543 | `dnc999` |
| UPD-NCS | src/base/cobol_src/CRECUST.cbl:546-546 | `upd_ncs` |
| UN010 | src/base/cobol_src/CRECUST.cbl:547-555 | `un010` |
| UN999 | src/base/cobol_src/CRECUST.cbl:557-558 | `un999` |
| CREDIT-CHECK | src/base/cobol_src/CRECUST.cbl:563-563 | `credit_check` |
| CC010 | src/base/cobol_src/CRECUST.cbl:564-1062 | `cc010` |
| CC999 | src/base/cobol_src/CRECUST.cbl:1065-1066 | `cc999` |
| WRITE-CUSTOMER-VSAM | src/base/cobol_src/CRECUST.cbl:1069-1069 | `write_customer_vsam` |
| WCV010 | src/base/cobol_src/CRECUST.cbl:1070-1173 | `wcv010` |
| WCV999 | src/base/cobol_src/CRECUST.cbl:1175-1176 | `wcv999` |
| WRITE-PROCTRAN | src/base/cobol_src/CRECUST.cbl:1179-1179 | `write_proctran` |
| WP010 | src/base/cobol_src/CRECUST.cbl:1180-1181 | `wp010` |
| WP999 | src/base/cobol_src/CRECUST.cbl:1183-1184 | `wp999` |
| WRITE-PROCTRAN-DB2 | src/base/cobol_src/CRECUST.cbl:1187-1187 | `write_proctran_db2` |
| WPD010 | src/base/cobol_src/CRECUST.cbl:1188-1323 | `wpd010` |
| WPD999 | src/base/cobol_src/CRECUST.cbl:1325-1326 | `wpd999` |
| GET-ME-OUT-OF-HERE | src/base/cobol_src/CRECUST.cbl:1329-1329 | `get_me_out_of_here` |
| GMOFH010 | src/base/cobol_src/CRECUST.cbl:1330-1335 | `gmofh010` |
| GMOFH999 | src/base/cobol_src/CRECUST.cbl:1337-1338 | `gmofh999` |
| GET-LAST-CUSTOMER-VSAM | src/base/cobol_src/CRECUST.cbl:1341-1341 | `get_last_customer_vsam` |
| GLCV010 | src/base/cobol_src/CRECUST.cbl:1342-1416 | `glcv010` |
| GLCV999 | src/base/cobol_src/CRECUST.cbl:1418-1419 | `glcv999` |
| DATE-OF-BIRTH-CHECK | src/base/cobol_src/CRECUST.cbl:1422-1422 | `date_of_birth_check` |
| DOBC010 | src/base/cobol_src/CRECUST.cbl:1423-1475 | `dobc010` |
| DOBC999 | src/base/cobol_src/CRECUST.cbl:1477-1478 | `dobc999` |
| POPULATE-TIME-DATE2 | src/base/cobol_src/CRECUST.cbl:1481-1481 | `populate_time_date2` |
| PTD2010 | src/base/cobol_src/CRECUST.cbl:1482-1494 | `ptd2010` |
| PTD2999 | src/base/cobol_src/CRECUST.cbl:1496-1497 | `ptd2999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs CRECUST, so that is what the
goldens do, several to a session.

## The programs it LINKs to

`abndproc` (ABNDPROC), `crdtagy1` (CRDTAGY1), `crdtagy2` (CRDTAGY2), `crdtagy3` (CRDTAGY3), `crdtagy4` (CRDTAGY4), `crdtagy5` (CRDTAGY5), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## CALL 'CEEDAYS'

A Language Environment service, in the model (`cobol_cics::le`, which says
what it is written from): `self.cics.ceedays(...)` logs the CALL, as
the original's does.

## CALL 'CEELOCT'

A Language Environment service, in the model (`cobol_cics::le`, which says
what it is written from): `self.cics.ceeloct(...)` logs the CALL, as
the original's does.

## Online: CRECUST runs on the CICS model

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
| src/base/cobol_src/CRECUST.cbl:1226 | `INSERT INTO PROCTRAN ( PROCTRAN_EYECATCHER, PROCTRAN_SORTCODE, PROCTRAN_NUMBER, PROCTRAN_DATE, PROCTRAN_TIME, PROCTRAN_REF, PROCTRAN_TYPE, PROCTRAN_DESC, PROCTRAN_AMOUNT ) VALUES ( ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-PROCTRAN-EYECATCHER CHAR 4, HV-PROCTRAN-SORT-CODE CHAR 6, HV-PROCTRAN-ACC-NUMBER CHAR 8, HV-PROCTRAN-DATE CHAR 10, HV-PROCTRAN-TIME CHAR 6, HV-PROCTRAN-REF CHAR 12, HV-PROCTRAN-TYPE CHAR 3, HV-PROCTRAN-DESC CHAR 40, HV-PROCTRAN-AMOUNT DECIMAL 12 2 |  |
