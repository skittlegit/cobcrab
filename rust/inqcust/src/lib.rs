//! INQCUST, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/INQCUST.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source; those that are only
//! EXIT, and those nothing performs, are left out. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

use cbsa::{binary, report, rollback_failed, signed};
use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::{digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

/// A whole number of a field.
fn whole(field: &Field) -> i128 {
    let shown = field.decimal().to_string();
    shown.parse().expect("a whole number")
}

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run INQCUST in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<269>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"INQCUST", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/INQCUST.cbl:165`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// INQCUST-INQ-SUCCESS of a customer not found, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_inqcust_inq_success(b"N");
        self.s.dfhcommarea.set_inqcust_inq_fail_cd(why);
    }

    /// A command that gave `resp`, again after three seconds while the file
    /// is out of reach (SYSIDERR), 100 times at most.
    fn again(&mut self, mut resp: i32, command: impl Fn(&mut Self) -> i32) -> Result<i32, Leave> {
        for _ in 0..100 {
            if resp != resp::SYSIDERR {
                break;
            }
            let delayed = self.cics.delay(b"3");
            self.cics.unhandled(delayed)?;
            resp = command(self);
        }
        Ok(resp)
    }

    fn retried(&mut self, command: impl Fn(&mut Self) -> i32) -> Result<i32, Leave> {
        let resp = command(self);
        self.again(resp, command)
    }

    fn read_customer(&mut self) -> i32 {
        let key = self.s.customer_ky.as_bytes();
        let into = self.s.output_data.as_bytes_mut();
        self.cics.read(b"CUSTOMER", key, into, false)
    }

    /// COMPUTE RANDOM-CUSTOMER = ((NCS-CUST-NO-VALUE - 1) * r) + 1, for an
    /// `r` in billionths.
    fn random_customer(&mut self, r: i64) {
        let highest = self.s.ncs_cust_no_stuff.ncs_cust_no_value();
        let highest: i128 = whole(&highest.expect("a COMP item"));
        let one = 1_000_000_000;
        let number = ((highest - 1) * i128::from(r) + one) / one % 10_000_000_000;
        self.s
            .random_customer
            .set_random_customer(&literal(number as i64));
    }

    /// `PREMIERE` (`src/base/cobol_src/INQCUST.cbl:166-166`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.p010()
    }

    /// `P010` (`src/base/cobol_src/INQCUST.cbl:167-240`).
    ///
    /// ```text
    ///        P010.
    ///       *
    ///       *    Set up abend handling
    ///       *
    ///            EXEC CICS HANDLE ABEND
    ///               LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///            MOVE '0' TO INQCUST-INQ-FAIL-CD
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE.
    ///            MOVE INQCUST-CUSTNO TO REQUIRED-CUST-NUMBER.
    ///       *
    ///       *    Is the incoming CUSTOMER number set to 0's, 9's or
    ///       *    an actual value?
    ///       *
    ///       *    If the incoming CUSTOMER number is 0's (random
    ///       *    customer) or the incoming CUSTOMER number is 9's
    ///       *    (the last valid CUSTOMER in use) then access the
    ///       *    named counter server to get the last
    ///       *    CUSTOMER-NUMBER in use.
    ///       *
    ///            IF INQCUST-CUSTNO = 0000000000 OR INQCUST-CUSTNO = 9999999999
    ///               PERFORM READ-CUSTOMER-NCS
    ///       D       DISPLAY 'CUST NO RETURNED FROM NCS=' NCS-CUST-NO-VALUE
    ///               IF INQCUST-INQ-SUCCESS = 'Y'
    ///                 MOVE NCS-CUST-NO-VALUE TO REQUIRED-CUST-NUMBER
    ///               ELSE
    ///                 PERFORM GET-ME-OUT-OF-HERE
    ///               END-IF
    ///            END-IF.
    ///       *
    ///       * For a random customer generate a CUSTOMER number
    ///       * randomly which is less than the highest CUSTOMER
    ///       * number that is currently in use.
    ///       *
    ///            IF INQCUST-CUSTNO = 0000000000
    ///               PERFORM GENERATE-RANDOM-CUSTOMER
    ///               MOVE RANDOM-CUSTOMER TO REQUIRED-CUST-NUMBER
    ///            END-IF.
    ///            MOVE 'N' TO EXIT-VSAM-READ.
    ///            MOVE 'N' TO EXIT-DB2-READ.
    ///            MOVE 'N' TO WS-D-RETRIED.
    ///            MOVE 'N' TO WS-V-RETRIED.
    ///       *
    ///       *          Get the customer information
    ///       *
    ///            PERFORM READ-CUSTOMER-VSAM
    ///              UNTIL EXIT-VSAM-READ = 'Y'.
    ///       *
    ///       * Return the CUSTOMER data in the commarea.
    ///       *
    ///            IF INQCUST-INQ-SUCCESS = 'Y'
    ///              MOVE '0' TO INQCUST-INQ-FAIL-CD
    ///              MOVE CUSTOMER-EYECATCHER OF OUTPUT-DATA
    ///                 TO INQCUST-EYE
    ///              MOVE CUSTOMER-SORTCODE OF OUTPUT-DATA
    ///                 TO INQCUST-SCODE
    ///              MOVE CUSTOMER-NUMBER OF OUTPUT-DATA
    ///                 TO INQCUST-CUSTNO
    ///              MOVE CUSTOMER-NAME OF OUTPUT-DATA
    ///                 TO INQCUST-NAME
    ///              MOVE CUSTOMER-ADDRESS OF OUTPUT-DATA
    ///                 TO INQCUST-ADDR
    ///              MOVE CUSTOMER-DATE-OF-BIRTH OF OUTPUT-DATA
    ///                 TO INQCUST-DOB
    ///              MOVE CUSTOMER-CREDIT-SCORE OF OUTPUT-DATA
    ///                 TO INQCUST-CREDIT-SCORE
    ///              MOVE CUSTOMER-CS-REVIEW-DATE OF OUTPUT-DATA
    ///                 TO INQCUST-CS-REVIEW-DT
    ///            END-IF.
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn p010(&mut self) -> Result<(), Leave> {
        self.cics.handle("ABEND LABEL");
        let c = &mut self.s.dfhcommarea;
        c.set_inqcust_inq_success(b"N");
        c.set_inqcust_inq_fail_cd(b"0");
        let k = &mut self.s.customer_ky;
        k.set_required_sort_code(&digits(self.s.sortcode.as_bytes(), 6));
        k.move_required_cust_number(&mut c.inqcust_custno_stored());
        let asked = c.inqcust_custno_stored().whole();
        if asked == 0 || asked == 9_999_999_999 {
            self.read_customer_ncs()?;
            if self.s.dfhcommarea.inqcust_inq_success() != b"Y" {
                return self.get_me_out_of_here();
            }
            let last = self.s.ncs_cust_no_stuff.ncs_cust_no_value();
            let last = last.expect("a COMP item");
            self.s.customer_ky.set_required_cust_number(&last);
        }
        if asked == 0 {
            self.generate_random_customer()?;
            let mut random = self.s.random_customer.random_customer_stored();
            self.s.customer_ky.move_required_cust_number(&mut random);
        }
        self.s.exit_vsam_read.set_exit_vsam_read(b"N");
        self.s.exit_db2_read.set_exit_db2_read(b"N");
        self.s.ws_d_retried.set_ws_d_retried(b"N");
        self.s.ws_v_retried.set_ws_v_retried(b"N");
        while self.s.exit_vsam_read.exit_vsam_read() != b"Y" {
            self.read_customer_vsam()?;
        }
        let (o, c) = (&self.s.output_data, &mut self.s.dfhcommarea);
        if c.inqcust_inq_success() == b"Y" {
            c.set_inqcust_inq_fail_cd(b"0");
            c.set_inqcust_eye(o.customer_eyecatcher());
            c.set_inqcust_scode(&o.customer_sortcode_stored().bytes);
            c.move_inqcust_custno(&mut o.customer_number_stored());
            c.set_inqcust_name(o.customer_name());
            c.set_inqcust_addr(o.customer_address());
            c.set_inqcust_dob(&o.customer_date_of_birth_stored().bytes);
            c.move_inqcust_credit_score(&mut o.customer_credit_score_stored());
            c.set_inqcust_cs_review_dt(&o.customer_cs_review_date_stored().bytes);
        }
        self.get_me_out_of_here()
    }

    /// `READ-CUSTOMER-NCS` (`src/base/cobol_src/INQCUST.cbl:246-246`).
    ///
    /// ```text
    ///        READ-CUSTOMER-NCS SECTION.
    /// ```
    fn read_customer_ncs(&mut self) -> Result<(), Leave> {
        self.rcn010()
    }

    /// `RCN010` (`src/base/cobol_src/INQCUST.cbl:247-254`).
    ///
    /// ```text
    ///        RCN010.
    ///       *
    ///       *    Retrieve the last CUSTOMER number in use
    ///       *
    ///            PERFORM GET-LAST-CUSTOMER-VSAM
    ///            IF INQCUST-INQ-SUCCESS = 'Y'
    ///              MOVE REQUIRED-CUST-NUMBER2 TO NCS-CUST-NO-VALUE
    ///            END-IF.
    /// ```
    fn rcn010(&mut self) -> Result<(), Leave> {
        self.get_last_customer_vsam()?;
        if self.s.dfhcommarea.inqcust_inq_success() == b"Y" {
            let last = self.s.customer_ky2.required_cust_number2_stored().whole();
            self.s
                .ncs_cust_no_stuff
                .set_ncs_cust_no_value(&literal(last));
        }
        Ok(())
    }

    /// `READ-CUSTOMER-VSAM` (`src/base/cobol_src/INQCUST.cbl:258-258`).
    ///
    /// ```text
    ///        READ-CUSTOMER-VSAM SECTION.
    /// ```
    fn read_customer_vsam(&mut self) -> Result<(), Leave> {
        self.rcv010()
    }

    /// `RCV010` (`src/base/cobol_src/INQCUST.cbl:259-422`).
    ///
    /// ```text
    ///        RCV010.
    ///       *
    ///       *    Read the VSAM CUSTOMER file
    ///       *
    ///            INITIALIZE OUTPUT-DATA.
    ///
    ///            EXEC CICS READ FILE('CUSTOMER')
    ///                 RIDFLD(CUSTOMER-KY)
    ///                 INTO(OUTPUT-DATA)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that the READ was successful. If it was
    ///       *    exit this loop
    ///       *
    ///            IF WS-CICS-RESP = DFHRESP(NORMAL)
    ///               MOVE 'Y' TO EXIT-VSAM-READ
    ///               MOVE 'Y' TO INQCUST-INQ-SUCCESS
    ///               GO TO RCV999
    ///            END-IF.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS READ FILE('CUSTOMER')
    ///                     RIDFLD(CUSTOMER-KY)
    ///                     INTO(OUTPUT-DATA)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                   END-EXEC
    ///
    ///                   IF WS-CICS-RESP = DFHRESP(NORMAL)
    ///                      MOVE 'Y' TO EXIT-VSAM-READ
    ///                      MOVE 'Y' TO INQCUST-INQ-SUCCESS
    ///                      GO TO RCV999
    ///                   END-IF
    ///               END-PERFORM
    ///            END-IF.
    ///
    ///       * If the customer record was NOT found and the incoming
    ///       * customer was 0000000000 (i.e. generate a random
    ///       * customer number) then have another go at generating a
    ///       * different random customer number and try reading that.
    ///       *
    ///            IF WS-CICS-RESP = DFHRESP(NOTFND) AND
    ///               INQCUST-CUSTNO = 0000000000
    ///             IF INQCUST-RETRY < 1000
    ///                 PERFORM GENERATE-RANDOM-CUSTOMER-AGAIN
    ///                 MOVE RANDOM-CUSTOMER TO REQUIRED-CUST-NUMBER
    ///                 GO TO RCV999
    ///               ELSE
    ///                 MOVE 'Y' TO EXIT-VSAM-READ
    ///                 MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///                 MOVE '1' TO INQCUST-INQ-FAIL-CD
    ///                 GO TO RCV999
    ///               END-IF
    ///            END-IF.
    ///            IF WS-CICS-RESP = DFHRESP(NOTFND) AND
    ///            INQCUST-CUSTNO = 9999999999 AND
    ///            WS-V-RETRIED = 'N'
    ///               PERFORM GET-LAST-CUSTOMER-VSAM
    ///       D       DISPLAY 'CUSTOMER NUMBER RETURNED FROM NCS IS='
    ///       D           NCS-CUST-NO-VALUE
    ///               MOVE NCS-CUST-NO-VALUE TO REQUIRED-CUST-NUMBER
    ///               MOVE 'Y' TO WS-V-RETRIED
    ///               GO TO RCV999
    ///            END-IF.
    ///       *
    ///       *    If the customer record was NOT found
    ///       *    we must return the customer number with an initialised
    ///       *    output record (this will indicate that the supplied
    ///       *    customer number was a dud.
    ///       *
    ///            IF (WS-CICS-RESP = DFHRESP(NOTFND)
    ///                 AND INQCUST-CUSTNO NOT = 9999999999)
    ///                 AND (WS-CICS-RESP = DFHRESP(NOTFND)
    ///                 AND INQCUST-CUSTNO NOT = 0000000000)
    ///               MOVE REQUIRED-CUST-NUMBER TO CUSTOMER-NUMBER
    ///                                            OF OUTPUT-DATA
    ///               MOVE 'Y' TO EXIT-VSAM-READ
    ///               MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///               MOVE '1' TO INQCUST-INQ-FAIL-CD
    ///               MOVE SPACES TO INQCUST-ADDR
    ///               MOVE SPACES TO INQCUST-NAME
    ///               GO TO RCV999
    ///            END-IF.
    ///
    ///       *
    ///       *    If something else went wrong all we can do is report it
    ///       *    and abend
    ///       *
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE EIBRESP    TO ABND-RESPCODE
    ///               MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *       Get supplemental information
    ///       *
    ///               EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///               END-EXEC
    ///
    ///               MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///               MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///               PERFORM POPULATE-TIME-DATE
    ///
    ///               MOVE WS-ORIG-DATE TO ABND-DATE
    ///               STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'CVR1'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'RCV010 - CUSTOMER VSAM RECORD KEY='
    ///                     DELIMITED BY SIZE,
    ///                     CUSTOMER-KY DELIMITED SIZE,
    ///                     ' GAVE VSAM RC=' DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'CUSTOMER VSAM RECORD KEY='
    ///                   CUSTOMER-KY ' GAVE VSAM RC='
    ///                   WS-CICS-RESP
    ///
    ///               IF WS-V-RETRIED = 'Y'
    ///                  DISPLAY 'ON A RETRY'
    ///               END-IF
    ///
    ///               EXEC CICS ABEND ABCODE('CVR1')
    ///                  CANCEL
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn rcv010(&mut self) -> Result<(), Leave> {
        self.s.output_data.initialize();
        let resp = self.retried(Self::read_customer)?;
        if resp == resp::NORMAL {
            self.s.exit_vsam_read.set_exit_vsam_read(b"Y");
            self.s.dfhcommarea.set_inqcust_inq_success(b"Y");
            return Ok(());
        }
        let asked = self.s.dfhcommarea.inqcust_custno_stored().whole();
        let retried = self.s.ws_v_retried.ws_v_retried() == b"Y";
        if resp == resp::NOTFND {
            match asked {
                // Any customer: another one, a thousand times at most.
                0 => {
                    if self.s.inqcust_retry.inqcust_retry_stored().whole() < 1000 {
                        self.generate_random_customer_again()?;
                        let mut random = self.s.random_customer.random_customer_stored();
                        self.s.customer_ky.move_required_cust_number(&mut random);
                    } else {
                        self.s.exit_vsam_read.set_exit_vsam_read(b"Y");
                        self.failed(b"1");
                    }
                    return Ok(());
                }
                // The last customer, gone since: the last one now, once.
                9_999_999_999 if !retried => {
                    self.get_last_customer_vsam()?;
                    let last = self.s.ncs_cust_no_stuff.ncs_cust_no_value();
                    let last = last.expect("a COMP item");
                    self.s.customer_ky.set_required_cust_number(&last);
                    self.s.ws_v_retried.set_ws_v_retried(b"Y");
                    return Ok(());
                }
                9_999_999_999 => {}
                _ => {
                    let mut number = self.s.customer_ky.required_cust_number_stored();
                    self.s.output_data.move_customer_number(&mut number);
                    self.s.exit_vsam_read.set_exit_vsam_read(b"Y");
                    self.failed(b"1");
                    self.s.dfhcommarea.set_inqcust_addr(b" ");
                    self.s.dfhcommarea.set_inqcust_name(b" ");
                    return Ok(());
                }
            }
        }
        let (eib, eib2) = (self.cics.eib.resp(), self.cics.eib.resp2());
        let key = self.s.customer_ky.as_bytes().to_vec();
        let text: [&[u8]; 7] = [
            b"RCV010 - CUSTOMER VSAM RECORD KEY=",
            &key,
            b" GAVE VSAM RC=",
            b" EIBRESP=",
            &signed(eib),
            b" RESP2=",
            &signed(eib2),
        ];
        report(self.cics, b"CVR1", (eib, eib2), 0, &text)?;
        self.cics.display(&[
            b"CUSTOMER VSAM RECORD KEY=",
            &key,
            b" GAVE VSAM RC=",
            binary(resp).as_bytes(),
        ]);
        if retried {
            self.cics.display(&[b"ON A RETRY"]);
        }
        Err(self.cics.abend_cancel(b"CVR1").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/INQCUST.cbl:428-428`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/INQCUST.cbl:429-434`).
    ///
    /// ```text
    ///        GMOFH010.
    ///       *
    ///       *    Finish
    ///       *
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    /// ```
    fn gmofh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/INQCUST.cbl:440-440`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/INQCUST.cbl:441-558`).
    ///
    /// ```text
    ///        AH010.
    ///       *
    ///       * How ABENDs are dealt with
    ///       *
    ///            EXEC CICS ASSIGN
    ///               ABCODE(MY-ABEND-CODE)
    ///            END-EXEC.
    ///
    ///       *    Evaluate the Abend code that is returned
    ///       *    for DB2 AD2Z ... provide some diagnostics,
    ///       *    for VSAM RLS abends: AFCR, AFCS and AFCT record the
    ///       *    abend as happening but do not abend ... leave this to
    ///       *    CPSM WLM "Storm drain" (Abend probability) to handle.
    ///       *    If not a "storm drain" ... take the abend afterwards
    ///       *
    ///            EVALUATE MY-ABEND-CODE
    ///
    ///
    ///       *
    ///       *      VSAM RLS abends, subject to CPSM WLM Storm Drain check
    ///       *      if handled (as here) and Workload Abend Thresholds are
    ///       *      set.
    ///       *
    ///              WHEN 'AFCR'
    ///              WHEN 'AFCS'
    ///              WHEN 'AFCT'
    ///                MOVE 'Y' TO WS-STORM-DRAIN
    ///                DISPLAY 'INQCUST: Check-For-Storm-Drain-VSAM: Storm '
    ///                        'Drain condition (Abend ' MY-ABEND-CODE ') '
    ///                        'has been met.'
    ///
    ///                EXEC CICS SYNCPOINT ROLLBACK
    ///                    RESP(WS-CICS-RESP)
    ///                    RESP2(WS-CICS-RESP2)
    ///                END-EXEC
    ///
    ///                IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HROL'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE 0 TO ABND-SQLCODE
    ///
    ///                  STRING 'AH010 -Unable to perform SYNCPOINT ROLLBACK.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Possible integrity issue following VSAM RLS '
    ///                        DELIMITED BY SIZE,
    ///                        ' abend.' DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///
    ///                  DISPLAY 'INQCUST: Unable to perform Synpoint Rollback.'
    ///                  ' Possible Integrity issue following VSAM RLS abend'
    ///                  ' RESP CODE=' WS-CICS-RESP ' RESP2 CODE=' WS-CICS-RESP2
    ///
    ///                   EXEC CICS ABEND
    ///                      ABCODE ('HROL')
    ///                      CANCEL
    ///                   END-EXEC
    ///
    ///                END-IF
    ///
    ///                MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///                MOVE '2' TO INQCUST-INQ-FAIL-CD
    ///
    ///                EXEC CICS RETURN
    ///                END-EXEC
    ///
    ///            END-EVALUATE.
    ///
    ///            IF WS-STORM-DRAIN = 'N'
    ///
    ///               EXEC CICS ABEND ABCODE( MY-ABEND-CODE)
    ///               NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn ah010(&mut self) -> Result<(), Leave> {
        let mut abend = [b' '; 4];
        self.cics.assign("ABCODE", &mut abend);
        self.s.my_abend_code.set_my_abend_code(&abend);
        if [b"AFCR", b"AFCS", b"AFCT"].contains(&&abend) {
            self.s.ws_storm_drain.set_ws_storm_drain(b"Y");
            self.cics.display(&[
                b"INQCUST: Check-For-Storm-Drain-VSAM: Storm Drain condition (Abend ",
                &abend,
                b") has been met.",
            ]);
            let resp = self.cics.syncpoint(true);
            if resp != resp::NORMAL {
                rollback_failed(self.cics)?;
                self.cics.display(&[
                    b"INQCUST: Unable to perform Synpoint Rollback.",
                    b" Possible Integrity issue following VSAM RLS abend RESP CODE=",
                    binary(resp).as_bytes(),
                    b" RESP2 CODE=",
                    binary(0).as_bytes(),
                ]);
                return Err(self.cics.abend_cancel(b"HROL").into());
            }
            self.failed(b"2");
            self.cics.return_(None, b"")?;
            return Err(Leave::Ended);
        }
        // WS-STORM-DRAIN is still 'N'.
        Err(self.cics.abend(&abend).into())
    }

    /// `GET-LAST-CUSTOMER-VSAM` (`src/base/cobol_src/INQCUST.cbl:564-564`).
    ///
    /// ```text
    ///        GET-LAST-CUSTOMER-VSAM SECTION.
    /// ```
    fn get_last_customer_vsam(&mut self) -> Result<(), Leave> {
        self.glcv010()
    }

    /// `GLCV010` (`src/base/cobol_src/INQCUST.cbl:565-669`).
    ///
    /// ```text
    ///        GLCV010.
    ///       *
    ///       *    Retrieves the last customer number in use on the
    ///       *    CUSTOMER file
    ///       *
    ///            INITIALIZE OUTPUT-DATA.
    ///
    ///            MOVE HIGH-VALUES TO CUSTOMER-KY2.
    ///
    ///            EXEC CICS STARTBR FILE('CUSTOMER')
    ///                 RIDFLD(CUSTOMER-KY2)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS STARTBR FILE('CUSTOMER')
    ///                     RIDFLD(CUSTOMER-KY2)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///               END-PERFORM
    ///
    ///            END-IF.
    ///
    ///       *    At this point we have either done a successful
    ///       *    STARTBR, or we have a non-SYSIDERR RESP, or we've retried
    ///       *    more than 100 times.
    ///
    ///            IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///                MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///                MOVE '9' TO INQCUST-INQ-FAIL-CD
    ///                GO TO GLCVE999
    ///            END-IF.
    ///
    ///            EXEC CICS READPREV FILE('CUSTOMER')
    ///                 RIDFLD(CUSTOMER-KY2)
    ///                 INTO(OUTPUT-DATA)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS READPREV FILE('CUSTOMER')
    ///                       RIDFLD(CUSTOMER-KY2)
    ///                       INTO(OUTPUT-DATA)
    ///                       RESP(WS-CICS-RESP)
    ///                       RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///               END-PERFORM
    ///
    ///            END-IF.
    ///
    ///            IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///               MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///               MOVE '9' TO INQCUST-INQ-FAIL-CD
    ///               GO TO GLCVE999
    ///            END-IF.
    ///
    ///            EXEC CICS ENDBR FILE('CUSTOMER')
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS ENDBR FILE('CUSTOMER')
    ///                       RESP(WS-CICS-RESP)
    ///                       RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///               END-PERFORM
    ///
    ///            IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///               MOVE 'N' TO INQCUST-INQ-SUCCESS
    ///               MOVE '9' TO INQCUST-INQ-FAIL-CD
    ///               GO TO GLCVE999
    ///            END-IF.
    ///
    ///            MOVE 'Y' TO INQCUST-INQ-SUCCESS.
    /// ```
    fn glcv010(&mut self) -> Result<(), Leave> {
        const FILE: &[u8] = b"CUSTOMER";
        self.s.output_data.initialize();
        self.s.customer_ky2.as_bytes_mut().fill(0xFF);
        let resp = self.retried(|p| {
            let key = p.s.customer_ky2.as_bytes();
            p.cics.startbr(FILE, key, false)
        })?;
        if resp != resp::NORMAL {
            self.failed(b"9");
            return Ok(());
        }
        let resp = self.retried(|p| {
            let into = p.s.output_data.as_bytes_mut();
            p.cics.readprev(FILE, into, p.s.customer_ky2.as_bytes_mut())
        })?;
        if resp != resp::NORMAL {
            self.failed(b"9");
            return Ok(());
        }
        // A period is missing after the retries here: a code other than SYSIDERR
        // from the first ENDBR counts as success.
        let first = self.cics.endbr(FILE);
        let resp = self.again(first, |p| p.cics.endbr(FILE))?;
        if first == resp::SYSIDERR && resp != resp::NORMAL {
            self.failed(b"9");
            return Ok(());
        }
        self.s.dfhcommarea.set_inqcust_inq_success(b"Y");
        Ok(())
    }

    /// `GENERATE-RANDOM-CUSTOMER` (`src/base/cobol_src/INQCUST.cbl:695-695`).
    ///
    /// ```text
    ///        GENERATE-RANDOM-CUSTOMER SECTION.
    /// ```
    fn generate_random_customer(&mut self) -> Result<(), Leave> {
        self.grc010()
    }

    /// `GRC010` (`src/base/cobol_src/INQCUST.cbl:696-699`).
    ///
    /// ```text
    ///        GRC010.
    ///            MOVE ZERO TO INQCUST-RETRY.
    ///            COMPUTE RANDOM-CUSTOMER = ((NCS-CUST-NO-VALUE - 1)
    ///                                      * FUNCTION RANDOM(EIBTASKN)) + 1.
    /// ```
    fn grc010(&mut self) -> Result<(), Leave> {
        self.s.inqcust_retry.set_inqcust_retry(&literal(0));
        let seed = i64::from(self.cics.eib.taskn());
        let r = self.cics.random(Some(seed));
        self.random_customer(r);
        Ok(())
    }

    /// `GENERATE-RANDOM-CUSTOMER-AGAIN` (`src/base/cobol_src/INQCUST.cbl:705-705`).
    ///
    /// ```text
    ///        GENERATE-RANDOM-CUSTOMER-AGAIN SECTION.
    /// ```
    fn generate_random_customer_again(&mut self) -> Result<(), Leave> {
        self.grca10()
    }

    /// `GRCA10` (`src/base/cobol_src/INQCUST.cbl:706-709`).
    ///
    /// ```text
    ///        GRCA10.
    ///            ADD 1 TO INQCUST-RETRY GIVING INQCUST-RETRY.
    ///            COMPUTE RANDOM-CUSTOMER = ((NCS-CUST-NO-VALUE - 1)
    ///                                                 * FUNCTION RANDOM) + 1.
    /// ```
    fn grca10(&mut self) -> Result<(), Leave> {
        let tried = self.s.inqcust_retry.inqcust_retry_stored().whole();
        self.s.inqcust_retry.set_inqcust_retry(&literal(tried + 1));
        let r = self.cics.random(None);
        self.random_customer(r);
        Ok(())
    }
}
