//! GETCOMPY, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/GETCOMPY.cbl`.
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

pub use cobol_cics::{Abend, Cics, Leave};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run GETCOMPY in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<40>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"GETCOMPY", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/GETCOMPY.cbl:35`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// `PREMIERE` (`src/base/cobol_src/GETCOMPY.cbl:36-36`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/GETCOMPY.cbl:37-43`).
    ///
    /// ```text
    ///        A010.
    ///            move 'CICS Bank Sample Application' to COMPANY-NAME.
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///
    ///            GOBACK.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.s
            .dfhcommarea
            .set_company_name(b"CICS Bank Sample Application");
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }
}
