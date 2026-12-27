# BNK1TFN: translation brief

Port `src/base/cobol_src/BNK1TFN.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> BNK1TFN --out <here>`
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

- edited pictures at src/base/cobol_src/BNK1TFN.cbl:132: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1TFN.cbl:133: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1TFN.cbl:134: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE
- edited pictures at src/base/cobol_src/BNK1TFN.cbl:135: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-CICS-WORK-AREA | src/base/cobol_src/BNK1TFN.cbl:30 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| WS-FAIL-INFO | src/base/cobol_src/BNK1TFN.cbl:36 | WORKING-STORAGE | 127 | `s.ws_fail_info` |
| SWITCHES | src/base/cobol_src/BNK1TFN.cbl:45 | WORKING-STORAGE | 1 | `s.switches` |
| FLAGS | src/base/cobol_src/BNK1TFN.cbl:49 | WORKING-STORAGE | 1 | `s.flags` |
| ACTION-ALPHA | src/base/cobol_src/BNK1TFN.cbl:55 | WORKING-STORAGE | 1 | `s.action_alpha` |
| END-OF-SESSION-MESSAGE | src/base/cobol_src/BNK1TFN.cbl:61 | WORKING-STORAGE | 13 | `s.end_of_session_message` |
| RESPONSE-CODE | src/base/cobol_src/BNK1TFN.cbl:64 | WORKING-STORAGE | 4 | `s.response_code` |
| COMMUNICATION-AREA | src/base/cobol_src/BNK1TFN.cbl:66 | WORKING-STORAGE | 1 | `s.communication_area` |
| BNK1TFI | src/base/bms_src/BNK1TFM.bms:1 | WORKING-STORAGE | 392 | `s.bnk1tfi` |
| BNK1TFO | src/base/bms_src/BNK1TFM.bms:87 | WORKING-STORAGE | 392 | `s.bnk1tfo()`, a view of `bnk1tfi` |
| WS-AMOUNT-AS-FLOAT | src/base/cobol_src/BNK1TFN.cbl:72 | WORKING-STORAGE | 8 | `s.ws_amount_as_float` |
| WS-NUM-COUNT-TOTAL | src/base/cobol_src/BNK1TFN.cbl:74 | WORKING-STORAGE | 4 | `s.ws_num_count_total` |
| WS-NUM-COUNT-POINT | src/base/cobol_src/BNK1TFN.cbl:75 | WORKING-STORAGE | 4 | `s.ws_num_count_point` |
| WS-NUM-COUNT-SPACE | src/base/cobol_src/BNK1TFN.cbl:76 | WORKING-STORAGE | 4 | `s.ws_num_count_space` |
| WS-NUM-COUNT-MINUS | src/base/cobol_src/BNK1TFN.cbl:77 | WORKING-STORAGE | 4 | `s.ws_num_count_minus` |
| WS-AMOUNT-UNSTR | src/base/cobol_src/BNK1TFN.cbl:79 | WORKING-STORAGE | 13 | `s.ws_amount_unstr` |
| WS-AMOUNT-UNSTR-L | src/base/cobol_src/BNK1TFN.cbl:80 | WORKING-STORAGE | 4 | `s.ws_amount_unstr_l` |
| WS-AMOUNT-UNSTR-REVERSE | src/base/cobol_src/BNK1TFN.cbl:81 | WORKING-STORAGE | 13 | `s.ws_amount_unstr_reverse` |
| COMM-DOB-SPLIT | src/base/cobol_src/BNK1TFN.cbl:83 | WORKING-STORAGE | 8 | `s.comm_dob_split` |
| COMM-ADDR-SPLIT | src/base/cobol_src/BNK1TFN.cbl:88 | WORKING-STORAGE | 160 | `s.comm_addr_split` |
| WS-CONVERSIONA | src/base/cobol_src/BNK1TFN.cbl:93 | WORKING-STORAGE | 13 | `s.ws_conversiona` |
| WS-CONVERSIONB | src/base/cobol_src/BNK1TFN.cbl:100 | WORKING-STORAGE | 13 | `s.ws_conversionb` |
| WS-CONVERTED-VAL1 | src/base/cobol_src/BNK1TFN.cbl:107 | WORKING-STORAGE | 12 | `s.ws_converted_val1` |
| WS-CONVERTED-VAL2 | src/base/cobol_src/BNK1TFN.cbl:108 | WORKING-STORAGE | 12 | `s.ws_converted_val2` |
| WS-CONVERTED-VAL3 | src/base/cobol_src/BNK1TFN.cbl:109 | WORKING-STORAGE | 12 | `s.ws_converted_val3` |
| WS-CONVERTED-VAL4 | src/base/cobol_src/BNK1TFN.cbl:110 | WORKING-STORAGE | 12 | `s.ws_converted_val4` |
| SUBPGM-PARMS | src/base/cobol_src/BNK1TFN.cbl:112 | WORKING-STORAGE | 90 | `s.subpgm_parms` |
| WS-COMMAREA | src/base/cobol_src/BNK1TFN.cbl:125 | WORKING-STORAGE | 28 | `s.ws_commarea` |
| COMPANY-NAME-FULL | src/base/cobol_src/BNK1TFN.cbl:130 | WORKING-STORAGE | 32 | `s.company_name_full` |
| FROM-AVAILABLE-BALANCE-DISPLAY | src/base/cobol_src/BNK1TFN.cbl:131 | WORKING-STORAGE | 14 | `s.from_available_balance_display` |
| FROM-ACTUAL-BALANCE-DISPLAY | src/base/cobol_src/BNK1TFN.cbl:133 | WORKING-STORAGE | 14 | `s.from_actual_balance_display` |
| TO-AVAILABLE-BALANCE-DISPLAY | src/base/cobol_src/BNK1TFN.cbl:134 | WORKING-STORAGE | 14 | `s.to_available_balance_display` |
| TO-ACTUAL-BALANCE-DISPLAY | src/base/cobol_src/BNK1TFN.cbl:135 | WORKING-STORAGE | 14 | `s.to_actual_balance_display` |
| WS-U-TIME | src/base/cobol_src/BNK1TFN.cbl:137 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/BNK1TFN.cbl:138 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/BNK1TFN.cbl:139 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/BNK1TFN.cbl:146 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-TIME-DATA | src/base/cobol_src/BNK1TFN.cbl:153 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/BNK1TFN.cbl:160 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/BNK1TFN.cbl:162 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/BNK1TFN.cbl:174-174 | `premiere` |
| A010 | src/base/cobol_src/BNK1TFN.cbl:175-313 | `a010` |
| A999 | src/base/cobol_src/BNK1TFN.cbl:315-316 | `a999` |
| PROCESS-MAP | src/base/cobol_src/BNK1TFN.cbl:319-319 | `process_map` |
| PM010 | src/base/cobol_src/BNK1TFN.cbl:320-345 | `pm010` |
| PM999 | src/base/cobol_src/BNK1TFN.cbl:347-348 | `pm999` |
| RECEIVE-MAP | src/base/cobol_src/BNK1TFN.cbl:351-351 | `receive_map` |
| RM010 | src/base/cobol_src/BNK1TFN.cbl:352-422 | `rm010` |
| RM999 | src/base/cobol_src/BNK1TFN.cbl:424-425 | `rm999` |
| EDIT-DATA | src/base/cobol_src/BNK1TFN.cbl:428-428 | `edit_data` |
| ED010 | src/base/cobol_src/BNK1TFN.cbl:429-472 | `ed010` |
| ED999 | src/base/cobol_src/BNK1TFN.cbl:474-475 | `ed999` |
| GET-ACC-DATA | src/base/cobol_src/BNK1TFN.cbl:478-478 | `get_acc_data` |
| GCD010 | src/base/cobol_src/BNK1TFN.cbl:479-656 | `gcd010` |
| GCD999 | src/base/cobol_src/BNK1TFN.cbl:658-659 | `gcd999` |
| SEND-MAP | src/base/cobol_src/BNK1TFN.cbl:662-662 | `send_map` |
| SM010 | src/base/cobol_src/BNK1TFN.cbl:663-891 | `sm010` |
| SM999 | src/base/cobol_src/BNK1TFN.cbl:893-894 | `sm999` |
| SEND-TERMINATION-MSG | src/base/cobol_src/BNK1TFN.cbl:897-897 | `send_termination_msg` |
| STM010 | src/base/cobol_src/BNK1TFN.cbl:898-967 | `stm010` |
| STM999 | src/base/cobol_src/BNK1TFN.cbl:969-970 | `stm999` |
| ABEND-THIS-TASK | src/base/cobol_src/BNK1TFN.cbl:973-973 | `abend_this_task` |
| ATT010 | src/base/cobol_src/BNK1TFN.cbl:974-982 | `att010` |
| ATT999 | src/base/cobol_src/BNK1TFN.cbl:984-985 | `att999` |
| VALIDATE-AMOUNT | src/base/cobol_src/BNK1TFN.cbl:988-988 | `validate_amount` |
| VA010 | src/base/cobol_src/BNK1TFN.cbl:989-1204 | `va010` |
| VA999 | src/base/cobol_src/BNK1TFN.cbl:1206-1207 | `va999` |
| POPULATE-TIME-DATE | src/base/cobol_src/BNK1TFN.cbl:1210-1210 | `populate_time_date` |
| PTD010 | src/base/cobol_src/BNK1TFN.cbl:1211-1224 | `ptd010` |
| PTD999 | src/base/cobol_src/BNK1TFN.cbl:1226-1227 | `ptd999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## The programs it LINKs to

`abndproc` (ABNDPROC), `xfrfun` (XFRFUN), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: BNK1TFN runs on the CICS model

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
