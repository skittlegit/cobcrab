//! CSUTLDTC, a subprogram of online (CICS) programs, ported to Rust from
//! `cbl/CSUTLDTC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::literal;
pub use generated::storage::Storage;

/// CSUTLDTC in one CALL: the region, its storage, and RETURN-CODE.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: &'a mut Storage,
    return_code: i32,
}

/// `CALL 'CSUTLDTC' USING` LS-DATE, LS-DATE-FORMAT, LS-RESULT: its
/// RETURN-CODE. Each item is as long as the LINKAGE SECTION says, so a
/// caller that passes a shorter one passes what follows it in storage
/// too. `s` is the program's storage, which it keeps from one CALL to
/// the next: `Storage::new(b"")` when the caller's task starts.
pub fn call(
    cics: &mut Cics,
    s: &mut Storage,
    ls_date: &mut [u8; 10],
    ls_date_format: &mut [u8; 10],
    ls_result: &mut [u8; 80],
) -> Result<i32, Abend> {
    s.ls_date.as_bytes_mut().copy_from_slice(ls_date);
    s.ls_date_format
        .as_bytes_mut()
        .copy_from_slice(ls_date_format);
    s.ls_result.as_bytes_mut().copy_from_slice(ls_result);
    let mut program = Program {
        cics,
        s,
        return_code: 0,
    };
    let ended = program.main();
    let code = program.return_code;
    ls_date.copy_from_slice(s.ls_date.as_bytes());
    ls_date_format.copy_from_slice(s.ls_date_format.as_bytes());
    ls_result.copy_from_slice(s.ls_result.as_bytes());
    cobol_cics::finished(ended).map(|()| code)
}

/// Run CSUTLDTC alone: a task that CALLs it on the bytes given.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut items = cobol_cics::passed::<100>(commarea);
    let rest = &mut items[..];
    let (ls_date, rest) = rest.split_at_mut(10);
    let (ls_date_format, rest) = rest.split_at_mut(10);
    let ls_result = rest;
    let whole = "as long as split";
    let code = call(
        cics,
        &mut Storage::new(b""),
        ls_date.try_into().expect(whole),
        ls_date_format.try_into().expect(whole),
        ls_result.try_into().expect(whole),
    )?;
    cics.returned(b"CSUTLDTC", code, &items);
    Ok(())
}

impl Program<'_> {
    /// The CALL, from the PROCEDURE DIVISION (`cbl/CSUTLDTC.cbl:88`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.start()
    }

    /// Statements before the first paragraph (`cbl/CSUTLDTC.cbl:89-102`).
    ///
    /// ```text
    ///
    ///            INITIALIZE WS-MESSAGE
    ///            MOVE SPACES TO WS-DATE
    ///
    ///            PERFORM A000-MAIN
    ///               THRU A000-MAIN-EXIT
    ///
    ///       *    DISPLAY WS-MESSAGE
    ///            MOVE WS-MESSAGE                 TO LS-RESULT
    ///            MOVE WS-SEVERITY-N              TO RETURN-CODE
    ///
    ///            EXIT PROGRAM
    ///       *    GOBACK
    ///            .
    /// ```
    fn start(&mut self) -> Result<(), Leave> {
        self.s.ws_message.initialize();
        self.s.ws_message.set_ws_date(b" ");
        self.a000_main()?;
        self.a000_main_exit()?;
        self.s
            .ls_result
            .as_bytes_mut()
            .copy_from_slice(self.s.ws_message.as_bytes());
        self.return_code = self.s.ws_message.ws_severity_n_stored().whole() as i32;
        Ok(())
    }

    /// `A000-MAIN` (`cbl/CSUTLDTC.cbl:103-151`).
    ///
    /// ```text
    ///        A000-MAIN.
    ///
    ///            MOVE LENGTH OF LS-DATE
    ///                         TO VSTRING-LENGTH  OF WS-DATE-TO-TEST
    ///            MOVE LS-DATE TO VSTRING-TEXT    OF WS-DATE-TO-TEST
    ///                            WS-DATE
    ///            MOVE LENGTH OF LS-DATE-FORMAT
    ///                          TO VSTRING-LENGTH OF WS-DATE-FORMAT
    ///            MOVE LS-DATE-FORMAT
    ///                          TO VSTRING-TEXT   OF WS-DATE-FORMAT
    ///                             WS-DATE-FMT
    ///            MOVE 0        TO OUTPUT-LILLIAN
    ///
    ///            CALL "CEEDAYS" USING
    ///                   WS-DATE-TO-TEST,
    ///                   WS-DATE-FORMAT,
    ///                   OUTPUT-LILLIAN,
    ///                   FEEDBACK-CODE
    ///
    ///            MOVE WS-DATE-TO-TEST            TO WS-DATE
    ///            MOVE SEVERITY OF FEEDBACK-CODE  TO WS-SEVERITY-N
    ///            MOVE MSG-NO OF FEEDBACK-CODE    TO WS-MSG-NO-N
    ///
    ///       *    WS-RESULT IS 15 CHARACTERS
    ///       *                123456789012345'
    ///            EVALUATE TRUE
    ///               WHEN FC-INVALID-DATE
    ///                  MOVE 'Date is valid'      TO WS-RESULT
    ///               WHEN FC-INSUFFICIENT-DATA
    ///                  MOVE 'Insufficient'       TO WS-RESULT
    ///               WHEN FC-BAD-DATE-VALUE
    ///                  MOVE 'Datevalue error'    TO WS-RESULT
    ///               WHEN FC-INVALID-ERA
    ///                  MOVE 'Invalid Era    '    TO WS-RESULT
    ///               WHEN FC-UNSUPP-RANGE
    ///                  MOVE 'Unsupp. Range  '    TO WS-RESULT
    ///               WHEN FC-INVALID-MONTH
    ///                  MOVE 'Invalid month  '    TO WS-RESULT
    ///               WHEN FC-BAD-PIC-STRING
    ///                  MOVE 'Bad Pic String '    TO WS-RESULT
    ///               WHEN FC-NON-NUMERIC-DATA
    ///                  MOVE 'Nonnumeric data'    TO WS-RESULT
    ///               WHEN FC-YEAR-IN-ERA-ZERO
    ///                  MOVE 'YearInEra is 0 '    TO WS-RESULT
    ///               WHEN OTHER
    ///                  MOVE 'Date is invalid'    TO WS-RESULT
    ///            END-EVALUATE
    ///
    ///            .
    /// ```
    fn a000_main(&mut self) -> Result<(), Leave> {
        let date = self.s.ls_date.as_bytes().to_vec();
        let picture = self.s.ls_date_format.as_bytes().to_vec();
        self.s
            .ws_date_to_test
            .set_vstring_length(&literal(date.len() as i64));
        self.s.ws_date_to_test.set_vstring_text(&date);
        self.s.ws_message.set_ws_date(&date);
        self.s
            .ws_date_format
            .set_vstring_length(&literal(picture.len() as i64));
        self.s.ws_date_format.set_vstring_text(&picture);
        self.s.ws_message.set_ws_date_fmt(&picture);

        let (lilian, feedback) = self.cics.ceedays(&date, &picture);
        self.s
            .output_lillian
            .as_bytes_mut()
            .copy_from_slice(&lilian);
        self.s
            .feedback_code
            .as_bytes_mut()
            .copy_from_slice(&feedback);

        // The group with its two-byte length: the message shows the length
        // and the date's first eight characters.
        let tested = &self.s.ws_date_to_test.as_bytes()[..2 + date.len()];
        self.s.ws_message.set_ws_date(tested);
        let half = |at: usize| i16::from_be_bytes([feedback[at], feedback[at + 1]]);
        self.s.ws_message.set_ws_severity_n(&literal(half(0)));
        self.s.ws_message.set_ws_msg_no_n(&literal(half(2)));

        let result: &[u8] = match self.s.feedback_code.feedback_token_value() {
            // The condition names say what an invalid date would be, and
            // zeros, FC-INVALID-DATE, mean the date is valid.
            [0, 0, 0, 0, 0, 0, 0, 0] => b"Date is valid",
            [0, 3, 0x09, message, 0x59, 0xC3, 0xC5, 0xC5] => match message {
                0xCB => b"Insufficient",
                0xCC => b"Datevalue error",
                0xCD => b"Invalid Era    ",
                0xD1 => b"Unsupp. Range  ",
                0xD5 => b"Invalid month  ",
                0xD6 => b"Bad Pic String ",
                0xD8 => b"Nonnumeric data",
                0xD9 => b"YearInEra is 0 ",
                _ => b"Date is invalid",
            },
            _ => b"Date is invalid",
        };
        self.s.ws_message.set_ws_result(result);
        Ok(())
    }

    /// `A000-MAIN-EXIT` (`cbl/CSUTLDTC.cbl:152-157`).
    ///
    /// ```text
    ///        A000-MAIN-EXIT.
    ///            EXIT
    ///            .
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:35 CDT
    ///       *
    /// ```
    fn a000_main_exit(&mut self) -> Result<(), Leave> {
        Ok(())
    }
}
