//! COCRDUPC, an online (CICS) program, ported to Rust from
//! `cbl/COCRDUPC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method: GO TO one is `return Ok(())`.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{blank, literal, string_into};
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ccrdupao::Ccrdupao;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;

/// Attributes and extended colours (`cics/DFHBMSCA.cpy`).
const DFHBMFSE: &[u8] = b"A";
const DFHBMDAR: &[u8] = b"<";
const DFHDFCOL: &[u8] = b"\0";
const DFHRED: &[u8] = b"2";
const DFHBMPRF: &[u8] = b"/";
const DFHBMBRY: &[u8] = b"H";

/// WS-INFO-MSG: `FOUND-CARDS-FOR-ACCOUNT`, `PROMPT-FOR-SEARCH-KEYS`,
/// `PROMPT-FOR-CHANGES`, `PROMPT-FOR-CONFIRMATION`,
/// `CONFIRM-UPDATE-SUCCESS`, `INFORM-FAILURE`.
const FOUND: &[u8] = b"Details of selected card shown above";
const PROMPT: &[u8] = b"Please enter Account and Card Number";
const PROMPT_CHANGES: &[u8] = b"Update card details presented above.";
const PROMPT_CONFIRM: &[u8] = b"Changes validated.Press F5 to save";
const SUCCESS: &[u8] = b"Changes committed to database";
const FAILURE: &[u8] = b"Changes unsuccessful. Please try again";

/// WS-RETURN-MSG: `NO-CHANGES-DETECTED`, `COULD-NOT-LOCK-FOR-UPDATE`,
/// `DATA-WAS-CHANGED-BEFORE-UPDATE`, `LOCKED-BUT-UPDATE-FAILED`, which the
/// program also tests, and `CARD-STATUS-MUST-BE-YES-NO`,
/// `CARD-EXPIRY-MONTH-NOT-VALID`, `CARD-EXPIRY-YEAR-NOT-VALID`.
const NO_CHANGES: &[u8] = b"No change detected with respect to values fetched.";
const NOT_LOCKED: &[u8] = b"Could not lock record for update";
const CHANGED: &[u8] = b"Record changed by some one else. Please review";
const NOT_UPDATED: &[u8] = b"Update of record failed";
const STATUS: &[u8] = b"Card Active Status must be Y or N";
const MONTH: &[u8] = b"Card expiry month must be between 1 and 12";
const YEAR: &[u8] = b"Invalid card expiry year";

/// What was typed into a field, low-values for `*` or nothing (spaces).
fn typed(field: &[u8]) -> Vec<u8> {
    let star = field.starts_with(b"*") && field[1..].iter().all(|&b| b == b' ');
    if star || field.iter().all(|&b| b == b' ') {
        vec![0; field.len()]
    } else {
        field.to_vec()
    }
}

/// Low-values, spaces or ZEROS.
fn nothing(field: &[u8]) -> bool {
    blank(field) || field.iter().all(|&b| b == b'0')
}

/// An alphanumeric item moved to a number of as many digits.
fn number(digits: &[u8]) -> Field {
    let mut number = Field::new(Pic::new(digits.len() as u32, 0, false, Usage::Display));
    move_alphanumeric(digits, &mut number);
    number
}
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COCRDUPC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COCRDUPC.cbl:366`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.p0000_main() {
            // HANDLE ABEND LABEL(ABEND-ROUTINE).
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_routine(),
            done => done,
        }
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Ccrdupao)) {
        let mut view = self.s.ccrdupao();
        change(&mut view);
        self.s.set_ccrdupao(&view);
    }

    /// `CDEMO-PGM-CONTEXT`: 0 is `CDEMO-PGM-ENTER`, 1 `CDEMO-PGM-REENTER`.
    fn context(&self) -> i64 {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole()
    }

    /// `SET CDEMO-PGM-ENTER` or `CDEMO-PGM-REENTER TO TRUE`.
    fn set_context(&mut self, value: i32) {
        self.s
            .carddemo_commarea
            .set_cdemo_pgm_context(&literal(value));
    }

    /// `DFHCOMMAREA(from + 1:len)`: past EIBCALEN there are low-values.
    fn passed(&self, from: usize, len: usize) -> Vec<u8> {
        let given = self.commarea.iter().skip(from).copied();
        given.chain(std::iter::repeat(0)).take(len).collect()
    }

    /// RESP and RESP2 of a command into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) {
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        self.s.ws_misc_storage.set_ws_reas_cd(&literal(0));
    }

    /// WS-RESP-CD and WS-REAS-CD moved to ERROR-RESP and ERROR-RESP2: the
    /// nine digits, left-justified.
    fn show_resp(&mut self, resp: i32) {
        self.s
            .ws_misc_storage
            .set_error_resp(format!("{resp:09}").as_bytes());
        self.s.ws_misc_storage.set_error_resp2(b"000000000");
    }

    /// `WS-RETURN-MSG-OFF`.
    fn return_msg_off(&self) -> bool {
        self.s
            .ws_misc_storage
            .ws_return_msg()
            .iter()
            .all(|&b| b == b' ')
    }

    /// A message for the user, unless there is one already.
    fn message_if_off(&mut self, text: &[u8]) {
        if self.return_msg_off() {
            self.s.ws_misc_storage.set_ws_return_msg(text);
        }
    }

    /// `SET INPUT-ERROR TO TRUE`.
    fn input_error(&mut self) {
        self.s.ws_misc_storage.set_ws_input_flag(b"1");
    }

    /// `WS-FILE-ERROR-MESSAGE` for a READ of `file`.
    fn file_error(&mut self, file: &[u8], resp: i32) -> Vec<u8> {
        self.show_resp(resp);
        let m = &mut self.s.ws_misc_storage;
        m.set_error_opname(b"READ");
        m.set_error_file(file);
        m.ws_file_error_message().to_vec()
    }

    /// `CCUP-CHANGE-ACTION`: low-values or a space, the details are not
    /// fetched; S, they are shown; E, the changes are not ok; N, ok but not
    /// confirmed; C, done; L, the record could not be locked; F, the
    /// update failed.
    fn action(&self) -> u8 {
        self.s.ws_this_progcommarea.ccup_change_action()[0]
    }

    fn set_action(&mut self, action: u8) {
        self.s
            .ws_this_progcommarea
            .set_ccup_change_action(&[action]);
    }

    /// `CCUP-DETAILS-NOT-FETCHED`.
    fn not_fetched(&self) -> bool {
        matches!(self.action(), 0 | b' ')
    }

    /// WS-RETURN-MSG is this message.
    fn returned(&self, message: &[u8]) -> bool {
        let shown = self.s.ws_misc_storage.ws_return_msg();
        shown.starts_with(message) && shown[message.len()..].iter().all(|&b| b == b' ')
    }

    /// `INPUT-ERROR`.
    fn wrong_input(&self) -> bool {
        self.s.ws_misc_storage.ws_input_flag() == b"1"
    }

    /// The card list sent the user here, with a card it has checked.
    fn sent_by_card_list(&self) -> bool {
        self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_literals.lit_cclistpgm()
    }

    /// The user's last screen was the card list.
    fn list_was_last(&self) -> bool {
        self.s.carddemo_commarea.cdemo_last_mapset() == self.s.ws_literals.lit_cclistmapset()
    }

    /// `INSPECT CARD-EMBOSSED-NAME CONVERTING LIT-LOWER TO LIT-UPPER`.
    fn upper_name(&mut self) {
        let name = self.s.card_record.card_embossed_name().to_ascii_uppercase();
        self.s.card_record.set_card_embossed_name(&name);
    }

    /// The record's CVV, name, expiry date and status into CCUP-OLD-DETAILS.
    fn keep_record(&mut self) {
        let card = &self.s.card_record;
        let old = &mut self.s.ws_this_progcommarea;
        old.set_ccup_old_cvv_cd(&card.card_cvv_cd_stored().bytes);
        old.set_ccup_old_crdname(card.card_embossed_name());
        let expiry = card.card_expiraion_date();
        old.set_ccup_old_expyear(&expiry[..4]);
        old.set_ccup_old_expmon(&expiry[5..7]);
        old.set_ccup_old_expday(&expiry[8..10]);
        old.set_ccup_old_crdstcd(card.card_active_status());
    }

    /// `0000-MAIN` (`cbl/COCRDUPC.cbl:367-544`).
    ///
    /// ```text
    ///        0000-MAIN.
    ///
    ///
    ///            EXEC CICS HANDLE ABEND
    ///                      LABEL(ABEND-ROUTINE)
    ///            END-EXEC
    ///
    ///            INITIALIZE CC-WORK-AREA
    ///                       WS-MISC-STORAGE
    ///                       WS-COMMAREA
    ///       *****************************************************************
    ///       * Store our context
    ///       *****************************************************************
    ///            MOVE LIT-THISTRANID       TO WS-TRANID
    ///       *****************************************************************
    ///       * Ensure error message is cleared                               *
    ///       *****************************************************************
    ///            SET WS-RETURN-MSG-OFF  TO TRUE
    ///       *****************************************************************
    ///       * Store passed data if  any                *
    ///       *****************************************************************
    ///            IF EIBCALEN IS EQUAL TO 0
    ///                OR (CDEMO-FROM-PROGRAM = LIT-MENUPGM
    ///                AND NOT CDEMO-PGM-REENTER)
    ///               INITIALIZE CARDDEMO-COMMAREA
    ///                          WS-THIS-PROGCOMMAREA
    ///               SET CDEMO-PGM-ENTER TO TRUE
    ///               SET CCUP-DETAILS-NOT-FETCHED TO TRUE
    ///            ELSE
    ///               MOVE DFHCOMMAREA (1:LENGTH OF CARDDEMO-COMMAREA)  TO
    ///                                 CARDDEMO-COMMAREA
    ///               MOVE DFHCOMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA ) TO
    ///                                 WS-THIS-PROGCOMMAREA
    ///            END-IF
    ///       *****************************************************************
    ///       * Remap PFkeys as needed.
    ///       * Store the Mapped PF Key
    ///       *****************************************************************
    ///            PERFORM YYYY-STORE-PFKEY
    ///               THRU YYYY-STORE-PFKEY-EXIT
    ///       *****************************************************************
    ///       * Check the AID to see if its valid at this point               *
    ///       * F3 - Exit
    ///       * Enter show screen again
    ///       *****************************************************************
    ///            SET PFK-INVALID TO TRUE
    ///            IF CCARD-AID-ENTER OR
    ///               CCARD-AID-PFK03 OR
    ///               (CCARD-AID-PFK05 AND CCUP-CHANGES-OK-NOT-CONFIRMED)
    ///                               OR
    ///               (CCARD-AID-PFK12 AND NOT CCUP-DETAILS-NOT-FETCHED)
    ///               SET PFK-VALID TO TRUE
    ///            END-IF
    ///
    ///            IF PFK-INVALID
    ///               SET CCARD-AID-ENTER TO TRUE
    ///            END-IF
    ///
    ///       *****************************************************************
    ///       * Decide what to do based on inputs received
    ///       *****************************************************************
    ///            EVALUATE TRUE
    ///       ******************************************************************
    ///       *       USER PRESSES PF03 TO EXIT
    ///       *  OR   USER IS DONE WITH UPDATE
    ///       *            XCTL TO CALLING PROGRAM OR MAIN MENU
    ///       ******************************************************************
    ///               WHEN CCARD-AID-PFK03
    ///               WHEN (CCUP-CHANGES-OKAYED-AND-DONE
    ///                AND  CDEMO-LAST-MAPSET   EQUAL LIT-CCLISTMAPSET)
    ///               WHEN (CCUP-CHANGES-FAILED
    ///                AND  CDEMO-LAST-MAPSET   EQUAL LIT-CCLISTMAPSET)
    ///                    SET CCARD-AID-PFK03     TO TRUE
    ///
    ///                    IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    ///                    OR CDEMO-FROM-TRANID    EQUAL SPACES
    ///                       MOVE LIT-MENUTRANID  TO CDEMO-TO-TRANID
    ///                    ELSE
    ///                       MOVE CDEMO-FROM-TRANID  TO CDEMO-TO-TRANID
    ///                    END-IF
    ///
    ///                    IF CDEMO-FROM-PROGRAM   EQUAL LOW-VALUES
    ///                    OR CDEMO-FROM-PROGRAM   EQUAL SPACES
    ///                       MOVE LIT-MENUPGM     TO CDEMO-TO-PROGRAM
    ///                    ELSE
    ///                       MOVE CDEMO-FROM-PROGRAM TO CDEMO-TO-PROGRAM
    ///                    END-IF
    ///
    ///                    MOVE LIT-THISTRANID     TO CDEMO-FROM-TRANID
    ///                    MOVE LIT-THISPGM        TO CDEMO-FROM-PROGRAM
    ///
    ///                    IF CDEMO-LAST-MAPSET    EQUAL LIT-CCLISTMAPSET
    ///                        MOVE ZEROS          TO CDEMO-ACCT-ID
    ///                                               CDEMO-CARD-NUM
    ///                    END-IF
    ///
    ///                    SET  CDEMO-USRTYP-USER  TO TRUE
    ///                    SET  CDEMO-PGM-ENTER    TO TRUE
    ///                    MOVE LIT-THISMAPSET     TO CDEMO-LAST-MAPSET
    ///                    MOVE LIT-THISMAP        TO CDEMO-LAST-MAP
    ///
    ///                    EXEC CICS
    ///                         SYNCPOINT
    ///                    END-EXEC
    ///       *
    ///                    EXEC CICS XCTL
    ///                         PROGRAM (CDEMO-TO-PROGRAM)
    ///                         COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///       ******************************************************************
    ///       *       USER CAME FROM CREDIT CARD LIST SCREEN
    ///       *            SO WE ALREADY HAVE THE FILTER KEYS
    ///       *            FETCH THE ASSSOCIATED CARD DETAILS FOR UPDATE
    ///       ******************************************************************
    ///               WHEN CDEMO-PGM-ENTER
    ///                AND CDEMO-FROM-PROGRAM  EQUAL LIT-CCLISTPGM
    ///               WHEN CCARD-AID-PFK12
    ///                AND CDEMO-FROM-PROGRAM  EQUAL LIT-CCLISTPGM
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    SET INPUT-OK             TO TRUE
    ///                    SET FLG-ACCTFILTER-ISVALID  TO TRUE
    ///                    SET FLG-CARDFILTER-ISVALID  TO TRUE
    ///                    MOVE CDEMO-ACCT-ID       TO CC-ACCT-ID-N
    ///                    MOVE CDEMO-CARD-NUM      TO CC-CARD-NUM-N
    ///                    PERFORM 9000-READ-DATA
    ///                       THRU 9000-READ-DATA-EXIT
    ///                    SET CCUP-SHOW-DETAILS TO TRUE
    ///                    PERFORM 3000-SEND-MAP
    ///                       THRU 3000-SEND-MAP-EXIT
    ///                    GO TO COMMON-RETURN
    ///       ******************************************************************
    ///       *       FRESH ENTRY INTO PROGRAM
    ///       *            ASK THE USER FOR THE KEYS TO FETCH CARD TO BE UPDATED
    ///       ******************************************************************
    ///               WHEN CCUP-DETAILS-NOT-FETCHED
    ///                AND CDEMO-PGM-ENTER
    ///               WHEN CDEMO-FROM-PROGRAM   EQUAL LIT-MENUPGM
    ///                AND NOT CDEMO-PGM-REENTER
    ///                    INITIALIZE WS-THIS-PROGCOMMAREA
    ///                    PERFORM 3000-SEND-MAP THRU
    ///                            3000-SEND-MAP-EXIT
    ///                    SET CDEMO-PGM-REENTER        TO TRUE
    ///                    SET CCUP-DETAILS-NOT-FETCHED TO TRUE
    ///                    GO TO COMMON-RETURN
    ///       ******************************************************************
    ///       *       CARD DATA CHANGES REVIEWED, OKAYED AND DONE SUCESSFULLY
    ///       *            RESET THE SEARCH KEYS
    ///       *            ASK THE USER FOR FRESH SEARCH CRITERIA
    ///       ******************************************************************
    ///               WHEN CCUP-CHANGES-OKAYED-AND-DONE
    ///               WHEN CCUP-CHANGES-FAILED
    ///                    INITIALIZE WS-THIS-PROGCOMMAREA
    ///                               WS-MISC-STORAGE
    ///                               CDEMO-ACCT-ID
    ///                               CDEMO-CARD-NUM
    ///                    SET CDEMO-PGM-ENTER            TO TRUE
    ///                    PERFORM 3000-SEND-MAP THRU
    ///                            3000-SEND-MAP-EXIT
    ///                    SET CDEMO-PGM-REENTER          TO TRUE
    ///                    SET CCUP-DETAILS-NOT-FETCHED   TO TRUE
    ///                    GO TO COMMON-RETURN
    ///       ******************************************************************
    ///       *      CARD DATA HAS BEEN PRESENTED TO USER
    ///       *            CHECK THE USER INPUTS
    ///       *            DECIDE WHAT TO DO
    ///       *            PRESENT NEXT STEPS TO USER
    ///       ******************************************************************
    ///               WHEN OTHER
    ///                    PERFORM 1000-PROCESS-INPUTS
    ///                       THRU 1000-PROCESS-INPUTS-EXIT
    ///                    PERFORM 2000-DECIDE-ACTION
    ///                       THRU 2000-DECIDE-ACTION-EXIT
    ///                    PERFORM 3000-SEND-MAP
    ///                       THRU 3000-SEND-MAP-EXIT
    ///                    GO TO COMMON-RETURN
    ///            END-EVALUATE
    ///            .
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

        let from_menu =
            self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_literals.lit_menupgm();
        if self.cics.eib.calen() == 0 || (from_menu && self.context() != 1) {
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
        // Any other key is taken for ENTER.
        let valid = match self.s.cc_work_areas.ccard_aid() {
            b"PFK03" => true,
            b"PFK05" => self.action() == b'N',
            b"PFK12" => !self.not_fetched(),
            _ => false,
        };
        if !valid {
            self.s.cc_work_areas.set_ccard_aid(b"ENTER");
        }

        let ended = matches!(self.action(), b'C' | b'L' | b'F');
        let cancelled = self.s.cc_work_areas.ccard_aid() == b"PFK12";
        if self.s.cc_work_areas.ccard_aid() == b"PFK03" || (ended && self.list_was_last()) {
            self.s.cc_work_areas.set_ccard_aid(b"PFK03");
            // To the program that called this one, or the main menu.
            let lit = &self.s.ws_literals;
            let c = &mut self.s.carddemo_commarea;
            let tranid = if blank(c.cdemo_from_tranid()) {
                lit.lit_menutranid().to_vec()
            } else {
                c.cdemo_from_tranid().to_vec()
            };
            c.set_cdemo_to_tranid(&tranid);
            let program = if blank(c.cdemo_from_program()) {
                lit.lit_menupgm().to_vec()
            } else {
                c.cdemo_from_program().to_vec()
            };
            c.set_cdemo_to_program(&program);
            c.set_cdemo_from_tranid(lit.lit_thistranid());
            c.set_cdemo_from_program(lit.lit_thispgm());
            c.set_cdemo_user_type(b"U");
            c.set_cdemo_pgm_context(&literal(0));
            if c.cdemo_last_mapset() == lit.lit_cclistmapset() {
                c.set_cdemo_acct_id(&literal(0));
                c.set_cdemo_card_num(&literal(0));
            }
            c.set_cdemo_last_mapset(lit.lit_thismapset());
            c.set_cdemo_last_map(lit.lit_thismap());
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
            let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
            self.cics.unhandled(resp)?;
            return Err(Leave::Ended);
        }
        if (self.context() == 0 || cancelled) && self.sent_by_card_list() {
            self.set_context(1);
            let m = &mut self.s.ws_misc_storage;
            m.set_ws_input_flag(b"0");
            m.set_ws_edit_acct_flag(b"1");
            m.set_ws_edit_card_flag(b"1");
            let c = &self.s.carddemo_commarea;
            let w = &mut self.s.cc_work_areas;
            w.move_cc_acct_id_n(&mut c.cdemo_acct_id_stored());
            w.move_cc_card_num_n(&mut c.cdemo_card_num_stored());
            self.p9000_read_data()?;
            self.set_action(b'S');
            self.p3000_send_map()?;
            return self.common_return();
        }
        let from_menu =
            self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_literals.lit_menupgm();
        if (self.not_fetched() && self.context() == 0) || (from_menu && self.context() != 1) {
            self.s.ws_this_progcommarea.initialize();
            self.p3000_send_map()?;
            self.set_context(1);
            self.set_action(0);
        } else if ended {
            // The next card to change.
            self.s.ws_this_progcommarea.initialize();
            self.s.ws_misc_storage.initialize();
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            self.s.carddemo_commarea.set_cdemo_card_num(&literal(0));
            self.set_context(0);
            self.p3000_send_map()?;
            self.set_context(1);
            self.set_action(0);
        } else {
            self.p1000_process_inputs()?;
            self.p2000_decide_action()?;
            self.p3000_send_map()?;
        }
        self.common_return()
    }

    /// `COMMON-RETURN` (`cbl/COCRDUPC.cbl:546-559`).
    ///
    /// ```text
    ///        COMMON-RETURN.
    ///            MOVE WS-RETURN-MSG     TO CCARD-ERROR-MSG
    ///
    ///            MOVE  CARDDEMO-COMMAREA    TO WS-COMMAREA
    ///            MOVE  WS-THIS-PROGCOMMAREA TO
    ///                   WS-COMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA )
    ///
    ///            EXEC CICS RETURN
    ///                 TRANSID (LIT-THISTRANID)
    ///                 COMMAREA (WS-COMMAREA)
    ///                 LENGTH(LENGTH OF WS-COMMAREA)
    ///            END-EXEC
    ///            .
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

    /// `1000-PROCESS-INPUTS` (`cbl/COCRDUPC.cbl:564-573`).
    ///
    /// ```text
    ///        1000-PROCESS-INPUTS.
    ///            PERFORM 1100-RECEIVE-MAP
    ///               THRU 1100-RECEIVE-MAP-EXIT
    ///            PERFORM 1200-EDIT-MAP-INPUTS
    ///               THRU 1200-EDIT-MAP-INPUTS-EXIT
    ///            MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG
    ///            MOVE LIT-THISPGM    TO CCARD-NEXT-PROG
    ///            MOVE LIT-THISMAPSET TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP    TO CCARD-NEXT-MAP
    ///            .
    /// ```
    fn p1000_process_inputs(&mut self) -> Result<(), Leave> {
        self.p1100_receive_map()?;
        self.p1200_edit_map_inputs()?;
        let lit = &self.s.ws_literals;
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_error_msg(self.s.ws_misc_storage.ws_return_msg());
        w.set_ccard_next_prog(lit.lit_thispgm());
        w.set_ccard_next_mapset(lit.lit_thismapset());
        w.set_ccard_next_map(lit.lit_thismap());
        Ok(())
    }

    /// `1100-RECEIVE-MAP` (`cbl/COCRDUPC.cbl:578-636`).
    ///
    /// ```text
    ///        1100-RECEIVE-MAP.
    ///            EXEC CICS RECEIVE MAP(LIT-THISMAP)
    ///                      MAPSET(LIT-THISMAPSET)
    ///                      INTO(CCRDUPAI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            INITIALIZE CCUP-NEW-DETAILS
    ///
    ///       *    REPLACE * WITH LOW-VALUES
    ///            IF  ACCTSIDI OF CCRDUPAI = '*'
    ///            OR  ACCTSIDI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CC-ACCT-ID
    ///                                              CCUP-NEW-ACCTID
    ///            ELSE
    ///                MOVE ACCTSIDI OF CCRDUPAI TO  CC-ACCT-ID
    ///                                              CCUP-NEW-ACCTID
    ///            END-IF
    ///
    ///            IF  CARDSIDI OF CCRDUPAI = '*'
    ///            OR  CARDSIDI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CC-CARD-NUM
    ///                                              CCUP-NEW-CARDID
    ///            ELSE
    ///                MOVE CARDSIDI OF CCRDUPAI TO  CC-CARD-NUM
    ///                                              CCUP-NEW-CARDID
    ///            END-IF
    ///
    ///            IF  CRDNAMEI OF CCRDUPAI = '*'
    ///            OR  CRDNAMEI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CCUP-NEW-CRDNAME
    ///            ELSE
    ///                MOVE CRDNAMEI OF CCRDUPAI TO  CCUP-NEW-CRDNAME
    ///            END-IF
    ///
    ///            IF  CRDSTCDI OF CCRDUPAI = '*'
    ///            OR  CRDSTCDI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CCUP-NEW-CRDSTCD
    ///            ELSE
    ///                MOVE CRDSTCDI OF CCRDUPAI TO  CCUP-NEW-CRDSTCD
    ///            END-IF
    ///
    ///            MOVE EXPDAYI     OF CCRDUPAI  TO  CCUP-NEW-EXPDAY
    ///
    ///            IF  EXPMONI OF CCRDUPAI = '*'
    ///            OR  EXPMONI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CCUP-NEW-EXPMON
    ///            ELSE
    ///                MOVE EXPMONI OF CCRDUPAI  TO  CCUP-NEW-EXPMON
    ///            END-IF
    ///
    ///            IF  EXPYEARI OF CCRDUPAI = '*'
    ///            OR  EXPYEARI OF CCRDUPAI = SPACES
    ///                MOVE LOW-VALUES           TO  CCUP-NEW-EXPYEAR
    ///            ELSE
    ///                MOVE EXPYEARI OF CCRDUPAI TO  CCUP-NEW-EXPYEAR
    ///            END-IF
    ///            .
    /// ```
    fn p1100_receive_map(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_literals.lit_thismap(),
            self.s.ws_literals.lit_thismapset(),
            self.s.ccrdupai.as_bytes_mut(),
        );
        self.responded(resp);

        let i = &self.s.ccrdupai;
        let w = &mut self.s.cc_work_areas;
        let p = &mut self.s.ws_this_progcommarea;
        // INITIALIZE CCUP-NEW-DETAILS. CCUP-NEW-CVV-CD stays blank: the
        // screen has no CVV.
        p.set_ccup_new_details(b" ");
        w.set_cc_acct_id(&typed(i.acctsidi()));
        p.set_ccup_new_acctid(&typed(i.acctsidi()));
        w.set_cc_card_num(&typed(i.cardsidi()));
        p.set_ccup_new_cardid(&typed(i.cardsidi()));
        p.set_ccup_new_crdname(&typed(i.crdnamei()));
        p.set_ccup_new_crdstcd(&typed(i.crdstcdi()));
        p.set_ccup_new_expday(i.expdayi());
        p.set_ccup_new_expmon(&typed(i.expmoni()));
        p.set_ccup_new_expyear(&typed(i.expyeari()));
        Ok(())
    }

    /// `1200-EDIT-MAP-INPUTS` (`cbl/COCRDUPC.cbl:641-715`).
    ///
    /// ```text
    ///        1200-EDIT-MAP-INPUTS.
    ///
    ///            SET INPUT-OK                  TO TRUE
    ///
    ///            IF  CCUP-DETAILS-NOT-FETCHED
    ///       *        VALIDATE THE SEARCH KEYS
    ///                PERFORM 1210-EDIT-ACCOUNT
    ///                   THRU 1210-EDIT-ACCOUNT-EXIT
    ///
    ///                PERFORM 1220-EDIT-CARD
    ///                   THRU 1220-EDIT-CARD-EXIT
    ///
    ///                MOVE LOW-VALUES                 TO CCUP-NEW-CARDDATA
    ///
    ///       *       IF THE SEARCH CONDITIONS HAVE PROBLEMS SKIP OTHER EDITS
    ///                IF  FLG-ACCTFILTER-BLANK
    ///                AND FLG-CARDFILTER-BLANK
    ///                    SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE
    ///                END-IF
    ///
    ///                GO TO 1200-EDIT-MAP-INPUTS-EXIT
    ///
    ///            ELSE
    ///                CONTINUE
    ///            END-IF
    ///
    ///       *    SEARCH KEYS ALREADY VALIDATED AND DATA FETCHED
    ///            SET FOUND-CARDS-FOR-ACCOUNT TO TRUE
    ///            SET FLG-ACCTFILTER-ISVALID  TO TRUE
    ///            SET FLG-CARDFILTER-ISVALID  TO TRUE
    ///            MOVE CCUP-OLD-ACCTID     TO CDEMO-ACCT-ID
    ///            MOVE CCUP-OLD-CARDID     TO CDEMO-CARD-NUM
    ///            MOVE CCUP-OLD-CRDNAME    TO CARD-EMBOSSED-NAME
    ///            MOVE CCUP-OLD-CRDSTCD    TO CARD-ACTIVE-STATUS
    ///            MOVE CCUP-OLD-EXPDAY     TO CARD-EXPIRY-DAY
    ///            MOVE CCUP-OLD-EXPMON     TO CARD-EXPIRY-MONTH
    ///            MOVE CCUP-OLD-EXPYEAR    TO CARD-EXPIRY-YEAR
    ///
    ///       *    NEW DATA IS SAME AS OLD DATA
    ///            IF  (FUNCTION UPPER-CASE(CCUP-NEW-CARDDATA) EQUAL
    ///                 FUNCTION UPPER-CASE(CCUP-OLD-CARDDATA))
    ///                SET NO-CHANGES-DETECTED TO TRUE
    ///            END-IF
    ///
    ///            IF  NO-CHANGES-DETECTED
    ///            OR  CCUP-CHANGES-OK-NOT-CONFIRMED
    ///            OR  CCUP-CHANGES-OKAYED-AND-DONE
    ///                SET FLG-CARDNAME-ISVALID    TO TRUE
    ///                SET FLG-CARDSTATUS-ISVALID  TO TRUE
    ///                SET FLG-CARDEXPMON-ISVALID  TO TRUE
    ///                SET FLG-CARDEXPYEAR-ISVALID TO TRUE
    ///                GO TO 1200-EDIT-MAP-INPUTS-EXIT
    ///            END-IF
    ///
    ///
    ///            SET CCUP-CHANGES-NOT-OK    TO TRUE
    ///
    ///            PERFORM 1230-EDIT-NAME
    ///               THRU 1230-EDIT-NAME-EXIT
    ///
    ///            PERFORM 1240-EDIT-CARDSTATUS
    ///               THRU 1240-EDIT-CARDSTATUS-EXIT
    ///
    ///            PERFORM 1250-EDIT-EXPIRY-MON
    ///               THRU 1250-EDIT-EXPIRY-MON-EXIT
    ///
    ///            PERFORM 1260-EDIT-EXPIRY-YEAR
    ///               THRU 1260-EDIT-EXPIRY-YEAR-EXIT
    ///
    ///            IF INPUT-ERROR
    ///               CONTINUE
    ///            ELSE
    ///               SET CCUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p1200_edit_map_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        if self.not_fetched() {
            self.p1210_edit_account()?;
            self.p1220_edit_card()?;
            let p = &mut self.s.ws_this_progcommarea;
            p.set_ccup_new_carddata(&vec![0; p.ccup_new_carddata().len()]);
            let m = &mut self.s.ws_misc_storage;
            if m.ws_edit_acct_flag() == b" " && m.ws_edit_card_flag() == b" " {
                m.set_ws_return_msg(b"No input received");
            }
            return Ok(());
        }

        let m = &mut self.s.ws_misc_storage;
        m.set_ws_info_msg(FOUND);
        m.set_ws_edit_acct_flag(b"1");
        m.set_ws_edit_card_flag(b"1");
        let p = &self.s.ws_this_progcommarea;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_acct_id(&number(p.ccup_old_acctid()));
        c.set_cdemo_card_num(&number(p.ccup_old_cardid()));
        let card = &mut self.s.card_record;
        card.set_card_embossed_name(p.ccup_old_crdname());
        card.set_card_active_status(p.ccup_old_crdstcd());
        m.set_card_expiry_day(p.ccup_old_expday());
        m.set_card_expiry_month(p.ccup_old_expmon());
        m.set_card_expiry_year(p.ccup_old_expyear());

        if p.ccup_new_carddata()
            .eq_ignore_ascii_case(p.ccup_old_carddata())
        {
            m.set_ws_return_msg(NO_CHANGES);
        }
        if self.returned(NO_CHANGES) || matches!(self.action(), b'N' | b'C') {
            let m = &mut self.s.ws_misc_storage;
            m.set_ws_edit_cardname_flag(b"1");
            m.set_ws_edit_cardstatus_flag(b"1");
            m.set_ws_edit_cardexpmon_flag(b"1");
            m.set_ws_edit_cardexpyear_flag(b"1");
            return Ok(());
        }

        self.set_action(b'E');
        self.p1230_edit_name()?;
        self.p1240_edit_cardstatus()?;
        self.p1250_edit_expiry_mon()?;
        self.p1260_edit_expiry_year()?;
        if !self.wrong_input() {
            self.set_action(b'N');
        }
        Ok(())
    }

    /// `1210-EDIT-ACCOUNT` (`cbl/COCRDUPC.cbl:721-756`).
    ///
    /// ```text
    ///        1210-EDIT-ACCOUNT.
    ///            SET FLG-ACCTFILTER-NOT-OK TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-ACCT-ID   EQUAL LOW-VALUES
    ///            OR CC-ACCT-ID   EQUAL SPACES
    ///            OR CC-ACCT-ID-N EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ACCTFILTER-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET WS-PROMPT-FOR-ACCT TO TRUE
    ///               END-IF
    ///               MOVE ZEROES       TO CDEMO-ACCT-ID
    ///               MOVE LOW-VALUES   TO CCUP-NEW-ACCTID
    ///               GO TO  1210-EDIT-ACCOUNT-EXIT
    ///            END-IF
    ///       *
    ///       *    Not numeric
    ///       *    Not 11 characters
    ///            IF CC-ACCT-ID  IS NOT NUMERIC
    ///               SET INPUT-ERROR TO TRUE
    ///               SET FLG-ACCTFILTER-NOT-OK TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                 MOVE
    ///               'ACCOUNT FILTER,IF SUPPLIED MUST BE A 11 DIGIT NUMBER'
    ///                               TO WS-RETURN-MSG
    ///               END-IF
    ///               MOVE ZERO       TO CDEMO-ACCT-ID
    ///               MOVE LOW-VALUES TO CCUP-NEW-ACCTID
    ///               GO TO 1210-EDIT-ACCOUNT-EXIT
    ///            ELSE
    ///               MOVE CC-ACCT-ID TO CDEMO-ACCT-ID
    ///                                  CCUP-NEW-ACCTID
    ///               SET FLG-ACCTFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p1210_edit_account(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
        let w = &self.s.cc_work_areas;
        let acct = w.cc_acct_id().to_vec();
        if blank(&acct) || w.cc_acct_id_n_stored().whole() == 0 {
            self.input_error();
            self.s.ws_misc_storage.set_ws_edit_acct_flag(b" ");
            self.message_if_off(b"Account number not provided");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
        } else if !acct.iter().all(u8::is_ascii_digit) {
            self.input_error();
            self.message_if_off(b"ACCOUNT FILTER,IF SUPPLIED MUST BE A 11 DIGIT NUMBER");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
        } else {
            // CC-ACCT-ID holds eleven digits, as CC-ACCT-ID-N does.
            self.s
                .carddemo_commarea
                .move_cdemo_acct_id(&mut w.cc_acct_id_n_stored());
            self.s.ws_misc_storage.set_ws_edit_acct_flag(b"1");
        }

        let acct = match self.s.ws_misc_storage.ws_edit_acct_flag() {
            b"1" => acct,
            _ => vec![0; acct.len()],
        };
        self.s.ws_this_progcommarea.set_ccup_new_acctid(&acct);
        Ok(())
    }

    /// `1220-EDIT-CARD` (`cbl/COCRDUPC.cbl:762-800`).
    ///
    /// ```text
    ///        1220-EDIT-CARD.
    ///       *    Not numeric
    ///       *    Not 16 characters
    ///            SET FLG-CARDFILTER-NOT-OK TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-CARD-NUM   EQUAL LOW-VALUES
    ///            OR CC-CARD-NUM   EQUAL SPACES
    ///            OR CC-CARD-NUM-N EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDFILTER-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET WS-PROMPT-FOR-CARD TO TRUE
    ///               END-IF
    ///
    ///               MOVE ZEROES        TO CDEMO-CARD-NUM
    ///                                    CCUP-NEW-CARDID
    ///               GO TO  1220-EDIT-CARD-EXIT
    ///            END-IF
    ///       *
    ///       *    Not numeric
    ///       *    Not 16 characters
    ///            IF CC-CARD-NUM  IS NOT NUMERIC
    ///               SET INPUT-ERROR TO TRUE
    ///               SET FLG-CARDFILTER-NOT-OK TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  MOVE
    ///               'CARD ID FILTER,IF SUPPLIED MUST BE A 16 DIGIT NUMBER'
    ///                                  TO WS-RETURN-MSG
    ///               END-IF
    ///               MOVE ZERO          TO CDEMO-CARD-NUM
    ///               MOVE LOW-VALUES    TO CCUP-NEW-CARDID
    ///               GO TO 1220-EDIT-CARD-EXIT
    ///            ELSE
    ///               MOVE CC-CARD-NUM-N TO CDEMO-CARD-NUM
    ///               MOVE CC-CARD-NUM   TO CCUP-NEW-CARDID
    ///               SET FLG-CARDFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p1220_edit_card(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_edit_card_flag(b"0");
        let w = &self.s.cc_work_areas;
        let card = w.cc_card_num().to_vec();
        if blank(&card) || w.cc_card_num_n_stored().whole() == 0 {
            self.input_error();
            self.s.ws_misc_storage.set_ws_edit_card_flag(b" ");
            self.message_if_off(b"Card number not provided");
            self.s.carddemo_commarea.set_cdemo_card_num(&literal(0));
        } else if !card.iter().all(u8::is_ascii_digit) {
            self.input_error();
            self.message_if_off(b"CARD ID FILTER,IF SUPPLIED MUST BE A 16 DIGIT NUMBER");
            self.s.carddemo_commarea.set_cdemo_card_num(&literal(0));
        } else {
            self.s
                .carddemo_commarea
                .move_cdemo_card_num(&mut w.cc_card_num_n_stored());
            self.s.ws_misc_storage.set_ws_edit_card_flag(b"1");
        }

        let card = match self.s.ws_misc_storage.ws_edit_card_flag() {
            b"1" => card,
            b" " => vec![b'0'; card.len()],
            _ => vec![0; card.len()],
        };
        self.s.ws_this_progcommarea.set_ccup_new_cardid(&card);
        Ok(())
    }

    /// `1230-EDIT-NAME` (`cbl/COCRDUPC.cbl:806-840`).
    ///
    /// ```text
    ///        1230-EDIT-NAME.
    ///       *    Not BLANK
    ///            SET FLG-CARDNAME-NOT-OK      TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CCUP-NEW-CRDNAME   EQUAL LOW-VALUES
    ///            OR CCUP-NEW-CRDNAME   EQUAL SPACES
    ///            OR CCUP-NEW-CRDNAME   EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDNAME-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET WS-PROMPT-FOR-NAME TO TRUE
    ///               END-IF
    ///               GO TO  1230-EDIT-NAME-EXIT
    ///            END-IF
    ///
    ///       *    Only Alphabets and space allowed
    ///            MOVE CCUP-NEW-CRDNAME        TO CARD-NAME-CHECK
    ///            INSPECT CARD-NAME-CHECK
    ///              CONVERTING LIT-ALL-ALPHA-FROM
    ///                      TO LIT-ALL-SPACES-TO
    ///
    ///            IF FUNCTION LENGTH(FUNCTION TRIM(CARD-NAME-CHECK)) = 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDNAME-NOT-OK   TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET WS-NAME-MUST-BE-ALPHA  TO TRUE
    ///               END-IF
    ///               GO TO  1230-EDIT-NAME-EXIT
    ///            END-IF
    ///
    ///            SET FLG-CARDNAME-ISVALID     TO TRUE
    ///            .
    /// ```
    fn p1230_edit_name(&mut self) -> Result<(), Leave> {
        let name = self.s.ws_this_progcommarea.ccup_new_crdname();
        if nothing(name) {
            self.s.ws_misc_storage.set_ws_edit_cardname_flag(b" ");
            self.input_error();
            self.message_if_off(b"Card name not provided");
            return Ok(());
        }
        let left: Vec<u8> = name
            .iter()
            .map(|&b| if b.is_ascii_alphabetic() { b' ' } else { b })
            .collect();
        self.s.ws_misc_storage.set_card_name_check(&left);
        if left.iter().all(|&b| b == b' ') {
            self.s.ws_misc_storage.set_ws_edit_cardname_flag(b"1");
        } else {
            self.s.ws_misc_storage.set_ws_edit_cardname_flag(b"0");
            self.input_error();
            self.message_if_off(b"Card name can only contain alphabets and spaces");
        }
        Ok(())
    }

    /// `1240-EDIT-CARDSTATUS` (`cbl/COCRDUPC.cbl:845-873`).
    ///
    /// ```text
    ///        1240-EDIT-CARDSTATUS.
    ///       *    Must be Y or N
    ///            SET FLG-CARDSTATUS-NOT-OK      TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CCUP-NEW-CRDSTCD   EQUAL LOW-VALUES
    ///            OR CCUP-NEW-CRDSTCD   EQUAL SPACES
    ///            OR CCUP-NEW-CRDSTCD   EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDSTATUS-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-STATUS-MUST-BE-YES-NO TO TRUE
    ///               END-IF
    ///               GO TO  1240-EDIT-CARDSTATUS-EXIT
    ///            END-IF
    ///
    ///            MOVE CCUP-NEW-CRDSTCD          TO FLG-YES-NO-CHECK
    ///
    ///            IF FLG-YES-NO-VALID
    ///               SET FLG-CARDSTATUS-ISVALID  TO TRUE
    ///            ELSE
    ///               SET INPUT-ERROR             TO TRUE
    ///               SET FLG-CARDSTATUS-NOT-OK   TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-STATUS-MUST-BE-YES-NO  TO TRUE
    ///               END-IF
    ///               GO TO  1240-EDIT-CARDSTATUS-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1240_edit_cardstatus(&mut self) -> Result<(), Leave> {
        let status = self.s.ws_this_progcommarea.ccup_new_crdstcd();
        let flag = if nothing(status) {
            b" "
        } else {
            self.s.ws_misc_storage.set_flg_yes_no_check(status);
            if matches!(status, b"Y" | b"N") {
                b"1"
            } else {
                b"0"
            }
        };
        self.s.ws_misc_storage.set_ws_edit_cardstatus_flag(flag);
        if flag != b"1" {
            self.input_error();
            self.message_if_off(STATUS);
        }
        Ok(())
    }

    /// `1250-EDIT-EXPIRY-MON` (`cbl/COCRDUPC.cbl:877-908`).
    ///
    /// ```text
    ///        1250-EDIT-EXPIRY-MON.
    ///
    ///
    ///            SET FLG-CARDEXPMON-NOT-OK      TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CCUP-NEW-EXPMON   EQUAL LOW-VALUES
    ///            OR CCUP-NEW-EXPMON   EQUAL SPACES
    ///            OR CCUP-NEW-EXPMON   EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDEXPMON-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-EXPIRY-MONTH-NOT-VALID TO TRUE
    ///               END-IF
    ///               GO TO  1250-EDIT-EXPIRY-MON-EXIT
    ///            END-IF
    ///
    ///       *    Must be numeric
    ///       *    Must be 1 to 12
    ///            MOVE CCUP-NEW-EXPMON           TO CARD-MONTH-CHECK
    ///
    ///            IF VALID-MONTH
    ///               SET FLG-CARDEXPMON-ISVALID  TO TRUE
    ///            ELSE
    ///               SET INPUT-ERROR             TO TRUE
    ///               SET FLG-CARDEXPMON-NOT-OK   TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-EXPIRY-MONTH-NOT-VALID  TO TRUE
    ///               END-IF
    ///               GO TO  1250-EDIT-EXPIRY-MON-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1250_edit_expiry_mon(&mut self) -> Result<(), Leave> {
        let month = self.s.ws_this_progcommarea.ccup_new_expmon();
        let m = &mut self.s.ws_misc_storage;
        let flag = if nothing(month) {
            b" "
        } else {
            m.set_card_month_check(month);
            // VALID-MONTH.
            match m.card_month_check_n_stored().whole() {
                1..=12 => b"1",
                _ => b"0",
            }
        };
        m.set_ws_edit_cardexpmon_flag(flag);
        if flag != b"1" {
            self.input_error();
            self.message_if_off(MONTH);
        }
        Ok(())
    }

    /// `1260-EDIT-EXPIRY-YEAR` (`cbl/COCRDUPC.cbl:913-944`).
    ///
    /// ```text
    ///        1260-EDIT-EXPIRY-YEAR.
    ///
    ///       *    Not supplied
    ///            IF CCUP-NEW-EXPYEAR   EQUAL LOW-VALUES
    ///            OR CCUP-NEW-EXPYEAR   EQUAL SPACES
    ///            OR CCUP-NEW-EXPYEAR   EQUAL ZEROS
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-CARDEXPYEAR-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-EXPIRY-YEAR-NOT-VALID TO TRUE
    ///               END-IF
    ///               GO TO  1260-EDIT-EXPIRY-YEAR-EXIT
    ///            END-IF
    ///
    ///       *    Must be numeric
    ///       *    Must be 1 to 12
    ///
    ///            SET FLG-CARDEXPYEAR-NOT-OK      TO TRUE
    ///
    ///            MOVE CCUP-NEW-EXPYEAR           TO CARD-YEAR-CHECK
    ///
    ///            IF VALID-YEAR
    ///               SET FLG-CARDEXPYEAR-ISVALID  TO TRUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-CARDEXPYEAR-NOT-OK   TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET CARD-EXPIRY-YEAR-NOT-VALID  TO TRUE
    ///               END-IF
    ///               GO TO  1260-EDIT-EXPIRY-YEAR-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1260_edit_expiry_year(&mut self) -> Result<(), Leave> {
        let year = self.s.ws_this_progcommarea.ccup_new_expyear();
        let m = &mut self.s.ws_misc_storage;
        let flag = if nothing(year) {
            b" "
        } else {
            m.set_card_year_check(year);
            // VALID-YEAR.
            match m.card_year_check_n_stored().whole() {
                1950..=2099 => b"1",
                _ => b"0",
            }
        };
        m.set_ws_edit_cardexpyear_flag(flag);
        if flag != b"1" {
            self.input_error();
            self.message_if_off(YEAR);
        }
        Ok(())
    }

    /// `2000-DECIDE-ACTION` (`cbl/COCRDUPC.cbl:948-1028`).
    ///
    /// ```text
    ///        2000-DECIDE-ACTION.
    ///            EVALUATE TRUE
    ///       ******************************************************************
    ///       *       NO DETAILS SHOWN.
    ///       *       SO GET THEM AND SETUP DETAIL EDIT SCREEN
    ///       ******************************************************************
    ///               WHEN CCUP-DETAILS-NOT-FETCHED
    ///       ******************************************************************
    ///       *       CHANGES MADE. BUT USER CANCELS
    ///       ******************************************************************
    ///               WHEN CCARD-AID-PFK12
    ///                  IF  FLG-ACCTFILTER-ISVALID
    ///                  AND FLG-CARDFILTER-ISVALID
    ///                      PERFORM 9000-READ-DATA
    ///                         THRU 9000-READ-DATA-EXIT
    ///                      IF FOUND-CARDS-FOR-ACCOUNT
    ///                         SET CCUP-SHOW-DETAILS    TO TRUE
    ///                      END-IF
    ///                  END-IF
    ///       ******************************************************************
    ///       *       DETAILS SHOWN
    ///       *       CHECK CHANGES AND ASK CONFIRMATION IF GOOD
    ///       ******************************************************************
    ///               WHEN CCUP-SHOW-DETAILS
    ///                  IF INPUT-ERROR
    ///                  OR NO-CHANGES-DETECTED
    ///                     CONTINUE
    ///                  ELSE
    ///                     SET CCUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    ///                  END-IF
    ///       ******************************************************************
    ///       *       DETAILS SHOWN
    ///       *       BUT INPUT EDIT ERRORS FOUND
    ///       ******************************************************************
    ///               WHEN CCUP-CHANGES-NOT-OK
    ///                   CONTINUE
    ///       ******************************************************************
    ///       *       DETAILS EDITED , FOUND OK, CONFIRM SAVE REQUESTED
    ///       *       CONFIRMATION GIVEN.SO SAVE THE CHANGES
    ///       ******************************************************************
    ///               WHEN CCUP-CHANGES-OK-NOT-CONFIRMED
    ///                AND CCARD-AID-PFK05
    ///                  PERFORM 9200-WRITE-PROCESSING
    ///                     THRU 9200-WRITE-PROCESSING-EXIT
    ///                  EVALUATE TRUE
    ///                     WHEN COULD-NOT-LOCK-FOR-UPDATE
    ///                          SET CCUP-CHANGES-OKAYED-LOCK-ERROR TO TRUE
    ///                     WHEN LOCKED-BUT-UPDATE-FAILED
    ///                        SET CCUP-CHANGES-OKAYED-BUT-FAILED TO TRUE
    ///                     WHEN DATA-WAS-CHANGED-BEFORE-UPDATE
    ///                         SET CCUP-SHOW-DETAILS            TO TRUE
    ///                     WHEN OTHER
    ///                        SET CCUP-CHANGES-OKAYED-AND-DONE   TO TRUE
    ///                  END-EVALUATE
    ///       ******************************************************************
    ///       *       DETAILS EDITED , FOUND OK, CONFIRM SAVE REQUESTED
    ///       *       CONFIRMATION NOT GIVEN. SO SHOW DETAILS AGAIN
    ///       ******************************************************************
    ///               WHEN CCUP-CHANGES-OK-NOT-CONFIRMED
    ///                   CONTINUE
    ///       ******************************************************************
    ///       *       SHOW CONFIRMATION. GO BACK TO SQUARE 1
    ///       ******************************************************************
    ///               WHEN CCUP-CHANGES-OKAYED-AND-DONE
    ///                   SET CCUP-SHOW-DETAILS TO TRUE
    ///                   IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    ///                   OR CDEMO-FROM-TRANID    EQUAL SPACES
    ///                      MOVE ZEROES       TO CDEMO-ACCT-ID
    ///                                           CDEMO-CARD-NUM
    ///                      MOVE LOW-VALUES   TO CDEMO-ACCT-STATUS
    ///                   END-IF
    ///               WHEN OTHER
    ///                    MOVE LIT-THISPGM    TO ABEND-CULPRIT
    ///                    MOVE '0001'         TO ABEND-CODE
    ///                    MOVE SPACES         TO ABEND-REASON
    ///                    MOVE 'UNEXPECTED DATA SCENARIO'
    ///                                        TO ABEND-MSG
    ///                    PERFORM ABEND-ROUTINE
    ///                       THRU ABEND-ROUTINE-EXIT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p2000_decide_action(&mut self) -> Result<(), Leave> {
        let key = self.s.cc_work_areas.ccard_aid().to_vec();
        if self.not_fetched() || key == b"PFK12" {
            let m = &self.s.ws_misc_storage;
            if m.ws_edit_acct_flag() == b"1" && m.ws_edit_card_flag() == b"1" {
                self.p9000_read_data()?;
                if self.s.ws_misc_storage.ws_info_msg().starts_with(FOUND) {
                    self.set_action(b'S');
                }
            }
            return Ok(());
        }
        match self.action() {
            b'S' => {
                if !self.wrong_input() && !self.returned(NO_CHANGES) {
                    self.set_action(b'N');
                }
            }
            b'E' => {}
            b'N' if key == b"PFK05" => {
                self.p9200_write_processing()?;
                self.set_action(if self.returned(NOT_LOCKED) {
                    b'L'
                } else if self.returned(NOT_UPDATED) {
                    b'F'
                } else if self.returned(CHANGED) {
                    b'S'
                } else {
                    b'C'
                });
            }
            b'N' => {}
            b'C' => {
                self.set_action(b'S');
                let c = &mut self.s.carddemo_commarea;
                if blank(c.cdemo_from_tranid()) {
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

    /// `3000-SEND-MAP` (`cbl/COCRDUPC.cbl:1035-1046`).
    ///
    /// ```text
    ///        3000-SEND-MAP.
    ///            PERFORM 3100-SCREEN-INIT
    ///               THRU 3100-SCREEN-INIT-EXIT
    ///            PERFORM 3200-SETUP-SCREEN-VARS
    ///               THRU 3200-SETUP-SCREEN-VARS-EXIT
    ///            PERFORM 3250-SETUP-INFOMSG
    ///               THRU 3250-SETUP-INFOMSG-EXIT
    ///            PERFORM 3300-SETUP-SCREEN-ATTRS
    ///               THRU 3300-SETUP-SCREEN-ATTRS-EXIT
    ///            PERFORM 3400-SEND-SCREEN
    ///               THRU 3400-SEND-SCREEN-EXIT
    ///            .
    /// ```
    fn p3000_send_map(&mut self) -> Result<(), Leave> {
        self.p3100_screen_init()?;
        self.p3200_setup_screen_vars()?;
        self.p3250_setup_infomsg()?;
        self.p3300_setup_screen_attrs()?;
        self.p3400_send_screen()
    }

    /// `3100-SCREEN-INIT` (`cbl/COCRDUPC.cbl:1052-1076`).
    ///
    /// ```text
    ///        3100-SCREEN-INIT.
    ///            MOVE LOW-VALUES TO CCRDUPAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01              TO TITLE01O OF CCRDUPAO
    ///            MOVE CCDA-TITLE02              TO TITLE02O OF CCRDUPAO
    ///            MOVE LIT-THISTRANID            TO TRNNAMEO OF CCRDUPAO
    ///            MOVE LIT-THISPGM               TO PGMNAMEO OF CCRDUPAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    ///
    ///            MOVE WS-CURDATE-MONTH          TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY            TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)      TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY       TO CURDATEO OF CCRDUPAO
    ///
    ///            MOVE WS-CURTIME-HOURS          TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE         TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND         TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS       TO CURTIMEO OF CCRDUPAO
    ///
    ///            .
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

    /// `3200-SETUP-SCREEN-VARS` (`cbl/COCRDUPC.cbl:1082-1134`).
    ///
    /// ```text
    ///        3200-SETUP-SCREEN-VARS.
    ///       *    INITIALIZE SEARCH CRITERIA
    ///            IF CDEMO-PGM-ENTER
    ///               CONTINUE
    ///            ELSE
    ///               IF CC-ACCT-ID-N = 0
    ///                  MOVE LOW-VALUES          TO ACCTSIDO OF CCRDUPAO
    ///               ELSE
    ///                  MOVE CC-ACCT-ID          TO ACCTSIDO OF CCRDUPAO
    ///               END-IF
    ///
    ///               IF CC-CARD-NUM-N = 0
    ///                 MOVE LOW-VALUES           TO CARDSIDO OF CCRDUPAO
    ///               ELSE
    ///                 MOVE CC-CARD-NUM          TO CARDSIDO OF CCRDUPAO
    ///               END-IF
    ///
    ///               EVALUATE TRUE
    ///                   WHEN CCUP-DETAILS-NOT-FETCHED
    ///                        MOVE LOW-VALUES         TO CRDNAMEO OF CCRDUPAO
    ///                                                   CRDNAMEO OF CCRDUPAO
    ///                                                   CRDSTCDO OF CCRDUPAO
    ///                                                   EXPDAYO  OF CCRDUPAO
    ///                                                   EXPMONO  OF CCRDUPAO
    ///                                                   EXPYEARO OF CCRDUPAO
    ///                   WHEN CCUP-SHOW-DETAILS
    ///                       MOVE CCUP-OLD-CRDNAME    TO CRDNAMEO OF CCRDUPAO
    ///                       MOVE CCUP-OLD-CRDSTCD    TO CRDSTCDO OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPDAY     TO EXPDAYO  OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPMON     TO EXPMONO  OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPYEAR    TO EXPYEARO OF CCRDUPAO
    ///                   WHEN CCUP-CHANGES-MADE
    ///                       MOVE CCUP-NEW-CRDNAME    TO CRDNAMEO OF CCRDUPAO
    ///                       MOVE CCUP-NEW-CRDSTCD    TO CRDSTCDO OF CCRDUPAO
    ///                       MOVE CCUP-NEW-EXPMON     TO EXPMONO  OF CCRDUPAO
    ///                       MOVE CCUP-NEW-EXPYEAR    TO EXPYEARO OF CCRDUPAO
    ///       ******************************************************************
    ///       *               MOVE OLD VALUES TO NON-DISPLAY FIELDS
    ///       *               THAT WE ARE NOT ALLOWING USER TO CHANGE(FOR NOW)
    ///       *****************************************************************
    ///       *               MOVE CCUP-NEW-EXPDAY     TO EXPDAYO  OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPDAY     TO EXPDAYO  OF CCRDUPAO
    ///                   WHEN OTHER
    ///                       MOVE CCUP-OLD-CRDNAME    TO CRDNAMEO OF CCRDUPAO
    ///                       MOVE CCUP-OLD-CRDSTCD    TO CRDSTCDO OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPDAY     TO EXPDAYO  OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPMON     TO EXPMONO  OF CCRDUPAO
    ///                       MOVE CCUP-OLD-EXPYEAR    TO EXPYEARO OF CCRDUPAO
    ///               END-EVALUATE
    ///
    ///
    ///             END-IF
    ///            .
    /// ```
    fn p3200_setup_screen_vars(&mut self) -> Result<(), Leave> {
        if self.context() == 0 {
            return Ok(());
        }
        // The screen holds low-values: what is not set stays so.
        let w = self.s.cc_work_areas.clone();
        let p = self.s.ws_this_progcommarea.clone();
        let action = self.action();
        let not_fetched = self.not_fetched();
        self.out(|o| {
            if w.cc_acct_id_n_stored().whole() != 0 {
                o.set_acctsido(w.cc_acct_id());
            }
            if w.cc_card_num_n_stored().whole() != 0 {
                o.set_cardsido(w.cc_card_num());
            }
            if not_fetched {
                return;
            }
            // CCUP-CHANGES-MADE: what the user typed, but for the day.
            if matches!(action, b'E' | b'N' | b'C' | b'L' | b'F') {
                o.set_crdnameo(p.ccup_new_crdname());
                o.set_crdstcdo(p.ccup_new_crdstcd());
                o.set_expmono(p.ccup_new_expmon());
                o.set_expyearo(p.ccup_new_expyear());
            } else {
                o.set_crdnameo(p.ccup_old_crdname());
                o.set_crdstcdo(p.ccup_old_crdstcd());
                o.set_expmono(p.ccup_old_expmon());
                o.set_expyearo(p.ccup_old_expyear());
            }
            o.set_expdayo(p.ccup_old_expday());
        });
        Ok(())
    }

    /// `3250-SETUP-INFOMSG` (`cbl/COCRDUPC.cbl:1138-1164`).
    ///
    /// ```text
    ///        3250-SETUP-INFOMSG.
    ///       *    SETUP INFORMATION MESSAGE
    ///            EVALUATE TRUE
    ///                WHEN CDEMO-PGM-ENTER
    ///                     SET  PROMPT-FOR-SEARCH-KEYS TO TRUE
    ///                WHEN CCUP-DETAILS-NOT-FETCHED
    ///                    SET PROMPT-FOR-SEARCH-KEYS      TO TRUE
    ///                WHEN CCUP-SHOW-DETAILS
    ///                     SET FOUND-CARDS-FOR-ACCOUNT    TO TRUE
    ///                WHEN CCUP-CHANGES-NOT-OK
    ///                     SET PROMPT-FOR-CHANGES         TO TRUE
    ///                WHEN CCUP-CHANGES-OK-NOT-CONFIRMED
    ///                     SET PROMPT-FOR-CONFIRMATION    TO TRUE
    ///                WHEN CCUP-CHANGES-OKAYED-AND-DONE
    ///                     SET CONFIRM-UPDATE-SUCCESS     TO TRUE
    ///                WHEN CCUP-CHANGES-OKAYED-LOCK-ERROR
    ///                     SET INFORM-FAILURE             TO TRUE
    ///                WHEN CCUP-CHANGES-OKAYED-BUT-FAILED
    ///                     SET INFORM-FAILURE             TO TRUE
    ///                WHEN WS-NO-INFO-MESSAGE
    ///                    SET PROMPT-FOR-SEARCH-KEYS      TO TRUE
    ///            END-EVALUATE
    ///
    ///            MOVE WS-INFO-MSG                    TO INFOMSGO OF CCRDUPAO
    ///
    ///            MOVE WS-RETURN-MSG                  TO ERRMSGO OF CCRDUPAO
    ///            .
    /// ```
    fn p3250_setup_infomsg(&mut self) -> Result<(), Leave> {
        let no_info = blank(self.s.ws_misc_storage.ws_info_msg());
        let info = match self.action() {
            _ if self.context() == 0 || self.not_fetched() => Some(PROMPT),
            b'S' => Some(FOUND),
            b'E' => Some(PROMPT_CHANGES),
            b'N' => Some(PROMPT_CONFIRM),
            b'C' => Some(SUCCESS),
            b'L' | b'F' => Some(FAILURE),
            _ if no_info => Some(PROMPT),
            _ => None,
        };
        let m = &mut self.s.ws_misc_storage;
        if let Some(info) = info {
            m.set_ws_info_msg(info);
        }
        let (error, info) = (m.ws_return_msg().to_vec(), m.ws_info_msg().to_vec());
        self.out(|o| {
            o.set_infomsgo(&info);
            o.set_errmsgo(&error);
        });
        Ok(())
    }

    /// `3300-SETUP-SCREEN-ATTRS` (`cbl/COCRDUPC.cbl:1168-1318`).
    ///
    /// ```text
    ///        3300-SETUP-SCREEN-ATTRS.
    ///
    ///
    ///       *    PROTECT OR UNPROTECT BASED ON CONTEXT
    ///            EVALUATE TRUE
    ///               WHEN CCUP-DETAILS-NOT-FETCHED
    ///                    MOVE DFHBMFSE      TO ACCTSIDA OF CCRDUPAI
    ///                                          CARDSIDA OF CCRDUPAI
    ///                    MOVE DFHBMPRF      TO CRDNAMEA OF CCRDUPAI
    ///                                          CRDSTCDA OF CCRDUPAI
    ///       *                                  EXPDAYA  OF CCRDUPAI
    ///                                          EXPMONA  OF CCRDUPAI
    ///                                          EXPYEARA OF CCRDUPAI
    ///               WHEN  CCUP-SHOW-DETAILS
    ///               WHEN  CCUP-CHANGES-NOT-OK
    ///                    MOVE DFHBMPRF      TO ACCTSIDA OF CCRDUPAI
    ///                                          CARDSIDA OF CCRDUPAI
    ///       *                                  EXPDAYA  OF CCRDUPAI
    ///                    MOVE DFHBMFSE      TO CRDNAMEA OF CCRDUPAI
    ///                                          CRDSTCDA OF CCRDUPAI
    ///
    ///                                          EXPMONA  OF CCRDUPAI
    ///                                          EXPYEARA OF CCRDUPAI
    ///               WHEN CCUP-CHANGES-OK-NOT-CONFIRMED
    ///               WHEN CCUP-CHANGES-OKAYED-AND-DONE
    ///                    MOVE DFHBMPRF      TO ACCTSIDA OF CCRDUPAI
    ///                                          CARDSIDA OF CCRDUPAI
    ///                                          CRDNAMEA OF CCRDUPAI
    ///                                          CRDSTCDA OF CCRDUPAI
    ///       *                                  EXPDAYA  OF CCRDUPAI
    ///                                          EXPMONA  OF CCRDUPAI
    ///                                          EXPYEARA OF CCRDUPAI
    ///               WHEN OTHER
    ///                    MOVE DFHBMFSE      TO ACCTSIDA OF CCRDUPAI
    ///                                          CARDSIDA OF CCRDUPAI
    ///                    MOVE DFHBMPRF      TO CRDNAMEA OF CCRDUPAI
    ///                                          CRDSTCDA OF CCRDUPAI
    ///       *                                  EXPDAYA  OF CCRDUPAI
    ///                                          EXPMONA  OF CCRDUPAI
    ///                                          EXPYEARA OF CCRDUPAI
    ///            END-EVALUATE
    ///
    ///       *    POSITION CURSOR
    ///            EVALUATE TRUE
    ///               WHEN FOUND-CARDS-FOR-ACCOUNT
    ///               WHEN NO-CHANGES-DETECTED
    ///                   MOVE -1              TO CRDNAMEL OF CCRDUPAI
    ///               WHEN FLG-ACCTFILTER-NOT-OK
    ///               WHEN FLG-ACCTFILTER-BLANK
    ///                    MOVE -1             TO ACCTSIDL OF CCRDUPAI
    ///               WHEN FLG-CARDFILTER-NOT-OK
    ///               WHEN FLG-CARDFILTER-BLANK
    ///                    MOVE -1             TO CARDSIDL OF CCRDUPAI
    ///               WHEN FLG-CARDNAME-NOT-OK
    ///               WHEN FLG-CARDNAME-BLANK
    ///                   MOVE -1              TO CRDNAMEL OF  CCRDUPAI
    ///               WHEN FLG-CARDSTATUS-NOT-OK
    ///               WHEN FLG-CARDSTATUS-BLANK
    ///                   MOVE -1              TO CRDSTCDL OF  CCRDUPAI
    ///               WHEN FLG-CARDEXPMON-NOT-OK
    ///               WHEN FLG-CARDEXPMON-BLANK
    ///                   MOVE -1              TO EXPMONL  OF  CCRDUPAI
    ///               WHEN FLG-CARDEXPYEAR-NOT-OK
    ///               WHEN FLG-CARDEXPYEAR-BLANK
    ///                   MOVE -1              TO EXPYEARL OF  CCRDUPAI
    ///               WHEN OTHER
    ///                   MOVE -1              TO ACCTSIDL OF CCRDUPAI
    ///            END-EVALUATE
    ///
    ///       *    SETUP COLOR
    ///            IF CDEMO-LAST-MAPSET   EQUAL LIT-CCLISTMAPSET
    ///               MOVE DFHDFCOL            TO ACCTSIDC OF CCRDUPAO
    ///               MOVE DFHDFCOL            TO CARDSIDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               MOVE DFHRED              TO ACCTSIDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-ACCTFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO ACCTSIDO OF CCRDUPAO
    ///                MOVE DFHRED             TO ACCTSIDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF FLG-CARDFILTER-NOT-OK
    ///               MOVE DFHRED              TO CARDSIDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO CARDSIDO OF CCRDUPAO
    ///                MOVE DFHRED             TO CARDSIDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF FLG-CARDNAME-NOT-OK
    ///            AND CCUP-CHANGES-NOT-OK
    ///               MOVE DFHRED              TO CRDNAMEC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDNAME-BLANK
    ///            AND CCUP-CHANGES-NOT-OK
    ///                MOVE '*'                TO CRDNAMEO OF CCRDUPAO
    ///                MOVE DFHRED             TO CRDNAMEC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF FLG-CARDSTATUS-NOT-OK
    ///            AND CCUP-CHANGES-NOT-OK
    ///               MOVE DFHRED              TO CRDSTCDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDSTATUS-BLANK
    ///            AND CCUP-CHANGES-NOT-OK
    ///                MOVE '*'                TO CRDSTCDO OF CCRDUPAO
    ///                MOVE DFHRED             TO CRDSTCDC OF CCRDUPAO
    ///            END-IF
    ///
    ///            MOVE DFHBMDAR               TO EXPDAYC  OF CCRDUPAO
    ///
    ///            IF FLG-CARDEXPMON-NOT-OK
    ///            AND CCUP-CHANGES-NOT-OK
    ///               MOVE DFHRED              TO EXPMONC  OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDEXPMON-BLANK
    ///            AND CCUP-CHANGES-NOT-OK
    ///                MOVE '*'                TO EXPMONO  OF CCRDUPAO
    ///                MOVE DFHRED             TO EXPMONC  OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDEXPYEAR-NOT-OK
    ///            AND CCUP-CHANGES-NOT-OK
    ///               MOVE DFHRED              TO EXPYEARC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDEXPYEAR-BLANK
    ///            AND CCUP-CHANGES-NOT-OK
    ///                MOVE '*'                TO EXPYEARO OF CCRDUPAO
    ///                MOVE DFHRED             TO EXPYEARC OF CCRDUPAO
    ///            END-IF
    ///
    ///            IF  WS-NO-INFO-MESSAGE
    ///                MOVE DFHBMDAR           TO INFOMSGA OF CCRDUPAI
    ///            ELSE
    ///                MOVE DFHBMBRY           TO INFOMSGA OF CCRDUPAI
    ///            END-IF
    ///
    ///            IF PROMPT-FOR-CONFIRMATION
    ///               MOVE DFHBMBRY            TO FKEYSCA  OF CCRDUPAI
    ///            END-IF
    ///            .
    /// ```
    fn p3300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        // Open: the account and the card, or the details, or nothing.
        let (keys, details) = match self.action() {
            b'S' | b'E' => (DFHBMPRF, DFHBMFSE),
            b'N' | b'C' => (DFHBMPRF, DFHBMPRF),
            _ => (DFHBMFSE, DFHBMPRF),
        };
        let shown = self.s.ws_misc_storage.ws_info_msg().starts_with(FOUND);
        let at_name = shown || self.returned(NO_CHANGES);
        let m = self.s.ws_misc_storage.clone();
        let wrong = |flag: &[u8]| matches!(flag, b"0" | b" ");
        let i = &mut self.s.ccrdupai;
        i.set_acctsida(keys);
        i.set_cardsida(keys);
        i.set_crdnamea(details);
        i.set_crdstcda(details);
        i.set_expmona(details);
        i.set_expyeara(details);

        // The cursor: at the first input that is wrong, else the account.
        let here = literal(-1);
        if at_name {
            i.set_crdnamel(&here);
        } else if wrong(m.ws_edit_acct_flag()) {
            i.set_acctsidl(&here);
        } else if wrong(m.ws_edit_card_flag()) {
            i.set_cardsidl(&here);
        } else if wrong(m.ws_edit_cardname_flag()) {
            i.set_crdnamel(&here);
        } else if wrong(m.ws_edit_cardstatus_flag()) {
            i.set_crdstcdl(&here);
        } else if wrong(m.ws_edit_cardexpmon_flag()) {
            i.set_expmonl(&here);
        } else if wrong(m.ws_edit_cardexpyear_flag()) {
            i.set_expyearl(&here);
        } else {
            i.set_acctsidl(&here);
        }

        i.set_infomsga(if blank(m.ws_info_msg()) {
            DFHBMDAR
        } else {
            DFHBMBRY
        });
        if m.ws_info_msg().starts_with(PROMPT_CONFIRM) {
            i.set_fkeysca(DFHBMBRY);
        }

        let listed = self.list_was_last();
        let again = self.context() == 1;
        let not_ok = self.action() == b'E';
        self.out(|o| {
            if listed {
                o.set_acctsidc(DFHDFCOL);
                o.set_cardsidc(DFHDFCOL);
            }
            // A field in red if it is wrong, with an asterisk if it is blank.
            if m.ws_edit_acct_flag() == b" " && again {
                o.set_acctsido(b"*");
                o.set_acctsidc(DFHRED);
            } else if m.ws_edit_acct_flag() == b"0" {
                o.set_acctsidc(DFHRED);
            }
            if m.ws_edit_card_flag() == b" " && again {
                o.set_cardsido(b"*");
                o.set_cardsidc(DFHRED);
            } else if m.ws_edit_card_flag() == b"0" {
                o.set_cardsidc(DFHRED);
            }
            o.set_expdayc(DFHBMDAR);
            if !not_ok {
                return;
            }
            if m.ws_edit_cardname_flag() == b" " {
                o.set_crdnameo(b"*");
            }
            if wrong(m.ws_edit_cardname_flag()) {
                o.set_crdnamec(DFHRED);
            }
            if m.ws_edit_cardstatus_flag() == b" " {
                o.set_crdstcdo(b"*");
            }
            if wrong(m.ws_edit_cardstatus_flag()) {
                o.set_crdstcdc(DFHRED);
            }
            if m.ws_edit_cardexpmon_flag() == b" " {
                o.set_expmono(b"*");
            }
            if wrong(m.ws_edit_cardexpmon_flag()) {
                o.set_expmonc(DFHRED);
            }
            if m.ws_edit_cardexpyear_flag() == b" " {
                o.set_expyearo(b"*");
            }
            if wrong(m.ws_edit_cardexpyear_flag()) {
                o.set_expyearc(DFHRED);
            }
        });
        Ok(())
    }

    /// `3400-SEND-SCREEN` (`cbl/COCRDUPC.cbl:1324-1337`).
    ///
    /// ```text
    ///        3400-SEND-SCREEN.
    ///
    ///            MOVE LIT-THISMAPSET         TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP            TO CCARD-NEXT-MAP
    ///
    ///            EXEC CICS SEND MAP(CCARD-NEXT-MAP)
    ///                           MAPSET(CCARD-NEXT-MAPSET)
    ///                           FROM(CCRDUPAO)
    ///                           CURSOR
    ///                           ERASE
    ///                           FREEKB
    ///                           RESP(WS-RESP-CD)
    ///            END-EXEC
    ///            .
    /// ```
    fn p3400_send_screen(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_literals;
        self.s
            .cc_work_areas
            .set_ccard_next_mapset(lit.lit_thismapset());
        self.s.cc_work_areas.set_ccard_next_map(lit.lit_thismap());
        let from = self.s.ccrdupao();
        let resp = self.cics.send_map(
            self.s.cc_work_areas.ccard_next_map(),
            self.s.cc_work_areas.ccard_next_mapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `9000-READ-DATA` (`cbl/COCRDUPC.cbl:1343-1370`).
    ///
    /// ```text
    ///        9000-READ-DATA.
    ///
    ///            INITIALIZE CCUP-OLD-DETAILS
    ///            MOVE CC-ACCT-ID              TO CCUP-OLD-ACCTID
    ///            MOVE CC-CARD-NUM             TO CCUP-OLD-CARDID
    ///
    ///            PERFORM 9100-GETCARD-BYACCTCARD
    ///               THRU 9100-GETCARD-BYACCTCARD-EXIT
    ///
    ///            IF FOUND-CARDS-FOR-ACCOUNT
    ///
    ///               MOVE CARD-CVV-CD          TO CCUP-OLD-CVV-CD
    ///
    ///               INSPECT CARD-EMBOSSED-NAME
    ///               CONVERTING LIT-LOWER
    ///                       TO LIT-UPPER
    ///
    ///               MOVE CARD-EMBOSSED-NAME   TO CCUP-OLD-CRDNAME
    ///               MOVE CARD-EXPIRAION-DATE(1:4)
    ///                                         TO CCUP-OLD-EXPYEAR
    ///               MOVE CARD-EXPIRAION-DATE(6:2)
    ///                                         TO CCUP-OLD-EXPMON
    ///               MOVE CARD-EXPIRAION-DATE(9:2)
    ///                                         TO CCUP-OLD-EXPDAY
    ///               MOVE CARD-ACTIVE-STATUS   TO CCUP-OLD-CRDSTCD
    ///
    ///            END-IF
    ///            .
    /// ```
    fn p9000_read_data(&mut self) -> Result<(), Leave> {
        let w = &self.s.cc_work_areas;
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ccup_old_details(b" ");
        p.set_ccup_old_acctid(w.cc_acct_id());
        p.set_ccup_old_cardid(w.cc_card_num());
        self.p9100_getcard_byacctcard()?;
        if self.s.ws_misc_storage.ws_info_msg().starts_with(FOUND) {
            self.upper_name();
            self.keep_record();
        }
        Ok(())
    }

    /// `9100-GETCARD-BYACCTCARD` (`cbl/COCRDUPC.cbl:1376-1413`).
    ///
    /// ```text
    ///        9100-GETCARD-BYACCTCARD.
    ///       *    Read the Card file
    ///       *
    ///       *    MOVE CC-ACCT-ID-N            TO WS-CARD-RID-ACCT-ID
    ///            MOVE CC-CARD-NUM             TO WS-CARD-RID-CARDNUM
    ///
    ///            EXEC CICS READ
    ///                 FILE      (LIT-CARDFILENAME)
    ///                 RIDFLD    (WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 INTO      (CARD-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   SET FOUND-CARDS-FOR-ACCOUNT TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                    TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK          TO TRUE
    ///                   SET FLG-CARDFILTER-NOT-OK          TO TRUE
    ///                   IF  WS-RETURN-MSG-OFF
    ///                      SET DID-NOT-FIND-ACCTCARD-COMBO TO TRUE
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                    TO TRUE
    ///                   IF  WS-RETURN-MSG-OFF
    ///                       SET FLG-ACCTFILTER-NOT-OK      TO TRUE
    ///                   END-IF
    ///                   MOVE 'READ'                        TO ERROR-OPNAME
    ///                   MOVE LIT-CARDFILENAME              TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                    TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                    TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE         TO WS-RETURN-MSG
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9100_getcard_byacctcard(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_cardfilename().to_vec();
        let card = self.s.cc_work_areas.cc_card_num();
        self.s.ws_misc_storage.set_ws_card_rid_cardnum(card);
        let resp = self.cics.read(
            &file,
            self.s.ws_misc_storage.ws_card_rid_cardnum(),
            self.s.card_record.as_bytes_mut(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => self.s.ws_misc_storage.set_ws_info_msg(FOUND),
            resp::NOTFND => {
                self.input_error();
                self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
                self.s.ws_misc_storage.set_ws_edit_card_flag(b"0");
                self.message_if_off(b"Did not find cards for this search condition");
            }
            _ => {
                self.input_error();
                if self.return_msg_off() {
                    self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
                }
                let error = self.file_error(&file, resp);
                self.s.ws_misc_storage.set_ws_return_msg(&error);
            }
        }
        Ok(())
    }

    /// `9200-WRITE-PROCESSING` (`cbl/COCRDUPC.cbl:1420-1493`).
    ///
    /// ```text
    ///        9200-WRITE-PROCESSING.
    ///
    ///       *    Read the Card file
    ///       *
    ///       *    MOVE CC-ACCT-ID-N            TO WS-CARD-RID-ACCT-ID
    ///            MOVE CC-CARD-NUM             TO WS-CARD-RID-CARDNUM
    ///
    ///            EXEC CICS READ
    ///                 FILE      (LIT-CARDFILENAME)
    ///                 UPDATE
    ///                 RIDFLD    (WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 INTO      (CARD-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///       *****************************************************************
    ///       *    Could we lock the record ?
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                    TO TRUE
    ///               IF  WS-RETURN-MSG-OFF
    ///                   SET COULD-NOT-LOCK-FOR-UPDATE  TO TRUE
    ///               END-IF
    ///               GO TO 9200-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///       *****************************************************************
    ///       *    Did someone change the record while we were out ?
    ///       *****************************************************************
    ///            PERFORM 9300-CHECK-CHANGE-IN-REC
    ///               THRU 9300-CHECK-CHANGE-IN-REC-EXIT
    ///            IF DATA-WAS-CHANGED-BEFORE-UPDATE
    ///               GO TO 9200-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///       *****************************************************************
    ///       * Prepare the update
    ///       *****************************************************************
    ///            INITIALIZE CARD-UPDATE-RECORD
    ///            MOVE CCUP-NEW-CARDID             TO CARD-UPDATE-NUM
    ///            MOVE CC-ACCT-ID-N                TO CARD-UPDATE-ACCT-ID
    ///            MOVE CCUP-NEW-CVV-CD             TO CARD-CVV-CD-X
    ///            MOVE CARD-CVV-CD-N               TO CARD-UPDATE-CVV-CD
    ///            MOVE CCUP-NEW-CRDNAME            TO CARD-UPDATE-EMBOSSED-NAME
    ///            STRING  CCUP-NEW-EXPYEAR
    ///                    '-'
    ///                    CCUP-NEW-EXPMON
    ///                    '-'
    ///                    CCUP-NEW-EXPDAY
    ///                    DELIMITED BY SIZE
    ///               INTO CARD-UPDATE-EXPIRAION-DATE
    ///            END-STRING
    ///            MOVE CCUP-NEW-CRDSTCD            TO CARD-UPDATE-ACTIVE-STATUS
    ///
    ///            EXEC CICS
    ///                 REWRITE FILE(LIT-CARDFILENAME)
    ///                         FROM(CARD-UPDATE-RECORD)
    ///                         LENGTH(LENGTH OF CARD-UPDATE-RECORD)
    ///                         RESP      (WS-RESP-CD)
    ///                         RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *****************************************************************
    ///       * Did the update succeed ?  *
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///              CONTINUE
    ///            ELSE
    ///              SET LOCKED-BUT-UPDATE-FAILED    TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p9200_write_processing(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_cardfilename().to_vec();
        let card = self.s.cc_work_areas.cc_card_num();
        self.s.ws_misc_storage.set_ws_card_rid_cardnum(card);
        let resp = self.cics.read(
            &file,
            self.s.ws_misc_storage.ws_card_rid_cardnum(),
            self.s.card_record.as_bytes_mut(),
            true,
        );
        self.responded(resp);
        if resp != resp::NORMAL {
            self.input_error();
            self.message_if_off(NOT_LOCKED);
            return Ok(());
        }
        self.p9300_check_change_in_rec()?;
        if self.returned(CHANGED) {
            return Ok(());
        }

        let p = &mut self.s.ws_this_progcommarea;
        let m = &mut self.s.ws_misc_storage;
        // INITIALIZE CARD-UPDATE-RECORD leaves its FILLER as it was, and every
        // other field is set here.
        let new = p.clone();
        p.set_card_update_num(new.ccup_new_cardid());
        p.move_card_update_acct_id(&mut self.s.cc_work_areas.cc_acct_id_n_stored());
        // CCUP-NEW-CVV-CD is blank, and so the record's CVV is lost.
        m.set_card_cvv_cd_x(new.ccup_new_cvv_cd());
        p.move_card_update_cvv_cd(&mut m.card_cvv_cd_n_stored());
        p.set_card_update_embossed_name(new.ccup_new_crdname());
        let mut expiry = p.card_update_expiraion_date().to_vec();
        let (year, month) = (new.ccup_new_expyear(), new.ccup_new_expmon());
        string_into(
            &mut expiry,
            &[year, b"-", month, b"-", new.ccup_new_expday()],
        );
        p.set_card_update_expiraion_date(&expiry);
        p.set_card_update_active_status(new.ccup_new_crdstcd());
        let resp = self.cics.rewrite(&file, p.card_update_record());
        self.responded(resp);
        if resp != resp::NORMAL {
            self.s.ws_misc_storage.set_ws_return_msg(NOT_UPDATED);
        }
        Ok(())
    }

    /// `9300-CHECK-CHANGE-IN-REC` (`cbl/COCRDUPC.cbl:1498-1520`).
    ///
    /// ```text
    ///        9300-CHECK-CHANGE-IN-REC.
    ///            INSPECT CARD-EMBOSSED-NAME
    ///            CONVERTING LIT-LOWER
    ///                    TO LIT-UPPER
    ///
    ///            IF  CARD-CVV-CD              EQUAL  TO CCUP-OLD-CVV-CD
    ///            AND CARD-EMBOSSED-NAME       EQUAL  TO CCUP-OLD-CRDNAME
    ///            AND CARD-EXPIRAION-DATE(1:4) EQUAL  TO CCUP-OLD-EXPYEAR
    ///            AND CARD-EXPIRAION-DATE(6:2) EQUAL  TO CCUP-OLD-EXPMON
    ///            AND CARD-EXPIRAION-DATE(9:2) EQUAL  TO CCUP-OLD-EXPDAY
    ///            AND CARD-ACTIVE-STATUS       EQUAL  TO CCUP-OLD-CRDSTCD
    ///                CONTINUE
    ///            ELSE
    ///               SET DATA-WAS-CHANGED-BEFORE-UPDATE TO TRUE
    ///               MOVE CARD-CVV-CD                 TO CCUP-OLD-CVV-CD
    ///               MOVE CARD-EMBOSSED-NAME          TO CCUP-OLD-CRDNAME
    ///               MOVE CARD-EXPIRAION-DATE(1:4)    TO CCUP-OLD-EXPYEAR
    ///               MOVE CARD-EXPIRAION-DATE(6:2)    TO CCUP-OLD-EXPMON
    ///               MOVE CARD-EXPIRAION-DATE(9:2)    TO CCUP-OLD-EXPDAY
    ///               MOVE CARD-ACTIVE-STATUS          TO CCUP-OLD-CRDSTCD
    ///               GO TO 9200-WRITE-PROCESSING-EXIT
    ///            END-IF EXIT
    ///            .
    /// ```
    fn p9300_check_change_in_rec(&mut self) -> Result<(), Leave> {
        self.upper_name();
        let before = self.s.ws_this_progcommarea.ccup_old_details().to_vec();
        self.keep_record();
        // GO TO 9200-WRITE-PROCESSING-EXIT, which 9200 then does itself.
        if self.s.ws_this_progcommarea.ccup_old_details() != before {
            self.s.ws_misc_storage.set_ws_return_msg(CHANGED);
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

    /// `ABEND-ROUTINE` (`cbl/COCRDUPC.cbl:1531-1553`).
    ///
    /// ```text
    ///        ABEND-ROUTINE.
    ///
    ///            IF ABEND-MSG EQUAL LOW-VALUES
    ///               MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG
    ///            END-IF
    ///
    ///            MOVE LIT-THISPGM       TO ABEND-CULPRIT
    ///
    ///            EXEC CICS SEND
    ///                             FROM (ABEND-DATA)
    ///                             LENGTH(LENGTH OF ABEND-DATA)
    ///                             NOHANDLE
    ///                             ERASE
    ///            END-EXEC
    ///
    ///            EXEC CICS HANDLE ABEND
    ///                 CANCEL
    ///            END-EXEC
    ///
    ///            EXEC CICS ABEND
    ///                 ABCODE('9999')
    ///            END-EXEC
    ///            .
    /// ```
    fn abend_routine(&mut self) -> Result<(), Leave> {
        let a = &mut self.s.abend_data;
        if a.abend_msg().iter().all(|&b| b == 0) {
            a.set_abend_msg(b"UNEXPECTED ABEND OCCURRED.");
        }
        a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
        self.cics.send_text(a.as_bytes(), false, &["ERASE"]);
        self.cics.handle("ABEND CANCEL");
        Err(self.cics.abend(b"9999").into())
    }
}
