# COCRDUPC: translation brief

Port `cbl/COCRDUPC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COCRDUPC --out <here>`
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
| WS-MISC-STORAGE | cbl/COCRDUPC.cbl:36 | WORKING-STORAGE | 895 | `s.ws_misc_storage` |
| WS-LITERALS | cbl/COCRDUPC.cbl:218 | WORKING-STORAGE | 277 | `s.ws_literals` |
| CC-WORK-AREAS | cpy/CVCRD01Y.cpy:1 | WORKING-STORAGE | 213 | `s.cc_work_areas` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 160 | `s.carddemo_commarea` |
| WS-THIS-PROGCOMMAREA | cbl/COCRDUPC.cbl:274 | WORKING-STORAGE | 329 | `s.ws_this_progcommarea` |
| WS-COMMAREA | cbl/COCRDUPC.cbl:324 | WORKING-STORAGE | 2000 | `s.ws_commarea` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| CCRDUPAI | cpy-bms/COCRDUP.CPY:17 | WORKING-STORAGE | 484 | `s.ccrdupai` |
| CCRDUPAO | cpy-bms/COCRDUP.CPY:121 | WORKING-STORAGE | 484 | `s.ccrdupao()`, a view of `ccrdupai` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| ABEND-DATA | cpy/CSMSG02Y.cpy:21 | WORKING-STORAGE | 134 | `s.abend_data` |
| SEC-USER-DATA | cpy/CSUSR01Y.cpy:17 | WORKING-STORAGE | 80 | `s.sec_user_data` |
| CARD-RECORD | cpy/CVACT02Y.cpy:4 | WORKING-STORAGE | 150 | `s.card_record` |
| CUSTOMER-RECORD | cpy/CVCUS01Y.cpy:4 | WORKING-STORAGE | 500 | `s.customer_record` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0000-MAIN | cbl/COCRDUPC.cbl:367-544 | `p0000_main` |
| COMMON-RETURN | cbl/COCRDUPC.cbl:546-559 | `common_return` |
| 0000-MAIN-EXIT | cbl/COCRDUPC.cbl:560-562 | `p0000_main_exit` |
| 1000-PROCESS-INPUTS | cbl/COCRDUPC.cbl:564-573 | `p1000_process_inputs` |
| 1000-PROCESS-INPUTS-EXIT | cbl/COCRDUPC.cbl:575-577 | `p1000_process_inputs_exit` |
| 1100-RECEIVE-MAP | cbl/COCRDUPC.cbl:578-636 | `p1100_receive_map` |
| 1100-RECEIVE-MAP-EXIT | cbl/COCRDUPC.cbl:638-640 | `p1100_receive_map_exit` |
| 1200-EDIT-MAP-INPUTS | cbl/COCRDUPC.cbl:641-715 | `p1200_edit_map_inputs` |
| 1200-EDIT-MAP-INPUTS-EXIT | cbl/COCRDUPC.cbl:717-719 | `p1200_edit_map_inputs_exit` |
| 1210-EDIT-ACCOUNT | cbl/COCRDUPC.cbl:721-756 | `p1210_edit_account` |
| 1210-EDIT-ACCOUNT-EXIT | cbl/COCRDUPC.cbl:758-760 | `p1210_edit_account_exit` |
| 1220-EDIT-CARD | cbl/COCRDUPC.cbl:762-800 | `p1220_edit_card` |
| 1220-EDIT-CARD-EXIT | cbl/COCRDUPC.cbl:802-804 | `p1220_edit_card_exit` |
| 1230-EDIT-NAME | cbl/COCRDUPC.cbl:806-840 | `p1230_edit_name` |
| 1230-EDIT-NAME-EXIT | cbl/COCRDUPC.cbl:841-843 | `p1230_edit_name_exit` |
| 1240-EDIT-CARDSTATUS | cbl/COCRDUPC.cbl:845-873 | `p1240_edit_cardstatus` |
| 1240-EDIT-CARDSTATUS-EXIT | cbl/COCRDUPC.cbl:874-876 | `p1240_edit_cardstatus_exit` |
| 1250-EDIT-EXPIRY-MON | cbl/COCRDUPC.cbl:877-908 | `p1250_edit_expiry_mon` |
| 1250-EDIT-EXPIRY-MON-EXIT | cbl/COCRDUPC.cbl:910-912 | `p1250_edit_expiry_mon_exit` |
| 1260-EDIT-EXPIRY-YEAR | cbl/COCRDUPC.cbl:913-944 | `p1260_edit_expiry_year` |
| 1260-EDIT-EXPIRY-YEAR-EXIT | cbl/COCRDUPC.cbl:945-947 | `p1260_edit_expiry_year_exit` |
| 2000-DECIDE-ACTION | cbl/COCRDUPC.cbl:948-1028 | `p2000_decide_action` |
| 2000-DECIDE-ACTION-EXIT | cbl/COCRDUPC.cbl:1029-1031 | `p2000_decide_action_exit` |
| 3000-SEND-MAP | cbl/COCRDUPC.cbl:1035-1046 | `p3000_send_map` |
| 3000-SEND-MAP-EXIT | cbl/COCRDUPC.cbl:1048-1050 | `p3000_send_map_exit` |
| 3100-SCREEN-INIT | cbl/COCRDUPC.cbl:1052-1076 | `p3100_screen_init` |
| 3100-SCREEN-INIT-EXIT | cbl/COCRDUPC.cbl:1078-1080 | `p3100_screen_init_exit` |
| 3200-SETUP-SCREEN-VARS | cbl/COCRDUPC.cbl:1082-1134 | `p3200_setup_screen_vars` |
| 3200-SETUP-SCREEN-VARS-EXIT | cbl/COCRDUPC.cbl:1135-1137 | `p3200_setup_screen_vars_exit` |
| 3250-SETUP-INFOMSG | cbl/COCRDUPC.cbl:1138-1164 | `p3250_setup_infomsg` |
| 3250-SETUP-INFOMSG-EXIT | cbl/COCRDUPC.cbl:1165-1167 | `p3250_setup_infomsg_exit` |
| 3300-SETUP-SCREEN-ATTRS | cbl/COCRDUPC.cbl:1168-1318 | `p3300_setup_screen_attrs` |
| 3300-SETUP-SCREEN-ATTRS-EXIT | cbl/COCRDUPC.cbl:1319-1321 | `p3300_setup_screen_attrs_exit` |
| 3400-SEND-SCREEN | cbl/COCRDUPC.cbl:1324-1337 | `p3400_send_screen` |
| 3400-SEND-SCREEN-EXIT | cbl/COCRDUPC.cbl:1338-1340 | `p3400_send_screen_exit` |
| 9000-READ-DATA | cbl/COCRDUPC.cbl:1343-1370 | `p9000_read_data` |
| 9000-READ-DATA-EXIT | cbl/COCRDUPC.cbl:1372-1374 | `p9000_read_data_exit` |
| 9100-GETCARD-BYACCTCARD | cbl/COCRDUPC.cbl:1376-1413 | `p9100_getcard_byacctcard` |
| 9100-GETCARD-BYACCTCARD-EXIT | cbl/COCRDUPC.cbl:1415-1417 | `p9100_getcard_byacctcard_exit` |
| 9200-WRITE-PROCESSING | cbl/COCRDUPC.cbl:1420-1493 | `p9200_write_processing` |
| 9200-WRITE-PROCESSING-EXIT | cbl/COCRDUPC.cbl:1494-1496 | `p9200_write_processing_exit` |
| 9300-CHECK-CHANGE-IN-REC | cbl/COCRDUPC.cbl:1498-1520 | `p9300_check_change_in_rec` |
| 9300-CHECK-CHANGE-IN-REC-EXIT | cbl/COCRDUPC.cbl:1521-1529 | `p9300_check_change_in_rec_exit` |
| YYYY-STORE-PFKEY | cpy/CSSTRPFY.cpy:17-79 | `yyyy_store_pfkey` |
| YYYY-STORE-PFKEY-EXIT | cpy/CSSTRPFY.cpy:80-85 | `yyyy_store_pfkey_exit` |
| ABEND-ROUTINE | cbl/COCRDUPC.cbl:1531-1553 | `abend_routine` |
| ABEND-ROUTINE-EXIT | cbl/COCRDUPC.cbl:1554-1560 | `abend_routine_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Online: COCRDUPC runs on the CICS model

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
