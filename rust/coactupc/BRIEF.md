# COACTUPC: translation brief

Port `cbl/COACTUPC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COACTUPC --out <here>`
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

- edited pictures at cbl/COACTUPC.cbl:371: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

CALLs: CSUTLDTC.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-MISC-STORAGE | cbl/COACTUPC.cbl:35 | WORKING-STORAGE | 2196 | `s.ws_misc_storage` |
| WS-LITERALS | cbl/COACTUPC.cbl:532 | WORKING-STORAGE | 234 | `s.ws_literals` |
| CC-WORK-AREAS | cpy/CVCRD01Y.cpy:1 | WORKING-STORAGE | 213 | `s.cc_work_areas` |
| WS-US-PHONE-AREA-CODE-TO-EDIT | cpy/CSLKPCDY.cpy:24 | WORKING-STORAGE | 3 | `s.ws_us_phone_area_code_to_edit` |
| US-STATE-CODE-TO-EDIT | cpy/CSLKPCDY.cpy:1012 | WORKING-STORAGE | 2 | `s.us_state_code_to_edit` |
| US-STATE-ZIPCODE-TO-EDIT | cpy/CSLKPCDY.cpy:1071 | WORKING-STORAGE | 7 | `s.us_state_zipcode_to_edit` |
| LIT-ALL-ALPHA-FROM | cbl/COACTUPC.cbl:607 | WORKING-STORAGE | 52 | `s.lit_all_alpha_from` |
| LIT-ALL-ALPHANUM-FROM | cbl/COACTUPC.cbl:608 | WORKING-STORAGE | 62 | `s.lit_all_alphanum_from` |
| LIT-ALL-NUM-FROM | cbl/COACTUPC.cbl:609 | WORKING-STORAGE | 10 | `s.lit_all_num_from` |
| LIT-ALPHA-SPACES-TO | cbl/COACTUPC.cbl:610 | WORKING-STORAGE | 52 | `s.lit_alpha_spaces_to` |
| LIT-ALPHANUM-SPACES-TO | cbl/COACTUPC.cbl:611 | WORKING-STORAGE | 62 | `s.lit_alphanum_spaces_to` |
| LIT-NUM-SPACES-TO | cbl/COACTUPC.cbl:612 | WORKING-STORAGE | 10 | `s.lit_num_spaces_to` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| CACTUPAI | cpy-bms/COACTUP.CPY:17 | WORKING-STORAGE | 1095 | `s.cactupai` |
| CACTUPAO | cpy-bms/COACTUP.CPY:343 | WORKING-STORAGE | 1095 | `s.cactupao()`, a view of `cactupai` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| ABEND-DATA | cpy/CSMSG02Y.cpy:21 | WORKING-STORAGE | 134 | `s.abend_data` |
| SEC-USER-DATA | cpy/CSUSR01Y.cpy:17 | WORKING-STORAGE | 80 | `s.sec_user_data` |
| ACCOUNT-RECORD | cpy/CVACT01Y.cpy:4 | WORKING-STORAGE | 300 | `s.account_record` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| CUSTOMER-RECORD | cpy/CVCUS01Y.cpy:4 | WORKING-STORAGE | 500 | `s.customer_record` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 160 | `s.carddemo_commarea` |
| WS-THIS-PROGCOMMAREA | cbl/COACTUPC.cbl:652 | WORKING-STORAGE | 873 | `s.ws_this_progcommarea` |
| WS-COMMAREA | cbl/COACTUPC.cbl:850 | WORKING-STORAGE | 2000 | `s.ws_commarea` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0000-MAIN | cbl/COACTUPC.cbl:859-1005 | `p0000_main` |
| COMMON-RETURN | cbl/COACTUPC.cbl:1007-1020 | `common_return` |
| 0000-MAIN-EXIT | cbl/COACTUPC.cbl:1021-1023 | `p0000_main_exit` |
| 1000-PROCESS-INPUTS | cbl/COACTUPC.cbl:1025-1035 | `p1000_process_inputs` |
| 1000-PROCESS-INPUTS-EXIT | cbl/COACTUPC.cbl:1036-1038 | `p1000_process_inputs_exit` |
| 1100-RECEIVE-MAP | cbl/COACTUPC.cbl:1039-1425 | `p1100_receive_map` |
| 1100-RECEIVE-MAP-EXIT | cbl/COACTUPC.cbl:1426-1428 | `p1100_receive_map_exit` |
| 1200-EDIT-MAP-INPUTS | cbl/COACTUPC.cbl:1429-1676 | `p1200_edit_map_inputs` |
| 1200-EDIT-MAP-INPUTS-EXIT | cbl/COACTUPC.cbl:1678-1680 | `p1200_edit_map_inputs_exit` |
| 1205-COMPARE-OLD-NEW | cbl/COACTUPC.cbl:1681-1775 | `p1205_compare_old_new` |
| 1205-COMPARE-OLD-NEW-EXIT | cbl/COACTUPC.cbl:1777-1782 | `p1205_compare_old_new_exit` |
| 1210-EDIT-ACCOUNT | cbl/COACTUPC.cbl:1783-1818 | `p1210_edit_account` |
| 1210-EDIT-ACCOUNT-EXIT | cbl/COACTUPC.cbl:1820-1822 | `p1210_edit_account_exit` |
| 1215-EDIT-MANDATORY | cbl/COACTUPC.cbl:1824-1851 | `p1215_edit_mandatory` |
| 1215-EDIT-MANDATORY-EXIT | cbl/COACTUPC.cbl:1852-1854 | `p1215_edit_mandatory_exit` |
| 1220-EDIT-YESNO | cbl/COACTUPC.cbl:1856-1893 | `p1220_edit_yesno` |
| 1220-EDIT-YESNO-EXIT | cbl/COACTUPC.cbl:1894-1896 | `p1220_edit_yesno_exit` |
| 1225-EDIT-ALPHA-REQD | cbl/COACTUPC.cbl:1898-1950 | `p1225_edit_alpha_reqd` |
| 1225-EDIT-ALPHA-REQD-EXIT | cbl/COACTUPC.cbl:1951-1953 | `p1225_edit_alpha_reqd_exit` |
| 1230-EDIT-ALPHANUM-REQD | cbl/COACTUPC.cbl:1955-2008 | `p1230_edit_alphanum_reqd` |
| 1230-EDIT-ALPHANUM-REQD-EXIT | cbl/COACTUPC.cbl:2009-2011 | `p1230_edit_alphanum_reqd_exit` |
| 1235-EDIT-ALPHA-OPT | cbl/COACTUPC.cbl:2012-2056 | `p1235_edit_alpha_opt` |
| 1235-EDIT-ALPHA-OPT-EXIT | cbl/COACTUPC.cbl:2057-2059 | `p1235_edit_alpha_opt_exit` |
| 1240-EDIT-ALPHANUM-OPT | cbl/COACTUPC.cbl:2061-2104 | `p1240_edit_alphanum_opt` |
| 1240-EDIT-ALPHANUM-OPT-EXIT | cbl/COACTUPC.cbl:2105-2107 | `p1240_edit_alphanum_opt_exit` |
| 1245-EDIT-NUM-REQD | cbl/COACTUPC.cbl:2109-2175 | `p1245_edit_num_reqd` |
| 1245-EDIT-NUM-REQD-EXIT | cbl/COACTUPC.cbl:2176-2178 | `p1245_edit_num_reqd_exit` |
| 1250-EDIT-SIGNED-9V2 | cbl/COACTUPC.cbl:2180-2219 | `p1250_edit_signed_9v2` |
| 1250-EDIT-SIGNED-9V2-EXIT | cbl/COACTUPC.cbl:2221-2223 | `p1250_edit_signed_9v2_exit` |
| 1260-EDIT-US-PHONE-NUM | cbl/COACTUPC.cbl:2225-2245 | `p1260_edit_us_phone_num` |
| EDIT-AREA-CODE | cbl/COACTUPC.cbl:2246-2315 | `edit_area_code` |
| EDIT-US-PHONE-PREFIX | cbl/COACTUPC.cbl:2316-2368 | `edit_us_phone_prefix` |
| EDIT-US-PHONE-LINENUM | cbl/COACTUPC.cbl:2370-2422 | `edit_us_phone_linenum` |
| EDIT-US-PHONE-EXIT | cbl/COACTUPC.cbl:2424-2426 | `edit_us_phone_exit` |
| 1260-EDIT-US-PHONE-NUM-EXIT | cbl/COACTUPC.cbl:2427-2429 | `p1260_edit_us_phone_num_exit` |
| 1265-EDIT-US-SSN | cbl/COACTUPC.cbl:2431-2488 | `p1265_edit_us_ssn` |
| 1265-EDIT-US-SSN-EXIT | cbl/COACTUPC.cbl:2489-2491 | `p1265_edit_us_ssn_exit` |
| 1270-EDIT-US-STATE-CD | cbl/COACTUPC.cbl:2493-2510 | `p1270_edit_us_state_cd` |
| 1270-EDIT-US-STATE-CD-EXIT | cbl/COACTUPC.cbl:2511-2513 | `p1270_edit_us_state_cd_exit` |
| 1275-EDIT-FICO-SCORE | cbl/COACTUPC.cbl:2514-2530 | `p1275_edit_fico_score` |
| 1275-EDIT-FICO-SCORE-EXIT | cbl/COACTUPC.cbl:2531-2535 | `p1275_edit_fico_score_exit` |
| 1280-EDIT-US-STATE-ZIP-CD | cbl/COACTUPC.cbl:2536-2557 | `p1280_edit_us_state_zip_cd` |
| 1280-EDIT-US-STATE-ZIP-CD-EXIT | cbl/COACTUPC.cbl:2558-2560 | `p1280_edit_us_state_zip_cd_exit` |
| 2000-DECIDE-ACTION | cbl/COACTUPC.cbl:2562-2642 | `p2000_decide_action` |
| 2000-DECIDE-ACTION-EXIT | cbl/COACTUPC.cbl:2643-2645 | `p2000_decide_action_exit` |
| 3000-SEND-MAP | cbl/COACTUPC.cbl:2649-2662 | `p3000_send_map` |
| 3000-SEND-MAP-EXIT | cbl/COACTUPC.cbl:2664-2666 | `p3000_send_map_exit` |
| 3100-SCREEN-INIT | cbl/COACTUPC.cbl:2668-2692 | `p3100_screen_init` |
| 3100-SCREEN-INIT-EXIT | cbl/COACTUPC.cbl:2694-2696 | `p3100_screen_init_exit` |
| 3200-SETUP-SCREEN-VARS | cbl/COACTUPC.cbl:2698-2726 | `p3200_setup_screen_vars` |
| 3200-SETUP-SCREEN-VARS-EXIT | cbl/COACTUPC.cbl:2727-2729 | `p3200_setup_screen_vars_exit` |
| 3201-SHOW-INITIAL-VALUES | cbl/COACTUPC.cbl:2731-2781 | `p3201_show_initial_values` |
| 3201-SHOW-INITIAL-VALUES-EXIT | cbl/COACTUPC.cbl:2783-2785 | `p3201_show_initial_values_exit` |
| 3202-SHOW-ORIGINAL-VALUES | cbl/COACTUPC.cbl:2787-2865 | `p3202_show_original_values` |
| 3202-SHOW-ORIGINAL-VALUES-EXIT | cbl/COACTUPC.cbl:2867-2869 | `p3202_show_original_values_exit` |
| 3203-SHOW-UPDATED-VALUES | cbl/COACTUPC.cbl:2870-2949 | `p3203_show_updated_values` |
| 3203-SHOW-UPDATED-VALUES-EXIT | cbl/COACTUPC.cbl:2951-2953 | `p3203_show_updated_values_exit` |
| 3250-SETUP-INFOMSG | cbl/COACTUPC.cbl:2955-2982 | `p3250_setup_infomsg` |
| 3250-SETUP-INFOMSG-EXIT | cbl/COACTUPC.cbl:2983-2985 | `p3250_setup_infomsg_exit` |
| 3300-SETUP-SCREEN-ATTRS | cbl/COACTUPC.cbl:2986-3436 | `p3300_setup_screen_attrs` |
| 3300-SETUP-SCREEN-ATTRS-EXIT | cbl/COACTUPC.cbl:3437-3439 | `p3300_setup_screen_attrs_exit` |
| 3310-PROTECT-ALL-ATTRS | cbl/COACTUPC.cbl:3441-3495 | `p3310_protect_all_attrs` |
| 3310-PROTECT-ALL-ATTRS-EXIT | cbl/COACTUPC.cbl:3496-3498 | `p3310_protect_all_attrs_exit` |
| 3320-UNPROTECT-FEW-ATTRS | cbl/COACTUPC.cbl:3500-3561 | `p3320_unprotect_few_attrs` |
| 3320-UNPROTECT-FEW-ATTRS-EXIT | cbl/COACTUPC.cbl:3562-3564 | `p3320_unprotect_few_attrs_exit` |
| 3390-SETUP-INFOMSG-ATTRS | cbl/COACTUPC.cbl:3566-3583 | `p3390_setup_infomsg_attrs` |
| 3390-SETUP-INFOMSG-ATTRS-EXIT | cbl/COACTUPC.cbl:3584-3586 | `p3390_setup_infomsg_attrs_exit` |
| 3400-SEND-SCREEN | cbl/COACTUPC.cbl:3589-3602 | `p3400_send_screen` |
| 3400-SEND-SCREEN-EXIT | cbl/COACTUPC.cbl:3603-3605 | `p3400_send_screen_exit` |
| 9000-READ-ACCT | cbl/COACTUPC.cbl:3608-3644 | `p9000_read_acct` |
| 9000-READ-ACCT-EXIT | cbl/COACTUPC.cbl:3647-3649 | `p9000_read_acct_exit` |
| 9200-GETCARDXREF-BYACCT | cbl/COACTUPC.cbl:3650-3697 | `p9200_getcardxref_byacct` |
| 9200-GETCARDXREF-BYACCT-EXIT | cbl/COACTUPC.cbl:3698-3700 | `p9200_getcardxref_byacct_exit` |
| 9300-GETACCTDATA-BYACCT | cbl/COACTUPC.cbl:3701-3747 | `p9300_getacctdata_byacct` |
| 9300-GETACCTDATA-BYACCT-EXIT | cbl/COACTUPC.cbl:3748-3750 | `p9300_getacctdata_byacct_exit` |
| 9400-GETCUSTDATA-BYCUST | cbl/COACTUPC.cbl:3752-3796 | `p9400_getcustdata_bycust` |
| 9400-GETCUSTDATA-BYCUST-EXIT | cbl/COACTUPC.cbl:3797-3799 | `p9400_getcustdata_bycust_exit` |
| 9500-STORE-FETCHED-DATA | cbl/COACTUPC.cbl:3801-3884 | `p9500_store_fetched_data` |
| 9500-STORE-FETCHED-DATA-EXIT | cbl/COACTUPC.cbl:3885-3887 | `p9500_store_fetched_data_exit` |
| 9600-WRITE-PROCESSING | cbl/COACTUPC.cbl:3888-4104 | `p9600_write_processing` |
| 9600-WRITE-PROCESSING-EXIT | cbl/COACTUPC.cbl:4105-4107 | `p9600_write_processing_exit` |
| 9700-CHECK-CHANGE-IN-REC | cbl/COACTUPC.cbl:4109-4192 | `p9700_check_change_in_rec` |
| 9700-CHECK-CHANGE-IN-REC-EXIT | cbl/COACTUPC.cbl:4193-4200 | `p9700_check_change_in_rec_exit` |
| YYYY-STORE-PFKEY | cpy/CSSTRPFY.cpy:17-79 | `yyyy_store_pfkey` |
| YYYY-STORE-PFKEY-EXIT | cpy/CSSTRPFY.cpy:80-85 | `yyyy_store_pfkey_exit` |
| ABEND-ROUTINE | cbl/COACTUPC.cbl:4203-4225 | `abend_routine` |
| ABEND-ROUTINE-EXIT | cbl/COACTUPC.cbl:4226-4236 | `abend_routine_exit` |
| EDIT-DATE-CCYYMMDD | cpy/CSUTLDPY.cpy:18-24 | `edit_date_ccyymmdd` |
| EDIT-YEAR-CCYY | cpy/CSUTLDPY.cpy:25-87 | `edit_year_ccyy` |
| EDIT-YEAR-CCYY-EXIT | cpy/CSUTLDPY.cpy:88-90 | `edit_year_ccyy_exit` |
| EDIT-MONTH | cpy/CSUTLDPY.cpy:91-144 | `edit_month` |
| EDIT-MONTH-EXIT | cpy/CSUTLDPY.cpy:145-147 | `edit_month_exit` |
| EDIT-DAY | cpy/CSUTLDPY.cpy:150-204 | `edit_day` |
| EDIT-DAY-EXIT | cpy/CSUTLDPY.cpy:205-207 | `edit_day_exit` |
| EDIT-DAY-MONTH-YEAR | cpy/CSUTLDPY.cpy:209-279 | `edit_day_month_year` |
| EDIT-DAY-MONTH-YEAR-EXIT | cpy/CSUTLDPY.cpy:280-282 | `edit_day_month_year_exit` |
| EDIT-DATE-LE | cpy/CSUTLDPY.cpy:284-321 | `edit_date_le` |
| EDIT-DATE-LE-EXIT | cpy/CSUTLDPY.cpy:323-328 | `edit_date_le_exit` |
| EDIT-DATE-CCYYMMDD-EXIT | cpy/CSUTLDPY.cpy:329-340 | `edit_date_ccyymmdd_exit` |
| EDIT-DATE-OF-BIRTH | cpy/CSUTLDPY.cpy:341-369 | `edit_date_of_birth` |
| EDIT-DATE-OF-BIRTH-EXIT | cpy/CSUTLDPY.cpy:370-375 | `edit_date_of_birth_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## CALL 'CSUTLDTC'

It is a port of its own, `csutldtc`, which this crate depends on:
`csutldtc::call(self.cics, &mut self.csutldtc, ...)` gives its RETURN-CODE.
Port it first. It takes each item at the length its LINKAGE SECTION says:
where that is more than the item this program passes, pass the bytes that
follow the item in storage too.

## Online: COACTUPC runs on the CICS model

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
