# COACTVWC: translation brief

Port `cbl/COACTVWC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COACTVWC --out <here>`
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

- edited pictures at cpy-bms/COACTVW.CPY:302: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy-bms/COACTVW.CPY:314: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy-bms/COACTVW.CPY:326: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy-bms/COACTVW.CPY:332: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at cpy-bms/COACTVW.CPY:344: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-MISC-STORAGE | cbl/COACTVWC.cbl:35 | WORKING-STORAGE | 749 | `s.ws_misc_storage` |
| WS-LITERALS | cbl/COACTVWC.cbl:142 | WORKING-STORAGE | 328 | `s.ws_literals` |
| CC-WORK-AREAS | cpy/CVCRD01Y.cpy:1 | WORKING-STORAGE | 213 | `s.cc_work_areas` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 160 | `s.carddemo_commarea` |
| WS-THIS-PROGCOMMAREA | cbl/COACTVWC.cbl:213 | WORKING-STORAGE | 12 | `s.ws_this_progcommarea` |
| WS-COMMAREA | cbl/COACTVWC.cbl:218 | WORKING-STORAGE | 2000 | `s.ws_commarea` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| CACTVWAI | cpy-bms/COACTVW.CPY:17 | WORKING-STORAGE | 955 | `s.cactvwai` |
| CACTVWAO | cpy-bms/COACTVW.CPY:241 | WORKING-STORAGE | 955 | `s.cactvwao()`, a view of `cactvwai` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| ABEND-DATA | cpy/CSMSG02Y.cpy:21 | WORKING-STORAGE | 134 | `s.abend_data` |
| SEC-USER-DATA | cpy/CSUSR01Y.cpy:17 | WORKING-STORAGE | 80 | `s.sec_user_data` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| CARD-RECORD | cpy/CVACT02Y.cpy:4 | WORKING-STORAGE | 150 | `s.card_record` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| CUSTOMER-RECORD | cpy/CVCUS01Y.cpy:4 | WORKING-STORAGE | 500 | `s.customer_record` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0000-MAIN | cbl/COACTVWC.cbl:262-393 | `p0000_main` |
| COMMON-RETURN | cbl/COACTVWC.cbl:394-407 | `common_return` |
| 0000-MAIN-EXIT | cbl/COACTVWC.cbl:408-410 | `p0000_main_exit` |
| 0000-MAIN-EXIT | cbl/COACTVWC.cbl:411-413 | `p0000_main_exit_2` |
| 1000-SEND-MAP | cbl/COACTVWC.cbl:416-425 | `p1000_send_map` |
| 1000-SEND-MAP-EXIT | cbl/COACTVWC.cbl:427-429 | `p1000_send_map_exit` |
| 1100-SCREEN-INIT | cbl/COACTVWC.cbl:431-455 | `p1100_screen_init` |
| 1100-SCREEN-INIT-EXIT | cbl/COACTVWC.cbl:457-459 | `p1100_screen_init_exit` |
| 1200-SETUP-SCREEN-VARS | cbl/COACTVWC.cbl:460-535 | `p1200_setup_screen_vars` |
| 1200-SETUP-SCREEN-VARS-EXIT | cbl/COACTVWC.cbl:537-539 | `p1200_setup_screen_vars_exit` |
| 1300-SETUP-SCREEN-ATTRS | cbl/COACTVWC.cbl:541-572 | `p1300_setup_screen_attrs` |
| 1300-SETUP-SCREEN-ATTRS-EXIT | cbl/COACTVWC.cbl:574-576 | `p1300_setup_screen_attrs_exit` |
| 1400-SEND-SCREEN | cbl/COACTVWC.cbl:577-591 | `p1400_send_screen` |
| 1400-SEND-SCREEN-EXIT | cbl/COACTVWC.cbl:592-594 | `p1400_send_screen_exit` |
| 2000-PROCESS-INPUTS | cbl/COACTVWC.cbl:596-605 | `p2000_process_inputs` |
| 2000-PROCESS-INPUTS-EXIT | cbl/COACTVWC.cbl:607-609 | `p2000_process_inputs_exit` |
| 2100-RECEIVE-MAP | cbl/COACTVWC.cbl:610-617 | `p2100_receive_map` |
| 2100-RECEIVE-MAP-EXIT | cbl/COACTVWC.cbl:619-621 | `p2100_receive_map_exit` |
| 2200-EDIT-MAP-INPUTS | cbl/COACTVWC.cbl:622-643 | `p2200_edit_map_inputs` |
| 2200-EDIT-MAP-INPUTS-EXIT | cbl/COACTVWC.cbl:645-647 | `p2200_edit_map_inputs_exit` |
| 2210-EDIT-ACCOUNT | cbl/COACTVWC.cbl:649-681 | `p2210_edit_account` |
| 2210-EDIT-ACCOUNT-EXIT | cbl/COACTVWC.cbl:683-685 | `p2210_edit_account_exit` |
| 9000-READ-ACCT | cbl/COACTVWC.cbl:687-718 | `p9000_read_acct` |
| 9000-READ-ACCT-EXIT | cbl/COACTVWC.cbl:720-722 | `p9000_read_acct_exit` |
| 9200-GETCARDXREF-BYACCT | cbl/COACTVWC.cbl:723-770 | `p9200_getcardxref_byacct` |
| 9200-GETCARDXREF-BYACCT-EXIT | cbl/COACTVWC.cbl:771-773 | `p9200_getcardxref_byacct_exit` |
| 9300-GETACCTDATA-BYACCT | cbl/COACTVWC.cbl:774-820 | `p9300_getacctdata_byacct` |
| 9300-GETACCTDATA-BYACCT-EXIT | cbl/COACTVWC.cbl:821-823 | `p9300_getacctdata_byacct_exit` |
| 9400-GETCUSTDATA-BYCUST | cbl/COACTVWC.cbl:825-869 | `p9400_getcustdata_bycust` |
| 9400-GETCUSTDATA-BYCUST-EXIT | cbl/COACTVWC.cbl:870-876 | `p9400_getcustdata_bycust_exit` |
| SEND-PLAIN-TEXT | cbl/COACTVWC.cbl:877-887 | `send_plain_text` |
| SEND-PLAIN-TEXT-EXIT | cbl/COACTVWC.cbl:888-895 | `send_plain_text_exit` |
| SEND-LONG-TEXT | cbl/COACTVWC.cbl:896-906 | `send_long_text` |
| SEND-LONG-TEXT-EXIT | cbl/COACTVWC.cbl:907-914 | `send_long_text_exit` |
| YYYY-STORE-PFKEY | cpy/CSSTRPFY.cpy:17-79 | `yyyy_store_pfkey` |
| YYYY-STORE-PFKEY-EXIT | cpy/CSSTRPFY.cpy:80-85 | `yyyy_store_pfkey_exit` |
| ABEND-ROUTINE | cbl/COACTVWC.cbl:916-941 | `abend_routine` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Online: COACTVWC runs on the CICS model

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
