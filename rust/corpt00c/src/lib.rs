//! CORPT00C, an online (CICS) program, ported to Rust from
//! `cbl/CORPT00C.cbl`.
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
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Store, Usage};
use cobol_record::functions::{date_of_integer, integer_of_date, numval};
use cobol_record::runtime::{before_space, blank, literal, string_into};
use generated::records::corpt0ai::Corpt0ai;
use generated::records::corpt0ao::Corpt0ao;
use generated::storage::Storage;

const DFHGREEN: &[u8] = b"4";

/// NUMVAL-C of what was typed, as `COMPUTE` leaves it in an unsigned item
/// of `digits` digits.
fn whole_part(typed: &[u8], digits: u32) -> Field {
    let mut number = Field::new(Pic::new(digits, 0, false, Usage::Display));
    let stored = number.store(&numval(typed), Store::TRUNCATE);
    stored.expect("a COMPUTE that truncates");
    number
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
    /// CSUTLDTC's storage, kept from one CALL to the next.
    csutldtc: csutldtc::Storage,
}

/// Run CORPT00C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
        csutldtc: csutldtc::Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/CORPT00C.cbl:162`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Corpt0ao)) {
        let mut view = self.s.corpt0ao();
        change(&mut view);
        self.s.set_corpt0ao(&view);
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

    /// An error message, with the cursor on the field it is about, and the
    /// screen, which ends the task.
    fn reject(&mut self, text: &[u8], cursor: fn(&mut Corpt0ai, &Field)) -> Result<(), Leave> {
        self.error(text);
        cursor(&mut self.s.corpt0ai, &literal(-1));
        self.send_trnrpt_screen()
    }

    /// STRING ... INTO WS-MESSAGE.
    fn string_message(&mut self, parts: &[&[u8]]) {
        let mut message = self.s.ws_variables.ws_message().to_vec();
        string_into(&mut message, parts);
        self.message(&message);
    }

    /// `COMPUTE WS-NUM-99 = FUNCTION NUMVAL-C (...)` and the MOVE back: the
    /// field as two digits, whatever was typed.
    fn two_digits(&mut self, typed: &[u8]) -> Vec<u8> {
        let number = whole_part(typed, 2);
        self.s.ws_variables.set_ws_num_99(&number);
        self.s.ws_variables.ws_num_99_stored().bytes
    }

    /// Likewise through WS-NUM-9999, for a year.
    fn four_digits(&mut self, typed: &[u8]) -> Vec<u8> {
        let number = whole_part(typed, 4);
        self.s.ws_variables.set_ws_num_9999(&number);
        self.s.ws_variables.ws_num_9999_stored().bytes
    }

    /// `CALL 'CSUTLDTC'` with a date and WS-DATE-FORMAT: is the date good
    /// enough? 2513, a date outside CEEDAYS's range, is.
    fn date_accepted(&mut self, date: &[u8]) -> Result<bool, Leave> {
        let format = self.s.ws_variables.ws_date_format().to_vec();
        let parm = &mut self.s.csutldtc_parm;
        parm.set_csutldtc_date(date);
        parm.set_csutldtc_date_format(&format);
        parm.set_csutldtc_result(b" ");
        let [mut date, mut format] =
            [parm.csutldtc_date(), parm.csutldtc_date_format()].map(cobol_cics::passed::<10>);
        let mut result = cobol_cics::passed::<80>(parm.csutldtc_result());
        csutldtc::call(
            self.cics,
            &mut self.csutldtc,
            &mut date,
            &mut format,
            &mut result,
        )?;
        parm.set_csutldtc_date(&date);
        parm.set_csutldtc_date_format(&format);
        parm.set_csutldtc_result(&result);
        Ok(parm.csutldtc_result_sev_cd() == b"0000" || parm.csutldtc_result_msg_num() == b"2513")
    }

    /// WS-START-DATE into the job's two parameters.
    fn start_date_to_job(&mut self) {
        let date = self.s.ws_variables.ws_start_date();
        self.s.job_data.set_parm_start_date_1(date);
        self.s.job_data.set_parm_start_date_2(date);
    }

    /// WS-END-DATE likewise.
    fn end_date_to_job(&mut self) {
        let date = self.s.ws_variables.ws_end_date();
        self.s.job_data.set_parm_end_date_1(date);
        self.s.job_data.set_parm_end_date_2(date);
    }

    /// The first day of this month to its last.
    fn monthly(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_report_name(b"Monthly");
        self.s
            .ws_date_time
            .set_ws_curdate_data(&self.cics.current_date());

        let dt = &mut self.s.ws_date_time;
        let v = &mut self.s.ws_variables;
        v.set_ws_start_date_yyyy(&dt.ws_curdate_year_stored().bytes);
        v.set_ws_start_date_mm(&dt.ws_curdate_month_stored().bytes);
        v.set_ws_start_date_dd(b"01");
        self.start_date_to_job();

        // The day before the first of the next month.
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_curdate_day(&literal(1));
        let month = dt.ws_curdate_month_stored().whole() + 1;
        dt.set_ws_curdate_month(&literal(month));
        if month > 12 {
            let year = dt.ws_curdate_year_stored().whole() + 1;
            dt.set_ws_curdate_year(&literal(year));
            dt.set_ws_curdate_month(&literal(1));
        }
        let next = dt.ws_curdate_n_stored().whole();
        dt.set_ws_curdate_n(&literal(date_of_integer(integer_of_date(next) - 1)));

        let v = &mut self.s.ws_variables;
        v.set_ws_end_date_yyyy(&dt.ws_curdate_year_stored().bytes);
        v.set_ws_end_date_mm(&dt.ws_curdate_month_stored().bytes);
        v.set_ws_end_date_dd(&dt.ws_curdate_day_stored().bytes);
        self.end_date_to_job();
        self.submit_job_to_intrdr()
    }

    /// The first day of this year to its last.
    fn yearly(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_report_name(b"Yearly");
        self.s
            .ws_date_time
            .set_ws_curdate_data(&self.cics.current_date());

        let year = self.s.ws_date_time.ws_curdate_year_stored().bytes;
        let v = &mut self.s.ws_variables;
        v.set_ws_start_date_yyyy(&year);
        v.set_ws_end_date_yyyy(&year);
        v.set_ws_start_date_mm(b"01");
        v.set_ws_start_date_dd(b"01");
        self.start_date_to_job();

        let v = &mut self.s.ws_variables;
        v.set_ws_end_date_mm(b"12");
        v.set_ws_end_date_dd(b"31");
        self.end_date_to_job();
        self.submit_job_to_intrdr()
    }

    /// The dates typed.
    fn custom(&mut self) -> Result<(), Leave> {
        let i = &self.s.corpt0ai;
        if blank(i.sdtmmi()) {
            self.reject(
                b"Start Date - Month can NOT be empty...",
                Corpt0ai::set_sdtmml,
            )?;
        } else if blank(i.sdtddi()) {
            self.reject(
                b"Start Date - Day can NOT be empty...",
                Corpt0ai::set_sdtddl,
            )?;
        } else if blank(i.sdtyyyyi()) {
            self.reject(
                b"Start Date - Year can NOT be empty...",
                Corpt0ai::set_sdtyyyyl,
            )?;
        } else if blank(i.edtmmi()) {
            self.reject(
                b"End Date - Month can NOT be empty...",
                Corpt0ai::set_edtmml,
            )?;
        } else if blank(i.edtddi()) {
            self.reject(b"End Date - Day can NOT be empty...", Corpt0ai::set_edtddl)?;
        } else if blank(i.edtyyyyi()) {
            self.reject(
                b"End Date - Year can NOT be empty...",
                Corpt0ai::set_edtyyyyl,
            )?;
        }

        let typed = self.s.corpt0ai.sdtmmi().to_vec();
        let digits = self.two_digits(&typed);
        self.s.corpt0ai.set_sdtmmi(&digits);
        let typed = self.s.corpt0ai.sdtddi().to_vec();
        let digits = self.two_digits(&typed);
        self.s.corpt0ai.set_sdtddi(&digits);
        let typed = self.s.corpt0ai.sdtyyyyi().to_vec();
        let digits = self.four_digits(&typed);
        self.s.corpt0ai.set_sdtyyyyi(&digits);
        let typed = self.s.corpt0ai.edtmmi().to_vec();
        let digits = self.two_digits(&typed);
        self.s.corpt0ai.set_edtmmi(&digits);
        let typed = self.s.corpt0ai.edtddi().to_vec();
        let digits = self.two_digits(&typed);
        self.s.corpt0ai.set_edtddi(&digits);
        let typed = self.s.corpt0ai.edtyyyyi().to_vec();
        let digits = self.four_digits(&typed);
        self.s.corpt0ai.set_edtyyyyi(&digits);

        // They are digits now, so the NOT NUMERIC tests, all the years have,
        // never hold.
        if self.s.corpt0ai.sdtmmi() > b"12" {
            self.reject(b"Start Date - Not a valid Month...", Corpt0ai::set_sdtmml)?;
        }
        if self.s.corpt0ai.sdtddi() > b"31" {
            self.reject(b"Start Date - Not a valid Day...", Corpt0ai::set_sdtddl)?;
        }
        if self.s.corpt0ai.edtmmi() > b"12" {
            self.reject(b"End Date - Not a valid Month...", Corpt0ai::set_edtmml)?;
        }
        if self.s.corpt0ai.edtddi() > b"31" {
            self.reject(b"End Date - Not a valid Day...", Corpt0ai::set_edtddl)?;
        }

        let i = &self.s.corpt0ai;
        let v = &mut self.s.ws_variables;
        v.set_ws_start_date_yyyy(i.sdtyyyyi());
        v.set_ws_start_date_mm(i.sdtmmi());
        v.set_ws_start_date_dd(i.sdtddi());
        v.set_ws_end_date_yyyy(i.edtyyyyi());
        v.set_ws_end_date_mm(i.edtmmi());
        v.set_ws_end_date_dd(i.edtddi());

        let start = self.s.ws_variables.ws_start_date().to_vec();
        if !self.date_accepted(&start)? {
            self.reject(b"Start Date - Not a valid date...", Corpt0ai::set_sdtmml)?;
        }
        let end = self.s.ws_variables.ws_end_date().to_vec();
        if !self.date_accepted(&end)? {
            self.reject(b"End Date - Not a valid date...", Corpt0ai::set_edtmml)?;
        }

        self.start_date_to_job();
        self.end_date_to_job();
        self.s.ws_variables.set_ws_report_name(b"Custom");
        if !self.err_flg_on() {
            self.submit_job_to_intrdr()?;
        }
        Ok(())
    }

    /// `MAIN-PARA` (`cbl/CORPT00C.cbl:163-207`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///            SET TRANSACT-NOT-EOF TO TRUE
    ///            SET SEND-ERASE-YES TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF CORPT0AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO CORPT0AO
    ///                    MOVE -1       TO MONTHLYL OF CORPT0AI
    ///                    PERFORM SEND-TRNRPT-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-TRNRPT-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            MOVE 'COMEN01C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE -1       TO MONTHLYL OF CORPT0AI
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                    END-EVALUATE
    ///                END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-ENTER-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.set_ws_err_flg(b"N");
        v.set_ws_transact_eof(b"N");
        v.set_ws_send_erase_flg(b"Y");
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
                self.s.corpt0ai.set_monthlyl(&literal(-1));
                self.send_trnrpt_screen()?;
            } else {
                self.receive_trnrpt_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COMEN01C");
                        self.return_to_prev_screen()?;
                    }
                    _ => {
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.reject(&invalid, Corpt0ai::set_monthlyl)?;
                    }
                }
            }
        }
        self.return_to_cics()
    }

    /// `PROCESS-ENTER-KEY` (`cbl/CORPT00C.cbl:208-461`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            DISPLAY 'PROCESS ENTER KEY'
    ///
    ///            EVALUATE TRUE
    ///                WHEN MONTHLYI OF CORPT0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE 'Monthly'   TO WS-REPORT-NAME
    ///                    MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///                    MOVE WS-CURDATE-YEAR     TO WS-START-DATE-YYYY
    ///                    MOVE WS-CURDATE-MONTH    TO WS-START-DATE-MM
    ///                    MOVE '01'                TO WS-START-DATE-DD
    ///                    MOVE WS-START-DATE       TO PARM-START-DATE-1
    ///                                                PARM-START-DATE-2
    ///
    ///                    MOVE 1              TO WS-CURDATE-DAY
    ///                    ADD 1               TO WS-CURDATE-MONTH
    ///                    IF WS-CURDATE-MONTH > 12
    ///                        ADD 1           TO WS-CURDATE-YEAR
    ///                        MOVE 1          TO WS-CURDATE-MONTH
    ///                    END-IF
    ///                    COMPUTE WS-CURDATE-N = FUNCTION DATE-OF-INTEGER(
    ///                            FUNCTION INTEGER-OF-DATE(WS-CURDATE-N) - 1)
    ///
    ///                    MOVE WS-CURDATE-YEAR     TO WS-END-DATE-YYYY
    ///                    MOVE WS-CURDATE-MONTH    TO WS-END-DATE-MM
    ///                    MOVE WS-CURDATE-DAY      TO WS-END-DATE-DD
    ///                    MOVE WS-END-DATE         TO PARM-END-DATE-1
    ///                                                PARM-END-DATE-2
    ///
    ///                    PERFORM SUBMIT-JOB-TO-INTRDR
    ///                WHEN YEARLYI OF CORPT0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE 'Yearly'   TO WS-REPORT-NAME
    ///                    MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///                    MOVE WS-CURDATE-YEAR     TO WS-START-DATE-YYYY
    ///                                                WS-END-DATE-YYYY
    ///                    MOVE '01'                TO WS-START-DATE-MM
    ///                                                WS-START-DATE-DD
    ///                    MOVE WS-START-DATE       TO PARM-START-DATE-1
    ///                                                PARM-START-DATE-2
    ///
    ///                    MOVE '12'                TO WS-END-DATE-MM
    ///                    MOVE '31'                TO WS-END-DATE-DD
    ///                    MOVE WS-END-DATE         TO PARM-END-DATE-1
    ///                                                PARM-END-DATE-2
    ///
    ///                    PERFORM SUBMIT-JOB-TO-INTRDR
    ///                WHEN CUSTOMI OF CORPT0AI NOT = SPACES AND LOW-VALUES
    ///
    ///                    EVALUATE TRUE
    ///                        WHEN SDTMMI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'Start Date - Month can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO SDTMML OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN SDTDDI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'Start Date - Day can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO SDTDDL OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN SDTYYYYI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'Start Date - Year can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO SDTYYYYL OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN EDTMMI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'End Date - Month can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO EDTMML OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN EDTDDI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'End Date - Day can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO EDTDDL OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN EDTYYYYI OF CORPT0AI = SPACES OR
    ///                                                    LOW-VALUES
    ///                            MOVE 'End Date - Year can NOT be empty...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO EDTYYYYL OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        WHEN OTHER
    ///                            CONTINUE
    ///                    END-EVALUATE
    ///
    ///                    COMPUTE WS-NUM-99 = FUNCTION NUMVAL-C
    ///                                          (SDTMMI OF CORPT0AI)
    ///                    MOVE WS-NUM-99      TO SDTMMI OF CORPT0AI
    ///
    ///                    COMPUTE WS-NUM-99 = FUNCTION NUMVAL-C
    ///                                          (SDTDDI OF CORPT0AI)
    ///                    MOVE WS-NUM-99      TO SDTDDI OF CORPT0AI
    ///
    ///                    COMPUTE WS-NUM-9999 = FUNCTION NUMVAL-C
    ///                                            (SDTYYYYI OF CORPT0AI)
    ///                    MOVE WS-NUM-9999      TO SDTYYYYI OF CORPT0AI
    ///
    ///                    COMPUTE WS-NUM-99 = FUNCTION NUMVAL-C
    ///                                          (EDTMMI OF CORPT0AI)
    ///                    MOVE WS-NUM-99      TO EDTMMI OF CORPT0AI
    ///
    ///                    COMPUTE WS-NUM-99 = FUNCTION NUMVAL-C
    ///                                          (EDTDDI OF CORPT0AI)
    ///                    MOVE WS-NUM-99      TO EDTDDI OF CORPT0AI
    ///
    ///                    COMPUTE WS-NUM-9999 = FUNCTION NUMVAL-C
    ///                                            (EDTYYYYI OF CORPT0AI)
    ///                    MOVE WS-NUM-9999      TO EDTYYYYI OF CORPT0AI
    ///
    ///                    IF SDTMMI OF CORPT0AI IS NOT NUMERIC OR
    ///                       SDTMMI OF CORPT0AI > '12'
    ///                        MOVE 'Start Date - Not a valid Month...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO SDTMML OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    IF SDTDDI OF CORPT0AI IS NOT NUMERIC OR
    ///                       SDTDDI OF CORPT0AI > '31'
    ///                        MOVE 'Start Date - Not a valid Day...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO SDTDDL OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    IF SDTYYYYI OF CORPT0AI IS NOT NUMERIC
    ///                        MOVE 'Start Date - Not a valid Year...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO SDTYYYYL OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    IF EDTMMI OF CORPT0AI IS NOT NUMERIC OR
    ///                       EDTMMI OF CORPT0AI > '12'
    ///                        MOVE 'End Date - Not a valid Month...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO EDTMML OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    IF EDTDDI OF CORPT0AI IS NOT NUMERIC OR
    ///                       EDTDDI OF CORPT0AI > '31'
    ///                        MOVE 'End Date - Not a valid Day...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO EDTDDL OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    IF EDTYYYYI OF CORPT0AI IS NOT NUMERIC
    ///                        MOVE 'End Date - Not a valid Year...'
    ///                          TO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO EDTYYYYL OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    END-IF
    ///
    ///                    MOVE SDTYYYYI OF CORPT0AI TO WS-START-DATE-YYYY
    ///                    MOVE SDTMMI   OF CORPT0AI TO WS-START-DATE-MM
    ///                    MOVE SDTDDI   OF CORPT0AI TO WS-START-DATE-DD
    ///                    MOVE EDTYYYYI OF CORPT0AI TO WS-END-DATE-YYYY
    ///                    MOVE EDTMMI   OF CORPT0AI TO WS-END-DATE-MM
    ///                    MOVE EDTDDI   OF CORPT0AI TO WS-END-DATE-DD
    ///
    ///                    MOVE WS-START-DATE        TO CSUTLDTC-DATE
    ///                    MOVE WS-DATE-FORMAT       TO CSUTLDTC-DATE-FORMAT
    ///                    MOVE SPACES               TO CSUTLDTC-RESULT
    ///
    ///                    CALL 'CSUTLDTC' USING   CSUTLDTC-DATE
    ///                                            CSUTLDTC-DATE-FORMAT
    ///                                            CSUTLDTC-RESULT
    ///
    ///                    IF CSUTLDTC-RESULT-SEV-CD = '0000'
    ///                        CONTINUE
    ///                    ELSE
    ///                        IF CSUTLDTC-RESULT-MSG-NUM NOT = '2513'
    ///                            MOVE 'Start Date - Not a valid date...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO SDTMML OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        END-IF
    ///                    END-IF
    ///
    ///                    MOVE WS-END-DATE          TO CSUTLDTC-DATE
    ///                    MOVE WS-DATE-FORMAT       TO CSUTLDTC-DATE-FORMAT
    ///                    MOVE SPACES               TO CSUTLDTC-RESULT
    ///
    ///                    CALL 'CSUTLDTC' USING   CSUTLDTC-DATE
    ///                                            CSUTLDTC-DATE-FORMAT
    ///                                            CSUTLDTC-RESULT
    ///
    ///                    IF CSUTLDTC-RESULT-SEV-CD = '0000'
    ///                        CONTINUE
    ///                    ELSE
    ///                        IF CSUTLDTC-RESULT-MSG-NUM NOT = '2513'
    ///                            MOVE 'End Date - Not a valid date...'
    ///                              TO WS-MESSAGE
    ///                            MOVE 'Y'     TO WS-ERR-FLG
    ///                            MOVE -1       TO EDTMML OF CORPT0AI
    ///                            PERFORM SEND-TRNRPT-SCREEN
    ///                        END-IF
    ///                    END-IF
    ///
    ///
    ///                    MOVE WS-START-DATE       TO PARM-START-DATE-1
    ///                                                PARM-START-DATE-2
    ///                    MOVE WS-END-DATE         TO PARM-END-DATE-1
    ///                                                PARM-END-DATE-2
    ///                    MOVE 'Custom'   TO WS-REPORT-NAME
    ///                    IF NOT ERR-FLG-ON
    ///                        PERFORM SUBMIT-JOB-TO-INTRDR
    ///                    END-IF
    ///                WHEN OTHER
    ///                    MOVE 'Select a report type to print report...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE -1       TO MONTHLYL OF CORPT0AI
    ///                    PERFORM SEND-TRNRPT-SCREEN
    ///            END-EVALUATE
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                PERFORM INITIALIZE-ALL-FIELDS
    ///                MOVE DFHGREEN           TO ERRMSGC  OF CORPT0AO
    ///                STRING WS-REPORT-NAME   DELIMITED BY SPACE
    ///                  ' report submitted for printing ...'
    ///                                        DELIMITED BY SIZE
    ///                  INTO WS-MESSAGE
    ///                MOVE -1       TO MONTHLYL OF CORPT0AI
    ///                PERFORM SEND-TRNRPT-SCREEN
    ///
    ///            END-IF.
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SUBMIT-JOB-TO-INTRDR
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        self.cics.display(&[b"PROCESS ENTER KEY"]);

        if !blank(self.s.corpt0ai.monthlyi()) {
            self.monthly()?;
        } else if !blank(self.s.corpt0ai.yearlyi()) {
            self.yearly()?;
        } else if !blank(self.s.corpt0ai.customi()) {
            self.custom()?;
        } else {
            self.reject(
                b"Select a report type to print report...",
                Corpt0ai::set_monthlyl,
            )?;
        }

        if !self.err_flg_on() {
            self.initialize_all_fields()?;
            self.out(|o| o.set_errmsgc(DFHGREEN));
            let report = self.s.ws_variables.ws_report_name().to_vec();
            self.string_message(&[before_space(&report), b" report submitted for printing ..."]);
            self.s.corpt0ai.set_monthlyl(&literal(-1));
            self.send_trnrpt_screen()?;
        }
        Ok(())
    }

    /// `SUBMIT-JOB-TO-INTRDR` (`cbl/CORPT00C.cbl:462-514`).
    ///
    /// ```text
    ///        SUBMIT-JOB-TO-INTRDR.
    ///
    ///            IF CONFIRMI OF CORPT0AI = SPACES OR LOW-VALUES
    ///                STRING
    ///                  'Please confirm to print the '
    ///                                    DELIMITED BY SIZE
    ///                  WS-REPORT-NAME    DELIMITED BY SPACE
    ///                  ' report...'      DELIMITED BY SIZE
    ///                  INTO WS-MESSAGE
    ///                MOVE 'Y'     TO WS-ERR-FLG
    ///                MOVE -1       TO CONFIRML OF CORPT0AI
    ///                PERFORM SEND-TRNRPT-SCREEN
    ///            END-IF
    ///
    ///            IF NOT ERR-FLG-ON
    ///                EVALUATE TRUE
    ///                    WHEN CONFIRMI OF CORPT0AI = 'Y' OR 'y'
    ///                        CONTINUE
    ///                    WHEN CONFIRMI OF CORPT0AI = 'N' OR 'n'
    ///                        PERFORM INITIALIZE-ALL-FIELDS
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                    WHEN OTHER
    ///                        STRING
    ///                          '"'               DELIMITED BY SIZE
    ///                          CONFIRMI OF CORPT0AI    DELIMITED BY SPACE
    ///                          '" is not a valid value to confirm...'
    ///                                            DELIMITED BY SIZE
    ///                          INTO WS-MESSAGE
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE -1       TO CONFIRML OF CORPT0AI
    ///                        PERFORM SEND-TRNRPT-SCREEN
    ///                END-EVALUATE
    ///
    ///                SET END-LOOP-NO TO TRUE
    ///
    ///                PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 1000 OR
    ///                                       END-LOOP-YES  OR ERR-FLG-ON
    ///
    ///                    MOVE JOB-LINES(WS-IDX) TO JCL-RECORD
    ///                    IF JCL-RECORD = '/*EOF' OR
    ///                       JCL-RECORD = SPACES OR LOW-VALUES
    ///                        SET END-LOOP-YES TO TRUE
    ///                    END-IF
    ///
    ///                    PERFORM WIRTE-JOBSUB-TDQ
    ///                END-PERFORM
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      WIRTE-JOBSUB-TDQ
    ///       *----------------------------------------------------------------*
    /// ```
    fn submit_job_to_intrdr(&mut self) -> Result<(), Leave> {
        if blank(self.s.corpt0ai.confirmi()) {
            let report = self.s.ws_variables.ws_report_name().to_vec();
            self.string_message(&[
                b"Please confirm to print the ",
                before_space(&report),
                b" report...",
            ]);
            self.s.ws_variables.set_ws_err_flg(b"Y");
            self.s.corpt0ai.set_confirml(&literal(-1));
            self.send_trnrpt_screen()?;
        }

        if self.err_flg_on() {
            return Ok(());
        }
        let confirm = self.s.corpt0ai.confirmi().to_vec();
        match &confirm[..] {
            b"Y" | b"y" => {}
            b"N" | b"n" => {
                self.initialize_all_fields()?;
                self.s.ws_variables.set_ws_err_flg(b"Y");
                self.send_trnrpt_screen()?;
            }
            _ => {
                self.string_message(&[
                    b"\"",
                    before_space(&confirm),
                    b"\" is not a valid value to confirm...",
                ]);
                self.s.ws_variables.set_ws_err_flg(b"Y");
                self.s.corpt0ai.set_confirml(&literal(-1));
                self.send_trnrpt_screen()?;
            }
        }

        // JOB-LINES counts 1000 lines over a job of 17; the last, /*EOF, ends the
        // loop.
        self.s.ws_variables.set_ws_end_loop(b"N");
        let mut idx = 1;
        while idx <= 1000 && self.s.ws_variables.ws_end_loop() != b"Y" && !self.err_flg_on() {
            let line = self.s.job_data.job_lines(idx).to_vec();
            if line.trim_ascii_end() == b"/*EOF" || blank(&line) {
                self.s.ws_variables.set_ws_end_loop(b"Y");
            }
            self.s.ws_variables.set_jcl_record(&line);
            self.wirte_jobsub_tdq()?;
            idx += 1;
            self.s.ws_variables.set_ws_idx(&literal(idx as i64));
        }
        Ok(())
    }

    /// `WIRTE-JOBSUB-TDQ` (`cbl/CORPT00C.cbl:515-539`).
    ///
    /// ```text
    ///        WIRTE-JOBSUB-TDQ.
    ///
    ///            EXEC CICS WRITEQ TD
    ///              QUEUE ('JOBS')
    ///              FROM (JCL-RECORD)
    ///              LENGTH (LENGTH OF JCL-RECORD)
    ///              RESP(WS-RESP-CD)
    ///              RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Write TDQ (JOBS)...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO MONTHLYL OF CORPT0AI
    ///                    PERFORM SEND-TRNRPT-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn wirte_jobsub_tdq(&mut self) -> Result<(), Leave> {
        let resp = self
            .cics
            .writeq_td(b"JOBS", self.s.ws_variables.jcl_record());
        self.responded(resp);
        if resp != resp::NORMAL {
            let v = &self.s.ws_variables;
            let shown = [v.ws_resp_cd(), v.ws_reas_cd()].map(|n| n.map(|n| n.display()));
            if let [Ok(resp), Ok(reas)] = &shown {
                self.cics
                    .display(&[b"RESP:", resp.as_bytes(), b"REAS:", reas.as_bytes()]);
            }
            self.reject(b"Unable to Write TDQ (JOBS)...", Corpt0ai::set_monthlyl)?;
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/CORPT00C.cbl:540-555`).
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
    ///       *                      SEND-TRNRPT-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn return_to_prev_screen(&mut self) -> Result<(), Leave> {
        let v = &self.s.ws_variables;
        let c = &mut self.s.carddemo_commarea;
        if blank(c.cdemo_to_program()) {
            c.set_cdemo_to_program(b"COSGN00C");
        }
        c.set_cdemo_from_tranid(v.ws_tranid());
        c.set_cdemo_from_program(v.ws_pgmname());
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-TRNRPT-SCREEN` (`cbl/CORPT00C.cbl:556-584`).
    ///
    /// ```text
    ///        SEND-TRNRPT-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF CORPT0AO
    ///
    ///            IF SEND-ERASE-YES
    ///                EXEC CICS SEND
    ///                          MAP('CORPT0A')
    ///                          MAPSET('CORPT00')
    ///                          FROM(CORPT0AO)
    ///                          ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            ELSE
    ///                EXEC CICS SEND
    ///                          MAP('CORPT0A')
    ///                          MAPSET('CORPT00')
    ///                          FROM(CORPT0AO)
    ///       *                  ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            END-IF.
    ///
    ///            GO TO RETURN-TO-CICS.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                         RETURN-TO-CICS
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_trnrpt_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let flags: &[&str] = if self.s.ws_variables.ws_send_erase_flg() == b"Y" {
            &["ERASE", "CURSOR"]
        } else {
            &["CURSOR"]
        };
        let resp = self
            .cics
            .send_map(b"CORPT0A", b"CORPT00", self.s.corpt0ao().as_bytes(), flags);
        self.cics.unhandled(resp)?;
        // GO TO RETURN-TO-CICS: sending the screen ends the task.
        self.return_to_cics()
    }

    /// `RETURN-TO-CICS` (`cbl/CORPT00C.cbl:585-595`).
    ///
    /// ```text
    ///        RETURN-TO-CICS.
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///       *              LENGTH(LENGTH OF CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-TRNRPT-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn return_to_cics(&mut self) -> Result<(), Leave> {
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `RECEIVE-TRNRPT-SCREEN` (`cbl/CORPT00C.cbl:596-608`).
    ///
    /// ```text
    ///        RECEIVE-TRNRPT-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('CORPT0A')
    ///                      MAPSET('CORPT00')
    ///                      INTO(CORPT0AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_trnrpt_screen(&mut self) -> Result<(), Leave> {
        let resp = self
            .cics
            .receive_map(b"CORPT0A", b"CORPT00", self.s.corpt0ai.as_bytes_mut());
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/CORPT00C.cbl:609-632`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF CORPT0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF CORPT0AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF CORPT0AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF CORPT0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF CORPT0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF CORPT0AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-ALL-FIELDS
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

    /// `INITIALIZE-ALL-FIELDS` (`cbl/CORPT00C.cbl:633-649`).
    ///
    /// ```text
    ///        INITIALIZE-ALL-FIELDS.
    ///
    ///            MOVE -1              TO MONTHLYL OF CORPT0AI
    ///            INITIALIZE              MONTHLYI OF CORPT0AI
    ///                                    YEARLYI  OF CORPT0AI
    ///                                    CUSTOMI  OF CORPT0AI
    ///                                    SDTMMI   OF CORPT0AI
    ///                                    SDTDDI   OF CORPT0AI
    ///                                    SDTYYYYI OF CORPT0AI
    ///                                    EDTMMI   OF CORPT0AI
    ///                                    EDTDDI   OF CORPT0AI
    ///                                    EDTYYYYI OF CORPT0AI
    ///                                    CONFIRMI OF CORPT0AI
    ///                                    WS-MESSAGE.
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:33 CDT
    ///       *
    /// ```
    fn initialize_all_fields(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.corpt0ai;
        i.set_monthlyl(&literal(-1));
        i.set_monthlyi(b" ");
        i.set_yearlyi(b" ");
        i.set_customi(b" ");
        i.set_sdtmmi(b" ");
        i.set_sdtddi(b" ");
        i.set_sdtyyyyi(b" ");
        i.set_edtmmi(b" ");
        i.set_edtddi(b" ");
        i.set_edtyyyyi(b" ");
        i.set_confirmi(b" ");
        self.message(b" ");
        Ok(())
    }
}
