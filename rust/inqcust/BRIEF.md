# INQCUST: translation brief

Port `src/base/cobol_src/INQCUST.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> INQCUST --out <here>`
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
| SYSIDERR-RETRY | src/base/cobol_src/INQCUST.cbl:38 | WORKING-STORAGE | 3 | `s.sysiderr_retry` |
| INQCUST-RETRY | src/base/cobol_src/INQCUST.cbl:39 | WORKING-STORAGE | 4 | `s.inqcust_retry` |
| WS-CICS-WORK-AREA | src/base/cobol_src/INQCUST.cbl:41 | WORKING-STORAGE | 8 | `s.ws_cics_work_area` |
| SORTCODE | src/base/cobol_copy/SORTCODE.cpy:7 | WORKING-STORAGE | 6 | `s.sortcode` |
| OUTPUT-DATA | src/base/cobol_src/INQCUST.cbl:50 | WORKING-STORAGE | 259 | `s.output_data` |
| CUSTOMER-KY | src/base/cobol_src/INQCUST.cbl:53 | WORKING-STORAGE | 16 | `s.customer_ky` |
| CUSTOMER-KY2 | src/base/cobol_src/INQCUST.cbl:57 | WORKING-STORAGE | 16 | `s.customer_ky2` |
| RANDOM-CUSTOMER | src/base/cobol_src/INQCUST.cbl:61 | WORKING-STORAGE | 10 | `s.random_customer` |
| HIGHEST-CUST-NUMBER | src/base/cobol_src/INQCUST.cbl:62 | WORKING-STORAGE | 10 | `s.highest_cust_number` |
| EXIT-VSAM-READ | src/base/cobol_src/INQCUST.cbl:64 | WORKING-STORAGE | 1 | `s.exit_vsam_read` |
| EXIT-DB2-READ | src/base/cobol_src/INQCUST.cbl:65 | WORKING-STORAGE | 1 | `s.exit_db2_read` |
| EXIT-IMS-READ | src/base/cobol_src/INQCUST.cbl:66 | WORKING-STORAGE | 1 | `s.exit_ims_read` |
| WS-V-RETRIED | src/base/cobol_src/INQCUST.cbl:69 | WORKING-STORAGE | 1 | `s.ws_v_retried` |
| WS-D-RETRIED | src/base/cobol_src/INQCUST.cbl:70 | WORKING-STORAGE | 1 | `s.ws_d_retried` |
| WS-PROGRAM | src/base/cobol_src/INQCUST.cbl:72 | WORKING-STORAGE | 8 | `s.ws_program` |
| NCS-CUST-NO-STUFF | src/base/cobol_src/INQCUST.cbl:78 | WORKING-STORAGE | 34 | `s.ncs_cust_no_stuff` |
| WS-PASSED-DATA | src/base/cobol_src/INQCUST.cbl:90 | WORKING-STORAGE | 13 | `s.ws_passed_data` |
| WS-SORT-DIV | src/base/cobol_src/INQCUST.cbl:98 | WORKING-STORAGE | 6 | `s.ws_sort_div` |
| WS-DISP-CUST-NO-VAL | src/base/cobol_src/INQCUST.cbl:103 | WORKING-STORAGE | 18 | `s.ws_disp_cust_no_val` |
| VAR-REMIX | src/base/cobol_src/INQCUST.cbl:105 | WORKING-STORAGE | 6 | `s.var_remix` |
| VAR-REMIX2 | src/base/cobol_src/INQCUST.cbl:110 | WORKING-STORAGE | 3 | `s.var_remix2` |
| MY-ABEND-CODE | src/base/cobol_src/INQCUST.cbl:115 | WORKING-STORAGE | 4 | `s.my_abend_code` |
| WS-STORM-DRAIN | src/base/cobol_src/INQCUST.cbl:117 | WORKING-STORAGE | 1 | `s.ws_storm_drain` |
| STORM-DRAIN-CONDITION | src/base/cobol_src/INQCUST.cbl:118 | WORKING-STORAGE | 20 | `s.storm_drain_condition` |
| SQLCODE-DISPLAY | src/base/cobol_src/INQCUST.cbl:120 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| WS-INVOKING-PROGRAM | src/base/cobol_src/INQCUST.cbl:123 | WORKING-STORAGE | 8 | `s.ws_invoking_program` |
| WS-POINTER | src/base/cobol_src/INQCUST.cbl:125 | WORKING-STORAGE | 8 | `s.ws_pointer` |
| WS-POINTER-BYTES | src/base/cobol_src/INQCUST.cbl:126 | WORKING-STORAGE | 8 | `s.ws_pointer_bytes()`, a view of `ws_pointer` |
| WS-POINTER-NUMBER | src/base/cobol_src/INQCUST.cbl:127 | WORKING-STORAGE | 4 | `s.ws_pointer_number()`, a view of `ws_pointer` |
| WS-POINTER-NUMBER-DISPLAY | src/base/cobol_src/INQCUST.cbl:129 | WORKING-STORAGE | 8 | `s.ws_pointer_number_display` |
| WS-U-TIME | src/base/cobol_src/INQCUST.cbl:131 | WORKING-STORAGE | 8 | `s.ws_u_time` |
| WS-ORIG-DATE | src/base/cobol_src/INQCUST.cbl:132 | WORKING-STORAGE | 10 | `s.ws_orig_date` |
| WS-ORIG-DATE-GRP | src/base/cobol_src/INQCUST.cbl:133 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp()`, a view of `ws_orig_date` |
| WS-ORIG-DATE-GRP-X | src/base/cobol_src/INQCUST.cbl:140 | WORKING-STORAGE | 10 | `s.ws_orig_date_grp_x` |
| WS-TIME-DATA | src/base/cobol_src/INQCUST.cbl:147 | WORKING-STORAGE | 6 | `s.ws_time_data` |
| WS-ABEND-PGM | src/base/cobol_src/INQCUST.cbl:154 | WORKING-STORAGE | 8 | `s.ws_abend_pgm` |
| ABNDINFO-REC | src/base/cobol_src/INQCUST.cbl:156 | WORKING-STORAGE | 681 | `s.abndinfo_rec` |
| DFHCOMMAREA | src/base/cobol_src/INQCUST.cbl:161 | LINKAGE | 269 | `s.dfhcommarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/INQCUST.cbl:166-166 | `premiere` |
| P010 | src/base/cobol_src/INQCUST.cbl:167-240 | `p010` |
| P999 | src/base/cobol_src/INQCUST.cbl:242-243 | `p999` |
| READ-CUSTOMER-NCS | src/base/cobol_src/INQCUST.cbl:246-246 | `read_customer_ncs` |
| RCN010 | src/base/cobol_src/INQCUST.cbl:247-254 | `rcn010` |
| RCN999 | src/base/cobol_src/INQCUST.cbl:255-256 | `rcn999` |
| READ-CUSTOMER-VSAM | src/base/cobol_src/INQCUST.cbl:258-258 | `read_customer_vsam` |
| RCV010 | src/base/cobol_src/INQCUST.cbl:259-422 | `rcv010` |
| RCV999 | src/base/cobol_src/INQCUST.cbl:424-425 | `rcv999` |
| GET-ME-OUT-OF-HERE | src/base/cobol_src/INQCUST.cbl:428-428 | `get_me_out_of_here` |
| GMOFH010 | src/base/cobol_src/INQCUST.cbl:429-434 | `gmofh010` |
| GMOFH999 | src/base/cobol_src/INQCUST.cbl:436-437 | `gmofh999` |
| ABEND-HANDLING | src/base/cobol_src/INQCUST.cbl:440-440 | `abend_handling` |
| AH010 | src/base/cobol_src/INQCUST.cbl:441-558 | `ah010` |
| AH999 | src/base/cobol_src/INQCUST.cbl:560-561 | `ah999` |
| GET-LAST-CUSTOMER-VSAM | src/base/cobol_src/INQCUST.cbl:564-564 | `get_last_customer_vsam` |
| GLCV010 | src/base/cobol_src/INQCUST.cbl:565-669 | `glcv010` |
| GLCVE999 | src/base/cobol_src/INQCUST.cbl:671-672 | `glcve999` |
| POPULATE-TIME-DATE | src/base/cobol_src/INQCUST.cbl:675-675 | `populate_time_date` |
| PTD010 | src/base/cobol_src/INQCUST.cbl:676-687 | `ptd010` |
| PTD999 | src/base/cobol_src/INQCUST.cbl:689-694 | `ptd999` |
| GENERATE-RANDOM-CUSTOMER | src/base/cobol_src/INQCUST.cbl:695-695 | `generate_random_customer` |
| GRC010 | src/base/cobol_src/INQCUST.cbl:696-699 | `grc010` |
| GRC999 | src/base/cobol_src/INQCUST.cbl:700-704 | `grc999` |
| GENERATE-RANDOM-CUSTOMER-AGAIN | src/base/cobol_src/INQCUST.cbl:705-705 | `generate_random_customer_again` |
| GRCA10 | src/base/cobol_src/INQCUST.cbl:706-709 | `grca10` |
| GRCA99 | src/base/cobol_src/INQCUST.cbl:710-711 | `grca99` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## A program others LINK to

DFHCOMMAREA is `self.s.dfhcommarea`; `run` gives it back when the program
ends, abend or not. Only a LINK runs INQCUST, so that is what the
goldens do, several to a session.

## The programs it LINKs to

`abndproc` (ABNDPROC), and those they LINK to, run in the goldens' sessions: the
original's in its build, their ports in this one's. Port them first.

- `self.cics.link(b"NAME", commarea)?` runs one on the bytes given and hands
  them back; it returns LINK's RESP, `unhandled` without a RESP option.
- An abend that no exit below takes comes out of `link` as an error, RESP or
  not: an abend is no condition of LINK. An exit of this program then gets
  it, as one of its own.

## Online: INQCUST runs on the CICS model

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
