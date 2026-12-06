//! CBACT03C, CardDemo's card cross-reference listing, ported to Rust from
//! `cbl/CBACT03C.cbl`.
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
//! The program reads the card cross-reference file (XREFFILE, a KSDS) in key order and
//! DISPLAYs every record as its bytes, twice: once in
//! 1000-XREFFILE-GET-NEXT (line 96) and once in the main loop. Any OPEN,
//! READ or CLOSE status but `00` (or `10` at the end) shows the status and
//! abends with code 999.

use cobol_record::cobol_decimal::{Field, Pic, Usage};
use cobol_record::files::{IndexedFile, OpenMode, Status};
use cobol_record::RecordError;

pub mod generated;

pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The abend code 9999-ABEND-PROGRAM passes to CEE3ABD (line 157).
pub const ABEND_CODE: i32 = 999;

/// A numeric literal (`MOVE 8 TO APPL-RESULT`).
fn literal(value: u32) -> Field {
    Field::with_value(Pic::new(9, 0, false, Usage::Display), &value.to_string())
        .expect("fits 9 digits")
}

/// A numeric item's value, or a stop if its bytes are not a number libcob
/// would read the same way.
fn numeric(value: Result<Field, RecordError>) -> Result<Field, Stop> {
    value.map_err(|e| Stop::InvalidData(e.to_string()))
}

/// The program: its output, file and storage.
pub struct Program<W: Write> {
    out: W,
    xreffile_file: IndexedFile,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM. The program reads no clock.
    pub fn new(parm: &[u8], _clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            xreffile_file: files::xreffile_file(&files),
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`cbl/CBACT03C.cbl:70`) to
    /// GOBACK or the abend. A file still open at the end is closed, as
    /// libcob closes it.
    pub fn run(&mut self) -> Result<(), Stop> {
        let result = self.start();
        self.xreffile_file.close();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result,
        }
    }

    /// The pattern of the OPEN and CLOSE checks: APPL-RESULT 0 if `ok`,
    /// else 12, and on 12 the message, the status display and the abend.
    fn check(&mut self, ok: bool, message: &[u8]) -> Result<(), Stop> {
        let result = if ok { 0 } else { 12 };
        self.s.appl_result.set_appl_result(&literal(result));
        if ok {
            return Ok(());
        }
        self.display(&[message])?;
        let status = self.s.xreffile_status.as_bytes().to_vec();
        self.s.io_status.set_io_status(&status);
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    fn end_of_file(&self) -> u8 {
        self.s.end_of_file.end_of_file()[0]
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    /// Statements before the first paragraph (`cbl/CBACT03C.cbl:71-91`).
    ///
    /// ```text
    ///            DISPLAY 'START OF EXECUTION OF PROGRAM CBACT03C'.
    ///            PERFORM 0000-XREFFILE-OPEN.
    ///
    ///            PERFORM UNTIL END-OF-FILE = 'Y'
    ///                IF  END-OF-FILE = 'N'
    ///                    PERFORM 1000-XREFFILE-GET-NEXT
    ///                    IF  END-OF-FILE = 'N'
    ///                        DISPLAY CARD-XREF-RECORD
    ///                    END-IF
    ///                END-IF
    ///            END-PERFORM.
    ///
    ///            PERFORM 9000-XREFFILE-CLOSE.
    ///
    ///            DISPLAY 'END OF EXECUTION OF PROGRAM CBACT03C'.
    ///
    ///            GOBACK.
    ///
    ///       *****************************************************************
    ///       * I/O ROUTINES TO ACCESS A KSDS, VSAM DATA SET...               *
    ///       *****************************************************************
    /// ```
    fn start(&mut self) -> Result<(), Stop> {
        self.display(&[b"START OF EXECUTION OF PROGRAM CBACT03C"])?;
        self.p0000_xreffile_open()?;

        while self.end_of_file() != b'Y' {
            if self.end_of_file() == b'N' {
                self.p1000_xreffile_get_next()?;
                if self.end_of_file() == b'N' {
                    let record = self.s.card_xref_record.as_bytes().to_vec();
                    self.display(&[&record])?;
                }
            }
        }

        self.p9000_xreffile_close()?;

        self.display(&[b"END OF EXECUTION OF PROGRAM CBACT03C"])
    }

    /// `1000-XREFFILE-GET-NEXT` (`cbl/CBACT03C.cbl:92-117`).
    ///
    /// ```text
    ///        1000-XREFFILE-GET-NEXT.
    ///            READ XREFFILE-FILE INTO CARD-XREF-RECORD.
    ///            IF  XREFFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///                DISPLAY CARD-XREF-RECORD
    ///            ELSE
    ///                IF  XREFFILE-STATUS = '10'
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
    ///                    DISPLAY 'ERROR READING XREFFILE'
    ///                    MOVE XREFFILE-STATUS TO IO-STATUS
    ///                    PERFORM 9910-DISPLAY-IO-STATUS
    ///                    PERFORM 9999-ABEND-PROGRAM
    ///                END-IF
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p1000_xreffile_get_next(&mut self) -> Result<(), Stop> {
        let status = self
            .xreffile_file
            .read_next(self.s.fd_xreffile_rec.as_bytes_mut());
        self.s.xreffile_status.set_xreffile_status(&status.0);
        if status.is_ok() {
            let record = self.s.fd_xreffile_rec.as_bytes();
            self.s.card_xref_record.set_card_xref_record(record);
        }
        let result = match status {
            Status::OK => 0,
            Status::AT_END => 16,
            _ => 12,
        };
        self.s.appl_result.set_appl_result(&literal(result));
        match result {
            0 => {
                let record = self.s.card_xref_record.as_bytes().to_vec();
                self.display(&[&record])
            }
            16 => {
                self.s.end_of_file.set_end_of_file(b"Y");
                Ok(())
            }
            _ => {
                self.display(&[b"ERROR READING XREFFILE"])?;
                self.s.io_status.set_io_status(&status.0);
                self.p9910_display_io_status()?;
                self.p9999_abend_program()
            }
        }
    }

    /// `0000-XREFFILE-OPEN` (`cbl/CBACT03C.cbl:118-135`).
    ///
    /// ```text
    ///        0000-XREFFILE-OPEN.
    ///            MOVE 8 TO APPL-RESULT.
    ///            OPEN INPUT XREFFILE-FILE
    ///            IF  XREFFILE-STATUS = '00'
    ///                MOVE 0 TO APPL-RESULT
    ///            ELSE
    ///                MOVE 12 TO APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR OPENING XREFFILE'
    ///                MOVE XREFFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    ///       *---------------------------------------------------------------*
    /// ```
    fn p0000_xreffile_open(&mut self) -> Result<(), Stop> {
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.xreffile_file.open(OpenMode::Input);
        self.s.xreffile_status.set_xreffile_status(&status.0);
        self.check(status == Status::OK, b"ERROR OPENING XREFFILE")
    }

    /// `9000-XREFFILE-CLOSE` (`cbl/CBACT03C.cbl:136-152`).
    ///
    /// ```text
    ///        9000-XREFFILE-CLOSE.
    ///            ADD 8 TO ZERO GIVING APPL-RESULT.
    ///            CLOSE XREFFILE-FILE
    ///            IF  XREFFILE-STATUS = '00'
    ///                SUBTRACT APPL-RESULT FROM APPL-RESULT
    ///            ELSE
    ///                ADD 12 TO ZERO GIVING APPL-RESULT
    ///            END-IF
    ///            IF  APPL-AOK
    ///                CONTINUE
    ///            ELSE
    ///                DISPLAY 'ERROR CLOSING XREFFILE'
    ///                MOVE XREFFILE-STATUS TO IO-STATUS
    ///                PERFORM 9910-DISPLAY-IO-STATUS
    ///                PERFORM 9999-ABEND-PROGRAM
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p9000_xreffile_close(&mut self) -> Result<(), Stop> {
        // ADD 8 TO ZERO GIVING, SUBTRACT APPL-RESULT FROM APPL-RESULT and
        // ADD 12 TO ZERO GIVING store 8, 0 and 12, as MOVE would.
        self.s.appl_result.set_appl_result(&literal(8));
        let status = self.xreffile_file.close();
        self.s.xreffile_status.set_xreffile_status(&status.0);
        self.check(status == Status::OK, b"ERROR CLOSING XREFFILE")
    }

    /// `9999-ABEND-PROGRAM` (`cbl/CBACT03C.cbl:154-160`).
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

    /// `9910-DISPLAY-IO-STATUS` (`cbl/CBACT03C.cbl:161-178`).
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
    ///       * Ver: CardDemo_v2.0-25-gdb72e6b-235 Date: 2025-04-29 11:01:27 CDT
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
