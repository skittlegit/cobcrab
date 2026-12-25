//! COUSR00C, an online (CICS) program, ported to Rust from
//! `cbl/COUSR00C.cbl`.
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
use generated::records::cousr0ai::Cousr0ai;
use generated::records::cousr0ao::Cousr0ao;

/// The selection and the id on each line of the screen.
type Get = fn(&Cousr0ai) -> &[u8];
const SELECTIONS: [(Get, Get); 10] = [
    (Cousr0ai::sel0001i, Cousr0ai::usrid01i),
    (Cousr0ai::sel0002i, Cousr0ai::usrid02i),
    (Cousr0ai::sel0003i, Cousr0ai::usrid03i),
    (Cousr0ai::sel0004i, Cousr0ai::usrid04i),
    (Cousr0ai::sel0005i, Cousr0ai::usrid05i),
    (Cousr0ai::sel0006i, Cousr0ai::usrid06i),
    (Cousr0ai::sel0007i, Cousr0ai::usrid07i),
    (Cousr0ai::sel0008i, Cousr0ai::usrid08i),
    (Cousr0ai::sel0009i, Cousr0ai::usrid09i),
    (Cousr0ai::sel0010i, Cousr0ai::usrid10i),
];

/// A user's id, names and type, on each line of the screen.
type Set = fn(&mut Cousr0ai, &[u8]);
const LINES: [[Set; 4]; 10] = [
    [
        Cousr0ai::set_usrid01i,
        Cousr0ai::set_fname01i,
        Cousr0ai::set_lname01i,
        Cousr0ai::set_utype01i,
    ],
    [
        Cousr0ai::set_usrid02i,
        Cousr0ai::set_fname02i,
        Cousr0ai::set_lname02i,
        Cousr0ai::set_utype02i,
    ],
    [
        Cousr0ai::set_usrid03i,
        Cousr0ai::set_fname03i,
        Cousr0ai::set_lname03i,
        Cousr0ai::set_utype03i,
    ],
    [
        Cousr0ai::set_usrid04i,
        Cousr0ai::set_fname04i,
        Cousr0ai::set_lname04i,
        Cousr0ai::set_utype04i,
    ],
    [
        Cousr0ai::set_usrid05i,
        Cousr0ai::set_fname05i,
        Cousr0ai::set_lname05i,
        Cousr0ai::set_utype05i,
    ],
    [
        Cousr0ai::set_usrid06i,
        Cousr0ai::set_fname06i,
        Cousr0ai::set_lname06i,
        Cousr0ai::set_utype06i,
    ],
    [
        Cousr0ai::set_usrid07i,
        Cousr0ai::set_fname07i,
        Cousr0ai::set_lname07i,
        Cousr0ai::set_utype07i,
    ],
    [
        Cousr0ai::set_usrid08i,
        Cousr0ai::set_fname08i,
        Cousr0ai::set_lname08i,
        Cousr0ai::set_utype08i,
    ],
    [
        Cousr0ai::set_usrid09i,
        Cousr0ai::set_fname09i,
        Cousr0ai::set_lname09i,
        Cousr0ai::set_utype09i,
    ],
    [
        Cousr0ai::set_usrid10i,
        Cousr0ai::set_fname10i,
        Cousr0ai::set_lname10i,
        Cousr0ai::set_utype10i,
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

/// Run COUSR00C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COUSR00C.cbl:97`) to GOBACK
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
    fn out(&mut self, change: impl FnOnce(&mut Cousr0ao)) {
        let mut view = self.s.cousr0ao();
        change(&mut view);
        self.s.set_cousr0ao(&view);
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

    /// `CDEMO-CU00-PAGE-NUM`.
    fn page_num(&self) -> i64 {
        self.s
            .carddemo_commarea
            .cdemo_cu00_page_num_stored()
            .whole()
    }

    /// ADD to it, or SUBTRACT: high-order digits are lost.
    fn turn_page(&mut self, pages: i64) {
        let c = &mut self.s.carddemo_commarea;
        let page = c.cdemo_cu00_page_num_stored().operand() + pages;
        c.set_cdemo_cu00_page_num(&literal(page));
    }

    /// `MOVE CDEMO-CU00-PAGE-NUM TO PAGENUMI`.
    fn show_page(&mut self) {
        let page = self.s.carddemo_commarea.cdemo_cu00_page_num_stored();
        self.s.cousr0ai.set_pagenumi(&page.bytes);
    }

    /// A page was found full, or not: `NEXT-PAGE-YES`, `NEXT-PAGE-NO`.
    fn set_next_page(&mut self, yes: bool) {
        let flag = if yes { b"Y" } else { b"N" };
        self.s.carddemo_commarea.set_cdemo_cu00_next_page_flg(flag);
    }

    /// Neither the end of the file nor an error yet.
    fn reading(&self) -> bool {
        self.s.ws_variables.ws_user_sec_eof() == b"N" && !self.err_flg_on()
    }

    /// XCTL to the program that shows or changes the record chosen.
    fn go_to(&mut self, program: &[u8]) -> Result<(), Leave> {
        self.s.carddemo_commarea.set_cdemo_to_program(program);
        self.return_to_prev_screen()
    }

    /// `MAIN-PARA` (`cbl/COUSR00C.cbl:98-148`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///            SET USER-SEC-NOT-EOF TO TRUE
    ///            SET NEXT-PAGE-NO TO TRUE
    ///            SET SEND-ERASE-YES TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE
    ///                           ERRMSGO OF COUSR0AO
    ///
    ///            MOVE -1       TO USRIDINL OF COUSR0AI
    ///
    ///            IF EIBCALEN = 0
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///                PERFORM RETURN-TO-PREV-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///                IF NOT CDEMO-PGM-REENTER
    ///                    SET CDEMO-PGM-REENTER    TO TRUE
    ///                    MOVE LOW-VALUES          TO COUSR0AO
    ///                    PERFORM PROCESS-ENTER-KEY
    ///                    PERFORM SEND-USRLST-SCREEN
    ///                ELSE
    ///                    PERFORM RECEIVE-USRLST-SCREEN
    ///                    EVALUATE EIBAID
    ///                        WHEN DFHENTER
    ///                            PERFORM PROCESS-ENTER-KEY
    ///                        WHEN DFHPF3
    ///                            MOVE 'COADM01C' TO CDEMO-TO-PROGRAM
    ///                            PERFORM RETURN-TO-PREV-SCREEN
    ///                        WHEN DFHPF7
    ///                            PERFORM PROCESS-PF7-KEY
    ///                        WHEN DFHPF8
    ///                            PERFORM PROCESS-PF8-KEY
    ///                        WHEN OTHER
    ///                            MOVE 'Y'                       TO WS-ERR-FLG
    ///                            MOVE -1       TO USRIDINL OF COUSR0AI
    ///                            MOVE CCDA-MSG-INVALID-KEY      TO WS-MESSAGE
    ///                            PERFORM SEND-USRLST-SCREEN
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
        self.s.ws_variables.set_ws_user_sec_eof(b"N");
        self.set_next_page(false);
        self.s.ws_variables.set_ws_send_erase_flg(b"Y");
        self.message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        self.s.cousr0ai.set_usridinl(&literal(-1));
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
                self.send_usrlst_screen()?;
            } else {
                self.receive_usrlst_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => self.process_enter_key()?,
                    "PF3" => {
                        self.s.carddemo_commarea.set_cdemo_to_program(b"COADM01C");
                        self.return_to_prev_screen()?;
                    }
                    "PF7" => self.process_pf7_key()?,
                    "PF8" => self.process_pf8_key()?,
                    _ => {
                        self.s.cousr0ai.set_usridinl(&literal(-1));
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key().to_vec();
                        self.error(&invalid);
                        self.send_usrlst_screen()?;
                    }
                }
            }
        }
        let tranid = self.s.ws_variables.ws_tranid();
        self.cics
            .return_(Some(tranid), self.s.carddemo_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`cbl/COUSR00C.cbl:149-236`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///
    ///            EVALUATE TRUE
    ///                WHEN SEL0001I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0001I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID01I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0002I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0002I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID02I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0003I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0003I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID03I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0004I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0004I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID04I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0005I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0005I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID05I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0006I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0006I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID06I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0007I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0007I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID07I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0008I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0008I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID08I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0009I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0009I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID09I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN SEL0010I OF COUSR0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0010I OF COUSR0AI TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE USRID10I OF COUSR0AI TO CDEMO-CU00-USR-SELECTED
    ///                WHEN OTHER
    ///                    MOVE SPACES   TO CDEMO-CU00-USR-SEL-FLG
    ///                    MOVE SPACES   TO CDEMO-CU00-USR-SELECTED
    ///            END-EVALUATE
    ///
    ///            IF (CDEMO-CU00-USR-SEL-FLG NOT = SPACES AND LOW-VALUES) AND
    ///               (CDEMO-CU00-USR-SELECTED NOT = SPACES AND LOW-VALUES)
    ///                EVALUATE CDEMO-CU00-USR-SEL-FLG
    ///                    WHEN 'U'
    ///                    WHEN 'u'
    ///                         MOVE 'COUSR02C'   TO CDEMO-TO-PROGRAM
    ///                         MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                         MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                         MOVE 0        TO CDEMO-PGM-CONTEXT
    ///                         EXEC CICS
    ///                             XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                             COMMAREA(CARDDEMO-COMMAREA)
    ///                         END-EXEC
    ///                    WHEN 'D'
    ///                    WHEN 'd'
    ///                         MOVE 'COUSR03C'   TO CDEMO-TO-PROGRAM
    ///                         MOVE WS-TRANID    TO CDEMO-FROM-TRANID
    ///                         MOVE WS-PGMNAME   TO CDEMO-FROM-PROGRAM
    ///                         MOVE 0        TO CDEMO-PGM-CONTEXT
    ///                         EXEC CICS
    ///                             XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                             COMMAREA(CARDDEMO-COMMAREA)
    ///                         END-EXEC
    ///                    WHEN OTHER
    ///                        MOVE
    ///                        'Invalid selection. Valid values are U and D' TO
    ///                                        WS-MESSAGE
    ///                        MOVE -1       TO USRIDINL OF COUSR0AI
    ///                END-EVALUATE
    ///            END-IF
    ///
    ///            IF USRIDINI OF COUSR0AI = SPACES OR LOW-VALUES
    ///                MOVE LOW-VALUES TO SEC-USR-ID
    ///            ELSE
    ///                MOVE USRIDINI  OF COUSR0AI TO SEC-USR-ID
    ///            END-IF
    ///
    ///            MOVE -1       TO USRIDINL OF COUSR0AI
    ///
    ///
    ///            MOVE 0       TO CDEMO-CU00-PAGE-NUM
    ///            PERFORM PROCESS-PAGE-FORWARD
    ///
    ///            IF NOT ERR-FLG-ON
    ///                MOVE SPACE   TO USRIDINO  OF COUSR0AO
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PF7-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let i = &self.s.cousr0ai;
        let c = &mut self.s.carddemo_commarea;
        let chosen = SELECTIONS
            .iter()
            .find(|(selection, _)| !blank(selection(i)));
        if let Some((selection, id)) = chosen {
            c.set_cdemo_cu00_usr_sel_flg(selection(i));
            c.set_cdemo_cu00_usr_selected(id(i));
        } else {
            c.set_cdemo_cu00_usr_sel_flg(b" ");
            c.set_cdemo_cu00_usr_selected(b" ");
        }
        if !blank(c.cdemo_cu00_usr_sel_flg()) && !blank(c.cdemo_cu00_usr_selected()) {
            match c.cdemo_cu00_usr_sel_flg() {
                b"U" | b"u" => self.go_to(b"COUSR02C")?,
                b"D" | b"d" => self.go_to(b"COUSR03C")?,
                _ => {
                    self.message(b"Invalid selection. Valid values are U and D");
                    self.s.cousr0ai.set_usridinl(&literal(-1));
                }
            }
        }

        let id = self.s.cousr0ai.usridini();
        if blank(id) {
            self.s.sec_user_data.set_sec_usr_id(&[0; 8]);
        } else {
            self.s.sec_user_data.set_sec_usr_id(id);
        }
        self.s.cousr0ai.set_usridinl(&literal(-1));
        self.s
            .carddemo_commarea
            .set_cdemo_cu00_page_num(&literal(0));
        self.process_page_forward()?;
        if !self.err_flg_on() {
            self.out(|o| o.set_usridino(b" "));
        }
        Ok(())
    }

    /// `PROCESS-PF7-KEY` (`cbl/COUSR00C.cbl:237-259`).
    ///
    /// ```text
    ///        PROCESS-PF7-KEY.
    ///
    ///            IF CDEMO-CU00-USRID-FIRST = SPACES OR LOW-VALUES
    ///                MOVE LOW-VALUES TO SEC-USR-ID
    ///            ELSE
    ///                MOVE CDEMO-CU00-USRID-FIRST TO SEC-USR-ID
    ///            END-IF
    ///
    ///            SET NEXT-PAGE-YES TO TRUE
    ///            MOVE -1       TO USRIDINL OF COUSR0AI
    ///
    ///            IF CDEMO-CU00-PAGE-NUM > 1
    ///                PERFORM PROCESS-PAGE-BACKWARD
    ///            ELSE
    ///                MOVE 'You are already at the top of the page...' TO
    ///                                WS-MESSAGE
    ///                SET SEND-ERASE-NO TO TRUE
    ///                PERFORM SEND-USRLST-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PF8-KEY
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_pf7_key(&mut self) -> Result<(), Leave> {
        let first = self.s.carddemo_commarea.cdemo_cu00_usrid_first();
        if blank(first) {
            self.s.sec_user_data.set_sec_usr_id(&[0; 8]);
        } else {
            self.s.sec_user_data.set_sec_usr_id(first);
        }
        self.set_next_page(true);
        self.s.cousr0ai.set_usridinl(&literal(-1));
        if self.page_num() > 1 {
            self.process_page_backward()
        } else {
            self.message(b"You are already at the top of the page...");
            self.s.ws_variables.set_ws_send_erase_flg(b"N");
            self.send_usrlst_screen()
        }
    }

    /// `PROCESS-PF8-KEY` (`cbl/COUSR00C.cbl:260-281`).
    ///
    /// ```text
    ///        PROCESS-PF8-KEY.
    ///
    ///            IF CDEMO-CU00-USRID-LAST = SPACES OR LOW-VALUES
    ///                MOVE HIGH-VALUES TO SEC-USR-ID
    ///            ELSE
    ///                MOVE CDEMO-CU00-USRID-LAST TO SEC-USR-ID
    ///            END-IF
    ///
    ///            MOVE -1       TO USRIDINL OF COUSR0AI
    ///
    ///            IF NEXT-PAGE-YES
    ///                PERFORM PROCESS-PAGE-FORWARD
    ///            ELSE
    ///                MOVE 'You are already at the bottom of the page...' TO
    ///                                WS-MESSAGE
    ///                SET SEND-ERASE-NO TO TRUE
    ///                PERFORM SEND-USRLST-SCREEN
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PAGE-FORWARD
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_pf8_key(&mut self) -> Result<(), Leave> {
        let last = self.s.carddemo_commarea.cdemo_cu00_usrid_last();
        if blank(last) {
            self.s.sec_user_data.set_sec_usr_id(&[0xFF; 8]);
        } else {
            self.s.sec_user_data.set_sec_usr_id(last);
        }
        self.s.cousr0ai.set_usridinl(&literal(-1));
        if self.s.carddemo_commarea.cdemo_cu00_next_page_flg() == b"Y" {
            self.process_page_forward()
        } else {
            self.message(b"You are already at the bottom of the page...");
            self.s.ws_variables.set_ws_send_erase_flg(b"N");
            self.send_usrlst_screen()
        }
    }

    /// `PROCESS-PAGE-FORWARD` (`cbl/COUSR00C.cbl:282-335`).
    ///
    /// ```text
    ///        PROCESS-PAGE-FORWARD.
    ///
    ///            PERFORM STARTBR-USER-SEC-FILE
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                IF EIBAID NOT = DFHENTER AND DFHPF7 AND DFHPF3
    ///                    PERFORM READNEXT-USER-SEC-FILE
    ///                END-IF
    ///
    ///                IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 10
    ///                    PERFORM INITIALIZE-USER-DATA
    ///                END-PERFORM
    ///                END-IF
    ///
    ///                MOVE 1             TO  WS-IDX
    ///
    ///                PERFORM UNTIL WS-IDX >= 11 OR USER-SEC-EOF OR ERR-FLG-ON
    ///                    PERFORM READNEXT-USER-SEC-FILE
    ///                    IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                        PERFORM POPULATE-USER-DATA
    ///                        COMPUTE WS-IDX = WS-IDX + 1
    ///                    END-IF
    ///                END-PERFORM
    ///
    ///                IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                    COMPUTE CDEMO-CU00-PAGE-NUM =
    ///                            CDEMO-CU00-PAGE-NUM + 1
    ///                    PERFORM READNEXT-USER-SEC-FILE
    ///                    IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                        SET NEXT-PAGE-YES TO TRUE
    ///                    ELSE
    ///                        SET NEXT-PAGE-NO TO TRUE
    ///                    END-IF
    ///                ELSE
    ///                    SET NEXT-PAGE-NO TO TRUE
    ///                    IF WS-IDX > 1
    ///                        COMPUTE CDEMO-CU00-PAGE-NUM = CDEMO-CU00-PAGE-NUM
    ///                         + 1
    ///                    END-IF
    ///                END-IF
    ///
    ///                PERFORM ENDBR-USER-SEC-FILE
    ///
    ///                MOVE CDEMO-CU00-PAGE-NUM TO PAGENUMI  OF COUSR0AI
    ///                MOVE SPACE   TO USRIDINO  OF COUSR0AO
    ///                PERFORM SEND-USRLST-SCREEN
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      PROCESS-PAGE-BACKWARD
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_page_forward(&mut self) -> Result<(), Leave> {
        self.startbr_user_sec_file()?;
        if self.err_flg_on() {
            return Ok(());
        }
        if !matches!(self.cics.eib.key(), "ENTER" | "PF7" | "PF3") {
            self.readnext_user_sec_file()?;
        }
        if self.reading() {
            for idx in 1..=10 {
                self.initialize_user_data(idx)?;
            }
        }
        // WS-IDX, the line of the screen filled next.
        let mut idx = 1;
        while idx < 11 && self.reading() {
            self.readnext_user_sec_file()?;
            if self.reading() {
                self.populate_user_data(idx)?;
                idx += 1;
            }
        }
        if self.reading() {
            self.turn_page(1);
            self.readnext_user_sec_file()?;
            let more = self.reading();
            self.set_next_page(more);
        } else {
            self.set_next_page(false);
            if idx > 1 {
                self.turn_page(1);
            }
        }
        self.endbr_user_sec_file()?;
        self.show_page();
        self.out(|o| o.set_usridino(b" "));
        self.send_usrlst_screen()
    }

    /// `PROCESS-PAGE-BACKWARD` (`cbl/COUSR00C.cbl:336-383`).
    ///
    /// ```text
    ///        PROCESS-PAGE-BACKWARD.
    ///
    ///            PERFORM STARTBR-USER-SEC-FILE
    ///
    ///            IF NOT ERR-FLG-ON
    ///
    ///                IF EIBAID NOT = DFHENTER  AND DFHPF8
    ///                    PERFORM READPREV-USER-SEC-FILE
    ///                END-IF
    ///
    ///                IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 10
    ///                    PERFORM INITIALIZE-USER-DATA
    ///                END-PERFORM
    ///                END-IF
    ///
    ///                MOVE 10          TO  WS-IDX
    ///
    ///                PERFORM UNTIL WS-IDX <= 0 OR USER-SEC-EOF OR ERR-FLG-ON
    ///                    PERFORM READPREV-USER-SEC-FILE
    ///                    IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                        PERFORM POPULATE-USER-DATA
    ///                        COMPUTE WS-IDX = WS-IDX - 1
    ///                    END-IF
    ///                END-PERFORM
    ///
    ///                IF USER-SEC-NOT-EOF AND ERR-FLG-OFF
    ///                PERFORM READPREV-USER-SEC-FILE
    ///                IF NEXT-PAGE-YES
    ///                    IF USER-SEC-NOT-EOF AND ERR-FLG-OFF AND
    ///                        CDEMO-CU00-PAGE-NUM > 1
    ///                        SUBTRACT 1 FROM CDEMO-CU00-PAGE-NUM
    ///                    ELSE
    ///                        MOVE 1 TO CDEMO-CU00-PAGE-NUM
    ///                    END-IF
    ///                END-IF
    ///                END-IF
    ///
    ///                PERFORM ENDBR-USER-SEC-FILE
    ///
    ///                MOVE CDEMO-CU00-PAGE-NUM TO PAGENUMI  OF COUSR0AI
    ///                PERFORM SEND-USRLST-SCREEN
    ///
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-USER-DATA
    ///       *----------------------------------------------------------------*
    /// ```
    fn process_page_backward(&mut self) -> Result<(), Leave> {
        self.startbr_user_sec_file()?;
        if self.err_flg_on() {
            return Ok(());
        }
        if !matches!(self.cics.eib.key(), "ENTER" | "PF8") {
            self.readprev_user_sec_file()?;
        }
        if self.reading() {
            for idx in 1..=10 {
                self.initialize_user_data(idx)?;
            }
        }
        let mut idx = 10;
        while idx > 0 && self.reading() {
            self.readprev_user_sec_file()?;
            if self.reading() {
                self.populate_user_data(idx)?;
                idx -= 1;
            }
        }
        if self.reading() {
            self.readprev_user_sec_file()?;
            if self.s.carddemo_commarea.cdemo_cu00_next_page_flg() == b"Y" {
                if self.reading() && self.page_num() > 1 {
                    self.turn_page(-1);
                } else {
                    self.s
                        .carddemo_commarea
                        .set_cdemo_cu00_page_num(&literal(1));
                }
            }
        }
        self.endbr_user_sec_file()?;
        self.show_page();
        self.send_usrlst_screen()
    }

    /// `POPULATE-USER-DATA` (`cbl/COUSR00C.cbl:384-445`).
    ///
    /// ```text
    ///        POPULATE-USER-DATA.
    ///
    ///            EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE SEC-USR-ID    TO USRID01I OF COUSR0AI
    ///                                          CDEMO-CU00-USRID-FIRST
    ///                    MOVE SEC-USR-FNAME TO FNAME01I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME01I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE01I OF COUSR0AI
    ///                WHEN 2
    ///                    MOVE SEC-USR-ID    TO USRID02I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME02I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME02I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE02I OF COUSR0AI
    ///                WHEN 3
    ///                    MOVE SEC-USR-ID    TO USRID03I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME03I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME03I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE03I OF COUSR0AI
    ///                WHEN 4
    ///                    MOVE SEC-USR-ID    TO USRID04I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME04I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME04I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE04I OF COUSR0AI
    ///                WHEN 5
    ///                    MOVE SEC-USR-ID    TO USRID05I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME05I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME05I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE05I OF COUSR0AI
    ///                WHEN 6
    ///                    MOVE SEC-USR-ID    TO USRID06I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME06I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME06I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE06I OF COUSR0AI
    ///                WHEN 7
    ///                    MOVE SEC-USR-ID    TO USRID07I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME07I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME07I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE07I OF COUSR0AI
    ///                WHEN 8
    ///                    MOVE SEC-USR-ID    TO USRID08I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME08I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME08I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE08I OF COUSR0AI
    ///                WHEN 9
    ///                    MOVE SEC-USR-ID    TO USRID09I OF COUSR0AI
    ///                    MOVE SEC-USR-FNAME TO FNAME09I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME09I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE09I OF COUSR0AI
    ///                WHEN 10
    ///                    MOVE SEC-USR-ID    TO USRID10I OF COUSR0AI
    ///                                          CDEMO-CU00-USRID-LAST
    ///                    MOVE SEC-USR-FNAME TO FNAME10I OF COUSR0AI
    ///                    MOVE SEC-USR-LNAME TO LNAME10I OF COUSR0AI
    ///                    MOVE SEC-USR-TYPE  TO UTYPE10I OF COUSR0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      INITIALIZE-USER-DATA
    ///       *----------------------------------------------------------------*
    /// ```
    fn populate_user_data(&mut self, idx: usize) -> Result<(), Leave> {
        let user = &self.s.sec_user_data;
        let id = user.sec_usr_id().to_vec();
        let line = &LINES[idx - 1];
        for (set, value) in line.iter().zip([
            &id[..],
            user.sec_usr_fname(),
            user.sec_usr_lname(),
            user.sec_usr_type(),
        ]) {
            set(&mut self.s.cousr0ai, value);
        }
        let c = &mut self.s.carddemo_commarea;
        match idx {
            1 => c.set_cdemo_cu00_usrid_first(&id),
            10 => c.set_cdemo_cu00_usrid_last(&id),
            _ => {}
        }
        Ok(())
    }

    /// `INITIALIZE-USER-DATA` (`cbl/COUSR00C.cbl:446-505`).
    ///
    /// ```text
    ///        INITIALIZE-USER-DATA.
    ///
    ///            EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE SPACES TO USRID01I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME01I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME01I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE01I OF COUSR0AI
    ///                WHEN 2
    ///                    MOVE SPACES TO USRID02I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME02I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME02I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE02I OF COUSR0AI
    ///                WHEN 3
    ///                    MOVE SPACES TO USRID03I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME03I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME03I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE03I OF COUSR0AI
    ///                WHEN 4
    ///                    MOVE SPACES TO USRID04I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME04I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME04I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE04I OF COUSR0AI
    ///                WHEN 5
    ///                    MOVE SPACES TO USRID05I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME05I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME05I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE05I OF COUSR0AI
    ///                WHEN 6
    ///                    MOVE SPACES TO USRID06I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME06I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME06I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE06I OF COUSR0AI
    ///                WHEN 7
    ///                    MOVE SPACES TO USRID07I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME07I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME07I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE07I OF COUSR0AI
    ///                WHEN 8
    ///                    MOVE SPACES TO USRID08I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME08I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME08I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE08I OF COUSR0AI
    ///                WHEN 9
    ///                    MOVE SPACES TO USRID09I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME09I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME09I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE09I OF COUSR0AI
    ///                WHEN 10
    ///                    MOVE SPACES TO USRID10I OF COUSR0AI
    ///                    MOVE SPACES TO FNAME10I OF COUSR0AI
    ///                    MOVE SPACES TO LNAME10I OF COUSR0AI
    ///                    MOVE SPACES TO UTYPE10I OF COUSR0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RETURN-TO-PREV-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn initialize_user_data(&mut self, idx: usize) -> Result<(), Leave> {
        for set in &LINES[idx - 1] {
            set(&mut self.s.cousr0ai, b" ");
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`cbl/COUSR00C.cbl:506-521`).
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
    ///       *----------------------------------------------------------------*
    ///       *                      SEND-USRLST-SCREEN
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

    /// `SEND-USRLST-SCREEN` (`cbl/COUSR00C.cbl:522-548`).
    ///
    /// ```text
    ///        SEND-USRLST-SCREEN.
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COUSR0AO
    ///
    ///            IF SEND-ERASE-YES
    ///                EXEC CICS SEND
    ///                          MAP('COUSR0A')
    ///                          MAPSET('COUSR00')
    ///                          FROM(COUSR0AO)
    ///                          ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            ELSE
    ///                EXEC CICS SEND
    ///                          MAP('COUSR0A')
    ///                          MAPSET('COUSR00')
    ///                          FROM(COUSR0AO)
    ///       *                  ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            END-IF.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      RECEIVE-USRLST-SCREEN
    ///       *----------------------------------------------------------------*
    /// ```
    fn send_usrlst_screen(&mut self) -> Result<(), Leave> {
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.cousr0ao();
        let flags: &[&str] = match self.s.ws_variables.ws_send_erase_flg() {
            b"Y" => &["ERASE", "CURSOR"],
            _ => &["CURSOR"],
        };
        let resp = self
            .cics
            .send_map(b"COUSR0A", b"COUSR00", from.as_bytes(), flags);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-USRLST-SCREEN` (`cbl/COUSR00C.cbl:549-561`).
    ///
    /// ```text
    ///        RECEIVE-USRLST-SCREEN.
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COUSR0A')
    ///                      MAPSET('COUSR00')
    ///                      INTO(COUSR0AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      POPULATE-HEADER-INFO
    ///       *----------------------------------------------------------------*
    /// ```
    fn receive_usrlst_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.cousr0ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COUSR0A", b"COUSR00", into);
        self.responded(resp);
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`cbl/COUSR00C.cbl:562-585`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COUSR0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COUSR0AO
    ///            MOVE WS-TRANID              TO TRNNAMEO OF COUSR0AO
    ///            MOVE WS-PGMNAME             TO PGMNAMEO OF COUSR0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COUSR0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COUSR0AO.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      STARTBR-USER-SEC-FILE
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

    /// `STARTBR-USER-SEC-FILE` (`cbl/COUSR00C.cbl:586-618`).
    ///
    /// ```text
    ///        STARTBR-USER-SEC-FILE.
    ///
    ///            EXEC CICS STARTBR
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 RIDFLD    (SEC-USR-ID)
    ///                 KEYLENGTH (LENGTH OF SEC-USR-ID)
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
    ///                    SET USER-SEC-EOF TO TRUE
    ///                    MOVE 'You are at the top of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READNEXT-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn startbr_user_sec_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.startbr(
            self.s.ws_variables.ws_usrsec_file(),
            self.s.sec_user_data.sec_usr_id(),
            false,
        );
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::NOTFND => {
                self.s.ws_variables.set_ws_user_sec_eof(b"Y");
                self.message(b"You are at the top of the page...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup User...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
        }
        Ok(())
    }

    /// `READNEXT-USER-SEC-FILE` (`cbl/COUSR00C.cbl:619-652`).
    ///
    /// ```text
    ///        READNEXT-USER-SEC-FILE.
    ///
    ///            EXEC CICS READNEXT
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 INTO      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RIDFLD    (SEC-USR-ID)
    ///                 KEYLENGTH (LENGTH OF SEC-USR-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(ENDFILE)
    ///                    CONTINUE
    ///                    SET USER-SEC-EOF TO TRUE
    ///                    MOVE 'You have reached the bottom of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      READPREV-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn readnext_user_sec_file(&mut self) -> Result<(), Leave> {
        let mut ridfld = self.s.sec_user_data.sec_usr_id().to_vec();
        let into = self.s.sec_user_data.as_bytes_mut();
        let resp = self
            .cics
            .readnext(self.s.ws_variables.ws_usrsec_file(), into, &mut ridfld);
        self.s.sec_user_data.set_sec_usr_id(&ridfld);
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::ENDFILE => {
                self.s.ws_variables.set_ws_user_sec_eof(b"Y");
                self.message(b"You have reached the bottom of the page...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup User...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
        }
        Ok(())
    }

    /// `READPREV-USER-SEC-FILE` (`cbl/COUSR00C.cbl:653-686`).
    ///
    /// ```text
    ///        READPREV-USER-SEC-FILE.
    ///
    ///            EXEC CICS READPREV
    ///                 DATASET   (WS-USRSEC-FILE)
    ///                 INTO      (SEC-USER-DATA)
    ///                 LENGTH    (LENGTH OF SEC-USER-DATA)
    ///                 RIDFLD    (SEC-USR-ID)
    ///                 KEYLENGTH (LENGTH OF SEC-USR-ID)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                    CONTINUE
    ///                WHEN DFHRESP(ENDFILE)
    ///                    CONTINUE
    ///                    SET USER-SEC-EOF TO TRUE
    ///                    MOVE 'You have reached the top of the page...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///                WHEN OTHER
    ///                    DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD
    ///                    MOVE 'Y'     TO WS-ERR-FLG
    ///                    MOVE 'Unable to lookup User...' TO
    ///                                    WS-MESSAGE
    ///                    MOVE -1       TO USRIDINL OF COUSR0AI
    ///                    PERFORM SEND-USRLST-SCREEN
    ///            END-EVALUATE.
    ///
    ///       *----------------------------------------------------------------*
    ///       *                      ENDBR-USER-SEC-FILE
    ///       *----------------------------------------------------------------*
    /// ```
    fn readprev_user_sec_file(&mut self) -> Result<(), Leave> {
        let mut ridfld = self.s.sec_user_data.sec_usr_id().to_vec();
        let into = self.s.sec_user_data.as_bytes_mut();
        let resp = self
            .cics
            .readprev(self.s.ws_variables.ws_usrsec_file(), into, &mut ridfld);
        self.s.sec_user_data.set_sec_usr_id(&ridfld);
        self.responded(resp);
        match resp {
            resp::NORMAL => {}
            resp::ENDFILE => {
                self.s.ws_variables.set_ws_user_sec_eof(b"Y");
                self.message(b"You have reached the top of the page...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
            _ => {
                self.display_resp();
                self.error(b"Unable to lookup User...");
                self.s.cousr0ai.set_usridinl(&literal(-1));
                self.send_usrlst_screen()?;
            }
        }
        Ok(())
    }

    /// `ENDBR-USER-SEC-FILE` (`cbl/COUSR00C.cbl:687-695`).
    ///
    /// ```text
    ///        ENDBR-USER-SEC-FILE.
    ///
    ///            EXEC CICS ENDBR
    ///                 DATASET   (WS-USRSEC-FILE)
    ///            END-EXEC.
    ///
    ///       *
    ///       * Ver: CardDemo_v1.0-15-g27d6c6f-68 Date: 2022-07-19 23:12:34 CDT
    ///       *
    /// ```
    fn endbr_user_sec_file(&mut self) -> Result<(), Leave> {
        let resp = self.cics.endbr(self.s.ws_variables.ws_usrsec_file());
        self.cics.unhandled(resp)?;
        Ok(())
    }
}
