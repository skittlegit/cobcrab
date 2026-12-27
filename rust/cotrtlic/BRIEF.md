# COTRTLIC: translation brief

Port `app-transaction-type-db2/cbl/COTRTLIC.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> COTRTLIC --out <here>`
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

- edited pictures at app-transaction-type-db2/cpy/CSDB2RWY.cpy:22: a MOVE of a number into it edits: `move_x` from a DISPLAY item, `edit_x` from any; `set_x` is an alphanumeric MOVE

## Interface

No PARM and no USING.

CALLs: DSNTIAC.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| WS-CONSTANTS | app-transaction-type-db2/cbl/COTRTLIC.cbl:42 | WORKING-STORAGE | 181 | `s.ws_constants` |
| LIT-ALL-ALPHA-FROM | app-transaction-type-db2/cbl/COTRTLIC.cbl:77 | WORKING-STORAGE | 52 | `s.lit_all_alpha_from` |
| LIT-ALL-ALPHANUM-FROM | app-transaction-type-db2/cbl/COTRTLIC.cbl:78 | WORKING-STORAGE | 62 | `s.lit_all_alphanum_from` |
| LIT-ALL-NUM-FROM | app-transaction-type-db2/cbl/COTRTLIC.cbl:79 | WORKING-STORAGE | 10 | `s.lit_all_num_from` |
| LIT-ALPHA-SPACES-TO | app-transaction-type-db2/cbl/COTRTLIC.cbl:80 | WORKING-STORAGE | 52 | `s.lit_alpha_spaces_to` |
| LIT-ALPHANUM-SPACES-TO | app-transaction-type-db2/cbl/COTRTLIC.cbl:81 | WORKING-STORAGE | 62 | `s.lit_alphanum_spaces_to` |
| LIT-NUM-SPACES-TO | app-transaction-type-db2/cbl/COTRTLIC.cbl:82 | WORKING-STORAGE | 10 | `s.lit_num_spaces_to` |
| WS-MISC-STORAGE | app-transaction-type-db2/cbl/COTRTLIC.cbl:84 | WORKING-STORAGE | 2661 | `s.ws_misc_storage` |
| CC-WORK-AREAS | cpy/CVCRD01Y.cpy:1 | WORKING-STORAGE | 213 | `s.cc_work_areas` |
| DCLTRANSACTION-TYPE | app-transaction-type-db2/dcl/DCLTRTYP.dcl:35 | WORKING-STORAGE | 54 | `s.dcltransaction_type` |
| CARDDEMO-COMMAREA | cpy/COCOM01Y.cpy:19 | WORKING-STORAGE | 160 | `s.carddemo_commarea` |
| WS-THIS-PROGCOMMAREA | app-transaction-type-db2/cbl/COTRTLIC.cbl:377 | WORKING-STORAGE | 427 | `s.ws_this_progcommarea` |
| WS-COMMAREA | app-transaction-type-db2/cbl/COTRTLIC.cbl:420 | WORKING-STORAGE | 2000 | `s.ws_commarea` |
| CCDA-SCREEN-TITLE | cpy/COTTL01Y.cpy:17 | WORKING-STORAGE | 120 | `s.ccda_screen_title` |
| CTRTLIAI | app-transaction-type-db2/cpy-bms/COTRTLI.cpy:17 | WORKING-STORAGE | 1044 | `s.ctrtliai` |
| CTRTLIAO | app-transaction-type-db2/cpy-bms/COTRTLI.cpy:259 | WORKING-STORAGE | 1044 | `s.ctrtliao()`, a view of `ctrtliai` |
| FILLER | app-transaction-type-db2/cbl/COTRTLIC.cbl:434 | WORKING-STORAGE | 893 | `s.filler_434()`, a view of `ctrtliai` |
| FILLER | app-transaction-type-db2/cbl/COTRTLIC.cbl:457 | WORKING-STORAGE | 893 | `s.filler_457()`, a view of `ctrtliai` |
| WS-DATE-TIME | cpy/CSDAT01Y.cpy:17 | WORKING-STORAGE | 58 | `s.ws_date_time` |
| CCDA-COMMON-MESSAGES | cpy/CSMSG01Y.cpy:17 | WORKING-STORAGE | 100 | `s.ccda_common_messages` |
| SEC-USER-DATA | cpy/CSUSR01Y.cpy:17 | WORKING-STORAGE | 80 | `s.sec_user_data` |
| CARD-RECORD | cpy/CVACT02Y.cpy:4 | WORKING-STORAGE | 150 | `s.card_record` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| 0000-MAIN | app-transaction-type-db2/cbl/COTRTLIC.cbl:498-897 | `p0000_main` |
| COMMON-RETURN | app-transaction-type-db2/cbl/COTRTLIC.cbl:899-915 | `common_return` |
| 0000-MAIN-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:916-918 | `p0000_main_exit` |
| 1000-RECEIVE-MAP | app-transaction-type-db2/cbl/COTRTLIC.cbl:919-925 | `p1000_receive_map` |
| 1000-RECEIVE-MAP-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:926-928 | `p1000_receive_map_exit` |
| 1100-RECEIVE-SCREEN | app-transaction-type-db2/cbl/COTRTLIC.cbl:930-954 | `p1100_receive_screen` |
| 1100-RECEIVE-SCREEN-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:956-958 | `p1100_receive_screen_exit` |
| 1200-EDIT-INPUTS | app-transaction-type-db2/cbl/COTRTLIC.cbl:960-976 | `p1200_edit_inputs` |
| 1200-EDIT-INPUTS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:978-980 | `p1200_edit_inputs_exit` |
| 1210-EDIT-ARRAY | app-transaction-type-db2/cbl/COTRTLIC.cbl:982-1053 | `p1210_edit_array` |
| 1210-EDIT-ARRAY-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1055-1057 | `p1210_edit_array_exit` |
| 1211-EDIT-ARRAY-DESC | app-transaction-type-db2/cbl/COTRTLIC.cbl:1060-1090 | `p1211_edit_array_desc` |
| 1211-EDIT-ARRAY-DESC-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1092-1094 | `p1211_edit_array_desc_exit` |
| 1220-EDIT-TYPECD | app-transaction-type-db2/cbl/COTRTLIC.cbl:1096-1123 | `p1220_edit_typecd` |
| 1220-EDIT-TYPECD-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1125-1140 | `p1220_edit_typecd_exit` |
| 1230-EDIT-DESC | app-transaction-type-db2/cbl/COTRTLIC.cbl:1142-1164 | `p1230_edit_desc` |
| 1230-EDIT-DESC-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1165-1178 | `p1230_edit_desc_exit` |
| 1240-EDIT-ALPHANUM-REQD | app-transaction-type-db2/cbl/COTRTLIC.cbl:1181-1234 | `p1240_edit_alphanum_reqd` |
| 1240-EDIT-ALPHANUM-REQD-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1235-1237 | `p1240_edit_alphanum_reqd_exit` |
| 1290-CROSS-EDITS | app-transaction-type-db2/cbl/COTRTLIC.cbl:1239-1268 | `p1290_cross_edits` |
| 1290-CROSS-EDITS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1269-1271 | `p1290_cross_edits_exit` |
| 2000-SEND-MAP | app-transaction-type-db2/cbl/COTRTLIC.cbl:1274-1288 | `p2000_send_map` |
| 2000-SEND-MAP-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1290-1292 | `p2000_send_map_exit` |
| 2100-SCREEN-INIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1293-1323 | `p2100_screen_init` |
| 2100-SCREEN-INIT-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1325-1327 | `p2100_screen_init_exit` |
| 2200-SETUP-ARRAY-ATTRIBS | app-transaction-type-db2/cbl/COTRTLIC.cbl:1329-1374 | `p2200_setup_array_attribs` |
| 2200-SETUP-ARRAY-ATTRIBS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1377-1379 | `p2200_setup_array_attribs_exit` |
| 2300-SCREEN-ARRAY-INIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1383-1431 | `p2300_screen_array_init` |
| 2300-SCREEN-ARRAY-INIT-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1433-1435 | `p2300_screen_array_init_exit` |
| 2400-SETUP-SCREEN-ATTRS | app-transaction-type-db2/cbl/COTRTLIC.cbl:1438-1498 | `p2400_setup_screen_attrs` |
| 2400-SETUP-SCREEN-ATTRS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1499-1501 | `p2400_setup_screen_attrs_exit` |
| 2500-SETUP-MESSAGE | app-transaction-type-db2/cbl/COTRTLIC.cbl:1504-1581 | `p2500_setup_message` |
| 2500-SETUP-MESSAGE-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1582-1584 | `p2500_setup_message_exit` |
| 2600-SEND-SCREEN | app-transaction-type-db2/cbl/COTRTLIC.cbl:1587-1596 | `p2600_send_screen` |
| 2600-SEND-SCREEN-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1597-1599 | `p2600_send_screen_exit` |
| 8000-READ-FORWARD | app-transaction-type-db2/cbl/COTRTLIC.cbl:1603-1723 | `p8000_read_forward` |
| 8000-READ-FORWARD-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1724-1726 | `p8000_read_forward_exit` |
| 8100-READ-BACKWARDS | app-transaction-type-db2/cbl/COTRTLIC.cbl:1727-1792 | `p8100_read_backwards` |
| 8100-READ-BACKWARDS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1794-1799 | `p8100_read_backwards_exit` |
| 9100-CHECK-FILTERS | app-transaction-type-db2/cbl/COTRTLIC.cbl:1801-1833 | `p9100_check_filters` |
| 9100-CHECK-FILTERS-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1834-1836 | `p9100_check_filters_exit` |
| 9200-UPDATE-RECORD | app-transaction-type-db2/cbl/COTRTLIC.cbl:1837-1890 | `p9200_update_record` |
| 9200-UPDATE-RECORD-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1892-1894 | `p9200_update_record_exit` |
| 9300-DELETE-RECORD | app-transaction-type-db2/cbl/COTRTLIC.cbl:1896-1936 | `p9300_delete_record` |
| 9300-DELETE-RECORD-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1938-1940 | `p9300_delete_record_exit` |
| 9400-OPEN-FORWARD-CURSOR | app-transaction-type-db2/cbl/COTRTLIC.cbl:1942-1964 | `p9400_open_forward_cursor` |
| 9400-OPEN-FORWARD-CURSOR-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1965-1967 | `p9400_open_forward_cursor_exit` |
| 9450-CLOSE-FORWARD-CURSOR | app-transaction-type-db2/cbl/COTRTLIC.cbl:1970-1992 | `p9450_close_forward_cursor` |
| 9450-CLOSE-FORWARD-CURSOR-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:1993-1995 | `p9450_close_forward_cursor_exit` |
| 9500-OPEN-BACKWARD-CURSOR | app-transaction-type-db2/cbl/COTRTLIC.cbl:1997-2020 | `p9500_open_backward_cursor` |
| 9500-OPEN-BACKWARD-CURSOR-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2021-2023 | `p9500_open_backward_cursor_exit` |
| 9550-CLOSE-BACK-CURSOR | app-transaction-type-db2/cbl/COTRTLIC.cbl:2026-2048 | `p9550_close_back_cursor` |
| 9550-CLOSE-BACK-CURSOR-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2049-2065 | `p9550_close_back_cursor_exit` |
| 9998-PRIMING-QUERY | app-transaction-type-db2/cpy/CSDB2RPY.cpy:21-45 | `p9998_priming_query` |
| 9998-PRIMING-QUERY-EXIT | app-transaction-type-db2/cpy/CSDB2RPY.cpy:46-52 | `p9998_priming_query_exit` |
| 9999-FORMAT-DB2-MESSAGE | app-transaction-type-db2/cpy/CSDB2RPY.cpy:53-85 | `p9999_format_db2_message` |
| 9999-FORMAT-DB2-MESSAGE-EXIT | app-transaction-type-db2/cpy/CSDB2RPY.cpy:87-89 | `p9999_format_db2_message_exit` |
| YYYY-STORE-PFKEY | cpy/CSSTRPFY.cpy:17-79 | `yyyy_store_pfkey` |
| YYYY-STORE-PFKEY-EXIT | cpy/CSSTRPFY.cpy:80-85 | `yyyy_store_pfkey_exit` |
| SEND-PLAIN-TEXT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2066-2076 | `send_plain_text` |
| SEND-PLAIN-TEXT-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2077-2084 | `send_plain_text_exit` |
| SEND-LONG-TEXT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2085-2095 | `send_long_text` |
| SEND-LONG-TEXT-EXIT | app-transaction-type-db2/cbl/COTRTLIC.cbl:2096-2098 | `send_long_text_exit` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Online: COTRTLIC runs on the CICS model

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

## EXEC SQL

The original's EXEC SQL runs on `cobol-sql`, a model of Db2 for z/OS that
says what of it is there; the port runs on the same one. `self.cics.sql(text,
hosts, into)` runs a statement: `text` as below, a `?` for each host
variable, with those it reads in `hosts` and those it sets in `into`, in
order, each its item's bytes as the type below (`Host::char(bytes)`,
`Into::char(bytes)`, `varchar`, `smallint`, `integer`,
`decimal(bytes, digits, scale)`; a VARCHAR's bytes are its group's, the
halfword length first). It returns SQLCODE. A host variable keeps what it
had when the row is not there, or the statement fails.

- The SQLCA is `self.cics.sqlca()`: `code()`, `errm()` (the 72 bytes
  of SQLERRM), `errd(n)`, `state()`; the program's INITIALIZE of it is not
  modelled, and none is needed: every statement sets it.
- A program that ends its task commits, one that abends rolls back, and
  SYNCPOINT does as it says; `self.cics` does all three.
- `CALL 'DSNTIAC'` is `self.cics.dsntiac(length)`: the four bytes from the
  item the original passes as the length on, whatever the item's own size.
- After a statement RETURN-CODE is 0, whatever it was before.

| At | Statement | Reads | Sets |
| --- | --- | --- | --- |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1626 | `FETCH C-TR-TYPE-FORWARD` |  | DCL-TR-TYPE CHAR 2, DCL-TR-DESCRIPTION VARCHAR 50 |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1661 | `FETCH C-TR-TYPE-FORWARD` |  | DCL-TR-TYPE CHAR 2, DCL-TR-DESCRIPTION VARCHAR 50 |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1753 | `FETCH C-TR-TYPE-BACKWARD` |  | DCL-TR-TYPE CHAR 2, DCL-TR-DESCRIPTION VARCHAR 50 |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1803 | `SELECT COUNT(1) FROM CARDDEMO.TRANSACTION_TYPE WHERE ((? = '1' AND TR_TYPE = ?) OR ? <> '1') AND ((? = '1' AND TR_DESCRIPTION LIKE TRIM(?)) OR ? <> '1')` | WS-EDIT-TYPE-FLAG CHAR 1, WS-TYPE-CD-FILTER CHAR 2, WS-EDIT-TYPE-FLAG CHAR 1, WS-EDIT-DESC-FLAG CHAR 1, WS-TYPE-DESC-FILTER CHAR 52, WS-EDIT-DESC-FLAG CHAR 1 | WS-RECORDS-COUNT DECIMAL 4 0 |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1846 | `UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?` | DCL-TR-DESCRIPTION VARCHAR 50, DCL-TR-TYPE CHAR 2 |  |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1900 | `DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?` | DCL-TR-TYPE CHAR 2 |  |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1943 | `OPEN C-TR-TYPE-FORWARD FOR SELECT TR_TYPE ,TR_DESCRIPTION FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE >= ? AND ((? = '1' AND TR_TYPE = ?) OR (? <> '1')) AND ((? = '1' AND TR_DESCRIPTION LIKE TRIM(?)) OR (? <> '1')) ORDER BY TR_TYPE` | WS-START-KEY CHAR 2, WS-EDIT-TYPE-FLAG CHAR 1, WS-TYPE-CD-FILTER CHAR 2, WS-EDIT-TYPE-FLAG CHAR 1, WS-EDIT-DESC-FLAG CHAR 1, WS-TYPE-DESC-FILTER CHAR 52, WS-EDIT-DESC-FLAG CHAR 1 |  |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1971 | `CLOSE C-TR-TYPE-FORWARD` |  |  |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:1998 | `OPEN C-TR-TYPE-BACKWARD FOR SELECT TR_TYPE ,TR_DESCRIPTION FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE < ? AND ((? = '1' AND TR_TYPE = ?) OR (? <> '1')) AND ((? = '1' AND TR_DESCRIPTION LIKE TRIM(?)) OR (? <> '1')) ORDER BY TR_TYPE DESC` | WS-START-KEY CHAR 2, WS-EDIT-TYPE-FLAG CHAR 1, WS-TYPE-CD-FILTER CHAR 2, WS-EDIT-TYPE-FLAG CHAR 1, WS-EDIT-DESC-FLAG CHAR 1, WS-TYPE-DESC-FILTER CHAR 52, WS-EDIT-DESC-FLAG CHAR 1 |  |
| app-transaction-type-db2/cbl/COTRTLIC.cbl:2027 | `CLOSE C-TR-TYPE-BACKWARD` |  |  |
| app-transaction-type-db2/cpy/CSDB2RPY.cpy:23 | `SELECT 1 FROM SYSIBM.SYSDUMMY1 FETCH FIRST 1 ROW ONLY` |  | WS-DUMMY-DB2-INT DECIMAL 4 0 |
