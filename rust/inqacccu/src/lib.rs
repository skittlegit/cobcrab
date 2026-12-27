//! INQACCCU, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/INQACCCU.cbl`.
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

use cbsa::{binary, deadlock, report, resps, signed, storm_drain, ACCOUNT};
use cobol_cics::{resp, row, Host};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::{digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

const OPEN: &str = "\
    OPEN ACC-CURSOR FOR SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, \
    ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, \
    ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, \
    ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT \
    WHERE ACCOUNT_CUSTOMER_NUMBER = ? AND ACCOUNT_SORTCODE = ?";

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run INQACCCU in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<1985>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"INQACCCU", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/INQACCCU.cbl:193`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// COMM-SUCCESS of a customer whose accounts cannot be read, and why.
    fn failed(&mut self, why: &[u8]) {
        let c = &mut self.s.dfhcommarea;
        c.set_comm_success(b"N");
        c.set_customer_found(b"N");
        c.set_comm_fail_code(why);
    }

    /// Write down that the work could not be rolled back, say so, and abend
    /// past every exit.
    fn not_rolled_back(&mut self, what: &[u8], said: &[&[u8]]) -> Leave {
        let (resp, resp2) = resps(self.cics);
        let text = [what, b"EIBRESP=", &signed(resp), b" RESP2=", &signed(resp2)];
        if let Err(abend) = report(self.cics, b"HROL", (resp, resp2), 0, &text) {
            return abend;
        }
        self.cics.display(said);
        self.cics.abend_cancel(b"HROL").into()
    }

    /// SYNCPOINT ROLLBACK after a cursor's SQLCODE, or `not_rolled_back`.
    fn roll_back(&mut self, code: i32, what: &[u8], said: &[u8]) -> Result<(), Leave> {
        let resp = self.cics.syncpoint(true);
        if resp == resp::NORMAL {
            return Ok(());
        }
        Err(self.not_rolled_back(
            what,
            &[
                said,
                &signed(code),
                b",RESP=",
                binary(resp).as_bytes(),
                b",RESP2=",
                binary(0).as_bytes(),
            ],
        ))
    }

    /// STRING of the parts of a date of the row, as ddmmyyyy: their bytes,
    /// whatever they are.
    fn ddmmyyyy(&mut self, date: &[u8]) -> Vec<u8> {
        let d = &mut self.s.db2_date_reformat;
        d.set_db2_date_reformat(date);
        let parts = [
            d.db2_date_ref_day_stored().bytes,
            d.db2_date_ref_mnth_stored().bytes,
            d.db2_date_ref_yr_stored().bytes,
        ];
        parts.concat()
    }

    /// `PREMIERE` (`src/base/cobol_src/INQACCCU.cbl:194-194`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/INQACCCU.cbl:195-227`).
    ///
    /// ```text
    ///        A010.
    ///            MOVE 'N' TO COMM-SUCCESS
    ///            MOVE '0' TO COMM-FAIL-CODE
    ///
    ///            EXEC CICS HANDLE ABEND
    ///               LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE OF CUSTOMER-KY.
    ///
    ///       *
    ///       *    CUSTOMER-CHECK LINKS to program INQCUST to retrieve the
    ///       *    customer information.
    ///       *
    ///
    ///            PERFORM CUSTOMER-CHECK.
    ///
    ///       *
    ///       *    If a  matching customer was not returned then set fail flags
    ///       *
    ///            IF CUSTOMER-FOUND = 'N'
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '1' TO COMM-FAIL-CODE
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF
    ///
    ///
    ///            PERFORM READ-ACCOUNT-DB2
    ///       *
    ///       * Return the ACCOUNT data to the COMMAREA
    ///       *
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(b"0");
        self.cics.handle("ABEND LABEL");
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.customer_ky.set_required_sort_code(&sortcode);
        self.customer_check()?;
        if self.s.dfhcommarea.customer_found() == b"N" {
            self.s.dfhcommarea.set_comm_success(b"N");
            self.s.dfhcommarea.set_comm_fail_code(b"1");
            return self.get_me_out_of_here();
        }
        self.read_account_db2()?;
        self.get_me_out_of_here()
    }

    /// `READ-ACCOUNT-DB2` (`src/base/cobol_src/INQACCCU.cbl:233-233`).
    ///
    /// ```text
    ///        READ-ACCOUNT-DB2 SECTION.
    /// ```
    fn read_account_db2(&mut self) -> Result<(), Leave> {
        self.rad010()
    }

    /// `RAD010` (`src/base/cobol_src/INQACCCU.cbl:234-448`).
    ///
    /// ```text
    ///        RAD010.
    ///       *
    ///       *    Get accounts from account datastore
    ///       *
    ///
    ///       *
    ///       *    Open the DB2 CURSOR
    ///       *
    ///
    ///            MOVE CUSTOMER-NUMBER IN DFHCOMMAREA TO HV-ACCOUNT-CUST-NO.
    ///            MOVE  SORTCODE TO HV-ACCOUNT-SORTCODE.
    ///
    ///            EXEC SQL OPEN
    ///               ACC-CURSOR
    ///            END-EXEC.
    ///
    ///            MOVE SQLCODE TO SQLCODE-DISPLAY.
    ///
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               MOVE 'N'  TO COMM-SUCCESS
    ///               MOVE 'N'  TO CUSTOMER-FOUND
    ///               MOVE '2'  TO COMM-FAIL-CODE
    ///               MOVE ZERO TO NUMBER-OF-ACCOUNTS
    ///
    ///               EXEC CICS SYNCPOINT ROLLBACK
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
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
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'RAD010 - Unable to perform Synpoint Rollback'
    ///                        DELIMITED BY SIZE,
    ///                        '. Possible Integrity issue following DB2 '
    ///                        DELIMITED BY SIZE,
    ///                        'CURSOR OPEN' DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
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
    ///                  DISPLAY 'INQACCCU: Unable to perform Synpoint Rollback'
    ///                  '. Possible Integrity issue following DB2 CURSOR OPEN'
    ///                  ' SQLCODE=' SQLCODE-DISPLAY
    ///                  ',RESP=' WS-CICS-RESP
    ///                  ',RESP2=' WS-CICS-RESP2
    ///                  EXEC CICS ABEND
    ///                     ABCODE ('HROL')
    ///                     CANCEL
    ///                  END-EXEC
    ///
    ///               END-IF
    ///               GO TO RAD999
    ///            END-IF.
    ///
    ///       *
    ///       *    Retrieve each of the accounts associated with this customer
    ///       *
    ///            PERFORM FETCH-DATA.
    ///
    ///       *
    ///       *    Close the DB2 CURSOR
    ///       *
    ///            EXEC SQL CLOSE
    ///                           ACC-CURSOR
    ///            END-EXEC.
    ///
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///               DISPLAY 'Failure when attempting to close the DB2 CURSOR'
    ///                   ' ACC-CURSOR. With SQL code='
    ///                   SQLCODE-DISPLAY
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE 'N' TO CUSTOMER-FOUND
    ///               MOVE '4' TO COMM-FAIL-CODE
    ///
    ///               EXEC CICS SYNCPOINT
    ///                  ROLLBACK
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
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
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'RAD010(2)- Unable to perform Syncpoint'
    ///                        DELIMITED BY SIZE,
    ///                        'Rollback. Possible Integrity issue following'
    ///                        DELIMITED BY SIZE,
    ///                        'CURSOR CLOSE' DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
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
    ///       *          '. Possible Integrity issue following DB2 CURSOR CLOSE'
    ///       *          ' SQLCODE=' SQLCODE-DISPLAY
    ///       *          ',RESP=' WS-CICS-RESP
    ///       *          ',RESP2=' WS-CICS-RESP2
    ///
    ///                  DISPLAY 'INQACCCU:Unable to perform Synpoint ROLLBACK'
    ///                          '. Possible Integrity issue following '
    ///                          'DB2 CURSOR OPEN SQLCODE=' SQLCODE-DISPLAY
    ///                          ',RESP=' WS-CICS-RESP
    ///                          ',RESP2=' WS-CICS-RESP2
    ///
    ///                  EXEC CICS ABEND
    ///                     ABCODE ('HROL')
    ///                     CANCEL
    ///                  END-EXEC
    ///               END-IF
    ///
    ///               GO TO RAD999
    ///            END-IF.
    ///
    ///            MOVE 'Y' TO COMM-SUCCESS.
    /// ```
    fn rad010(&mut self) -> Result<(), Leave> {
        let h = &mut self.s.host_account_row;
        h.set_hv_account_cust_no(&self.s.dfhcommarea.customer_number_stored().bytes);
        h.set_hv_account_sortcode(self.s.sortcode.as_bytes());
        let key = [
            Host::char(h.hv_account_cust_no()),
            Host::char(h.hv_account_sortcode()),
        ];
        let code = self.cics.sql(OPEN, &key, &mut []);
        if code != 0 {
            self.check_for_storm_drain_db2()?;
            self.failed(b"2");
            self.s.dfhcommarea.set_number_of_accounts(&literal(0));
            return self.roll_back(
        code,
        b"RAD010 - Unable to perform Synpoint Rollback. Possible Integrity issue following DB2 CURSOR OPEN",
        b"INQACCCU: Unable to perform Synpoint Rollback. Possible Integrity issue following DB2 CURSOR OPEN SQLCODE=",
    );
        }
        // After a FETCH that failed the ROLLBACK has closed the cursor, so the
        // CLOSE fails too, and its '4' takes the place of the '3'.
        self.fetch_data()?;
        let code = self.cics.sql("CLOSE ACC-CURSOR", &[], &mut []);
        if code != 0 {
            self.cics.display(&[
                b"Failure when attempting to close the DB2 CURSOR ACC-CURSOR. With SQL code=",
                &signed(code),
            ]);
            self.check_for_storm_drain_db2()?;
            self.failed(b"4");
            return self.roll_back(
        code,
        b"RAD010(2)- Unable to perform SyncpointRollback. Possible Integrity issue followingCURSOR CLOSE",
        b"INQACCCU:Unable to perform Synpoint ROLLBACK. Possible Integrity issue following DB2 CURSOR OPEN SQLCODE=",
    );
        }
        self.s.dfhcommarea.set_comm_success(b"Y");
        Ok(())
    }

    /// `FETCH-DATA` (`src/base/cobol_src/INQACCCU.cbl:454-454`).
    ///
    /// ```text
    ///        FETCH-DATA SECTION.
    /// ```
    fn fetch_data(&mut self) -> Result<(), Leave> {
        self.fd010()
    }

    /// `FD010` (`src/base/cobol_src/INQACCCU.cbl:455-633`).
    ///
    /// ```text
    ///        FD010.
    ///       *
    ///       *    Fetch each account in turn, & store data until there are no
    ///       *    more rows to process. (There is a maximum of 20 accounts per
    ///       *    customer).
    ///       *
    ///            MOVE ZERO TO NUMBER-OF-ACCOUNTS.
    ///
    ///            PERFORM UNTIL SQLCODE NOT = 0 OR
    ///            NUMBER-OF-ACCOUNTS = 20
    ///
    ///               EXEC SQL FETCH FROM ACC-CURSOR
    ///               INTO :HV-ACCOUNT-EYECATCHER,
    ///                    :HV-ACCOUNT-CUST-NO,
    ///                    :HV-ACCOUNT-SORTCODE,
    ///                    :HV-ACCOUNT-ACC-NO,
    ///                    :HV-ACCOUNT-ACC-TYPE,
    ///                    :HV-ACCOUNT-INT-RATE,
    ///                    :HV-ACCOUNT-OPENED,
    ///                    :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                    :HV-ACCOUNT-LAST-STMT,
    ///                    :HV-ACCOUNT-NEXT-STMT,
    ///                    :HV-ACCOUNT-AVAIL-BAL,
    ///                    :HV-ACCOUNT-ACTUAL-BAL
    ///               END-EXEC
    ///
    ///       *
    ///       *       If there is no data found at all, then return a
    ///       *       low value record
    ///       *
    ///               IF SQLCODE = +100
    ///                   MOVE 'Y' TO COMM-SUCCESS
    ///                   GO TO FD999
    ///               END-IF
    ///
    ///               IF SQLCODE NOT = 0
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///                  DISPLAY 'Failure when attempting to FETCH from the'
    ///                     ' DB2 CURSOR ACC-CURSOR. With SQL code='
    ///                     SQLCODE-DISPLAY
    ///       *
    ///       *          Check if SQLCODE indicates that Storm Drain processing
    ///       *          is applicable in a workload if activated
    ///       *
    ///                  PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///                  MOVE 'N'  TO COMM-SUCCESS
    ///                  MOVE 'N'  TO CUSTOMER-FOUND
    ///                  MOVE ZERO TO NUMBER-OF-ACCOUNTS
    ///                  MOVE '3' TO COMM-FAIL-CODE
    ///
    ///                  EXEC CICS SYNCPOINT
    ///                     ROLLBACK
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///                  IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *             Preserve the RESP and RESP2, then set up the
    ///       *             standard ABEND info before getting the applid,
    ///       *             date/time etc. and linking to the Abend Handler
    ///       *             program.
    ///       *
    ///                     INITIALIZE ABNDINFO-REC
    ///                     MOVE EIBRESP    TO ABND-RESPCODE
    ///                     MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *             Get supplemental information
    ///       *
    ///                     EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                     END-EXEC
    ///
    ///                     MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                     MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                     PERFORM POPULATE-TIME-DATE
    ///
    ///                     MOVE WS-ORIG-DATE TO ABND-DATE
    ///                     STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                        INTO ABND-TIME
    ///                     END-STRING
    ///
    ///                     MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                     MOVE 'HROL'      TO ABND-CODE
    ///
    ///                     EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                     END-EXEC
    ///
    ///                     MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                     STRING 'FD010 - Unable to perform Syncpoint'
    ///                        DELIMITED BY SIZE,
    ///                        'Rollback. Possible Integrity issue following'
    ///                        DELIMITED BY SIZE,
    ///                        'DB2 FETCH' DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                     END-STRING
    ///
    ///                     EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                     END-EXEC
    ///
    ///                     DISPLAY 'INQACCCU: Unable to perform Syncpoint '
    ///                        'ROLLBACK. Possible Integrity issue following'
    ///                        ' DB2 FETCH. SQLCODE=' SQLCODE-DISPLAY
    ///                        ',RESP=' WS-CICS-RESP
    ///                        ',RESP2=' WS-CICS-RESP2
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE ('HROL')
    ///                        CANCEL
    ///                     END-EXEC
    ///
    ///                  END-IF
    ///                  GO TO FD999
    ///
    ///               END-IF
    ///
    ///               ADD 1 TO NUMBER-OF-ACCOUNTS GIVING NUMBER-OF-ACCOUNTS
    ///       *
    ///       *       If we find a matching customer
    ///       *
    ///               MOVE HV-ACCOUNT-EYECATCHER
    ///                  TO COMM-EYE(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-CUST-NO
    ///                   TO COMM-CUSTNO(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-SORTCODE
    ///                   TO COMM-SCODE(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-ACC-NO
    ///                   TO COMM-ACCNO(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-ACC-TYPE
    ///                   TO COMM-ACC-TYPE(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-INT-RATE
    ///                   TO COMM-INT-RATE(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-OPENED TO DB2-DATE-REFORMAT
    ///
    ///               STRING DB2-DATE-REF-DAY
    ///                 DB2-DATE-REF-MNTH
    ///                 DB2-DATE-REF-YR
    ///                 DELIMITED BY SIZE
    ///                 INTO COMM-OPENED(NUMBER-OF-ACCOUNTS)
    ///               END-STRING
    ///
    ///               MOVE HV-ACCOUNT-OVERDRAFT-LIM
    ///                  TO COMM-OVERDRAFT(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-LAST-STMT TO DB2-DATE-REFORMAT
    ///
    ///               STRING DB2-DATE-REF-DAY
    ///                  DB2-DATE-REF-MNTH
    ///                  DB2-DATE-REF-YR
    ///                  DELIMITED BY SIZE
    ///                  INTO COMM-LAST-STMT-DT(NUMBER-OF-ACCOUNTS)
    ///               END-STRING
    ///
    ///               MOVE HV-ACCOUNT-NEXT-STMT TO DB2-DATE-REFORMAT
    ///
    ///               STRING DB2-DATE-REF-DAY
    ///                  DB2-DATE-REF-MNTH
    ///                  DB2-DATE-REF-YR
    ///                  DELIMITED BY SIZE
    ///                  INTO COMM-NEXT-STMT-DT(NUMBER-OF-ACCOUNTS)
    ///               END-STRING
    ///
    ///               MOVE HV-ACCOUNT-ACTUAL-BAL
    ///                  TO COMM-ACTUAL-BAL(NUMBER-OF-ACCOUNTS)
    ///               MOVE HV-ACCOUNT-AVAIL-BAL
    ///                  TO COMM-AVAIL-BAL(NUMBER-OF-ACCOUNTS)
    ///
    ///            END-PERFORM.
    /// ```
    fn fd010(&mut self) -> Result<(), Leave> {
        self.s.dfhcommarea.set_number_of_accounts(&literal(0));
        for n in 1..=20 {
            let h = &mut self.s.host_account_row;
            let code = self.cics.sql(
                "FETCH ACC-CURSOR",
                &[],
                &mut row(h.as_bytes_mut(), &ACCOUNT),
            );
            if code == 100 {
                self.s.dfhcommarea.set_comm_success(b"Y");
                return Ok(());
            }
            if code != 0 {
                self.cics.display(&[
            b"Failure when attempting to FETCH from the DB2 CURSOR ACC-CURSOR. With SQL code=",
            &signed(code),
        ]);
                self.check_for_storm_drain_db2()?;
                self.failed(b"3");
                self.s.dfhcommarea.set_number_of_accounts(&literal(0));
                return self.roll_back(
            code,
            b"FD010 - Unable to perform SyncpointRollback. Possible Integrity issue followingDB2 FETCH",
            b"INQACCCU: Unable to perform Syncpoint ROLLBACK. Possible Integrity issue following DB2 FETCH. SQLCODE=",
        );
            }
            let h = self.s.host_account_row.clone();
            let opened = self.ddmmyyyy(h.hv_account_opened());
            let last = self.ddmmyyyy(h.hv_account_last_stmt());
            let next = self.ddmmyyyy(h.hv_account_next_stmt());
            let number = |f: Result<Field, _>| f.expect("a number of the row");
            let c = &mut self.s.dfhcommarea;
            c.set_number_of_accounts(&literal(n as i32));
            c.set_comm_eye(n, h.hv_account_eyecatcher());
            c.set_comm_custno(n, h.hv_account_cust_no());
            c.set_comm_scode(n, h.hv_account_sortcode());
            c.set_comm_accno(n, &digits(h.hv_account_acc_no(), 8));
            c.set_comm_acc_type(n, h.hv_account_acc_type());
            c.set_comm_int_rate(n, &number(h.hv_account_int_rate()));
            c.set_comm_opened_group(n, &opened);
            c.set_comm_overdraft(n, &number(h.hv_account_overdraft_lim()));
            c.set_comm_last_stmt_group(n, &last);
            c.set_comm_next_stmt_group(n, &next);
            c.set_comm_actual_bal(n, &number(h.hv_account_actual_bal()));
            c.set_comm_avail_bal(n, &number(h.hv_account_avail_bal()));
        }
        Ok(())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/INQACCCU.cbl:638-638`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/INQACCCU.cbl:639-646`).
    ///
    /// ```text
    ///        GMOFH010.
    ///       *
    ///       *    Return control back to CICS
    ///       *
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///
    ///            GOBACK.
    /// ```
    fn gmofh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `CHECK-FOR-STORM-DRAIN-DB2` (`src/base/cobol_src/INQACCCU.cbl:655-655`).
    ///
    /// ```text
    ///        CHECK-FOR-STORM-DRAIN-DB2 SECTION.
    /// ```
    fn check_for_storm_drain_db2(&mut self) -> Result<(), Leave> {
        self.cfsdd010()
    }

    /// `CFSDD010` (`src/base/cobol_src/INQACCCU.cbl:656-678`).
    ///
    /// ```text
    ///        CFSDD010.
    ///
    ///       *
    ///       *    Check if the Sqlcode is one that will
    ///       *    trigger Storm Drain is active in Workload
    ///       *
    ///            EVALUATE SQLCODE
    ///
    ///               WHEN 923
    ///                  MOVE 'DB2 Connection lost ' TO STORM-DRAIN-CONDITION
    ///
    ///               WHEN OTHER
    ///                  MOVE 'Not Storm Drain     ' TO STORM-DRAIN-CONDITION
    ///
    ///            END-EVALUATE.
    ///
    ///            IF STORM-DRAIN-CONDITION NOT EQUAL 'Not Storm Drain     '
    ///               DISPLAY 'INQACCCU: Check-For-Storm-Drain-DB2: Storm '
    ///                       'Drain condition (' STORM-DRAIN-CONDITION ') '
    ///                       'has been met (' SQLCODE-DISPLAY ').'
    ///            ELSE
    ///               CONTINUE
    ///            END-IF.
    /// ```
    fn cfsdd010(&mut self) -> Result<(), Leave> {
        self.s
            .storm_drain_condition
            .set_storm_drain_condition(b"Not Storm Drain");
        storm_drain(self.cics, "INQACCCU");
        Ok(())
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/INQACCCU.cbl:688-688`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/INQACCCU.cbl:689-823`).
    ///
    /// ```text
    ///        AH010.
    ///
    ///            EXEC CICS ASSIGN
    ///               ABCODE(MY-ABEND-CODE)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Evaluate the Abend code that is returned
    ///       *     - For DB2 AD2Z ... provide some diagnostics.
    ///       *     - For VSAM RLS abends: AFCR, AFCS and AFCT record the
    ///       *       Abend as happening but do not abend ... leave this to
    ///       *       CPSM WLM "Storm drain" (Abend probability) to handle
    ///       *     If not a "storm drain" ... take the abend afterwards
    ///       *
    ///            EVALUATE MY-ABEND-CODE
    ///
    ///       *
    ///       *       DB2 AD2Z abend
    ///       *
    ///               WHEN 'AD2Z'
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK DETECTED IN INQACCCU, SQLCODE='
    ///                     SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK FOR ACCOUNT '
    ///                     HV-ACCOUNT-ACC-NO
    ///                  DISPLAY  'SQLSTATE=' SQLSTATE
    ///                           ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
    ///                           ',sqlerrd(1)=' sqlerrd(1)
    ///                           ',sqlerrd(2)=' sqlerrd(2)
    ///                           ',sqlerrd(3)=' sqlerrd(3)
    ///                           ',sqlerrd(4)=' sqlerrd(4)
    ///                           ',sqlerrd(5)=' sqlerrd(5)
    ///                           ',sqlerrd(6)=' sqlerrd(6)
    ///
    ///       *
    ///       *          VSAM RLS abends, subject to CPSM WLM Storm Drain check
    ///       *          if handled (as here) and Workload Abend Thresholds are
    ///       *          Set.
    ///       *
    ///               WHEN 'AFCR'
    ///
    ///               WHEN 'AFCS'
    ///
    ///               WHEN 'AFCT'
    ///                  MOVE 'Y' TO WS-STORM-DRAIN
    ///                  DISPLAY 'INQACCCU: Check-For-Storm-Drain-VSAM: Storm '
    ///                         'Drain condition (Abend ' MY-ABEND-CODE ') '
    ///                         'has been met.'
    ///
    ///                  EXEC CICS SYNCPOINT ROLLBACK
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///                  IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *             Preserve the RESP and RESP2, then set up the
    ///       *             standard ABEND info before getting the applid,
    ///       *             date/time etc. and linking to the Abend Handler
    ///       *             program.
    ///       *
    ///                     INITIALIZE ABNDINFO-REC
    ///                     MOVE EIBRESP    TO ABND-RESPCODE
    ///                     MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *             Get supplemental information
    ///       *
    ///                     EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                     END-EXEC
    ///
    ///                     MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                     MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                     PERFORM POPULATE-TIME-DATE
    ///
    ///                     MOVE WS-ORIG-DATE TO ABND-DATE
    ///                     STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                            WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                           INTO ABND-TIME
    ///                     END-STRING
    ///
    ///                     MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                     MOVE 'HROL'      TO ABND-CODE
    ///
    ///                     EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                     END-EXEC
    ///
    ///                     MOVE 0 TO ABND-SQLCODE
    ///
    ///                     STRING 'AH010 -Unable to perform SYNCPOINT '
    ///                        DELIMITED BY SIZE,
    ///                        'ROLLBACK' DELIMITED BY SIZE,
    ///                        ' Possible integrity issue following VSAM RLS '
    ///                        DELIMITED BY SIZE,
    ///                        ' abend.' DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                     END-STRING
    ///
    ///                     EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                     END-EXEC
    ///
    ///                     DISPLAY 'INQACCC: Unable to perform Syncpoint.'
    ///                        ' Rollback. Possible Integrity issue following '
    ///                        ' VSAM RLS abend RESP CODE=' WS-CICS-RESP
    ///                        ' RESP2 CODE=' WS-CICS-RESP2
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE ('HROL')
    ///                        CANCEL
    ///                     END-EXEC
    ///
    ///                  END-IF
    ///
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///
    ///                  EXEC CICS RETURN
    ///                  END-EXEC
    ///
    ///            END-EVALUATE.
    ///
    ///            IF WS-STORM-DRAIN = 'N'
    ///               EXEC CICS ABEND
    ///                  ABCODE( MY-ABEND-CODE)
    ///                  NODUMP
    ///                  CANCEL
    ///               END-EXEC
    ///            END-IF.
    /// ```
    fn ah010(&mut self) -> Result<(), Leave> {
        let mut abend = [b' '; 4];
        self.cics.assign("ABCODE", &mut abend);
        self.s.my_abend_code.set_my_abend_code(&abend);
        match &abend {
            b"AD2Z" => {
                let code = self.cics.sqlca().code();
                self.cics.display(&[
                    b"DB2 DEADLOCK DETECTED IN INQACCCU, SQLCODE=",
                    &signed(code),
                ]);
                let account = self.s.host_account_row.hv_account_acc_no();
                self.cics.display(&[b"DB2 DEADLOCK FOR ACCOUNT ", account]);
                let said = deadlock(self.cics.sqlca(), "sqlerrd");
                self.cics.display(&[&said]);
            }
            b"AFCR" | b"AFCS" | b"AFCT" => {
                self.s.ws_storm_drain.set_ws_storm_drain(b"Y");
                self.cics.display(&[
                    b"INQACCCU: Check-For-Storm-Drain-VSAM: Storm Drain condition (Abend ",
                    &abend,
                    b") has been met.",
                ]);
                let resp = self.cics.syncpoint(true);
                if resp != resp::NORMAL {
                    return Err(self.not_rolled_back(
                b"AH010 -Unable to perform SYNCPOINT ROLLBACK Possible integrity issue following VSAM RLS  abend.",
                &[
                    b"INQACCC: Unable to perform Syncpoint. Rollback.",
                    b" Possible Integrity issue following  VSAM RLS abend RESP CODE=",
                    binary(resp).as_bytes(),
                    b" RESP2 CODE=",
                    binary(0).as_bytes(),
                ],
            ));
                }
                self.s.dfhcommarea.set_comm_success(b"N");
                self.cics.return_(None, b"")?;
                return Err(Leave::Ended);
            }
            _ => {}
        }
        // WS-STORM-DRAIN is still 'N'.
        Err(self.cics.abend_cancel(&abend).into())
    }

    /// `CUSTOMER-CHECK` (`src/base/cobol_src/INQACCCU.cbl:829-829`).
    ///
    /// ```text
    ///        CUSTOMER-CHECK SECTION.
    /// ```
    fn customer_check(&mut self) -> Result<(), Leave> {
        self.cc010()
    }

    /// `CC010` (`src/base/cobol_src/INQACCCU.cbl:830-860`).
    ///
    /// ```text
    ///        CC010.
    ///       *
    ///       *    Retrieve customer information by linking to INQCUST
    ///       *
    ///
    ///            IF CUSTOMER-NUMBER IN DFHCOMMAREA = ZERO
    ///               MOVE 'N' TO CUSTOMER-FOUND
    ///               MOVE ZERO TO NUMBER-OF-ACCOUNTS
    ///               GO TO CC999
    ///            END-IF.
    ///
    ///            IF CUSTOMER-NUMBER IN DFHCOMMAREA = '9999999999'
    ///               MOVE 'N' TO CUSTOMER-FOUND
    ///               MOVE ZERO TO NUMBER-OF-ACCOUNTS
    ///               GO TO CC999
    ///            END-IF.
    ///
    ///            INITIALIZE INQCUST-COMMAREA.
    ///
    ///            MOVE CUSTOMER-NUMBER IN DFHCOMMAREA TO INQCUST-CUSTNO.
    ///
    ///            EXEC CICS LINK PROGRAM('INQCUST ')
    ///               COMMAREA(INQCUST-COMMAREA)
    ///            END-EXEC.
    ///
    ///            IF INQCUST-INQ-SUCCESS = 'Y'
    ///               MOVE 'Y' TO CUSTOMER-FOUND
    ///            ELSE
    ///               MOVE 'N' TO CUSTOMER-FOUND
    ///               MOVE ZERO TO NUMBER-OF-ACCOUNTS
    ///            END-IF.
    /// ```
    fn cc010(&mut self) -> Result<(), Leave> {
        let c = &mut self.s.dfhcommarea;
        let mut asked = c.customer_number_stored();
        if asked.whole() == 0 || asked.bytes == b"9999999999" {
            c.set_customer_found(b"N");
            c.set_number_of_accounts(&literal(0));
            return Ok(());
        }
        let i = &mut self.s.inqcust_commarea;
        i.initialize();
        i.move_inqcust_custno(&mut asked);
        let resp = self.cics.link(b"INQCUST ", i.as_bytes_mut())?;
        self.cics.unhandled(resp)?;
        if i.inqcust_inq_success() == b"Y" {
            c.set_customer_found(b"Y");
        } else {
            c.set_customer_found(b"N");
            c.set_number_of_accounts(&literal(0));
        }
        Ok(())
    }
}
