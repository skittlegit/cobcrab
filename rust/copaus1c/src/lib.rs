//! COPAUS1C, an online (CICS) program, ported to Rust from
//! `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! One card authorization that waits to be settled, on a screen of its own:
//! transaction CPVD. PF5 marks it as a fraud or takes the mark off, PF8 shows the
//! next. It is in CardDemo's IMS database (PAUTDTL1, under its account's PAUTSUM0);
//! COPAUS2C, to which it LINKs, keeps the frauds in a Db2 table.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - PF5 marks whatever record the program holds. If the authorization is not
//!   there any more, it is an empty one: COPAUS2C puts that in Db2, and only
//!   the REPL that follows fails;
//! - after a LINK that did not mark it, the screen shows the mark all the same;
//! - an authorization that is not found shows as one: blanks, zeros, and
//!   `0.00` declined with `9999-ERROR`. No message says so;
//! - PF8 on an authorization that is gone shows the first one of its account:
//!   the GNP that did not find it stays on the account. If there is none,
//!   `Already at the last Authorization...` on the screen as it was;
//! - a DL/I call after an error the program puts on the screen still
//!   happens: without a PSB it ends the task, abend DHTH;
//! - a key it does not know reads the authorization again, and says that the
//!   key is not valid over what the read said.

pub mod generated;

use cobol_cics::{resp, Ssa, Status};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{blank, digits, literal, string_into};
use cobol_record::Spec;
use generated::records::copau1ao::Copau1ao;
use generated::records::pending_auth_details::SPECS as DETAILS;
use generated::storage::Storage;

/// Colours of the screen.
const DFHRED: &[u8] = b"2";
const DFHGREEN: &[u8] = b"4";

/// STATUS-OK.
fn ok(status: Status) -> bool {
    matches!(&status, b"  " | b"FW")
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COPAUS1C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:156`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        // MAIN-PARA ends with RETURN: control never falls through it.
        self.main_para()
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Copau1ao)) {
        let mut view = self.s.copau1ao();
        change(&mut view);
        self.s.set_copau1ao(&view);
    }

    /// `MOVE ... TO WS-MESSAGE`.
    fn message(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_message(text);
    }

    /// DIBSTAT into IMS-RETURN-CODE.
    fn returned(&mut self, status: Status) -> Status {
        self.s.ws_ims_variables.set_ims_return_code(&status);
        status
    }

    /// The message of a DL/I status the program does not expect, on the screen;
    /// what the message was longer than it is left.
    fn dli_error(&mut self, text: &[u8]) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_err_flg(b"Y");
        let status = self.s.ws_ims_variables.ims_return_code();
        let mut message = self.s.ws_variables.ws_message().to_vec();
        string_into(&mut message, &[text, status]);
        self.message(&message);
        self.send_authview_screen()
    }

    /// What a GU or GNP says of the authorizations left.
    fn read(&mut self, status: Status, error: &[u8]) -> Result<(), Leave> {
        match &self.returned(status) {
            b"  " | b"FW" => self.s.ws_variables.set_ws_auths_eof(b"N"),
            b"GE" | b"GB" => self.s.ws_variables.set_ws_auths_eof(b"Y"),
            _ => self.dli_error(error)?,
        }
        Ok(())
    }

    /// The authorization the commarea names, into the program's keys.
    fn select(&mut self) {
        let c = &self.s.carddemo_commarea;
        let v = &mut self.s.ws_variables;
        v.move_ws_acct_id(&mut c.cdemo_acct_id_stored());
        v.set_ws_auth_key(c.cdemo_cpvd_pau_selected());
    }

    /// A PSB that is scheduled is freed.
    fn release_psb(&mut self) -> Result<(), Leave> {
        if self.s.ws_ims_variables.ws_ims_psb_schd_flg() == b"Y" {
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"N");
            self.take_syncpoint()?;
        }
        Ok(())
    }

    /// `PA-FRAUD-CONFIRMED`, `PA-FRAUD-REMOVED`.
    fn fraud(&self) -> (bool, bool) {
        let mark = self.s.pending_auth_details.pa_auth_fraud();
        (mark == b"F", mark == b"R")
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:157-206`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF     TO TRUE
    ///            SET SEND-ERASE-YES  TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COPAU1AO
    ///
    ///            IF EIBCALEN = 0
    ///                INITIALIZE CARDDEMO-COMMAREA
    ///
    ///                MOVE WS-PGM-AUTH-SMRY        TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                MOVE SPACES                  TO CDEMO-CPVD-FRAUD-DATA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    PERFORM PROCESS-ENTER-KEY
    ///
    ///                    PERFORM SEND-AUTHVIEW-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-AUTHVIEW-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                            PERFORM SEND-AUTHVIEW-SCREEN
    ///                        WHEN DFHPF3
    ///                            MOVE WS-PGM-AUTH-SMRY     TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF5
    ///                            PERFORM MARK-AUTH-FRAUD
    ///                            PERFORM SEND-AUTHVIEW-SCREEN
    ///                        WHEN DFHPF8
    ///                            PERFORM PROCESS-PF8-KEY
    ///                            PERFORM SEND-AUTHVIEW-SCREEN
    ///                        WHEN OTHER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///
    ///                            MOVE CCDA-MSG-INVALID-KEY TO WS-MESSAGE
    ///                            PERFORM SEND-AUTHVIEW-SCREEN
    ///                    END-EVALUATE
    ///                END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-CICS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC
    ///            .
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.set_ws_err_flg(b"N");
        v.set_ws_send_erase_flg(b"Y");
        v.set_ws_message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        let smry = self.s.ws_variables.ws_pgm_auth_smry();
        let c = &mut self.s.carddemo_commarea;
        if self.cics.eib.calen() == 0 {
            c.initialize();
            c.set_cdemo_to_program(smry);
            self.return_to_prev_screen()?;
        } else {
            c.set_carddemo_commarea(&self.commarea);
            c.set_cdemo_cpvd_fraud_data(b" ");
            if c.cdemo_pgm_context_stored().whole() != 1 {
                c.set_cdemo_pgm_context(&literal(1));
                self.process_enter_key()?;
            } else {
                self.receive_authview_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        let smry = self.s.ws_variables.ws_pgm_auth_smry();
                        self.s.carddemo_commarea.set_cdemo_to_program(smry);
                        self.return_to_prev_screen()?;
                    }
                    "PF5" => self.mark_auth_fraud()?,
                    "PF8" => self.process_pf8_key()?,
                    _ => {
                        self.process_enter_key()?;
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key();
                        self.s.ws_variables.set_ws_message(invalid);
                    }
                }
            }
            self.send_authview_screen()?;
        }
        self.cics.return_(
            Some(self.s.ws_variables.ws_cics_tranid()),
            self.s.carddemo_commarea.as_bytes(),
        )?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:208-228`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            MOVE LOW-VALUES          TO COPAU1AO
    ///            IF CDEMO-ACCT-ID IS NUMERIC AND
    ///               CDEMO-CPVD-PAU-SELECTED NOT = SPACES AND LOW-VALUES
    ///               MOVE CDEMO-ACCT-ID            TO WS-ACCT-ID
    ///               MOVE CDEMO-CPVD-PAU-SELECTED
    ///                                             TO WS-AUTH-KEY
    ///               PERFORM READ-AUTH-RECORD
    ///
    ///               IF IMS-PSB-SCHD
    ///                  SET IMS-PSB-NOT-SCHD      TO TRUE
    ///                  PERFORM TAKE-SYNCPOINT
    ///               END-IF
    ///
    ///            ELSE
    ///               SET ERR-FLG-ON                TO TRUE
    ///            END-IF
    ///
    ///            PERFORM POPULATE-AUTH-DETAILS
    ///            .
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        self.out(|o| o.as_bytes_mut().fill(0));
        let c = &self.s.carddemo_commarea;
        let account = c.cdemo_acct_id_stored().bytes;
        if account.iter().all(u8::is_ascii_digit) && !blank(c.cdemo_cpvd_pau_selected()) {
            self.select();
            self.read_auth_record()?;
            self.release_psb()?;
        } else {
            self.s.ws_variables.set_ws_err_flg(b"Y");
        }
        self.populate_auth_details()
    }

    /// `MARK-AUTH-FRAUD` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:230-266`).
    ///
    /// ```text
    ///        MARK-AUTH-FRAUD.
    ///            MOVE CDEMO-ACCT-ID            TO WS-ACCT-ID
    ///            MOVE CDEMO-CPVD-PAU-SELECTED  TO WS-AUTH-KEY
    ///
    ///            PERFORM READ-AUTH-RECORD
    ///
    ///            IF PA-FRAUD-CONFIRMED
    ///               SET PA-FRAUD-REMOVED          TO TRUE
    ///               SET WS-REMOVE-FRAUD           TO TRUE
    ///            ELSE
    ///               SET PA-FRAUD-CONFIRMED        TO TRUE
    ///               SET WS-REPORT-FRAUD           TO TRUE
    ///            END-IF
    ///
    ///            MOVE PENDING-AUTH-DETAILS        TO WS-FRAUD-AUTH-RECORD
    ///            MOVE CDEMO-ACCT-ID               TO WS-FRD-ACCT-ID
    ///            MOVE CDEMO-CUST-ID               TO WS-FRD-CUST-ID
    ///
    ///            EXEC CICS LINK
    ///                 PROGRAM(WS-PGM-AUTH-FRAUD)
    ///                 COMMAREA(WS-FRAUD-DATA)
    ///                 NOHANDLE
    ///            END-EXEC
    ///            IF EIBRESP = DFHRESP(NORMAL)
    ///               IF WS-FRD-UPDT-SUCCESS
    ///                  PERFORM UPDATE-AUTH-DETAILS
    ///               ELSE
    ///                  MOVE WS-FRD-ACT-MSG     TO WS-MESSAGE
    ///                  PERFORM ROLL-BACK
    ///               END-IF
    ///            ELSE
    ///               PERFORM ROLL-BACK
    ///            END-IF
    ///
    ///            MOVE PA-AUTHORIZATION-KEY     TO CDEMO-CPVD-PAU-SELECTED
    ///            PERFORM POPULATE-AUTH-DETAILS
    ///            .
    /// ```
    fn mark_auth_fraud(&mut self) -> Result<(), Leave> {
        self.select();
        self.read_auth_record()?;
        let (confirmed, _) = self.fraud();
        let mark = if confirmed { b"R" } else { b"F" };
        let d = &mut self.s.pending_auth_details;
        d.set_pa_auth_fraud(mark);
        let c = &self.s.carddemo_commarea;
        let f = &mut self.s.ws_fraud_data;
        f.set_ws_frd_action(mark);
        f.set_ws_fraud_auth_record(d.as_bytes());
        f.move_ws_frd_acct_id(&mut c.cdemo_acct_id_stored());
        f.move_ws_frd_cust_id(&mut c.cdemo_cust_id_stored());
        let program = self.s.ws_variables.ws_pgm_auth_fraud();
        let resp = self.cics.link(program, f.as_bytes_mut())?;
        if resp != resp::NORMAL {
            self.roll_back()?;
        } else if f.ws_frd_update_status() == b"S" {
            self.update_auth_details()?;
        } else {
            self.s.ws_variables.set_ws_message(f.ws_frd_act_msg());
            self.roll_back()?;
        }
        let key = self.s.pending_auth_details.pa_authorization_key();
        self.s.carddemo_commarea.set_cdemo_cpvd_pau_selected(key);
        self.populate_auth_details()
    }

    /// `PROCESS-PF8-KEY` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:268-289`).
    ///
    /// ```text
    ///        PROCESS-PF8-KEY.
    ///
    ///            MOVE CDEMO-ACCT-ID            TO WS-ACCT-ID
    ///            MOVE CDEMO-CPVD-PAU-SELECTED  TO WS-AUTH-KEY
    ///
    ///            PERFORM READ-AUTH-RECORD
    ///            PERFORM READ-NEXT-AUTH-RECORD
    ///
    ///            IF IMS-PSB-SCHD
    ///               SET IMS-PSB-NOT-SCHD      TO TRUE
    ///               PERFORM TAKE-SYNCPOINT
    ///            END-IF
    ///
    ///            IF AUTHS-EOF
    ///               SET SEND-ERASE-NO          TO TRUE
    ///               MOVE 'Already at the last Authorization...'
    ///                                          TO WS-MESSAGE
    ///            ELSE
    ///               MOVE PA-AUTHORIZATION-KEY  TO CDEMO-CPVD-PAU-SELECTED
    ///               PERFORM POPULATE-AUTH-DETAILS
    ///            END-IF
    ///            .
    /// ```
    fn process_pf8_key(&mut self) -> Result<(), Leave> {
        self.select();
        self.read_auth_record()?;
        self.read_next_auth_record()?;
        self.release_psb()?;
        if self.s.ws_variables.ws_auths_eof() == b"Y" {
            self.s.ws_variables.set_ws_send_erase_flg(b"N");
            self.message(b"Already at the last Authorization...");
            return Ok(());
        }
        let key = self.s.pending_auth_details.pa_authorization_key();
        self.s.carddemo_commarea.set_cdemo_cpvd_pau_selected(key);
        self.populate_auth_details()
    }

    /// `POPULATE-AUTH-DETAILS` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:291-358`).
    ///
    /// ```text
    ///        POPULATE-AUTH-DETAILS.
    ///
    ///
    ///            IF ERR-FLG-OFF
    ///                MOVE PA-CARD-NUM               TO CARDNUMO
    ///
    ///                MOVE PA-AUTH-ORIG-DATE(1:2)    TO WS-CURDATE-YY
    ///                MOVE PA-AUTH-ORIG-DATE(3:2)    TO WS-CURDATE-MM
    ///                MOVE PA-AUTH-ORIG-DATE(5:2)    TO WS-CURDATE-DD
    ///                MOVE WS-CURDATE-MM-DD-YY       TO WS-AUTH-DATE
    ///                MOVE WS-AUTH-DATE              TO AUTHDTO
    ///
    ///                MOVE PA-AUTH-ORIG-TIME(1:2)    TO WS-AUTH-TIME(1:2)
    ///                MOVE PA-AUTH-ORIG-TIME(3:2)    TO WS-AUTH-TIME(4:2)
    ///                MOVE PA-AUTH-ORIG-TIME(5:2)    TO WS-AUTH-TIME(7:2)
    ///                MOVE WS-AUTH-TIME              TO AUTHTMO
    ///
    ///                MOVE PA-APPROVED-AMT           TO WS-AUTH-AMT
    ///                MOVE WS-AUTH-AMT               TO AUTHAMTO
    ///
    ///                IF PA-AUTH-RESP-CODE = '00'
    ///                   MOVE 'A'                    TO AUTHRSPO
    ///                   MOVE DFHGREEN               TO AUTHRSPC
    ///                ELSE
    ///                   MOVE 'D'                    TO AUTHRSPO
    ///                   MOVE DFHRED                 TO AUTHRSPC
    ///                END-IF
    ///
    ///                SEARCH ALL WS-DECLINE-REASON-TAB
    ///                    AT END
    ///                         MOVE '9999'                     TO AUTHRSNO
    ///                         MOVE '-'                        TO AUTHRSNO(5:1)
    ///                         MOVE 'ERROR'                    TO AUTHRSNO(6:)
    ///                    WHEN DECL-CODE(WS-DECL-RSN-IDX) = PA-AUTH-RESP-REASON
    ///                         MOVE PA-AUTH-RESP-REASON        TO AUTHRSNO
    ///                         MOVE '-'                        TO AUTHRSNO(5:1)
    ///                         MOVE DECL-DESC(WS-DECL-RSN-IDX) TO AUTHRSNO(6:)
    ///                END-SEARCH
    ///
    ///
    ///                MOVE PA-PROCESSING-CODE        TO AUTHCDO
    ///                MOVE PA-POS-ENTRY-MODE         TO POSEMDO
    ///                MOVE PA-MESSAGE-SOURCE         TO AUTHSRCO
    ///                MOVE PA-MERCHANT-CATAGORY-CODE TO MCCCDO
    ///
    ///                MOVE PA-CARD-EXPIRY-DATE(1:2)  TO CRDEXPO(1:2)
    ///                MOVE '/'                       TO CRDEXPO(3:1)
    ///                MOVE PA-CARD-EXPIRY-DATE(3:2)  TO CRDEXPO(4:2)
    ///
    ///                MOVE PA-AUTH-TYPE              TO AUTHTYPO
    ///                MOVE PA-TRANSACTION-ID         TO TRNIDO
    ///                MOVE PA-MATCH-STATUS           TO AUTHMTCO
    ///
    ///                IF PA-FRAUD-CONFIRMED OR PA-FRAUD-REMOVED
    ///                   MOVE PA-AUTH-FRAUD          TO AUTHFRDO(1:1)
    ///                   MOVE '-'                    TO AUTHFRDO(2:1)
    ///                   MOVE PA-FRAUD-RPT-DATE      TO AUTHFRDO(3:)
    ///                ELSE
    ///                   MOVE '-'                    TO AUTHFRDO
    ///                END-IF
    ///
    ///                MOVE PA-MERCHANT-NAME          TO MERNAMEO
    ///                MOVE PA-MERCHANT-ID            TO MERIDO
    ///                MOVE PA-MERCHANT-CITY          TO MERCITYO
    ///                MOVE PA-MERCHANT-STATE         TO MERSTO
    ///                MOVE PA-MERCHANT-ZIP           TO MERZIPO
    ///            END-IF
    ///            .
    /// ```
    fn populate_auth_details(&mut self) -> Result<(), Leave> {
        if self.s.ws_variables.ws_err_flg() != b"N" {
            return Ok(());
        }
        let (confirmed, removed) = self.fraud();
        let mut o = self.s.copau1ao();
        let d = &self.s.pending_auth_details;
        let v = &mut self.s.ws_variables;
        let dt = &mut self.s.ws_date_time;
        o.set_cardnumo(d.pa_card_num());
        let date = d.pa_auth_orig_date();
        dt.set_ws_curdate_yy(&digits(&date[0..2], 2));
        dt.set_ws_curdate_mm(&digits(&date[2..4], 2));
        dt.set_ws_curdate_dd(&digits(&date[4..6], 2));
        v.set_ws_auth_date(dt.ws_curdate_mm_dd_yy());
        o.set_authdto(v.ws_auth_date());
        let time = d.pa_auth_orig_time();
        let mut shown = v.ws_auth_time().to_vec();
        shown[0..2].copy_from_slice(&time[0..2]);
        shown[3..5].copy_from_slice(&time[2..4]);
        shown[6..8].copy_from_slice(&time[4..6]);
        v.set_ws_auth_time(&shown);
        o.set_authtmo(v.ws_auth_time());
        let amount = DETAILS.iter().find(|s: &&Spec| s.name == "PA-APPROVED-AMT");
        let amount = amount.expect("an item of the segment");
        v.move_ws_auth_amt(&mut cobol_record::unpacked(d.as_bytes(), amount));
        o.set_authamto(v.ws_auth_amt());
        let approved = d.pa_auth_resp_code() == b"00";
        o.set_authrspo(if approved { b"A" } else { b"D" });
        o.set_authrspc(if approved { DFHGREEN } else { DFHRED });
        let table = &self.s.ws_tables;
        let reason = d.pa_auth_resp_reason();
        let found = (1..=10).find(|&n| table.decl_code(n) == reason);
        let (code, text): (&[u8], &[u8]) = match found {
            Some(n) => (reason, table.decl_desc(n)),
            None => (b"9999", b"ERROR"),
        };
        o.set_authrsno(&[code, b"-", text].concat());
        o.set_authcdo(&d.pa_processing_code_stored().bytes);
        o.set_posemdo(&d.pa_pos_entry_mode_stored().bytes);
        o.set_authsrco(d.pa_message_source());
        o.set_mcccdo(d.pa_merchant_catagory_code());
        let expiry = d.pa_card_expiry_date();
        o.set_crdexpo(&[&expiry[0..2], b"/", &expiry[2..4]].concat());
        o.set_authtypo(d.pa_auth_type());
        o.set_trnido(d.pa_transaction_id());
        o.set_authmtco(d.pa_match_status());
        if confirmed || removed {
            o.set_authfrdo(&[d.pa_auth_fraud(), b"-", d.pa_fraud_rpt_date()].concat());
        } else {
            o.set_authfrdo(b"-");
        }
        o.set_mernameo(d.pa_merchant_name());
        o.set_merido(d.pa_merchant_id());
        o.set_mercityo(d.pa_merchant_city());
        o.set_mersto(d.pa_merchant_state());
        o.set_merzipo(d.pa_merchant_zip());
        self.s.set_copau1ao(&o);
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:360-370`).
    ///
    /// ```text
    ///        RETURN-TO-PREV-SCREEN.
    ///
    ///            MOVE WS-CICS-TRANID TO CDEMO-FROM-TRANID
    ///            MOVE WS-PGM-AUTH-DTL TO CDEMO-FROM-PROGRAM
    ///            MOVE ZEROS          TO CDEMO-PGM-CONTEXT
    ///            SET CDEMO-PGM-ENTER TO TRUE
    ///
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                COMMAREA(CARDDEMO-COMMAREA)
    ///            END-EXEC.
    /// ```
    fn return_to_prev_screen(&mut self) -> Result<(), Leave> {
        let v = &self.s.ws_variables;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(v.ws_cics_tranid());
        c.set_cdemo_from_program(v.ws_pgm_auth_dtl());
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-AUTHVIEW-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:373-396`).
    ///
    /// ```text
    ///        SEND-AUTHVIEW-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COPAU1AO
    ///            MOVE -1       TO CARDNUML
    ///
    ///            IF SEND-ERASE-YES
    ///               EXEC CICS SEND
    ///                      MAP('COPAU1A')
    ///                      MAPSET('COPAU01')
    ///                      FROM(COPAU1AO)
    ///                      ERASE
    ///                      CURSOR
    ///               END-EXEC
    ///            ELSE
    ///               EXEC CICS SEND
    ///                      MAP('COPAU1A')
    ///                      MAPSET('COPAU01')
    ///                      FROM(COPAU1AO)
    ///                      CURSOR
    ///               END-EXEC
    ///            END-IF
    ///            .
    /// ```
    fn send_authview_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        self.s.copau1ai.set_cardnuml(&literal(-1));
        let from = self.s.copau1ao();
        let flags: &[&str] = match self.s.ws_variables.ws_send_erase_flg() {
            b"Y" => &["ERASE", "CURSOR"],
            _ => &["CURSOR"],
        };
        let resp = self
            .cics
            .send_map(b"COPAU1A", b"COPAU01", from.as_bytes(), flags);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-AUTHVIEW-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:398-406`).
    ///
    /// ```text
    ///        RECEIVE-AUTHVIEW-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COPAU1A')
    ///                      MAPSET('COPAU01')
    ///                      INTO(COPAU1AI)
    ///                      NOHANDLE
    ///            END-EXEC
    ///            .
    /// ```
    fn receive_authview_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.copau1ai.as_bytes_mut();
        self.cics.receive_map(b"COPAU1A", b"COPAU01", into);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:409-429`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COPAU1AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COPAU1AO
    ///            MOVE WS-CICS-TRANID         TO TRNNAMEO OF COPAU1AO
    ///            MOVE WS-PGM-AUTH-DTL        TO PGMNAMEO OF COPAU1AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COPAU1AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COPAU1AO
    ///            .
    /// ```
    fn populate_header_info(&mut self) -> Result<(), Leave> {
        let now = self.cics.current_date();
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_curdate_data(&now);
        dt.move_ws_curdate_mm(&mut dt.ws_curdate_month_stored());
        dt.move_ws_curdate_dd(&mut dt.ws_curdate_day_stored());
        dt.set_ws_curdate_yy(&digits(&now[2..4], 2));
        dt.move_ws_curtime_hh(&mut dt.ws_curtime_hours_stored());
        dt.move_ws_curtime_mm(&mut dt.ws_curtime_minute_stored());
        dt.move_ws_curtime_ss(&mut dt.ws_curtime_second_stored());
        let mut view = self.s.copau1ao();
        view.set_title01o(self.s.ccda_screen_title.ccda_title01());
        view.set_title02o(self.s.ccda_screen_title.ccda_title02());
        view.set_trnnameo(self.s.ws_variables.ws_cics_tranid());
        view.set_pgmnameo(self.s.ws_variables.ws_pgm_auth_dtl());
        view.set_curdateo(self.s.ws_date_time.ws_curdate_mm_dd_yy());
        view.set_curtimeo(self.s.ws_date_time.ws_curtime_hh_mm_ss());
        self.s.set_copau1ao(&view);
        Ok(())
    }

    /// `READ-AUTH-RECORD` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:431-491`).
    ///
    /// ```text
    ///        READ-AUTH-RECORD.
    ///
    ///            PERFORM SCHEDULE-PSB
    ///
    ///
    ///            MOVE WS-ACCT-ID                TO PA-ACCT-ID
    ///            MOVE WS-AUTH-KEY               TO PA-AUTHORIZATION-KEY
    ///
    ///            EXEC DLI GU USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTSUM0)
    ///                INTO (PENDING-AUTH-SUMMARY)
    ///                WHERE (ACCNTID = PA-ACCT-ID)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET AUTHS-NOT-EOF              TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                WHEN END-OF-DB
    ///                   SET AUTHS-EOF                  TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while reading Auth Summary: Code:'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   PERFORM SEND-AUTHVIEW-SCREEN
    ///            END-EVALUATE
    ///
    ///            IF AUTHS-NOT-EOF
    ///               EXEC DLI GNP USING PCB(PAUT-PCB-NUM)
    ///                   SEGMENT (PAUTDTL1)
    ///                   INTO (PENDING-AUTH-DETAILS)
    ///                   WHERE (PAUT9CTS = PA-AUTHORIZATION-KEY)
    ///               END-EXEC
    ///
    ///               MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///               EVALUATE TRUE
    ///                   WHEN STATUS-OK
    ///                      SET AUTHS-NOT-EOF              TO TRUE
    ///                   WHEN SEGMENT-NOT-FOUND
    ///                   WHEN END-OF-DB
    ///                      SET AUTHS-EOF                  TO TRUE
    ///                   WHEN OTHER
    ///                      MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                      STRING
    ///                      ' System error while reading Auth Details: Code:'
    ///                      IMS-RETURN-CODE
    ///                      DELIMITED BY SIZE
    ///                      INTO WS-MESSAGE
    ///                      END-STRING
    ///                      PERFORM SEND-AUTHVIEW-SCREEN
    ///               END-EVALUATE
    ///            END-IF
    ///
    ///            .
    /// ```
    fn read_auth_record(&mut self) -> Result<(), Leave> {
        self.schedule_psb()?;
        let account = self.s.ws_variables.ws_acct_id_stored().packed(6);
        let key = self.s.ws_variables.ws_auth_key().to_vec();
        self.s.pending_auth_details.set_pa_authorization_key(&key);
        let p = &mut self.s.pending_auth_summary;
        p.as_bytes_mut()[..6].copy_from_slice(&account); // PA-ACCT-ID
        let path = Ssa::of("PAUTSUM0", &account);
        let status = self.cics.dli("GU", 1, &[path], p.as_bytes_mut())?;
        self.read(status, b" System error while reading Auth Summary: Code:")?;
        if self.s.ws_variables.ws_auths_eof() == b"N" {
            let path = Ssa::of("PAUTDTL1", &key);
            let into = self.s.pending_auth_details.as_bytes_mut();
            let status = self.cics.dli("GNP", 1, &[path], into)?;
            self.read(status, b" System error while reading Auth Details: Code:")?;
        }
        Ok(())
    }

    /// `READ-NEXT-AUTH-RECORD` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:493-518`).
    ///
    /// ```text
    ///        READ-NEXT-AUTH-RECORD.
    ///
    ///            EXEC DLI GNP USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTDTL1)
    ///                INTO (PENDING-AUTH-DETAILS)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET AUTHS-NOT-EOF              TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                WHEN END-OF-DB
    ///                   SET AUTHS-EOF                  TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while reading next Auth: Code:'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   PERFORM SEND-AUTHVIEW-SCREEN
    ///            END-EVALUATE
    ///            .
    /// ```
    fn read_next_auth_record(&mut self) -> Result<(), Leave> {
        let into = self.s.pending_auth_details.as_bytes_mut();
        let path = Ssa::all("PAUTDTL1");
        let status = self.cics.dli("GNP", 1, &[path], into)?;
        self.read(status, b" System error while reading next Auth: Code:")
    }

    /// `UPDATE-AUTH-DETAILS` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:520-556`).
    ///
    /// ```text
    ///        UPDATE-AUTH-DETAILS.
    ///
    ///            MOVE WS-FRAUD-AUTH-RECORD           TO PENDING-AUTH-DETAILS
    ///            DISPLAY 'RPT DT: ' PA-FRAUD-RPT-DATE
    ///
    ///            EXEC DLI REPL USING PCB(PAUT-PCB-NUM)
    ///                 SEGMENT (PAUTDTL1)
    ///                 FROM (PENDING-AUTH-DETAILS)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                        TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   PERFORM TAKE-SYNCPOINT
    ///                   IF PA-FRAUD-REMOVED
    ///                      MOVE 'AUTH FRAUD REMOVED...'   TO WS-MESSAGE
    ///                   ELSE
    ///                      MOVE 'AUTH MARKED FRAUD...'    TO WS-MESSAGE
    ///                   END-IF
    ///                WHEN OTHER
    ///                   PERFORM ROLL-BACK
    ///
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while FRAUD Tagging, ROLLBACK||'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   PERFORM SEND-AUTHVIEW-SCREEN
    ///            END-EVALUATE
    ///            .
    ///
    ///       *****************************************************************
    ///       * TAKE SYNCPOINT                                                *
    ///       *****************************************************************
    /// ```
    fn update_auth_details(&mut self) -> Result<(), Leave> {
        let d = &mut self.s.pending_auth_details;
        d.set_pending_auth_details(self.s.ws_fraud_data.ws_fraud_auth_record());
        self.cics.display(&[b"RPT DT: ", d.pa_fraud_rpt_date()]);
        let path = Ssa::all("PAUTDTL1");
        let status = self.cics.dli("REPL", 1, &[path], d.as_bytes_mut())?;
        if ok(self.returned(status)) {
            self.take_syncpoint()?;
            let (_, removed) = self.fraud();
            self.message(if removed {
                b"AUTH FRAUD REMOVED..."
            } else {
                b"AUTH MARKED FRAUD..."
            });
            return Ok(());
        }
        self.roll_back()?;
        self.dli_error(b" System error while FRAUD Tagging, ROLLBACK||")
    }

    /// `TAKE-SYNCPOINT` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:557-564`).
    ///
    /// ```text
    ///        TAKE-SYNCPOINT.
    ///            EXEC CICS SYNCPOINT
    ///            END-EXEC
    ///            .
    ///
    ///       *****************************************************************
    ///       * ROLLBACK THE DB CHANGES                                       *
    ///       *****************************************************************
    /// ```
    fn take_syncpoint(&mut self) -> Result<(), Leave> {
        let resp = self.cics.syncpoint(false);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `ROLL-BACK` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:565-573`).
    ///
    /// ```text
    ///        ROLL-BACK.
    ///            EXEC CICS
    ///               SYNCPOINT ROLLBACK
    ///            END-EXEC
    ///            .
    ///
    ///       *****************************************************************
    ///       * SCHEDULE PSB                                                  *
    ///       *****************************************************************
    /// ```
    fn roll_back(&mut self) -> Result<(), Leave> {
        let resp = self.cics.syncpoint(true);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `SCHEDULE-PSB` (`app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:574-603`).
    ///
    /// ```text
    ///        SCHEDULE-PSB.
    ///            EXEC DLI SCHD
    ///                 PSB((PSB-NAME))
    ///                 NODHABEND
    ///            END-EXEC
    ///            MOVE DIBSTAT        TO IMS-RETURN-CODE
    ///            IF PSB-SCHEDULED-MORE-THAN-ONCE
    ///               EXEC DLI TERM
    ///               END-EXEC
    ///
    ///               EXEC DLI SCHD
    ///                    PSB((PSB-NAME))
    ///                    NODHABEND
    ///               END-EXEC
    ///               MOVE DIBSTAT     TO IMS-RETURN-CODE
    ///            END-IF
    ///            IF STATUS-OK
    ///               SET IMS-PSB-SCHD           TO TRUE
    ///            ELSE
    ///               MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///               STRING
    ///                   ' System error while scheduling PSB: Code:'
    ///               IMS-RETURN-CODE
    ///               DELIMITED BY SIZE
    ///               INTO WS-MESSAGE
    ///               END-STRING
    ///               PERFORM SEND-AUTHVIEW-SCREEN
    ///            END-IF
    ///            .
    /// ```
    fn schedule_psb(&mut self) -> Result<(), Leave> {
        let psb = self.s.ws_ims_variables.psb_name().to_vec();
        let mut status = self.cics.schd(&psb);
        if &status == b"TC" {
            self.cics.term();
            status = self.cics.schd(&psb);
        }
        if ok(self.returned(status)) {
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"Y");
            return Ok(());
        }
        self.dli_error(b" System error while scheduling PSB: Code:")
    }
}
