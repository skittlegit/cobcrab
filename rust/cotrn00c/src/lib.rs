//! COTRN00C, an online (CICS) program, ported to Rust from
//! `cbl/COTRN00C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{blank, literal};
use generated::records::cotrn0ai::Cotrn0ai;
use generated::records::cotrn0ao::Cotrn0ao;

/// The selection and the id on each line of the screen.
type Get = fn(&Cotrn0ai) -> &[u8];
const SELECTIONS: [(Get, Get); 10] = [
    (Cotrn0ai::sel0001i, Cotrn0ai::trnid01i),
    (Cotrn0ai::sel0002i, Cotrn0ai::trnid02i),
    (Cotrn0ai::sel0003i, Cotrn0ai::trnid03i),
    (Cotrn0ai::sel0004i, Cotrn0ai::trnid04i),
    (Cotrn0ai::sel0005i, Cotrn0ai::trnid05i),
    (Cotrn0ai::sel0006i, Cotrn0ai::trnid06i),
    (Cotrn0ai::sel0007i, Cotrn0ai::trnid07i),
    (Cotrn0ai::sel0008i, Cotrn0ai::trnid08i),
    (Cotrn0ai::sel0009i, Cotrn0ai::trnid09i),
    (Cotrn0ai::sel0010i, Cotrn0ai::trnid10i),
];

/// A transaction's id, date, description and amount, on each line of the
/// screen.
type Set = fn(&mut Cotrn0ai, &[u8]);
const LINES: [[Set; 4]; 10] = [
    [
        Cotrn0ai::set_trnid01i,
        Cotrn0ai::set_tdate01i,
        Cotrn0ai::set_tdesc01i,
        Cotrn0ai::set_tamt001i,
    ],
    [
        Cotrn0ai::set_trnid02i,
        Cotrn0ai::set_tdate02i,
        Cotrn0ai::set_tdesc02i,
        Cotrn0ai::set_tamt002i,
    ],
    [
        Cotrn0ai::set_trnid03i,
        Cotrn0ai::set_tdate03i,
        Cotrn0ai::set_tdesc03i,
        Cotrn0ai::set_tamt003i,
    ],
    [
        Cotrn0ai::set_trnid04i,
        Cotrn0ai::set_tdate04i,
        Cotrn0ai::set_tdesc04i,
        Cotrn0ai::set_tamt004i,
    ],
    [
        Cotrn0ai::set_trnid05i,
        Cotrn0ai::set_tdate05i,
        Cotrn0ai::set_tdesc05i,
        Cotrn0ai::set_tamt005i,
    ],
    [
        Cotrn0ai::set_trnid06i,
        Cotrn0ai::set_tdate06i,
        Cotrn0ai::set_tdesc06i,
        Cotrn0ai::set_tamt006i,
    ],
    [
        Cotrn0ai::set_trnid07i,
        Cotrn0ai::set_tdate07i,
        Cotrn0ai::set_tdesc07i,
        Cotrn0ai::set_tamt007i,
    ],
    [
        Cotrn0ai::set_trnid08i,
        Cotrn0ai::set_tdate08i,
        Cotrn0ai::set_tdesc08i,
        Cotrn0ai::set_tamt008i,
    ],
    [
        Cotrn0ai::set_trnid09i,
        Cotrn0ai::set_tdate09i,
        Cotrn0ai::set_tdesc09i,
        Cotrn0ai::set_tamt009i,
    ],
    [
        Cotrn0ai::set_trnid10i,
        Cotrn0ai::set_tdate10i,
        Cotrn0ai::set_tdesc10i,
        Cotrn0ai::set_tamt010i,
    ],
];
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COTRN00C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COTRN00C.cbl:94`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        // MAIN-PARA ends with RETURN: control never falls through it.
        self.main_para()
    }

    /// `CDEMO-PGM-REENTER`.
    fn reenter(&self) -> bool {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole() == 1
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Cotrn0ao)) {
        let mut view = self.s.cotrn0ao();
        change(&mut view);
        self.s.set_cotrn0ao(&view);
    }

    /// RESP and RESP2 of a command into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) {
        self.s.ws_variables.set_ws_resp_cd(&literal(resp));
        self.s.ws_variables.set_ws_reas_cd(&literal(0));
    }

    /// `MOVE ... TO WS-MESSAGE`.
    fn message(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_message(text);
    }

    /// `MOVE 'Y' TO WS-ERR-FLG` and a message.
    fn error(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_err_flg(b"Y");
        self.message(text);
    }

    /// `ERR-FLG-ON`.
    fn err_flg_on(&self) -> bool {
        self.s.ws_variables.ws_err_flg() == b"Y"
    }

    /// `DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD`.
    fn display_resp(&mut self) {
        let v = &self.s.ws_variables;
        let shown = [v.ws_resp_cd(), v.ws_reas_cd()].map(|n| n.map(|n| n.display()));
        let [Ok(resp), Ok(reas)] = shown else {
            unreachable!("WS-RESP-CD and WS-REAS-CD hold what a command left")
        };
        self.cics
            .display(&[b"RESP:", resp.as_bytes(), b"REAS:", reas.as_bytes()]);
    }

    /// `CDEMO-CT00-PAGE-NUM`.
    fn page_num(&self) -> i64 {
        self.s
            .carddemo_commarea
            .cdemo_ct00_page_num_stored()
            .whole()
    }

    /// ADD to it, or SUBTRACT: high-order digits are lost.
    fn turn_page(&mut self, pages: i64) {
        let c = &mut self.s.carddemo_commarea;
        let page = c.cdemo_ct00_page_num_stored().operand() + pages;
        c.set_cdemo_ct00_page_num(&literal(page));
    }

    /// `MOVE CDEMO-CT00-PAGE-NUM TO PAGENUMI`.
    fn show_page(&mut self) {
        let page = self.s.carddemo_commarea.cdemo_ct00_page_num_stored();
        self.s.cotrn0ai.set_pagenumi(&page.bytes);
    }

    /// A page was found full, or not: `NEXT-PAGE-YES`, `NEXT-PAGE-NO`.
    fn set_next_page(&mut self, yes: bool) {
        let flag = if yes { b"Y" } else { b"N" };
        self.s.carddemo_commarea.set_cdemo_ct00_next_page_flg(flag);
    }

    /// Neither the end of the file nor an error yet.
    fn reading(&self) -> bool {
        self.s.ws_variables.ws_transact_eof() == b"N" && !self.err_flg_on()
    }

    /// XCTL to the program that shows or changes the record chosen.
    fn go_to(&mut self, program: &[u8]) -> Result<(), Leave> {
        self.s.carddemo_commarea.set_cdemo_to_program(program);
        self.return_to_prev_screen()
    }

    /// `MAIN-PARA` (`cbl/COTRN00C.cbl:95-145`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///            SET TRANSACT-NOT-EOF TO TRUE
    ///            SET NEXT-PAGE-NO TO TRUE
    ///            SET SEND-ERASE-YES TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COTRN0AO
    ///
    ///            MOVE -1       TO TRNIDINL OF COTRN0AI
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COTRN0AO
    ///                    PERFORM PROCESS-ENTER-KEY
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-TRNLST-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            MOVE 'COMEN01C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF7
    ///                            PERFORM PROCESS-PF7-KEY
    ///                        WHEN DFHPF8
    ///                            PERFORM PROCESS-PF8-KEY
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-TRNLST-SCREEN
    ///                    END-EVALUATE
    ///                END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-ENTER-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        self.s.ws_variables.set_ws_err_flg(b"N");
        self.s.ws_variables.set_ws_transact_eof(b"N");
        self.set_next_page(false);
        self.s.ws_variables.set_ws_send_erase_flg(b"Y");
        self.message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        self.s.cotrn0ai.set_trnidinl(&literal(-1));
        if self.cics.eib.calen() == 0 {
            self.s.carddemo_commarea.set_cdemo_to_program(b"COSGN00C");
            self.return_to_prev_screen()?;
        } else {
            self.s
                .carddemo_commarea
                .set_carddemo_commarea(&self.commarea);
            if !self.reenter() {
                self.s.carddemo_commarea.set_cdemo_pgm_context(&literal(1));
                self.out(|o| o.as_bytes_mut().fill(0));
                self.process_enter_key()?;
                self.send_trnlst_screen()?;
            } else {
                self.receive_trnlst_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COMEN01C");
                        self.return_to_prev_screen()?;
                    }
                    "PF7" => self.process_pf7_key()?,
                    "PF8" => self.process_pf8_key()?,
                    _ => {
                        self.s.cotrn0ai.set_trnidinl(&literal(-1));
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_trnlst_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COTRN00C.cbl:146-233`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            EVALUATE TRUE
    ///                WHEN SEL0001I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0001I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID01I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0002I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0002I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID02I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0003I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0003I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID03I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0004I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0004I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID04I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0005I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0005I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID05I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0006I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0006I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID06I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0007I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0007I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID07I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0008I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0008I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID08I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0009I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0009I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID09I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN SEL0010I OF COTRN0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0010I OF COTRN0AI TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE TRNID10I OF COTRN0AI TO CDEMO-CT00-TRN-SELECTED
    ///                WHEN OTHER
    ///                    MOVE SPACES   TO CDEMO-CT00-TRN-SEL-FLG
    ///                    MOVE SPACES   TO CDEMO-CT00-TRN-SELECTED
    ///            END-EVALUATE
    ///            IF (CDEMO-CT00-TRN-SEL-FLG NOT = SPACES AND LOW-VALUES) AND
    ///               (CDEMO-CT00-TRN-SELECTED NOT = SPACES AND LOW-VALUES)
    ///                EVALUATE CDEMO-CT00-TRN-SEL-FLG
    ///                    WHEN 'S'
    ///                    WHEN 's'
    ///                         MOVE 'COTRN01C'   TO CDEMO-TO-PROGRAM
    ///                         MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                         MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                         MOVE 0        TO CDEMO-PGM-CONTEXT
    ///                         EXEC CICS
    ///                             XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                             COMMAREA(CARDDEMO-COMMAREA)
    ///                         END-EXEC
    ///                    WHEN OTHER
    ///       *                SET TRANSACT-EOF TO TRUE
    ///                        MOVE
    ///                        'Invalid selection. Valid value is S' TO
    ///                                        WS-MESSAGE
    ///                        MOVE -1       TO TRNIDINL OF COTRN0AI
    ///       *                PERFORM SEND-TRNLST-SCREEN
    ///                END-EVALUATE
    ///            END-IF
    ///
    ///            IF TRNIDINI OF COTRN0AI = SPACES OR LOW-VALUES
    ///                MOVE LOW-VALUES TO TRAN-ID
    ///            ELSE
    ///                IF TRNIDINI  OF COTRN0AI IS NUMERIC
    ///                    MOVE TRNIDINI  OF COTRN0AI    TO TRAN-ID
    ///                ELSE
    ///                    MOVE 'Y'                       TO WS-ERR-FLG
    ///                    MOVE
    ///                    'Tran ID must be Numeric ...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1                 TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///                END-IF
    ///            END-IF
    ///
    ///            MOVE -1       TO TRNIDINL OF COTRN0AI
    ///
    ///
    ///            MOVE 0       TO CDEMO-CT00-PAGE-NUM
    ///            PERFORM PROCESS-PAGE-FORWARD
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE SPACE   TO TRNIDINO  OF COTRN0AO
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PF7-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let i = &self.s.cotrn0ai;
        let c = &mut self.s.carddemo_commarea;
        let chosen = SELECTIONS
            .iter()
            .find(|(selection, _)| !blank(selection(i)));
        if let Some((selection, id)) = chosen {
            c.set_cdemo_ct00_trn_sel_flg(selection(i));
            c.set_cdemo_ct00_trn_selected(id(i));
        } else {
            c.set_cdemo_ct00_trn_sel_flg(b" ");
            c.set_cdemo_ct00_trn_selected(b" ");
        }
        if !blank(c.cdemo_ct00_trn_sel_flg()) && !blank(c.cdemo_ct00_trn_selected()) {
            match c.cdemo_ct00_trn_sel_flg() {
                b"S" | b"s" => self.go_to(b"COTRN01C")?,
                _ => {
                    // The screen goes out later, if nothing replaces it.
                    self.message(b"Invalid selection. Valid value is S");
                    self.s.cotrn0ai.set_trnidinl(&literal(-1));
                }
            }
        }

        let id = self.s.cotrn0ai.trnidini();
        if blank(id) {
            self.s.tran_record.set_tran_id(&[0; 16]);
        } else if id.iter().all(u8::is_ascii_digit) {
            self.s.tran_record.set_tran_id(id);
        } else {
            self.error(b"Tran ID must be Numeric ...");
            self.s.cotrn0ai.set_trnidinl(&literal(-1));
            self.send_trnlst_screen()?;
        }
        self.s.cotrn0ai.set_trnidinl(&literal(-1));
        self.s
            .carddemo_commarea
            .set_cdemo_ct00_page_num(&literal(0));
        self.process_page_forward()?;
        if !self.err_flg_on() {
            self.out(|o| o.set_trnidino(b" "));
        }
        Ok(())
    }

    /// `PROCESS-PF7-KEY` (`cbl/COTRN00C.cbl:234-256`).
    ///
    /// ```text
    ///        PROCESS-PF7-KEY.
    ///
    ///            IF CDEMO-CT00-TRNID-FIRST = SPACES OR LOW-VALUES
    ///                MOVE LOW-VALUES TO TRAN-ID
    ///            ELSE
    ///                MOVE CDEMO-CT00-TRNID-FIRST TO TRAN-ID
    ///            END-IF
    ///
    ///            SET NEXT-PAGE-YES TO TRUE
    ///            MOVE -1       TO TRNIDINL OF COTRN0AI
    ///
    ///            IF CDEMO-CT00-PAGE-NUM > 1
    ///                PERFORM PROCESS-PAGE-BACKWARD
    ///            ELSE
    ///                MOVE 'You are already at the top of the page...' TO
    ///                                WS-MESSAGE
    ///                SET SEND-ERASE-NO TO TRUE
    ///                PERFORM SEND-TRNLST-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PF8-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_pf7_key(&mut self) -> Result<(), Leave> {
        let first = self.s.carddemo_commarea.cdemo_ct00_trnid_first();
        if blank(first) {
            self.s.tran_record.set_tran_id(&[0; 16]);
        } else {
            self.s.tran_record.set_tran_id(first);
        }
        self.set_next_page(true);
        self.s.cotrn0ai.set_trnidinl(&literal(-1));
        if self.page_num() > 1 {
            self.process_page_backward()
        } else {
            self.message(b"You are already at the top of the page...");
            self.s.ws_variables.set_ws_send_erase_flg(b"N");
            self.send_trnlst_screen()
        }
    }

    /// `PROCESS-PF8-KEY` (`cbl/COTRN00C.cbl:257-278`).
    ///
    /// ```text
    ///        PROCESS-PF8-KEY.
    ///
    ///            IF CDEMO-CT00-TRNID-LAST = SPACES OR LOW-VALUES
    ///                MOVE HIGH-VALUES TO TRAN-ID
    ///            ELSE
    ///                MOVE CDEMO-CT00-TRNID-LAST TO TRAN-ID
    ///            END-IF
    ///
    ///            MOVE -1       TO TRNIDINL OF COTRN0AI
    ///
    ///            IF NEXT-PAGE-YES
    ///                PERFORM PROCESS-PAGE-FORWARD
    ///            ELSE
    ///                MOVE 'You are already at the bottom of the page...' TO
    ///                                WS-MESSAGE
    ///                SET SEND-ERASE-NO TO TRUE
    ///                PERFORM SEND-TRNLST-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PAGE-FORWARD
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_pf8_key(&mut self) -> Result<(), Leave> {
        let last = self.s.carddemo_commarea.cdemo_ct00_trnid_last();
        if blank(last) {
            self.s.tran_record.set_tran_id(&[0xFF; 16]);
        } else {
            self.s.tran_record.set_tran_id(last);
        }
        self.s.cotrn0ai.set_trnidinl(&literal(-1));
        if self.s.carddemo_commarea.cdemo_ct00_next_page_flg() == b"Y" {
            self.process_page_forward()
        } else {
            self.message(b"You are already at the bottom of the page...");
            self.s.ws_variables.set_ws_send_erase_flg(b"N");
            self.send_trnlst_screen()
        }
    }

    /// `PROCESS-PAGE-FORWARD` (`cbl/COTRN00C.cbl:279-332`).
    ///
    /// ```text
    ///        PROCESS-PAGE-FORWARD.
    ///
    ///            PERFORM STARTBR-TRANSACT-FILE
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                IF EIBAID NOT = DFHENTER AND DFHPF7 AND DFHPF3
    ///                    PERFORM READNEXT-TRANSACT-FILE
    ///                END-IF
    ///
    ///                IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                   PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 10
    ///                       PERFORM INITIALIZE-TRAN-DATA
    ///                   END-PERFORM
    ///                END-IF
    ///
    ///                MOVE 1             TO  WS-IDX
    ///
    ///                PERFORM UNTIL WS-IDX >= 11 OR TRANSACT-EOF OR ERR-FLG-ON
    ///                    PERFORM READNEXT-TRANSACT-FILE
    ///                    IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                        PERFORM POPULATE-TRAN-DATA
    ///                        COMPUTE WS-IDX = WS-IDX + 1
    ///                    END-IF
    ///                END-PERFORM
    ///
    ///                IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                    COMPUTE CDEMO-CT00-PAGE-NUM =
    ///                            CDEMO-CT00-PAGE-NUM + 1
    ///                    PERFORM READNEXT-TRANSACT-FILE
    ///                    IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                        SET NEXT-PAGE-YES TO TRUE
    ///                    ELSE
    ///                        SET NEXT-PAGE-NO TO TRUE
    ///                    END-IF
    ///                ELSE
    ///                    SET NEXT-PAGE-NO TO TRUE
    ///                    IF WS-IDX > 1
    ///                        COMPUTE CDEMO-CT00-PAGE-NUM = CDEMO-CT00-PAGE-NUM
    ///                         + 1
    ///                    END-IF
    ///                END-IF
    ///
    ///                PERFORM ENDBR-TRANSACT-FILE
    ///
    ///                MOVE CDEMO-CT00-PAGE-NUM TO PAGENUMI  OF COTRN0AI
    ///                MOVE SPACE   TO TRNIDINO  OF COTRN0AO
    ///                PERFORM SEND-TRNLST-SCREEN
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PAGE-BACKWARD
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_page_forward(&mut self) -> Result<(), Leave> {
        self.startbr_transact_file()?;
        if self.err_flg_on() {
            return Ok(());
        }
        if !matches!(self.cics.eib.key(), "ENTER" | "PF7" | "PF3") {
            self.readnext_transact_file()?;
        }
        if self.reading() {
            for idx in 1..=10 {
                self.initialize_tran_data(idx)?;
            }
        }
        // WS-IDX, the line of the screen filled next.
        let mut idx = 1;
        while idx < 11 && self.reading() {
            self.readnext_transact_file()?;
            if self.reading() {
                self.populate_tran_data(idx)?;
                idx += 1;
            }
        }
        if self.reading() {
            self.turn_page(1);
            self.readnext_transact_file()?;
            let more = self.reading();
            self.set_next_page(more);
        } else {
            self.set_next_page(false);
            if idx > 1 {
                self.turn_page(1);
            }
        }
        self.endbr_transact_file()?;
        self.show_page();
        self.out(|o| o.set_trnidino(b" "));
        self.send_trnlst_screen()
    }

    /// `PROCESS-PAGE-BACKWARD` (`cbl/COTRN00C.cbl:333-380`).
    ///
    /// ```text
    ///        PROCESS-PAGE-BACKWARD.
    ///
    ///            PERFORM STARTBR-TRANSACT-FILE
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                IF EIBAID NOT = DFHENTER AND DFHPF8
    ///                    PERFORM READPREV-TRANSACT-FILE
    ///                END-IF
    ///
    ///                IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                   PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 10
    ///                      PERFORM INITIALIZE-TRAN-DATA
    ///                   END-PERFORM
    ///                END-IF
    ///
    ///                MOVE 10          TO  WS-IDX
    ///
    ///                PERFORM UNTIL WS-IDX <= 0 OR TRANSACT-EOF OR ERR-FLG-ON
    ///                    PERFORM READPREV-TRANSACT-FILE
    ///                    IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                        PERFORM POPULATE-TRAN-DATA
    ///                        COMPUTE WS-IDX = WS-IDX - 1
    ///                    END-IF
    ///                END-PERFORM
    ///
    ///                IF TRANSACT-NOT-EOF AND ERR-FLG-OFF
    ///                   PERFORM READPREV-TRANSACT-FILE
    ///                   IF NEXT-PAGE-YES
    ///                      IF TRANSACT-NOT-EOF AND ERR-FLG-OFF AND
    ///                         CDEMO-CT00-PAGE-NUM > 1
    ///                         SUBTRACT 1 FROM CDEMO-CT00-PAGE-NUM
    ///                      ELSE
    ///                         MOVE 1 TO CDEMO-CT00-PAGE-NUM
    ///                      END-IF
    ///                   END-IF
    ///                END-IF
    ///
    ///                PERFORM ENDBR-TRANSACT-FILE
    ///
    ///                MOVE CDEMO-CT00-PAGE-NUM TO PAGENUMI  OF COTRN0AI
    ///                PERFORM SEND-TRNLST-SCREEN
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-TRAN-DATA
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_page_backward(&mut self) -> Result<(), Leave> {
        self.startbr_transact_file()?;
        if self.err_flg_on() {
            return Ok(());
        }
        if !matches!(self.cics.eib.key(), "ENTER" | "PF8") {
            self.readprev_transact_file()?;
        }
        if self.reading() {
            for idx in 1..=10 {
                self.initialize_tran_data(idx)?;
            }
        }
        let mut idx = 10;
        while idx > 0 && self.reading() {
            self.readprev_transact_file()?;
            if self.reading() {
                self.populate_tran_data(idx)?;
                idx -= 1;
            }
        }
        if self.reading() {
            self.readprev_transact_file()?;
            if self.s.carddemo_commarea.cdemo_ct00_next_page_flg() == b"Y" {
                if self.reading() && self.page_num() > 1 {
                    self.turn_page(-1);
                } else {
                    self.s
                        .carddemo_commarea
                        .set_cdemo_ct00_page_num(&literal(1));
                }
            }
        }
        self.endbr_transact_file()?;
        self.show_page();
        self.send_trnlst_screen()
    }

    /// `POPULATE-TRAN-DATA` (`cbl/COTRN00C.cbl:381-449`).
    ///
    /// ```text
    ///        POPULATE-TRAN-DATA.
    ///
    ///            MOVE TRAN-AMT                  TO WS-TRAN-AMT
    ///            MOVE TRAN-ORIG-TS              TO WS-TIMESTAMP
    ///            MOVE WS-TIMESTAMP-DT-YYYY(3:2) TO WS-CURDATE-YY
    ///            MOVE WS-TIMESTAMP-DT-MM        TO WS-CURDATE-MM
    ///            MOVE WS-TIMESTAMP-DT-DD        TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-MM-DD-YY       TO WS-TRAN-DATE
    ///
    ///            EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE TRAN-ID    TO TRNID01I OF COTRN0AI
    ///                                          CDEMO-CT00-TRNID-FIRST
    ///                    MOVE WS-TRAN-DATE TO TDATE01I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC01I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT001I OF COTRN0AI
    ///                WHEN 2
    ///                    MOVE TRAN-ID    TO TRNID02I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE02I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC02I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT002I OF COTRN0AI
    ///                WHEN 3
    ///                    MOVE TRAN-ID    TO TRNID03I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE03I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC03I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT003I OF COTRN0AI
    ///                WHEN 4
    ///                    MOVE TRAN-ID    TO TRNID04I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE04I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC04I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT004I OF COTRN0AI
    ///                WHEN 5
    ///                    MOVE TRAN-ID    TO TRNID05I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE05I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC05I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT005I OF COTRN0AI
    ///                WHEN 6
    ///                    MOVE TRAN-ID    TO TRNID06I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE06I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC06I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT006I OF COTRN0AI
    ///                WHEN 7
    ///                    MOVE TRAN-ID    TO TRNID07I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE07I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC07I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT007I OF COTRN0AI
    ///                WHEN 8
    ///                    MOVE TRAN-ID    TO TRNID08I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE08I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC08I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT008I OF COTRN0AI
    ///                WHEN 9
    ///                    MOVE TRAN-ID    TO TRNID09I OF COTRN0AI
    ///                    MOVE WS-TRAN-DATE TO TDATE09I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC09I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT009I OF COTRN0AI
    ///                WHEN 10
    ///                    MOVE TRAN-ID    TO TRNID10I OF COTRN0AI
    ///                                          CDEMO-CT00-TRNID-LAST
    ///                    MOVE WS-TRAN-DATE TO TDATE10I OF COTRN0AI
    ///                    MOVE TRAN-DESC TO TDESC10I OF COTRN0AI
    ///                    MOVE WS-TRAN-AMT  TO TAMT010I OF COTRN0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-TRAN-DATA
    ///       *----------------------------------------------------------------*
    /// ```
    fn populate_tran_data(&mut self, idx: usize) -> Result<(), Leave> {
        let t = &self.s.tran_record;
        self.s
            .ws_variables
            .move_ws_tran_amt(&mut t.tran_amt_stored());
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_timestamp(t.tran_orig_ts());
        // WS-TIMESTAMP-DT-YYYY(3:2): an alphanumeric reference.
        let mut yy = Field::new(Pic::new(2, 0, false, Usage::Display));
        move_alphanumeric(&dt.ws_timestamp()[2..4], &mut yy);
        dt.set_ws_curdate_yy(&yy);
        let mut month = dt.ws_timestamp_dt_mm_stored();
        dt.move_ws_curdate_mm(&mut month);
        let mut day = dt.ws_timestamp_dt_dd_stored();
        dt.move_ws_curdate_dd(&mut day);
        let date = dt.ws_curdate_mm_dd_yy();
        self.s.ws_variables.set_ws_tran_date(date);

        let v = &self.s.ws_variables;
        let id = t.tran_id().to_vec();
        let line = &LINES[idx - 1];
        for (set, value) in
            line.iter()
                .zip([&id[..], v.ws_tran_date(), t.tran_desc(), v.ws_tran_amt()])
        {
            set(&mut self.s.cotrn0ai, value);
        }
        let c = &mut self.s.carddemo_commarea;
        match idx {
            1 => c.set_cdemo_ct00_trnid_first(&id),
            10 => c.set_cdemo_ct00_trnid_last(&id),
            _ => {}
        }
        Ok(())
    }

    /// `INITIALIZE-TRAN-DATA` (`cbl/COTRN00C.cbl:450-509`).
    ///
    /// ```text
    ///        INITIALIZE-TRAN-DATA.
    ///
    ///            EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE SPACES TO TRNID01I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE01I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC01I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT001I OF COTRN0AI
    ///                WHEN 2
    ///                    MOVE SPACES TO TRNID02I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE02I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC02I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT002I OF COTRN0AI
    ///                WHEN 3
    ///                    MOVE SPACES TO TRNID03I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE03I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC03I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT003I OF COTRN0AI
    ///                WHEN 4
    ///                    MOVE SPACES TO TRNID04I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE04I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC04I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT004I OF COTRN0AI
    ///                WHEN 5
    ///                    MOVE SPACES TO TRNID05I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE05I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC05I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT005I OF COTRN0AI
    ///                WHEN 6
    ///                    MOVE SPACES TO TRNID06I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE06I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC06I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT006I OF COTRN0AI
    ///                WHEN 7
    ///                    MOVE SPACES TO TRNID07I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE07I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC07I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT007I OF COTRN0AI
    ///                WHEN 8
    ///                    MOVE SPACES TO TRNID08I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE08I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC08I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT008I OF COTRN0AI
    ///                WHEN 9
    ///                    MOVE SPACES TO TRNID09I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE09I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC09I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT009I OF COTRN0AI
    ///                WHEN 10
    ///                    MOVE SPACES TO TRNID10I OF COTRN0AI
    ///                    MOVE SPACES TO TDATE10I OF COTRN0AI
    ///                    MOVE SPACES TO TDESC10I OF COTRN0AI
    ///                    MOVE SPACES TO TAMT010I OF COTRN0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn initialize_tran_data(&mut self, idx: usize) -> Result<(), Leave> {
        for set in &LINES[idx - 1] {
            set(&mut self.s.cotrn0ai, b" ");
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COTRN00C.cbl:510-526`).
    ///
    /// ```text
    ///        RETURN-TO-PREV-SCREEN.
    ///
    ///            IF CDEMO-TO-PROGRAM = LOW-VALUES OR SPACES
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///            END-IF
    ///            MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///            MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///            MOVE ZEROS        TO CDEMO-PGM-CONTEXT
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                COMMAREA(CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-TRNLST-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn return_to_prev_screen(&mut self) -> Result<(), Leave> {
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
        let c = &mut self.s.carddemo_commarea;
        if blank(c.cdemo_to_program()) {
            c.set_cdemo_to_program(b"COSGN00C");
        }
        c.set_cdemo_from_tranid(&tranid);
        c.set_cdemo_from_program(&pgmname);
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-TRNLST-SCREEN` (`cbl/COTRN00C.cbl:527-553`).
    ///
    /// ```text
    ///        SEND-TRNLST-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COTRN0AO
    ///
    ///            IF SEND-ERASE-YES
    ///                EXEC CICS SEND
    ///                          MAP('COTRN0A')
    ///                          MAPSET('COTRN00')
    ///                          FROM(COTRN0AO)
    ///                          ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            ELSE
    ///                EXEC CICS SEND
    ///                          MAP('COTRN0A')
    ///                          MAPSET('COTRN00')
    ///                          FROM(COTRN0AO)
    ///       *                  ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-TRNLST-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_trnlst_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.cotrn0ao();
        let flags: &[&str] = match self.s.ws_variables.ws_send_erase_flg() {
            b"Y" => &["ERASE", "CURSOR"],
            _ => &["CURSOR"],
        };
        let resp = self
            .cics
            .send_map(b"COTRN0A", b"COTRN00", from.as_bytes(), flags);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-TRNLST-SCREEN` (`cbl/COTRN00C.cbl:554-566`).
    ///
    /// ```text
    ///        RECEIVE-TRNLST-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COTRN0A')
    ///                      MAPSET('COTRN00')
    ///                      INTO(COTRN0AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_trnlst_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.cotrn0ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COTRN0A", b"COTRN00", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COTRN00C.cbl:567-590`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COTRN0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COTRN0AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COTRN0AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COTRN0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COTRN0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COTRN0AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      STARTBR-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn populate_header_info(&mut self) -> Result<(), Leave> {
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_variables.ws_tranid().to_vec();
        let pgmname = self.s.ws_variables.ws_pgmname().to_vec();
        self.out(|o| {
            o.set_title01o(&title01);
            o.set_title02o(&title02);
            o.set_trnnameo(&tranid);
            o.set_pgmnameo(&pgmname);
        });

        let dt = &mut self.s.ws_date_time;
        let mut month = dt.ws_curdate_month_stored();
        dt.move_ws_curdate_mm(&mut month);
        let mut day = dt.ws_curdate_day_stored();
        dt.move_ws_curdate_dd(&mut day);
        // WS-CURDATE-YEAR(3:2): an alphanumeric reference to a numeric item.
        let mut yy = Field::new(Pic::new(2, 0, false, Usage::Display));
        move_alphanumeric(&dt.ws_curdate()[2..4], &mut yy);
        dt.set_ws_curdate_yy(&yy);
        let date = dt.ws_curdate_mm_dd_yy().to_vec();
        self.out(|o| o.set_curdateo(&date));

        let dt = &mut self.s.ws_date_time;
        let mut hours = dt.ws_curtime_hours_stored();
        dt.move_ws_curtime_hh(&mut hours);
        let mut minute = dt.ws_curtime_minute_stored();
        dt.move_ws_curtime_mm(&mut minute);
        let mut second = dt.ws_curtime_second_stored();
        dt.move_ws_curtime_ss(&mut second);
        let time = dt.ws_curtime_hh_mm_ss().to_vec();
        self.out(|o| o.set_curtimeo(&time));
        Ok(())
    }

    /// `STARTBR-TRANSACT-FILE` (`cbl/COTRN00C.cbl:591-623`).
    ///
    /// ```text
    ///        STARTBR-TRANSACT-FILE.
    ///
    ///            EXEC CICS STARTBR
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///       *         GTEQ
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                    CONTINUE
    ///                    SET TRANSACT-EOF TO TRUE
    ///                    MOVE 'You are at the top of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READNEXT-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn startbr_transact_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.startbr(
            self.s.ws_variables.ws_transact_file(),
            self.s.tran_record.tran_id(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::NOTFND => {
                self.s.ws_variables.set_ws_transact_eof(b"Y");
                self.message(b"You are at the top of the page...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup transaction...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
        }
        Ok(())
    }

    /// `READNEXT-TRANSACT-FILE` (`cbl/COTRN00C.cbl:624-657`).
    ///
    /// ```text
    ///        READNEXT-TRANSACT-FILE.
    ///
    ///            EXEC CICS READNEXT
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 INTO      (TRAN-RECORD)
    ///                 LENGTH    (LENGTH OF TRAN-RECORD)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(ENDFILE)
    ///                    CONTINUE
    ///                    SET TRANSACT-EOF TO TRUE
    ///                    MOVE 'You have reached the bottom of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READPREV-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn readnext_transact_file(&mut self) -> Result<(), Leave> {
        let mut ridfld = self.s.tran_record.tran_id().to_vec();
        let into = self.s.tran_record.as_bytes_mut();
        let resp = self
            .cics
            .readnext(self.s.ws_variables.ws_transact_file(), into, &mut ridfld);
        self.s.tran_record.set_tran_id(&ridfld);
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::ENDFILE => {
                self.s.ws_variables.set_ws_transact_eof(b"Y");
                self.message(b"You have reached the bottom of the page...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup transaction...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
        }
        Ok(())
    }

    /// `READPREV-TRANSACT-FILE` (`cbl/COTRN00C.cbl:658-691`).
    ///
    /// ```text
    ///        READPREV-TRANSACT-FILE.
    ///
    ///            EXEC CICS READPREV
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///                 INTO      (TRAN-RECORD)
    ///                 LENGTH    (LENGTH OF TRAN-RECORD)
    ///                 RIDFLD    (TRAN-ID)
    ///                 KEYLENGTH (LENGTH OF TRAN-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(ENDFILE)
    ///                    CONTINUE
    ///                    SET TRANSACT-EOF TO TRUE
    ///                    MOVE 'You have reached the top of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup transaction...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO TRNIDINL OF COTRN0AI
    ///                    PERFORM SEND-TRNLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      ENDBR-TRANSACT-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn readprev_transact_file(&mut self) -> Result<(), Leave> {
        let mut ridfld = self.s.tran_record.tran_id().to_vec();
        let into = self.s.tran_record.as_bytes_mut();
        let resp = self
            .cics
            .readprev(self.s.ws_variables.ws_transact_file(), into, &mut ridfld);
        self.s.tran_record.set_tran_id(&ridfld);
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::ENDFILE => {
                self.s.ws_variables.set_ws_transact_eof(b"Y");
                self.message(b"You have reached the top of the page...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup transaction...");
                self.s.cotrn0ai.set_trnidinl(&literal(-1));
                self.send_trnlst_screen()?;
            }
        }
        Ok(())
    }

    /// `ENDBR-TRANSACT-FILE` (`cbl/COTRN00C.cbl:692-699`).
    ///
    /// ```text
    ///        ENDBR-TRANSACT-FILE.
    ///
    ///            EXEC CICS ENDBR
    ///                 DATASET   (WS-TRANSACT-FILE)
    ///            END-EXEC.
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:34 CDT
    ///       *
    /// ```
    fn endbr_transact_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.endbr(self.s.ws_variables.ws_transact_file());
        self.cics.unhandled(resp)?;
        Ok(())
    }
}
