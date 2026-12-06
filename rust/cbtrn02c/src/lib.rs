//! CBTRN02C, CardDemo's daily transaction posting, ported to Rust from
//! `cbl/CBTRN02C.cbl`.
//!
//! Translated from AWS CardDemo (Copyright Amazon.com, Inc. or its
//! affiliates; Apache-2.0, see `LICENSE` and `NOTICE`). This crate is a
//! derivative work under the same licence.
//!
//! Scaffolded by `cobcrab.scaffold`: `src/generated/` holds the records,
//! storage and files (regenerated, never edited), and `tests/goldens.rs`
//! replays what the GnuCOBOL build of the original did. Each paragraph is
//! a method below with its COBOL source.
//!
//! For every daily transaction (DALYTRAN) the program looks up the card
//! (XREFFILE) and its account (ACCTFILE). A transaction with an unknown
//! card or account, over the credit limit, or after the account expired is
//! written to DALYREJS with the reason; any other is posted: its category
//! balance (TCATBALF) is created or updated, the account's balances are
//! updated, and the transaction is written to TRANFILE.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - A transaction both over the limit and after expiry is rejected with
//!   reason 103 alone: the second check overwrites the first.
//! - INITIALIZE TRAN-CAT-BAL-RECORD keeps its FILLER: a new category
//!   balance carries the last 22 bytes of the record read before it.
//! - Arithmetic truncates (no ROUNDED, no ON SIZE ERROR).
//! - A MOVE between numeric DISPLAY items copies their bytes, whatever
//!   they hold (`move_...` with `..._stored`): every one here is between
//!   identical pictures, which cobc compiles to a byte copy that never
//!   rewrites its source. Only arithmetic and comparisons read a value;
//!   on bytes libcob would have to guess at, the port stops (exit 70).
//! - RETURN-CODE is 4 when any transaction is rejected. A duplicate
//!   transaction id abends (999) after the balances were already updated.
//!
//! The arithmetic and the credit check go through the unit classes the
//! scaffold types (`generated::units`, X2). Checking against the cash
//! credit limit instead of the credit limit, a mistake that passes every
//! golden, does not compile:
//!
//! ```
//! use cbtrn02c::generated::records::account_record::AccountRecord;
//! use cbtrn02c::generated::units::AcctCurrBal;
//! use cobol_record::units::Unit;
//! fn over_limit(acct: &AccountRecord, temp: &AcctCurrBal) -> bool {
//!     acct.acct_credit_limit_unit().unwrap().compare(temp).is_lt()
//! }
//! ```
//!
//! ```compile_fail
//! use cbtrn02c::generated::records::account_record::AccountRecord;
//! use cbtrn02c::generated::units::AcctCurrBal;
//! use cobol_record::units::Unit;
//! fn over_limit(acct: &AccountRecord, temp: &AcctCurrBal) -> bool {
//!     acct.acct_cash_credit_limit_unit().unwrap().compare(temp).is_lt()
//! }
//! ```

use cobol_record::cobol_decimal::{Decimal, Field, Pic, Store, Usage};
use cobol_record::files::{IndexedFile, OpenMode, SequentialFile, Status};
use cobol_record::units::Unit;
use cobol_record::RecordError;
use generated::records::ws_counters::WsCounters;
use generated::units::AcctCurrBal;

pub mod generated;

pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The abend code 9999-ABEND-PROGRAM passes to CEE3ABD (line 710).
pub const ABEND_CODE: i32 = 999;

const fn unsigned(int_digits: u32) -> Pic {
    Pic::new(int_digits, 0, false, Usage::Display)
}

/// A numeric literal (`MOVE 100 TO ...`, `ADD 1 TO ...`).
fn literal(value: u32) -> Field {
    Field::with_value(unsigned(9), &value.to_string()).expect("fits 9 digits")
}

/// `ADD source TO target` without ON SIZE ERROR: the sum is stored with
/// its high-order digits truncated.
fn add(target: &Field, source: &Field) -> Field {
    let mut sum = target.clone();
    sum.store(&target.decimal().add(&source.decimal()), Store::TRUNCATE)
        .expect("without ON SIZE ERROR a store always succeeds");
    sum
}

/// An intermediate result in a field wide enough for every value this
/// program computes; MOVEd to its target, it is truncated as COMPUTE
/// without ROUNDED or ON SIZE ERROR truncates.
fn wide(value: &Decimal) -> Field {
    let mut field = Field::new(Pic::new(30, 8, true, Usage::Display));
    if field.store(value, Store::TRUNCATE).is_err() {
        unreachable!() // without ON SIZE ERROR a store always succeeds
    }
    field
}

/// Lines 403-405: `COMPUTE WS-TEMP-BAL = ACCT-CURR-CYC-CREDIT -
/// ACCT-CURR-CYC-DEBIT + DALYTRAN-AMT`: the exact sum, stored in
/// WS-TEMP-BAL (`S9(09)V99`) with its high-order digits truncated, and the
/// value it then holds. `proofs` states it, and the credit check after it,
/// as a Kani harness over every value the pictures hold (not run to the
/// end: the same arithmetic stops Kani in CBACT04C; X3) and checks both
/// on samples under `cargo test`.
pub fn temp_balance(
    counters: &mut WsCounters,
    credit: &AcctCurrBal,
    debit: &AcctCurrBal,
    amount: &AcctCurrBal,
) -> Result<AcctCurrBal, RecordError> {
    let mut value = AcctCurrBal(wide(&Decimal::zero()));
    // The wide field holds every value this program computes. No formatted
    // panic: Kani would explore every Debug impl (`proofs`).
    let added = value.add(credit, Store::TRUNCATE).is_ok()
        && value.subtract(debit, Store::TRUNCATE).is_ok()
        && value.add(amount, Store::TRUNCATE).is_ok();
    if !added {
        unreachable!()
    }
    counters.set_ws_temp_bal_unit(&value);
    counters.ws_temp_bal_unit()
}

/// Without ON SIZE ERROR a store always succeeds: it truncates.
const TRUNCATES: &str = "without ON SIZE ERROR a store always succeeds";

/// A numeric item's value, or a stop if its bytes are not a number libcob
/// would read the same way.
fn numeric<T>(value: Result<T, RecordError>) -> Result<T, Stop> {
    value.map_err(|e| Stop::InvalidData(e.to_string()))
}

/// How a keyed READ, WRITE or REWRITE with INVALID KEY ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyed {
    /// Status 0x: the NOT INVALID KEY branch (and the INTO move).
    Done,
    /// Status 2x: the INVALID KEY branch.
    Invalid,
    /// Anything else: neither branch; the FILE STATUS says what happened.
    Failed,
}

impl Keyed {
    fn of(status: Status) -> Self {
        match status.0[0] {
            b'0' => Keyed::Done,
            b'2' => Keyed::Invalid,
            _ => Keyed::Failed,
        }
    }
}

/// The program: its output, clock, files and storage.
pub struct Program<W: Write> {
    out: W,
    clock: Clock,
    dalytran_file: SequentialFile,
    transact_file: IndexedFile,
    xref_file: IndexedFile,
    dalyrejs_file: SequentialFile,
    account_file: IndexedFile,
    tcatbal_file: IndexedFile,
    s: Storage,
    return_code: i32,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM.
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            clock,
            dalytran_file: files::dalytran_file(&files),
            transact_file: files::transact_file(&files),
            xref_file: files::xref_file(&files),
            dalyrejs_file: files::dalyrejs_file(&files),
            account_file: files::account_file(&files),
            tcatbal_file: files::tcatbal_file(&files),
            s: Storage::new(parm),
            return_code: 0,
        }
    }

    /// The run, from the PROCEDURE DIVISION (`cbl/CBTRN02C.cbl:193`)
    /// to GOBACK or the abend; returns RETURN-CODE. Files still open at
    /// the end are closed, as libcob closes them.
    pub fn run(&mut self) -> Result<i32, Stop> {
        let result = self.start();
        self.dalytran_file.close();
        self.transact_file.close();
        self.xref_file.close();
        self.dalyrejs_file.close();
        self.account_file.close();
        self.tcatbal_file.close();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result.map(|()| self.return_code),
        }
    }

    /// The pattern of every OPEN, READ, WRITE and CLOSE check: APPL-RESULT
    /// 0 if `ok`, else 12, and on 12 the message, the status display
    /// (`MOVE status TO IO-STATUS`) and the abend.
    fn check(&mut self, ok: bool, message: &[u8], status: [u8; 2]) -> Result<(), Stop> {
        let result = if ok { 0 } else { 12 };
        self.s.appl_result.set_appl_result(&literal(result));
        if ok {
            return Ok(());
        }
        self.display(&[message])?;
        self.s.io_status.set_io_status(&status);
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    /// `MOVE 8 TO APPL-RESULT`, as each I/O paragraph starts.
    fn appl_result_8(&mut self) {
        self.s.appl_result.set_appl_result(&literal(8));
    }

    fn end_of_file(&self) -> u8 {
        self.s.end_of_file.end_of_file()[0]
    }

    fn fail_reason(&self) -> Result<Field, Stop> {
        numeric(self.s.ws_validation_trailer.ws_validation_fail_reason())
    }

    /// `MOVE reason TO WS-VALIDATION-FAIL-REASON`, `MOVE desc TO
    /// WS-VALIDATION-FAIL-REASON-DESC`.
    fn reject(&mut self, reason: u32, desc: &[u8]) {
        let trailer = &mut self.s.ws_validation_trailer;
        trailer.set_ws_validation_fail_reason(&literal(reason));
        trailer.set_ws_validation_fail_reason_desc(desc);
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    /// Statements before the first paragraph (`cbl/CBTRN02C.cbl:194-235`).
    ///
    /// ```text
    ///            DISPLAY 'START OF EXECUTION OF PROGRAM CBTRN02C'.
    ///            PERFORM 0000-DALYTRAN-OPEN.
    ///            PERFORM 0100-TRANFILE-OPEN.
    ///            PERFORM 0200-XREFFILE-OPEN.
    ///            PERFORM 0300-DALYREJS-OPEN.
    ///            PERFORM 0400-ACCTFILE-OPEN.
    ///            PERFORM 0500-TCATBALF-OPEN.
    ///
    ///            PERFORM UNTIL END-OF-FILE = 'Y'
    ///                IF  END-OF-FILE = 'N'
    ///                    PERFORM 1000-DALYTRAN-GET-NEXT
    ///                    IF  END-OF-FILE = 'N'
    ///                      ADD 1 TO WS-TRANSACTION-COUNT
    ///       *              DISPLAY DALYTRAN-RECORD
    ///                      MOVE 0 TO WS-VALIDATION-FAIL-REASON
    ///                      MOVE SPACES TO WS-VALIDATION-FAIL-REASON-DESC
    ///                      PERFORM 1500-VALIDATE-TRAN
    ///                      IF WS-VALIDATION-FAIL-REASON = 0
    ///                        PERFORM 2000-POST-TRANSACTION
    ///                      ELSE
    ///                        ADD 1 TO WS-REJECT-COUNT
    ///                        PERFORM 2500-WRITE-REJECT-REC
    ///                      END-IF
    ///                    END-IF
    ///                END-IF
    ///            END-PERFORM.
    ///
    ///            PERFORM 9000-DALYTRAN-CLOSE.
    ///            PERFORM 9100-TRANFILE-CLOSE.
    ///            PERFORM 9200-XREFFILE-CLOSE.
    ///            PERFORM 9300-DALYREJS-CLOSE.
    ///            PERFORM 9400-ACCTFILE-CLOSE.
    ///            PERFORM 9500-TCATBALF-CLOSE.
    ///            DISPLAY 'TRANSACTIONS PROCESSED :' WS-TRANSACTION-COUNT
    ///            DISPLAY 'TRANSACTIONS REJECTED  :' WS-REJECT-COUNT
    ///            IF WS-REJECT-COUNT > 0
    ///               MOVE 4 TO RETURN-CODE
    ///            END-IF
    ///            DISPLAY 'END OF EXECUTION OF PROGRAM CBTRN02C'.
    ///
    ///            GOBACK.
    ///       *---------------------------------------------------------------*
    /// ```
    fn start(&mut self) -> Result<(), Stop> {
        self.display(&[b"START OF EXECUTION OF PROGRAM CBTRN02C"])?;
        self.p0000_dalytran_open()?;
        self.p0100_tranfile_open()?;
        self.p0200_xreffile_open()?;
        self.p0300_dalyrejs_open()?;
        self.p0400_acctfile_open()?;
        self.p0500_tcatbalf_open()?;

        while self.end_of_file() != b'Y' {
            if self.end_of_file() == b'N' {
                self.p1000_dalytran_get_next()?;
                if self.end_of_file() == b'N' {
                    let counters = &mut self.s.ws_counters;
                    let count = numeric(counters.ws_transaction_count())?;
                    counters.set_ws_transaction_count(&add(&count, &literal(1)));
                    self.reject(0, b" ");
                    self.p1500_validate_tran()?;
                    if self.fail_reason()?.is_zero() {
                        self.p2000_post_transaction()?;
                    } else {
                        let counters = &mut self.s.ws_counters;
                        let count = numeric(counters.ws_reject_count())?;
                        counters.set_ws_reject_count(&add(&count, &literal(1)));
                        self.p2500_write_reject_rec()?;
                    }
                }
            }
        }

        self.p9000_dalytran_close()?;
        self.p9100_tranfile_close()?;
        self.p9200_xreffile_close()?;
        self.p9300_dalyrejs_close()?;
        self.p9400_acctfile_close()?;
        self.p9500_tcatbalf_close()?;
        let processed = numeric(self.s.ws_counters.ws_transaction_count())?;
        self.display(&[b"TRANSACTIONS PROCESSED :", &processed.to_bytes()])?;
        let rejected = numeric(self.s.ws_counters.ws_reject_count())?;
        self.display(&[b"TRANSACTIONS REJECTED  :", &rejected.to_bytes()])?;
        if !rejected.is_zero() {
            self.return_code = 4;
        }
        self.display(&[b"END OF EXECUTION OF PROGRAM CBTRN02C"])
    }

    /// `0000-DALYTRAN-OPEN` (`cbl/CBTRN02C.cbl:236-253`).
    ///
    /// ```text
    ///        0000-DALYTRAN-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT DALYTRAN-FILE
    ///            IF  DALYTRAN-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING DALYTRAN'
    ///                MOVE DALYTRAN-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0000_dalytran_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.dalytran_file.open(OpenMode::Input);
        self.s.dalytran_status.set_dalytran_status(&status.0);
        self.check(status.is_ok(), b"ERROR OPENING DALYTRAN", status.0)
    }

    /// `0100-TRANFILE-OPEN` (`cbl/CBTRN02C.cbl:254-272`).
    ///
    /// ```text
    ///        0100-TRANFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT TRANSACT-FILE
    ///            IF  TRANFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING TRANSACTION FILE'
    ///                MOVE TRANFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0100_tranfile_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.transact_file.open(OpenMode::Output);
        self.s.tranfile_status.set_tranfile_status(&status.0);
        self.check(status.is_ok(), b"ERROR OPENING TRANSACTION FILE", status.0)
    }

    /// `0200-XREFFILE-OPEN` (`cbl/CBTRN02C.cbl:273-290`).
    ///
    /// ```text
    ///        0200-XREFFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT XREF-FILE
    ///            IF  XREFFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING CROSS REF FILE'
    ///                MOVE XREFFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0200_xreffile_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.xref_file.open(OpenMode::Input);
        self.s.xreffile_status.set_xreffile_status(&status.0);
        self.check(status.is_ok(), b"ERROR OPENING CROSS REF FILE", status.0)
    }

    /// `0300-DALYREJS-OPEN` (`cbl/CBTRN02C.cbl:291-308`).
    ///
    /// ```text
    ///        0300-DALYREJS-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT DALYREJS-FILE
    ///            IF  DALYREJS-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING DALY REJECTS FILE'
    ///                MOVE DALYREJS-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0300_dalyrejs_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.dalyrejs_file.open(OpenMode::Output);
        self.s.dalyrejs_status.set_dalyrejs_status(&status.0);
        self.check(status.is_ok(), b"ERROR OPENING DALY REJECTS FILE", status.0)
    }

    /// `0400-ACCTFILE-OPEN` (`cbl/CBTRN02C.cbl:309-326`).
    ///
    /// ```text
    ///        0400-ACCTFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN I-O  ACCOUNT-FILE
    ///            IF  ACCTFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING ACCOUNT MASTER FILE'
    ///                MOVE ACCTFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0400_acctfile_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.account_file.open(OpenMode::InputOutput);
        self.s.acctfile_status.set_acctfile_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR OPENING ACCOUNT MASTER FILE",
            status.0,
        )
    }

    /// `0500-TCATBALF-OPEN` (`cbl/CBTRN02C.cbl:327-344`).
    ///
    /// ```text
    ///        0500-TCATBALF-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN I-O  TCATBAL-FILE
    ///            IF  TCATBALF-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING TRANSACTION BALANCE FILE'
    ///                MOVE TCATBALF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0500_tcatbalf_open(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.tcatbal_file.open(OpenMode::InputOutput);
        self.s.tcatbalf_status.set_tcatbalf_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR OPENING TRANSACTION BALANCE FILE",
            status.0,
        )
    }

    /// `1000-DALYTRAN-GET-NEXT` (`cbl/CBTRN02C.cbl:345-369`).
    ///
    /// ```text
    ///        1000-DALYTRAN-GET-NEXT.
    ///            READ DALYTRAN-FILE INTO DALYTRAN-RECORD.
    ///            IF  DALYTRAN-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///       *        DISPLAY DALYTRAN-RECORD
    ///            ELSE
    ///                IF  DALYTRAN-STATUS = '10'
    ///                    MOVE 16 TO APPL-RESULT
    ///                ELSE
    ///                    MOVE 12 TO APPL-RESULT
    ///                END-IF
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                IF  APPL-EOF
    ///                    MOVE 'Y' TO END-OF-FILE
    ///                ELSE
    ///                    DISPLAY 'ERROR READING DALYTRAN FILE'
    ///                    MOVE DALYTRAN-STATUS TO IO-STATUS
    ///                    PERFORM 9910-DISPLAY-IO-STATUS
    ///                    PERFORM 9999-ABEND-PROGRAM
    ///                END-IF
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p1000_dalytran_get_next(&mut self) -> Result<(), Stop> {
        let status = self
            .dalytran_file
            .read_next(self.s.fd_tran_record.as_bytes_mut());
        self.s.dalytran_status.set_dalytran_status(&status.0);
        if status.is_ok() {
            let record = self.s.fd_tran_record.as_bytes();
            self.s.dalytran_record.set_dalytran_record(record);
        }
        let result = match status {
            Status::OK => 0,
            Status::AT_END => 16,
            _ => 12,
        };
        self.s.appl_result.set_appl_result(&literal(result));
        match result {
            0 => Ok(()),
            16 => {
                self.s.end_of_file.set_end_of_file(b"Y");
                Ok(())
            }
            _ => {
                self.display(&[b"ERROR READING DALYTRAN FILE"])?;
                self.s.io_status.set_io_status(&status.0);
                self.p9910_display_io_status()?;
                self.p9999_abend_program()
            }
        }
    }

    /// `1500-VALIDATE-TRAN` (`cbl/CBTRN02C.cbl:370-378`).
    ///
    /// ```text
    ///        1500-VALIDATE-TRAN.
    ///            PERFORM 1500-A-LOOKUP-XREF.
    ///            IF WS-VALIDATION-FAIL-REASON = 0
    ///               PERFORM 1500-B-LOOKUP-ACCT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///       * ADD MORE VALIDATIONS HERE
    ///            EXIT.
    /// ```
    fn p1500_validate_tran(&mut self) -> Result<(), Stop> {
        self.p1500_a_lookup_xref()?;
        if self.fail_reason()?.is_zero() {
            self.p1500_b_lookup_acct()?;
        }
        Ok(())
    }

    /// `1500-A-LOOKUP-XREF` (`cbl/CBTRN02C.cbl:380-392`).
    ///
    /// ```text
    ///        1500-A-LOOKUP-XREF.
    ///       *    DISPLAY 'CARD NUMBER: ' DALYTRAN-CARD-NUM
    ///            MOVE DALYTRAN-CARD-NUM TO FD-XREF-CARD-NUM
    ///            READ XREF-FILE INTO CARD-XREF-RECORD
    ///               INVALID KEY
    ///                 MOVE 100 TO WS-VALIDATION-FAIL-REASON
    ///                 MOVE 'INVALID CARD NUMBER FOUND'
    ///                   TO WS-VALIDATION-FAIL-REASON-DESC
    ///               NOT INVALID KEY
    ///       *           DISPLAY 'ACCOUNT RECORD FOUND'
    ///                   CONTINUE
    ///            END-READ
    ///            EXIT.
    /// ```
    fn p1500_a_lookup_xref(&mut self) -> Result<(), Stop> {
        let card = self.s.dalytran_record.dalytran_card_num();
        self.s.fd_xreffile_rec.set_fd_xref_card_num(card);
        let status = self.xref_file.read(self.s.fd_xreffile_rec.as_bytes_mut());
        self.s.xreffile_status.set_xreffile_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_xreffile_rec.as_bytes();
                self.s.card_xref_record.set_card_xref_record(record);
            }
            Keyed::Invalid => self.reject(100, b"INVALID CARD NUMBER FOUND"),
            Keyed::Failed => {}
        }
        Ok(())
    }

    /// `1500-B-LOOKUP-ACCT` (`cbl/CBTRN02C.cbl:393-423`).
    ///
    /// ```text
    ///        1500-B-LOOKUP-ACCT.
    ///            MOVE XREF-ACCT-ID TO FD-ACCT-ID
    ///            READ ACCOUNT-FILE INTO ACCOUNT-RECORD
    ///               INVALID KEY
    ///                 MOVE 101 TO WS-VALIDATION-FAIL-REASON
    ///                 MOVE 'ACCOUNT RECORD NOT FOUND'
    ///                   TO WS-VALIDATION-FAIL-REASON-DESC
    ///               NOT INVALID KEY
    ///       *         DISPLAY 'ACCT-CREDIT-LIMIT:' ACCT-CREDIT-LIMIT
    ///       *         DISPLAY 'TRAN-AMT         :' DALYTRAN-AMT
    ///                 COMPUTE WS-TEMP-BAL = ACCT-CURR-CYC-CREDIT
    ///                                     - ACCT-CURR-CYC-DEBIT
    ///                                     + DALYTRAN-AMT
    ///
    ///                 IF ACCT-CREDIT-LIMIT >= WS-TEMP-BAL
    ///                   CONTINUE
    ///                 ELSE
    ///                   MOVE 102 TO WS-VALIDATION-FAIL-REASON
    ///                   MOVE 'OVERLIMIT TRANSACTION'
    ///                     TO WS-VALIDATION-FAIL-REASON-DESC
    ///                 END-IF
    ///                 IF ACCT-EXPIRAION-DATE >= DALYTRAN-ORIG-TS (1:10)
    ///                   CONTINUE
    ///                 ELSE
    ///                   MOVE 103 TO WS-VALIDATION-FAIL-REASON
    ///                   MOVE 'TRANSACTION RECEIVED AFTER ACCT EXPIRATION'
    ///                     TO WS-VALIDATION-FAIL-REASON-DESC
    ///                 END-IF
    ///            END-READ
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1500_b_lookup_acct(&mut self) -> Result<(), Stop> {
        let mut account = self.s.card_xref_record.xref_acct_id_stored();
        self.s.fd_acctfile_rec.move_fd_acct_id(&mut account);
        let status = self
            .account_file
            .read(self.s.fd_acctfile_rec.as_bytes_mut());
        self.s.acctfile_status.set_acctfile_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_acctfile_rec.as_bytes();
                self.s.account_record.set_account_record(record);
                let acct = &self.s.account_record;
                let credit = numeric(acct.acct_curr_cyc_credit_unit())?;
                let debit = numeric(acct.acct_curr_cyc_debit_unit())?;
                let amount = numeric(self.s.dalytran_record.dalytran_amt_unit())?;
                let counters = &mut self.s.ws_counters;
                let temp = numeric(temp_balance(counters, &credit, &debit, &amount))?;
                let limit = numeric(self.s.account_record.acct_credit_limit_unit())?;
                if limit.compare(&temp).is_lt() {
                    self.reject(102, b"OVERLIMIT TRANSACTION");
                }
                let expiry = self.s.account_record.acct_expiraion_date();
                let origin = &self.s.dalytran_record.dalytran_orig_ts()[..10];
                if expiry < origin {
                    self.reject(103, b"TRANSACTION RECEIVED AFTER ACCT EXPIRATION");
                }
            }
            Keyed::Invalid => self.reject(101, b"ACCOUNT RECORD NOT FOUND"),
            Keyed::Failed => {}
        }
        Ok(())
    }

    /// `2000-POST-TRANSACTION` (`cbl/CBTRN02C.cbl:424-444`).
    ///
    /// ```text
    ///        2000-POST-TRANSACTION.
    ///            MOVE  DALYTRAN-ID            TO    TRAN-ID
    ///            MOVE  DALYTRAN-TYPE-CD       TO    TRAN-TYPE-CD
    ///            MOVE  DALYTRAN-CAT-CD        TO    TRAN-CAT-CD
    ///            MOVE  DALYTRAN-SOURCE        TO    TRAN-SOURCE
    ///            MOVE  DALYTRAN-DESC          TO    TRAN-DESC
    ///            MOVE  DALYTRAN-AMT           TO    TRAN-AMT
    ///            MOVE  DALYTRAN-MERCHANT-ID   TO    TRAN-MERCHANT-ID
    ///            MOVE  DALYTRAN-MERCHANT-NAME TO    TRAN-MERCHANT-NAME
    ///            MOVE  DALYTRAN-MERCHANT-CITY TO    TRAN-MERCHANT-CITY
    ///            MOVE  DALYTRAN-MERCHANT-ZIP  TO    TRAN-MERCHANT-ZIP
    ///            MOVE  DALYTRAN-CARD-NUM      TO    TRAN-CARD-NUM
    ///            MOVE  DALYTRAN-ORIG-TS       TO    TRAN-ORIG-TS
    ///            PERFORM Z-GET-DB2-FORMAT-TIMESTAMP
    ///            MOVE  DB2-FORMAT-TS          TO    TRAN-PROC-TS
    ///
    ///            PERFORM 2700-UPDATE-TCATBAL
    ///            PERFORM 2800-UPDATE-ACCOUNT-REC
    ///            PERFORM 2900-WRITE-TRANSACTION-FILE
    ///
    ///            EXIT.
    /// ```
    fn p2000_post_transaction(&mut self) -> Result<(), Stop> {
        let daily = &self.s.dalytran_record;
        let tran = &mut self.s.tran_record;
        tran.set_tran_id(daily.dalytran_id());
        tran.set_tran_type_cd(daily.dalytran_type_cd());
        tran.move_tran_cat_cd(&mut daily.dalytran_cat_cd_stored());
        tran.set_tran_source(daily.dalytran_source());
        tran.set_tran_desc(daily.dalytran_desc());
        tran.move_tran_amt(&mut daily.dalytran_amt_stored());
        tran.move_tran_merchant_id(&mut daily.dalytran_merchant_id_stored());
        tran.set_tran_merchant_name(daily.dalytran_merchant_name());
        tran.set_tran_merchant_city(daily.dalytran_merchant_city());
        tran.set_tran_merchant_zip(daily.dalytran_merchant_zip());
        tran.set_tran_card_num(daily.dalytran_card_num());
        tran.set_tran_orig_ts(daily.dalytran_orig_ts());
        self.z_get_db2_format_timestamp()?;
        let stamp = self.s.db2_format_ts.db2_format_ts();
        self.s.tran_record.set_tran_proc_ts(stamp);

        self.p2700_update_tcatbal()?;
        self.p2800_update_account_rec()?;
        self.p2900_write_transaction_file()
    }

    /// `2500-WRITE-REJECT-REC` (`cbl/CBTRN02C.cbl:446-466`).
    ///
    /// ```text
    ///        2500-WRITE-REJECT-REC.
    ///            MOVE DALYTRAN-RECORD TO REJECT-TRAN-DATA
    ///            MOVE WS-VALIDATION-TRAILER TO VALIDATION-TRAILER
    ///       *     DISPLAY '***' REJECT-RECORD
    ///            MOVE 8 TO APPL-RESULT
    ///            WRITE FD-REJS-RECORD FROM REJECT-RECORD
    ///            IF DALYREJS-STATUS = '00'
    ///                MOVE 0 TO  APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR WRITING TO REJECTS FILE'
    ///                MOVE DALYREJS-STATUS  TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2500_write_reject_rec(&mut self) -> Result<(), Stop> {
        let data = self.s.dalytran_record.as_bytes();
        self.s.reject_record.set_reject_tran_data(data);
        let trailer = self.s.ws_validation_trailer.as_bytes();
        self.s.reject_record.set_validation_trailer(trailer);
        self.appl_result_8();
        let record = self.s.reject_record.as_bytes();
        self.s.fd_rejs_record.set_fd_rejs_record(record);
        let status = self.dalyrejs_file.write(self.s.fd_rejs_record.as_bytes());
        self.s.dalyrejs_status.set_dalyrejs_status(&status.0);
        self.check(status.is_ok(), b"ERROR WRITING TO REJECTS FILE", status.0)
    }

    /// `2700-UPDATE-TCATBAL` (`cbl/CBTRN02C.cbl:467-502`).
    ///
    /// ```text
    ///        2700-UPDATE-TCATBAL.
    ///       * Update the balances in transaction balance file.
    ///            MOVE XREF-ACCT-ID TO FD-TRANCAT-ACCT-ID
    ///            MOVE DALYTRAN-TYPE-CD TO FD-TRANCAT-TYPE-CD
    ///            MOVE DALYTRAN-CAT-CD TO FD-TRANCAT-CD
    ///
    ///            MOVE 'N' TO WS-CREATE-TRANCAT-REC
    ///            READ TCATBAL-FILE INTO TRAN-CAT-BAL-RECORD
    ///               INVALID KEY
    ///                 DISPLAY 'TCATBAL record not found for key : '
    ///                    FD-TRAN-CAT-KEY '.. Creating.'
    ///                 MOVE 'Y' TO WS-CREATE-TRANCAT-REC
    ///            END-READ.
    ///
    ///            IF  TCATBALF-STATUS = '00'  OR '23'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR READING TRANSACTION BALANCE FILE'
    ///                MOVE TCATBALF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///
    ///            IF WS-CREATE-TRANCAT-REC = 'Y'
    ///               PERFORM 2700-A-CREATE-TCATBAL-REC
    ///            ELSE
    ///               PERFORM 2700-B-UPDATE-TCATBAL-REC
    ///            END-IF
    ///
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2700_update_tcatbal(&mut self) -> Result<(), Stop> {
        let daily = &self.s.dalytran_record;
        let fd = &mut self.s.fd_tran_cat_bal_record;
        fd.move_fd_trancat_acct_id(&mut self.s.card_xref_record.xref_acct_id_stored());
        fd.set_fd_trancat_type_cd(daily.dalytran_type_cd());
        fd.move_fd_trancat_cd(&mut daily.dalytran_cat_cd_stored());

        self.s.ws_flags.set_ws_create_trancat_rec(b"N");
        let status = self
            .tcatbal_file
            .read(self.s.fd_tran_cat_bal_record.as_bytes_mut());
        self.s.tcatbalf_status.set_tcatbalf_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_tran_cat_bal_record.as_bytes();
                self.s.tran_cat_bal_record.set_tran_cat_bal_record(record);
            }
            Keyed::Invalid => {
                let key = self.s.fd_tran_cat_bal_record.fd_tran_cat_key().to_vec();
                self.display(&[
                    b"TCATBAL record not found for key : ",
                    &key,
                    b".. Creating.",
                ])?;
                self.s.ws_flags.set_ws_create_trancat_rec(b"Y");
            }
            Keyed::Failed => {}
        }

        let ok = status == Status::OK || status == Status::NOT_FOUND;
        self.check(ok, b"ERROR READING TRANSACTION BALANCE FILE", status.0)?;

        if self.s.ws_flags.ws_create_trancat_rec() == b"Y" {
            self.p2700_a_create_tcatbal_rec()
        } else {
            self.p2700_b_update_tcatbal_rec()
        }
    }

    /// `2700-A-CREATE-TCATBAL-REC` (`cbl/CBTRN02C.cbl:503-525`).
    ///
    /// ```text
    ///        2700-A-CREATE-TCATBAL-REC.
    ///            INITIALIZE TRAN-CAT-BAL-RECORD
    ///            MOVE XREF-ACCT-ID TO TRANCAT-ACCT-ID
    ///            MOVE DALYTRAN-TYPE-CD TO TRANCAT-TYPE-CD
    ///            MOVE DALYTRAN-CAT-CD TO TRANCAT-CD
    ///            ADD DALYTRAN-AMT TO TRAN-CAT-BAL
    ///
    ///            WRITE FD-TRAN-CAT-BAL-RECORD FROM TRAN-CAT-BAL-RECORD
    ///
    ///            IF  TCATBALF-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR WRITING TRANSACTION BALANCE FILE'
    ///                MOVE TCATBALF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2700_a_create_tcatbal_rec(&mut self) -> Result<(), Stop> {
        let daily = &self.s.dalytran_record;
        let balance = &mut self.s.tran_cat_bal_record;
        balance.initialize();
        balance.move_trancat_acct_id(&mut self.s.card_xref_record.xref_acct_id_stored());
        balance.set_trancat_type_cd(daily.dalytran_type_cd());
        balance.move_trancat_cd(&mut daily.dalytran_cat_cd_stored());
        let amount = numeric(daily.dalytran_amt_unit())?;
        let mut total = numeric(balance.tran_cat_bal_unit())?;
        total.add(&amount, Store::TRUNCATE).expect(TRUNCATES);
        balance.set_tran_cat_bal_unit(&total);

        let record = self.s.tran_cat_bal_record.as_bytes();
        self.s
            .fd_tran_cat_bal_record
            .set_fd_tran_cat_bal_record(record);
        let status = self
            .tcatbal_file
            .write(self.s.fd_tran_cat_bal_record.as_bytes());
        self.s.tcatbalf_status.set_tcatbalf_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR WRITING TRANSACTION BALANCE FILE",
            status.0,
        )
    }

    /// `2700-B-UPDATE-TCATBAL-REC` (`cbl/CBTRN02C.cbl:526-544`).
    ///
    /// ```text
    ///        2700-B-UPDATE-TCATBAL-REC.
    ///            ADD DALYTRAN-AMT TO TRAN-CAT-BAL
    ///            REWRITE FD-TRAN-CAT-BAL-RECORD FROM TRAN-CAT-BAL-RECORD
    ///
    ///            IF  TCATBALF-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR REWRITING TRANSACTION BALANCE FILE'
    ///                MOVE TCATBALF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2700_b_update_tcatbal_rec(&mut self) -> Result<(), Stop> {
        let amount = numeric(self.s.dalytran_record.dalytran_amt_unit())?;
        let balance = &mut self.s.tran_cat_bal_record;
        let mut total = numeric(balance.tran_cat_bal_unit())?;
        total.add(&amount, Store::TRUNCATE).expect(TRUNCATES);
        balance.set_tran_cat_bal_unit(&total);
        let record = self.s.tran_cat_bal_record.as_bytes();
        self.s
            .fd_tran_cat_bal_record
            .set_fd_tran_cat_bal_record(record);
        let status = self
            .tcatbal_file
            .rewrite(self.s.fd_tran_cat_bal_record.as_bytes());
        self.s.tcatbalf_status.set_tcatbalf_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR REWRITING TRANSACTION BALANCE FILE",
            status.0,
        )
    }

    /// `2800-UPDATE-ACCOUNT-REC` (`cbl/CBTRN02C.cbl:545-561`).
    ///
    /// ```text
    ///        2800-UPDATE-ACCOUNT-REC.
    ///       * Update the balances in account record to reflect posted trans.
    ///            ADD DALYTRAN-AMT  TO ACCT-CURR-BAL
    ///            IF DALYTRAN-AMT >= 0
    ///               ADD DALYTRAN-AMT TO ACCT-CURR-CYC-CREDIT
    ///            ELSE
    ///               ADD DALYTRAN-AMT TO ACCT-CURR-CYC-DEBIT
    ///            END-IF
    ///
    ///            REWRITE FD-ACCTFILE-REC FROM  ACCOUNT-RECORD
    ///               INVALID KEY
    ///                 MOVE 109 TO WS-VALIDATION-FAIL-REASON
    ///                 MOVE 'ACCOUNT RECORD NOT FOUND'
    ///                   TO WS-VALIDATION-FAIL-REASON-DESC
    ///            END-REWRITE.
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2800_update_account_rec(&mut self) -> Result<(), Stop> {
        let amount = numeric(self.s.dalytran_record.dalytran_amt_unit())?;
        let acct = &mut self.s.account_record;
        let mut balance = numeric(acct.acct_curr_bal_unit())?;
        balance.add(&amount, Store::TRUNCATE).expect(TRUNCATES);
        acct.set_acct_curr_bal_unit(&balance);
        if amount.0.is_zero() || !amount.0.is_negative() {
            let mut credit = numeric(acct.acct_curr_cyc_credit_unit())?;
            credit.add(&amount, Store::TRUNCATE).expect(TRUNCATES);
            acct.set_acct_curr_cyc_credit_unit(&credit);
        } else {
            let mut debit = numeric(acct.acct_curr_cyc_debit_unit())?;
            debit.add(&amount, Store::TRUNCATE).expect(TRUNCATES);
            acct.set_acct_curr_cyc_debit_unit(&debit);
        }

        let record = self.s.account_record.as_bytes();
        self.s.fd_acctfile_rec.set_fd_acctfile_rec(record);
        let status = self.account_file.rewrite(self.s.fd_acctfile_rec.as_bytes());
        self.s.acctfile_status.set_acctfile_status(&status.0);
        if Keyed::of(status) == Keyed::Invalid {
            self.reject(109, b"ACCOUNT RECORD NOT FOUND");
        }
        Ok(())
    }

    /// `2900-WRITE-TRANSACTION-FILE` (`cbl/CBTRN02C.cbl:562-581`).
    ///
    /// ```text
    ///        2900-WRITE-TRANSACTION-FILE.
    ///            MOVE 8 TO  APPL-RESULT.
    ///            WRITE FD-TRANFILE-REC FROM TRAN-RECORD
    ///
    ///            IF  TRANFILE-STATUS = '00'
    ///                MOVE 0 TO  APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR WRITING TO TRANSACTION FILE'
    ///                MOVE TRANFILE-STATUS  TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p2900_write_transaction_file(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let record = self.s.tran_record.as_bytes();
        self.s.fd_tranfile_rec.set_fd_tranfile_rec(record);
        let status = self.transact_file.write(self.s.fd_tranfile_rec.as_bytes());
        self.s.tranfile_status.set_tranfile_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR WRITING TO TRANSACTION FILE",
            status.0,
        )
    }

    /// `9000-DALYTRAN-CLOSE` (`cbl/CBTRN02C.cbl:582-599`).
    ///
    /// ```text
    ///        9000-DALYTRAN-CLOSE.
    ///            MOVE 8 TO  APPL-RESULT.
    ///            CLOSE DALYTRAN-FILE
    ///            IF  DALYTRAN-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING DALYTRAN FILE'
    ///                MOVE DALYTRAN-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9000_dalytran_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.dalytran_file.close();
        self.s.dalytran_status.set_dalytran_status(&status.0);
        self.check(status.is_ok(), b"ERROR CLOSING DALYTRAN FILE", status.0)
    }

    /// `9100-TRANFILE-CLOSE` (`cbl/CBTRN02C.cbl:600-618`).
    ///
    /// ```text
    ///        9100-TRANFILE-CLOSE.
    ///            MOVE 8 TO  APPL-RESULT.
    ///            CLOSE TRANSACT-FILE
    ///            IF  TRANFILE-STATUS = '00'
    ///                MOVE 0 TO  APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING TRANSACTION FILE'
    ///                MOVE TRANFILE-STATUS  TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9100_tranfile_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.transact_file.close();
        self.s.tranfile_status.set_tranfile_status(&status.0);
        self.check(status.is_ok(), b"ERROR CLOSING TRANSACTION FILE", status.0)
    }

    /// `9200-XREFFILE-CLOSE` (`cbl/CBTRN02C.cbl:619-636`).
    ///
    /// ```text
    ///        9200-XREFFILE-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE XREF-FILE
    ///            IF  XREFFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING CROSS REF FILE'
    ///                MOVE XREFFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9200_xreffile_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.xref_file.close();
        self.s.xreffile_status.set_xreffile_status(&status.0);
        self.check(status.is_ok(), b"ERROR CLOSING CROSS REF FILE", status.0)
    }

    /// `9300-DALYREJS-CLOSE` (`cbl/CBTRN02C.cbl:637-654`).
    ///
    /// ```text
    ///        9300-DALYREJS-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE DALYREJS-FILE
    ///            IF  DALYREJS-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING DAILY REJECTS FILE'
    ///                MOVE XREFFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9300_dalyrejs_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.dalyrejs_file.close();
        self.s.dalyrejs_status.set_dalyrejs_status(&status.0);
        // The original moves XREFFILE-STATUS, not DALYREJS-STATUS, to
        // IO-STATUS here (line 649).
        let shown: [u8; 2] = self
            .s
            .xreffile_status
            .as_bytes()
            .try_into()
            .expect("2 bytes");
        self.check(status.is_ok(), b"ERROR CLOSING DAILY REJECTS FILE", shown)
    }

    /// `9400-ACCTFILE-CLOSE` (`cbl/CBTRN02C.cbl:655-673`).
    ///
    /// ```text
    ///        9400-ACCTFILE-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE ACCOUNT-FILE
    ///            IF  ACCTFILE-STATUS  = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING ACCOUNT FILE'
    ///                MOVE ACCTFILE-STATUS  TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9400_acctfile_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.account_file.close();
        self.s.acctfile_status.set_acctfile_status(&status.0);
        self.check(status.is_ok(), b"ERROR CLOSING ACCOUNT FILE", status.0)
    }

    /// `9500-TCATBALF-CLOSE` (`cbl/CBTRN02C.cbl:674-690`).
    ///
    /// ```text
    ///        9500-TCATBALF-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE TCATBAL-FILE
    ///            IF  TCATBALF-STATUS  = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING TRANSACTION BALANCE FILE'
    ///                MOVE TCATBALF-STATUS  TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p9500_tcatbalf_close(&mut self) -> Result<(), Stop> {
        self.appl_result_8();
        let status = self.tcatbal_file.close();
        self.s.tcatbalf_status.set_tcatbalf_status(&status.0);
        self.check(
            status.is_ok(),
            b"ERROR CLOSING TRANSACTION BALANCE FILE",
            status.0,
        )
    }

    /// `Z-GET-DB2-FORMAT-TIMESTAMP` (`cbl/CBTRN02C.cbl:692-705`).
    ///
    /// ```text
    ///        Z-GET-DB2-FORMAT-TIMESTAMP.
    ///            MOVE FUNCTION CURRENT-DATE TO COBOL-TS
    ///            MOVE COB-YYYY TO DB2-YYYY
    ///            MOVE COB-MM   TO DB2-MM
    ///            MOVE COB-DD   TO DB2-DD
    ///            MOVE COB-HH   TO DB2-HH
    ///            MOVE COB-MIN  TO DB2-MIN
    ///            MOVE COB-SS   TO DB2-SS
    ///            MOVE COB-MIL  TO DB2-MIL
    ///            MOVE '0000'   TO DB2-REST
    ///            MOVE '-' TO DB2-STREEP-1 DB2-STREEP-2 DB2-STREEP-3
    ///            MOVE '.' TO DB2-DOT-1 DB2-DOT-2 DB2-DOT-3
    ///       *    DISPLAY 'DB2-TIMESTAMP = ' DB2-FORMAT-TS
    ///            EXIT.
    /// ```
    fn z_get_db2_format_timestamp(&mut self) -> Result<(), Stop> {
        self.s.cobol_ts.set_cobol_ts(&self.clock.now());
        let cob = &self.s.cobol_ts;
        let mut db2 = self.s.filler_160();
        db2.set_db2_yyyy(cob.cob_yyyy());
        db2.set_db2_mm(cob.cob_mm());
        db2.set_db2_dd(cob.cob_dd());
        db2.set_db2_hh(cob.cob_hh());
        db2.set_db2_min(cob.cob_min());
        db2.set_db2_ss(cob.cob_ss());
        // An alphanumeric MOVE to PIC 9(02): CURRENT-DATE's digits.
        db2.set_db2_mil(&numeric(
            Field::from_bytes(unsigned(2), cob.cob_mil())
                .map_err(|e| RecordError::Field("COB-MIL".into(), e)),
        )?);
        db2.set_db2_rest(b"0000");
        db2.set_db2_streep_1(b"-");
        db2.set_db2_streep_2(b"-");
        db2.set_db2_streep_3(b"-");
        db2.set_db2_dot_1(b".");
        db2.set_db2_dot_2(b".");
        db2.set_db2_dot_3(b".");
        self.s.set_filler_160(&db2);
        Ok(())
    }

    /// `9999-ABEND-PROGRAM` (`cbl/CBTRN02C.cbl:707-713`).
    ///
    /// ```text
    ///        9999-ABEND-PROGRAM.
    ///            DISPLAY 'ABENDING PROGRAM'
    ///            MOVE 0 TO TIMING
    ///            MOVE 999 TO ABCODE
    ///            CALL 'CEE3ABD' USING ABCODE, TIMING.
    ///
    ///       *****************************************************************
    /// ```
    fn p9999_abend_program(&mut self) -> Result<(), Stop> {
        self.display(&[b"ABENDING PROGRAM"])?;
        self.s.timing.set_timing(&literal(0));
        self.s.abcode.set_abcode(&literal(ABEND_CODE as u32));
        Err(Stop::Abend(ABEND_CODE))
    }

    /// `9910-DISPLAY-IO-STATUS` (`cbl/CBTRN02C.cbl:714-731`).
    ///
    /// ```text
    ///        9910-DISPLAY-IO-STATUS.
    ///            IF  IO-STATUS NOT NUMERIC
    ///            OR  IO-STAT1 = '9'
    ///                MOVE IO-STAT1 TO IO-STATUS-04(1:1)
    ///                MOVE 0        TO TWO-BYTES-BINARY
    ///                MOVE IO-STAT2 TO TWO-BYTES-RIGHT
    ///                MOVE TWO-BYTES-BINARY TO IO-STATUS-0403
    ///                DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04
    ///            ELSE
    ///                MOVE '0000' TO IO-STATUS-04
    ///                MOVE IO-STATUS TO IO-STATUS-04(3:2)
    ///                DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04
    ///            END-IF
    ///            EXIT.
    ///
    ///       *
    ///       * Ver: CardDemo_v2.0-25-gdb72e6b-235 Date: 2025-04-29 11:01:29 CDT
    ///       *
    /// ```
    fn p9910_display_io_status(&mut self) -> Result<(), Stop> {
        let io = self.s.io_status.as_bytes().to_vec();
        if !io.iter().all(u8::is_ascii_digit) || io[0] == b'9' {
            self.s.io_status_04.as_bytes_mut()[0] = io[0];
            self.s.two_bytes_binary.set_two_bytes_binary(&literal(0));
            let mut alpha = self.s.two_bytes_alpha();
            alpha.set_two_bytes_right(&io[1..]);
            self.s.set_two_bytes_alpha(&alpha);
            let binary = numeric(self.s.two_bytes_binary.two_bytes_binary())?;
            self.s.io_status_04.set_io_status_0403(&binary);
        } else {
            self.s.io_status_04.set_io_status_04(b"0000");
            self.s.io_status_04.as_bytes_mut()[2..].copy_from_slice(&io);
        }
        let shown = self.s.io_status_04.as_bytes().to_vec();
        self.display(&[b"FILE STATUS IS: NNNN", &shown])
    }
}

#[cfg(any(kani, test))]
mod proofs;
