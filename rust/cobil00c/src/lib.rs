//! COBIL00C, an online (CICS) program, ported to Rust from
//! `cbl/COBIL00C.cbl`.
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
use cobol_record::cobol_decimal::Store;
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{before_space, blank, literal, string_into};
use generated::records::cobil0ao::Cobil0ao;

/// Why storing without ON SIZE ERROR cannot fail.
const TRUNCATES: &str = "a store that truncates has no size error";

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

/// Run COBIL00C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COBIL00C.cbl:98`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Cobil0ao)) {
        let mut view = self.s.cobil0ao();
        change(&mut view);
        self.s.set_cobil0ao(&view);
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

    /// The screen again, the cursor on the account, with an error message.
    fn refuse(&mut self, text: &[u8]) -> Result<(), Leave> {
        self.error(text);
        self.s.cobil0ai.set_actidinl(&literal(-1));
        self.send_billpay_screen()
    }

    /// Of PROCESS-ENTER-KEY: the payment, confirmed. An error on the way
    /// is shown, and the payment goes on, as in the original.
    fn pay(&mut self) -> Result<(), Leave> {
        self.read_cxacaix_file()?;
        self.s.tran_record.set_tran_id(&[0xFF; 16]);
        self.startbr_transact_file()?;
        self.readprev_transact_file()?;
        self.endbr_transact_file()?;

        let mut id = Field::new(Pic::new(16, 0, false, Usage::Display));
        move_alphanumeric(self.s.tran_record.tran_id(), &mut id);
        let next = id.decimal().add(&literal(1).decimal());
        id.store(&next, Store::TRUNCATE).expect(TRUNCATES);
        self.s.ws_variables.set_ws_tran_id_num(&id);

        let (t, account) = (&mut self.s.tran_record, &self.s.account_record);
        t.initialize();
        t.set_tran_id(&id.to_bytes());
        t.set_tran_type_cd(b"02");
        t.set_tran_cat_cd(&literal(2));
        t.set_tran_source(b"POS TERM");
        t.set_tran_desc(b"BILL PAYMENT - ONLINE");
        t.move_tran_amt(&mut account.acct_curr_bal_stored());
        t.set_tran_card_num(self.s.card_xref_record.xref_card_num());
        t.set_tran_merchant_id(&literal(999_999_999));
        t.set_tran_merchant_name(b"BILL PAYMENT");
        t.set_tran_merchant_city(b"N/A");
        t.set_tran_merchant_zip(b"N/A");
        self.get_current_timestamp()?;
        let timestamp = self.s.ws_date_time.ws_timestamp();
        self.s.tran_record.set_tran_orig_ts(timestamp);
        self.s.tran_record.set_tran_proc_ts(timestamp);
        self.write_transact_file()?;

        let account = &mut self.s.account_record;
        let owed = account.acct_curr_bal_stored();
        let left = owed
            .decimal()
            .sub(&self.s.tran_record.tran_amt_stored().decimal());
        let mut balance = Field::new(owed.pic);
        balance.store(&left, Store::TRUNCATE).expect(TRUNCATES);
        account.set_acct_curr_bal(&balance);
        self.update_acctdat_file()
    }

    /// `MAIN-PARA` (`cbl/COBIL00C.cbl:99-153`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF     TO TRUE
    ///            SET USR-MODIFIED-NO TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COBIL0AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COBIL0AO
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    IF CDEMO-CB00-TRN-SELECTED NOT =
    ///                                               SPACES AND LOW-VALUES
    ///                        MOVE CDEMO-CB00-TRN-SELECTED TO
    ///                             ACTIDINI OF COBIL0AI
    ///                        PERFORM PROCESS-ENTER-KEY
    ///                    END-IF
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-BILLPAY-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            IF CDEMO-FROM-PROGRAM = SPACES OR LOW-VALUES
    ///                                MOVE 'COMEN01C' TO CDEMO-TO-PROGRAM
    ///                            ELSE
    ///                                MOVE CDEMO-FROM-PROGRAM TO
    ///                                CDEMO-TO-PROGRAM
    ///                            END-IF
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF4
    ///                            PERFORM CLEAR-CURRENT-SCREEN
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-BILLPAY-SCREEN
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
                self.s.cobil0ai.set_actidinl(&literal(-1));
                let selected = self.s.carddemo_commarea.cdemo_cb00_trn_selected();
                if !blank(selected) {
                    self.s.cobil0ai.set_actidini(selected);
                    self.process_enter_key()?;
                }
                self.send_billpay_screen()?;
            } else {
                self.receive_billpay_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        let c = &mut self.s.carddemo_commarea;
                        if blank(c.cdemo_from_program()) {
                            c.set_cdemo_to_program(b"COMEN01C");
                        } else {
                            let from = c.cdemo_from_program().to_vec();
                            c.set_cdemo_to_program(&from);
                        }
                        self.return_to_prev_screen()?;
                    }
                    "PF4" => self.clear_current_screen()?,
                    _ => {
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_billpay_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COBIL00C.cbl:154-248`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            SET CONF-PAY-NO TO TRUE
    ///
    ///            EVALUATE TRUE
    ///                WHEN ACTIDINI OF COBIL0AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Acct ID can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE ACTIDINI  OF COBIL0AI TO ACCT-ID
    ///                                              XREF-ACCT-ID
    ///
    ///                EVALUATE CONFIRMI OF COBIL0AI
    ///                    WHEN 'Y'
    ///                    WHEN 'y'
    ///                        SET CONF-PAY-YES TO TRUE
    ///                        PERFORM READ-ACCTDAT-FILE
    ///                    WHEN 'N'
    ///                    WHEN 'n'
    ///                        PERFORM CLEAR-CURRENT-SCREEN
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                    WHEN SPACES
    ///                    WHEN LOW-VALUES
    ///                        PERFORM READ-ACCTDAT-FILE
    ///                    WHEN OTHER
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE 'Invalid value. Valid values are (Y/N)...'
    ///                                     TO WS-MESSAGE
    ///                        MOVE -1      TO CONFIRML OF COBIL0AI
    ///                        PERFORM SEND-BILLPAY-SCREEN
    ///                END-EVALUATE
    ///
    ///                MOVE ACCT-CURR-BAL TO WS-CURR-BAL
    ///                MOVE WS-CURR-BAL   TO CURBALI    OF COBIL0AI
    ///            END-IF
    ///
    ///            IF NOT ERR-FLG-ON
    ///                IF ACCT-CURR-BAL <= ZEROS AND
    ///                   ACTIDINI OF COBIL0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'You have nothing to pay...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                END-IF
    ///            END-IF
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                IF CONF-PAY-YES
    ///                    PERFORM READ-CXACAIX-FILE
    ///                    MOVE HIGH-VALUES TO TRAN-ID
    ///                    PERFORM STARTBR-TRANSACT-FILE
    ///                    PERFORM READPREV-TRANSACT-FILE
    ///                    PERFORM ENDBR-TRANSACT-FILE
    ///                    MOVE TRAN-ID     TO WS-TRAN-ID-NUM
    ///                    ADD 1 TO WS-TRAN-ID-NUM
    ///                    INITIALIZE TRAN-RECORD
    ///                    MOVE WS-TRAN-ID-NUM       TO TRAN-ID
    ///                    MOVE '02'                 TO TRAN-TYPE-CD
    ///                    MOVE 2                    TO TRAN-CAT-CD
    ///                    MOVE 'POS TERM'           TO TRAN-SOURCE
    ///                    MOVE 'BILL PAYMENT - ONLINE' TO TRAN-DESC
    ///                    MOVE ACCT-CURR-BAL        TO TRAN-AMT
    ///                    MOVE XREF-CARD-NUM        TO TRAN-CARD-NUM
    ///                    MOVE 999999999            TO TRAN-MERCHANT-ID
    ///                    MOVE 'BILL PAYMENT'       TO TRAN-MERCHANT-NAME
    ///                    MOVE 'N/A'                TO TRAN-MERCHANT-CITY
    ///                    MOVE 'N/A'                TO TRAN-MERCHANT-ZIP
    ///                    PERFORM GET-CURRENT-TIMESTAMP
    ///                    MOVE WS-TIMESTAMP         TO TRAN-ORIG-TS
    ///                                                 TRAN-PROC-TS
    ///                    PERFORM WRITE-TRANSACT-FILE
    ///                    COMPUTE ACCT-CURR-BAL = ACCT-CURR-BAL - TRAN-AMT
    ///                    PERFORM UPDATE-ACCTDAT-FILE
    ///                ELSE
    ///                    MOVE 'Confirm to make a bill payment...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO CONFIRML OF COBIL0AI
    ///                END-IF
    ///
    ///                PERFORM SEND-BILLPAY-SCREEN
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      GET-CURRENT-TIMESTAMP
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_conf_pay_flg(b"N");
        if blank(self.s.cobil0ai.actidini()) {
            self.refuse(b"Acct ID can NOT be empty...")?;
        }

        if !self.err_flg_on() {
            let mut account = Field::new(Pic::new(11, 0, false, Usage::Display));
            move_alphanumeric(self.s.cobil0ai.actidini(), &mut account);
            self.s.account_record.set_acct_id(&account);
            self.s.card_xref_record.set_xref_acct_id(&account);

            match self.s.cobil0ai.confirmi() {
                b"Y" | b"y" => {
                    self.s.ws_variables.set_ws_conf_pay_flg(b"Y");
                    self.read_acctdat_file()?;
                }
                b"N" | b"n" => {
                    self.clear_current_screen()?;
                    self.s.ws_variables.set_ws_err_flg(b"Y");
                }
                b" " | b"\0" => self.read_acctdat_file()?,
                _ => {
                    self.error(b"Invalid value. Valid values are (Y/N)...");
                    self.s.cobil0ai.set_confirml(&literal(-1));
                    self.send_billpay_screen()?;
                }
            }

            let v = &mut self.s.ws_variables;
            v.move_ws_curr_bal(&mut self.s.account_record.acct_curr_bal_stored());
            self.s.cobil0ai.set_curbali(v.ws_curr_bal());
        }

        if !self.err_flg_on() {
            let owes = self.s.account_record.acct_curr_bal_stored().operand() > 0;
            if !owes && !blank(self.s.cobil0ai.actidini()) {
                self.refuse(b"You have nothing to pay...")?;
            }
        }

        if !self.err_flg_on() {
            if self.s.ws_variables.ws_conf_pay_flg() == b"Y" {
                self.pay()?;
            } else {
                self.message(b"Confirm to make a bill payment...");
                self.s.cobil0ai.set_confirml(&literal(-1));
            }
            self.send_billpay_screen()?;
        }
        Ok(())
    }

    /// `GET-CURRENT-TIMESTAMP` (`cbl/COBIL00C.cbl:249-272`).
    ///
    /// ```text
    ///        GET-CURRENT-TIMESTAMP.
    ///
    ///            EXEC CICS ASKTIME
    ///              ABSTIME(WS-ABS-TIME)
    ///            END-EXEC
    ///
    ///            EXEC CICS FORMATTIME
    ///              ABSTIME(WS-ABS-TIME)
    ///              YYYYMMDD(WS-CUR-DATE-X10)
    ///              DATESEP('-')
    ///              TIME(WS-CUR-TIME-X08)
    ///              TIMESEP(':')
    ///            END-EXEC
    ///
    ///            INITIALIZE WS-TIMESTAMP
    ///            MOVE WS-CUR-DATE-X10 TO WS-TIMESTAMP(01:10)
    ///            MOVE WS-CUR-TIME-X08 TO WS-TIMESTAMP(12:08)
    ///            MOVE ZEROS           TO WS-TIMESTAMP-TM-MS6
    ///            .
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn get_current_timestamp(&mut self) -> Result<(), Leave> {
        // WS-ABS-TIME, which FORMATTIME reads and nothing else.
        let mut abs_time = [0; 8];
        let resp = self.cics.asktime(&mut abs_time);
        self.cics.unhandled(resp)?;
        let (mut date, mut time) = ([b' '; 10], [b' '; 8]);
        let resp = self
            .cics
            .formattime(Some((&mut date, Some(b'-'))), Some((&mut time, Some(b':'))));
        self.cics.unhandled(resp)?;
        self.s.ws_variables.set_ws_cur_date_x10(&date);
        self.s.ws_variables.set_ws_cur_time_x08(&time);

        // INITIALIZE leaves the fillers, a space and a point, as they are;
        // every other byte of WS-TIMESTAMP is moved to.
        let dt = &mut self.s.ws_date_time;
        let mut timestamp = dt.ws_timestamp().to_vec();
        timestamp[..10].copy_from_slice(&date);
        timestamp[11..19].copy_from_slice(&time);
        dt.set_ws_timestamp(&timestamp);
        dt.set_ws_timestamp_tm_ms6(&literal(0));
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COBIL00C.cbl:273-288`).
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
    ///       *                      SEND-BILLPAY-SCREEN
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

    /// `SEND-BILLPAY-SCREEN` (`cbl/COBIL00C.cbl:289-305`).
    ///
    /// ```text
    ///        SEND-BILLPAY-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COBIL0AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COBIL0A')
    ///                      MAPSET('COBIL00')
    ///                      FROM(COBIL0AO)
    ///                      ERASE
    ///                      CURSOR
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-BILLPAY-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_billpay_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.cobil0ao();
        let resp = self.cics.send_map(
            b"COBIL0A",
            b"COBIL00",
            from.as_bytes(),
            &["ERASE", "CURSOR"],
        );
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-BILLPAY-SCREEN` (`cbl/COBIL00C.cbl:306-318`).
    ///
    /// ```text
    ///        RECEIVE-BILLPAY-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COBIL0A')
    ///                      MAPSET('COBIL00')
    ///                      INTO(COBIL0AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_billpay_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.cobil0ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COBIL0A", b"COBIL00", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COBIL00C.cbl:319-342`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COBIL0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COBIL0AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COBIL0AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COBIL0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COBIL0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COBIL0AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-ACCTDAT-FILE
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

    /// `READ-ACCTDAT-FILE` (`cbl/COBIL00C.cbl:343-376`).
    ///
    /// ```text
    ///        READ-ACCTDAT-FILE.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-ACCTDAT-FILE)
    ///                 INTO      (ACCOUNT-RECORD)
    ///                 LENGTH    (LENGTH OF ACCOUNT-RECORD)
    ///                 RIDFLD    (ACCT-ID)
    ///                 KEYLENGTH (LENGTH OF ACCT-ID)
    ///                 UPDATE
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Account ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Account...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      UPDATE-ACCTDAT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn read_acctdat_file(&mut self) -> Result<(), Leave> {
        let ridfld = self.s.account_record.acct_id_stored().bytes;
        let resp = self.cics.read(
            self.s.ws_variables.ws_acctdat_file(),
            &ridfld,
            self.s.account_record.as_bytes_mut(),
            true,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::NOTFND => self.refuse(b"Account ID NOT found..."),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to lookup Account...")
            }
        }
    }

    /// `UPDATE-ACCTDAT-FILE` (`cbl/COBIL00C.cbl:377-407`).
    ///
    /// ```text
    ///        UPDATE-ACCTDAT-FILE.
    ///
    ///            EXEC CICS REWRITE
    ///                 DATASET   (WS-ACCTDAT-FILE)
    ///                 FROM      (ACCOUNT-RECORD)
    ///                 LENGTH    (LENGTH OF ACCOUNT-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Account ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Update Account...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-CXACAIX-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn update_acctdat_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.rewrite(
            self.s.ws_variables.ws_acctdat_file(),
            self.s.account_record.as_bytes(),
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::NOTFND => self.refuse(b"Account ID NOT found..."),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to Update Account...")
            }
        }
    }

    /// `READ-CXACAIX-FILE` (`cbl/COBIL00C.cbl:408-440`).
    ///
    /// ```text
    ///        READ-CXACAIX-FILE.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-CXACAIX-FILE)
    ///                 INTO      (CARD-XREF-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-XREF-RECORD)
    ///                 RIDFLD    (XREF-ACCT-ID)
    ///                 KEYLENGTH (LENGTH OF XREF-ACCT-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Account ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup XREF AIX file...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      STARTBR-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn read_cxacaix_file(&mut self) -> Result<(), Leave> {
        let ridfld = self.s.card_xref_record.xref_acct_id_stored().bytes;
        let resp = self.cics.read(
            self.s.ws_variables.ws_cxacaix_file(),
            &ridfld,
            self.s.card_xref_record.as_bytes_mut(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::NOTFND => self.refuse(b"Account ID NOT found..."),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to lookup XREF AIX file...")
            }
        }
    }

    /// `STARTBR-TRANSACT-FILE` (`cbl/COBIL00C.cbl:441-471`).
    ///
    /// ```text
    ///        STARTBR-TRANSACT-FILE.
    ///
    ///            EXEC CICS STARTBR
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Transaction ID NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READPREV-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn startbr_transact_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.startbr(
            self.s.ws_variables.ws_transact_file(),
            self.s.tran_record.tran_id(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::NOTFND => self.refuse(b"Transaction ID NOT found..."),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to lookup Transaction...")
            }
        }
    }

    /// `READPREV-TRANSACT-FILE` (`cbl/COBIL00C.cbl:472-500`).
    ///
    /// ```text
    ///        READPREV-TRANSACT-FILE.
    ///
    ///            EXEC CICS READPREV
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 INTO      (TRAN-RECORD)
    ///                 LENGTH    (LENGTH OF TRAN-RECORD)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(ENDFILE)
    ///                    MOVE ZEROS TO TRAN-ID
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      ENDBR-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn readprev_transact_file(&mut self) -> Result<(), Leave> {
        let mut ridfld = self.s.tran_record.tran_id().to_vec();
        let into = self.s.tran_record.as_bytes_mut();
        let resp = self
            .cics
            .readprev(self.s.ws_variables.ws_transact_file(), into, &mut ridfld);
        self.s.tran_record.set_tran_id(&ridfld);
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::ENDFILE => {
                self.s.tran_record.set_tran_id(&[b'0'; 16]);
                Ok(())
            }
            _ => {
                self.display_resp();
                self.refuse(b"Unable to lookup Transaction...")
            }
        }
    }

    /// `ENDBR-TRANSACT-FILE` (`cbl/COBIL00C.cbl:501-509`).
    ///
    /// ```text
    ///        ENDBR-TRANSACT-FILE.
    ///
    ///            EXEC CICS ENDBR
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      WRITE-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn endbr_transact_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.endbr(self.s.ws_variables.ws_transact_file());
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `WRITE-TRANSACT-FILE` (`cbl/COBIL00C.cbl:510-551`).
    ///
    /// ```text
    ///        WRITE-TRANSACT-FILE.
    ///
    ///            EXEC CICS WRITE
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 FROM      (TRAN-RECORD)
    ///                 LENGTH    (LENGTH OF TRAN-RECORD)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    PERFORM INITIALIZE-ALL-FIELDS
    ///                    MOVE SPACES             TO WS-MESSAGE
    ///                    MOVE DFHGREEN           TO ERRMSGC  OF COBIL0AO
    ///                    STRING 'Payment successful. '     DELIMITED BY SIZE
    ///                      ' Your Transaction ID is ' DELIMITED BY SIZE
    ///                           TRAN-ID  DELIMITED BY SPACE
    ///                           '.' DELIMITED BY SIZE
    ///                      INTO WS-MESSAGE
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN DFHRESP(DUPKEY)
    ///                WHEN DFHRESP(DUPREC)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Tran ID already exist...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Add Bill pay Transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COBIL0AI
    ///                    PERFORM SEND-BILLPAY-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      CLEAR-CURRENT-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn write_transact_file(&mut self) -> Result<(), Leave> {
        let t = &self.s.tran_record;
        let resp = self.cics.write(
            self.s.ws_variables.ws_transact_file(),
            t.tran_id(),
            t.as_bytes(),
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {
                self.initialize_all_fields()?;
                self.message(b" ");
                self.out(|o| o.set_errmsgc(DFHGREEN));
                let mut message = self.s.ws_variables.ws_message().to_vec();
                let sources: [&[u8]; 4] = [
                    b"Payment successful. ",
                    b" Your Transaction ID is ",
                    before_space(self.s.tran_record.tran_id()),
                    b".",
                ];
                string_into(&mut message, &sources);
                self.message(&message);
                self.send_billpay_screen()
            }
            resp::DUPKEY | resp::DUPREC => self.refuse(b"Tran ID already exist..."),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to Add Bill pay Transaction...")
            }
        }
    }

    /// `CLEAR-CURRENT-SCREEN` (`cbl/COBIL00C.cbl:552-559`).
    ///
    /// ```text
    ///        CLEAR-CURRENT-SCREEN.
    ///
    ///            PERFORM INITIALIZE-ALL-FIELDS
    ///            PERFORM SEND-BILLPAY-SCREEN.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-ALL-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn clear_current_screen(&mut self) -> Result<(), Leave> {
        self.initialize_all_fields()?;
        self.send_billpay_screen()
    }

    /// `INITIALIZE-ALL-FIELDS` (`cbl/COBIL00C.cbl:560-572`).
    ///
    /// ```text
    ///        INITIALIZE-ALL-FIELDS.
    ///
    ///            MOVE -1              TO ACTIDINL OF COBIL0AI
    ///            MOVE SPACES          TO ACTIDINI OF COBIL0AI
    ///                                    CURBALI  OF COBIL0AI
    ///                                    CONFIRMI OF COBIL0AI
    ///                                    WS-MESSAGE.
    ///
    ///
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:32 CDT
    ///       *
    /// ```
    fn initialize_all_fields(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cobil0ai;
        i.set_actidinl(&literal(-1));
        i.set_actidini(b" ");
        i.set_curbali(b" ");
        i.set_confirmi(b" ");
        self.message(b" ");
        Ok(())
    }
}
