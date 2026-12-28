//! COACCT01, an online (CICS) program, ported to Rust from
//! `app-vsam-mq/cbl/COACCT01.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS and each
//! call of MQ is a call on `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

use cobol_cics::mq::value::*;
use cobol_cics::mq::Result as Answer;
use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{literal, string_into};
use cobol_record::Spec;
use generated::records::request_msg_copy::SPECS as REQUEST;
use generated::records::ws_cics_resp_cds::SPECS as CODES;
use generated::storage::Storage;
use std::ops::Range;

/// The connection a CICS program has without MQCONN.
const HCONN: i32 = 0;
/// MQMI-NONE and MQCI-NONE: any message.
const NONE: [u8; 24] = [0; 24];

/// Where an item is in its record.
fn at(specs: &[Spec], name: &str) -> Range<usize> {
    let spec = specs.iter().find(|s| s.name == name);
    let spec = spec.expect("an item of the record");
    spec.offset..spec.offset + spec.len
}

/// The program in one task: the region and its storage, fresh each task;
/// the handles of the queues it has opened, and of the request it is
/// answering, the ids.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
    input: Option<i32>,
    output: Option<i32>,
    error: Option<i32>,
    no_more_msgs: bool,
    save_msgid: [u8; 24],
    save_correlid: [u8; 24],
}

/// Run COACCT01 in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
        input: None,
        output: None,
        error: None,
        no_more_msgs: false,
        save_msgid: [b' '; 24],
        save_correlid: [b' '; 24],
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-vsam-mq/cbl/COACCT01.cbl:176`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.p1000_control()
    }

    /// MQOPEN a queue of this queue manager: its handle, or None, with the
    /// codes in MQ-ERR-DISPLAY.
    fn open(&mut self, name: &[u8], options: i32) -> Option<i32> {
        let od = &mut self.s.mq_object_descriptor;
        od.set_mqod_objectqmgrname(b"");
        od.set_mqod_objectname(name);
        let mut handle = 0;
        let options = options + OO_FAIL_IF_QUIESCING;
        let done = self.cics.mqopen(HCONN, od.as_bytes(), options, &mut handle);
        self.note(done);
        (done.comp_code == CC_OK).then_some(handle)
    }

    /// MQCLOSE, if it was opened; false if that failed. It stays open to
    /// the program either way, which keeps the handle.
    fn close(&mut self, queue: Option<i32>) -> bool {
        let Some(mut handle) = queue else {
            return true;
        };
        let done = self.cics.mqclose(HCONN, &mut handle, 0); // MQCO-NONE
        self.note(done);
        done.comp_code == CC_OK
    }

    /// MQPUT of MQ-BUFFER, all 1000 bytes, in the unit of work.
    fn put(&mut self, queue: Option<i32>) -> Answer {
        let md = &mut self.s.mq_message_descriptor;
        md.set_mqmd_format(b"MQSTR");
        md.set_mqmd_codedcharsetid(&literal(0)); // MQCCSI-Q-MGR
        let pmo = &mut self.s.mq_put_message_options;
        pmo.set_mqpmo_options(&literal(
            PMO_SYNCPOINT + PMO_DEFAULT_CONTEXT + PMO_FAIL_IF_QUIESCING,
        ));
        self.cics.mqput(
            HCONN,
            queue.unwrap_or(0),
            md.as_bytes_mut(),
            pmo.as_bytes_mut(),
            self.s.mq_buffer.as_bytes(),
        )
    }

    /// The codes of a call, in MQ-ERR-DISPLAY.
    fn note(&mut self, answer: Answer) {
        let e = &mut self.s.mq_err_display;
        e.set_mq_appl_condition_code(&literal(answer.comp_code));
        e.set_mq_appl_reason_code(&literal(answer.reason));
    }

    /// The queue and the message, in MQ-ERR-DISPLAY.
    fn say(&mut self, queue: &[u8], message: &[u8]) {
        let e = &mut self.s.mq_err_display;
        e.set_mq_appl_queue_name(queue);
        e.set_mq_appl_return_message(message);
    }

    /// The queues that were opened, closed in turn: false at the first that
    /// fails, the input queue on the error queue only.
    fn close_all(&mut self) -> Result<bool, Leave> {
        Ok(self.p5000_close_input_queue()
            && self.p5100_close_output_queue()
            && self.p5200_close_error_queue()?)
    }

    /// The reply to a request it cannot answer.
    fn refuse(&mut self, parts: &[&[u8]]) -> Result<(), Leave> {
        let said = [&b"INVALID REQUEST PARAMETERS "[..], &parts.concat()].concat();
        string_into(self.s.reply_message.as_bytes_mut(), &[&said]);
        self.p4100_put_reply()
    }

    /// `1000-CONTROL` (`app-vsam-mq/cbl/COACCT01.cbl:178-220`).
    ///
    /// ```text
    /// 012400 1000-CONTROL.
    /// 012500
    /// 013600      MOVE SPACES TO
    /// 013700                    INPUT-QUEUE-NAME
    /// 013800                    QMGR-NAME
    /// 013900                    QUEUE-MESSAGE
    /// 014000
    /// 014100      INITIALIZE MQ-ERR-DISPLAY
    /// 014200
    /// 014600     PERFORM 2100-OPEN-ERROR-QUEUE
    /// 015300******************************************************************
    /// 015400* GET THE QUEUE NAME WHICH STARTED THE TRANSACTION               *
    /// 015500******************************************************************
    /// 015600     EXEC CICS RETRIEVE
    /// 015700       INTO(MQTM)
    /// 015800       RESP(WS-CICS-RESP1-CD)
    /// 015900       RESP2(WS-CICS-RESP2-CD)
    /// 016000     END-EXEC
    /// 016100     IF WS-CICS-RESP1-CD =  DFHRESP(NORMAL)
    /// 016200       MOVE MQTM-QNAME  TO INPUT-QUEUE-NAME
    /// 016300       MOVE 'CARD.DEMO.REPLY.ACCT' TO REPLY-QUEUE-NAME
    /// 016400     ELSE
    /// 016500       MOVE 'CICS RETREIVE' TO MQ-ERROR-PARA
    /// 016600       MOVE WS-CICS-RESP1-CD TO WS-CICS-RESP1-CD-D
    /// 016700       MOVE WS-CICS-RESP2-CD TO WS-CICS-RESP2-CD
    /// 016800       STRING 'RESP: ', WS-CICS-RESP1-CD-D , WS-CICS-RESP2-CD-D,
    /// 016900              'END' DELIMITED BY SIZE
    /// 017000              INTO MQ-APPL-RETURN-MESSAGE
    /// 017100       END-STRING
    /// 017200
    ///              PERFORM 9000-ERROR
    /// 017400       PERFORM 8000-TERMINATION
    /// 017500     END-IF
    /// 014500
    /// 014800     PERFORM 2300-OPEN-INPUT-QUEUE
    /// 014900     PERFORM 2400-OPEN-OUTPUT-QUEUE
    /// 012700     PERFORM 3000-GET-REQUEST
    /// 012800     PERFORM 4000-MAIN-PROCESS UNTIL
    /// 012900             NO-MORE-MSGS
    /// 013000
    /// 013100     PERFORM 8000-TERMINATION.
    /// 013200
    /// 015000     .
    /// ```
    fn p1000_control(&mut self) -> Result<(), Leave> {
        let q = &mut self.s.queue_info;
        q.set_input_queue_name(b"");
        q.set_qmgr_name(b"");
        self.s.mq_err_display.initialize();

        self.p2100_open_error_queue()?;
        let into = self.s.mq_get_queue_message.as_bytes_mut();
        let (resp, _) = self.cics.retrieve(into);
        if resp == resp::NORMAL {
            let from = self.s.mq_get_queue_message.mqtm_qname();
            self.s.queue_info.set_input_queue_name(from);
            self.s
                .queue_info
                .set_reply_queue_name(b"CARD.DEMO.REPLY.ACCT");
        } else {
            let codes = &mut self.s.ws_cics_resp_cds;
            codes.set_ws_cics_resp1_cd_d(&literal(resp));
            // RESP2 is moved to itself: the message shows its VALUE, not it.
            let shown = [
                &b"RESP: "[..],
                &codes.as_bytes()[at(&CODES, "WS-CICS-RESP1-CD-D")],
                &codes.as_bytes()[at(&CODES, "WS-CICS-RESP2-CD-D")],
                b"END",
            ];
            let e = &mut self.s.mq_err_display;
            e.set_mq_error_para(b"CICS RETREIVE");
            let mut message = e.mq_appl_return_message().to_vec();
            string_into(&mut message, &shown);
            e.set_mq_appl_return_message(&message);
            self.p9000_error()?;
            self.p8000_termination()?;
        }

        self.p2300_open_input_queue()?;
        self.p2400_open_output_queue()?;
        self.p3000_get_request()?;
        while !self.no_more_msgs {
            self.p4000_main_process()?;
        }
        self.p8000_termination()
    }

    /// `2300-OPEN-INPUT-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:222-253`).
    ///
    /// ```text
    /// 017800 2300-OPEN-INPUT-QUEUE.
    /// 017900* OPEN-INPUT WILL OPEN A QUEUE FOR GET PROCESSING
    /// 018000
    /// 018400
    /// 018500     MOVE SPACES           TO MQOD-OBJECTQMGRNAME
    /// 018600     MOVE INPUT-QUEUE-NAME TO MQOD-OBJECTNAME
    /// 018700
    /// 018800     COMPUTE MQ-OPTIONS = MQOO-INPUT-SHARED
    /// 018900                        + MQOO-SAVE-ALL-CONTEXT
    /// 019000                        + MQOO-FAIL-IF-QUIESCING
    /// 019100
    /// 019200     CALL 'MQOPEN' USING QMGR-HANDLE-CONN
    /// 019300                         MQ-OBJECT-DESCRIPTOR
    /// 019400                         MQ-OPTIONS
    /// 019500                         MQ-HOBJ
    /// 019600                         MQ-CONDITION-CODE
    /// 019700                         MQ-REASON-CODE
    /// 019800
    /// 019900     EVALUATE MQ-CONDITION-CODE
    /// 020000         WHEN MQCC-OK
    /// 020100              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 020200              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 020300              MOVE MQ-HOBJ           TO INPUT-QUEUE-HANDLE
    /// 020400              SET  REPLY-QUEUE-OPEN  TO TRUE
    /// 020500         WHEN OTHER
    /// 020600              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 020700              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 020800              MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 020900              MOVE 'INP MQOPEN ERR'  TO MQ-APPL-RETURN-MESSAGE
    /// 021000              PERFORM 9000-ERROR
    /// 021100              PERFORM 8000-TERMINATION
    /// 021200     END-EVALUATE.
    /// ```
    fn p2300_open_input_queue(&mut self) -> Result<(), Leave> {
        let name = self.s.queue_info.input_queue_name().to_vec();
        match self.open(&name, OO_INPUT_SHARED + OO_SAVE_ALL_CONTEXT) {
            Some(handle) => self.input = Some(handle),
            None => {
                self.say(&name, b"INP MQOPEN ERR");
                self.p9000_error()?;
                self.p8000_termination()?;
            }
        }
        Ok(())
    }

    /// `2400-OPEN-OUTPUT-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:255-287`).
    ///
    /// ```text
    /// 021400 2400-OPEN-OUTPUT-QUEUE.
    /// 021500
    /// 021600* OPEN-OUTPUT WILL OPEN A QUEUE FOR PUT PROCESSING
    /// 021700
    /// 022100
    /// 022200     MOVE SPACES            TO MQOD-OBJECTQMGRNAME
    /// 022300     MOVE REPLY-QUEUE-NAME  TO MQOD-OBJECTNAME
    /// 022400
    /// 022500     COMPUTE MQ-OPTIONS = MQOO-OUTPUT
    /// 022600                        + MQOO-PASS-ALL-CONTEXT
    /// 022700                        + MQOO-FAIL-IF-QUIESCING
    /// 022800
    /// 022900     CALL 'MQOPEN' USING QMGR-HANDLE-CONN
    /// 023000                         MQ-OBJECT-DESCRIPTOR
    /// 023100                         MQ-OPTIONS
    /// 023200                         MQ-HOBJ
    /// 023300                         MQ-CONDITION-CODE
    /// 023400                         MQ-REASON-CODE
    /// 023500
    /// 023600     EVALUATE MQ-CONDITION-CODE
    /// 023700         WHEN MQCC-OK
    /// 023800              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 023900              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 024000              MOVE MQ-HOBJ           TO OUTPUT-QUEUE-HANDLE
    /// 024100              SET  RESP-QUEUE-OPEN   TO TRUE
    /// 024200         WHEN OTHER
    /// 024300              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 024400              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 024500              MOVE REPLY-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 024600              MOVE 'OUT MQOPEN ERR'  TO MQ-APPL-RETURN-MESSAGE
    /// 024700              PERFORM 9000-ERROR
    /// 024800              PERFORM 8000-TERMINATION
    /// 024900     END-EVALUATE.
    /// ```
    fn p2400_open_output_queue(&mut self) -> Result<(), Leave> {
        let name = self.s.queue_info.reply_queue_name().to_vec();
        match self.open(&name, OO_OUTPUT + OO_PASS_ALL_CONTEXT) {
            Some(handle) => self.output = Some(handle),
            None => {
                self.say(&name, b"OUT MQOPEN ERR");
                self.p9000_error()?;
                self.p8000_termination()?;
            }
        }
        Ok(())
    }

    /// `2100-OPEN-ERROR-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:289-322`).
    ///
    /// ```text
    /// 025100 2100-OPEN-ERROR-QUEUE.
    /// 025200
    /// 025300* OPEN-OUTPUT WILL OPEN A QUEUE FOR PUT PROCESSING
    /// 025400
    /// 025800
    /// 025900     MOVE 'CARD.DEMO.ERROR' TO ERROR-QUEUE-NAME
    /// 026000     MOVE SPACES            TO MQOD-OBJECTQMGRNAME
    /// 026100     MOVE ERROR-QUEUE-NAME  TO MQOD-OBJECTNAME
    /// 026200
    /// 026300     COMPUTE MQ-OPTIONS = MQOO-OUTPUT
    /// 026400                        + MQOO-PASS-ALL-CONTEXT
    /// 026500                        + MQOO-FAIL-IF-QUIESCING
    /// 026600
    /// 026700     CALL 'MQOPEN' USING QMGR-HANDLE-CONN
    /// 026800                         MQ-OBJECT-DESCRIPTOR
    /// 026900                         MQ-OPTIONS
    /// 027000                         MQ-HOBJ
    /// 027100                         MQ-CONDITION-CODE
    /// 027200                         MQ-REASON-CODE
    /// 027300
    /// 027400     EVALUATE MQ-CONDITION-CODE
    /// 027500         WHEN MQCC-OK
    /// 027600              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 027700              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 027800              MOVE MQ-HOBJ           TO ERROR-QUEUE-HANDLE
    /// 027900              SET  ERR-QUEUE-OPEN   TO TRUE
    /// 028000         WHEN OTHER
    /// 028100              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 028200              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 028300              MOVE ERROR-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 028400              MOVE 'ERR MQOPEN ERR'  TO MQ-APPL-RETURN-MESSAGE
    /// 028500              DISPLAY MQ-ERR-DISPLAY
    /// 028600              PERFORM 8000-TERMINATION
    /// 028700     END-EVALUATE.
    /// ```
    fn p2100_open_error_queue(&mut self) -> Result<(), Leave> {
        self.s.queue_info.set_error_queue_name(b"CARD.DEMO.ERROR");
        let name = self.s.queue_info.error_queue_name().to_vec();
        match self.open(&name, OO_OUTPUT + OO_PASS_ALL_CONTEXT) {
            Some(handle) => self.error = Some(handle),
            None => {
                self.say(&name, b"ERR MQOPEN ERR");
                self.cics.display(&[self.s.mq_err_display.as_bytes()]);
                self.p8000_termination()?;
            }
        }
        Ok(())
    }

    /// `4000-MAIN-PROCESS` (`app-vsam-mq/cbl/COACCT01.cbl:325-331`).
    ///
    /// ```text
    /// 029000 4000-MAIN-PROCESS.
    /// 029100     EXEC CICS
    /// 029200          SYNCPOINT
    /// 029300     END-EXEC
    /// 029400
    /// 029500     PERFORM 3000-GET-REQUEST
    /// 029600     .
    /// ```
    fn p4000_main_process(&mut self) -> Result<(), Leave> {
        let resp = self.cics.syncpoint(false);
        self.cics.unhandled(resp)?;
        self.p3000_get_request()
    }

    /// `3000-GET-REQUEST` (`app-vsam-mq/cbl/COACCT01.cbl:334-388`).
    ///
    /// ```text
    /// 029900 3000-GET-REQUEST.
    /// 030000* GET WILL GET A MESSAGE FROM THE QUEUE
    /// 030700*** ADDED 5000 MS (5 SECS) AS THE WAIT INTERVAL FOR GET
    /// 030800     MOVE 5000                            TO MQGMO-WAITINTERVAL
    /// 030900     MOVE SPACES                          TO MQ-CORRELID
    /// 031000     MOVE SPACES                          TO MQ-MSG-ID
    /// 031100     MOVE INPUT-QUEUE-NAME                TO MQ-QUEUE
    /// 031200     MOVE INPUT-QUEUE-HANDLE              TO MQ-HOBJ
    /// 031300     MOVE 1000                            TO MQ-BUFFER-LENGTH
    /// 031400     MOVE MQMI-NONE         TO MQMD-MSGID
    /// 031500     MOVE MQCI-NONE         TO MQMD-CORRELID
    /// 031500     INITIALIZE REQUEST-MSG-COPY  REPLACING NUMERIC BY ZEROES
    /// 031600
    /// 031700     COMPUTE MQGMO-OPTIONS = MQGMO-SYNCPOINT
    /// 031800                           + MQGMO-FAIL-IF-QUIESCING
    /// 031900                           + MQGMO-CONVERT
    /// 032000                           + MQGMO-WAIT
    /// 032100
    /// 032200     CALL 'MQGET'  USING MQ-HCONN
    /// 032300                         MQ-HOBJ
    /// 032400                         MQ-MESSAGE-DESCRIPTOR
    /// 032500                         MQ-GET-MESSAGE-OPTIONS
    /// 032600                         MQ-BUFFER-LENGTH
    /// 032700                         MQ-BUFFER
    /// 032800                         MQ-DATA-LENGTH
    /// 032900                         MQ-CONDITION-CODE
    /// 033000                         MQ-REASON-CODE
    /// 033100
    /// 033200
    /// 033300     IF MQ-CONDITION-CODE = MQCC-OK
    /// 033400        MOVE MQMD-MSGID        TO MQ-MSG-ID
    /// 033500        MOVE MQMD-CORRELID     TO MQ-CORRELID
    /// 033600        MOVE MQMD-REPLYTOQ     TO MQ-QUEUE-REPLY
    /// 033700        MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 033800        MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 033900        MOVE MQ-BUFFER         TO REQUEST-MESSAGE
    /// 034000        MOVE MQ-CORRELID       TO SAVE-CORELID
    /// 034100        MOVE MQ-QUEUE-REPLY    TO SAVE-REPLY2Q
    /// 034200        MOVE MQ-MSG-ID         TO SAVE-MSGID
    /// 034300        MOVE REQUEST-MESSAGE   TO REQUEST-MSG-COPY
    /// 034400        PERFORM 4000-PROCESS-REQUEST-REPLY
    /// 034500        ADD  1                 TO MQ-MSG-COUNT
    /// 034600     ELSE
    /// 034700        IF MQ-REASON-CODE  =  MQRC-NO-MSG-AVAILABLE
    /// 034800          SET NO-MORE-MSGS             TO  TRUE
    /// 034900
    /// 035000        ELSE
    /// 035100           MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 035200           MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 035300           MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 035400           MOVE 'INP MQGET ERR:'  TO MQ-APPL-RETURN-MESSAGE
    /// 035500           PERFORM 9000-ERROR
    /// 035600           PERFORM 8000-TERMINATION
    /// 035700       END-IF
    /// 035800     END-IF.
    /// ```
    fn p3000_get_request(&mut self) -> Result<(), Leave> {
        let md = &mut self.s.mq_message_descriptor;
        md.set_mqmd_msgid(&NONE);
        md.set_mqmd_correlid(&NONE);
        let gmo = &mut self.s.mq_get_message_options;
        gmo.set_mqgmo_waitinterval(&literal(5000)); // 5 seconds
        gmo.set_mqgmo_options(&literal(
            GMO_SYNCPOINT + GMO_FAIL_IF_QUIESCING + GMO_CONVERT + GMO_WAIT,
        ));
        self.s.request_msg_copy.set_ws_key(&literal(0));

        // The buffer keeps what it held past the end of a shorter message.
        let mut length = 0;
        let got = self.cics.mqget(
            HCONN,
            self.input.unwrap_or(0),
            md.as_bytes_mut(),
            gmo.as_bytes_mut(),
            self.s.mq_buffer.as_bytes_mut(),
            &mut length,
        );
        if got.comp_code == CC_OK {
            self.save_msgid.copy_from_slice(md.mqmd_msgid());
            self.save_correlid.copy_from_slice(md.mqmd_correlid());
            self.note(got);
            let message = self.s.mq_buffer.as_bytes();
            self.s.request_msg_copy.set_request_msg_copy(message);
            self.p4000_process_request_reply()?;
        } else if got.reason == RC_NO_MSG_AVAILABLE {
            self.no_more_msgs = true;
        } else {
            self.note(got);
            let name = self.s.queue_info.input_queue_name().to_vec();
            self.say(&name, b"INP MQGET ERR:");
            self.p9000_error()?;
            self.p8000_termination()?;
        }
        Ok(())
    }

    /// `4000-PROCESS-REQUEST-REPLY` (`app-vsam-mq/cbl/COACCT01.cbl:390-460`).
    ///
    /// ```text
    /// 036000 4000-PROCESS-REQUEST-REPLY.
    /// 036100     MOVE SPACES TO REPLY-MESSAGE
    /// 036100     INITIALIZE WS-DATE-TIME REPLACING NUMERIC BY ZEROES
    /// 036100     IF WS-FUNC = 'INQA' AND WS-KEY > ZEROES
    ///               MOVE WS-KEY       TO  WS-CARD-RID-ACCT-ID
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-ACCTFILENAME)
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
    ///                     MOVE ACCT-ID          TO WS-ACCT-ID
    ///                     MOVE ACCT-ACTIVE-STATUS
    ///                                           TO WS-ACCT-ACTIVE-STATUS
    ///                     MOVE ACCT-CURR-BAL    TO WS-ACCT-CURR-BAL
    ///                     MOVE ACCT-CREDIT-LIMIT
    ///                                           TO WS-ACCT-CREDIT-LIMIT
    ///                     MOVE ACCT-CASH-CREDIT-LIMIT
    ///                                           TO WS-ACCT-CASH-CREDIT-LIMIT
    ///                     MOVE ACCT-OPEN-DATE   TO WS-ACCT-OPEN-DATE
    ///                     MOVE ACCT-EXPIRAION-DATE
    ///                                           TO WS-ACCT-EXPIRAION-DATE
    ///                     MOVE ACCT-REISSUE-DATE
    ///                                           TO WS-ACCT-REISSUE-DATE
    ///                     MOVE ACCT-CURR-CYC-CREDIT
    ///                                           TO WS-ACCT-CURR-CYC-CREDIT
    ///                     MOVE ACCT-CURR-CYC-DEBIT
    ///                                           TO WS-ACCT-CURR-CYC-DEBIT
    ///                     MOVE ACCT-GROUP-ID    TO WS-ACCT-GROUP-ID
    ///                     MOVE WS-ACCT-RESPONSE TO REPLY-MESSAGE
    ///                     PERFORM 4100-PUT-REPLY
    ///                WHEN DFHRESP(NOTFND)
    ///                     STRING 'INVALID REQUEST PARAMETERS '
    ///                            'ACCT ID : 'WS-KEY
    ///                            DELIMITED BY SIZE
    ///                            INTO
    ///                            REPLY-MESSAGE
    ///                     END-STRING
    ///                     PERFORM 4100-PUT-REPLY
    ///       *
    ///                WHEN OTHER
    /// 017200
    /// 035100           MOVE WS-RESP-CD        TO MQ-APPL-CONDITION-CODE
    /// 035200           MOVE WS-REAS-CD        TO MQ-APPL-REASON-CODE
    /// 035300           MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 035400           MOVE 'ERROR WHILE READING ACCTFILE'
    /// 035400                                  TO MQ-APPL-RETURN-MESSAGE
    ///                   PERFORM 9000-ERROR
    /// 017400            PERFORM 8000-TERMINATION
    ///       *           PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            ELSE
    ///                     STRING 'INVALID REQUEST PARAMETERS '
    ///                            'ACCT ID : 'WS-KEY
    ///                            'FUNCTION : 'WS-FUNC
    ///                            DELIMITED BY SIZE
    ///                            INTO
    ///                            REPLY-MESSAGE
    ///                     END-STRING
    ///                     PERFORM 4100-PUT-REPLY
    /// 036100     END-IF
    /// 036100
    /// 036100
    /// 036800     .
    /// ```
    fn p4000_process_request_reply(&mut self) -> Result<(), Leave> {
        self.s.reply_message.set_reply_message(b"");
        self.s.ws_date_time.set_ws_abs_time(&literal(0));
        let asked = &self.s.request_msg_copy;
        let key = asked.as_bytes()[at(&REQUEST, "WS-KEY")].to_vec();
        let func = asked.ws_func().to_vec();
        if func != b"INQA" || asked.ws_key_stored().whole() == 0 {
            return self.refuse(&[b"ACCT ID : ", &key, b"FUNCTION : ", &func]);
        }
        let v = &mut self.s.ws_variables;
        v.move_ws_card_rid_acct_id(&mut asked.ws_key_stored());
        let a = &mut self.s.account_record;
        let resp = self.cics.read(
            v.lit_acctfilename(),
            v.ws_card_rid_acct_id_x(),
            a.as_bytes_mut(),
            false,
        );
        match resp {
            resp::NORMAL => {
                let r = &mut self.s.ws_acct_response;
                r.move_ws_acct_id(&mut a.acct_id_stored());
                r.set_ws_acct_active_status(a.acct_active_status());
                r.move_ws_acct_curr_bal(&mut a.acct_curr_bal_stored());
                r.move_ws_acct_credit_limit(&mut a.acct_credit_limit_stored());
                r.move_ws_acct_cash_credit_limit(&mut a.acct_cash_credit_limit_stored());
                r.set_ws_acct_open_date(a.acct_open_date());
                r.set_ws_acct_expiraion_date(a.acct_expiraion_date());
                r.set_ws_acct_reissue_date(a.acct_reissue_date());
                r.move_ws_acct_curr_cyc_credit(&mut a.acct_curr_cyc_credit_stored());
                r.move_ws_acct_curr_cyc_debit(&mut a.acct_curr_cyc_debit_stored());
                r.set_ws_acct_group_id(a.acct_group_id());
                self.s.reply_message.set_reply_message(r.as_bytes());
                self.p4100_put_reply()
            }
            resp::NOTFND => self.refuse(&[b"ACCT ID : ", &key]),
            _ => {
                let (comp_code, reason) = (resp, self.cics.eib.resp2());
                self.note(Answer { comp_code, reason });
                let name = self.s.queue_info.input_queue_name().to_vec();
                self.say(&name, b"ERROR WHILE READING ACCTFILE");
                self.p9000_error()?;
                self.p8000_termination()
            }
        }
    }

    /// `4100-PUT-REPLY` (`app-vsam-mq/cbl/COACCT01.cbl:462-499`).
    ///
    /// ```text
    /// 037000 4100-PUT-REPLY.
    /// 037100
    /// 037200* PUT WILL PUT A MESSAGE ON THE QUEUE AND CONVERT IT TO A STRING
    /// 037300
    /// 037600
    /// 037700     MOVE REPLY-MESSAGE                TO MQ-BUFFER
    /// 037800     MOVE 1000                         TO MQ-BUFFER-LENGTH
    /// 037900     MOVE SAVE-MSGID                   TO MQMD-MSGID
    /// 038000     MOVE SAVE-CORELID                 TO MQMD-CORRELID
    /// 038100     MOVE MQFMT-STRING                 TO MQMD-FORMAT
    /// 038200
    /// 038300     COMPUTE MQMD-CODEDCHARSETID      =  MQCCSI-Q-MGR
    /// 038400
    /// 038500     COMPUTE MQPMO-OPTIONS = MQPMO-SYNCPOINT
    /// 038600                           + MQPMO-DEFAULT-CONTEXT
    /// 038700                           + MQPMO-FAIL-IF-QUIESCING
    /// 038800
    /// 038900     CALL 'MQPUT'  USING MQ-HCONN
    /// 039000                         OUTPUT-QUEUE-HANDLE
    /// 039100                         MQ-MESSAGE-DESCRIPTOR
    /// 039200                         MQ-PUT-MESSAGE-OPTIONS
    /// 039300                         MQ-BUFFER-LENGTH
    /// 039400                         MQ-BUFFER
    /// 039500                         MQ-CONDITION-CODE
    /// 039600                         MQ-REASON-CODE
    /// 039700
    /// 039800     EVALUATE MQ-CONDITION-CODE
    /// 039900         WHEN MQCC-OK
    /// 040000              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 040100              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 040200         WHEN OTHER
    /// 040300              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 040400              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 040500              MOVE REPLY-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 040600              MOVE 'MQPUT ERR'       TO MQ-APPL-RETURN-MESSAGE
    /// 040700              PERFORM 9000-ERROR
    /// 040800              PERFORM 8000-TERMINATION
    /// 040900     END-EVALUATE.
    /// ```
    fn p4100_put_reply(&mut self) -> Result<(), Leave> {
        let reply = self.s.reply_message.as_bytes();
        self.s.mq_buffer.set_mq_buffer(reply);
        let md = &mut self.s.mq_message_descriptor;
        md.set_mqmd_msgid(&self.save_msgid);
        md.set_mqmd_correlid(&self.save_correlid);
        let put = self.put(self.output);
        self.note(put);
        if put.comp_code != CC_OK {
            let name = self.s.queue_info.reply_queue_name().to_vec();
            self.say(&name, b"MQPUT ERR");
            self.p9000_error()?;
            self.p8000_termination()?;
        }
        Ok(())
    }

    /// `9000-ERROR` (`app-vsam-mq/cbl/COACCT01.cbl:501-537`).
    ///
    /// ```text
    /// 041100 9000-ERROR.
    /// 041200* PUT WILL PUT A MESSAGE ON THE QUEUE AND CONVERT IT TO A STRING
    /// 041300
    /// 041600
    /// 041700     MOVE MQ-ERR-DISPLAY               TO ERROR-MESSAGE,
    /// 041800     MOVE ERROR-MESSAGE                TO MQ-BUFFER
    /// 041900     MOVE 1000                         TO MQ-BUFFER-LENGTH
    /// 042200     MOVE MQFMT-STRING                 TO MQMD-FORMAT
    /// 042300
    /// 042400     COMPUTE MQMD-CODEDCHARSETID      =  MQCCSI-Q-MGR
    /// 042500
    /// 042600     COMPUTE MQPMO-OPTIONS = MQPMO-SYNCPOINT
    /// 042700                           + MQPMO-DEFAULT-CONTEXT
    /// 042800                           + MQPMO-FAIL-IF-QUIESCING
    /// 042900
    /// 043000     CALL 'MQPUT'  USING MQ-HCONN
    /// 043100                         ERROR-QUEUE-HANDLE
    /// 043200                         MQ-MESSAGE-DESCRIPTOR
    /// 043300                         MQ-PUT-MESSAGE-OPTIONS
    /// 043400                         MQ-BUFFER-LENGTH
    /// 043500                         MQ-BUFFER
    /// 043600                         MQ-CONDITION-CODE
    /// 043700                         MQ-REASON-CODE
    /// 043800
    /// 043900     EVALUATE MQ-CONDITION-CODE
    /// 044000         WHEN MQCC-OK
    /// 044100              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 044200              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 044300         WHEN OTHER
    /// 044400              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 044500              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 044600              MOVE ERROR-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 044700              MOVE 'MQPUT ERR'       TO MQ-APPL-RETURN-MESSAGE
    /// 044800              DISPLAY MQ-ERR-DISPLAY
    /// 044900              PERFORM 8000-TERMINATION
    /// 045000     END-EVALUATE.
    /// 045100     .
    /// ```
    fn p9000_error(&mut self) -> Result<(), Leave> {
        let message = self.s.mq_err_display.as_bytes();
        self.s.mq_buffer.set_mq_buffer(message);
        let put = self.put(self.error);
        self.note(put);
        if put.comp_code != CC_OK {
            let name = self.s.queue_info.error_queue_name().to_vec();
            self.say(&name, b"MQPUT ERR");
            self.cics.display(&[self.s.mq_err_display.as_bytes()]);
            self.p8000_termination()?;
        }
        Ok(())
    }

    /// `8000-TERMINATION` (`app-vsam-mq/cbl/COACCT01.cbl:538-550`).
    ///
    /// ```text
    /// 045200 8000-TERMINATION.
    /// 045300
    /// 045400     IF REPLY-QUEUE-OPEN
    /// 045500        PERFORM 5000-CLOSE-INPUT-QUEUE
    /// 045600     END-IF
    /// 045700     IF RESP-QUEUE-OPEN
    /// 045800        PERFORM 5100-CLOSE-OUTPUT-QUEUE
    /// 045900     END-IF
    /// 046000     IF ERR-QUEUE-OPEN
    /// 046100        PERFORM 5200-CLOSE-ERROR-QUEUE
    /// 046200     END-IF
    /// 046300     EXEC CICS RETURN END-EXEC
    /// 046400     GOBACK.
    /// ```
    fn p8000_termination(&mut self) -> Result<(), Leave> {
        // A CLOSE that fails performs this paragraph again, and it never comes
        // back: it closes every queue once more, and one that is closed
        // already fails for good. Then the original never ends, nor does this.
        while !self.close_all()? {}
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `5000-CLOSE-INPUT-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:552-573`).
    ///
    /// ```text
    /// 046600 5000-CLOSE-INPUT-QUEUE.
    /// 046700     MOVE INPUT-QUEUE-NAME           TO MQ-QUEUE
    /// 046800     MOVE INPUT-QUEUE-HANDLE         TO MQ-HOBJ
    /// 046900     COMPUTE MQ-OPTIONS = MQCO-NONE
    /// 047000
    /// 047100     CALL 'MQCLOSE' USING MQ-HCONN
    /// 047200                          MQ-HOBJ
    /// 047300                          MQ-OPTIONS
    /// 047400                          MQ-CONDITION-CODE
    /// 047500                          MQ-REASON-CODE
    /// 047600
    /// 047700     EVALUATE MQ-CONDITION-CODE
    /// 047800         WHEN MQCC-OK
    /// 047900              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 048000              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 048100         WHEN OTHER
    /// 048200              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 048300              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 048400              MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 048500              MOVE 'MQCLOSE ERR'     TO MQ-APPL-RETURN-MESSAGE
    /// 048600              PERFORM 8000-TERMINATION
    /// 048700     END-EVALUATE.
    /// ```
    fn p5000_close_input_queue(&mut self) -> bool {
        let done = self.close(self.input);
        if !done {
            let name = self.s.queue_info.input_queue_name().to_vec();
            self.say(&name, b"MQCLOSE ERR");
        }
        done
    }

    /// `5100-CLOSE-OUTPUT-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:574-595`).
    ///
    /// ```text
    /// 048800 5100-CLOSE-OUTPUT-QUEUE.
    /// 048900     MOVE REPLY-QUEUE-NAME            TO MQ-QUEUE
    /// 049000     MOVE OUTPUT-QUEUE-HANDLE         TO MQ-HOBJ
    /// 049100     COMPUTE MQ-OPTIONS = MQCO-NONE
    /// 049200
    /// 049300     CALL 'MQCLOSE' USING MQ-HCONN
    /// 049400                          MQ-HOBJ
    /// 049500                          MQ-OPTIONS
    /// 049600                          MQ-CONDITION-CODE
    /// 049700                          MQ-REASON-CODE
    /// 049800
    /// 049900     EVALUATE MQ-CONDITION-CODE
    /// 050000         WHEN MQCC-OK
    /// 050100              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 050200              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 050300         WHEN OTHER
    /// 050400              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 050500              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 050600              MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 050700              MOVE 'MQCLOSE ERR'     TO MQ-APPL-RETURN-MESSAGE
    /// 050800              PERFORM 8000-TERMINATION
    /// 050900     END-EVALUATE.
    /// ```
    fn p5100_close_output_queue(&mut self) -> bool {
        let done = self.close(self.output);
        if !done {
            // It names the input queue, not its own.
            let name = self.s.queue_info.input_queue_name().to_vec();
            self.say(&name, b"MQCLOSE ERR");
        }
        done
    }

    /// `5200-CLOSE-ERROR-QUEUE` (`app-vsam-mq/cbl/COACCT01.cbl:597-619`).
    ///
    /// ```text
    /// 051100 5200-CLOSE-ERROR-QUEUE.
    /// 051200     MOVE ERROR-QUEUE-NAME          TO MQ-QUEUE
    /// 051300     MOVE ERROR-QUEUE-HANDLE         TO MQ-HOBJ
    /// 051400     COMPUTE MQ-OPTIONS = MQCO-NONE
    /// 051500
    /// 051600     CALL 'MQCLOSE' USING MQ-HCONN
    /// 051700                          MQ-HOBJ
    /// 051800                          MQ-OPTIONS
    /// 051900                          MQ-CONDITION-CODE
    /// 052000                          MQ-REASON-CODE
    /// 052100
    /// 052200     EVALUATE MQ-CONDITION-CODE
    /// 052300         WHEN MQCC-OK
    /// 052400              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 052500              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 052600         WHEN OTHER
    /// 052700              MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE
    /// 052800              MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE
    /// 052900              MOVE ERROR-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME
    /// 053000              MOVE 'MQCLOSE ERR'     TO MQ-APPL-RETURN-MESSAGE
    /// 053100              PERFORM 9000-ERROR
    /// 053200              PERFORM 8000-TERMINATION
    /// 053300     END-EVALUATE.
    /// ```
    fn p5200_close_error_queue(&mut self) -> Result<bool, Leave> {
        let done = self.close(self.error);
        if !done {
            let name = self.s.queue_info.error_queue_name().to_vec();
            self.say(&name, b"MQCLOSE ERR");
            self.p9000_error()?;
        }
        Ok(done)
    }
}
