//! COTRN02C, an online (CICS) program, ported to Rust from
//! `cbl/COTRN02C.cbl`.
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
use cobol_record::functions::numval;
use cobol_record::runtime::{before_space, blank, literal, string_into};
use generated::records::cotrn2ai::Cotrn2ai;
use generated::records::cotrn2ao::Cotrn2ao;
use generated::storage::Storage;

const DFHGREEN: &[u8] = b"4";

const TRUNCATES: &str = "arithmetic that truncates";

/// `IS NUMERIC` of an alphanumeric item: digits only.
fn numeric(item: &[u8]) -> bool {
    item.iter().all(u8::is_ascii_digit)
}

/// `YYYY-MM-DD` in form, a real date or not.
fn dashed_date(item: &[u8]) -> bool {
    numeric(&item[..4])
        && item[4] == b'-'
        && numeric(&item[5..7])
        && item[7] == b'-'
        && numeric(&item[8..10])
}

/// `COMPUTE item = FUNCTION NUMVAL(typed)`, or of NUMVAL-C: they are one in
/// cobc.
fn computed(typed: &[u8], item: Pic) -> Field {
    let mut number = Field::new(item);
    let stored = number.store(&numval(typed), Store::TRUNCATE);
    stored.expect(TRUNCATES);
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

/// Run COTRN02C in a task: what the region calls.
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
    /// The task, from the PROCEDURE DIVISION (`cbl/COTRN02C.cbl:106`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Cotrn2ao)) {
        let mut view = self.s.cotrn2ao();
        change(&mut view);
        self.s.set_cotrn2ao(&view);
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
    fn refuse(&mut self, text: &[u8], cursor: fn(&mut Cotrn2ai, &Field)) -> Result<(), Leave> {
        self.error(text);
        cursor(&mut self.s.cotrn2ai, &literal(-1));
        self.send_trnadd_screen()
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

    /// `COMPUTE WS-TRAN-AMT-N = FUNCTION NUMVAL-C(TRNAMTI OF COTRN2AI)`.
    fn amount_typed(&mut self) -> Field {
        let amount = computed(
            self.s.cotrn2ai.trnamti(),
            Pic::new(9, 2, true, Usage::Display),
        );
        self.s.ws_variables.set_ws_tran_amt_n(&amount);
        amount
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

    /// `MAIN-PARA` (`cbl/COTRN02C.cbl:107-163`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF     TO TRUE
    ///            SET USR-MODIFIED-NO TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COTRN2AO
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COTRN2AO
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    IF CDEMO-CT02-TRN-SELECTED NOT =
    ///                                               SPACES AND LOW-VALUES
    ///                        MOVE CDEMO-CT02-TRN-SELECTED TO
    ///                             CARDNINI OF COTRN2AI
    ///                        PERFORM PROCESS-ENTER-KEY
    ///                    END-IF
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-TRNADD-SCREEN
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
    ///                        WHEN DFHPF5
    ///                            PERFORM COPY-LAST-TRAN-DATA
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-TRNADD-SCREEN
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
                self.s.cotrn2ai.set_actidinl(&literal(-1));
                let selected = self.s.carddemo_commarea.cdemo_ct02_trn_selected();
                if !blank(selected) {
                    self.s.cotrn2ai.set_cardnini(selected);
                    self.process_enter_key()?;
                }
                self.send_trnadd_screen()?;
            } else {
                self.receive_trnadd_screen()?;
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
                    "PF5" => self.copy_last_tran_data()?,
                    _ => {
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_trnadd_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COTRN02C.cbl:164-192`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            PERFORM VALIDATE-INPUT-KEY-FIELDS
    ///            PERFORM VALIDATE-INPUT-DATA-FIELDS.
    ///
    ///            EVALUATE CONFIRMI OF COTRN2AI
    ///                WHEN 'Y'
    ///                WHEN 'y'
    ///                    PERFORM ADD-TRANSACTION
    ///                WHEN 'N'
    ///                WHEN 'n'
    ///                WHEN SPACES
    ///                WHEN LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Confirm to add this transaction...'
    ///                                 TO WS-MESSAGE
    ///                    MOVE -1      TO CONFIRML OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Invalid value. Valid values are (Y/N)...'
    ///                                 TO WS-MESSAGE
    ///                    MOVE -1      TO CONFIRML OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      VALIDATE-INPUT-KEY-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        self.validate_input_key_fields()?;
        self.validate_input_data_fields()?;

        match self.s.cotrn2ai.confirmi() {
            b"Y" | b"y" => self.add_transaction(),
            b"N" | b"n" | b" " | b"\0" => self.refuse(
                b"Confirm to add this transaction...",
                Cotrn2ai::set_confirml,
            ),
            _ => self.refuse(
                b"Invalid value. Valid values are (Y/N)...",
                Cotrn2ai::set_confirml,
            ),
        }
    }

    /// `VALIDATE-INPUT-KEY-FIELDS` (`cbl/COTRN02C.cbl:193-234`).
    ///
    /// ```text
    ///        VALIDATE-INPUT-KEY-FIELDS.
    ///
    ///            EVALUATE TRUE
    ///                WHEN ACTIDINI OF COTRN2AI NOT = SPACES AND LOW-VALUES
    ///                    IF ACTIDINI OF COTRN2AI IS NOT NUMERIC
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE 'Account ID must be Numeric...' TO
    ///                                        WS-MESSAGE
    ///                        MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                        PERFORM SEND-TRNADD-SCREEN
    ///                    END-IF
    ///                    COMPUTE WS-ACCT-ID-N = FUNCTION NUMVAL(ACTIDINI OF
    ///                    COTRN2AI)
    ///                    MOVE WS-ACCT-ID-N            TO XREF-ACCT-ID
    ///                                                 ACTIDINI OF COTRN2AI
    ///                    PERFORM READ-CXACAIX-FILE
    ///                    MOVE XREF-CARD-NUM         TO CARDNINI OF COTRN2AI
    ///                WHEN CARDNINI OF COTRN2AI NOT = SPACES AND LOW-VALUES
    ///                    IF CARDNINI OF COTRN2AI IS NOT NUMERIC
    ///                        MOVE 'Y'     TO WS-ERR-FLG
    ///                        MOVE 'Card Number must be Numeric...' TO
    ///                                        WS-MESSAGE
    ///                        MOVE -1       TO CARDNINL OF COTRN2AI
    ///                        PERFORM SEND-TRNADD-SCREEN
    ///                    END-IF
    ///                    COMPUTE WS-CARD-NUM-N = FUNCTION NUMVAL(CARDNINI OF
    ///                    COTRN2AI)
    ///                    MOVE WS-CARD-NUM-N        TO XREF-CARD-NUM
    ///                                                 CARDNINI OF COTRN2AI
    ///                    PERFORM READ-CCXREF-FILE
    ///                    MOVE XREF-ACCT-ID         TO ACTIDINI OF COTRN2AI
    ///                WHEN OTHER
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Account or Card Number must be entered...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                 VALIDATE-INPUT-DATA-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn validate_input_key_fields(&mut self) -> Result<(), Leave> {
        if !blank(self.s.cotrn2ai.actidini()) {
            if !numeric(self.s.cotrn2ai.actidini()) {
                self.refuse(b"Account ID must be Numeric...", Cotrn2ai::set_actidinl)?;
            }
            let account = computed(
                self.s.cotrn2ai.actidini(),
                Pic::new(11, 0, false, Usage::Display),
            );
            self.s.ws_variables.set_ws_acct_id_n(&account);
            self.s.card_xref_record.set_xref_acct_id(&account);
            self.s.cotrn2ai.set_actidini(&account.to_bytes());
            self.read_cxacaix_file()?;
            let card = self.s.card_xref_record.xref_card_num();
            self.s.cotrn2ai.set_cardnini(card);
        } else if !blank(self.s.cotrn2ai.cardnini()) {
            if !numeric(self.s.cotrn2ai.cardnini()) {
                self.refuse(b"Card Number must be Numeric...", Cotrn2ai::set_cardninl)?;
            }
            let card = computed(
                self.s.cotrn2ai.cardnini(),
                Pic::new(16, 0, false, Usage::Display),
            );
            self.s.ws_variables.set_ws_card_num_n(&card);
            self.s.card_xref_record.set_xref_card_num(&card.to_bytes());
            self.s.cotrn2ai.set_cardnini(&card.to_bytes());
            self.read_ccxref_file()?;
            let account = self.s.card_xref_record.xref_acct_id_stored();
            self.s.cotrn2ai.set_actidini(&account.bytes);
        } else {
            self.refuse(
                b"Account or Card Number must be entered...",
                Cotrn2ai::set_actidinl,
            )?;
        }
        Ok(())
    }

    /// `VALIDATE-INPUT-DATA-FIELDS` (`cbl/COTRN02C.cbl:235-441`).
    ///
    /// ```text
    ///        VALIDATE-INPUT-DATA-FIELDS.
    ///
    ///            IF ERR-FLG-ON
    ///                MOVE SPACES      TO TTYPCDI  OF COTRN2AI
    ///                                    TCATCDI  OF COTRN2AI
    ///                                    TRNSRCI  OF COTRN2AI
    ///                                    TRNAMTI  OF COTRN2AI
    ///                                    TDESCI   OF COTRN2AI
    ///                                    TORIGDTI OF COTRN2AI
    ///                                    TPROCDTI OF COTRN2AI
    ///                                    MIDI     OF COTRN2AI
    ///                                    MNAMEI   OF COTRN2AI
    ///                                    MCITYI   OF COTRN2AI
    ///                                    MZIPI    OF COTRN2AI
    ///            END-IF.
    ///
    ///            EVALUATE TRUE
    ///                WHEN TTYPCDI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Type CD can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TTYPCDL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TCATCDI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Category CD can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TCATCDL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TRNSRCI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Source can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNSRCL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TDESCI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Description can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TDESCL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TRNAMTI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Amount can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNAMTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TORIGDTI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Orig Date can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TORIGDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TPROCDTI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Proc Date can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TPROCDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN MIDI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Merchant ID can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO MIDL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN MNAMEI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Merchant Name can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO MNAMEL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN MCITYI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Merchant City can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO MCITYL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN MZIPI OF COTRN2AI = SPACES OR LOW-VALUES
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Merchant Zip can NOT be empty...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO MZIPL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///            EVALUATE TRUE
    ///                WHEN TTYPCDI OF COTRN2AI NOT NUMERIC
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Type CD must be Numeric...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TTYPCDL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN TCATCDI OF COTRN2AI NOT NUMERIC
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Category CD must be Numeric...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TCATCDL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            EVALUATE TRUE
    ///                WHEN TRNAMTI OF COTRN2AI(1:1) NOT EQUAL '-' AND '+'
    ///                WHEN TRNAMTI OF COTRN2AI(2:8) NOT NUMERIC
    ///                WHEN TRNAMTI OF COTRN2AI(10:1) NOT = '.'
    ///                WHEN TRNAMTI OF COTRN2AI(11:2) IS NOT NUMERIC
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Amount should be in format -99999999.99' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNAMTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            EVALUATE TRUE
    ///                WHEN TORIGDTI OF COTRN2AI(1:4) IS NOT NUMERIC
    ///                WHEN TORIGDTI OF COTRN2AI(5:1) NOT EQUAL '-'
    ///                WHEN TORIGDTI OF COTRN2AI(6:2) NOT NUMERIC
    ///                WHEN TORIGDTI OF COTRN2AI(8:1) NOT EQUAL '-'
    ///                WHEN TORIGDTI OF COTRN2AI(9:2) NOT NUMERIC
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Orig Date should be in format YYYY-MM-DD' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TORIGDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            EVALUATE TRUE
    ///                WHEN TPROCDTI OF COTRN2AI(1:4) IS NOT NUMERIC
    ///                WHEN TPROCDTI OF COTRN2AI(5:1) NOT EQUAL '-'
    ///                WHEN TPROCDTI OF COTRN2AI(6:2) NOT NUMERIC
    ///                WHEN TPROCDTI OF COTRN2AI(8:1) NOT EQUAL '-'
    ///                WHEN TPROCDTI OF COTRN2AI(9:2) NOT NUMERIC
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Proc Date should be in format YYYY-MM-DD' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TPROCDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE
    ///
    ///            COMPUTE WS-TRAN-AMT-N = FUNCTION NUMVAL-C(TRNAMTI OF
    ///            COTRN2AI)
    ///            MOVE WS-TRAN-AMT-N TO WS-TRAN-AMT-E
    ///            MOVE WS-TRAN-AMT-E TO TRNAMTI OF COTRN2AI
    ///
    ///
    ///            MOVE TORIGDTI OF COTRN2AI TO CSUTLDTC-DATE
    ///            MOVE WS-DATE-FORMAT       TO CSUTLDTC-DATE-FORMAT
    ///            MOVE SPACES               TO CSUTLDTC-RESULT
    ///
    ///            CALL 'CSUTLDTC' USING   CSUTLDTC-DATE
    ///                                    CSUTLDTC-DATE-FORMAT
    ///                                    CSUTLDTC-RESULT
    ///
    ///            IF CSUTLDTC-RESULT-SEV-CD = '0000'
    ///                CONTINUE
    ///            ELSE
    ///                IF CSUTLDTC-RESULT-MSG-NUM NOT = '2513'
    ///                    MOVE 'Orig Date - Not a valid date...'
    ///                      TO WS-MESSAGE
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE -1       TO TORIGDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                END-IF
    ///            END-IF
    ///
    ///            MOVE TPROCDTI OF COTRN2AI TO CSUTLDTC-DATE
    ///            MOVE WS-DATE-FORMAT       TO CSUTLDTC-DATE-FORMAT
    ///            MOVE SPACES               TO CSUTLDTC-RESULT
    ///
    ///            CALL 'CSUTLDTC' USING   CSUTLDTC-DATE
    ///                                    CSUTLDTC-DATE-FORMAT
    ///                                    CSUTLDTC-RESULT
    ///
    ///            IF CSUTLDTC-RESULT-SEV-CD = '0000'
    ///                CONTINUE
    ///            ELSE
    ///                IF CSUTLDTC-RESULT-MSG-NUM NOT = '2513'
    ///                    MOVE 'Proc Date - Not a valid date...'
    ///                      TO WS-MESSAGE
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE -1       TO TPROCDTL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                END-IF
    ///            END-IF
    ///
    ///
    ///            IF MIDI OF COTRN2AI IS NOT NUMERIC
    ///                MOVE 'Y'     TO WS-ERR-FLG
    ///                MOVE 'Merchant ID must be Numeric...' TO
    ///                                WS-MESSAGE
    ///                MOVE -1       TO MIDL OF COTRN2AI
    ///                PERFORM SEND-TRNADD-SCREEN
    ///            END-IF
    ///            .
    ///
    ///       *----------------------------------------------------------------*
    ///       *                        ADD-TRANSACTION
    ///       *----------------------------------------------------------------*
    /// ```
    fn validate_input_data_fields(&mut self) -> Result<(), Leave> {
        // ERR-FLG-ON never holds here: every error has sent the screen, and that
        // ended the task.
        if blank(self.s.cotrn2ai.ttypcdi()) {
            self.refuse(b"Type CD can NOT be empty...", Cotrn2ai::set_ttypcdl)?;
        } else if blank(self.s.cotrn2ai.tcatcdi()) {
            self.refuse(b"Category CD can NOT be empty...", Cotrn2ai::set_tcatcdl)?;
        } else if blank(self.s.cotrn2ai.trnsrci()) {
            self.refuse(b"Source can NOT be empty...", Cotrn2ai::set_trnsrcl)?;
        } else if blank(self.s.cotrn2ai.tdesci()) {
            self.refuse(b"Description can NOT be empty...", Cotrn2ai::set_tdescl)?;
        } else if blank(self.s.cotrn2ai.trnamti()) {
            self.refuse(b"Amount can NOT be empty...", Cotrn2ai::set_trnamtl)?;
        } else if blank(self.s.cotrn2ai.torigdti()) {
            self.refuse(b"Orig Date can NOT be empty...", Cotrn2ai::set_torigdtl)?;
        } else if blank(self.s.cotrn2ai.tprocdti()) {
            self.refuse(b"Proc Date can NOT be empty...", Cotrn2ai::set_tprocdtl)?;
        } else if blank(self.s.cotrn2ai.midi()) {
            self.refuse(b"Merchant ID can NOT be empty...", Cotrn2ai::set_midl)?;
        } else if blank(self.s.cotrn2ai.mnamei()) {
            self.refuse(b"Merchant Name can NOT be empty...", Cotrn2ai::set_mnamel)?;
        } else if blank(self.s.cotrn2ai.mcityi()) {
            self.refuse(b"Merchant City can NOT be empty...", Cotrn2ai::set_mcityl)?;
        } else if blank(self.s.cotrn2ai.mzipi()) {
            self.refuse(b"Merchant Zip can NOT be empty...", Cotrn2ai::set_mzipl)?;
        }

        if !numeric(self.s.cotrn2ai.ttypcdi()) {
            self.refuse(b"Type CD must be Numeric...", Cotrn2ai::set_ttypcdl)?;
        } else if !numeric(self.s.cotrn2ai.tcatcdi()) {
            self.refuse(b"Category CD must be Numeric...", Cotrn2ai::set_tcatcdl)?;
        }

        let amount = self.s.cotrn2ai.trnamti();
        let formed = matches!(amount[0], b'-' | b'+')
            && numeric(&amount[1..9])
            && amount[9] == b'.'
            && numeric(&amount[10..12]);
        if !formed {
            self.refuse(
                b"Amount should be in format -99999999.99",
                Cotrn2ai::set_trnamtl,
            )?;
        }
        if !dashed_date(self.s.cotrn2ai.torigdti()) {
            self.refuse(
                b"Orig Date should be in format YYYY-MM-DD",
                Cotrn2ai::set_torigdtl,
            )?;
        }
        if !dashed_date(self.s.cotrn2ai.tprocdti()) {
            self.refuse(
                b"Proc Date should be in format YYYY-MM-DD",
                Cotrn2ai::set_tprocdtl,
            )?;
        }

        let amount = self.amount_typed();
        self.s.ws_variables.edit_ws_tran_amt_e(&amount);
        let shown = self.s.ws_variables.ws_tran_amt_e();
        self.s.cotrn2ai.set_trnamti(shown);

        let date = self.s.cotrn2ai.torigdti().to_vec();
        if !self.date_accepted(&date)? {
            self.refuse(b"Orig Date - Not a valid date...", Cotrn2ai::set_torigdtl)?;
        }
        let date = self.s.cotrn2ai.tprocdti().to_vec();
        if !self.date_accepted(&date)? {
            self.refuse(b"Proc Date - Not a valid date...", Cotrn2ai::set_tprocdtl)?;
        }

        if !numeric(self.s.cotrn2ai.midi()) {
            self.refuse(b"Merchant ID must be Numeric...", Cotrn2ai::set_midl)?;
        }
        Ok(())
    }

    /// `ADD-TRANSACTION` (`cbl/COTRN02C.cbl:442-470`).
    ///
    /// ```text
    ///        ADD-TRANSACTION.
    ///
    ///            MOVE HIGH-VALUES TO TRAN-ID
    ///            PERFORM STARTBR-TRANSACT-FILE
    ///            PERFORM READPREV-TRANSACT-FILE
    ///            PERFORM ENDBR-TRANSACT-FILE
    ///            MOVE TRAN-ID     TO WS-TRAN-ID-N
    ///            ADD 1 TO WS-TRAN-ID-N
    ///            INITIALIZE TRAN-RECORD
    ///            MOVE WS-TRAN-ID-N         TO TRAN-ID
    ///            MOVE TTYPCDI  OF COTRN2AI TO TRAN-TYPE-CD
    ///            MOVE TCATCDI  OF COTRN2AI TO TRAN-CAT-CD
    ///            MOVE TRNSRCI  OF COTRN2AI TO TRAN-SOURCE
    ///            MOVE TDESCI   OF COTRN2AI TO TRAN-DESC
    ///            COMPUTE WS-TRAN-AMT-N = FUNCTION NUMVAL-C(TRNAMTI OF
    ///            COTRN2AI)
    ///            MOVE WS-TRAN-AMT-N TO TRAN-AMT
    ///            MOVE CARDNINI OF COTRN2AI TO TRAN-CARD-NUM
    ///            MOVE MIDI     OF COTRN2AI TO TRAN-MERCHANT-ID
    ///            MOVE MNAMEI   OF COTRN2AI TO TRAN-MERCHANT-NAME
    ///            MOVE MCITYI   OF COTRN2AI TO TRAN-MERCHANT-CITY
    ///            MOVE MZIPI    OF COTRN2AI TO TRAN-MERCHANT-ZIP
    ///            MOVE TORIGDTI OF COTRN2AI TO TRAN-ORIG-TS
    ///            MOVE TPROCDTI OF COTRN2AI TO TRAN-PROC-TS
    ///            PERFORM WRITE-TRANSACT-FILE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      COPY-LAST-TRAN-DATA
    ///       *----------------------------------------------------------------*
    /// ```
    fn add_transaction(&mut self) -> Result<(), Leave> {
        self.s.tran_record.set_tran_id(&[0xFF; 16]);
        self.startbr_transact_file()?;
        self.readprev_transact_file()?;
        self.endbr_transact_file()?;

        let mut id = Field::new(Pic::new(16, 0, false, Usage::Display));
        move_alphanumeric(self.s.tran_record.tran_id(), &mut id);
        let next = id.decimal().add(&literal(1).decimal());
        id.store(&next, Store::TRUNCATE).expect(TRUNCATES);
        self.s.ws_variables.set_ws_tran_id_n(&id);

        let amount = self.amount_typed();
        let (t, i) = (&mut self.s.tran_record, &self.s.cotrn2ai);
        // INITIALIZE leaves the filler at the end as the last READPREV left it.
        t.initialize();
        t.set_tran_id(&id.to_bytes());
        t.set_tran_type_cd(i.ttypcdi());
        let mut category = Field::new(Pic::new(4, 0, false, Usage::Display));
        move_alphanumeric(i.tcatcdi(), &mut category);
        t.set_tran_cat_cd(&category);
        t.set_tran_source(i.trnsrci());
        t.set_tran_desc(i.tdesci());
        t.set_tran_amt(&amount);
        t.set_tran_card_num(i.cardnini());
        let mut merchant = Field::new(Pic::new(9, 0, false, Usage::Display));
        move_alphanumeric(i.midi(), &mut merchant);
        t.set_tran_merchant_id(&merchant);
        t.set_tran_merchant_name(i.mnamei());
        t.set_tran_merchant_city(i.mcityi());
        t.set_tran_merchant_zip(i.mzipi());
        t.set_tran_orig_ts(i.torigdti());
        t.set_tran_proc_ts(i.tprocdti());
        self.write_transact_file()
    }

    /// `COPY-LAST-TRAN-DATA` (`cbl/COTRN02C.cbl:471-499`).
    ///
    /// ```text
    ///        COPY-LAST-TRAN-DATA.
    ///
    ///            PERFORM VALIDATE-INPUT-KEY-FIELDS
    ///
    ///            MOVE HIGH-VALUES TO TRAN-ID
    ///            PERFORM STARTBR-TRANSACT-FILE
    ///            PERFORM READPREV-TRANSACT-FILE
    ///            PERFORM ENDBR-TRANSACT-FILE
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE TRAN-AMT TO WS-TRAN-AMT-E
    ///                MOVE TRAN-TYPE-CD        TO TTYPCDI  OF COTRN2AI
    ///                MOVE TRAN-CAT-CD         TO TCATCDI  OF COTRN2AI
    ///                MOVE TRAN-SOURCE         TO TRNSRCI  OF COTRN2AI
    ///                MOVE WS-TRAN-AMT-E       TO TRNAMTI  OF COTRN2AI
    ///                MOVE TRAN-DESC           TO TDESCI   OF COTRN2AI
    ///                MOVE TRAN-ORIG-TS        TO TORIGDTI OF COTRN2AI
    ///                MOVE TRAN-PROC-TS        TO TPROCDTI OF COTRN2AI
    ///                MOVE TRAN-MERCHANT-ID    TO MIDI     OF COTRN2AI
    ///                MOVE TRAN-MERCHANT-NAME  TO MNAMEI   OF COTRN2AI
    ///                MOVE TRAN-MERCHANT-CITY  TO MCITYI   OF COTRN2AI
    ///                MOVE TRAN-MERCHANT-ZIP   TO MZIPI    OF COTRN2AI
    ///            END-IF
    ///
    ///            PERFORM PROCESS-ENTER-KEY.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn copy_last_tran_data(&mut self) -> Result<(), Leave> {
        self.validate_input_key_fields()?;

        self.s.tran_record.set_tran_id(&[0xFF; 16]);
        self.startbr_transact_file()?;
        self.readprev_transact_file()?;
        self.endbr_transact_file()?;

        if !self.err_flg_on() {
            let (t, i) = (&self.s.tran_record, &mut self.s.cotrn2ai);
            let v = &mut self.s.ws_variables;
            v.move_ws_tran_amt_e(&mut t.tran_amt_stored());
            i.set_ttypcdi(t.tran_type_cd());
            i.set_tcatcdi(&t.tran_cat_cd_stored().bytes);
            i.set_trnsrci(t.tran_source());
            i.set_trnamti(v.ws_tran_amt_e());
            i.set_tdesci(t.tran_desc());
            i.set_torigdti(t.tran_orig_ts());
            i.set_tprocdti(t.tran_proc_ts());
            i.set_midi(&t.tran_merchant_id_stored().bytes);
            i.set_mnamei(t.tran_merchant_name());
            i.set_mcityi(t.tran_merchant_city());
            i.set_mzipi(t.tran_merchant_zip());
        }
        self.process_enter_key()
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COTRN02C.cbl:500-515`).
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
    ///       *                      SEND-TRNADD-SCREEN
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

    /// `SEND-TRNADD-SCREEN` (`cbl/COTRN02C.cbl:516-538`).
    ///
    /// ```text
    ///        SEND-TRNADD-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COTRN2AO
    ///
    ///            EXEC CICS SEND
    ///                      MAP('COTRN2A')
    ///                      MAPSET('COTRN02')
    ///                      FROM(COTRN2AO)
    ///                      ERASE
    ///                      CURSOR
    ///            END-EXEC.
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///       *              LENGTH(LENGTH OF CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-TRNADD-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_trnadd_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let resp = self.cics.send_map(
            b"COTRN2A",
            b"COTRN02",
            self.s.cotrn2ao().as_bytes(),
            &["ERASE", "CURSOR"],
        );
        self.cics.unhandled(resp)?;
        // Sending the screen ends the task.
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `RECEIVE-TRNADD-SCREEN` (`cbl/COTRN02C.cbl:539-551`).
    ///
    /// ```text
    ///        RECEIVE-TRNADD-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COTRN2A')
    ///                      MAPSET('COTRN02')
    ///                      INTO(COTRN2AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_trnadd_screen(&mut self) -> Result<(), Leave> {
        let resp = self
            .cics
            .receive_map(b"COTRN2A", b"COTRN02", self.s.cotrn2ai.as_bytes_mut());
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COTRN02C.cbl:552-575`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COTRN2AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COTRN2AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COTRN2AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COTRN2AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COTRN2AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COTRN2AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-CXACAIX-FILE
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

    /// `READ-CXACAIX-FILE` (`cbl/COTRN02C.cbl:576-608`).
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
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Acct in XREF AIX file...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READ-CCXREF-FILE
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
            resp::NOTFND => self.refuse(b"Account ID NOT found...", Cotrn2ai::set_actidinl),
            _ => {
                self.display_resp();
                self.refuse(
                    b"Unable to lookup Acct in XREF AIX file...",
                    Cotrn2ai::set_actidinl,
                )
            }
        }
    }

    /// `READ-CCXREF-FILE` (`cbl/COTRN02C.cbl:609-641`).
    ///
    /// ```text
    ///        READ-CCXREF-FILE.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-CCXREF-FILE)
    ///                 INTO      (CARD-XREF-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-XREF-RECORD)
    ///                 RIDFLD    (XREF-CARD-NUM)
    ///                 KEYLENGTH (LENGTH OF XREF-CARD-NUM)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Card Number NOT found...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO CARDNINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Card # in XREF file...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO CARDNINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    STARTBR-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn read_ccxref_file(&mut self) -> Result<(), Leave> {
        let ridfld = self.s.card_xref_record.xref_card_num().to_vec();
        let resp = self.cics.read(
            self.s.ws_variables.ws_ccxref_file(),
            &ridfld,
            self.s.card_xref_record.as_bytes_mut(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => Ok(()),
            resp::NOTFND => self.refuse(b"Card Number NOT found...", Cotrn2ai::set_cardninl),
            _ => {
                self.display_resp();
                self.refuse(
                    b"Unable to lookup Card # in XREF file...",
                    Cotrn2ai::set_cardninl,
                )
            }
        }
    }

    /// `STARTBR-TRANSACT-FILE` (`cbl/COTRN02C.cbl:642-672`).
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
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup Transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    READPREV-TRANSACT-FILE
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
            resp::NOTFND => self.refuse(b"Transaction ID NOT found...", Cotrn2ai::set_actidinl),
            _ => {
                self.display_resp();
                self.refuse(b"Unable to lookup Transaction...", Cotrn2ai::set_actidinl)
            }
        }
    }

    /// `READPREV-TRANSACT-FILE` (`cbl/COTRN02C.cbl:673-701`).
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
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    ENDBR-TRANSACT-FILE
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
                self.refuse(b"Unable to lookup Transaction...", Cotrn2ai::set_actidinl)
            }
        }
    }

    /// `ENDBR-TRANSACT-FILE` (`cbl/COTRN02C.cbl:702-710`).
    ///
    /// ```text
    ///        ENDBR-TRANSACT-FILE.
    ///
    ///            EXEC CICS ENDBR
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    WRITE-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn endbr_transact_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.endbr(self.s.ws_variables.ws_transact_file());
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `WRITE-TRANSACT-FILE` (`cbl/COTRN02C.cbl:711-753`).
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
    ///                    MOVE DFHGREEN           TO ERRMSGC  OF COTRN2AO
    ///                    STRING 'Transaction added successfully. '
    ///                                                DELIMITED BY SIZE
    ///                      ' Your Tran ID is ' DELIMITED BY SIZE
    ///                           TRAN-ID  DELIMITED BY SPACE
    ///                           '.' DELIMITED BY SIZE
    ///                      INTO WS-MESSAGE
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN DFHRESP(DUPKEY)
    ///                WHEN DFHRESP(DUPREC)
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Tran ID already exist...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to Add Transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO ACTIDINL OF COTRN2AI
    ///                    PERFORM SEND-TRNADD-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    CLEAR-CURRENT-SCREEN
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
                    b"Transaction added successfully. ",
                    b" Your Tran ID is ",
                    before_space(self.s.tran_record.tran_id()),
                    b".",
                ];
                string_into(&mut message, &sources);
                self.message(&message);
                self.send_trnadd_screen()
            }
            resp::DUPKEY | resp::DUPREC => {
                self.refuse(b"Tran ID already exist...", Cotrn2ai::set_actidinl)
            }
            _ => {
                self.display_resp();
                self.refuse(b"Unable to Add Transaction...", Cotrn2ai::set_actidinl)
            }
        }
    }

    /// `CLEAR-CURRENT-SCREEN` (`cbl/COTRN02C.cbl:754-761`).
    ///
    /// ```text
    ///        CLEAR-CURRENT-SCREEN.
    ///
    ///            PERFORM INITIALIZE-ALL-FIELDS.
    ///            PERFORM SEND-TRNADD-SCREEN.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                    INITIALIZE-ALL-FIELDS
    ///       *----------------------------------------------------------------*
    /// ```
    fn clear_current_screen(&mut self) -> Result<(), Leave> {
        self.initialize_all_fields()?;
        self.send_trnadd_screen()
    }

    /// `INITIALIZE-ALL-FIELDS` (`cbl/COTRN02C.cbl:762-783`).
    ///
    /// ```text
    ///        INITIALIZE-ALL-FIELDS.
    ///
    ///            MOVE -1              TO ACTIDINL OF COTRN2AI
    ///            MOVE SPACES          TO ACTIDINI OF COTRN2AI
    ///                                    CARDNINI OF COTRN2AI
    ///                                    TTYPCDI  OF COTRN2AI
    ///                                    TCATCDI  OF COTRN2AI
    ///                                    TRNSRCI  OF COTRN2AI
    ///                                    TRNAMTI  OF COTRN2AI
    ///                                    TDESCI   OF COTRN2AI
    ///                                    TORIGDTI OF COTRN2AI
    ///                                    TPROCDTI OF COTRN2AI
    ///                                    MIDI     OF COTRN2AI
    ///                                    MNAMEI   OF COTRN2AI
    ///                                    MCITYI   OF COTRN2AI
    ///                                    MZIPI    OF COTRN2AI
    ///                                    CONFIRMI OF COTRN2AI
    ///                                    WS-MESSAGE.
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:34 CDT
    ///       *
    /// ```
    fn initialize_all_fields(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.cotrn2ai;
        i.set_actidinl(&literal(-1));
        i.set_actidini(b" ");
        i.set_cardnini(b" ");
        i.set_ttypcdi(b" ");
        i.set_tcatcdi(b" ");
        i.set_trnsrci(b" ");
        i.set_trnamti(b" ");
        i.set_tdesci(b" ");
        i.set_torigdti(b" ");
        i.set_tprocdti(b" ");
        i.set_midi(b" ");
        i.set_mnamei(b" ");
        i.set_mcityi(b" ");
        i.set_mzipi(b" ");
        i.set_confirmi(b" ");
        self.message(b" ");
        Ok(())
    }
}
