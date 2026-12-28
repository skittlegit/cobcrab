//! COPAUA0C, an online (CICS) program, ported to Rust from
//! `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The authorization of card payments: transaction CP00, which MQ starts when a
//! request arrives. For each request it finds the card's account, says on
//! the reply queue whether the payment is approved, and keeps the
//! authorization, with its account's summary, in CardDemo's IMS database. What
//! goes wrong is a record on the transient data queue CSSL.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - it forgets nothing between two requests of one task. The reply has all the
//!   replies before it in front, until its 200 bytes are full, and what
//!   is sent is one byte longer than what was said;
//! - a card that is not known is declined only if the request before it had no
//!   summary: otherwise its payment is held against that account's limit, and
//!   can be approved;
//! - `INSUFFICNT FUND`, and a customer who was not found, stay the reason of
//!   every later refusal of the task;
//! - a request with fewer fields takes the rest from the one before it;
//! - a declined payment adds to the summary the amount of the last
//!   authorization the task kept, not its own. For the first there is none: cobc
//!   takes the low-values of that item for 0, and on z/OS they are no number,
//!   so that the task probably abends (ASRA);
//! - the request is read outside the unit of work. If the task abends, the
//!   request is gone; the reply is sent before the database is written;
//! - after a failed SCHD it ends, but an error in the log names the card of the
//!   last authorization the task kept, blanks for the first;
//! - it reads 501 requests, not 500, before it ends.

pub mod generated;

use cobol_cics::mq::value::*;
use cobol_cics::mq::Result as Answer;
use cobol_cics::{resp, Ssa, Status};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{Decimal, Field, Pic, Store, Usage};
use cobol_record::functions::numval;
use cobol_record::runtime::{digits, literal, packed_added, packed_operand};
use cobol_record::{RecordError, Spec, Stored};
use generated::records::pending_auth_details::SPECS as DETAILS;
use generated::records::pending_auth_summary::SPECS as SUMMARY;
use generated::storage::Storage;

const HCONN: i32 = 0;
/// MQMI-NONE, MQCI-NONE.
const NONE: [u8; 24] = [0; 24];

/// STATUS-OK.
fn ok(status: Status) -> bool {
    matches!(&status, b"  " | b"FW")
}

/// The bytes of an item of a segment.
fn item<'a>(segment: &'a [u8], specs: &[Spec], name: &str) -> &'a [u8] {
    let spec = specs.iter().find(|s| s.name == name);
    &segment[spec.expect("an item of the segment").range()]
}

/// What a COMP-3 amount of two decimals is in arithmetic, whatever its bytes
/// are.
fn cents(amount: &[u8]) -> Decimal {
    Decimal::new(packed_operand(amount).into(), 2)
}

/// A number the program made itself.
fn number(item: Result<Field, RecordError>) -> Field {
    item.expect("a number")
}

/// COMPUTE without ON SIZE ERROR: the high-order digits are lost.
fn compute(mut item: Field, value: &Decimal) -> Field {
    let _ = item.store(value, Store::TRUNCATE);
    item
}

/// COMPUTE of a PIC S9(9)V99 COMP-3 item.
fn total(value: &Decimal) -> Field {
    compute(Field::new(Pic::new(9, 2, true, Usage::Comp3)), value)
}

/// MOVE of an amount of the account to one of the summary, a digit shorter.
fn limit(source: &mut Stored) -> Vec<u8> {
    let short = Stored {
        bytes: source.bytes[1..].to_vec(),
        pic: Pic::new(source.pic.int_digits - 1, 2, true, source.pic.usage)
            .with_sign_style(source.pic.sign_style),
    };
    source.moved();
    short.packed(6)
}

/// How bad an error is: ERR-WARNING and ERR-CRITICAL.
const WARNING: &[u8] = b"W";
const CRITICAL: &[u8] = b"C";

/// The program in one task: the region, its storage, fresh each task, the
/// request queue, and the length of the last request.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
    hobj: i32,
    datalen: i32,
}

/// Run COPAUA0C in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
        hobj: 0,
        datalen: 0,
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:218`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.main_para()
    }

    /// A code as ERR-CODE-1 and ERR-CODE-2 have it: nine digits.
    fn code(&mut self, value: i32) -> Vec<u8> {
        let v = &mut self.s.ws_variables;
        v.set_ws_code_display(&literal(value));
        v.ws_code_display_stored().bytes
    }

    /// An error with two codes, those of MQ or CICS, into the log.
    fn log_codes(
        &mut self,
        kind: [&[u8]; 3],
        codes: (i32, i32),
        message: &[u8],
    ) -> Result<(), Leave> {
        let first = self.code(codes.0);
        self.s.error_log_record.set_err_code_1(&first);
        let second = self.code(codes.1);
        self.s.error_log_record.set_err_code_2(&second);
        self.log(kind, message)
    }

    /// An error into the log: its place, how bad it is, and whose it is.
    fn log(&mut self, kind: [&[u8]; 3], message: &[u8]) -> Result<(), Leave> {
        let e = &mut self.s.error_log_record;
        e.set_err_location(kind[0]);
        e.set_err_level(kind[1]);
        e.set_err_subsystem(kind[2]);
        e.set_err_message(message);
        self.p9500_log_error()
    }

    /// An error of the database, or none.
    fn dli_done(&mut self, status: Status, place: &[u8], message: &[u8]) -> Result<(), Leave> {
        self.s.ws_ims_variables.set_ims_return_code(&status);
        if ok(status) {
            return Ok(());
        }
        self.s.error_log_record.set_err_code_1(&status);
        self.key_is_last_card();
        self.log([place, CRITICAL, b"I"], message)
    }

    /// `MOVE PA-CARD-NUM TO ERR-EVENT-KEY`: the card of the last authorization.
    fn key_is_last_card(&mut self) {
        let card = self.s.pending_auth_details.pa_card_num();
        self.s.error_log_record.set_err_event_key(card);
    }

    /// RESP and RESP2 of a READ into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) -> (i32, i32) {
        let reas = self.cics.eib.resp2();
        self.s.ws_variables.set_ws_resp_cd(&literal(resp));
        self.s.ws_variables.set_ws_reas_cd(&literal(reas));
        (resp, reas)
    }

    /// An answer of MQ into WS-COMPCODE and WS-REASON.
    fn answered(&mut self, answer: Answer) -> (i32, i32) {
        let v = &mut self.s.ws_variables;
        v.set_ws_compcode(&literal(answer.comp_code));
        v.set_ws_reason(&literal(answer.reason));
        (answer.comp_code, answer.reason)
    }

    /// `FOUND-PAUT-SMRY-SEG`, `AUTH-RESP-APPROVED`.
    fn found_summary(&self) -> bool {
        self.s.ws_switches.ws_paut_smry_seg_flg() == b"Y"
    }

    fn approved(&self) -> bool {
        self.s.ws_switches.ws_auth_resp_flg() == b"A"
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:220-229`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            PERFORM 1000-INITIALIZE    THRU 1000-EXIT
    ///            PERFORM 2000-MAIN-PROCESS  THRU 2000-EXIT
    ///            PERFORM 9000-TERMINATE     THRU 9000-EXIT
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///
    ///       * ------------------------------------------------------------- *
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        self.p1000_initialize()?;
        self.p2000_main_process()?;
        self.p9000_terminate()?;
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `1000-INITIALIZE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:230-248`).
    ///
    /// ```text
    ///        1000-INITIALIZE.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            EXEC CICS RETRIEVE
    ///              INTO(MQTM)
    ///              NOHANDLE
    ///            END-EXEC
    ///            IF EIBRESP = DFHRESP(NORMAL)
    ///               MOVE MQTM-QNAME              TO WS-REQUEST-QNAME
    ///               MOVE MQTM-TRIGGERDATA        TO WS-TRIGGER-DATA
    ///            END-IF
    ///
    ///            MOVE 5000                       TO WS-WAIT-INTERVAL
    ///
    ///            PERFORM 1100-OPEN-REQUEST-QUEUE THRU 1100-EXIT
    ///
    ///            PERFORM 3100-READ-REQUEST-MQ    THRU 3100-EXIT
    ///            .
    ///       *
    /// ```
    fn p1000_initialize(&mut self) -> Result<(), Leave> {
        let trigger = &mut self.s.mqm_trigger_data;
        let (resp, _) = self.cics.retrieve(trigger.as_bytes_mut());
        let v = &mut self.s.ws_variables;
        if resp == resp::NORMAL {
            v.set_ws_request_qname(trigger.mqtm_qname());
            v.set_ws_trigger_data(trigger.mqtm_triggerdata());
        }
        v.set_ws_wait_interval(&literal(5000)); // 5 seconds
        self.p1100_open_request_queue()?;
        self.p3100_read_request_mq()
    }

    /// `1100-OPEN-REQUEST-QUEUE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:255-285`).
    ///
    /// ```text
    ///        1100-OPEN-REQUEST-QUEUE.
    ///       *
    ///            MOVE MQOT-Q             TO MQOD-OBJECTTYPE OF MQM-OD-REQUEST
    ///            MOVE WS-REQUEST-QNAME   TO MQOD-OBJECTNAME OF MQM-OD-REQUEST
    ///       *
    ///            COMPUTE WS-OPTIONS = MQOO-INPUT-SHARED
    ///       *
    ///            CALL 'MQOPEN' USING W01-HCONN-REQUEST
    ///                                MQM-OD-REQUEST
    ///                                WS-OPTIONS
    ///                                W01-HOBJ-REQUEST
    ///                                WS-COMPCODE
    ///                                WS-REASON
    ///            END-CALL
    ///       *
    ///            IF WS-COMPCODE = MQCC-OK
    ///               SET WS-REQUEST-MQ-OPEN TO TRUE
    ///            ELSE
    ///               MOVE 'M001'          TO ERR-LOCATION
    ///               SET  ERR-CRITICAL    TO TRUE
    ///               SET  ERR-MQ          TO TRUE
    ///               MOVE WS-COMPCODE     TO WS-CODE-DISPLAY
    ///               MOVE WS-CODE-DISPLAY TO ERR-CODE-1
    ///               MOVE WS-REASON       TO WS-CODE-DISPLAY
    ///               MOVE WS-CODE-DISPLAY TO ERR-CODE-2
    ///               MOVE 'REQ MQ OPEN ERROR'
    ///                                    TO ERR-MESSAGE
    ///               PERFORM 9500-LOG-ERROR
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p1100_open_request_queue(&mut self) -> Result<(), Leave> {
        let od = &mut self.s.mqm_od_request;
        od.set_mqod_objecttype(&literal(OT_Q));
        od.set_mqod_objectname(self.s.ws_variables.ws_request_qname());
        self.s
            .ws_variables
            .set_ws_options(&literal(OO_INPUT_SHARED));
        let opened = self
            .cics
            .mqopen(HCONN, od.as_bytes(), OO_INPUT_SHARED, &mut self.hobj);
        let codes = self.answered(opened);
        if codes.0 == CC_OK {
            self.s.ws_switches.set_ws_request_mq_flg(b"O");
            return Ok(());
        }
        self.log_codes([b"M001", CRITICAL, b"M"], codes, b"REQ MQ OPEN ERROR")
    }

    /// `1200-SCHEDULE-PSB` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:292-318`).
    ///
    /// ```text
    ///        1200-SCHEDULE-PSB.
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
    ///               MOVE 'I001'                TO ERR-LOCATION
    ///               SET  ERR-CRITICAL          TO TRUE
    ///               SET  ERR-IMS               TO TRUE
    ///               MOVE IMS-RETURN-CODE       TO ERR-CODE-1
    ///               MOVE 'IMS SCHD FAILED'     TO ERR-MESSAGE
    ///               PERFORM 9500-LOG-ERROR
    ///            END-IF
    ///            .
    /// ```
    fn p1200_schedule_psb(&mut self) -> Result<(), Leave> {
        let psb = self.s.ws_ims_variables.psb_name().to_vec();
        let mut status = self.cics.schd(&psb);
        if &status == b"TC" {
            self.cics.term();
            status = self.cics.schd(&psb);
        }
        self.s.ws_ims_variables.set_ims_return_code(&status);
        if ok(status) {
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"Y");
            return Ok(());
        }
        self.s.error_log_record.set_err_code_1(&status);
        self.log([b"I001", CRITICAL, b"I"], b"IMS SCHD FAILED")
    }

    /// `2000-MAIN-PROCESS` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:323-346`).
    ///
    /// ```text
    ///        2000-MAIN-PROCESS.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            PERFORM UNTIL NO-MORE-MSG-AVAILABLE OR WS-LOOP-END
    ///
    ///              PERFORM 2100-EXTRACT-REQUEST-MSG THRU 2100-EXIT
    ///
    ///              PERFORM 5000-PROCESS-AUTH        THRU 5000-EXIT
    ///
    ///              ADD 1                            TO WS-MSG-PROCESSED
    ///
    ///              EXEC CICS
    ///                   SYNCPOINT
    ///              END-EXEC
    ///              SET IMS-PSB-NOT-SCHD            TO TRUE
    ///
    ///              IF WS-MSG-PROCESSED > WS-REQSTS-PROCESS-LIMIT
    ///                 SET  WS-LOOP-END             TO TRUE
    ///              ELSE
    ///                 PERFORM 3100-READ-REQUEST-MQ THRU 3100-EXIT
    ///              END-IF
    ///            END-PERFORM
    ///            .
    ///       *
    /// ```
    fn p2000_main_process(&mut self) -> Result<(), Leave> {
        while self.s.ws_switches.ws_msg_available_flg() != b"N"
            && self.s.ws_switches.ws_msg_loop_flg() != b"E"
        {
            self.p2100_extract_request_msg()?;
            self.p5000_process_auth()?;
            let v = &mut self.s.ws_variables;
            let processed = number(v.ws_msg_processed());
            let processed = processed.decimal().add(&literal(1).decimal());
            v.set_ws_msg_processed(&compute(number(v.ws_msg_processed()), &processed));
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"N");
            let allowed = number(self.s.ws_variables.ws_reqsts_process_limit());
            if processed.compare(&allowed.decimal()).is_gt() {
                self.s.ws_switches.set_ws_msg_loop_flg(b"E");
            } else {
                self.p3100_read_request_mq()?;
            }
        }
        Ok(())
    }

    /// `2100-EXTRACT-REQUEST-MSG` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:351-381`).
    ///
    /// ```text
    ///        2100-EXTRACT-REQUEST-MSG.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            UNSTRING W01-GET-BUFFER(1:W01-DATALEN)
    ///                     DELIMITED BY ','
    ///                     INTO PA-RQ-AUTH-DATE
    ///                          PA-RQ-AUTH-TIME
    ///                          PA-RQ-CARD-NUM
    ///                          PA-RQ-AUTH-TYPE
    ///                          PA-RQ-CARD-EXPIRY-DATE
    ///                          PA-RQ-MESSAGE-TYPE
    ///                          PA-RQ-MESSAGE-SOURCE
    ///                          PA-RQ-PROCESSING-CODE
    ///                          WS-TRANSACTION-AMT-AN
    ///                          PA-RQ-MERCHANT-CATAGORY-CODE
    ///                          PA-RQ-ACQR-COUNTRY-CODE
    ///                          PA-RQ-POS-ENTRY-MODE
    ///                          PA-RQ-MERCHANT-ID
    ///                          PA-RQ-MERCHANT-NAME
    ///                          PA-RQ-MERCHANT-CITY
    ///                          PA-RQ-MERCHANT-STATE
    ///                          PA-RQ-MERCHANT-ZIP
    ///                          PA-RQ-TRANSACTION-ID
    ///            END-UNSTRING
    ///
    ///            COMPUTE PA-RQ-TRANSACTION-AMT =
    ///                                FUNCTION NUMVAL(WS-TRANSACTION-AMT-AN)
    ///
    ///            MOVE PA-RQ-TRANSACTION-AMT  TO WS-TRANSACTION-AMT
    ///            .
    ///       *
    /// ```
    fn p2100_extract_request_msg(&mut self) -> Result<(), Leave> {
        let message = &self.s.w01_get_buffer.as_bytes()[..self.datalen as usize];
        let mut fields: Vec<&[u8]> = message.split(|&b| b == b',').collect();
        // UNSTRING stops at the end of the message: nothing after a last comma.
        if fields.last().is_some_and(|f| f.is_empty()) {
            fields.pop();
        }
        let r = &mut self.s.pending_auth_request;
        for (n, field) in fields.into_iter().enumerate() {
            // An item it finds empty is a blank.
            let field = if field.is_empty() { b" " } else { field };
            match n {
                0 => r.set_pa_rq_auth_date(field),
                1 => r.set_pa_rq_auth_time(field),
                2 => r.set_pa_rq_card_num(field),
                3 => r.set_pa_rq_auth_type(field),
                4 => r.set_pa_rq_card_expiry_date(field),
                5 => r.set_pa_rq_message_type(field),
                6 => r.set_pa_rq_message_source(field),
                7 => r.set_pa_rq_processing_code(&digits(field, 6)),
                8 => self.s.ws_variables.set_ws_transaction_amt_an(field),
                9 => r.set_pa_rq_merchant_catagory_code(field),
                10 => r.set_pa_rq_acqr_country_code(field),
                11 => r.set_pa_rq_pos_entry_mode(&digits(field, 2)),
                12 => r.set_pa_rq_merchant_id(field),
                13 => r.set_pa_rq_merchant_name(field),
                14 => r.set_pa_rq_merchant_city(field),
                15 => r.set_pa_rq_merchant_state(field),
                16 => r.set_pa_rq_merchant_zip(field),
                17 => r.set_pa_rq_transaction_id(field),
                _ => {}
            }
        }
        // The edited item takes the number, WS-TRANSACTION-AMT it back from there.
        let v = &mut self.s.ws_variables;
        let asked = numval(v.ws_transaction_amt_an());
        let asked = compute(Field::new(Pic::new(10, 2, true, Usage::Display)), &asked);
        r.edit_pa_rq_transaction_amt(&asked);
        v.set_ws_transaction_amt(&asked);
        Ok(())
    }

    /// `3100-READ-REQUEST-MQ` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:386-433`).
    ///
    /// ```text
    ///        3100-READ-REQUEST-MQ.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            COMPUTE MQGMO-OPTIONS  =  MQGMO-NO-SYNCPOINT + MQGMO-WAIT
    ///                                   +  MQGMO-CONVERT
    ///                                   +  MQGMO-FAIL-IF-QUIESCING
    ///
    ///            MOVE WS-WAIT-INTERVAL      TO MQGMO-WAITINTERVAL
    ///
    ///            MOVE MQMI-NONE             TO MQMD-MSGID    OF MQM-MD-REQUEST
    ///            MOVE MQCI-NONE             TO MQMD-CORRELID OF MQM-MD-REQUEST
    ///            MOVE MQFMT-STRING          TO MQMD-FORMAT   OF MQM-MD-REQUEST
    ///            MOVE LENGTH OF W01-GET-BUFFER TO W01-BUFFLEN
    ///
    ///            CALL 'MQGET' USING W01-HCONN-REQUEST
    ///                               W01-HOBJ-REQUEST
    ///                               MQM-MD-REQUEST
    ///                               MQM-GET-MESSAGE-OPTIONS
    ///                               W01-BUFFLEN
    ///                               W01-GET-BUFFER
    ///                               W01-DATALEN
    ///                               WS-COMPCODE
    ///                               WS-REASON
    ///            END-CALL
    ///            IF WS-COMPCODE = MQCC-OK
    ///               MOVE MQMD-CORRELID OF MQM-MD-REQUEST
    ///                                            TO WS-SAVE-CORRELID
    ///               MOVE MQMD-REPLYTOQ OF MQM-MD-REQUEST
    ///                                            TO WS-REPLY-QNAME
    ///            ELSE
    ///               IF WS-REASON = MQRC-NO-MSG-AVAILABLE
    ///                  SET NO-MORE-MSG-AVAILABLE TO TRUE
    ///               ELSE
    ///                 MOVE 'M003'                TO ERR-LOCATION
    ///                 SET  ERR-CRITICAL          TO TRUE
    ///                 SET  ERR-CICS              TO TRUE
    ///                 MOVE WS-COMPCODE           TO WS-CODE-DISPLAY
    ///                 MOVE WS-CODE-DISPLAY       TO ERR-CODE-1
    ///                 MOVE WS-REASON             TO WS-CODE-DISPLAY
    ///                 MOVE WS-CODE-DISPLAY       TO ERR-CODE-2
    ///                 MOVE 'FAILED TO READ REQUEST MQ'
    ///                                            TO ERR-MESSAGE
    ///                 MOVE PA-CARD-NUM           TO ERR-EVENT-KEY
    ///                 PERFORM 9500-LOG-ERROR
    ///               END-IF
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p3100_read_request_mq(&mut self) -> Result<(), Leave> {
        let gmo = &mut self.s.mqm_get_message_options;
        gmo.set_mqgmo_options(&literal(
            GMO_NO_SYNCPOINT + GMO_WAIT + GMO_CONVERT + GMO_FAIL_IF_QUIESCING,
        ));
        gmo.set_mqgmo_waitinterval(&number(self.s.ws_variables.ws_wait_interval()));
        let md = &mut self.s.mqm_md_request;
        md.set_mqmd_msgid(&NONE);
        md.set_mqmd_correlid(&NONE);
        md.set_mqmd_format(b"MQSTR");
        let got = self.cics.mqget(
            HCONN,
            self.hobj,
            md.as_bytes_mut(),
            gmo.as_bytes_mut(),
            self.s.w01_get_buffer.as_bytes_mut(),
            &mut self.datalen,
        );
        let codes = self.answered(got);
        if codes.0 == CC_OK {
            let md = &self.s.mqm_md_request;
            let v = &mut self.s.ws_variables;
            v.set_ws_save_correlid(md.mqmd_correlid());
            v.set_ws_reply_qname(md.mqmd_replytoq());
        } else if codes.1 == RC_NO_MSG_AVAILABLE {
            self.s.ws_switches.set_ws_msg_available_flg(b"N");
        } else {
            self.key_is_last_card();
            self.log_codes(
                [b"M003", CRITICAL, b"C"],
                codes,
                b"FAILED TO READ REQUEST MQ",
            )?;
        }
        Ok(())
    }

    /// `5000-PROCESS-AUTH` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:438-467`).
    ///
    /// ```text
    ///        5000-PROCESS-AUTH.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            SET APPROVE-AUTH                  TO TRUE
    ///
    ///            PERFORM 1200-SCHEDULE-PSB         THRU 1200-EXIT
    ///
    ///            SET CARD-FOUND-XREF               TO TRUE
    ///            SET FOUND-ACCT-IN-MSTR            TO TRUE
    ///
    ///            PERFORM 5100-READ-XREF-RECORD     THRU 5100-EXIT
    ///
    ///            IF CARD-FOUND-XREF
    ///               PERFORM 5200-READ-ACCT-RECORD  THRU 5200-EXIT
    ///               PERFORM 5300-READ-CUST-RECORD  THRU 5300-EXIT
    ///
    ///               PERFORM 5500-READ-AUTH-SUMMRY  THRU 5500-EXIT
    ///
    ///               PERFORM 5600-READ-PROFILE-DATA THRU 5600-EXIT
    ///            END-IF
    ///
    ///            PERFORM 6000-MAKE-DECISION        THRU 6000-EXIT
    ///
    ///            PERFORM 7100-SEND-RESPONSE        THRU 7100-EXIT
    ///
    ///            IF CARD-FOUND-XREF
    ///               PERFORM 8000-WRITE-AUTH-TO-DB  THRU 8000-EXIT
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p5000_process_auth(&mut self) -> Result<(), Leave> {
        self.s.ws_switches.set_ws_decline_flg(b"A");
        self.p1200_schedule_psb()?;
        self.s.ws_switches.set_ws_xref_read_flg(b"Y");
        self.s.ws_switches.set_ws_acct_master_read_flg(b"Y");
        self.p5100_read_xref_record()?;
        let found = self.s.ws_switches.ws_xref_read_flg() == b"Y";
        if found {
            self.p5200_read_acct_record()?;
            self.p5300_read_cust_record()?;
            self.p5500_read_auth_summry()?;
            self.p5600_read_profile_data()?;
        }
        self.p6000_make_decision()?;
        self.p7100_send_response()?;
        if found {
            self.p8000_write_auth_to_db()?;
        }
        Ok(())
    }

    /// `5100-READ-XREF-RECORD` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:472-515`).
    ///
    /// ```text
    ///        5100-READ-XREF-RECORD.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE PA-RQ-CARD-NUM           TO XREF-CARD-NUM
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
    ///                    SET  CARD-FOUND-XREF  TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    SET  CARD-NFOUND-XREF TO TRUE
    ///                    SET  NFOUND-ACCT-IN-MSTR TO TRUE
    ///
    ///                    MOVE 'A001'          TO ERR-LOCATION
    ///                    SET  ERR-WARNING     TO TRUE
    ///                    SET  ERR-APP         TO TRUE
    ///                    MOVE 'CARD NOT FOUND IN XREF'
    ///                                         TO ERR-MESSAGE
    ///                    MOVE XREF-CARD-NUM   TO ERR-EVENT-KEY
    ///                    PERFORM 9500-LOG-ERROR
    ///                WHEN OTHER
    ///                    MOVE 'C001'          TO ERR-LOCATION
    ///                    SET  ERR-CRITICAL    TO TRUE
    ///                    SET  ERR-CICS        TO TRUE
    ///                    MOVE WS-RESP-CD      TO WS-CODE-DISPLAY
    ///                    MOVE WS-CODE-DISPLAY TO ERR-CODE-1
    ///                    MOVE WS-REAS-CD      TO WS-CODE-DISPLAY
    ///                    MOVE WS-CODE-DISPLAY TO ERR-CODE-2
    ///                    MOVE 'FAILED TO READ XREF FILE'
    ///                                         TO ERR-MESSAGE
    ///                    MOVE XREF-CARD-NUM   TO ERR-EVENT-KEY
    ///                    PERFORM 9500-LOG-ERROR
    ///            END-EVALUATE
    ///            .
    ///       *
    /// ```
    fn p5100_read_xref_record(&mut self) -> Result<(), Leave> {
        let card = self.s.pending_auth_request.pa_rq_card_num().to_vec();
        let x = &mut self.s.card_xref_record;
        x.set_xref_card_num(&card);
        let file = self.s.ws_variables.ws_ccxref_file();
        let resp = self.cics.read(file, &card, x.as_bytes_mut(), false);
        let codes = self.responded(resp);
        if resp == resp::NORMAL {
            self.s.ws_switches.set_ws_xref_read_flg(b"Y");
            return Ok(());
        }
        self.s.error_log_record.set_err_event_key(&card);
        if resp == resp::NOTFND {
            self.s.ws_switches.set_ws_xref_read_flg(b"N");
            self.s.ws_switches.set_ws_acct_master_read_flg(b"N");
            return self.log([b"A001", WARNING, b"A"], b"CARD NOT FOUND IN XREF");
        }
        self.log_codes(
            [b"C001", CRITICAL, b"C"],
            codes,
            b"FAILED TO READ XREF FILE",
        )
    }

    /// `5200-READ-ACCT-RECORD` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:520-563`).
    ///
    /// ```text
    ///        5200-READ-ACCT-RECORD.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE XREF-ACCT-ID          TO WS-CARD-RID-ACCT-ID
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-ACCTFILENAME)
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
    ///                   SET FOUND-ACCT-IN-MSTR     TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET NFOUND-ACCT-IN-MSTR    TO TRUE
    ///
    ///                   MOVE 'A002'                TO ERR-LOCATION
    ///                   SET  ERR-WARNING           TO TRUE
    ///                   SET  ERR-APP               TO TRUE
    ///                   MOVE 'ACCT NOT FOUND IN XREF'
    ///                                              TO ERR-MESSAGE
    ///                   MOVE WS-CARD-RID-ACCT-ID-X TO ERR-EVENT-KEY
    ///                   PERFORM 9500-LOG-ERROR
    ///       *
    ///                WHEN OTHER
    ///                   MOVE 'C002'                TO ERR-LOCATION
    ///                   SET  ERR-CRITICAL          TO TRUE
    ///                   SET  ERR-CICS              TO TRUE
    ///                   MOVE WS-RESP-CD            TO WS-CODE-DISPLAY
    ///                   MOVE WS-CODE-DISPLAY       TO ERR-CODE-1
    ///                   MOVE WS-REAS-CD            TO WS-CODE-DISPLAY
    ///                   MOVE WS-CODE-DISPLAY       TO ERR-CODE-2
    ///                   MOVE 'FAILED TO READ ACCT FILE'
    ///                                              TO ERR-MESSAGE
    ///                   MOVE WS-CARD-RID-ACCT-ID-X TO ERR-EVENT-KEY
    ///                   PERFORM 9500-LOG-ERROR
    ///            END-EVALUATE
    ///            .
    ///       *
    /// ```
    fn p5200_read_acct_record(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.move_ws_card_rid_acct_id(&mut self.s.card_xref_record.xref_acct_id_stored());
        let account = v.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.account_record.as_bytes_mut();
        let resp = self.cics.read(v.ws_acctfilename(), &account, into, false);
        let codes = self.responded(resp);
        if resp == resp::NORMAL {
            self.s.ws_switches.set_ws_acct_master_read_flg(b"Y");
            return Ok(());
        }
        self.s.error_log_record.set_err_event_key(&account);
        if resp == resp::NOTFND {
            self.s.ws_switches.set_ws_acct_master_read_flg(b"N");
            return self.log([b"A002", WARNING, b"A"], b"ACCT NOT FOUND IN XREF");
        }
        self.log_codes(
            [b"C002", CRITICAL, b"C"],
            codes,
            b"FAILED TO READ ACCT FILE",
        )
    }

    /// `5300-READ-CUST-RECORD` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:568-611`).
    ///
    /// ```text
    ///        5300-READ-CUST-RECORD.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE XREF-CUST-ID                 TO WS-CARD-RID-CUST-ID
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-CUSTFILENAME)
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
    ///                   SET FOUND-CUST-IN-MSTR     TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET NFOUND-CUST-IN-MSTR    TO TRUE
    ///
    ///                   MOVE 'A003'                TO ERR-LOCATION
    ///                   SET  ERR-WARNING           TO TRUE
    ///                   SET  ERR-APP               TO TRUE
    ///                   MOVE 'CUST NOT FOUND IN XREF'
    ///                                              TO ERR-MESSAGE
    ///                   MOVE WS-CARD-RID-CUST-ID   TO ERR-EVENT-KEY
    ///                   PERFORM 9500-LOG-ERROR
    ///       *
    ///                WHEN OTHER
    ///                   MOVE 'C003'                TO ERR-LOCATION
    ///                   SET  ERR-CRITICAL          TO TRUE
    ///                   SET  ERR-CICS              TO TRUE
    ///                   MOVE WS-RESP-CD            TO WS-CODE-DISPLAY
    ///                   MOVE WS-CODE-DISPLAY       TO ERR-CODE-1
    ///                   MOVE WS-REAS-CD            TO WS-CODE-DISPLAY
    ///                   MOVE WS-CODE-DISPLAY       TO ERR-CODE-2
    ///                   MOVE 'FAILED TO READ CUST FILE'
    ///                                              TO ERR-MESSAGE
    ///                   MOVE WS-CARD-RID-CUST-ID   TO ERR-EVENT-KEY
    ///                   PERFORM 9500-LOG-ERROR
    ///            END-EVALUATE
    ///            .
    ///       *
    /// ```
    fn p5300_read_cust_record(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.move_ws_card_rid_cust_id(&mut self.s.card_xref_record.xref_cust_id_stored());
        let customer = v.ws_card_rid_cust_id_x().to_vec();
        let into = self.s.customer_record.as_bytes_mut();
        let resp = self.cics.read(v.ws_custfilename(), &customer, into, false);
        let codes = self.responded(resp);
        if resp == resp::NORMAL {
            self.s.ws_switches.set_ws_cust_master_read_flg(b"Y");
            return Ok(());
        }
        self.s.error_log_record.set_err_event_key(&customer);
        if resp == resp::NOTFND {
            self.s.ws_switches.set_ws_cust_master_read_flg(b"N");
            return self.log([b"A003", WARNING, b"A"], b"CUST NOT FOUND IN XREF");
        }
        self.log_codes(
            [b"C003", CRITICAL, b"C"],
            codes,
            b"FAILED TO READ CUST FILE",
        )
    }

    /// `5500-READ-AUTH-SUMMRY` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:616-642`).
    ///
    /// ```text
    ///        5500-READ-AUTH-SUMMRY.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE XREF-ACCT-ID                    TO PA-ACCT-ID
    ///            EXEC DLI GU USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTSUM0)
    ///                INTO (PENDING-AUTH-SUMMARY)
    ///                WHERE (ACCNTID = PA-ACCT-ID)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET FOUND-PAUT-SMRY-SEG        TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                   SET NFOUND-PAUT-SMRY-SEG       TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'I002'                    TO ERR-LOCATION
    ///                   SET  ERR-CRITICAL              TO TRUE
    ///                   SET  ERR-IMS                   TO TRUE
    ///                   MOVE IMS-RETURN-CODE           TO ERR-CODE-1
    ///                   MOVE 'IMS GET SUMMARY FAILED'  TO ERR-MESSAGE
    ///                   MOVE PA-CARD-NUM               TO ERR-EVENT-KEY
    ///                   PERFORM 9500-LOG-ERROR
    ///            END-EVALUATE
    ///            .
    ///       *
    /// ```
    fn p5500_read_auth_summry(&mut self) -> Result<(), Leave> {
        let account = self.s.card_xref_record.xref_acct_id_stored().packed(6);
        let p = &mut self.s.pending_auth_summary;
        p.as_bytes_mut()[..6].copy_from_slice(&account); // PA-ACCT-ID
        let path = Ssa::of("PAUTSUM0", &account);
        let status = self.cics.dli("GU", 1, &[path], p.as_bytes_mut())?;
        if &status == b"GE" {
            self.s.ws_ims_variables.set_ims_return_code(&status);
            self.s.ws_switches.set_ws_paut_smry_seg_flg(b"N");
            return Ok(());
        }
        self.dli_done(status, b"I002", b"IMS GET SUMMARY FAILED")?;
        self.s.ws_switches.set_ws_paut_smry_seg_flg(b"Y");
        Ok(())
    }

    /// `5600-READ-PROFILE-DATA` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:647-652`).
    ///
    /// ```text
    ///        5600-READ-PROFILE-DATA.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            CONTINUE
    ///            .
    ///       *
    /// ```
    fn p5600_read_profile_data(&mut self) -> Result<(), Leave> {
        Ok(())
    }

    /// `6000-MAKE-DECISION` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:657-733`).
    ///
    /// ```text
    ///        6000-MAKE-DECISION.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE PA-RQ-CARD-NUM         TO PA-RL-CARD-NUM
    ///            MOVE PA-RQ-TRANSACTION-ID   TO PA-RL-TRANSACTION-ID
    ///            MOVE PA-RQ-AUTH-TIME        TO PA-RL-AUTH-ID-CODE
    ///
    ///       *-   Decline Auth if Above Limit; If no AUTH summary, use ACT data
    ///            IF FOUND-PAUT-SMRY-SEG
    ///               COMPUTE WS-AVAILABLE-AMT = PA-CREDIT-LIMIT
    ///                                        - PA-CREDIT-BALANCE
    ///               IF WS-TRANSACTION-AMT > WS-AVAILABLE-AMT
    ///                  SET DECLINE-AUTH      TO TRUE
    ///                  SET INSUFFICIENT-FUND TO TRUE
    ///               END-IF
    ///            ELSE
    ///               IF FOUND-ACCT-IN-MSTR
    ///                  COMPUTE WS-AVAILABLE-AMT = ACCT-CREDIT-LIMIT
    ///                                           - ACCT-CURR-BAL
    ///                  IF WS-TRANSACTION-AMT > WS-AVAILABLE-AMT
    ///                     SET DECLINE-AUTH      TO TRUE
    ///                     SET INSUFFICIENT-FUND TO TRUE
    ///                  END-IF
    ///               ELSE
    ///                  SET DECLINE-AUTH         TO TRUE
    ///               END-IF
    ///            END-IF
    ///
    ///            IF DECLINE-AUTH
    ///               SET  AUTH-RESP-DECLINED     TO TRUE
    ///
    ///               MOVE '05'                   TO PA-RL-AUTH-RESP-CODE
    ///               MOVE 0                      TO PA-RL-APPROVED-AMT
    ///                                              WS-APPROVED-AMT
    ///            ELSE
    ///               SET  AUTH-RESP-APPROVED     TO TRUE
    ///               MOVE '00'                   TO PA-RL-AUTH-RESP-CODE
    ///               MOVE PA-RQ-TRANSACTION-AMT  TO PA-RL-APPROVED-AMT
    ///                                              WS-APPROVED-AMT
    ///            END-IF
    ///
    ///            MOVE '0000'                    TO PA-RL-AUTH-RESP-REASON
    ///            IF AUTH-RESP-DECLINED
    ///               EVALUATE TRUE
    ///                  WHEN CARD-NFOUND-XREF
    ///                  WHEN NFOUND-ACCT-IN-MSTR
    ///                  WHEN NFOUND-CUST-IN-MSTR
    ///                       MOVE '3100'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN INSUFFICIENT-FUND
    ///                       MOVE '4100'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN CARD-NOT-ACTIVE
    ///                       MOVE '4200'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN ACCOUNT-CLOSED
    ///                       MOVE '4300'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN CARD-FRAUD
    ///                       MOVE '5100'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN MERCHANT-FRAUD
    ///                       MOVE '5200'         TO PA-RL-AUTH-RESP-REASON
    ///                  WHEN OTHER
    ///                       MOVE '9000'         TO PA-RL-AUTH-RESP-REASON
    ///               END-EVALUATE
    ///            END-IF
    ///
    ///            MOVE WS-APPROVED-AMT        TO WS-APPROVED-AMT-DIS
    ///
    ///            STRING PA-RL-CARD-NUM         ','
    ///                   PA-RL-TRANSACTION-ID   ','
    ///                   PA-RL-AUTH-ID-CODE     ','
    ///                   PA-RL-AUTH-RESP-CODE   ','
    ///                   PA-RL-AUTH-RESP-REASON ','
    ///                   WS-APPROVED-AMT-DIS    ','
    ///                   DELIMITED BY SIZE
    ///                   INTO W02-PUT-BUFFER
    ///                   WITH POINTER WS-RESP-LENGTH
    ///            END-STRING
    ///            .
    ///       *
    /// ```
    fn p6000_make_decision(&mut self) -> Result<(), Leave> {
        let q = &self.s.pending_auth_request;
        let r = &mut self.s.pending_auth_response;
        r.set_pa_rl_card_num(q.pa_rq_card_num());
        r.set_pa_rl_transaction_id(q.pa_rq_transaction_id());
        r.set_pa_rl_auth_id_code(q.pa_rq_auth_time());

        let v = &mut self.s.ws_variables;
        let w = &mut self.s.ws_switches;
        let available = if w.ws_paut_smry_seg_flg() == b"Y" {
            let p = self.s.pending_auth_summary.as_bytes();
            let [limit, balance] =
                ["PA-CREDIT-LIMIT", "PA-CREDIT-BALANCE"].map(|name| cents(item(p, &SUMMARY, name)));
            Some(limit.sub(&balance))
        } else if w.ws_acct_master_read_flg() == b"Y" {
            // Arithmetic puts the sign of a DISPLAY item back in its own form.
            let a = &mut self.s.account_record;
            let mut limit = a.acct_credit_limit_stored();
            let mut balance = a.acct_curr_bal_stored();
            let left = limit.decimal().sub(&balance.decimal());
            limit.read();
            balance.read();
            a.set_acct_credit_limit_stored(&limit);
            a.set_acct_curr_bal_stored(&balance);
            Some(left)
        } else {
            w.set_ws_decline_flg(b"D");
            None
        };
        let asked = number(v.ws_transaction_amt());
        if let Some(available) = available {
            let available = total(&available);
            v.set_ws_available_amt(&available);
            if asked.decimal().compare(&available.decimal()).is_gt() {
                w.set_ws_decline_flg(b"D");
                w.set_ws_decline_reason_flg(b"I");
            }
        }

        let declined = w.ws_decline_flg() == b"D";
        if declined {
            w.set_ws_auth_resp_flg(b"D");
            r.set_pa_rl_auth_resp_code(b"05");
            r.edit_pa_rl_approved_amt(&literal(0));
            v.set_ws_approved_amt(&literal(0));
        } else {
            w.set_ws_auth_resp_flg(b"A");
            r.set_pa_rl_auth_resp_code(b"00");
            r.edit_pa_rl_approved_amt(&asked);
            v.set_ws_approved_amt(&asked);
        }
        let not_found = w.ws_xref_read_flg() == b"N"
            || w.ws_acct_master_read_flg() == b"N"
            || w.ws_cust_master_read_flg() == b"N";
        r.set_pa_rl_auth_resp_reason(match w.ws_decline_reason_flg() {
            _ if !declined => b"0000",
            _ if not_found => b"3100",
            b"I" => b"4100",
            // Nothing sets the others.
            b"A" => b"4200",
            b"C" => b"4300",
            b"F" => b"5100",
            b"M" => b"5200",
            _ => b"9000",
        });
        v.move_ws_approved_amt_dis(&mut v.ws_approved_amt_stored());

        // STRING ... WITH POINTER, which nothing sets back to 1.
        let buffer = self.s.w02_put_buffer.as_bytes_mut();
        let mut at = v.ws_resp_length_stored().operand() as usize - 1;
        if at < buffer.len() {
            for item in [
                r.pa_rl_card_num(),
                r.pa_rl_transaction_id(),
                r.pa_rl_auth_id_code(),
                r.pa_rl_auth_resp_code(),
                r.pa_rl_auth_resp_reason(),
                v.ws_approved_amt_dis(),
            ] {
                for &byte in item.iter().chain(b",") {
                    if let Some(slot) = buffer.get_mut(at) {
                        *slot = byte;
                        at += 1;
                    }
                }
            }
            v.set_ws_resp_length(&literal(at as i64 + 1));
        }
        Ok(())
    }

    /// `7100-SEND-RESPONSE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:738-781`).
    ///
    /// ```text
    ///        7100-SEND-RESPONSE.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            MOVE MQOT-Q               TO MQOD-OBJECTTYPE OF MQM-OD-REPLY
    ///            MOVE WS-REPLY-QNAME       TO MQOD-OBJECTNAME OF MQM-OD-REPLY
    ///       *
    ///            MOVE MQMT-REPLY           TO MQMD-MSGTYPE     OF MQM-MD-REPLY
    ///            MOVE WS-SAVE-CORRELID     TO MQMD-CORRELID    OF MQM-MD-REPLY
    ///            MOVE MQMI-NONE            TO MQMD-MSGID       OF MQM-MD-REPLY
    ///            MOVE SPACES               TO MQMD-REPLYTOQ    OF MQM-MD-REPLY
    ///            MOVE SPACES               TO MQMD-REPLYTOQMGR OF MQM-MD-REPLY
    ///            MOVE MQPER-NOT-PERSISTENT TO MQMD-PERSISTENCE OF MQM-MD-REPLY
    ///            MOVE 50                   TO MQMD-EXPIRY      OF MQM-MD-REPLY
    ///            MOVE MQFMT-STRING         TO MQMD-FORMAT      OF MQM-MD-REPLY
    ///
    ///            COMPUTE MQPMO-OPTIONS     =  MQPMO-NO-SYNCPOINT +
    ///                                         MQPMO-DEFAULT-CONTEXT
    ///
    ///            MOVE WS-RESP-LENGTH       TO W02-BUFFLEN
    ///       *
    ///            CALL 'MQPUT1' USING W02-HCONN-REPLY
    ///                                MQM-OD-REPLY
    ///                                MQM-MD-REPLY
    ///                                MQM-PUT-MESSAGE-OPTIONS
    ///                                W02-BUFFLEN
    ///                                W02-PUT-BUFFER
    ///                                WS-COMPCODE
    ///                                WS-REASON
    ///            END-CALL
    ///            IF WS-COMPCODE NOT = MQCC-OK
    ///               MOVE 'M004'                TO ERR-LOCATION
    ///               SET  ERR-CRITICAL          TO TRUE
    ///               SET  ERR-MQ                TO TRUE
    ///               MOVE WS-COMPCODE           TO WS-CODE-DISPLAY
    ///               MOVE WS-CODE-DISPLAY       TO ERR-CODE-1
    ///               MOVE WS-REASON             TO WS-CODE-DISPLAY
    ///               MOVE WS-CODE-DISPLAY       TO ERR-CODE-2
    ///               MOVE 'FAILED TO PUT ON REPLY MQ'
    ///                                          TO ERR-MESSAGE
    ///               MOVE PA-CARD-NUM           TO ERR-EVENT-KEY
    ///               PERFORM 9500-LOG-ERROR
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p7100_send_response(&mut self) -> Result<(), Leave> {
        let v = &self.s.ws_variables;
        let od = &mut self.s.mqm_od_reply;
        od.set_mqod_objecttype(&literal(OT_Q));
        od.set_mqod_objectname(v.ws_reply_qname());
        let md = &mut self.s.mqm_md_reply;
        md.set_mqmd_msgtype(&literal(MT_REPLY));
        md.set_mqmd_correlid(v.ws_save_correlid());
        md.set_mqmd_msgid(&NONE);
        md.set_mqmd_replytoq(b" ");
        md.set_mqmd_replytoqmgr(b" ");
        md.set_mqmd_persistence(&literal(0)); // MQPER-NOT-PERSISTENT
        md.set_mqmd_expiry(&literal(50));
        md.set_mqmd_format(b"MQSTR");
        let pmo = &mut self.s.mqm_put_message_options;
        pmo.set_mqpmo_options(&literal(PMO_NO_SYNCPOINT + PMO_DEFAULT_CONTEXT));
        // The pointer is one past what it wrote; past a full buffer cobc has a
        // low-value.
        let length = v.ws_resp_length_stored().operand() as usize;
        let said = [self.s.w02_put_buffer.as_bytes(), &[0]].concat();
        let put = self.cics.mqput1(
            HCONN,
            od.as_bytes(),
            md.as_bytes_mut(),
            pmo.as_bytes_mut(),
            &said[..length],
        );
        let codes = self.answered(put);
        if codes.0 != CC_OK {
            self.key_is_last_card();
            self.log_codes(
                [b"M004", CRITICAL, b"M"],
                codes,
                b"FAILED TO PUT ON REPLY MQ",
            )?;
        }
        Ok(())
    }

    /// `8000-WRITE-AUTH-TO-DB` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:786-793`).
    ///
    /// ```text
    ///        8000-WRITE-AUTH-TO-DB.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///
    ///            PERFORM 8400-UPDATE-SUMMARY      THRU 8400-EXIT
    ///            PERFORM 8500-INSERT-AUTH         THRU 8500-EXIT
    ///            .
    ///       *
    /// ```
    fn p8000_write_auth_to_db(&mut self) -> Result<(), Leave> {
        self.p8400_update_summary()?;
        self.p8500_insert_auth()
    }

    /// `8400-UPDATE-SUMMARY` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:798-849`).
    ///
    /// ```text
    ///        8400-UPDATE-SUMMARY.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            IF NFOUND-PAUT-SMRY-SEG
    ///               INITIALIZE PENDING-AUTH-SUMMARY
    ///                 REPLACING NUMERIC DATA BY ZERO
    ///
    ///               MOVE XREF-ACCT-ID             TO PA-ACCT-ID
    ///               MOVE XREF-CUST-ID             TO PA-CUST-ID
    ///
    ///            END-IF
    ///
    ///            MOVE ACCT-CREDIT-LIMIT           TO PA-CREDIT-LIMIT
    ///            MOVE ACCT-CASH-CREDIT-LIMIT      TO PA-CASH-LIMIT
    ///
    ///            IF AUTH-RESP-APPROVED
    ///               ADD 1                         TO PA-APPROVED-AUTH-CNT
    ///               ADD WS-APPROVED-AMT           TO PA-APPROVED-AUTH-AMT
    ///
    ///               ADD WS-APPROVED-AMT           TO PA-CREDIT-BALANCE
    ///               MOVE 0                        TO PA-CASH-BALANCE
    ///            ELSE
    ///               ADD 1                         TO PA-DECLINED-AUTH-CNT
    ///               ADD PA-TRANSACTION-AMT        TO PA-DECLINED-AUTH-AMT
    ///            END-IF
    ///
    ///            IF FOUND-PAUT-SMRY-SEG
    ///               EXEC DLI REPL USING PCB(PAUT-PCB-NUM)
    ///                    SEGMENT (PAUTSUM0)
    ///                    FROM (PENDING-AUTH-SUMMARY)
    ///               END-EXEC
    ///            ELSE
    ///               EXEC DLI ISRT USING PCB(PAUT-PCB-NUM)
    ///                    SEGMENT (PAUTSUM0)
    ///                    FROM (PENDING-AUTH-SUMMARY)
    ///               END-EXEC
    ///            END-IF
    ///            MOVE DIBSTAT                     TO IMS-RETURN-CODE
    ///
    ///            IF STATUS-OK
    ///              CONTINUE
    ///            ELSE
    ///              MOVE 'I003'                    TO ERR-LOCATION
    ///              SET  ERR-CRITICAL              TO TRUE
    ///              SET  ERR-IMS                   TO TRUE
    ///              MOVE IMS-RETURN-CODE           TO ERR-CODE-1
    ///              MOVE 'IMS UPDATE SUMRY FAILED' TO ERR-MESSAGE
    ///              MOVE PA-CARD-NUM               TO ERR-EVENT-KEY
    ///              PERFORM 9500-LOG-ERROR
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p8400_update_summary(&mut self) -> Result<(), Leave> {
        let (found, approved) = (self.found_summary(), self.approved());
        let x = &self.s.card_xref_record;
        let p = &mut self.s.pending_auth_summary;
        if !found {
            // Only the numbers: the texts are those of the summary before.
            let zero = literal(0);
            p.set_pa_cash_limit(&zero);
            p.set_pa_credit_limit(&zero);
            p.set_pa_credit_balance(&zero);
            p.set_pa_cash_balance(&zero);
            p.set_pa_approved_auth_cnt(&zero);
            p.set_pa_declined_auth_cnt(&zero);
            p.set_pa_approved_auth_amt(&zero);
            p.set_pa_declined_auth_amt(&zero);
            p.as_bytes_mut()[..6].copy_from_slice(&x.xref_acct_id_stored().packed(6));
            p.move_pa_cust_id(&mut x.xref_cust_id_stored());
        }
        let a = &mut self.s.account_record;
        for (name, stored) in [
            ("PA-CREDIT-LIMIT", a.acct_credit_limit_stored()),
            ("PA-CASH-LIMIT", a.acct_cash_credit_limit_stored()),
        ] {
            let mut stored = stored;
            let spec = SUMMARY.iter().find(|s| s.name == name);
            let at = spec.expect("an item of the segment").range();
            p.as_bytes_mut()[at].copy_from_slice(&limit(&mut stored));
            if name == "PA-CREDIT-LIMIT" {
                a.set_acct_credit_limit_stored(&stored);
            } else {
                a.set_acct_cash_credit_limit_stored(&stored);
            }
        }
        let one = literal(1).decimal();
        let mut add = |name: &str, more: &[u8]| {
            let spec = SUMMARY.iter().find(|s| s.name == name);
            let at = spec.expect("an item of the segment").range();
            let total = packed_added(&p.as_bytes()[at.clone()], more);
            p.as_bytes_mut()[at].copy_from_slice(&total);
        };
        if approved {
            let taken = self.s.ws_variables.ws_approved_amt_stored().packed(7);
            add("PA-APPROVED-AUTH-AMT", &taken);
            add("PA-CREDIT-BALANCE", &taken);
            let count = number(p.pa_approved_auth_cnt());
            let more = count.decimal().add(&one);
            p.set_pa_approved_auth_cnt(&compute(count, &more));
            p.set_pa_cash_balance(&literal(0));
        } else {
            // The amount of the authorization before this one.
            let last = self.s.pending_auth_details.as_bytes();
            add(
                "PA-DECLINED-AUTH-AMT",
                item(last, &DETAILS, "PA-TRANSACTION-AMT"),
            );
            let count = number(p.pa_declined_auth_cnt());
            let more = count.decimal().add(&one);
            p.set_pa_declined_auth_cnt(&compute(count, &more));
        }
        let command = if found { "REPL" } else { "ISRT" };
        let path = Ssa::all("PAUTSUM0");
        let status = self.cics.dli(command, 1, &[path], p.as_bytes_mut())?;
        self.dli_done(status, b"I003", b"IMS UPDATE SUMRY FAILED")
    }

    /// `8500-INSERT-AUTH` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:854-934`).
    ///
    /// ```text
    ///        8500-INSERT-AUTH.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            EXEC CICS ASKTIME NOHANDLE
    ///               ABSTIME(WS-ABS-TIME)
    ///            END-EXEC
    ///
    ///            EXEC CICS FORMATTIME
    ///              ABSTIME(WS-ABS-TIME)
    ///              YYDDD(WS-CUR-DATE-X6)
    ///              TIME(WS-CUR-TIME-X6)
    ///              MILLISECONDS(WS-CUR-TIME-MS)
    ///            END-EXEC
    ///
    ///            MOVE WS-CUR-DATE-X6(1:5)         TO WS-YYDDD
    ///            MOVE WS-CUR-TIME-X6              TO WS-CUR-TIME-N6
    ///
    ///            COMPUTE WS-TIME-WITH-MS = (WS-CUR-TIME-N6 * 1000) +
    ///                                      WS-CUR-TIME-MS
    ///
    ///            COMPUTE PA-AUTH-DATE-9C = 99999 - WS-YYDDD
    ///            COMPUTE PA-AUTH-TIME-9C = 999999999 - WS-TIME-WITH-MS
    ///
    ///            MOVE PA-RQ-AUTH-DATE             TO PA-AUTH-ORIG-DATE
    ///            MOVE PA-RQ-AUTH-TIME             TO PA-AUTH-ORIG-TIME
    ///            MOVE PA-RQ-CARD-NUM              TO PA-CARD-NUM
    ///            MOVE PA-RQ-AUTH-TYPE             TO PA-AUTH-TYPE
    ///            MOVE PA-RQ-CARD-EXPIRY-DATE      TO PA-CARD-EXPIRY-DATE
    ///            MOVE PA-RQ-MESSAGE-TYPE          TO PA-MESSAGE-TYPE
    ///            MOVE PA-RQ-MESSAGE-SOURCE        TO PA-MESSAGE-SOURCE
    ///            MOVE PA-RQ-PROCESSING-CODE       TO PA-PROCESSING-CODE
    ///            MOVE PA-RQ-TRANSACTION-AMT       TO PA-TRANSACTION-AMT
    ///            MOVE PA-RQ-MERCHANT-CATAGORY-CODE
    ///                                             TO PA-MERCHANT-CATAGORY-CODE
    ///            MOVE PA-RQ-ACQR-COUNTRY-CODE     TO PA-ACQR-COUNTRY-CODE
    ///            MOVE PA-RQ-POS-ENTRY-MODE        TO PA-POS-ENTRY-MODE
    ///            MOVE PA-RQ-MERCHANT-ID           TO PA-MERCHANT-ID
    ///            MOVE PA-RQ-MERCHANT-NAME         TO PA-MERCHANT-NAME
    ///            MOVE PA-RQ-MERCHANT-CITY         TO PA-MERCHANT-CITY
    ///            MOVE PA-RQ-MERCHANT-STATE        TO PA-MERCHANT-STATE
    ///            MOVE PA-RQ-MERCHANT-ZIP          TO PA-MERCHANT-ZIP
    ///            MOVE PA-RQ-TRANSACTION-ID        TO PA-TRANSACTION-ID
    ///
    ///            MOVE PA-RL-AUTH-ID-CODE          TO PA-AUTH-ID-CODE
    ///            MOVE PA-RL-AUTH-RESP-CODE        TO PA-AUTH-RESP-CODE
    ///            MOVE PA-RL-AUTH-RESP-REASON      TO PA-AUTH-RESP-REASON
    ///            MOVE PA-RL-APPROVED-AMT          TO PA-APPROVED-AMT
    ///
    ///            IF AUTH-RESP-APPROVED
    ///               SET  PA-MATCH-PENDING         TO TRUE
    ///            ELSE
    ///               SET  PA-MATCH-AUTH-DECLINED   TO TRUE
    ///            END-IF
    ///
    ///            MOVE SPACE                       TO PA-AUTH-FRAUD
    ///                                                PA-FRAUD-RPT-DATE
    ///
    ///            MOVE XREF-ACCT-ID                TO PA-ACCT-ID
    ///
    ///            EXEC DLI ISRT USING PCB(PAUT-PCB-NUM)
    ///                 SEGMENT (PAUTSUM0)
    ///                 WHERE (ACCNTID = PA-ACCT-ID)
    ///                 SEGMENT (PAUTDTL1)
    ///                 FROM (PENDING-AUTH-DETAILS)
    ///                 SEGLENGTH (LENGTH OF PENDING-AUTH-DETAILS)
    ///            END-EXEC
    ///            MOVE DIBSTAT                     TO IMS-RETURN-CODE
    ///
    ///            IF STATUS-OK
    ///              CONTINUE
    ///            ELSE
    ///              MOVE 'I004'                    TO ERR-LOCATION
    ///              SET  ERR-CRITICAL              TO TRUE
    ///              SET  ERR-IMS                   TO TRUE
    ///              MOVE IMS-RETURN-CODE           TO ERR-CODE-1
    ///              MOVE 'IMS INSERT DETL FAILED'  TO ERR-MESSAGE
    ///              MOVE PA-CARD-NUM               TO ERR-EVENT-KEY
    ///              PERFORM 9500-LOG-ERROR
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p8500_insert_auth(&mut self) -> Result<(), Leave> {
        self.cics.asktime(&mut [0; 8]);
        let (mut date, mut time, mut ms) = ([b' '; 6], [b' '; 6], [0; 4]);
        let resp = self
            .cics
            .formattime_yy(("YYDDD", &mut date), Some(&mut time), Some(&mut ms));
        self.cics.unhandled(resp)?;
        let v = &mut self.s.ws_variables;
        v.set_ws_cur_date_x6(&date);
        v.set_ws_cur_time_x6(&time);
        v.set_ws_yyddd(&digits(&date[..5], 5));
        v.set_ws_cur_time_n6(&digits(&time, 6));
        let day = v.ws_yyddd_stored().operand();
        let time = v.ws_cur_time_n6_stored().operand();
        let time = time * 1000 + i64::from(i32::from_be_bytes(ms));
        v.set_ws_time_with_ms(&literal(time));

        let approved = self.s.ws_switches.ws_auth_resp_flg() == b"A";
        let q = &self.s.pending_auth_request;
        let r = &self.s.pending_auth_response;
        let d = &mut self.s.pending_auth_details;
        d.set_pa_auth_date_9c(&literal(99_999 - day));
        d.set_pa_auth_time_9c(&literal(999_999_999 - time));
        d.set_pa_auth_orig_date(q.pa_rq_auth_date());
        d.set_pa_auth_orig_time(q.pa_rq_auth_time());
        d.set_pa_card_num(q.pa_rq_card_num());
        d.set_pa_auth_type(q.pa_rq_auth_type());
        d.set_pa_card_expiry_date(q.pa_rq_card_expiry_date());
        d.set_pa_message_type(q.pa_rq_message_type());
        d.set_pa_message_source(q.pa_rq_message_source());
        d.move_pa_processing_code(&mut q.pa_rq_processing_code_stored());
        d.set_pa_transaction_amt(&number(v.ws_transaction_amt()));
        d.set_pa_merchant_catagory_code(q.pa_rq_merchant_catagory_code());
        d.set_pa_acqr_country_code(q.pa_rq_acqr_country_code());
        d.move_pa_pos_entry_mode(&mut q.pa_rq_pos_entry_mode_stored());
        d.set_pa_merchant_id(q.pa_rq_merchant_id());
        d.set_pa_merchant_name(q.pa_rq_merchant_name());
        d.set_pa_merchant_city(q.pa_rq_merchant_city());
        d.set_pa_merchant_state(q.pa_rq_merchant_state());
        d.set_pa_merchant_zip(q.pa_rq_merchant_zip());
        d.set_pa_transaction_id(q.pa_rq_transaction_id());
        d.set_pa_auth_id_code(r.pa_rl_auth_id_code());
        d.set_pa_auth_resp_code(r.pa_rl_auth_resp_code());
        d.set_pa_auth_resp_reason(r.pa_rl_auth_resp_reason());
        d.set_pa_approved_amt(&number(v.ws_approved_amt()));
        d.set_pa_match_status(if approved { b"P" } else { b"D" });
        d.set_pa_auth_fraud(b" ");
        d.set_pa_fraud_rpt_date(b" ");
        let account = self.s.card_xref_record.xref_acct_id_stored().packed(6);
        let p = &mut self.s.pending_auth_summary;
        p.as_bytes_mut()[..6].copy_from_slice(&account); // PA-ACCT-ID
        let path = [Ssa::of("PAUTSUM0", &account), Ssa::all("PAUTDTL1")];
        let status = self.cics.dli("ISRT", 1, &path, d.as_bytes_mut())?;
        self.dli_done(status, b"I004", b"IMS INSERT DETL FAILED")
    }

    /// `9000-TERMINATE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:940-949`).
    ///
    /// ```text
    ///        9000-TERMINATE.
    ///       * ------------------------------------------------------------- *
    ///       *
    ///            IF IMS-PSB-SCHD
    ///               EXEC DLI TERM END-EXEC
    ///            END-IF
    ///
    ///            PERFORM 9100-CLOSE-REQUEST-QUEUE THRU 9100-EXIT
    ///            .
    ///       *
    /// ```
    fn p9000_terminate(&mut self) -> Result<(), Leave> {
        if self.s.ws_ims_variables.ws_ims_psb_schd_flg() == b"Y" {
            self.cics.term();
        }
        self.p9100_close_request_queue()
    }

    /// `9100-CLOSE-REQUEST-QUEUE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:953-978`).
    ///
    /// ```text
    ///        9100-CLOSE-REQUEST-QUEUE.
    ///       * ------------------------------------------------------------ *
    ///            IF WS-REQUEST-MQ-OPEN
    ///               CALL 'MQCLOSE' USING W01-HCONN-REQUEST
    ///                                 W01-HOBJ-REQUEST
    ///                                 MQCO-NONE
    ///                                 WS-COMPCODE
    ///                                 WS-REASON
    ///               END-CALL
    ///       *
    ///               IF WS-COMPCODE = MQCC-OK
    ///                  SET WS-REQUEST-MQ-CLSE TO TRUE
    ///               ELSE
    ///                  MOVE 'M005'                TO ERR-LOCATION
    ///                  SET  ERR-WARNING           TO TRUE
    ///                  SET  ERR-MQ                TO TRUE
    ///                  MOVE WS-COMPCODE           TO WS-CODE-DISPLAY
    ///                  MOVE WS-CODE-DISPLAY       TO ERR-CODE-1
    ///                  MOVE WS-REASON             TO WS-CODE-DISPLAY
    ///                  MOVE WS-CODE-DISPLAY       TO ERR-CODE-2
    ///                  MOVE 'FAILED TO CLOSE REQUEST MQ'
    ///                                             TO ERR-MESSAGE
    ///                  PERFORM 9500-LOG-ERROR
    ///               END-IF
    ///            END-IF.
    ///       *
    /// ```
    fn p9100_close_request_queue(&mut self) -> Result<(), Leave> {
        if self.s.ws_switches.ws_request_mq_flg() != b"O" {
            return Ok(());
        }
        let closed = self.cics.mqclose(HCONN, &mut self.hobj, 0); // MQCO-NONE
        let codes = self.answered(closed);
        if codes.0 == CC_OK {
            self.s.ws_switches.set_ws_request_mq_flg(b"C");
            return Ok(());
        }
        self.log_codes(
            [b"M005", WARNING, b"M"],
            codes,
            b"FAILED TO CLOSE REQUEST MQ",
        )
    }

    /// `9500-LOG-ERROR` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:983-1011`).
    ///
    /// ```text
    ///        9500-LOG-ERROR.
    ///       * ------------------------------------------------------------ *
    ///
    ///            EXEC CICS ASKTIME NOHANDLE
    ///               ABSTIME(WS-ABS-TIME)
    ///            END-EXEC
    ///
    ///            EXEC CICS FORMATTIME
    ///              ABSTIME(WS-ABS-TIME)
    ///              YYMMDD(WS-CUR-DATE-X6)
    ///              TIME(WS-CUR-TIME-X6)
    ///            END-EXEC
    ///
    ///            MOVE WS-CICS-TRANID            TO ERR-APPLICATION
    ///            MOVE WS-PGM-AUTH               TO ERR-PROGRAM
    ///            MOVE WS-CUR-DATE-X6            TO ERR-DATE
    ///            MOVE WS-CUR-TIME-X6            TO ERR-TIME
    ///
    ///            EXEC CICS WRITEQ
    ///                 TD QUEUE('CSSL')
    ///                 FROM (ERROR-LOG-RECORD)
    ///                 LENGTH (LENGTH OF ERROR-LOG-RECORD)
    ///                 NOHANDLE
    ///            END-EXEC
    ///
    ///            IF ERR-CRITICAL
    ///               PERFORM 9990-END-ROUTINE
    ///            END-IF
    ///            .
    /// ```
    fn p9500_log_error(&mut self) -> Result<(), Leave> {
        self.cics.asktime(&mut [0; 8]);
        let (mut date, mut time) = ([b' '; 6], [b' '; 6]);
        let resp = self
            .cics
            .formattime_yy(("YYMMDD", &mut date), Some(&mut time), None);
        self.cics.unhandled(resp)?;
        let v = &mut self.s.ws_variables;
        v.set_ws_cur_date_x6(&date);
        v.set_ws_cur_time_x6(&time);
        let e = &mut self.s.error_log_record;
        e.set_err_application(v.ws_cics_tranid());
        e.set_err_program(v.ws_pgm_auth());
        e.set_err_date(&date);
        e.set_err_time(&time);
        self.cics.writeq_td(b"CSSL", e.as_bytes());
        if e.err_level() == CRITICAL {
            self.p9990_end_routine()?;
        }
        Ok(())
    }

    /// `9990-END-ROUTINE` (`app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:1016-1023`).
    ///
    /// ```text
    ///        9990-END-ROUTINE.
    ///       * ------------------------------------------------------------ *
    ///
    ///            PERFORM 9000-TERMINATE
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC
    ///            .
    /// ```
    fn p9990_end_routine(&mut self) -> Result<(), Leave> {
        self.p9000_terminate()?;
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }
}
