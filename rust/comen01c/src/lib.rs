//! COMEN01C, an online (CICS) program, ported to Rust from
//! `cbl/COMEN01C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{before_space, blank, literal, string_into};
use generated::records::comen1ao::Comen1ao;
use generated::storage::Storage;

/// DFHGREEN, an extended colour attribute (`cics/DFHBMSCA.cpy`).
const DFHGREEN: &[u8] = b"4";
/// DFHRED.
const DFHRED: &[u8] = b"2";

/// A source DELIMITED BY '  ': what comes before its first two spaces.
fn before_two_spaces(source: &[u8]) -> &[u8] {
    let end = source.windows(2).position(|w| w == b"  ");
    &source[..end.unwrap_or(source.len())]
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COMEN01C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COMEN01C.cbl:74`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Comen1ao)) {
        let mut view = self.s.comen1ao();
        change(&mut view);
        self.s.set_comen1ao(&view);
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
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// STRING ... INTO WS-MESSAGE.
    fn string_message(&mut self, parts: &[&[u8]]) {
        let mut message = self.s.ws_variables.ws_message().to_vec();
        string_into(&mut message, parts);
        self.message(&message);
    }

    /// `CDEMO-MENU-OPT-USRTYPE(WS-OPTION) = 'A'`.
    fn admin_only(&self, option: usize) -> bool {
        let options = &self.s.carddemo_main_menu_options;
        (1..=12).contains(&option) && options.cdemo_menu_opt_usrtype(option) == b"A"
    }

    /// `MAIN-PARA` (`cbl/COMEN01C.cbl:75-114`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COMEN1AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-FROM-PROGRAM
    ///                PERFORM RETURN-TO-SIGNON-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COMEN1AO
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
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COMEN01C.cbl:115-195`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            PERFORM VARYING WS-IDX
    ///                    FROM LENGTH OF OPTIONI OF COMEN1AI BY -1 UNTIL
    ///                    OPTIONI OF COMEN1AI(WS-IDX:1) NOT = SPACES OR
    ///                    WS-IDX = 1
    ///            END-PERFORM
    ///            MOVE OPTIONI OF COMEN1AI(1:WS-IDX) TO WS-OPTION-X
    ///            INSPECT WS-OPTION-X REPLACING ALL ' ' BY '0'
    ///            MOVE WS-OPTION-X              TO WS-OPTION
    ///            MOVE WS-OPTION                TO OPTIONO OF COMEN1AO
    ///
    ///            IF WS-OPTION IS NOT NUMERIC OR
    ///               WS-OPTION > CDEMO-MENU-OPT-COUNT OR
    ///               WS-OPTION = ZEROS
    ///                MOVE 'Y'     TO WS-ERR-FLG
    ///                MOVE 'Please enter a valid option number...' TO
    ///                                WS-MESSAGE
    ///                PERFORM SEND-MENU-SCREEN
    ///            END-IF
    ///
    ///            IF CDEMO-USRTYP-USER AND
    ///               CDEMO-MENU-OPT-USRTYPE(WS-OPTION) = 'A'
    ///                SET ERR-FLG-ON          TO TRUE
    ///                MOVE SPACES             TO WS-MESSAGE
    ///                MOVE 'No access - Admin Only option... ' TO
    ///                                        WS-MESSAGE
    ///                PERFORM SEND-MENU-SCREEN
    ///            END-IF
    ///
    ///            IF NOT ERR-FLG-ON
    ///               EVALUATE TRUE
    ///                 WHEN CDEMO-MENU-OPT-PGMNAME(WS-OPTION) = 'COPAUS0C'
    ///                    EXEC CICS INQUIRE
    ///                        PROGRAM(CDEMO-MENU-OPT-PGMNAME(WS-OPTION))
    ///                        NOHANDLE
    ///                    END-EXEC
    ///                    IF EIBRESP = DFHRESP(NORMAL)
    ///                       MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                       MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                       MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///                       EXEC CICS XCTL
    ///                           PROGRAM(CDEMO-MENU-OPT-PGMNAME(WS-OPTION))
    ///                           COMMAREA(CARDDEMO-COMMAREA)
    ///                       END-EXEC
    ///                    ELSE
    ///                       MOVE SPACES             TO WS-MESSAGE
    ///                       MOVE DFHRED             TO ERRMSGC  OF COMEN1AO
    ///                       STRING 'This option '       DELIMITED BY SIZE
    ///                                CDEMO-MENU-OPT-NAME(WS-OPTION)
    ///                                           DELIMITED BY '  '
    ///                             ' is not installed...'   DELIMITED BY SIZE
    ///                           INTO WS-MESSAGE
    ///                      END-IF
    ///                   WHEN CDEMO-MENU-OPT-PGMNAME(WS-OPTION)(1:5) = 'DUMMY'
    ///                      MOVE SPACES             TO WS-MESSAGE
    ///                      MOVE DFHGREEN           TO ERRMSGC  OF COMEN1AO
    ///                      STRING 'This option '       DELIMITED BY SIZE
    ///                              CDEMO-MENU-OPT-NAME(WS-OPTION)
    ///                                          DELIMITED BY SPACE
    ///                             'is coming soon ...'   DELIMITED BY SIZE
    ///                        INTO WS-MESSAGE
    ///                   WHEN OTHER
    ///                      MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                      MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                      MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///       *              MOVE WS-USER-ID   TO CDEMO-USER-ID
    ///       *              MOVE SEC-USR-TYPE TO CDEMO-USER-TYPE
    ///                      MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///                      EXEC CICS
    ///                          XCTL PROGRAM(CDEMO-MENU-OPT-PGMNAME(WS-OPTION))
    ///                          COMMAREA(CARDDEMO-COMMAREA)
    ///                      END-EXEC
    ///               END-EVALUATE
    ///
    ///               PERFORM SEND-MENU-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-SIGNON-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let option = self.s.comen1ai.optioni().to_vec();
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
            .carddemo_main_menu_options
            .cdemo_menu_opt_count_stored()
            .whole() as usize;
        if option > count || option == 0 {
            self.error(b"Please enter a valid option number...");
            self.send_menu_screen()?;
        }

        // Sent already or not, the option's user type is looked up, past the table
        // too.
        if self.s.carddemo_commarea.cdemo_user_type() == b"U" && self.admin_only(option) {
            self.error(b"No access - Admin Only option... ");
            self.send_menu_screen()?;
        }

        if self.err_flg_on() {
            return Ok(());
        }
        let options = &self.s.carddemo_main_menu_options;
        let program = options.cdemo_menu_opt_pgmname(option).to_vec();
        let name = options.cdemo_menu_opt_name(option).to_vec();
        if program == b"COPAUS0C" {
            if self.cics.inquire_program(&program) == 0 {
                self.leave_for_option(&program)?;
            } else {
                self.message(b" ");
                self.out(|o| o.set_errmsgc(DFHRED));
                self.string_message(&[
                    b"This option ",
                    before_two_spaces(&name),
                    b" is not installed...",
                ]);
            }
        } else if &program[..5] == b"DUMMY" {
            self.message(b" ");
            self.out(|o| o.set_errmsgc(DFHGREEN));
            self.string_message(&[b"This option ", before_space(&name), b"is coming soon ..."]);
        } else {
            self.leave_for_option(&program)?;
        }
        self.send_menu_screen()
    }

    /// `RETURN-TO-SIGNON-SCREEN` (`cbl/COMEN01C.cbl:196-207`).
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
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-MENU-SCREEN` (`cbl/COMEN01C.cbl:208-224`).
    ///
    /// ```text
    ///        SEND-MENU-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///            PERFORM BUILD-MENU-OPTIONS
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COMEN1AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COMEN1A')
    ///                      MAPSET('COMEN01')
    ///                      FROM(COMEN1AO)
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
        let from = self.s.comen1ao();
        let resp = self
            .cics
            .send_map(b"COMEN1A", b"COMEN01", from.as_bytes(), &["ERASE"]);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-MENU-SCREEN` (`cbl/COMEN01C.cbl:225-237`).
    ///
    /// ```text
    ///        RECEIVE-MENU-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COMEN1A')
    ///                      MAPSET('COMEN01')
    ///                      INTO(COMEN1AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_menu_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.comen1ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COMEN1A", b"COMEN01", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COMEN01C.cbl:238-261`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COMEN1AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COMEN1AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COMEN1AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COMEN1AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COMEN1AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COMEN1AO.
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

    /// `BUILD-MENU-OPTIONS` (`cbl/COMEN01C.cbl:262-308`).
    ///
    /// ```text
    ///        BUILD-MENU-OPTIONS.
    ///
    ///            PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL
    ///                            WS-IDX > CDEMO-MENU-OPT-COUNT
    ///
    ///                MOVE SPACES             TO WS-MENU-OPT-TXT
    ///
    ///                STRING CDEMO-MENU-OPT-NUM(WS-IDX)  DELIMITED BY SIZE
    ///                       '. '                         DELIMITED BY SIZE
    ///                       CDEMO-MENU-OPT-NAME(WS-IDX) DELIMITED BY SIZE
    ///                  INTO WS-MENU-OPT-TXT
    ///
    ///                EVALUATE WS-IDX
    ///                    WHEN 1
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN001O
    ///                    WHEN 2
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN002O
    ///                    WHEN 3
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN003O
    ///                    WHEN 4
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN004O
    ///                    WHEN 5
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN005O
    ///                    WHEN 6
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN006O
    ///                    WHEN 7
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN007O
    ///                    WHEN 8
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN008O
    ///                    WHEN 9
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN009O
    ///                    WHEN 10
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN010O
    ///                    WHEN 11
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN011O
    ///                    WHEN 12
    ///                        MOVE WS-MENU-OPT-TXT TO OPTN012O
    ///                    WHEN OTHER
    ///                        CONTINUE
    ///                END-EVALUATE
    ///
    ///            END-PERFORM.
    ///
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:33 CDT
    ///       *
    /// ```
    fn build_menu_options(&mut self) -> Result<(), Leave> {
        let options = self.s.carddemo_main_menu_options.clone();
        let count = options.cdemo_menu_opt_count_stored().whole() as usize;
        for idx in 1..=count {
            self.s.ws_variables.set_ws_menu_opt_txt(b" ");
            let mut text = self.s.ws_variables.ws_menu_opt_txt().to_vec();
            string_into(
                &mut text,
                &[
                    &options.cdemo_menu_opt_num_stored(idx).bytes,
                    b". ",
                    options.cdemo_menu_opt_name(idx),
                ],
            );
            self.s.ws_variables.set_ws_menu_opt_txt(&text);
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
                11 => o.set_optn011o(&text),
                12 => o.set_optn012o(&text),
                _ => {}
            });
        }
        self.s.ws_variables.set_ws_idx(&literal(count as i64 + 1));
        Ok(())
    }
}
