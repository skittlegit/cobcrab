# BANKDATA: translation brief

Port `src/base/cobol_src/BANKDATA.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> BANKDATA --out <here>`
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

Run with a JCL PARM (`1,10000,1,1000000000000000` at etc/install/base/installjcl/BANKDATA.jcl:94) passed as `PARM-BUFFER`: a halfword length, then the text.

CALLs: CEEDATM, CEEGMT.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| CUSTOMER-FILE | VSAM | indexed | random | OUTPUT | 259 | CUSTOMER-KEY (4, 16) | CUSTOMER-VSAM-STATUS |  |
| CONTROL | CONTROL | table | random | I-O | 76 | CONTROL_NAME (0, 32) |  |  |
| ACCOUNT | ACCOUNT | table | random | I-O | 88 | ACCOUNT_SORTCODE ACCOUNT_NUMBER (14, 14) |  |  |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| CUSTOMER-RECORD-STRUCTURE | src/base/cobol_src/BANKDATA.cbl:60 | FILE | 259 | `s.customer_record_structure` |
| WS-ACCOUNT-OPENED-DAY | src/base/cobol_src/BANKDATA.cbl:77 | WORKING-STORAGE | 2 | `s.ws_account_opened_day` |
| WS-ACCOUNT-OPENED-MONTH | src/base/cobol_src/BANKDATA.cbl:78 | WORKING-STORAGE | 2 | `s.ws_account_opened_month` |
| WS-ACCOUNT-OPENED-YEAR | src/base/cobol_src/BANKDATA.cbl:79 | WORKING-STORAGE | 4 | `s.ws_account_opened_year` |
| HOST-ACCOUNT-ROW | src/base/cobol_src/BANKDATA.cbl:82 | WORKING-STORAGE | 88 | `s.host_account_row` |
| DISP-LOT | src/base/cobol_src/BANKDATA.cbl:124 | WORKING-STORAGE | 5 | `s.disp_lot` |
| DISP-REASON-CODE | src/base/cobol_src/BANKDATA.cbl:128 | WORKING-STORAGE | 18 | `s.disp_reason_code` |
| START-KEY | src/base/cobol_src/BANKDATA.cbl:130 | WORKING-STORAGE | 10 | `s.start_key` |
| END-KEY | src/base/cobol_src/BANKDATA.cbl:131 | WORKING-STORAGE | 10 | `s.end_key` |
| STEP-KEY | src/base/cobol_src/BANKDATA.cbl:132 | WORKING-STORAGE | 10 | `s.step_key` |
| TESTNM | src/base/cobol_src/BANKDATA.cbl:133 | WORKING-STORAGE | 4 | `s.testnm` |
| CUSTOMER-VSAM-STATUS | src/base/cobol_src/BANKDATA.cbl:135 | WORKING-STORAGE | 2 | `s.customer_vsam_status` |
| NEXT-KEY | src/base/cobol_src/BANKDATA.cbl:139 | WORKING-STORAGE | 10 | `s.next_key` |
| FORENAMES | src/base/cobol_src/BANKDATA.cbl:141 | WORKING-STORAGE | 2000 | `s.forenames` |
| FORENAMES-CNT | src/base/cobol_src/BANKDATA.cbl:145 | WORKING-STORAGE | 4 | `s.forenames_cnt` |
| FORENAMES-PTR | src/base/cobol_src/BANKDATA.cbl:146 | WORKING-STORAGE | 4 | `s.forenames_ptr` |
| STREET-NAME-TREES | src/base/cobol_src/BANKDATA.cbl:148 | WORKING-STORAGE | 520 | `s.street_name_trees` |
| STREET-NAME-T-CNT | src/base/cobol_src/BANKDATA.cbl:152 | WORKING-STORAGE | 4 | `s.street_name_t_cnt` |
| STREET-NAME-T-PTR | src/base/cobol_src/BANKDATA.cbl:153 | WORKING-STORAGE | 4 | `s.street_name_t_ptr` |
| STREET-NAME-ROADS | src/base/cobol_src/BANKDATA.cbl:155 | WORKING-STORAGE | 380 | `s.street_name_roads` |
| STREET-NAME-R-CNT | src/base/cobol_src/BANKDATA.cbl:159 | WORKING-STORAGE | 4 | `s.street_name_r_cnt` |
| STREET-NAME-R-PTR | src/base/cobol_src/BANKDATA.cbl:160 | WORKING-STORAGE | 4 | `s.street_name_r_ptr` |
| TOWNS | src/base/cobol_src/BANKDATA.cbl:162 | WORKING-STORAGE | 1000 | `s.towns` |
| TOWN-COUNT | src/base/cobol_src/BANKDATA.cbl:166 | WORKING-STORAGE | 4 | `s.town_count` |
| TOWN-PTR | src/base/cobol_src/BANKDATA.cbl:167 | WORKING-STORAGE | 4 | `s.town_ptr` |
| INITIALS | src/base/cobol_src/BANKDATA.cbl:169 | WORKING-STORAGE | 30 | `s.initials` |
| INITIALS-CNT | src/base/cobol_src/BANKDATA.cbl:172 | WORKING-STORAGE | 4 | `s.initials_cnt` |
| INITIALS-PTR | src/base/cobol_src/BANKDATA.cbl:173 | WORKING-STORAGE | 4 | `s.initials_ptr` |
| TITLE-WORDS | src/base/cobol_src/BANKDATA.cbl:175 | WORKING-STORAGE | 324 | `s.title_words` |
| TITLE-ALPHABET | src/base/cobol_src/BANKDATA.cbl:177 | WORKING-STORAGE | 324 | `s.title_alphabet` |
| TITLE-NUMBER | src/base/cobol_src/BANKDATA.cbl:216 | WORKING-STORAGE | 4 | `s.title_number` |
| HOUSE-NUMBER | src/base/cobol_src/BANKDATA.cbl:218 | WORKING-STORAGE | 2 | `s.house_number` |
| SURNAMES | src/base/cobol_src/BANKDATA.cbl:220 | WORKING-STORAGE | 2000 | `s.surnames` |
| SURNAMES-CNT | src/base/cobol_src/BANKDATA.cbl:224 | WORKING-STORAGE | 4 | `s.surnames_cnt` |
| SURNAMES-PTR | src/base/cobol_src/BANKDATA.cbl:225 | WORKING-STORAGE | 4 | `s.surnames_ptr` |
| RDATE | src/base/cobol_src/BANKDATA.cbl:227 | WORKING-STORAGE | 21 | `s.rdate` |
| RDATE-NUMERIC | src/base/cobol_src/BANKDATA.cbl:230 | WORKING-STORAGE | 16 | `s.rdate_numeric()`, a view of `rdate` |
| RANDOM-SEED | src/base/cobol_src/BANKDATA.cbl:234 | WORKING-STORAGE | 16 | `s.random_seed` |
| RANDOM-SEED-NUMERIC | src/base/cobol_src/BANKDATA.cbl:235 | WORKING-STORAGE | 16 | `s.random_seed_numeric()`, a view of `random_seed` |
| WS-CNT | src/base/cobol_src/BANKDATA.cbl:239 | WORKING-STORAGE | 1 | `s.ws_cnt` |
| SORTCODE | src/base/cobol_copy/SORTCODE.cpy:7 | WORKING-STORAGE | 6 | `s.sortcode` |
| WS-ACCOUNT-NUMBER | src/base/cobol_src/BANKDATA.cbl:242 | WORKING-STORAGE | 8 | `s.ws_account_number` |
| WS-ACCOUNT-TYPES | src/base/cobol_src/BANKDATA.cbl:245 | WORKING-STORAGE | 40 | `s.ws_account_types` |
| ACCOUNT-TYPES-COUNT | src/base/cobol_src/BANKDATA.cbl:250 | WORKING-STORAGE | 4 | `s.account_types_count` |
| ACCOUNT-TYPES-PTR | src/base/cobol_src/BANKDATA.cbl:251 | WORKING-STORAGE | 4 | `s.account_types_ptr` |
| WS-ACCOUNT-INT-RATES | src/base/cobol_src/BANKDATA.cbl:253 | WORKING-STORAGE | 30 | `s.ws_account_int_rates` |
| ACCOUNT-INT-RATES-COUNT | src/base/cobol_src/BANKDATA.cbl:258 | WORKING-STORAGE | 4 | `s.account_int_rates_count` |
| ACCOUNT-INT-RATES-PTR | src/base/cobol_src/BANKDATA.cbl:259 | WORKING-STORAGE | 4 | `s.account_int_rates_ptr` |
| WS-ACCOUNT-OVERDRAFT-LIMS | src/base/cobol_src/BANKDATA.cbl:262 | WORKING-STORAGE | 40 | `s.ws_account_overdraft_lims` |
| ACCOUNT-OVERDRAFT-COUNT | src/base/cobol_src/BANKDATA.cbl:267 | WORKING-STORAGE | 4 | `s.account_overdraft_count` |
| ACCOUNT-OVERDRAFT-PTR | src/base/cobol_src/BANKDATA.cbl:268 | WORKING-STORAGE | 4 | `s.account_overdraft_ptr` |
| NO-OF-ACCOUNTS | src/base/cobol_src/BANKDATA.cbl:270 | WORKING-STORAGE | 4 | `s.no_of_accounts` |
| WS-OVERDRAFT-CONVERSION | src/base/cobol_src/BANKDATA.cbl:272 | WORKING-STORAGE | 4 | `s.ws_overdraft_conversion` |
| WS-PGM-NAME | src/base/cobol_src/BANKDATA.cbl:275 | WORKING-STORAGE | 8 | `s.ws_pgm_name` |
| WS-SQLCODE-DISPLAY | src/base/cobol_src/BANKDATA.cbl:278 | WORKING-STORAGE | 9 | `s.ws_sqlcode_display` |
| OPENED-DATE-ATTEMPTS | src/base/cobol_src/BANKDATA.cbl:281 | WORKING-STORAGE | 9 | `s.opened_date_attempts` |
| OPENED-DATE-VALID | src/base/cobol_src/BANKDATA.cbl:284 | WORKING-STORAGE | 1 | `s.opened_date_valid` |
| COMMIT-COUNT | src/base/cobol_src/BANKDATA.cbl:288 | WORKING-STORAGE | 4 | `s.commit_count` |
| TIME-DATA | src/base/cobol_src/BANKDATA.cbl:290 | WORKING-STORAGE | 180 | `s.time_data` |
| TIMESTAMP-FUNCTION | src/base/cobol_src/BANKDATA.cbl:304 | WORKING-STORAGE | 40 | `s.timestamp_function` |
| WS-CURRENT-DATE-DATA | src/base/cobol_src/BANKDATA.cbl:307 | WORKING-STORAGE | 20 | `s.ws_current_date_data` |
| WS-CURRENT-DATE-9 | src/base/cobol_src/BANKDATA.cbl:319 | WORKING-STORAGE | 8 | `s.ws_current_date_9` |
| WS-TODAY-INT | src/base/cobol_src/BANKDATA.cbl:320 | WORKING-STORAGE | 8 | `s.ws_today_int` |
| WS-REVIEW-DATE-ADD | src/base/cobol_src/BANKDATA.cbl:321 | WORKING-STORAGE | 2 | `s.ws_review_date_add` |
| WS-NEW-REVIEW-DATE-INT | src/base/cobol_src/BANKDATA.cbl:322 | WORKING-STORAGE | 8 | `s.ws_new_review_date_int` |
| WS-NEW-REVIEW-YYYYMMDD | src/base/cobol_src/BANKDATA.cbl:323 | WORKING-STORAGE | 8 | `s.ws_new_review_yyyymmdd` |
| CUSTOMER-CONTROL | src/base/cobol_src/BANKDATA.cbl:325 | WORKING-STORAGE | 259 | `s.customer_control` |
| ACCOUNT-CONTROL | src/base/cobol_src/BANKDATA.cbl:328 | WORKING-STORAGE | 98 | `s.account_control` |
| HOST-CONTROL-ROW | src/base/cobol_src/BANKDATA.cbl:337 | WORKING-STORAGE | 76 | `s.host_control_row` |
| WS-WEEKDAYS | src/base/cobol_src/BANKDATA.cbl:343 | WORKING-STORAGE | 63 | `s.ws_weekdays` |
| WS-WEEKDAY-GROUP | src/base/cobol_src/BANKDATA.cbl:344 | WORKING-STORAGE | 63 | `s.ws_weekday_group()`, a view of `ws_weekdays` |
| WS-DT | src/base/cobol_src/BANKDATA.cbl:347 | WORKING-STORAGE | 8 | `s.ws_dt` |
| WS-DT-REM | src/base/cobol_src/BANKDATA.cbl:348 | WORKING-STORAGE | 4 | `s.ws_dt_rem` |
| WS-DAY-OF-WEEK-VAL | src/base/cobol_src/BANKDATA.cbl:349 | WORKING-STORAGE | 1 | `s.ws_day_of_week_val` |
| WS-DAY-TODAY | src/base/cobol_src/BANKDATA.cbl:350 | WORKING-STORAGE | 9 | `s.ws_day_today` |
| SQLCODE-DISPLAY | src/base/cobol_src/BANKDATA.cbl:352 | WORKING-STORAGE | 9 | `s.sqlcode_display` |
| PARM-BUFFER | src/base/cobol_src/BANKDATA.cbl:360 | LINKAGE | 258 | `s.parm_buffer` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| PREMIERE | src/base/cobol_src/BANKDATA.cbl:369-369 | `premiere` |
| A010 | src/base/cobol_src/BANKDATA.cbl:370-673 | `a010` |
| A999 | src/base/cobol_src/BANKDATA.cbl:675-680 | `a999` |
| PROGRAM-DONE | src/base/cobol_src/BANKDATA.cbl:681-681 | `program_done` |
| PD010 | src/base/cobol_src/BANKDATA.cbl:682-684 | `pd010` |
| PD999 | src/base/cobol_src/BANKDATA.cbl:685-690 | `pd999` |
| DEFINE-ACC | src/base/cobol_src/BANKDATA.cbl:691-691 | `define_acc` |
| DA010 | src/base/cobol_src/BANKDATA.cbl:692-708 | `da010` |
| DA999 | src/base/cobol_src/BANKDATA.cbl:710-715 | `da999` |
| POPULATE-ACC | src/base/cobol_src/BANKDATA.cbl:716-716 | `populate_acc` |
| PA010 | src/base/cobol_src/BANKDATA.cbl:717-872 | `pa010` |
| PA999 | src/base/cobol_src/BANKDATA.cbl:874-879 | `pa999` |
| GENERATE-OPENED-DATE | src/base/cobol_src/BANKDATA.cbl:880-880 | `generate_opened_date` |
| GOD010 | src/base/cobol_src/BANKDATA.cbl:881-922 | `god010` |
| GOD999 | src/base/cobol_src/BANKDATA.cbl:923-929 | `god999` |
| INITIALISE-ARRAYS | src/base/cobol_src/BANKDATA.cbl:930-930 | `initialise_arrays` |
| IA010 | src/base/cobol_src/BANKDATA.cbl:931-1174 | `ia010` |
| IA999 | src/base/cobol_src/BANKDATA.cbl:1177-1182 | `ia999` |
| DELETE-DB2-ROWS | src/base/cobol_src/BANKDATA.cbl:1183-1183 | `delete_db2_rows` |
| DBR010 | src/base/cobol_src/BANKDATA.cbl:1184-1377 | `dbr010` |
| DBR999 | src/base/cobol_src/BANKDATA.cbl:1380-1391 | `dbr999` |
| GET-TODAYS-DATE | src/base/cobol_src/BANKDATA.cbl:1392-1392 | `get_todays_date` |
| GTD010 | src/base/cobol_src/BANKDATA.cbl:1393-1401 | `gtd010` |
| GTD999 | src/base/cobol_src/BANKDATA.cbl:1403-1404 | `gtd999` |
| CALC-DAY-OF-WEEK | src/base/cobol_src/BANKDATA.cbl:1406-1406 | `calc_day_of_week` |
| CDW010 | src/base/cobol_src/BANKDATA.cbl:1407-1436 | `cdw010` |
| CDW999 | src/base/cobol_src/BANKDATA.cbl:1438-1439 | `cdw999` |
| TIMESTAMP | src/base/cobol_src/BANKDATA.cbl:1441-1463 | `timestamp` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## EXEC SQL

The original's EXEC SQL runs on `cobol-sql`, a model of Db2 for z/OS that
says what of it is there; the port runs on the same one. `self.db.sql(text,
hosts, into)` runs a statement: `text` as below, a `?` for each host
variable, with those it reads in `hosts` and those it sets in `into`, in
order, each its item's bytes as the type below (`Host::char(bytes)`,
`Into::char(bytes)`, `varchar`, `smallint`, `integer`,
`decimal(bytes, digits, scale)`; a VARCHAR's bytes are its group's, the
halfword length first). It returns SQLCODE. A host variable keeps what it
had when the row is not there, or the statement fails.

- The SQLCA is `self.db.db.sqlca`: `code()`, `errm()` (the 72 bytes of
  SQLERRM), `errd(n)`, `state()`.
- The database commits and writes its tables when `Program` is dropped.
- After a statement RETURN-CODE is 0, whatever it was before.

| At | Statement | Reads | Sets |
| --- | --- | --- | --- |
| src/base/cobol_src/BANKDATA.cbl:581 | `COMMIT` |  |  |
| src/base/cobol_src/BANKDATA.cbl:613 | `INSERT INTO CONTROL (CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR ) VALUES (?, ?, ? )` | HV-CONTROL-NAME CHAR 32, HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-VALUE-STR CHAR 40 |  |
| src/base/cobol_src/BANKDATA.cbl:642 | `INSERT INTO CONTROL (CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR ) VALUES (?, ?, ? )` | HV-CONTROL-NAME CHAR 32, HV-CONTROL-VALUE-NUM INTEGER, HV-CONTROL-VALUE-STR CHAR 40 |  |
| src/base/cobol_src/BANKDATA.cbl:706 | `COMMIT` |  |  |
| src/base/cobol_src/BANKDATA.cbl:808 | `INSERT INTO ACCOUNT (ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? )` | HV-ACCOUNT-EYECATCHER CHAR 4, HV-ACCOUNT-CUST-NO CHAR 10, HV-ACCOUNT-SORT-CODE CHAR 6, HV-ACCOUNT-NUMBER CHAR 8, HV-ACCOUNT-TYPE CHAR 8, HV-ACCOUNT-INTEREST-RATE DECIMAL 6 2, HV-ACCOUNT-OPENED CHAR 10, HV-ACCOUNT-OVERDRAFT-LIMIT INTEGER, HV-ACCOUNT-LAST-STMT-DATE CHAR 10, HV-ACCOUNT-NEXT-STMT-DATE CHAR 10, HV-ACCOUNT-AVAILABLE-BALANCE DECIMAL 12 2, HV-ACCOUNT-ACTUAL-BALANCE DECIMAL 12 2 |  |
| src/base/cobol_src/BANKDATA.cbl:1192 | `DELETE FROM ACCOUNT WHERE ACCOUNT_SORTCODE = ?` | HV-ACCOUNT-SORT-CODE CHAR 6 |  |
| src/base/cobol_src/BANKDATA.cbl:1256 | `DELETE FROM CONTROL WHERE CONTROL_NAME = ?` | HV-CONTROL-NAME CHAR 32 |  |
| src/base/cobol_src/BANKDATA.cbl:1322 | `DELETE FROM CONTROL WHERE CONTROL_NAME = ?` | HV-CONTROL-NAME CHAR 32 |  |
| src/base/cobol_src/BANKDATA.cbl:1375 | `COMMIT` |  |  |
