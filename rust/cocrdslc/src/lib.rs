//! COCRDSLC, an online (CICS) program, ported to Rust from
//! `cbl/COCRDSLC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method (GO TO one is `return Ok(())`), nor have
//! 9150-GETCARD-BYACCT and SEND-LONG-TEXT, which nothing performs.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{blank, literal};
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ccrdslao::Ccrdslao;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;

/// Attributes and extended colours (`cics/DFHBMSCA.cpy`).
const DFHBMFSE: &[u8] = b"A";
const DFHBMDAR: &[u8] = b"<";
const DFHDFCOL: &[u8] = b"\0";
const DFHRED: &[u8] = b"2";
const DFHNEUTR: &[u8] = b"7";
const DFHBMPRF: &[u8] = b"/";

/// `FOUND-CARDS-FOR-ACCOUNT`.
const FOUND: &[u8] = b"   Displaying requested details";
/// `WS-PROMPT-FOR-INPUT`.
const PROMPT: &[u8] = b"Please enter Account and Card Number";

/// What was typed into a field, low-values for `*` or nothing (spaces).
fn typed(field: &[u8]) -> Vec<u8> {
    let star = field.starts_with(b"*") && field[1..].iter().all(|&b| b == b' ');
    if star || field.iter().all(|&b| b == b' ') {
        vec![0; field.len()]
    } else {
        field.to_vec()
    }
}
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COCRDSLC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COCRDSLC.cbl:247`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.p0000_main() {
            // HANDLE ABEND LABEL(ABEND-ROUTINE).
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_routine(),
            done => done,
        }
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Ccrdslao)) {
        let mut view = self.s.ccrdslao();
        change(&mut view);
        self.s.set_ccrdslao(&view);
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

    /// `WS-EDIT-ACCT-FLAG`: 0 not ok, 1 valid, a space blank.
    fn acct_flag(&self) -> &[u8] {
        self.s.ws_misc_storage.ws_edit_acct_flag()
    }

    /// `WS-EDIT-CARD-FLAG`, likewise.
    fn card_flag(&self) -> &[u8] {
        self.s.ws_misc_storage.ws_edit_card_flag()
    }

    /// The card list sent the user here, with a card it has checked.
    fn sent_by_card_list(&self) -> bool {
        self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_literals.lit_cclistpgm()
    }

    /// `0000-MAIN` (`cbl/COCRDSLC.cbl:248-392`).
    ///
    /// ```text
    ///        0000-MAIN.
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
    ///               CCARD-AID-PFK03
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
    ///               WHEN CCARD-AID-PFK03
    ///       ******************************************************************
    ///       *            XCTL TO CALLING PROGRAM OR MAIN MENU
    ///       ******************************************************************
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
    ///                    SET  CDEMO-USRTYP-USER  TO TRUE
    ///                    SET  CDEMO-PGM-ENTER    TO TRUE
    ///                    MOVE LIT-THISMAPSET     TO CDEMO-LAST-MAPSET
    ///                    MOVE LIT-THISMAP        TO CDEMO-LAST-MAP
    ///       *
    ///                    EXEC CICS XCTL
    ///                              PROGRAM (CDEMO-TO-PROGRAM)
    ///                              COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///       ******************************************************************
    ///       *            COMING FROM CREDIT CARD LIST SCREEN
    ///       *            SELECTION CRITERIA ALREADY VALIDATED
    ///       ******************************************************************
    ///               WHEN CDEMO-PGM-ENTER
    ///                AND CDEMO-FROM-PROGRAM  EQUAL LIT-CCLISTPGM
    ///                    SET INPUT-OK TO TRUE
    ///                    MOVE CDEMO-ACCT-ID       TO CC-ACCT-ID-N
    ///                    MOVE CDEMO-CARD-NUM      TO CC-CARD-NUM-N
    ///                    PERFORM 9000-READ-DATA
    ///                       THRU 9000-READ-DATA-EXIT
    ///                    PERFORM 1000-SEND-MAP
    ///                      THRU 1000-SEND-MAP-EXIT
    ///                    GO TO COMMON-RETURN
    ///               WHEN CDEMO-PGM-ENTER
    ///       ******************************************************************
    ///       *            COMING FROM SOME OTHER CONTEXT
    ///       *            SELECTION CRITERIA TO BE GATHERED
    ///       ******************************************************************
    ///                    PERFORM 1000-SEND-MAP THRU
    ///                            1000-SEND-MAP-EXIT
    ///                    GO TO COMMON-RETURN
    ///               WHEN CDEMO-PGM-REENTER
    ///                    PERFORM 2000-PROCESS-INPUTS
    ///                       THRU 2000-PROCESS-INPUTS-EXIT
    ///                    IF INPUT-ERROR
    ///                       PERFORM 1000-SEND-MAP
    ///                          THRU 1000-SEND-MAP-EXIT
    ///                       GO TO COMMON-RETURN
    ///                    ELSE
    ///                       PERFORM 9000-READ-DATA
    ///                          THRU 9000-READ-DATA-EXIT
    ///                       PERFORM 1000-SEND-MAP
    ///                          THRU 1000-SEND-MAP-EXIT
    ///                       GO TO COMMON-RETURN
    ///
    ///                    END-IF
    ///
    ///               WHEN OTHER
    ///                    MOVE LIT-THISPGM    TO ABEND-CULPRIT
    ///                    MOVE '0001'         TO ABEND-CODE
    ///                    MOVE SPACES         TO ABEND-REASON
    ///                    MOVE 'UNEXPECTED DATA SCENARIO'
    ///                                        TO WS-RETURN-MSG
    ///                    PERFORM SEND-PLAIN-TEXT
    ///                       THRU SEND-PLAIN-TEXT-EXIT
    ///            END-EVALUATE
    ///
    ///
    ///       * If we had an error setup error message that slipped through
    ///       * Display and return
    ///            IF INPUT-ERROR
    ///               MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG
    ///               PERFORM 1000-SEND-MAP
    ///                  THRU 1000-SEND-MAP-EXIT
    ///               GO TO COMMON-RETURN
    ///            END-IF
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
        } else {
            let first = self.passed(0, CarddemoCommarea::LEN);
            let second = self.passed(CarddemoCommarea::LEN, WsThisProgcommarea::LEN);
            self.s.carddemo_commarea.set_carddemo_commarea(&first);
            self.s
                .ws_this_progcommarea
                .set_ws_this_progcommarea(&second);
        }

        self.yyyy_store_pfkey()?;
        // Any key but ENTER and PF3 is taken for ENTER.
        if self.s.cc_work_areas.ccard_aid() == b"PFK03" {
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
            c.set_cdemo_last_mapset(lit.lit_thismapset());
            c.set_cdemo_last_map(lit.lit_thismap());
            let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
            self.cics.unhandled(resp)?;
            return Err(Leave::Ended);
        }
        self.s.cc_work_areas.set_ccard_aid(b"ENTER");
        match self.context() {
            0 if self.sent_by_card_list() => {
                self.s.ws_misc_storage.set_ws_input_flag(b"0");
                let c = &self.s.carddemo_commarea;
                let w = &mut self.s.cc_work_areas;
                w.move_cc_acct_id_n(&mut c.cdemo_acct_id_stored());
                w.move_cc_card_num_n(&mut c.cdemo_card_num_stored());
                self.p9000_read_data()?;
            }
            0 => {}
            1 => {
                self.p2000_process_inputs()?;
                if self.s.ws_misc_storage.ws_input_flag() != b"1" {
                    self.p9000_read_data()?;
                }
            }
            _ => {
                let a = &mut self.s.abend_data;
                a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
                a.set_abend_code(b"0001");
                a.set_abend_reason(b" ");
                self.s
                    .ws_misc_storage
                    .set_ws_return_msg(b"UNEXPECTED DATA SCENARIO");
                return self.send_plain_text();
            }
        }
        // Every arm ends the task: the check for INPUT-ERROR after the
        // EVALUATE is never reached.
        self.p1000_send_map()?;
        self.common_return()
    }

    /// `COMMON-RETURN` (`cbl/COCRDSLC.cbl:394-407`).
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

    /// `1000-SEND-MAP` (`cbl/COCRDSLC.cbl:412-421`).
    ///
    /// ```text
    ///        1000-SEND-MAP.
    ///            PERFORM 1100-SCREEN-INIT
    ///               THRU 1100-SCREEN-INIT-EXIT
    ///            PERFORM 1200-SETUP-SCREEN-VARS
    ///               THRU 1200-SETUP-SCREEN-VARS-EXIT
    ///            PERFORM 1300-SETUP-SCREEN-ATTRS
    ///               THRU 1300-SETUP-SCREEN-ATTRS-EXIT
    ///            PERFORM 1400-SEND-SCREEN
    ///               THRU 1400-SEND-SCREEN-EXIT
    ///            .
    /// ```
    fn p1000_send_map(&mut self) -> Result<(), Leave> {
        self.p1100_screen_init()?;
        self.p1200_setup_screen_vars()?;
        self.p1300_setup_screen_attrs()?;
        self.p1400_send_screen()
    }

    /// `1100-SCREEN-INIT` (`cbl/COCRDSLC.cbl:427-451`).
    ///
    /// ```text
    ///        1100-SCREEN-INIT.
    ///            MOVE LOW-VALUES TO CCRDSLAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF CCRDSLAO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF CCRDSLAO
    ///            MOVE LIT-THISTRANID         TO TRNNAMEO OF CCRDSLAO
    ///            MOVE LIT-THISPGM            TO PGMNAMEO OF CCRDSLAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF CCRDSLAO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF CCRDSLAO
    ///
    ///            .
    /// ```
    fn p1100_screen_init(&mut self) -> Result<(), Leave> {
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

    /// `1200-SETUP-SCREEN-VARS` (`cbl/COCRDSLC.cbl:457-497`).
    ///
    /// ```text
    ///        1200-SETUP-SCREEN-VARS.
    ///       *    INITIALIZE SEARCH CRITERIA
    ///            IF EIBCALEN = 0
    ///               SET  WS-PROMPT-FOR-INPUT TO TRUE
    ///            ELSE
    ///               IF CDEMO-ACCT-ID = 0
    ///                  MOVE LOW-VALUES   TO ACCTSIDO OF CCRDSLAO
    ///               ELSE
    ///                  MOVE CC-ACCT-ID   TO ACCTSIDO OF CCRDSLAO
    ///               END-IF
    ///
    ///               IF CDEMO-CARD-NUM = 0
    ///                 MOVE LOW-VALUES   TO CARDSIDO OF CCRDSLAO
    ///               ELSE
    ///                 MOVE CC-CARD-NUM  TO CARDSIDO OF CCRDSLAO
    ///               END-IF
    ///
    ///               IF FOUND-CARDS-FOR-ACCOUNT
    ///                  MOVE CARD-EMBOSSED-NAME
    ///                                         TO CRDNAMEO OF CCRDSLAO
    ///                  MOVE CARD-EXPIRAION-DATE
    ///                                         TO CARD-EXPIRAION-DATE-X
    ///
    ///                  MOVE CARD-EXPIRY-MONTH TO EXPMONO  OF CCRDSLAO
    ///
    ///                  MOVE CARD-EXPIRY-YEAR  TO EXPYEARO OF CCRDSLAO
    ///
    ///                  MOVE CARD-ACTIVE-STATUS TO CRDSTCDO OF CCRDSLAO
    ///               END-IF
    ///             END-IF
    ///
    ///
    ///       *    SETUP MESSAGE
    ///            IF WS-NO-INFO-MESSAGE
    ///              SET WS-PROMPT-FOR-INPUT TO TRUE
    ///            END-IF
    ///
    ///            MOVE WS-RETURN-MSG          TO ERRMSGO OF CCRDSLAO
    ///
    ///            MOVE WS-INFO-MSG            TO INFOMSGO OF CCRDSLAO
    ///            .
    /// ```
    fn p1200_setup_screen_vars(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.s.ws_misc_storage.set_ws_info_msg(PROMPT);
        } else {
            let c = &self.s.carddemo_commarea;
            let w = &self.s.cc_work_areas;
            let mut acct = w.cc_acct_id().to_vec();
            if c.cdemo_acct_id_stored().whole() == 0 {
                acct.fill(0);
            }
            let mut card = w.cc_card_num().to_vec();
            if c.cdemo_card_num_stored().whole() == 0 {
                card.fill(0);
            }
            self.out(|o| {
                o.set_acctsido(&acct);
                o.set_cardsido(&card);
            });
            if self.s.ws_misc_storage.ws_info_msg().starts_with(FOUND) {
                let card = self.s.card_record.clone();
                let m = &mut self.s.ws_misc_storage;
                m.set_card_expiraion_date_x(card.card_expiraion_date());
                let month = m.card_expiry_month().to_vec();
                let year = m.card_expiry_year().to_vec();
                self.out(|o| {
                    o.set_crdnameo(card.card_embossed_name());
                    o.set_expmono(&month);
                    o.set_expyearo(&year);
                    o.set_crdstcdo(card.card_active_status());
                });
            }
        }

        let m = &mut self.s.ws_misc_storage;
        if blank(m.ws_info_msg()) {
            m.set_ws_info_msg(PROMPT);
        }
        let (error, info) = (m.ws_return_msg().to_vec(), m.ws_info_msg().to_vec());
        self.out(|o| {
            o.set_errmsgo(&error);
            o.set_infomsgo(&info);
        });
        Ok(())
    }

    /// `1300-SETUP-SCREEN-ATTRS` (`cbl/COCRDSLC.cbl:502-558`).
    ///
    /// ```text
    ///        1300-SETUP-SCREEN-ATTRS.
    ///
    ///       *    PROTECT OR UNPROTECT BASED ON CONTEXT
    ///            IF  CDEMO-LAST-MAPSET  EQUAL LIT-CCLISTMAPSET
    ///            AND CDEMO-FROM-PROGRAM EQUAL LIT-CCLISTPGM
    ///               MOVE DFHBMPRF     TO ACCTSIDA OF CCRDSLAI
    ///               MOVE DFHBMPRF     TO CARDSIDA OF CCRDSLAI
    ///            ELSE
    ///               MOVE DFHBMFSE      TO ACCTSIDA OF CCRDSLAI
    ///               MOVE DFHBMFSE      TO CARDSIDA OF CCRDSLAI
    ///            END-IF
    ///
    ///       *    POSITION CURSOR
    ///            EVALUATE TRUE
    ///               WHEN FLG-ACCTFILTER-NOT-OK
    ///               WHEN FLG-ACCTFILTER-BLANK
    ///                    MOVE -1             TO ACCTSIDL OF CCRDSLAI
    ///               WHEN FLG-CARDFILTER-NOT-OK
    ///               WHEN FLG-CARDFILTER-BLANK
    ///                    MOVE -1             TO CARDSIDL OF CCRDSLAI
    ///               WHEN OTHER
    ///                    MOVE -1             TO ACCTSIDL OF CCRDSLAI
    ///            END-EVALUATE
    ///
    ///       *    SETUP COLOR
    ///            IF  CDEMO-LAST-MAPSET   EQUAL LIT-CCLISTMAPSET
    ///            AND CDEMO-FROM-PROGRAM  EQUAL LIT-CCLISTPGM
    ///               MOVE DFHDFCOL     TO ACCTSIDC OF CCRDSLAO
    ///               MOVE DFHDFCOL     TO CARDSIDC OF CCRDSLAO
    ///            END-IF
    ///
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               MOVE DFHRED              TO ACCTSIDC OF CCRDSLAO
    ///            END-IF
    ///
    ///            IF FLG-CARDFILTER-NOT-OK
    ///               MOVE DFHRED              TO CARDSIDC OF CCRDSLAO
    ///            END-IF
    ///
    ///            IF  FLG-ACCTFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO ACCTSIDO OF CCRDSLAO
    ///                MOVE DFHRED             TO ACCTSIDC OF CCRDSLAO
    ///            END-IF
    ///
    ///            IF  FLG-CARDFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO CARDSIDO OF CCRDSLAO
    ///                MOVE DFHRED             TO CARDSIDC OF CCRDSLAO
    ///            END-IF
    ///
    ///            IF  WS-NO-INFO-MESSAGE
    ///                MOVE DFHBMDAR           TO INFOMSGC OF CCRDSLAO
    ///            ELSE
    ///                MOVE DFHNEUTR           TO INFOMSGC OF CCRDSLAO
    ///            END-IF
    ///            .
    /// ```
    fn p1300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        let listed = self.sent_by_card_list()
            && self.s.carddemo_commarea.cdemo_last_mapset()
                == self.s.ws_literals.lit_cclistmapset();
        let (acct, card) = (self.acct_flag().to_vec(), self.card_flag().to_vec());
        let i = &mut self.s.ccrdslai;
        let attribute = if listed { DFHBMPRF } else { DFHBMFSE };
        i.set_acctsida(attribute);
        i.set_cardsida(attribute);

        // The cursor: at the first input that is wrong, else the account.
        if acct == b"1" && card != b"1" {
            i.set_cardsidl(&literal(-1));
        } else {
            i.set_acctsidl(&literal(-1));
        }

        let again = self.context() == 1;
        let no_info = blank(self.s.ws_misc_storage.ws_info_msg());
        self.out(|o| {
            if listed {
                o.set_acctsidc(DFHDFCOL);
                o.set_cardsidc(DFHDFCOL);
            }
            if acct == b"0" {
                o.set_acctsidc(DFHRED);
            }
            if card == b"0" {
                o.set_cardsidc(DFHRED);
            }
            if acct == b" " && again {
                o.set_acctsido(b"*");
                o.set_acctsidc(DFHRED);
            }
            if card == b" " && again {
                o.set_cardsido(b"*");
                o.set_cardsidc(DFHRED);
            }
            o.set_infomsgc(if no_info { DFHBMDAR } else { DFHNEUTR });
        });
        Ok(())
    }

    /// `1400-SEND-SCREEN` (`cbl/COCRDSLC.cbl:563-577`).
    ///
    /// ```text
    ///        1400-SEND-SCREEN.
    ///
    ///            MOVE LIT-THISMAPSET         TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP            TO CCARD-NEXT-MAP
    ///            SET  CDEMO-PGM-REENTER TO TRUE
    ///
    ///            EXEC CICS SEND MAP(CCARD-NEXT-MAP)
    ///                           MAPSET(CCARD-NEXT-MAPSET)
    ///                           FROM(CCRDSLAO)
    ///                           CURSOR
    ///                           ERASE
    ///                           FREEKB
    ///                           RESP(WS-RESP-CD)
    ///            END-EXEC
    ///            .
    /// ```
    fn p1400_send_screen(&mut self) -> Result<(), Leave> {
        self.set_context(1);
        let lit = &self.s.ws_literals;
        self.s
            .cc_work_areas
            .set_ccard_next_mapset(lit.lit_thismapset());
        self.s.cc_work_areas.set_ccard_next_map(lit.lit_thismap());
        let from = self.s.ccrdslao();
        let resp = self.cics.send_map(
            self.s.cc_work_areas.ccard_next_map(),
            self.s.cc_work_areas.ccard_next_mapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `2000-PROCESS-INPUTS` (`cbl/COCRDSLC.cbl:582-591`).
    ///
    /// ```text
    ///        2000-PROCESS-INPUTS.
    ///            PERFORM 2100-RECEIVE-MAP
    ///               THRU 2100-RECEIVE-MAP-EXIT
    ///            PERFORM 2200-EDIT-MAP-INPUTS
    ///               THRU 2200-EDIT-MAP-INPUTS-EXIT
    ///            MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG
    ///            MOVE LIT-THISPGM    TO CCARD-NEXT-PROG
    ///            MOVE LIT-THISMAPSET TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP    TO CCARD-NEXT-MAP
    ///            .
    /// ```
    fn p2000_process_inputs(&mut self) -> Result<(), Leave> {
        self.p2100_receive_map()?;
        self.p2200_edit_map_inputs()?;
        let lit = &self.s.ws_literals;
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_error_msg(self.s.ws_misc_storage.ws_return_msg());
        w.set_ccard_next_prog(lit.lit_thispgm());
        w.set_ccard_next_mapset(lit.lit_thismapset());
        w.set_ccard_next_map(lit.lit_thismap());
        Ok(())
    }

    /// `2100-RECEIVE-MAP` (`cbl/COCRDSLC.cbl:596-603`).
    ///
    /// ```text
    ///        2100-RECEIVE-MAP.
    ///            EXEC CICS RECEIVE MAP(LIT-THISMAP)
    ///                      MAPSET(LIT-THISMAPSET)
    ///                      INTO(CCRDSLAI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///            .
    /// ```
    fn p2100_receive_map(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_literals.lit_thismap(),
            self.s.ws_literals.lit_thismapset(),
            self.s.ccrdslai.as_bytes_mut(),
        );
        self.responded(resp);
        Ok(())
    }

    /// `2200-EDIT-MAP-INPUTS` (`cbl/COCRDSLC.cbl:608-641`).
    ///
    /// ```text
    ///        2200-EDIT-MAP-INPUTS.
    ///
    ///            SET INPUT-OK                  TO TRUE
    ///            SET FLG-CARDFILTER-ISVALID    TO TRUE
    ///            SET FLG-ACCTFILTER-ISVALID    TO TRUE
    ///
    ///       *    REPLACE * WITH LOW-VALUES
    ///            IF  ACCTSIDI OF CCRDSLAI = '*'
    ///            OR  ACCTSIDI OF CCRDSLAI = SPACES
    ///                MOVE LOW-VALUES           TO  CC-ACCT-ID
    ///            ELSE
    ///                MOVE ACCTSIDI OF CCRDSLAI TO  CC-ACCT-ID
    ///            END-IF
    ///
    ///            IF  CARDSIDI OF CCRDSLAI = '*'
    ///            OR  CARDSIDI OF CCRDSLAI = SPACES
    ///                MOVE LOW-VALUES           TO  CC-CARD-NUM
    ///            ELSE
    ///                MOVE CARDSIDI OF CCRDSLAI TO  CC-CARD-NUM
    ///            END-IF
    ///
    ///       *    INDIVIDUAL FIELD EDITS
    ///            PERFORM 2210-EDIT-ACCOUNT
    ///               THRU 2210-EDIT-ACCOUNT-EXIT
    ///
    ///            PERFORM 2220-EDIT-CARD
    ///               THRU 2220-EDIT-CARD-EXIT
    ///
    ///       *    CROSS FIELD EDITS
    ///            IF  FLG-ACCTFILTER-BLANK
    ///            AND FLG-CARDFILTER-BLANK
    ///                SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2200_edit_map_inputs(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_input_flag(b"0");
        m.set_ws_edit_card_flag(b"1");
        m.set_ws_edit_acct_flag(b"1");
        let acct = typed(self.s.ccrdslai.acctsidi());
        self.s.cc_work_areas.set_cc_acct_id(&acct);
        let card = typed(self.s.ccrdslai.cardsidi());
        self.s.cc_work_areas.set_cc_card_num(&card);
        self.p2210_edit_account()?;
        self.p2220_edit_card()?;
        if self.acct_flag() == b" " && self.card_flag() == b" " {
            self.s
                .ws_misc_storage
                .set_ws_return_msg(b"No input received");
        }
        Ok(())
    }

    /// `2210-EDIT-ACCOUNT` (`cbl/COCRDSLC.cbl:647-679`).
    ///
    /// ```text
    ///        2210-EDIT-ACCOUNT.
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
    ///               GO TO  2210-EDIT-ACCOUNT-EXIT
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
    ///               GO TO 2210-EDIT-ACCOUNT-EXIT
    ///            ELSE
    ///               MOVE CC-ACCT-ID TO CDEMO-ACCT-ID
    ///               SET FLG-ACCTFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2210_edit_account(&mut self) -> Result<(), Leave> {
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
        Ok(())
    }

    /// `2220-EDIT-CARD` (`cbl/COCRDSLC.cbl:685-720`).
    ///
    /// ```text
    ///        2220-EDIT-CARD.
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
    ///               MOVE ZEROES       TO CDEMO-CARD-NUM
    ///               GO TO  2220-EDIT-CARD-EXIT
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
    ///                               TO WS-RETURN-MSG
    ///               END-IF
    ///               MOVE ZERO       TO CDEMO-CARD-NUM
    ///               GO TO 2220-EDIT-CARD-EXIT
    ///            ELSE
    ///               MOVE CC-CARD-NUM-N TO CDEMO-CARD-NUM
    ///               SET FLG-CARDFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2220_edit_card(&mut self) -> Result<(), Leave> {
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
        Ok(())
    }

    /// `9000-READ-DATA` (`cbl/COCRDSLC.cbl:726-730`).
    ///
    /// ```text
    ///        9000-READ-DATA.
    ///
    ///            PERFORM 9100-GETCARD-BYACCTCARD
    ///               THRU 9100-GETCARD-BYACCTCARD-EXIT
    ///            .
    /// ```
    fn p9000_read_data(&mut self) -> Result<(), Leave> {
        self.p9100_getcard_byacctcard()
    }

    /// `9100-GETCARD-BYACCTCARD` (`cbl/COCRDSLC.cbl:736-773`).
    ///
    /// ```text
    ///        9100-GETCARD-BYACCTCARD.
    ///       *    Read the Card file
    ///       *
    ///       *    MOVE CC-ACCT-ID-N      TO WS-CARD-RID-ACCT-ID
    ///            MOVE CC-CARD-NUM       TO WS-CARD-RID-CARDNUM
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
    ///                       SET DID-NOT-FIND-ACCTCARD-COMBO TO TRUE
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                    TO TRUE
    ///                   IF  WS-RETURN-MSG-OFF
    ///                       SET FLG-ACCTFILTER-NOT-OK      TO TRUE
    ///                   END-IF
    ///                   MOVE 'READ'                        TO ERROR-OPNAME
    ///                   MOVE LIT-CARDFILENAME                TO ERROR-FILE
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

    /// `SEND-PLAIN-TEXT` (`cbl/COCRDSLC.cbl:838-848`).
    ///
    /// ```text
    ///        SEND-PLAIN-TEXT.
    ///            EXEC CICS SEND TEXT
    ///                      FROM(WS-RETURN-MSG)
    ///                      LENGTH(LENGTH OF WS-RETURN-MSG)
    ///                      ERASE
    ///                      FREEKB
    ///            END-EXEC
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC
    ///            .
    /// ```
    fn send_plain_text(&mut self) -> Result<(), Leave> {
        let resp = self.cics.send_text(
            self.s.ws_misc_storage.ws_return_msg(),
            true,
            &["ERASE", "FREEKB"],
        );
        self.cics.unhandled(resp)?;
        self.cics.return_(None, &[])?;
        Err(Leave::Ended)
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

    /// `ABEND-ROUTINE` (`cbl/COCRDSLC.cbl:857-887`).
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
    ///
    ///
    ///
    ///
    ///
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:33 CDT
    ///       *
    /// ```
    fn abend_routine(&mut self) -> Result<(), Leave> {
        let a = &mut self.s.abend_data;
        if a.abend_msg().iter().all(|&b| b == 0) {
            a.set_abend_msg(b"UNEXPECTED ABEND OCCURRED.");
        }
        a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
        self.cics.send_text(a.as_bytes(), false, &[]);
        self.cics.handle("ABEND CANCEL");
        Err(self.cics.abend(b"9999").into())
    }
}
