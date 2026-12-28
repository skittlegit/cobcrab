//! PAUDBLOD, CardDemo's the load of the pending authorizations database from two files,
//! ported to Rust from `app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL`.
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
//! The program loads CardDemo's IMS database of card authorizations that wait to
//! be settled: a summary per account (PAUTSUM0) from INFILE1, then the
//! authorizations (PAUTDTL1) from INFILE2, each under the account whose number
//! it starts with. Its DL/I runs on `cobol-ims`, a model of IMS.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - an authorization whose account is not in the database is dropped, and
//!   the run ends with return code 0: the check of the GU that looks for the
//!   account is inside the branch for one that found it (the END-IF at line
//!   308 is missing);
//! - so is one whose account number is not numeric;
//! - a segment that is there already is kept, and the run goes on;
//! - it ends with return code 16, not an abend, on a DL/I status it does not
//!   expect; what it loaded until then stays.

pub mod generated;

use cobol_ims::Ims;
use cobol_record::files::{OpenMode, SequentialFile};
use cobol_record::runtime::display;
pub use cobol_record::runtime::{exit_code, Clock, Stop};
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// PAUTBPCB's number in the PSB.
const PAUTBPCB: usize = 2;

/// Where QUAL-SSA-KEY-VALUE is in ROOT-QUAL-SSA.
const KEY_VALUE: std::ops::Range<usize> = 19..25;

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
    infile1: SequentialFile,
    infile2: SequentialFile,
    s: Storage,
    end_root_seg_file: bool,
    end_child_seg_file: bool,
    return_code: i32,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM, which is the region controller's.
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        let ims = files::ims(&files);
        let mut s = Storage::new(parm);
        ims.pcb(PAUTBPCB, s.pautbpcb.as_bytes_mut());
        Program {
            out,
            clock,
            ims,
            infile1: files::infile1(&files),
            infile2: files::infile2(&files),
            s,
            end_root_seg_file: false,
            end_child_seg_file: false,
            return_code: 0,
        }
    }

    /// The run, from the PROCEDURE DIVISION (line 164) to GOBACK or an abend:
    /// RETURN-CODE. Files still open are closed, as libcob closes them.
    pub fn run(&mut self) -> Result<i32, Stop> {
        let done = self.main_para();
        self.infile1.close();
        self.infile2.close();
        match done {
            Ok(()) | Err(End::Goback) => Ok(self.return_code),
            Err(End::Stop(stop)) => Err(stop),
        }
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), End> {
        Ok(display(&mut self.out, items)?)
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:169-189`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///       *     DISPLAY 'CHECK PROG PCB:' PAUTBPCB.
    ///             ENTRY 'DLITCBL'                 USING PAUTBPCB.
    ///
    ///             DISPLAY 'STARTING PAUDBLOD'.
    ///       *
    ///            PERFORM 1000-INITIALIZE                THRU 1000-EXIT
    ///       *
    ///            PERFORM 2000-READ-ROOT-SEG-FILE        THRU 2000-EXIT
    ///            UNTIL   END-ROOT-SEG-FILE  = 'Y'
    ///
    ///            PERFORM 3000-READ-CHILD-SEG-FILE       THRU 3000-EXIT
    ///            UNTIL   END-CHILD-SEG-FILE = 'Y'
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
        self.display(&[b"STARTING PAUDBLOD"])?;
        self.p1000_initialize()?;
        while !self.end_root_seg_file {
            self.p2000_read_root_seg_file()?;
        }
        while !self.end_child_seg_file {
            self.p3000_read_child_seg_file()?;
        }
        self.p4000_file_close()
    }

    /// `1000-INITIALIZE` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:190-217`).
    ///
    /// ```text
    ///        1000-INITIALIZE.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            ACCEPT CURRENT-DATE     FROM DATE
    ///            ACCEPT CURRENT-YYDDD    FROM DAY
    ///
    ///            DISPLAY '*-------------------------------------*'
    ///            DISPLAY 'TODAYS DATE            :' CURRENT-DATE
    ///            DISPLAY ' '
    ///
    ///            .
    ///            OPEN INPUT  INFILE1
    ///            IF WS-INFIL1-STATUS =  SPACES OR '00'
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR IN OPENING INFILE1:' WS-INFIL1-STATUS
    ///               PERFORM 9999-ABEND
    ///            END-IF
    ///       *
    ///            OPEN INPUT INFILE2
    ///            IF WS-INFIL2-STATUS =  SPACES OR '00'
    ///               CONTINUE
    ///            ELSE
    ///               DISPLAY 'ERROR IN OPENING INFILE2:' WS-INFIL2-STATUS
    ///               PERFORM 9999-ABEND
    ///            END-IF.
    ///       *
    ///       *
    /// ```
    fn p1000_initialize(&mut self) -> Result<(), End> {
        self.display(&[b"*-------------------------------------*"])?;
        let today = self.clock.date();
        self.display(&[b"TODAYS DATE            :", &today])?;
        self.display(&[b" "])?;
        let status = self.infile1.open(OpenMode::Input);
        if !status.is_ok() {
            self.display(&[b"ERROR IN OPENING INFILE1:", status.as_bytes()])?;
            self.p9999_abend()?;
        }
        let status = self.infile2.open(OpenMode::Input);
        if !status.is_ok() {
            self.display(&[b"ERROR IN OPENING INFILE2:", status.as_bytes()])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `2000-READ-ROOT-SEG-FILE` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:222-237`).
    ///
    /// ```text
    ///        2000-READ-ROOT-SEG-FILE.
    ///       *----------------------------------------------------------------*
    ///       *
    ///       *     DISPLAY 'IN 2000 READ ROOT SEG FILE PARA'
    ///             READ INFILE1
    ///
    ///             IF WS-INFIL1-STATUS =  SPACES OR '00'
    ///                MOVE INFIL1-REC TO PENDING-AUTH-SUMMARY
    ///                PERFORM 2100-INSERT-ROOT-SEG THRU 2100-EXIT
    ///             ELSE
    ///                IF WS-INFIL1-STATUS = '10'
    ///                   MOVE 'Y' TO END-ROOT-SEG-FILE
    ///                ELSE
    ///                   DISPLAY 'ERROR READING ROOT SEG INFILE'
    ///                END-IF
    ///             END-IF.
    /// ```
    fn p2000_read_root_seg_file(&mut self) -> Result<(), End> {
        let status = self.infile1.read_next(self.s.infil1_rec.as_bytes_mut());
        if status.is_ok() {
            let summary = self.s.infil1_rec.as_bytes();
            self.s
                .pending_auth_summary
                .set_pending_auth_summary(summary);
            self.p2100_insert_root_seg()?;
        } else if status.as_bytes() == b"10" {
            self.end_root_seg_file = true;
        } else {
            self.display(&[b"ERROR READING ROOT SEG INFILE"])?;
        }
        Ok(())
    }

    /// `2100-INSERT-ROOT-SEG` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:242-263`).
    ///
    /// ```text
    ///        2100-INSERT-ROOT-SEG.
    ///
    ///             CALL 'CBLTDLI'       USING  FUNC-ISRT
    ///                                         PAUTBPCB
    ///                                         PENDING-AUTH-SUMMARY
    ///                                         ROOT-UNQUAL-SSA.
    ///             DISPLAY ' *******************************'
    ///       *     DISPLAY ' AFTER THE ROOT SEG INSERT CALL '
    ///       *     DISPLAY 'PCB STATU: ' PAUT-PCB-STATUS
    ///       *     DISPLAY 'SEG NAME : ' PAUT-SEG-NAME
    ///             DISPLAY ' *******************************'
    ///             IF PAUT-PCB-STATUS = SPACES
    ///                DISPLAY 'ROOT INSERT SUCCESS    '
    ///             END-IF
    ///             IF PAUT-PCB-STATUS = 'II'
    ///                DISPLAY 'ROOT SEGMENT ALREADY IN DB'
    ///             END-IF
    ///             IF PAUT-PCB-STATUS NOT EQUAL TO  SPACES AND 'II'
    ///                   DISPLAY 'ROOT INSERT FAILED  :' PAUT-PCB-STATUS
    ///                   PERFORM 9999-ABEND
    ///             END-IF
    ///             .
    /// ```
    fn p2100_insert_root_seg(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        self.ims.call(
            b"ISRT",
            PAUTBPCB,
            s.pautbpcb.as_bytes_mut(),
            s.pending_auth_summary.as_bytes_mut(),
            Some(s.root_unqual_ssa.as_bytes()),
        )?;
        self.display(&[b" *******************************"])?;
        self.display(&[b" *******************************"])?;
        match self.s.pautbpcb.paut_pcb_status() {
            b"  " => self.display(&[b"ROOT INSERT SUCCESS    "]),
            b"II" => self.display(&[b"ROOT SEGMENT ALREADY IN DB"]),
            status => {
                display(&mut self.out, &[b"ROOT INSERT FAILED  :", status])?;
                self.p9999_abend()
            }
        }
    }

    /// `3000-READ-CHILD-SEG-FILE` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:269-289`).
    ///
    /// ```text
    ///        3000-READ-CHILD-SEG-FILE.
    ///       *----------------------------------------------------------------*
    ///       *     DISPLAY 'IN 3000 READ CHILD SEG FILE PARA'
    ///             READ INFILE2
    ///
    ///             IF WS-INFIL2-STATUS =  SPACES OR '00'
    ///                IF ROOT-SEG-KEY IS NUMERIC
    ///       *        DISPLAY 'GNGTO ROOT SEG KEY'
    ///                MOVE ROOT-SEG-KEY  TO QUAL-SSA-KEY-VALUE
    ///       *        DISPLAY 'ROOT-SEG-KEY : '    QUAL-SSA-KEY-VALUE
    ///       *        DISPLAY 'MOVED ROOT SEG KEY'
    ///                MOVE CHILD-SEG-REC TO PENDING-AUTH-DETAILS
    ///                PERFORM 3100-INSERT-CHILD-SEG THRU 3100-EXIT
    ///                END-IF
    ///             ELSE
    ///                IF WS-INFIL2-STATUS = '10'
    ///                   MOVE 'Y' TO END-CHILD-SEG-FILE
    ///                ELSE
    ///                   DISPLAY 'ERROR READING CHILD SEG INFILE'
    ///                END-IF
    ///             END-IF.
    /// ```
    fn p3000_read_child_seg_file(&mut self) -> Result<(), End> {
        let status = self.infile2.read_next(self.s.infil2_rec.as_bytes_mut());
        if status.is_ok() {
            let account = &self.s.infil2_rec.as_bytes()[..6];
            if numeric(account) {
                self.s.root_qual_ssa.as_bytes_mut()[KEY_VALUE].copy_from_slice(account);
                let detail = self.s.infil2_rec.child_seg_rec();
                self.s.pending_auth_details.set_pending_auth_details(detail);
                self.p3100_insert_child_seg()?;
            }
        } else if status.as_bytes() == b"10" {
            self.end_child_seg_file = true;
        } else {
            self.display(&[b"ERROR READING CHILD SEG INFILE"])?;
        }
        Ok(())
    }

    /// `3100-INSERT-CHILD-SEG` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:292-314`).
    ///
    /// ```text
    ///        3100-INSERT-CHILD-SEG.
    ///       *
    ///       *     DISPLAY 'IN 3100 INSERT CHILD SEG PARA'
    ///             INITIALIZE PAUT-PCB-STATUS
    ///             CALL 'CBLTDLI'       USING  FUNC-GU
    ///                                         PAUTBPCB
    ///                                         PENDING-AUTH-SUMMARY
    ///                                         ROOT-QUAL-SSA.
    ///                DISPLAY '***************************'
    ///       *        DISPLAY ' AFTER ROOT SEG GU CALL    '
    ///       *        DISPLAY 'PCB STATU: ' PAUT-PCB-STATUS
    ///       *        DISPLAY 'SEG NAME : ' PAUT-SEG-NAME
    ///                DISPLAY '***************************'
    ///                IF PAUT-PCB-STATUS = SPACES
    ///                   DISPLAY 'GU CALL TO ROOT SEG SUCCESS'
    ///       *           ADD 2 TO PA-AUTH-DATE-9C
    ///       *           ADD 2 TO PA-AUTH-TIME-9C
    ///                   PERFORM 3200-INSERT-IMS-CALL  THRU 3200-EXIT
    ///                IF PAUT-PCB-STATUS NOT EQUAL TO  SPACES AND 'II'
    ///                   DISPLAY 'ROOT GU CALL FAIL:' PAUT-PCB-STATUS
    ///                   DISPLAY 'KFB AREA IN CHILD:' PAUT-KEYFB
    ///                     PERFORM 9999-ABEND
    ///                END-IF.
    /// ```
    fn p3100_insert_child_seg(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        self.ims.call(
            b"GU  ",
            PAUTBPCB,
            s.pautbpcb.as_bytes_mut(),
            s.pending_auth_summary.as_bytes_mut(),
            Some(s.root_qual_ssa.as_bytes()),
        )?;
        self.display(&[b"***************************"])?;
        self.display(&[b"***************************"])?;
        if self.s.pautbpcb.paut_pcb_status() == b"  " {
            self.display(&[b"GU CALL TO ROOT SEG SUCCESS"])?;
            self.p3200_insert_ims_call()?;
            // The test of a GU that failed is in here too, where the status is
            // the insert's, one 3200 let pass: it is never true.
        }
        Ok(())
    }

    /// `3200-INSERT-IMS-CALL` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:318-336`).
    ///
    /// ```text
    ///        3200-INSERT-IMS-CALL.
    ///       *
    ///       *     DISPLAY 'IN 3200 INSERT CALL'
    ///                   CALL 'CBLTDLI' USING  FUNC-ISRT
    ///                                         PAUTBPCB
    ///                                         PENDING-AUTH-DETAILS
    ///                                         CHILD-UNQUAL-SSA.
    ///
    ///             IF PAUT-PCB-STATUS = SPACES
    ///                DISPLAY 'CHILD SEGMENT INSERTED SUCCESS'
    ///             END-IF
    ///             IF PAUT-PCB-STATUS = 'II'
    ///                DISPLAY 'CHILD SEGMENT ALREADY IN DB'
    ///             END-IF
    ///             IF PAUT-PCB-STATUS NOT EQUAL TO  SPACES AND 'II'
    ///                   DISPLAY 'INSERT CALL FAIL FOR CHILD:' PAUT-PCB-STATUS
    ///                   DISPLAY 'KFB AREA IN CHILD:' PAUT-KEYFB
    ///                     PERFORM 9999-ABEND
    ///             END-IF.
    /// ```
    fn p3200_insert_ims_call(&mut self) -> Result<(), End> {
        let s = &mut self.s;
        self.ims.call(
            b"ISRT",
            PAUTBPCB,
            s.pautbpcb.as_bytes_mut(),
            s.pending_auth_details.as_bytes_mut(),
            Some(s.child_unqual_ssa.as_bytes()),
        )?;
        let pcb = &self.s.pautbpcb;
        let out = &mut self.out;
        match pcb.paut_pcb_status() {
            b"  " => display(out, &[b"CHILD SEGMENT INSERTED SUCCESS"])?,
            b"II" => display(out, &[b"CHILD SEGMENT ALREADY IN DB"])?,
            status => {
                display(out, &[b"INSERT CALL FAIL FOR CHILD:", status])?;
                display(out, &[b"KFB AREA IN CHILD:", pcb.paut_keyfb()])?;
                self.p9999_abend()?;
            }
        }
        Ok(())
    }

    /// `4000-FILE-CLOSE` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:341-356`).
    ///
    /// ```text
    ///        4000-FILE-CLOSE.
    ///             DISPLAY 'CLOSING THE FILE'
    ///             CLOSE INFILE1.
    ///
    ///             IF WS-INFIL1-STATUS =  SPACES OR '00'
    ///              CONTINUE
    ///             ELSE
    ///              DISPLAY 'ERROR IN CLOSING 1ST FILE:'WS-INFIL1-STATUS
    ///             END-IF.
    ///             CLOSE INFILE2.
    ///
    ///             IF WS-INFIL2-STATUS =  SPACES OR '00'
    ///              CONTINUE
    ///             ELSE
    ///              DISPLAY 'ERROR IN CLOSING 2ND FILE:'WS-INFIL2-STATUS
    ///             END-IF.
    /// ```
    fn p4000_file_close(&mut self) -> Result<(), End> {
        self.display(&[b"CLOSING THE FILE"])?;
        let status = self.infile1.close();
        if !status.is_ok() {
            self.display(&[b"ERROR IN CLOSING 1ST FILE:", status.as_bytes()])?;
        }
        let status = self.infile2.close();
        if !status.is_ok() {
            self.display(&[b"ERROR IN CLOSING 2ND FILE:", status.as_bytes()])?;
        }
        Ok(())
    }

    /// `9999-ABEND` (`app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:360-367`).
    ///
    /// ```text
    ///        9999-ABEND.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            DISPLAY 'IMS LOAD ABENDING ...'
    ///
    ///            MOVE 16 TO RETURN-CODE
    ///            GOBACK.
    ///       *
    /// ```
    fn p9999_abend(&mut self) -> Result<(), End> {
        self.display(&[b"IMS LOAD ABENDING ..."])?;
        self.return_code = 16;
        Err(End::Goback)
    }
}
