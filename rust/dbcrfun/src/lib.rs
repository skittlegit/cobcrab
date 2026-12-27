//! DBCRFUN, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/DBCRFUN.cbl`.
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

use cbsa::{
    binary, deadlock, processed, report, resps, signed, storm_drain, ACCOUNT, ACCOUNT_KEY,
    INSERT_PROCTRAN, PROCTRAN, SELECT_ACCOUNT, UPDATE_ACCOUNT,
};
use cobol_cics::{hosts, resp, row};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{Field, Store};
use cobol_record::runtime::{digits, literal};
use cobol_record::Stored;
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;
use std::cmp::Ordering;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run DBCRFUN in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<92>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"DBCRFUN", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/DBCRFUN.cbl:198`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// COMM-SUCCESS of an amount not posted, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(why);
    }

    /// COMM-FACILTYPE = 496: a payment through the API, not at a counter.
    fn is_payment(&self) -> bool {
        let type_ = self.s.dfhcommarea.comm_faciltype();
        let payment = literal(496).decimal();
        type_.is_ok_and(|t| t.decimal().compare(&payment) == Ordering::Equal)
    }

    /// COMM-AMT for a comparison or a COMPUTE, which rewrite its sign.
    fn amount(&mut self) -> Stored {
        let amount = self.s.dfhcommarea.comm_amt_stored();
        let mut left = amount.clone();
        left.read();
        self.s.dfhcommarea.set_comm_amt_stored(&left);
        amount
    }

    /// COMPUTE of a balance and COMM-AMT.
    fn added(&mut self, balance: Result<Field, impl std::fmt::Debug>) -> Field {
        let mut balance = balance.expect("a number of the row");
        let sum = balance.decimal().add(&self.amount().decimal());
        balance.store(&sum, Store::TRUNCATE).expect("it truncates");
        balance
    }

    /// `PREMIERE` (`src/base/cobol_src/DBCRFUN.cbl:199-199`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/DBCRFUN.cbl:200-229`).
    ///
    /// ```text
    ///        A010.
    ///            MOVE 'N' TO COMM-SUCCESS
    ///            MOVE '0' TO COMM-FAIL-CODE
    ///
    ///       *
    ///       *    Set up some Abend handling
    ///       *
    ///            EXEC CICS HANDLE ABEND
    ///               LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            MOVE SORTCODE TO COMM-SORTC.
    ///            MOVE SORTCODE TO DESIRED-SORT-CODE.
    ///
    ///       *
    ///       *    Determine what kind of ACCOUNT datastore we should
    ///       *    be accessing
    ///       *
    ///
    ///
    ///       *
    ///       *           Go and update the ACCOUNT record
    ///       *
    ///             PERFORM UPDATE-ACCOUNT-DB2.
    ///       *
    ///       *    The COMMAREA values have now been set so all we need to do
    ///       *    is finish
    ///       *
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(b"0");
        self.cics.handle("ABEND LABEL");
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.dfhcommarea.set_comm_sortc(&sortcode);
        self.s.desired_acc_key.set_desired_sort_code(&sortcode);
        self.update_account_db2()?;
        self.get_me_out_of_here()
    }

    /// `UPDATE-ACCOUNT-DB2` (`src/base/cobol_src/DBCRFUN.cbl:235-235`).
    ///
    /// ```text
    ///        UPDATE-ACCOUNT-DB2 SECTION.
    /// ```
    fn update_account_db2(&mut self) -> Result<(), Leave> {
        self.uad010()
    }

    /// `UAD010` (`src/base/cobol_src/DBCRFUN.cbl:236-441`).
    ///
    /// ```text
    ///        UAD010.
    ///
    ///            MOVE COMM-ACCNO TO DESIRED-ACC-NO.
    ///            MOVE DESIRED-SORT-CODE TO HV-ACCOUNT-SORTCODE.
    ///            MOVE DESIRED-ACC-NO TO HV-ACCOUNT-ACC-NO.
    ///
    ///       *
    ///       *    Retrieve the account information
    ///       *
    ///            EXEC SQL
    ///               SELECT ACCOUNT_EYECATCHER,
    ///                      ACCOUNT_CUSTOMER_NUMBER,
    ///                      ACCOUNT_SORTCODE,
    ///                      ACCOUNT_NUMBER,
    ///                      ACCOUNT_TYPE,
    ///                      ACCOUNT_INTEREST_RATE,
    ///                      ACCOUNT_OPENED,
    ///                      ACCOUNT_OVERDRAFT_LIMIT,
    ///                      ACCOUNT_LAST_STATEMENT,
    ///                      ACCOUNT_NEXT_STATEMENT,
    ///                      ACCOUNT_AVAILABLE_BALANCE,
    ///                      ACCOUNT_ACTUAL_BALANCE
    ///               INTO  :HV-ACCOUNT-EYECATCHER,
    ///                     :HV-ACCOUNT-CUST-NO,
    ///                     :HV-ACCOUNT-SORTCODE,
    ///                     :HV-ACCOUNT-ACC-NO,
    ///                     :HV-ACCOUNT-ACC-TYPE,
    ///                     :HV-ACCOUNT-INT-RATE,
    ///                     :HV-ACCOUNT-OPENED,
    ///                     :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                     :HV-ACCOUNT-LAST-STMT,
    ///                     :HV-ACCOUNT-NEXT-STMT,
    ///                     :HV-ACCOUNT-AVAIL-BAL,
    ///                     :HV-ACCOUNT-ACTUAL-BAL
    ///               FROM ACCOUNT
    ///               WHERE  (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                       ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that select was successful. If it wasn't then deal with
    ///       *    it
    ///       *
    ///            IF SQLCODE NOT = 0
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///
    ///               IF SQLCODE = +100
    ///                  MOVE '1' TO COMM-FAIL-CODE
    ///               ELSE
    ///                  MOVE '2' TO COMM-FAIL-CODE
    ///               END-IF
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               GO TO UAD999
    ///
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    Is the amount being requested a debit or a credit?
    ///       *    If it is a CREDIT (+) then we don't need to ensure that
    ///       *    the available balance has sufficient funds, because this
    ///       *    is money coming in.
    ///       *
    ///
    ///            IF COMM-AMT < 0
    ///       *
    ///       *       The amount being requested is a DEBIT/Payment (-)
    ///       *       so we do need to check that the available
    ///       *       balance is sufficient to cover the amount being
    ///       *       asked for. If there are NOT sufficient funds the
    ///       *       request is denied so remove the record LOCK and
    ///       *       and finish.
    ///       *
    ///       D       DISPLAY 'COMM-AMT IS negative'
    ///
    ///
    ///       *
    ///       *       Check to see whether the Payment is being
    ///       *       requested from a MORTGAGE or LOAN account. We only make
    ///       *       this check for PAYMENTs (we don't make this check for
    ///       *       requests via the Teller). How do we know it is a PAYMENT
    ///       *       as opposed to a Teller, this is determined by the
    ///       *       COMM-FACILTYPE(496 = NONE)
    ///       *       If it is a PAYMENT being requested from a MORTGAGE or
    ///       *       LOAN account then set an appropriate fail code (4)
    ///       *       and finish up.
    ///       *
    ///               IF (HV-ACCOUNT-ACC-TYPE = 'MORTGAGE'
    ///               AND COMM-FACILTYPE = 496)
    ///               OR (HV-ACCOUNT-ACC-TYPE = 'LOAN    '
    ///               AND COMM-FACILTYPE = 496)
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///                  MOVE '4' TO COMM-FAIL-CODE
    ///
    ///                  GO TO UAD999
    ///               END-IF
    ///
    ///               MOVE 0 TO WS-DIFFERENCE
    ///               COMPUTE WS-DIFFERENCE = HV-ACCOUNT-AVAIL-BAL
    ///                  + COMM-AMT
    ///
    ///               IF WS-DIFFERENCE < 0 AND COMM-FACILTYPE = 496
    ///       D          DISPLAY 'insufficient funds!'
    ///                  MOVE 'N' TO COMM-SUCCESS
    ///                  MOVE '3' TO COMM-FAIL-CODE
    ///
    ///                  GO TO UAD999
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    Check to see whether a Credit is being
    ///       *    requested from a MORTGAGE or LOAN account. We only make
    ///       *    this check for requests via the PAYMENT link
    ///       *    (we don't make this check for
    ///       *    requests via the Teller). How do we know it is a PAYMENT
    ///       *    as opposed to a Teller, this is determined by the
    ///       *    COMM-FACILTYPE(496 = NONE)
    ///       *    If it is a PAYMENT credit being requested
    ///       *    from a MORTGAGE or LOAN
    ///       *    account then set an appropriate fail code (4), remove
    ///       *    the record lock and finish up.
    ///       *
    ///            IF (HV-ACCOUNT-ACC-TYPE = 'MORTGAGE' AND
    ///            COMM-FACILTYPE = 496)
    ///            OR (HV-ACCOUNT-ACC-TYPE = 'LOAN    '
    ///            AND COMM-FACILTYPE = 496)
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '4' TO COMM-FAIL-CODE
    ///
    ///               GO TO UAD999
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    If the SQLCODE from the SELECT is OK then update
    ///       *    the record and update the details on the
    ///       *    PROCTRAN (Processed transaction) datastore.
    ///       *
    ///            COMPUTE HV-ACCOUNT-AVAIL-BAL =
    ///               HV-ACCOUNT-AVAIL-BAL + COMM-AMT.
    ///            COMPUTE HV-ACCOUNT-ACTUAL-BAL =
    ///               HV-ACCOUNT-ACTUAL-BAL + COMM-AMT.
    ///
    ///       *
    ///       *    Update the account record
    ///       *
    ///            EXEC SQL
    ///               UPDATE ACCOUNT
    ///               SET ACCOUNT_EYECATCHER = :HV-ACCOUNT-EYECATCHER,
    ///                   ACCOUNT_CUSTOMER_NUMBER = :HV-ACCOUNT-CUST-NO,
    ///                   ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE,
    ///                   ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO,
    ///                   ACCOUNT_TYPE = :HV-ACCOUNT-ACC-TYPE,
    ///                   ACCOUNT_INTEREST_RATE = :HV-ACCOUNT-INT-RATE,
    ///                   ACCOUNT_OPENED = :HV-ACCOUNT-OPENED,
    ///                   ACCOUNT_OVERDRAFT_LIMIT = :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                   ACCOUNT_LAST_STATEMENT = :HV-ACCOUNT-LAST-STMT,
    ///                   ACCOUNT_NEXT_STATEMENT = :HV-ACCOUNT-NEXT-STMT,
    ///                   ACCOUNT_AVAILABLE_BALANCE = :HV-ACCOUNT-AVAIL-BAL,
    ///                   ACCOUNT_ACTUAL_BALANCE = :HV-ACCOUNT-ACTUAL-BAL
    ///               WHERE (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                      ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the rewrite was successful then we need to pass back
    ///       *    the amended available balance and actual balance.
    ///       *
    ///            MOVE SQLCODE TO SQLCODE-DISPLAY.
    ///
    ///            MOVE HV-ACCOUNT-AVAIL-BAL TO
    ///               COMM-AV-BAL.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO
    ///               COMM-ACT-BAL.
    ///
    ///       *
    ///       *    If the RESP CODE was NOT OK then we need to set flags
    ///       *    accordingly
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '2' TO COMM-FAIL-CODE
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///               GO TO UAD999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the RESP CODE was normal then we need to write to the
    ///       *    PROCTRAN (processed transaction) datastore.
    ///       *
    ///            PERFORM WRITE-TO-PROCTRAN.
    /// ```
    fn uad010(&mut self) -> Result<(), Leave> {
        let key = &mut self.s.desired_acc_key;
        key.set_desired_acc_no(&digits(self.s.dfhcommarea.comm_accno(), 8));
        let h = &mut self.s.host_account_row;
        h.set_hv_account_key(key.as_bytes());
        let key = h.hv_account_key().to_vec();
        let code = self.cics.sql(
            SELECT_ACCOUNT,
            &hosts(&key, &ACCOUNT_KEY),
            &mut row(h.as_bytes_mut(), &ACCOUNT),
        );
        if code != 0 {
            self.failed(if code == 100 { b"1" } else { b"2" });
            return self.check_for_storm_drain_db2();
        }
        let debit = self.amount().operand() < 0;
        // A payment cannot come from, or go to, a loan, nor take more than there
        // is. At the counter both can be done.
        if self.is_payment() {
            let type_ = self.s.host_account_row.hv_account_acc_type();
            if type_ == b"MORTGAGE" || type_ == b"LOAN    " {
                self.failed(b"4");
                return Ok(());
            }
            if debit {
                let left = self.added(self.s.host_account_row.hv_account_avail_bal());
                self.s.ws_difference.set_ws_difference(&left);
                if self.s.ws_difference.ws_difference_stored().operand() < 0 {
                    self.failed(b"3");
                    return Ok(());
                }
            }
        }
        let available = self.added(self.s.host_account_row.hv_account_avail_bal());
        let actual = self.added(self.s.host_account_row.hv_account_actual_bal());
        let h = &mut self.s.host_account_row;
        h.set_hv_account_avail_bal(&available);
        h.set_hv_account_actual_bal(&actual);
        let mut given = hosts(h.as_bytes(), &ACCOUNT);
        given.extend(hosts(h.hv_account_key(), &ACCOUNT_KEY));
        let code = self.cics.sql(UPDATE_ACCOUNT, &given, &mut []);
        self.s.sqlcode_display.edit_sqlcode_display(&literal(code));
        self.s.dfhcommarea.set_comm_av_bal(&available);
        self.s.dfhcommarea.set_comm_act_bal(&actual);
        if code != 0 {
            self.failed(b"2");
            return self.check_for_storm_drain_db2();
        }
        self.write_to_proctran()
    }

    /// `WRITE-TO-PROCTRAN` (`src/base/cobol_src/DBCRFUN.cbl:447-447`).
    ///
    /// ```text
    ///        WRITE-TO-PROCTRAN SECTION.
    /// ```
    fn write_to_proctran(&mut self) -> Result<(), Leave> {
        self.wtp010()
    }

    /// `WTP010` (`src/base/cobol_src/DBCRFUN.cbl:448-454`).
    ///
    /// ```text
    ///        WTP010.
    ///
    ///       *
    ///       *          Write to the PROCTRAN datastore deatils regarding the
    ///       *          successfully applied transaction.
    ///       *
    ///             PERFORM WRITE-TO-PROCTRAN-DB2.
    /// ```
    fn wtp010(&mut self) -> Result<(), Leave> {
        self.write_to_proctran_db2()
    }

    /// `WRITE-TO-PROCTRAN-DB2` (`src/base/cobol_src/DBCRFUN.cbl:460-460`).
    ///
    /// ```text
    ///        WRITE-TO-PROCTRAN-DB2 SECTION.
    /// ```
    fn write_to_proctran_db2(&mut self) -> Result<(), Leave> {
        self.wtpd010()
    }

    /// `WTPD010` (`src/base/cobol_src/DBCRFUN.cbl:461-652`).
    ///
    /// ```text
    ///        WTPD010.
    ///
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR' TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE COMM-SORTC TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE COMM-ACCNO TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12 TO HV-PROCTRAN-REF.
    ///
    ///       *
    ///       *    Populate the current time and date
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
    ///            MOVE SPACES TO HV-PROCTRAN-DESC.
    ///
    ///            IF COMM-AMT < 0
    ///               MOVE 'DEB' TO HV-PROCTRAN-TYPE
    ///               MOVE 'COUNTER WTHDRW' TO HV-PROCTRAN-DESC
    ///
    ///       *
    ///       *       If it is a debit from a PAYMENT
    ///       *
    ///               IF COMM-FACILTYPE = 496
    ///                  MOVE 'PDR' TO HV-PROCTRAN-TYPE
    ///                  MOVE COMM-ORIGIN(1:14) TO
    ///                     HV-PROCTRAN-DESC
    ///               END-IF
    ///
    ///            ELSE
    ///               MOVE 'CRE' TO HV-PROCTRAN-TYPE
    ///               MOVE 'COUNTER RECVED' TO HV-PROCTRAN-DESC
    ///
    ///       *
    ///       *       If it is a credit from a PAYMENT
    ///       *
    ///               IF COMM-FACILTYPE = 496
    ///                  MOVE 'PCR' TO HV-PROCTRAN-TYPE
    ///                  MOVE COMM-ORIGIN(1:14) TO
    ///                     HV-PROCTRAN-DESC
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///            MOVE COMM-AMT TO HV-PROCTRAN-AMOUNT.
    ///
    ///       *
    ///       *    Write a record to PROCTRAN
    ///       *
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
    ///
    ///               DISPLAY 'UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE'
    ///               ' SQLCODE=' SQLCODE-DISPLAY
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///       *
    ///       *       You need to issue a ROLLBACK to get rid of the updated
    ///       *       ACCOUNT record
    ///       *
    ///               EXEC CICS SYNCPOINT ROLLBACK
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
    ///                  STRING 'WTPD010 - COULD NOT ROLL BACK, POSSIBLE DATA'
    ///                        DELIMITED BY SIZE,
    ///                        'INTEGRITY ISSUE BETWEEN ACCOUNT AND PROCTRAN '
    ///                        DELIMITED BY SIZE,
    ///                        'FOR ROW:' DELIMITED BY SIZE,
    ///                        HOST-PROCTRAN-ROW DELIMITED BY SIZE,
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
    ///                  DISPLAY ' COULD NOT ROLL BACK, POSSIBLE DATA '
    ///                     'INTEGRITY ISSUE BETWEEN ACCOUNT AND PROCTRAN '
    ///                     'FOR ROW:' HOST-PROCTRAN-ROW
    ///                     'RESP CODE=' WS-CICS-RESP ' RESP2 CODE='
    ///                     WS-CICS-RESP2
    ///
    ///                  EXEC CICS ABEND
    ///                     ABCODE ('HROL')
    ///                     CANCEL
    ///                  END-EXEC
    ///               END-IF
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '02' TO COMM-FAIL-CODE
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///            ELSE
    ///
    ///       *
    ///       *       If the WRITE to PROCTRAN worked then it was a success
    ///       *
    ///               MOVE 'Y' TO COMM-SUCCESS
    ///               MOVE '0' TO COMM-FAIL-CODE
    ///
    ///            END-IF.
    /// ```
    fn wtpd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let payment = self.is_payment();
        let c = &self.s.dfhcommarea;
        let p = &mut self.s.host_proctran_row;
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(&c.comm_sortc_stored().bytes);
        p.set_hv_proctran_acc_number(c.comm_accno());
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        let (type_, desc): (&[u8], &[u8]) = match (c.comm_amt_stored().operand() < 0, payment) {
            (true, true) => (b"PDR", &c.comm_origin()[..14]),
            (true, false) => (b"DEB", b"COUNTER WTHDRW"),
            (false, true) => (b"PCR", &c.comm_origin()[..14]),
            (false, false) => (b"CRE", b"COUNTER RECVED"),
        };
        p.set_hv_proctran_type(type_);
        p.set_hv_proctran_desc(desc);
        let amount = c.comm_amt_stored().packed(7);
        let at = p.as_bytes().len() - 7;
        p.as_bytes_mut()[at..].copy_from_slice(&amount);
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            self.s.dfhcommarea.set_comm_success(b"Y");
            self.s.dfhcommarea.set_comm_fail_code(b"0");
            return Ok(());
        }
        self.s.sqlcode_display.edit_sqlcode_display(&literal(code));
        self.cics.display(&[
            b"UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE SQLCODE=",
            self.s.sqlcode_display.as_bytes(),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        let resp = self.cics.syncpoint(true);
        if resp != resp::NORMAL {
            let (eib, eib2) = resps(self.cics);
            let text: [&[u8]; 8] = [
                b"WTPD010 - COULD NOT ROLL BACK, POSSIBLE DATA",
                b"INTEGRITY ISSUE BETWEEN ACCOUNT AND PROCTRAN ",
                b"FOR ROW:",
                &row,
                b"EIBRESP=",
                &signed(eib),
                b" RESP2=",
                &signed(eib2),
            ];
            report(self.cics, b"HROL", (eib, eib2), 0, &text)?;
            self.cics.display(&[
                b" COULD NOT ROLL BACK, POSSIBLE DATA ",
                b"INTEGRITY ISSUE BETWEEN ACCOUNT AND PROCTRAN FOR ROW:",
                &row,
                b"RESP CODE=",
                binary(resp).as_bytes(),
                b" RESP2 CODE=",
                binary(0).as_bytes(),
            ]);
            return Err(self.cics.abend_cancel(b"HROL").into());
        }
        // The original MOVEs '02' to this one byte, so the caller is told of a
        // failure with the code of success.
        self.failed(b"0");
        self.check_for_storm_drain_db2()
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/DBCRFUN.cbl:658-658`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmooh010()
    }

    /// `GMOOH010` (`src/base/cobol_src/DBCRFUN.cbl:659-662`).
    ///
    /// ```text
    ///        GMOOH010.
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///            GOBACK.
    /// ```
    fn gmooh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `CHECK-FOR-STORM-DRAIN-DB2` (`src/base/cobol_src/DBCRFUN.cbl:668-668`).
    ///
    /// ```text
    ///        CHECK-FOR-STORM-DRAIN-DB2 SECTION.
    /// ```
    fn check_for_storm_drain_db2(&mut self) -> Result<(), Leave> {
        self.cfsdd010()
    }

    /// `CFSDD010` (`src/base/cobol_src/DBCRFUN.cbl:669-692`).
    ///
    /// ```text
    ///        CFSDD010.
    ///       *
    ///       *    Check if the Sqclode that is returned one that will
    ///       *    trigger Storm Drain is active in Workload
    ///       *
    ///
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
    ///               DISPLAY 'DBCRFUN: Check-For-Storm-Drain-DB2: Storm '
    ///                       'Drain condition (' STORM-DRAIN-CONDITION ') '
    ///                       'has been met (' SQLCODE-DISPLAY ').'
    ///            ELSE
    ///
    ///               CONTINUE
    ///            END-IF.
    /// ```
    fn cfsdd010(&mut self) -> Result<(), Leave> {
        self.s
            .storm_drain_condition
            .set_storm_drain_condition(b"Not Storm Drain");
        storm_drain(self.cics, "DBCRFUN");
        Ok(())
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/DBCRFUN.cbl:701-701`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/DBCRFUN.cbl:702-840`).
    ///
    /// ```text
    ///        AH010.
    ///
    ///            EXEC CICS ASSIGN ABCODE(MY-ABEND-CODE)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Evaluate the Abend code that is returned
    ///       *      - For DB2 AD2Z ... provide some diagnostics
    ///       *      - For VSAM RLS abends: AFCR, AFCS and AFCT record the
    ///       *        Abend as happening but do not abend ... leave this to
    ///       *        CPSM WLM "Storm drain" (Abend probability) to handle
    ///       *    If not a "storm drain" ... take the abend afterwards
    ///       *
    ///
    ///            EVALUATE MY-ABEND-CODE
    ///       *
    ///       *       DB2 AD2Z abend
    ///       *
    ///               WHEN 'AD2Z'
    ///
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK DETECTED IN DBCRFUN, SQLCODE='
    ///                     SQLCODE-DISPLAY
    ///
    ///                  DISPLAY 'DB2 DEADLOCK FOR ACCOUNT '
    ///                    HV-ACCOUNT-ACC-NO
    ///                  DISPLAY  'SQLSTATE=' SQLSTATE
    ///                         ',SQLERRMC=' SQLERRMC(1:SQLERRML)
    ///                         ',SQLERRD(1)=' SQLERRD(1)
    ///                         ',SQLERRD(2)=' SQLERRD(2)
    ///                         ',SQLERRD(3)=' SQLERRD(3)
    ///                         ',SQLERRD(4)=' SQLERRD(4)
    ///                         ',SQLERRD(5)=' SQLERRD(5)
    ///                         ',SQLERRD(6)=' SQLERRD(6)
    ///
    ///       *
    ///       *          VSAM RLS abends, subject to CPSM WLM Storm Drain check
    ///       *          if handled (as here) and Workload Abend Thresholds are
    ///       *          set.
    ///       *
    ///               WHEN 'AFCR'
    ///               WHEN 'AFCS'
    ///               WHEN 'AFCT'
    ///                  MOVE 'Y' TO WS-STORM-DRAIN
    ///                  DISPLAY 'DBCRFUN: Check-For-Storm-Drain-VSAM: Storm '
    ///                         'Drain condition (Abend ' MY-ABEND-CODE ') '
    ///                         'has been met.'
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
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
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
    ///                     STRING 'AH010 - Unable to perform Synpoint '
    ///                        DELIMITED BY SIZE,
    ///                        'Rollback.' DELIMITED BY SIZE,
    ///                        ' Possible Integrity issue following VSAM RLS '
    ///                        DELIMITED BY SIZE,
    ///                        'abend.' DELIMITED BY SIZE,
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
    ///                     DISPLAY 'DBCRFUN: Unable to perform Synpoint '
    ///                        'Rollback.'
    ///                        ' Possible Integrity issue following VSAM RLS'
    ///                        ' abend'
    ///                        ' RESP CODE=' WS-CICS-RESP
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
    ///                  MOVE '2' TO COMM-FAIL-CODE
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
    ///
    ///            END-IF.
    /// ```
    fn ah010(&mut self) -> Result<(), Leave> {
        let mut abend = [b' '; 4];
        self.cics.assign("ABCODE", &mut abend);
        self.s.my_abend_code.set_my_abend_code(&abend);
        match &abend {
            b"AD2Z" => {
                let code = self.cics.sqlca().code();
                self.cics
                    .display(&[b"DB2 DEADLOCK DETECTED IN DBCRFUN, SQLCODE=", &signed(code)]);
                let account = self.s.host_account_row.hv_account_acc_no();
                self.cics.display(&[b"DB2 DEADLOCK FOR ACCOUNT ", account]);
                let said = deadlock(self.cics.sqlca(), "SQLERRD");
                self.cics.display(&[&said]);
            }
            b"AFCR" | b"AFCS" | b"AFCT" => {
                self.s.ws_storm_drain.set_ws_storm_drain(b"Y");
                self.cics.display(&[
                    b"DBCRFUN: Check-For-Storm-Drain-VSAM: Storm Drain condition (Abend ",
                    &abend,
                    b") has been met.",
                ]);
                let resp = self.cics.syncpoint(true);
                if resp != resp::NORMAL {
                    let (eib, eib2) = resps(self.cics);
                    let text: [&[u8]; 8] = [
                        b"AH010 - Unable to perform Synpoint ",
                        b"Rollback.",
                        b" Possible Integrity issue following VSAM RLS ",
                        b"abend.",
                        b"EIBRESP=",
                        &signed(eib),
                        b" RESP2=",
                        &signed(eib2),
                    ];
                    report(self.cics, b"HROL", (eib, eib2), 0, &text)?;
                    self.cics.display(&[
                        b"DBCRFUN: Unable to perform Synpoint Rollback.",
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
            _ => {}
        }
        // WS-STORM-DRAIN is still 'N'.
        Err(self.cics.abend_cancel(&abend).into())
    }
}
