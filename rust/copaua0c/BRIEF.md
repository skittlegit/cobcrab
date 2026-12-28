# COPAUA0C: translation brief

Port `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COPAUA0C --out <here>`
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

- edited pictures at app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:66: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at app-authorization-ims-db2-mq/cpy/CCPAURQY.cpy:27: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at app-authorization-ims-db2-mq/cpy/CCPAURLY.cpy:24: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

Run in an IMS region, USING : see DL/I.

CALLs: MQCLOSE, MQGET, MQOPEN, MQPUT1.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-VARIABLES | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:32 | WORKING-STORAGE | 410 | `s.ws_variables` |
| WS-IMS-VARIABLES | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:81 | WORKING-STORAGE | 13 | `s.ws_ims_variables` |
| W01-HCONN-REQUEST | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:99 | WORKING-STORAGE | 4 | `s.w01_hconn_request` |
| W01-HOBJ-REQUEST | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:100 | WORKING-STORAGE | 4 | `s.w01_hobj_request` |
| W01-BUFFLEN | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:101 | WORKING-STORAGE | 4 | `s.w01_bufflen` |
| W01-DATALEN | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:102 | WORKING-STORAGE | 4 | `s.w01_datalen` |
| W01-GET-BUFFER | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:103 | WORKING-STORAGE | 500 | `s.w01_get_buffer` |
| W02-HCONN-REPLY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:105 | WORKING-STORAGE | 4 | `s.w02_hconn_reply` |
| W02-BUFFLEN | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:106 | WORKING-STORAGE | 4 | `s.w02_bufflen` |
| W02-DATALEN | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:107 | WORKING-STORAGE | 4 | `s.w02_datalen` |
| W02-PUT-BUFFER | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:108 | WORKING-STORAGE | 200 | `s.w02_put_buffer` |
| WS-SWITCHES | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:110 | WORKING-STORAGE | 11 | `s.ws_switches` |
| MQM-OD-REQUEST | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:148 | WORKING-STORAGE | 168 | `s.mqm_od_request` |
| MQM-MD-REQUEST | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:151 | WORKING-STORAGE | 324 | `s.mqm_md_request` |
| MQM-OD-REPLY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:154 | WORKING-STORAGE | 168 | `s.mqm_od_reply` |
| MQM-MD-REPLY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:157 | WORKING-STORAGE | 324 | `s.mqm_md_reply` |
| MQM-CONSTANTS | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:160 | WORKING-STORAGE | 324 | `s.mqm_constants` |
| MQM-TRIGGER-DATA | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:163 | WORKING-STORAGE | 684 | `s.mqm_trigger_data` |
| MQM-PUT-MESSAGE-OPTIONS | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:166 | WORKING-STORAGE | 128 | `s.mqm_put_message_options` |
| MQM-GET-MESSAGE-OPTIONS | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:169 | WORKING-STORAGE | 72 | `s.mqm_get_message_options` |
| PENDING-AUTH-REQUEST | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:177 | WORKING-STORAGE | 153 | `s.pending_auth_request` |
| PENDING-AUTH-RESPONSE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:181 | WORKING-STORAGE | 57 | `s.pending_auth_response` |
| ERROR-LOG-RECORD | app-authorization-ims-db2-mq/cpy/CCPAUERY.cpy:19 | WORKING-STORAGE | 122 | `s.error_log_record` |
| PENDING-AUTH-SUMMARY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:192 | WORKING-STORAGE | 100 | `s.pending_auth_summary` |
| PENDING-AUTH-DETAILS | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:196 | WORKING-STORAGE | 200 | `s.pending_auth_details` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| CUSTOMER-RECORD | cpy/CVCUS01Y.cpy:4 | WORKING-STORAGE | 500 | `s.customer_record` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| MAIN-PARA | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:220-229 | `main_para` |
| 1000-INITIALIZE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:230-248 | `p1000_initialize` |
| 1000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:249-254 | `p1000_exit` |
| 1100-OPEN-REQUEST-QUEUE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:255-285 | `p1100_open_request_queue` |
| 1100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:286-291 | `p1100_exit` |
| 1200-SCHEDULE-PSB | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:292-318 | `p1200_schedule_psb` |
| 1200-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:319-322 | `p1200_exit` |
| 2000-MAIN-PROCESS | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:323-346 | `p2000_main_process` |
| 2000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:347-350 | `p2000_exit` |
| 2100-EXTRACT-REQUEST-MSG | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:351-381 | `p2100_extract_request_msg` |
| 2100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:382-385 | `p2100_exit` |
| 3100-READ-REQUEST-MQ | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:386-433 | `p3100_read_request_mq` |
| 3100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:434-437 | `p3100_exit` |
| 5000-PROCESS-AUTH | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:438-467 | `p5000_process_auth` |
| 5000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:468-471 | `p5000_exit` |
| 5100-READ-XREF-RECORD | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:472-515 | `p5100_read_xref_record` |
| 5100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:516-519 | `p5100_exit` |
| 5200-READ-ACCT-RECORD | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:520-563 | `p5200_read_acct_record` |
| 5200-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:564-567 | `p5200_exit` |
| 5300-READ-CUST-RECORD | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:568-611 | `p5300_read_cust_record` |
| 5300-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:612-615 | `p5300_exit` |
| 5500-READ-AUTH-SUMMRY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:616-642 | `p5500_read_auth_summry` |
| 5500-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:643-646 | `p5500_exit` |
| 5600-READ-PROFILE-DATA | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:647-652 | `p5600_read_profile_data` |
| 5600-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:653-656 | `p5600_exit` |
| 6000-MAKE-DECISION | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:657-733 | `p6000_make_decision` |
| 6000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:734-737 | `p6000_exit` |
| 7100-SEND-RESPONSE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:738-781 | `p7100_send_response` |
| 7100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:782-785 | `p7100_exit` |
| 8000-WRITE-AUTH-TO-DB | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:786-793 | `p8000_write_auth_to_db` |
| 8000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:794-797 | `p8000_exit` |
| 8400-UPDATE-SUMMARY | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:798-849 | `p8400_update_summary` |
| 8400-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:850-853 | `p8400_exit` |
| 8500-INSERT-AUTH | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:854-934 | `p8500_insert_auth` |
| 8500-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:935-939 | `p8500_exit` |
| 9000-TERMINATE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:940-949 | `p9000_terminate` |
| 9000-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:950-952 | `p9000_exit` |
| 9100-CLOSE-REQUEST-QUEUE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:953-978 | `p9100_close_request_queue` |
| 9100-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:979-982 | `p9100_exit` |
| 9500-LOG-ERROR | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:983-1011 | `p9500_log_error` |
| 9500-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:1012-1015 | `p9500_exit` |
| 9990-END-ROUTINE | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:1016-1023 | `p9990_end_routine` |
| 9990-EXIT | app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:1024-1026 | `p9990_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## MQ

MQ's calls run on a model of a queue manager (`cobol_cics::mq`, which says what
it is written from), on the queues and messages the session has:
`self.cics.mqopen`, `mqclose`, `mqget`, `mqput` and `mqput1`. Each logs what it
was given and returns `comp_code` and `reason`, which the original has in its
CompCode and Reason items.

- Give them the record's own bytes, 01 level and all: `MQOD`, `MQMD`, `MQGMO`
  and `MQPMO` are read and written where IBM has their fields.
- The buffer is as long as BufferLength says. MQGET leaves what is past a shorter
  message's end as it was, and so must the port.
- A MQMD keeps what MQGET put in it until the program changes it: a reply put
  with the same one carries the request's MsgType, Expiry and ReplyToQ.
- `self.cics.retrieve(&mut area)` is RETRIEVE: its RESP and the data's length.
- Some sessions make a call fail with a reason of the queue manager's.

## Online: COPAUA0C runs on the CICS model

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
