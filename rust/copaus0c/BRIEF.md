# COPAUS0C: translation brief

Port `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COPAUS0C --out <here>`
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

- edited pictures at app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:55: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:56: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:57: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

Run in an IMS region, USING : see DL/I.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-VARIABLES | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:32 | WORKING-STORAGE | 288 | `s.ws_variables` |
| WS-IMS-VARIABLES | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:74 | WORKING-STORAGE | 13 | `s.ws_ims_variables` |
| WS-SWITCHES | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:93 | WORKING-STORAGE | 7 | `s.ws_switches` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 380 | `s.carddemo_commarea` |
| COPAU0AI | app-authorization-ims-db2-mq/cpy-bms/COPAU00.cpy:17 | WORKING-STORAGE | 1064 | `s.copau0ai` |
| COPAU0AO | app-authorization-ims-db2-mq/cpy-bms/COPAU00.cpy:391 | WORKING-STORAGE | 1064 | `s.copau0ao()`, a view of `copau0ai` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| ABEND-DATA | cpy/CSMSG02Y.cpy:21 | WORKING-STORAGE | 134 | `s.abend_data` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| CARD-RECORD | cpy/CVACT02Y.cpy:4 | WORKING-STORAGE | 150 | `s.card_record` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| CUSTOMER-RECORD | cpy/CVCUS01Y.cpy:4 | WORKING-STORAGE | 500 | `s.customer_record` |
| PENDING-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:160 | WORKING-STORAGE | 100 | `s.pending_auth_summary` |
| PENDING-AUTH-DETAILS | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:164 | WORKING-STORAGE | 200 | `s.pending_auth_details` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| MAIN-PARA | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:178-260 | `main_para` |
| PROCESS-ENTER-KEY | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:261-341 | `process_enter_key` |
| GATHER-DETAILS | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:342-361 | `gather_details` |
| PROCESS-PF7-KEY | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:362-387 | `process_pf7_key` |
| PROCESS-PF8-KEY | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:388-414 | `process_pf8_key` |
| PROCESS-PAGE-FORWARD | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:415-457 | `process_page_forward` |
| GET-AUTHORIZATIONS | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:458-487 | `get_authorizations` |
| REPOSITION-AUTHORIZATIONS | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:488-521 | `reposition_authorizations` |
| POPULATE-AUTH-LIST | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:522-607 | `populate_auth_list` |
| INITIALIZE-AUTH-DATA | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:608-664 | `initialize_auth_data` |
| RETURN-TO-PREV-SCREEN | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:665-680 | `return_to_prev_screen` |
| SEND-PAULST-SCREEN | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:681-711 | `send_paulst_screen` |
| RECEIVE-PAULST-SCREEN | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:712-725 | `receive_paulst_screen` |
| POPULATE-HEADER-INFO | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:726-749 | `populate_header_info` |
| GATHER-ACCOUNT-DETAILS | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:750-811 | `gather_account_details` |
| GETCARDXREF-BYACCT | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:812-864 | `getcardxref_byacct` |
| GETACCTDATA-BYACCT | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:865-914 | `getacctdata_byacct` |
| GETCUSTDATA-BYCUST | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:915-965 | `getcustdata_bycust` |
| GET-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:966-1000 | `get_auth_summary` |
| SCHEDULE-PSB | app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:1001-1031 | `schedule_psb` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Online: COPAUS0C runs on the CICS model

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

## DL/I

The original's EXEC DLI runs on `cobol-ims`, a model of IMS, as part of the CICS
region (`cobol_cics::psb` says how); the port runs on the same one. The PSB is
PSBPAUTB, its database's segments PAUTSUM0 and PAUTDTL1.

- `SCHD PSB(..) NODHABEND` is `self.cics.schd(psb)`, `TERM` `self.cics.term()`.
- Any other is `self.cics.dli(name, pcb, &[path], area)?`: `path` a
  `cobol_cics::Ssa` for each SEGMENT, `Ssa::all(name)`, or `Ssa::of(name, key)`
  with WHERE; `area` the bytes of the INTO or FROM.
- Each returns DIBSTAT. A status IBM does not give the program is an abend, `Err`.
- SYNCPOINT and TERM end the unit of work and the PSB. XCTL and LINK keep it.
