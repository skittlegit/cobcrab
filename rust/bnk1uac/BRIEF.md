# BNK1UAC: translation brief

Port `src/base/cobol_src/BNK1UAC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> BNK1UAC --out <here>`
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

- edited pictures at src/base/bms_src/BNK1UAM.bms:186: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1UAC.cbl:140: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1UAC.cbl:145: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1UAC.cbl:146: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-CICS-WORK-AREA | src/base/cobol_src/BNK1UAC.cbl:30 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| WS-FAIL-INFO | src/base/cobol_src/BNK1UAC.cbl:34 | WORKING-STORAGE | 127 | `s.ws_fail_info` |
| SWITCHES | src/base/cobol_src/BNK1UAC.cbl:44 | WORKING-STORAGE | 1 | `s.switches` |
| FLAGS | src/base/cobol_src/BNK1UAC.cbl:48 | WORKING-STORAGE | 1 | `s.flags` |
| ACTION-ALPHA | src/base/cobol_src/BNK1UAC.cbl:54 | WORKING-STORAGE | 1 | `s.action_alpha` |
| END-OF-SESSION-MESSAGE | src/base/cobol_src/BNK1UAC.cbl:60 | WORKING-STORAGE | 13 | `s.end_of_session_message` |
| RESPONSE-CODE | src/base/cobol_src/BNK1UAC.cbl:62 | WORKING-STORAGE | 4 | `s.response_code` |
| COMMUNICATION-AREA | src/base/cobol_src/BNK1UAC.cbl:64 | WORKING-STORAGE | 1 | `s.communication_area` |
| BNK1UAI | src/base/bms_src/BNK1UAM.bms:1 | WORKING-STORAGE | 443 | `s.bnk1uai` |
| BNK1UAO | src/base/bms_src/BNK1UAM.bms:129 | WORKING-STORAGE | 443 | `s.bnk1uao()`, a view of `bnk1uai` |
| AMTI9 | src/base/cobol_src/BNK1UAC.cbl:71 | WORKING-STORAGE | 12 | `s.amti9` |
| WS-STUFF1 | src/base/cobol_src/BNK1UAC.cbl:73 | WORKING-STORAGE | 12 | `s.ws_stuff1` |
| WS-STUFF2 | src/base/cobol_src/BNK1UAC.cbl:76 | WORKING-STORAGE | 12 | `s.ws_stuff2()`, a view of `ws_stuff1` |
| WS-STUFF3 | src/base/cobol_src/BNK1UAC.cbl:79 | WORKING-STORAGE | 12 | `s.ws_stuff3` |
| WS-STUFF4 | src/base/cobol_src/BNK1UAC.cbl:81 | WORKING-STORAGE | 12 | `s.ws_stuff4()`, a view of `ws_stuff3` |
| WS-STUFF5 | src/base/cobol_src/BNK1UAC.cbl:84 | WORKING-STORAGE | 12 | `s.ws_stuff5` |
| WS-STUFF6 | src/base/cobol_src/BNK1UAC.cbl:87 | WORKING-STORAGE | 12 | `s.ws_stuff6()`, a view of `ws_stuff5` |
| WS-LSTMTDDI | src/base/cobol_src/BNK1UAC.cbl:90 | WORKING-STORAGE | 2 | `s.ws_lstmtddi` |
| WS-LSTMTMMI | src/base/cobol_src/BNK1UAC.cbl:91 | WORKING-STORAGE | 2 | `s.ws_lstmtmmi` |
| WS-LSTMTYYI | src/base/cobol_src/BNK1UAC.cbl:92 | WORKING-STORAGE | 4 | `s.ws_lstmtyyi` |
| WS-NSTMTDDI | src/base/cobol_src/BNK1UAC.cbl:94 | WORKING-STORAGE | 2 | `s.ws_nstmtddi` |
| WS-NSTMTMMI | src/base/cobol_src/BNK1UAC.cbl:95 | WORKING-STORAGE | 2 | `s.ws_nstmtmmi` |
| WS-NSTMTYYI | src/base/cobol_src/BNK1UAC.cbl:96 | WORKING-STORAGE | 4 | `s.ws_nstmtyyi` |
| WS-DATE-SPLIT | src/base/cobol_src/BNK1UAC.cbl:98 | WORKING-STORAGE | 8 | `s.ws_date_split` |
| WS-CONVERSION | src/base/cobol_src/BNK1UAC.cbl:103 | WORKING-STORAGE | 14 | `s.ws_conversion` |
| WS-CONVERTED-VAL1 | src/base/cobol_src/BNK1UAC.cbl:111 | WORKING-STORAGE | 12 | `s.ws_converted_val1` |
| WS-CONVERTED-VAL2 | src/base/cobol_src/BNK1UAC.cbl:112 | WORKING-STORAGE | 12 | `s.ws_converted_val2` |
| WS-CONVERTED-VAL3 | src/base/cobol_src/BNK1UAC.cbl:113 | WORKING-STORAGE | 12 | `s.ws_converted_val3` |
| WS-CONVERTED-VAL4 | src/base/cobol_src/BNK1UAC.cbl:114 | WORKING-STORAGE | 12 | `s.ws_converted_val4` |
| INT-RT-CONVERT | src/base/cobol_src/BNK1UAC.cbl:116 | WORKING-STORAGE | 6 | `s.int_rt_convert` |
| WS-COMM-AREA | src/base/cobol_src/BNK1UAC.cbl:121 | WORKING-STORAGE | 99 | `s.ws_comm_area` |
| COMPANY-NAME-FULL | src/base/cobol_src/BNK1UAC.cbl:136 | WORKING-STORAGE | 32 | `s.company_name_full` |
| INTRTI-COMP-1 | src/base/cobol_src/BNK1UAC.cbl:138 | WORKING-STORAGE | 4 | `s.intrti_comp_1` |
| INTRT-PIC9 | src/base/cobol_src/BNK1UAC.cbl:140 | WORKING-STORAGE | 7 | `s.intrt_pic9` |
| WS-NUM-COUNT-POINT | src/base/cobol_src/BNK1UAC.cbl:142 | WORKING-STORAGE | 4 | `s.ws_num_count_point` |
| WS-NUM-COUNT-TOTAL | src/base/cobol_src/BNK1UAC.cbl:143 | WORKING-STORAGE | 4 | `s.ws_num_count_total` |
| AVAILABLE-BALANCE-DISPLAY | src/base/cobol_src/BNK1UAC.cbl:145 | WORKING-STORAGE | 14 | `s.available_balance_display` |
| ACTUAL-BALANCE-DISPLAY | src/base/cobol_src/BNK1UAC.cbl:146 | WORKING-STORAGE | 14 | `s.actual_balance_display` |
| WS-U-TIME | src/base/cobol_src/BNK1UAC.cbl:148 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/BNK1UAC.cbl:149 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/BNK1UAC.cbl:150 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/BNK1UAC.cbl:157 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-TIME-DATA | src/base/cobol_src/BNK1UAC.cbl:165 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/BNK1UAC.cbl:172 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/BNK1UAC.cbl:174 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/BNK1UAC.cbl:197-197 | `premiere` |
| A010 | src/base/cobol_src/BNK1UAC.cbl:198-360 | `a010` |
| A999 | src/base/cobol_src/BNK1UAC.cbl:362-363 | `a999` |
| PROCESS-MAP | src/base/cobol_src/BNK1UAC.cbl:366-366 | `process_map` |
| PM010 | src/base/cobol_src/BNK1UAC.cbl:367-408 | `pm010` |
| PM999 | src/base/cobol_src/BNK1UAC.cbl:410-411 | `pm999` |
| RECEIVE-MAP | src/base/cobol_src/BNK1UAC.cbl:414-414 | `receive_map` |
| RM010 | src/base/cobol_src/BNK1UAC.cbl:415-485 | `rm010` |
| RM999 | src/base/cobol_src/BNK1UAC.cbl:487-488 | `rm999` |
| EDIT-DATA | src/base/cobol_src/BNK1UAC.cbl:491-491 | `edit_data` |
| ED010 | src/base/cobol_src/BNK1UAC.cbl:492-500 | `ed010` |
| ED999 | src/base/cobol_src/BNK1UAC.cbl:502-503 | `ed999` |
| VALIDATE-DATA | src/base/cobol_src/BNK1UAC.cbl:506-506 | `validate_data` |
| VD010 | src/base/cobol_src/BNK1UAC.cbl:507-751 | `vd010` |
| VD999 | src/base/cobol_src/BNK1UAC.cbl:753-754 | `vd999` |
| INQ-ACC-DATA | src/base/cobol_src/BNK1UAC.cbl:757-757 | `inq_acc_data` |
| IAD010 | src/base/cobol_src/BNK1UAC.cbl:758-879 | `iad010` |
| IAD999 | src/base/cobol_src/BNK1UAC.cbl:881-882 | `iad999` |
| UPD-ACC-DATA | src/base/cobol_src/BNK1UAC.cbl:885-885 | `upd_acc_data` |
| UAD010 | src/base/cobol_src/BNK1UAC.cbl:886-1061 | `uad010` |
| UAD999 | src/base/cobol_src/BNK1UAC.cbl:1064-1065 | `uad999` |
| SEND-MAP | src/base/cobol_src/BNK1UAC.cbl:1068-1068 | `send_map` |
| SM010 | src/base/cobol_src/BNK1UAC.cbl:1069-1298 | `sm010` |
| SM999 | src/base/cobol_src/BNK1UAC.cbl:1300-1301 | `sm999` |
| SEND-TERMINATION-MSG | src/base/cobol_src/BNK1UAC.cbl:1304-1304 | `send_termination_msg` |
| STM010 | src/base/cobol_src/BNK1UAC.cbl:1305-1375 | `stm010` |
| STM999 | src/base/cobol_src/BNK1UAC.cbl:1377-1378 | `stm999` |
| ABEND-THIS-TASK | src/base/cobol_src/BNK1UAC.cbl:1381-1381 | `abend_this_task` |
| ATT010 | src/base/cobol_src/BNK1UAC.cbl:1382-1387 | `att010` |
| ATT999 | src/base/cobol_src/BNK1UAC.cbl:1389-1390 | `att999` |
| POPULATE-TIME-DATE | src/base/cobol_src/BNK1UAC.cbl:1393-1393 | `populate_time_date` |
| PTD010 | src/base/cobol_src/BNK1UAC.cbl:1394-1405 | `ptd010` |
| PTD999 | src/base/cobol_src/BNK1UAC.cbl:1407-1408 | `ptd999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## The programs it LINKs to

`abndproc` (ABNDPROC), `inqacc` (INQACC), `updacc` (UPDACC), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: BNK1UAC runs on the CICS model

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
