//! ABNDPROC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/ABNDPROC.cbl`.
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

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Field;
use cobol_record::runtime::literal;
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run ABNDPROC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<681>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"ABNDPROC", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/ABNDPROC.cbl:130`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// `PREMIERE` (`src/base/cobol_src/ABNDPROC.cbl:131-131`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/ABNDPROC.cbl:132-163`).
    ///
    /// ```text
    ///        A010.
    ///
    ///
    ///       D    DISPLAY 'Started ABNDPROC:'.
    ///       D    DISPLAY 'COMMAREA passed=' DFHCOMMAREA.
    ///
    ///
    ///            MOVE DFHCOMMAREA TO WS-ABND-AREA.
    ///
    ///            EXEC CICS WRITE
    ///               FILE('ABNDFILE')
    ///               FROM(WS-ABND-AREA)
    ///               RIDFLD(ABND-VSAM-KEY)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT= DFHRESP(NORMAL)
    ///               DISPLAY '*********************************************'
    ///               DISPLAY '**** Unable to write to the file ABNDFILE !!!'
    ///               DISPLAY 'RESP=' WS-CICS-RESP ' RESP2=' WS-CICS-RESP2
    ///               DISPLAY '*********************************************'
    ///
    ///               EXEC CICS RETURN
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///       D    DISPLAY 'ABEND record successfully written to ABNDFILE'.
    ///       D    DISPLAY WS-ABND-AREA.
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let given = self.s.dfhcommarea.as_bytes().to_vec();
        self.s.ws_abnd_area.set_ws_abnd_area(&given);
        let key = self.s.ws_abnd_area.abnd_vsam_key().to_vec();
        let resp = self.cics.write(b"ABNDFILE", &key, &given);
        let w = &mut self.s.ws_cics_work_area;
        w.set_ws_cics_resp(&literal(resp));
        w.set_ws_cics_resp2(&literal(0));
        if resp != resp::NORMAL {
            let shown = |f: Result<Field, _>| f.map(|f: Field| f.display()).expect("a COMP item");
            let resp: String = shown(w.ws_cics_resp());
            let resp2: String = shown(w.ws_cics_resp2());
            let stars = b"*********************************************";
            self.cics.display(&[stars]);
            self.cics
                .display(&[b"**** Unable to write to the file ABNDFILE !!!"]);
            self.cics
                .display(&[b"RESP=", resp.as_bytes(), b" RESP2=", resp2.as_bytes()]);
            self.cics.display(&[stars]);
        }
        self.get_me_out_of_here()
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/ABNDPROC.cbl:169-169`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmooh010()
    }

    /// `GMOOH010` (`src/base/cobol_src/ABNDPROC.cbl:170-173`).
    ///
    /// ```text
    ///        GMOOH010.
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    ///            GOBACK.
    /// ```
    fn gmooh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }
}
