//! CBACT01C, CardDemo's account file extract, ported to Rust from
//! `cbl/CBACT01C.cbl`.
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
//! The program reads the account file (ACCTFILE, a KSDS) in key order,
//! DISPLAYs each account, and writes it three ways: a fixed record with
//! the reissue date reformatted by the assembler routine COBDATFT
//! (OUTFILE), an array record (ARRYFILE), and two variable-length records
//! of 12 and 39 bytes (VBRCFILE). What it does as written, defects
//! included:
//!
//! - OUT-ACCT-CURR-CYC-DEBIT is set (to 2525.00) only when the account's
//!   cycle debit is zero; otherwise it keeps what the record area held,
//!   the previous account's value or, for the first, the area's start.
//! - OUTFILE, ARRYFILE and VBRCFILE are never closed; libcob closes them
//!   at the end of the run, as `run` does.
//! - COBDATFT is CALLed with input and output type '2', so it copies
//!   positions 1-4, 6-7 and 9-10 of the reissue date (YYYY-MM-DD to
//!   YYYYMMDD), whatever they hold.

use cobol_record::cobol_decimal::{Field, Pic, Usage};
use cobol_record::files::{IndexedFile, OpenMode, SequentialFile, Status};
use cobol_record::runtime::CallLog;
use cobol_record::RecordError;

pub mod generated;

pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// ABCODE, the code 9999-ABEND-PROGRAM passes CEE3ABD.
pub const ABEND_CODE: i32 = 999;

/// An unsigned integer literal, as a MOVE source.
fn literal(value: u32) -> Field {
    Field::with_value(Pic::new(9, 0, false, Usage::Display), &value.to_string())
        .expect("fits 9 digits")
}

/// A numeric literal with two decimals (`2525.00`, `-1025.00`).
fn amount(text: &str) -> Field {
    Field::with_value(Pic::new(4, 2, true, Usage::Display), text).expect("fits S9(4)V99")
}

/// A numeric item's value; bytes that are not a number stop the port (the
/// gate reports the run) where libcob would have to guess.
fn numeric(value: Result<Field, RecordError>) -> Result<Field, Stop> {
    value.map_err(|e| Stop::InvalidData(e.to_string()))
}

/// CODATECN-REC (`cpy/CODATECN.cpy:17`), raw in the storage: where its
/// items lie.
mod codatecn {
    use std::ops::Range;
    pub const TYPE: usize = 0;
    pub const INP_DATE: Range<usize> = 1..21;
    pub const OUTTYPE: usize = 21;
    pub const OUT_DATE: Range<usize> = 22..42;
    pub const ERROR_MSG: Range<usize> = 42..80;
}

/// The program: its output, files and storage.
pub struct Program<W: Write> {
    out: W,
    acctfile_file: IndexedFile,
    out_file: SequentialFile,
    arry_file: SequentialFile,
    vbrc_file: SequentialFile,
    calls: CallLog,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM (CBACT01C takes none).
    pub fn new(parm: &[u8], _clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            acctfile_file: files::acctfile_file(&files),
            out_file: files::out_file(&files),
            arry_file: files::arry_file(&files),
            vbrc_file: files::vbrc_file(&files),
            calls: CallLog::new(files.calls.clone()),
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`cbl/CBACT01C.cbl:140`) to
    /// GOBACK. libcob closes the files left open at the end of the run,
    /// after GOBACK or the abend alike; so does this.
    pub fn run(&mut self) -> Result<(), Stop> {
        let result = self.start();
        self.acctfile_file.close();
        self.out_file.close();
        self.arry_file.close();
        self.vbrc_file.close();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result,
        }
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    fn end_of_file(&self) -> u8 {
        self.s.end_of_file.end_of_file()[0]
    }

    fn set_appl_result(&mut self, value: u32) {
        self.s.appl_result.set_appl_result(&literal(value));
    }

    /// The tail every OPEN shares: APPL-RESULT 0 or 12, and on 12 the
    /// message, the status and the abend.
    fn opened(&mut self, status: Status, message: &[u8], shown: bool) -> Result<(), Stop> {
        let ok = status == Status::OK;
        self.set_appl_result(if ok { 0 } else { 12 });
        if ok {
            return Ok(());
        }
        if shown {
            self.display(&[message, &status.0])?;
        } else {
            self.display(&[message])?;
        }
        self.s.io_status.set_io_status(&status.0);
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    /// The check after every WRITE: a status but `00` or `10` shows it
    /// and abends.
    fn written(&mut self, status: Status) -> Result<(), Stop> {
        if status == Status::OK || status == Status::AT_END {
            return Ok(());
        }
        self.display(&[b"ACCOUNT FILE WRITE STATUS IS:", &status.0])?;
        self.s.io_status.set_io_status(&status.0);
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    /// Statements before the first paragraph (`cbl/CBACT01C.cbl:141-164`).
    ///
    /// ```text
    ///            DISPLAY 'START OF EXECUTION OF PROGRAM CBACT01C'.
    ///            PERFORM 0000-ACCTFILE-OPEN.
    ///            PERFORM 2000-OUTFILE-OPEN.
    ///            PERFORM 3000-ARRFILE-OPEN.
    ///            PERFORM 4000-VBRFILE-OPEN.
    ///
    ///            PERFORM UNTIL END-OF-FILE = 'Y'
    ///                IF  END-OF-FILE = 'N'
    ///                    PERFORM 1000-ACCTFILE-GET-NEXT
    ///                    IF  END-OF-FILE = 'N'
    ///                        DISPLAY ACCOUNT-RECORD
    ///                    END-IF
    ///                END-IF
    ///            END-PERFORM.
    ///
    ///            PERFORM 9000-ACCTFILE-CLOSE.
    ///
    ///            DISPLAY 'END OF EXECUTION OF PROGRAM CBACT01C'.
    ///
    ///            GOBACK.
    /// ```
    fn start(&mut self) -> Result<(), Stop> {
        self.display(&[b"START OF EXECUTION OF PROGRAM CBACT01C"])?;
        self.p0000_acctfile_open()?;
        self.p2000_outfile_open()?;
        self.p3000_arrfile_open()?;
        self.p4000_vbrfile_open()?;

        while self.end_of_file() != b'Y' {
            if self.end_of_file() == b'N' {
                self.p1000_acctfile_get_next()?;
                if self.end_of_file() == b'N' {
                    let record = self.s.account_record.as_bytes().to_vec();
                    self.display(&[&record])?;
                }
            }
        }

        self.p9000_acctfile_close()?;

        self.display(&[b"END OF EXECUTION OF PROGRAM CBACT01C"])
    }

    /// `1000-ACCTFILE-GET-NEXT` (`cbl/CBACT01C.cbl:165-199`).
    ///
    /// ```text
    ///        1000-ACCTFILE-GET-NEXT.
    ///            READ ACCTFILE-FILE INTO ACCOUNT-RECORD.
    ///            IF  ACCTFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///                INITIALIZE ARR-ARRAY-REC
    ///                PERFORM 1100-DISPLAY-ACCT-RECORD
    ///                PERFORM 1300-POPUL-ACCT-RECORD
    ///                PERFORM 1350-WRITE-ACCT-RECORD
    ///                PERFORM 1400-POPUL-ARRAY-RECORD
    ///                PERFORM 1450-WRITE-ARRY-RECORD
    ///                INITIALIZE VBRC-REC1
    ///                PERFORM 1500-POPUL-VBRC-RECORD
    ///                PERFORM 1550-WRITE-VB1-RECORD
    ///                PERFORM 1575-WRITE-VB2-RECORD
    ///            ELSE
    ///                IF  ACCTFILE-STATUS = '10'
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
    ///                    DISPLAY 'ERROR READING ACCOUNT FILE'
    ///                    MOVE ACCTFILE-STATUS TO IO-STATUS
    ///                    PERFORM 9910-DISPLAY-IO-STATUS
    ///                    PERFORM 9999-ABEND-PROGRAM
    ///                END-IF
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p1000_acctfile_get_next(&mut self) -> Result<(), Stop> {
        let status = self
            .acctfile_file
            .read_next(self.s.fd_acctfile_rec.as_bytes_mut());
        self.s.acctfile_status.set_acctfile_status(&status.0);
        // READ INTO moves the record only when the READ succeeds.
        if status.0[0] == b'0' {
            let record = self.s.fd_acctfile_rec.as_bytes();
            self.s.account_record.set_account_record(record);
        }
        let result = match status {
            Status::OK => 0,
            Status::AT_END => 16,
            _ => 12,
        };
        if result == 0 {
            self.set_appl_result(0);
            self.s.arr_array_rec.initialize();
            self.p1100_display_acct_record()?;
            self.p1300_popul_acct_record()?;
            self.p1350_write_acct_record()?;
            self.p1400_popul_array_record()?;
            self.p1450_write_arry_record()?;
            self.s.vbrc_rec1.initialize();
            self.p1500_popul_vbrc_record()?;
            self.p1550_write_vb1_record()?;
            self.p1575_write_vb2_record()?;
        } else {
            self.set_appl_result(result);
        }
        match result {
            0 => Ok(()),
            16 => {
                self.s.end_of_file.set_end_of_file(b"Y");
                Ok(())
            }
            _ => {
                self.display(&[b"ERROR READING ACCOUNT FILE"])?;
                let status = self.s.acctfile_status.as_bytes().to_vec();
                self.s.io_status.set_io_status(&status);
                self.p9910_display_io_status()?;
                self.p9999_abend_program()
            }
        }
    }

    /// `1100-DISPLAY-ACCT-RECORD` (`cbl/CBACT01C.cbl:200-214`).
    ///
    /// ```text
    ///        1100-DISPLAY-ACCT-RECORD.
    ///            DISPLAY 'ACCT-ID                 :'   ACCT-ID
    ///            DISPLAY 'ACCT-ACTIVE-STATUS      :'   ACCT-ACTIVE-STATUS
    ///            DISPLAY 'ACCT-CURR-BAL           :'   ACCT-CURR-BAL
    ///            DISPLAY 'ACCT-CREDIT-LIMIT       :'   ACCT-CREDIT-LIMIT
    ///            DISPLAY 'ACCT-CASH-CREDIT-LIMIT  :'   ACCT-CASH-CREDIT-LIMIT
    ///            DISPLAY 'ACCT-OPEN-DATE          :'   ACCT-OPEN-DATE
    ///            DISPLAY 'ACCT-EXPIRAION-DATE     :'   ACCT-EXPIRAION-DATE
    ///            DISPLAY 'ACCT-REISSUE-DATE       :'   ACCT-REISSUE-DATE
    ///            DISPLAY 'ACCT-CURR-CYC-CREDIT    :'   ACCT-CURR-CYC-CREDIT
    ///            DISPLAY 'ACCT-CURR-CYC-DEBIT     :'   ACCT-CURR-CYC-DEBIT
    ///            DISPLAY 'ACCT-GROUP-ID           :'   ACCT-GROUP-ID
    ///            DISPLAY '-------------------------------------------------'
    ///            EXIT.
    /// ```
    fn p1100_display_acct_record(&mut self) -> Result<(), Stop> {
        let a = &self.s.account_record;
        let lines: Vec<(&[u8], Vec<u8>)> = vec![
            (
                b"ACCT-ID                 :",
                numeric(a.acct_id())?.display().into_bytes(),
            ),
            (
                b"ACCT-ACTIVE-STATUS      :",
                a.acct_active_status().to_vec(),
            ),
            (
                b"ACCT-CURR-BAL           :",
                numeric(a.acct_curr_bal())?.display().into_bytes(),
            ),
            (
                b"ACCT-CREDIT-LIMIT       :",
                numeric(a.acct_credit_limit())?.display().into_bytes(),
            ),
            (
                b"ACCT-CASH-CREDIT-LIMIT  :",
                numeric(a.acct_cash_credit_limit())?.display().into_bytes(),
            ),
            (b"ACCT-OPEN-DATE          :", a.acct_open_date().to_vec()),
            (
                b"ACCT-EXPIRAION-DATE     :",
                a.acct_expiraion_date().to_vec(),
            ),
            (b"ACCT-REISSUE-DATE       :", a.acct_reissue_date().to_vec()),
            (
                b"ACCT-CURR-CYC-CREDIT    :",
                numeric(a.acct_curr_cyc_credit())?.display().into_bytes(),
            ),
            (
                b"ACCT-CURR-CYC-DEBIT     :",
                numeric(a.acct_curr_cyc_debit())?.display().into_bytes(),
            ),
            (b"ACCT-GROUP-ID           :", a.acct_group_id().to_vec()),
        ];
        for (label, value) in &lines {
            self.display(&[label, value])?;
        }
        self.display(&[b"-------------------------------------------------"])
    }

    /// `1300-POPUL-ACCT-RECORD` (`cbl/CBACT01C.cbl:215-241`).
    ///
    /// ```text
    ///        1300-POPUL-ACCT-RECORD.
    ///            MOVE   ACCT-ID                 TO   OUT-ACCT-ID.
    ///            MOVE   ACCT-ACTIVE-STATUS      TO   OUT-ACCT-ACTIVE-STATUS.
    ///            MOVE   ACCT-CURR-BAL           TO   OUT-ACCT-CURR-BAL.
    ///            MOVE   ACCT-CREDIT-LIMIT       TO   OUT-ACCT-CREDIT-LIMIT.
    ///            MOVE   ACCT-CASH-CREDIT-LIMIT  TO OUT-ACCT-CASH-CREDIT-LIMIT.
    ///            MOVE   ACCT-OPEN-DATE          TO   OUT-ACCT-OPEN-DATE.
    ///            MOVE   ACCT-EXPIRAION-DATE     TO   OUT-ACCT-EXPIRAION-DATE.
    ///            MOVE   ACCT-REISSUE-DATE       TO   CODATECN-INP-DATE
    ///                                                WS-REISSUE-DATE.
    ///            MOVE   '2'                     TO   CODATECN-TYPE.
    ///            MOVE   '2'                     TO   CODATECN-OUTTYPE.
    ///
    ///       *---------------------------------------------------------------*
    ///       *CALL ASSEMBLER PROGRAM FOR DATE FORMATTING                     *
    ///       *---------------------------------------------------------------*
    ///            CALL 'COBDATFT'       USING CODATECN-REC.
    ///
    ///            MOVE   CODATECN-0UT-DATE       TO   OUT-ACCT-REISSUE-DATE.
    ///
    ///            MOVE   ACCT-CURR-CYC-CREDIT    TO   OUT-ACCT-CURR-CYC-CREDIT.
    ///            IF  ACCT-CURR-CYC-DEBIT EQUAL TO ZERO
    ///                MOVE 2525.00         TO   OUT-ACCT-CURR-CYC-DEBIT
    ///            END-IF.
    ///            MOVE   ACCT-GROUP-ID           TO   OUT-ACCT-GROUP-ID.
    ///            EXIT.
    /// ```
    fn p1300_popul_acct_record(&mut self) -> Result<(), Stop> {
        // Every numeric MOVE here is between items of the same picture: a
        // byte copy that leaves the source as it is.
        let a = &self.s.account_record;
        let out = &mut self.s.out_acct_rec;
        out.move_out_acct_id(&mut a.acct_id_stored());
        out.set_out_acct_active_status(a.acct_active_status());
        out.move_out_acct_curr_bal(&mut a.acct_curr_bal_stored());
        out.move_out_acct_credit_limit(&mut a.acct_credit_limit_stored());
        out.move_out_acct_cash_credit_limit(&mut a.acct_cash_credit_limit_stored());
        out.set_out_acct_open_date(a.acct_open_date());
        out.set_out_acct_expiraion_date(a.acct_expiraion_date());
        let reissue = a.acct_reissue_date().to_vec();
        let date = &mut self.s.codatecn_rec;
        date[codatecn::INP_DATE].fill(b' ');
        date[codatecn::INP_DATE][..reissue.len()].copy_from_slice(&reissue);
        self.s
            .ws_acct_reissue_date
            .set_ws_acct_reissue_date(&reissue);
        date[codatecn::TYPE] = b'2';
        date[codatecn::OUTTYPE] = b'2';

        self.cobdatft()?;

        let formatted = self.s.codatecn_rec[codatecn::OUT_DATE].to_vec();
        self.s.out_acct_rec.set_out_acct_reissue_date(&formatted);

        let a = &self.s.account_record;
        let out = &mut self.s.out_acct_rec;
        out.move_out_acct_curr_cyc_credit(&mut a.acct_curr_cyc_credit_stored());
        if numeric(a.acct_curr_cyc_debit())?.is_zero() {
            out.set_out_acct_curr_cyc_debit(&amount("2525.00"));
        }
        out.set_out_acct_group_id(a.acct_group_id());
        Ok(())
    }

    /// CALL 'COBDATFT' USING CODATECN-REC: the assembler routine
    /// (`asm/COBDATFT.asm`), as `routines/COBDATFT.cbl` models it for the
    /// oracle, which logs the call first.
    fn cobdatft(&mut self) -> Result<(), Stop> {
        self.calls.log("COBDATFT", &[&self.s.codatecn_rec])?;
        let rec = &mut self.s.codatecn_rec;
        let input = rec[codatecn::INP_DATE].to_vec();
        let out_type = rec[codatecn::OUTTYPE];
        let out = codatecn::OUT_DATE.start;
        let error = match rec[codatecn::TYPE] {
            // COBDATFT.asm:35-45: YYYYMMDD in, YYYY-MM-DD out.
            b'1' if input[4] != b'-' && out_type != b'2' => {
                rec[out..out + 4].copy_from_slice(&input[0..4]);
                rec[out + 4] = b'-';
                rec[out + 5..out + 7].copy_from_slice(&input[4..6]);
                rec[out + 7] = b'-';
                rec[out + 8..out + 10].copy_from_slice(&input[6..8]);
                false
            }
            // COBDATFT.asm:46-54: YYYY-MM-DD in, YYYYMMDD out.
            b'2' if out_type != b'1' => {
                rec[out..out + 4].copy_from_slice(&input[0..4]);
                rec[out + 4..out + 6].copy_from_slice(&input[5..7]);
                rec[out + 6..out + 8].copy_from_slice(&input[8..10]);
                false
            }
            _ => true,
        };
        if error {
            // COBDATFT.asm:55-56, padded with spaces as the model pads.
            let message = &mut rec[codatecn::ERROR_MSG];
            message.fill(b' ');
            message[..13].copy_from_slice(b"INVALID INPUT");
        }
        Ok(())
    }

    /// `1350-WRITE-ACCT-RECORD` (`cbl/CBACT01C.cbl:242-252`).
    ///
    /// ```text
    ///        1350-WRITE-ACCT-RECORD.
    ///            WRITE OUT-ACCT-REC.
    ///
    ///            IF OUTFILE-STATUS NOT = '00' AND OUTFILE-STATUS NOT = '10'
    ///               DISPLAY 'ACCOUNT FILE WRITE STATUS IS:'  OUTFILE-STATUS
    ///               MOVE OUTFILE-STATUS  TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///            EXIT.
    /// ```
    fn p1350_write_acct_record(&mut self) -> Result<(), Stop> {
        let status = self.out_file.write(self.s.out_acct_rec.as_bytes());
        self.s.outfile_status.set_outfile_status(&status.0);
        self.written(status)
    }

    /// `1400-POPUL-ARRAY-RECORD` (`cbl/CBACT01C.cbl:253-262`).
    ///
    /// ```text
    ///        1400-POPUL-ARRAY-RECORD.
    ///            MOVE   ACCT-ID         TO   ARR-ACCT-ID.
    ///            MOVE   ACCT-CURR-BAL   TO   ARR-ACCT-CURR-BAL(1).
    ///            MOVE   1005.00         TO   ARR-ACCT-CURR-CYC-DEBIT(1).
    ///            MOVE   ACCT-CURR-BAL   TO   ARR-ACCT-CURR-BAL(2).
    ///            MOVE   1525.00         TO   ARR-ACCT-CURR-CYC-DEBIT(2).
    ///            MOVE   -1025.00        TO   ARR-ACCT-CURR-BAL(3).
    ///            MOVE   -2500.00        TO   ARR-ACCT-CURR-CYC-DEBIT(3).
    ///            EXIT.
    /// ```
    fn p1400_popul_array_record(&mut self) -> Result<(), Stop> {
        let a = &self.s.account_record;
        let arr = &mut self.s.arr_array_rec;
        arr.move_arr_acct_id(&mut a.acct_id_stored());
        arr.move_arr_acct_curr_bal(1, &mut a.acct_curr_bal_stored());
        arr.set_arr_acct_curr_cyc_debit(1, &amount("1005.00"));
        arr.move_arr_acct_curr_bal(2, &mut a.acct_curr_bal_stored());
        arr.set_arr_acct_curr_cyc_debit(2, &amount("1525.00"));
        arr.set_arr_acct_curr_bal(3, &amount("-1025.00"));
        arr.set_arr_acct_curr_cyc_debit(3, &amount("-2500.00"));
        Ok(())
    }

    /// `1450-WRITE-ARRY-RECORD` (`cbl/CBACT01C.cbl:263-275`).
    ///
    /// ```text
    ///        1450-WRITE-ARRY-RECORD.
    ///            WRITE ARR-ARRAY-REC.
    ///
    ///            IF ARRYFILE-STATUS NOT = '00'
    ///                         AND ARRYFILE-STATUS NOT = '10'
    ///               DISPLAY 'ACCOUNT FILE WRITE STATUS IS:'
    ///                                         ARRYFILE-STATUS
    ///               MOVE ARRYFILE-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///            EXIT.
    /// ```
    fn p1450_write_arry_record(&mut self) -> Result<(), Stop> {
        let status = self.arry_file.write(self.s.arr_array_rec.as_bytes());
        self.s.arryfile_status.set_arryfile_status(&status.0);
        self.written(status)
    }

    /// `1500-POPUL-VBRC-RECORD` (`cbl/CBACT01C.cbl:276-286`).
    ///
    /// ```text
    ///        1500-POPUL-VBRC-RECORD.
    ///            MOVE   ACCT-ID            TO VB1-ACCT-ID
    ///                                         VB2-ACCT-ID.
    ///            MOVE   ACCT-ACTIVE-STATUS TO VB1-ACCT-ACTIVE-STATUS.
    ///            MOVE   ACCT-CURR-BAL           TO  VB2-ACCT-CURR-BAL.
    ///            MOVE   ACCT-CREDIT-LIMIT       TO  VB2-ACCT-CREDIT-LIMIT.
    ///            MOVE   WS-ACCT-REISSUE-YYYY    TO  VB2-ACCT-REISSUE-YYYY.
    ///            DISPLAY 'VBRC-REC1:' VBRC-REC1.
    ///            DISPLAY 'VBRC-REC2:' VBRC-REC2.
    ///            EXIT.
    /// ```
    fn p1500_popul_vbrc_record(&mut self) -> Result<(), Stop> {
        let a = &self.s.account_record;
        self.s.vbrc_rec1.move_vb1_acct_id(&mut a.acct_id_stored());
        self.s.vbrc_rec2.move_vb2_acct_id(&mut a.acct_id_stored());
        self.s
            .vbrc_rec1
            .set_vb1_acct_active_status(a.acct_active_status());
        let v2 = &mut self.s.vbrc_rec2;
        v2.move_vb2_acct_curr_bal(&mut a.acct_curr_bal_stored());
        v2.move_vb2_acct_credit_limit(&mut a.acct_credit_limit_stored());
        v2.set_vb2_acct_reissue_yyyy(self.s.ws_acct_reissue_date.ws_acct_reissue_yyyy());
        let rec1 = self.s.vbrc_rec1.as_bytes().to_vec();
        let rec2 = self.s.vbrc_rec2.as_bytes().to_vec();
        self.display(&[b"VBRC-REC1:", &rec1])?;
        self.display(&[b"VBRC-REC2:", &rec2])
    }

    /// MOVE n TO WS-RECD-LEN, MOVE record TO VBR-REC(1:WS-RECD-LEN), WRITE
    /// VBR-REC: a record of WS-RECD-LEN bytes, then the status check.
    fn write_vbr(&mut self, len: u32, record: Vec<u8>) -> Result<(), Stop> {
        self.s.ws_recd_len.set_ws_recd_len(&literal(len));
        let digits = self.s.ws_recd_len.as_bytes();
        let len = std::str::from_utf8(digits)
            .ok()
            .and_then(|d| d.parse::<usize>().ok())
            .expect("WS-RECD-LEN holds the digits just stored");
        self.s.vbr_rec.as_bytes_mut()[..len].copy_from_slice(&record[..len]);
        let status = self.vbrc_file.write_varying(self.s.vbr_rec.as_bytes(), len);
        self.s.vbrcfile_status.set_vbrcfile_status(&status.0);
        self.written(status)
    }

    /// `1550-WRITE-VB1-RECORD` (`cbl/CBACT01C.cbl:287-301`).
    ///
    /// ```text
    ///        1550-WRITE-VB1-RECORD.
    ///            MOVE 12 TO WS-RECD-LEN.
    ///            MOVE VBRC-REC1 TO VBR-REC(1:WS-RECD-LEN).
    ///            WRITE VBR-REC.
    ///
    ///            IF VBRCFILE-STATUS NOT = '00'
    ///                         AND VBRCFILE-STATUS NOT = '10'
    ///               DISPLAY 'ACCOUNT FILE WRITE STATUS IS:'
    ///                                         VBRCFILE-STATUS
    ///               MOVE VBRCFILE-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///            EXIT.
    /// ```
    fn p1550_write_vb1_record(&mut self) -> Result<(), Stop> {
        let record = self.s.vbrc_rec1.as_bytes().to_vec();
        self.write_vbr(12, record)
    }

    /// `1575-WRITE-VB2-RECORD` (`cbl/CBACT01C.cbl:302-316`).
    ///
    /// ```text
    ///        1575-WRITE-VB2-RECORD.
    ///            MOVE 39 TO WS-RECD-LEN.
    ///            MOVE VBRC-REC2 TO VBR-REC(1:WS-RECD-LEN).
    ///            WRITE VBR-REC.
    ///
    ///            IF VBRCFILE-STATUS NOT = '00'
    ///                         AND VBRCFILE-STATUS NOT = '10'
    ///               DISPLAY 'ACCOUNT FILE WRITE STATUS IS:'
    ///                                         VBRCFILE-STATUS
    ///               MOVE VBRCFILE-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF.
    ///            EXIT.
    /// ```
    fn p1575_write_vb2_record(&mut self) -> Result<(), Stop> {
        let record = self.s.vbrc_rec2.as_bytes().to_vec();
        self.write_vbr(39, record)
    }

    /// `0000-ACCTFILE-OPEN` (`cbl/CBACT01C.cbl:317-333`).
    ///
    /// ```text
    ///        0000-ACCTFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT ACCTFILE-FILE
    ///            IF  ACCTFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING ACCTFILE'
    ///                MOVE ACCTFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p0000_acctfile_open(&mut self) -> Result<(), Stop> {
        self.set_appl_result(8);
        let status = self.acctfile_file.open(OpenMode::Input);
        self.s.acctfile_status.set_acctfile_status(&status.0);
        self.opened(status, b"ERROR OPENING ACCTFILE", false)
    }

    /// `2000-OUTFILE-OPEN` (`cbl/CBACT01C.cbl:334-351`).
    ///
    /// ```text
    ///        2000-OUTFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT OUT-FILE
    ///            IF   OUTFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING OUTFILE'  OUTFILE-STATUS
    ///                MOVE  OUTFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p2000_outfile_open(&mut self) -> Result<(), Stop> {
        self.set_appl_result(8);
        let status = self.out_file.open(OpenMode::Output);
        self.s.outfile_status.set_outfile_status(&status.0);
        self.opened(status, b"ERROR OPENING OUTFILE", true)
    }

    /// `3000-ARRFILE-OPEN` (`cbl/CBACT01C.cbl:352-369`).
    ///
    /// ```text
    ///        3000-ARRFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT ARRY-FILE
    ///            IF   ARRYFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING ARRAYFILE'  ARRYFILE-STATUS
    ///                MOVE  ARRYFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p3000_arrfile_open(&mut self) -> Result<(), Stop> {
        self.set_appl_result(8);
        let status = self.arry_file.open(OpenMode::Output);
        self.s.arryfile_status.set_arryfile_status(&status.0);
        self.opened(status, b"ERROR OPENING ARRAYFILE", true)
    }

    /// `4000-VBRFILE-OPEN` (`cbl/CBACT01C.cbl:370-387`).
    ///
    /// ```text
    ///        4000-VBRFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT VBRC-FILE
    ///            IF   VBRCFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING VBRC FILE'  VBRCFILE-STATUS
    ///                MOVE  VBRCFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p4000_vbrfile_open(&mut self) -> Result<(), Stop> {
        self.set_appl_result(8);
        let status = self.vbrc_file.open(OpenMode::Output);
        self.s.vbrcfile_status.set_vbrcfile_status(&status.0);
        self.opened(status, b"ERROR OPENING VBRC FILE", true)
    }

    /// `9000-ACCTFILE-CLOSE` (`cbl/CBACT01C.cbl:388-405`).
    ///
    /// ```text
    ///        9000-ACCTFILE-CLOSE.
    ///            ADD 8 TO ZERO GIVING APPL-RESULT.
    ///            CLOSE ACCTFILE-FILE
    ///            IF  ACCTFILE-STATUS = '00'
    ///                SUBTRACT APPL-RESULT FROM APPL-RESULT
    ///            ELSE
    ///                ADD 12 TO ZERO GIVING APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING ACCOUNT FILE'
    ///                MOVE ACCTFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p9000_acctfile_close(&mut self) -> Result<(), Stop> {
        // ADD 8 TO ZERO GIVING, SUBTRACT APPL-RESULT FROM APPL-RESULT and
        // ADD 12 TO ZERO GIVING store 8, 0 and 12, as MOVE would.
        self.set_appl_result(8);
        let status = self.acctfile_file.close();
        self.s.acctfile_status.set_acctfile_status(&status.0);
        self.opened(status, b"ERROR CLOSING ACCOUNT FILE", false)
    }

    /// `9999-ABEND-PROGRAM` (`cbl/CBACT01C.cbl:406-412`).
    ///
    /// ```text
    ///        9999-ABEND-PROGRAM.
    ///            DISPLAY 'ABENDING PROGRAM'
    ///            MOVE 0 TO TIMING
    ///            MOVE 999 TO ABCODE
    ///            CALL 'CEE3ABD' USING ABCODE, TIMING.
    /// ```
    fn p9999_abend_program(&mut self) -> Result<(), Stop> {
        self.display(&[b"ABENDING PROGRAM"])?;
        self.s.timing.set_timing(&literal(0));
        self.s.abcode.set_abcode(&literal(ABEND_CODE as u32));
        Err(Stop::Abend(ABEND_CODE))
    }

    /// `9910-DISPLAY-IO-STATUS` (`cbl/CBACT01C.cbl:413-430`).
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
