//! UPDACC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/UPDACC.cbl`.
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

use cbsa::{ACCOUNT, ACCOUNT_KEY, SELECT_ACCOUNT};
use cobol_cics::{hosts, row, Host};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::{digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

const UPDATE: &str = "\
    UPDATE ACCOUNT SET ACCOUNT_TYPE = ?, ACCOUNT_INTEREST_RATE = ?, \
    ACCOUNT_OVERDRAFT_LIMIT = ? WHERE (ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?)";

/// HV-ACCOUNT-INT-RATE and HV-ACCOUNT-OVERDRAFT-LIM in HOST-ACCOUNT-ROW.
const RATE: std::ops::Range<usize> = 36..40;
const LIMIT: std::ops::Range<usize> = 50..54;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run UPDACC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<99>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"UPDACC", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/UPDACC.cbl:157`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// COMM-SUCCESS for an account not updated, and what to say of it.
    fn failed(&mut self, code: i32, on: &[u8]) -> Result<(), Leave> {
        self.s.dfhcommarea.set_comm_success(b"N");
        let shown = &mut self.s.sqlcode_display;
        shown.edit_sqlcode_display(&literal(code));
        self.cics
            .display(&[b"ERROR: UPDACC returned ", shown.as_bytes(), on]);
        Ok(())
    }

    /// DB2-DATE-REFORMAT of a date of the row: its year, month and day.
    fn date(&mut self, date: &[u8]) -> [Field; 3] {
        let d = &mut self.s.db2_date_reformat;
        d.set_db2_date_reformat(date);
        let part = |f: Result<Field, _>| f.expect("a DATE of Db2 is digits");
        [
            part(d.db2_date_ref_yr()),
            part(d.db2_date_ref_mnth()),
            part(d.db2_date_ref_day()),
        ]
    }

    /// `PREMIERE` (`src/base/cobol_src/UPDACC.cbl:158-158`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/UPDACC.cbl:159-174`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            MOVE SORTCODE TO COMM-SCODE.
    ///            MOVE SORTCODE TO DESIRED-SORT-CODE.
    ///
    ///       *
    ///       *           Update the account information
    ///       *
    ///            PERFORM UPDATE-ACCOUNT-DB2
    ///
    ///       *
    ///       *    The COMMAREA values have now been set so all we need to do
    ///       *    is finish
    ///       *
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let sortcode = self.s.sortcode.as_bytes().to_vec();
        self.s.dfhcommarea.set_comm_scode(&sortcode);
        self.s
            .desired_acc_key
            .set_desired_sort_code(&digits(&sortcode, 6));
        self.update_account_db2()?;
        self.get_me_out_of_here()
    }

    /// `UPDATE-ACCOUNT-DB2` (`src/base/cobol_src/UPDACC.cbl:180-180`).
    ///
    /// ```text
    ///        UPDATE-ACCOUNT-DB2 SECTION.
    /// ```
    fn update_account_db2(&mut self) -> Result<(), Leave> {
        self.uad010()
    }

    /// `UAD010` (`src/base/cobol_src/UPDACC.cbl:181-327`).
    ///
    /// ```text
    ///        UAD010.
    ///
    ///       *
    ///       *    Position ourself at the matching account record
    ///       *
    ///
    ///            MOVE COMM-ACCNO TO DESIRED-ACC-NO.
    ///            MOVE DESIRED-SORT-CODE TO HV-ACCOUNT-SORTCODE.
    ///            MOVE DESIRED-ACC-NO TO HV-ACCOUNT-ACC-NO.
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
    ///               WHERE  (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                       ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that the READ was successful. If not mark the return
    ///       *    field as not successful
    ///       *
    ///            IF SQLCODE NOT = 0
    ///
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///               DISPLAY 'ERROR: UPDACC returned ' SQLCODE-DISPLAY
    ///               ' on SELECT'
    ///               GO TO UAD999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the RESP CODE was OK then update the record
    ///       *
    ///       *
    ///
    ///       * During BMS processing the whole account record is
    ///       * returned in the comm area on the update. However, the same
    ///       * is NOT true if the update is coming in via the API.
    ///       *
    ///       * For example, if the API update supplies an account type
    ///       * change, and doesn't supply the other fields, the interest
    ///       * rate and the overdraft limit will come in as zeros. If
    ///       * the updater was only intending to change the account type
    ///       * from a LOAN account into an ISA, in this situation it
    ///       * would also update the overdraft limit and the interest rate
    ///       * to be zero. This may not have been the intention.
    ///       *
    ///       * To avoid this, we will put a rule into the Customer Service
    ///       * interface that on an account update you must always supply the
    ///       * account type AND the interest rate AND the overdraft limit.
    ///       * But that won't stop someone else from using the API directly
    ///       * and unintentionally setting the overdraft and interest rate
    ///       * to zeros when they update just the account type.
    ///       *
    ///       * The best that we can hope to do is to say if we receive
    ///       * an account update and the account type contains all
    ///       * spaces or it starts with a space, then we will reject that
    ///       * update as not being valid. This let's through updates
    ///       * where an account type IS supplied and the overdraft limit and
    ///       * or the interest rate are zero.
    ///       *
    ///
    ///            IF (COMM-ACC-TYPE = SPACES OR COMM-ACC-TYPE(1:1) = ' ')
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               DISPLAY 'ERROR: UPDACC has invalid account-type'
    ///               GO TO UAD999
    ///
    ///            END-IF.
    ///
    ///            MOVE COMM-ACC-TYPE  TO HV-ACCOUNT-ACC-TYPE.
    ///            MOVE COMM-OVERDRAFT TO HV-ACCOUNT-OVERDRAFT-LIM.
    ///            MOVE COMM-INT-RATE  TO HV-ACCOUNT-INT-RATE.
    ///
    ///            EXEC SQL
    ///               UPDATE ACCOUNT
    ///               SET ACCOUNT_TYPE = :HV-ACCOUNT-ACC-TYPE,
    ///                   ACCOUNT_INTEREST_RATE = :HV-ACCOUNT-INT-RATE,
    ///                   ACCOUNT_OVERDRAFT_LIMIT = :HV-ACCOUNT-OVERDRAFT-LIM
    ///               WHERE (ACCOUNT_SORTCODE = :HV-ACCOUNT-SORTCODE AND
    ///                      ACCOUNT_NUMBER = :HV-ACCOUNT-ACC-NO)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the SQLCODE was NOT OK then we need to mark it as failed
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE 'N' TO COMM-SUCCESS
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///               DISPLAY 'ERROR: UPDACC returned ' SQLCODE-DISPLAY
    ///               ' on UPDATE'
    ///               GO TO UAD999
    ///            END-IF.
    ///
    ///       *
    ///       *    If the SQLCODE was normal then we just need to set the
    ///       *    SUCCESS CODE
    ///       *
    ///            MOVE HV-ACCOUNT-EYECATCHER TO COMM-EYE.
    ///            MOVE HV-ACCOUNT-CUST-NO    TO COMM-CUSTNO.
    ///            MOVE HV-ACCOUNT-SORTCODE   TO COMM-SCODE.
    ///            MOVE HV-ACCOUNT-ACC-NO     TO COMM-ACCNO.
    ///            MOVE HV-ACCOUNT-ACC-TYPE   TO COMM-ACC-TYPE.
    ///            MOVE HV-ACCOUNT-INT-RATE   TO COMM-INT-RATE.
    ///            INITIALIZE DB2-DATE-REFORMAT.
    ///            MOVE HV-ACCOUNT-OPENED     TO DB2-DATE-REFORMAT.
    ///            MOVE DB2-DATE-REF-YR       TO COMM-OPENED-YEAR.
    ///            MOVE DB2-DATE-REF-MNTH     TO COMM-OPENED-MONTH.
    ///            MOVE DB2-DATE-REF-DAY      TO COMM-OPENED-DAY.
    ///            MOVE HV-ACCOUNT-OVERDRAFT-LIM TO COMM-OVERDRAFT.
    ///            INITIALIZE DB2-DATE-REFORMAT.
    ///            MOVE HV-ACCOUNT-LAST-STMT  TO DB2-DATE-REFORMAT.
    ///            MOVE DB2-DATE-REF-YR       TO COMM-LASTST-YEAR.
    ///            MOVE DB2-DATE-REF-MNTH     TO COMM-LASTST-MONTH.
    ///            MOVE DB2-DATE-REF-DAY      TO COMM-LASTST-DAY.
    ///            INITIALIZE DB2-DATE-REFORMAT.
    ///            MOVE HV-ACCOUNT-NEXT-STMT  TO DB2-DATE-REFORMAT.
    ///            MOVE DB2-DATE-REF-YR       TO COMM-NEXTST-YEAR.
    ///            MOVE DB2-DATE-REF-MNTH     TO COMM-NEXTST-MONTH.
    ///            MOVE DB2-DATE-REF-DAY      TO COMM-NEXTST-DAY.
    ///            MOVE HV-ACCOUNT-AVAIL-BAL  TO COMM-AVAIL-BAL.
    ///            MOVE HV-ACCOUNT-ACTUAL-BAL TO COMM-ACTUAL-BAL.
    ///
    ///            MOVE 'Y' TO COMM-SUCCESS.
    /// ```
    fn uad010(&mut self) -> Result<(), Leave> {
        let c = &self.s.dfhcommarea;
        let key = &mut self.s.desired_acc_key;
        key.move_desired_acc_no(&mut c.comm_accno_stored());
        let h = &mut self.s.host_account_row;
        h.set_hv_account_key(key.as_bytes());

        let key = h.hv_account_key().to_vec();
        let key = hosts(&key, &ACCOUNT_KEY);
        let code = self
            .cics
            .sql(SELECT_ACCOUNT, &key, &mut row(h.as_bytes_mut(), &ACCOUNT));
        if code != 0 {
            return self.failed(code, b" on SELECT");
        }
        // An update without a type is refused: the limit and the rate it has
        // would be zeros nobody meant.
        if c.comm_acc_type()[0] == b' ' {
            self.s.dfhcommarea.set_comm_success(b"N");
            self.cics
                .display(&[b"ERROR: UPDACC has invalid account-type"]);
            return Ok(());
        }
        h.set_hv_account_acc_type(c.comm_acc_type());
        h.set_hv_account_overdraft_lim(&literal(c.comm_overdraft_stored().whole()));
        let rate = c.comm_int_rate_stored().packed(4);
        h.as_bytes_mut()[RATE].copy_from_slice(&rate);

        let limit = h.as_bytes()[LIMIT].to_vec();
        let code = self.cics.sql(
            UPDATE,
            &[
                Host::char(h.hv_account_acc_type()),
                Host::decimal(&rate, 6, 2),
                Host::integer(&limit),
                Host::char(h.hv_account_sortcode()),
                Host::char(h.hv_account_acc_no()),
            ],
            &mut [],
        );
        if code != 0 {
            return self.failed(code, b" on UPDATE");
        }

        let h = self.s.host_account_row.clone();
        let [opened_y, opened_m, opened_d] = self.date(h.hv_account_opened());
        let [last_y, last_m, last_d] = self.date(h.hv_account_last_stmt());
        let [next_y, next_m, next_d] = self.date(h.hv_account_next_stmt());
        let number = |f: Result<Field, _>| f.expect("a number of the row");
        let c = &mut self.s.dfhcommarea;
        c.set_comm_eye(h.hv_account_eyecatcher());
        c.set_comm_custno(h.hv_account_cust_no());
        c.set_comm_scode(h.hv_account_sortcode());
        c.set_comm_accno(&digits(h.hv_account_acc_no(), 8));
        c.set_comm_acc_type(h.hv_account_acc_type());
        c.set_comm_int_rate(&number(h.hv_account_int_rate()));
        c.set_comm_opened_year(&opened_y);
        c.set_comm_opened_month(&opened_m);
        c.set_comm_opened_day(&opened_d);
        c.set_comm_overdraft(&number(h.hv_account_overdraft_lim()));
        c.set_comm_lastst_year(&last_y);
        c.set_comm_lastst_month(&last_m);
        c.set_comm_lastst_day(&last_d);
        c.set_comm_nextst_year(&next_y);
        c.set_comm_nextst_month(&next_m);
        c.set_comm_nextst_day(&next_d);
        c.set_comm_avail_bal(&number(h.hv_account_avail_bal()));
        c.set_comm_actual_bal(&number(h.hv_account_actual_bal()));
        c.set_comm_success(b"Y");
        Ok(())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/UPDACC.cbl:381-381`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmooh010()
    }

    /// `GMOOH010` (`src/base/cobol_src/UPDACC.cbl:382-385`).
    ///
    /// ```text
    ///        GMOOH010.
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    /// ```
    fn gmooh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }
}
