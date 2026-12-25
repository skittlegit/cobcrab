//! INQACC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/INQACC.cbl`.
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

use cbsa::{binary, deadlock, report, resps, rollback_failed, signed, storm_drain, ACCOUNT};
use cobol_cics::{hosts, resp, row, Host, Type};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::{blank, digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

const OPEN: &str = "\
    OPEN ACC-CURSOR FOR SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, \
    ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, \
    ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, \
    ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT \
    WHERE ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?";

const LAST: &str = "\
    SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, \
    ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, \
    ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, \
    ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT WHERE ACCOUNT_SORTCODE = ? \
    ORDER BY ACCOUNT_NUMBER DESC FETCH FIRST 1 ROWS ONLY";

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run INQACC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<107>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"INQACC", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/INQACC.cbl:202`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// SQLCODE-DISPLAY of an SQLCODE.
    fn show_code(&mut self, code: i32) -> Vec<u8> {
        self.s.sqlcode_display.edit_sqlcode_display(&literal(code));
        self.s.sqlcode_display.as_bytes().to_vec()
    }

    /// HOST-ACCOUNT-ROW to OUTPUT-DATA.
    fn output_row(&mut self) {
        let h = &self.s.host_account_row;
        let o = &mut self.s.output_data;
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
    }

    /// The work could not be rolled back after an abend: say so and abend.
    fn not_rolled_back(&mut self, resp: i32) -> Result<(), Leave> {
        rollback_failed(self.cics)?;
        self.cics.display(&[
            b"INQACC: Unable to perform Syncpoint Rollback. Possible Integrity issue ",
            b" following VSAM RLS abend.  RESP CODE=",
            binary(resp).as_bytes(),
            b" RESP2 CODE=",
            binary(0).as_bytes(),
        ]);
        Err(self.cics.abend_cancel(b"HROL").into())
    }

    /// `PREMIERE` (`src/base/cobol_src/INQACC.cbl:203-203`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/INQACC.cbl:204-247`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            INITIALIZE OUTPUT-DATA.
    ///       *
    ///       *    Set up the abend handling
    ///       *
    ///            EXEC CICS HANDLE
    ///               ABEND LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE OF ACCOUNT-KY.
    ///       *
    ///       *          Get the ACCOUNT row from DB2
    ///       *
    ///            IF INQACC-ACCNO = 99999999
    ///              PERFORM READ-ACCOUNT-LAST
    ///            ELSE
    ///              PERFORM READ-ACCOUNT-DB2
    ///            END-IF
    ///
    ///
    ///       *
    ///       *    Return the ACCOUNT data to the COMMAREA
    ///       *
    ///
    ///            IF ACCOUNT-TYPE = SPACES OR LOW-VALUES
    ///               MOVE 'N' TO INQACC-SUCCESS
    ///            ELSE
    ///               MOVE ACCOUNT-EYE-CATCHER       TO INQACC-EYE
    ///               MOVE ACCOUNT-CUST-NO           TO INQACC-CUSTNO
    ///               MOVE ACCOUNT-SORT-CODE         TO INQACC-SCODE
    ///               MOVE ACCOUNT-NUMBER            TO INQACC-ACCNO
    ///               MOVE ACCOUNT-TYPE              TO INQACC-ACC-TYPE
    ///               MOVE ACCOUNT-INTEREST-RATE     TO INQACC-INT-RATE
    ///               MOVE ACCOUNT-OPENED            TO INQACC-OPENED
    ///               MOVE ACCOUNT-OVERDRAFT-LIMIT   TO INQACC-OVERDRAFT
    ///               MOVE ACCOUNT-LAST-STMT-DATE    TO INQACC-LAST-STMT-DT
    ///               MOVE ACCOUNT-NEXT-STMT-DATE    TO INQACC-NEXT-STMT-DT
    ///               MOVE ACCOUNT-AVAILABLE-BALANCE TO INQACC-AVAIL-BAL
    ///               MOVE ACCOUNT-ACTUAL-BALANCE    TO INQACC-ACTUAL-BAL
    ///               MOVE 'Y'                       TO INQACC-SUCCESS
    ///            END-IF.
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.s.output_data.initialize();
        self.cics.handle("ABEND LABEL");
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.account_ky.set_required_sort_code(&sortcode);
        if self.s.dfhcommarea.inqacc_accno_stored().whole() == 99_999_999 {
            self.read_account_last()?;
        } else {
            self.read_account_db2()?;
        }
        let (o, c) = (&self.s.output_data, &mut self.s.dfhcommarea);
        if blank(o.account_type()) {
            c.set_inqacc_success(b"N");
        } else {
            c.set_inqacc_eye(o.account_eye_catcher());
            c.move_inqacc_custno(&mut o.account_cust_no_stored());
            c.move_inqacc_scode(&mut o.account_sort_code_stored());
            c.move_inqacc_accno(&mut o.account_number_stored());
            c.set_inqacc_acc_type(o.account_type());
            c.move_inqacc_int_rate(&mut o.account_interest_rate_stored());
            c.move_inqacc_opened(&mut o.account_opened_stored());
            c.move_inqacc_overdraft(&mut o.account_overdraft_limit_stored());
            c.move_inqacc_last_stmt_dt(&mut o.account_last_stmt_date_stored());
            c.move_inqacc_next_stmt_dt(&mut o.account_next_stmt_date_stored());
            c.move_inqacc_avail_bal(&mut o.account_available_balance_stored());
            c.move_inqacc_actual_bal(&mut o.account_actual_balance_stored());
            c.set_inqacc_success(b"Y");
        }
        self.get_me_out_of_here()
    }

    /// `READ-ACCOUNT-DB2` (`src/base/cobol_src/INQACC.cbl:253-253`).
    ///
    /// ```text
    ///        READ-ACCOUNT-DB2 SECTION.
    /// ```
    fn read_account_db2(&mut self) -> Result<(), Leave> {
        self.rad010()
    }

    /// `RAD010` (`src/base/cobol_src/INQACC.cbl:254-420`).
    ///
    /// ```text
    ///        RAD010.
    ///
    ///       *
    ///       *     Read the DB2 datastore and process the data
    ///       *
    ///
    ///       *
    ///       *    Open the DB2 CURSOR
    ///       *
    ///            MOVE INQACC-ACCNO
    ///               TO HV-ACCOUNT-ACC-NO.
    ///            MOVE SORTCODE TO HV-ACCOUNT-SORTCODE.
    ///
    ///       *
    ///       *    Open the DB2 CURSOR
    ///       *
    ///            EXEC SQL OPEN ACC-CURSOR
    ///            END-EXEC.
    ///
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
    ///               MOVE 'HRAC'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY TO ABND-SQLCODE
    ///
    ///               STRING 'RAD010 -Failure when attempting to OPEN DB2 '
    ///                     DELIMITED BY SIZE,
    ///                     'CURSOR. Check SQLCODE. '
    ///                     DELIMITED BY SIZE,
    ///                     'SQLCODE=' DELIMITED BY SIZE,
    ///                     SQLCODE-DISPLAY DELIMITED BY SIZE,
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'Failure when attempting to open DB2 CURSOR '
    ///                   'ACC-CURSOR. With SQL code='
    ///                   SQLCODE-DISPLAY
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               EXEC CICS ABEND ABCODE('HRAC')
    ///                  CANCEL
    ///                  NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    FETCH the account row
    ///       *
    ///            PERFORM FETCH-DATA.
    ///
    ///       *
    ///       *    Close the DB2 CURSOR
    ///       *
    ///            EXEC SQL CLOSE ACC-CURSOR
    ///            END-EXEC.
    ///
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
    ///               MOVE 'HRAC'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY TO ABND-SQLCODE
    ///
    ///               STRING 'RAD010 -Failure when attempting to CLOSE DB2 '
    ///                     DELIMITED BY SIZE,
    ///                     'CURSOR (ACC-CUSOR). Check SQLCODE'
    ///                     DELIMITED BY SIZE,
    ///                     'SQLCODE=' DELIMITED BY SIZE,
    ///                     SQLCODE-DISPLAY DELIMITED BY SIZE,
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///
    ///               DISPLAY 'Failure when attempting to close the DB2 CURSOR'
    ///                   ' ACC-CURSOR. With SQL code='
    ///                   SQLCODE-DISPLAY
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               EXEC CICS ABEND ABCODE('HRAC')
    ///                  CANCEL
    ///                  NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn rad010(&mut self) -> Result<(), Leave> {
        let h = &mut self.s.host_account_row;
        h.set_hv_account_acc_no(&self.s.dfhcommarea.inqacc_accno_stored().bytes);
        h.set_hv_account_sortcode(self.s.sortcode.as_bytes());
        let key = [
            Host::char(h.hv_account_sortcode()),
            Host::char(h.hv_account_acc_no()),
        ];
        let code = self.cics.sql(OPEN, &key, &mut []);
        if code != 0 {
            let shown = self.show_code(code);
            let text: [&[u8]; 4] = [
                b"RAD010 -Failure when attempting to OPEN DB2 ",
                b"CURSOR. Check SQLCODE. ",
                b"SQLCODE=",
                &shown,
            ];
            report(self.cics, b"HRAC", resps(self.cics), code, &text)?;
            self.cics.display(&[
                b"Failure when attempting to open DB2 CURSOR ACC-CURSOR. With SQL code=",
                &shown,
            ]);
            self.check_for_storm_drain_db2()?;
            return Err(self.cics.abend_cancel(b"HRAC").into());
        }
        self.fetch_data()?;
        let code = self.cics.sql("CLOSE ACC-CURSOR", &[], &mut []);
        if code != 0 {
            let shown = self.show_code(code);
            let text: [&[u8]; 4] = [
                b"RAD010 -Failure when attempting to CLOSE DB2 ",
                b"CURSOR (ACC-CUSOR). Check SQLCODE",
                b"SQLCODE=",
                &shown,
            ];
            report(self.cics, b"HRAC", resps(self.cics), code, &text)?;
            self.cics.display(&[
                b"Failure when attempting to close the DB2 CURSOR ACC-CURSOR. With SQL code=",
                &shown,
            ]);
            self.check_for_storm_drain_db2()?;
            return Err(self.cics.abend_cancel(b"HRAC").into());
        }
        Ok(())
    }

    /// `FETCH-DATA` (`src/base/cobol_src/INQACC.cbl:426-426`).
    ///
    /// ```text
    ///        FETCH-DATA SECTION.
    /// ```
    fn fetch_data(&mut self) -> Result<(), Leave> {
        self.fd010()
    }

    /// `FD010` (`src/base/cobol_src/INQACC.cbl:427-572`).
    ///
    /// ```text
    ///        FD010.
    ///       *
    ///       *    Gets matching data from the ACCOUNT table
    ///       *
    ///            EXEC SQL FETCH FROM ACC-CURSOR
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
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If there is no data found at all, then return a
    ///       *    low value record
    ///       *
    ///            IF SQLCODE = +100
    ///
    ///              INITIALIZE OUTPUT-DATA
    ///              MOVE SORTCODE TO ACCOUNT-SORT-CODE OF OUTPUT-DATA
    ///              MOVE INQACC-ACCNO TO ACCOUNT-NUMBER OF OUTPUT-DATA
    ///
    ///              GO TO FD999
    ///
    ///            END-IF.
    ///
    ///            IF SQLCODE NOT = 0
    ///
    ///       *
    ///       *       Check if SQLCODE indicates that Storm Drain processing
    ///       *       is applicable in a workload if activated
    ///       *
    ///               PERFORM CHECK-FOR-STORM-DRAIN-DB2
    ///
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HRAC'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY TO ABND-SQLCODE
    ///
    ///               STRING 'FD010 -Failure when attempting to FETCH from '
    ///                     DELIMITED BY SIZE,
    ///                     'DB2 CURSOR (ACC-CURSOR). Check SQLCODE'
    ///                     DELIMITED BY SIZE,
    ///                     'SQLCODE=' DELIMITED BY SIZE,
    ///                     SQLCODE-DISPLAY DELIMITED BY SIZE,
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'Failure when attempting to FETCH from the DB2 '
    ///                   'CURSOR ACC-CURSOR. With SQL code='
    ///                   SQLCODE-DISPLAY
    ///
    ///               EXEC CICS ABEND ABCODE('HRAC')
    ///                  CANCEL
    ///                  NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If we found a matching account record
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
    /// ```
    fn fd010(&mut self) -> Result<(), Leave> {
        let h = &mut self.s.host_account_row;
        let code = self.cics.sql(
            "FETCH ACC-CURSOR",
            &[],
            &mut row(h.as_bytes_mut(), &ACCOUNT),
        );
        if code == 100 {
            let o = &mut self.s.output_data;
            o.initialize();
            o.set_account_sort_code(&digits(self.s.sortcode.as_bytes(), 6));
            o.move_account_number(&mut self.s.dfhcommarea.inqacc_accno_stored());
            return Ok(());
        }
        if code != 0 {
            self.check_for_storm_drain_db2()?;
            let shown = self.show_code(code);
            let text: [&[u8]; 4] = [
                b"FD010 -Failure when attempting to FETCH from ",
                b"DB2 CURSOR (ACC-CURSOR). Check SQLCODE",
                b"SQLCODE=",
                &shown,
            ];
            report(self.cics, b"HRAC", resps(self.cics), code, &text)?;
            self.cics.display(&[
                b"Failure when attempting to FETCH from the DB2 CURSOR ACC-CURSOR. With SQL code=",
                &shown,
            ]);
            return Err(self.cics.abend_cancel(b"HRAC").into());
        }
        self.output_row();
        Ok(())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/INQACC.cbl:578-578`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/INQACC.cbl:579-587`).
    ///
    /// ```text
    ///        GMOFH010.
    ///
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

    /// `CHECK-FOR-STORM-DRAIN-DB2` (`src/base/cobol_src/INQACC.cbl:596-596`).
    ///
    /// ```text
    ///        CHECK-FOR-STORM-DRAIN-DB2 SECTION.
    /// ```
    fn check_for_storm_drain_db2(&mut self) -> Result<(), Leave> {
        self.cfsdcd010()
    }

    /// `CFSDCD010` (`src/base/cobol_src/INQACC.cbl:597-622`).
    ///
    /// ```text
    ///        CFSDCD010.
    ///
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
    ///            MOVE SQLCODE TO SQLCODE-DISPLAY.
    ///
    ///            IF STORM-DRAIN-CONDITION NOT EQUAL 'Not Storm Drain     '
    ///               DISPLAY 'INQACC: Check-For-Storm-Drain-DB2: Storm '
    ///                       'Drain condition (' STORM-DRAIN-CONDITION ') '
    ///                       'has been met (' SQLCODE-DISPLAY ').'
    ///            ELSE
    ///               CONTINUE
    ///            END-IF.
    /// ```
    fn cfsdcd010(&mut self) -> Result<(), Leave> {
        self.s
            .storm_drain_condition
            .set_storm_drain_condition(b"Not Storm Drain");
        let code = self.cics.sqlca().code();
        self.show_code(code);
        storm_drain(self.cics, "INQACC");
        Ok(())
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/INQACC.cbl:632-632`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/INQACC.cbl:633-819`).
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
    ///       *     Abend as happening but do not abend ... leave this to
    ///       *     CPSM WLM "Storm drain" (Abend probability) to handle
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
    ///                  DISPLAY 'DB2 DEADLOCK DETECTED IN INQACC, SQLCODE='
    ///                     SQLCODE-DISPLAY
    ///                  DISPLAY 'DB2 DEADLOCK FOR ACCOUNT '
    ///                     HV-ACCOUNT-ACC-NO
    ///                  DISPLAY  'SQLSTATE=' SQLSTATE
    ///                         ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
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
    ///
    ///               WHEN 'AFCS'
    ///
    ///               WHEN 'AFCT'
    ///                  MOVE 'Y' TO WS-STORM-DRAIN
    ///                  DISPLAY 'INQACC: Check-For-Storm-Drain-VSAM: Storm '
    ///                        'Drain condition (Abend ' MY-ABEND-CODE ') '
    ///                        'has been met.'
    ///
    ///                  EXEC CICS SYNCPOINT ROLLBACK
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///                 IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
    ///       *
    ///       *            Preserve the RESP and RESP2, then set up the
    ///       *            standard ABEND info before getting the applid,
    ///       *            date/time etc. and linking to the Abend Handler
    ///       *            program.
    ///       *
    ///                    INITIALIZE ABNDINFO-REC
    ///                    MOVE EIBRESP    TO ABND-RESPCODE
    ///                    MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *            Get supplemental information
    ///       *
    ///                    EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                    END-EXEC
    ///
    ///                    MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                    MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                    PERFORM POPULATE-TIME-DATE
    ///
    ///                    MOVE WS-ORIG-DATE TO ABND-DATE
    ///                    STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                    END-STRING
    ///
    ///                    MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                    MOVE 'HROL'      TO ABND-CODE
    ///
    ///                    EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                    END-EXEC
    ///
    ///                    MOVE 0 TO ABND-SQLCODE
    ///
    ///                    STRING 'AH010 -Unable to perform SYNCPOINT ROLLBACK.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Possible integrity issue following VSAM RLS '
    ///                        DELIMITED BY SIZE,
    ///                        ' abend.' DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                    END-STRING
    ///
    ///                    EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                    END-EXEC
    ///
    ///                    DISPLAY 'INQACC: Unable to perform Syncpoint '
    ///                            'Rollback. Possible Integrity issue '
    ///                            ' following VSAM RLS abend. '
    ///                            ' RESP CODE=' WS-CICS-RESP
    ///                            ' RESP2 CODE=' WS-CICS-RESP2
    ///
    ///                    EXEC CICS ABEND
    ///                       ABCODE ('HROL')
    ///                       NODUMP
    ///                        CANCEL
    ///                    END-EXEC
    ///
    ///                 END-IF
    ///
    ///                 MOVE 'N' TO INQACC-SUCCESS
    ///
    ///                 EXEC CICS RETURN
    ///                 END-EXEC
    ///
    ///            END-EVALUATE.
    ///
    ///            IF WS-STORM-DRAIN = 'N'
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
    ///               MOVE MY-ABEND-CODE TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'AH010 -WVS-STORM-DRAIN=N'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                  COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               EXEC CICS ABEND ABCODE( MY-ABEND-CODE)
    ///               NODUMP
    ///               CANCEL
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
                let shown = self.show_code(code);
                self.cics
                    .display(&[b"DB2 DEADLOCK DETECTED IN INQACC, SQLCODE=", &shown]);
                let account = self.s.host_account_row.hv_account_acc_no();
                self.cics.display(&[b"DB2 DEADLOCK FOR ACCOUNT ", account]);
                let said = deadlock(self.cics.sqlca(), "SQLERRD");
                self.cics.display(&[&said]);
            }
            b"AFCR" | b"AFCS" | b"AFCT" => {
                self.s.ws_storm_drain.set_ws_storm_drain(b"Y");
                self.cics.display(&[
                    b"INQACC: Check-For-Storm-Drain-VSAM: Storm Drain condition (Abend ",
                    &abend,
                    b") has been met.",
                ]);
                let resp = self.cics.syncpoint(true);
                if resp != resp::NORMAL {
                    self.not_rolled_back(resp)?;
                }
                self.s.dfhcommarea.set_inqacc_success(b"N");
                self.cics.return_(None, b"")?;
                return Err(Leave::Ended);
            }
            _ => {}
        }
        // WS-STORM-DRAIN is still 'N'.
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 5] = [
            b"AH010 -WVS-STORM-DRAIN=N",
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(self.cics, &abend, (resp, resp2), 0, &text)?;
        Err(self.cics.abend_cancel(&abend).into())
    }

    /// `READ-ACCOUNT-LAST` (`src/base/cobol_src/INQACC.cbl:827-827`).
    ///
    /// ```text
    ///        READ-ACCOUNT-LAST SECTION.
    /// ```
    fn read_account_last(&mut self) -> Result<(), Leave> {
        self.ran010()
    }

    /// `RAN010` (`src/base/cobol_src/INQACC.cbl:828-831`).
    ///
    /// ```text
    ///        RAN010.
    ///
    ///             PERFORM GET-LAST-ACCOUNT-DB2.
    ///             MOVE REQUIRED-ACC-NUMBER2 TO NCS-ACC-NO-VALUE.
    /// ```
    fn ran010(&mut self) -> Result<(), Leave> {
        self.get_last_account_db2()?;
        let number = self.s.account_ky2.required_acc_number2_stored().whole();
        self.s
            .ncs_acc_no_stuff
            .set_ncs_acc_no_value(&literal(number));
        Ok(())
    }

    /// `GET-LAST-ACCOUNT-DB2` (`src/base/cobol_src/INQACC.cbl:837-837`).
    ///
    /// ```text
    ///        GET-LAST-ACCOUNT-DB2 SECTION.
    /// ```
    fn get_last_account_db2(&mut self) -> Result<(), Leave> {
        self.glad010()
    }

    /// `GLAD010` (`src/base/cobol_src/INQACC.cbl:838-981`).
    ///
    /// ```text
    ///        GLAD010.
    ///            INITIALIZE OUTPUT-DATA.
    ///            MOVE REQUIRED-ACC-NUMBER2 TO HV-ACCOUNT-ACC-NO.
    ///            MOVE REQUIRED-SORT-CODE TO HV-ACCOUNT-SORTCODE.
    ///            MOVE SORTCODE TO HV-ACCOUNT-SORTCODE.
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
    ///               FROM ACCOUNT
    ///               WHERE ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE
    ///               ORDER BY ACCOUNT_NUMBER DESC
    ///               FETCH FIRST 1 ROWS ONLY
    ///            END-EXEC.
    ///
    ///            IF SQLCODE IS NOT EQUAL TO ZERO
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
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
    ///                    ':' DELIMITED BY SIZE,
    ///                     WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                     WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HNCS'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY TO ABND-SQLCODE
    ///
    ///               STRING 'GLAD010 -ACCOUNT NCS '
    ///                    DELIMITED BY SIZE,
    ///                    NCS-ACC-NO-NAME   DELIMITED BY SIZE,
    ///                    ' CANNOT be accessed and DB2 ' DELIMITED BY SIZE,
    ///                    ' SELECT failed. SQLCODE='
    ///                    DELIMITED BY SIZE,
    ///                    SQLCODE-DISPLAY DELIMITED BY SIZE
    ///                    INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                        COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'INQACC - ACCOUNT NCS ' NCS-ACC-NO-NAME
    ///                  ' CANNOT BE ACCESSED AND DB2 SELECT FAILED. SQLCODE='
    ///                  SQLCODE-DISPLAY
    ///
    ///               EXEC CICS ABEND
    ///                        ABCODE('HNCS')
    ///                        NODUMP
    ///                        CANCEL
    ///               END-EXEC
    ///            ELSE
    ///       *
    ///       *    If we found a matching account record
    ///       *
    ///              MOVE HV-ACCOUNT-EYECATCHER TO
    ///                 ACCOUNT-EYE-CATCHER OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-CUST-NO TO
    ///                 ACCOUNT-CUST-NO OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-SORTCODE TO
    ///                 ACCOUNT-SORT-CODE OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-ACC-NO TO
    ///                 ACCOUNT-NUMBER OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-ACC-TYPE TO
    ///                 ACCOUNT-TYPE OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-INT-RATE TO
    ///                 ACCOUNT-INTEREST-RATE OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-OPENED TO DB2-DATE-REFORMAT
    ///              MOVE DB2-DATE-REF-DAY TO
    ///                 ACCOUNT-OPENED-DAY OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-MNTH TO
    ///                 ACCOUNT-OPENED-MONTH OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-YR TO
    ///                 ACCOUNT-OPENED-YEAR OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-OVERDRAFT-LIM TO
    ///                 ACCOUNT-OVERDRAFT-LIMIT OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-LAST-STMT TO DB2-DATE-REFORMAT
    ///              MOVE DB2-DATE-REF-DAY TO
    ///                 ACCOUNT-LAST-STMT-DAY OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-MNTH TO
    ///                 ACCOUNT-LAST-STMT-MONTH OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-YR TO
    ///                 ACCOUNT-LAST-STMT-YEAR OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-NEXT-STMT TO DB2-DATE-REFORMAT
    ///              MOVE DB2-DATE-REF-DAY TO
    ///                 ACCOUNT-NEXT-STMT-DAY OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-MNTH TO
    ///                 ACCOUNT-NEXT-STMT-MONTH OF OUTPUT-DATA
    ///              MOVE DB2-DATE-REF-YR TO
    ///                 ACCOUNT-NEXT-STMT-YEAR OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-AVAIL-BAL TO
    ///                 ACCOUNT-AVAILABLE-BALANCE OF OUTPUT-DATA
    ///              MOVE HV-ACCOUNT-ACTUAL-BAL TO
    ///                 ACCOUNT-ACTUAL-BALANCE OF OUTPUT-DATA
    ///
    ///            END-IF.
    /// ```
    fn glad010(&mut self) -> Result<(), Leave> {
        self.s.output_data.initialize();
        let h = &mut self.s.host_account_row;
        h.set_hv_account_acc_no(&self.s.account_ky2.required_acc_number2_stored().bytes);
        h.set_hv_account_sortcode(self.s.sortcode.as_bytes());
        let sortcode = h.hv_account_sortcode().to_vec();
        let sortcode = hosts(&sortcode, &[Type::Char(6)]);
        let code = self
            .cics
            .sql(LAST, &sortcode, &mut row(h.as_bytes_mut(), &ACCOUNT));
        if code != 0 {
            let shown = self.show_code(code);
            let name = self.s.ncs_acc_no_stuff.ncs_acc_no_name().to_vec();
            let text: [&[u8]; 5] = [
                b"GLAD010 -ACCOUNT NCS ",
                &name,
                b" CANNOT be accessed and DB2 ",
                b" SELECT failed. SQLCODE=",
                &shown,
            ];
            report(self.cics, b"HNCS", resps(self.cics), code, &text)?;
            self.cics.display(&[
                b"INQACC - ACCOUNT NCS ",
                &name,
                b" CANNOT BE ACCESSED AND DB2 SELECT FAILED. SQLCODE=",
                &shown,
            ]);
            return Err(self.cics.abend_cancel(b"HNCS").into());
        }
        self.output_row();
        Ok(())
    }
}
