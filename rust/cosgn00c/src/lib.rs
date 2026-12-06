//! COSGN00C, an online (CICS) program, ported to Rust from `cbl/COSGN00C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source; replace every
//! `todo!()` with its translation. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use generated::storage::Storage;

/// A numeric literal moved to a numeric item (`MOVE -1 TO ...`).
fn literal(value: &str) -> Field {
    let Ok(field) = Field::with_value(Pic::new(9, 0, true, Usage::Display), value) else {
        unreachable!("a literal of nine digits at most")
    };
    field
}

/// `item = SPACES OR LOW-VALUES`.
fn blank(item: &[u8]) -> bool {
    item.iter().all(|&b| b == b' ') || item.iter().all(|&b| b == 0)
}

/// WS-RESP-CD and WS-REAS-CD from a command with RESP and RESP2.
fn fullword(value: i32) -> Field {
    literal(&value.to_string())
}

/// The program in one task: the region and its storage, fresh each
/// task. COSGN00C reads only EIBCALEN of the commarea it is given, never
/// its bytes.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run COSGN00C in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COSGN00C.cbl:72`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        // MAIN-PARA ends with RETURN: control never reaches the paragraphs
        // after it by falling through.
        self.main_para()
    }

    /// `MAIN-PARA` (`cbl/COSGN00C.cbl:73-107`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COSGN0AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE LOW-VALUES TO COSGN0AO
    ///                MOVE -1       TO USERIDL OF COSGN0AI
    ///                PERFORM SEND-SIGNON-SCREEN
    ///            ELSE
    ///                EVALUATE EIBAID
    ///                    WHEN DFHENTER
    ///                        PERFORM PROCESS-ENTER-KEY
    ///                    WHEN DFHPF3
    ///                        MOVE CCDA-MSG-THANK-YOU        TO WS-MESSAGE
    ///                        PERFORM SEND-PLAIN-TEXT
    ///                    WHEN OTHER
    ///                        MOVE 'Y'                       TO WS-ERR-FLG
    ///                        MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                        PERFORM SEND-SIGNON-SCREEN
    ///                END-EVALUATE
    ///            END-IF.
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///                      LENGTH(LENGTH OF CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-ENTER-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_err_flg(b"N");
        self.s.ws_variables.set_ws_message(b" ");
        let mut o = self.s.cosgn0ao();
        o.set_errmsgo(b" ");
        self.s.set_cosgn0ao(&o);
        if self.cics.eib.calen() == 0 {
            let mut o = self.s.cosgn0ao();
            o.as_bytes_mut().fill(0);
            self.s.set_cosgn0ao(&o);
            self.s.cosgn0ai.set_useridl(&literal("-1"));
            self.send_signon_screen()?;
        } else {
            let aid = self.cics.eib.aid();
            if Some(aid) == cobol_cics::aid("ENTER") {
                self.process_enter_key()?;
            } else if Some(aid) == cobol_cics::aid("PF3") {
                let thanks = self.s.ccda_common_messages.ccda_msg_thank_you().to_vec();
                self.s.ws_variables.set_ws_message(&thanks);
                self.send_plain_text()?;
            } else {
                self.s.ws_variables.set_ws_err_flg(b"Y");
                let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                self.s.ws_variables.set_ws_message(&invalid);
                self.send_signon_screen()?;
            }
        }
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let commarea = self.s.carddemo_commarea.as_bytes().to_vec();
        self.cics.return_(Some(&tranid), &commarea);
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COSGN00C.cbl:108-144`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COSGN0A')
    ///                      MAPSET('COSGN00')
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE TRUE
    ///                WHEN USERIDI OF COSGN0AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'      TO WS-ERR-FLG
    ///                    MOVE 'Please enter User ID ...' TO WS-MESSAGE
    ///                    MOVE -1       TO USERIDL OF COSGN0AI
    ///                    PERFORM SEND-SIGNON-SCREEN
    ///                WHEN PASSWDI OF COSGN0AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'      TO WS-ERR-FLG
    ///                    MOVE 'Please enter Password ...' TO WS-MESSAGE
    ///                    MOVE -1       TO PASSWDL OF COSGN0AI
    ///                    PERFORM SEND-SIGNON-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///            MOVE FUNCTION UPPER-CASE(USERIDI OF COSGN0AI) TO
    ///                            WS-USER-ID
    ///                            CDEMO-USER-ID
    ///            MOVE FUNCTION UPPER-CASE(PASSWDI OF COSGN0AI) TO
    ///                            WS-USER-PWD
    ///
    ///            IF NOT ERR-FLG-ON
    ///                PERFORM READ-USER-SEC-FILE
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-SIGNON-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let mut into = self.s.cosgn0ai.as_bytes().to_vec();
        let resp = self.cics.receive_map(b"COSGN0A", b"COSGN00", &mut into);
        self.s.cosgn0ai.as_bytes_mut().copy_from_slice(&into);
        self.s.ws_variables.set_ws_resp_cd(&fullword(resp));
        self.s.ws_variables.set_ws_reas_cd(&fullword(0));

        if blank(self.s.cosgn0ai.useridi()) {
            self.s.ws_variables.set_ws_err_flg(b"Y");
            self.s
                .ws_variables
                .set_ws_message(b"Please enter User ID ...");
            self.s.cosgn0ai.set_useridl(&literal("-1"));
            self.send_signon_screen()?;
        } else if blank(self.s.cosgn0ai.passwdi()) {
            self.s.ws_variables.set_ws_err_flg(b"Y");
            self.s
                .ws_variables
                .set_ws_message(b"Please enter Password ...");
            self.s.cosgn0ai.set_passwdl(&literal("-1"));
            self.send_signon_screen()?;
        }

        let user = self.s.cosgn0ai.useridi().to_ascii_uppercase();
        self.s.ws_variables.set_ws_user_id(&user);
        self.s.carddemo_commarea.set_cdemo_user_id(&user);
        let password = self.s.cosgn0ai.passwdi().to_ascii_uppercase();
        self.s.ws_variables.set_ws_user_pwd(&password);

        if self.s.ws_variables.ws_err_flg() != b"Y" {
            self.read_user_sec_file()?;
        }
        Ok(())
    }

    /// `SEND-SIGNON-SCREEN` (`cbl/COSGN00C.cbl:145-161`).
    ///
    /// ```text
    ///        SEND-SIGNON-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COSGN0AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COSGN0A')
    ///                      MAPSET('COSGN00')
    ///                      FROM(COSGN0AO)
    ///                      ERASE
    ///                      CURSOR
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-PLAIN-TEXT
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_signon_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        let mut o = self.s.cosgn0ao();
        o.set_errmsgo(&message);
        self.s.set_cosgn0ao(&o);
        let from = self.s.cosgn0ao();
        let resp = self.cics.send_map(
            b"COSGN0A",
            b"COSGN00",
            from.as_bytes(),
            &["ERASE", "CURSOR"],
        );
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `SEND-PLAIN-TEXT` (`cbl/COSGN00C.cbl:162-176`).
    ///
    /// ```text
    ///        SEND-PLAIN-TEXT.
    ///
    ///            EXEC CICS SEND TEXT
    ///                      FROM(WS-MESSAGE)
    ///                      LENGTH(LENGTH OF WS-MESSAGE)
    ///                      ERASE
    ///                      FREEKB
    ///            END-EXEC.
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_plain_text(&mut self) -> Result<(), Leave> {
        let message = self.s.ws_variables.ws_message().to_vec();
        let resp = self.cics.send_text(&message, true, &["ERASE", "FREEKB"]);
        self.cics.unhandled(resp)?;
        self.cics.return_(None, &[]);
        Err(Leave::Ended)
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COSGN00C.cbl:177-208`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COSGN0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COSGN0AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COSGN0AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COSGN0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COSGN0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COSGN0AO
    ///
    ///            EXEC CICS ASSIGN
    ///                APPLID(APPLIDO OF COSGN0AO)
    ///            END-EXEC
    ///
    ///            EXEC CICS ASSIGN
    ///                SYSID(SYSIDO OF COSGN0AO)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn populate_header_info(&mut self) -> Result<(), Leave> {
        let now = self.cics.current_date();
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
        let mut o = self.s.cosgn0ao();
        o.set_title01o(&title01);
        o.set_title02o(&title02);
        o.set_trnnameo(&tranid);
        o.set_pgmnameo(&pgmname);

        let dt = &mut self.s.ws_date_time;
        let mut month = dt.ws_curdate_month_stored();
        dt.move_ws_curdate_mm(&mut month);
        let mut day = dt.ws_curdate_day_stored();
        dt.move_ws_curdate_dd(&mut day);
        // WS-CURDATE-YEAR(3:2): an alphanumeric reference to a numeric item.
        let mut yy = Field::new(Pic::new(2, 0, false, Usage::Display));
        move_alphanumeric(&dt.ws_curdate()[2..4], &mut yy);
        dt.set_ws_curdate_yy(&yy);
        o.set_curdateo(dt.ws_curdate_mm_dd_yy());

        let mut hours = dt.ws_curtime_hours_stored();
        dt.move_ws_curtime_hh(&mut hours);
        let mut minute = dt.ws_curtime_minute_stored();
        dt.move_ws_curtime_mm(&mut minute);
        let mut second = dt.ws_curtime_second_stored();
        dt.move_ws_curtime_ss(&mut second);
        o.set_curtimeo(dt.ws_curtime_hh_mm_ss());

        let mut applid = o.applido().to_vec();
        let resp = self.cics.assign("APPLID", &mut applid);
        o.set_applido(&applid);
        self.s.set_cosgn0ao(&o);
        self.cics.unhandled(resp)?;

        let mut o = self.s.cosgn0ao();
        let mut sysid = o.sysido().to_vec();
        let resp = self.cics.assign("SYSID", &mut sysid);
        o.set_sysido(&sysid);
        self.s.set_cosgn0ao(&o);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `READ-USER-SEC-FILE` (`cbl/COSGN00C.cbl:209-260`).
    ///
    /// ```text
    ///        READ-USER-SEC-FILE.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 INTO      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RIDFLD    (WS-USER-ID)
    ///                 KEYLENGTH (LENGTH OF WS-USER-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN 0
    ///                    IF SEC-USR-PWD = WS-USER-PWD
    ///                        MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                        MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                        MOVE WS-USER-ID   TO CDEMO-USER-ID
    ///                        MOVE SEC-USR-TYPE TO CDEMO-USER-TYPE
    ///                        MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///
    ///                        IF CDEMO-USRTYP-ADMIN
    ///                             EXEC CICS XCTL
    ///                               PROGRAM ('COADM01C')
    ///                               COMMAREA(CARDDEMO-COMMAREA)
    ///                             END-EXEC
    ///                        ELSE
    ///                             EXEC CICS XCTL
    ///                               PROGRAM ('COMEN01C')
    ///                               COMMAREA(CARDDEMO-COMMAREA)
    ///                             END-EXEC
    ///                        END-IF
    ///                    ELSE
    ///                        MOVE 'Wrong Password. Try again ...' TO
    ///                                                           WS-MESSAGE
    ///                        MOVE -1       TO PASSWDL OF COSGN0AI
    ///                        PERFORM SEND-SIGNON-SCREEN
    ///                    END-IF
    ///                WHEN 13
    ///                    MOVE 'Y'      TO WS-ERR-FLG
    ///                    MOVE 'User not found. Try again ...' TO WS-MESSAGE
    ///                    MOVE -1       TO USERIDL OF COSGN0AI
    ///                    PERFORM SEND-SIGNON-SCREEN
    ///                WHEN OTHER
    ///                    MOVE 'Y'      TO WS-ERR-FLG
    ///                    MOVE 'Unable to verify the User ...' TO WS-MESSAGE
    ///                    MOVE -1       TO USERIDL OF COSGN0AI
    ///                    PERFORM SEND-SIGNON-SCREEN
    ///            END-EVALUATE.
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:33 CDT
    ///       *
    /// ```
    fn read_user_sec_file(&mut self) -> Result<(), Leave> {
        let dataset = self.s.ws_variables.ws_usrsec_file().to_vec();
        let ridfld = self.s.ws_variables.ws_user_id().to_vec();
        let mut into = self.s.sec_user_data.as_bytes().to_vec();
        let resp = self.cics.read(&dataset, &ridfld, &mut into, false);
        self.s.sec_user_data.as_bytes_mut().copy_from_slice(&into);
        self.s.ws_variables.set_ws_resp_cd(&fullword(resp));
        self.s.ws_variables.set_ws_reas_cd(&fullword(0));

        match resp {
            0 => {
                if self.s.sec_user_data.sec_usr_pwd() == self.s.ws_variables.ws_user_pwd() {
                    let v = &self.s.ws_variables;
                    let (tranid, pgmname, user) = (
                        v.ws_tranid().to_vec(),
                        v.ws_pgmname().to_vec(),
                        v.ws_user_id().to_vec(),
                    );
                    let kind = self.s.sec_user_data.sec_usr_type().to_vec();
                    let c = &mut self.s.carddemo_commarea;
                    c.set_cdemo_from_tranid(&tranid);
                    c.set_cdemo_from_program(&pgmname);
                    c.set_cdemo_user_id(&user);
                    c.set_cdemo_user_type(&kind);
                    c.set_cdemo_pgm_context(&literal("0"));

                    let program: &[u8] = if c.cdemo_user_type() == b"A" {
                        b"COADM01C"
                    } else {
                        b"COMEN01C"
                    };
                    let commarea = c.as_bytes().to_vec();
                    let resp = self.cics.xctl(program, &commarea);
                    self.cics.unhandled(resp)?;
                    return Err(Leave::Ended);
                }
                self.s
                    .ws_variables
                    .set_ws_message(b"Wrong Password. Try again ...");
                self.s.cosgn0ai.set_passwdl(&literal("-1"));
                self.send_signon_screen()?;
            }
            13 => {
                self.s.ws_variables.set_ws_err_flg(b"Y");
                self.s
                    .ws_variables
                    .set_ws_message(b"User not found. Try again ...");
                self.s.cosgn0ai.set_useridl(&literal("-1"));
                self.send_signon_screen()?;
            }
            _ => {
                self.s.ws_variables.set_ws_err_flg(b"Y");
                self.s
                    .ws_variables
                    .set_ws_message(b"Unable to verify the User ...");
                self.s.cosgn0ai.set_useridl(&literal("-1"));
                self.send_signon_screen()?;
            }
        }
        Ok(())
    }
}
