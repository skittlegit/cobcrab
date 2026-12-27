//! CBTRN03C, CardDemo's transaction detail report, ported to Rust from
//! `cbl/CBTRN03C.cbl`.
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
//! The program reads the date range (DATEPARM), then the posted
//! transactions (TRANFILE) in order, and for each one in the range looks up
//! its card (CARDXREF), type (TRANTYPE) and category (TRANCATG) and writes
//! a detail line to the report (TRANREPT), with headers every 20 lines and
//! page and account totals.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - The first transaction outside the date range ends the run: the NEXT
//!   SENTENCE at line 177 jumps past the END-PERFORM's period (line 206),
//!   out of the loop, so no totals are written.
//! - At the end of the file the last transaction read is tested again (READ
//!   INTO leaves TRAN-RECORD as it was); if it is in range, its amount is
//!   DISPLAYed and added to the page total a second time before the last
//!   page and grand totals are written. So the page, account and
//!   grand totals count it twice; the last account's total is not written.
//! - A key the lookups do not find shows a made-up status 0023 and abends
//!   (999); other lookup statuses are not checked at all.
//! - MOVEs into the report's amount fields edit (`-ZZZ,ZZZ,ZZZ.ZZ`,
//!   `+ZZZ,ZZZ,ZZZ.ZZ`); arithmetic truncates.

use cobol_record::cobol_decimal::{Field, Pic, Store, Usage};
use cobol_record::files::{IndexedFile, OpenMode, SequentialFile, Status};
use cobol_record::RecordError;

pub mod generated;

pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The abend code 9999-ABEND-PROGRAM passes to CEE3ABD (line 630).
pub const ABEND_CODE: i32 = 999;

/// A numeric literal (`MOVE 8 TO APPL-RESULT`, `ADD 1 TO ...`).
fn literal(value: u32) -> Field {
    Field::with_value(Pic::new(9, 0, false, Usage::Display), &value.to_string())
        .expect("fits 9 digits")
}

/// `ADD source TO target` without ON SIZE ERROR: the sum is stored with
/// its high-order digits truncated.
fn add(target: &Field, source: &Field) -> Field {
    let mut sum = target.clone();
    sum.store(&target.decimal().add(&source.decimal()), Store::TRUNCATE)
        .expect("without ON SIZE ERROR a store always succeeds");
    sum
}

/// The value of an unsigned integer item.
fn whole(field: &Field) -> u64 {
    field
        .display()
        .parse()
        .expect("an unsigned integer shows digits")
}

/// A numeric item's value, or a stop if its bytes are not a number libcob
/// would read the same way.
fn numeric(value: Result<Field, RecordError>) -> Result<Field, Stop> {
    value.map_err(|e| Stop::InvalidData(e.to_string()))
}

/// How a keyed READ with INVALID KEY ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyed {
    /// Status 0x: the record is read (and moved INTO).
    Done,
    /// Status 2x: the INVALID KEY branch.
    Invalid,
    /// Anything else: neither; the FILE STATUS says what happened.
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

/// The program: its output, files and storage.
pub struct Program<W: Write> {
    out: W,
    transact_file: SequentialFile,
    xref_file: IndexedFile,
    trantype_file: IndexedFile,
    trancatg_file: IndexedFile,
    report_file: SequentialFile,
    date_parms_file: SequentialFile,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM. The program reads no clock.
    pub fn new(parm: &[u8], _clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            transact_file: files::transact_file(&files),
            xref_file: files::xref_file(&files),
            trantype_file: files::trantype_file(&files),
            trancatg_file: files::trancatg_file(&files),
            report_file: files::report_file(&files),
            date_parms_file: files::date_parms_file(&files),
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`cbl/CBTRN03C.cbl:159`) to
    /// GOBACK or the abend. Files still open at the end are closed, as
    /// libcob closes them.
    pub fn run(&mut self) -> Result<(), Stop> {
        let result = self.start();
        self.transact_file.close();
        self.xref_file.close();
        self.trantype_file.close();
        self.trancatg_file.close();
        self.report_file.close();
        self.date_parms_file.close();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result,
        }
    }

    /// The pattern of every OPEN, CLOSE and WRITE check: APPL-RESULT 0 if
    /// the status is `00`, else 12, and on 12 the message, the status
    /// display (`MOVE status TO IO-STATUS`) and the abend.
    fn check(&mut self, status: Status, message: &[u8]) -> Result<(), Stop> {
        let ok = status.is_ok();
        self.s
            .appl_result
            .set_appl_result(&literal(if ok { 0 } else { 12 }));
        if ok {
            return Ok(());
        }
        self.display(&[message])?;
        self.s.io_status.set_io_status(&status.0);
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    /// The pattern of the sequential READs: APPL-RESULT 0 on `00`, 16 on
    /// `10` (END-OF-FILE becomes `Y`), else 12, the message and the abend.
    fn after_read(&mut self, status: Status, message: &[u8]) -> Result<u32, Stop> {
        let result = match status {
            Status::OK => 0,
            Status::AT_END => 16,
            _ => 12,
        };
        self.s.appl_result.set_appl_result(&literal(result));
        match result {
            0 => {}
            16 => self.s.end_of_file.set_end_of_file(b"Y"),
            _ => {
                self.display(&[message])?;
                self.s.io_status.set_io_status(&status.0);
                self.p9910_display_io_status()?;
                self.p9999_abend_program()?;
            }
        }
        Ok(result)
    }

    /// INVALID KEY of the three lookups: the key, a status of 23, abend.
    fn not_found(&mut self, message: &[u8], key: &[u8]) -> Result<(), Stop> {
        self.display(&[message, key])?;
        self.s.io_status.set_io_status(b"23");
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    fn end_of_file(&self) -> u8 {
        self.s.end_of_file.end_of_file()[0]
    }

    /// `ADD 1 TO WS-LINE-COUNTER`.
    fn count_line(&mut self) -> Result<(), Stop> {
        let vars = &mut self.s.ws_report_vars;
        let counter = numeric(vars.ws_line_counter())?;
        vars.set_ws_line_counter(&add(&counter, &literal(1)));
        Ok(())
    }

    /// `MOVE record TO FD-REPTFILE-REC`, `PERFORM 1111-WRITE-REPORT-REC`.
    fn write_line(&mut self, record: &[u8]) -> Result<(), Stop> {
        let record = record.to_vec();
        self.s.fd_reptfile_rec.set_fd_reptfile_rec(&record);
        self.p1111_write_report_rec()
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    /// Statements before the first paragraph (`cbl/CBTRN03C.cbl:160-219`).
    ///
    /// ```text
    ///            DISPLAY 'START OF EXECUTION OF PROGRAM CBTRN03C'.
    ///            PERFORM 0000-TRANFILE-OPEN.
    ///            PERFORM 0100-REPTFILE-OPEN.
    ///            PERFORM 0200-CARDXREF-OPEN.
    ///            PERFORM 0300-TRANTYPE-OPEN.
    ///            PERFORM 0400-TRANCATG-OPEN.
    ///            PERFORM 0500-DATEPARM-OPEN.
    ///
    ///            PERFORM 0550-DATEPARM-READ.
    ///
    ///            PERFORM UNTIL END-OF-FILE = 'Y'
    ///              IF END-OF-FILE = 'N'
    ///                 PERFORM 1000-TRANFILE-GET-NEXT
    ///                 IF TRAN-PROC-TS (1:10) >= WS-START-DATE
    ///                    AND TRAN-PROC-TS (1:10) <= WS-END-DATE
    ///                    CONTINUE
    ///                 ELSE
    ///                    NEXT SENTENCE
    ///                 END-IF
    ///                 IF END-OF-FILE = 'N'
    ///                    DISPLAY TRAN-RECORD
    ///                    IF WS-CURR-CARD-NUM NOT= TRAN-CARD-NUM
    ///                      IF WS-FIRST-TIME = 'N'
    ///                        PERFORM 1120-WRITE-ACCOUNT-TOTALS
    ///                      END-IF
    ///                      MOVE TRAN-CARD-NUM TO WS-CURR-CARD-NUM
    ///                      MOVE TRAN-CARD-NUM TO FD-XREF-CARD-NUM
    ///                      PERFORM 1500-A-LOOKUP-XREF
    ///                    END-IF
    ///                    MOVE TRAN-TYPE-CD OF TRAN-RECORD TO FD-TRAN-TYPE
    ///                    PERFORM 1500-B-LOOKUP-TRANTYPE
    ///                    MOVE TRAN-TYPE-CD OF TRAN-RECORD
    ///                      TO FD-TRAN-TYPE-CD OF FD-TRAN-CAT-KEY
    ///                    MOVE TRAN-CAT-CD OF TRAN-RECORD
    ///                      TO FD-TRAN-CAT-CD OF FD-TRAN-CAT-KEY
    ///                    PERFORM 1500-C-LOOKUP-TRANCATG
    ///                    PERFORM 1100-WRITE-TRANSACTION-REPORT
    ///                 ELSE
    ///                  DISPLAY 'TRAN-AMT ' TRAN-AMT
    ///                  DISPLAY 'WS-PAGE-TOTAL'  WS-PAGE-TOTAL
    ///                  ADD TRAN-AMT TO WS-PAGE-TOTAL
    ///                                  WS-ACCOUNT-TOTAL
    ///                  PERFORM 1110-WRITE-PAGE-TOTALS
    ///                  PERFORM 1110-WRITE-GRAND-TOTALS
    ///                 END-IF
    ///              END-IF
    ///            END-PERFORM.
    ///
    ///            PERFORM 9000-TRANFILE-CLOSE.
    ///            PERFORM 9100-REPTFILE-CLOSE.
    ///            PERFORM 9200-CARDXREF-CLOSE.
    ///            PERFORM 9300-TRANTYPE-CLOSE.
    ///            PERFORM 9400-TRANCATG-CLOSE.
    ///            PERFORM 9500-DATEPARM-CLOSE.
    ///
    ///            DISPLAY 'END OF EXECUTION OF PROGRAM CBTRN03C'.
    ///
    ///            GOBACK.
    ///
    ///       * Read the date parameter file.
    /// ```
    fn start(&mut self) -> Result<(), Stop> {
        self.display(&[b"START OF EXECUTION OF PROGRAM CBTRN03C"])?;
        self.p0000_tranfile_open()?;
        self.p0100_reptfile_open()?;
        self.p0200_cardxref_open()?;
        self.p0300_trantype_open()?;
        self.p0400_trancatg_open()?;
        self.p0500_dateparm_open()?;

        self.p0550_dateparm_read()?;

        while self.end_of_file() != b'Y' {
            if self.end_of_file() == b'N' {
                self.p1000_tranfile_get_next()?;
                let day = &self.s.tran_record.tran_proc_ts()[..10];
                let range = &self.s.ws_dateparm_record;
                if !(day >= range.ws_start_date() && day <= range.ws_end_date()) {
                    // NEXT SENTENCE: past the period that ends the PERFORM.
                    break;
                }
                if self.end_of_file() == b'N' {
                    let record = self.s.tran_record.as_bytes().to_vec();
                    self.display(&[&record])?;
                    let card = self.s.tran_record.tran_card_num().to_vec();
                    if self.s.ws_report_vars.ws_curr_card_num() != card {
                        if self.s.ws_report_vars.ws_first_time() == b"N" {
                            self.p1120_write_account_totals()?;
                        }
                        self.s.ws_report_vars.set_ws_curr_card_num(&card);
                        self.s.fd_cardxref_rec.set_fd_xref_card_num(&card);
                        self.p1500_a_lookup_xref()?;
                    }
                    let tran = &self.s.tran_record;
                    self.s.fd_trantype_rec.set_fd_tran_type(tran.tran_type_cd());
                    self.p1500_b_lookup_trantype()?;
                    let tran = &self.s.tran_record;
                    let key = &mut self.s.fd_tran_cat_record;
                    key.set_fd_tran_type_cd(tran.tran_type_cd());
                    key.move_fd_tran_cat_cd(&mut tran.tran_cat_cd_stored());
                    self.p1500_c_lookup_trancatg()?;
                    self.p1100_write_transaction_report()?;
                } else {
                    let amount = numeric(self.s.tran_record.tran_amt())?;
                    self.display(&[b"TRAN-AMT ", amount.display().as_bytes()])?;
                    let vars = &mut self.s.ws_report_vars;
                    let page = numeric(vars.ws_page_total())?;
                    self.display(&[b"WS-PAGE-TOTAL", page.display().as_bytes()])?;
                    let vars = &mut self.s.ws_report_vars;
                    vars.set_ws_page_total(&add(&page, &amount));
                    let account = numeric(vars.ws_account_total())?;
                    vars.set_ws_account_total(&add(&account, &amount));
                    self.p1110_write_page_totals()?;
                    self.p1110_write_grand_totals()?;
                }
            }
        }

        self.p9000_tranfile_close()?;
        self.p9100_reptfile_close()?;
        self.p9200_cardxref_close()?;
        self.p9300_trantype_close()?;
        self.p9400_trancatg_close()?;
        self.p9500_dateparm_close()?;

        self.display(&[b"END OF EXECUTION OF PROGRAM CBTRN03C"])
    }

    /// `0550-DATEPARM-READ` (`cbl/CBTRN03C.cbl:220-247`).
    ///
    /// ```text
    ///        0550-DATEPARM-READ.
    ///            READ DATE-PARMS-FILE INTO WS-DATEPARM-RECORD
    ///            EVALUATE DATEPARM-STATUS
    ///              WHEN '00'
    ///                  MOVE 0 TO APPL-RESULT
    ///              WHEN '10'
    ///                  MOVE 16 TO APPL-RESULT
    ///              WHEN OTHER
    ///                  MOVE 12 TO APPL-RESULT
    ///            END-EVALUATE
    ///
    ///            IF APPL-AOK
    ///               DISPLAY 'Reporting from ' WS-START-DATE
    ///                  ' to ' WS-END-DATE
    ///            ELSE
    ///               IF APPL-EOF
    ///                  MOVE 'Y' TO END-OF-FILE
    ///               ELSE
    ///                  DISPLAY 'ERROR READING DATEPARM FILE'
    ///                  MOVE DATEPARM-STATUS TO IO-STATUS
    ///                  PERFORM 9910-DISPLAY-IO-STATUS
    ///                  PERFORM 9999-ABEND-PROGRAM
    ///               END-IF
    ///            .
    ///
    ///       *****************************************************************
    ///       * I/O ROUTINES TO ACCESS A KSDS, VSAM DATA SET...               *
    ///       *****************************************************************
    /// ```
    fn p0550_dateparm_read(&mut self) -> Result<(), Stop> {
        let status = self
            .date_parms_file
            .read_next(self.s.fd_dateparm_rec.as_bytes_mut());
        self.s.dateparm_status.set_dateparm_status(&status.0);
        if status.0[0] == b'0' {
            let record = self.s.fd_dateparm_rec.as_bytes();
            self.s.ws_dateparm_record.set_ws_dateparm_record(record);
        }
        if self.after_read(status, b"ERROR READING DATEPARM FILE")? == 0 {
            let range = &self.s.ws_dateparm_record;
            let (from, to) = (range.ws_start_date().to_vec(), range.ws_end_date().to_vec());
            self.display(&[b"Reporting from ", &from, b" to ", &to])?;
        }
        Ok(())
    }

    /// `1000-TRANFILE-GET-NEXT` (`cbl/CBTRN03C.cbl:248-273`).
    ///
    /// ```text
    ///        1000-TRANFILE-GET-NEXT.
    ///            READ TRANSACT-FILE INTO TRAN-RECORD.
    ///
    ///            EVALUATE TRANFILE-STATUS
    ///              WHEN '00'
    ///                  MOVE 0 TO APPL-RESULT
    ///              WHEN '10'
    ///                  MOVE 16 TO APPL-RESULT
    ///              WHEN OTHER
    ///                  MOVE 12 TO APPL-RESULT
    ///            END-EVALUATE
    ///
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               IF APPL-EOF
    ///                  MOVE 'Y' TO END-OF-FILE
    ///               ELSE
    ///                  DISPLAY 'ERROR READING TRANSACTION FILE'
    ///                  MOVE TRANFILE-STATUS TO IO-STATUS
    ///                  PERFORM 9910-DISPLAY-IO-STATUS
    ///                  PERFORM 9999-ABEND-PROGRAM
    ///               END-IF
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1000_tranfile_get_next(&mut self) -> Result<(), Stop> {
        let status = self
            .transact_file
            .read_next(self.s.fd_tranfile_rec.as_bytes_mut());
        self.s.tranfile_status.set_tranfile_status(&status.0);
        if status.0[0] == b'0' {
            let record = self.s.fd_tranfile_rec.as_bytes();
            self.s.tran_record.set_tran_record(record);
        }
        self.after_read(status, b"ERROR READING TRANSACTION FILE")?;
        Ok(())
    }

    /// `1100-WRITE-TRANSACTION-REPORT` (`cbl/CBTRN03C.cbl:274-292`).
    ///
    /// ```text
    ///        1100-WRITE-TRANSACTION-REPORT.
    ///            IF WS-FIRST-TIME = 'Y'
    ///               MOVE 'N' TO WS-FIRST-TIME
    ///               MOVE WS-START-DATE TO REPT-START-DATE
    ///               MOVE WS-END-DATE TO REPT-END-DATE
    ///               PERFORM 1120-WRITE-HEADERS
    ///            END-IF
    ///
    ///            IF FUNCTION MOD(WS-LINE-COUNTER, WS-PAGE-SIZE) = 0
    ///               PERFORM 1110-WRITE-PAGE-TOTALS
    ///               PERFORM 1120-WRITE-HEADERS
    ///            END-IF
    ///
    ///            ADD TRAN-AMT TO WS-PAGE-TOTAL
    ///                            WS-ACCOUNT-TOTAL
    ///            PERFORM 1120-WRITE-DETAIL
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1100_write_transaction_report(&mut self) -> Result<(), Stop> {
        if self.s.ws_report_vars.ws_first_time() == b"Y" {
            self.s.ws_report_vars.set_ws_first_time(b"N");
            let range = &self.s.ws_dateparm_record;
            let header = &mut self.s.report_name_header;
            header.set_rept_start_date(range.ws_start_date());
            header.set_rept_end_date(range.ws_end_date());
            self.p1120_write_headers()?;
        }

        let counter = whole(&numeric(self.s.ws_report_vars.ws_line_counter())?);
        let size = whole(&numeric(self.s.ws_report_vars.ws_page_size())?);
        if counter.is_multiple_of(size) {
            self.p1110_write_page_totals()?;
            self.p1120_write_headers()?;
        }

        let amount = numeric(self.s.tran_record.tran_amt())?;
        let vars = &mut self.s.ws_report_vars;
        let page = numeric(vars.ws_page_total())?;
        vars.set_ws_page_total(&add(&page, &amount));
        let account = numeric(vars.ws_account_total())?;
        vars.set_ws_account_total(&add(&account, &amount));
        self.p1120_write_detail()
    }

    /// `1110-WRITE-PAGE-TOTALS` (`cbl/CBTRN03C.cbl:293-305`).
    ///
    /// ```text
    ///        1110-WRITE-PAGE-TOTALS.
    ///            MOVE WS-PAGE-TOTAL TO REPT-PAGE-TOTAL
    ///            MOVE REPORT-PAGE-TOTALS TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD WS-PAGE-TOTAL TO WS-GRAND-TOTAL
    ///            MOVE 0 TO WS-PAGE-TOTAL
    ///            ADD 1 TO WS-LINE-COUNTER
    ///            MOVE TRANSACTION-HEADER-2 TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1110_write_page_totals(&mut self) -> Result<(), Stop> {
        let mut total = self.s.ws_report_vars.ws_page_total_stored();
        self.s.report_page_totals.move_rept_page_total(&mut total);
        self.s.ws_report_vars.set_ws_page_total_stored(&total);
        let record = self.s.report_page_totals.as_bytes().to_vec();
        self.write_line(&record)?;
        let vars = &mut self.s.ws_report_vars;
        let page = numeric(vars.ws_page_total())?;
        let grand = numeric(vars.ws_grand_total())?;
        vars.set_ws_grand_total(&add(&grand, &page));
        vars.set_ws_page_total(&literal(0));
        self.count_line()?;
        let record = self.s.transaction_header_2.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()
    }

    /// `1120-WRITE-ACCOUNT-TOTALS` (`cbl/CBTRN03C.cbl:306-317`).
    ///
    /// ```text
    ///        1120-WRITE-ACCOUNT-TOTALS.
    ///            MOVE WS-ACCOUNT-TOTAL   TO REPT-ACCOUNT-TOTAL
    ///            MOVE REPORT-ACCOUNT-TOTALS TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            MOVE 0 TO WS-ACCOUNT-TOTAL
    ///            ADD 1 TO WS-LINE-COUNTER
    ///            MOVE TRANSACTION-HEADER-2 TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1120_write_account_totals(&mut self) -> Result<(), Stop> {
        let mut total = self.s.ws_report_vars.ws_account_total_stored();
        self.s
            .report_account_totals
            .move_rept_account_total(&mut total);
        self.s.ws_report_vars.set_ws_account_total_stored(&total);
        let record = self.s.report_account_totals.as_bytes().to_vec();
        self.write_line(&record)?;
        self.s.ws_report_vars.set_ws_account_total(&literal(0));
        self.count_line()?;
        let record = self.s.transaction_header_2.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()
    }

    /// `1110-WRITE-GRAND-TOTALS` (`cbl/CBTRN03C.cbl:318-323`).
    ///
    /// ```text
    ///        1110-WRITE-GRAND-TOTALS.
    ///            MOVE WS-GRAND-TOTAL TO REPT-GRAND-TOTAL
    ///            MOVE REPORT-GRAND-TOTALS TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1110_write_grand_totals(&mut self) -> Result<(), Stop> {
        let mut total = self.s.ws_report_vars.ws_grand_total_stored();
        self.s.report_grand_totals.move_rept_grand_total(&mut total);
        self.s.ws_report_vars.set_ws_grand_total_stored(&total);
        let record = self.s.report_grand_totals.as_bytes().to_vec();
        self.write_line(&record)
    }

    /// `1120-WRITE-HEADERS` (`cbl/CBTRN03C.cbl:324-342`).
    ///
    /// ```text
    ///        1120-WRITE-HEADERS.
    ///            MOVE REPORT-NAME-HEADER TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            MOVE WS-BLANK-LINE TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            MOVE TRANSACTION-HEADER-1 TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            MOVE TRANSACTION-HEADER-2 TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1120_write_headers(&mut self) -> Result<(), Stop> {
        let record = self.s.report_name_header.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()?;

        let record = self.s.ws_report_vars.ws_blank_line().to_vec();
        self.write_line(&record)?;
        self.count_line()?;

        let record = self.s.transaction_header_1.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()?;

        let record = self.s.transaction_header_2.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()
    }

    /// `1111-WRITE-REPORT-REC` (`cbl/CBTRN03C.cbl:343-359`).
    ///
    /// ```text
    ///        1111-WRITE-REPORT-REC.
    ///
    ///            WRITE FD-REPTFILE-REC
    ///            IF TRANREPT-STATUS = '00'
    ///               MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///               MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR WRITING REPTFILE'
    ///               MOVE TRANREPT-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p1111_write_report_rec(&mut self) -> Result<(), Stop> {
        let status = self.report_file.write(self.s.fd_reptfile_rec.as_bytes());
        self.s.tranrept_status.set_tranrept_status(&status.0);
        self.check(status, b"ERROR WRITING REPTFILE")
    }

    /// `1120-WRITE-DETAIL` (`cbl/CBTRN03C.cbl:361-375`).
    ///
    /// ```text
    ///        1120-WRITE-DETAIL.
    ///            INITIALIZE TRANSACTION-DETAIL-REPORT
    ///            MOVE TRAN-ID TO TRAN-REPORT-TRANS-ID
    ///            MOVE XREF-ACCT-ID TO TRAN-REPORT-ACCOUNT-ID
    ///            MOVE TRAN-TYPE-CD OF TRAN-RECORD TO TRAN-REPORT-TYPE-CD
    ///            MOVE TRAN-TYPE-DESC TO TRAN-REPORT-TYPE-DESC
    ///            MOVE TRAN-CAT-CD OF TRAN-RECORD  TO TRAN-REPORT-CAT-CD
    ///            MOVE TRAN-CAT-TYPE-DESC TO TRAN-REPORT-CAT-DESC
    ///            MOVE TRAN-SOURCE TO TRAN-REPORT-SOURCE
    ///            MOVE TRAN-AMT TO TRAN-REPORT-AMT
    ///            MOVE TRANSACTION-DETAIL-REPORT TO FD-REPTFILE-REC
    ///            PERFORM 1111-WRITE-REPORT-REC
    ///            ADD 1 TO WS-LINE-COUNTER
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1120_write_detail(&mut self) -> Result<(), Stop> {
        let tran = &self.s.tran_record;
        let detail = &mut self.s.transaction_detail_report;
        detail.initialize();
        detail.set_tran_report_trans_id(tran.tran_id());
        // An unsigned DISPLAY item MOVEd to text: its bytes.
        let account = self.s.card_xref_record.xref_acct_id_stored();
        detail.set_tran_report_account_id(&account.bytes);
        detail.set_tran_report_type_cd(tran.tran_type_cd());
        detail.set_tran_report_type_desc(self.s.tran_type_record.tran_type_desc());
        detail.move_tran_report_cat_cd(&mut tran.tran_cat_cd_stored());
        detail.set_tran_report_cat_desc(self.s.tran_cat_record.tran_cat_type_desc());
        detail.set_tran_report_source(tran.tran_source());
        let mut amount = tran.tran_amt_stored();
        detail.move_tran_report_amt(&mut amount);
        self.s.tran_record.set_tran_amt_stored(&amount);
        let record = self.s.transaction_detail_report.as_bytes().to_vec();
        self.write_line(&record)?;
        self.count_line()
    }

    /// `0000-TRANFILE-OPEN` (`cbl/CBTRN03C.cbl:376-393`).
    ///
    /// ```text
    ///        0000-TRANFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT TRANSACT-FILE
    ///            IF TRANFILE-STATUS = '00'
    ///               MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///               MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR OPENING TRANFILE'
    ///               MOVE TRANFILE-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0000_tranfile_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.transact_file.open(OpenMode::Input);
        self.s.tranfile_status.set_tranfile_status(&status.0);
        self.check(status, b"ERROR OPENING TRANFILE")
    }

    /// `0100-REPTFILE-OPEN` (`cbl/CBTRN03C.cbl:394-411`).
    ///
    /// ```text
    ///        0100-REPTFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN OUTPUT REPORT-FILE
    ///            IF TRANREPT-STATUS = '00'
    ///               MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///               MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR OPENING REPTFILE'
    ///               MOVE TRANREPT-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0100_reptfile_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.report_file.open(OpenMode::Output);
        self.s.tranrept_status.set_tranrept_status(&status.0);
        self.check(status, b"ERROR OPENING REPTFILE")
    }

    /// `0200-CARDXREF-OPEN` (`cbl/CBTRN03C.cbl:412-429`).
    ///
    /// ```text
    ///        0200-CARDXREF-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT XREF-FILE
    ///            IF  CARDXREF-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING CROSS REF FILE'
    ///                MOVE CARDXREF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0200_cardxref_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.xref_file.open(OpenMode::Input);
        self.s.cardxref_status.set_cardxref_status(&status.0);
        self.check(status, b"ERROR OPENING CROSS REF FILE")
    }

    /// `0300-TRANTYPE-OPEN` (`cbl/CBTRN03C.cbl:430-447`).
    ///
    /// ```text
    ///        0300-TRANTYPE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT TRANTYPE-FILE
    ///            IF  TRANTYPE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING TRANSACTION TYPE FILE'
    ///                MOVE TRANTYPE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0300_trantype_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.trantype_file.open(OpenMode::Input);
        self.s.trantype_status.set_trantype_status(&status.0);
        self.check(status, b"ERROR OPENING TRANSACTION TYPE FILE")
    }

    /// `0400-TRANCATG-OPEN` (`cbl/CBTRN03C.cbl:448-465`).
    ///
    /// ```text
    ///        0400-TRANCATG-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT TRANCATG-FILE
    ///            IF  TRANCATG-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING TRANSACTION CATG FILE'
    ///                MOVE TRANCATG-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0400_trancatg_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.trancatg_file.open(OpenMode::Input);
        self.s.trancatg_status.set_trancatg_status(&status.0);
        self.check(status, b"ERROR OPENING TRANSACTION CATG FILE")
    }

    /// `0500-DATEPARM-OPEN` (`cbl/CBTRN03C.cbl:466-483`).
    ///
    /// ```text
    ///        0500-DATEPARM-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT DATE-PARMS-FILE
    ///            IF  DATEPARM-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING DATE PARM FILE'
    ///                MOVE DATEPARM-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0500_dateparm_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.date_parms_file.open(OpenMode::Input);
        self.s.dateparm_status.set_dateparm_status(&status.0);
        self.check(status, b"ERROR OPENING DATE PARM FILE")
    }

    /// `1500-A-LOOKUP-XREF` (`cbl/CBTRN03C.cbl:484-493`).
    ///
    /// ```text
    ///        1500-A-LOOKUP-XREF.
    ///            READ XREF-FILE INTO CARD-XREF-RECORD
    ///               INVALID KEY
    ///                  DISPLAY 'INVALID CARD NUMBER : '  FD-XREF-CARD-NUM
    ///                  MOVE 23 TO IO-STATUS
    ///                  PERFORM 9910-DISPLAY-IO-STATUS
    ///                  PERFORM 9999-ABEND-PROGRAM
    ///            END-READ
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1500_a_lookup_xref(&mut self) -> Result<(), Stop> {
        let status = self.xref_file.read(self.s.fd_cardxref_rec.as_bytes_mut());
        self.s.cardxref_status.set_cardxref_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_cardxref_rec.as_bytes();
                self.s.card_xref_record.set_card_xref_record(record);
                Ok(())
            }
            Keyed::Invalid => {
                let key = self.s.fd_cardxref_rec.fd_xref_card_num().to_vec();
                self.not_found(b"INVALID CARD NUMBER : ", &key)
            }
            Keyed::Failed => Ok(()),
        }
    }

    /// `1500-B-LOOKUP-TRANTYPE` (`cbl/CBTRN03C.cbl:494-503`).
    ///
    /// ```text
    ///        1500-B-LOOKUP-TRANTYPE.
    ///            READ TRANTYPE-FILE INTO TRAN-TYPE-RECORD
    ///               INVALID KEY
    ///                  DISPLAY 'INVALID TRANSACTION TYPE : '  FD-TRAN-TYPE
    ///                  MOVE 23 TO IO-STATUS
    ///                  PERFORM 9910-DISPLAY-IO-STATUS
    ///                  PERFORM 9999-ABEND-PROGRAM
    ///            END-READ
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1500_b_lookup_trantype(&mut self) -> Result<(), Stop> {
        let status = self
            .trantype_file
            .read(self.s.fd_trantype_rec.as_bytes_mut());
        self.s.trantype_status.set_trantype_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_trantype_rec.as_bytes();
                self.s.tran_type_record.set_tran_type_record(record);
                Ok(())
            }
            Keyed::Invalid => {
                let key = self.s.fd_trantype_rec.fd_tran_type().to_vec();
                self.not_found(b"INVALID TRANSACTION TYPE : ", &key)
            }
            Keyed::Failed => Ok(()),
        }
    }

    /// `1500-C-LOOKUP-TRANCATG` (`cbl/CBTRN03C.cbl:504-513`).
    ///
    /// ```text
    ///        1500-C-LOOKUP-TRANCATG.
    ///            READ TRANCATG-FILE INTO TRAN-CAT-RECORD
    ///               INVALID KEY
    ///                  DISPLAY 'INVALID TRAN CATG KEY : '  FD-TRAN-CAT-KEY
    ///                  MOVE 23 TO IO-STATUS
    ///                  PERFORM 9910-DISPLAY-IO-STATUS
    ///                  PERFORM 9999-ABEND-PROGRAM
    ///            END-READ
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1500_c_lookup_trancatg(&mut self) -> Result<(), Stop> {
        let status = self
            .trancatg_file
            .read(self.s.fd_tran_cat_record.as_bytes_mut());
        self.s.trancatg_status.set_trancatg_status(&status.0);
        match Keyed::of(status) {
            Keyed::Done => {
                let record = self.s.fd_tran_cat_record.as_bytes();
                self.s.tran_cat_record.set_tran_cat_record(record);
                Ok(())
            }
            Keyed::Invalid => {
                let key = self.s.fd_tran_cat_record.fd_tran_cat_key().to_vec();
                self.not_found(b"INVALID TRAN CATG KEY : ", &key)
            }
            Keyed::Failed => Ok(()),
        }
    }

    /// `9000-TRANFILE-CLOSE` (`cbl/CBTRN03C.cbl:514-531`).
    ///
    /// ```text
    ///        9000-TRANFILE-CLOSE.
    ///            ADD 8 TO ZERO GIVING APPL-RESULT.
    ///            CLOSE TRANSACT-FILE
    ///            IF TRANFILE-STATUS = '00'
    ///               SUBTRACT APPL-RESULT FROM APPL-RESULT
    ///            ELSE
    ///               ADD 12 TO ZERO GIVING APPL-RESULT
    ///            END-IF
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR CLOSING POSTED TRANSACTION FILE'
    ///               MOVE TRANFILE-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9000_tranfile_close(&mut self) -> Result<(), Stop> {
        // ADD 8 TO ZERO GIVING, SUBTRACT APPL-RESULT FROM APPL-RESULT and
        // ADD 12 TO ZERO GIVING store 8, 0 and 12, as MOVE would.
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.transact_file.close();
        self.s.tranfile_status.set_tranfile_status(&status.0);
        self.check(status, b"ERROR CLOSING POSTED TRANSACTION FILE")
    }

    /// `9100-REPTFILE-CLOSE` (`cbl/CBTRN03C.cbl:532-550`).
    ///
    /// ```text
    ///        9100-REPTFILE-CLOSE.
    ///            ADD 8 TO ZERO GIVING APPL-RESULT.
    ///            CLOSE REPORT-FILE
    ///            IF TRANREPT-STATUS = '00'
    ///               SUBTRACT APPL-RESULT FROM APPL-RESULT
    ///            ELSE
    ///               ADD 12 TO ZERO GIVING APPL-RESULT
    ///            END-IF
    ///            IF APPL-AOK
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR CLOSING REPORT FILE'
    ///               MOVE TRANREPT-STATUS TO IO-STATUS
    ///               PERFORM 9910-DISPLAY-IO-STATUS
    ///               PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9100_reptfile_close(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.report_file.close();
        self.s.tranrept_status.set_tranrept_status(&status.0);
        self.check(status, b"ERROR CLOSING REPORT FILE")
    }

    /// `9200-CARDXREF-CLOSE` (`cbl/CBTRN03C.cbl:551-568`).
    ///
    /// ```text
    ///        9200-CARDXREF-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE XREF-FILE
    ///            IF  CARDXREF-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING CROSS REF FILE'
    ///                MOVE CARDXREF-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9200_cardxref_close(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.xref_file.close();
        self.s.cardxref_status.set_cardxref_status(&status.0);
        self.check(status, b"ERROR CLOSING CROSS REF FILE")
    }

    /// `9300-TRANTYPE-CLOSE` (`cbl/CBTRN03C.cbl:569-586`).
    ///
    /// ```text
    ///        9300-TRANTYPE-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE TRANTYPE-FILE
    ///            IF  TRANTYPE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING TRANSACTION TYPE FILE'
    ///                MOVE TRANTYPE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9300_trantype_close(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.trantype_file.close();
        self.s.trantype_status.set_trantype_status(&status.0);
        self.check(status, b"ERROR CLOSING TRANSACTION TYPE FILE")
    }

    /// `9400-TRANCATG-CLOSE` (`cbl/CBTRN03C.cbl:587-604`).
    ///
    /// ```text
    ///        9400-TRANCATG-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE TRANCATG-FILE
    ///            IF  TRANCATG-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING TRANSACTION CATG FILE'
    ///                MOVE TRANCATG-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p9400_trancatg_close(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.trancatg_file.close();
        self.s.trancatg_status.set_trancatg_status(&status.0);
        self.check(status, b"ERROR CLOSING TRANSACTION CATG FILE")
    }

    /// `9500-DATEPARM-CLOSE` (`cbl/CBTRN03C.cbl:605-621`).
    ///
    /// ```text
    ///        9500-DATEPARM-CLOSE.
    ///            MOVE 8 TO APPL-RESULT.
    ///            CLOSE DATE-PARMS-FILE
    ///            IF  DATEPARM-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING DATE PARM FILE'
    ///                MOVE DATEPARM-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p9500_dateparm_close(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.date_parms_file.close();
        self.s.dateparm_status.set_dateparm_status(&status.0);
        self.check(status, b"ERROR CLOSING DATE PARM FILE")
    }

    /// `9999-ABEND-PROGRAM` (`cbl/CBTRN03C.cbl:626-632`).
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

    /// `9910-DISPLAY-IO-STATUS` (`cbl/CBTRN03C.cbl:633-649`).
    ///
    /// ```text
    ///        9910-DISPLAY-IO-STATUS.
    ///            IF IO-STATUS NOT NUMERIC
    ///               OR IO-STAT1 = '9'
    ///               MOVE IO-STAT1 TO IO-STATUS-04(1:1)
    ///               MOVE 0 TO TWO-BYTES-BINARY
    ///               MOVE IO-STAT2 TO TWO-BYTES-RIGHT
    ///               MOVE TWO-BYTES-BINARY TO IO-STATUS-0403
    ///               DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04
    ///            ELSE
    ///               MOVE '0000' TO IO-STATUS-04
    ///               MOVE IO-STATUS TO IO-STATUS-04(3:2)
    ///               DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04
    ///            END-IF
    ///            EXIT.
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
