//! DELACC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/DELACC.cbl`.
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

use cbsa::{abend_record, processed, report, resps, signed, ACCOUNT, INSERT_PROCTRAN, PROCTRAN};
use cobol_cics::{hosts, row, Host};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::digits;
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

const SELECT: &str = "\
    SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, \
    ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, \
    ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, \
    ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT WHERE ACCOUNT_NUMBER = ? AND ACCOUNT_SORTCODE = ?";

const DELETE: &str = "DELETE FROM ACCOUNT WHERE ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?";

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run DELACC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<134>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"DELACC", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/DELACC.cbl:203`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// DELACC-DEL-SUCCESS of an account not deleted, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_delacc_del_success(b"N");
        self.s.dfhcommarea.set_delacc_del_fail_cd(why);
    }

    /// `PREMIERE` (`src/base/cobol_src/DELACC.cbl:204-204`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/DELACC.cbl:205-227`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE OF ACCOUNT-KEY-RID.
    ///
    ///       *
    ///       *          Get the account record
    ///       *
    ///            PERFORM READ-ACCOUNT-DB2.
    ///
    ///       *
    ///       *          If a matching account record was successfully
    ///       *          retrieved then delete it
    ///       *
    ///            IF DELACC-DEL-SUCCESS = 'Y'
    ///
    ///              PERFORM DEL-ACCOUNT-DB2
    ///              IF DELACC-DEL-SUCCESS = 'Y'
    ///                PERFORM WRITE-PROCTRAN
    ///              END-IF
    ///            END-IF
    ///
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.account_key_rid.set_required_sort_code(&sortcode);
        self.read_account_db2()?;
        if self.s.dfhcommarea.delacc_del_success() == b"Y" {
            self.del_account_db2()?;
            if self.s.dfhcommarea.delacc_del_success() == b"Y" {
                self.write_proctran()?;
            }
        }
        self.get_me_out_of_here()
    }

    /// `READ-ACCOUNT-DB2` (`src/base/cobol_src/DELACC.cbl:236-236`).
    ///
    /// ```text
    ///        READ-ACCOUNT-DB2 SECTION.
    /// ```
    fn read_account_db2(&mut self) -> Result<(), Leave> {
        self.rad010()
    }

    /// `RAD010` (`src/base/cobol_src/DELACC.cbl:237-425`).
    ///
    /// ```text
    ///        RAD010.
    ///
    ///       *
    ///       *    Take the Account number from the comm area and retrieve
    ///       *    the account record from the datastore.
    ///       *
    ///            MOVE DELACC-ACCNO
    ///               TO HV-ACCOUNT-ACC-NO.
    ///
    ///            MOVE SORTCODE TO HV-ACCOUNT-SORTCODE.
    ///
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
    ///               WHERE   ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO AND
    ///                     ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the SQLCODE returned anything other than OK or row not
    ///       *    found then we have a problem (so abend it)
    ///       *
    ///            IF SQLCODE NOT = 0 AND SQLCODE NOT = +100
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE ZERO       TO ABND-RESPCODE
    ///               MOVE ZERO       TO ABND-RESP2CODE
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
    ///
    ///               MOVE WS-U-TIME  TO ABND-UTIME-KEY
    ///               MOVE 'HRAC'     TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY      TO ABND-SQLCODE
    ///
    ///               STRING 'RAD010 - Issue with ACCOUNT row select, for '
    ///                      DELIMITED BY SIZE,
    ///                      'Account ' HV-ACCOUNT-ACC-NO
    ///                      DELIMITED BY SIZE,
    ///                      'and SORTCODE ' HV-ACCOUNT-SORTCODE
    ///                      DELIMITED BY SIZE,
    ///                      ' EIBRESP=' DELIMITED BY SIZE,
    ///                      ABND-RESPCODE DELIMITED BY SIZE,
    ///                      ' RESP2=' DELIMITED BY SIZE
    ///                      INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///
    ///               DISPLAY 'Issue with ACCOUNT row select. SQLCODE='
    ///                  SQLCODE-DISPLAY ' . For Account ' HV-ACCOUNT-ACC-NO
    ///                  ' and Sortcode' HV-ACCOUNT-SORTCODE
    ///
    ///               EXEC CICS ABEND ABCODE('HRAC')
    ///                    NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the account is not found, then we need to finish
    ///       *    processing and return an error (via the COMM AREA) to the
    ///       *    calling program
    ///       *
    ///            IF SQLCODE = +100
    ///               INITIALIZE OUTPUT-DATA
    ///               MOVE SORTCODE TO ACCOUNT-SORT-CODE OF OUTPUT-DATA
    ///               MOVE DELACC-ACCNO TO ACCOUNT-NUMBER OF OUTPUT-DATA
    ///               MOVE 'N' TO DELACC-DEL-SUCCESS
    ///               MOVE '1' TO DELACC-DEL-FAIL-CD
    ///               GO TO RAD999
    ///            END-IF.
    ///
    ///       *
    ///       *    If the SQL return code was OK, then set the flags
    ///       *    accordingly.
    ///       *
    ///            IF SQLCODE = 0
    ///               MOVE ' ' TO DELACC-SUCCESS
    ///               MOVE 'Y' TO DELACC-DEL-SUCCESS
    ///               MOVE ' ' TO DELACC-DEL-FAIL-CD
    ///            END-IF.
    ///
    ///       *
    ///       *    Return the ACCOUNT data to the COMMAREA
    ///       *
    ///            MOVE HV-ACCOUNT-EYECATCHER TO
    ///               ACCOUNT-EYE-CATCHER OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-CUST-NO TO
    ///               ACCOUNT-CUST-NO OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-SORTCODE TO
    ///               ACCOUNT-SORT-CODE OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-ACC-NO TO
    ///               ACCOUNT-NUMBER OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-ACC-TYPE TO
    ///               ACCOUNT-TYPE OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-INT-RATE TO
    ///               ACCOUNT-INTEREST-RATE OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-OPENED TO DB2-DATE-REFORMAT.
    ///            MOVE DB2-DATE-REF-DAY TO
    ///               ACCOUNT-OPENED-DAY OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-MNTH TO
    ///               ACCOUNT-OPENED-MONTH OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-YR TO
    ///               ACCOUNT-OPENED-YEAR OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-OVERDRAFT-LIM TO
    ///               ACCOUNT-OVERDRAFT-LIMIT OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-LAST-STMT TO DB2-DATE-REFORMAT.
    ///            MOVE DB2-DATE-REF-DAY TO
    ///               ACCOUNT-LAST-STMT-DAY OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-MNTH TO
    ///               ACCOUNT-LAST-STMT-MONTH OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-YR TO
    ///               ACCOUNT-LAST-STMT-YEAR OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-NEXT-STMT TO DB2-DATE-REFORMAT
    ///            MOVE DB2-DATE-REF-DAY TO
    ///               ACCOUNT-NEXT-STMT-DAY OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-MNTH TO
    ///               ACCOUNT-NEXT-STMT-MONTH OF OUTPUT-DATA.
    ///            MOVE DB2-DATE-REF-YR TO
    ///               ACCOUNT-NEXT-STMT-YEAR OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-AVAIL-BAL TO
    ///               ACCOUNT-AVAILABLE-BALANCE OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO
    ///               ACCOUNT-ACTUAL-BALANCE OF OUTPUT-DATA.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO ACCOUNT-ACT-BAL-STORE.
    ///
    ///            MOVE ACCOUNT-EYE-CATCHER       TO DELACC-EYE.
    ///            MOVE ACCOUNT-CUST-NO           TO DELACC-CUSTNO.
    ///            MOVE ACCOUNT-SORT-CODE         TO DELACC-SCODE.
    ///            MOVE ACCOUNT-NUMBER            TO DELACC-ACCNO.
    ///            MOVE ACCOUNT-TYPE              TO DELACC-ACC-TYPE.
    ///            MOVE ACCOUNT-INTEREST-RATE     TO DELACC-INT-RATE.
    ///            MOVE ACCOUNT-OPENED            TO DELACC-OPENED.
    ///            MOVE ACCOUNT-OVERDRAFT-LIMIT   TO DELACC-OVERDRAFT.
    ///            MOVE ACCOUNT-LAST-STMT-DATE    TO DELACC-LAST-STMT-DT.
    ///            MOVE ACCOUNT-NEXT-STMT-DATE    TO DELACC-NEXT-STMT-DT.
    ///            MOVE ACCOUNT-AVAILABLE-BALANCE TO DELACC-AVAIL-BAL.
    ///            MOVE ACCOUNT-ACTUAL-BALANCE    TO DELACC-ACTUAL-BAL.
    ///            MOVE ACCOUNT-ACTUAL-BALANCE    TO ACCOUNT-ACT-BAL-STORE.
    /// ```
    fn rad010(&mut self) -> Result<(), Leave> {
        let asked = self.s.dfhcommarea.delacc_accno_stored().bytes;
        let sortcode = self.s.sortcode.as_bytes().to_vec();
        let h = &mut self.s.host_account_row;
        h.set_hv_account_acc_no(&asked);
        h.set_hv_account_sortcode(&sortcode);
        let key = [Host::char(&asked), Host::char(&sortcode)];
        let code = self
            .cics
            .sql(SELECT, &key, &mut row(h.as_bytes_mut(), &ACCOUNT));
        let o = &mut self.s.output_data;
        if code == 100 {
            o.initialize();
            o.set_account_sort_code(&digits(&sortcode, 6));
            o.move_account_number(&mut self.s.dfhcommarea.delacc_accno_stored());
            self.failed(b"1");
            return Ok(());
        }
        if code != 0 {
            let text: [&[u8]; 8] = [
                b"RAD010 - Issue with ACCOUNT row select, for ",
                b"Account ",
                &asked,
                b"and SORTCODE ",
                &sortcode,
                b" EIBRESP=",
                &signed(0),
                b" RESP2=",
            ];
            // The original fills the abend record but does not LINK to ABNDPROC
            // with it, so this abend is not in ABNDFILE.
            abend_record(self.cics, b"HRAC", (0, 0), code, &text);
            self.cics.display(&[
                b"Issue with ACCOUNT row select. SQLCODE=",
                &signed(code),
                b" . For Account ",
                &asked,
                b" and Sortcode",
                &sortcode,
            ]);
            return Err(self.cics.abend(b"HRAC").into());
        }
        let number = |f: Result<Field, _>| f.expect("a number of the row");
        o.set_account_eye_catcher(h.hv_account_eyecatcher());
        o.set_account_cust_no(&digits(h.hv_account_cust_no(), 10));
        o.set_account_sort_code(&digits(h.hv_account_sortcode(), 6));
        o.set_account_number(&digits(h.hv_account_acc_no(), 8));
        o.set_account_type(h.hv_account_acc_type());
        o.set_account_interest_rate(&number(h.hv_account_int_rate()));
        let d = &mut self.s.db2_date_reformat;
        d.set_db2_date_reformat(h.hv_account_opened());
        o.move_account_opened_day(&mut d.db2_date_ref_day_stored());
        o.move_account_opened_month(&mut d.db2_date_ref_mnth_stored());
        o.move_account_opened_year(&mut d.db2_date_ref_yr_stored());
        o.set_account_overdraft_limit(&number(h.hv_account_overdraft_lim()));
        d.set_db2_date_reformat(h.hv_account_last_stmt());
        o.move_account_last_stmt_day(&mut d.db2_date_ref_day_stored());
        o.move_account_last_stmt_month(&mut d.db2_date_ref_mnth_stored());
        o.move_account_last_stmt_year(&mut d.db2_date_ref_yr_stored());
        d.set_db2_date_reformat(h.hv_account_next_stmt());
        o.move_account_next_stmt_day(&mut d.db2_date_ref_day_stored());
        o.move_account_next_stmt_month(&mut d.db2_date_ref_mnth_stored());
        o.move_account_next_stmt_year(&mut d.db2_date_ref_yr_stored());
        o.set_account_available_balance(&number(h.hv_account_avail_bal()));
        o.set_account_actual_balance(&number(h.hv_account_actual_bal()));
        self.s
            .account_act_bal_store
            .set_account_act_bal_store(&number(h.hv_account_actual_bal()));

        let c = &mut self.s.dfhcommarea;
        c.set_delacc_success(b" ");
        c.set_delacc_del_success(b"Y");
        c.set_delacc_del_fail_cd(b" ");
        c.set_delacc_eye(o.account_eye_catcher());
        c.set_delacc_custno(&o.account_cust_no_stored().bytes);
        c.set_delacc_scode(&o.account_sort_code_stored().bytes);
        c.move_delacc_accno(&mut o.account_number_stored());
        c.set_delacc_acc_type(o.account_type());
        c.move_delacc_int_rate(&mut o.account_interest_rate_stored());
        c.move_delacc_opened(&mut o.account_opened_stored());
        c.move_delacc_overdraft(&mut o.account_overdraft_limit_stored());
        c.move_delacc_last_stmt_dt(&mut o.account_last_stmt_date_stored());
        c.move_delacc_next_stmt_dt(&mut o.account_next_stmt_date_stored());
        c.move_delacc_avail_bal(&mut o.account_available_balance_stored());
        c.move_delacc_actual_bal(&mut o.account_actual_balance_stored());
        Ok(())
    }

    /// `DEL-ACCOUNT-DB2` (`src/base/cobol_src/DELACC.cbl:431-431`).
    ///
    /// ```text
    ///        DEL-ACCOUNT-DB2 SECTION.
    /// ```
    fn del_account_db2(&mut self) -> Result<(), Leave> {
        self.dadb010()
    }

    /// `DADB010` (`src/base/cobol_src/DELACC.cbl:432-448`).
    ///
    /// ```text
    ///        DADB010.
    ///
    ///       *
    ///       *    Delete the ACCOUNT row where the SORTCODE and ACCOUNT
    ///       *    NUMBER match.
    ///       *
    ///            EXEC SQL
    ///               DELETE FROM ACCOUNT
    ///               WHERE ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                     ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO
    ///            END-EXEC.
    ///
    ///            IF SQLCODE NOT = 0
    ///               MOVE ' ' TO DELACC-SUCCESS
    ///               MOVE 'N' TO DELACC-DEL-SUCCESS
    ///               MOVE '3' TO DELACC-DEL-FAIL-CD
    ///            END-IF.
    /// ```
    fn dadb010(&mut self) -> Result<(), Leave> {
        let h = &self.s.host_account_row;
        let key = [
            Host::char(h.hv_account_sortcode()),
            Host::char(h.hv_account_acc_no()),
        ];
        if self.cics.sql(DELETE, &key, &mut []) != 0 {
            self.s.dfhcommarea.set_delacc_success(b" ");
            self.failed(b"3");
        }
        Ok(())
    }

    /// `WRITE-PROCTRAN` (`src/base/cobol_src/DELACC.cbl:454-454`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN SECTION.
    /// ```
    fn write_proctran(&mut self) -> Result<(), Leave> {
        self.wp010()
    }

    /// `WP010` (`src/base/cobol_src/DELACC.cbl:455-457`).
    ///
    /// ```text
    ///        WP010.
    ///
    ///            PERFORM WRITE-PROCTRAN-DB2.
    /// ```
    fn wp010(&mut self) -> Result<(), Leave> {
        self.write_proctran_db2()
    }

    /// `WRITE-PROCTRAN-DB2` (`src/base/cobol_src/DELACC.cbl:462-462`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN-DB2 SECTION.
    /// ```
    fn write_proctran_db2(&mut self) -> Result<(), Leave> {
        self.wpd010()
    }

    /// `WPD010` (`src/base/cobol_src/DELACC.cbl:463-616`).
    ///
    /// ```text
    ///        WPD010.
    ///
    ///       *
    ///       *    If the DELETE of the account row was successful then record
    ///       *    this on the PROCTRAN datastore.
    ///       *
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR' TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE ACCOUNT-SORT-CODE  TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE ACCOUNT-NUMBER     TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN           TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12      TO HV-PROCTRAN-REF.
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
    ///            MOVE ACCOUNT-CUST-NO    TO PROC-DESC-DELACC-CUSTOMER
    ///             OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-TYPE       TO PROC-DESC-DELACC-ACCTYPE
    ///             OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-LAST-STMT-DAY
    ///              TO PROC-DESC-DELACC-LAST-DD  OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-LAST-STMT-MONTH
    ///              TO PROC-DESC-DELACC-LAST-MM  OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-LAST-STMT-YEAR
    ///              TO PROC-DESC-DELACC-LAST-YYYY  OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-NEXT-STMT-DAY
    ///              TO PROC-DESC-DELACC-NEXT-DD  OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-NEXT-STMT-MONTH
    ///              TO PROC-DESC-DELACC-NEXT-MM  OF PROCTRAN-AREA
    ///            MOVE ACCOUNT-NEXT-STMT-YEAR
    ///              TO PROC-DESC-DELACC-NEXT-YYYY  OF PROCTRAN-AREA
    ///
    ///            SET PROC-DESC-DELACC-FLAG  OF PROCTRAN-AREA TO TRUE.
    ///            SET PROC-TY-BRANCH-DELETE-ACCOUNT  OF PROCTRAN-AREA TO TRUE.
    ///
    ///            MOVE PROC-TRAN-DESC  OF PROCTRAN-AREA TO HV-PROCTRAN-DESC
    ///
    ///
    ///            MOVE PROC-TRAN-TYPE  OF PROCTRAN-AREA TO HV-PROCTRAN-TYPE.
    ///            MOVE ACCOUNT-ACT-BAL-STORE    TO HV-PROCTRAN-AMOUNT.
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
    ///
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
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
    ///               MOVE 'HWPT'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///               STRING 'WPD010 - Unable to  WRITE to PROCTRAN row '
    ///                     DELIMITED BY SIZE,
    ///                     'datastore with the following data:'
    ///                     DELIMITED BY SIZE,
    ///                     HOST-PROCTRAN-ROW DELIMITED BY SIZE,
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
    ///               DISPLAY 'In DELACC (WPD010) '
    ///               'UNABLE TO WRITE TO PROCTRAN ROW DATASTORE'
    ///               ' SQLCODE=' SQLCODE-DISPLAY
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE ('HWPT')
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn wpd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let o = &self.s.output_data;
        let p = &mut self.s.host_proctran_row;
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(&o.account_sort_code_stored().bytes);
        p.set_hv_proctran_acc_number(&o.account_number_stored().bytes);
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        let t = &mut self.s.proctran_area;
        t.move_proc_desc_delacc_customer(&mut o.account_cust_no_stored());
        t.set_proc_desc_delacc_acctype(o.account_type());
        t.move_proc_desc_delacc_last_dd(&mut o.account_last_stmt_day_stored());
        t.move_proc_desc_delacc_last_mm(&mut o.account_last_stmt_month_stored());
        t.move_proc_desc_delacc_last_yyyy(&mut o.account_last_stmt_year_stored());
        t.move_proc_desc_delacc_next_dd(&mut o.account_next_stmt_day_stored());
        t.move_proc_desc_delacc_next_mm(&mut o.account_next_stmt_month_stored());
        t.move_proc_desc_delacc_next_yyyy(&mut o.account_next_stmt_year_stored());
        t.set_proc_desc_delacc_footer(b"DELETE");
        t.set_proc_tran_type(b"ODA");
        p.set_hv_proctran_desc(t.proc_tran_desc());
        p.set_hv_proctran_type(t.proc_tran_type());
        let balance = self.s.account_act_bal_store.account_act_bal_store();
        p.set_hv_proctran_amount(&balance.expect("a balance"));
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            return Ok(());
        }
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 7] = [
            b"WPD010 - Unable to  WRITE to PROCTRAN row ",
            b"datastore with the following data:",
            &row,
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(self.cics, b"HWPT", (resp, resp2), code, &text)?;
        self.cics.display(&[
            b"In DELACC (WPD010) UNABLE TO WRITE TO PROCTRAN ROW DATASTORE SQLCODE=",
            &signed(code),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        Err(self.cics.abend(b"HWPT").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/DELACC.cbl:625-625`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/DELACC.cbl:626-628`).
    ///
    /// ```text
    ///        GMOFH010.
    ///
    ///            GOBACK.
    /// ```
    fn gmofh010(&mut self) -> Result<(), Leave> {
        Err(Leave::Ended) // GOBACK
    }
}
