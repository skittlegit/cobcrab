# BNK1CCA: translation brief

Port `src/base/cobol_src/BNK1CCA.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> BNK1CCA --out <here>`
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

- edited pictures at src/base/cobol_src/BNK1CCA.cbl:103: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-CICS-WORK-AREA | src/base/cobol_src/BNK1CCA.cbl:29 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| WS-FAIL-INFO | src/base/cobol_src/BNK1CCA.cbl:33 | WORKING-STORAGE | 127 | `s.ws_fail_info` |
| SWITCHES | src/base/cobol_src/BNK1CCA.cbl:42 | WORKING-STORAGE | 1 | `s.switches` |
| FLAGS | src/base/cobol_src/BNK1CCA.cbl:46 | WORKING-STORAGE | 1 | `s.flags` |
| ACTION-ALPHA | src/base/cobol_src/BNK1CCA.cbl:52 | WORKING-STORAGE | 1 | `s.action_alpha` |
| END-OF-SESSION-MESSAGE | src/base/cobol_src/BNK1CCA.cbl:58 | WORKING-STORAGE | 13 | `s.end_of_session_message` |
| RESPONSE-CODE | src/base/cobol_src/BNK1CCA.cbl:60 | WORKING-STORAGE | 4 | `s.response_code` |
| COMMUNICATION-AREA | src/base/cobol_src/BNK1CCA.cbl:62 | WORKING-STORAGE | 1 | `s.communication_area` |
| BNK1ACCI | src/base/bms_src/BNK1ACC.bms:1 | WORKING-STORAGE | 1081 | `s.bnk1acci` |
| BNK1ACCO | src/base/bms_src/BNK1ACC.bms:34 | WORKING-STORAGE | 1081 | `s.bnk1acco()`, a view of `bnk1acci` |
| COMM-DOB-SPLIT | src/base/cobol_src/BNK1CCA.cbl:68 | WORKING-STORAGE | 8 | `s.comm_dob_split` |
| COMM-ADDR-SPLIT | src/base/cobol_src/BNK1CCA.cbl:73 | WORKING-STORAGE | 160 | `s.comm_addr_split` |
| WS-COMM-AREA | src/base/cobol_src/BNK1CCA.cbl:78 | WORKING-STORAGE | 248 | `s.ws_comm_area` |
| WS-CONVERSION | src/base/cobol_src/BNK1CCA.cbl:86 | WORKING-STORAGE | 24 | `s.ws_conversion` |
| INQACCCU-PROGRAM | src/base/cobol_src/BNK1CCA.cbl:96 | WORKING-STORAGE | 8 | `s.inqacccu_program` |
| INQACCCU-COMMAREA | src/base/cobol_src/BNK1CCA.cbl:97 | WORKING-STORAGE | 1985 | `s.inqacccu_commarea` |
| WS-INDEX | src/base/cobol_src/BNK1CCA.cbl:100 | WORKING-STORAGE | 4 | `s.ws_index` |
| SCODE-CHAR | src/base/cobol_src/BNK1CCA.cbl:101 | WORKING-STORAGE | 6 | `s.scode_char` |
| ACCNO-CHAR | src/base/cobol_src/BNK1CCA.cbl:102 | WORKING-STORAGE | 8 | `s.accno_char` |
| NUMBER-OF-ACCOUNTS-DISPLAY | src/base/cobol_src/BNK1CCA.cbl:103 | WORKING-STORAGE | 2 | `s.number_of_accounts_display` |
| WS-AVAIL-BAL-SIGN | src/base/cobol_src/BNK1CCA.cbl:105 | WORKING-STORAGE | 1 | `s.ws_avail_bal_sign` |
| WS-ACT-BAL-SIGN | src/base/cobol_src/BNK1CCA.cbl:106 | WORKING-STORAGE | 1 | `s.ws_act_bal_sign` |
| DUMP-TITLE | src/base/cobol_src/BNK1CCA.cbl:108 | WORKING-STORAGE | 16 | `s.dump_title` |
| COMPANY-NAME-FULL | src/base/cobol_src/BNK1CCA.cbl:111 | WORKING-STORAGE | 32 | `s.company_name_full` |
| WS-U-TIME | src/base/cobol_src/BNK1CCA.cbl:113 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/BNK1CCA.cbl:114 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/BNK1CCA.cbl:115 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/BNK1CCA.cbl:122 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-TIME-DATA | src/base/cobol_src/BNK1CCA.cbl:129 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/BNK1CCA.cbl:136 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/BNK1CCA.cbl:138 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/BNK1CCA.cbl:153-153 | `premiere` |
| A010 | src/base/cobol_src/BNK1CCA.cbl:154-290 | `a010` |
| A999 | src/base/cobol_src/BNK1CCA.cbl:292-293 | `a999` |
| PROCESS-MAP | src/base/cobol_src/BNK1CCA.cbl:296-296 | `process_map` |
| PM010 | src/base/cobol_src/BNK1CCA.cbl:297-321 | `pm010` |
| PM999 | src/base/cobol_src/BNK1CCA.cbl:323-324 | `pm999` |
| RECEIVE-MAP | src/base/cobol_src/BNK1CCA.cbl:327-327 | `receive_map` |
| RM010 | src/base/cobol_src/BNK1CCA.cbl:328-400 | `rm010` |
| RM999 | src/base/cobol_src/BNK1CCA.cbl:402-403 | `rm999` |
| EDIT-DATA | src/base/cobol_src/BNK1CCA.cbl:406-406 | `edit_data` |
| ED010 | src/base/cobol_src/BNK1CCA.cbl:407-415 | `ed010` |
| ED999 | src/base/cobol_src/BNK1CCA.cbl:417-418 | `ed999` |
| GET-CUST-DATA | src/base/cobol_src/BNK1CCA.cbl:421-421 | `get_cust_data` |
| GCD010 | src/base/cobol_src/BNK1CCA.cbl:422-609 | `gcd010` |
| GCD999 | src/base/cobol_src/BNK1CCA.cbl:611-612 | `gcd999` |
| SEND-MAP | src/base/cobol_src/BNK1CCA.cbl:615-615 | `send_map` |
| SM010 | src/base/cobol_src/BNK1CCA.cbl:616-846 | `sm010` |
| SM999 | src/base/cobol_src/BNK1CCA.cbl:848-849 | `sm999` |
| SEND-TERMINATION-MSG | src/base/cobol_src/BNK1CCA.cbl:852-852 | `send_termination_msg` |
| STM010 | src/base/cobol_src/BNK1CCA.cbl:853-922 | `stm010` |
| STM999 | src/base/cobol_src/BNK1CCA.cbl:924-925 | `stm999` |
| ABEND-THIS-TASK | src/base/cobol_src/BNK1CCA.cbl:928-928 | `abend_this_task` |
| ATT010 | src/base/cobol_src/BNK1CCA.cbl:929-934 | `att010` |
| ATT999 | src/base/cobol_src/BNK1CCA.cbl:936-937 | `att999` |
| POPULATE-TIME-DATE | src/base/cobol_src/BNK1CCA.cbl:940-940 | `populate_time_date` |
| PTD010 | src/base/cobol_src/BNK1CCA.cbl:941-952 | `ptd010` |
| PTD999 | src/base/cobol_src/BNK1CCA.cbl:954-955 | `ptd999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## The programs it LINKs to

`abndproc` (ABNDPROC), `inqacccu` (INQACCCU), `inqcust` (INQCUST), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: BNK1CCA runs on the CICS model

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
