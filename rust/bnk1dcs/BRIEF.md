# BNK1DCS: translation brief

Port `src/base/cobol_src/BNK1DCS.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> BNK1DCS --out <here>`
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
| WS-CICS-WORK-AREA | src/base/cobol_src/BNK1DCS.cbl:32 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| WS-FAIL-INFO | src/base/cobol_src/BNK1DCS.cbl:36 | WORKING-STORAGE | 127 | `s.ws_fail_info` |
| SWITCHES | src/base/cobol_src/BNK1DCS.cbl:44 | WORKING-STORAGE | 1 | `s.switches` |
| FLAGS | src/base/cobol_src/BNK1DCS.cbl:48 | WORKING-STORAGE | 1 | `s.flags` |
| ACTION-ALPHA | src/base/cobol_src/BNK1DCS.cbl:54 | WORKING-STORAGE | 1 | `s.action_alpha` |
| END-OF-SESSION-MESSAGE | src/base/cobol_src/BNK1DCS.cbl:60 | WORKING-STORAGE | 13 | `s.end_of_session_message` |
| RESPONSE-CODE | src/base/cobol_src/BNK1DCS.cbl:62 | WORKING-STORAGE | 4 | `s.response_code` |
| COMMUNICATION-AREA | src/base/cobol_src/BNK1DCS.cbl:64 | WORKING-STORAGE | 1 | `s.communication_area` |
| BNK1DCI | src/base/bms_src/BNK1DCM.bms:1 | WORKING-STORAGE | 565 | `s.bnk1dci` |
| BNK1DCO | src/base/bms_src/BNK1DCM.bms:105 | WORKING-STORAGE | 565 | `s.bnk1dco()`, a view of `bnk1dci` |
| WS-UCTRANS | src/base/cobol_src/BNK1DCS.cbl:70 | WORKING-STORAGE | 4 | `s.ws_uctrans` |
| STORED-UCTRANS | src/base/cobol_src/BNK1DCS.cbl:71 | WORKING-STORAGE | 4 | `s.stored_uctrans` |
| COMM-DOB-SPLIT | src/base/cobol_src/BNK1DCS.cbl:73 | WORKING-STORAGE | 8 | `s.comm_dob_split` |
| COMM-ADDR-SPLIT | src/base/cobol_src/BNK1DCS.cbl:78 | WORKING-STORAGE | 160 | `s.comm_addr_split` |
| COMM-DOB-UPD-FORMAT | src/base/cobol_src/BNK1DCS.cbl:83 | WORKING-STORAGE | 8 | `s.comm_dob_upd_format` |
| COMM-CS-REVIEW-UPD-FORMAT | src/base/cobol_src/BNK1DCS.cbl:93 | WORKING-STORAGE | 8 | `s.comm_cs_review_upd_format` |
| CREDIT-SCORE-UPD-FORMAT | src/base/cobol_src/BNK1DCS.cbl:103 | WORKING-STORAGE | 3 | `s.credit_score_upd_format` |
| COMM-ADDR-UPD-SPLIT | src/base/cobol_src/BNK1DCS.cbl:109 | WORKING-STORAGE | 160 | `s.comm_addr_upd_split` |
| INQCUST-COMMAREA | src/base/cobol_src/BNK1DCS.cbl:114 | WORKING-STORAGE | 269 | `s.inqcust_commarea` |
| DELCUS-COMMAREA | src/base/cobol_src/BNK1DCS.cbl:117 | WORKING-STORAGE | 261 | `s.delcus_commarea` |
| UPDCUST-COMMAREA | src/base/cobol_src/BNK1DCS.cbl:120 | WORKING-STORAGE | 261 | `s.updcust_commarea` |
| WS-COMM-AREA | src/base/cobol_src/BNK1DCS.cbl:123 | WORKING-STORAGE | 266 | `s.ws_comm_area` |
| WS-VALIDATE-NAME | src/base/cobol_src/BNK1DCS.cbl:137 | WORKING-STORAGE | 60 | `s.ws_validate_name` |
| WS-UNSTR-TITLE | src/base/cobol_src/BNK1DCS.cbl:138 | WORKING-STORAGE | 9 | `s.ws_unstr_title` |
| WS-TITLE-VALID | src/base/cobol_src/BNK1DCS.cbl:139 | WORKING-STORAGE | 1 | `s.ws_title_valid` |
| WS-U-TIME | src/base/cobol_src/BNK1DCS.cbl:143 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/BNK1DCS.cbl:144 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/BNK1DCS.cbl:145 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/BNK1DCS.cbl:152 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-TIME-DATA | src/base/cobol_src/BNK1DCS.cbl:159 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/BNK1DCS.cbl:166 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/BNK1DCS.cbl:168 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/BNK1DCS.cbl:189-189 | `premiere` |
| A010 | src/base/cobol_src/BNK1DCS.cbl:190-394 | `a010` |
| A999 | src/base/cobol_src/BNK1DCS.cbl:396-397 | `a999` |
| PROCESS-MAP | src/base/cobol_src/BNK1DCS.cbl:400-400 | `process_map` |
| PM010 | src/base/cobol_src/BNK1DCS.cbl:401-490 | `pm010` |
| PM999 | src/base/cobol_src/BNK1DCS.cbl:492-493 | `pm999` |
| RECEIVE-MAP | src/base/cobol_src/BNK1DCS.cbl:496-496 | `receive_map` |
| RM010 | src/base/cobol_src/BNK1DCS.cbl:497-669 | `rm010` |
| RM999 | src/base/cobol_src/BNK1DCS.cbl:671-672 | `rm999` |
| EDIT-DATA | src/base/cobol_src/BNK1DCS.cbl:675-675 | `edit_data` |
| ED010 | src/base/cobol_src/BNK1DCS.cbl:676-700 | `ed010` |
| ED999 | src/base/cobol_src/BNK1DCS.cbl:702-703 | `ed999` |
| EDIT-DATA2 | src/base/cobol_src/BNK1DCS.cbl:706-706 | `edit_data2` |
| ED2010 | src/base/cobol_src/BNK1DCS.cbl:707-788 | `ed2010` |
| ED2999 | src/base/cobol_src/BNK1DCS.cbl:790-791 | `ed2999` |
| VALIDATE-DATA | src/base/cobol_src/BNK1DCS.cbl:794-794 | `validate_data` |
| VD010 | src/base/cobol_src/BNK1DCS.cbl:795-817 | `vd010` |
| VD999 | src/base/cobol_src/BNK1DCS.cbl:819-820 | `vd999` |
| GET-CUST-DATA | src/base/cobol_src/BNK1DCS.cbl:823-823 | `get_cust_data` |
| GCD010 | src/base/cobol_src/BNK1DCS.cbl:824-956 | `gcd010` |
| GCD999 | src/base/cobol_src/BNK1DCS.cbl:957-958 | `gcd999` |
| DEL-CUST-DATA | src/base/cobol_src/BNK1DCS.cbl:961-961 | `del_cust_data` |
| DCD010 | src/base/cobol_src/BNK1DCS.cbl:962-1115 | `dcd010` |
| DCD999 | src/base/cobol_src/BNK1DCS.cbl:1117-1118 | `dcd999` |
| UPDATE-CUST-DATA | src/base/cobol_src/BNK1DCS.cbl:1121-1121 | `update_cust_data` |
| UPDCD010 | src/base/cobol_src/BNK1DCS.cbl:1122-1315 | `updcd010` |
| UPDCD999 | src/base/cobol_src/BNK1DCS.cbl:1317-1318 | `updcd999` |
| UNPROT-CUST-DATA | src/base/cobol_src/BNK1DCS.cbl:1321-1321 | `unprot_cust_data` |
| UCD010 | src/base/cobol_src/BNK1DCS.cbl:1322-1398 | `ucd010` |
| UCD999 | src/base/cobol_src/BNK1DCS.cbl:1400-1401 | `ucd999` |
| SEND-MAP | src/base/cobol_src/BNK1DCS.cbl:1404-1404 | `send_map` |
| SM010 | src/base/cobol_src/BNK1DCS.cbl:1405-1639 | `sm010` |
| SM999 | src/base/cobol_src/BNK1DCS.cbl:1641-1642 | `sm999` |
| STORE-TERM-DEF | src/base/cobol_src/BNK1DCS.cbl:1645-1645 | `store_term_def` |
| STD010 | src/base/cobol_src/BNK1DCS.cbl:1646-1740 | `std010` |
| STD999 | src/base/cobol_src/BNK1DCS.cbl:1742-1743 | `std999` |
| RESTORE-TERM-DEF | src/base/cobol_src/BNK1DCS.cbl:1746-1746 | `restore_term_def` |
| RTD010 | src/base/cobol_src/BNK1DCS.cbl:1747-1825 | `rtd010` |
| RTD999 | src/base/cobol_src/BNK1DCS.cbl:1827-1828 | `rtd999` |
| SEND-TERMINATION-MSG | src/base/cobol_src/BNK1DCS.cbl:1831-1831 | `send_termination_msg` |
| STM010 | src/base/cobol_src/BNK1DCS.cbl:1832-1904 | `stm010` |
| STM999 | src/base/cobol_src/BNK1DCS.cbl:1906-1907 | `stm999` |
| ABEND-THIS-TASK | src/base/cobol_src/BNK1DCS.cbl:1910-1910 | `abend_this_task` |
| ATT010 | src/base/cobol_src/BNK1DCS.cbl:1911-1918 | `att010` |
| ATT999 | src/base/cobol_src/BNK1DCS.cbl:1920-1921 | `att999` |
| POPULATE-TIME-DATE | src/base/cobol_src/BNK1DCS.cbl:1924-1924 | `populate_time_date` |
| PTD10 | src/base/cobol_src/BNK1DCS.cbl:1925-1937 | `ptd10` |
| PTD999 | src/base/cobol_src/BNK1DCS.cbl:1939-1940 | `ptd999` |
| PROT-CUST-DATA | src/base/cobol_src/BNK1DCS.cbl:1943-1943 | `prot_cust_data` |
| PCD010 | src/base/cobol_src/BNK1DCS.cbl:1944-2038 | `pcd010` |
| PCD999 | src/base/cobol_src/BNK1DCS.cbl:2040-2041 | `pcd999` |
| ABEND-HANDLING | src/base/cobol_src/BNK1DCS.cbl:2044-2044 | `abend_handling` |
| AH010 | src/base/cobol_src/BNK1DCS.cbl:2045-2053 | `ah010` |
| AH999 | src/base/cobol_src/BNK1DCS.cbl:2055-2056 | `ah999` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## The programs it LINKs to

`abndproc` (ABNDPROC), `inqcust` (INQCUST), `delcus` (DELCUS), `updcust` (UPDCUST), `delacc` (DELACC), `inqacccu` (INQACCCU), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: BNK1DCS runs on the CICS model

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
