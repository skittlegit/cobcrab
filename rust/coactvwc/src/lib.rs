//! COACTVWC, an online (CICS) program, ported to Rust from
//! `cbl/COACTVWC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method (GO TO one is `return Ok(())`), nor has
//! SEND-LONG-TEXT, which nothing performs.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{blank, literal, string_into};
use generated::records::cactvwao::Cactvwao;
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;

/// Attributes and extended colours (`cics/DFHBMSCA.cpy`).
const DFHBMFSE: &[u8] = b"A";
const DFHBMDAR: &[u8] = b"<";
const DFHDFCOL: &[u8] = b"\0";
const DFHRED: &[u8] = b"2";
const DFHNEUTR: &[u8] = b"7";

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

/// Run COACTVWC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COACTVWC.cbl:261`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.p0000_main() {
            // HANDLE ABEND LABEL(ABEND-ROUTINE).
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_routine(),
            done => done,
        }
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Cactvwao)) {
        let mut view = self.s.cactvwao();
        change(&mut view);
        self.s.set_cactvwao(&view);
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

    /// The account cannot be shown: an error, and which input is wrong.
    fn acct_not_ok(&mut self) {
        self.input_error();
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
    }

    /// A READ that failed: the message of the file error.
    fn read_failed(&mut self, file: &[u8], resp: i32) {
        let error = self.file_error(file, resp);
        self.s.ws_misc_storage.set_ws_return_msg(&error);
    }

    /// `STRING ... ERROR-RESP reas ERROR-RESP2 INTO WS-RETURN-MSG`, if it
    /// is off.
    fn not_found(&mut self, what: [&[u8]; 3], reas: &[u8]) {
        if self.return_msg_off() {
            let m = &mut self.s.ws_misc_storage;
            let mut message = m.ws_return_msg().to_vec();
            let (resp, reas2) = (m.error_resp(), m.error_resp2());
            string_into(&mut message, &[&what.concat(), resp, reas, reas2]);
            m.set_ws_return_msg(&message);
        }
    }

    /// `0000-MAIN` (`cbl/COACTVWC.cbl:262-393`).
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
    ///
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
    ///       *****************************************************************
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
    ///                       PERFORM 9000-READ-ACCT
    ///                          THRU 9000-READ-ACCT-EXIT
    ///                       PERFORM 1000-SEND-MAP
    ///                          THRU 1000-SEND-MAP-EXIT
    ///                       GO TO COMMON-RETURN
    ///                    END-IF
    ///              WHEN OTHER
    ///                    MOVE LIT-THISPGM    TO ABEND-CULPRIT
    ///                    MOVE '0001'         TO ABEND-CODE
    ///                    MOVE SPACES         TO ABEND-REASON
    ///                    MOVE 'UNEXPECTED DATA SCENARIO'
    ///                                        TO WS-RETURN-MSG
    ///                    PERFORM SEND-PLAIN-TEXT
    ///                       THRU SEND-PLAIN-TEXT-EXIT
    ///            END-EVALUATE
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
            0 => {}
            1 => {
                self.p2000_process_inputs()?;
                if self.s.ws_misc_storage.ws_input_flag() != b"1" {
                    self.p9000_read_acct()?;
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

    /// `COMMON-RETURN` (`cbl/COACTVWC.cbl:394-407`).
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

    /// `1000-SEND-MAP` (`cbl/COACTVWC.cbl:416-425`).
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

    /// `1100-SCREEN-INIT` (`cbl/COACTVWC.cbl:431-455`).
    ///
    /// ```text
    ///        1100-SCREEN-INIT.
    ///            MOVE LOW-VALUES             TO CACTVWAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF CACTVWAO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF CACTVWAO
    ///            MOVE LIT-THISTRANID         TO TRNNAMEO OF CACTVWAO
    ///            MOVE LIT-THISPGM            TO PGMNAMEO OF CACTVWAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF CACTVWAO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF CACTVWAO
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

    /// `1200-SETUP-SCREEN-VARS` (`cbl/COACTVWC.cbl:460-535`).
    ///
    /// ```text
    ///        1200-SETUP-SCREEN-VARS.
    ///       *    INITIALIZE SEARCH CRITERIA
    ///            IF EIBCALEN = 0
    ///               SET  WS-PROMPT-FOR-INPUT TO TRUE
    ///            ELSE
    ///               IF FLG-ACCTFILTER-BLANK
    ///                  MOVE LOW-VALUES   TO ACCTSIDO OF CACTVWAO
    ///               ELSE
    ///                  MOVE CC-ACCT-ID   TO ACCTSIDO OF CACTVWAO
    ///               END-IF
    ///
    ///               IF FOUND-ACCT-IN-MASTER
    ///               OR FOUND-CUST-IN-MASTER
    ///                  MOVE ACCT-ACTIVE-STATUS  TO ACSTTUSO OF CACTVWAO
    ///
    ///                  MOVE ACCT-CURR-BAL       TO ACURBALO OF CACTVWAO
    ///
    ///                  MOVE ACCT-CREDIT-LIMIT   TO ACRDLIMO OF CACTVWAO
    ///
    ///                  MOVE ACCT-CASH-CREDIT-LIMIT
    ///                                           TO ACSHLIMO OF CACTVWAO
    ///
    ///                  MOVE ACCT-CURR-CYC-CREDIT
    ///                                           TO ACRCYCRO OF CACTVWAO
    ///
    ///                  MOVE ACCT-CURR-CYC-DEBIT TO ACRCYDBO OF CACTVWAO
    ///
    ///                  MOVE ACCT-OPEN-DATE      TO ADTOPENO OF CACTVWAO
    ///                  MOVE ACCT-EXPIRAION-DATE TO AEXPDTO  OF CACTVWAO
    ///                  MOVE ACCT-REISSUE-DATE   TO AREISDTO OF CACTVWAO
    ///                  MOVE ACCT-GROUP-ID       TO AADDGRPO OF CACTVWAO
    ///               END-IF
    ///
    ///               IF FOUND-CUST-IN-MASTER
    ///                 MOVE CUST-ID              TO ACSTNUMO OF CACTVWAO
    ///       *         MOVE CUST-SSN             TO ACSTSSNO OF CACTVWAO
    ///                 STRING
    ///                     CUST-SSN(1:3)
    ///                     '-'
    ///                     CUST-SSN(4:2)
    ///                     '-'
    ///                     CUST-SSN(6:4)
    ///                     DELIMITED BY SIZE
    ///                     INTO ACSTSSNO OF CACTVWAO
    ///                 END-STRING
    ///                 MOVE CUST-FICO-CREDIT-SCORE
    ///                                           TO ACSTFCOO OF CACTVWAO
    ///                 MOVE CUST-DOB-YYYY-MM-DD  TO ACSTDOBO OF CACTVWAO
    ///                 MOVE CUST-FIRST-NAME      TO ACSFNAMO OF CACTVWAO
    ///                 MOVE CUST-MIDDLE-NAME     TO ACSMNAMO OF CACTVWAO
    ///                 MOVE CUST-LAST-NAME       TO ACSLNAMO OF CACTVWAO
    ///                 MOVE CUST-ADDR-LINE-1     TO ACSADL1O OF CACTVWAO
    ///                 MOVE CUST-ADDR-LINE-2     TO ACSADL2O OF CACTVWAO
    ///                 MOVE CUST-ADDR-LINE-3     TO ACSCITYO OF CACTVWAO
    ///                 MOVE CUST-ADDR-STATE-CD   TO ACSSTTEO OF CACTVWAO
    ///                 MOVE CUST-ADDR-ZIP        TO ACSZIPCO OF CACTVWAO
    ///                 MOVE CUST-ADDR-COUNTRY-CD TO ACSCTRYO OF CACTVWAO
    ///                 MOVE CUST-PHONE-NUM-1     TO ACSPHN1O OF CACTVWAO
    ///                 MOVE CUST-PHONE-NUM-2     TO ACSPHN2O OF CACTVWAO
    ///                 MOVE CUST-GOVT-ISSUED-ID  TO ACSGOVTO OF CACTVWAO
    ///                 MOVE CUST-EFT-ACCOUNT-ID  TO ACSEFTCO OF CACTVWAO
    ///                 MOVE CUST-PRI-CARD-HOLDER-IND
    ///                                           TO ACSPFLGO OF CACTVWAO
    ///               END-IF
    ///
    ///             END-IF
    ///
    ///       *    SETUP MESSAGE
    ///            IF WS-NO-INFO-MESSAGE
    ///              SET WS-PROMPT-FOR-INPUT TO TRUE
    ///            END-IF
    ///
    ///            MOVE WS-RETURN-MSG          TO ERRMSGO OF CACTVWAO
    ///
    ///            MOVE WS-INFO-MSG            TO INFOMSGO OF CACTVWAO
    ///            .
    /// ```
    fn p1200_setup_screen_vars(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.s
                .ws_misc_storage
                .set_ws_info_msg(b"Enter or update id of account to display");
        } else {
            let acct = if self.acct_flag() == b" " {
                vec![0; 11]
            } else {
                self.s.cc_work_areas.cc_acct_id().to_vec()
            };
            self.out(|o| o.set_acctsido(&acct));

            let m = &self.s.ws_misc_storage;
            let customer = m.ws_cust_master_read_flag() == b"1";
            if customer || m.ws_account_master_read_flag() == b"1" {
                let a = self.s.account_record.clone();
                self.out(|o| {
                    o.set_acsttuso(a.acct_active_status());
                    o.move_acurbalo(&mut a.acct_curr_bal_stored());
                    o.move_acrdlimo(&mut a.acct_credit_limit_stored());
                    o.move_acshlimo(&mut a.acct_cash_credit_limit_stored());
                    o.move_acrcycro(&mut a.acct_curr_cyc_credit_stored());
                    o.move_acrcydbo(&mut a.acct_curr_cyc_debit_stored());
                    o.set_adtopeno(a.acct_open_date());
                    o.set_aexpdto(a.acct_expiraion_date());
                    o.set_areisdto(a.acct_reissue_date());
                    o.set_aaddgrpo(a.acct_group_id());
                });
            }
            if customer {
                let c = self.s.customer_record.clone();
                let ssn = c.cust_ssn_stored().bytes;
                let ssn = [&ssn[..3], b"-", &ssn[3..5], b"-", &ssn[5..9]];
                self.out(|o| {
                    let mut to = o.acstssno().to_vec();
                    string_into(&mut to, &ssn);
                    o.set_acstssno(&to);
                    o.set_acstnumo(&c.cust_id_stored().bytes);
                    o.set_acstfcoo(&c.cust_fico_credit_score_stored().bytes);
                    o.set_acstdobo(c.cust_dob_yyyy_mm_dd());
                    o.set_acsfnamo(c.cust_first_name());
                    o.set_acsmnamo(c.cust_middle_name());
                    o.set_acslnamo(c.cust_last_name());
                    o.set_acsadl1o(c.cust_addr_line_1());
                    o.set_acsadl2o(c.cust_addr_line_2());
                    o.set_acscityo(c.cust_addr_line_3());
                    o.set_acsstteo(c.cust_addr_state_cd());
                    o.set_acszipco(c.cust_addr_zip());
                    o.set_acsctryo(c.cust_addr_country_cd());
                    o.set_acsphn1o(c.cust_phone_num_1());
                    o.set_acsphn2o(c.cust_phone_num_2());
                    o.set_acsgovto(c.cust_govt_issued_id());
                    o.set_acseftco(c.cust_eft_account_id());
                    o.set_acspflgo(c.cust_pri_card_holder_ind());
                });
            }
        }

        let m = &mut self.s.ws_misc_storage;
        if blank(m.ws_info_msg()) {
            m.set_ws_info_msg(b"Enter or update id of account to display");
        }
        let (error, info) = (m.ws_return_msg().to_vec(), m.ws_info_msg().to_vec());
        self.out(|o| {
            o.set_errmsgo(&error);
            o.set_infomsgo(&info);
        });
        Ok(())
    }

    /// `1300-SETUP-SCREEN-ATTRS` (`cbl/COACTVWC.cbl:541-572`).
    ///
    /// ```text
    ///        1300-SETUP-SCREEN-ATTRS.
    ///       *    PROTECT OR UNPROTECT BASED ON CONTEXT
    ///            MOVE DFHBMFSE               TO ACCTSIDA OF CACTVWAI
    ///
    ///       *    POSITION CURSOR
    ///            EVALUATE TRUE
    ///               WHEN FLG-ACCTFILTER-NOT-OK
    ///               WHEN FLG-ACCTFILTER-BLANK
    ///                    MOVE -1             TO ACCTSIDL OF CACTVWAI
    ///               WHEN OTHER
    ///                    MOVE -1             TO ACCTSIDL OF CACTVWAI
    ///            END-EVALUATE
    ///
    ///       *    SETUP COLOR
    ///            MOVE DFHDFCOL               TO ACCTSIDC OF CACTVWAO
    ///
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               MOVE DFHRED              TO ACCTSIDC OF CACTVWAO
    ///            END-IF
    ///
    ///            IF  FLG-ACCTFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO ACCTSIDO OF CACTVWAO
    ///                MOVE DFHRED             TO ACCTSIDC OF CACTVWAO
    ///            END-IF
    ///
    ///            IF  WS-NO-INFO-MESSAGE
    ///                MOVE DFHBMDAR           TO INFOMSGC OF CACTVWAO
    ///            ELSE
    ///                MOVE DFHNEUTR           TO INFOMSGC OF CACTVWAO
    ///            END-IF
    ///            .
    /// ```
    fn p1300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        self.s.cactvwai.set_acctsida(DFHBMFSE);
        // The cursor goes there whatever the account's flag.
        self.s.cactvwai.set_acctsidl(&literal(-1));

        let flag = self.acct_flag().to_vec();
        let again = self.context() == 1;
        let no_info = blank(self.s.ws_misc_storage.ws_info_msg());
        self.out(|o| {
            o.set_acctsidc(DFHDFCOL);
            if flag == b"0" {
                o.set_acctsidc(DFHRED);
            }
            if flag == b" " && again {
                o.set_acctsido(b"*");
                o.set_acctsidc(DFHRED);
            }
            o.set_infomsgc(if no_info { DFHBMDAR } else { DFHNEUTR });
        });
        Ok(())
    }

    /// `1400-SEND-SCREEN` (`cbl/COACTVWC.cbl:577-591`).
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
    ///                           FROM(CACTVWAO)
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
        let from = self.s.cactvwao();
        let resp = self.cics.send_map(
            self.s.cc_work_areas.ccard_next_map(),
            self.s.cc_work_areas.ccard_next_mapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `2000-PROCESS-INPUTS` (`cbl/COACTVWC.cbl:596-605`).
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

    /// `2100-RECEIVE-MAP` (`cbl/COACTVWC.cbl:610-617`).
    ///
    /// ```text
    ///        2100-RECEIVE-MAP.
    ///            EXEC CICS RECEIVE MAP(LIT-THISMAP)
    ///                      MAPSET(LIT-THISMAPSET)
    ///                      INTO(CACTVWAI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///            .
    /// ```
    fn p2100_receive_map(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_literals.lit_thismap(),
            self.s.ws_literals.lit_thismapset(),
            self.s.cactvwai.as_bytes_mut(),
        );
        self.responded(resp);
        Ok(())
    }

    /// `2200-EDIT-MAP-INPUTS` (`cbl/COACTVWC.cbl:622-643`).
    ///
    /// ```text
    ///        2200-EDIT-MAP-INPUTS.
    ///
    ///            SET INPUT-OK                  TO TRUE
    ///            SET FLG-ACCTFILTER-ISVALID    TO TRUE
    ///
    ///       *    REPLACE * WITH LOW-VALUES
    ///            IF  ACCTSIDI OF CACTVWAI = '*'
    ///            OR  ACCTSIDI OF CACTVWAI = SPACES
    ///                MOVE LOW-VALUES           TO  CC-ACCT-ID
    ///            ELSE
    ///                MOVE ACCTSIDI OF CACTVWAI TO  CC-ACCT-ID
    ///            END-IF
    ///
    ///       *    INDIVIDUAL FIELD EDITS
    ///            PERFORM 2210-EDIT-ACCOUNT
    ///               THRU 2210-EDIT-ACCOUNT-EXIT
    ///
    ///       *    CROSS FIELD EDITS
    ///            IF  FLG-ACCTFILTER-BLANK
    ///                SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2200_edit_map_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"1");
        let acct = typed(&self.s.cactvwai.acctsidi_stored().bytes);
        self.s.cc_work_areas.set_cc_acct_id(&acct);
        self.p2210_edit_account()?;
        if self.acct_flag() == b" " {
            self.s
                .ws_misc_storage
                .set_ws_return_msg(b"No input received");
        }
        Ok(())
    }

    /// `2210-EDIT-ACCOUNT` (`cbl/COACTVWC.cbl:649-681`).
    ///
    /// ```text
    ///        2210-EDIT-ACCOUNT.
    ///            SET FLG-ACCTFILTER-NOT-OK TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-ACCT-ID   EQUAL LOW-VALUES
    ///            OR CC-ACCT-ID   EQUAL SPACES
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
    ///            OR CC-ACCT-ID  EQUAL ZEROES
    ///               SET INPUT-ERROR TO TRUE
    ///               SET FLG-ACCTFILTER-NOT-OK TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                 MOVE
    ///               'Account Filter must  be a non-zero 11 digit number'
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
        let acct = self.s.cc_work_areas.cc_acct_id().to_vec();
        if blank(&acct) {
            self.input_error();
            self.s.ws_misc_storage.set_ws_edit_acct_flag(b" ");
            self.message_if_off(b"Account number not provided");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            return Ok(());
        }
        if !acct.iter().all(u8::is_ascii_digit) || acct.iter().all(|&b| b == b'0') {
            self.acct_not_ok();
            self.message_if_off(b"Account Filter must  be a non-zero 11 digit number");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            return Ok(());
        }
        let mut id = Field::new(Pic::new(11, 0, false, Usage::Display));
        move_alphanumeric(&acct, &mut id);
        self.s.carddemo_commarea.set_cdemo_acct_id(&id);
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"1");
        Ok(())
    }

    /// `9000-READ-ACCT` (`cbl/COACTVWC.cbl:687-718`).
    ///
    /// ```text
    ///        9000-READ-ACCT.
    ///
    ///            SET  WS-NO-INFO-MESSAGE  TO TRUE
    ///
    ///            MOVE CDEMO-ACCT-ID TO WS-CARD-RID-ACCT-ID
    ///
    ///            PERFORM 9200-GETCARDXREF-BYACCT
    ///               THRU 9200-GETCARDXREF-BYACCT-EXIT
    ///
    ///       *    IF DID-NOT-FIND-ACCT-IN-CARDXREF
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///            PERFORM 9300-GETACCTDATA-BYACCT
    ///               THRU 9300-GETACCTDATA-BYACCT-EXIT
    ///
    ///            IF DID-NOT-FIND-ACCT-IN-ACCTDAT
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///            MOVE CDEMO-CUST-ID TO WS-CARD-RID-CUST-ID
    ///
    ///            PERFORM 9400-GETCUSTDATA-BYCUST
    ///               THRU 9400-GETCUSTDATA-BYCUST-EXIT
    ///
    ///            IF DID-NOT-FIND-CUST-IN-CUSTDAT
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///
    ///            .
    /// ```
    fn p9000_read_acct(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_info_msg(b" ");
        m.move_ws_card_rid_acct_id(&mut self.s.carddemo_commarea.cdemo_acct_id_stored());
        self.p9200_getcardxref_byacct()?;
        if self.acct_flag() == b"0" {
            return Ok(());
        }
        self.p9300_getacctdata_byacct()?;
        // DID-NOT-FIND-ACCT-IN-ACCTDAT is never set, so the customer is
        // read even for an account that is not there.
        self.s
            .ws_misc_storage
            .move_ws_card_rid_cust_id(&mut self.s.carddemo_commarea.cdemo_cust_id_stored());
        self.p9400_getcustdata_bycust()
    }

    /// `9200-GETCARDXREF-BYACCT` (`cbl/COACTVWC.cbl:723-770`).
    ///
    /// ```text
    ///        9200-GETCARDXREF-BYACCT.
    ///
    ///       *    Read the Card file. Access via alternate index ACCTID
    ///       *
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-CARDXREFNAME-ACCT-PATH)
    ///                 RIDFLD    (WS-CARD-RID-ACCT-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-ACCT-ID-X)
    ///                 INTO      (CARD-XREF-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-XREF-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   MOVE XREF-CUST-ID               TO CDEMO-CUST-ID
    ///                   MOVE XREF-CARD-NUM              TO CDEMO-CARD-NUM
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK       TO TRUE
    ///                   IF WS-RETURN-MSG-OFF
    ///                     MOVE WS-RESP-CD               TO ERROR-RESP
    ///                     MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                     STRING
    ///                     'Account:'
    ///                      WS-CARD-RID-ACCT-ID-X
    ///                     ' not found in'
    ///                     ' Cross ref file.  Resp:'
    ///                     ERROR-RESP
    ///                     ' Reas:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CARDXREFNAME-ACCT-PATH TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *          PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9200_getcardxref_byacct(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_cardxrefname_acct_path().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.card_xref_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                let x = &self.s.card_xref_record;
                let c = &mut self.s.carddemo_commarea;
                c.move_cdemo_cust_id(&mut x.xref_cust_id_stored());
                let mut card = Field::new(Pic::new(16, 0, false, Usage::Display));
                move_alphanumeric(x.xref_card_num(), &mut card);
                c.set_cdemo_card_num(&card);
                Ok(())
            }
            resp::NOTFND => {
                self.acct_not_ok();
                if self.return_msg_off() {
                    self.show_resp(resp);
                }
                self.not_found(
                    [b"Account:", &rid, b" not found in Cross ref file.  Resp:"],
                    b" Reas:",
                );
                Ok(())
            }
            _ => {
                self.acct_not_ok();
                self.read_failed(&file, resp);
                Ok(())
            }
        }
    }

    /// `9300-GETACCTDATA-BYACCT` (`cbl/COACTVWC.cbl:774-820`).
    ///
    /// ```text
    ///        9300-GETACCTDATA-BYACCT.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-ACCTFILENAME)
    ///                 RIDFLD    (WS-CARD-RID-ACCT-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-ACCT-ID-X)
    ///                 INTO      (ACCOUNT-RECORD)
    ///                 LENGTH    (LENGTH OF ACCOUNT-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   SET FOUND-ACCT-IN-MASTER        TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK       TO TRUE
    ///       *           SET DID-NOT-FIND-ACCT-IN-ACCTDAT TO TRUE
    ///                   IF WS-RETURN-MSG-OFF
    ///                     MOVE WS-RESP-CD               TO ERROR-RESP
    ///                     MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                     STRING
    ///                     'Account:'
    ///                      WS-CARD-RID-ACCT-ID-X
    ///                     ' not found in'
    ///                     ' Acct Master file.Resp:'
    ///                     ERROR-RESP
    ///                     ' Reas:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///       *
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-ACCTFILENAME           TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *           PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9300_getacctdata_byacct(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_acctfilename().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.account_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.s.ws_misc_storage.set_ws_account_master_read_flag(b"1");
                Ok(())
            }
            resp::NOTFND => {
                self.acct_not_ok();
                if self.return_msg_off() {
                    self.show_resp(resp);
                }
                self.not_found(
                    [b"Account:", &rid, b" not found in Acct Master file.Resp:"],
                    b" Reas:",
                );
                Ok(())
            }
            _ => {
                self.acct_not_ok();
                self.read_failed(&file, resp);
                Ok(())
            }
        }
    }

    /// `9400-GETCUSTDATA-BYCUST` (`cbl/COACTVWC.cbl:825-869`).
    ///
    /// ```text
    ///        9400-GETCUSTDATA-BYCUST.
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-CUSTFILENAME)
    ///                 RIDFLD    (WS-CARD-RID-CUST-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-CUST-ID-X)
    ///                 INTO      (CUSTOMER-RECORD)
    ///                 LENGTH    (LENGTH OF CUSTOMER-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   SET FOUND-CUST-IN-MASTER        TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-CUSTFILTER-NOT-OK       TO TRUE
    ///       *           SET DID-NOT-FIND-CUST-IN-CUSTDAT TO TRUE
    ///                   MOVE WS-RESP-CD               TO ERROR-RESP
    ///                   MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                   IF WS-RETURN-MSG-OFF
    ///                     STRING
    ///                     'CustId:'
    ///                      WS-CARD-RID-CUST-ID-X
    ///                     ' not found'
    ///                     ' in customer master.Resp: '
    ///                     ERROR-RESP
    ///                     ' REAS:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-CUSTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CUSTFILENAME           TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *           PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9400_getcustdata_bycust(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_custfilename().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_cust_id_x().to_vec();
        let into = self.s.customer_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.s.ws_misc_storage.set_ws_cust_master_read_flag(b"1");
                Ok(())
            }
            resp::NOTFND => {
                self.input_error();
                self.s.ws_misc_storage.set_ws_edit_cust_flag(b"0");
                self.show_resp(resp);
                self.not_found(
                    [b"CustId:", &rid, b" not found in customer master.Resp: "],
                    b" REAS:",
                );
                Ok(())
            }
            _ => {
                self.input_error();
                self.s.ws_misc_storage.set_ws_edit_cust_flag(b"0");
                self.read_failed(&file, resp);
                Ok(())
            }
        }
    }

    /// `SEND-PLAIN-TEXT` (`cbl/COACTVWC.cbl:877-887`).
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

    /// `ABEND-ROUTINE` (`cbl/COACTVWC.cbl:916-941`).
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
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:32 CDT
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
