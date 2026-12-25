//! COUSR01C, an online (CICS) program, ported to Rust from
//! `cbl/COUSR01C.cbl`.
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
use generated::records::cousr1ao::Cousr1ao;

/// DFHGREEN, an extended colour attribute (`cics/DFHBMSCA.cpy`).
const DFHGREEN: &[u8] = b"4";
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COUSR01C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COUSR01C.cbl:70`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Cousr1ao)) {
        let mut view = self.s.cousr1ao();
        change(&mut view);
        self.s.set_cousr1ao(&view);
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

    /// `MAIN-PARA` (`cbl/COUSR01C.cbl:71-114`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COUSR1AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COUSR1AO
    ///                    MOVE -1       TO FNAMEL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-USRADD-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            MOVE 'COADM01C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF4
    ///                            PERFORM CLEAR-CURRENT-SCREEN
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE -1       TO FNAMEL OF COUSR1AI
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-USRADD-SCREEN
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
                self.s.cousr1ai.set_fnamel(&literal(-1));
                self.send_usradd_screen()?;
            } else {
                self.receive_usradd_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COADM01C");
                        self.return_to_prev_screen()?;
                    }
                    "PF4" => self.clear_current_screen()?,
                    _ => {
                        self.s.cousr1ai.set_fnamel(&literal(-1));
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_usradd_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COUSR01C.cbl:115-164`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            EVALUATE TRUE
    ///                WHEN FNAMEI OF COUSR1AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'First Name can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO FNAMEL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN LNAMEI OF COUSR1AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Last Name can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO LNAMEL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN USERIDI OF COUSR1AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USERIDL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN PASSWDI OF COUSR1AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Password can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO PASSWDL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN USRTYPEI OF COUSR1AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User Type can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRTYPEL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN OTHER
    ///                    MOVE -1       TO FNAMEL OF COUSR1AI
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE USERIDI  OF COUSR1AI TO SEC-USR-ID
    ///                MOVE FNAMEI   OF COUSR1AI TO SEC-USR-FNAME
    ///                MOVE LNAMEI   OF COUSR1AI TO SEC-USR-LNAME
    ///                MOVE PASSWDI  OF COUSR1AI TO SEC-USR-PWD
    ///                MOVE USRTYPEI OF COUSR1AI TO SEC-USR-TYPE
    ///                PERFORM WRITE-USER-SEC-FILE
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cousr1ai;
        if blank(i.fnamei()) {
            i.set_fnamel(&literal(-1));
            self.error(b"First Name can NOT be empty...");
            self.send_usradd_screen()?;
        } else if blank(i.lnamei()) {
            i.set_lnamel(&literal(-1));
            self.error(b"Last Name can NOT be empty...");
            self.send_usradd_screen()?;
        } else if blank(i.useridi()) {
            i.set_useridl(&literal(-1));
            self.error(b"User ID can NOT be empty...");
            self.send_usradd_screen()?;
        } else if blank(i.passwdi()) {
            i.set_passwdl(&literal(-1));
            self.error(b"Password can NOT be empty...");
            self.send_usradd_screen()?;
        } else if blank(i.usrtypei()) {
            i.set_usrtypel(&literal(-1));
            self.error(b"User Type can NOT be empty...");
            self.send_usradd_screen()?;
        } else {
            i.set_fnamel(&literal(-1));
        }

        if !self.err_flg_on() {
            let (i, user) = (&self.s.cousr1ai, &mut self.s.sec_user_data);
            user.set_sec_usr_id(i.useridi());
            user.set_sec_usr_fname(i.fnamei());
            user.set_sec_usr_lname(i.lnamei());
            user.set_sec_usr_pwd(i.passwdi());
            user.set_sec_usr_type(i.usrtypei());
            self.write_user_sec_file()?;
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COUSR01C.cbl:165-183`).
    ///
    /// ```text
    ///        RETURN-TO-PREV-SCREEN.
    ///
    ///            IF CDEMO-TO-PROGRAM = LOW-VALUES OR SPACES
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///            END-IF
    ///            MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///            MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///       *    MOVE WS-USER-ID   TO CDEMO-USER-ID
    ///       *    MOVE SEC-USR-TYPE TO CDEMO-USER-TYPE
    ///            MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                COMMAREA(CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-USRADD-SCREEN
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

    /// `SEND-USRADD-SCREEN` (`cbl/COUSR01C.cbl:184-200`).
    ///
    /// ```text
    ///        SEND-USRADD-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COUSR1AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COUSR1A')
    ///                      MAPSET('COUSR01')
    ///                      FROM(COUSR1AO)
    ///                      ERASE
    ///                      CURSOR
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-USRADD-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_usradd_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.cousr1ao();
        let resp = self.cics.send_map(
            b"COUSR1A",
            b"COUSR01",
            from.as_bytes(),
            &["ERASE", "CURSOR"],
        );
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-USRADD-SCREEN` (`cbl/COUSR01C.cbl:201-213`).
    ///
    /// ```text
    ///        RECEIVE-USRADD-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COUSR1A')
    ///                      MAPSET('COUSR01')
    ///                      INTO(COUSR1AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_usradd_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.cousr1ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COUSR1A", b"COUSR01", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COUSR01C.cbl:214-237`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COUSR1AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COUSR1AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COUSR1AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COUSR1AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COUSR1AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COUSR1AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      WRITE-USER-SEC-FILE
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

    /// `WRITE-USER-SEC-FILE` (`cbl/COUSR01C.cbl:238-278`).
    ///
    /// ```text
    ///        WRITE-USER-SEC-FILE.
    ///
    ///            EXEC CICS WRITE
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 FROM      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RIDFLD    (SEC-USR-ID)
    ///                 KEYLENGTH (LENGTH OF SEC-USR-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    PERFORM INITIALIZE-ALL-FIELDS
    ///                    MOVE SPACES             TO WS-MESSAGE
    ///                    MOVE DFHGREEN           TO ERRMSGC  OF COUSR1AO
    ///                    STRING 'User '     DELIMITED BY SIZE
    ///                           SEC-USR-ID  DELIMITED BY SPACE
    ///                           ' has been added ...' DELIMITED BY SIZE
    ///                      INTO WS-MESSAGE
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN DFHRESP(DUPKEY)
    ///                WHEN DFHRESP(DUPREC)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'User ID already exist...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USERIDL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///                WHEN OTHER
    ///       *            DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Add User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO FNAMEL OF COUSR1AI
    ///                    PERFORM SEND-USRADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      CLEAR-CURRENT-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn write_user_sec_file(&mut self) -> Result<(), Leave> {
        let user = &self.s.sec_user_data;
        let resp = self.cics.write(
            self.s.ws_variables.ws_usrsec_file(),
            user.sec_usr_id(),
            user.as_bytes(),
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.initialize_all_fields()?;
                self.message(b" ");
                self.out(|o| o.set_errmsgc(DFHGREEN));
                let mut message = self.s.ws_variables.ws_message().to_vec();
                let user = before_space(self.s.sec_user_data.sec_usr_id());
                string_into(&mut message, &[b"User ", user, b" has been added ..."]);
                self.message(&message);
            }
            resp::DUPKEY | resp::DUPREC => {
                self.error(b"User ID already exist...");
                self.s.cousr1ai.set_useridl(&literal(-1));
            }
            _ => {
                self.error(b"Unable to Add User...");
                self.s.cousr1ai.set_fnamel(&literal(-1));
            }
        }
        // Every arm ends with PERFORM SEND-USRADD-SCREEN.
        self.send_usradd_screen()
    }

    /// `CLEAR-CURRENT-SCREEN` (`cbl/COUSR01C.cbl:279-286`).
    ///
    /// ```text
    ///        CLEAR-CURRENT-SCREEN.
    ///
    ///            PERFORM INITIALIZE-ALL-FIELDS.
    ///            PERFORM SEND-USRADD-SCREEN.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-ALL-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn clear_current_screen(&mut self) -> Result<(), Leave> {
        self.initialize_all_fields()?;
        self.send_usradd_screen()
    }

    /// `INITIALIZE-ALL-FIELDS` (`cbl/COUSR01C.cbl:287-299`).
    ///
    /// ```text
    ///        INITIALIZE-ALL-FIELDS.
    ///
    ///            MOVE -1              TO FNAMEL OF COUSR1AI
    ///            MOVE SPACES          TO USERIDI  OF COUSR1AI
    ///                                    FNAMEI   OF COUSR1AI
    ///                                    LNAMEI   OF COUSR1AI
    ///                                    PASSWDI  OF COUSR1AI
    ///                                    USRTYPEI OF COUSR1AI
    ///                                    WS-MESSAGE.
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:34 CDT
    ///       *
    /// ```
    fn initialize_all_fields(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cousr1ai;
        i.set_fnamel(&literal(-1));
        i.set_useridi(b" ");
        i.set_fnamei(b" ");
        i.set_lnamei(b" ");
        i.set_passwdi(b" ");
        i.set_usrtypei(b" ");
        self.message(b" ");
        Ok(())
    }
}
