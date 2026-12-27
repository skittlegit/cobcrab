# COTRTUPC: translation brief

Port `app-transaction-type-db2/cbl/COTRTUPC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COTRTUPC --out <here>`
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

- edited pictures at app-transaction-type-db2/cbl/COTRTUPC.cbl:68: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at app-transaction-type-db2/cbl/COTRTUPC.cbl:118: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-MISC-STORAGE | app-transaction-type-db2/cbl/COTRTUPC.cbl:35 | WORKING-STORAGE | 693 | `s.ws_misc_storage` |
| WS-LITERALS | app-transaction-type-db2/cbl/COTRTUPC.cbl:200 | WORKING-STORAGE | 141 | `s.ws_literals` |
| CC-WORK-AREAS | cpy/CVCRD01Y.cpy:1 | WORKING-STORAGE | 213 | `s.cc_work_areas` |
| LIT-ALL-ALPHA-FROM | app-transaction-type-db2/cbl/COTRTUPC.cbl:249 | WORKING-STORAGE | 52 | `s.lit_all_alpha_from` |
| LIT-ALL-ALPHANUM-FROM | app-transaction-type-db2/cbl/COTRTUPC.cbl:250 | WORKING-STORAGE | 62 | `s.lit_all_alphanum_from` |
| LIT-ALL-NUM-FROM | app-transaction-type-db2/cbl/COTRTUPC.cbl:251 | WORKING-STORAGE | 10 | `s.lit_all_num_from` |
| LIT-ALPHA-SPACES-TO | app-transaction-type-db2/cbl/COTRTUPC.cbl:252 | WORKING-STORAGE | 52 | `s.lit_alpha_spaces_to` |
| LIT-ALPHANUM-SPACES-TO | app-transaction-type-db2/cbl/COTRTUPC.cbl:253 | WORKING-STORAGE | 62 | `s.lit_alphanum_spaces_to` |
| LIT-NUM-SPACES-TO | app-transaction-type-db2/cbl/COTRTUPC.cbl:254 | WORKING-STORAGE | 10 | `s.lit_num_spaces_to` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| CTRTUPAI | app-transaction-type-db2/cpy-bms/COTRTUP.cpy:17 | WORKING-STORAGE | 454 | `s.ctrtupai` |
| CTRTUPAO | app-transaction-type-db2/cpy-bms/COTRTUP.cpy:109 | WORKING-STORAGE | 454 | `s.ctrtupao()`, a view of `ctrtupai` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| ABEND-DATA | cpy/CSMSG02Y.cpy:21 | WORKING-STORAGE | 134 | `s.abend_data` |
| SEC-USER-DATA | cpy/CSUSR01Y.cpy:17 | WORKING-STORAGE | 80 | `s.sec_user_data` |
| DCLTRANSACTION-TYPE | app-transaction-type-db2/dcl/DCLTRTYP.dcl:35 | WORKING-STORAGE | 54 | `s.dcltransaction_type` |
| DCLTRANSACTION-TYPE-CATEGORY | app-transaction-type-db2/dcl/DCLTRCAT.dcl:36 | WORKING-STORAGE | 58 | `s.dcltransaction_type_category` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 160 | `s.carddemo_commarea` |
| WS-THIS-PROGCOMMAREA | app-transaction-type-db2/cbl/COTRTUPC.cbl:294 | WORKING-STORAGE | 105 | `s.ws_this_progcommarea` |
| WS-COMMAREA | app-transaction-type-db2/cbl/COTRTUPC.cbl:336 | WORKING-STORAGE | 2000 | `s.ws_commarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0000-MAIN | app-transaction-type-db2/cbl/COTRTUPC.cbl:345-557 | `p0000_main` |
| COMMON-RETURN | app-transaction-type-db2/cbl/COTRTUPC.cbl:559-572 | `common_return` |
| 0000-MAIN-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:573-575 | `p0000_main_exit` |
| 0001-CHECK-PFKEYS | app-transaction-type-db2/cbl/COTRTUPC.cbl:577-618 | `p0001_check_pfkeys` |
| 0001-CHECK-PFKEYS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:621-623 | `p0001_check_pfkeys_exit` |
| 1000-PROCESS-INPUTS | app-transaction-type-db2/cbl/COTRTUPC.cbl:625-637 | `p1000_process_inputs` |
| 1000-PROCESS-INPUTS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:638-640 | `p1000_process_inputs_exit` |
| 1100-RECEIVE-MAP | app-transaction-type-db2/cbl/COTRTUPC.cbl:641-648 | `p1100_receive_map` |
| 1100-RECEIVE-MAP-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:649-650 | `p1100_receive_map_exit` |
| 1150-STORE-MAP-IN-NEW | app-transaction-type-db2/cbl/COTRTUPC.cbl:652-685 | `p1150_store_map_in_new` |
| 1150-STORE-MAP-IN-NEW-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:686-688 | `p1150_store_map_in_new_exit` |
| 1200-EDIT-MAP-INPUTS | app-transaction-type-db2/cbl/COTRTUPC.cbl:689-777 | `p1200_edit_map_inputs` |
| 1200-EDIT-MAP-INPUTS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:779-781 | `p1200_edit_map_inputs_exit` |
| 1205-COMPARE-OLD-NEW | app-transaction-type-db2/cbl/COTRTUPC.cbl:783-812 | `p1205_compare_old_new` |
| 1205-COMPARE-OLD-NEW-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:814-819 | `p1205_compare_old_new_exit` |
| 1210-EDIT-TRANTYPE | app-transaction-type-db2/cbl/COTRTUPC.cbl:820-843 | `p1210_edit_trantype` |
| 1210-EDIT-TRANTYPE-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:845-847 | `p1210_edit_trantype_exit` |
| 1230-EDIT-ALPHANUM-REQD | app-transaction-type-db2/cbl/COTRTUPC.cbl:849-902 | `p1230_edit_alphanum_reqd` |
| 1230-EDIT-ALPHANUM-REQD-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:903-905 | `p1230_edit_alphanum_reqd_exit` |
| 1245-EDIT-NUM-REQD | app-transaction-type-db2/cbl/COTRTUPC.cbl:907-973 | `p1245_edit_num_reqd` |
| 1245-EDIT-NUM-REQD-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:974-976 | `p1245_edit_num_reqd_exit` |
| 2000-DECIDE-ACTION | app-transaction-type-db2/cbl/COTRTUPC.cbl:978-1082 | `p2000_decide_action` |
| 2000-DECIDE-ACTION-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1083-1085 | `p2000_decide_action_exit` |
| 3000-SEND-MAP | app-transaction-type-db2/cbl/COTRTUPC.cbl:1089-1104 | `p3000_send_map` |
| 3000-SEND-MAP-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1106-1108 | `p3000_send_map_exit` |
| 3100-SCREEN-INIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1110-1134 | `p3100_screen_init` |
| 3100-SCREEN-INIT-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1136-1138 | `p3100_screen_init_exit` |
| 3200-SETUP-SCREEN-VARS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1140-1171 | `p3200_setup_screen_vars` |
| 3200-SETUP-SCREEN-VARS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1172-1174 | `p3200_setup_screen_vars_exit` |
| 3201-SHOW-INITIAL-VALUES | app-transaction-type-db2/cbl/COTRTUPC.cbl:1176-1179 | `p3201_show_initial_values` |
| 3201-SHOW-INITIAL-VALUES-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1181-1183 | `p3201_show_initial_values_exit` |
| 3202-SHOW-ORIGINAL-VALUES | app-transaction-type-db2/cbl/COTRTUPC.cbl:1185-1192 | `p3202_show_original_values` |
| 3202-SHOW-ORIGINAL-VALUES-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1194-1196 | `p3202_show_original_values_exit` |
| 3203-SHOW-UPDATED-VALUES | app-transaction-type-db2/cbl/COTRTUPC.cbl:1197-1201 | `p3203_show_updated_values` |
| 3203-SHOW-UPDATED-VALUES-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1203-1205 | `p3203_show_updated_values_exit` |
| 3250-SETUP-INFOMSG | app-transaction-type-db2/cbl/COTRTUPC.cbl:1210-1265 | `p3250_setup_infomsg` |
| 3250-SETUP-INFOMSG-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1266-1268 | `p3250_setup_infomsg_exit` |
| 3300-SETUP-SCREEN-ATTRS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1269-1363 | `p3300_setup_screen_attrs` |
| 3300-SETUP-SCREEN-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1364-1366 | `p3300_setup_screen_attrs_exit` |
| 3310-PROTECT-ALL-ATTRS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1368-1372 | `p3310_protect_all_attrs` |
| 3310-PROTECT-ALL-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1373-1375 | `p3310_protect_all_attrs_exit` |
| 3320-UNPROTECT-FEW-ATTRS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1377-1381 | `p3320_unprotect_few_attrs` |
| 3320-UNPROTECT-FEW-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1382-1384 | `p3320_unprotect_few_attrs_exit` |
| 3390-SETUP-INFOMSG-ATTRS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1386-1392 | `p3390_setup_infomsg_attrs` |
| 3390-SETUP-INFOMSG-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1393-1395 | `p3390_setup_infomsg_attrs_exit` |
| 3391-SETUP-PFKEY-ATTRS | app-transaction-type-db2/cbl/COTRTUPC.cbl:1397-1423 | `p3391_setup_pfkey_attrs` |
| 3391-SETUP-PFKEY-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1424-1426 | `p3391_setup_pfkey_attrs_exit` |
| 3400-SEND-SCREEN | app-transaction-type-db2/cbl/COTRTUPC.cbl:1428-1441 | `p3400_send_screen` |
| 3400-SEND-SCREEN-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1442-1444 | `p3400_send_screen_exit` |
| 9000-READ-TRANTYPE | app-transaction-type-db2/cbl/COTRTUPC.cbl:1447-1463 | `p9000_read_trantype` |
| 9000-READ-TRANTYPE-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1466-1468 | `p9000_read_trantype_exit` |
| 9100-GET-TRANSACTION-TYPE | app-transaction-type-db2/cbl/COTRTUPC.cbl:1469-1511 | `p9100_get_transaction_type` |
| 9100-GET-TRANSACTION-TYPE-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1512-1514 | `p9100_get_transaction_type_exit` |
| 9500-STORE-FETCHED-DATA | app-transaction-type-db2/cbl/COTRTUPC.cbl:1517-1527 | `p9500_store_fetched_data` |
| 9500-STORE-FETCHED-DATA-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1528-1530 | `p9500_store_fetched_data_exit` |
| 9600-WRITE-PROCESSING | app-transaction-type-db2/cbl/COTRTUPC.cbl:1531-1592 | `p9600_write_processing` |
| 9600-WRITE-PROCESSING-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1593-1595 | `p9600_write_processing_exit` |
| 9700-INSERT-RECORD | app-transaction-type-db2/cbl/COTRTUPC.cbl:1596-1620 | `p9700_insert_record` |
| 9700-INSERT-RECORD-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1621-1623 | `p9700_insert_record_exit` |
| 9800-DELETE-PROCESSING | app-transaction-type-db2/cbl/COTRTUPC.cbl:1624-1663 | `p9800_delete_processing` |
| 9800-DELETE-PROCESSING-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1664-1672 | `p9800_delete_processing_exit` |
| YYYY-STORE-PFKEY | cpy/CSSTRPFY.cpy:17-79 | `yyyy_store_pfkey` |
| YYYY-STORE-PFKEY-EXIT | cpy/CSSTRPFY.cpy:80-85 | `yyyy_store_pfkey_exit` |
| ABEND-ROUTINE | app-transaction-type-db2/cbl/COTRTUPC.cbl:1675-1698 | `abend_routine` |
| ABEND-ROUTINE-EXIT | app-transaction-type-db2/cbl/COTRTUPC.cbl:1699-1701 | `abend_routine_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Online: COTRTUPC runs on the CICS model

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
| app-transaction-type-db2/cbl/COTRTUPC.cbl:1475 | `SELECT TR_TYPE ,TR_DESCRIPTION FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?` | DCL-TR-TYPE CHAR 2 | DCL-TR-TYPE CHAR 2, DCL-TR-DESCRIPTION VARCHAR 50 |
| app-transaction-type-db2/cbl/COTRTUPC.cbl:1544 | `UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?` | DCL-TR-DESCRIPTION VARCHAR 50, DCL-TR-TYPE CHAR 2 |  |
| app-transaction-type-db2/cbl/COTRTUPC.cbl:1597 | `INSERT INTO CARDDEMO.TRANSACTION_TYPE (TR_TYPE, TR_DESCRIPTION) VALUES ( ? ,?)` | DCL-TR-TYPE CHAR 2, DCL-TR-DESCRIPTION VARCHAR 50 |  |
| app-transaction-type-db2/cbl/COTRTUPC.cbl:1627 | `DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?` | DCL-TR-TYPE CHAR 2 |  |
