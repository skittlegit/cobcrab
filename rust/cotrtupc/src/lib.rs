//! COTRTUPC, an online (CICS) program, ported to Rust from
//! `app-transaction-type-db2/cbl/COTRTUPC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS and
//! EXEC SQL is a call on `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

pub use cobol_cics::{Abend, Cics, Leave};
use cobol_cics::{Host, Into};
use cobol_record::cobol_decimal::{move_alphanumeric, Decimal, Field, Pic, Store, Usage};
use cobol_record::functions::{numval, test_numval};
use cobol_record::runtime::{literal, string_into};
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ctrtupao::Ctrtupao;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;
use generated::storage::Storage;

// DFHBMSCA's attributes.
const DFHBMFSE: &[u8] = b"A";
const DFHBMDAR: &[u8] = b"<";
const DFHBMASB: &[u8] = b"8";
const DFHBMPRF: &[u8] = b"/";
const DFHRED: &[u8] = b"2";

// The condition names of WS-INFO-MSG.
const PROMPT_KEYS: &[u8] = b"Enter transaction type to be maintained";
const PROMPT_CREATE: &[u8] = b"Press F05 to add. F12 to cancel";
const PROMPT_DELETE: &[u8] = b"Delete this record ? Press F4 to confirm";
const DELETED: &[u8] = b"Delete successful.";
const PROMPT_CHANGES: &[u8] = b"Update transaction type details shown.";
const PROMPT_NEW: &[u8] = b"Enter new transaction type details.";
const PROMPT_CONFIRM: &[u8] = b"Changes validated.Press F5 to save";
const UPDATED: &[u8] = b"Changes committed to database";
const FAILURE: &[u8] = b"Changes unsuccessful";

// The condition names of WS-RETURN-MSG.
const INVALID_KEY: &[u8] = b"Invalid Key pressed.";
const INVALID_KEY_PRESSED: &[u8] = b"Invalid key pressed";
const NOT_FOUND: &[u8] = b"No record found for this key in database";
const NO_INPUT: &[u8] = b"No input received";
const NO_CHANGES: &[u8] = b"No change detected with respect to values fetched.";
const NOT_LOCKED: &[u8] = b"Could not lock record for update";
const CHANGED: &[u8] = b"Record changed by some one else. Please review";
const UPDATE_CANCELLED: &[u8] = b"Update was cancelled";
const UPDATE_FAILED: &[u8] = b"Update of record failed";
const DELETE_FAILED: &[u8] = b"Delete of record failed";
const DELETE_CANCELLED: &[u8] = b"Delete was cancelled";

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

/// What was typed: `*` or nothing is low-values.
fn typed(field: &[u8]) -> Vec<u8> {
    if is(field, b"*") || is(field, b"") {
        vec![0; field.len()]
    } else {
        trim(field).to_vec()
    }
}

fn low_values(item: &[u8]) -> bool {
    item.iter().all(|&b| b == 0)
}

/// LOW-VALUES or SPACES, not a mix of them.
fn unset(item: &[u8]) -> bool {
    low_values(item) || is(item, b"")
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COTRTUPC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-transaction-type-db2/cbl/COTRTUPC.cbl:344`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.p0000_main() {
            // HANDLE ABEND LABEL(ABEND-ROUTINE).
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_routine(),
            done => done,
        }
    }

    /// Change CTRTUPAO, a view of CTRTUPAI's bytes.
    fn out(&mut self, change: impl FnOnce(&mut Ctrtupao)) {
        let mut view = self.s.ctrtupao();
        change(&mut view);
        self.s.set_ctrtupao(&view);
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

    fn called_by_menu_or_list(&self) -> bool {
        let from = self.s.carddemo_commarea.cdemo_from_program();
        let lit = &self.s.ws_literals;
        from == lit.lit_adminpgm() || from == lit.lit_listtpgm()
    }

    fn key(&self, aid: &[u8]) -> bool {
        self.s.cc_work_areas.ccard_aid() == aid
    }

    /// TTUP-CHANGE-ACTION, whose condition names are its values.
    fn action(&self) -> u8 {
        self.s.ws_this_progcommarea.ttup_change_action()[0]
    }

    fn set_action(&mut self, action: u8) {
        self.s
            .ws_this_progcommarea
            .set_ttup_change_action(&[action]);
    }

    /// TTUP-DETAILS-NOT-FETCHED.
    fn not_fetched(&self) -> bool {
        matches!(self.action(), 0 | b' ')
    }

    fn old_details(&self) -> &[u8] {
        self.s.ws_this_progcommarea.ttup_old_details()
    }

    /// `FUNCTION TRIM(TRTYPCDI) = TTUP-NEW-TTYP-TYPE`.
    fn same_type_again(&self) -> bool {
        let new = self.s.ws_this_progcommarea.ttup_new_ttyp_type();
        is(trim(self.s.ctrtupai.trtypcdi()), new)
    }

    /// WS-RETURN-MSG is `message`; nothing is WS-RETURN-MSG-OFF.
    fn says(&self, message: &[u8]) -> bool {
        is(self.s.ws_misc_storage.ws_return_msg(), message)
    }

    fn say(&mut self, parts: &[&[u8]]) {
        self.s.ws_misc_storage.set_ws_return_msg(&parts.concat());
    }

    fn message_if_off(&mut self, parts: &[&[u8]]) {
        if self.says(b"") {
            self.say(parts);
        }
    }

    /// WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH).
    fn edited(&self) -> Vec<u8> {
        let m = &self.s.ws_misc_storage;
        let length = m.ws_edit_alphanum_length().expect("a length");
        let length: usize = length.to_string().parse().expect("50 or 2");
        m.ws_edit_alphanum_only()[..length].to_vec()
    }

    /// The edited field is wrong: how, and what the message says of it.
    fn wrong(&mut self, flag: &[u8], why: &[u8]) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_input_flag(b"1");
        m.set_ws_edit_alphanum_only_flags(flag);
        let name = trim(m.ws_edit_variable_name()).to_vec();
        self.message_if_off(&[&name, why]);
        Ok(())
    }

    /// `MOVE SQLCODE TO WS-DISP-SQLCODE`.
    fn show_code(&mut self, code: i32) {
        self.s.ws_misc_storage.edit_ws_disp_sqlcode(&literal(code));
    }

    /// STRING what failed, the SQLCODE and SQLERRM, `times` over, INTO
    /// WS-RETURN-MSG, which keeps what it had after them.
    fn sql_message(&mut self, what: &[&[u8]], times: usize) {
        let errm = self.cics.sqlca().errm();
        let m = &mut self.s.ws_misc_storage;
        let mut parts = what.to_vec();
        parts.extend([m.ws_disp_sqlcode(), b":"]);
        parts.extend(std::iter::repeat_n(errm, times));
        let mut message = m.ws_return_msg().to_vec();
        string_into(&mut message, &parts);
        m.set_ws_return_msg(&message);
    }

    /// PF3: to the program that called this one, or the admin menu.
    fn leave(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_literals;
        let c = &mut self.s.carddemo_commarea;
        let tranid = if unset(c.cdemo_from_tranid()) {
            lit.lit_admintranid().to_vec()
        } else {
            c.cdemo_from_tranid().to_vec()
        };
        c.set_cdemo_to_tranid(&tranid);
        let program = if unset(c.cdemo_from_program()) {
            lit.lit_adminpgm().to_vec()
        } else {
            c.cdemo_from_program().to_vec()
        };
        c.set_cdemo_to_program(&program);
        c.set_cdemo_from_tranid(lit.lit_thistranid());
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_user_type(b"A");
        c.set_cdemo_pgm_context(&literal(0));
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        c.set_cdemo_last_map(lit.lit_thismap());
        let resp = self.cics.syncpoint(false);
        self.cics.unhandled(resp)?;
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `0000-MAIN` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:345-557`).
    ///
    /// ```text
    /// 034500 0000-MAIN.
    /// 034600
    /// 034700
    /// 034800     EXEC CICS HANDLE ABEND
    /// 034900               LABEL(ABEND-ROUTINE)
    /// 035000     END-EXEC
    /// 035100
    /// 035200     INITIALIZE CC-WORK-AREA
    /// 035300                WS-MISC-STORAGE
    /// 035400                WS-COMMAREA
    /// 035500*****************************************************************
    /// 035600* Store our context
    /// 035700*****************************************************************
    /// 035800     MOVE LIT-THISTRANID       TO WS-TRANID
    /// 035900*****************************************************************
    /// 036000* Ensure error message is cleared                               *
    /// 036100*****************************************************************
    /// 036200     SET WS-RETURN-MSG-OFF  TO TRUE
    /// 036300*****************************************************************
    /// 036400* Store passed data if  any                *
    /// 036500*****************************************************************
    /// 036600     IF EIBCALEN IS EQUAL TO 0
    /// 036700         OR (CDEMO-FROM-PROGRAM = LIT-ADMINPGM
    /// 036800         AND NOT CDEMO-PGM-REENTER)
    /// 036900         OR (CDEMO-FROM-PROGRAM = LIT-LISTTPGM
    /// 037000         AND NOT CDEMO-PGM-REENTER)
    /// 037100        INITIALIZE CARDDEMO-COMMAREA
    /// 037200                   WS-THIS-PROGCOMMAREA
    /// 037300        SET CDEMO-PGM-ENTER TO TRUE
    /// 037400        SET TTUP-DETAILS-NOT-FETCHED TO TRUE
    /// 037500     ELSE
    /// 037600        MOVE DFHCOMMAREA (1:LENGTH OF CARDDEMO-COMMAREA)  TO
    /// 037700                          CARDDEMO-COMMAREA
    /// 037800        MOVE DFHCOMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    /// 037900                         LENGTH OF WS-THIS-PROGCOMMAREA ) TO
    /// 038000                          WS-THIS-PROGCOMMAREA
    /// 038100     END-IF
    /// 038200*****************************************************************
    /// 038300* Store the Mapped PF Key
    /// 038400* Remap PFkeys as needed.
    /// 038500*****************************************************************
    /// 038600     PERFORM YYYY-STORE-PFKEY
    /// 038700        THRU YYYY-STORE-PFKEY-EXIT
    /// 038800
    /// 038900*****************************************************************
    /// 039000* Check the AID to see if its valid at this point               *
    /// 039100* Change the key to some valid value if possible
    /// 039200* F3 - Exit
    /// 039300* Enter show screen again
    /// 039400* F4 - Delete
    /// 039500* F5 - Save
    /// 039600* F12 - Cancel
    /// 039700*****************************************************************
    /// 039800     SET PFK-INVALID TO TRUE
    /// 039900
    /// 040000     PERFORM 0001-CHECK-PFKEYS
    /// 040100        THRU 0001-CHECK-PFKEYS-EXIT
    /// 040200*****************************************************************
    /// 040300*       Simulate initial entry if the following flags are set
    /// 040400*****************************************************************
    /// 040500     EVALUATE TRUE
    /// 040600        WHEN CCARD-AID-PFK12
    /// 040700         AND (TTUP-SHOW-DETAILS
    /// 040800          OR  TTUP-CREATE-NEW-RECORD
    /// 040900          OR  TTUP-DETAILS-NOT-FOUND)
    /// 041000        WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 041100        WHEN TTUP-CHANGES-FAILED
    /// 041200        WHEN TTUP-CHANGES-BACKED-OUT
    /// 041300         AND  (TTUP-OLD-DETAILS EQUAL LOW-VALUES
    /// 041400          OR   TTUP-OLD-DETAILS EQUAL SPACES)
    /// 041500        WHEN TTUP-DELETE-DONE
    /// 041600        WHEN TTUP-DELETE-FAILED
    /// 041700             SET CDEMO-PGM-ENTER          TO TRUE
    /// 041800             SET TTUP-DETAILS-NOT-FETCHED TO TRUE
    /// 041900     END-EVALUATE
    /// 042000*****************************************************************
    /// 042100* Decide what to do based on PF KEY PRESSED AND CONTEXT
    /// 042200*****************************************************************
    /// 042300     EVALUATE TRUE
    /// 042400******************************************************************
    /// 042500*       USER PRESSES PF03 TO EXIT
    /// 042600*  OR   USER IS DONE WITH UPDATE
    /// 042700*            XCTL TO CALLING PROGRAM OR MAIN MENU
    /// 042800******************************************************************
    /// 042900        WHEN CCARD-AID-PFK03
    /// 043000
    /// 043100             IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    /// 043200             OR CDEMO-FROM-TRANID    EQUAL SPACES
    /// 043300                MOVE LIT-ADMINTRANID   TO CDEMO-TO-TRANID
    /// 043400             ELSE
    /// 043500                MOVE CDEMO-FROM-TRANID TO CDEMO-TO-TRANID
    /// 043600             END-IF
    /// 043700
    /// 043800             IF CDEMO-FROM-PROGRAM   EQUAL LOW-VALUES
    /// 043900             OR CDEMO-FROM-PROGRAM   EQUAL SPACES
    /// 044000                MOVE LIT-ADMINPGM     TO CDEMO-TO-PROGRAM
    /// 044100             ELSE
    /// 044200                MOVE CDEMO-FROM-PROGRAM TO CDEMO-TO-PROGRAM
    /// 044300             END-IF
    /// 044400
    /// 044500             MOVE LIT-THISTRANID     TO CDEMO-FROM-TRANID
    /// 044600             MOVE LIT-THISPGM        TO CDEMO-FROM-PROGRAM
    /// 044700
    /// 044800             SET  CDEMO-USRTYP-ADMIN TO TRUE
    /// 044900             SET  CDEMO-PGM-ENTER    TO TRUE
    /// 045000             MOVE LIT-THISMAPSET     TO CDEMO-LAST-MAPSET
    /// 045100             MOVE LIT-THISMAP        TO CDEMO-LAST-MAP
    /// 045200
    /// 045300             EXEC CICS
    /// 045400                  SYNCPOINT
    /// 045500             END-EXEC
    /// 045600
    /// 045700             EXEC CICS XCTL
    /// 045800                  PROGRAM (CDEMO-TO-PROGRAM)
    /// 045900                  COMMAREA(CARDDEMO-COMMAREA)
    /// 046000             END-EXEC
    /// 046100******************************************************************
    /// 046200*       CLEAR SCREEN, CLEAR SAVED CONTEXT
    /// 046300*       ASK USER FOR SEARCH KEYS
    /// 046400******************************************************************
    /// 046500        WHEN NOT CDEMO-PGM-REENTER
    /// 046600         AND CDEMO-FROM-PROGRAM   EQUAL LIT-ADMINPGM
    /// 046700        WHEN NOT CDEMO-PGM-REENTER
    /// 046800         AND CDEMO-FROM-PROGRAM   EQUAL LIT-LISTTPGM
    /// 046900        WHEN CDEMO-PGM-ENTER
    /// 047000         AND TTUP-DETAILS-NOT-FETCHED
    /// 047100             INITIALIZE WS-THIS-PROGCOMMAREA
    /// 047200                        WS-MISC-STORAGE
    /// 047300                        CDEMO-ACCT-ID
    /// 047400             PERFORM 3000-SEND-MAP THRU
    /// 047500                     3000-SEND-MAP-EXIT
    /// 047600             SET CDEMO-PGM-REENTER        TO TRUE
    /// 047700             SET TTUP-DETAILS-NOT-FETCHED TO TRUE
    /// 047800             GO TO COMMON-RETURN
    /// 047900******************************************************************
    /// 048000*       USER PRESSED F04 AFTER BEING ASKED TO VERIFY DELETE
    /// 048100******************************************************************
    /// 048200        WHEN CCARD-AID-PFK04
    /// 048300         AND TTUP-CONFIRM-DELETE
    /// 048400             SET TTUP-START-DELETE                TO TRUE
    /// 048500             PERFORM 9800-DELETE-PROCESSING
    /// 048600                THRU 9800-DELETE-PROCESSING-EXIT
    /// 048700             PERFORM 3000-SEND-MAP THRU
    /// 048800                     3000-SEND-MAP-EXIT
    /// 048900             GO TO COMMON-RETURN
    /// 049000******************************************************************
    /// 049100*       USER PRESSED F04.ASK FOR DELETE CONFIRMATION
    /// 049200******************************************************************
    /// 049300        WHEN CCARD-AID-PFK04
    /// 049400         AND TTUP-SHOW-DETAILS
    /// 049500             SET TTUP-CONFIRM-DELETE              TO TRUE
    /// 049600             PERFORM 3000-SEND-MAP THRU
    /// 049700                     3000-SEND-MAP-EXIT
    /// 049800             GO TO COMMON-RETURN
    /// 049900******************************************************************
    /// 050000*       USER PRESSED F05. WHEN NO RECORD WAS FOUND.
    /// 050100*       ASK TO CONFIRM NEW RECORD CREATION
    /// 050200******************************************************************
    /// 050300        WHEN CCARD-AID-PFK05
    /// 050400         AND TTUP-DETAILS-NOT-FOUND
    /// 050500            SET TTUP-CREATE-NEW-RECORD TO TRUE
    /// 050600             PERFORM 3000-SEND-MAP THRU
    /// 050700                     3000-SEND-MAP-EXIT
    /// 050800             GO TO COMMON-RETURN
    /// 050900******************************************************************
    /// 051000*       USER PRESSED F05 AND CONFIRMED THAT CHANGES CAN BE SAVED
    /// 051100*       EDITS HAVE PASSED
    /// 051200*       SO SAVE THE CHANGES
    /// 051300******************************************************************
    /// 051400        WHEN CCARD-AID-PFK05
    /// 051500         AND TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 051600           PERFORM 9600-WRITE-PROCESSING
    /// 051700              THRU 9600-WRITE-PROCESSING-EXIT
    /// 051800             PERFORM 3000-SEND-MAP
    /// 051900                THRU 3000-SEND-MAP-EXIT
    /// 052000             GO TO COMMON-RETURN
    /// 052100******************************************************************
    /// 052200*       USER PRESSED F12. CANCEL THE ACTION
    /// 052300******************************************************************
    /// 052400         WHEN CCARD-AID-PFK12
    /// 052500         AND (TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 052600          OR  TTUP-CONFIRM-DELETE
    /// 052700          OR  TTUP-SHOW-DETAILS)
    /// 052800             SET FOUND-TRANTYPE-IN-TABLE  TO TRUE
    /// 052900             PERFORM 2000-DECIDE-ACTION
    /// 053000                THRU 2000-DECIDE-ACTION-EXIT
    /// 053100             PERFORM 3000-SEND-MAP
    /// 053200                THRU 3000-SEND-MAP-EXIT
    /// 053300             GO TO COMMON-RETURN
    /// 053400******************************************************************
    /// 053500*       CHECK THE USER INPUTS
    /// 053600*       DECIDE WHAT TO DO
    /// 053700*       PRESENT NEXT STEPS TO USER
    /// 053800******************************************************************
    /// 053900        WHEN WS-INVALID-KEY-PRESSED
    /// 054000             PERFORM 3000-SEND-MAP
    /// 054100                THRU 3000-SEND-MAP-EXIT
    /// 054200             GO TO COMMON-RETURN
    /// 054300******************************************************************
    /// 054400*       CHECK THE USER INPUTS
    /// 054500*       DECIDE WHAT TO DO
    /// 054600*       PRESENT NEXT STEPS TO USER
    /// 054700******************************************************************
    /// 054800        WHEN OTHER
    /// 054900             PERFORM 1000-PROCESS-INPUTS
    /// 055000                THRU 1000-PROCESS-INPUTS-EXIT
    /// 055100             PERFORM 2000-DECIDE-ACTION
    /// 055200                THRU 2000-DECIDE-ACTION-EXIT
    /// 055300             PERFORM 3000-SEND-MAP
    /// 055400                THRU 3000-SEND-MAP-EXIT
    /// 055500             GO TO COMMON-RETURN
    /// 055600     END-EVALUATE
    /// 055700     .
    /// ```
    fn p0000_main(&mut self) -> Result<(), Leave> {
        self.cics.handle("ABEND LABEL");
        // CC-WORK-AREA is all of CC-WORK-AREAS.
        self.s.cc_work_areas.initialize();
        self.s.ws_misc_storage.initialize();
        self.s.ws_commarea.initialize();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_tranid(self.s.ws_literals.lit_thistranid());
        m.set_ws_return_msg(b" ");

        if self.cics.eib.calen() == 0 || (self.called_by_menu_or_list() && self.context() != 1) {
            self.s.carddemo_commarea.initialize();
            self.s.ws_this_progcommarea.initialize();
            self.set_context(0);
            self.set_action(0);
        } else {
            let first = self.passed(0, CarddemoCommarea::LEN);
            let second = self.passed(CarddemoCommarea::LEN, WsThisProgcommarea::LEN);
            self.s.carddemo_commarea.set_carddemo_commarea(&first);
            self.s
                .ws_this_progcommarea
                .set_ws_this_progcommarea(&second);
        }
        self.yyyy_store_pfkey()?;
        self.s.ws_misc_storage.set_ws_pfk_flag(b"1");
        self.p0001_check_pfkeys()?;

        let backed_out = self.action() == b'B' && unset(self.old_details());
        let ended = matches!(self.action(), b'C' | b'L' | b'F' | b'7' | b'6');
        if (self.key(b"PFK12") && matches!(self.action(), b'S' | b'R' | b'X'))
            || ended
            || backed_out
        {
            self.set_context(0);
            self.set_action(0);
        }

        if self.key(b"PFK03") {
            return self.leave();
        }
        let first = self.context() != 1 && self.called_by_menu_or_list();
        if first || (self.context() == 0 && self.not_fetched()) {
            self.s.ws_this_progcommarea.initialize();
            self.s.ws_misc_storage.initialize();
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            self.p3000_send_map()?;
            self.set_context(1);
            self.set_action(0);
        } else if self.key(b"PFK04") && self.action() == b'9' {
            self.set_action(b'8');
            self.p9800_delete_processing()?;
            self.p3000_send_map()?;
        } else if self.key(b"PFK04") && self.action() == b'S' {
            self.set_action(b'9');
            self.p3000_send_map()?;
        } else if self.key(b"PFK05") && self.action() == b'X' {
            self.set_action(b'R');
            self.p3000_send_map()?;
        } else if self.key(b"PFK05") && self.action() == b'N' {
            self.p9600_write_processing()?;
            self.p3000_send_map()?;
        } else if self.key(b"PFK12") && matches!(self.action(), b'N' | b'9' | b'S') {
            self.s
                .ws_misc_storage
                .set_ws_trantype_master_read_flag(b"1");
            self.p2000_decide_action()?;
            self.p3000_send_map()?;
        } else if self.says(INVALID_KEY_PRESSED) {
            self.p3000_send_map()?;
        } else {
            self.p1000_process_inputs()?;
            self.p2000_decide_action()?;
            self.p3000_send_map()?;
        }
        self.common_return()
    }

    /// `COMMON-RETURN` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:559-572`).
    ///
    /// ```text
    /// 055900 COMMON-RETURN.
    /// 056000     MOVE WS-RETURN-MSG     TO CCARD-ERROR-MSG
    /// 056100
    /// 056200     MOVE  CARDDEMO-COMMAREA    TO WS-COMMAREA
    /// 056300     MOVE  WS-THIS-PROGCOMMAREA TO
    /// 056400            WS-COMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    /// 056500                         LENGTH OF WS-THIS-PROGCOMMAREA )
    /// 056600
    /// 056700     EXEC CICS RETURN
    /// 056800          TRANSID (LIT-THISTRANID)
    /// 056900          COMMAREA (WS-COMMAREA)
    /// 057000          LENGTH(LENGTH OF WS-COMMAREA)
    /// 057100     END-EXEC
    /// 057200     .
    /// ```
    fn common_return(&mut self) -> Result<(), Leave> {
        let error = self.s.ws_misc_storage.ws_return_msg();
        self.s.cc_work_areas.set_ccard_error_msg(error);
        let mut area = self.s.carddemo_commarea.as_bytes().to_vec();
        area.extend_from_slice(self.s.ws_this_progcommarea.as_bytes());
        self.s.ws_commarea.set_ws_commarea(&area);
        self.cics.return_(
            Some(self.s.ws_literals.lit_thistranid()),
            self.s.ws_commarea.as_bytes(),
        )?;
        Err(Leave::Ended)
    }

    /// `0001-CHECK-PFKEYS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:577-618`).
    ///
    /// ```text
    /// 057700 0001-CHECK-PFKEYS.
    /// 057800
    /// 057900*    Should mirror logic in PFKey attribut para
    /// 058000*    3391-PFKEY-ATTRS
    /// 058100
    /// 058200     IF (CCARD-AID-PFK03)
    /// 058300     OR (CCARD-AID-ENTER AND NOT TTUP-CONFIRM-DELETE)
    /// 058400     OR (CCARD-AID-PFK04 AND (TTUP-SHOW-DETAILS
    /// 058500                        OR   TTUP-CONFIRM-DELETE )
    /// 058600        )
    /// 058700
    /// 058800     OR (CCARD-AID-PFK05 AND (
    /// 058900                             TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 059000                        OR   TTUP-DETAILS-NOT-FOUND
    /// 059100                        OR   TTUP-DELETE-IN-PROGRESS
    /// 059200                             )
    /// 059300        )
    /// 059400     OR (CCARD-AID-PFK12 AND (
    /// 059500                             TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 059600                        OR   TTUP-SHOW-DETAILS
    /// 059700                        OR   TTUP-DETAILS-NOT-FOUND
    /// 059800                        OR   TTUP-CONFIRM-DELETE
    /// 059900                        OR   TTUP-CREATE-NEW-RECORD
    /// 060000                             )
    /// 060100       )
    /// 060200        SET PFK-VALID                  TO TRUE
    /// 060300     ELSE
    /// 060400        SET PFK-INVALID                TO TRUE
    /// 060500        IF WS-RETURN-MSG-OFF
    /// 060600           SET WS-INVALID-KEY-PRESSED  TO TRUE
    /// 060700        END-IF
    /// 060800     END-IF
    /// 060900
    /// 061000
    /// 061100*    IF PFK-INVALID
    /// 061200*      SET WS-INVALID-KEY  TO TRUE
    /// 061300*      SET CCARD-AID-ENTER TO TRUE
    /// 061400*    ELSE
    /// 061500*      CONTINUE
    /// 061600*    END-IF
    /// 061700
    /// 061800     .
    /// ```
    fn p0001_check_pfkeys(&mut self) -> Result<(), Leave> {
        let action = self.action();
        let valid = match self.s.cc_work_areas.ccard_aid() {
            b"PFK03" => true,
            b"ENTER" => action != b'9',
            b"PFK04" => matches!(action, b'S' | b'9'),
            b"PFK05" => matches!(action, b'N' | b'X' | b'9' | b'8' | b'7' | b'6'),
            b"PFK12" => matches!(action, b'N' | b'S' | b'X' | b'9' | b'R'),
            _ => false,
        };
        let flag = if valid { b"0" } else { b"1" };
        self.s.ws_misc_storage.set_ws_pfk_flag(flag);
        if !valid {
            self.message_if_off(&[INVALID_KEY_PRESSED]);
        }
        Ok(())
    }

    /// `1000-PROCESS-INPUTS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:625-637`).
    ///
    /// ```text
    /// 062500 1000-PROCESS-INPUTS.
    /// 062600     PERFORM 1100-RECEIVE-MAP
    /// 062700        THRU 1100-RECEIVE-MAP-EXIT
    /// 062800     PERFORM 1150-STORE-MAP-IN-NEW
    /// 062900        THRU 1150-STORE-MAP-IN-NEW-EXIT
    /// 063000     PERFORM 1200-EDIT-MAP-INPUTS
    /// 063100        THRU 1200-EDIT-MAP-INPUTS-EXIT
    /// 063200     MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG
    /// 063300     MOVE LIT-THISPGM    TO CCARD-NEXT-PROG
    /// 063400     MOVE LIT-THISMAPSET TO CCARD-NEXT-MAPSET
    /// 063500     MOVE LIT-THISMAP    TO CCARD-NEXT-MAP
    /// 063600     .
    /// 063700*
    /// ```
    fn p1000_process_inputs(&mut self) -> Result<(), Leave> {
        self.p1100_receive_map()?;
        self.p1150_store_map_in_new()?;
        self.p1200_edit_map_inputs()?;
        let lit = &self.s.ws_literals;
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_error_msg(self.s.ws_misc_storage.ws_return_msg());
        w.set_ccard_next_prog(lit.lit_thispgm());
        w.set_ccard_next_mapset(lit.lit_thismapset());
        w.set_ccard_next_map(lit.lit_thismap());
        Ok(())
    }

    /// `1100-RECEIVE-MAP` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:641-648`).
    ///
    /// ```text
    /// 064100 1100-RECEIVE-MAP.
    /// 064200     EXEC CICS RECEIVE MAP(LIT-THISMAP)
    /// 064300               MAPSET(LIT-THISMAPSET)
    /// 064400               INTO(CTRTUPAI)
    /// 064500               RESP(WS-RESP-CD)
    /// 064600               RESP2(WS-REAS-CD)
    /// 064700     END-EXEC
    /// 064800     .
    /// ```
    fn p1100_receive_map(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_literals.lit_thismap(),
            self.s.ws_literals.lit_thismapset(),
            self.s.ctrtupai.as_bytes_mut(),
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        self.s.ws_misc_storage.set_ws_reas_cd(&literal(0));
        Ok(())
    }

    /// `1150-STORE-MAP-IN-NEW` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:652-685`).
    ///
    /// ```text
    /// 065200 1150-STORE-MAP-IN-NEW.
    /// 065300
    /// 065400     IF  TTUP-DETAILS-NOT-FOUND
    /// 065500     AND NOT CCARD-AID-PFK05
    /// 065600     AND FUNCTION TRIM(TRTYPCDI OF CTRTUPAI)
    /// 065700           = TTUP-NEW-TTYP-TYPE
    /// 065800         GO TO 1150-STORE-MAP-IN-NEW-EXIT
    /// 065900     ELSE
    /// 066000         CONTINUE
    /// 066100     END-IF
    /// 066200
    /// 066300     INITIALIZE TTUP-NEW-DETAILS
    /// 066400******************************************************************
    /// 066500*    Transaction Type
    /// 066600******************************************************************
    /// 066700     IF  TRTYPCDI OF CTRTUPAI = '*'
    /// 066800     OR  TRTYPCDI OF CTRTUPAI = SPACES
    /// 066900         MOVE LOW-VALUES           TO TTUP-NEW-TTYP-TYPE
    /// 067000     ELSE
    /// 067100         MOVE FUNCTION TRIM(TRTYPCDI OF CTRTUPAI)
    /// 067200                                   TO TTUP-NEW-TTYP-TYPE
    /// 067300     END-IF
    /// 067400
    /// 067500******************************************************************
    /// 067600*    Transaction Desc
    /// 067700******************************************************************
    /// 067800     IF  TRTYDSCI OF CTRTUPAI = '*'
    /// 067900     OR  TRTYDSCI OF CTRTUPAI = SPACES
    /// 068000         MOVE LOW-VALUES           TO TTUP-NEW-TTYP-TYPE-DESC
    /// 068100     ELSE
    /// 068200         MOVE FUNCTION TRIM(TRTYDSCI OF CTRTUPAI)
    /// 068300                                   TO TTUP-NEW-TTYP-TYPE-DESC
    /// 068400     END-IF
    /// 068500     .
    /// ```
    fn p1150_store_map_in_new(&mut self) -> Result<(), Leave> {
        let same = self.same_type_again();
        if self.action() == b'X' && !self.key(b"PFK05") && same {
            return Ok(());
        }
        let i = &self.s.ctrtupai;
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ttup_new_ttyp_type(&typed(i.trtypcdi()));
        p.set_ttup_new_ttyp_type_desc(&typed(i.trtydsci()));
        Ok(())
    }

    /// `1200-EDIT-MAP-INPUTS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:689-777`).
    ///
    /// ```text
    /// 068900 1200-EDIT-MAP-INPUTS.
    /// 069000     SET INPUT-OK                  TO TRUE
    /// 069100******************************************************************
    /// 069200*    VALIDATE THE SEARCH KEYS
    /// 069300******************************************************************
    /// 069400*    The key  was not in database. User sent the same key. So
    /// 069500*    dont edit again. Set tran filter to valid and skip
    /// 069600*    rest of edits
    /// 069700*
    /// 069800     IF  TTUP-DETAILS-NOT-FOUND
    /// 069900     AND FUNCTION TRIM(TRTYPCDI OF CTRTUPAI)
    /// 070000           = TTUP-NEW-TTYP-TYPE
    /// 070100         IF CCARD-AID-PFK05
    /// 070200            CONTINUE
    /// 070300         ELSE
    /// 070400            SET TTUP-DETAILS-NOT-FETCHED    TO TRUE
    /// 070500         END-IF
    /// 070600         SET FLG-TRANFILTER-ISVALID         TO TRUE
    /// 070700         GO TO 1200-EDIT-MAP-INPUTS-EXIT
    /// 070800     ELSE
    /// 070900         CONTINUE
    /// 071000     END-IF
    /// 071100
    /// 071200     IF  TTUP-CREATE-NEW-RECORD
    /// 071300     OR  TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 071400         CONTINUE
    /// 071500     ELSE
    /// 071600         PERFORM 1210-EDIT-TRANTYPE
    /// 071700            THRU 1210-EDIT-TRANTYPE-EXIT
    /// 071800
    /// 071900*        IF THE SEARCH CONDITIONS HAVE PROBLEMS FLAG THEM
    /// 072000         IF  FLG-TRANFILTER-BLANK
    /// 072100             IF WS-RETURN-MSG-OFF
    /// 072200                SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE
    /// 072300             END-IF
    /// 072400             SET TTUP-DETAILS-NOT-FETCHED       TO TRUE
    /// 072500             GO TO 1200-EDIT-MAP-INPUTS-EXIT
    /// 072600         END-IF
    /// 072700
    /// 072800         IF  FLG-TRANFILTER-NOT-OK
    /// 072900             SET TTUP-INVALID-SEARCH-KEYS       TO TRUE
    /// 073000             SET TTUP-DETAILS-NOT-FETCHED       TO TRUE
    /// 073100             GO TO 1200-EDIT-MAP-INPUTS-EXIT
    /// 073200         END-IF
    /// 073300
    /// 073400         IF TTUP-DETAILS-NOT-FETCHED
    /// 073500            GO TO 1200-EDIT-MAP-INPUTS-EXIT
    /// 073600         END-IF
    /// 073700     END-IF
    /// 073800******************************************************************
    /// 073900*    SEARCH KEYS ALREADY VALIDATED. CHECK OTHER INPUTS
    /// 074000******************************************************************
    /// 074100     SET FLG-TRANFILTER-ISVALID    TO TRUE
    /// 074200*
    /// 074300     PERFORM 1205-COMPARE-OLD-NEW
    /// 074400        THRU 1205-COMPARE-OLD-NEW-EXIT
    /// 074500
    /// 074600     IF  NO-CHANGES-FOUND
    /// 074700     OR  TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 074800     OR  TTUP-CHANGES-OKAYED-AND-DONE
    /// 074900         MOVE LOW-VALUES           TO WS-NON-KEY-FLAGS
    /// 075000         GO TO 1200-EDIT-MAP-INPUTS-EXIT
    /// 075100     END-IF
    /// 075200
    /// 075300     SET TTUP-CHANGES-NOT-OK       TO TRUE
    /// 075400
    /// 075500******************************************************************
    /// 075600*    Edit Description
    /// 075700******************************************************************
    /// 075800     MOVE 'Transaction Desc'       TO WS-EDIT-VARIABLE-NAME
    /// 075900     MOVE TTUP-NEW-TTYP-TYPE-DESC  TO WS-EDIT-ALPHANUM-ONLY
    /// 076000     MOVE 50                       TO WS-EDIT-ALPHANUM-LENGTH
    /// 076100     PERFORM 1230-EDIT-ALPHANUM-REQD
    /// 076200        THRU 1230-EDIT-ALPHANUM-REQD-EXIT
    /// 076300     MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    /// 076400                                   TO WS-EDIT-DESC-FLAGS
    /// 076500
    /// 076600*    Cross field edits begin here
    /// 076700*
    /// 076800*       No cross edits in this program so far
    /// 076900
    /// 077000*    Set green light for confirmation if no errors found
    /// 077100
    /// 077200     IF INPUT-ERROR
    /// 077300        CONTINUE
    /// 077400     ELSE
    /// 077500        SET TTUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    /// 077600     END-IF
    /// 077700     .
    /// ```
    fn p1200_edit_map_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        if self.action() == b'X' && self.same_type_again() {
            if !self.key(b"PFK05") {
                self.set_action(0);
            }
            self.s.ws_misc_storage.set_ws_edit_ttyp_flag(b"\0");
            return Ok(());
        }
        if !matches!(self.action(), b'R' | b'N') {
            self.p1210_edit_trantype()?;
            match self.s.ws_misc_storage.ws_edit_ttyp_flag() {
                b"B" => {
                    self.message_if_off(&[NO_INPUT]);
                    self.set_action(0);
                }
                b"0" => self.set_action(0),
                _ => {}
            }
            if self.not_fetched() {
                return Ok(());
            }
        }

        self.s.ws_misc_storage.set_ws_edit_ttyp_flag(b"\0");
        self.p1205_compare_old_new()?;
        let m = &mut self.s.ws_misc_storage;
        if m.ws_datachanged_flag() == b"0"
            || matches!(
                self.s.ws_this_progcommarea.ttup_change_action(),
                b"N" | b"C"
            )
        {
            m.set_ws_edit_desc_flags(b"\0");
            return Ok(());
        }
        self.set_action(b'E');
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_variable_name(b"Transaction Desc");
        m.set_ws_edit_alphanum_only(self.s.ws_this_progcommarea.ttup_new_ttyp_type_desc());
        m.set_ws_edit_alphanum_length(&literal(50));
        self.p1230_edit_alphanum_reqd()?;
        let m = &mut self.s.ws_misc_storage;
        let flags = m.ws_edit_alphanum_only_flags().to_vec();
        m.set_ws_edit_desc_flags(&flags);
        if m.ws_input_flag() != b"1" {
            self.set_action(b'N');
        }
        Ok(())
    }

    /// `1205-COMPARE-OLD-NEW` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:783-812`).
    ///
    /// ```text
    /// 078300 1205-COMPARE-OLD-NEW.
    /// 078400     SET NO-CHANGES-FOUND           TO TRUE
    /// 078500
    /// 078600     IF  FUNCTION UPPER-CASE (
    /// 078700         TTUP-NEW-TTYP-TYPE)    =
    /// 078800         FUNCTION UPPER-CASE (
    /// 078900         TTUP-OLD-TTYP-TYPE)
    /// 079000     AND FUNCTION UPPER-CASE (
    /// 079100         FUNCTION TRIM (TTUP-NEW-TTYP-TYPE-DESC))=
    /// 079200         FUNCTION UPPER-CASE (
    /// 079300         FUNCTION TRIM (TTUP-OLD-TTYP-TYPE-DESC))
    /// 079400     AND FUNCTION LENGTH (
    /// 079500         FUNCTION TRIM (TTUP-NEW-TTYP-TYPE-DESC))=
    /// 079600         FUNCTION LENGTH (
    /// 079700         FUNCTION TRIM (TTUP-OLD-TTYP-TYPE-DESC))
    /// 079800
    /// 079900         IF WS-RETURN-MSG-OFF
    /// 080000            SET NO-CHANGES-DETECTED   TO TRUE
    /// 080100         ELSE
    /// 080200            CONTINUE
    /// 080300         END-IF
    /// 080400     ELSE
    /// 080500         IF WS-RETURN-MSG-OFF
    /// 080600            SET CHANGE-HAS-OCCURRED   TO TRUE
    /// 080700         ELSE
    /// 080800             CONTINUE
    /// 080900         END-IF
    /// 081000         GO TO 1205-COMPARE-OLD-NEW-EXIT
    /// 081100     END-IF
    /// 081200     .
    /// ```
    fn p1205_compare_old_new(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_datachanged_flag(b"0");
        let p = &self.s.ws_this_progcommarea;
        let new = trim(p.ttup_new_ttyp_type_desc());
        let same = p
            .ttup_new_ttyp_type()
            .eq_ignore_ascii_case(p.ttup_old_ttyp_type())
            && new.eq_ignore_ascii_case(trim(p.ttup_old_ttyp_type_desc()));
        if self.says(b"") {
            if same {
                self.say(&[NO_CHANGES]);
            } else {
                self.s.ws_misc_storage.set_ws_datachanged_flag(b"1");
            }
        }
        Ok(())
    }

    /// `1210-EDIT-TRANTYPE` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:820-843`).
    ///
    /// ```text
    /// 082000 1210-EDIT-TRANTYPE.
    /// 082100     SET FLG-TRANFILTER-NOT-OK    TO TRUE
    /// 082200
    /// 082300******************************************************************
    /// 082400*    Edit Tran Type code
    /// 082500******************************************************************
    /// 082600     MOVE 'Tran Type code'         TO WS-EDIT-VARIABLE-NAME
    /// 082700     MOVE TTUP-NEW-TTYP-TYPE       TO WS-EDIT-ALPHANUM-ONLY
    /// 082800     MOVE 2                        TO WS-EDIT-ALPHANUM-LENGTH
    /// 082900     PERFORM 1245-EDIT-NUM-REQD
    /// 083000        THRU 1245-EDIT-NUM-REQD-EXIT
    /// 083100     MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    /// 083200                                   TO WS-EDIT-TTYP-FLAG
    /// 083300
    /// 083400     IF FLG-TRANFILTER-ISVALID
    /// 083500        COMPUTE WS-EDIT-NUMERIC-2
    /// 083600             = FUNCTION NUMVAL(TTUP-NEW-TTYP-TYPE)
    /// 083700        END-COMPUTE
    /// 083800        MOVE WS-EDIT-NUMERIC-2      TO WS-EDIT-ALPHANUMERIC-2
    /// 083900        INSPECT WS-EDIT-ALPHANUMERIC-2
    /// 084000                REPLACING ALL SPACES BY ZEROS
    /// 084100        MOVE WS-EDIT-ALPHANUMERIC-2 TO TTUP-NEW-TTYP-TYPE
    /// 084200     END-IF
    /// 084300     .
    /// ```
    fn p1210_edit_trantype(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_ttyp_flag(b"0");
        m.set_ws_edit_variable_name(b"Tran Type code");
        m.set_ws_edit_alphanum_only(self.s.ws_this_progcommarea.ttup_new_ttyp_type());
        m.set_ws_edit_alphanum_length(&literal(2));
        self.p1245_edit_num_reqd()?;
        let m = &mut self.s.ws_misc_storage;
        let flags = m.ws_edit_alphanum_only_flags().to_vec();
        m.set_ws_edit_ttyp_flag(&flags);
        if flags == b"\0" {
            let p = &mut self.s.ws_this_progcommarea;
            let mut number = Field::new(Pic::new(2, 0, false, Usage::Display));
            let value = numval(p.ttup_new_ttyp_type());
            number.store(&value, Store::TRUNCATE).expect("it truncates");
            m.set_ws_edit_numeric_2(&number);
            // No blank among its digits for INSPECT to replace.
            let digits = m.ws_edit_numeric_2_stored().bytes;
            m.set_ws_edit_alphanumeric_2(&digits);
            p.set_ttup_new_ttyp_type(&digits);
        }
        Ok(())
    }

    /// `1230-EDIT-ALPHANUM-REQD` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:849-902`).
    ///
    /// ```text
    /// 084900 1230-EDIT-ALPHANUM-REQD.
    /// 085000*    Initialize
    /// 085100     SET FLG-ALPHNANUM-NOT-OK          TO TRUE
    /// 085200
    /// 085300*    Not supplied
    /// 085400     IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 085500                                       EQUAL LOW-VALUES
    /// 085600     OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 085700         EQUAL SPACES
    /// 085800     OR FUNCTION LENGTH(FUNCTION TRIM(
    /// 085900        WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    /// 086000
    /// 086100        SET INPUT-ERROR                TO TRUE
    /// 086200        SET FLG-ALPHNANUM-BLANK        TO TRUE
    /// 086300        IF WS-RETURN-MSG-OFF
    /// 086400           STRING
    /// 086500             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 086600             ' must be supplied.'
    /// 086700             DELIMITED BY SIZE
    /// 086800             INTO WS-RETURN-MSG
    /// 086900           END-STRING
    /// 087000        END-IF
    /// 087100
    /// 087200        GO TO  1230-EDIT-ALPHANUM-REQD-EXIT
    /// 087300     END-IF
    /// 087400
    /// 087500*    Only Alphabets,numbers and space allowed
    /// 087600     MOVE LIT-ALL-ALPHANUM-FROM-X TO LIT-ALL-ALPHANUM-FROM
    /// 087700
    /// 087800     INSPECT WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 087900       CONVERTING LIT-ALL-ALPHANUM-FROM
    /// 088000               TO LIT-ALPHANUM-SPACES-TO
    /// 088100
    /// 088200     IF FUNCTION LENGTH(
    /// 088300             FUNCTION TRIM(
    /// 088400             WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 088500                            )) = 0
    /// 088600        CONTINUE
    /// 088700     ELSE
    /// 088800        SET INPUT-ERROR           TO TRUE
    /// 088900        SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    /// 089000        IF WS-RETURN-MSG-OFF
    /// 089100           STRING
    /// 089200             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 089300             ' can have numbers or alphabets only.'
    /// 089400             DELIMITED BY SIZE
    /// 089500             INTO WS-RETURN-MSG
    /// 089600           END-STRING
    /// 089700        END-IF
    /// 089800        GO TO  1230-EDIT-ALPHANUM-REQD-EXIT
    /// 089900     END-IF
    /// 090000
    /// 090100     SET FLG-ALPHNANUM-ISVALID    TO TRUE
    /// 090200     .
    /// ```
    fn p1230_edit_alphanum_reqd(&mut self) -> Result<(), Leave> {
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

    /// `1245-EDIT-NUM-REQD` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:907-973`).
    ///
    /// ```text
    /// 090700 1245-EDIT-NUM-REQD.
    /// 090800*    Initialize
    /// 090900     SET FLG-ALPHNANUM-NOT-OK          TO TRUE
    /// 091000
    /// 091100*    Not supplied
    /// 091200     IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 091300                                       EQUAL LOW-VALUES
    /// 091400     OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    /// 091500         EQUAL SPACES
    /// 091600     OR FUNCTION LENGTH(FUNCTION TRIM(
    /// 091700        WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    /// 091800
    /// 091900        SET INPUT-ERROR                TO TRUE
    /// 092000        SET FLG-ALPHNANUM-BLANK        TO TRUE
    /// 092100        IF WS-RETURN-MSG-OFF
    /// 092200           STRING
    /// 092300             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 092400             ' must be supplied.'
    /// 092500             DELIMITED BY SIZE
    /// 092600             INTO WS-RETURN-MSG
    /// 092700           END-STRING
    /// 092800        END-IF
    /// 092900        GO TO  1245-EDIT-NUM-REQD-EXIT
    /// 093000     END-IF
    /// 093100
    /// 093200*    Only all numeric allowed
    /// 093300
    /// 093400     IF FUNCTION TEST-NUMVAL(WS-EDIT-ALPHANUM-ONLY(1:
    /// 093500                             WS-EDIT-ALPHANUM-LENGTH)) = 0
    /// 093600        CONTINUE
    /// 093700     ELSE
    /// 093800        SET INPUT-ERROR           TO TRUE
    /// 093900        SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    /// 094000        IF WS-RETURN-MSG-OFF
    /// 094100           STRING
    /// 094200             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 094300             ' must be numeric.'
    /// 094400             DELIMITED BY SIZE
    /// 094500             INTO WS-RETURN-MSG
    /// 094600           END-STRING
    /// 094700        END-IF
    /// 094800        GO TO  1245-EDIT-NUM-REQD-EXIT
    /// 094900     END-IF
    /// 095000*
    /// 095100
    /// 095200*    Must not be zero
    /// 095300
    /// 095400     IF FUNCTION NUMVAL(WS-EDIT-ALPHANUM-ONLY(1:
    /// 095500                        WS-EDIT-ALPHANUM-LENGTH)) = 0
    /// 095600        SET INPUT-ERROR           TO TRUE
    /// 095700        SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    /// 095800        IF WS-RETURN-MSG-OFF
    /// 095900           STRING
    /// 096000             FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    /// 096100             ' must not be zero.'
    /// 096200             DELIMITED BY SIZE
    /// 096300             INTO WS-RETURN-MSG
    /// 096400           END-STRING
    /// 096500        END-IF
    /// 096600        GO TO  1245-EDIT-NUM-REQD-EXIT
    /// 096700     ELSE
    /// 096800        CONTINUE
    /// 096900     END-IF
    /// 097000
    /// 097100
    /// 097200     SET FLG-ALPHNANUM-ISVALID    TO TRUE
    /// 097300     .
    /// ```
    fn p1245_edit_num_reqd(&mut self) -> Result<(), Leave> {
        let edited = self.edited();
        if unset(&edited) {
            return self.wrong(b"B", b" must be supplied.");
        }
        if test_numval(&edited) != 0 {
            return self.wrong(b"0", b" must be numeric.");
        }
        if numval(&edited).compare(&Decimal::zero()).is_eq() {
            return self.wrong(b"0", b" must not be zero.");
        }
        self.s
            .ws_misc_storage
            .set_ws_edit_alphanum_only_flags(b"\0");
        Ok(())
    }

    /// `2000-DECIDE-ACTION` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:978-1082`).
    ///
    /// ```text
    /// 097800 2000-DECIDE-ACTION.
    /// 097900     EVALUATE TRUE
    /// 098000******************************************************************
    /// 098100*       NO DETAILS SHOWN.
    /// 098200*       SO GET THEM AND SETUP DETAIL EDIT SCREEN
    /// 098300******************************************************************
    /// 098400        WHEN TTUP-DETAILS-NOT-FETCHED
    /// 098500******************************************************************
    /// 098600*       CHANGES MADE. BUT USER CANCELS
    /// 098700******************************************************************
    /// 098800        WHEN CCARD-AID-PFK12
    /// 098900           IF  FLG-TRANFILTER-ISVALID
    /// 099000               SET WS-RETURN-MSG-OFF               TO TRUE
    /// 099100               PERFORM 9000-READ-TRANTYPE
    /// 099200                  THRU 9000-READ-TRANTYPE-EXIT
    /// 099300               IF FOUND-TRANTYPE-IN-TABLE
    /// 099400                  SET TTUP-SHOW-DETAILS            TO TRUE
    /// 099500               ELSE
    /// 099600                  SET TTUP-DETAILS-NOT-FOUND       TO TRUE
    /// 099700               END-IF
    /// 099800           ELSE
    /// 099900               EVALUATE TRUE
    /// 100000                  WHEN TTUP-CONFIRM-DELETE
    /// 100100                   SET WS-DELETE-WAS-CANCELLED     TO TRUE
    /// 100200                   SET TTUP-DETAILS-NOT-FETCHED    TO TRUE
    /// 100300                  WHEN TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 100400                   SET WS-UPDATE-WAS-CANCELLED     TO TRUE
    /// 100500                   SET TTUP-CHANGES-BACKED-OUT     TO TRUE
    /// 100600                  WHEN OTHER
    /// 100700                   SET TTUP-DETAILS-NOT-FETCHED    TO TRUE
    /// 100800               END-EVALUATE
    /// 100900
    /// 101000           END-IF
    /// 101100******************************************************************
    /// 101200*       DETAILS SHOWN
    /// 101300*       BUT USER PRESSES F4 FOR DELETE
    /// 101400*       ASK THE USER TO CONFIRM THE DELETE
    /// 101500******************************************************************
    /// 101600        WHEN TTUP-CONFIRM-DELETE
    /// 101700         AND CCARD-AID-PFK12
    /// 101800           SET TTUP-CONFIRM-DELETE                 TO TRUE
    /// 101900******************************************************************
    /// 102000*       DETAILS SHOWN
    /// 102100*       CHECK CHANGES AND ASK CONFIRMATION IF GOOD
    /// 102200******************************************************************
    /// 102300        WHEN TTUP-SHOW-DETAILS
    /// 102400           IF INPUT-ERROR
    /// 102500           OR NO-CHANGES-DETECTED
    /// 102600           OR WS-INVALID-KEY
    /// 102700              CONTINUE
    /// 102800           ELSE
    /// 102900              SET TTUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    /// 103000           END-IF
    /// 103100******************************************************************
    /// 103200*       DETAILS SHOWN
    /// 103300*       BUT INPUT EDIT ERRORS FOUND
    /// 103400******************************************************************
    /// 103500        WHEN TTUP-CHANGES-NOT-OK
    /// 103600            CONTINUE
    /// 103700******************************************************************
    /// 103800*       CHANGES BACKED OUT
    /// 103900*       GO BACK TO CHANGES NOT OK STATE
    /// 104000******************************************************************
    /// 104100        WHEN TTUP-CHANGES-BACKED-OUT
    /// 104200            SET TTUP-CHANGES-NOT-OK            TO TRUE
    /// 104300******************************************************************
    /// 104400*       PROBLEMS FOUND IN SEARCH KEYS
    /// 104500******************************************************************
    /// 104600        WHEN TTUP-INVALID-SEARCH-KEYS
    /// 104700            CONTINUE
    /// 104800******************************************************************
    /// 104900*       SEARCH KEY WAS VALID.
    /// 105000*       BUT DATA WAS NOT FOUND IN TABLE
    /// 105100*       CUSTOMER DECIDES TO CONTINUE AND ADD RECORD
    /// 105200******************************************************************
    /// 105300        WHEN CCARD-AID-PFK05
    /// 105400         AND TTUP-DETAILS-NOT-FOUND
    /// 105500            SET TTUP-CREATE-NEW-RECORD TO TRUE
    /// 105600******************************************************************
    /// 105700*       DETAILS EDITED , FOUND OK, CONFIRM SAVE REQUESTED
    /// 105800*       CONFIRMATION NOT GIVEN. SO SHOW DETAILS AGAIN
    /// 105900******************************************************************
    /// 106000        WHEN TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 106100            CONTINUE
    /// 106200******************************************************************
    /// 106300*       SHOW CONFIRMATION. GO BACK TO SQUARE 1
    /// 106400******************************************************************
    /// 106500        WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 106600            SET TTUP-SHOW-DETAILS TO TRUE
    /// 106700            IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    /// 106800            OR CDEMO-FROM-TRANID    EQUAL SPACES
    /// 106900               MOVE ZEROES       TO CDEMO-ACCT-ID
    /// 107000                                    CDEMO-CARD-NUM
    /// 107100               MOVE LOW-VALUES   TO CDEMO-ACCT-STATUS
    /// 107200            END-IF
    /// 107300        WHEN OTHER
    /// 107400             MOVE LIT-THISPGM    TO ABEND-CULPRIT
    /// 107500             MOVE '0001'         TO ABEND-CODE
    /// 107600             MOVE SPACES         TO ABEND-REASON
    /// 107700             MOVE 'UNEXPECTED DATA SCENARIO'
    /// 107800                                 TO ABEND-MSG
    /// 107900             PERFORM ABEND-ROUTINE
    /// 108000                THRU ABEND-ROUTINE-EXIT
    /// 108100     END-EVALUATE
    /// 108200     .
    /// ```
    fn p2000_decide_action(&mut self) -> Result<(), Leave> {
        if self.not_fetched() || self.key(b"PFK12") {
            if self.s.ws_misc_storage.ws_edit_ttyp_flag() == b"\0" {
                self.say(&[b""]);
                self.p9000_read_trantype()?;
                let found = self.s.ws_misc_storage.ws_trantype_master_read_flag() == b"1";
                self.set_action(if found { b'S' } else { b'X' });
                return Ok(());
            }
            match self.action() {
                b'9' => {
                    self.say(&[DELETE_CANCELLED]);
                    self.set_action(0);
                }
                b'N' => {
                    self.say(&[UPDATE_CANCELLED]);
                    self.set_action(b'B');
                }
                _ => self.set_action(0),
            }
            return Ok(());
        }
        match self.action() {
            b'S' => {
                let wrong = self.s.ws_misc_storage.ws_input_flag() == b"1";
                if !(wrong || self.says(NO_CHANGES) || self.says(INVALID_KEY)) {
                    self.set_action(b'N');
                }
            }
            b'E' | b'K' | b'N' => {}
            b'B' => self.set_action(b'E'),
            b'X' if self.key(b"PFK05") => self.set_action(b'R'),
            b'C' => {
                self.set_action(b'S');
                let c = &mut self.s.carddemo_commarea;
                if unset(c.cdemo_from_tranid()) {
                    c.set_cdemo_acct_id(&literal(0));
                    c.set_cdemo_card_num(&literal(0));
                    c.set_cdemo_acct_status(b"\0");
                }
            }
            _ => {
                let a = &mut self.s.abend_data;
                a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
                a.set_abend_code(b"0001");
                a.set_abend_reason(b" ");
                a.set_abend_msg(b"UNEXPECTED DATA SCENARIO");
                return self.abend_routine();
            }
        }
        Ok(())
    }

    /// `3000-SEND-MAP` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1089-1104`).
    ///
    /// ```text
    /// 108900 3000-SEND-MAP.
    /// 109000     PERFORM 3100-SCREEN-INIT
    /// 109100        THRU 3100-SCREEN-INIT-EXIT
    /// 109200     PERFORM 3200-SETUP-SCREEN-VARS
    /// 109300        THRU 3200-SETUP-SCREEN-VARS-EXIT
    /// 109400     PERFORM 3250-SETUP-INFOMSG
    /// 109500        THRU 3250-SETUP-INFOMSG-EXIT
    /// 109600     PERFORM 3300-SETUP-SCREEN-ATTRS
    /// 109700        THRU 3300-SETUP-SCREEN-ATTRS-EXIT
    /// 109800     PERFORM 3390-SETUP-INFOMSG-ATTRS
    /// 109900        THRU 3390-SETUP-INFOMSG-ATTRS-EXIT
    /// 110000     PERFORM 3391-SETUP-PFKEY-ATTRS
    /// 110100        THRU 3391-SETUP-PFKEY-ATTRS-EXIT
    /// 110200     PERFORM 3400-SEND-SCREEN
    /// 110300        THRU 3400-SEND-SCREEN-EXIT
    /// 110400     .
    /// ```
    fn p3000_send_map(&mut self) -> Result<(), Leave> {
        self.p3100_screen_init()?;
        self.p3200_setup_screen_vars()?;
        self.p3250_setup_infomsg()?;
        self.p3300_setup_screen_attrs()?;
        self.p3390_setup_infomsg_attrs()?;
        self.p3391_setup_pfkey_attrs()?;
        self.p3400_send_screen()
    }

    /// `3100-SCREEN-INIT` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1110-1134`).
    ///
    /// ```text
    /// 111000 3100-SCREEN-INIT.
    /// 111100     MOVE LOW-VALUES                TO CTRTUPAO
    /// 111200
    /// 111300     MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    /// 111400
    /// 111500     MOVE CCDA-TITLE01              TO TITLE01O OF CTRTUPAO
    /// 111600     MOVE CCDA-TITLE02              TO TITLE02O OF CTRTUPAO
    /// 111700     MOVE LIT-THISTRANID            TO TRNNAMEO OF CTRTUPAO
    /// 111800     MOVE LIT-THISPGM               TO PGMNAMEO OF CTRTUPAO
    /// 111900
    /// 112000     MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    /// 112100
    /// 112200     MOVE WS-CURDATE-MONTH          TO WS-CURDATE-MM
    /// 112300     MOVE WS-CURDATE-DAY            TO WS-CURDATE-DD
    /// 112400     MOVE WS-CURDATE-YEAR(3:2)      TO WS-CURDATE-YY
    /// 112500
    /// 112600     MOVE WS-CURDATE-MM-DD-YY       TO CURDATEO OF CTRTUPAO
    /// 112700
    /// 112800     MOVE WS-CURTIME-HOURS          TO WS-CURTIME-HH
    /// 112900     MOVE WS-CURTIME-MINUTE         TO WS-CURTIME-MM
    /// 113000     MOVE WS-CURTIME-SECOND         TO WS-CURTIME-SS
    /// 113100
    /// 113200     MOVE WS-CURTIME-HH-MM-SS       TO CURTIMEO OF CTRTUPAO
    /// 113300
    /// 113400     .
    /// ```
    fn p3100_screen_init(&mut self) -> Result<(), Leave> {
        self.out(|o| o.as_bytes_mut().fill(0));
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_literals.lit_thistranid().to_vec();
        let pgmname = self.s.ws_literals.lit_thispgm().to_vec();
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
        Ok(())
    }

    /// `3200-SETUP-SCREEN-VARS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1140-1171`).
    ///
    /// ```text
    /// 114000 3200-SETUP-SCREEN-VARS.
    /// 114100*    INITIALIZE SEARCH CRITERIA
    /// 114200     IF CDEMO-PGM-ENTER
    /// 114300        CONTINUE
    /// 114400     ELSE
    /// 114500        EVALUATE TRUE
    /// 114600         WHEN TTUP-DETAILS-NOT-FETCHED
    /// 114700            PERFORM 3201-SHOW-INITIAL-VALUES
    /// 114800               THRU 3201-SHOW-INITIAL-VALUES-EXIT
    /// 114900         WHEN TTUP-SHOW-DETAILS
    /// 115000         WHEN TTUP-CONFIRM-DELETE
    /// 115100         WHEN TTUP-DELETE-FAILED
    /// 115200         WHEN TTUP-DELETE-DONE
    /// 115300         WHEN TTUP-CHANGES-BACKED-OUT
    /// 115400            INITIALIZE TTUP-NEW-DETAILS
    /// 115500            PERFORM 3202-SHOW-ORIGINAL-VALUES
    /// 115600               THRU 3202-SHOW-ORIGINAL-VALUES-EXIT
    /// 115700         WHEN TTUP-CHANGES-MADE
    /// 115800         WHEN TTUP-CHANGES-NOT-OK
    /// 115900         WHEN TTUP-DETAILS-NOT-FOUND
    /// 116000         WHEN TTUP-INVALID-SEARCH-KEYS
    /// 116100         WHEN TTUP-CREATE-NEW-RECORD
    /// 116200         WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 116300            PERFORM 3203-SHOW-UPDATED-VALUES
    /// 116400               THRU 3203-SHOW-UPDATED-VALUES-EXIT
    /// 116500         WHEN OTHER
    /// 116600            INITIALIZE TTUP-NEW-DETAILS
    /// 116700            PERFORM 3202-SHOW-ORIGINAL-VALUES
    /// 116800               THRU 3202-SHOW-ORIGINAL-VALUES-EXIT
    /// 116900        END-EVALUATE
    /// 117000      END-IF
    /// 117100     .
    /// ```
    fn p3200_setup_screen_vars(&mut self) -> Result<(), Leave> {
        if self.context() == 0 {
            return Ok(());
        }
        match self.action() {
            0 | b' ' => self.p3201_show_initial_values(),
            b'E' | b'N' | b'L' | b'F' | b'X' | b'K' | b'R' | b'C' => {
                self.p3203_show_updated_values()
            }
            _ => {
                self.s.ws_this_progcommarea.set_ttup_new_details(b" ");
                self.p3202_show_original_values()
            }
        }
    }

    /// `3201-SHOW-INITIAL-VALUES` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1176-1179`).
    ///
    /// ```text
    /// 117600 3201-SHOW-INITIAL-VALUES.
    /// 117700     MOVE LOW-VALUES                     TO  TRTYPCDO OF CTRTUPAO
    /// 117800                                             TRTYPCDO OF CTRTUPAO
    /// 117900     .
    /// ```
    fn p3201_show_initial_values(&mut self) -> Result<(), Leave> {
        self.out(|o| o.set_trtypcdo(b"\0\0"));
        Ok(())
    }

    /// `3202-SHOW-ORIGINAL-VALUES` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1185-1192`).
    ///
    /// ```text
    /// 118500 3202-SHOW-ORIGINAL-VALUES.
    /// 118600
    /// 118700     MOVE LOW-VALUES                     TO WS-NON-KEY-FLAGS
    /// 118800
    /// 118900     MOVE TTUP-OLD-TTYP-TYPE             TO TRTYPCDO OF CTRTUPAO
    /// 119000     MOVE TTUP-OLD-TTYP-TYPE-DESC        TO TRTYDSCO OF CTRTUPAO
    /// 119100
    /// 119200     .
    /// ```
    fn p3202_show_original_values(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_edit_desc_flags(b"\0");
        let p = self.s.ws_this_progcommarea.clone();
        self.out(|o| {
            o.set_trtypcdo(p.ttup_old_ttyp_type());
            o.set_trtydsco(p.ttup_old_ttyp_type_desc());
        });
        Ok(())
    }

    /// `3203-SHOW-UPDATED-VALUES` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1197-1201`).
    ///
    /// ```text
    /// 119700 3203-SHOW-UPDATED-VALUES.
    /// 119800
    /// 119900     MOVE TTUP-NEW-TTYP-TYPE             TO TRTYPCDO OF CTRTUPAO
    /// 120000     MOVE TTUP-NEW-TTYP-TYPE-DESC        TO TRTYDSCO OF CTRTUPAO
    /// 120100     .
    /// ```
    fn p3203_show_updated_values(&mut self) -> Result<(), Leave> {
        let p = self.s.ws_this_progcommarea.clone();
        self.out(|o| {
            o.set_trtypcdo(p.ttup_new_ttyp_type());
            o.set_trtydsco(p.ttup_new_ttyp_type_desc());
        });
        Ok(())
    }

    /// `3250-SETUP-INFOMSG` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1210-1265`).
    ///
    /// ```text
    /// 121000 3250-SETUP-INFOMSG.
    /// 121100*    SETUP INFORMATION MESSAGE
    /// 121200
    /// 121300         EVALUATE TRUE
    /// 121400         WHEN CDEMO-PGM-ENTER
    /// 121500              SET  PROMPT-FOR-SEARCH-KEYS    TO TRUE
    /// 121600         WHEN TTUP-DETAILS-NOT-FETCHED
    /// 121700         WHEN TTUP-INVALID-SEARCH-KEYS
    /// 121800              SET PROMPT-FOR-SEARCH-KEYS     TO TRUE
    /// 121900         WHEN TTUP-DETAILS-NOT-FOUND
    /// 122000              SET PROMPT-CREATE-NEW-RECORD   TO TRUE
    /// 122100         WHEN TTUP-SHOW-DETAILS
    /// 122200         WHEN TTUP-CHANGES-BACKED-OUT
    /// 122300         AND (TTUP-OLD-TTYP-TYPE    = LOW-VALUES
    /// 122400         OR   TTUP-OLD-TTYP-TYPE    = SPACES)
    /// 122500              SET  PROMPT-FOR-SEARCH-KEYS    TO TRUE
    /// 122600         WHEN TTUP-CHANGES-BACKED-OUT
    /// 122700         WHEN TTUP-CHANGES-NOT-OK
    /// 122800              SET PROMPT-FOR-CHANGES         TO TRUE
    /// 122900         WHEN TTUP-CONFIRM-DELETE
    /// 123000              SET PROMPT-DELETE-CONFIRM      TO TRUE
    /// 123100         WHEN TTUP-DELETE-FAILED
    /// 123200              SET INFORM-FAILURE             TO TRUE
    /// 123300         WHEN TTUP-DELETE-DONE
    /// 123400              SET CONFIRM-DELETE-SUCCESS     TO TRUE
    /// 123500         WHEN TTUP-CREATE-NEW-RECORD
    /// 123600              SET PROMPT-FOR-NEWDATA         TO TRUE
    /// 123700         WHEN TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 123800              SET PROMPT-FOR-CONFIRMATION    TO TRUE
    /// 123900         WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 124000              SET CONFIRM-UPDATE-SUCCESS     TO TRUE
    /// 124100         WHEN TTUP-CHANGES-OKAYED-LOCK-ERROR
    /// 124200              SET INFORM-FAILURE             TO TRUE
    /// 124300         WHEN TTUP-CHANGES-OKAYED-BUT-FAILED
    /// 124400              SET INFORM-FAILURE             TO TRUE
    /// 124500         WHEN WS-NO-INFO-MESSAGE
    /// 124600             SET PROMPT-FOR-SEARCH-KEYS      TO TRUE
    /// 124700     END-EVALUATE
    /// 124800
    /// 124900* Center justify the text
    /// 125000*
    /// 125100     COMPUTE WS-STRING-LEN =
    /// 125200             FUNCTION LENGTH(
    /// 125300                      FUNCTION TRIM(WS-INFO-MSG)
    /// 125400                            )
    /// 125500     COMPUTE WS-STRING-MID =
    /// 125600            (FUNCTION LENGTH(WS-INFO-MSG)
    /// 125700                          - WS-STRING-LEN) / 2 + 1
    /// 125800     MOVE WS-INFO-MSG(1:WS-STRING-LEN)
    /// 125900       TO WS-STRING-OUT(WS-STRING-MID:
    /// 126000                        WS-STRING-LEN)
    /// 126100
    /// 126200     MOVE WS-STRING-OUT                  TO INFOMSGO OF CTRTUPAO
    /// 126300
    /// 126400     MOVE WS-RETURN-MSG                  TO ERRMSGO  OF CTRTUPAO
    /// 126500     .
    /// ```
    fn p3250_setup_infomsg(&mut self) -> Result<(), Leave> {
        let nothing_old = unset(self.s.ws_this_progcommarea.ttup_old_ttyp_type());
        let info = if self.context() == 0 {
            Some(PROMPT_KEYS)
        } else {
            match self.action() {
                0 | b' ' | b'K' => Some(PROMPT_KEYS),
                b'X' => Some(PROMPT_CREATE),
                // TTUP-SHOW-DETAILS shares what follows the next WHEN.
                b'S' => Some(PROMPT_KEYS),
                b'B' if nothing_old => Some(PROMPT_KEYS),
                b'B' | b'E' => Some(PROMPT_CHANGES),
                b'9' => Some(PROMPT_DELETE),
                b'6' | b'L' | b'F' => Some(FAILURE),
                b'7' => Some(DELETED),
                b'R' => Some(PROMPT_NEW),
                b'N' => Some(PROMPT_CONFIRM),
                b'C' => Some(UPDATED),
                _ if unset(self.s.ws_misc_storage.ws_info_msg()) => Some(PROMPT_KEYS),
                _ => None,
            }
        };
        let m = &mut self.s.ws_misc_storage;
        if let Some(info) = info {
            m.set_ws_info_msg(info);
        }
        // Centred, as far as the message is not blank.
        let info = m.ws_info_msg().to_vec();
        let length = trim(&info).len();
        let middle = (info.len() - length) / 2;
        m.set_ws_string_len(&literal(length as i32));
        m.set_ws_string_mid(&literal(middle as i32 + 1));
        let mut shown = m.ws_string_out().to_vec();
        shown[middle..middle + length].copy_from_slice(&info[..length]);
        m.set_ws_string_out(&shown);
        let message = m.ws_return_msg().to_vec();
        self.out(|o| {
            o.set_infomsgo(&shown);
            o.set_errmsgo(&message);
        });
        Ok(())
    }

    /// `3300-SETUP-SCREEN-ATTRS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1269-1363`).
    ///
    /// ```text
    /// 126900 3300-SETUP-SCREEN-ATTRS.
    /// 127000
    /// 127100*    PROTECT ALL FIELDS
    /// 127200     PERFORM 3310-PROTECT-ALL-ATTRS
    /// 127300        THRU 3310-PROTECT-ALL-ATTRS-EXIT
    /// 127400
    /// 127500*    UNPROTECT BASED ON CONTEXT
    /// 127600     EVALUATE TRUE
    /// 127700        WHEN TTUP-DETAILS-NOT-FETCHED
    /// 127800        WHEN TTUP-INVALID-SEARCH-KEYS
    /// 127900        WHEN TTUP-DETAILS-NOT-FOUND
    /// 128000        WHEN TTUP-CHANGES-BACKED-OUT
    /// 128100         AND (TTUP-OLD-TTYP-TYPE    = LOW-VALUES
    /// 128200         OR   TTUP-OLD-TTYP-TYPE    = SPACES)
    /// 128300*            Make Search Keys editable
    /// 128400             MOVE DFHBMFSE      TO TRTYPCDA OF CTRTUPAI
    /// 128500        WHEN TTUP-SHOW-DETAILS
    /// 128600        WHEN TTUP-CHANGES-NOT-OK
    /// 128700        WHEN TTUP-CREATE-NEW-RECORD
    /// 128800        WHEN TTUP-CHANGES-BACKED-OUT
    /// 128900             PERFORM 3320-UNPROTECT-FEW-ATTRS
    /// 129000                THRU 3320-UNPROTECT-FEW-ATTRS-EXIT
    /// 129100        WHEN TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 129200        WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 129300        WHEN TTUP-DELETE-IN-PROGRESS
    /// 129400*            Keep all fields protected
    /// 129500             CONTINUE
    /// 129600        WHEN OTHER
    /// 129700             MOVE DFHBMFSE      TO TRTYPCDA OF CTRTUPAI
    /// 129800     END-EVALUATE
    /// 129900
    /// 130000******************************************************************
    /// 130100*    POSITION CURSOR - ORDER BASED ON SCREEN LOCATION
    /// 130200******************************************************************
    /// 130300     EVALUATE TRUE
    /// 130400        WHEN TTUP-DETAILS-NOT-FETCHED
    /// 130500        WHEN TTUP-DETAILS-NOT-FOUND
    /// 130600        WHEN TTUP-INVALID-SEARCH-KEYS
    /// 130700        WHEN FLG-TRANFILTER-NOT-OK
    /// 130800        WHEN FLG-TRANFILTER-BLANK
    /// 130900        WHEN TTUP-CHANGES-OKAYED-AND-DONE
    /// 131000        WHEN TTUP-CHANGES-BACKED-OUT
    /// 131100         AND (TTUP-OLD-TTYP-TYPE    = LOW-VALUES
    /// 131200         OR   TTUP-OLD-TTYP-TYPE    = SPACES)
    /// 131300             MOVE -1             TO TRTYPCDL OF CTRTUPAI
    /// 131400*    Description
    /// 131500        WHEN TTUP-CREATE-NEW-RECORD
    /// 131600        WHEN NO-CHANGES-DETECTED
    /// 131700        WHEN FLG-DESCRIPTION-NOT-OK
    /// 131800        WHEN FLG-DESCRIPTION-BLANK
    /// 131900        WHEN TTUP-CHANGES-MADE
    /// 132000        WHEN TTUP-CHANGES-BACKED-OUT
    /// 132100        WHEN TTUP-SHOW-DETAILS
    /// 132200            MOVE -1              TO TRTYDSCL OF CTRTUPAI
    /// 132300        WHEN OTHER
    /// 132400            MOVE -1              TO TRTYPCDL OF CTRTUPAI
    /// 132500      END-EVALUATE
    /// 132600
    /// 132700******************************************************************
    /// 132800*    SETUP COLOR
    /// 132900******************************************************************
    /// 133000*    Transaction Type code filer
    /// 133100     IF FLG-TRANFILTER-NOT-OK
    /// 133200     OR TTUP-DELETE-FAILED
    /// 133300        MOVE DFHRED              TO TRTYPCDC OF CTRTUPAO
    /// 133400     END-IF
    /// 133500
    /// 133600     IF  FLG-TRANFILTER-BLANK
    /// 133700     AND CDEMO-PGM-REENTER
    /// 133800         MOVE '*'                TO TRTYPCDO OF CTRTUPAO
    /// 133900         MOVE DFHRED             TO TRTYPCDC OF CTRTUPAO
    /// 134000     END-IF
    /// 134100
    /// 134200     IF TTUP-DETAILS-NOT-FETCHED
    /// 134300     OR TTUP-DETAILS-NOT-FOUND
    /// 134400     OR TTUP-INVALID-SEARCH-KEYS
    /// 134500     OR FLG-TRANFILTER-BLANK
    /// 134600     OR FLG-TRANFILTER-NOT-OK
    /// 134700        GO TO 3300-SETUP-SCREEN-ATTRS-EXIT
    /// 134800     ELSE
    /// 134900        CONTINUE
    /// 135000     END-IF
    /// 135100
    /// 135200******************************************************************
    /// 135300*    Using Copy replacing to set attribs for remaining vars
    /// 135400*    Write specific code only if rules differ
    /// 135500******************************************************************
    /// 135600
    /// 135700*    Transaction Description Status
    /// 135800     COPY CSSETATY REPLACING
    /// 135900       ==(TESTVAR1)== BY ==DESCRIPTION==
    /// 136000       ==(SCRNVAR2)== BY ==TRTYDSC==
    /// 136100       ==(MAPNAME3)== BY ==CTRTUPA== .
    /// 136200
    /// 136300     .
    /// ```
    fn p3300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        self.p3310_protect_all_attrs()?;
        let nothing_old = unset(self.s.ws_this_progcommarea.ttup_old_ttyp_type());
        let action = self.action();
        match action {
            b'B' if nothing_old => self.s.ctrtupai.set_trtypcda(DFHBMFSE),
            b'S' | b'E' | b'R' | b'B' => self.p3320_unprotect_few_attrs()?,
            b'N' | b'C' | b'9' | b'8' | b'7' | b'6' => {}
            _ => self.s.ctrtupai.set_trtypcda(DFHBMFSE),
        }

        // The cursor.
        let m = &self.s.ws_misc_storage;
        let flag = m.ws_edit_ttyp_flag().to_vec();
        let no_type = matches!(action, 0 | b' ' | b'X' | b'K') || flag == b"0" || flag == b"B";
        let desc = m.ws_edit_desc_flags().to_vec();
        let at_type = if no_type || action == b'C' || (action == b'B' && nothing_old) {
            true
        } else {
            let described = matches!(action, b'R' | b'E' | b'N' | b'L' | b'F' | b'B' | b'S');
            !(described || self.says(NO_CHANGES) || desc == b"0" || desc == b"B")
        };
        if at_type {
            self.s.ctrtupai.set_trtypcdl(&literal(-1));
        } else {
            self.s.ctrtupai.set_trtydscl(&literal(-1));
        }

        let again = self.context() == 1;
        if flag == b"0" || action == b'6' {
            self.out(|o| o.set_trtypcdc(DFHRED));
        }
        if flag == b"B" && again {
            self.out(|o| {
                o.set_trtypcdo(b"*");
                o.set_trtypcdc(DFHRED);
            });
        }
        if no_type {
            return Ok(());
        }
        // CSSETATY for TRTYDSC.
        if (desc == b"0" || desc == b"B") && again {
            self.out(|o| {
                o.set_trtydscc(DFHRED);
                if desc == b"B" {
                    o.set_trtydsco(b"*");
                }
            });
        }
        Ok(())
    }

    /// `3310-PROTECT-ALL-ATTRS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1368-1372`).
    ///
    /// ```text
    /// 136800 3310-PROTECT-ALL-ATTRS.
    /// 136900     MOVE DFHBMPRF              TO TRTYPCDA OF CTRTUPAI
    /// 137000                                   TRTYDSCA OF CTRTUPAI
    /// 137100                                   INFOMSGA OF CTRTUPAI
    /// 137200     .
    /// ```
    fn p3310_protect_all_attrs(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.ctrtupai;
        i.set_trtypcda(DFHBMPRF);
        i.set_trtydsca(DFHBMPRF);
        i.set_infomsga(DFHBMPRF);
        Ok(())
    }

    /// `3320-UNPROTECT-FEW-ATTRS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1377-1381`).
    ///
    /// ```text
    /// 137700 3320-UNPROTECT-FEW-ATTRS.
    /// 137800
    /// 137900     MOVE DFHBMFSE              TO TRTYDSCA OF CTRTUPAI
    /// 138000     MOVE DFHBMPRF              TO INFOMSGA OF CTRTUPAI
    /// 138100     .
    /// ```
    fn p3320_unprotect_few_attrs(&mut self) -> Result<(), Leave> {
        self.s.ctrtupai.set_trtydsca(DFHBMFSE);
        self.s.ctrtupai.set_infomsga(DFHBMPRF);
        Ok(())
    }

    /// `3390-SETUP-INFOMSG-ATTRS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1386-1392`).
    ///
    /// ```text
    /// 138600 3390-SETUP-INFOMSG-ATTRS.
    /// 138700     IF  WS-NO-INFO-MESSAGE
    /// 138800         MOVE DFHBMDAR           TO INFOMSGA OF CTRTUPAI
    /// 138900     ELSE
    /// 139000         MOVE DFHBMASB           TO INFOMSGA OF CTRTUPAI
    /// 139100     END-IF
    /// 139200     .
    /// ```
    fn p3390_setup_infomsg_attrs(&mut self) -> Result<(), Leave> {
        let none = unset(self.s.ws_misc_storage.ws_info_msg());
        let attribute = if none { DFHBMDAR } else { DFHBMASB };
        self.s.ctrtupai.set_infomsga(attribute);
        Ok(())
    }

    /// `3391-SETUP-PFKEY-ATTRS` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1397-1423`).
    ///
    /// ```text
    /// 139700 3391-SETUP-PFKEY-ATTRS.
    /// 139800*    Should reflect in 0001-CHECK-PFKEYS
    /// 139900*    Enter key
    /// 140000     IF TTUP-CONFIRM-DELETE
    /// 140100        MOVE DFHBMDAR            TO FKEYSA   OF CTRTUPAI
    /// 140200     ELSE
    /// 140300        MOVE DFHBMASB            TO FKEYSA   OF CTRTUPAI
    /// 140400     END-IF
    /// 140500*    F4
    /// 140600     IF TTUP-SHOW-DETAILS
    /// 140700     OR TTUP-CONFIRM-DELETE
    /// 140800         MOVE DFHBMASB           TO FKEY04A  OF CTRTUPAI
    /// 140900     END-IF
    /// 141000*    F5
    /// 141100     IF TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 141200     OR TTUP-DETAILS-NOT-FOUND
    /// 141300         MOVE DFHBMASB           TO FKEY05A  OF CTRTUPAI
    /// 141400     END-IF
    /// 141500*    F12
    /// 141600     IF TTUP-CHANGES-OK-NOT-CONFIRMED
    /// 141700     OR TTUP-SHOW-DETAILS
    /// 141800     OR TTUP-DETAILS-NOT-FOUND
    /// 141900     OR TTUP-CONFIRM-DELETE
    /// 142000     OR TTUP-CREATE-NEW-RECORD
    /// 142100         MOVE DFHBMASB           TO FKEY12A  OF CTRTUPAI
    /// 142200     END-IF
    /// 142300     .
    /// ```
    fn p3391_setup_pfkey_attrs(&mut self) -> Result<(), Leave> {
        let action = self.action();
        let i = &mut self.s.ctrtupai;
        i.set_fkeysa(if action == b'9' { DFHBMDAR } else { DFHBMASB });
        if matches!(action, b'S' | b'9') {
            i.set_fkey04a(DFHBMASB);
        }
        if matches!(action, b'N' | b'X') {
            i.set_fkey05a(DFHBMASB);
        }
        if matches!(action, b'N' | b'S' | b'X' | b'9' | b'R') {
            i.set_fkey12a(DFHBMASB);
        }
        Ok(())
    }

    /// `3400-SEND-SCREEN` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1428-1441`).
    ///
    /// ```text
    /// 142800 3400-SEND-SCREEN.
    /// 142900
    /// 143000     MOVE LIT-THISMAPSET         TO CCARD-NEXT-MAPSET
    /// 143100     MOVE LIT-THISMAP            TO CCARD-NEXT-MAP
    /// 143200
    /// 143300     EXEC CICS SEND MAP(CCARD-NEXT-MAP)
    /// 143400                    MAPSET(CCARD-NEXT-MAPSET)
    /// 143500                    FROM(CTRTUPAO)
    /// 143600                    CURSOR
    /// 143700                    ERASE
    /// 143800                    FREEKB
    /// 143900                    RESP(WS-RESP-CD)
    /// 144000     END-EXEC
    /// 144100     .
    /// ```
    fn p3400_send_screen(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_literals;
        self.s
            .cc_work_areas
            .set_ccard_next_mapset(lit.lit_thismapset());
        self.s.cc_work_areas.set_ccard_next_map(lit.lit_thismap());
        let from = self.s.ctrtupao();
        let resp = self.cics.send_map(
            self.s.cc_work_areas.ccard_next_map(),
            self.s.cc_work_areas.ccard_next_mapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `9000-READ-TRANTYPE` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1447-1463`).
    ///
    /// ```text
    /// 144700 9000-READ-TRANTYPE.
    /// 144800
    /// 144900     INITIALIZE TTUP-OLD-DETAILS
    /// 145000
    /// 145100     SET  WS-NO-INFO-MESSAGE      TO TRUE
    /// 145200
    /// 145300     PERFORM 9100-GET-TRANSACTION-TYPE
    /// 145400        THRU 9100-GET-TRANSACTION-TYPE-EXIT
    /// 145500
    /// 145600     IF FLG-TRANFILTER-NOT-OK
    /// 145700        GO TO 9000-READ-TRANTYPE-EXIT
    /// 145800     END-IF
    /// 145900
    /// 146000
    /// 146100     PERFORM 9500-STORE-FETCHED-DATA
    /// 146200        THRU 9500-STORE-FETCHED-DATA-EXIT
    /// 146300     .
    /// ```
    fn p9000_read_trantype(&mut self) -> Result<(), Leave> {
        self.s.ws_this_progcommarea.set_ttup_old_details(b" ");
        self.s.ws_misc_storage.set_ws_info_msg(b" ");
        self.p9100_get_transaction_type()?;
        if self.s.ws_misc_storage.ws_edit_ttyp_flag() == b"0" {
            return Ok(());
        }
        self.p9500_store_fetched_data()
    }

    /// `9100-GET-TRANSACTION-TYPE` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1469-1511`).
    ///
    /// ```text
    /// 146900 9100-GET-TRANSACTION-TYPE.
    /// 147000
    /// 147100*    Read the Card file. Access via alternate index ACCTID
    /// 147200*
    /// 147300     MOVE TTUP-NEW-TTYP-TYPE TO DCL-TR-TYPE
    /// 147400
    /// 147500     EXEC SQL
    /// 147600          SELECT TR_TYPE
    /// 147700                ,TR_DESCRIPTION
    /// 147800            INTO :DCL-TR-TYPE
    /// 147900                ,:DCL-TR-DESCRIPTION
    /// 148000            FROM CARDDEMO.TRANSACTION_TYPE
    /// 148100           WHERE TR_TYPE = :DCL-TR-TYPE
    /// 148200     END-EXEC
    /// 148300
    /// 148400     MOVE SQLCODE                            TO WS-DISP-SQLCODE
    /// 148500
    /// 148600     EVALUATE TRUE
    /// 148700         WHEN SQLCODE = ZERO
    /// 148800            SET FOUND-TRANTYPE-IN-TABLE     TO TRUE
    /// 148900         WHEN SQLCODE = +100
    /// 149000            SET INPUT-ERROR                 TO TRUE
    /// 149100            SET FLG-TRANFILTER-NOT-OK       TO TRUE
    /// 149200            IF WS-RETURN-MSG-OFF
    /// 149300              SET WS-RECORD-NOT-FOUND       TO TRUE
    /// 149400            END-IF
    /// 149500         WHEN SQLCODE < 0
    /// 149600            SET INPUT-ERROR                 TO TRUE
    /// 149700            SET FLG-TRANFILTER-NOT-OK       TO TRUE
    /// 149800            IF WS-RETURN-MSG-OFF
    /// 149900              STRING
    /// 150000              'Error accessing:'
    /// 150100              ' TRANSACTION_TYPE table. SQLCODE:'
    /// 150200              WS-DISP-SQLCODE
    /// 150300              ':'
    /// 150400              SQLERRM OF SQLCA
    /// 150500              DELIMITED BY SIZE
    /// 150600              INTO WS-RETURN-MSG
    /// 150700              END-STRING
    /// 150800            END-IF
    /// 150900     END-EVALUATE
    /// 151000     EXIT
    /// 151100     .
    /// ```
    fn p9100_get_transaction_type(&mut self) -> Result<(), Leave> {
        let d = &mut self.s.dcltransaction_type;
        d.set_dcl_tr_type(self.s.ws_this_progcommarea.ttup_new_ttyp_type());
        let key = d.dcl_tr_type().to_vec();
        let mut kind = key.clone();
        let mut description = d.dcl_tr_description().to_vec();
        let code = self.cics.sql(
            "SELECT TR_TYPE ,TR_DESCRIPTION FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?",
            &[Host::char(&key)],
            &mut [Into::char(&mut kind), Into::varchar(&mut description)],
        );
        d.set_dcl_tr_type(&kind);
        d.set_dcl_tr_description(&description);
        self.show_code(code);
        let m = &mut self.s.ws_misc_storage;
        if code == 0 {
            m.set_ws_trantype_master_read_flag(b"1");
            return Ok(());
        }
        m.set_ws_input_flag(b"1");
        m.set_ws_edit_ttyp_flag(b"0");
        if code == 100 {
            self.message_if_off(&[NOT_FOUND]);
        } else if self.says(b"") {
            self.sql_message(
                &[b"Error accessing:", b" TRANSACTION_TYPE table. SQLCODE:"],
                1,
            );
        }
        Ok(())
    }

    /// `9500-STORE-FETCHED-DATA` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1517-1527`).
    ///
    /// ```text
    /// 151700 9500-STORE-FETCHED-DATA.
    /// 151800
    /// 151900     INITIALIZE TTUP-OLD-DETAILS
    /// 152000******************************************************************
    /// 152100*    Transaction Type data
    /// 152200******************************************************************
    /// 152300     MOVE DCL-TR-TYPE         TO TTUP-OLD-TTYP-TYPE
    /// 152400     MOVE DCL-TR-DESCRIPTION-TEXT(1: DCL-TR-DESCRIPTION-LEN)
    /// 152500                              TO TTUP-OLD-TTYP-TYPE-DESC
    /// 152600
    /// 152700     .
    /// ```
    fn p9500_store_fetched_data(&mut self) -> Result<(), Leave> {
        let d = &self.s.dcltransaction_type;
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ttup_old_ttyp_type(d.dcl_tr_type());
        // DCL-TR-DESCRIPTION-TEXT(1: DCL-TR-DESCRIPTION-LEN).
        let group = d.dcl_tr_description();
        let length = usize::from(u16::from_be_bytes([group[0], group[1]]));
        p.set_ttup_old_ttyp_type_desc(&group[2..2 + length]);
        Ok(())
    }

    /// `9600-WRITE-PROCESSING` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1531-1592`).
    ///
    /// ```text
    /// 153100 9600-WRITE-PROCESSING.
    /// 153200
    /// 153300*****************************************************************
    /// 153400* Update Transaction Type *
    /// 153500*****************************************************************
    /// 153600*    Issue Update
    /// 153700*
    /// 153800     MOVE TTUP-NEW-TTYP-TYPE TO DCL-TR-TYPE
    /// 153900     MOVE FUNCTION TRIM(TTUP-NEW-TTYP-TYPE-DESC)
    /// 154000                             TO DCL-TR-DESCRIPTION-TEXT
    /// 154100     COMPUTE DCL-TR-DESCRIPTION-LEN
    /// 154200      = FUNCTION LENGTH(TTUP-NEW-TTYP-TYPE-DESC)
    /// 154300
    /// 154400     EXEC SQL
    /// 154500          UPDATE CARDDEMO.TRANSACTION_TYPE
    /// 154600             SET TR_DESCRIPTION = :DCL-TR-DESCRIPTION
    /// 154700           WHERE TR_TYPE = :DCL-TR-TYPE
    /// 154800     END-EXEC
    /// 154900
    /// 155000*****************************************************************
    /// 155100* Did Transaction Type update succeed ?  *
    /// 155200*****************************************************************
    /// 155300     MOVE SQLCODE                       TO WS-DISP-SQLCODE
    /// 155400
    /// 155500     EVALUATE TRUE
    /// 155600         WHEN SQLCODE = ZERO
    /// 155700            EXEC CICS SYNCPOINT END-EXEC
    /// 155800         WHEN SQLCODE = +100
    /// 155900            PERFORM 9700-INSERT-RECORD
    /// 156000               THRU 9700-INSERT-RECORD-EXIT
    /// 156100         WHEN SQLCODE = -911
    /// 156200            SET INPUT-ERROR                    TO TRUE
    /// 156300            IF  WS-RETURN-MSG-OFF
    /// 156400                SET COULD-NOT-LOCK-REC-FOR-UPDATE
    /// 156500                                               TO TRUE
    /// 156600            END-IF
    /// 156700         WHEN SQLCODE < 0
    /// 156800            SET TABLE-UPDATE-FAILED            TO TRUE
    /// 156900              STRING
    /// 157000              'Error updating:'
    /// 157100              ' TRANSACTION_TYPE Table. SQLCODE:'
    /// 157200              WS-DISP-SQLCODE
    /// 157300              ':'
    /// 157400              SQLERRM OF SQLCA
    /// 157500              DELIMITED BY SIZE
    /// 157600              INTO WS-RETURN-MSG
    /// 157700              END-STRING
    /// 157800     END-EVALUATE
    /// 157900
    /// 158000     EVALUATE TRUE
    /// 158100        WHEN COULD-NOT-LOCK-REC-FOR-UPDATE
    /// 158200             SET TTUP-CHANGES-OKAYED-LOCK-ERROR TO TRUE
    /// 158300        WHEN TABLE-UPDATE-FAILED
    /// 158400             SET TTUP-CHANGES-OKAYED-BUT-FAILED TO TRUE
    /// 158500        WHEN DATA-WAS-CHANGED-BEFORE-UPDATE
    /// 158600             SET TTUP-SHOW-DETAILS              TO TRUE
    /// 158700        WHEN OTHER
    /// 158800           SET TTUP-CHANGES-OKAYED-AND-DONE     TO TRUE
    /// 158900     END-EVALUATE
    /// 159000
    /// 159100     EXIT
    /// 159200     .
    /// ```
    fn p9600_write_processing(&mut self) -> Result<(), Leave> {
        let p = &self.s.ws_this_progcommarea;
        let d = &mut self.s.dcltransaction_type;
        d.set_dcl_tr_type(p.ttup_new_ttyp_type());
        d.set_dcl_tr_description_text(trim(p.ttup_new_ttyp_type_desc()));
        // The length of the item, not of what is in it.
        d.set_dcl_tr_description_len(&literal(p.ttup_new_ttyp_type_desc().len() as i32));
        let code = self.cics.sql(
            "UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?",
            &[
                Host::varchar(d.dcl_tr_description()),
                Host::char(d.dcl_tr_type()),
            ],
            &mut [],
        );
        self.show_code(code);
        match code {
            0 => {
                let resp = self.cics.syncpoint(false);
                self.cics.unhandled(resp)?;
            }
            100 => self.p9700_insert_record()?,
            -911 => {
                self.s.ws_misc_storage.set_ws_input_flag(b"1");
                self.message_if_off(&[NOT_LOCKED]);
            }
            _ => {
                self.say(&[UPDATE_FAILED]);
                self.sql_message(
                    &[b"Error updating:", b" TRANSACTION_TYPE Table. SQLCODE:"],
                    1,
                );
            }
        }
        // The message of an update that failed has taken the place of
        // TABLE-UPDATE-FAILED, so the original calls that one done.
        let action = if self.says(NOT_LOCKED) {
            b'L'
        } else if self.says(UPDATE_FAILED) {
            b'F'
        } else if self.says(CHANGED) {
            b'S'
        } else {
            b'C'
        };
        self.set_action(action);
        Ok(())
    }

    /// `9700-INSERT-RECORD` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1596-1620`).
    ///
    /// ```text
    /// 159600 9700-INSERT-RECORD.
    /// 159700     EXEC SQL
    /// 159800          INSERT INTO CARDDEMO.TRANSACTION_TYPE
    /// 159900                     (TR_TYPE, TR_DESCRIPTION)
    /// 160000             VALUES ( :DCL-TR-TYPE
    /// 160100                     ,:DCL-TR-DESCRIPTION)
    /// 160200     END-EXEC
    /// 160300
    /// 160400     EVALUATE TRUE
    /// 160500         WHEN SQLCODE = ZERO
    /// 160600            EXEC CICS SYNCPOINT END-EXEC
    /// 160700         WHEN OTHER
    /// 160800            SET TABLE-UPDATE-FAILED            TO TRUE
    /// 160900              STRING
    /// 161000              'Error inserting record into:'
    /// 161100              ' TRANSACTION_TYPE Table. SQLCODE:'
    /// 161200              WS-DISP-SQLCODE
    /// 161300              ':'
    /// 161400              SQLERRM OF SQLCA
    /// 161500              DELIMITED BY SIZE
    /// 161600              INTO WS-RETURN-MSG
    /// 161700              END-STRING
    /// 161800            GO TO 9700-INSERT-RECORD-EXIT
    /// 161900     END-EVALUATE
    /// 162000     .
    /// ```
    fn p9700_insert_record(&mut self) -> Result<(), Leave> {
        let d = &self.s.dcltransaction_type;
        let code = self.cics.sql(
            "INSERT INTO CARDDEMO.TRANSACTION_TYPE (TR_TYPE, TR_DESCRIPTION) VALUES ( ? ,?)",
            &[
                Host::char(d.dcl_tr_type()),
                Host::varchar(d.dcl_tr_description()),
            ],
            &mut [],
        );
        if code == 0 {
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
            return Ok(());
        }
        // WS-DISP-SQLCODE is still the UPDATE's, 100.
        self.say(&[UPDATE_FAILED]);
        self.sql_message(
            &[
                b"Error inserting record into:",
                b" TRANSACTION_TYPE Table. SQLCODE:",
            ],
            1,
        );
        Ok(())
    }

    /// `9800-DELETE-PROCESSING` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1624-1663`).
    ///
    /// ```text
    /// 162400 9800-DELETE-PROCESSING.
    /// 162500     MOVE TTUP-OLD-TTYP-TYPE TO DCL-TR-TYPE
    /// 162600
    /// 162700     EXEC SQL
    /// 162800          DELETE FROM CARDDEMO.TRANSACTION_TYPE
    /// 162900           WHERE TR_TYPE = :DCL-TR-TYPE
    /// 163000     END-EXEC
    /// 163100
    /// 163200     MOVE SQLCODE                             TO WS-DISP-SQLCODE
    /// 163300
    /// 163400     EVALUATE TRUE
    /// 163500         WHEN SQLCODE = ZERO
    /// 163600            SET TTUP-DELETE-DONE              TO TRUE
    /// 163700            EXEC CICS SYNCPOINT END-EXEC
    /// 163800         WHEN SQLCODE = -532
    /// 163900            SET RECORD-DELETE-FAILED          TO TRUE
    /// 164000              STRING
    /// 164100              'Please delete associated child records first:'
    /// 164200              'SQLCODE :'
    /// 164300              WS-DISP-SQLCODE
    /// 164400              ':'
    /// 164500              SQLERRM OF SQLCA
    /// 164600              SQLERRM OF SQLCA
    /// 164700              DELIMITED BY SIZE
    /// 164800              INTO WS-RETURN-MSG
    /// 164900              END-STRING
    /// 165000         WHEN OTHER
    /// 165100            SET RECORD-DELETE-FAILED          TO TRUE
    /// 165200            SET TTUP-DELETE-FAILED            TO TRUE
    /// 165300              STRING
    /// 165400              'Delete failed with message:'
    /// 165500              'SQLCODE :'
    /// 165600              WS-DISP-SQLCODE
    /// 165700              ':'
    /// 165800              SQLERRM OF SQLCA
    /// 165900              DELIMITED BY SIZE
    /// 166000              INTO WS-RETURN-MSG
    /// 166100              END-STRING
    /// 166200     END-EVALUATE
    /// 166300     .
    /// ```
    fn p9800_delete_processing(&mut self) -> Result<(), Leave> {
        let d = &mut self.s.dcltransaction_type;
        d.set_dcl_tr_type(self.s.ws_this_progcommarea.ttup_old_ttyp_type());
        let code = self.cics.sql(
            "DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?",
            &[Host::char(d.dcl_tr_type())],
            &mut [],
        );
        self.show_code(code);
        match code {
            0 => {
                self.set_action(b'7');
                let resp = self.cics.syncpoint(false);
                self.cics.unhandled(resp)?;
            }
            -532 => {
                self.say(&[DELETE_FAILED]);
                let what = b"Please delete associated child records first:";
                self.sql_message(&[what, b"SQLCODE :"], 2);
            }
            _ => {
                self.say(&[DELETE_FAILED]);
                self.set_action(b'6');
                self.sql_message(&[b"Delete failed with message:", b"SQLCODE :"], 1);
            }
        }
        Ok(())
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

    /// `ABEND-ROUTINE` (`app-transaction-type-db2/cbl/COTRTUPC.cbl:1675-1698`).
    ///
    /// ```text
    /// 167500 ABEND-ROUTINE.
    /// 167600
    /// 167700     IF ABEND-MSG EQUAL LOW-VALUES
    /// 167800        MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG
    /// 167900     END-IF
    /// 168000
    /// 168100     MOVE LIT-THISPGM       TO ABEND-CULPRIT
    /// 168200     MOVE '9999'            TO ABEND-CODE
    /// 168300
    /// 168400     EXEC CICS SEND
    /// 168500                      FROM (ABEND-DATA)
    /// 168600                      LENGTH(LENGTH OF ABEND-DATA)
    /// 168700                      NOHANDLE
    /// 168800                      ERASE
    /// 168900     END-EXEC
    /// 169000
    /// 169100     EXEC CICS HANDLE ABEND
    /// 169200          CANCEL
    /// 169300     END-EXEC
    /// 169400
    /// 169500     EXEC CICS ABEND
    /// 169600          ABCODE(ABEND-CODE)
    /// 169700     END-EXEC
    /// 169800     .
    /// ```
    fn abend_routine(&mut self) -> Result<(), Leave> {
        let a = &mut self.s.abend_data;
        if a.abend_msg().iter().all(|&b| b == 0) {
            a.set_abend_msg(b"UNEXPECTED ABEND OCCURRED.");
        }
        a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
        a.set_abend_code(b"9999");
        self.cics.send_text(a.as_bytes(), false, &["ERASE"]);
        self.cics.handle("ABEND CANCEL");
        Err(self.cics.abend(b"9999").into())
    }
}
