//! CRECUST, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/CRECUST.cbl`.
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

use cbsa::{binary, ended, processed, report, resps, signed, BILLION, INSERT_PROCTRAN, PROCTRAN};
use cobol_cics::{cvda, hosts, resp};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::functions::{date_of_integer, integer_of_date};
use cobol_record::runtime::{digits, literal};
use cobol_record::Stored;
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

const FILE: &[u8] = b"CUSTOMER";
const CHANNEL: &[u8] = b"CIPCREDCHANN    ";

/// The container each credit agency gets the customer in, and answers in.
const CONTAINERS: [&[u8]; 5] = [
    b"CIPA            ",
    b"CIPB            ",
    b"CIPC            ",
    b"CIPD            ",
    b"CIPE            ",
];

/// The titles a customer may have, or none.
const TITLES: [&[u8]; 11] = [
    b"Professor",
    b"Mr",
    b"Mrs",
    b"Miss",
    b"Ms",
    b"Dr",
    b"Drs",
    b"Lord",
    b"Sir",
    b"Lady",
    b"",
];

/// CEE000, the feedback code of a date service that worked.
const CEE000: &[u8] = &[0; 8];

/// A date, YYYYMMDD, as the commarea has it.
fn ddmmyyyy(yyyymmdd: &str) -> Vec<u8> {
    [&yyyymmdd[6..], &yyyymmdd[4..6], &yyyymmdd[..4]]
        .concat()
        .into_bytes()
}

/// ADD 1 TO a PIC 9(10), GIVING itself.
fn one_more(count: &Stored) -> Field {
    let sum = (count.operand() + 1).abs() % 10_000_000_000;
    literal(sum)
}

/// DISPLAY of MSG-NO OF FC.
fn message(feedback: &[u8; 12]) -> String {
    let number = i16::from_be_bytes([feedback[2], feedback[3]]);
    format!("{number:+06}")
}

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run CRECUST in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<261>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"CRECUST", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/CRECUST.cbl:356`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// COMM-SUCCESS of a customer not made, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(why);
    }

    /// ... for want of a credit score, to be looked at again today.
    fn no_score(&mut self, why: &[u8]) {
        let today = self.s.ws_orig_date.as_bytes();
        let today = [&today[..2], &today[3..5], &today[6..]].concat();
        let c = &mut self.s.dfhcommarea;
        c.set_comm_credit_score(&literal(0));
        c.set_comm_cs_review_date_group(&today);
        self.failed(why);
    }

    /// Say what went wrong, with RESP and RESP2, and leave.
    fn exiting(&mut self, what: &str, then: Option<&str>) -> Result<(), Leave> {
        let (resp, resp2) = resps(self.cics);
        let line = format!("{what} RESP={} RESP2={}", binary(resp), binary(resp2));
        self.cics.display(&[line.as_bytes()]);
        if let Some(line) = then {
            self.cics.display(&[line.as_bytes()]);
        }
        let commarea = self.s.dfhcommarea.as_bytes();
        self.cics
            .display(&[b"   Exiting CRECUST. COMMAREA=", commarea]);
        self.get_me_out_of_here()
    }

    /// PUT CONTAINER or RUN TRANSID failed: say so, and leave.
    fn not_asked(&mut self, why: &[u8], said: &[&[u8]]) -> Result<(), Leave> {
        let (resp, resp2) = resps(self.cics);
        self.failed(why);
        self.cics.display(said);
        let line = format!("    RESP={} RESP2={}", binary(resp), binary(resp2));
        self.cics.display(&[line.as_bytes()]);
        self.get_me_out_of_here()
    }

    /// The average of the scores there are, and a day in the next three
    /// weeks to look at it again.
    fn score(&mut self, total: i64, agencies: i64) {
        let now = self.cics.current_date();
        let today = std::str::from_utf8(&now[..8]).expect("digits");
        let today = integer_of_date(today.parse().expect("a date"));
        let seed = i64::from(self.cics.eib.taskn());
        let days = 20 * self.cics.random(Some(seed)) / BILLION + 1;
        let review = format!("{:08}", date_of_integer(today + days));
        let c = &mut self.s.dfhcommarea;
        c.set_comm_credit_score(&literal(total / agencies));
        c.set_comm_cs_review_date_group(&ddmmyyyy(&review));
    }

    /// A command on CUSTOMER, over again while the region that has it is not
    /// to be reached: up to 100 times, three seconds apart. Its RESP, and
    /// whether it was tried again.
    fn retried(&mut self, command: impl Fn(&mut Self) -> i32) -> Result<(i32, bool), Leave> {
        let mut resp = command(self);
        let again = resp == resp::SYSIDERR;
        for _ in 0..100 {
            if resp != resp::SYSIDERR {
                break;
            }
            let delayed = self.cics.delay(b"3");
            self.cics.unhandled(delayed)?;
            resp = command(self);
        }
        Ok((resp, again))
    }

    /// CUSTOMER-CONTROL, empty but for its key.
    fn control_key(&mut self) -> Vec<u8> {
        let c = &mut self.s.customer_control;
        c.initialize();
        c.set_customer_control_sortcode(&literal(0));
        c.set_customer_control_number(&literal(9_999_999_999_i64));
        c.customer_control_key().to_vec()
    }

    /// The date of birth is not good: WS-DATE-OF-BIRTH-ERROR, and why.
    fn bad_birth(&mut self, why: &[u8]) {
        self.s
            .ws_date_of_birth_error
            .set_ws_date_of_birth_error(b"Y");
        self.s.dfhcommarea.set_comm_fail_code(why);
    }

    /// The resource that stands for the customers' counter.
    fn counter(&self) -> Vec<u8> {
        [b"CBSACUST", self.s.sortcode.as_bytes(), b"  "].concat()
    }

    /// `PREMIERE` (`src/base/cobol_src/CRECUST.cbl:357-357`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.p010()
    }

    /// `P010` (`src/base/cobol_src/CRECUST.cbl:358-475`).
    ///
    /// ```text
    ///        P010.
    ///
    ///       *
    ///       *    You can change the customer's name, but the title must
    ///       *    be a valid one. Check that here
    ///       *
    ///            MOVE SPACES TO WS-UNSTR-TITLE.
    ///            UNSTRING COMM-NAME DELIMITED BY SPACE
    ///               INTO WS-UNSTR-TITLE.
    ///
    ///            MOVE ' ' TO WS-TITLE-VALID.
    ///
    ///            EVALUATE WS-UNSTR-TITLE
    ///               WHEN 'Professor'
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mrs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Miss     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Ms       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Dr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Drs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lord     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Sir      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lady     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN '         '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN OTHER
    ///                  MOVE 'N' TO WS-TITLE-VALID
    ///            END-EVALUATE.
    ///
    ///            IF WS-TITLE-VALID = 'N'
    ///              MOVE 'N' TO COMM-SUCCESS
    ///              MOVE 'T' TO COMM-FAIL-CODE
    ///              GOBACK
    ///            END-IF
    ///
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE.
    ///
    ///
    ///       *
    ///       *    Derive the date and time
    ///       *
    ///
    ///            PERFORM POPULATE-TIME-DATE.
    ///
    ///       *
    ///       *    Perform the Asynchronous credit check
    ///       *
    ///            PERFORM CREDIT-CHECK.
    ///
    ///            IF WS-CREDIT-CHECK-ERROR = 'Y'
    ///               MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///               STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                      WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                      WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                      INTO COMM-CS-REVIEW-DATE
    ///               END-STRING
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE 'G' TO COMM-FAIL-CODE
    ///
    ///               DISPLAY 'WS-CREDIT-CHECK-ERROR = Y, '
    ///                        ' RESP='
    ///                        WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///               DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                        DFHCOMMAREA
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///
    ///            END-IF.
    ///
    ///            PERFORM DATE-OF-BIRTH-CHECK.
    ///
    ///            IF WS-DATE-OF-BIRTH-ERROR = 'Y'
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    Enqueue the named counter for customer
    ///       *
    ///            PERFORM ENQ-NAMED-COUNTER.
    ///
    ///       *
    ///       *    Get the next CUSTOMER number from the CUSTOMER Named Counter
    ///       *
    ///            PERFORM UPD-NCS.
    ///
    ///       *
    ///       *    Update the datastore
    ///       *
    ///            PERFORM WRITE-CUSTOMER-VSAM.
    ///
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn p010(&mut self) -> Result<(), Leave> {
        let name = self.s.dfhcommarea.comm_name();
        let title = name.split(|&b| b == b' ').next().unwrap_or(name);
        // WS-UNSTR-TITLE has room for nine: Professors will do.
        if !TITLES.contains(&&title[..title.len().min(9)]) {
            self.failed(b"T");
            return Err(Leave::Ended); // GOBACK
        }
        self.populate_time_date()?;
        self.credit_check()?;
        if self.s.ws_credit_check_error.as_bytes() == b"Y" {
            self.no_score(b"G");
            self.exiting("WS-CREDIT-CHECK-ERROR = Y, ", None)?;
        }
        self.date_of_birth_check()?;
        if self.s.ws_date_of_birth_error.as_bytes() == b"Y" {
            self.s.dfhcommarea.set_comm_success(b"N");
            self.get_me_out_of_here()?;
        }
        self.enq_named_counter()?;
        self.upd_ncs()?;
        self.write_customer_vsam()?;
        self.get_me_out_of_here()
    }

    /// `POPULATE-TIME-DATE` (`src/base/cobol_src/CRECUST.cbl:481-481`).
    ///
    /// ```text
    ///        POPULATE-TIME-DATE SECTION.
    /// ```
    fn populate_time_date(&mut self) -> Result<(), Leave> {
        self.ptd010()
    }

    /// `PTD010` (`src/base/cobol_src/CRECUST.cbl:482-493`).
    ///
    /// ```text
    ///        PTD010.
    ///
    ///            EXEC CICS ASKTIME
    ///               ABSTIME(WS-U-TIME)
    ///            END-EXEC.
    ///
    ///            EXEC CICS FORMATTIME
    ///                      ABSTIME(WS-U-TIME)
    ///                      DDMMYYYY(WS-ORIG-DATE)
    ///                      TIME(PROC-TRAN-TIME OF PROCTRAN-AREA )
    ///                      DATESEP
    ///            END-EXEC.
    /// ```
    fn ptd010(&mut self) -> Result<(), Leave> {
        let (mut date, mut time) = ([b' '; 10], [b' '; 6]);
        self.cics.asktime(&mut [0; 8]);
        self.cics
            .formattime_ddmmyyyy(Some((&mut date, Some(b'/'))), Some((&mut time, None)));
        self.s.ws_orig_date.set_ws_orig_date(&date);
        Ok(())
    }

    /// `ENQ-NAMED-COUNTER` (`src/base/cobol_src/CRECUST.cbl:499-499`).
    ///
    /// ```text
    ///        ENQ-NAMED-COUNTER SECTION.
    /// ```
    fn enq_named_counter(&mut self) -> Result<(), Leave> {
        self.enc010()
    }

    /// `ENC010` (`src/base/cobol_src/CRECUST.cbl:500-515`).
    ///
    /// ```text
    ///        ENC010.
    ///            MOVE SORTCODE TO
    ///               NCS-CUST-NO-TEST-SORT.
    ///
    ///            EXEC CICS ENQ
    ///               RESOURCE(NCS-CUST-NO-NAME)
    ///               LENGTH(16)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///              MOVE 'N' TO COMM-SUCCESS
    ///              MOVE '3' TO COMM-FAIL-CODE
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    /// ```
    fn enc010(&mut self) -> Result<(), Leave> {
        if self.cics.enq(&self.counter()) != resp::NORMAL {
            self.failed(b"3");
            self.get_me_out_of_here()?;
        }
        Ok(())
    }

    /// `DEQ-NAMED-COUNTER` (`src/base/cobol_src/CRECUST.cbl:521-521`).
    ///
    /// ```text
    ///        DEQ-NAMED-COUNTER SECTION.
    /// ```
    fn deq_named_counter(&mut self) -> Result<(), Leave> {
        self.dnc010()
    }

    /// `DNC010` (`src/base/cobol_src/CRECUST.cbl:522-540`).
    ///
    /// ```text
    ///        DNC010.
    ///
    ///            MOVE SORTCODE TO
    ///               NCS-CUST-NO-TEST-SORT.
    ///
    ///       D    EXEC CICS ASKTIME ABSTIME(START-DEQ) END-EXEC
    ///
    ///            EXEC CICS DEQ
    ///               RESOURCE(NCS-CUST-NO-NAME)
    ///               LENGTH(16)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///              MOVE 'N' TO COMM-SUCCESS
    ///              MOVE '5' TO COMM-FAIL-CODE
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    /// ```
    fn dnc010(&mut self) -> Result<(), Leave> {
        if self.cics.deq(&self.counter()) != resp::NORMAL {
            self.failed(b"5");
            self.get_me_out_of_here()?;
        }
        Ok(())
    }

    /// `UPD-NCS` (`src/base/cobol_src/CRECUST.cbl:546-546`).
    ///
    /// ```text
    ///        UPD-NCS SECTION.
    /// ```
    fn upd_ncs(&mut self) -> Result<(), Leave> {
        self.un010()
    }

    /// `UN010` (`src/base/cobol_src/CRECUST.cbl:547-555`).
    ///
    /// ```text
    ///        UN010.
    ///       *
    ///       *    Update the Named Counter Server
    ///       *
    ///            MOVE 1 TO NCS-CUST-NO-INC.
    ///
    ///            PERFORM GET-LAST-CUSTOMER-VSAM
    ///
    ///            MOVE 'Y' TO NCS-UPDATED.
    /// ```
    fn un010(&mut self) -> Result<(), Leave> {
        self.get_last_customer_vsam()
    }

    /// `CREDIT-CHECK` (`src/base/cobol_src/CRECUST.cbl:563-563`).
    ///
    /// ```text
    ///        CREDIT-CHECK SECTION.
    /// ```
    fn credit_check(&mut self) -> Result<(), Leave> {
        self.cc010()
    }

    /// `CC010` (`src/base/cobol_src/CRECUST.cbl:564-1062`).
    ///
    /// ```text
    ///        CC010.
    ///       *
    ///       *    Carry out the Credit Check Asynchronously
    ///       *
    ///
    ///
    ///       *
    ///       *    Retrieve the table of transaction IDs to use &
    ///       *    initiate each Asynchronous transaction
    ///       *
    ///            MOVE 'CIPCREDCHANN    ' TO WS-CHANNEL-NAME.
    ///            MOVE 0 TO WS-CHILD-ISSUED-CNT.
    ///
    ///            COMPUTE WS-PUT-CONT-LEN = LENGTH OF DFHCOMMAREA.
    ///
    ///            PERFORM VARYING WS-CC-CNT FROM 1 BY 1
    ///            UNTIL WS-CC-CNT > 5
    ///
    ///       *
    ///       *       Use transactions OCR1 - OCR5
    ///       *
    ///               STRING 'OCR' DELIMITED BY SIZE,
    ///                       WS-CC-CNT DELIMITED BY SIZE
    ///                  INTO WS-RUN-TRANSID
    ///               END-STRING
    ///
    ///               EVALUATE WS-CC-CNT
    ///                  WHEN 1
    ///                     MOVE 'CIPA            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 2
    ///                     MOVE 'CIPB            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 3
    ///                     MOVE 'CIPC            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 4
    ///                     MOVE 'CIPD            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 5
    ///                     MOVE 'CIPE            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 6
    ///                     MOVE 'CIPF            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 7
    ///                     MOVE 'CIPG            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 8
    ///                     MOVE 'CIPH            ' TO WS-PUT-CONT-NAME
    ///                  WHEN 9
    ///                     MOVE 'CIPI            ' TO WS-PUT-CONT-NAME
    ///
    ///               END-EVALUATE
    ///
    ///       *
    ///       *       Pass the details of the customer into a container
    ///       *
    ///               EXEC CICS PUT CONTAINER(WS-PUT-CONT-NAME)
    ///                             FROM(DFHCOMMAREA)
    ///                             FLENGTH(WS-PUT-CONT-LEN)
    ///                             CHANNEL(WS-CHANNEL-NAME)
    ///                             RESP(WS-CICS-RESP)
    ///                             RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///                  MOVE 'A' TO COMM-FAIL-CODE
    ///
    ///                  DISPLAY 'Unsuccessful attempt to PUT CONTAINER. '
    ///                          'CONTAINER=' WS-PUT-CONT-NAME 'CHANNEL='
    ///                          WS-CHANNEL-NAME '. FLENGTH ='
    ///                          WS-PUT-CONT-LEN '.'
    ///                  DISPLAY '    RESP=' WS-CICS-RESP ' RESP2='
    ///                          WS-CICS-RESP2
    ///
    ///                  PERFORM GET-ME-OUT-OF-HERE
    ///               END-IF
    ///
    ///       *
    ///       *       Issue the ASYNC transaction
    ///       *
    ///               EXEC CICS RUN TRANSID(WS-RUN-TRANSID)
    ///                    CHANNEL(WS-CHANNEL-NAME)
    ///                    CHILD(WS-ANY-CHILD-TKN)
    ///                    RESP(WS-CICS-RESP)
    ///                    RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///                  MOVE 'B' TO COMM-FAIL-CODE
    ///
    ///                  DISPLAY 'Unsuccessful attempt to RUN TRANSID. '
    ///                          'TRANSID=' WS-RUN-TRANSID 'CHANNEL='
    ///                          WS-CHANNEL-NAME '. TOKEN='
    ///                          WS-ANY-CHILD-TKN
    ///                  DISPLAY '    RESP=' WS-CICS-RESP ' RESP2='
    ///                          WS-CICS-RESP2
    ///
    ///                  PERFORM GET-ME-OUT-OF-HERE
    ///               END-IF
    ///
    ///       *
    ///       *       Store away the CHANNEL and the TKN into an array
    ///       *       for later use.
    ///       *
    ///               ADD 1 TO WS-CHILD-ISSUED-CNT
    ///               MOVE WS-CHANNEL-NAME TO
    ///                  WS-CHILD-CHAN (WS-CHILD-ISSUED-CNT)
    ///               MOVE WS-ANY-CHILD-TKN TO
    ///                  WS-CHILD-TKN (WS-CHILD-ISSUED-CNT)
    ///
    ///       D       DISPLAY 'WS-CHILD-ARRAY=' WS-CHILD-ARRAY
    ///
    ///
    ///            END-PERFORM.
    ///
    ///       *
    ///       *    Having sent all of the ASYNC requests, delay for
    ///       *    3 seconds (to allow the request time to be processed)
    ///       *    and then FETCH any data
    ///       *
    ///            EXEC CICS DELAY
    ///               FOR SECONDS(3)
    ///            END-EXEC.
    ///
    ///            MOVE 'N' TO WS-FINISHED-FETCHING.
    ///            MOVE 0 TO WS-RETRIEVED-CNT.
    ///            MOVE 0 TO WS-TOTAL-CS-SCR.
    ///
    ///            PERFORM UNTIL WS-FINISHED-FETCHING = 'Y'
    ///
    ///               MOVE SPACES TO WS-ANY-CHILD-FETCH-ABCODE
    ///
    ///       *
    ///       *       Fetch an available reply immediately (without
    ///       *       waiting).
    ///       *
    ///               EXEC CICS FETCH ANY(WS-ANY-CHILD-FETCH-TKN)
    ///                    CHANNEL(WS-ANY-CHILD-FETCH-CHAN)
    ///                    NOSUSPEND
    ///                    COMPSTATUS(WS-CHILD-FETCH-COMPST)
    ///                    ABCODE(WS-ANY-CHILD-FETCH-ABCODE)
    ///                    RESP(WS-CICS-RESP)
    ///                    RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Check to see if the response was NOTFINISHED
    ///       *          this means that not all credit agencies replied in
    ///       *          time (for example we asked 5 and only 4 replied in
    ///       *          the required time frame). So there is no more data
    ///       *          to retrieve (the outstanding reply remains
    ///       *          outstanding).
    ///       *
    ///                  IF WS-CICS-RESP = DFHRESP(NOTFINISHED) AND
    ///                  WS-CICS-RESP2 = 52
    ///
    ///       *
    ///       *             If we retrieved nothing at all then it is an
    ///       *             error
    ///       *
    ///                     IF WS-RETRIEVED-CNT = 0
    ///                        MOVE 'Y' TO WS-FINISHED-FETCHING
    ///                        MOVE 0 TO COMM-CREDIT-SCORE
    ///                        MOVE 'Y' TO WS-CREDIT-CHECK-ERROR
    ///
    ///                        STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                               INTO COMM-CS-REVIEW-DATE
    ///                        END-STRING
    ///
    ///                        MOVE 'N' TO COMM-SUCCESS
    ///                        MOVE 'C' TO COMM-FAIL-CODE
    ///
    ///                        DISPLAY 'EXEC CICS FETCH ANY failed. RESP='
    ///                           WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///                        DISPLAY '   NOTFINISHED (no data) was returned'
    ///                        DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                           DFHCOMMAREA
    ///                        PERFORM GET-ME-OUT-OF-HERE
    ///
    ///                     ELSE
    ///       *
    ///       *                If we have previously retrieved some data from
    ///       *                the credit checking agency/agencies then
    ///       *                calculate the average credit score and a
    ///       *                new random review date (sometime in the
    ///       *                next 21 days)
    ///       *
    ///                        MOVE 'Y' TO WS-FINISHED-FETCHING
    ///                        MOVE 'N' TO WS-CREDIT-CHECK-ERROR
    ///       *
    ///       *                Compute the average credit score from those
    ///       *                credit agencies that responded
    ///       *
    ///                        COMPUTE WS-ACTUAL-CS-SCR = WS-TOTAL-CS-SCR /
    ///                           WS-RETRIEVED-CNT
    ///                        MOVE WS-ACTUAL-CS-SCR TO COMM-CREDIT-SCORE
    ///
    ///       *
    ///       *                Get today's date
    ///       *
    ///                        MOVE FUNCTION CURRENT-DATE
    ///                           TO WS-CURRENT-DATE-DATA
    ///
    ///                        MOVE WS-CURRENT-DATE-DATA (1:8)
    ///                           TO WS-CURRENT-DATE-9
    ///
    ///                       COMPUTE WS-TODAY-INT =
    ///                           FUNCTION INTEGER-OF-DATE (WS-CURRENT-DATE-9)
    ///
    ///       *
    ///       *                Set up a random Credit Score review date
    ///       *                within the next 21 days.
    ///       *
    ///                        MOVE EIBTASKN           TO WS-SEED
    ///
    ///                        COMPUTE WS-REVIEW-DATE-ADD = ((21 - 1)
    ///                                    * FUNCTION RANDOM(WS-SEED)) + 1
    ///
    ///                        COMPUTE WS-NEW-REVIEW-DATE-INT =
    ///                           WS-TODAY-INT + WS-REVIEW-DATE-ADD
    ///
    ///       *
    ///       *                Convert the integer date back to YYYYMMDD
    ///       *                format
    ///       *
    ///                        COMPUTE WS-NEW-REVIEW-YYYYMMDD = FUNCTION
    ///                           DATE-OF-INTEGER (WS-NEW-REVIEW-DATE-INT)
    ///
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(1:4) TO
    ///                           COMM-CS-REVIEW-DATE(5:4)
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(5:2) TO
    ///                           COMM-CS-REVIEW-DATE(3:2)
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(7:2) TO
    ///                           COMM-CS-REVIEW-DATE(1:2)
    ///
    ///                     END-IF
    ///                  END-IF
    ///       *
    ///       *          Check to see if the response was INVREQ
    ///       *          this means that the parent never had any children
    ///       *
    ///                  IF WS-CICS-RESP = DFHRESP(INVREQ) AND
    ///                  WS-CICS-RESP2 = 1
    ///
    ///                     MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                     STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                            WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                            WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                            INTO COMM-CS-REVIEW-DATE
    ///                     END-STRING
    ///
    ///                     MOVE 'N' TO COMM-SUCCESS
    ///                     MOVE 'D' TO COMM-FAIL-CODE
    ///
    ///                     DISPLAY 'EXEC CICS FETCH ANY failed. RESP='
    ///                        WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///                     DISPLAY '   INVREQ (no data) was returned'
    ///                     DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                        DFHCOMMAREA
    ///                     PERFORM GET-ME-OUT-OF-HERE
    ///
    ///                  END-IF
    ///
    ///       *
    ///       *          Check to see if we are finished yet.
    ///       *
    ///                  IF WS-CICS-RESP = DFHRESP(NOTFND) AND
    ///                  WS-CICS-RESP2 = 1
    ///
    ///       *
    ///       *             If we retrieved nothing at all then it is an
    ///       *             error
    ///       *
    ///                     IF WS-RETRIEVED-CNT = 0
    ///                        MOVE 'Y' TO WS-FINISHED-FETCHING
    ///                        MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                        STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                               INTO COMM-CS-REVIEW-DATE
    ///                        END-STRING
    ///                        MOVE 'Y' TO WS-CREDIT-CHECK-ERROR
    ///
    ///                     ELSE
    ///       *
    ///       *                If we have previously retrieved data from the
    ///       *                credit checking agency/agencies then calculate
    ///       *                the average credit score and a new random
    ///       *                review date (sometime in the next 21 days)
    ///       *
    ///                        MOVE 'Y' TO WS-FINISHED-FETCHING
    ///                        MOVE 'N' TO WS-CREDIT-CHECK-ERROR
    ///       *
    ///       *                Compute the average credit score from those
    ///       *                credit agencies that responded
    ///       *
    ///                        COMPUTE WS-ACTUAL-CS-SCR = WS-TOTAL-CS-SCR /
    ///                           WS-RETRIEVED-CNT
    ///                        MOVE WS-ACTUAL-CS-SCR TO COMM-CREDIT-SCORE
    ///
    ///       *
    ///       *                Get today's date
    ///       *
    ///                        MOVE FUNCTION CURRENT-DATE
    ///                           TO WS-CURRENT-DATE-DATA
    ///
    ///                        MOVE WS-CURRENT-DATE-DATA (1:8)
    ///                           TO WS-CURRENT-DATE-9
    ///
    ///                       COMPUTE WS-TODAY-INT =
    ///                           FUNCTION INTEGER-OF-DATE (WS-CURRENT-DATE-9)
    ///       *
    ///       *                Set up a random Credit Score review date
    ///       *                within the next 21 days.
    ///       *
    ///                        MOVE EIBTASKN           TO WS-SEED
    ///
    ///                        COMPUTE WS-REVIEW-DATE-ADD = ((21 - 1)
    ///                                    * FUNCTION RANDOM(WS-SEED)) + 1
    ///
    ///                        COMPUTE WS-NEW-REVIEW-DATE-INT =
    ///                           WS-TODAY-INT + WS-REVIEW-DATE-ADD
    ///
    ///       *
    ///       *                Convert the integer date back to YYYYMMDD
    ///       *                format
    ///       *
    ///                        COMPUTE WS-NEW-REVIEW-YYYYMMDD = FUNCTION
    ///                           DATE-OF-INTEGER (WS-NEW-REVIEW-DATE-INT)
    ///
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(1:4) TO
    ///                           COMM-CS-REVIEW-DATE(5:4)
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(5:2) TO
    ///                           COMM-CS-REVIEW-DATE(3:2)
    ///                        MOVE WS-NEW-REVIEW-YYYYMMDD(7:2) TO
    ///                           COMM-CS-REVIEW-DATE(1:2)
    ///
    ///                     END-IF
    ///                  END-IF
    ///               ELSE
    ///
    ///       *       If it is a NORMAL RESPONSE code we need to check
    ///       *       the COMP-STATUS
    ///       *
    ///
    ///                  EVALUATE WS-CHILD-FETCH-COMPST
    ///
    ///                     WHEN DFHVALUE(NORMAL)
    ///       *
    ///       *                Set up the correct container name
    ///       *
    ///                        EVALUATE WS-ANY-CHILD-FETCH-TKN
    ///
    ///                           WHEN WS-CHILD-TKN(1)
    ///                              MOVE 'CIPA            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(2)
    ///                              MOVE 'CIPB            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(3)
    ///                              MOVE 'CIPC            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(4)
    ///                              MOVE 'CIPD            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(5)
    ///                              MOVE 'CIPE            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(6)
    ///                              MOVE 'CIPF            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(7)
    ///                              MOVE 'CIPG            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(8)
    ///                              MOVE 'CIPH            '
    ///                                 TO WS-CONTAINER-NAME
    ///                           WHEN WS-CHILD-TKN(9)
    ///                              MOVE 'CIPI            '
    ///                                 TO WS-CONTAINER-NAME
    ///                        END-EVALUATE
    ///
    ///                        MOVE 261 TO WS-CHILD-CONTAINER-LEN
    ///
    ///                        EXEC CICS GET CONTAINER(WS-CONTAINER-NAME)
    ///                             CHANNEL(WS-ANY-CHILD-FETCH-CHAN)
    ///                             INTO(WS-CHILD-DATA)
    ///                             FLENGTH(WS-CHILD-CONTAINER-LEN)
    ///                             RESP(WS-CICS-RESP)
    ///                             RESP2(WS-CICS-RESP2)
    ///                        END-EXEC
    ///
    ///                        IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                           MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                           STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                                  WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                                  WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                                  INTO COMM-CS-REVIEW-DATE
    ///                           END-STRING
    ///
    ///                           MOVE 'N' TO COMM-SUCCESS
    ///                           MOVE 'E' TO COMM-FAIL-CODE
    ///
    ///                           DISPLAY 'EXEC CICS FETCH ANY worked, '
    ///                              'but GET CONTAINER failed.'
    ///                              ' CONTAINER='  WS-CONTAINER-NAME
    ///                              ' CHANNEL=' WS-ANY-CHILD-FETCH-CHAN
    ///                              ' RESP='
    ///                              WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///
    ///                           DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                              DFHCOMMAREA
    ///                           PERFORM GET-ME-OUT-OF-HERE
    ///                        END-IF
    ///
    ///       *
    ///       *                If the GET CONTAINER was successful
    ///       *
    ///                        COMPUTE WS-RETRIEVED-CNT =
    ///                           WS-RETRIEVED-CNT + 1
    ///                        COMPUTE WS-TOTAL-CS-SCR =
    ///                           WS-TOTAL-CS-SCR + WS-CHILD-DATA-CREDIT-SCORE
    ///
    ///                     WHEN DFHVALUE(ABEND)
    ///       *
    ///       *                You are here because the completion status from
    ///       *                the FETCH ANY is ABEND, so deal with that.
    ///       *
    ///                        MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                        STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                               INTO COMM-CS-REVIEW-DATE
    ///                        END-STRING
    ///
    ///                        MOVE 'N' TO COMM-SUCCESS
    ///                        MOVE 'F' TO COMM-FAIL-CODE
    ///
    ///                        PERFORM GET-ME-OUT-OF-HERE
    ///
    ///
    ///                     WHEN DFHVALUE(SECERROR)
    ///       *
    ///       *                The completion status from the FETCH ANY is
    ///       *                SECERROR
    ///       *
    ///                        MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                        STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                               INTO COMM-CS-REVIEW-DATE
    ///                        END-STRING
    ///
    ///                        MOVE 'N' TO COMM-SUCCESS
    ///                        MOVE 'G' TO COMM-FAIL-CODE
    ///
    ///                        DISPLAY 'EXEC CICS FETCH ANY worked, '
    ///                           'but COMP-STATUS = SECERROR.'
    ///                           ' RESP='
    ///                           WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///                        DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                           DFHCOMMAREA
    ///                        PERFORM GET-ME-OUT-OF-HERE
    ///
    ///
    ///                     WHEN OTHER
    ///       *
    ///       *                This catches any other completion status values
    ///       *                from the FETCH ANY.
    ///       *
    ///                        MOVE 0 TO COMM-CREDIT-SCORE
    ///
    ///                        STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-MM DELIMITED BY SIZE,
    ///                               WS-ORIG-DATE-YYYY DELIMITED BY SIZE
    ///                               INTO COMM-CS-REVIEW-DATE
    ///                        END-STRING
    ///
    ///                        MOVE 'N' TO COMM-SUCCESS
    ///                        MOVE 'H' TO COMM-FAIL-CODE
    ///
    ///                        DISPLAY 'EXEC CICS FETCH ANY worked, '
    ///                           'but COMP-STATUS IS UNKNOWN.'
    ///                           ' RESP='
    ///                           WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///                        DISPLAY '   Exiting CRECUST. COMMAREA='
    ///                           DFHCOMMAREA
    ///                        PERFORM GET-ME-OUT-OF-HERE
    ///
    ///                  END-EVALUATE
    ///
    ///               END-IF
    ///
    ///            END-PERFORM.
    /// ```
    fn cc010(&mut self) -> Result<(), Leave> {
        // What it is before the first RUN, one that fails shows.
        let mut token = [0; 16];
        token.copy_from_slice(self.s.ws_child_tokens.ws_any_child_tkn());
        let mut children = Vec::new();
        for (n, container) in (1..).zip(CONTAINERS) {
            let commarea = self.s.dfhcommarea.as_bytes();
            if self.cics.put_container(container, CHANNEL, commarea) != resp::NORMAL {
                let length = binary(commarea.len() as i32);
                self.not_asked(
                    b"A",
                    &[
                        b"Unsuccessful attempt to PUT CONTAINER. CONTAINER=",
                        container,
                        b"CHANNEL=",
                        CHANNEL,
                        b". FLENGTH =",
                        length.as_bytes(),
                        b".",
                    ],
                )?;
            }
            let transid = format!("OCR{n}");
            let transid = transid.as_bytes();
            if self.cics.run_transid(transid, CHANNEL, &mut token) != resp::NORMAL {
                self.not_asked(
                    b"B",
                    &[
                        b"Unsuccessful attempt to RUN TRANSID. TRANSID=",
                        transid,
                        b"CHANNEL=",
                        CHANNEL,
                        b". TOKEN=",
                        &token,
                    ],
                )?;
            }
            children.push(token);
        }
        let delayed = self.cics.delay(b"3");
        self.cics.unhandled(delayed)?;
        let (mut total, mut agencies) = (0, 0);
        loop {
            let (resp, fetched) = self.cics.fetch_any(true);
            let Some(child) = fetched else {
                match (resp, self.cics.eib.resp2()) {
                    (resp::NOTFINISHED, 52) if agencies == 0 => {
                        self.no_score(b"C");
                        self.exiting(
                            "EXEC CICS FETCH ANY failed.",
                            Some("   NOTFINISHED (no data) was returned"),
                        )?;
                    }
                    (resp::NOTFND, 1) if agencies == 0 => {
                        self.s.ws_credit_check_error.set_ws_credit_check_error(b"Y");
                        return Ok(());
                    }
                    (resp::NOTFINISHED, 52) | (resp::NOTFND, 1) => {
                        self.score(total, agencies);
                        return Ok(());
                    }
                    // CICS has RESP2 52 or 241 for it, so this is never so.
                    (resp::INVREQ, 1) => {
                        self.no_score(b"D");
                        self.exiting(
                            "EXEC CICS FETCH ANY failed.",
                            Some("   INVREQ (no data) was returned"),
                        )?;
                    }
                    _ => {} // and once more, without a limit
                }
                continue;
            };
            match child.status {
                cvda::NORMAL => {
                    let its = children.iter().position(|token| *token == child.token);
                    let container = CONTAINERS[its.expect("one of its children")];
                    let into = self.s.ws_child_data.as_bytes_mut();
                    let mut length = into.len() as i32;
                    let got = self
                        .cics
                        .get_container(container, &child.channel, into, &mut length);
                    if got != resp::NORMAL {
                        self.no_score(b"E");
                        let what = format!(
                            "EXEC CICS FETCH ANY worked, but GET CONTAINER failed. \
                             CONTAINER={} CHANNEL={}",
                            String::from_utf8_lossy(container),
                            String::from_utf8_lossy(&child.channel),
                        );
                        self.exiting(&what, None)?;
                    }
                    let score = self.s.ws_child_data.ws_child_data_credit_score_stored();
                    agencies += 1;
                    // WS-TOTAL-CS-SCR is a PIC 9(6), without a sign.
                    total = (total + score.operand()).abs();
                }
                cvda::ABEND => {
                    self.no_score(b"F");
                    self.get_me_out_of_here()?;
                }
                cvda::SECERROR => {
                    self.no_score(b"G");
                    self.exiting(
                        "EXEC CICS FETCH ANY worked, but COMP-STATUS = SECERROR.",
                        None,
                    )?;
                }
                _ => {
                    self.no_score(b"H");
                    self.exiting(
                        "EXEC CICS FETCH ANY worked, but COMP-STATUS IS UNKNOWN.",
                        None,
                    )?;
                }
            }
        }
    }

    /// `WRITE-CUSTOMER-VSAM` (`src/base/cobol_src/CRECUST.cbl:1069-1069`).
    ///
    /// ```text
    ///        WRITE-CUSTOMER-VSAM SECTION.
    /// ```
    fn write_customer_vsam(&mut self) -> Result<(), Leave> {
        self.wcv010()
    }

    /// `WCV010` (`src/base/cobol_src/CRECUST.cbl:1070-1173`).
    ///
    /// ```text
    ///        WCV010.
    ///       *
    ///       *    Write a record to the CUSTOMER VSAM file
    ///       *
    ///            INITIALIZE OUTPUT-DATA.
    ///
    ///            MOVE 'CUST'              TO CUSTOMER-EYECATCHER.
    ///            MOVE SORTCODE            TO CUSTOMER-SORTCODE.
    ///            MOVE NCS-CUST-NO-VALUE   TO CUSTOMER-NUMBER.
    ///            MOVE COMM-NAME           TO CUSTOMER-NAME.
    ///            MOVE COMM-ADDRESS        TO CUSTOMER-ADDRESS.
    ///            MOVE COMM-DATE-OF-BIRTH  TO CUSTOMER-DATE-OF-BIRTH.
    ///            MOVE COMM-CREDIT-SCORE   TO CUSTOMER-CREDIT-SCORE.
    ///            MOVE COMM-CS-REVIEW-DATE TO CUSTOMER-CS-REVIEW-DATE.
    ///
    ///            COMPUTE WS-CUST-REC-LEN = LENGTH OF OUTPUT-DATA.
    ///
    ///            EXEC CICS WRITE
    ///                 FILE('CUSTOMER')
    ///                 FROM(OUTPUT-DATA)
    ///                 RIDFLD(CUSTOMER-KEY)
    ///                 LENGTH(WS-CUST-REC-LEN)
    ///                 KEYLENGTH(16)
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
    ///                  EXEC CICS WRITE
    ///                     FILE('CUSTOMER')
    ///                     FROM(OUTPUT-DATA)
    ///                     RIDFLD(CUSTOMER-KEY)
    ///                     LENGTH(WS-CUST-REC-LEN)
    ///                     KEYLENGTH(16)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///               END-PERFORM
    ///            END-IF
    ///
    ///       *
    ///       *    Check if the WRITE was unsuccessful and take action.
    ///       *
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '1' TO COMM-FAIL-CODE
    ///               PERFORM DEQ-NAMED-COUNTER
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    ///
    ///            INITIALIZE CUSTOMER-CONTROL
    ///            MOVE ZERO TO CUSTOMER-CONTROL-SORTCODE
    ///            MOVE ALL '9' TO CUSTOMER-CONTROL-NUMBER
    ///
    ///            EXEC CICS READ FILE('CUSTOMER')
    ///                 RIDFLD(CUSTOMER-CONTROL-KEY)
    ///                 INTO(CUSTOMER-CONTROL)
    ///                 UPDATE
    ///            END-EXEC
    ///
    ///            ADD 1 TO NUMBER-OF-CUSTOMERS IN CUSTOMER-CONTROL-RECORD
    ///            GIVING NUMBER-OF-CUSTOMERS IN CUSTOMER-CONTROL-RECORD
    ///            MOVE CUSTOMER-NUMBER OF CUSTOMER-RECORD TO
    ///            LAST-CUSTOMER-NUMBER IN CUSTOMER-CONTROL-RECORD
    ///
    ///            EXEC CICS REWRITE FILE('CUSTOMER')
    ///                 FROM(CUSTOMER-CONTROL)
    ///            END-EXEC
    ///
    ///       *
    ///       *    If the WRITE was successful then WRITE to PROCTRAN datastore
    ///       *
    ///            MOVE CUSTOMER-SORTCODE OF OUTPUT-DATA TO STORED-SORTCODE.
    ///            MOVE CUSTOMER-NUMBER OF OUTPUT-DATA TO STORED-CUSTNO.
    ///            MOVE CUSTOMER-NAME TO STORED-NAME.
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(1:2) TO STORED-DOB(1:2).
    ///            MOVE '/' TO STORED-DOB(3:1).
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(3:2) TO STORED-DOB(4:2).
    ///            MOVE '/' TO STORED-DOB(6:1).
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(5:4) TO STORED-DOB(7:4).
    ///
    ///            PERFORM WRITE-PROCTRAN.
    ///
    ///            PERFORM DEQ-NAMED-COUNTER.
    ///
    ///       *
    ///       *    Set up the missing data in the COMM AREA ready for return
    ///       *
    ///            MOVE CUSTOMER-SORTCODE OF OUTPUT-DATA
    ///               TO COMM-SORTCODE.
    ///            MOVE CUSTOMER-NUMBER OF OUTPUT-DATA
    ///               TO COMM-NUMBER
    ///            MOVE 'CUST' TO COMM-EYECATCHER.
    ///            MOVE 'Y' TO COMM-SUCCESS.
    ///            MOVE ' ' TO COMM-FAIL-CODE.
    /// ```
    fn wcv010(&mut self) -> Result<(), Leave> {
        let (c, o) = (&self.s.dfhcommarea, &mut self.s.output_data);
        let number = c.comm_number_stored().bytes;
        o.initialize();
        o.set_customer_eyecatcher(b"CUST");
        o.set_customer_sortcode(&digits(self.s.sortcode.as_bytes(), 6));
        o.set_customer_number(&digits(&number, 10));
        o.set_customer_name(c.comm_name());
        o.set_customer_address(c.comm_address());
        o.move_customer_date_of_birth(&mut c.comm_date_of_birth_stored());
        o.move_customer_credit_score(&mut c.comm_credit_score_stored());
        o.move_customer_cs_review_date(&mut c.comm_cs_review_date_stored());
        let (resp, _) = self.retried(|p| {
            let o = &p.s.output_data;
            p.cics.write(FILE, o.customer_key(), o.as_bytes())
        })?;
        if resp != resp::NORMAL {
            self.failed(b"1");
            self.deq_named_counter()?;
            self.get_me_out_of_here()?;
        }
        let key = self.control_key();
        let into = self.s.customer_control.as_bytes_mut();
        let resp = self.cics.read(FILE, &key, into, true);
        self.cics.unhandled(resp)?;
        let c = &mut self.s.customer_control;
        c.set_number_of_customers(&one_more(&c.number_of_customers_stored()));
        c.set_last_customer_number(&digits(&number, 10));
        let resp = self.cics.rewrite(FILE, c.as_bytes());
        self.cics.unhandled(resp)?;
        self.write_proctran()?;
        self.deq_named_counter()?;
        let (o, c) = (&self.s.output_data, &mut self.s.dfhcommarea);
        c.move_comm_sortcode(&mut o.customer_sortcode_stored());
        c.move_comm_number(&mut o.customer_number_stored());
        c.set_comm_eyecatcher(b"CUST");
        c.set_comm_success(b"Y");
        c.set_comm_fail_code(b" ");
        Ok(())
    }

    /// `WRITE-PROCTRAN` (`src/base/cobol_src/CRECUST.cbl:1179-1179`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN SECTION.
    /// ```
    fn write_proctran(&mut self) -> Result<(), Leave> {
        self.wp010()
    }

    /// `WP010` (`src/base/cobol_src/CRECUST.cbl:1180-1181`).
    ///
    /// ```text
    ///        WP010.
    ///               PERFORM WRITE-PROCTRAN-DB2.
    /// ```
    fn wp010(&mut self) -> Result<(), Leave> {
        self.write_proctran_db2()
    }

    /// `WRITE-PROCTRAN-DB2` (`src/base/cobol_src/CRECUST.cbl:1187-1187`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN-DB2 SECTION.
    /// ```
    fn write_proctran_db2(&mut self) -> Result<(), Leave> {
        self.wpd010()
    }

    /// `WPD010` (`src/base/cobol_src/CRECUST.cbl:1188-1323`).
    ///
    /// ```text
    ///        WPD010.
    ///       *
    ///       *    Record the creation of a new CUSTOMER on PROCTRAN
    ///       *
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR' TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE SORTCODE TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE ZEROS TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12 TO HV-PROCTRAN-REF.
    ///
    ///       *
    ///       *    Populate the time and date
    ///       *
    ///            EXEC CICS ASKTIME
    ///               ABSTIME(WS-U-TIME)
    ///            END-EXEC.
    ///
    ///            EXEC CICS FORMATTIME
    ///                      ABSTIME(WS-U-TIME)
    ///                      DDMMYYYY(WS-ORIG-DATE)
    ///                      TIME(HV-PROCTRAN-TIME)
    ///                      DATESEP('.')
    ///            END-EXEC.
    ///
    ///            MOVE WS-ORIG-DATE TO WS-ORIG-DATE-GRP-X.
    ///            MOVE WS-ORIG-DATE-GRP-X TO HV-PROCTRAN-DATE.
    ///
    ///            MOVE STORED-SORTCODE TO HV-PROCTRAN-DESC(1:6).
    ///            MOVE STORED-CUSTNO TO HV-PROCTRAN-DESC(7:10).
    ///            MOVE STORED-NAME   TO HV-PROCTRAN-DESC(17:14).
    ///            MOVE STORED-DOB    TO HV-PROCTRAN-DESC(31:10).
    ///
    ///            MOVE 'OCC'         TO HV-PROCTRAN-TYPE.
    ///            MOVE ZEROS         TO HV-PROCTRAN-AMOUNT.
    ///
    ///            EXEC SQL
    ///               INSERT INTO PROCTRAN
    ///                      (
    ///                       PROCTRAN_EYECATCHER,
    ///                       PROCTRAN_SORTCODE,
    ///                       PROCTRAN_NUMBER,
    ///                       PROCTRAN_DATE,
    ///                       PROCTRAN_TIME,
    ///                       PROCTRAN_REF,
    ///                       PROCTRAN_TYPE,
    ///                       PROCTRAN_DESC,
    ///                       PROCTRAN_AMOUNT
    ///                      )
    ///               VALUES
    ///                      (
    ///                       :HV-PROCTRAN-EYECATCHER,
    ///                       :HV-PROCTRAN-SORT-CODE,
    ///                       :HV-PROCTRAN-ACC-NUMBER,
    ///                       :HV-PROCTRAN-DATE,
    ///                       :HV-PROCTRAN-TIME,
    ///                       :HV-PROCTRAN-REF,
    ///                       :HV-PROCTRAN-TYPE,
    ///                       :HV-PROCTRAN-DESC,
    ///                       :HV-PROCTRAN-AMOUNT
    ///                      )
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check the SQLCODE
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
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
    ///               PERFORM POPULATE-TIME-DATE2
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
    ///               MOVE 'HWPT'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///               STRING 'WPD010  - Unable to write to PROCTRAN DB2 '
    ///                     DELIMITED BY SIZE,
    ///                     'datastore with the following data:'
    ///                     DELIMITED BY SIZE,
    ///                     HOST-PROCTRAN-ROW
    ///                     DELIMITED BY SIZE,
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
    ///               DISPLAY 'In CRECUST(WPD010) '
    ///               'UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE'
    ///               ' SQLCODE=' SQLCODE-DISPLAY
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///
    ///
    ///               PERFORM DEQ-NAMED-COUNTER
    ///
    ///               EXEC CICS ABEND
    ///                     ABCODE ('HWPT')
    ///               END-EXEC
    ///            END-IF.
    /// ```
    fn wpd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let (o, p) = (&self.s.output_data, &mut self.s.host_proctran_row);
        let born = o.customer_date_of_birth_stored().bytes;
        let desc = [
            &o.customer_sortcode_stored().bytes,
            &o.customer_number_stored().bytes,
            &o.customer_name()[..14],
            &born[..2],
            b"/",
            &born[2..4],
            b"/",
            &born[4..],
        ];
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(self.s.sortcode.as_bytes());
        p.set_hv_proctran_acc_number(b"00000000");
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        p.set_hv_proctran_desc(&desc.concat());
        p.set_hv_proctran_type(b"OCC");
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            return Ok(());
        }
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 6] = [
            b"WPD010  - Unable to write to PROCTRAN DB2 datastore with the following data:",
            &row,
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(self.cics, b"HWPT", (resp, resp2), code, &text)?;
        self.cics.display(&[
            b"In CRECUST(WPD010) UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE SQLCODE=",
            &signed(code),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        self.deq_named_counter()?;
        Err(self.cics.abend(b"HWPT").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/CRECUST.cbl:1329-1329`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/CRECUST.cbl:1330-1335`).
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
        ended(self.cics)
    }

    /// `GET-LAST-CUSTOMER-VSAM` (`src/base/cobol_src/CRECUST.cbl:1341-1341`).
    ///
    /// ```text
    ///        GET-LAST-CUSTOMER-VSAM SECTION.
    /// ```
    fn get_last_customer_vsam(&mut self) -> Result<(), Leave> {
        self.glcv010()
    }

    /// `GLCV010` (`src/base/cobol_src/CRECUST.cbl:1342-1416`).
    ///
    /// ```text
    ///        GLCV010.
    ///
    ///            INITIALIZE CUSTOMER-CONTROL
    ///            MOVE ZERO TO CUSTOMER-CONTROL-SORTCODE
    ///            MOVE ALL '9' TO CUSTOMER-CONTROL-NUMBER
    ///
    ///            EXEC CICS READ FILE('CUSTOMER')
    ///                      RIDFLD(CUSTOMER-CONTROL-KEY)
    ///                      UPDATE
    ///                      INTO(CUSTOMER-CONTROL)
    ///                      RESP(WS-CICS-RESP)
    ///                      RESP2(WS-CICS-RESP2)
    ///            END-EXEC
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///              PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///              UNTIL SYSIDERR-RETRY > 100
    ///              OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///              OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///                EXEC CICS DELAY FOR SECONDS(3)
    ///                END-EXEC
    ///
    ///                EXEC CICS READ FILE('CUSTOMER')
    ///                          RIDFLD(CUSTOMER-CONTROL-KEY)
    ///                          UPDATE
    ///                          INTO(CUSTOMER-CONTROL)
    ///                          RESP(WS-CICS-RESP)
    ///                          RESP2(WS-CICS-RESP2)
    ///                END-EXEC
    ///
    ///              END-PERFORM
    ///            ELSE
    ///              IF WS-CICS-RESP IS NOT = DFHRESP(NORMAL)
    ///                MOVE 'N' TO COMM-SUCCESS
    ///                MOVE '4' TO COMM-FAIL-CODE
    ///                PERFORM DEQ-NAMED-COUNTER
    ///                PERFORM GET-ME-OUT-OF-HERE
    ///              END-IF
    ///            END-IF.
    ///            ADD 1 TO LAST-CUSTOMER-NUMBER IN CUSTOMER-CONTROL
    ///            GIVING LAST-CUSTOMER-NUMBER IN CUSTOMER-CONTROL
    ///
    ///            EXEC CICS REWRITE FILE('CUSTOMER')
    ///                 FROM(CUSTOMER-CONTROL)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS REWRITE FILE('CUSTOMER')
    ///                     FROM(CUSTOMER-CONTROL)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///               END-PERFORM
    ///            ELSE
    ///               IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///                  MOVE '4' TO COMM-FAIL-CODE
    ///
    ///                  PERFORM DEQ-NAMED-COUNTER
    ///                  PERFORM GET-ME-OUT-OF-HERE
    ///               END-IF
    ///            END-IF
    ///
    ///            MOVE LAST-CUSTOMER-NUMBER OF CUSTOMER-CONTROL  TO
    ///               COMM-NUMBER CUSTOMER-NUMBER REQUIRED-CUST-NUMBER2
    ///               NCS-CUST-NO-VALUE.
    /// ```
    fn glcv010(&mut self) -> Result<(), Leave> {
        // After a retry the original does not look at what came of it.
        let key = self.control_key();
        let (resp, again) = self.retried(|p| {
            let into = p.s.customer_control.as_bytes_mut();
            p.cics.read(FILE, &key, into, true)
        })?;
        if resp != resp::NORMAL && !again {
            self.failed(b"4");
            self.deq_named_counter()?;
            self.get_me_out_of_here()?;
        }
        let c = &mut self.s.customer_control;
        c.set_last_customer_number(&one_more(&c.last_customer_number_stored()));
        let (resp, again) = self.retried(|p| {
            let from = p.s.customer_control.as_bytes();
            p.cics.rewrite(FILE, from)
        })?;
        if resp != resp::NORMAL && !again {
            self.failed(b"4");
            self.deq_named_counter()?;
            self.get_me_out_of_here()?;
        }
        let mut last = self.s.customer_control.last_customer_number_stored();
        self.s.dfhcommarea.move_comm_number(&mut last);
        Ok(())
    }

    /// `DATE-OF-BIRTH-CHECK` (`src/base/cobol_src/CRECUST.cbl:1422-1422`).
    ///
    /// ```text
    ///        DATE-OF-BIRTH-CHECK SECTION.
    /// ```
    fn date_of_birth_check(&mut self) -> Result<(), Leave> {
        self.dobc010()
    }

    /// `DOBC010` (`src/base/cobol_src/CRECUST.cbl:1423-1475`).
    ///
    /// ```text
    ///        DOBC010.
    ///       *
    ///       *    Ensure that the Date Of Birth is valid
    ///       *
    ///            IF COMM-BIRTH-YEAR < 1601
    ///               MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR
    ///               MOVE 'O' TO COMM-FAIL-CODE
    ///               GO TO DOBC999
    ///            END-IF.
    ///
    ///            MOVE COMM-BIRTH-YEAR TO CEEDAYS-YEAR.
    ///            MOVE COMM-BIRTH-MONTH TO CEEDAYS-MONTH.
    ///            MOVE COMM-BIRTH-DAY TO CEEDAYS-DAY.
    ///
    ///            CALL "CEEDAYS" USING DATE-OF-BIRTH-FOR-CEEDAYS
    ///                                 DATE-OF-BIRTH-FORMAT,
    ///                                 WS-DATE-OF-BIRTH-LILLIAN,
    ///                                 FC.
    ///
    ///            IF NOT CEE000 OF FC THEN
    ///               MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR
    ///               MOVE 'Z' TO COMM-FAIL-CODE
    ///               DISPLAY 'CEEDAYS failed, FORMAT LENGTH 10 with msg '
    ///                  MSG-NO OF FC
    ///                  ' for date YYYYMMDD' DATE-OF-BIRTH-FOR-CEEDAYS
    ///               GO TO DOBC999
    ///            END-IF.
    ///
    ///            CALL "CEELOCT" USING WS-TODAY-LILLIAN,
    ///                                 WS-TODAY-SECONDS,
    ///                                 WS-TODAY-GREGORIAN,
    ///                                 FC.
    ///
    ///            IF NOT CEE000 OF FC THEN
    ///               MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR
    ///               DISPLAY 'CEEDLOCT failed with msg '
    ///                  MSG-NO OF FC
    ///               GO TO DOBC999
    ///            END-IF.
    ///
    ///            SUBTRACT COMM-BIRTH-YEAR FROM WS-TODAY-G-YEAR
    ///               GIVING WS-CUSTOMER-AGE
    ///
    ///            IF WS-CUSTOMER-AGE > 150
    ///               MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR
    ///               MOVE 'O' TO COMM-FAIL-CODE
    ///               GO TO DOBC999
    ///            END-IF.
    ///
    ///            IF WS-TODAY-LILLIAN < WS-DATE-OF-BIRTH-LILLIAN
    ///                         MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR
    ///               MOVE 'Y' TO COMM-FAIL-CODE
    ///            END-IF.
    /// ```
    fn dobc010(&mut self) -> Result<(), Leave> {
        let c = &self.s.dfhcommarea;
        let year = c.comm_birth_year_stored();
        if year.whole() < 1601 {
            self.bad_birth(b"O");
            return Ok(());
        }
        let d = &mut self.s.date_of_birth_for_ceedays;
        d.move_ceedays_year(&mut c.comm_birth_year_stored());
        d.move_ceedays_month(&mut c.comm_birth_month_stored());
        d.move_ceedays_day(&mut c.comm_birth_day_stored());
        // Both lengths say 10, and both items have 8: what follows them is
        // binary zeros here.
        let of_ten = |item: &[u8]| [&item[2..], &[0, 0]].concat();
        let date = of_ten(d.as_bytes());
        let format = of_ten(self.s.date_of_birth_format.as_bytes());
        let (born, feedback) = self.cics.ceedays(&date, &format);
        if &feedback[..8] != CEE000 {
            self.bad_birth(b"Z");
            self.cics.display(&[
                b"CEEDAYS failed, FORMAT LENGTH 10 with msg ",
                message(&feedback).as_bytes(),
                b" for date YYYYMMDD",
                self.s.date_of_birth_for_ceedays.as_bytes(),
            ]);
            return Ok(());
        }
        let today = self.cics.ceeloct();
        if &today.feedback[..8] != CEE000 {
            self.s
                .ws_date_of_birth_error
                .set_ws_date_of_birth_error(b"Y");
            let message = message(&today.feedback);
            self.cics
                .display(&[b"CEEDLOCT failed with msg ", message.as_bytes()]);
            return Ok(());
        }
        let this_year = std::str::from_utf8(&today.gregorian[..4]).expect("digits");
        let this_year: i64 = this_year.parse().expect("a year");
        if this_year - year.operand() > 150 {
            self.bad_birth(b"O");
        } else if i32::from_be_bytes(today.lilian) < i32::from_be_bytes(born) {
            self.bad_birth(b"Y");
        }
        Ok(())
    }
}
