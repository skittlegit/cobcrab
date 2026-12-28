# COACCT01: translation brief

Port `app-vsam-mq/cbl/COACCT01.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COACCT01 --out <here>`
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

CALLs: MQCLOSE, MQGET, MQOPEN, MQPUT.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-MQ-MSG-FLAG | app-vsam-mq/cbl/COACCT01.cbl:13 | WORKING-STORAGE | 1 | `s.ws_mq_msg_flag` |
| WS-RESP-QUEUE-STS | app-vsam-mq/cbl/COACCT01.cbl:16 | WORKING-STORAGE | 1 | `s.ws_resp_queue_sts` |
| WS-ERR-QUEUE-STS | app-vsam-mq/cbl/COACCT01.cbl:19 | WORKING-STORAGE | 1 | `s.ws_err_queue_sts` |
| WS-REPLY-QUEUE-STS | app-vsam-mq/cbl/COACCT01.cbl:22 | WORKING-STORAGE | 1 | `s.ws_reply_queue_sts` |
| WS-CICS-RESP-CDS | app-vsam-mq/cbl/COACCT01.cbl:26 | WORKING-STORAGE | 24 | `s.ws_cics_resp_cds` |
| WS-DATE-TIME | app-vsam-mq/cbl/COACCT01.cbl:35 | WORKING-STORAGE | 26 | `s.ws_date_time` |
| MQ-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:42 | WORKING-STORAGE | 48 | `s.mq_queue` |
| MQ-QUEUE-REPLY | app-vsam-mq/cbl/COACCT01.cbl:43 | WORKING-STORAGE | 48 | `s.mq_queue_reply` |
| MQ-HCONN | app-vsam-mq/cbl/COACCT01.cbl:44 | WORKING-STORAGE | 4 | `s.mq_hconn` |
| MQ-CONDITION-CODE | app-vsam-mq/cbl/COACCT01.cbl:45 | WORKING-STORAGE | 4 | `s.mq_condition_code` |
| MQ-REASON-CODE | app-vsam-mq/cbl/COACCT01.cbl:46 | WORKING-STORAGE | 4 | `s.mq_reason_code` |
| MQ-HOBJ | app-vsam-mq/cbl/COACCT01.cbl:47 | WORKING-STORAGE | 4 | `s.mq_hobj` |
| MQ-OPTIONS | app-vsam-mq/cbl/COACCT01.cbl:48 | WORKING-STORAGE | 4 | `s.mq_options` |
| MQ-BUFFER-LENGTH | app-vsam-mq/cbl/COACCT01.cbl:49 | WORKING-STORAGE | 4 | `s.mq_buffer_length` |
| MQ-BUFFER | app-vsam-mq/cbl/COACCT01.cbl:50 | WORKING-STORAGE | 1000 | `s.mq_buffer` |
| MQ-DATA-LENGTH | app-vsam-mq/cbl/COACCT01.cbl:51 | WORKING-STORAGE | 4 | `s.mq_data_length` |
| MQ-CORRELID | app-vsam-mq/cbl/COACCT01.cbl:52 | WORKING-STORAGE | 24 | `s.mq_correlid` |
| MQ-MSG-ID | app-vsam-mq/cbl/COACCT01.cbl:53 | WORKING-STORAGE | 24 | `s.mq_msg_id` |
| MQ-MSG-COUNT | app-vsam-mq/cbl/COACCT01.cbl:54 | WORKING-STORAGE | 9 | `s.mq_msg_count` |
| SAVE-CORELID | app-vsam-mq/cbl/COACCT01.cbl:55 | WORKING-STORAGE | 24 | `s.save_corelid` |
| SAVE-MSGID | app-vsam-mq/cbl/COACCT01.cbl:56 | WORKING-STORAGE | 24 | `s.save_msgid` |
| SAVE-REPLY2Q | app-vsam-mq/cbl/COACCT01.cbl:57 | WORKING-STORAGE | 48 | `s.save_reply2q` |
| MQ-ERR-DISPLAY | app-vsam-mq/cbl/COACCT01.cbl:58 | WORKING-STORAGE | 113 | `s.mq_err_display` |
| MQ-GET-MESSAGE-OPTIONS | app-vsam-mq/cbl/COACCT01.cbl:70 | WORKING-STORAGE | 72 | `s.mq_get_message_options` |
| MQ-PUT-MESSAGE-OPTIONS | app-vsam-mq/cbl/COACCT01.cbl:74 | WORKING-STORAGE | 128 | `s.mq_put_message_options` |
| MQ-MESSAGE-DESCRIPTOR | app-vsam-mq/cbl/COACCT01.cbl:78 | WORKING-STORAGE | 324 | `s.mq_message_descriptor` |
| MQ-OBJECT-DESCRIPTOR | app-vsam-mq/cbl/COACCT01.cbl:82 | WORKING-STORAGE | 168 | `s.mq_object_descriptor` |
| MQ-CONSTANTS | app-vsam-mq/cbl/COACCT01.cbl:86 | WORKING-STORAGE | 324 | `s.mq_constants` |
| MQ-GET-QUEUE-MESSAGE | app-vsam-mq/cbl/COACCT01.cbl:89 | WORKING-STORAGE | 684 | `s.mq_get_queue_message` |
| QUEUE-INFO | app-vsam-mq/cbl/COACCT01.cbl:92 | WORKING-STORAGE | 192 | `s.queue_info` |
| INPUT-QUEUE-HANDLE | app-vsam-mq/cbl/COACCT01.cbl:98 | WORKING-STORAGE | 4 | `s.input_queue_handle` |
| OUTPUT-QUEUE-HANDLE | app-vsam-mq/cbl/COACCT01.cbl:100 | WORKING-STORAGE | 4 | `s.output_queue_handle` |
| ERROR-QUEUE-HANDLE | app-vsam-mq/cbl/COACCT01.cbl:102 | WORKING-STORAGE | 4 | `s.error_queue_handle` |
| QMGR-HANDLE-CONN | app-vsam-mq/cbl/COACCT01.cbl:104 | WORKING-STORAGE | 4 | `s.qmgr_handle_conn` |
| QUEUE-MESSAGE | app-vsam-mq/cbl/COACCT01.cbl:105 | WORKING-STORAGE | 1000 | `s.queue_message` |
| REQUEST-MESSAGE | app-vsam-mq/cbl/COACCT01.cbl:106 | WORKING-STORAGE | 1000 | `s.request_message` |
| REPLY-MESSAGE | app-vsam-mq/cbl/COACCT01.cbl:107 | WORKING-STORAGE | 1000 | `s.reply_message` |
| ERROR-MESSAGE | app-vsam-mq/cbl/COACCT01.cbl:108 | WORKING-STORAGE | 1000 | `s.error_message` |
| REQUEST-MSG-COPY | app-vsam-mq/cbl/COACCT01.cbl:109 | WORKING-STORAGE | 1000 | `s.request_msg_copy` |
| WS-VARIABLES | app-vsam-mq/cbl/COACCT01.cbl:114 | WORKING-STORAGE | 52 | `s.ws_variables` |
| WS-ACCT-RESPONSE | app-vsam-mq/cbl/COACCT01.cbl:130 | WORKING-STORAGE | 252 | `s.ws_acct_response` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 1000-CONTROL | app-vsam-mq/cbl/COACCT01.cbl:178-220 | `p1000_control` |
| 2300-OPEN-INPUT-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:222-253 | `p2300_open_input_queue` |
| 2400-OPEN-OUTPUT-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:255-287 | `p2400_open_output_queue` |
| 2100-OPEN-ERROR-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:289-322 | `p2100_open_error_queue` |
| 4000-MAIN-PROCESS | app-vsam-mq/cbl/COACCT01.cbl:325-331 | `p4000_main_process` |
| 3000-GET-REQUEST | app-vsam-mq/cbl/COACCT01.cbl:334-388 | `p3000_get_request` |
| 4000-PROCESS-REQUEST-REPLY | app-vsam-mq/cbl/COACCT01.cbl:390-460 | `p4000_process_request_reply` |
| 4100-PUT-REPLY | app-vsam-mq/cbl/COACCT01.cbl:462-499 | `p4100_put_reply` |
| 9000-ERROR | app-vsam-mq/cbl/COACCT01.cbl:501-537 | `p9000_error` |
| 8000-TERMINATION | app-vsam-mq/cbl/COACCT01.cbl:538-550 | `p8000_termination` |
| 5000-CLOSE-INPUT-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:552-573 | `p5000_close_input_queue` |
| 5100-CLOSE-OUTPUT-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:574-595 | `p5100_close_output_queue` |
| 5200-CLOSE-ERROR-QUEUE | app-vsam-mq/cbl/COACCT01.cbl:597-619 | `p5200_close_error_queue` |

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

## Online: COACCT01 runs on the CICS model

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
