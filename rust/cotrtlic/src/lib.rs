//! COTRTLIC, an online (CICS) program, ported to Rust from
//! `app-transaction-type-db2/cbl/COTRTLIC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS and
//! EXEC SQL is a call on `self.cics`; a command that ends the task (RETURN,
//! an XCTL that works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method (GO TO one is `return Ok(())`) but for
//! the three that do something; nor has SEND-PLAIN-TEXT, which nothing
//! performs.

pub mod generated;

pub use cobol_cics::{Abend, Cics, Leave};
use cobol_cics::{Host, Into};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{literal, string_into};
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ctrtliao::Ctrtliao;
use generated::records::filler_434::Filler as RowsIn;
use generated::records::filler_457::Filler as RowsOut;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;
use generated::storage::Storage;

// DFHBMSCA's attributes and colours.
const DFHBMFSE: &[u8] = b"A";
const DFHBMPRO: &[u8] = b"-";
const DFHBMPRF: &[u8] = b"/";
const DFHBMASF: &[u8] = b"1";
const DFHBMDAR: &[u8] = b"<";
const DFHBLUE: &[u8] = b"1";
const DFHRED: &[u8] = b"2";
const DFHNEUTR: &[u8] = b"7";

// The condition names of WS-INFO-MSG.
const REC_ACTIONS: &[u8] = b"Type U to update, D to delete any record";
const CONFIRM_DELETE: &[u8] = b"Delete HIGHLIGHTED row ? Press F10 to confirm";
const CONFIRM_UPDATE: &[u8] = b"Update HIGHLIGHTED row. Press F10 to save";
const DELETED: &[u8] = b"HIGHLIGHTED row deleted.Hit Enter to continue";
const UPDATED: &[u8] = b"HIGHLIGHTED row was updated";

// The condition names of WS-RETURN-MSG.
const EXITING: &[u8] = b"PF03 pressed. Exiting";
const NO_RECORDS_FOUND: &[u8] = b"No records found for this search condition.";
const NO_MORE_RECORDS: &[u8] = b"No more pages for these search conditions";
const MORE_THAN_1_ACTION: &[u8] = b"Please select only 1 action";
const INVALID_ACTION: &[u8] = b"Action code selected is invalid";
const NO_CHANGES: &[u8] = b"No change detected with respect to database values.";

/// WS-MAX-SCREEN-LINES.
const LINES: usize = 7;

/// OPEN C-TR-TYPE-FORWARD, with its DECLARE CURSOR.
const OPEN_FORWARD: &str = "OPEN C-TR-TYPE-FORWARD FOR SELECT TR_TYPE ,TR_DESCRIPTION FROM \
    CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE >= ? AND ((? = '1' AND TR_TYPE \
    = ?) OR (? <> '1')) AND ((? = '1' AND TR_DESCRIPTION LIKE TRIM(?)) OR \
    (? <> '1')) ORDER BY TR_TYPE";
/// OPEN C-TR-TYPE-BACKWARD, with its DECLARE CURSOR.
const OPEN_BACKWARD: &str = "OPEN C-TR-TYPE-BACKWARD FOR SELECT TR_TYPE ,TR_DESCRIPTION FROM \
    CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE < ? AND ((? = '1' AND TR_TYPE \
    = ?) OR (? <> '1')) AND ((? = '1' AND TR_DESCRIPTION LIKE TRIM(?)) OR \
    (? <> '1')) ORDER BY TR_TYPE DESC";
/// How many rows the filters leave.
const COUNT: &str = "SELECT COUNT(1) FROM CARDDEMO.TRANSACTION_TYPE WHERE ((? = '1' AND \
    TR_TYPE = ?) OR ? <> '1') AND ((? = '1' AND TR_DESCRIPTION LIKE \
    TRIM(?)) OR ? <> '1')";

/// `item = value`, the shorter padded with blanks.
fn is(item: &[u8], value: &[u8]) -> bool {
    let n = item.len().max(value.len());
    let byte = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(b' ');
    (0..n).all(|i| byte(item, i) == byte(value, i))
}

/// FUNCTION TRIM; nothing of an item of blanks.
fn trim(item: &[u8]) -> &[u8] {
    let Some(first) = item.iter().position(|&b| b != b' ') else {
        return b"";
    };
    let last = item.iter().rposition(|&b| b != b' ').expect("a byte");
    &item[first..=last]
}

fn low_values(item: &[u8]) -> bool {
    item.iter().all(|&b| b == 0)
}

/// LOW-VALUES or SPACES, not a mix of them.
fn unset(item: &[u8]) -> bool {
    low_values(item) || is(item, b"")
}

/// The value of a COMP or COMP-3 item only this program sets.
fn number(item: Result<Field, cobol_record::RecordError>) -> i64 {
    let item = item.expect("a number").to_string();
    item.parse().expect("an integer")
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COTRTLIC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-transaction-type-db2/cbl/COTRTLIC.cbl:497`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.p0000_main()
    }

    /// Change CTRTLIAO, a view of CTRTLIAI's bytes.
    fn out(&mut self, change: impl FnOnce(&mut Ctrtliao)) {
        let mut view = self.s.ctrtliao();
        change(&mut view);
        self.s.set_ctrtliao(&view);
    }

    /// Change EACH-ROWI, the rows of CTRTLIAI.
    fn rows_in(&mut self, change: impl FnOnce(&mut RowsIn)) {
        let mut view = self.s.filler_434();
        change(&mut view);
        self.s.set_filler_434(&view);
    }

    /// Change EACH-ROWO, the rows of CTRTLIAO.
    fn rows_out(&mut self, change: impl FnOnce(&mut RowsOut)) {
        let mut view = self.s.filler_457();
        change(&mut view);
        self.s.set_filler_457(&view);
    }

    fn context(&self) -> i64 {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole()
    }

    fn set_context(&mut self, value: i32) {
        self.s
            .carddemo_commarea
            .set_cdemo_pgm_context(&literal(value));
    }

    /// `DFHCOMMAREA(from + 1:len)`; past EIBCALEN it is low-values.
    fn passed(&self, from: usize, len: usize) -> Vec<u8> {
        let given = self.commarea.iter().skip(from).copied();
        given.chain(std::iter::repeat(0)).take(len).collect()
    }

    fn key(&self, aid: &[u8]) -> bool {
        self.s.cc_work_areas.ccard_aid() == aid
    }

    /// `CDEMO-FROM-PROGRAM = LIT-THISPGM`.
    fn sent_by_this(&self) -> bool {
        self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_constants.lit_thispgm()
    }

    /// The commarea says this program, its transaction and its map.
    fn set_from_here(&mut self) {
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(lit.lit_thistranid());
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        c.set_cdemo_last_map(lit.lit_thismap());
    }

    fn page(&self) -> i64 {
        self.s
            .ws_this_progcommarea
            .ws_ca_screen_num_stored()
            .whole()
    }

    /// `ADD` or `SUBTRACT` so many pages, one digit kept.
    fn turn(&mut self, pages: i64) {
        let p = &mut self.s.ws_this_progcommarea;
        let page = p.ws_ca_screen_num_stored().operand() + pages;
        p.set_ws_ca_screen_num(&literal(page));
    }

    fn last_page_displayed(&self) -> i64 {
        self.s
            .ws_this_progcommarea
            .ws_ca_last_page_displayed_stored()
            .whole()
    }

    /// CA-LAST-PAGE-SHOWN, or CA-LAST-PAGE-NOT-SHOWN.
    fn set_last_page_shown(&mut self, shown: bool) {
        self.s
            .ws_this_progcommarea
            .set_ws_ca_last_page_displayed(&literal(if shown { 0 } else { 9 }));
    }

    fn first_page(&mut self) {
        self.s
            .ws_this_progcommarea
            .set_ws_ca_screen_num(&literal(1));
        self.set_last_page_shown(false);
    }

    /// `Y`, or low-values when there is none (or a blank after INITIALIZE).
    fn next_page(&self) -> &[u8] {
        self.s.ws_this_progcommarea.ws_ca_next_page_ind()
    }

    /// INITIALIZE WS-CA-PAGING-VARIABLES.
    fn initialize_paging(&mut self) {
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ws_ca_last_tr_code(b" ");
        p.set_ws_ca_first_tr_code(b" ");
        p.set_ws_ca_screen_num(&literal(0));
        p.set_ws_ca_last_page_displayed(&literal(0));
        p.set_ws_ca_next_page_ind(b" ");
    }

    fn input_error(&self) -> bool {
        self.s.ws_misc_storage.ws_input_flag() == b"1"
    }

    fn db2_error(&self) -> bool {
        self.s.ws_misc_storage.ws_db2_processing_flag() == b"1"
    }

    /// WS-RETURN-MSG is `message`; nothing is WS-RETURN-MSG-OFF.
    fn says(&self, message: &[u8]) -> bool {
        is(self.s.ws_misc_storage.ws_return_msg(), message)
    }

    fn say(&mut self, message: &[u8]) {
        self.s.ws_misc_storage.set_ws_return_msg(message);
    }

    fn inform(&mut self, message: &[u8]) {
        self.s.ws_misc_storage.set_ws_info_msg(message);
    }

    /// Row `i` on the screen is empty.
    fn no_row(&self, i: usize) -> bool {
        low_values(self.s.ws_this_progcommarea.ws_ca_each_row_out(i))
    }

    /// Row `i` asks for `action`, the only one asked for.
    fn the_action(&self, i: usize, action: &[u8]) -> bool {
        let m = &self.s.ws_misc_storage;
        m.ws_edit_select(i) == action
            && number(m.ws_valid_actions_selected()) == 1
            && low_values(m.ws_bad_selection_action())
    }

    fn bad_selection(&mut self, i: usize) {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_row_trtselect_error(i, b"1");
        m.set_ws_bad_selection_action(b"Y");
    }

    /// WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH).
    fn edited(&self) -> Vec<u8> {
        let m = &self.s.ws_misc_storage;
        let length = number(m.ws_edit_alphanum_length()) as usize;
        m.ws_edit_alphanum_only()[..length].to_vec()
    }

    /// The edited field is wrong: how, and what the message says of it.
    fn wrong(&mut self, flag: &[u8], why: &[u8]) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_input_flag(b"1");
        m.set_ws_edit_alphanum_only_flags(flag);
        let message = [trim(m.ws_edit_variable_name()), why].concat();
        if self.says(b"") {
            self.say(&message);
        }
        Ok(())
    }

    /// `MOVE SQLCODE TO WS-DISP-SQLCODE`.
    fn show_code(&mut self, code: i32) {
        self.s.ws_misc_storage.edit_ws_disp_sqlcode(&literal(code));
    }

    /// A statement failed doing `action`: the message, if there is none yet.
    fn failed(&mut self, action: &[u8]) {
        if self.says(b"") {
            self.s.ws_misc_storage.set_ws_db2_current_action(action);
            self.p9999_format_db2_message();
        }
    }

    fn db2_failed(&mut self, action: &[u8]) {
        self.s.ws_misc_storage.set_ws_db2_processing_flag(b"1");
        self.failed(action);
    }

    /// OPEN one of the cursors, which take the same host variables.
    fn open(&mut self, cursor: &str) -> i32 {
        let m = &self.s.ws_misc_storage;
        let (by_type, by_desc) = (m.ws_edit_type_flag(), m.ws_edit_desc_flag());
        let hosts = [
            Host::char(m.ws_start_key()),
            Host::char(by_type),
            Host::char(m.ws_type_cd_filter()),
            Host::char(by_type),
            Host::char(by_desc),
            Host::char(m.ws_type_desc_filter()),
            Host::char(by_desc),
        ];
        let code = self.cics.sql(cursor, &hosts, &mut []);
        self.show_code(code);
        code
    }

    /// FETCH a row INTO DCL-TR-TYPE and DCL-TR-DESCRIPTION.
    fn fetch(&mut self, statement: &str) -> i32 {
        let d = &mut self.s.dcltransaction_type;
        let mut kind = d.dcl_tr_type().to_vec();
        let mut description = d.dcl_tr_description().to_vec();
        let mut into = [Into::char(&mut kind), Into::varchar(&mut description)];
        let code = self.cics.sql(statement, &[], &mut into);
        d.set_dcl_tr_type(&kind);
        d.set_dcl_tr_description(&description);
        self.show_code(code);
        code
    }

    /// The row fetched is row `i` of the screen.
    fn show_row(&mut self, i: usize) {
        let d = &self.s.dcltransaction_type;
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ws_ca_row_tr_code_out(i, d.dcl_tr_type());
        p.set_ws_ca_row_tr_desc_out(i, d.dcl_tr_description_text());
    }

    /// The screen is full: is there a row after it?
    fn look_ahead(&mut self) {
        let last = self.s.dcltransaction_type.dcl_tr_type();
        self.s.ws_this_progcommarea.set_ws_ca_last_tr_code(last);
        match self.fetch("FETCH C-TR-TYPE-FORWARD") {
            0 => {
                let next = self.s.dcltransaction_type.dcl_tr_type();
                let p = &mut self.s.ws_this_progcommarea;
                p.set_ws_ca_next_page_ind(b"Y");
                p.set_ws_ca_last_tr_code(next);
            }
            100 => self.no_next_page(),
            _ => self.failed(b"C-TR-TYPE-FORWARD fetch"),
        }
    }

    fn no_next_page(&mut self) {
        self.s.ws_this_progcommarea.set_ws_ca_next_page_ind(b"\0");
        if self.says(b"") && self.key(b"PFK08") {
            self.say(NO_MORE_RECORDS);
        }
    }

    fn start_at_first(&mut self) {
        let first = self.s.ws_this_progcommarea.ws_ca_first_tr_code();
        self.s.ws_misc_storage.set_ws_start_key(first);
    }

    /// The rows of this page again.
    fn read_from_first(&mut self) -> Result<(), Leave> {
        self.start_at_first();
        self.p8000_read_forward()
    }

    /// The same, unless a filter is wrong.
    fn read_from_first_if_filtered(&mut self) -> Result<(), Leave> {
        self.start_at_first();
        let m = &self.s.ws_misc_storage;
        if m.ws_edit_type_flag() != b"0" && m.ws_edit_desc_flag() != b"0" {
            self.p8000_read_forward()?;
        }
        Ok(())
    }

    /// What the commarea and the work area say after an input error.
    fn input_error_context(&mut self) {
        let error = self.s.ws_misc_storage.ws_return_msg();
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        c.set_cdemo_last_map(lit.lit_thismap());
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_error_msg(error);
        w.set_ccard_next_prog(lit.lit_thispgm());
        w.set_ccard_next_mapset(lit.lit_thismapset());
        w.set_ccard_next_map(lit.lit_thismap());
    }

    /// PF3: to the program that called this one, or the admin menu.
    fn leave(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        let from = c.cdemo_from_tranid();
        let tranid = if unset(from) || from == lit.lit_thistranid() {
            lit.lit_admintranid().to_vec()
        } else {
            from.to_vec()
        };
        c.set_cdemo_to_tranid(&tranid);
        let from = c.cdemo_from_program();
        let program = if unset(from) || from == lit.lit_thispgm() {
            lit.lit_adminpgm().to_vec()
        } else {
            from.to_vec()
        };
        c.set_cdemo_to_program(&program);
        c.set_cdemo_user_type(b"A");
        self.set_from_here();
        self.set_context(0);
        let resp = self.cics.syncpoint(false);
        self.cics.unhandled(resp)?;
        let c = &self.s.carddemo_commarea;
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// PF2: to COTRTUPC, to add a transaction type.
    fn add(&mut self) -> Result<(), Leave> {
        self.set_from_here();
        self.set_context(0);
        self.say(EXITING);
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_user_type(b"U");
        c.set_cdemo_to_program(lit.lit_addtpgm());
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_next_mapset(lit.lit_addtmapset());
        w.set_ccard_next_map(lit.lit_addtmap());
        let resp = self.cics.xctl(lit.lit_addtpgm(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `0000-MAIN` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:498-897`).
    ///
    /// ```text
    /// 049800 0000-MAIN.
    /// 049900
    /// 050000     INITIALIZE CC-WORK-AREA
    /// 050100                WS-MISC-STORAGE
    /// 050200                WS-COMMAREA
    /// 050300
    /// 050400*****************************************************************
    /// 050500* Store our context
    /// 050600*****************************************************************
    /// 050700     MOVE LIT-THISTRANID       TO WS-TRANID
    /// 050800*****************************************************************
    /// 050900* Ensure error message is cleared                               *
    /// 051000*****************************************************************
    /// 051100     SET WS-RETURN-MSG-OFF  TO TRUE
    /// 051200*****************************************************************
    /// 051300* Retrieve passed data if  any. Initialize them if first run.
    /// 051400*****************************************************************
    /// 051500     IF EIBCALEN = 0
    /// 051600        INITIALIZE CARDDEMO-COMMAREA
    /// 051700                   WS-THIS-PROGCOMMAREA
    /// 051800        MOVE LIT-THISTRANID        TO CDEMO-FROM-TRANID
    /// 051900        MOVE LIT-THISPGM           TO CDEMO-FROM-PROGRAM
    /// 052000        SET CDEMO-USRTYP-ADMIN     TO TRUE
    /// 052100        SET CDEMO-PGM-ENTER        TO TRUE
    /// 052200        MOVE LIT-THISMAP           TO CDEMO-LAST-MAP
    /// 052300        MOVE LIT-THISMAPSET        TO CDEMO-LAST-MAPSET
    /// 052400        SET CA-FIRST-PAGE          TO TRUE
    /// 052500        SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    /// 052600     ELSE
    /// 052700        MOVE DFHCOMMAREA (1:LENGTH OF CARDDEMO-COMMAREA) TO
    /// 052800                          CARDDEMO-COMMAREA
    /// 052900        MOVE DFHCOMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    /// 053000                         LENGTH OF WS-THIS-PROGCOMMAREA )TO
    /// 053100                          WS-THIS-PROGCOMMAREA
    /// 053200     END-IF
    /// 053300
    /// 053400******************************************************************
    /// 053500* Remap PFkeys as needed.
    /// 053600* Store the Mapped PF Key
    /// 053700*****************************************************************
    /// 053800     PERFORM YYYY-STORE-PFKEY
    /// 053900        THRU YYYY-STORE-PFKEY-EXIT
    /// 054000
    /// 054100*****************************************************************
    /// 054200* If coming in from menu. Lets forget the past and start afresh *
    /// 054300*****************************************************************
    /// 054400     IF (CDEMO-PGM-ENTER
    /// 054500     AND CDEMO-FROM-PROGRAM NOT EQUAL LIT-THISPGM)
    /// 054600     OR ( CCARD-AID-PFK03
    /// 054700     AND CDEMO-FROM-TRANID  EQUAL LIT-ADDTTRANID)
    /// 054800         INITIALIZE WS-THIS-PROGCOMMAREA
    /// 054900         SET CDEMO-PGM-ENTER      TO TRUE
    /// 055000         SET CCARD-AID-ENTER      TO TRUE
    /// 055100         MOVE LIT-THISMAP         TO CDEMO-LAST-MAP
    /// 055200         SET CA-FIRST-PAGE        TO TRUE
    /// 055300         SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    /// 055400     END-IF
    /// 055500
    /// 055600******************************************************************
    /// 055700* If something is present in commarea
    /// 055800* and the from program is this program itself,
    /// 055900* read and edit the inputs given
    /// 056000*****************************************************************
    /// 056100     IF  EIBCALEN > 0
    /// 056200     AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    /// 056300         PERFORM 1000-RECEIVE-MAP
    /// 056400         THRU    1000-RECEIVE-MAP-EXIT
    /// 056500
    /// 056600     END-IF
    /// 056700*****************************************************************
    /// 056800* Check the mapped key  to see if its valid at this point       *
    /// 056900* F3    - Exit
    /// 057000* Enter - List of cards for current start key
    /// 057100* F8    - Page down
    /// 057200* F7    - Page up
    /// 057300*****************************************************************
    /// 057400     SET PFK-INVALID TO TRUE
    /// 057500     IF CCARD-AID-ENTER OR
    /// 057600        CCARD-AID-PFK02 OR
    /// 057700        CCARD-AID-PFK03 OR
    /// 057800        CCARD-AID-PFK07 OR
    /// 057900        CCARD-AID-PFK08 OR
    /// 058000       (CCARD-AID-PFK10 AND CA-DELETE-REQUESTED) OR
    /// 058100       (CCARD-AID-PFK10 AND CA-UPDATE-REQUESTED)
    /// 058200        SET PFK-VALID TO TRUE
    /// 058300     END-IF
    /// 058400
    /// 058500     IF PFK-INVALID
    /// 058600        SET CCARD-AID-ENTER TO TRUE
    /// 058700     END-IF
    /// 058800*****************************************************************
    /// 058900* If the user pressed PF3 go back to main menu
    /// 059000*****************************************************************
    /// 059100     IF CCARD-AID-PFK03
    /// 059200        IF CDEMO-FROM-TRANID     EQUAL LOW-VALUES
    /// 059300        OR CDEMO-FROM-TRANID     EQUAL SPACES
    /// 059400        OR CDEMO-FROM-TRANID     EQUAL LIT-THISTRANID
    /// 059500           MOVE LIT-ADMINTRANID   TO CDEMO-TO-TRANID
    /// 059600        ELSE
    /// 059700           MOVE CDEMO-FROM-TRANID TO CDEMO-TO-TRANID
    /// 059800        END-IF
    /// 059900
    /// 060000        IF CDEMO-FROM-PROGRAM   EQUAL LOW-VALUES
    /// 060100        OR CDEMO-FROM-PROGRAM   EQUAL SPACES
    /// 060200        OR CDEMO-FROM-PROGRAM   EQUAL LIT-THISPGM
    /// 060300           MOVE LIT-ADMINPGM       TO CDEMO-TO-PROGRAM
    /// 060400        ELSE
    /// 060500           MOVE CDEMO-FROM-PROGRAM TO CDEMO-TO-PROGRAM
    /// 060600        END-IF
    /// 060700
    /// 060800        MOVE LIT-THISTRANID     TO CDEMO-FROM-TRANID
    /// 060900        MOVE LIT-THISPGM        TO CDEMO-FROM-PROGRAM
    /// 061000
    /// 061100        SET  CDEMO-USRTYP-ADMIN TO TRUE
    /// 061200        SET  CDEMO-PGM-ENTER    TO TRUE
    /// 061300        MOVE LIT-THISMAPSET     TO CDEMO-LAST-MAPSET
    /// 061400        MOVE LIT-THISMAP        TO CDEMO-LAST-MAP
    /// 061500
    /// 061600        EXEC CICS
    /// 061700             SYNCPOINT
    /// 061800        END-EXEC
    /// 061900*
    /// 062000        EXEC CICS XCTL
    /// 062100             PROGRAM (CDEMO-TO-PROGRAM)
    /// 062200             COMMAREA(CARDDEMO-COMMAREA)
    /// 062300        END-EXEC
    /// 062400
    /// 062500     END-IF
    /// 062600
    /// 062700*****************************************************************
    /// 062800* If the user pressed PF2 transfer to add screen
    /// 062900*****************************************************************
    /// 063000     IF  (CCARD-AID-PFK02
    /// 063100     AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM)
    /// 063200        MOVE LIT-THISTRANID   TO CDEMO-FROM-TRANID
    /// 063300        MOVE LIT-THISPGM      TO CDEMO-FROM-PROGRAM
    /// 063400        SET  CDEMO-USRTYP-USER TO TRUE
    /// 063500        SET  CDEMO-PGM-ENTER  TO TRUE
    /// 063600        MOVE LIT-THISMAPSET   TO CDEMO-LAST-MAPSET
    /// 063700        MOVE LIT-THISMAP      TO CDEMO-LAST-MAP
    /// 063800        MOVE LIT-ADDTPGM      TO CDEMO-TO-PROGRAM
    /// 063900
    /// 064000        MOVE LIT-ADDTMAPSET   TO CCARD-NEXT-MAPSET
    /// 064100        MOVE LIT-ADDTMAP      TO CCARD-NEXT-MAP
    /// 064200        SET WS-EXIT-MESSAGE            TO TRUE
    /// 064300
    /// 064400*       CALL MENU PROGRAM
    /// 064500*
    /// 064600        SET CDEMO-PGM-ENTER   TO TRUE
    /// 064700*
    /// 064800        EXEC CICS XCTL
    /// 064900                  PROGRAM (LIT-ADDTPGM)
    /// 065000                  COMMAREA(CARDDEMO-COMMAREA)
    /// 065100        END-EXEC
    /// 065200     END-IF
    /// 065300
    /// 065400*****************************************************************
    /// 065500* If the user did not press PF8, lets reset the last page flag
    /// 065600*****************************************************************
    /// 065700     IF CCARD-AID-PFK08
    /// 065800        CONTINUE
    /// 065900     ELSE
    /// 066000        SET CA-LAST-PAGE-NOT-SHOWN   TO TRUE
    /// 066100     END-IF
    /// 066200*****************************************************************
    /// 066300*    If the user pressed F10 to confirm delete
    /// 066400*    But changed some criteria on screen. Treat it as ENTER
    /// 066500*****************************************************************
    /// 066600     IF  CCARD-AID-PFK10
    /// 066700         IF  (CA-DELETE-REQUESTED
    /// 066800         OR   CA-UPDATE-REQUESTED)
    /// 066900         AND FLG-TYPEFILTER-CHANGED-NO
    /// 067000         AND FLG-DESCFILTER-CHANGED-NO
    /// 067100         AND FLG-ROW-SELECTION-CHANGED-NO
    /// 067200             CONTINUE
    /// 067300         ELSE
    /// 067400             SET CCARD-AID-ENTER TO TRUE
    /// 067500         END-IF
    /// 067600     ELSE
    /// 067700        CONTINUE
    /// 067800     END-IF
    /// 067900
    /// 068000
    /// 068100*****************************************************************
    /// 068200*  Check Db2 connectivity. Quit if no Access.
    /// 068300*****************************************************************
    /// 068400     PERFORM 9998-PRIMING-QUERY
    /// 068500        THRU 9998-PRIMING-QUERY-EXIT
    /// 068600
    /// 068700     IF WS-DB2-ERROR
    /// 068800        PERFORM SEND-LONG-TEXT
    /// 068900           THRU SEND-LONG-TEXT-EXIT
    /// 069000        GO TO COMMON-RETURN
    /// 069100     END-IF
    /// 069200
    /// 069300
    /// 069400
    /// 069500*****************************************************************
    /// 069600* Now we decide what to do
    /// 069700*****************************************************************
    /// 069800     EVALUATE TRUE
    /// 069900         WHEN INPUT-ERROR
    /// 070000*****************************************************************
    /// 070100*        ASK FOR CORRECTIONS TO INPUTS
    /// 070200*****************************************************************
    /// 070300              MOVE WS-RETURN-MSG   TO CCARD-ERROR-MSG
    /// 070400              MOVE LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    /// 070500              MOVE LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    /// 070600              MOVE LIT-THISMAP     TO CDEMO-LAST-MAP
    /// 070700
    /// 070800              MOVE LIT-THISPGM     TO CCARD-NEXT-PROG
    /// 070900              MOVE LIT-THISMAPSET  TO CCARD-NEXT-MAPSET
    /// 071000              MOVE LIT-THISMAP     TO CCARD-NEXT-MAP
    /// 071100              MOVE WS-CA-FIRST-TR-CODE
    /// 071200                                   TO WS-START-KEY
    /// 071300              IF  NOT FLG-TYPEFILTER-NOT-OK
    /// 071400              AND NOT FLG-DESCFILTER-NOT-OK
    /// 071500                 PERFORM 8000-READ-FORWARD
    /// 071600                    THRU 8000-READ-FORWARD-EXIT
    /// 071700              END-IF
    /// 071800              PERFORM 2000-SEND-MAP
    /// 071900                 THRU 2000-SEND-MAP-EXIT
    /// 072000              GO TO COMMON-RETURN
    /// 072100         WHEN CCARD-AID-PFK07
    /// 072200              AND CA-FIRST-PAGE
    /// 072300*****************************************************************
    /// 072400*        PAGE UP - PF7 - BUT ALREADY ON FIRST PAGE
    /// 072500*****************************************************************
    /// 072600         WHEN CCARD-AID-PFK07
    /// 072700              AND CA-FIRST-PAGE
    /// 072800              MOVE WS-CA-FIRST-TR-CODE
    /// 072900                            TO WS-START-KEY
    /// 073000              PERFORM 8000-READ-FORWARD
    /// 073100                 THRU 8000-READ-FORWARD-EXIT
    /// 073200              PERFORM 2000-SEND-MAP
    /// 073300                 THRU 2000-SEND-MAP-EXIT
    /// 073400              GO TO COMMON-RETURN
    /// 073500*****************************************************************
    /// 073600*        BACK - PF3 IF WE CAME FROM SOME OTHER PROGRAM
    /// 073700*****************************************************************
    /// 073800         WHEN CCARD-AID-PFK03
    /// 073900         WHEN CDEMO-PGM-REENTER AND
    /// 074000              CDEMO-FROM-PROGRAM NOT EQUAL LIT-THISPGM
    /// 074100
    /// 074200              INITIALIZE CARDDEMO-COMMAREA
    /// 074300                         WS-THIS-PROGCOMMAREA
    /// 074400                         WS-MISC-STORAGE
    /// 074500
    /// 074600              MOVE LIT-THISTRANID      TO CDEMO-FROM-TRANID
    /// 074700              MOVE LIT-THISPGM         TO CDEMO-FROM-PROGRAM
    /// 074800              MOVE LIT-THISMAP         TO CDEMO-LAST-MAP
    /// 074900              MOVE LIT-THISMAPSET      TO CDEMO-LAST-MAPSET
    /// 075000
    /// 075100              SET CDEMO-USRTYP-ADMIN   TO TRUE
    /// 075200              SET CDEMO-PGM-ENTER      TO TRUE
    /// 075300              SET CA-FIRST-PAGE        TO TRUE
    /// 075400              SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    /// 075500
    /// 075600              MOVE WS-CA-FIRST-TR-CODE TO WS-START-KEY
    /// 075700
    /// 075800              PERFORM 8000-READ-FORWARD
    /// 075900                 THRU 8000-READ-FORWARD-EXIT
    /// 076000              PERFORM 2000-SEND-MAP
    /// 076100                 THRU 2000-SEND-MAP-EXIT
    /// 076200              GO TO COMMON-RETURN
    /// 076300*****************************************************************
    /// 076400*        PAGE DOWN
    /// 076500*****************************************************************
    /// 076600         WHEN CCARD-AID-PFK08
    /// 076700              AND CA-NEXT-PAGE-EXISTS
    /// 076800              MOVE WS-CA-LAST-TR-CODE
    /// 076900                            TO WS-START-KEY
    /// 077000              ADD   +1      TO WS-CA-SCREEN-NUM
    /// 077100              PERFORM 8000-READ-FORWARD
    /// 077200                 THRU 8000-READ-FORWARD-EXIT
    /// 077300              INITIALIZE WS-EDIT-SELECT-FLAGS
    /// 077400              PERFORM 2000-SEND-MAP
    /// 077500                 THRU 2000-SEND-MAP-EXIT
    /// 077600              GO TO COMMON-RETURN
    /// 077700*****************************************************************
    /// 077800*        PAGE UP
    /// 077900*****************************************************************
    /// 078000         WHEN CCARD-AID-PFK07
    /// 078100              AND NOT CA-FIRST-PAGE
    /// 078200              MOVE WS-CA-FIRST-TR-CODE
    /// 078300                            TO WS-START-KEY
    /// 078400              SUBTRACT 1    FROM WS-CA-SCREEN-NUM
    /// 078500              PERFORM 8100-READ-BACKWARDS
    /// 078600                 THRU 8100-READ-BACKWARDS-EXIT
    /// 078700              INITIALIZE WS-EDIT-SELECT-FLAGS
    /// 078800              PERFORM 2000-SEND-MAP
    /// 078900                 THRU 2000-SEND-MAP-EXIT
    /// 079000              GO TO COMMON-RETURN
    /// 079100*****************************************************************
    /// 079200*        ENTER AND DELETE REQUESTED
    /// 079300*****************************************************************
    /// 079400         WHEN CCARD-AID-ENTER
    /// 079500          AND WS-DELETES-REQUESTED > 0
    /// 079600          AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    /// 079700              MOVE WS-CA-FIRST-TR-CODE
    /// 079800                                   TO WS-START-KEY
    /// 079900              IF  NOT FLG-TYPEFILTER-NOT-OK
    /// 080000              AND NOT FLG-DESCFILTER-NOT-OK
    /// 080100                 PERFORM 8000-READ-FORWARD
    /// 080200                    THRU 8000-READ-FORWARD-EXIT
    /// 080300              END-IF
    /// 080400              PERFORM 2000-SEND-MAP
    /// 080500                 THRU 2000-SEND-MAP-EXIT
    /// 080600              GO TO COMMON-RETURN
    /// 080700*****************************************************************
    /// 080800*        F10  AFTER DELETE CONFIRM REQUESTED
    /// 080900*****************************************************************
    /// 081000         WHEN CCARD-AID-PFK10
    /// 081100          AND WS-DELETES-REQUESTED > 0
    /// 081200          AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    /// 081300
    /// 081400              PERFORM 9300-DELETE-RECORD
    /// 081500                 THRU 9300-DELETE-RECORD-EXIT
    /// 081600
    /// 081700              IF CA-DELETE-SUCCEEDED
    /// 081800                 SET FLG-DELETED-YES   TO TRUE
    /// 081900              ELSE
    /// 082000                 SET FLG-DELETED-NO    TO TRUE
    /// 082100              END-IF
    /// 082200
    /// 082300              PERFORM 2000-SEND-MAP
    /// 082400                 THRU 2000-SEND-MAP-EXIT
    /// 082500
    /// 082600              IF FLG-DELETED-YES
    /// 082700                 INITIALIZE CARDDEMO-COMMAREA
    /// 082800                         WS-THIS-PROGCOMMAREA
    /// 082900                         WS-MISC-STORAGE
    /// 083000                 SET CDEMO-PGM-ENTER      TO TRUE
    /// 083100                 SET CA-FIRST-PAGE        TO TRUE
    /// 083200                 SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    /// 083300              END-IF
    /// 083400             GO TO COMMON-RETURN
    /// 083500*****************************************************************
    /// 083600*        ENTER AND UPDATE REQUESTED
    /// 083700*****************************************************************
    /// 083800         WHEN CCARD-AID-ENTER
    /// 083900          AND WS-UPDATES-REQUESTED > 0
    /// 084000          AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    /// 084100              MOVE WS-CA-FIRST-TR-CODE
    /// 084200                                   TO WS-START-KEY
    /// 084300              IF  NOT FLG-TYPEFILTER-NOT-OK
    /// 084400              AND NOT FLG-DESCFILTER-NOT-OK
    /// 084500                 PERFORM 8000-READ-FORWARD
    /// 084600                    THRU 8000-READ-FORWARD-EXIT
    /// 084700              END-IF
    /// 084800              PERFORM 2000-SEND-MAP
    /// 084900                 THRU 2000-SEND-MAP-EXIT
    /// 085000              GO TO COMMON-RETURN
    /// 085100*****************************************************************
    /// 085200*        F10  AFTER UPDATE CONFIRM REQUESTED
    /// 085300*****************************************************************
    /// 085400         WHEN CCARD-AID-PFK10
    /// 085500          AND WS-UPDATES-REQUESTED > 0
    /// 085600          AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    /// 085700
    /// 085800              PERFORM 9200-UPDATE-RECORD
    /// 085900                 THRU 9200-UPDATE-RECORD-EXIT
    /// 086000              IF CA-UPDATE-SUCCEEDED
    /// 086100                 SET FLG-UPDATE-COMPLETED TO TRUE
    /// 086200              END-IF
    /// 086300                MOVE WS-CA-FIRST-TR-CODE
    /// 086400                            TO WS-START-KEY
    /// 086500              PERFORM 8000-READ-FORWARD
    /// 086600                 THRU 8000-READ-FORWARD-EXIT
    /// 086700              PERFORM 2000-SEND-MAP
    /// 086800                 THRU 2000-SEND-MAP-EXIT
    /// 086900*****************************************************************
    /// 087000         WHEN OTHER
    /// 087100*****************************************************************
    /// 087200              MOVE WS-CA-FIRST-TR-CODE
    /// 087300                            TO WS-START-KEY
    /// 087400              PERFORM 8000-READ-FORWARD
    /// 087500                 THRU 8000-READ-FORWARD-EXIT
    /// 087600              PERFORM 2000-SEND-MAP
    /// 087700                 THRU 2000-SEND-MAP-EXIT
    /// 087800              GO TO COMMON-RETURN
    /// 087900     END-EVALUATE
    /// 088000
    /// 088100* If we had an error setup error message to display and return
    /// 088200     IF INPUT-ERROR
    /// 088300        MOVE WS-RETURN-MSG   TO CCARD-ERROR-MSG
    /// 088400        MOVE LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    /// 088500        MOVE LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    /// 088600        MOVE LIT-THISMAP     TO CDEMO-LAST-MAP
    /// 088700
    /// 088800        MOVE LIT-THISPGM     TO CCARD-NEXT-PROG
    /// 088900        MOVE LIT-THISMAPSET  TO CCARD-NEXT-MAPSET
    /// 089000        MOVE LIT-THISMAP     TO CCARD-NEXT-MAP
    /// 089100
    /// 089200        GO TO COMMON-RETURN
    /// 089300     END-IF
    /// 089400
    /// 089500     MOVE LIT-THISPGM        TO CCARD-NEXT-PROG
    /// 089600     GO TO COMMON-RETURN
    /// 089700     .
    /// ```
    fn p0000_main(&mut self) -> Result<(), Leave> {
        // CC-WORK-AREA is all of CC-WORK-AREAS.
        self.s.cc_work_areas.initialize();
        self.s.ws_misc_storage.initialize();
        self.s.ws_commarea.initialize();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_tranid(self.s.ws_constants.lit_thistranid());
        m.set_ws_return_msg(b" ");

        if self.cics.eib.calen() == 0 {
            self.s.carddemo_commarea.initialize();
            self.s.ws_this_progcommarea.initialize();
            self.set_from_here();
            self.s.carddemo_commarea.set_cdemo_user_type(b"A");
            self.set_context(0);
            self.first_page();
        } else {
            let first = self.passed(0, CarddemoCommarea::LEN);
            let second = self.passed(CarddemoCommarea::LEN, WsThisProgcommarea::LEN);
            self.s.carddemo_commarea.set_carddemo_commarea(&first);
            self.s
                .ws_this_progcommarea
                .set_ws_this_progcommarea(&second);
        }
        self.yyyy_store_pfkey()?;

        let from_add =
            self.s.carddemo_commarea.cdemo_from_tranid() == self.s.ws_constants.lit_addttranid();
        if (self.context() == 0 && !self.sent_by_this()) || (self.key(b"PFK03") && from_add) {
            self.s.ws_this_progcommarea.initialize();
            self.set_context(0);
            self.s.cc_work_areas.set_ccard_aid(b"ENTER");
            self.s
                .carddemo_commarea
                .set_cdemo_last_map(self.s.ws_constants.lit_thismap());
            self.first_page();
        }
        if self.cics.eib.calen() > 0 && self.sent_by_this() {
            self.p1000_receive_map()?;
        }

        let p = &self.s.ws_this_progcommarea;
        let requested = p.ws_ca_delete_flag() == b"Y" || p.ws_ca_update_flag() == b"Y";
        let valid = match self.s.cc_work_areas.ccard_aid() {
            b"ENTER" | b"PFK02" | b"PFK03" | b"PFK07" | b"PFK08" => true,
            b"PFK10" => requested,
            _ => false,
        };
        let flag = if valid { b"0" } else { b"1" };
        self.s.ws_misc_storage.set_ws_pfk_flag(flag);
        if !valid {
            self.s.cc_work_areas.set_ccard_aid(b"ENTER");
        }

        if self.key(b"PFK03") {
            return self.leave();
        }
        if self.key(b"PFK02") && self.sent_by_this() {
            return self.add();
        }
        if !self.key(b"PFK08") {
            self.set_last_page_shown(false);
        }
        if self.key(b"PFK10") {
            let m = &self.s.ws_misc_storage;
            let same = low_values(m.ws_typefilter_changed())
                && low_values(m.ws_descfilter_changed())
                && low_values(m.ws_row_selection_changed());
            if !(requested && same) {
                self.s.cc_work_areas.set_ccard_aid(b"ENTER");
            }
        }

        self.p9998_priming_query()?;
        if self.db2_error() {
            return self.send_long_text();
        }

        let deletes = number(self.s.ws_misc_storage.ws_deletes_requested()) > 0;
        let updates = number(self.s.ws_misc_storage.ws_updates_requested()) > 0;
        if self.input_error() {
            self.input_error_context();
            self.read_from_first_if_filtered()?;
        } else if self.key(b"PFK07") && self.page() == 1 {
            self.read_from_first()?;
        } else if self.key(b"PFK03") || (self.context() == 1 && !self.sent_by_this()) {
            self.s.carddemo_commarea.initialize();
            self.s.ws_this_progcommarea.initialize();
            self.s.ws_misc_storage.initialize();
            self.set_from_here();
            self.s.carddemo_commarea.set_cdemo_user_type(b"A");
            self.set_context(0);
            self.first_page();
            self.read_from_first()?;
        } else if self.key(b"PFK08") && self.next_page() == b"Y" {
            let last = self.s.ws_this_progcommarea.ws_ca_last_tr_code();
            self.s.ws_misc_storage.set_ws_start_key(last);
            self.turn(1);
            self.p8000_read_forward()?;
            self.s.ws_misc_storage.set_ws_edit_select_flags(b" ");
        } else if self.key(b"PFK07") {
            self.start_at_first();
            self.turn(-1);
            self.p8100_read_backwards()?;
            self.s.ws_misc_storage.set_ws_edit_select_flags(b" ");
        } else if self.key(b"ENTER") && (deletes || updates) && self.sent_by_this() {
            self.read_from_first_if_filtered()?;
        } else if self.key(b"PFK10") && deletes && self.sent_by_this() {
            self.p9300_delete_record()?;
            let deleted = low_values(self.s.ws_this_progcommarea.ws_ca_delete_flag());
            let status = if deleted { b"Y" } else { b"\0" };
            self.s.ws_misc_storage.set_ws_delete_status(status);
            self.p2000_send_map()?;
            if deleted {
                self.s.carddemo_commarea.initialize();
                self.s.ws_this_progcommarea.initialize();
                self.s.ws_misc_storage.initialize();
                self.set_context(0);
                self.first_page();
            }
            return self.common_return();
        } else if self.key(b"PFK10") && updates && self.sent_by_this() {
            self.p9200_update_record()?;
            if low_values(self.s.ws_this_progcommarea.ws_ca_update_flag()) {
                self.s.ws_misc_storage.set_ws_update_status(b"Y");
            }
            self.read_from_first()?;
            self.p2000_send_map()?;
            // The one case that goes on after the EVALUATE.
            if self.input_error() {
                self.input_error_context();
            } else {
                let here = self.s.ws_constants.lit_thispgm();
                self.s.cc_work_areas.set_ccard_next_prog(here);
            }
            return self.common_return();
        } else {
            self.read_from_first()?;
        }
        self.p2000_send_map()?;
        self.common_return()
    }

    /// `COMMON-RETURN` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:899-915`).
    ///
    /// ```text
    /// 089900 COMMON-RETURN.
    /// 090000     MOVE  LIT-THISTRANID  TO CDEMO-FROM-TRANID
    /// 090100     MOVE  LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    /// 090200     MOVE  LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    /// 090300     MOVE  LIT-THISMAP     TO CDEMO-LAST-MAP
    /// 090400     MOVE  CARDDEMO-COMMAREA    TO WS-COMMAREA
    /// 090500     MOVE  WS-THIS-PROGCOMMAREA TO
    /// 090600            WS-COMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    /// 090700                         LENGTH OF WS-THIS-PROGCOMMAREA )
    /// 090800
    /// 090900
    /// 091000     EXEC CICS RETURN
    /// 091100          TRANSID (LIT-THISTRANID)
    /// 091200          COMMAREA (WS-COMMAREA)
    /// 091300          LENGTH(LENGTH OF WS-COMMAREA)
    /// 091400     END-EXEC
    /// 091500     .
    /// ```
    fn common_return(&mut self) -> Result<(), Leave> {
        self.set_from_here();
        let mut area = self.s.carddemo_commarea.as_bytes().to_vec();
        area.extend_from_slice(self.s.ws_this_progcommarea.as_bytes());
        self.s.ws_commarea.set_ws_commarea(&area);
        self.cics.return_(
            Some(self.s.ws_constants.lit_thistranid()),
            self.s.ws_commarea.as_bytes(),
        )?;
        Err(Leave::Ended)
    }

    /// `1000-RECEIVE-MAP` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:919-925`).
    ///
    /// ```text
    /// 091900 1000-RECEIVE-MAP.
    /// 092000     PERFORM 1100-RECEIVE-SCREEN
    /// 092100        THRU 1100-RECEIVE-SCREEN-EXIT
    /// 092200
    /// 092300     PERFORM 1200-EDIT-INPUTS
    /// 092400      THRU   1200-EDIT-INPUTS-EXIT
    /// 092500     .
    /// ```
    fn p1000_receive_map(&mut self) -> Result<(), Leave> {
        self.p1100_receive_screen()?;
        self.p1200_edit_inputs()
    }

    /// `1100-RECEIVE-SCREEN` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:930-954`).
    ///
    /// ```text
    /// 093000 1100-RECEIVE-SCREEN.
    /// 093100     EXEC CICS RECEIVE MAP(LIT-THISMAP)
    /// 093200                    MAPSET(LIT-THISMAPSET)
    /// 093300                    INTO(CTRTLIAI)
    /// 093400                    RESP(WS-RESP-CD)
    /// 093500     END-EXEC
    /// 093600
    /// 093700     MOVE TRTYPEI  OF CTRTLIAI  TO WS-IN-TYPE-CD
    /// 093800     MOVE TRDESCI  OF CTRTLIAI  TO WS-IN-TYPE-DESC
    /// 093900
    /// 094000     PERFORM VARYING I FROM 1 BY 1 UNTIL I > WS-MAX-SCREEN-LINES
    /// 094100         MOVE TRTSELI(I)           TO WS-EDIT-SELECT(I)
    /// 094200         MOVE TRTTYPI(I)           TO WS-ROW-TR-CODE-IN(I)
    /// 094300
    /// 094400         MOVE LOW-VALUES           TO WS-ROW-TR-DESC-IN(I)
    /// 094500         IF   TRTYPDI(I) = LIT-ASTERISK
    /// 094600         OR   TRTYPDI(I) = SPACES
    /// 094700             CONTINUE
    /// 094800         ELSE
    /// 094900             MOVE FUNCTION TRIM(TRTYPDI(I))
    /// 095000                                   TO WS-ROW-TR-DESC-IN(I)
    /// 095100         END-IF
    /// 095200
    /// 095300     END-PERFORM
    /// 095400     .
    /// ```
    fn p1100_receive_screen(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_constants.lit_thismap(),
            self.s.ws_constants.lit_thismapset(),
            self.s.ctrtliai.as_bytes_mut(),
        );
        let rows = self.s.filler_434();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_resp_cd(&literal(resp));
        m.set_ws_in_type_cd(self.s.ctrtliai.trtypei());
        m.set_ws_in_type_desc(self.s.ctrtliai.trdesci());
        for i in 1..=LINES {
            m.set_ws_edit_select(i, rows.trtseli(i));
            m.set_ws_row_tr_code_in(i, rows.trttypi(i));
            let typed = rows.trtypdi(i);
            if is(typed, b"*") || is(typed, b"") {
                m.set_ws_row_tr_desc_in(i, &[0; 50]);
            } else {
                m.set_ws_row_tr_desc_in(i, trim(typed));
            }
        }
        Ok(())
    }

    /// `1200-EDIT-INPUTS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:960-976`).
    ///
    /// ```text
    /// 096000 1200-EDIT-INPUTS.
    /// 096100
    /// 096200     SET INPUT-OK                   TO TRUE
    /// 096300     SET FLG-PROTECT-SELECT-ROWS-NO TO TRUE
    /// 096400
    /// 096500     PERFORM 1210-EDIT-ARRAY
    /// 096600        THRU 1210-EDIT-ARRAY-EXIT
    /// 096700
    /// 096800     PERFORM 1230-EDIT-DESC
    /// 096900        THRU 1230-EDIT-DESC-EXIT
    /// 097000
    /// 097100     PERFORM 1220-EDIT-TYPECD
    /// 097200        THRU 1220-EDIT-TYPECD-EXIT
    /// 097300
    /// 097400     PERFORM 1290-CROSS-EDITS
    /// 097500        THRU 1290-CROSS-EDITS-EXIT
    /// 097600     .
    /// ```
    fn p1200_edit_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        self.s.ws_misc_storage.set_flg_protect_select_rows(b"0");
        self.p1210_edit_array()?;
        self.p1230_edit_desc()?;
        self.p1230_edit_desc_exit()?;
        self.p1220_edit_typecd()?;
        self.p1220_edit_typecd_exit()?;
        self.p1290_cross_edits()
    }

    /// `1210-EDIT-ARRAY` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:982-1053`).
    ///
    /// ```text
    /// 098200 1210-EDIT-ARRAY.
    /// 098300
    /// 098400     MOVE ZERO                     TO WS-ACTIONS-REQUESTED
    /// 098500                                      WS-NO-ACTIONS-SELECTED
    /// 098600                                      WS-DELETES-REQUESTED
    /// 098700                                      WS-UPDATES-REQUESTED
    /// 098800                                      WS-VALID-ACTIONS-SELECTED
    /// 098900
    /// 099000
    /// 099100     IF  FLG-TYPEFILTER-CHANGED-YES
    /// 099200     OR  FLG-DESCFILTER-CHANGED-YES
    /// 099300         INITIALIZE                 WS-EDIT-SELECT-FLAGS
    /// 099400         GO TO 1210-EDIT-ARRAY-EXIT
    /// 099500     ELSE
    /// 099600
    /// 099700     INSPECT  WS-EDIT-SELECT-FLAGS
    /// 099800     TALLYING WS-NO-ACTIONS-SELECTED FOR ALL SPACES
    /// 099900                                         LOW-VALUES
    /// 100000              WS-DELETES-REQUESTED   FOR ALL LIT-DELETE-FLAG
    /// 100100              WS-UPDATES-REQUESTED   FOR ALL LIT-UPDATE-FLAG
    /// 100200
    /// 100300     COMPUTE  WS-ACTIONS-REQUESTED
    /// 100400           =  WS-MAX-SCREEN-LINES
    /// 100500           -  WS-NO-ACTIONS-SELECTED
    /// 100600     END-COMPUTE
    /// 100700
    /// 100800
    /// 100900     COMPUTE WS-VALID-ACTIONS-SELECTED =
    /// 101000             WS-DELETES-REQUESTED
    /// 101100           + WS-UPDATES-REQUESTED
    /// 101200     END-COMPUTE
    /// 101300
    /// 101400     MOVE ZERO TO I-SELECTED
    /// 101500     SET FLG-BAD-ACTIONS-SELECTED-NO    TO TRUE
    /// 101600
    /// 101700     PERFORM VARYING I
    /// 101800                FROM WS-MAX-SCREEN-LINES
    /// 101900                  BY -1
    /// 102000               UNTIL I = 0
    /// 102100         EVALUATE TRUE
    /// 102200           WHEN SELECT-OK(I)
    /// 102300             MOVE I TO I-SELECTED
    /// 102400             IF WS-MORETHAN1ACTION
    /// 102500                MOVE '1' TO WS-ROW-TRTSELECT-ERROR(I)
    /// 102600                SET FLG-BAD-ACTIONS-SELECTED-YES   TO TRUE
    /// 102700             END-IF
    /// 102800             IF UPDATE-REQUESTED-ON(I)
    /// 102900                PERFORM 1211-EDIT-ARRAY-DESC
    /// 103000                   THRU 1211-EDIT-ARRAY-DESC-EXIT
    /// 103100             END-IF
    /// 103200           WHEN SELECT-BLANK(I)
    /// 103300             CONTINUE
    /// 103400           WHEN OTHER
    /// 103500             SET INPUT-ERROR TO TRUE
    /// 103600             MOVE '1' TO WS-ROW-TRTSELECT-ERROR(I)
    /// 103700             SET FLG-BAD-ACTIONS-SELECTED-YES     TO TRUE
    /// 103800             SET WS-MESG-INVALID-ACTION-CODE      TO TRUE
    /// 103900        END-EVALUATE
    /// 104000     END-PERFORM
    /// 104100
    /// 104200     IF I-SELECTED EQUAL  WS-CA-ROW-SELECTED
    /// 104300        SET FLG-ROW-SELECTION-CHANGED-NO          TO TRUE
    /// 104400     ELSE
    /// 104500        SET FLG-ROW-SELECTION-CHANGED-YES         TO TRUE
    /// 104600        MOVE I-SELECTED TO   WS-CA-ROW-SELECTED
    /// 104700     END-IF
    /// 104800
    /// 104900     IF WS-MORETHAN1ACTION
    /// 105000         SET INPUT-ERROR                          TO TRUE
    /// 105100         SET WS-MESG-MORE-THAN-1-ACTION           TO TRUE
    /// 105200     END-IF
    /// 105300     .
    /// ```
    fn p1210_edit_array(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let zero = literal(0);
        m.set_ws_actions_requested(&zero);
        m.set_ws_no_actions_selected(&zero);
        m.set_ws_deletes_requested(&zero);
        m.set_ws_updates_requested(&zero);
        m.set_ws_valid_actions_selected(&zero);
        if m.ws_typefilter_changed() == b"Y" || m.ws_descfilter_changed() == b"Y" {
            m.set_ws_edit_select_flags(b" ");
            return Ok(());
        }

        let flags = m.ws_edit_select_flags().to_vec();
        let count = |wanted: &[u8]| flags.iter().filter(|f| wanted.contains(f)).count() as i64;
        let (none, deletes, updates) = (count(b" \0"), count(b"D"), count(b"U"));
        let actions = LINES as i64 - none;
        m.set_ws_no_actions_selected(&literal(none));
        m.set_ws_deletes_requested(&literal(deletes));
        m.set_ws_updates_requested(&literal(updates));
        m.set_ws_actions_requested(&literal(actions));
        m.set_ws_valid_actions_selected(&literal(deletes + updates));

        m.set_ws_bad_selection_action(b"\0");
        let mut selected = 0;
        for i in (1..=LINES).rev() {
            match flags[i - 1] {
                action @ (b'D' | b'U') => {
                    selected = i;
                    if actions > 1 {
                        self.bad_selection(i);
                    }
                    if action == b'U' {
                        self.p1211_edit_array_desc(i)?;
                    }
                }
                b' ' | 0 => {}
                _ => {
                    self.s.ws_misc_storage.set_ws_input_flag(b"1");
                    self.bad_selection(i);
                    self.say(INVALID_ACTION);
                }
            }
        }
        let m = &mut self.s.ws_misc_storage;
        m.set_i(&zero);
        m.set_i_selected(&literal(selected as i64));
        let p = &mut self.s.ws_this_progcommarea;
        if number(p.ws_ca_row_selected()) == selected as i64 {
            m.set_ws_row_selection_changed(b"\0");
        } else {
            m.set_ws_row_selection_changed(b"Y");
            p.set_ws_ca_row_selected(&literal(selected as i64));
        }
        if actions > 1 {
            m.set_ws_input_flag(b"1");
            self.say(MORE_THAN_1_ACTION);
        }
        Ok(())
    }

    /// `1211-EDIT-ARRAY-DESC` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1060-1090`).
    ///
    /// ```text
    /// 106000 1211-EDIT-ARRAY-DESC.
    /// 106100
    /// 106200      SET NO-CHANGES-FOUND           TO TRUE
    /// 106300
    /// 106400     IF  FUNCTION UPPER-CASE (
    /// 106500         FUNCTION TRIM (WS-ROW-TR-DESC-IN(I)))=
    /// 106600         FUNCTION UPPER-CASE (
    /// 106700         FUNCTION TRIM (WS-CA-ROW-TR-DESC-OUT(I)))
    /// 106800     AND FUNCTION LENGTH (
    /// 106900         FUNCTION TRIM (WS-ROW-TR-DESC-IN(I)))=
    /// 107000         FUNCTION LENGTH (
    /// 107100         FUNCTION TRIM (WS-CA-ROW-TR-DESC-OUT(I)))
    /// 107200         SET WS-MESG-NO-CHANGES-DETECTED   TO TRUE
    /// 107300         GO TO 1211-EDIT-ARRAY-DESC-EXIT
    /// 107400     ELSE
    /// 107500         SET CHANGES-HAVE-OCCURRED    TO TRUE
    /// 107600     END-IF
    /// 107700
    /// 107800     SET FLG-ROW-DESCRIPTION-NOT-OK  TO TRUE
    /// 107900
    /// 108000******************************************************************
    /// 108100*    Edit Description
    /// 108200******************************************************************
    /// 108300     MOVE 'Transaction Desc'       TO WS-EDIT-VARIABLE-NAME
    /// 108400     MOVE WS-ROW-TR-DESC-IN(I)     TO WS-EDIT-ALPHANUM-ONLY
    /// 108500     MOVE 50                       TO WS-EDIT-ALPHANUM-LENGTH
    /// 108600     PERFORM 1240-EDIT-ALPHANUM-REQD
    /// 108700        THRU 1240-EDIT-ALPHANUM-REQD-EXIT
    /// 108800     MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    /// 108900                                   TO WS-ARRAY-DESCRIPTION-FLGS
    /// 109000     .
    /// ```
    fn p1211_edit_array_desc(&mut self, i: usize) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_datachanged_flag(b"0");
        let was = self.s.ws_this_progcommarea.ws_ca_row_tr_desc_out(i);
        if trim(m.ws_row_tr_desc_in(i)).eq_ignore_ascii_case(trim(was)) {
            self.say(NO_CHANGES);
            return Ok(());
        }
        m.set_ws_datachanged_flag(b"1");
        m.set_ws_array_description_flgs(b"0");
        m.set_ws_edit_variable_name(b"Transaction Desc");
        let typed = m.ws_row_tr_desc_in(i).to_vec();
        m.set_ws_edit_alphanum_only(&typed);
        m.set_ws_edit_alphanum_length(&literal(50));
        self.p1240_edit_alphanum_reqd()?;
        let m = &mut self.s.ws_misc_storage;
        let flags = m.ws_edit_alphanum_only_flags().to_vec();
        m.set_ws_array_description_flgs(&flags);
        Ok(())
    }

    /// `1220-EDIT-TYPECD` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1096-1123`).
    ///
    /// ```text
    /// 109600 1220-EDIT-TYPECD.
    /// 109700
    /// 109800     SET FLG-TYPEFILTER-BLANK TO TRUE
    /// 109900
    /// 110000*    Not supplied
    /// 110100     IF WS-IN-TYPE-CD   EQUAL LOW-VALUES
    /// 110200     OR WS-IN-TYPE-CD   EQUAL SPACES
    /// 110300     OR WS-IN-TYPE-CD   EQUAL ZEROS
    /// 110400        SET FLG-TYPEFILTER-BLANK  TO TRUE
    /// 110500        MOVE ZEROES       TO WS-TYPE-CD-FILTER
    /// 110600        GO TO  1220-EDIT-TYPECD-EXIT
    /// 110700     END-IF
    /// 110800*
    /// 110900*    Not numeric
    /// 111000*    Not 2 characters
    /// 111100     IF WS-IN-TYPE-CD  IS NOT NUMERIC
    /// 111200        SET INPUT-ERROR TO TRUE
    /// 111300        SET FLG-TYPEFILTER-NOT-OK TO TRUE
    /// 111400        SET FLG-PROTECT-SELECT-ROWS-YES TO TRUE
    /// 111500        MOVE
    /// 111600        'TYPE CODE FILTER,IF SUPPLIED MUST BE A 2 DIGIT NUMBER'
    /// 111700                        TO WS-RETURN-MSG
    /// 111800        GO TO 1220-EDIT-TYPECD-EXIT
    /// 111900     ELSE
    /// 112000        MOVE WS-IN-TYPE-CD TO WS-TYPE-CD-FILTER
    /// 112100        SET FLG-TYPEFILTER-ISVALID TO TRUE
    /// 112200     END-IF
    /// 112300     .
    /// ```
    fn p1220_edit_typecd(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_type_flag(b" ");
        let typed = m.ws_in_type_cd().to_vec();
        if unset(&typed) || typed == b"00" {
            m.set_ws_type_cd_filter(b"00");
        } else if !typed.iter().all(u8::is_ascii_digit) {
            m.set_ws_input_flag(b"1");
            m.set_ws_edit_type_flag(b"0");
            m.set_flg_protect_select_rows(b"1");
            self.say(b"TYPE CODE FILTER,IF SUPPLIED MUST BE A 2 DIGIT NUMBER");
        } else {
            m.set_ws_type_cd_filter(&typed);
            m.set_ws_edit_type_flag(b"1");
        }
        Ok(())
    }

    /// `1220-EDIT-TYPECD-EXIT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1125-1140`).
    ///
    /// ```text
    /// 112500 1220-EDIT-TYPECD-EXIT.
    /// 112600
    /// 112700     IF WS-IN-TYPE-CD EQUAL WS-CA-TYPE-CD
    /// 112800     OR FLG-TYPEFILTER-BLANK
    /// 112900                      AND  (WS-CA-TYPE-CD EQUAL ZEROES
    /// 113000                       OR   WS-CA-TYPE-CD EQUAL LOW-VALUES
    /// 113100                       OR   WS-CA-TYPE-CD EQUAL SPACES)
    /// 113200        SET FLG-TYPEFILTER-CHANGED-NO  TO TRUE
    /// 113300     ELSE
    /// 113400        INITIALIZE WS-CA-PAGING-VARIABLES
    /// 113500        MOVE WS-IN-TYPE-CD             TO WS-CA-TYPE-CD
    /// 113600        SET FLG-TYPEFILTER-CHANGED-YES TO TRUE
    /// 113700     END-IF
    /// 113800
    /// 113900     EXIT
    /// 114000     .
    /// ```
    fn p1220_edit_typecd_exit(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let p = &mut self.s.ws_this_progcommarea;
        let was = p.ws_ca_type_cd();
        let none = unset(was) || was == b"00";
        if m.ws_in_type_cd() == was || (m.ws_edit_type_flag() == b" " && none) {
            m.set_ws_typefilter_changed(b"\0");
        } else {
            p.set_ws_ca_type_cd(m.ws_in_type_cd());
            m.set_ws_typefilter_changed(b"Y");
            self.initialize_paging();
        }
        Ok(())
    }

    /// `1230-EDIT-DESC` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1142-1164`).
    ///
    /// ```text
    /// 114200 1230-EDIT-DESC.
    /// 114300
    /// 114400     SET FLG-DESCFILTER-BLANK TO TRUE
    /// 114500
    /// 114600*    Not supplied
    /// 114700     IF WS-IN-TYPE-DESC   EQUAL LOW-VALUES
    /// 114800     OR WS-IN-TYPE-DESC   EQUAL SPACES
    /// 114900        SET FLG-DESCFILTER-BLANK  TO TRUE
    /// 115000        GO TO 1230-EDIT-DESC-EXIT
    /// 115100     ELSE
    /// 115200        SET FLG-DESCFILTER-ISVALID TO TRUE
    /// 115300     END-IF
    /// 115400
    /// 115500     IF FLG-DESCFILTER-ISVALID
    /// 115600        STRING '%'
    /// 115700               FUNCTION TRIM(WS-IN-TYPE-DESC)
    /// 115800               '%'
    /// 115900         DELIMITED BY SIZE
    /// 116000         INTO
    /// 116100         WS-TYPE-DESC-FILTER
    /// 116200        END-STRING
    /// 116300     END-IF
    /// 116400     .
    /// ```
    fn p1230_edit_desc(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_desc_flag(b" ");
        let typed = m.ws_in_type_desc().to_vec();
        if unset(&typed) {
            return Ok(());
        }
        m.set_ws_edit_desc_flag(b"1");
        let mut filter = m.ws_type_desc_filter().to_vec();
        string_into(&mut filter, &[b"%", trim(&typed), b"%"]);
        m.set_ws_type_desc_filter(&filter);
        Ok(())
    }

    /// `1230-EDIT-DESC-EXIT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1165-1178`).
    ///
    /// ```text
    /// 116500 1230-EDIT-DESC-EXIT.
    /// 116600     IF WS-IN-TYPE-DESC EQUAL WS-CA-TYPE-DESC
    /// 116700     OR FLG-DESCFILTER-BLANK
    /// 116800                      AND  (WS-CA-TYPE-DESC EQUAL LOW-VALUES
    /// 116900                       OR   WS-CA-TYPE-DESC EQUAL SPACES)
    /// 117000        SET FLG-DESCFILTER-CHANGED-NO   TO TRUE
    /// 117100     ELSE
    /// 117200        INITIALIZE WS-CA-PAGING-VARIABLES
    /// 117300        MOVE WS-IN-TYPE-DESC            TO WS-CA-TYPE-DESC
    /// 117400        SET FLG-DESCFILTER-CHANGED-YES  TO TRUE
    /// 117500     END-IF
    /// 117600
    /// 117700     EXIT
    /// 117800     .
    /// ```
    fn p1230_edit_desc_exit(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let p = &mut self.s.ws_this_progcommarea;
        let was = p.ws_ca_type_desc();
        if m.ws_in_type_desc() == was || (m.ws_edit_desc_flag() == b" " && unset(was)) {
            m.set_ws_descfilter_changed(b"\0");
        } else {
            p.set_ws_ca_type_desc(m.ws_in_type_desc());
            m.set_ws_descfilter_changed(b"Y");
            self.initialize_paging();
        }
        Ok(())
    }

    /// `1240-EDIT-ALPHANUM-REQD` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1181-1234`).
    ///
    /// ```text
    /// 118100 1240-EDIT-ALPHANUM-REQD.
    /// 118200*    Initialize
    /// 118300     SET FLG-ALPHNANUM-NOT-OK          TO TRUE
    /// 118400
    /// 118500*    Not supplied
    /// 118600     IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 118700                                       EQUAL LOW-VALUES
    /// 118800     OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 118900         EQUAL SPACES
    /// 119000     OR FUNCTION LENGTH(FUNCTION TRIM(
    /// 119100        WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    /// 119200
    /// 119300        SET INPUT-ERROR                TO TRUE
    /// 119400        SET FLG-ALPHNANUM-BLANK        TO TRUE
    /// 119500        IF WS-RETURN-MSG-OFF
    /// 119600           STRING
    /// 119700             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 119800             ' must be supplied.'
    /// 119900             DELIMITED BY SIZE
    /// 120000             INTO WS-RETURN-MSG
    /// 120100           END-STRING
    /// 120200        END-IF
    /// 120300
    /// 120400        GO TO  1240-EDIT-ALPHANUM-REQD-EXIT
    /// 120500     END-IF
    /// 120600
    /// 120700*    Only Alphabets,numbers and space allowed
    /// 120800     MOVE LIT-ALL-ALPHANUM-FROM-X TO LIT-ALL-ALPHANUM-FROM
    /// 120900
    /// 121000     INSPECT WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 121100       CONVERTING LIT-ALL-ALPHANUM-FROM
    /// 121200               TO LIT-ALPHANUM-SPACES-TO
    /// 121300
    /// 121400     IF FUNCTION LENGTH(
    /// 121500             FUNCTION TRIM(
    /// 121600             WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 121700                            )) = 0
    /// 121800        CONTINUE
    /// 121900     ELSE
    /// 122000        SET INPUT-ERROR           TO TRUE
    /// 122100        SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    /// 122200        IF WS-RETURN-MSG-OFF
    /// 122300           STRING
    /// 122400             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 122500             ' can have numbers or alphabets only.'
    /// 122600             DELIMITED BY SIZE
    /// 122700             INTO WS-RETURN-MSG
    /// 122800           END-STRING
    /// 122900        END-IF
    /// 123000        GO TO  1240-EDIT-ALPHANUM-REQD-EXIT
    /// 123100     END-IF
    /// 123200
    /// 123300     SET FLG-ALPHNANUM-ISVALID    TO TRUE
    /// 123400     .
    /// ```
    fn p1240_edit_alphanum_reqd(&mut self) -> Result<(), Leave> {
        let edited = self.edited();
        if unset(&edited) {
            return self.wrong(b"B", b" must be supplied.");
        }
        if !edited
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b' ')
        {
            return self.wrong(b"0", b" can have numbers or alphabets only.");
        }
        self.s
            .ws_misc_storage
            .set_ws_edit_alphanum_only_flags(b"\0");
        Ok(())
    }

    /// `1290-CROSS-EDITS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1239-1268`).
    ///
    /// ```text
    /// 123900 1290-CROSS-EDITS.
    /// 124000
    /// 124100     IF FLG-TYPEFILTER-ISVALID
    /// 124200     OR FLG-DESCFILTER-ISVALID
    /// 124300        CONTINUE
    /// 124400     ELSE
    /// 124500         GO TO 1290-CROSS-EDITS-EXIT
    /// 124600     END-IF
    /// 124700
    /// 124800     PERFORM 9100-CHECK-FILTERS
    /// 124900        THRU 9100-CHECK-FILTERS-EXIT
    /// 125000
    /// 125100     IF WS-RECORDS-COUNT = 0
    /// 125200        SET INPUT-ERROR TO TRUE
    /// 125300        IF FLG-TYPEFILTER-ISVALID
    /// 125400           SET FLG-TYPEFILTER-NOT-OK TO TRUE
    /// 125500        END-IF
    /// 125600
    /// 125700        IF FLG-DESCFILTER-ISVALID
    /// 125800           SET FLG-DESCFILTER-NOT-OK TO TRUE
    /// 125900        END-IF
    /// 126000
    /// 126100
    /// 126200        SET FLG-PROTECT-SELECT-ROWS-YES TO TRUE
    /// 126300        MOVE
    /// 126400        'No Records found for these filter conditions'
    /// 126500                        TO WS-RETURN-MSG
    /// 126600        GO TO 1290-CROSS-EDITS-EXIT
    /// 126700     END-IF
    /// 126800     .
    /// ```
    fn p1290_cross_edits(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let by_type = m.ws_edit_type_flag() == b"1";
        let by_desc = m.ws_edit_desc_flag() == b"1";
        if !(by_type || by_desc) {
            return Ok(());
        }
        self.p9100_check_filters()?;
        let m = &mut self.s.ws_misc_storage;
        if number(m.ws_records_count()) == 0 {
            m.set_ws_input_flag(b"1");
            if by_type {
                m.set_ws_edit_type_flag(b"0");
            }
            if by_desc {
                m.set_ws_edit_desc_flag(b"0");
            }
            m.set_flg_protect_select_rows(b"1");
            self.say(b"No Records found for these filter conditions");
        }
        Ok(())
    }

    /// `2000-SEND-MAP` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1274-1288`).
    ///
    /// ```text
    /// 127400 2000-SEND-MAP
    /// 127500      .
    /// 127600     PERFORM 2100-SCREEN-INIT
    /// 127700        THRU 2100-SCREEN-INIT-EXIT
    /// 127800     PERFORM 2200-SETUP-ARRAY-ATTRIBS
    /// 127900        THRU 2200-SETUP-ARRAY-ATTRIBS-EXIT
    /// 128000     PERFORM 2300-SCREEN-ARRAY-INIT
    /// 128100        THRU 2300-SCREEN-ARRAY-INIT-EXIT
    /// 128200     PERFORM 2400-SETUP-SCREEN-ATTRS
    /// 128300        THRU 2400-SETUP-SCREEN-ATTRS-EXIT
    /// 128400     PERFORM 2500-SETUP-MESSAGE
    /// 128500        THRU 2500-SETUP-MESSAGE-EXIT
    /// 128600     PERFORM 2600-SEND-SCREEN
    /// 128700        THRU 2600-SEND-SCREEN-EXIT
    /// 128800     .
    /// ```
    fn p2000_send_map(&mut self) -> Result<(), Leave> {
        self.p2100_screen_init()?;
        self.p2200_setup_array_attribs()?;
        self.p2300_screen_array_init()?;
        self.p2400_setup_screen_attrs()?;
        self.p2500_setup_message()?;
        self.p2600_send_screen()
    }

    /// `2100-SCREEN-INIT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1293-1323`).
    ///
    /// ```text
    /// 129300 2100-SCREEN-INIT.
    /// 129400     MOVE LOW-VALUES             TO CTRTLIAO
    /// 129500
    /// 129600     MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    /// 129700
    /// 129800     MOVE CCDA-TITLE01           TO TITLE01O OF CTRTLIAO
    /// 129900     MOVE CCDA-TITLE02           TO TITLE02O OF CTRTLIAO
    /// 130000     MOVE LIT-THISTRANID         TO TRNNAMEO OF CTRTLIAO
    /// 130100     MOVE LIT-THISPGM            TO PGMNAMEO OF CTRTLIAO
    /// 130200
    /// 130300     MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    /// 130400
    /// 130500     MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    /// 130600     MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    /// 130700     MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    /// 130800
    /// 130900     MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF CTRTLIAO
    /// 131000
    /// 131100     MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    /// 131200     MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    /// 131300     MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    /// 131400
    /// 131500     MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF CTRTLIAO
    /// 131600*    PAGE NUMBER
    /// 131700*
    /// 131800     MOVE WS-CA-SCREEN-NUM       TO PAGENOO  OF CTRTLIAO
    /// 131900
    /// 132000     SET WS-NO-INFO-MESSAGE      TO TRUE
    /// 132100     MOVE WS-INFO-MSG            TO INFOMSGO OF CTRTLIAO
    /// 132200     MOVE DFHBMDAR               TO INFOMSGC OF CTRTLIAO
    /// 132300     .
    /// ```
    fn p2100_screen_init(&mut self) -> Result<(), Leave> {
        self.out(|o| o.as_bytes_mut().fill(0));
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_constants.lit_thistranid().to_vec();
        let pgmname = self.s.ws_constants.lit_thispgm().to_vec();
        self.out(|o| {
            o.set_title01o(&title01);
            o.set_title02o(&title02);
            o.set_trnnameo(&tranid);
            o.set_pgmnameo(&pgmname);
        });

        let dt = &mut self.s.ws_date_time;
        let mut month = dt.ws_curdate_month_stored();
        dt.move_ws_curdate_mm(&mut month);
        let mut day = dt.ws_curdate_day_stored();
        dt.move_ws_curdate_dd(&mut day);
        // WS-CURDATE-YEAR(3:2): an alphanumeric reference to a numeric item.
        let mut yy = Field::new(Pic::new(2, 0, false, Usage::Display));
        move_alphanumeric(&dt.ws_curdate()[2..4], &mut yy);
        dt.set_ws_curdate_yy(&yy);
        let date = dt.ws_curdate_mm_dd_yy().to_vec();
        self.out(|o| o.set_curdateo(&date));

        let dt = &mut self.s.ws_date_time;
        let mut hours = dt.ws_curtime_hours_stored();
        dt.move_ws_curtime_hh(&mut hours);
        let mut minute = dt.ws_curtime_minute_stored();
        dt.move_ws_curtime_mm(&mut minute);
        let mut second = dt.ws_curtime_second_stored();
        dt.move_ws_curtime_ss(&mut second);
        let time = dt.ws_curtime_hh_mm_ss().to_vec();
        self.out(|o| o.set_curtimeo(&time));
        let page = self.s.ws_this_progcommarea.ws_ca_screen_num_stored();
        self.s.ws_misc_storage.set_ws_info_msg(b" ");
        self.out(|o| {
            o.set_pagenoo(&page.bytes);
            o.set_infomsgo(b" ");
            o.set_infomsgc(DFHBMDAR);
        });
        Ok(())
    }

    /// `2200-SETUP-ARRAY-ATTRIBS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1329-1374`).
    ///
    /// ```text
    /// 132900 2200-SETUP-ARRAY-ATTRIBS.
    /// 133000*    REPLACE BMS GENERATED MAP WITH PROVIDED COPYBOOK
    /// 133100*    AND CLEAN UP REPETITIVE CODE !!
    /// 133200
    /// 133300     PERFORM VARYING I
    /// 133400                FROM WS-MAX-SCREEN-LINES
    /// 133500                  BY -1
    /// 133600               UNTIL I = 0
    /// 133700        MOVE DFHBMPRF                 TO TRTYPDA(I)
    /// 133800
    /// 133900        IF   WS-CA-EACH-ROW-OUT(I)    EQUAL LOW-VALUES
    /// 134000        OR   FLG-PROTECT-SELECT-ROWS-YES
    /// 134100           MOVE DFHBMPRO              TO TRTSELA (I)
    /// 134200        ELSE
    /// 134300           IF WS-ROW-TRTSELECT-ERROR(I) = '1'
    /// 134400              MOVE DFHRED             TO TRTSELC(I)
    /// 134500              MOVE -1                 TO TRTSELL(I)
    /// 134600           END-IF
    /// 134700
    /// 134800           IF DELETE-REQUESTED-ON(I)
    /// 134900           AND WS-ONLY-1-VALID-ACTION
    /// 135000           AND FLG-BAD-ACTIONS-SELECTED-NO
    /// 135100              MOVE DFHNEUTR           TO TRTTYPC(I)
    /// 135200                                         TRTYPDC(I)
    /// 135300              MOVE -1                 TO TRTSELL(I)
    /// 135400           END-IF
    /// 135500
    /// 135600           IF UPDATE-REQUESTED-ON(I)
    /// 135700           AND WS-ONLY-1-VALID-ACTION
    /// 135800           AND FLG-BAD-ACTIONS-SELECTED-NO
    /// 135900              MOVE DFHNEUTR           TO TRTTYPC(I)
    /// 136000              IF  FLG-UPDATE-COMPLETED
    /// 136100                  MOVE -1             TO TRTSELL(I)
    /// 136200                  MOVE DFHNEUTR       TO TRTYPDC(I)
    /// 136300              ELSE
    /// 136400                  MOVE -1             TO TRTYPDL(I)
    /// 136500                  MOVE DFHBMFSE       TO TRTYPDA(I)
    /// 136600                  IF NOT FLG-ROW-DESCRIPTION-ISVALID
    /// 136700                     MOVE DFHRED      TO TRTYPDC(I)
    /// 136800                  END-IF
    /// 136900              END-IF
    /// 137000           END-IF
    /// 137100           MOVE DFHBMFSE              TO TRTSELA(I)
    /// 137200        END-IF
    /// 137300     END-PERFORM
    /// 137400     .
    /// ```
    fn p2200_setup_array_attribs(&mut self) -> Result<(), Leave> {
        let m = self.s.ws_misc_storage.clone();
        for i in (1..=LINES).rev() {
            self.rows_in(|r| r.set_trtypda(i, DFHBMPRF));
            if self.no_row(i) || m.flg_protect_select_rows() == b"1" {
                self.rows_in(|r| r.set_trtsela(i, DFHBMPRO));
                continue;
            }
            if m.ws_row_trtselect_error(i) == b"1" {
                self.rows_out(|r| r.set_trtselc(i, DFHRED));
                self.rows_in(|r| r.set_trtsell(i, &literal(-1)));
            }
            if self.the_action(i, b"D") {
                self.rows_out(|r| {
                    r.set_trttypc(i, DFHNEUTR);
                    r.set_trtypdc(i, DFHNEUTR);
                });
                self.rows_in(|r| r.set_trtsell(i, &literal(-1)));
            }
            if self.the_action(i, b"U") {
                self.rows_out(|r| r.set_trttypc(i, DFHNEUTR));
                if m.ws_update_status() == b"Y" {
                    self.rows_in(|r| r.set_trtsell(i, &literal(-1)));
                    self.rows_out(|r| r.set_trtypdc(i, DFHNEUTR));
                } else {
                    self.rows_in(|r| {
                        r.set_trtypdl(i, &literal(-1));
                        r.set_trtypda(i, DFHBMFSE);
                    });
                    if !unset(m.ws_array_description_flgs()) {
                        self.rows_out(|r| r.set_trtypdc(i, DFHRED));
                    }
                }
            }
            self.rows_in(|r| r.set_trtsela(i, DFHBMFSE));
        }
        self.s.ws_misc_storage.set_i(&literal(0));
        Ok(())
    }

    /// `2300-SCREEN-ARRAY-INIT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1383-1431`).
    ///
    /// ```text
    /// 138300 2300-SCREEN-ARRAY-INIT.
    /// 138400*    USING REDEFINES TO AVOID UP REPETITIVE CODE !!
    /// 138500*
    /// 138600     PERFORM VARYING I FROM 1 BY 1 UNTIL I > WS-MAX-SCREEN-LINES
    /// 138700
    /// 138800        IF   WS-CA-EACH-ROW-OUT(I)         EQUAL LOW-VALUES
    /// 138900           CONTINUE
    /// 139000        ELSE
    /// 139100           IF  DELETE-REQUESTED-ON(I)
    /// 139200           AND WS-ONLY-1-VALID-ACTION
    /// 139300           AND FLG-BAD-ACTIONS-SELECTED-NO
    /// 139400               IF  FLG-DELETED-YES
    /// 139500                   SET SELECT-BLANK(I)          TO TRUE
    /// 139600               ELSE
    /// 139700                   SET CA-DELETE-REQUESTED      TO TRUE
    /// 139800               END-IF
    /// 139900           END-IF
    /// 140000
    /// 140100*          Type code
    /// 140200           MOVE WS-CA-ROW-TR-CODE-OUT(I)        TO TRTTYPO(I)
    /// 140300*          Type Description
    /// 140400           IF UPDATE-REQUESTED-ON(I)
    /// 140500           AND WS-ONLY-1-VALID-ACTION
    /// 140600           AND FLG-BAD-ACTIONS-SELECTED-NO
    /// 140700               IF  FLG-UPDATE-COMPLETED
    /// 140800                   SET SELECT-BLANK(I)          TO TRUE
    /// 140900               ELSE
    /// 141000                   SET CA-UPDATE-REQUESTED      TO TRUE
    /// 141100               END-IF
    /// 141200               IF CHANGES-HAVE-OCCURRED
    /// 141300                  EVALUATE TRUE
    /// 141400                      WHEN FLG-ROW-DESCRIPTION-BLANK
    /// 141500                           MOVE LIT-ASTERISK    TO TRTYPDO(I)
    /// 141600                      WHEN OTHER
    /// 141700                           MOVE WS-ROW-TR-DESC-IN(I)
    /// 141800                                                TO TRTYPDO(I)
    /// 141900                  END-EVALUATE
    /// 142000               ELSE
    /// 142100                  MOVE WS-CA-ROW-TR-DESC-OUT(I) TO TRTYPDO(I)
    /// 142200               END-IF
    /// 142300           ELSE
    /// 142400               MOVE WS-CA-ROW-TR-DESC-OUT(I)    TO TRTYPDO(I)
    /// 142500           END-IF
    /// 142600
    /// 142700*          Select flag because we may update it above
    /// 142800           MOVE WS-EDIT-SELECT(I)               TO TRTSELO(I)
    /// 142900        END-IF
    /// 143000     END-PERFORM
    /// 143100     .
    /// ```
    fn p2300_screen_array_init(&mut self) -> Result<(), Leave> {
        for i in 1..=LINES {
            if self.no_row(i) {
                continue;
            }
            if self.the_action(i, b"D") {
                if self.s.ws_misc_storage.ws_delete_status() == b"Y" {
                    self.s.ws_misc_storage.set_ws_edit_select(i, b" ");
                } else {
                    self.s.ws_this_progcommarea.set_ws_ca_delete_flag(b"Y");
                }
            }
            let mut description = self
                .s
                .ws_this_progcommarea
                .ws_ca_row_tr_desc_out(i)
                .to_vec();
            if self.the_action(i, b"U") {
                let m = &mut self.s.ws_misc_storage;
                if m.ws_update_status() == b"Y" {
                    m.set_ws_edit_select(i, b" ");
                } else {
                    self.s.ws_this_progcommarea.set_ws_ca_update_flag(b"Y");
                }
                if m.ws_datachanged_flag() == b"1" {
                    description = if m.ws_array_description_flgs() == b"B" {
                        b"*".to_vec()
                    } else {
                        m.ws_row_tr_desc_in(i).to_vec()
                    };
                }
            }
            let code = self.s.ws_this_progcommarea.ws_ca_row_tr_code_out(i);
            let code = code.to_vec();
            let selected = self.s.ws_misc_storage.ws_edit_select(i).to_vec();
            self.rows_out(|r| {
                r.set_trttypo(i, &code);
                r.set_trtypdo(i, &description);
                r.set_trtselo(i, &selected);
            });
        }
        Ok(())
    }

    /// `2400-SETUP-SCREEN-ATTRS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1438-1498`).
    ///
    /// ```text
    /// 143800 2400-SETUP-SCREEN-ATTRS.
    /// 143900*    INITIALIZE SEARCH CRITERIA
    /// 144000     IF EIBCALEN = 0
    /// 144100     OR (CDEMO-PGM-ENTER
    /// 144200     AND CDEMO-FROM-PROGRAM = LIT-ADMINPGM)
    /// 144300        CONTINUE
    /// 144400     ELSE
    /// 144500        EVALUATE TRUE
    /// 144600            WHEN  WS-ACTIONS-REQUESTED > 0
    /// 144700               MOVE WS-IN-TYPE-CD    TO TRTYPEO OF CTRTLIAO
    /// 144800               MOVE DFHBMASF         TO TRTYPEA OF CTRTLIAI
    /// 144900               MOVE DFHBLUE          TO TRTYPEC OF CTRTLIAO
    /// 145000            WHEN FLG-TYPEFILTER-ISVALID
    /// 145100            WHEN FLG-TYPEFILTER-NOT-OK
    /// 145200               MOVE WS-IN-TYPE-CD    TO TRTYPEO OF CTRTLIAO
    /// 145300               MOVE DFHBMFSE         TO TRTYPEA OF CTRTLIAI
    /// 145400            WHEN WS-IN-TYPE-CD = 0
    /// 145500               MOVE LOW-VALUES       TO TRTYPEO OF CTRTLIAO
    /// 145600            WHEN OTHER
    /// 145700              MOVE LOW-VALUES        TO TRTYPEO OF CTRTLIAO
    /// 145800              MOVE DFHBMFSE          TO TRTYPEA OF CTRTLIAI
    /// 145900        END-EVALUATE
    /// 146000
    /// 146100        EVALUATE TRUE
    /// 146200            WHEN WS-ACTIONS-REQUESTED > 0
    /// 146300               MOVE WS-IN-TYPE-DESC  TO TRDESCO OF CTRTLIAO
    /// 146400               MOVE DFHBMASF         TO TRDESCA OF CTRTLIAI
    /// 146500               MOVE DFHBLUE          TO TRDESCC OF CTRTLIAO
    /// 146600            WHEN FLG-DESCFILTER-ISVALID
    /// 146700            WHEN FLG-DESCFILTER-NOT-OK
    /// 146800               MOVE WS-IN-TYPE-DESC  TO TRDESCO OF CTRTLIAO
    /// 146900               MOVE DFHBMFSE         TO TRDESCA OF CTRTLIAI
    /// 147000            WHEN OTHER
    /// 147100              MOVE DFHBMFSE          TO TRDESCA OF CTRTLIAI
    /// 147200        END-EVALUATE
    /// 147300     END-IF
    /// 147400
    /// 147500*    POSITION CURSOR
    /// 147600
    /// 147700     IF FLG-TYPEFILTER-NOT-OK
    /// 147800        MOVE  DFHRED                 TO TRTYPEC OF CTRTLIAO
    /// 147900        MOVE  -1                     TO TRTYPEL OF CTRTLIAI
    /// 148000     END-IF
    /// 148100
    /// 148200     IF FLG-DESCFILTER-NOT-OK
    /// 148300        MOVE  DFHRED                 TO TRDESCC OF CTRTLIAO
    /// 148400        MOVE  -1                     TO TRDESCL OF CTRTLIAI
    /// 148500     END-IF
    /// 148600
    /// 148700
    /// 148800*    IF NO ERRORS POSITION CURSOR
    /// 148900     IF INPUT-OK
    /// 149000        IF WS-ACTIONS-REQUESTED > 0
    /// 149100        AND NOT CCARD-AID-PFK07
    /// 149200        AND NOT CCARD-AID-PFK08
    /// 149300            CONTINUE
    /// 149400        ELSE
    /// 149500            MOVE   -1                 TO TRTYPEL OF CTRTLIAI
    /// 149600        END-IF
    /// 149700     END-IF
    /// 149800     .
    /// ```
    fn p2400_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        let m = self.s.ws_misc_storage.clone();
        let actions = number(m.ws_actions_requested()) > 0;
        let (by_type, by_desc) = (m.ws_edit_type_flag(), m.ws_edit_desc_flag());
        let from_admin =
            self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_constants.lit_adminpgm();
        if !(self.cics.eib.calen() == 0 || (self.context() == 0 && from_admin)) {
            if actions {
                self.out(|o| {
                    o.set_trtypeo(m.ws_in_type_cd());
                    o.set_trtypec(DFHBLUE);
                });
                self.s.ctrtliai.set_trtypea(DFHBMASF);
            } else if by_type == b"1" || by_type == b"0" {
                self.out(|o| o.set_trtypeo(m.ws_in_type_cd()));
                self.s.ctrtliai.set_trtypea(DFHBMFSE);
            } else {
                self.out(|o| o.set_trtypeo(b"\0\0"));
                // WS-IN-TYPE-CD = 0.
                if !is(m.ws_in_type_cd(), b"0") {
                    self.s.ctrtliai.set_trtypea(DFHBMFSE);
                }
            }

            if actions {
                self.out(|o| {
                    o.set_trdesco(m.ws_in_type_desc());
                    o.set_trdescc(DFHBLUE);
                });
                self.s.ctrtliai.set_trdesca(DFHBMASF);
            } else {
                if by_desc == b"1" || by_desc == b"0" {
                    self.out(|o| o.set_trdesco(m.ws_in_type_desc()));
                }
                self.s.ctrtliai.set_trdesca(DFHBMFSE);
            }
        }

        if by_type == b"0" {
            self.out(|o| o.set_trtypec(DFHRED));
            self.s.ctrtliai.set_trtypel(&literal(-1));
        }
        if by_desc == b"0" {
            self.out(|o| o.set_trdescc(DFHRED));
            self.s.ctrtliai.set_trdescl(&literal(-1));
        }
        let paged = self.key(b"PFK07") || self.key(b"PFK08");
        if matches!(m.ws_input_flag(), b"0" | b" " | b"\0") && (!actions || paged) {
            self.s.ctrtliai.set_trtypel(&literal(-1));
        }
        Ok(())
    }

    /// `2500-SETUP-MESSAGE` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1504-1581`).
    ///
    /// ```text
    /// 150400 2500-SETUP-MESSAGE.
    /// 150500*    SETUP MESSAGE
    /// 150600     EVALUATE TRUE
    /// 150700          WHEN FLG-DELETED-YES
    /// 150800               SET WS-INFORM-DELETE-SUCCESS TO TRUE
    /// 150900          WHEN FLG-UPDATE-COMPLETED
    /// 151000               SET WS-INFORM-UPDATE-SUCCESS TO TRUE
    /// 151100          WHEN FLG-TYPEFILTER-NOT-OK
    /// 151200          WHEN FLG-DESCFILTER-NOT-OK
    /// 151300            CONTINUE
    /// 151400          WHEN CCARD-AID-ENTER
    /// 151500          AND WS-DELETES-REQUESTED > 0
    /// 151600          AND WS-ONLY-1-ACTION
    /// 151700          AND WS-ONLY-1-VALID-ACTION
    /// 151800             IF  WS-NO-INFO-MESSAGE
    /// 151900             AND FLG-TYPEFILTER-CHANGED-NO
    /// 152000             AND FLG-DESCFILTER-CHANGED-NO
    /// 152100                SET WS-INFORM-DELETE        TO TRUE
    /// 152200             END-IF
    /// 152300          WHEN CCARD-AID-ENTER
    /// 152400          AND WS-UPDATES-REQUESTED > 0
    /// 152500          AND WS-ONLY-1-ACTION
    /// 152600          AND WS-ONLY-1-VALID-ACTION
    /// 152700             IF  WS-NO-INFO-MESSAGE
    /// 152800             AND FLG-TYPEFILTER-CHANGED-NO
    /// 152900             AND FLG-DESCFILTER-CHANGED-NO
    /// 153000                SET WS-INFORM-UPDATE        TO TRUE
    /// 153100             END-IF
    /// 153200          WHEN CCARD-AID-PFK07
    /// 153300              AND CA-FIRST-PAGE
    /// 153400            MOVE 'No previous pages to display'
    /// 153500            TO WS-RETURN-MSG
    /// 153600          WHEN CCARD-AID-PFK08
    /// 153700           AND CA-NEXT-PAGE-NOT-EXISTS
    /// 153800           AND CA-LAST-PAGE-SHOWN
    /// 153900            MOVE 'No more pages to display'
    /// 154000            TO WS-RETURN-MSG
    /// 154100          WHEN CCARD-AID-PFK08
    /// 154200           AND CA-NEXT-PAGE-NOT-EXISTS
    /// 154300            IF WS-NO-INFO-MESSAGE
    /// 154400               SET WS-INFORM-REC-ACTIONS    TO TRUE
    /// 154500            END-IF
    /// 154600            IF  CA-LAST-PAGE-NOT-SHOWN
    /// 154700            AND CA-NEXT-PAGE-NOT-EXISTS
    /// 154800                SET CA-LAST-PAGE-SHOWN      TO TRUE
    /// 154900            END-IF
    /// 155000          WHEN WS-NO-INFO-MESSAGE
    /// 155100          WHEN CA-NEXT-PAGE-EXISTS
    /// 155200            SET WS-INFORM-REC-ACTIONS       TO TRUE
    /// 155300          WHEN OTHER
    /// 155400             SET WS-NO-INFO-MESSAGE         TO TRUE
    /// 155500     END-EVALUATE
    /// 155600
    /// 155700     MOVE WS-RETURN-MSG          TO ERRMSGO OF CTRTLIAO
    /// 155800
    /// 155900
    /// 156000* Center justify the text
    /// 156100*
    /// 156200     COMPUTE WS-STRING-LEN =
    /// 156300             FUNCTION LENGTH(
    /// 156400                      FUNCTION TRIM(WS-INFO-MSG)
    /// 156500                            )
    /// 156600     COMPUTE WS-STRING-MID =
    /// 156700            (FUNCTION LENGTH(WS-INFO-MSG)
    /// 156800                          - WS-STRING-LEN) / 2 + 1
    /// 156900     MOVE WS-INFO-MSG(1:WS-STRING-LEN)
    /// 157000       TO WS-STRING-OUT(WS-STRING-MID:
    /// 157100                        WS-STRING-LEN)
    /// 157200
    /// 157300
    /// 157400
    /// 157500     IF  NOT WS-NO-INFO-MESSAGE
    /// 157600     AND NOT WS-MESG-NO-RECORDS-FOUND
    /// 157700        MOVE WS-STRING-OUT      TO INFOMSGO OF CTRTLIAO
    /// 157800        MOVE DFHNEUTR           TO INFOMSGC OF CTRTLIAO
    /// 157900     END-IF
    /// 158000
    /// 158100     .
    /// ```
    fn p2500_setup_message(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let one =
            number(m.ws_actions_requested()) == 1 && number(m.ws_valid_actions_selected()) == 1;
        let deletes = number(m.ws_deletes_requested()) > 0;
        let updates = number(m.ws_updates_requested()) > 0;
        let filters = [m.ws_edit_type_flag(), m.ws_edit_desc_flag()];
        let same_filters =
            low_values(m.ws_typefilter_changed()) && low_values(m.ws_descfilter_changed());
        let no_info = unset(m.ws_info_msg());
        let no_next = low_values(self.next_page());
        let shown = self.last_page_displayed();

        if m.ws_delete_status() == b"Y" {
            self.inform(DELETED);
        } else if m.ws_update_status() == b"Y" {
            self.inform(UPDATED);
        } else if filters.contains(&&b"0"[..]) {
        } else if self.key(b"ENTER") && deletes && one {
            if no_info && same_filters {
                self.inform(CONFIRM_DELETE);
            }
        } else if self.key(b"ENTER") && updates && one {
            if no_info && same_filters {
                self.inform(CONFIRM_UPDATE);
            }
        } else if self.key(b"PFK07") && self.page() == 1 {
            self.say(b"No previous pages to display");
        } else if self.key(b"PFK08") && no_next && shown == 0 {
            self.say(b"No more pages to display");
        } else if self.key(b"PFK08") && no_next {
            if no_info {
                self.inform(REC_ACTIONS);
            }
            if shown == 9 {
                self.set_last_page_shown(true);
            }
        } else if no_info || self.next_page() == b"Y" {
            self.inform(REC_ACTIONS);
        } else {
            self.inform(b"");
        }

        // Centred, as far as the message is not blank.
        let m = &mut self.s.ws_misc_storage;
        let info = m.ws_info_msg().to_vec();
        let length = trim(&info).len();
        let middle = (info.len() - length) / 2;
        m.set_ws_string_len(&literal(length as i32));
        m.set_ws_string_mid(&literal(middle as i32 + 1));
        let mut centred = m.ws_string_out().to_vec();
        centred[middle..middle + length].copy_from_slice(&info[..length]);
        m.set_ws_string_out(&centred);
        let message = m.ws_return_msg().to_vec();
        self.out(|o| {
            o.set_errmsgo(&message);
            if !unset(&info) && !is(&message, NO_RECORDS_FOUND) {
                o.set_infomsgo(&centred);
                o.set_infomsgc(DFHNEUTR);
            }
        });
        Ok(())
    }

    /// `2600-SEND-SCREEN` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1587-1596`).
    ///
    /// ```text
    /// 158700 2600-SEND-SCREEN.
    /// 158800     EXEC CICS SEND MAP(LIT-THISMAP)
    /// 158900                    MAPSET(LIT-THISMAPSET)
    /// 159000                    FROM(CTRTLIAO)
    /// 159100                    CURSOR
    /// 159200                    ERASE
    /// 159300                    RESP(WS-RESP-CD)
    /// 159400                    FREEKB
    /// 159500     END-EXEC
    /// 159600     .
    /// ```
    fn p2600_send_screen(&mut self) -> Result<(), Leave> {
        let from = self.s.ctrtliao();
        let resp = self.cics.send_map(
            self.s.ws_constants.lit_thismap(),
            self.s.ws_constants.lit_thismapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `8000-READ-FORWARD` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1603-1723`).
    ///
    /// ```text
    /// 160300 8000-READ-FORWARD.
    /// 160400     MOVE LOW-VALUES           TO WS-CA-ALL-ROWS-OUT
    /// 160500
    /// 160600*****************************************************************
    /// 160700*    Start Reading
    /// 160800*****************************************************************
    /// 160900     PERFORM 9400-OPEN-FORWARD-CURSOR
    /// 161000        THRU 9400-OPEN-FORWARD-CURSOR-EXIT
    /// 161100
    /// 161200     IF WS-DB2-ERROR
    /// 161300        GO TO 8000-READ-FORWARD-EXIT
    /// 161400     END-IF
    /// 161500*****************************************************************
    /// 161600*    Loop through records and fetch max screen records
    /// 161700*****************************************************************
    /// 161800     MOVE ZEROES TO WS-ROW-NUMBER
    /// 161900     SET CA-NEXT-PAGE-EXISTS    TO TRUE
    /// 162000     SET MORE-RECORDS-TO-READ   TO TRUE
    /// 162100
    /// 162200     PERFORM UNTIL READ-LOOP-EXIT
    /// 162300
    /// 162400     INITIALIZE DCLTRANSACTION-TYPE
    /// 162500
    /// 162600     EXEC SQL
    /// 162700          FETCH C-TR-TYPE-FORWARD
    /// 162800          INTO :DCL-TR-TYPE
    /// 162900              ,:DCL-TR-DESCRIPTION
    /// 163000     END-EXEC
    /// 163100
    /// 163200     MOVE SQLCODE               TO WS-DISP-SQLCODE
    /// 163300
    /// 163400     EVALUATE TRUE
    /// 163500         WHEN SQLCODE = ZERO
    /// 163600             ADD 1              TO WS-ROW-NUMBER
    /// 163700
    /// 163800             MOVE DCL-TR-TYPE   TO WS-CA-ROW-TR-CODE-OUT(
    /// 163900             WS-ROW-NUMBER)
    /// 164000
    /// 164100             MOVE DCL-TR-DESCRIPTION-TEXT
    /// 164200                                TO WS-CA-ROW-TR-DESC-OUT(
    /// 164300                                WS-ROW-NUMBER)
    /// 164400             IF WS-ROW-NUMBER = 1
    /// 164500                MOVE DCL-TR-TYPE  TO WS-CA-FIRST-TR-CODE
    /// 164600                IF   WS-CA-SCREEN-NUM = 0
    /// 164700                     ADD   +1     TO WS-CA-SCREEN-NUM
    /// 164800                ELSE
    /// 164900                    CONTINUE
    /// 165000                END-IF
    /// 165100             ELSE
    /// 165200                CONTINUE
    /// 165300             END-IF
    /// 165400******************************************************************
    /// 165500*            Max Screen size
    /// 165600******************************************************************
    /// 165700             IF WS-ROW-NUMBER = WS-MAX-SCREEN-LINES
    /// 165800                SET READ-LOOP-EXIT  TO TRUE
    /// 165900                MOVE DCL-TR-TYPE    TO WS-CA-LAST-TR-CODE
    /// 166000
    /// 166100                EXEC SQL
    /// 166200                         FETCH C-TR-TYPE-FORWARD
    /// 166300                         INTO :DCL-TR-TYPE
    /// 166400                             ,:DCL-TR-DESCRIPTION
    /// 166500                END-EXEC
    /// 166600
    /// 166700                MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 166800
    /// 166900                EVALUATE TRUE
    /// 167000                   WHEN SQLCODE = ZERO
    /// 167100                        SET CA-NEXT-PAGE-EXISTS
    /// 167200                                          TO TRUE
    /// 167300                        MOVE DCL-TR-TYPE  TO WS-CA-LAST-TR-CODE
    /// 167400                   WHEN SQLCODE = +100
    /// 167500                      SET CA-NEXT-PAGE-NOT-EXISTS     TO TRUE
    /// 167600
    /// 167700                      IF WS-RETURN-MSG-OFF
    /// 167800                      AND CCARD-AID-PFK08
    /// 167900                          SET WS-MESG-NO-MORE-RECORDS TO TRUE
    /// 168000                      END-IF
    /// 168100                   WHEN OTHER
    /// 168200*                     This is some kind of error. Close Cursor
    /// 168300*                     And exit
    /// 168400                      SET READ-LOOP-EXIT      TO TRUE
    /// 168500                      IF WS-RETURN-MSG-OFF
    /// 168600                         MOVE 'C-TR-TYPE-FORWARD fetch'
    /// 168700                                              TO
    /// 168800                                            WS-DB2-CURRENT-ACTION
    /// 168900                         PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 169000                            THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 169100                      END-IF
    /// 169200                END-EVALUATE
    /// 169300            END-IF
    /// 169400        WHEN SQLCODE = +100
    /// 169500            SET READ-LOOP-EXIT              TO TRUE
    /// 169600            SET CA-NEXT-PAGE-NOT-EXISTS     TO TRUE
    /// 169700            MOVE DCL-TR-TYPE                TO WS-CA-LAST-TR-CODE
    /// 169800            IF WS-RETURN-MSG-OFF
    /// 169900            AND CCARD-AID-PFK08
    /// 170000               SET  WS-MESG-NO-MORE-RECORDS     TO TRUE
    /// 170100            END-IF
    /// 170200            IF WS-CA-SCREEN-NUM = 1
    /// 170300            AND WS-ROW-NUMBER = 0
    /// 170400                SET WS-MESG-NO-RECORDS-FOUND    TO TRUE
    /// 170500            END-IF
    /// 170600         WHEN OTHER
    /// 170700*           This is some kind of error. Change to END BR
    /// 170800*           And exit
    /// 170900            SET READ-LOOP-EXIT             TO TRUE
    /// 171000            SET WS-DB2-ERROR               TO TRUE
    /// 171100            IF WS-RETURN-MSG-OFF
    /// 171200              MOVE 'C-TR-TYPE-FORWARD close'
    /// 171300                              TO WS-DB2-CURRENT-ACTION
    /// 171400
    /// 171500              PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 171600                 THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 171700             END-IF
    /// 171800     END-EVALUATE
    /// 171900     END-PERFORM
    /// 172000
    /// 172100     PERFORM 9450-CLOSE-FORWARD-CURSOR
    /// 172200        THRU 9450-CLOSE-FORWARD-CURSOR-EXIT
    /// 172300     .
    /// ```
    fn p8000_read_forward(&mut self) -> Result<(), Leave> {
        let nothing = [0; 364];
        self.s.ws_this_progcommarea.set_ws_ca_all_rows_out(&nothing);
        self.p9400_open_forward_cursor()?;
        if self.db2_error() {
            return Ok(());
        }
        self.s.ws_this_progcommarea.set_ws_ca_next_page_ind(b"Y");
        let more = |on: bool| if on { b"1" } else { b"0" };
        self.s
            .ws_misc_storage
            .set_ws_records_to_process_flag(more(true));
        let mut row = 0;
        loop {
            self.s.dcltransaction_type.initialize();
            match self.fetch("FETCH C-TR-TYPE-FORWARD") {
                0 => {
                    row += 1;
                    self.show_row(row);
                    let p = &mut self.s.ws_this_progcommarea;
                    if row == 1 {
                        p.set_ws_ca_first_tr_code(self.s.dcltransaction_type.dcl_tr_type());
                        if self.page() == 0 {
                            self.turn(1);
                        }
                    }
                    if row == LINES {
                        self.look_ahead();
                        break;
                    }
                }
                100 => {
                    self.no_next_page();
                    let last = self.s.dcltransaction_type.dcl_tr_type();
                    self.s.ws_this_progcommarea.set_ws_ca_last_tr_code(last);
                    if self.page() == 1 && row == 0 {
                        self.say(NO_RECORDS_FOUND);
                    }
                    break;
                }
                _ => {
                    self.db2_failed(b"C-TR-TYPE-FORWARD close");
                    break;
                }
            }
        }
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_row_number(&literal(row as i64));
        m.set_ws_records_to_process_flag(more(false));
        self.p9450_close_forward_cursor()
    }

    /// `8100-READ-BACKWARDS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1727-1792`).
    ///
    /// ```text
    /// 172700 8100-READ-BACKWARDS.
    /// 172800
    /// 172900     MOVE LOW-VALUES           TO WS-CA-ALL-ROWS-OUT
    /// 173000
    /// 173100     MOVE WS-CA-FIRST-TTYPEKEY TO WS-CA-LAST-TTYPEKEY
    /// 173200*****************************************************************
    /// 173300*    Loop through records and fetch max screen records
    /// 173400*****************************************************************
    /// 173500     COMPUTE WS-ROW-NUMBER =
    /// 173600                             WS-MAX-SCREEN-LINES
    /// 173700     END-COMPUTE
    /// 173800     SET CA-NEXT-PAGE-EXISTS    TO TRUE
    /// 173900     SET MORE-RECORDS-TO-READ   TO TRUE
    /// 174000
    /// 174100*****************************************************************
    /// 174200*    Now we show the records from previous set.
    /// 174300*****************************************************************
    /// 174400*    Start Reading Backwards
    /// 174500*****************************************************************
    /// 174600     PERFORM 9500-OPEN-BACKWARD-CURSOR
    /// 174700        THRU 9500-OPEN-BACKWARD-CURSOR-EXIT
    /// 174800
    /// 174900     PERFORM UNTIL READ-LOOP-EXIT
    /// 175000
    /// 175100     INITIALIZE DCLTRANSACTION-TYPE
    /// 175200
    /// 175300     EXEC SQL
    /// 175400          FETCH C-TR-TYPE-BACKWARD
    /// 175500          INTO :DCL-TR-TYPE
    /// 175600              ,:DCL-TR-DESCRIPTION
    /// 175700     END-EXEC
    /// 175800
    /// 175900     MOVE SQLCODE               TO WS-DISP-SQLCODE
    /// 176000
    /// 176100     EVALUATE TRUE
    /// 176200         WHEN SQLCODE = ZERO
    /// 176300              MOVE DCL-TR-TYPE
    /// 176400                          TO WS-CA-ROW-TR-CODE-OUT(WS-ROW-NUMBER)
    /// 176500              MOVE DCL-TR-DESCRIPTION-TEXT
    /// 176600                          TO
    /// 176700                          WS-CA-ROW-TR-DESC-OUT(WS-ROW-NUMBER)
    /// 176800
    /// 176900              SUBTRACT 1  FROM WS-ROW-NUMBER
    /// 177000              IF WS-ROW-NUMBER = 0
    /// 177100                 SET READ-LOOP-EXIT  TO TRUE
    /// 177200                 MOVE DCL-TR-TYPE
    /// 177300                          TO WS-CA-FIRST-TR-CODE
    /// 177400              ELSE
    /// 177500                 CONTINUE
    /// 177600              END-IF
    /// 177700         WHEN OTHER
    /// 177800*           This is some kind of error. Change to END BR
    /// 177900*           And exit
    /// 178000            SET READ-LOOP-EXIT             TO TRUE
    /// 178100            SET WS-DB2-ERROR               TO TRUE
    /// 178200
    /// 178300            IF WS-RETURN-MSG-OFF
    /// 178400               MOVE 'Error on fetch Cursor C-TR-TYPE-BACKWARD'
    /// 178500                                        TO WS-DB2-CURRENT-ACTION
    /// 178600               PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 178700                  THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 178800
    /// 178900             END-IF
    /// 179000     END-EVALUATE
    /// 179100     END-PERFORM
    /// 179200     .
    /// ```
    fn p8100_read_backwards(&mut self) -> Result<(), Leave> {
        let nothing = [0; 364];
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ws_ca_all_rows_out(&nothing);
        let first = p.ws_ca_first_ttypekey().to_vec();
        p.set_ws_ca_last_ttypekey(&first);
        p.set_ws_ca_next_page_ind(b"Y");
        self.s.ws_misc_storage.set_ws_records_to_process_flag(b"1");
        self.p9500_open_backward_cursor()?;
        let mut row = LINES;
        while row > 0 {
            self.s.dcltransaction_type.initialize();
            if self.fetch("FETCH C-TR-TYPE-BACKWARD") != 0 {
                self.db2_failed(b"Error on fetch Cursor C-TR-TYPE-BACKWARD");
                break;
            }
            self.show_row(row);
            row -= 1;
            if row == 0 {
                let first = self.s.dcltransaction_type.dcl_tr_type();
                self.s.ws_this_progcommarea.set_ws_ca_first_tr_code(first);
            }
        }
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_row_number(&literal(row as i64));
        m.set_ws_records_to_process_flag(b"0");
        self.p8100_read_backwards_exit()
    }

    /// `8100-READ-BACKWARDS-EXIT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1794-1799`).
    ///
    /// ```text
    /// 179400 8100-READ-BACKWARDS-EXIT.
    /// 179500     PERFORM 9550-CLOSE-BACK-CURSOR
    /// 179600        THRU 9550-CLOSE-BACK-CURSOR-EXIT
    /// 179700
    /// 179800     EXIT
    /// 179900     .
    /// ```
    fn p8100_read_backwards_exit(&mut self) -> Result<(), Leave> {
        self.p9550_close_back_cursor()
    }

    /// `9100-CHECK-FILTERS` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1801-1833`).
    ///
    /// ```text
    /// 180100 9100-CHECK-FILTERS.
    /// 180200
    /// 180300     EXEC SQL
    /// 180400          SELECT COUNT(1)
    /// 180500            INTO :WS-RECORDS-COUNT
    /// 180600            FROM CARDDEMO.TRANSACTION_TYPE
    /// 180700           WHERE ((:WS-EDIT-TYPE-FLAG = '1'
    /// 180900                 AND  TR_TYPE = :WS-TYPE-CD-FILTER)
    /// 181000                 OR  :WS-EDIT-TYPE-FLAG <> '1')
    /// 181200             AND
    /// 181300               ((:WS-EDIT-DESC-FLAG = '1'
    /// 181500                  AND TR_DESCRIPTION LIKE
    /// 181600                        TRIM(:WS-TYPE-DESC-FILTER))
    /// 181700                  OR :WS-EDIT-DESC-FLAG <> '1')
    /// 181900     END-EXEC
    /// 182000
    /// 182100     MOVE SQLCODE                             TO WS-DISP-SQLCODE
    /// 182200
    /// 182300     EVALUATE TRUE
    /// 182400         WHEN SQLCODE = ZERO
    /// 182500             CONTINUE
    /// 182600         WHEN OTHER
    /// 182700            SET INPUT-ERROR                   TO TRUE
    /// 182800
    /// 182900            IF WS-RETURN-MSG-OFF
    /// 183000                MOVE 'Error reading TRANSACTION_TYPE table '
    /// 183100                                         TO WS-DB2-CURRENT-ACTION
    /// 183200                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 183300                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 183400            END-IF
    /// 183500            GO TO 9100-CHECK-FILTERS-EXIT
    /// 183600     END-EVALUATE
    /// 183700     .
    /// ```
    fn p9100_check_filters(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let (by_type, by_desc) = (m.ws_edit_type_flag(), m.ws_edit_desc_flag());
        // WS-RECORDS-COUNT, S9(4) COMP-3.
        let mut count = [0, 0, 0x0c];
        let code = self.cics.sql(
            COUNT,
            &[
                Host::char(by_type),
                Host::char(m.ws_type_cd_filter()),
                Host::char(by_type),
                Host::char(by_desc),
                Host::char(m.ws_type_desc_filter()),
                Host::char(by_desc),
            ],
            &mut [Into::decimal(&mut count, 4, 0)],
        );
        let digits = |b: u8| i64::from(b >> 4) * 10 + i64::from(b & 15);
        let count = (digits(count[0]) * 100 + digits(count[1])) * 10 + i64::from(count[2] >> 4);
        self.s.ws_misc_storage.set_ws_records_count(&literal(count));
        self.show_code(code);
        if code != 0 {
            self.s.ws_misc_storage.set_ws_input_flag(b"1");
            self.failed(b"Error reading TRANSACTION_TYPE table ");
        }
        Ok(())
    }

    /// `9200-UPDATE-RECORD` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1837-1890`).
    ///
    /// ```text
    /// 184100 9200-UPDATE-RECORD.
    /// 184200
    /// 184300     MOVE WS-ROW-TR-CODE-IN (I-SELECTED)
    /// 184400                             TO DCL-TR-TYPE
    /// 184500     MOVE FUNCTION TRIM(WS-ROW-TR-DESC-IN (I-SELECTED))
    /// 184600                             TO DCL-TR-DESCRIPTION-TEXT
    /// 184700     COMPUTE DCL-TR-DESCRIPTION-LEN
    /// 184800      = FUNCTION LENGTH(WS-ROW-TR-DESC-IN (I-SELECTED))
    /// 184900
    /// 185000     EXEC SQL
    /// 185100          UPDATE CARDDEMO.TRANSACTION_TYPE
    /// 185200             SET TR_DESCRIPTION = :DCL-TR-DESCRIPTION
    /// 185300           WHERE TR_TYPE = :DCL-TR-TYPE
    /// 185400     END-EXEC
    /// 185500
    /// 185600     MOVE SQLCODE                             TO WS-DISP-SQLCODE
    /// 185700
    /// 185800     EVALUATE TRUE
    /// 185900         WHEN SQLCODE = ZERO
    /// 186000            EXEC CICS SYNCPOINT END-EXEC
    /// 186100            SET CA-UPDATE-SUCCEEDED           TO TRUE
    /// 186200            IF WS-NO-INFO-MESSAGE
    /// 186300               SET WS-INFORM-UPDATE-SUCCESS   TO TRUE
    /// 186400            END-IF
    /// 186500         WHEN SQLCODE = +100
    /// 186600            SET CA-UPDATE-REQUESTED           TO TRUE
    /// 186700            IF WS-RETURN-MSG-OFF
    /// 186800                MOVE 'Record not found. Deleted by others ? '
    /// 186900                                         TO WS-DB2-CURRENT-ACTION
    /// 187000                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 187100                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 187200            END-IF
    /// 187300            GO TO 9200-UPDATE-RECORD-EXIT
    /// 187400         WHEN SQLCODE = -911
    /// 187500            SET CA-UPDATE-REQUESTED           TO TRUE
    /// 187600            SET INPUT-ERROR                   TO TRUE
    /// 187700            IF WS-RETURN-MSG-OFF
    /// 187800                MOVE 'Deadlock. Someone else updating ?'
    /// 187900                                         TO WS-DB2-CURRENT-ACTION
    /// 188000                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 188100                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 188200            END-IF
    /// 188300            GO TO 9200-UPDATE-RECORD-EXIT
    /// 188400         WHEN SQLCODE < 0
    /// 188500            SET CA-UPDATE-REQUESTED           TO TRUE
    /// 188600            IF WS-RETURN-MSG-OFF
    /// 188700                MOVE 'Update failed with'
    /// 188800                                         TO WS-DB2-CURRENT-ACTION
    /// 188900                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 189000                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 189100            END-IF
    /// 189200            GO TO 9200-UPDATE-RECORD-EXIT
    /// 189300     END-EVALUATE
    /// 189400     .
    /// ```
    fn p9200_update_record(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let row = number(m.i_selected()) as usize;
        let typed = m.ws_row_tr_desc_in(row);
        let d = &mut self.s.dcltransaction_type;
        d.set_dcl_tr_type(m.ws_row_tr_code_in(row));
        d.set_dcl_tr_description_text(trim(typed));
        // The length of the item, not of what is in it.
        d.set_dcl_tr_description_len(&literal(typed.len() as i64));
        let code = self.cics.sql(
            "UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?",
            &[
                Host::varchar(d.dcl_tr_description()),
                Host::char(d.dcl_tr_type()),
            ],
            &mut [],
        );
        self.show_code(code);
        if code == 0 {
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
            self.s.ws_this_progcommarea.set_ws_ca_update_flag(b"\0");
            if unset(self.s.ws_misc_storage.ws_info_msg()) {
                self.inform(UPDATED);
            }
            return Ok(());
        }
        self.s.ws_this_progcommarea.set_ws_ca_update_flag(b"Y");
        match code {
            100 => self.failed(b"Record not found. Deleted by others ? "),
            -911 => {
                self.s.ws_misc_storage.set_ws_input_flag(b"1");
                self.failed(b"Deadlock. Someone else updating ?");
            }
            _ => self.failed(b"Update failed with"),
        }
        Ok(())
    }

    /// `9300-DELETE-RECORD` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1896-1936`).
    ///
    /// ```text
    /// 190000 9300-DELETE-RECORD.
    /// 190100
    /// 190200     MOVE WS-ROW-TR-CODE-IN (I-SELECTED)      TO  DCL-TR-TYPE
    /// 190300
    /// 190400     EXEC SQL
    /// 190500          DELETE FROM CARDDEMO.TRANSACTION_TYPE
    /// 190600           WHERE TR_TYPE = :DCL-TR-TYPE
    /// 190700     END-EXEC
    /// 190800
    /// 190900     MOVE SQLCODE                             TO WS-DISP-SQLCODE
    /// 191000
    /// 191100     EVALUATE TRUE
    /// 191200         WHEN SQLCODE = ZERO
    /// 191300            EXEC CICS SYNCPOINT END-EXEC
    /// 191400            SET CA-DELETE-SUCCEEDED           TO TRUE
    /// 191500            IF WS-NO-INFO-MESSAGE
    /// 191600               SET WS-INFORM-DELETE-SUCCESS   TO TRUE
    /// 191700            END-IF
    /// 191800         WHEN SQLCODE = -532
    /// 191900            SET CA-DELETE-REQUESTED           TO TRUE
    /// 192000
    /// 192100            IF WS-RETURN-MSG-OFF
    /// 192200                MOVE
    /// 192300                'Please delete associated child records first:'
    /// 192400                                         TO WS-DB2-CURRENT-ACTION
    /// 192500                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 192600                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 192700            END-IF
    /// 192800
    /// 192900            GO TO 9300-DELETE-RECORD-EXIT
    /// 193000         WHEN OTHER
    /// 193100            IF WS-RETURN-MSG-OFF
    /// 193200                MOVE
    /// 193300                'Delete failed with message:'
    /// 193400                                         TO WS-DB2-CURRENT-ACTION
    /// 193500                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 193600                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 193700            END-IF
    /// 193800            GO TO 9300-DELETE-RECORD-EXIT
    /// 193900     END-EVALUATE
    /// 194000     .
    /// ```
    fn p9300_delete_record(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let row = number(m.i_selected()) as usize;
        let d = &mut self.s.dcltransaction_type;
        d.set_dcl_tr_type(m.ws_row_tr_code_in(row));
        let code = self.cics.sql(
            "DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?",
            &[Host::char(d.dcl_tr_type())],
            &mut [],
        );
        self.show_code(code);
        match code {
            0 => {
                let resp = self.cics.syncpoint(false);
                self.cics.unhandled(resp)?;
                self.s.ws_this_progcommarea.set_ws_ca_delete_flag(b"\0");
                if unset(self.s.ws_misc_storage.ws_info_msg()) {
                    self.inform(DELETED);
                }
            }
            -532 => {
                self.s.ws_this_progcommarea.set_ws_ca_delete_flag(b"Y");
                self.failed(b"Please delete associated child records first:");
            }
            _ => self.failed(b"Delete failed with message:"),
        }
        Ok(())
    }

    /// `9400-OPEN-FORWARD-CURSOR` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1942-1964`).
    ///
    /// ```text
    /// 194600 9400-OPEN-FORWARD-CURSOR.
    /// 194700     EXEC SQL
    /// 194800          OPEN C-TR-TYPE-FORWARD
    /// 194900     END-EXEC
    /// 195000
    /// 195100     MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 195200
    /// 195300     EVALUATE TRUE
    /// 195400        WHEN SQLCODE = ZERO
    /// 195500           CONTINUE
    /// 195600        WHEN OTHER
    /// 195700*          This is some kind of error. Close Cursor
    /// 195800*          And exit
    /// 195900           SET WS-DB2-ERROR        TO TRUE
    /// 196000           IF WS-RETURN-MSG-OFF
    /// 196100                MOVE
    /// 196200                'C-TR-TYPE-FORWARD Open'
    /// 196300                                         TO WS-DB2-CURRENT-ACTION
    /// 196400                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 196500                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 196600           END-IF
    /// 196700      END-EVALUATE
    /// 196800      .
    /// ```
    fn p9400_open_forward_cursor(&mut self) -> Result<(), Leave> {
        let code = self.open(OPEN_FORWARD);
        if code != 0 {
            self.db2_failed(b"C-TR-TYPE-FORWARD Open");
        }
        Ok(())
    }

    /// `9450-CLOSE-FORWARD-CURSOR` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1970-1992`).
    ///
    /// ```text
    /// 197400 9450-CLOSE-FORWARD-CURSOR.
    /// 197500     EXEC SQL
    /// 197600          CLOSE C-TR-TYPE-FORWARD
    /// 197700     END-EXEC
    /// 197800
    /// 197900     MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 198000
    /// 198100     EVALUATE TRUE
    /// 198200        WHEN SQLCODE = ZERO
    /// 198300           CONTINUE
    /// 198400        WHEN OTHER
    /// 198500*          This is some kind of error. Close Cursor
    /// 198600*          And exit
    /// 198700           SET WS-DB2-ERROR        TO TRUE
    /// 198800           IF WS-RETURN-MSG-OFF
    /// 198900                MOVE
    /// 199000                'C-TR-TYPE-FORWARD close'
    /// 199100                                         TO WS-DB2-CURRENT-ACTION
    /// 199200                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 199300                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 199400           END-IF
    /// 199500      END-EVALUATE
    /// 199600      .
    /// ```
    fn p9450_close_forward_cursor(&mut self) -> Result<(), Leave> {
        let code = self.cics.sql("CLOSE C-TR-TYPE-FORWARD", &[], &mut []);
        self.show_code(code);
        if code != 0 {
            self.db2_failed(b"C-TR-TYPE-FORWARD close");
        }
        Ok(())
    }

    /// `9500-OPEN-BACKWARD-CURSOR` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:1997-2020`).
    ///
    /// ```text
    /// 200100 9500-OPEN-BACKWARD-CURSOR.
    /// 200200     EXEC SQL
    /// 200300          OPEN C-TR-TYPE-BACKWARD
    /// 200400     END-EXEC
    /// 200500
    /// 200600     MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 200700
    /// 200800     EVALUATE TRUE
    /// 200900        WHEN SQLCODE = ZERO
    /// 201000           CONTINUE
    /// 201100        WHEN OTHER
    /// 201200*          This is some kind of error. Close Cursor
    /// 201300*          And exit
    /// 201400           SET WS-DB2-ERROR        TO TRUE
    /// 201500           IF WS-RETURN-MSG-OFF
    /// 201600                MOVE
    /// 201700                'C-TR-TYPE-BACKWARD Open'
    /// 201800                                         TO WS-DB2-CURRENT-ACTION
    /// 201900                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 202000                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 202100           END-IF
    /// 202200*
    /// 202300      END-EVALUATE
    /// 202400      .
    /// ```
    fn p9500_open_backward_cursor(&mut self) -> Result<(), Leave> {
        let code = self.open(OPEN_BACKWARD);
        if code != 0 {
            self.db2_failed(b"C-TR-TYPE-BACKWARD Open");
        }
        Ok(())
    }

    /// `9550-CLOSE-BACK-CURSOR` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:2026-2048`).
    ///
    /// ```text
    /// 203000 9550-CLOSE-BACK-CURSOR.
    /// 203100     EXEC SQL
    /// 203200          CLOSE C-TR-TYPE-BACKWARD
    /// 203300     END-EXEC
    /// 203400
    /// 203500     MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 203600
    /// 203700     EVALUATE TRUE
    /// 203800        WHEN SQLCODE = ZERO
    /// 203900           CONTINUE
    /// 204000        WHEN OTHER
    /// 204100*          This is some kind of error. Close Cursor
    /// 204200*          And exit
    /// 204300           SET WS-DB2-ERROR        TO TRUE
    /// 204400           IF WS-RETURN-MSG-OFF
    /// 204500                MOVE
    /// 204600                'C-TR-TYPE-BACKWARD close'
    /// 204700                                         TO WS-DB2-CURRENT-ACTION
    /// 204800                PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 204900                   THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 205000           END-IF
    /// 205100      END-EVALUATE
    /// 205200      .
    /// ```
    fn p9550_close_back_cursor(&mut self) -> Result<(), Leave> {
        let code = self.cics.sql("CLOSE C-TR-TYPE-BACKWARD", &[], &mut []);
        self.show_code(code);
        if code != 0 {
            self.db2_failed(b"C-TR-TYPE-BACKWARD close");
        }
        Ok(())
    }

    /// `9998-PRIMING-QUERY` (`app-transaction-type-db2/cpy/CSDB2RPY.cpy:21-45`).
    ///
    /// ```text
    /// 177100 9998-PRIMING-QUERY.
    /// 177200
    /// 177300     EXEC SQL
    /// 177500          SELECT 1
    /// 177600            INTO :WS-DUMMY-DB2-INT
    /// 177700            FROM SYSIBM.SYSDUMMY1
    /// 177900            FETCH FIRST 1 ROW ONLY
    /// 178000     END-EXEC
    /// 178100
    /// 178200
    /// 178300     MOVE SQLCODE        TO WS-DISP-SQLCODE
    /// 178400
    /// 178500     EVALUATE TRUE
    /// 178600        WHEN SQLCODE = ZERO
    /// 178700           CONTINUE
    /// 178800        WHEN OTHER
    /// 178900*          This is some kind of error. Format message and exit
    /// 179000           SET WS-DB2-ERROR        TO TRUE
    /// 179100
    /// 179200           MOVE 'Db2 access failure. '
    /// 179300                                        TO WS-DB2-CURRENT-ACTION
    /// 179400           PERFORM 9999-FORMAT-DB2-MESSAGE
    /// 179500              THRU 9999-FORMAT-DB2-MESSAGE-EXIT
    /// 179600      END-EVALUATE
    /// 179700     .
    /// ```
    fn p9998_priming_query(&mut self) -> Result<(), Leave> {
        // WS-DUMMY-DB2-INT, S9(4) COMP-3: nothing reads it.
        let mut one = [0, 0, 0x0c];
        let code = self.cics.sql(
            "SELECT 1 FROM SYSIBM.SYSDUMMY1 FETCH FIRST 1 ROW ONLY",
            &[],
            &mut [Into::decimal(&mut one, 4, 0)],
        );
        self.show_code(code);
        if code != 0 {
            let m = &mut self.s.ws_misc_storage;
            m.set_ws_db2_processing_flag(b"1");
            m.set_ws_db2_current_action(b"Db2 access failure. ");
            self.p9999_format_db2_message();
        }
        Ok(())
    }

    /// `9999-FORMAT-DB2-MESSAGE` (`app-transaction-type-db2/cpy/CSDB2RPY.cpy:53-85`).
    ///
    /// ```text
    /// 205700 9999-FORMAT-DB2-MESSAGE.
    /// 205800
    ///            MOVE +72                 TO WS-DSNTIAC-LRECL
    /// 205900
    ///            CALL LIT-DSNTIAC  USING  DFHEIBLK,
    /// 206000                              DFHCOMMAREA,
    /// 206100                              SQLCA,
    /// 206200                              WS-DSNTIAC-FORMATTED,
    /// 206300                              WS-DSNTIAC-LRECL
    ///  06400     END-CALL
    /// 206401
    /// 206402     COMPUTE WS-DSNTIAC-ERR-CD = RETURN-CODE
    ///
    /// 206403
    /// 206410     IF WS-DSNTIAC-ERR-CD = ZEROES
    /// 206420        CONTINUE
    /// 206430     ELSE
    /// 206431        MOVE 'DSNTIAC CD: '       TO WS-DSNTIAC-ERR-MSG
    /// 206432        MOVE WS-DSNTIAC-ERROR     TO WS-DSNTIAC-FMTD-TEXT
    /// 206450     END-IF
    /// 206500
    /// 206600     STRING
    /// 206700          FUNCTION TRIM(WS-DB2-CURRENT-ACTION)
    /// 206800                   ' SQLCODE:'
    /// 206900                   WS-DISP-SQLCODE
    /// 207000                   ' '
    /// 207100*                  SQLERRM OF SQLCA
    /// 207200                   WS-DSNTIAC-FMTD-TEXT
    /// 207300          DELIMITED BY SIZE
    /// 207400     INTO WS-LONG-MSG
    /// 207500     END-STRING
    /// 207600     MOVE WS-LONG-MSG       TO WS-RETURN-MSG
    /// 207700     .
    /// ```
    fn p9999_format_db2_message(&mut self) {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_dsntiac_lrecl(&literal(72));
        // DSNTIAC reads a fullword where the halfword WS-DSNTIAC-LRECL is:
        // the length is wrong, whatever follows it, and the return code 8.
        let after = m.ws_dsntiac_error();
        let area = number(m.ws_dsntiac_mesg_len());
        let code = self.cics.dsntiac([0, 72, after[0], after[1]], area);
        m.set_ws_dsntiac_err_cd(&literal(code));
        if code != 0 {
            m.set_ws_dsntiac_err_msg(b"DSNTIAC CD: ");
            let error = m.ws_dsntiac_error().to_vec();
            m.set_ws_dsntiac_fmtd_text(&error);
        }
        let mut message = m.ws_long_msg().to_vec();
        string_into(
            &mut message,
            &[
                trim(m.ws_db2_current_action()),
                b" SQLCODE:",
                m.ws_disp_sqlcode(),
                b" ",
                m.ws_dsntiac_fmtd_text(),
            ],
        );
        m.set_ws_long_msg(&message);
        m.set_ws_return_msg(&message);
    }

    /// `YYYY-STORE-PFKEY` (`cpy/CSSTRPFY.cpy:17-79`).
    ///
    /// ```text
    ///        YYYY-STORE-PFKEY.
    ///       *****************************************************************
    ///       * Map AID to PFKey in COMMON Area
    ///       *****************************************************************
    ///            EVALUATE TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHENTER
    ///                SET CCARD-AID-ENTER TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHCLEAR
    ///                SET CCARD-AID-CLEAR TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPA1
    ///                SET CCARD-AID-PA1  TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPA2
    ///                SET CCARD-AID-PA2  TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF1
    ///                SET CCARD-AID-PFK01 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF2
    ///                SET CCARD-AID-PFK02 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF3
    ///                SET CCARD-AID-PFK03 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF4
    ///                SET CCARD-AID-PFK04 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF5
    ///                SET CCARD-AID-PFK05 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF6
    ///                SET CCARD-AID-PFK06 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF7
    ///                SET CCARD-AID-PFK07 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF8
    ///                SET CCARD-AID-PFK08 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF9
    ///                SET CCARD-AID-PFK09 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF10
    ///                SET CCARD-AID-PFK10 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF11
    ///                SET CCARD-AID-PFK11 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF12
    ///                SET CCARD-AID-PFK12 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF13
    ///                SET CCARD-AID-PFK01 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF14
    ///                SET CCARD-AID-PFK02 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF15
    ///                SET CCARD-AID-PFK03 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF16
    ///                SET CCARD-AID-PFK04 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF17
    ///                SET CCARD-AID-PFK05 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF18
    ///                SET CCARD-AID-PFK06 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF19
    ///                SET CCARD-AID-PFK07 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF20
    ///                SET CCARD-AID-PFK08 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF21
    ///                SET CCARD-AID-PFK09 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF22
    ///                SET CCARD-AID-PFK10 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF23
    ///                SET CCARD-AID-PFK11 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF24
    ///                SET CCARD-AID-PFK12 TO TRUE
    ///            END-EVALUATE
    ///            .
    /// ```
    fn yyyy_store_pfkey(&mut self) -> Result<(), Leave> {
        let key = match self.cics.eib.key() {
            "ENTER" => "ENTER",
            "CLEAR" => "CLEAR",
            "PA1" => "PA1",
            "PA2" => "PA2",
            "PF1" | "PF13" => "PFK01",
            "PF2" | "PF14" => "PFK02",
            "PF3" | "PF15" => "PFK03",
            "PF4" | "PF16" => "PFK04",
            "PF5" | "PF17" => "PFK05",
            "PF6" | "PF18" => "PFK06",
            "PF7" | "PF19" => "PFK07",
            "PF8" | "PF20" => "PFK08",
            "PF9" | "PF21" => "PFK09",
            "PF10" | "PF22" => "PFK10",
            "PF11" | "PF23" => "PFK11",
            "PF12" | "PF24" => "PFK12",
            _ => return Ok(()),
        };
        self.s.cc_work_areas.set_ccard_aid(key.as_bytes());
        Ok(())
    }

    /// `SEND-LONG-TEXT` (`app-transaction-type-db2/cbl/COTRTLIC.cbl:2085-2095`).
    ///
    /// ```text
    /// 208900 SEND-LONG-TEXT.
    /// 209000     EXEC CICS SEND TEXT
    /// 209100               FROM(WS-LONG-MSG)
    /// 209200               LENGTH(LENGTH OF WS-LONG-MSG)
    /// 209300               ERASE
    /// 209400               FREEKB
    /// 209500     END-EXEC
    /// 209600
    /// 209700     EXEC CICS RETURN
    /// 209800     END-EXEC
    /// 209900     .
    /// ```
    fn send_long_text(&mut self) -> Result<(), Leave> {
        let resp = self.cics.send_text(
            self.s.ws_misc_storage.ws_long_msg(),
            true,
            &["ERASE", "FREEKB"],
        );
        self.cics.unhandled(resp)?;
        self.cics.return_(None, &[])?;
        Err(Leave::Ended)
    }
}
