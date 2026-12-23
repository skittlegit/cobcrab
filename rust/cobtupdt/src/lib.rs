//! COBTUPDT, ported to Rust from `app-transaction-type-db2/cbl/COBTUPDT.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records, storage and files (regenerated,
//! never edited), and `tests/goldens.rs` replays what the GnuCOBOL
//! build of the original did. Each paragraph is a method below with
//! its COBOL source. Its EXEC SQL runs on the model of Db2, `cobol-sql`.

pub mod generated;

use cobol_record::files::{OpenMode, SequentialFile};
pub use cobol_record::runtime::{exit_code, Clock, Stop};
use cobol_record::runtime::{literal, string_into};
use cobol_sql::{Database, Host};
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The program: its output, file, database and storage.
pub struct Program<W: Write> {
    out: W,
    db: Database,
    tr_record: SequentialFile,
    return_code: i32,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM.
    pub fn new(parm: &[u8], _clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            db: generated::files::database(&files),
            tr_record: generated::files::tr_record(&files),
            return_code: 0,
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`app-transaction-type-db2/cbl/COBTUPDT.cbl:80`)
    /// to GOBACK or STOP RUN; return RETURN-CODE (`i32`) if it is set.
    pub fn run(&mut self) -> Result<i32, Stop> {
        self.p0001_open_files()?;
        self.p1001_read_next_records()?;
        Ok(self.return_code)
    }

    /// `9999-ABEND` after a statement that failed with `code`.
    fn failed(&mut self, code: i32) -> Result<(), Stop> {
        let shown = self.s.ws_misc_vars.ws_var_sqlcode().to_vec();
        let message = self.s.working_variables.as_bytes_mut();
        if code == 100 {
            string_into(message, &[b"No records found."]);
        } else {
            let table = b" TRANSACTION_TYPE table. SQLCODE:";
            string_into(message, &[b"Error accessing:", table, &shown]);
        }
        self.p9999_abend()
    }

    /// EXEC SQL: SQLCODE, also as the messages show it. RETURN-CODE is what
    /// the statement leaves, 0.
    fn sql(&mut self, text: &str, hosts: &[Host]) -> i32 {
        let code = self.db.sql(text, hosts, &mut []);
        self.return_code = 0;
        self.s.ws_misc_vars.edit_ws_var_sqlcode(&literal(code));
        code
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    /// `0001-OPEN-FILES` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:82-89`).
    ///
    /// ```text
    ///        0001-OPEN-FILES.
    ///            OPEN INPUT TR-RECORD.
    ///            IF WS-INF-STATUS = '00' THEN
    ///               DISPLAY 'OPEN FILE OK'
    ///            ELSE
    ///               DISPLAY 'OPEN FILE NOT OK'
    ///            END-IF
    ///            EXIT.
    /// ```
    fn p0001_open_files(&mut self) -> Result<(), Stop> {
        let status = self.tr_record.open(OpenMode::Input);
        self.s.ws_inf_status.set_ws_inf_status(status.as_bytes());
        if self.s.ws_inf_status.as_bytes() == b"00" {
            self.display(&[b"OPEN FILE OK"])
        } else {
            self.display(&[b"OPEN FILE NOT OK"])
        }
    }

    /// `1001-READ-NEXT-RECORDS` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:91-99`).
    ///
    /// ```text
    ///        1001-READ-NEXT-RECORDS.
    ///                PERFORM 1002-READ-RECORDS
    ///             PERFORM UNTIL LASTREC = 'Y'
    ///                PERFORM 1003-TREAT-RECORD
    ///                PERFORM 1002-READ-RECORDS
    ///             END-PERFORM.
    ///             PERFORM 2001-CLOSE-STOP
    ///             EXIT.
    ///             STOP RUN.
    /// ```
    fn p1001_read_next_records(&mut self) -> Result<(), Stop> {
        // A file that did not open has no end: the original never stops.
        self.p1002_read_records()?;
        while self.s.flags.lastrec() != b"Y" {
            self.p1003_treat_record()?;
            self.p1002_read_records()?;
        }
        self.p2001_close_stop()
    }

    /// `1002-READ-RECORDS` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:100-107`).
    ///
    /// ```text
    ///        1002-READ-RECORDS.
    ///            READ TR-RECORD NEXT RECORD INTO WS-INPUT-REC
    ///            AT END MOVE 'Y' TO LASTREC
    ///            END-READ.
    ///            IF LASTREC NOT EQUAL TO 'Y' THEN
    ///               DISPLAY 'PROCESSING   ' WS-INPUT-REC
    ///            END-IF.
    ///            EXIT.
    /// ```
    fn p1002_read_records(&mut self) -> Result<(), Stop> {
        let status = self
            .tr_record
            .read_next(self.s.ws_input_vars.as_bytes_mut());
        self.s.ws_inf_status.set_ws_inf_status(status.as_bytes());
        match status.as_bytes()[0] {
            b'0' => {
                let read = self.s.ws_input_vars.as_bytes();
                self.s.ws_input_rec.set_ws_input_rec(read);
            }
            b'1' => self.s.flags.set_lastrec(b"Y"),
            _ => {}
        }
        if self.s.flags.lastrec() != b"Y" {
            let record = self.s.ws_input_rec.as_bytes().to_vec();
            self.display(&[b"PROCESSING   ", &record])?;
        }
        Ok(())
    }

    /// `1003-TREAT-RECORD` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:109-130`).
    ///
    /// ```text
    ///        1003-TREAT-RECORD.
    ///            EVALUATE INPUT-REC-TYPE
    ///                WHEN 'A'
    ///                    DISPLAY 'ADDING RECORD'
    ///                    PERFORM 10031-INSERT-DB
    ///                WHEN 'U'
    ///                    DISPLAY 'UPDATING RECORD'
    ///                    PERFORM 10032-UPDATE-DB
    ///                WHEN 'D'
    ///                    DISPLAY 'DELETING RECORD'
    ///                    PERFORM 10033-DELETE-DB
    ///                WHEN '*'
    ///                    DISPLAY 'IGNORING COMMENTED LINE'
    ///                WHEN OTHER
    ///                   STRING
    ///                   'ERROR: TYPE NOT VALID'
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-RETURN-MSG
    ///                   END-STRING
    ///                   PERFORM 9999-ABEND
    ///            END-EVALUATE.
    ///            EXIT.
    /// ```
    fn p1003_treat_record(&mut self) -> Result<(), Stop> {
        match self.s.ws_input_rec.input_rec_type() {
            b"A" => {
                self.display(&[b"ADDING RECORD"])?;
                self.p10031_insert_db()
            }
            b"U" => {
                self.display(&[b"UPDATING RECORD"])?;
                self.p10032_update_db()
            }
            b"D" => {
                self.display(&[b"DELETING RECORD"])?;
                self.p10033_delete_db()
            }
            b"*" => self.display(&[b"IGNORING COMMENTED LINE"]),
            _ => {
                // STRING leaves what was after it, the end of a message
                // before this one.
                let message = self.s.working_variables.as_bytes_mut();
                string_into(message, &[b"ERROR: TYPE NOT VALID"]);
                self.p9999_abend()
            }
        }
    }

    /// `10031-INSERT-DB` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:132-164`).
    ///
    /// ```text
    ///        10031-INSERT-DB.
    ///       ******************************************************************
    ///       * SQL TO INSERT THE RECORD
    ///       ******************************************************************
    ///       *
    ///            EXEC SQL
    ///                 INSERT INTO CARDDEMO.TRANSACTION_TYPE
    ///                 (
    ///                 TR_TYPE,
    ///                 TR_DESCRIPTION
    ///                 )
    ///                 VALUES
    ///                 (
    ///                 :INPUT-REC-NUMBER,
    ///                 :INPUT-REC-DESC
    ///                 )
    ///            END-EXEC.
    ///            MOVE SQLCODE TO WS-VAR-SQLCODE
    ///
    ///            EVALUATE TRUE
    ///                WHEN SQLCODE = ZERO
    ///                   DISPLAY 'RECORD INSERTED SUCCESSFULLY'
    ///                WHEN SQLCODE < 0
    ///                   STRING
    ///                   'Error accessing:'
    ///                   ' TRANSACTION_TYPE table. SQLCODE:'
    ///                   WS-VAR-SQLCODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-RETURN-MSG
    ///                   END-STRING
    ///                   PERFORM 9999-ABEND
    ///            END-EVALUATE
    ///            EXIT.
    /// ```
    fn p10031_insert_db(&mut self) -> Result<(), Stop> {
        let record = self.s.ws_input_rec.clone();
        let code = self.sql(
            "INSERT INTO CARDDEMO.TRANSACTION_TYPE ( TR_TYPE, TR_DESCRIPTION ) VALUES ( ?, ? )",
            &[
                Host::char(record.input_rec_number()),
                Host::char(record.input_rec_desc()),
            ],
        );
        match code {
            0 => self.display(&[b"RECORD INSERTED SUCCESSFULLY"]),
            code if code < 0 => self.failed(code),
            _ => Ok(()),
        }
    }

    /// `10032-UPDATE-DB` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:166-195`).
    ///
    /// ```text
    ///        10032-UPDATE-DB.
    ///       ******************************************************************
    ///       * SQL TO UPDATE THE RECORD
    ///       ******************************************************************
    ///       *
    ///            EXEC SQL
    ///                 UPDATE CARDDEMO.TRANSACTION_TYPE
    ///                    SET TR_DESCRIPTION = :INPUT-REC-DESC
    ///                  WHERE TR_TYPE = :INPUT-REC-NUMBER
    ///            END-EXEC
    ///            MOVE SQLCODE TO WS-VAR-SQLCODE
    ///            EVALUATE TRUE
    ///                WHEN SQLCODE = ZERO
    ///                   DISPLAY 'RECORD UPDATED SUCCESSFULLY'
    ///                WHEN SQLCODE = +100
    ///                   STRING 'No records found.' DELIMITED BY SIZE
    ///                      INTO WS-RETURN-MSG
    ///                   END-STRING
    ///                   PERFORM 9999-ABEND
    ///                WHEN SQLCODE < 0
    ///                   STRING
    ///                   'Error accessing:'
    ///                   ' TRANSACTION_TYPE table. SQLCODE:'
    ///                   WS-VAR-SQLCODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-RETURN-MSG
    ///                   END-STRING
    ///                   PERFORM 9999-ABEND
    ///            END-EVALUATE
    ///            EXIT.
    /// ```
    fn p10032_update_db(&mut self) -> Result<(), Stop> {
        let record = self.s.ws_input_rec.clone();
        let code = self.sql(
            "UPDATE CARDDEMO.TRANSACTION_TYPE SET TR_DESCRIPTION = ? WHERE TR_TYPE = ?",
            &[
                Host::char(record.input_rec_desc()),
                Host::char(record.input_rec_number()),
            ],
        );
        match code {
            0 => self.display(&[b"RECORD UPDATED SUCCESSFULLY"]),
            code => self.failed(code),
        }
    }

    /// `10033-DELETE-DB` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:196-226`).
    ///
    /// ```text
    ///        10033-DELETE-DB.
    ///       ******************************************************************
    ///       * SQL TO DELETE THE RECORD
    ///       ******************************************************************
    ///       *
    ///            EXEC SQL
    ///                 DELETE FROM CARDDEMO.TRANSACTION_TYPE
    ///                  WHERE TR_TYPE = :INPUT-REC-NUMBER
    ///            END-EXEC.
    ///            MOVE SQLCODE TO WS-VAR-SQLCODE
    ///
    ///            EVALUATE TRUE
    ///                WHEN SQLCODE = ZERO
    ///                   DISPLAY 'RECORD DELETED SUCCESSFULLY'
    ///                WHEN SQLCODE = +100
    ///                STRING 'No records found.' DELIMITED BY SIZE
    ///                INTO WS-RETURN-MSG
    ///                END-STRING
    ///                PERFORM 9999-ABEND
    ///
    ///                WHEN SQLCODE < 0
    ///                   STRING
    ///                   'Error accessing:'
    ///                   ' TRANSACTION_TYPE table. SQLCODE:'
    ///                   WS-VAR-SQLCODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-RETURN-MSG
    ///                   END-STRING
    ///                   PERFORM 9999-ABEND
    ///            END-EVALUATE
    ///            EXIT.
    /// ```
    fn p10033_delete_db(&mut self) -> Result<(), Stop> {
        let record = self.s.ws_input_rec.clone();
        let code = self.sql(
            "DELETE FROM CARDDEMO.TRANSACTION_TYPE WHERE TR_TYPE = ?",
            &[Host::char(record.input_rec_number())],
        );
        match code {
            0 => self.display(&[b"RECORD DELETED SUCCESSFULLY"]),
            code => self.failed(code),
        }
    }

    /// `9999-ABEND` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:230-233`).
    ///
    /// ```text
    ///        9999-ABEND.
    ///            DISPLAY WS-RETURN-MSG.
    ///            MOVE 4 TO RETURN-CODE
    ///            EXIT.
    /// ```
    fn p9999_abend(&mut self) -> Result<(), Stop> {
        let message = self.s.working_variables.ws_return_msg().to_vec();
        self.display(&[&message])?;
        self.return_code = 4;
        Ok(())
    }

    /// `2001-CLOSE-STOP` (`app-transaction-type-db2/cbl/COBTUPDT.cbl:234-236`).
    ///
    /// ```text
    ///        2001-CLOSE-STOP.
    ///            CLOSE TR-RECORD.
    ///            EXIT.
    /// ```
    fn p2001_close_stop(&mut self) -> Result<(), Stop> {
        let status = self.tr_record.close();
        self.s.ws_inf_status.set_ws_inf_status(status.as_bytes());
        Ok(())
    }
}
