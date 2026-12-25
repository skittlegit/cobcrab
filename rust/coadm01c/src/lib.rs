//! COADM01C, an online (CICS) program, ported to Rust from
//! `cbl/COADM01C.cbl`.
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
use cobol_record::runtime::{blank, literal, string_into};
use generated::records::coadm1ao::Coadm1ao;
use generated::storage::Storage;

/// DFHGREEN, an extended colour attribute (`cics/DFHBMSCA.cpy`).
const DFHGREEN: &[u8] = b"4";

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COADM01C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COADM01C.cbl:74`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Coadm1ao)) {
        let mut view = self.s.coadm1ao();
        change(&mut view);
        self.s.set_coadm1ao(&view);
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

    /// XCTL to an option's program with the commarea.
    fn leave_for_option(&mut self, program: &[u8]) -> Result<(), Leave> {
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(&tranid);
        c.set_cdemo_from_program(&pgmname);
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(program, c.as_bytes());
        self.went(resp)
    }

    /// After a command without RESP: HANDLE CONDITION sends PGMIDERR to its
    /// paragraph, whatever command gave it.
    fn handled(&mut self, resp: i32) -> Result<(), Leave> {
        if resp == resp::PGMIDERR {
            return self.pgmiderr_err_para();
        }
        Ok(self.cics.unhandled(resp)?)
    }

    /// After a command that ends the task if it works.
    fn went(&mut self, resp: i32) -> Result<(), Leave> {
        self.handled(resp)?;
        Err(Leave::Ended)
    }

    /// The message that an option's program is not there.
    fn not_installed(&mut self) {
        self.message(b" ");
        self.out(|o| o.set_errmsgc(DFHGREEN));
        let mut message = self.s.ws_variables.ws_message().to_vec();
        string_into(&mut message, &[b"This option ", b"is not installed ..."]);
        self.message(&message);
    }

    /// `MAIN-PARA` (`cbl/COADM01C.cbl:75-118`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            EXEC CICS
    ///                 HANDLE CONDITION PGMIDERR(PGMIDERR-ERR-PARA)
    ///            END-EXEC
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COADM1AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-FROM-PROGRAM
    ///                PERFORM RETURN-TO-SIGNON-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COADM1AO
    ///                    PERFORM SEND-MENU-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-MENU-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-SIGNON-SCREEN
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-MENU-SCREEN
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
        self.cics.handle("CONDITION PGMIDERR");
        self.s.ws_variables.set_ws_err_flg(b"N");
        self.message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        if self.cics.eib.calen() == 0 {
            // FROM, not TO: CDEMO-TO-PROGRAM is still what storage starts with, and
            // RETURN-TO-SIGNON-SCREEN fills it in.
            self.s.carddemo_commarea.set_cdemo_from_program(b"COSGN00C");
            self.return_to_signon_screen()?;
        } else {
            self.s
                .carddemo_commarea
                .set_carddemo_commarea(&self.commarea);
            if !self.reenter() {
                self.s.carddemo_commarea.set_cdemo_pgm_context(&literal(1));
                self.out(|o| o.as_bytes_mut().fill(0));
                self.send_menu_screen()?;
            } else {
                self.receive_menu_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COSGN00C");
                        self.return_to_signon_screen()?;
                    }
                    _ => {
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_menu_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        let area = self.s.carddemo_commarea.as_bytes();
        let resp = self.cics.return_resp(Some(tranid), area, false);
        self.went(resp)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COADM01C.cbl:119-162`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            PERFORM VARYING WS-IDX
    ///                    FROM LENGTH OF OPTIONI OF COADM1AI BY -1 UNTIL
    ///                    OPTIONI OF COADM1AI(WS-IDX:1) NOT = SPACES OR
    ///                    WS-IDX = 1
    ///            END-PERFORM
    ///            MOVE OPTIONI OF COADM1AI(1:WS-IDX) TO WS-OPTION-X
    ///            INSPECT WS-OPTION-X REPLACING ALL ' ' BY '0'
    ///            MOVE WS-OPTION-X              TO WS-OPTION
    ///            MOVE WS-OPTION                TO OPTIONO OF COADM1AO
    ///
    ///            IF WS-OPTION IS NOT NUMERIC OR
    ///               WS-OPTION > CDEMO-ADMIN-OPT-COUNT OR
    ///               WS-OPTION = ZEROS
    ///                MOVE 'Y'     TO WS-ERR-FLG
    ///                MOVE 'Please enter a valid option number...' TO
    ///                                        WS-MESSAGE
    ///                PERFORM SEND-MENU-SCREEN
    ///            END-IF
    ///
    ///            IF NOT ERR-FLG-ON
    ///                IF CDEMO-ADMIN-OPT-PGMNAME(WS-OPTION)(1:5) NOT = 'DUMMY'
    ///                    MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                    MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                    MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///                    EXEC CICS
    ///                        XCTL PROGRAM(CDEMO-ADMIN-OPT-PGMNAME(WS-OPTION))
    ///                        COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///                END-IF
    ///                MOVE SPACES             TO WS-MESSAGE
    ///                MOVE DFHGREEN           TO ERRMSGC  OF COADM1AO
    ///                STRING 'This option '       DELIMITED BY SIZE
    ///       *                CDEMO-ADMIN-OPT-NAME(WS-OPTION)
    ///       *                                DELIMITED BY SIZE
    ///                        'is not installed ...'   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                PERFORM SEND-MENU-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-SIGNON-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let option = self.s.coadm1ai.optioni().to_vec();
        let mut idx = option.len();
        while option[idx - 1] == b' ' && idx != 1 {
            idx -= 1;
        }
        self.s.ws_variables.set_ws_idx(&literal(idx as i64));
        self.s.ws_variables.set_ws_option_x(&option[..idx]);
        let zeroed: Vec<u8> = self
            .s
            .ws_variables
            .ws_option_x()
            .iter()
            .map(|&b| if b == b' ' { b'0' } else { b })
            .collect();
        self.s.ws_variables.set_ws_option_x(&zeroed);
        let mut number = Field::new(Pic::new(2, 0, false, Usage::Display));
        move_alphanumeric(&zeroed, &mut number);
        self.s.ws_variables.set_ws_option(&number);
        let shown = self.s.ws_variables.ws_option_stored();
        self.out(|o| o.set_optiono(&shown.bytes));

        // A MOVE of anything to WS-OPTION leaves digits, so it is always NUMERIC.
        let option = shown.whole() as usize;
        let count = self
            .s
            .carddemo_admin_menu_options
            .cdemo_admin_opt_count_stored()
            .whole() as usize;
        if option > count || option == 0 {
            self.error(b"Please enter a valid option number...");
            self.send_menu_screen()?;
        }

        if self.err_flg_on() {
            return Ok(());
        }
        let program = self
            .s
            .carddemo_admin_menu_options
            .cdemo_admin_opt_pgmname(option)
            .to_vec();
        if &program[..5] != b"DUMMY" {
            self.leave_for_option(&program)?;
        }
        self.not_installed();
        self.send_menu_screen()
    }

    /// `RETURN-TO-SIGNON-SCREEN` (`cbl/COADM01C.cbl:163-174`).
    ///
    /// ```text
    ///        RETURN-TO-SIGNON-SCREEN.
    ///
    ///            IF CDEMO-TO-PROGRAM = LOW-VALUES OR SPACES
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///            END-IF
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-MENU-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn return_to_signon_screen(&mut self) -> Result<(), Leave> {
        let c = &mut self.s.carddemo_commarea;
        if blank(c.cdemo_to_program()) {
            c.set_cdemo_to_program(b"COSGN00C");
        }
        let resp = self.cics.xctl(c.cdemo_to_program(), b"");
        self.went(resp)
    }

    /// `SEND-MENU-SCREEN` (`cbl/COADM01C.cbl:175-191`).
    ///
    /// ```text
    ///        SEND-MENU-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///            PERFORM BUILD-MENU-OPTIONS
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COADM1AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COADM1A')
    ///                      MAPSET('COADM01')
    ///                      FROM(COADM1AO)
    ///                      ERASE
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-MENU-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_menu_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        self.build_menu_options()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.coadm1ao();
        let resp = self
            .cics
            .send_map(b"COADM1A", b"COADM01", from.as_bytes(), &["ERASE"]);
        self.handled(resp)
    }

    /// `RECEIVE-MENU-SCREEN` (`cbl/COADM01C.cbl:192-204`).
    ///
    /// ```text
    ///        RECEIVE-MENU-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COADM1A')
    ///                      MAPSET('COADM01')
    ///                      INTO(COADM1AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_menu_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.coadm1ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COADM1A", b"COADM01", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COADM01C.cbl:205-228`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COADM1AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COADM1AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COADM1AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COADM1AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COADM1AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COADM1AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      BUILD-MENU-OPTIONS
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

    /// `BUILD-MENU-OPTIONS` (`cbl/COADM01C.cbl:229-269`).
    ///
    /// ```text
    ///        BUILD-MENU-OPTIONS.
    ///
    ///            PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL
    ///                            WS-IDX > CDEMO-ADMIN-OPT-COUNT
    ///
    ///                MOVE SPACES             TO WS-ADMIN-OPT-TXT
    ///
    ///                STRING CDEMO-ADMIN-OPT-NUM(WS-IDX)  DELIMITED BY SIZE
    ///                       '. '                         DELIMITED BY SIZE
    ///                       CDEMO-ADMIN-OPT-NAME(WS-IDX) DELIMITED BY SIZE
    ///                  INTO WS-ADMIN-OPT-TXT
    ///
    ///                EVALUATE WS-IDX
    ///                    WHEN 1
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN001O
    ///                    WHEN 2
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN002O
    ///                    WHEN 3
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN003O
    ///                    WHEN 4
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN004O
    ///                    WHEN 5
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN005O
    ///                    WHEN 6
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN006O
    ///                    WHEN 7
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN007O
    ///                    WHEN 8
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN008O
    ///                    WHEN 9
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN009O
    ///                    WHEN 10
    ///                        MOVE WS-ADMIN-OPT-TXT TO OPTN010O
    ///                    WHEN OTHER
    ///                        CONTINUE
    ///                END-EVALUATE
    ///
    ///            END-PERFORM.
    ///       *----------------------------------------------------------------*
    ///       *      PGMIDERROR     HANDLE-MISSING MENU OPTIONS
    ///       *----------------------------------------------------------------*
    /// ```
    fn build_menu_options(&mut self) -> Result<(), Leave> {
        let options = self.s.carddemo_admin_menu_options.clone();
        let count = options.cdemo_admin_opt_count_stored().whole() as usize;
        for idx in 1..=count {
            self.s.ws_variables.set_ws_admin_opt_txt(b" ");
            let mut text = self.s.ws_variables.ws_admin_opt_txt().to_vec();
            string_into(
                &mut text,
                &[
                    &options.cdemo_admin_opt_num_stored(idx).bytes,
                    b". ",
                    options.cdemo_admin_opt_name(idx),
                ],
            );
            self.s.ws_variables.set_ws_admin_opt_txt(&text);
            self.out(|o| match idx {
                1 => o.set_optn001o(&text),
                2 => o.set_optn002o(&text),
                3 => o.set_optn003o(&text),
                4 => o.set_optn004o(&text),
                5 => o.set_optn005o(&text),
                6 => o.set_optn006o(&text),
                7 => o.set_optn007o(&text),
                8 => o.set_optn008o(&text),
                9 => o.set_optn009o(&text),
                10 => o.set_optn010o(&text),
                _ => {}
            });
        }
        self.s.ws_variables.set_ws_idx(&literal(count as i64 + 1));
        Ok(())
    }

    /// `PGMIDERR-ERR-PARA` (`cbl/COADM01C.cbl:270-288`).
    ///
    /// ```text
    ///        PGMIDERR-ERR-PARA.
    ///            MOVE SPACES             TO WS-MESSAGE
    ///            MOVE DFHGREEN           TO ERRMSGC  OF COADM1AO
    ///            STRING 'This option '       DELIMITED BY SIZE
    ///       *                CDEMO-ADMIN-OPT-NAME(WS-OPTION)
    ///       *                                DELIMITED BY SIZE
    ///                        'is not installed ...'   DELIMITED BY SIZE
    ///            INTO WS-MESSAGE
    ///
    ///            PERFORM SEND-MENU-SCREEN
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///            .
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:32 CDT
    ///       *
    /// ```
    fn pgmiderr_err_para(&mut self) -> Result<(), Leave> {
        self.not_installed();
        self.send_menu_screen()?;
        let tranid = self.s.ws_variables.ws_tranid();
        let area = self.s.carddemo_commarea.as_bytes();
        let resp = self.cics.return_resp(Some(tranid), area, false);
        self.went(resp)
    }
}
