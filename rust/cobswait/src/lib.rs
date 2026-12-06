//! COBSWAIT, CardDemo's wait utility, ported to Rust from
//! `cbl/COBSWAIT.cbl`.
//!
//! Translated from AWS CardDemo (Copyright Amazon.com, Inc. or its
//! affiliates; Apache-2.0, see `LICENSE` and `NOTICE`). This crate is a
//! derivative work under the same licence.
//!
//! Scaffolded by `cobcrab.scaffold`: `src/generated/` holds the records,
//! storage and files (regenerated, never edited), and `tests/goldens.rs`
//! replays what the GnuCOBOL build of the original did.
//!
//! The program ACCEPTs a line of SYSIN into an 8-byte item, MOVEs it to a
//! `PIC 9(8) COMP` item and passes that to the assembler routine MVSWAIT,
//! which waits that many hundredths of a second (`asm/MVSWAIT.asm`). The
//! MOVE is libcob's alphanumeric to numeric MOVE: digits aligned on the
//! decimal point, the sign dropped (the item is unsigned), zero for text
//! it cannot read.

use cobol_record::runtime::{CallLog, Sysin};
use std::time::Duration;

pub mod generated;

pub use cobol_record::runtime::{exit_code, Clock, Stop};
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The program: its output, its SYSIN, the call log and its storage.
pub struct Program<W: Write> {
    out: W,
    files: Files,
    calls: CallLog,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM (COBSWAIT takes none).
    pub fn new(parm: &[u8], _clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            calls: CallLog::new(files.calls.clone()),
            files,
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`cbl/COBSWAIT.cbl:34`) to
    /// STOP RUN.
    pub fn run(&mut self) -> Result<(), Stop> {
        let result = self.start();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result,
        }
    }

    /// Statements before the first paragraph (`cbl/COBSWAIT.cbl:35-40`).
    ///
    /// ```text
    ///
    ///            ACCEPT PARM-VALUE      FROM SYSIN.
    ///            MOVE  PARM-VALUE       TO MVSWAIT-TIME.
    ///            CALL 'MVSWAIT'       USING MVSWAIT-TIME.
    ///
    ///            STOP RUN.
    /// ```
    fn start(&mut self) -> Result<(), Stop> {
        let mut sysin = Sysin::open(self.files.sysin.as_deref())?;
        sysin.accept(self.s.parm_value.as_bytes_mut())?;
        let mut time = self
            .s
            .mvswait_time
            .mvswait_time()
            .map_err(|e| Stop::InvalidData(e.to_string()))?;
        cobol_record::cobol_decimal::move_alphanumeric(self.s.parm_value.as_bytes(), &mut time);
        self.s.mvswait_time.set_mvswait_time(&time);
        self.mvswait()
    }

    /// CALL 'MVSWAIT' USING MVSWAIT-TIME: the assembler routine
    /// (`asm/MVSWAIT.asm`) loads the fullword (lines 20-22) and waits that
    /// many hundredths of a second (STIMER WAIT, line 23). Under the gate
    /// the call is logged, as `routines/MVSWAIT.cbl` logs it, and not
    /// waited for.
    fn mvswait(&mut self) -> Result<(), Stop> {
        let word = self.s.mvswait_time.as_bytes();
        if self.calls.is_logging() {
            return self.calls.log("MVSWAIT", &[word]);
        }
        let hundredths = u32::from_be_bytes(word.try_into().expect("a fullword"));
        std::thread::sleep(Duration::from_millis(u64::from(hundredths) * 10));
        Ok(())
    }
}
