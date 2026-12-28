//! DBUNLDGS, CardDemo's the unload of the pending authorizations database to GSAM,
//! ported to Rust from `app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL`.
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
//! The program walks CardDemo's IMS database of card authorizations that
//! wait to be settled and inserts each account's summary (PAUTSUM0) in one GSAM
//! data set, PASFILOP, and each authorization (PAUTDTL1) in another, PADFILOP.
//! Its DL/I runs on `cobol-ims`, a model of IMS.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - an authorization is written without its account's number, which the program
//!   does move to a record of its own, but never writes: nothing can load the
//!   file again;
//! - an account whose number is not numeric is left out, with all it has;
//! - it ends with return code 16, not an abend, on a DL/I status it does not
//!   expect; what it wrote until then stays.

pub mod generated;

use cobol_ims::Ims;
use cobol_record::runtime::display;
pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// PAUTBPCB's number in the PSB.
const PAUTBPCB: usize = 1;
/// PASFLPCB's number in the PSB.
const PASFLPCB: usize = 2;
/// PADFLPCB's number in the PSB.
const PADFLPCB: usize = 3;

/// How a run ends before its last statement.
enum End {
    /// GOBACK, in a paragraph that was performed.
    Goback,
    Stop(Stop),
}

impl From<Stop> for End {
    fn from(stop: Stop) -> Self {
        End::Stop(stop)
    }
}

/// An abend IMS ends the program with.
impl From<i32> for End {
    fn from(code: i32) -> Self {
        End::Stop(Stop::Abend(code))
    }
}

/// `item IS NUMERIC` for a signed COMP-3 one, as cobc tests it.
fn numeric(packed: &[u8]) -> bool {
    let (last, whole) = packed.split_last().expect("a COMP-3 item has a byte");
    let digits = whole.iter().all(|b| b >> 4 <= 9 && b & 0x0F <= 9);
    digits && last >> 4 <= 9 && matches!(last & 0x0F, 0x0C | 0x0D | 0x0F)
}

/// The program: its output, clock, files, database and storage.
pub struct Program<W: Write> {
    out: W,
    clock: Clock,
    ims: Ims,
    s: Storage,
    end_of_root_seg: bool,
    end_of_child_seg: bool,
    return_code: i32,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM, which is the region controller's.
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        let ims = files::ims(&files);
        let mut s = Storage::new(parm);
        ims.pcb(PAUTBPCB, s.pautbpcb.as_bytes_mut());
        ims.pcb(PASFLPCB, s.pasflpcb.as_bytes_mut());
        ims.pcb(PADFLPCB, s.padflpcb.as_bytes_mut());
        Program {
            out,
            clock,
            ims,
            s,
            end_of_root_seg: false,
            end_of_child_seg: false,
            return_code: 0,
        }
    }

    /// The run, from the PROCEDURE DIVISION (line 159) to GOBACK or an abend:
    /// RETURN-CODE.
    pub fn run(&mut self) -> Result<i32, Stop> {
        let done = self.main_para();
        match done {
            Ok(()) | Err(End::Goback) => Ok(self.return_code),
            Err(End::Stop(stop)) => Err(stop),
        }
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), End> {
        Ok(display(&mut self.out, items)?)
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:164-181`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///             ENTRY 'DLITCBL'                 USING PAUTBPCB
    ///                                                   PASFLPCB
    ///                                                   PADFLPCB.
    ///
    ///       *
    ///            PERFORM 1000-INITIALIZE                THRU 1000-EXIT
    ///       *
    ///            PERFORM 2000-FIND-NEXT-AUTH-SUMMARY    THRU 2000-EXIT
    ///            UNTIL   WS-END-OF-ROOT-SEG = 'Y'
    ///
    ///            PERFORM 4000-FILE-CLOSE THRU 4000-EXIT
    ///       *
    ///       *
    ///       *
    ///            GOBACK.
    ///       *
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), End> {
        self.p1000_initialize()?;
        while !self.end_of_root_seg {
            self.p2000_find_next_auth_summary()?;
        }
        self.p4000_file_close()
    }

    /// `1000-INITIALIZE` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:182-211`).
    ///
    /// ```text
    ///        1000-INITIALIZE.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            ACCEPT CURRENT-DATE     FROM DATE
    ///            ACCEPT CURRENT-YYDDD    FROM DAY
    ///
    ///       *    ACCEPT PRM-INFO FROM SYSIN
    ///            DISPLAY 'STARTING PROGRAM DBUNLDGS::'
    ///            DISPLAY '*-------------------------------------*'
    ///            DISPLAY 'TODAYS DATE            :' CURRENT-DATE
    ///            DISPLAY ' '
    ///
    ///            .
    ///       *    OPEN OUTPUT OPFILE1
    ///       *    IF WS-OUTFL1-STATUS =  SPACES OR '00'
    ///       *       CONTINUE
    ///       *    ELSE
    ///       *       DISPLAY 'ERROR IN OPENING OPFILE1:' WS-OUTFL1-STATUS
    ///       *       PERFORM 9999-ABEND
    ///       *    END-IF
    ///       *
    ///       *    OPEN OUTPUT OPFILE2
    ///       *    IF WS-OUTFL2-STATUS =  SPACES OR '00'
    ///       *       CONTINUE
    ///       *    ELSE
    ///       *       DISPLAY 'ERROR IN OPENING OPFILE2:' WS-OUTFL2-STATUS
    ///       *       PERFORM 9999-ABEND
    ///       *    END-IF.
    ///       *
    ///       *
    /// ```
    fn p1000_initialize(&mut self) -> Result<(), End> {
        self.display(&[b"STARTING PROGRAM DBUNLDGS::"])?;
        self.display(&[b"*-------------------------------------*"])?;
        let today = self.clock.date();
        self.display(&[b"TODAYS DATE            :", &today])?;
        self.display(&[b" "])?;
        Ok(())
    }

    /// `2000-FIND-NEXT-AUTH-SUMMARY` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:216-257`).
    ///
    /// ```text
    ///        2000-FIND-NEXT-AUTH-SUMMARY.
    ///       *----------------------------------------------------------------*
    ///       *
    ///       *     DISPLAY 'IN 2000 READ ROOT SEGMENT PARA'
    ///       *              PAUT-PCB-STATUS
    ///             INITIALIZE PAUT-PCB-STATUS
    ///             CALL 'CBLTDLI'            USING  FUNC-GN
    ///                                         PAUTBPCB
    ///                                         PENDING-AUTH-SUMMARY
    ///                                         ROOT-UNQUAL-SSA.
    ///       *     DISPLAY ' *******************************'
    ///       *     DISPLAY ' AFTER THE ROOT SEG IMS CALL    '
    ///       *     DISPLAY 'SEG LEVEL: ' PAUT-SEG-LEVEL
    ///       *     DISPLAY 'PCB STATU: ' PAUT-PCB-STATUS
    ///       *     DISPLAY 'SEG NAME   : ' PAUT-SEG-NAME
    ///       *     DISPLAY ' *******************************'
    ///                IF PAUT-PCB-STATUS = SPACES
    ///       *             SET NOT-END-OF-AUTHDB TO TRUE
    ///                     ADD 1                 TO WS-NO-SUMRY-READ
    ///                     ADD 1                 TO WS-AUTH-SMRY-PROC-CNT
    ///                     MOVE PENDING-AUTH-SUMMARY TO OPFIL1-REC
    ///                     INITIALIZE ROOT-SEG-KEY
    ///                     INITIALIZE CHILD-SEG-REC
    ///                     MOVE PA-ACCT-ID           TO ROOT-SEG-KEY
    ///       *             DISPLAY 'WRITING FIRST FILE'
    ///                     IF PA-ACCT-ID IS NUMERIC
    ///       *             WRITE OPFIL1-REC
    ///                     PERFORM 3100-INSERT-PARENT-SEG-GSAM THRU 3100-EXIT
    ///                     INITIALIZE WS-END-OF-CHILD-SEG
    ///                     PERFORM 3000-FIND-NEXT-AUTH-DTL THRU 3000-EXIT
    ///                     UNTIL  WS-END-OF-CHILD-SEG='Y'
    ///                     END-IF
    ///                END-IF
    ///                IF PAUT-PCB-STATUS = 'GB'
    ///                     SET END-OF-AUTHDB     TO TRUE
    ///                     MOVE 'Y' TO WS-END-OF-ROOT-SEG
    ///                END-IF
    ///                IF PAUT-PCB-STATUS NOT EQUAL TO  SPACES AND 'GB'
    ///                   DISPLAY 'AUTH SUM  GN FAILED  :' PAUT-PCB-STATUS
    ///                   DISPLAY 'KEY FEEDBACK AREA    :' PAUT-KEYFB
    ///                     PERFORM 9999-ABEND
    ///             .
    /// ```
    fn p2000_find_next_auth_summary(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        self.ims.call(
            b"GN  ",
            PAUTBPCB,
            s.pautbpcb.as_bytes_mut(),
            s.pending_auth_summary.as_bytes_mut(),
            Some(s.root_unqual_ssa.as_bytes()),
        )?;
        match self.s.pautbpcb.paut_pcb_status() {
            b"  " => {
                if numeric(&self.s.pending_auth_summary.as_bytes()[..6]) {
                    self.p3100_insert_parent_seg_gsam()?;
                    self.end_of_child_seg = false;
                    while !self.end_of_child_seg {
                        self.p3000_find_next_auth_dtl()?;
                    }
                }
            }
            b"GB" => self.end_of_root_seg = true,
            _ => {
                let pcb = &self.s.pautbpcb;
                let (status, key) = (pcb.paut_pcb_status(), pcb.paut_keyfb());
                let out = &mut self.out;
                display(out, &[b"AUTH SUM  GN FAILED  :", status])?;
                display(out, &[b"KEY FEEDBACK AREA    :", key])?;
                self.p9999_abend()?;
            }
        }
        Ok(())
    }

    /// `3000-FIND-NEXT-AUTH-DTL` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:263-295`).
    ///
    /// ```text
    ///        3000-FIND-NEXT-AUTH-DTL.
    ///       *----------------------------------------------------------------*
    ///       *
    ///       *     DISPLAY 'IN 3000 READ CHILD SEGMENT PARA'
    ///             CALL 'CBLTDLI'            USING  FUNC-GNP
    ///                                         PAUTBPCB
    ///                                         PENDING-AUTH-DETAILS
    ///                                         CHILD-UNQUAL-SSA.
    ///       *        DISPLAY '***************************'
    ///       *        DISPLAY ' AFTER CHILD SEG IMS CALL  '
    ///       *        DISPLAY 'PCB STATU: ' PAUT-PCB-STATUS
    ///       *        DISPLAY 'SEG NAME   : ' PAUT-SEG-NAME
    ///       *        DISPLAY '***************************'
    ///                IF PAUT-PCB-STATUS = SPACES
    ///                     SET MORE-AUTHS       TO TRUE
    ///                     ADD 1                 TO WS-NO-SUMRY-READ
    ///                     ADD 1                 TO WS-AUTH-SMRY-PROC-CNT
    ///                     MOVE PENDING-AUTH-DETAILS TO CHILD-SEG-REC
    ///       *             WRITE OPFIL2-REC
    ///                     PERFORM 3200-INSERT-CHILD-SEG-GSAM THRU 3200-EXIT
    ///                END-IF
    ///                IF PAUT-PCB-STATUS = 'GE'
    ///       *             SET NO-MORE-AUTHS    TO TRUE
    ///                     MOVE 'Y' TO WS-END-OF-CHILD-SEG
    ///                     DISPLAY 'CHILD SEG FLAG GE : '
    ///                              WS-END-OF-CHILD-SEG
    ///                END-IF
    ///                IF PAUT-PCB-STATUS NOT EQUAL TO  SPACES AND 'GE'
    ///                   DISPLAY 'GNP CALL FAILED  :' PAUT-PCB-STATUS
    ///                   DISPLAY 'KFB AREA IN CHILD:' PAUT-KEYFB
    ///                     PERFORM 9999-ABEND
    ///                END-IF.
    ///                INITIALIZE PAUT-PCB-STATUS.
    /// ```
    fn p3000_find_next_auth_dtl(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        self.ims.call(
            b"GNP ",
            PAUTBPCB,
            s.pautbpcb.as_bytes_mut(),
            s.pending_auth_details.as_bytes_mut(),
            Some(s.child_unqual_ssa.as_bytes()),
        )?;
        match self.s.pautbpcb.paut_pcb_status() {
            b"  " => {
                self.p3200_insert_child_seg_gsam()?;
            }
            b"GE" => {
                self.end_of_child_seg = true;
                self.display(&[b"CHILD SEG FLAG GE : ", b"Y"])?;
            }
            _ => {
                let pcb = &self.s.pautbpcb;
                let (status, key) = (pcb.paut_pcb_status(), pcb.paut_keyfb());
                let out = &mut self.out;
                display(out, &[b"GNP CALL FAILED  :", status])?;
                display(out, &[b"KFB AREA IN CHILD:", key])?;
                self.p9999_abend()?;
            }
        }
        Ok(())
    }

    /// `3100-INSERT-PARENT-SEG-GSAM` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:300-315`).
    ///
    /// ```text
    ///        3100-INSERT-PARENT-SEG-GSAM.
    ///       *     DISPLAY 'IN 3100 INSERT-PARENT-SEG-GSAM'
    ///             CALL 'CBLTDLI'       USING  FUNC-ISRT
    ///                                         PASFLPCB
    ///                                         PENDING-AUTH-SUMMARY.
    ///       *        DISPLAY '***************************'
    ///       *        DISPLAY ' AFTER PARENT GSAM IMS CALL'
    ///       *        DISPLAY ' PASFL-DBDNAME : ' PASFL-DBDNAME
    ///       *        DISPLAY ' PASFL-PCB-PROCOPT : ' PASFL-PCB-PROCOPT
    ///       *        DISPLAY 'PCB STATUS: ' PASFL-PCB-STATUS
    ///       *        DISPLAY '***************************'
    ///                IF PASFL-PCB-STATUS NOT EQUAL TO SPACES
    ///                   DISPLAY 'GSAM PARENT FAIL :' PASFL-PCB-STATUS
    ///                   DISPLAY 'KFB AREA IN GSAM:' PASFL-KEYFB
    ///                   PERFORM 9999-ABEND
    ///                END-IF.
    /// ```
    fn p3100_insert_parent_seg_gsam(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        let mask = s.pasflpcb.as_bytes_mut();
        let from = s.pending_auth_summary.as_bytes_mut();
        self.ims.call(b"ISRT", PASFLPCB, mask, from, None)?;
        let status = self.s.pasflpcb.pasfl_pcb_status();
        if status != b"  " {
            let key = self.s.pasflpcb.pasfl_keyfb();
            let out = &mut self.out;
            display(out, &[b"GSAM PARENT FAIL :", status])?;
            display(out, &[b"KFB AREA IN GSAM:", key])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `3200-INSERT-CHILD-SEG-GSAM` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:319-334`).
    ///
    /// ```text
    ///        3200-INSERT-CHILD-SEG-GSAM.
    ///       *     DISPLAY 'IN 3200 INSERT-CHILD-SEG-GSAM'
    ///             CALL 'CBLTDLI'       USING  FUNC-ISRT
    ///                                         PADFLPCB
    ///                                         PENDING-AUTH-DETAILS.
    ///       *        DISPLAY '***************************'
    ///       *        DISPLAY ' AFTER CHILD GSAM IMS CALL'
    ///       *        DISPLAY 'PADFL-DBDNAME : ' PADFL-DBDNAME
    ///       *        DISPLAY 'PCB STATUS: ' PADFL-PCB-STATUS
    ///       *        DISPLAY 'PADFL-PCB-PROCOPT : ' PADFL-PCB-PROCOPT
    ///       *        DISPLAY '***************************'
    ///                IF PADFL-PCB-STATUS NOT EQUAL TO SPACES
    ///                   DISPLAY 'GSAM PARENT FAIL :' PADFL-PCB-STATUS
    ///                   DISPLAY 'KFB AREA IN GSAM:' PADFL-KEYFB
    ///                   PERFORM 9999-ABEND
    ///                END-IF.
    /// ```
    fn p3200_insert_child_seg_gsam(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        let mask = s.padflpcb.as_bytes_mut();
        let from = s.pending_auth_details.as_bytes_mut();
        self.ims.call(b"ISRT", PADFLPCB, mask, from, None)?;
        let status = self.s.padflpcb.padfl_pcb_status();
        if status != b"  " {
            let key = self.s.padflpcb.padfl_keyfb();
            let out = &mut self.out;
            display(out, &[b"GSAM PARENT FAIL :", status])?;
            display(out, &[b"KFB AREA IN GSAM:", key])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `4000-FILE-CLOSE` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:338-353`).
    ///
    /// ```text
    ///        4000-FILE-CLOSE.
    ///             DISPLAY 'CLOSING THE FILE'.
    ///       *     CLOSE OPFILE1.
    ///       *
    ///       *     IF WS-OUTFL1-STATUS =  SPACES OR '00'
    ///       *      CONTINUE
    ///       *     ELSE
    ///       *      DISPLAY 'ERROR IN CLOSING 1ST FILE:'WS-OUTFL1-STATUS
    ///       *     END-IF.
    ///       *     CLOSE OPFILE2.
    ///       *
    ///       *     IF WS-OUTFL2-STATUS =  SPACES OR '00'
    ///       *      CONTINUE
    ///       *     ELSE
    ///       *      DISPLAY 'ERROR IN CLOSING 2ND FILE:'WS-OUTFL2-STATUS
    ///       *     END-IF.
    /// ```
    fn p4000_file_close(&mut self) -> Result<(), End> {
        self.display(&[b"CLOSING THE FILE"])
    }

    /// `9999-ABEND` (`app-authorization-ims-db2-mq/cbl/DBUNLDGS.CBL:357-364`).
    ///
    /// ```text
    ///        9999-ABEND.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            DISPLAY 'DBUNLDGS ABENDING ...'
    ///
    ///            MOVE 16 TO RETURN-CODE
    ///            GOBACK.
    ///       *
    /// ```
    fn p9999_abend(&mut self) -> Result<(), End> {
        self.display(&[b"DBUNLDGS ABENDING ..."])?;
        self.return_code = 16;
        Err(End::Goback)
    }
}
