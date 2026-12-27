//! XFRFUN, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/XFRFUN.cbl`.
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
use cobol_record::cobol_decimal::{Decimal, Field, Store};
use cobol_record::runtime::{digits, literal};
use cobol_record::Stored;
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

/// SQLERRD(3) after SQLCODE -911: Db2's reason code, 00C90088 for a
/// deadlock.
const DEADLOCK: i32 = 13_172_872;
/// What the original takes for a timeout, 00C9009E. Db2's code for one is
/// 00C9008E (13172878), so it never sees one.
const TIMEOUT: i32 = 13_172_894;

/// How a paragraph ends: as written, or, after a deadlock, with the whole of
/// UPDATE-ACCOUNT-DB2 to do again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    GoOn,
    StartAgain,
}

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run XFRFUN in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<90>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"XFRFUN", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/XFRFUN.cbl:268`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// COMM-SUCCESS of a transfer not made, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(why);
    }

    /// Write down an abend, say why, and abend, past every exit.
    fn give_up(&mut self, code: &[u8], what: &[u8], said: &[&[u8]]) -> Leave {
        let (resp, resp2) = resps(self.cics);
        let text = [
            what,
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        if let Err(abend) = report(self.cics, code, (resp, resp2), 0, &text) {
            return abend;
        }
        self.cics.display(said);
        self.cics.abend_cancel(code).into()
    }

    /// SYNCPOINT ROLLBACK, or give up.
    fn roll_back(&mut self, what: &[u8], said: &[u8]) -> Result<(), Leave> {
        let resp = self.cics.syncpoint(true);
        if resp == resp::NORMAL {
            return Ok(());
        }
        let resps = [binary(resp), binary(0)];
        let [resp, resp2] = resps.each_ref().map(|r| r.as_bytes());
        Err(self.give_up(b"HROL", what, &[said, b",RESP=", resp, b",RESP2=", resp2]))
    }

    /// After SQLCODE -911: whether to start again, as it does after a
    /// deadlock, five times.
    fn deadlocked(&mut self, what: &[u8], said: &[u8]) -> Result<Then, Leave> {
        if self.cics.sqlca().errd(3) != DEADLOCK {
            return Ok(Then::GoOn);
        }
        self.cics.display(&[b"DEADLOCK DETECTED!"]);
        let tries = &mut self.s.db2_deadlock_retry;
        let tried = tries.db2_deadlock_retry_stored().whole() + 1;
        tries.set_db2_deadlock_retry(&literal(tried));
        if tried >= 6 {
            return Ok(Then::GoOn);
        }
        self.roll_back(what, said)?;
        let resp = self.cics.delay(b"1");
        self.cics.unhandled(resp)?;
        Ok(Then::StartAgain)
    }

    /// HOST-ACCOUNT-ROW of an account, from its number: the SQLCODE.
    fn select(&mut self, mut number: Stored) -> i32 {
        let key = &mut self.s.desired_acc_key;
        key.move_desired_acc_no(&mut number);
        key.set_desired_sort_code(&digits(self.s.sortcode.as_bytes(), 6));
        let h = &mut self.s.host_account_row;
        h.set_hv_account_key(key.as_bytes());
        let key = h.hv_account_key().to_vec();
        self.cics.sql(
            SELECT_ACCOUNT,
            &hosts(&key, &ACCOUNT_KEY),
            &mut row(h.as_bytes_mut(), &ACCOUNT),
        )
    }

    /// The row's balances with `amount` more, and the UPDATE: the SQLCODE.
    fn update(&mut self, amount: &Decimal) -> i32 {
        let h = &mut self.s.host_account_row;
        let more = |balance: Result<Field, _>| {
            let mut balance = balance.expect("a number of the row");
            let sum = balance.decimal().add(amount);
            balance.store(&sum, Store::TRUNCATE).expect("it truncates");
            balance
        };
        h.set_hv_account_avail_bal(&more(h.hv_account_avail_bal()));
        h.set_hv_account_actual_bal(&more(h.hv_account_actual_bal()));
        let mut given = hosts(h.as_bytes(), &ACCOUNT);
        given.extend(hosts(h.hv_account_key(), &ACCOUNT_KEY));
        self.cics.sql(UPDATE_ACCOUNT, &given, &mut [])
    }

    /// The row's balances, available and actual.
    fn balances(&self) -> [Field; 2] {
        let h = &self.s.host_account_row;
        [h.hv_account_avail_bal(), h.hv_account_actual_bal()].map(|b| b.expect("a balance"))
    }

    /// `PREMIERE` (`src/base/cobol_src/XFRFUN.cbl:269-269`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/XFRFUN.cbl:270-302`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            EXEC CICS HANDLE ABEND
    ///               LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            MOVE '0' TO HV-ACCOUNT-EYECATCHER.
    ///            MOVE '0' TO HV-ACCOUNT-SORTCODE.
    ///            MOVE '0' TO HV-ACCOUNT-ACC-NO.
    ///            MOVE  0  TO DB2-DEADLOCK-RETRY.
    ///
    ///            MOVE SORTCODE TO COMM-FSCODE COMM-TSCODE.
    ///
    ///            MOVE SORTCODE TO DESIRED-SORT-CODE.
    ///
    ///       *
    ///       *    If the amount being transferred is negative, then
    ///       *    flag this as a failure and finish.
    ///       *
    ///            IF COMM-AMT <= ZERO
    ///              MOVE 'N' TO COMM-SUCCESS
    ///              MOVE '4' TO COMM-FAIL-CODE
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    ///
    ///       *
    ///            PERFORM UPDATE-ACCOUNT-DB2
    ///
    ///       *
    ///       *    The COMMAREA values have now been set so all we need to do
    ///       *    is finish
    ///       *
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.cics.handle("ABEND LABEL");
        let h = &mut self.s.host_account_row;
        h.set_hv_account_eyecatcher(b"0");
        h.set_hv_account_sortcode(b"0");
        h.set_hv_account_acc_no(b"0");
        self.s
            .db2_deadlock_retry
            .set_db2_deadlock_retry(&literal(0));
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.dfhcommarea.set_comm_fscode(&sortcode);
        self.s.dfhcommarea.set_comm_tscode(&sortcode);
        self.s.desired_acc_key.set_desired_sort_code(&sortcode);
        let mut amount = self.s.dfhcommarea.comm_amt_stored();
        let nothing = amount.operand() <= 0;
        amount.read();
        self.s.dfhcommarea.set_comm_amt_stored(&amount);
        if nothing {
            self.failed(b"4");
            return self.get_me_out_of_here();
        }
        self.update_account_db2()?;
        self.get_me_out_of_here()
    }

    /// `UPDATE-ACCOUNT-DB2` (`src/base/cobol_src/XFRFUN.cbl:308-308`).
    ///
    /// ```text
    ///        UPDATE-ACCOUNT-DB2 SECTION.
    /// ```
    fn update_account_db2(&mut self) -> Result<(), Leave> {
        // UPDATE-ACCOUNT-DB2-TO GOes TO this section while it is PERFORMed from
        // it: IBM's compiler, and cobc's perform-osvs, return from its end all
        // the same to where it was PERFORMed from.
        while self.uad010()? == Then::StartAgain {}
        Ok(())
    }

    /// `UAD010` (`src/base/cobol_src/XFRFUN.cbl:309-913`).
    ///
    /// ```text
    ///        UAD010.
    ///
    ///            MOVE 'N' TO COMM-SUCCESS.
    ///       *
    ///       *    Are we trying to transfer from and to the same account?
    ///       *    We don't allow that.
    ///       *
    ///            IF COMM-FACCNO = COMM-TACCNO
    ///               AND COMM-FSCODE = COMM-TSCODE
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
    ///                     WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                     WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                     INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'SAME'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'UAD010 - Cannot transfer to the same account '
    ///                    DELIMITED BY SIZE,
    ///                    ' EIBRESP=' DELIMITED BY SIZE,
    ///                    ABND-RESPCODE DELIMITED BY SIZE,
    ///                    ' RESP2=' DELIMITED BY SIZE,
    ///                    ABND-RESP2CODE DELIMITED BY SIZE
    ///                    INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                        COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'Cannot transfer to the same account'
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE('SAME')
    ///                  NODUMP
    ///                  CANCEL
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///            IF COMM-FACCNO < COMM-TACCNO
    ///       *
    ///       *       If the FROM account number is less than the TO
    ///       *       account number
    ///       *
    ///               MOVE COMM-FACCNO TO DESIRED-ACC-NO
    ///               MOVE COMM-FSCODE TO DESIRED-SORT-CODE
    ///
    ///       *
    ///       *       Update the FROM account
    ///       *
    ///               PERFORM UPDATE-ACCOUNT-DB2-FROM
    ///
    ///       *
    ///       *       If the update was successful, update the TO account
    ///       *
    ///               IF COMM-SUCCESS = 'Y'
    ///                  MOVE COMM-TACCNO TO DESIRED-ACC-NO
    ///                  MOVE COMM-TSCODE TO DESIRED-SORT-CODE
    ///
    ///                  PERFORM UPDATE-ACCOUNT-DB2-TO
    ///
    ///       *
    ///       *          If the update to the TO account was unsuccessful then
    ///       *          we need to flag it and roll it back
    ///       *
    ///                  IF COMM-SUCCESS = 'N'
    ///
    ///                     IF COMM-FAIL-CODE = '2'
    ///                        EXEC CICS SYNCPOINT
    ///                           ROLLBACK
    ///                           RESP(WS-CICS-RESP)
    ///                           RESP2(WS-CICS-RESP2)
    ///                        END-EXEC
    ///
    ///                        IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///       *
    ///       *                   Preserve the RESP and RESP2, then set up the
    ///       *                   standard ABEND info before getting the applid,
    ///       *                   date/time etc. and linking to the Abend
    ///       *                   Handler program.
    ///       *
    ///                           INITIALIZE ABNDINFO-REC
    ///                           MOVE EIBRESP    TO ABND-RESPCODE
    ///                           MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                   Get supplemental information
    ///       *
    ///                           EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                           END-EXEC
    ///
    ///                           MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                           MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                           PERFORM POPULATE-TIME-DATE
    ///
    ///                           MOVE WS-ORIG-DATE TO ABND-DATE
    ///                           STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                              ':' DELIMITED BY SIZE,
    ///                              WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                              ':' DELIMITED BY SIZE,
    ///                              WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                              INTO ABND-TIME
    ///                           END-STRING
    ///
    ///                           MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                           MOVE 'HROL'      TO ABND-CODE
    ///
    ///                           EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                           END-EXEC
    ///
    ///                           MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                           STRING 'UAD010(2) - Error on SYNCPOINT'
    ///                              DELIMITED BY SIZE,
    ///                              ' ROLLBACK' DELIMITED BY SIZE,
    ///                              ' after UPDATING TO account '
    ///                              DELIMITED BY SIZE,
    ///                              ' EIBRESP=' DELIMITED BY SIZE,
    ///                              ABND-RESPCODE DELIMITED BY SIZE,
    ///                              ' RESP2=' DELIMITED BY SIZE,
    ///                              ABND-RESP2CODE DELIMITED BY SIZE
    ///                              INTO ABND-FREEFORM
    ///                           END-STRING
    ///
    ///                           EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                              COMMAREA(ABNDINFO-REC)
    ///                           END-EXEC
    ///
    ///                           DISPLAY 'XFRFUN error syncpoint rollback'
    ///                              ' after updating TO account '
    ///                              ',RESP=' WS-CICS-RESP
    ///                              ',RESP2=' WS-CICS-RESP2
    ///
    ///                           EXEC CICS ABEND
    ///                              ABCODE('HROL')
    ///                              NODUMP
    ///                              CANCEL
    ///                           END-EXEC
    ///                        END-IF
    ///
    ///                        GO TO UAD999
    ///
    ///                     ELSE
    ///       *
    ///       *                If the COMM-FLAG is anything else other than
    ///       *                2 then abend.
    ///       *
    ///                        DISPLAY 'Error updating TO account'
    ///
    ///                        EXEC CICS ABEND
    ///                           ABCODE('TO  ')
    ///                           NODUMP
    ///                        END-EXEC
    ///                     END-IF
    ///
    ///                  END-IF
    ///
    ///               ELSE
    ///       *
    ///       *          If the update to the FROM account was not successful
    ///       *          rollback.
    ///       *
    ///                  IF COMM-FAIL-CODE = '1'
    ///
    ///                     EXEC CICS SYNCPOINT
    ///                        ROLLBACK
    ///                        RESP(WS-CICS-RESP)
    ///                        RESP2(WS-CICS-RESP2)
    ///                     END-EXEC
    ///
    ///       *
    ///       *             If the ROLLback failed
    ///       *
    ///                     IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///                        DISPLAY 'XFRFUN error syncpoint '
    ///                           ' rollback after '
    ///                           'updating FROM account '
    ///                           ',RESP=' WS-CICS-RESP
    ///                           ',RESP2=' WS-CICS-RESP2
    ///
    ///                        EXEC CICS ABEND
    ///                           ABCODE('HROL')
    ///                           NODUMP
    ///                        END-EXEC
    ///                     END-IF
    ///
    ///                     GO TO UAD999
    ///                  ELSE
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
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                     END-STRING
    ///
    ///                     MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                     MOVE 'FROM'      TO ABND-CODE
    ///
    ///                     EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                     END-EXEC
    ///
    ///                     MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                     STRING 'UAD010(3) - Error updating FROM account '
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                     DISPLAY 'Error updating FROM account'
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE('FROM')
    ///                        NODUMP
    ///                        CANCEL
    ///                     END-EXEC
    ///
    ///                  END-IF
    ///
    ///               END-IF
    ///
    ///            ELSE
    ///       *
    ///       *       The FROM account number is greater than the TO
    ///       *       account number
    ///       *
    ///               MOVE COMM-TACCNO TO DESIRED-ACC-NO
    ///               MOVE COMM-TSCODE TO DESIRED-SORT-CODE
    ///
    ///       *
    ///       *       Update the TO account number
    ///       *
    ///               PERFORM UPDATE-ACCOUNT-DB2-TO
    ///
    ///       *
    ///       *       If the update to the TO account was successful
    ///       *       then update the FROM account
    ///       *
    ///               IF COMM-SUCCESS = 'Y'
    ///                  MOVE COMM-FACCNO TO DESIRED-ACC-NO
    ///                  MOVE COMM-FSCODE TO DESIRED-SORT-CODE
    ///
    ///                  PERFORM UPDATE-ACCOUNT-DB2-FROM
    ///
    ///       *
    ///       *          Did the update to the FROM account work?
    ///       *
    ///                  IF COMM-SUCCESS = 'N'
    ///
    ///                     IF COMM-FAIL-CODE NOT = '1'
    ///       *
    ///       *                Preserve the RESP and RESP2, then set up the
    ///       *                standard ABEND info before getting the applid,
    ///       *                date/time etc. and linking to the Abend Handler
    ///       *                program.
    ///       *
    ///                        INITIALIZE ABNDINFO-REC
    ///                        MOVE EIBRESP    TO ABND-RESPCODE
    ///                        MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                Get supplemental information
    ///       *
    ///                        EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                        END-EXEC
    ///
    ///                        MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                        MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                        PERFORM POPULATE-TIME-DATE
    ///
    ///                        MOVE WS-ORIG-DATE TO ABND-DATE
    ///                        STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                           INTO ABND-TIME
    ///                        END-STRING
    ///
    ///                        MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                        MOVE 'FROM'      TO ABND-CODE
    ///
    ///                        EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                        END-EXEC
    ///
    ///                        MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                        STRING 'UAD010(4) - Error updating FROM account '
    ///                           DELIMITED BY SIZE,
    ///                           ' EIBRESP=' DELIMITED BY SIZE,
    ///                           ABND-RESPCODE DELIMITED BY SIZE,
    ///                           ' RESP2=' DELIMITED BY SIZE,
    ///                           ABND-RESP2CODE DELIMITED BY SIZE
    ///                           INTO ABND-FREEFORM
    ///                        END-STRING
    ///
    ///                        EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                              COMMAREA(ABNDINFO-REC)
    ///                        END-EXEC
    ///
    ///                        DISPLAY 'Error updating FROM account'
    ///                        EXEC CICS ABEND
    ///                            ABCODE('FROM')
    ///                            NODUMP
    ///                            CANCEL
    ///                        END-EXEC
    ///
    ///                     ELSE
    ///       *
    ///       *                If the FAIL code is something else
    ///       *
    ///                        EXEC CICS SYNCPOINT
    ///                           ROLLBACK
    ///                           RESP(WS-CICS-RESP)
    ///                           RESP2(WS-CICS-RESP2)
    ///                        END-EXEC
    ///       *
    ///       *                If that rollback didn't work
    ///       *
    ///                        IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///       *
    ///       *                   Preserve the RESP and RESP2, then set up the
    ///       *                   standard ABEND info before getting the
    ///       *                   applid, date/time etc. and linking to the
    ///       *                   Abend Handler program.
    ///       *
    ///                           INITIALIZE ABNDINFO-REC
    ///                           MOVE EIBRESP    TO ABND-RESPCODE
    ///                           MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                   Get supplemental information
    ///       *
    ///                           EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                           END-EXEC
    ///
    ///                           MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                           MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                           PERFORM POPULATE-TIME-DATE
    ///
    ///                           MOVE WS-ORIG-DATE TO ABND-DATE
    ///                           STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                              ':' DELIMITED BY SIZE,
    ///                               WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                               ':' DELIMITED BY SIZE,
    ///                               WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                               INTO ABND-TIME
    ///                           END-STRING
    ///
    ///                           MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                           MOVE 'HROL'      TO ABND-CODE
    ///
    ///                           EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                           END-EXEC
    ///
    ///                           MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                           STRING 'UAD010(5) - Error on SYNCPOINT '
    ///                              DELIMITED BY SIZE,
    ///                              ' ROLLBACK ' DELIMITED BY SIZE,
    ///                              ' after UPDATING the FROM account'
    ///                              DELIMITED BY SIZE,
    ///                              ' EIBRESP=' DELIMITED BY SIZE,
    ///                              ABND-RESPCODE DELIMITED BY SIZE,
    ///                              ' RESP2=' DELIMITED BY SIZE,
    ///                              ABND-RESP2CODE DELIMITED BY SIZE
    ///                              INTO ABND-FREEFORM
    ///                           END-STRING
    ///
    ///                           EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                              COMMAREA(ABNDINFO-REC)
    ///                           END-EXEC
    ///
    ///                           DISPLAY 'XFRFUN error syncpoint '
    ///                              ' rollback after '
    ///                              'updating FROM account '
    ///                              ',RESP=' WS-CICS-RESP
    ///                              ',RESP2=' WS-CICS-RESP2
    ///
    ///                           EXEC CICS ABEND
    ///                               ABCODE('HROL')
    ///                               NODUMP
    ///                               CANCEL
    ///                           END-EXEC
    ///
    ///                        END-IF
    ///
    ///                        GO TO UAD999
    ///                     END-IF
    ///
    ///                  END-IF
    ///
    ///               ELSE
    ///
    ///       *
    ///       *          If the update to the TO account was NOT successful
    ///       *          & the fail code isn't = '2'
    ///       *
    ///                  IF COMM-FAIL-CODE NOT = '2'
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
    ///                     MOVE 'TO  '      TO ABND-CODE
    ///
    ///                     EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                     END-EXEC
    ///
    ///                     MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                     STRING 'UAD010(6) - Error updating TO account '
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                     DISPLAY 'Error updating TO account'
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE('TO  ')
    ///                        CANCEL
    ///                        NODUMP
    ///                     END-EXEC
    ///                  ELSE
    ///
    ///                     EXEC CICS SYNCPOINT
    ///                        ROLLBACK
    ///                        RESP(WS-CICS-RESP)
    ///                        RESP2(WS-CICS-RESP2)
    ///                     END-EXEC
    ///
    ///                     IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///       *
    ///       *                Preserve the RESP and RESP2, then set up the
    ///       *                standard ABEND info before getting the applid,
    ///       *                date/time etc. and linking to the Abend Handler
    ///       *                program.
    ///       *
    ///                        INITIALIZE ABNDINFO-REC
    ///                        MOVE EIBRESP    TO ABND-RESPCODE
    ///                        MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                Get supplemental information
    ///       *
    ///                        EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                        END-EXEC
    ///
    ///                        MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                        MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                        PERFORM POPULATE-TIME-DATE
    ///
    ///                        MOVE WS-ORIG-DATE TO ABND-DATE
    ///                        STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                           ':' DELIMITED BY SIZE,
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                           INTO ABND-TIME
    ///                        END-STRING
    ///
    ///                        MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                        MOVE 'HROL'      TO ABND-CODE
    ///
    ///                        EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                        END-EXEC
    ///
    ///                        MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                        STRING 'UAD010(7) - Error on SYNCPOINT ROLLBACK'
    ///                           DELIMITED BY SIZE,
    ///                           ' after UPDATING the TO account'
    ///                           DELIMITED BY SIZE,
    ///                           ' EIBRESP=' DELIMITED BY SIZE,
    ///                           ABND-RESPCODE DELIMITED BY SIZE,
    ///                           ' RESP2=' DELIMITED BY SIZE,
    ///                           ABND-RESP2CODE DELIMITED BY SIZE
    ///                           INTO ABND-FREEFORM
    ///                        END-STRING
    ///
    ///                        EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                              COMMAREA(ABNDINFO-REC)
    ///                        END-EXEC
    ///
    ///                        DISPLAY 'XFRFUN error syncpoint rollback after '
    ///                            'updating TO account '
    ///                            ',RESP=' WS-CICS-RESP
    ///                            ',RESP2=' WS-CICS-RESP2
    ///
    ///                        EXEC CICS ABEND
    ///                           ABCODE('HROL')
    ///                           NODUMP
    ///                           CANCEL
    ///                        END-EXEC
    ///
    ///                     END-IF
    ///
    ///                     GO TO UAD999
    ///
    ///                  END-IF
    ///
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the updates to the TO and FROM accounts were successful
    ///       *    then we need to write to PROCTRAN (processed transaction)
    ///       *    to record the successful transfer.
    ///       *
    ///            PERFORM WRITE-TO-PROCTRAN.
    ///
    ///            MOVE 'Y' TO COMM-SUCCESS.
    /// ```
    fn uad010(&mut self) -> Result<Then, Leave> {
        let c = &mut self.s.dfhcommarea;
        c.set_comm_success(b"N");
        let (from, to) = (c.comm_faccno_stored().bytes, c.comm_taccno_stored().bytes);
        if from == to {
            return Err(self.give_up(
                b"SAME",
                b"UAD010 - Cannot transfer to the same account ",
                &[b"Cannot transfer to the same account"],
            ));
        }
        // The lower number first, so that two transfers do not wait for each
        // other.
        if from < to {
            self.update_account_db2_from()?;
            if self.s.dfhcommarea.comm_success() == b"Y" {
                if self.update_account_db2_to()? == Then::StartAgain {
                    return Ok(Then::StartAgain);
                }
                if self.s.dfhcommarea.comm_success() == b"N" {
                    if self.s.dfhcommarea.comm_fail_code() != b"2" {
                        self.cics.display(&[b"Error updating TO account"]);
                        return Err(self.cics.abend(b"TO  ").into());
                    }
                    self.roll_back(
                        b"UAD010(2) - Error on SYNCPOINT ROLLBACK after UPDATING TO account ",
                        b"XFRFUN error syncpoint rollback after updating TO account ",
                    )?;
                    return Ok(Then::GoOn);
                }
            } else if self.s.dfhcommarea.comm_fail_code() == b"1" {
                let resp = self.cics.syncpoint(true);
                if resp != resp::NORMAL {
                    self.cics.display(&[
                        b"XFRFUN error syncpoint  rollback after updating FROM account ",
                        b",RESP=",
                        binary(resp).as_bytes(),
                        b",RESP2=",
                        binary(0).as_bytes(),
                    ]);
                    return Err(self.cics.abend(b"HROL").into());
                }
                return Ok(Then::GoOn);
            } else {
                return Err(self.give_up(
                    b"FROM",
                    b"UAD010(3) - Error updating FROM account ",
                    &[b"Error updating FROM account"],
                ));
            }
        } else {
            if self.update_account_db2_to()? == Then::StartAgain {
                return Ok(Then::StartAgain);
            }
            if self.s.dfhcommarea.comm_success() == b"Y" {
                self.update_account_db2_from()?;
                if self.s.dfhcommarea.comm_success() == b"N" {
                    if self.s.dfhcommarea.comm_fail_code() != b"1" {
                        return Err(self.give_up(
                            b"FROM",
                            b"UAD010(4) - Error updating FROM account ",
                            &[b"Error updating FROM account"],
                        ));
                    }
                    self.roll_back(
                b"UAD010(5) - Error on SYNCPOINT  ROLLBACK  after UPDATING the FROM account",
                b"XFRFUN error syncpoint  rollback after updating FROM account ",
            )?;
                    return Ok(Then::GoOn);
                }
            } else {
                if self.s.dfhcommarea.comm_fail_code() != b"2" {
                    return Err(self.give_up(
                        b"TO  ",
                        b"UAD010(6) - Error updating TO account ",
                        &[b"Error updating TO account"],
                    ));
                }
                self.roll_back(
                    b"UAD010(7) - Error on SYNCPOINT ROLLBACK after UPDATING the TO account",
                    b"XFRFUN error syncpoint rollback after updating TO account ",
                )?;
                return Ok(Then::GoOn);
            }
        }
        self.write_to_proctran()?;
        self.s.dfhcommarea.set_comm_success(b"Y");
        Ok(Then::GoOn)
    }

    /// `UPDATE-ACCOUNT-DB2-FROM` (`src/base/cobol_src/XFRFUN.cbl:919-919`).
    ///
    /// ```text
    ///        UPDATE-ACCOUNT-DB2-FROM SECTION.
    /// ```
    fn update_account_db2_from(&mut self) -> Result<(), Leave> {
        self.uadf010()
    }

    /// `UADF010` (`src/base/cobol_src/XFRFUN.cbl:920-1035`).
    ///
    /// ```text
    ///        UADF010.
    ///       *
    ///       *    Position ourself at the matching FROM account record
    ///       *
    ///            MOVE COMM-FACCNO TO DESIRED-ACC-NO.
    ///            MOVE COMM-FSCODE TO DESIRED-SORT-CODE.
    ///
    ///            MOVE DESIRED-SORT-CODE TO HV-ACCOUNT-SORTCODE.
    ///            MOVE DESIRED-ACC-NO TO HV-ACCOUNT-ACC-NO.
    ///
    ///            EXEC SQL
    ///               SELECT ACCOUNT_EYECATCHER,
    ///                 ACCOUNT_CUSTOMER_NUMBER,
    ///                 ACCOUNT_SORTCODE,
    ///                 ACCOUNT_NUMBER,
    ///                 ACCOUNT_TYPE,
    ///                 ACCOUNT_INTEREST_RATE,
    ///                 ACCOUNT_OPENED,
    ///                 ACCOUNT_OVERDRAFT_LIMIT,
    ///                 ACCOUNT_LAST_STATEMENT,
    ///                 ACCOUNT_NEXT_STATEMENT,
    ///                 ACCOUNT_AVAILABLE_BALANCE,
    ///                 ACCOUNT_ACTUAL_BALANCE
    ///               INTO  :HV-ACCOUNT-EYECATCHER,
    ///                 :HV-ACCOUNT-CUST-NO,
    ///                 :HV-ACCOUNT-SORTCODE,
    ///                 :HV-ACCOUNT-ACC-NO,
    ///                 :HV-ACCOUNT-ACC-TYPE,
    ///                 :HV-ACCOUNT-INT-RATE,
    ///                 :HV-ACCOUNT-OPENED,
    ///                 :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                 :HV-ACCOUNT-LAST-STMT,
    ///                 :HV-ACCOUNT-NEXT-STMT,
    ///                 :HV-ACCOUNT-AVAIL-BAL,
    ///                 :HV-ACCOUNT-ACTUAL-BAL
    ///               FROM ACCOUNT
    ///               WHERE  (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                 ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that select was successful. If it wasn't then set the
    ///       *    COMMAREA return flags accordingly.
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE 'N' TO COMM-SUCCESS
    ///
    ///               IF SQLCODE = +100
    ///                  MOVE '1' TO COMM-FAIL-CODE
    ///               ELSE
    ///                  MOVE '3' TO COMM-FAIL-CODE
    ///               END-IF
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               GO TO UADF999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the SQLCODE is OK then update the row on ACCOUNT for
    ///       *    the FROM account.
    ///       *
    ///            COMPUTE HV-ACCOUNT-AVAIL-BAL =
    ///            HV-ACCOUNT-AVAIL-BAL - COMM-AMT.
    ///
    ///            COMPUTE HV-ACCOUNT-ACTUAL-BAL =
    ///            HV-ACCOUNT-ACTUAL-BAL - COMM-AMT.
    ///
    ///            EXEC SQL
    ///               UPDATE ACCOUNT
    ///               SET ACCOUNT_EYECATCHER        = :HV-ACCOUNT-EYECATCHER,
    ///               ACCOUNT_CUSTOMER_NUMBER   = :HV-ACCOUNT-CUST-NO,
    ///               ACCOUNT_SORTCODE          = :HV-ACCOUNT-SORTCODE,
    ///               ACCOUNT_NUMBER            = :HV-ACCOUNT-ACC-NO,
    ///               ACCOUNT_TYPE              = :HV-ACCOUNT-ACC-TYPE,
    ///               ACCOUNT_INTEREST_RATE     = :HV-ACCOUNT-INT-RATE,
    ///               ACCOUNT_OPENED            = :HV-ACCOUNT-OPENED,
    ///               ACCOUNT_OVERDRAFT_LIMIT   = :HV-ACCOUNT-OVERDRAFT-LIM,
    ///               ACCOUNT_LAST_STATEMENT    = :HV-ACCOUNT-LAST-STMT,
    ///               ACCOUNT_NEXT_STATEMENT    = :HV-ACCOUNT-NEXT-STMT,
    ///               ACCOUNT_AVAILABLE_BALANCE = :HV-ACCOUNT-AVAIL-BAL,
    ///               ACCOUNT_ACTUAL_BALANCE    = :HV-ACCOUNT-ACTUAL-BAL
    ///               WHERE (ACCOUNT_SORTCODE       = :HV-ACCOUNT-SORTCODE AND
    ///               ACCOUNT_NUMBER         = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the RESP CODE was NOT OK then we need to indicate a
    ///       *    failure
    ///       *
    ///            IF SQLCODE NOT = 0
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE '3' TO COMM-FAIL-CODE
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               GO TO UADF999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the update to the FROM account was OK store the
    ///       *    updated balances away.
    ///       *
    ///            MOVE HV-ACCOUNT-AVAIL-BAL TO COMM-FAVBAL.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO COMM-FACTBAL.
    ///            MOVE 'Y' TO COMM-SUCCESS.
    /// ```
    fn uadf010(&mut self) -> Result<(), Leave> {
        let number = self.s.dfhcommarea.comm_faccno_stored();
        let code = self.select(number);
        if code != 0 {
            self.failed(if code == 100 { b"1" } else { b"3" });
            return self.check_for_storm_drain_db2();
        }
        let amount = self.s.dfhcommarea.comm_amt_stored().decimal();
        if self.update(&Decimal::zero().sub(&amount)) != 0 {
            self.failed(b"3");
            return self.check_for_storm_drain_db2();
        }
        let [available, actual] = self.balances();
        let c = &mut self.s.dfhcommarea;
        c.set_comm_favbal(&available);
        c.set_comm_factbal(&actual);
        c.set_comm_success(b"Y");
        Ok(())
    }

    /// `UPDATE-ACCOUNT-DB2-TO` (`src/base/cobol_src/XFRFUN.cbl:1041-1041`).
    ///
    /// ```text
    ///        UPDATE-ACCOUNT-DB2-TO SECTION.
    /// ```
    fn update_account_db2_to(&mut self) -> Result<Then, Leave> {
        self.uadt010()
    }

    /// `UADT010` (`src/base/cobol_src/XFRFUN.cbl:1042-1557`).
    ///
    /// ```text
    ///        UADT010.
    ///
    ///            MOVE 'N' TO COMM-SUCCESS.
    ///       *
    ///       *    Position ourself at the matching account record
    ///       *    for the TO account
    ///       *
    ///            INITIALIZE HOST-ACCOUNT-ROW.
    ///
    ///            MOVE COMM-TACCNO TO DESIRED-ACC-NO.
    ///            MOVE COMM-TSCODE TO DESIRED-SORT-CODE.
    ///
    ///            MOVE DESIRED-SORT-CODE TO HV-ACCOUNT-SORTCODE.
    ///            MOVE DESIRED-ACC-NO TO HV-ACCOUNT-ACC-NO.
    ///
    ///            EXEC SQL
    ///                 SELECT ACCOUNT_EYECATCHER,
    ///                 ACCOUNT_CUSTOMER_NUMBER,
    ///                 ACCOUNT_SORTCODE,
    ///                 ACCOUNT_NUMBER,
    ///                 ACCOUNT_TYPE,
    ///                 ACCOUNT_INTEREST_RATE,
    ///                 ACCOUNT_OPENED,
    ///                 ACCOUNT_OVERDRAFT_LIMIT,
    ///                 ACCOUNT_LAST_STATEMENT,
    ///                 ACCOUNT_NEXT_STATEMENT,
    ///                 ACCOUNT_AVAILABLE_BALANCE,
    ///                 ACCOUNT_ACTUAL_BALANCE
    ///                 INTO  :HV-ACCOUNT-EYECATCHER,
    ///                 :HV-ACCOUNT-CUST-NO,
    ///                 :HV-ACCOUNT-SORTCODE,
    ///                 :HV-ACCOUNT-ACC-NO,
    ///                 :HV-ACCOUNT-ACC-TYPE,
    ///                 :HV-ACCOUNT-INT-RATE,
    ///                 :HV-ACCOUNT-OPENED,
    ///                 :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                 :HV-ACCOUNT-LAST-STMT,
    ///                 :HV-ACCOUNT-NEXT-STMT,
    ///                 :HV-ACCOUNT-AVAIL-BAL,
    ///                 :HV-ACCOUNT-ACTUAL-BAL
    ///                 FROM ACCOUNT
    ///                 WHERE  (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                 ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that SELECT was successful. If it wasn't then set the
    ///       *    return flags accordingly.
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE 'N' TO COMM-SUCCESS
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///       *
    ///       *       If the TO account was not found
    ///       *
    ///               IF SQLCODE = +100
    ///                  MOVE '2' TO COMM-FAIL-CODE
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///                  DISPLAY 'UPDATE UNABLE TO READ TO ACC'
    ///                     HV-ACCOUNT-SORTCODE '/' HV-ACCOUNT-ACC-NO
    ///                     ' ROLLBACK TO AVOID DATA INCONSISTENCY.'
    ///                     'SQLCODE=' SQLCODE-DISPLAY
    ///
    ///                  EXEC CICS SYNCPOINT ROLLBACK
    ///                    RESP(WS-CICS-RESP)
    ///                    RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///                  IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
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
    ///                           WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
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
    ///                     MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                     STRING 'UAD010-TO - Error on SYNCPOINT ROLLBACK '
    ///                          DELIMITED BY SIZE,
    ///                          'after failing to read TO account'
    ///                          DELIMITED BY SIZE,
    ///                          ' EIBRESP=' DELIMITED BY SIZE,
    ///                          ABND-RESPCODE DELIMITED BY SIZE,
    ///                          ' RESP2=' DELIMITED BY SIZE,
    ///                          ABND-RESP2CODE DELIMITED BY SIZE
    ///                          INTO ABND-FREEFORM
    ///                     END-STRING
    ///
    ///                     EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                              COMMAREA(ABNDINFO-REC)
    ///                     END-EXEC
    ///
    ///                     DISPLAY 'XFRFUN error syncpoint rollback after '
    ///                            'failing to read TO account '
    ///                            ',RESP=' WS-CICS-RESP
    ///                            ',RESP2=' WS-CICS-RESP2
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE('HROL')
    ///                        NODUMP
    ///                        CANCEL
    ///                     END-EXEC
    ///                  END-IF
    ///
    ///                  GO TO UADT999
    ///
    ///               ELSE
    ///       *
    ///       *          If the failure isn't down to the row NOT being
    ///       *          found (it failed for some other reason)
    ///       *
    ///                  MOVE '3' TO COMM-FAIL-CODE
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///                  DISPLAY 'UPDATE UNABLE TO READ TO ACC'
    ///                     HV-ACCOUNT-SORTCODE HV-ACCOUNT-ACC-NO
    ///                     ' ABENDING TO AVOID DATA INCONSISTENCY. SQLCODE='
    ///                     SQLCODE-DISPLAY
    ///                     ' SQLERRD(3) IS ' SQLERRD(3)
    ///
    ///                  IF SQLCODE = -911
    ///
    ///                     IF SQLERRD(3) = 13172872
    ///                        DISPLAY 'DEADLOCK DETECTED!'
    ///                        ADD 1 TO DB2-DEADLOCK-RETRY
    ///
    ///                        IF DB2-DEADLOCK-RETRY < 6
    ///                           EXEC CICS SYNCPOINT
    ///                              ROLLBACK
    ///                              RESP(WS-CICS-RESP)
    ///                              RESP2(WS-CICS-RESP2)
    ///                           END-EXEC
    ///
    ///                           IF WS-CICS-RESP IS NOT EQUAL TO
    ///                           DFHRESP(NORMAL)
    ///
    ///       *
    ///       *                      Preserve the RESP and RESP2, then set up
    ///       *                      the standard ABEND info before getting
    ///       *                      the applid, date/time etc. and link
    ///       *                      to the Abend Handler program.
    ///       *
    ///                              INITIALIZE ABNDINFO-REC
    ///                              MOVE EIBRESP    TO ABND-RESPCODE
    ///                              MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                      Get supplemental information
    ///       *
    ///                              EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                              END-EXEC
    ///
    ///                              MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                              MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                              PERFORM POPULATE-TIME-DATE
    ///
    ///                              MOVE WS-ORIG-DATE TO ABND-DATE
    ///                              STRING WS-TIME-NOW-GRP-HH
    ///                                 DELIMITED BY SIZE,
    ///                                 ':' DELIMITED BY SIZE,
    ///                                 WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                                 ':' DELIMITED BY SIZE,
    ///                                 WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                                 INTO ABND-TIME
    ///                              END-STRING
    ///
    ///                              MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                              MOVE 'HROL'      TO ABND-CODE
    ///
    ///                              EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                              END-EXEC
    ///
    ///                              MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                              STRING 'UAD010-TO(2) - Error on SYNCPOINT'
    ///                                 DELIMITED BY SIZE,
    ///                                 ' ROLLBACK after updating TO account'
    ///                                 DELIMITED BY SIZE,
    ///                                 ' EIBRESP=' DELIMITED BY SIZE,
    ///                                 ABND-RESPCODE DELIMITED BY SIZE,
    ///                                 ' RESP2=' DELIMITED BY SIZE,
    ///                                 ABND-RESP2CODE DELIMITED BY SIZE
    ///                                 INTO ABND-FREEFORM
    ///                              END-STRING
    ///
    ///                              EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                                    COMMAREA(ABNDINFO-REC)
    ///                              END-EXEC
    ///
    ///                              DISPLAY 'XFRFUN error syncpoint rollback'
    ///                                 ' after updating TO account '
    ///                                 ',RESP=' WS-CICS-RESP
    ///                                 ',RESP2=' WS-CICS-RESP2
    ///
    ///                              EXEC CICS ABEND
    ///                                 ABCODE('HROL')
    ///                                 NODUMP
    ///                                 CANCEL
    ///                              END-EXEC
    ///
    ///                           END-IF
    ///
    ///                           EXEC CICS DELAY FOR SECONDS(1)
    ///                           END-EXEC
    ///
    ///                           GO TO UPDATE-ACCOUNT-DB2
    ///
    ///                        END-IF
    ///
    ///                     END-IF
    ///
    ///                     IF SQLERRD(3) = 13172894
    ///                        DISPLAY 'TIMEOUT DETECTED!'
    ///                     END-IF
    ///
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
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                     END-STRING
    ///
    ///                     MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                     MOVE 'RUF2'      TO ABND-CODE
    ///
    ///                     EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                     END-EXEC
    ///
    ///                     MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                     IF SQLERRD(3) = 13172894
    ///                        STRING 'UAD010-TO(3) - timeout detected '
    ///                           DELIMITED BY SIZE,
    ///                           ' EIBRESP=' DELIMITED BY SIZE,
    ///                           ABND-RESPCODE DELIMITED BY SIZE,
    ///                           'RESP2=' DELIMITED BY SIZE,
    ///                           ABND-RESP2CODE DELIMITED BY SIZE
    ///                           INTO ABND-FREEFORM
    ///                        END-STRING
    ///
    ///                     END-IF
    ///
    ///                     EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                     END-EXEC
    ///
    ///                     EXEC CICS ABEND
    ///                        ABCODE('RUF2')
    ///                     END-EXEC
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    If the SELECT was successful, then amend the account balances
    ///       *    and UPDATE the row back onto the ACCOUNT table.
    ///       *
    ///            COMPUTE HV-ACCOUNT-AVAIL-BAL = HV-ACCOUNT-AVAIL-BAL +
    ///                    COMM-AMT.
    ///            COMPUTE HV-ACCOUNT-ACTUAL-BAL = HV-ACCOUNT-ACTUAL-BAL +
    ///                    COMM-AMT.
    ///
    ///            EXEC SQL
    ///                 UPDATE ACCOUNT
    ///                 SET ACCOUNT_EYECATCHER        = :HV-ACCOUNT-EYECATCHER,
    ///                 ACCOUNT_CUSTOMER_NUMBER   = :HV-ACCOUNT-CUST-NO,
    ///                 ACCOUNT_SORTCODE          = :HV-ACCOUNT-SORTCODE,
    ///                 ACCOUNT_NUMBER            = :HV-ACCOUNT-ACC-NO,
    ///                 ACCOUNT_TYPE              = :HV-ACCOUNT-ACC-TYPE,
    ///                 ACCOUNT_INTEREST_RATE     = :HV-ACCOUNT-INT-RATE,
    ///                 ACCOUNT_OPENED            = :HV-ACCOUNT-OPENED,
    ///                 ACCOUNT_OVERDRAFT_LIMIT   = :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                 ACCOUNT_LAST_STATEMENT    = :HV-ACCOUNT-LAST-STMT,
    ///                 ACCOUNT_NEXT_STATEMENT    = :HV-ACCOUNT-NEXT-STMT,
    ///                 ACCOUNT_AVAILABLE_BALANCE = :HV-ACCOUNT-AVAIL-BAL,
    ///                 ACCOUNT_ACTUAL_BALANCE    = :HV-ACCOUNT-ACTUAL-BAL
    ///                 WHERE (ACCOUNT_SORTCODE   = :HV-ACCOUNT-SORTCODE AND
    ///                 ACCOUNT_NUMBER         = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///
    ///       *
    ///       *    If the RESP CODE was NOT OK then we need to abend
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///               DISPLAY 'UNABLE TO UPDATE TO ACCOUNT.'
    ///                  HV-ACCOUNT-SORTCODE HV-ACCOUNT-ACC-NO
    ///                  'THE SQLCODE=' SQLCODE-DISPLAY
    ///                  ' SQLERRD(3) ' SQLERRD(3)
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               IF SQLCODE = -911
    ///                  IF SQLERRD(3) = 13172872
    ///                     DISPLAY 'DEADLOCK DETECTED!'
    ///                     ADD 1 TO DB2-DEADLOCK-RETRY
    ///
    ///                     IF DB2-DEADLOCK-RETRY < 6
    ///                        EXEC CICS SYNCPOINT
    ///                           ROLLBACK
    ///                           RESP(WS-CICS-RESP)
    ///                           RESP2(WS-CICS-RESP2)
    ///                        END-EXEC
    ///
    ///                        IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///
    ///       *
    ///       *                   Preserve the RESP and RESP2, then set up the
    ///       *                   standard ABEND info before getting the applid,
    ///       *                   date/time etc. and linking to the Abend
    ///       *                   Handler program.
    ///       *
    ///                           INITIALIZE ABNDINFO-REC
    ///                           MOVE EIBRESP    TO ABND-RESPCODE
    ///                           MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *                   Get supplemental information
    ///       *
    ///                           EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                           END-EXEC
    ///
    ///                           MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                           MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                           PERFORM POPULATE-TIME-DATE
    ///
    ///                           MOVE WS-ORIG-DATE TO ABND-DATE
    ///                           STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                              ':' DELIMITED BY SIZE,
    ///                              WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                              ':' DELIMITED BY SIZE,
    ///                              WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                              INTO ABND-TIME
    ///                           END-STRING
    ///
    ///                           MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                           MOVE 'HROL'      TO ABND-CODE
    ///
    ///                           EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                           END-EXEC
    ///
    ///                           MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                           STRING 'UAD010-TO(4) - Error on SYNCPOINT '
    ///                              DELIMITED BY SIZE,
    ///                              'ROLLBACK after Updating TO account'
    ///                              DELIMITED BY SIZE,
    ///                              ' EIBRESP=' DELIMITED BY SIZE,
    ///                              ABND-RESPCODE DELIMITED BY SIZE,
    ///                              ' RESP2=' DELIMITED BY SIZE,
    ///                              ABND-RESP2CODE DELIMITED BY SIZE
    ///                              INTO ABND-FREEFORM
    ///                           END-STRING
    ///
    ///                           EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                                COMMAREA(ABNDINFO-REC)
    ///                           END-EXEC
    ///
    ///                           DISPLAY 'XFRFUN error syncpoint rollback '
    ///                              ' after updating TO account '
    ///                              ',RESP=' WS-CICS-RESP
    ///                              ',RESP2=' WS-CICS-RESP2
    ///
    ///                           EXEC CICS ABEND
    ///                              ABCODE('HROL')
    ///                              NODUMP
    ///                              CANCEL
    ///                           END-EXEC
    ///
    ///                        END-IF
    ///
    ///                        EXEC CICS DELAY FOR SECONDS(1)
    ///                        END-EXEC
    ///
    ///                        GO TO UPDATE-ACCOUNT-DB2
    ///
    ///                     END-IF
    ///
    ///                  END-IF
    ///
    ///                  IF SQLERRD(3) = 13172872
    ///                     DISPLAY 'TIMEOUT DETECTED!'
    ///
    ///                  END-IF
    ///
    ///               END-IF
    ///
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
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'RUF2'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               IF SQLERRD(3) = 13172872
    ///                  STRING 'UAD010-TO(5) - timeout detected '
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///               END-IF
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               EXEC CICS
    ///                  ABEND ABCODE ('RUF3')
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    Store the data away
    ///       *
    ///            MOVE HV-ACCOUNT-AVAIL-BAL  TO COMM-TAVBAL.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO COMM-TACTBAL.
    ///
    ///            MOVE 'Y' TO COMM-SUCCESS.
    /// ```
    fn uadt010(&mut self) -> Result<Then, Leave> {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.host_account_row.initialize();
        let number = self.s.dfhcommarea.comm_taccno_stored();
        let code = self.select(number);
        let h = &self.s.host_account_row;
        let (sortcode, account) = (
            h.hv_account_sortcode().to_vec(),
            h.hv_account_acc_no().to_vec(),
        );
        if code != 0 {
            self.check_for_storm_drain_db2()?;
            if code == 100 {
                self.failed(b"2");
                self.cics.display(&[
                    b"UPDATE UNABLE TO READ TO ACC",
                    &sortcode,
                    b"/",
                    &account,
                    b" ROLLBACK TO AVOID DATA INCONSISTENCY.SQLCODE=",
                    &signed(code),
                ]);
                self.roll_back(
                    b"UAD010-TO - Error on SYNCPOINT ROLLBACK after failing to read TO account",
                    b"XFRFUN error syncpoint rollback after failing to read TO account ",
                )?;
                return Ok(Then::GoOn);
            }
            self.failed(b"3");
            let reason = self.cics.sqlca().errd(3);
            self.cics.display(&[
                b"UPDATE UNABLE TO READ TO ACC",
                &sortcode,
                &account,
                b" ABENDING TO AVOID DATA INCONSISTENCY. SQLCODE=",
                &signed(code),
                b" SQLERRD(3) IS ",
                binary(reason).as_bytes(),
            ]);
            // Any other code goes on, abending or not, to an UPDATE of the
            // account with blanks; its dates are none, so it fails.
            if code == -911 {
                let then = self.deadlocked(
                    b"UAD010-TO(2) - Error on SYNCPOINT ROLLBACK after updating TO account",
                    b"XFRFUN error syncpoint rollback after updating TO account ",
                )?;
                if then == Then::StartAgain {
                    return Ok(then);
                }
                let (resp, resp2) = resps(self.cics);
                let mut text = Vec::new();
                if reason == TIMEOUT {
                    self.cics.display(&[b"TIMEOUT DETECTED!"]);
                    text = [
                        b"UAD010-TO(3) - timeout detected  EIBRESP=".as_slice(),
                        &signed(resp),
                        b"RESP2=",
                        &signed(resp2),
                    ]
                    .concat();
                }
                report(self.cics, b"RUF2", (resp, resp2), 0, &[&text])?;
                return Err(self.cics.abend(b"RUF2").into());
            }
        }
        let amount = self.s.dfhcommarea.comm_amt_stored().decimal();
        let code = self.update(&amount);
        if code != 0 {
            let reason = self.cics.sqlca().errd(3);
            self.cics.display(&[
                b"UNABLE TO UPDATE TO ACCOUNT.",
                &sortcode,
                &account,
                b"THE SQLCODE=",
                &signed(code),
                b" SQLERRD(3) ",
                binary(reason).as_bytes(),
            ]);
            self.check_for_storm_drain_db2()?;
            if code == -911 {
                let then = self.deadlocked(
                    b"UAD010-TO(4) - Error on SYNCPOINT ROLLBACK after Updating TO account",
                    b"XFRFUN error syncpoint rollback  after updating TO account ",
                )?;
                if then == Then::StartAgain {
                    return Ok(then);
                }
                // The original calls this one a timeout.
                if reason == DEADLOCK {
                    self.cics.display(&[b"TIMEOUT DETECTED!"]);
                }
            }
            let (resp, resp2) = resps(self.cics);
            let mut text = Vec::new();
            if reason == DEADLOCK {
                text = [
                    b"UAD010-TO(5) - timeout detected  EIBRESP=".as_slice(),
                    &signed(resp),
                    b" RESP2=",
                    &signed(resp2),
                ]
                .concat();
            }
            report(self.cics, b"RUF2", (resp, resp2), 0, &[&text])?;
            return Err(self.cics.abend(b"RUF3").into());
        }
        let [available, actual] = self.balances();
        let c = &mut self.s.dfhcommarea;
        c.set_comm_tavbal(&available);
        c.set_comm_tactbal(&actual);
        c.set_comm_success(b"Y");
        Ok(Then::GoOn)
    }

    /// `WRITE-TO-PROCTRAN` (`src/base/cobol_src/XFRFUN.cbl:1563-1563`).
    ///
    /// ```text
    ///        WRITE-TO-PROCTRAN SECTION.
    /// ```
    fn write_to_proctran(&mut self) -> Result<(), Leave> {
        self.wtp010()
    }

    /// `WTP010` (`src/base/cobol_src/XFRFUN.cbl:1564-1566`).
    ///
    /// ```text
    ///        WTP010.
    ///
    ///            PERFORM WRITE-TO-PROCTRAN-DB2.
    /// ```
    fn wtp010(&mut self) -> Result<(), Leave> {
        self.write_to_proctran_db2()
    }

    /// `WRITE-TO-PROCTRAN-DB2` (`src/base/cobol_src/XFRFUN.cbl:1571-1571`).
    ///
    /// ```text
    ///        WRITE-TO-PROCTRAN-DB2 SECTION.
    /// ```
    fn write_to_proctran_db2(&mut self) -> Result<(), Leave> {
        self.wtpd010()
    }

    /// `WTPD010` (`src/base/cobol_src/XFRFUN.cbl:1572-1720`).
    ///
    /// ```text
    ///        WTPD010.
    ///       *
    ///       *    Writes details of the successful transfer to the
    ///       *    PROCTRAN (Processed Transaction) datastore.
    ///       *
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR' TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE COMM-FSCODE TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE COMM-FACCNO TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12 TO HV-PROCTRAN-REF.
    ///
    ///       *
    ///       *    Populate the time and date
    ///       *
    ///            EXEC CICS ASKTIME
    ///                 ABSTIME(WS-U-TIME)
    ///            END-EXEC.
    ///
    ///            EXEC CICS FORMATTIME
    ///                 ABSTIME(WS-U-TIME)
    ///                 DDMMYYYY(WS-ORIG-DATE)
    ///                 TIME(HV-PROCTRAN-TIME)
    ///                 DATESEP('.')
    ///            END-EXEC.
    ///
    ///            MOVE WS-ORIG-DATE TO WS-ORIG-DATE-GRP-X.
    ///            MOVE WS-ORIG-DATE-GRP-X TO HV-PROCTRAN-DATE.
    ///
    ///            SET PROC-TY-TRANSFER IN PROCTRAN-AREA TO TRUE
    ///
    ///            MOVE PROC-TRAN-TYPE IN PROCTRAN-AREA TO HV-PROCTRAN-TYPE.
    ///
    ///            MOVE COMM-AMT TO HV-PROCTRAN-AMOUNT.
    ///
    ///            SET PROC-TRAN-DESC-XFR-FLAG IN PROCTRAN-AREA TO TRUE.
    ///            MOVE COMM-TSCODE
    ///              TO PROC-TRAN-DESC-XFR-SORTCODE IN PROCTRAN-AREA.
    ///            MOVE COMM-TACCNO
    ///              TO PROC-TRAN-DESC-XFR-ACCOUNT IN PROCTRAN-AREA.
    ///            MOVE PROC-TRAN-DESC IN PROCTRAN-AREA TO HV-PROCTRAN-DESC.
    ///
    ///            EXEC SQL
    ///                 INSERT INTO PROCTRAN
    ///                 (
    ///                 PROCTRAN_EYECATCHER,
    ///                 PROCTRAN_SORTCODE,
    ///                 PROCTRAN_NUMBER,
    ///                 PROCTRAN_DATE,
    ///                 PROCTRAN_TIME,
    ///                 PROCTRAN_REF,
    ///                 PROCTRAN_TYPE,
    ///                 PROCTRAN_DESC,
    ///                 PROCTRAN_AMOUNT
    ///                 )
    ///                 VALUES
    ///                 (
    ///                 :HV-PROCTRAN-EYECATCHER,
    ///                 :HV-PROCTRAN-SORT-CODE,
    ///                 :HV-PROCTRAN-ACC-NUMBER,
    ///                 :HV-PROCTRAN-DATE,
    ///                 :HV-PROCTRAN-TIME,
    ///                 :HV-PROCTRAN-REF,
    ///                 :HV-PROCTRAN-TYPE,
    ///                 :HV-PROCTRAN-DESC,
    ///                 :HV-PROCTRAN-AMOUNT
    ///                 )
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check the SQLCODE
    ///       *
    ///            IF SQLCODE NOT = 0
    ///
    ///               MOVE SQLCODE TO WS-SQLCODE-DISP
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
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'WPCD'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE WS-SQLCODE-DISP TO ABND-SQLCODE
    ///
    ///               STRING 'WTPD010 - Unable to WRITE to PROCTRAN DB2 '
    ///                     DELIMITED BY SIZE,
    ///                     'datastore. Data='
    ///                     DELIMITED BY SIZE,
    ///                     HOST-PROCTRAN-ROW
    ///                     DELIMITED BY SIZE,
    ///                     '.Data inconsistency, data UPDATED on ACCOUNT file'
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
    ///               DISPLAY 'UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE'
    ///               ' SQLCODE=' SQLCODE
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///               DISPLAY 'DATA INCONSISTENCY, DATA UPDATED ON ACCOUNT'
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE('WPCD')
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn wtpd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let c = &self.s.dfhcommarea;
        let p = &mut self.s.host_proctran_row;
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(&c.comm_fscode_stored().bytes);
        p.set_hv_proctran_acc_number(&c.comm_faccno_stored().bytes);
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        p.set_hv_proctran_type(b"TFR");
        let t = &mut self.s.proctran_area;
        t.set_proc_tran_type(b"TFR");
        t.set_proc_tran_desc_xfr_header(b"TRANSFER");
        t.move_proc_tran_desc_xfr_sortcode(&mut c.comm_tscode_stored());
        t.move_proc_tran_desc_xfr_account(&mut c.comm_taccno_stored());
        p.set_hv_proctran_desc(t.proc_tran_desc());
        let amount = c.comm_amt_stored().packed(7);
        let at = p.as_bytes().len() - 7;
        p.as_bytes_mut()[at..].copy_from_slice(&amount);
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            return Ok(());
        }
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 8] = [
            b"WTPD010 - Unable to WRITE to PROCTRAN DB2 ",
            b"datastore. Data=",
            &row,
            b".Data inconsistency, data UPDATED on ACCOUNT file",
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        // WS-SQLCODE-DISP has no sign.
        report(self.cics, b"WPCD", (resp, resp2), code.abs(), &text)?;
        self.cics.display(&[
            b"UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE SQLCODE=",
            binary(code).as_bytes(),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        self.cics
            .display(&[b"DATA INCONSISTENCY, DATA UPDATED ON ACCOUNT"]);
        self.check_for_storm_drain_db2()?;
        Err(self.cics.abend(b"WPCD").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/XFRFUN.cbl:1726-1726`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmooh010()
    }

    /// `GMOOH010` (`src/base/cobol_src/XFRFUN.cbl:1727-1731`).
    ///
    /// ```text
    ///        GMOOH010.
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///
    ///            GOBACK.
    /// ```
    fn gmooh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `CHECK-FOR-STORM-DRAIN-DB2` (`src/base/cobol_src/XFRFUN.cbl:1737-1737`).
    ///
    /// ```text
    ///        CHECK-FOR-STORM-DRAIN-DB2 SECTION.
    /// ```
    fn check_for_storm_drain_db2(&mut self) -> Result<(), Leave> {
        self.cfsdd010()
    }

    /// `CFSDD010` (`src/base/cobol_src/XFRFUN.cbl:1738-1763`).
    ///
    /// ```text
    ///        CFSDD010.
    ///
    ///       *
    ///       *    Check if the Sqlcode that is returned one that will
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
    ///
    ///               DISPLAY 'XFRFUN: Check-For-Storm-Drain-DB2: Storm '
    ///                       'Drain condition (' STORM-DRAIN-CONDITION ') '
    ///                       'has been met (' SQLCODE-DISPLAY ').'
    ///            ELSE
    ///
    ///               CONTINUE
    ///
    ///            END-IF.
    /// ```
    fn cfsdd010(&mut self) -> Result<(), Leave> {
        self.s
            .storm_drain_condition
            .set_storm_drain_condition(b"Not Storm Drain");
        storm_drain(self.cics, "XFRFUN");
        Ok(())
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/XFRFUN.cbl:1769-1769`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/XFRFUN.cbl:1770-1903`).
    ///
    /// ```text
    ///        AH010.
    ///       *
    ///       *    Deal with any abends
    ///       *
    ///            EXEC CICS ASSIGN
    ///               ABCODE(MY-ABEND-CODE)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Evaluate the Abend code that is returned
    ///       *     - For DB2 AD2Z ... provide some diagnostics
    ///       *     - For VSAM RLS abends: AFCR, AFCS and AFCT record the
    ///       *    Abend as happening but do not abend ... leave this to
    ///       *    CPSM WLM "Storm drain" (Abend probability) to handle
    ///       *    If not a "storm drain" ... take the abend afterwards
    ///       *
    ///            EVALUATE MY-ABEND-CODE
    ///
    ///       *
    ///       *       DB2 AD2Z abend
    ///       *
    ///               WHEN 'AD2Z'
    ///
    ///                  MOVE SQLCODE TO SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK DETECTED IN XFRFUN, SQLCODE='
    ///                     SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK FOR ACCOUNT '
    ///                     HV-ACCOUNT-ACC-NO
    ///                  DISPLAY  'SQLSTATE=' SQLSTATE
    ///                         ',SQLERRMC=' SQLERRMC(1:SQLERRML)
    ///                         ',SQLERRD(1)=' SQLERRD(1)
    ///                         ',SQLERRD(2)=' SQLERRD(2)
    ///                         ',SQLERRD(3)=' SQLERRD(3)
    ///                         ',SQLERRD(4)=' SQLERRD(4)
    ///                         ',SQLERRD(5)=' SQLERRD(5)
    ///                         ',SQLERRD(6)=' SQLERRD(6)
    ///
    ///               WHEN 'AFCR'
    ///               WHEN 'AFCS'
    ///               WHEN 'AFCT'
    ///                  MOVE 'Y' TO WS-STORM-DRAIN
    ///                  DISPLAY 'XFRFUN: Check-For-Storm-Drain-VSAM: Storm '
    ///                        'Drain condition (Abend ' MY-ABEND-CODE ') '
    ///                        'has been met.'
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
    ///                     STRING 'AH010 - Unable to perform SYNCPOINT '
    ///                        DELIMITED BY SIZE,
    ///                        'ROLLBACK.' DELIMITED BY SIZE,
    ///                        ' Possible integrity issue following VSAM RLS '
    ///                        DELIMITED BY SIZE,
    ///                        'abend.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                     DISPLAY 'XFRFUN: Unable to perform Syncpoint '
    ///                        'Rollback. Possible Integrity issue following '
    ///                        ' VSAM RLS abend RESP CODE='
    ///                        WS-CICS-RESP ' RESP2 CODE=' WS-CICS-RESP2
    ///
    ///                     EXEC CICS
    ///                        ABEND
    ///                        ABCODE ('HROL')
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
        match &abend {
            b"AD2Z" => {
                let code = self.cics.sqlca().code();
                self.cics
                    .display(&[b"DB2 DEADLOCK DETECTED IN XFRFUN, SQLCODE=", &signed(code)]);
                let account = self.s.host_account_row.hv_account_acc_no();
                self.cics.display(&[b"DB2 DEADLOCK FOR ACCOUNT ", account]);
                let said = deadlock(self.cics.sqlca(), "SQLERRD");
                self.cics.display(&[&said]);
            }
            b"AFCR" | b"AFCS" | b"AFCT" => {
                self.s.ws_storm_drain.set_ws_storm_drain(b"Y");
                self.cics.display(&[
                    b"XFRFUN: Check-For-Storm-Drain-VSAM: Storm Drain condition (Abend ",
                    &abend,
                    b") has been met.",
                ]);
                let resp = self.cics.syncpoint(true);
                if resp != resp::NORMAL {
                    let (eib, eib2) = resps(self.cics);
                    let text: [&[u8]; 8] = [
                        b"AH010 - Unable to perform SYNCPOINT ",
                        b"ROLLBACK.",
                        b" Possible integrity issue following VSAM RLS ",
                        b"abend.",
                        b" EIBRESP=",
                        &signed(eib),
                        b" RESP2=",
                        &signed(eib2),
                    ];
                    report(self.cics, b"HROL", (eib, eib2), 0, &text)?;
                    self.cics.display(&[
                        b"XFRFUN: Unable to perform Syncpoint ",
                        b"Rollback. Possible Integrity issue following ",
                        b" VSAM RLS abend RESP CODE=",
                        binary(resp).as_bytes(),
                        b" RESP2 CODE=",
                        binary(0).as_bytes(),
                    ]);
                    return Err(self.cics.abend(b"HROL").into());
                }
                self.failed(b"2");
                self.cics.return_(None, b"")?;
                return Err(Leave::Ended);
            }
            _ => {}
        }
        // WS-STORM-DRAIN is still 'N'.
        Err(self.cics.abend(&abend).into())
    }
}
