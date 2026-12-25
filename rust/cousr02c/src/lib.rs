//! COUSR02C, an online (CICS) program, ported to Rust from
//! `cbl/COUSR02C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{before_space, blank, literal, string_into};
use generated::records::cousr2ao::Cousr2ao;

/// Extended colour attributes (`cics/DFHBMSCA.cpy`).
const DFHRED: &[u8] = b"2";
const DFHGREEN: &[u8] = b"4";
const DFHNEUTR: &[u8] = b"7";
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COUSR02C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COUSR02C.cbl:81`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        // MAIN-PARA ends with RETURN: control never falls through it.
        self.main_para()
    }

    /// `CDEMO-PGM-REENTER`.
    fn reenter(&self) -> bool {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole() == 1
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Cousr2ao)) {
        let mut view = self.s.cousr2ao();
        change(&mut view);
        self.s.set_cousr2ao(&view);
    }

    /// RESP and RESP2 of a command into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) {
        self.s.ws_variables.set_ws_resp_cd(&literal(resp));
        self.s.ws_variables.set_ws_reas_cd(&literal(0));
    }

    /// `MOVE ... TO WS-MESSAGE`.
    fn message(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_message(text);
    }

    /// `MOVE 'Y' TO WS-ERR-FLG` and a message.
    fn error(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_err_flg(b"Y");
        self.message(text);
    }

    /// `ERR-FLG-ON`.
    fn err_flg_on(&self) -> bool {
        self.s.ws_variables.ws_err_flg() == b"Y"
    }

    /// `DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD`.
    fn display_resp(&mut self) {
        let v = &self.s.ws_variables;
        let shown = [v.ws_resp_cd(), v.ws_reas_cd()].map(|n| n.map(|n| n.display()));
        let [Ok(resp), Ok(reas)] = shown else {
            unreachable!("WS-RESP-CD and WS-REAS-CD hold what a command left")
        };
        self.cics
            .display(&[b"RESP:", resp.as_bytes(), b"REAS:", reas.as_bytes()]);
    }

    /// `MAIN-PARA` (`cbl/COUSR02C.cbl:82-142`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF     TO TRUE
    ///            SET USR-MODIFIED-NO TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COUSR2AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COUSR2AO
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    IF CDEMO-CU02-USR-SELECTED NOT =
    ///                                               SPACES AND LOW-VALUES
    ///                        MOVE CDEMO-CU02-USR-SELECTED TO
    ///                             USRIDINI OF COUSR2AI
    ///                        PERFORM PROCESS-ENTER-KEY
    ///                    END-IF
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-USRUPD-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            PERFORM UPDATE-USER-INFO
    ///                            IF CDEMO-FROM-PROGRAM = SPACES OR LOW-VALUES
    ///                                MOVE 'COADM01C' TO CDEMO-TO-PROGRAM
    ///                            ELSE
    ///                                MOVE CDEMO-FROM-PROGRAM TO
    ///                                CDEMO-TO-PROGRAM
    ///                            END-IF
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF4
    ///                            PERFORM CLEAR-CURRENT-SCREEN
    ///                        WHEN DFHPF5
    ///                            PERFORM UPDATE-USER-INFO
    ///                        WHEN DFHPF12
    ///                            MOVE 'COADM01C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-USRUPD-SCREEN
    ///                    END-EVALUATE
    ///                END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-ENTER-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_err_flg(b"N");
        self.s.ws_variables.set_ws_usr_modified(b"N");
        self.message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        if self.cics.eib.calen() == 0 {
            self.s.carddemo_commarea.set_cdemo_to_program(b"COSGN00C");
            self.return_to_prev_screen()?;
        } else {
            self.s
                .carddemo_commarea
                .set_carddemo_commarea(&self.commarea);
            if !self.reenter() {
                self.s.carddemo_commarea.set_cdemo_pgm_context(&literal(1));
                self.out(|o| o.as_bytes_mut().fill(0));
                self.s.cousr2ai.set_usridinl(&literal(-1));
                let selected = self.s.carddemo_commarea.cdemo_cu02_usr_selected();
                if !blank(selected) {
                    self.s.cousr2ai.set_usridini(selected);
                    self.process_enter_key()?;
                }
                self.send_usrupd_screen()?;
            } else {
                self.receive_usrupd_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.update_user_info()?;
                        let c = &mut self.s.carddemo_commarea;
                        if blank(c.cdemo_from_program()) {
                            c.set_cdemo_to_program(b"COADM01C");
                        } else {
                            let from = c.cdemo_from_program().to_vec();
                            c.set_cdemo_to_program(&from);
                        }
                        self.return_to_prev_screen()?;
                    }
                    "PF4" => self.clear_current_screen()?,
                    "PF5" => self.update_user_info()?,
                    "PF12" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COADM01C");
                        self.return_to_prev_screen()?;
                    }
                    _ => {
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_usrupd_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COUSR02C.cbl:143-176`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            EVALUATE TRUE
    ///                WHEN USRIDINI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN OTHER
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE SPACES      TO FNAMEI   OF COUSR2AI
    ///                                    LNAMEI   OF COUSR2AI
    ///                                    PASSWDI  OF COUSR2AI
    ///                                    USRTYPEI OF COUSR2AI
    ///                MOVE USRIDINI  OF COUSR2AI TO SEC-USR-ID
    ///                PERFORM READ-USER-SEC-FILE
    ///            END-IF.
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE SEC-USR-FNAME      TO FNAMEI    OF COUSR2AI
    ///                MOVE SEC-USR-LNAME      TO LNAMEI    OF COUSR2AI
    ///                MOVE SEC-USR-PWD        TO PASSWDI   OF COUSR2AI
    ///                MOVE SEC-USR-TYPE       TO USRTYPEI  OF COUSR2AI
    ///                PERFORM SEND-USRUPD-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      UPDATE-USER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        self.s.cousr2ai.set_usridinl(&literal(-1));
        if blank(self.s.cousr2ai.usridini()) {
            self.error(b"User ID can NOT be empty...");
            self.send_usrupd_screen()?;
        }

        if !self.err_flg_on() {
            let i = &mut self.s.cousr2ai;
            i.set_fnamei(b" ");
            i.set_lnamei(b" ");
            i.set_passwdi(b" ");
            i.set_usrtypei(b" ");
            self.s.sec_user_data.set_sec_usr_id(i.usridini());
            self.read_user_sec_file()?;
        }
        if !self.err_flg_on() {
            let (i, user) = (&mut self.s.cousr2ai, &self.s.sec_user_data);
            i.set_fnamei(user.sec_usr_fname());
            i.set_lnamei(user.sec_usr_lname());
            i.set_passwdi(user.sec_usr_pwd());
            i.set_usrtypei(user.sec_usr_type());
            self.send_usrupd_screen()?;
        }
        Ok(())
    }

    /// `UPDATE-USER-INFO` (`cbl/COUSR02C.cbl:177-249`).
    ///
    /// ```text
    ///        UPDATE-USER-INFO.
    ///
    ///            EVALUATE TRUE
    ///                WHEN USRIDINI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN FNAMEI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'First Name can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO FNAMEL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN LNAMEI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Last Name can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO LNAMEL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN PASSWDI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Password can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO PASSWDL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN USRTYPEI OF COUSR2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User Type can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRTYPEL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN OTHER
    ///                    MOVE -1       TO FNAMEL OF COUSR2AI
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE USRIDINI  OF COUSR2AI TO SEC-USR-ID
    ///                PERFORM READ-USER-SEC-FILE
    ///
    ///                IF FNAMEI  OF COUSR2AI NOT = SEC-USR-FNAME
    ///                    MOVE FNAMEI   OF COUSR2AI TO SEC-USR-FNAME
    ///                    SET USR-MODIFIED-YES TO TRUE
    ///                END-IF
    ///                IF LNAMEI  OF COUSR2AI NOT = SEC-USR-LNAME
    ///                    MOVE LNAMEI   OF COUSR2AI TO SEC-USR-LNAME
    ///                    SET USR-MODIFIED-YES TO TRUE
    ///                END-IF
    ///                IF PASSWDI  OF COUSR2AI NOT = SEC-USR-PWD
    ///                    MOVE PASSWDI  OF COUSR2AI TO SEC-USR-PWD
    ///                    SET USR-MODIFIED-YES TO TRUE
    ///                END-IF
    ///                IF USRTYPEI  OF COUSR2AI NOT = SEC-USR-TYPE
    ///                    MOVE USRTYPEI OF COUSR2AI TO SEC-USR-TYPE
    ///                    SET USR-MODIFIED-YES TO TRUE
    ///                END-IF
    ///
    ///                IF USR-MODIFIED-YES
    ///                    PERFORM UPDATE-USER-SEC-FILE
    ///                ELSE
    ///                    MOVE 'Please modify to update ...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE DFHRED       TO ERRMSGC  OF COUSR2AO
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                END-IF
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn update_user_info(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cousr2ai;
        if blank(i.usridini()) {
            i.set_usridinl(&literal(-1));
            self.error(b"User ID can NOT be empty...");
            self.send_usrupd_screen()?;
        } else if blank(i.fnamei()) {
            i.set_fnamel(&literal(-1));
            self.error(b"First Name can NOT be empty...");
            self.send_usrupd_screen()?;
        } else if blank(i.lnamei()) {
            i.set_lnamel(&literal(-1));
            self.error(b"Last Name can NOT be empty...");
            self.send_usrupd_screen()?;
        } else if blank(i.passwdi()) {
            i.set_passwdl(&literal(-1));
            self.error(b"Password can NOT be empty...");
            self.send_usrupd_screen()?;
        } else if blank(i.usrtypei()) {
            i.set_usrtypel(&literal(-1));
            self.error(b"User Type can NOT be empty...");
            self.send_usrupd_screen()?;
        } else {
            i.set_fnamel(&literal(-1));
        }

        if !self.err_flg_on() {
            let user = self.s.cousr2ai.usridini();
            self.s.sec_user_data.set_sec_usr_id(user);
            self.read_user_sec_file()?;

            let (i, user) = (&self.s.cousr2ai, &mut self.s.sec_user_data);
            let mut modified = false;
            if i.fnamei() != user.sec_usr_fname() {
                user.set_sec_usr_fname(i.fnamei());
                modified = true;
            }
            if i.lnamei() != user.sec_usr_lname() {
                user.set_sec_usr_lname(i.lnamei());
                modified = true;
            }
            if i.passwdi() != user.sec_usr_pwd() {
                user.set_sec_usr_pwd(i.passwdi());
                modified = true;
            }
            if i.usrtypei() != user.sec_usr_type() {
                user.set_sec_usr_type(i.usrtypei());
                modified = true;
            }
            if modified {
                self.s.ws_variables.set_ws_usr_modified(b"Y");
            }
            if self.s.ws_variables.ws_usr_modified() == b"Y" {
                self.update_user_sec_file()?;
            } else {
                self.message(b"Please modify to update ...");
                self.out(|o| o.set_errmsgc(DFHRED));
                self.send_usrupd_screen()?;
            }
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COUSR02C.cbl:250-265`).
    ///
    /// ```text
    ///        RETURN-TO-PREV-SCREEN.
    ///
    ///            IF CDEMO-TO-PROGRAM = LOW-VALUES OR SPACES
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///            END-IF
    ///            MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///            MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///            MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                COMMAREA(CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-USRUPD-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn return_to_prev_screen(&mut self) -> Result<(), Leave> {
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
        let c = &mut self.s.carddemo_commarea;
        if blank(c.cdemo_to_program()) {
            c.set_cdemo_to_program(b"COSGN00C");
        }
        c.set_cdemo_from_tranid(&tranid);
        c.set_cdemo_from_program(&pgmname);
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-USRUPD-SCREEN` (`cbl/COUSR02C.cbl:266-282`).
    ///
    /// ```text
    ///        SEND-USRUPD-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COUSR2AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COUSR2A')
    ///                      MAPSET('COUSR02')
    ///                      FROM(COUSR2AO)
    ///                      ERASE
    ///                      CURSOR
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-USRUPD-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_usrupd_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.cousr2ao();
        let resp = self.cics.send_map(
            b"COUSR2A",
            b"COUSR02",
            from.as_bytes(),
            &["ERASE", "CURSOR"],
        );
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-USRUPD-SCREEN` (`cbl/COUSR02C.cbl:283-295`).
    ///
    /// ```text
    ///        RECEIVE-USRUPD-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COUSR2A')
    ///                      MAPSET('COUSR02')
    ///                      INTO(COUSR2AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_usrupd_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.cousr2ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COUSR2A", b"COUSR02", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COUSR02C.cbl:296-319`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COUSR2AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COUSR2AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COUSR2AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COUSR2AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COUSR2AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COUSR2AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn populate_header_info(&mut self) -> Result<(), Leave> {
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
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

    /// `READ-USER-SEC-FILE` (`cbl/COUSR02C.cbl:320-357`).
    ///
    /// ```text
    ///        READ-USER-SEC-FILE.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 INTO      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RIDFLD    (SEC-USR-ID)
    ///                 KEYLENGTH (LENGTH OF SEC-USR-ID)
    ///                 UPDATE
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                    MOVE 'Press PF5 key to save your updates ...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE DFHNEUTR       TO ERRMSGC  OF COUSR2AO
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO FNAMEL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      UPDATE-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn read_user_sec_file(&mut self) -> Result<(), Leave> {
        let ridfld = self.s.sec_user_data.sec_usr_id().to_vec();
        let resp = self.cics.read(
            self.s.ws_variables.ws_usrsec_file(),
            &ridfld,
            self.s.sec_user_data.as_bytes_mut(),
            true,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.message(b"Press PF5 key to save your updates ...");
                self.out(|o| o.set_errmsgc(DFHNEUTR));
            }
            resp::NOTFND => {
                self.error(b"User ID NOT found...");
                self.s.cousr2ai.set_usridinl(&literal(-1));
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup User...");
                self.s.cousr2ai.set_fnamel(&literal(-1));
            }
        }
        // Every arm ends with PERFORM SEND-USRUPD-SCREEN.
        self.send_usrupd_screen()
    }

    /// `UPDATE-USER-SEC-FILE` (`cbl/COUSR02C.cbl:358-394`).
    ///
    /// ```text
    ///        UPDATE-USER-SEC-FILE.
    ///
    ///            EXEC CICS REWRITE
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 FROM      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    MOVE SPACES             TO WS-MESSAGE
    ///                    MOVE DFHGREEN           TO ERRMSGC  OF COUSR2AO
    ///                    STRING 'User '     DELIMITED BY SIZE
    ///                           SEC-USR-ID  DELIMITED BY SPACE
    ///                           ' has been updated ...' DELIMITED BY SIZE
    ///                      INTO WS-MESSAGE
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Update User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO FNAMEL OF COUSR2AI
    ///                    PERFORM SEND-USRUPD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      CLEAR-CURRENT-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn update_user_sec_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.rewrite(
            self.s.ws_variables.ws_usrsec_file(),
            self.s.sec_user_data.as_bytes(),
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.message(b" ");
                self.out(|o| o.set_errmsgc(DFHGREEN));
                let mut message = self.s.ws_variables.ws_message().to_vec();
                let user = before_space(self.s.sec_user_data.sec_usr_id());
                string_into(&mut message, &[b"User ", user, b" has been updated ..."]);
                self.message(&message);
            }
            resp::NOTFND => {
                self.error(b"User ID NOT found...");
                self.s.cousr2ai.set_usridinl(&literal(-1));
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to Update User...");
                self.s.cousr2ai.set_fnamel(&literal(-1));
            }
        }
        // Every arm ends with PERFORM SEND-USRUPD-SCREEN.
        self.send_usrupd_screen()
    }

    /// `CLEAR-CURRENT-SCREEN` (`cbl/COUSR02C.cbl:395-402`).
    ///
    /// ```text
    ///        CLEAR-CURRENT-SCREEN.
    ///
    ///            PERFORM INITIALIZE-ALL-FIELDS.
    ///            PERFORM SEND-USRUPD-SCREEN.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-ALL-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn clear_current_screen(&mut self) -> Result<(), Leave> {
        self.initialize_all_fields()?;
        self.send_usrupd_screen()
    }

    /// `INITIALIZE-ALL-FIELDS` (`cbl/COUSR02C.cbl:403-414`).
    ///
    /// ```text
    ///        INITIALIZE-ALL-FIELDS.
    ///
    ///            MOVE -1              TO USRIDINL OF COUSR2AI
    ///            MOVE SPACES          TO USRIDINI OF COUSR2AI
    ///                                    FNAMEI   OF COUSR2AI
    ///                                    LNAMEI   OF COUSR2AI
    ///                                    PASSWDI  OF COUSR2AI
    ///                                    USRTYPEI OF COUSR2AI
    ///                                    WS-MESSAGE.
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:34 CDT
    ///       *
    /// ```
    fn initialize_all_fields(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cousr2ai;
        i.set_usridinl(&literal(-1));
        i.set_usridini(b" ");
        i.set_fnamei(b" ");
        i.set_lnamei(b" ");
        i.set_passwdi(b" ");
        i.set_usrtypei(b" ");
        self.message(b" ");
        Ok(())
    }
}
