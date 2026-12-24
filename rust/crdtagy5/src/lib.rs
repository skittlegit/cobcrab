//! CRDTAGY5, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/CRDTAGY5.cbl`.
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

use cbsa::credit_agency;
pub use cobol_cics::{Abend, Cics, Leave};
use generated::storage::Storage;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run CRDTAGY5 in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/CRDTAGY5.cbl:110`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// `PREMIERE` (`src/base/cobol_src/CRDTAGY5.cbl:111-111`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/CRDTAGY5.cbl:112-244`).
    ///
    /// ```text
    ///        A010.
    ///       *
    ///       *    Generate a random  number of seconds between 0 & 3.
    ///       *    This is the delay amount in seconds.
    ///       *
    ///
    ///
    ///            MOVE 'CIPE            ' TO WS-CONTAINER-NAME.
    ///            MOVE 'CIPCREDCHANN    ' TO WS-CHANNEL-NAME.
    ///            MOVE EIBTASKN           TO WS-SEED.
    ///
    ///            COMPUTE WS-DELAY-AMT = ((3 - 1)
    ///                             * FUNCTION RANDOM(WS-SEED)) + 1.
    ///
    ///            EXEC CICS DELAY
    ///                 FOR SECONDS(WS-DELAY-AMT)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE EIBRESP    TO ABND-RESPCODE
    ///               MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *       Get supplemental information
    ///       *
    ///               EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///               END-EXEC
    ///
    ///               MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///               MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///               PERFORM POPULATE-TIME-DATE
    ///
    ///               MOVE WS-ORIG-DATE TO ABND-DATE
    ///               STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                       ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                        INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'PLOP'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'A010  - *** The delay messed up! ***'
    ///                       DELIMITED BY SIZE,
    ///                       ' EIBRESP=' DELIMITED BY SIZE,
    ///                       ABND-RESPCODE DELIMITED BY SIZE,
    ///                       ' RESP2=' DELIMITED BY SIZE,
    ///                       ABND-RESP2CODE DELIMITED BY SIZE
    ///                       INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                           COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///
    ///               DISPLAY '*** The delay messed up ! ***'
    ///               EXEC CICS ABEND
    ///                  ABCODE('PLOP')
    ///               END-EXEC
    ///            END-IF.
    ///
    ///            COMPUTE WS-CONTAINER-LEN = LENGTH OF WS-CONT-IN.
    ///
    ///            EXEC CICS GET CONTAINER(WS-CONTAINER-NAME)
    ///                      CHANNEL(WS-CHANNEL-NAME)
    ///                      INTO(WS-CONT-IN)
    ///                      FLENGTH(WS-CONTAINER-LEN)
    ///                      RESP(WS-CICS-RESP)
    ///                      RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               DISPLAY 'CRDTAGY5 - UNABLE TO GET CONTAINER. RESP='
    ///                  WS-CICS-RESP ', RESP2=' WS-CICS-RESP2
    ///               DISPLAY 'CONTAINER=' WS-CONTAINER-NAME ' CHANNEL='
    ///                        WS-CHANNEL-NAME ' FLENGTH='
    ///                        WS-CONTAINER-LEN
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    Now generate a credit score between 1 and 999. Because we
    ///       *    used a SEED on the first RANDOM (above) we don't need to
    ///       *    use a SEED again when using RANDOM for a subsequent time
    ///       *
    ///
    ///            COMPUTE WS-NEW-CREDSCORE = ((999 - 1)
    ///                             * FUNCTION RANDOM) + 1.
    ///
    ///            MOVE WS-NEW-CREDSCORE TO WS-CONT-IN-CREDIT-SCORE.
    ///
    ///
    ///       *
    ///       *    Now PUT the data back into a container
    ///       *
    ///            COMPUTE WS-CONTAINER-LEN = LENGTH OF WS-CONT-IN.
    ///
    ///            EXEC CICS PUT CONTAINER(WS-CONTAINER-NAME)
    ///                          FROM(WS-CONT-IN)
    ///                          FLENGTH(WS-CONTAINER-LEN)
    ///                          CHANNEL(WS-CHANNEL-NAME)
    ///                          RESP(WS-CICS-RESP)
    ///                          RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               DISPLAY 'CRDTAGY5- UNABLE TO PUT CONTAINER. RESP='
    ///                  WS-CICS-RESP ', RESP2=' WS-CICS-RESP2
    ///               DISPLAY  'CONTAINER='  WS-CONTAINER-NAME
    ///               ' CHANNEL=' WS-CHANNEL-NAME ' FLENGTH='
    ///                     WS-CONTAINER-LEN
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let record = self.s.ws_cont_in.as_bytes_mut();
        credit_agency(
            self.cics,
            record,
            b"CIPE            ",
            ["CRDTAGY5 - UNABLE TO GET", "CRDTAGY5- UNABLE TO PUT"],
        )
    }
}
