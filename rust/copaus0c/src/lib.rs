//! COPAUS0C, an online (CICS) program, ported to Rust from
//! `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The list of a customer's card authorizations that wait to be settled, five
//! a screen: transaction CPVS. The accounts, customers and cards are VSAM
//! files; the authorizations are in CardDemo's IMS database, each account's
//! summary (PAUTSUM0) over its authorizations (PAUTDTL1).
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - an error does not stop it. After a message that a record is missing, or that
//!   the PSB cannot be scheduled, it goes on to the next read, and a DL/I
//!   call without a PSB ends the task: abend DHTH;
//! - it sends the screen at each error and once more at the end, and a send
//!   commits, which frees the PSB: what comes after has no database;
//! - an account that is not found shows the name and the limits of the record
//!   areas as they are, blanks and zeros;
//! - the commarea has the first key of twenty pages. Page 21 puts its own over
//!   the key of the last line, page 22 over the page number itself. Past the
//!   commarea the original writes on whatever follows it; the port stops;
//! - PF7 and PF8 read the account in the commarea, not the one on the screen;
//! - the name and the address are put over what the screen had, not cleared first.

pub mod generated;

use cobol_cics::{resp, Ssa, Status};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{Field, Store};
use cobol_record::runtime::{before_space, blank, digits, literal, string_into};
use cobol_record::{RecordError, Spec, Stored};
use generated::records::copau0ai::Copau0ai;
use generated::records::copau0ao::Copau0ao;
use generated::records::pending_auth_details::{PendingAuthDetails, SPECS as DETAILS};
use generated::records::pending_auth_summary::SPECS as SUMMARY;
use generated::storage::Storage;
use std::ops::Range;

/// The attributes of a selection: unprotected, protected.
const DFHBMUNP: &[u8] = b" ";
const DFHBMPRO: &[u8] = b"-";
/// Where CDEMO-CPVS-PAUKEY-PREV-PG starts in the commarea.
const PREV_PG: usize = 169;

type Set = fn(&mut Copau0ai, &[u8]);
/// Each line of the list: an authorization's transaction, date, time, type,
/// approval, state and amount.
const LINES: [[Set; 7]; 5] = [
    [
        Copau0ai::set_trnid01i,
        Copau0ai::set_pdate01i,
        Copau0ai::set_ptime01i,
        Copau0ai::set_ptype01i,
        Copau0ai::set_paprv01i,
        Copau0ai::set_pstat01i,
        Copau0ai::set_pamt001i,
    ],
    [
        Copau0ai::set_trnid02i,
        Copau0ai::set_pdate02i,
        Copau0ai::set_ptime02i,
        Copau0ai::set_ptype02i,
        Copau0ai::set_paprv02i,
        Copau0ai::set_pstat02i,
        Copau0ai::set_pamt002i,
    ],
    [
        Copau0ai::set_trnid03i,
        Copau0ai::set_pdate03i,
        Copau0ai::set_ptime03i,
        Copau0ai::set_ptype03i,
        Copau0ai::set_paprv03i,
        Copau0ai::set_pstat03i,
        Copau0ai::set_pamt003i,
    ],
    [
        Copau0ai::set_trnid04i,
        Copau0ai::set_pdate04i,
        Copau0ai::set_ptime04i,
        Copau0ai::set_ptype04i,
        Copau0ai::set_paprv04i,
        Copau0ai::set_pstat04i,
        Copau0ai::set_pamt004i,
    ],
    [
        Copau0ai::set_trnid05i,
        Copau0ai::set_pdate05i,
        Copau0ai::set_ptime05i,
        Copau0ai::set_ptype05i,
        Copau0ai::set_paprv05i,
        Copau0ai::set_pstat05i,
        Copau0ai::set_pamt005i,
    ],
];
/// The attribute byte of its selection.
const ATTRIBUTES: [Set; 5] = [
    Copau0ai::set_sel0001a,
    Copau0ai::set_sel0002a,
    Copau0ai::set_sel0003a,
    Copau0ai::set_sel0004a,
    Copau0ai::set_sel0005a,
];
/// What the terminal sends in its selection.
const SELECTIONS: [fn(&Copau0ai) -> &[u8]; 5] = [
    Copau0ai::sel0001i,
    Copau0ai::sel0002i,
    Copau0ai::sel0003i,
    Copau0ai::sel0004i,
    Copau0ai::sel0005i,
];

/// An amount of a segment, whatever its bytes are, for a MOVE that edits it.
fn amount(segment: &[u8], specs: &[Spec], name: &str) -> Stored {
    let spec = specs.iter().find(|s| s.name == name);
    cobol_record::unpacked(segment, spec.expect("an item of the segment"))
}

/// A count of a segment.
fn count(item: Result<Field, RecordError>) -> Field {
    item.expect("a halfword is a number")
}

/// STATUS-OK.
fn ok(status: Status) -> bool {
    matches!(&status, b"  " | b"FW")
}

/// What comes before the first two spaces in a row.
fn before_two(source: &[u8]) -> &[u8] {
    let end = source.windows(2).position(|w| w == b"  ");
    &source[..end.unwrap_or(source.len())]
}

/// The bytes of a page's first key in the commarea. As in the original
/// nothing keeps the page inside the table of 20.
fn prev_pg(page: i64) -> Range<usize> {
    let start = PREV_PG as i64 + (page - 1) * 8;
    let start = usize::try_from(start).expect("a page the commarea has room for");
    start..start + 8
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COPAUS0C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:176`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        // MAIN-PARA ends with RETURN: control never falls through it.
        self.main_para()
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Copau0ao)) {
        let mut view = self.s.copau0ao();
        change(&mut view);
        self.s.set_copau0ao(&view);
    }

    /// `MOVE -1 TO ACCTIDL`: the cursor goes to the account.
    fn at_account(&mut self) {
        self.s.copau0ai.set_acctidl(&literal(-1));
    }

    /// `MOVE ... TO WS-MESSAGE`.
    fn message(&mut self, text: &[u8]) {
        self.s.ws_variables.set_ws_message(text);
    }

    /// `STRING ... INTO WS-MESSAGE`, which leaves what is past its end.
    fn message_over(&mut self, parts: &[&[u8]]) {
        let mut message = self.s.ws_variables.ws_message().to_vec();
        string_into(&mut message, parts);
        self.s.ws_variables.set_ws_message(&message);
    }

    /// Neither the last authorization nor an error yet.
    fn reading(&self) -> bool {
        let w = &self.s.ws_switches;
        w.ws_auths_eof() == b"N" && w.ws_err_flg() == b"N"
    }

    /// `CDEMO-CPVS-PAGE-NUM`.
    fn page_num(&self) -> i64 {
        let page = self.s.carddemo_commarea.cdemo_cpvs_page_num();
        let page = page.expect("a halfword is a number").decimal().value();
        i64::try_from(page).expect("a halfword")
    }

    /// `COMPUTE CDEMO-CPVS-PAGE-NUM = CDEMO-CPVS-PAGE-NUM` and so many.
    fn turn_page(&mut self, pages: i64) {
        let c = &mut self.s.carddemo_commarea;
        let mut page = c.cdemo_cpvs_page_num().expect("a halfword is a number");
        let turned = page.decimal().add(&literal(pages).decimal());
        // Without ON SIZE ERROR the high-order digits are lost.
        let _ = page.store(&turned, Store::TRUNCATE);
        c.set_cdemo_cpvs_page_num(&page);
    }

    /// DIBSTAT into IMS-RETURN-CODE.
    fn returned(&mut self, status: Status) -> Status {
        self.s.ws_ims_variables.set_ims_return_code(&status);
        status
    }

    /// The message of a DL/I status the program does not expect, on the screen.
    fn dli_error(&mut self, text: &[u8]) -> Result<(), Leave> {
        self.s.ws_switches.set_ws_err_flg(b"Y");
        let status = self.s.ws_ims_variables.ims_return_code().to_vec();
        self.message_over(&[text, &status]);
        self.at_account();
        self.send_paulst_screen()
    }

    /// A GNP, and what it says of the authorizations left.
    fn next_authorization(&mut self, path: Ssa, error: &[u8]) -> Result<(), Leave> {
        let into = self.s.pending_auth_details.as_bytes_mut();
        let status = self.cics.dli("GNP", 1, &[path], into)?;
        match &self.returned(status) {
            b"  " | b"FW" => self.s.ws_switches.set_ws_auths_eof(b"N"),
            b"GE" | b"GB" => self.s.ws_switches.set_ws_auths_eof(b"Y"),
            _ => self.dli_error(error)?,
        }
        Ok(())
    }

    /// READ of a record by its key: RESP and RESP2 into WS-RESP-CD and
    /// WS-REAS-CD, and, if it is not NORMAL, the message, on the screen.
    fn read(&mut self, resp: i32, what: &[u8], id: &[u8], file: &[u8]) -> Result<(), Leave> {
        let reas = self.cics.eib.resp2();
        let v = &mut self.s.ws_variables;
        v.set_ws_resp_cd(&literal(resp));
        v.set_ws_reas_cd(&literal(reas));
        if resp == resp::NORMAL {
            return Ok(());
        }
        let said: &[u8] = if resp == resp::NOTFND {
            b" not found in "
        } else {
            self.s.ws_switches.set_ws_err_flg(b"Y");
            b" System error while reading "
        };
        v.set_ws_resp_cd_dis(&literal(resp));
        v.set_ws_reas_cd_dis(&literal(reas));
        let codes = [v.ws_resp_cd_dis_stored(), v.ws_reas_cd_dis_stored()];
        let [resp, reas] = codes.map(|c| c.bytes);
        self.message_over(&[
            what,
            id,
            said,
            file,
            b" file. Resp:",
            &resp,
            b" Reas:",
            &reas,
        ]);
        self.at_account();
        self.send_paulst_screen()
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:178-260`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///       *****************************************************************
    ///
    ///            SET ERR-FLG-OFF TO TRUE
    ///            SET AUTHS-NOT-EOF TO TRUE
    ///            SET NEXT-PAGE-NO TO TRUE
    ///            SET SEND-ERASE-YES TO TRUE
    ///
    ///            MOVE SPACES TO WS-MESSAGE ERRMSGO OF COPAU0AO
    ///
    ///            MOVE -1       TO ACCTIDL OF COPAU0AI
    ///
    ///            IF EIBCALEN = 0
    ///                INITIALIZE CARDDEMO-COMMAREA
    ///                MOVE WS-PGM-AUTH-SMRY    TO CDEMO-TO-PROGRAM
    ///
    ///                SET CDEMO-PGM-REENTER    TO TRUE
    ///                MOVE LOW-VALUES          TO COPAU0AO
    ///                MOVE -1                  TO ACCTIDL OF COPAU0AI
    ///
    ///               PERFORM SEND-PAULST-SCREEN
    ///            ELSE
    ///                MOVE DFHCOMMAREA(1:EIBCALEN) TO CARDDEMO-COMMAREA
    ///
    ///                IF NOT CDEMO-PGM-REENTER
    ///                   SET CDEMO-PGM-REENTER     TO TRUE
    ///
    ///                   MOVE LOW-VALUES           TO COPAU0AO
    ///
    ///                   IF CDEMO-ACCT-ID IS NUMERIC
    ///                      MOVE CDEMO-ACCT-ID     TO WS-ACCT-ID
    ///                                                ACCTIDO OF COPAU0AO
    ///                   ELSE
    ///                      MOVE SPACE             TO ACCTIDO OF COPAU0AO
    ///                      MOVE LOW-VALUES        TO WS-ACCT-ID
    ///                   END-IF
    ///
    ///                   PERFORM GATHER-DETAILS
    ///
    ///                   SET SEND-ERASE-YES TO TRUE
    ///
    ///                   PERFORM SEND-PAULST-SCREEN
    ///
    ///                ELSE
    ///                   PERFORM RECEIVE-PAULST-SCREEN
    ///
    ///                   EVALUATE EIBAID
    ///                      WHEN DFHENTER
    ///                        PERFORM PROCESS-ENTER-KEY
    ///
    ///                        IF WS-ACCT-ID = LOW-VALUES
    ///                           MOVE SPACE           TO ACCTIDO   OF COPAU0AO
    ///                        ELSE
    ///                           MOVE WS-ACCT-ID      TO ACCTIDO   OF COPAU0AO
    ///                        END-IF
    ///
    ///                        PERFORM SEND-PAULST-SCREEN
    ///                      WHEN DFHPF3
    ///                        MOVE WS-PGM-MENU        TO CDEMO-TO-PROGRAM
    ///                        PERFORM RETURN-TO-PREV-SCREEN
    ///                        PERFORM SEND-PAULST-SCREEN
    ///                      WHEN DFHPF7
    ///                        PERFORM PROCESS-PF7-KEY
    ///                        PERFORM SEND-PAULST-SCREEN
    ///                      WHEN DFHPF8
    ///                        PERFORM PROCESS-PF8-KEY
    ///                        PERFORM SEND-PAULST-SCREEN
    ///                      WHEN OTHER
    ///                        MOVE 'Y'              TO WS-ERR-FLG
    ///                        MOVE -1               TO ACCTIDL OF COPAU0AI
    ///                        MOVE CCDA-MSG-INVALID-KEY  TO WS-MESSAGE
    ///                        PERFORM SEND-PAULST-SCREEN
    ///                   END-EVALUATE
    ///                END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///                      TRANSID (WS-CICS-TRANID)
    ///                      COMMAREA (CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        let w = &mut self.s.ws_switches;
        w.set_ws_err_flg(b"N");
        w.set_ws_auths_eof(b"N");
        w.set_ws_send_erase_flg(b"Y");
        self.s.carddemo_commarea.set_cdemo_cpvs_next_page_flg(b"N");
        self.message(b" ");
        self.out(|o| o.set_errmsgo(b" "));
        self.at_account();
        if self.cics.eib.calen() == 0 {
            let c = &mut self.s.carddemo_commarea;
            c.initialize();
            c.set_cdemo_to_program(self.s.ws_variables.ws_pgm_auth_smry());
            c.set_cdemo_pgm_context(&literal(1));
            self.out(|o| o.as_bytes_mut().fill(0));
            self.at_account();
            self.send_paulst_screen()?;
        } else {
            let c = &mut self.s.carddemo_commarea;
            c.set_carddemo_commarea(&self.commarea);
            if c.cdemo_pgm_context_stored().whole() != 1 {
                c.set_cdemo_pgm_context(&literal(1));
                let account = c.cdemo_acct_id_stored().bytes;
                let numeric = account.iter().all(u8::is_ascii_digit);
                let (kept, shown): (&[u8], &[u8]) = if numeric {
                    (&account, &account)
                } else {
                    (&[0; 11], b" ")
                };
                self.s.ws_variables.set_ws_acct_id(kept);
                self.out(|o| {
                    o.as_bytes_mut().fill(0);
                    o.set_acctido(shown);
                });
                self.gather_details()?;
                self.s.ws_switches.set_ws_send_erase_flg(b"Y");
            } else {
                self.receive_paulst_screen()?;
                match self.cics.eib.key() {
                    "ENTER" => {
                        self.process_enter_key()?;
                        let account = self.s.ws_variables.ws_acct_id().to_vec();
                        let none = account.iter().all(|&b| b == 0);
                        self.out(|o| o.set_acctido(if none { b" " } else { &account }));
                    }
                    "PF3" => {
                        let menu = self.s.ws_variables.ws_pgm_menu();
                        self.s.carddemo_commarea.set_cdemo_to_program(menu);
                        self.return_to_prev_screen()?;
                    }
                    "PF7" => self.process_pf7_key()?,
                    "PF8" => self.process_pf8_key()?,
                    _ => {
                        self.s.ws_switches.set_ws_err_flg(b"Y");
                        self.at_account();
                        let invalid = self.s.ccda_common_messages.ccda_msg_invalid_key();
                        self.s.ws_variables.set_ws_message(invalid);
                    }
                }
            }
            self.send_paulst_screen()?;
        }
        self.cics.return_(
            Some(self.s.ws_variables.ws_cics_tranid()),
            self.s.carddemo_commarea.as_bytes(),
        )?;
        Err(Leave::Ended)
    }

    /// `PROCESS-ENTER-KEY` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:261-341`).
    ///
    /// ```text
    ///        PROCESS-ENTER-KEY.
    ///       *****************************************************************
    ///
    ///            IF ACCTIDI OF COPAU0AI = SPACES OR LOW-VALUES
    ///               MOVE LOW-VALUES                 TO WS-ACCT-ID
    ///
    ///               MOVE 'Y'                        TO WS-ERR-FLG
    ///               MOVE
    ///               'Please enter Acct Id...'       TO WS-MESSAGE
    ///
    ///               MOVE -1                         TO ACCTIDL OF COPAU0AI
    ///            ELSE
    ///               IF ACCTIDI OF COPAU0AI IS NOT NUMERIC
    ///                 MOVE LOW-VALUES               TO WS-ACCT-ID
    ///
    ///                 MOVE 'Y'                      TO WS-ERR-FLG
    ///                 MOVE
    ///                 'Acct Id must be Numeric ...' TO WS-MESSAGE
    ///
    ///                 MOVE -1                       TO ACCTIDL OF COPAU0AI
    ///
    ///               ELSE
    ///                 MOVE ACCTIDI OF COPAU0AI      TO WS-ACCT-ID
    ///                                                  CDEMO-ACCT-ID
    ///                 EVALUATE TRUE
    ///                   WHEN SEL0001I OF COPAU0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0001I OF COPAU0AI TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE CDEMO-CPVS-AUTH-KEYS(1)
    ///                                              TO CDEMO-CPVS-PAU-SELECTED
    ///                   WHEN SEL0002I OF COPAU0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0002I OF COPAU0AI TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE CDEMO-CPVS-AUTH-KEYS(2)
    ///                                              TO CDEMO-CPVS-PAU-SELECTED
    ///                   WHEN SEL0003I OF COPAU0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0003I OF COPAU0AI TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE CDEMO-CPVS-AUTH-KEYS(3)
    ///                                              TO CDEMO-CPVS-PAU-SELECTED
    ///                   WHEN SEL0004I OF COPAU0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0004I OF COPAU0AI TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE CDEMO-CPVS-AUTH-KEYS(4)
    ///                                              TO CDEMO-CPVS-PAU-SELECTED
    ///                   WHEN SEL0005I OF COPAU0AI NOT = SPACES AND LOW-VALUES
    ///                    MOVE SEL0005I OF COPAU0AI TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE CDEMO-CPVS-AUTH-KEYS(5)
    ///                                              TO CDEMO-CPVS-PAU-SELECTED
    ///                   WHEN OTHER
    ///                    MOVE SPACES   TO CDEMO-CPVS-PAU-SEL-FLG
    ///                    MOVE SPACES   TO CDEMO-CPVS-PAU-SELECTED
    ///                 END-EVALUATE
    ///                 IF (CDEMO-CPVS-PAU-SEL-FLG NOT = SPACES AND LOW-VALUES)
    ///                    AND
    ///                    (CDEMO-CPVS-PAU-SELECTED NOT = SPACES AND LOW-VALUES)
    ///                    EVALUATE CDEMO-CPVS-PAU-SEL-FLG
    ///                      WHEN 'S'
    ///                      WHEN 's'
    ///                         MOVE WS-PGM-AUTH-DTL  TO CDEMO-TO-PROGRAM
    ///                         MOVE WS-CICS-TRANID   TO CDEMO-FROM-TRANID
    ///                         MOVE WS-PGM-AUTH-SMRY TO CDEMO-FROM-PROGRAM
    ///                         MOVE 0                TO CDEMO-PGM-CONTEXT
    ///                         SET CDEMO-PGM-ENTER   TO TRUE
    ///
    ///                         EXEC CICS
    ///                             XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                             COMMAREA(CARDDEMO-COMMAREA)
    ///                         END-EXEC
    ///                      WHEN OTHER
    ///                        MOVE
    ///                        'Invalid selection. Valid value is S'
    ///                                               TO WS-MESSAGE
    ///                        MOVE -1                TO ACCTIDL OF COPAU0AI
    ///                    END-EVALUATE
    ///                 END-IF
    ///
    ///               END-IF
    ///            END-IF
    ///
    ///            PERFORM GATHER-DETAILS
    ///            .
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn process_enter_key(&mut self) -> Result<(), Leave> {
        let account = self.s.copau0ai.acctidi().to_vec();
        if blank(&account) || !account.iter().all(u8::is_ascii_digit) {
            self.s.ws_variables.set_ws_acct_id(&[0; 11]);
            self.s.ws_switches.set_ws_err_flg(b"Y");
            self.message(if blank(&account) {
                b"Please enter Acct Id..."
            } else {
                b"Acct Id must be Numeric ..."
            });
            self.at_account();
            return self.gather_details();
        }
        self.s.ws_variables.set_ws_acct_id(&account);
        let i = &self.s.copau0ai;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_acct_id(&digits(&account, 11));
        let chosen = SELECTIONS.iter().position(|selection| !blank(selection(i)));
        if let Some(line) = chosen {
            c.set_cdemo_cpvs_pau_sel_flg(SELECTIONS[line](i));
            let key = c.cdemo_cpvs_auth_keys(line + 1).to_vec();
            c.set_cdemo_cpvs_pau_selected(&key);
        } else {
            c.set_cdemo_cpvs_pau_sel_flg(b" ");
            c.set_cdemo_cpvs_pau_selected(b" ");
        }
        if !blank(c.cdemo_cpvs_pau_sel_flg()) && !blank(c.cdemo_cpvs_pau_selected()) {
            if matches!(c.cdemo_cpvs_pau_sel_flg(), b"S" | b"s") {
                let v = &self.s.ws_variables;
                c.set_cdemo_to_program(v.ws_pgm_auth_dtl());
                c.set_cdemo_from_tranid(v.ws_cics_tranid());
                c.set_cdemo_from_program(v.ws_pgm_auth_smry());
                c.set_cdemo_pgm_context(&literal(0));
                let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
                self.cics.unhandled(resp)?;
                return Err(Leave::Ended);
            }
            self.message(b"Invalid selection. Valid value is S");
            self.at_account();
        }
        self.gather_details()
    }

    /// `GATHER-DETAILS` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:342-361`).
    ///
    /// ```text
    ///        GATHER-DETAILS.
    ///       *****************************************************************
    ///
    ///            MOVE -1       TO ACCTIDL OF COPAU0AI
    ///
    ///            MOVE 0        TO CDEMO-CPVS-PAGE-NUM
    ///
    ///            IF WS-ACCT-ID NOT = LOW-VALUES
    ///               PERFORM GATHER-ACCOUNT-DETAILS
    ///
    ///               PERFORM INITIALIZE-AUTH-DATA
    ///
    ///               IF FOUND-PAUT-SMRY-SEG
    ///                  PERFORM PROCESS-PAGE-FORWARD
    ///               END-IF
    ///            END-IF
    ///            .
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn gather_details(&mut self) -> Result<(), Leave> {
        self.at_account();
        self.s
            .carddemo_commarea
            .set_cdemo_cpvs_page_num(&literal(0));
        if self.s.ws_variables.ws_acct_id().iter().any(|&b| b != 0) {
            self.gather_account_details()?;
            self.initialize_auth_data()?;
            if self.s.ws_switches.ws_paut_smry_seg_flg() == b"Y" {
                self.process_page_forward()?;
            }
        }
        Ok(())
    }

    /// `PROCESS-PF7-KEY` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:362-387`).
    ///
    /// ```text
    ///        PROCESS-PF7-KEY.
    ///       *****************************************************************
    ///
    ///            IF CDEMO-CPVS-PAGE-NUM > 1
    ///               COMPUTE CDEMO-CPVS-PAGE-NUM = CDEMO-CPVS-PAGE-NUM - 1
    ///
    ///               MOVE CDEMO-CPVS-PAUKEY-PREV-PG(CDEMO-CPVS-PAGE-NUM)
    ///                                            TO WS-AUTH-KEY-SAVE
    ///               PERFORM GET-AUTH-SUMMARY
    ///
    ///               SET SEND-ERASE-NO            TO TRUE
    ///
    ///               SET NEXT-PAGE-YES            TO TRUE
    ///               MOVE -1                      TO ACCTIDL OF COPAU0AI
    ///
    ///               PERFORM INITIALIZE-AUTH-DATA
    ///
    ///               PERFORM PROCESS-PAGE-FORWARD
    ///            ELSE
    ///               MOVE 'You are already at the top of the page...' TO
    ///                                WS-MESSAGE
    ///               SET SEND-ERASE-NO            TO TRUE
    ///            END-IF
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn process_pf7_key(&mut self) -> Result<(), Leave> {
        if self.page_num() > 1 {
            self.turn_page(-1);
            let key = &self.s.carddemo_commarea.as_bytes()[prev_pg(self.page_num())];
            self.s.ws_variables.set_ws_auth_key_save(key);
            self.get_auth_summary()?;
            self.s.ws_switches.set_ws_send_erase_flg(b"N");
            self.s.carddemo_commarea.set_cdemo_cpvs_next_page_flg(b"Y");
            self.at_account();
            self.initialize_auth_data()?;
            self.process_page_forward()?;
        } else {
            self.message(b"You are already at the top of the page...");
            self.s.ws_switches.set_ws_send_erase_flg(b"N");
        }
        Ok(())
    }

    /// `PROCESS-PF8-KEY` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:388-414`).
    ///
    /// ```text
    ///        PROCESS-PF8-KEY.
    ///       *****************************************************************
    ///
    ///            IF CDEMO-CPVS-PAUKEY-LAST = SPACES OR LOW-VALUES
    ///                MOVE LOW-VALUES             TO WS-AUTH-KEY-SAVE
    ///            ELSE
    ///                MOVE CDEMO-CPVS-PAUKEY-LAST TO WS-AUTH-KEY-SAVE
    ///
    ///                PERFORM GET-AUTH-SUMMARY
    ///                PERFORM REPOSITION-AUTHORIZATIONS
    ///            END-IF
    ///
    ///            MOVE -1                         TO ACCTIDL OF COPAU0AI
    ///
    ///            SET SEND-ERASE-NO               TO TRUE
    ///
    ///            IF NEXT-PAGE-YES
    ///                PERFORM INITIALIZE-AUTH-DATA
    ///
    ///                PERFORM PROCESS-PAGE-FORWARD
    ///            ELSE
    ///                MOVE 'You are already at the bottom of the page...'
    ///                                            TO WS-MESSAGE
    ///            END-IF
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn process_pf8_key(&mut self) -> Result<(), Leave> {
        let last = self.s.carddemo_commarea.cdemo_cpvs_paukey_last().to_vec();
        if blank(&last) {
            self.s.ws_variables.set_ws_auth_key_save(&[0; 8]);
        } else {
            self.s.ws_variables.set_ws_auth_key_save(&last);
            self.get_auth_summary()?;
            self.reposition_authorizations()?;
        }
        self.at_account();
        self.s.ws_switches.set_ws_send_erase_flg(b"N");
        if self.s.carddemo_commarea.cdemo_cpvs_next_page_flg() == b"Y" {
            self.initialize_auth_data()?;
            self.process_page_forward()?;
        } else {
            self.message(b"You are already at the bottom of the page...");
        }
        Ok(())
    }

    /// `PROCESS-PAGE-FORWARD` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:415-457`).
    ///
    /// ```text
    ///        PROCESS-PAGE-FORWARD.
    ///       *****************************************************************
    ///
    ///            IF ERR-FLG-OFF
    ///
    ///                MOVE 1             TO  WS-IDX
    ///
    ///                MOVE LOW-VALUES    TO CDEMO-CPVS-PAUKEY-LAST
    ///
    ///                PERFORM UNTIL WS-IDX > 5 OR AUTHS-EOF OR ERR-FLG-ON
    ///                    IF EIBAID = DFHPF7 AND WS-IDX = 1
    ///                       PERFORM REPOSITION-AUTHORIZATIONS
    ///                    ELSE
    ///                       PERFORM GET-AUTHORIZATIONS
    ///                    END-IF
    ///                    IF AUTHS-NOT-EOF AND ERR-FLG-OFF
    ///                        PERFORM POPULATE-AUTH-LIST
    ///                        COMPUTE WS-IDX = WS-IDX + 1
    ///
    ///                        MOVE PA-AUTHORIZATION-KEY TO
    ///                                              CDEMO-CPVS-PAUKEY-LAST
    ///                        IF WS-IDX = 2
    ///                           COMPUTE CDEMO-CPVS-PAGE-NUM =
    ///                                   CDEMO-CPVS-PAGE-NUM + 1
    ///                           MOVE PA-AUTHORIZATION-KEY TO
    ///                           CDEMO-CPVS-PAUKEY-PREV-PG(CDEMO-CPVS-PAGE-NUM)
    ///                        END-IF
    ///                    END-IF
    ///                END-PERFORM
    ///
    ///                IF AUTHS-NOT-EOF AND ERR-FLG-OFF
    ///                    PERFORM GET-AUTHORIZATIONS
    ///                    IF AUTHS-NOT-EOF AND ERR-FLG-OFF
    ///                        SET NEXT-PAGE-YES TO TRUE
    ///                    ELSE
    ///                        SET NEXT-PAGE-NO TO TRUE
    ///                    END-IF
    ///                END-IF
    ///
    ///            END-IF.
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn process_page_forward(&mut self) -> Result<(), Leave> {
        if self.s.ws_switches.ws_err_flg() != b"N" {
            return Ok(());
        }
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_cpvs_paukey_last(&[0; 8]);
        let mut line = 0; // WS-IDX, from 0
        while line < 5 && self.reading() {
            if self.cics.eib.key() == "PF7" && line == 0 {
                self.reposition_authorizations()?;
            } else {
                self.get_authorizations()?;
            }
            if self.reading() {
                self.populate_auth_list(line)?;
                line += 1;
                let key = self.s.pending_auth_details.pa_authorization_key().to_vec();
                self.s.carddemo_commarea.set_cdemo_cpvs_paukey_last(&key);
                if line == 1 {
                    self.turn_page(1);
                    let at = prev_pg(self.page_num());
                    let c = &mut self.s.carddemo_commarea;
                    c.as_bytes_mut()[at].copy_from_slice(&key);
                }
            }
        }
        if self.reading() {
            self.get_authorizations()?;
            let more = if self.reading() { b"Y" } else { b"N" };
            self.s.carddemo_commarea.set_cdemo_cpvs_next_page_flg(more);
        }
        Ok(())
    }

    /// `GET-AUTHORIZATIONS` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:458-487`).
    ///
    /// ```text
    ///        GET-AUTHORIZATIONS.
    ///       *****************************************************************
    ///
    ///            EXEC DLI GNP USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTDTL1)
    ///                INTO (PENDING-AUTH-DETAILS)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET AUTHS-NOT-EOF              TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                WHEN END-OF-DB
    ///                   SET AUTHS-EOF                  TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while reading AUTH Details: Code:'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///
    ///            .
    ///       *****************************************************************
    /// ```
    fn get_authorizations(&mut self) -> Result<(), Leave> {
        let error = b" System error while reading AUTH Details: Code:";
        self.next_authorization(Ssa::all("PAUTDTL1"), error)
    }

    /// `REPOSITION-AUTHORIZATIONS` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:488-521`).
    ///
    /// ```text
    ///        REPOSITION-AUTHORIZATIONS.
    ///       *****************************************************************
    ///
    ///            MOVE WS-AUTH-KEY-SAVE          TO PA-AUTHORIZATION-KEY
    ///
    ///            EXEC DLI GNP USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTDTL1)
    ///                INTO (PENDING-AUTH-DETAILS)
    ///                WHERE (PAUT9CTS = PA-AUTHORIZATION-KEY)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET AUTHS-NOT-EOF              TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                WHEN END-OF-DB
    ///                   SET AUTHS-EOF                  TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while repos. AUTH Details: Code:'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn reposition_authorizations(&mut self) -> Result<(), Leave> {
        let key = self.s.ws_variables.ws_auth_key_save();
        self.s.pending_auth_details.set_pa_authorization_key(key);
        let path = Ssa::of("PAUTDTL1", key);
        let error = b" System error while repos. AUTH Details: Code:";
        self.next_authorization(path, error)
    }

    /// `POPULATE-AUTH-LIST` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:522-607`).
    ///
    /// ```text
    ///        POPULATE-AUTH-LIST.
    ///       *****************************************************************
    ///
    ///            MOVE PA-APPROVED-AMT           TO WS-AUTH-AMT
    ///
    ///            MOVE PA-AUTH-ORIG-TIME(1:2)    TO WS-AUTH-TIME(1:2)
    ///            MOVE PA-AUTH-ORIG-TIME(3:2)    TO WS-AUTH-TIME(4:2)
    ///            MOVE PA-AUTH-ORIG-TIME(5:2)    TO WS-AUTH-TIME(7:2)
    ///
    ///            MOVE PA-AUTH-ORIG-DATE(1:2)    TO WS-CURDATE-YY
    ///            MOVE PA-AUTH-ORIG-DATE(3:2)    TO WS-CURDATE-MM
    ///            MOVE PA-AUTH-ORIG-DATE(5:2)    TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-MM-DD-YY       TO WS-AUTH-DATE
    ///
    ///            IF PA-AUTH-RESP-CODE = '00'
    ///               MOVE 'A'               TO WS-AUTH-APRV-STAT
    ///            ELSE
    ///               MOVE 'D'               TO WS-AUTH-APRV-STAT
    ///            END-IF
    ///
    ///            EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE PA-AUTHORIZATION-KEY
    ///                                           TO CDEMO-CPVS-AUTH-KEYS(1)
    ///
    ///                    MOVE PA-TRANSACTION-ID TO TRNID01I OF COPAU0AI
    ///                    MOVE WS-AUTH-DATE      TO PDATE01I OF COPAU0AI
    ///                    MOVE WS-AUTH-TIME      TO PTIME01I OF COPAU0AI
    ///                    MOVE PA-AUTH-TYPE      TO PTYPE01I OF COPAU0AI
    ///                    MOVE WS-AUTH-APRV-STAT TO PAPRV01I OF COPAU0AI
    ///                    MOVE PA-MATCH-STATUS   TO PSTAT01I OF COPAU0AI
    ///                    MOVE WS-AUTH-AMT       TO PAMT001I OF COPAU0AI
    ///                    MOVE DFHBMUNP          TO SEL0001A OF COPAU0AI
    ///                WHEN 2
    ///                    MOVE PA-AUTHORIZATION-KEY
    ///                                           TO CDEMO-CPVS-AUTH-KEYS(2)
    ///
    ///                    MOVE PA-TRANSACTION-ID TO TRNID02I OF COPAU0AI
    ///                    MOVE WS-AUTH-DATE      TO PDATE02I OF COPAU0AI
    ///                    MOVE WS-AUTH-TIME      TO PTIME02I OF COPAU0AI
    ///                    MOVE PA-AUTH-TYPE      TO PTYPE02I OF COPAU0AI
    ///                    MOVE WS-AUTH-APRV-STAT TO PAPRV02I OF COPAU0AI
    ///                    MOVE PA-MATCH-STATUS   TO PSTAT02I OF COPAU0AI
    ///                    MOVE WS-AUTH-AMT       TO PAMT002I OF COPAU0AI
    ///                    MOVE DFHBMUNP          TO SEL0002A OF COPAU0AI
    ///                WHEN 3
    ///                    MOVE PA-AUTHORIZATION-KEY
    ///                                           TO CDEMO-CPVS-AUTH-KEYS(3)
    ///
    ///                    MOVE PA-TRANSACTION-ID TO TRNID03I OF COPAU0AI
    ///                    MOVE WS-AUTH-DATE      TO PDATE03I OF COPAU0AI
    ///                    MOVE WS-AUTH-TIME      TO PTIME03I OF COPAU0AI
    ///                    MOVE PA-AUTH-TYPE      TO PTYPE03I OF COPAU0AI
    ///                    MOVE WS-AUTH-APRV-STAT TO PAPRV03I OF COPAU0AI
    ///                    MOVE PA-MATCH-STATUS   TO PSTAT03I OF COPAU0AI
    ///                    MOVE WS-AUTH-AMT       TO PAMT003I OF COPAU0AI
    ///                    MOVE DFHBMUNP          TO SEL0003A OF COPAU0AI
    ///                WHEN 4
    ///                    MOVE PA-AUTHORIZATION-KEY
    ///                                           TO CDEMO-CPVS-AUTH-KEYS(4)
    ///
    ///                    MOVE PA-TRANSACTION-ID TO TRNID04I OF COPAU0AI
    ///                    MOVE WS-AUTH-DATE      TO PDATE04I OF COPAU0AI
    ///                    MOVE WS-AUTH-TIME      TO PTIME04I OF COPAU0AI
    ///                    MOVE PA-AUTH-TYPE      TO PTYPE04I OF COPAU0AI
    ///                    MOVE WS-AUTH-APRV-STAT TO PAPRV04I OF COPAU0AI
    ///                    MOVE PA-MATCH-STATUS   TO PSTAT04I OF COPAU0AI
    ///                    MOVE WS-AUTH-AMT       TO PAMT004I OF COPAU0AI
    ///                    MOVE DFHBMUNP          TO SEL0004A OF COPAU0AI
    ///                WHEN 5
    ///                    MOVE PA-AUTHORIZATION-KEY
    ///                                           TO CDEMO-CPVS-AUTH-KEYS(5)
    ///
    ///                    MOVE PA-TRANSACTION-ID TO TRNID05I OF COPAU0AI
    ///                    MOVE WS-AUTH-DATE      TO PDATE05I OF COPAU0AI
    ///                    MOVE WS-AUTH-TIME      TO PTIME05I OF COPAU0AI
    ///                    MOVE PA-AUTH-TYPE      TO PTYPE05I OF COPAU0AI
    ///                    MOVE WS-AUTH-APRV-STAT TO PAPRV05I OF COPAU0AI
    ///                    MOVE PA-MATCH-STATUS   TO PSTAT05I OF COPAU0AI
    ///                    MOVE WS-AUTH-AMT       TO PAMT005I OF COPAU0AI
    ///                    MOVE DFHBMUNP          TO SEL0005A OF COPAU0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///            END-EVALUATE.
    ///
    ///       *****************************************************************
    /// ```
    fn populate_auth_list(&mut self, line: usize) -> Result<(), Leave> {
        let d: &PendingAuthDetails = &self.s.pending_auth_details;
        let v = &mut self.s.ws_variables;
        v.move_ws_auth_amt(&mut amount(d.as_bytes(), &DETAILS, "PA-APPROVED-AMT"));
        let (time, date) = (d.pa_auth_orig_time(), d.pa_auth_orig_date());
        let mut shown = v.ws_auth_time().to_vec();
        shown[0..2].copy_from_slice(&time[0..2]);
        shown[3..5].copy_from_slice(&time[2..4]);
        shown[6..8].copy_from_slice(&time[4..6]);
        v.set_ws_auth_time(&shown);
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_curdate_yy(&digits(&date[0..2], 2));
        dt.set_ws_curdate_mm(&digits(&date[2..4], 2));
        dt.set_ws_curdate_dd(&digits(&date[4..6], 2));
        v.set_ws_auth_date(dt.ws_curdate_mm_dd_yy());
        let approved = d.pa_auth_resp_code() == b"00";
        v.set_ws_auth_aprv_stat(if approved { b"A" } else { b"D" });
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_cpvs_auth_keys(line + 1, d.pa_authorization_key());
        let shown = [
            d.pa_transaction_id(),
            v.ws_auth_date(),
            v.ws_auth_time(),
            d.pa_auth_type(),
            v.ws_auth_aprv_stat(),
            d.pa_match_status(),
            v.ws_auth_amt(),
        ];
        let i = &mut self.s.copau0ai;
        for (set, item) in LINES[line].iter().zip(shown) {
            set(i, item);
        }
        ATTRIBUTES[line](i, DFHBMUNP);
        Ok(())
    }

    /// `INITIALIZE-AUTH-DATA` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:608-664`).
    ///
    /// ```text
    ///        INITIALIZE-AUTH-DATA.
    ///       *****************************************************************
    ///
    ///            PERFORM VARYING WS-IDX FROM 1 BY 1 UNTIL WS-IDX > 5
    ///              EVALUATE WS-IDX
    ///                WHEN 1
    ///                    MOVE DFHBMPRO TO SEL0001A OF COPAU0AI
    ///                    MOVE SPACES   TO TRNID01I OF COPAU0AI
    ///                    MOVE SPACES   TO PDATE01I OF COPAU0AI
    ///                    MOVE SPACES   TO PTIME01I OF COPAU0AI
    ///                    MOVE SPACES   TO PTYPE01I OF COPAU0AI
    ///                    MOVE SPACES   TO PAPRV01I OF COPAU0AI
    ///                    MOVE SPACES   TO PSTAT01I OF COPAU0AI
    ///                    MOVE SPACES   TO PAMT001I OF COPAU0AI
    ///                WHEN 2
    ///                    MOVE DFHBMPRO TO SEL0002A OF COPAU0AI
    ///                    MOVE SPACES   TO TRNID02I OF COPAU0AI
    ///                    MOVE SPACES   TO PDATE02I OF COPAU0AI
    ///                    MOVE SPACES   TO PTIME02I OF COPAU0AI
    ///                    MOVE SPACES   TO PTYPE02I OF COPAU0AI
    ///                    MOVE SPACES   TO PAPRV02I OF COPAU0AI
    ///                    MOVE SPACES   TO PSTAT02I OF COPAU0AI
    ///                    MOVE SPACES   TO PAMT002I OF COPAU0AI
    ///                WHEN 3
    ///                    MOVE DFHBMPRO TO SEL0003A OF COPAU0AI
    ///                    MOVE SPACES   TO TRNID03I OF COPAU0AI
    ///                    MOVE SPACES   TO PDATE03I OF COPAU0AI
    ///                    MOVE SPACES   TO PTIME03I OF COPAU0AI
    ///                    MOVE SPACES   TO PTYPE03I OF COPAU0AI
    ///                    MOVE SPACES   TO PAPRV03I OF COPAU0AI
    ///                    MOVE SPACES   TO PSTAT03I OF COPAU0AI
    ///                    MOVE SPACES   TO PAMT003I OF COPAU0AI
    ///                WHEN 4
    ///                    MOVE DFHBMPRO TO SEL0004A OF COPAU0AI
    ///                    MOVE SPACES   TO TRNID04I OF COPAU0AI
    ///                    MOVE SPACES   TO PDATE04I OF COPAU0AI
    ///                    MOVE SPACES   TO PTIME04I OF COPAU0AI
    ///                    MOVE SPACES   TO PTYPE04I OF COPAU0AI
    ///                    MOVE SPACES   TO PAPRV04I OF COPAU0AI
    ///                    MOVE SPACES   TO PSTAT04I OF COPAU0AI
    ///                    MOVE SPACES   TO PAMT004I OF COPAU0AI
    ///                WHEN 5
    ///                    MOVE DFHBMPRO TO SEL0005A OF COPAU0AI
    ///                    MOVE SPACES   TO TRNID05I OF COPAU0AI
    ///                    MOVE SPACES   TO PDATE05I OF COPAU0AI
    ///                    MOVE SPACES   TO PTIME05I OF COPAU0AI
    ///                    MOVE SPACES   TO PTYPE05I OF COPAU0AI
    ///                    MOVE SPACES   TO PAPRV05I OF COPAU0AI
    ///                    MOVE SPACES   TO PSTAT05I OF COPAU0AI
    ///                    MOVE SPACES   TO PAMT005I OF COPAU0AI
    ///                WHEN OTHER
    ///                    CONTINUE
    ///              END-EVALUATE
    ///            END-PERFORM
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn initialize_auth_data(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.copau0ai;
        for (attribute, line) in ATTRIBUTES.iter().zip(&LINES) {
            attribute(i, DFHBMPRO);
            line.iter().for_each(|set| set(i, b" "));
        }
        Ok(())
    }

    /// `RETURN-TO-PREV-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:665-680`).
    ///
    /// ```text
    ///        RETURN-TO-PREV-SCREEN.
    ///       *****************************************************************
    ///
    ///            IF CDEMO-TO-PROGRAM = LOW-VALUES OR SPACES
    ///                MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM
    ///            END-IF
    ///            MOVE WS-CICS-TRANID  TO CDEMO-FROM-TRANID
    ///            MOVE WS-PGM-AUTH-SMRY TO CDEMO-FROM-PROGRAM
    ///            MOVE ZEROS           TO CDEMO-PGM-CONTEXT
    ///            EXEC CICS
    ///                XCTL PROGRAM(CDEMO-TO-PROGRAM)
    ///                COMMAREA(CARDDEMO-COMMAREA)
    ///            END-EXEC.
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn return_to_prev_screen(&mut self) -> Result<(), Leave> {
        let v = &self.s.ws_variables;
        let c = &mut self.s.carddemo_commarea;
        if blank(c.cdemo_to_program()) {
            c.set_cdemo_to_program(b"COSGN00C");
        }
        c.set_cdemo_from_tranid(v.ws_cics_tranid());
        c.set_cdemo_from_program(v.ws_pgm_auth_smry());
        c.set_cdemo_pgm_context(&literal(0));
        let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `SEND-PAULST-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:681-711`).
    ///
    /// ```text
    ///        SEND-PAULST-SCREEN.
    ///       *****************************************************************
    ///
    ///            IF IMS-PSB-SCHD
    ///               SET IMS-PSB-NOT-SCHD      TO TRUE
    ///               EXEC CICS SYNCPOINT
    ///               END-EXEC
    ///            END-IF
    ///
    ///            PERFORM POPULATE-HEADER-INFO
    ///
    ///            MOVE WS-MESSAGE TO ERRMSGO OF COPAU0AO
    ///
    ///            IF SEND-ERASE-YES
    ///                EXEC CICS SEND
    ///                          MAP('COPAU0A')
    ///                          MAPSET('COPAU00')
    ///                          FROM(COPAU0AO)
    ///                          ERASE
    ///                          CURSOR
    ///                END-EXEC
    ///            ELSE
    ///                EXEC CICS SEND
    ///                          MAP('COPAU0A')
    ///                          MAPSET('COPAU00')
    ///                          FROM(COPAU0AO)
    ///                          CURSOR
    ///                END-EXEC
    ///            END-IF.
    ///
    ///       *****************************************************************
    /// ```
    fn send_paulst_screen(&mut self) -> Result<(), Leave> {
        if self.s.ws_ims_variables.ws_ims_psb_schd_flg() == b"Y" {
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"N");
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
        }
        self.populate_header_info()?;
        let message = self.s.ws_variables.ws_message().to_vec();
        self.out(|o| o.set_errmsgo(&message));
        let from = self.s.copau0ao();
        let flags: &[&str] = match self.s.ws_switches.ws_send_erase_flg() {
            b"Y" => &["ERASE", "CURSOR"],
            _ => &["CURSOR"],
        };
        let resp = self
            .cics
            .send_map(b"COPAU0A", b"COPAU00", from.as_bytes(), flags);
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// `RECEIVE-PAULST-SCREEN` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:712-725`).
    ///
    /// ```text
    ///        RECEIVE-PAULST-SCREEN.
    ///       *****************************************************************
    ///
    ///            EXEC CICS RECEIVE
    ///                      MAP('COPAU0A')
    ///                      MAPSET('COPAU00')
    ///                      INTO(COPAU0AI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///            .
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn receive_paulst_screen(&mut self) -> Result<(), Leave> {
        let into = self.s.copau0ai.as_bytes_mut();
        let resp = self.cics.receive_map(b"COPAU0A", b"COPAU00", into);
        self.s.ws_variables.set_ws_resp_cd(&literal(resp));
        let reas = self.cics.eib.resp2();
        self.s.ws_variables.set_ws_reas_cd(&literal(reas));
        Ok(())
    }

    /// `POPULATE-HEADER-INFO` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:726-749`).
    ///
    /// ```text
    ///        POPULATE-HEADER-INFO.
    ///       *****************************************************************
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF COPAU0AO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF COPAU0AO
    ///            MOVE WS-CICS-TRANID         TO TRNNAMEO OF COPAU0AO
    ///            MOVE WS-PGM-AUTH-SMRY       TO PGMNAMEO OF COPAU0AO
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF COPAU0AO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF COPAU0AO
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn populate_header_info(&mut self) -> Result<(), Leave> {
        let now = self.cics.current_date();
        let dt = &mut self.s.ws_date_time;
        dt.set_ws_curdate_data(&now);
        dt.move_ws_curdate_mm(&mut dt.ws_curdate_month_stored());
        dt.move_ws_curdate_dd(&mut dt.ws_curdate_day_stored());
        dt.set_ws_curdate_yy(&digits(&now[2..4], 2));
        dt.move_ws_curtime_hh(&mut dt.ws_curtime_hours_stored());
        dt.move_ws_curtime_mm(&mut dt.ws_curtime_minute_stored());
        dt.move_ws_curtime_ss(&mut dt.ws_curtime_second_stored());
        let mut view = self.s.copau0ao();
        view.set_title01o(self.s.ccda_screen_title.ccda_title01());
        view.set_title02o(self.s.ccda_screen_title.ccda_title02());
        view.set_trnnameo(self.s.ws_variables.ws_cics_tranid());
        view.set_pgmnameo(self.s.ws_variables.ws_pgm_auth_smry());
        view.set_curdateo(self.s.ws_date_time.ws_curdate_mm_dd_yy());
        view.set_curtimeo(self.s.ws_date_time.ws_curtime_hh_mm_ss());
        self.s.set_copau0ao(&view);
        Ok(())
    }

    /// `GATHER-ACCOUNT-DETAILS` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:750-811`).
    ///
    /// ```text
    ///        GATHER-ACCOUNT-DETAILS.
    ///       *****************************************************************
    ///
    ///            PERFORM GETCARDXREF-BYACCT
    ///            PERFORM GETACCTDATA-BYACCT
    ///            PERFORM GETCUSTDATA-BYCUST
    ///
    ///            MOVE CUST-ID                TO CUSTIDO
    ///            STRING CUST-FIRST-NAME DELIMITED BY SPACES
    ///                   ' ' DELIMITED BY SIZE
    ///                   CUST-MIDDLE-NAME(1:1) DELIMITED BY SIZE
    ///                   ' ' DELIMITED BY SIZE
    ///                   CUST-LAST-NAME DELIMITED BY SPACES
    ///                   INTO CNAMEO
    ///            END-STRING
    ///
    ///            STRING CUST-ADDR-LINE-1 DELIMITED BY '  '
    ///                   ',' DELIMITED BY SIZE
    ///                   CUST-ADDR-LINE-2 DELIMITED BY '  '
    ///                   INTO ADDR001O
    ///            END-STRING
    ///            STRING CUST-ADDR-LINE-3 DELIMITED BY '  '
    ///                   ',' DELIMITED BY SIZE
    ///                   CUST-ADDR-STATE-CD DELIMITED BY SIZE
    ///                   ',' DELIMITED BY SIZE
    ///                   CUST-ADDR-ZIP(1:5) DELIMITED BY SIZE
    ///                   INTO ADDR002O
    ///            END-STRING
    ///
    ///            MOVE CUST-PHONE-NUM-1       TO PHONE1O
    ///            MOVE ACCT-CREDIT-LIMIT      TO WS-DISPLAY-AMT12
    ///            MOVE WS-DISPLAY-AMT12       TO CREDLIMO
    ///            MOVE ACCT-CASH-CREDIT-LIMIT TO WS-DISPLAY-AMT9
    ///            MOVE WS-DISPLAY-AMT9        TO CASHLIMO
    ///
    ///            PERFORM GET-AUTH-SUMMARY
    ///
    ///            IF FOUND-PAUT-SMRY-SEG
    ///               MOVE PA-APPROVED-AUTH-CNT   TO WS-DISPLAY-COUNT
    ///               MOVE WS-DISPLAY-COUNT       TO APPRCNTO
    ///               MOVE PA-DECLINED-AUTH-CNT   TO WS-DISPLAY-COUNT
    ///               MOVE WS-DISPLAY-COUNT       TO DECLCNTO
    ///               MOVE PA-CREDIT-BALANCE      TO WS-DISPLAY-AMT12
    ///               MOVE WS-DISPLAY-AMT12       TO CREDBALO
    ///               MOVE PA-CASH-BALANCE        TO WS-DISPLAY-AMT9
    ///               MOVE WS-DISPLAY-AMT9        TO CASHBALO
    ///               MOVE PA-APPROVED-AUTH-AMT   TO WS-DISPLAY-AMT9
    ///               MOVE WS-DISPLAY-AMT9        TO APPRAMTO
    ///               MOVE PA-DECLINED-AUTH-AMT   TO WS-DISPLAY-AMT9
    ///               MOVE WS-DISPLAY-AMT9        TO DECLAMTO
    ///            ELSE
    ///               MOVE ZERO                   TO APPRCNTO
    ///                                              DECLCNTO
    ///                                              CREDBALO
    ///                                              CASHBALO
    ///                                              APPRAMTO
    ///                                              DECLAMTO
    ///            END-IF
    ///            .
    ///
    ///
    ///       *****************************************************************
    /// ```
    fn gather_account_details(&mut self) -> Result<(), Leave> {
        self.getcardxref_byacct()?;
        self.getacctdata_byacct()?;
        self.getcustdata_bycust()?;
        let mut view = self.s.copau0ao();
        let c = &self.s.customer_record;
        view.set_custido(&c.cust_id_stored().bytes);
        let mut name = view.cnameo().to_vec();
        string_into(
            &mut name,
            &[
                before_space(c.cust_first_name()),
                b" ",
                &c.cust_middle_name()[..1],
                b" ",
                before_space(c.cust_last_name()),
            ],
        );
        view.set_cnameo(&name);
        let mut address = view.addr001o().to_vec();
        let lines = [c.cust_addr_line_1(), c.cust_addr_line_2()].map(before_two);
        string_into(&mut address, &[lines[0], b",", lines[1]]);
        view.set_addr001o(&address);
        let mut address = view.addr002o().to_vec();
        string_into(
            &mut address,
            &[
                before_two(c.cust_addr_line_3()),
                b",",
                c.cust_addr_state_cd(),
                b",",
                &c.cust_addr_zip()[..5],
            ],
        );
        view.set_addr002o(&address);
        view.set_phone1o(c.cust_phone_num_1());
        let a = &self.s.account_record;
        let v = &mut self.s.ws_variables;
        v.move_ws_display_amt12(&mut a.acct_credit_limit_stored());
        view.set_credlimo(v.ws_display_amt12());
        v.move_ws_display_amt9(&mut a.acct_cash_credit_limit_stored());
        view.set_cashlimo(v.ws_display_amt9());
        self.s.set_copau0ao(&view);
        self.get_auth_summary()?;
        let mut view = self.s.copau0ao();
        let p = &self.s.pending_auth_summary;
        let shown = |name| amount(p.as_bytes(), &SUMMARY, name);
        let v = &mut self.s.ws_variables;
        if self.s.ws_switches.ws_paut_smry_seg_flg() == b"Y" {
            v.set_ws_display_count(&count(p.pa_approved_auth_cnt()));
            view.set_apprcnto(&v.ws_display_count_stored().bytes);
            v.set_ws_display_count(&count(p.pa_declined_auth_cnt()));
            view.set_declcnto(&v.ws_display_count_stored().bytes);
            v.move_ws_display_amt12(&mut shown("PA-CREDIT-BALANCE"));
            view.set_credbalo(v.ws_display_amt12());
            v.move_ws_display_amt9(&mut shown("PA-CASH-BALANCE"));
            view.set_cashbalo(v.ws_display_amt9());
            v.move_ws_display_amt9(&mut shown("PA-APPROVED-AUTH-AMT"));
            view.set_appramto(v.ws_display_amt9());
            v.move_ws_display_amt9(&mut shown("PA-DECLINED-AUTH-AMT"));
            view.set_declamto(v.ws_display_amt9());
        } else {
            // MOVE ZERO to an alphanumeric item fills it.
            let zeros = [b'0'; 12];
            view.set_apprcnto(&zeros[..3]);
            view.set_declcnto(&zeros[..3]);
            view.set_credbalo(&zeros);
            view.set_cashbalo(&zeros[..9]);
            view.set_appramto(&zeros[..10]);
            view.set_declamto(&zeros[..10]);
        }
        self.s.set_copau0ao(&view);
        Ok(())
    }

    /// `GETCARDXREF-BYACCT` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:812-864`).
    ///
    /// ```text
    ///        GETCARDXREF-BYACCT.
    ///       *****************************************************************
    ///
    ///       *    Read the Card file. Access via alternate index ACCTID
    ///       *
    ///            MOVE WS-ACCT-ID          TO WS-CARD-RID-ACCT-ID-X
    ///            EXEC CICS READ
    ///                 DATASET   (WS-CARDXREFNAME-ACCT-PATH)
    ///                 RIDFLD    (WS-CARD-RID-ACCT-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-ACCT-ID-X)
    ///                 INTO      (CARD-XREF-RECORD)
    ///                 LENGTH    (LENGTH OF CARD-XREF-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   MOVE XREF-CUST-ID               TO CDEMO-CUST-ID
    ///                   MOVE XREF-CARD-NUM              TO CDEMO-CARD-NUM
    ///                WHEN DFHRESP(NOTFND)
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Account:'
    ///                    WS-ACCT-ID
    ///                   ' not found in XREF file. Resp:' WS-RESP-CD-DIS
    ///                   ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Account:'
    ///                    WS-CARD-RID-ACCT-ID-X
    ///                   ' System error while reading XREF file. Resp:'
    ///                   WS-RESP-CD-DIS ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn getcardxref_byacct(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        let account = v.ws_acct_id().to_vec();
        v.set_ws_card_rid_acct_id_x(&account);
        let x = &mut self.s.card_xref_record;
        let path = v.ws_cardxrefname_acct_path();
        let resp = self.cics.read(path, &account, x.as_bytes_mut(), false);
        if resp == resp::NORMAL {
            let c = &mut self.s.carddemo_commarea;
            c.move_cdemo_cust_id(&mut x.xref_cust_id_stored());
            c.set_cdemo_card_num(&digits(x.xref_card_num(), 16));
        }
        self.read(resp, b"Account:", &account, b"XREF")
    }

    /// `GETACCTDATA-BYACCT` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:865-914`).
    ///
    /// ```text
    ///        GETACCTDATA-BYACCT.
    ///       *****************************************************************
    ///
    ///            MOVE XREF-ACCT-ID            TO WS-CARD-RID-ACCT-ID
    ///            EXEC CICS READ
    ///                 DATASET   (WS-ACCTFILENAME)
    ///                 RIDFLD    (WS-CARD-RID-ACCT-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-ACCT-ID-X)
    ///                 INTO      (ACCOUNT-RECORD)
    ///                 LENGTH    (LENGTH OF ACCOUNT-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   continue
    ///                WHEN DFHRESP(NOTFND)
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Account:'
    ///                    WS-CARD-RID-ACCT-ID-X
    ///                   ' not found in ACCT file. Resp:' WS-RESP-CD-DIS
    ///                   ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Account:'
    ///                    WS-CARD-RID-ACCT-ID-X
    ///                   ' System error while reading ACCT file. Resp:'
    ///                   WS-RESP-CD-DIS ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn getacctdata_byacct(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.move_ws_card_rid_acct_id(&mut self.s.card_xref_record.xref_acct_id_stored());
        let account = v.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.account_record.as_bytes_mut();
        let resp = self.cics.read(v.ws_acctfilename(), &account, into, false);
        self.read(resp, b"Account:", &account, b"ACCT")
    }

    /// `GETCUSTDATA-BYCUST` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:915-965`).
    ///
    /// ```text
    ///        GETCUSTDATA-BYCUST.
    ///       *****************************************************************
    ///
    ///            MOVE XREF-CUST-ID              TO WS-CARD-RID-CUST-ID
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (WS-CUSTFILENAME)
    ///                 RIDFLD    (WS-CARD-RID-CUST-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-CUST-ID-X)
    ///                 INTO      (CUSTOMER-RECORD)
    ///                 LENGTH    (LENGTH OF CUSTOMER-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                   CONTINUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Customer:'
    ///                    WS-CARD-RID-CUST-ID-X
    ///                   ' not found in CUST file. Resp:' WS-RESP-CD-DIS
    ///                   ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///                   MOVE WS-RESP-CD        TO WS-RESP-CD-DIS
    ///                   MOVE WS-REAS-CD        TO WS-REAS-CD-DIS
    ///
    ///                   STRING
    ///                   'Customer:'
    ///                    WS-CARD-RID-CUST-ID-X
    ///                   ' System error while reading CUST file. Resp:'
    ///                   WS-RESP-CD-DIS ' Reas:' WS-REAS-CD-DIS
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///            .
    ///
    ///       *****************************************************************
    /// ```
    fn getcustdata_bycust(&mut self) -> Result<(), Leave> {
        let v = &mut self.s.ws_variables;
        v.move_ws_card_rid_cust_id(&mut self.s.card_xref_record.xref_cust_id_stored());
        let customer = v.ws_card_rid_cust_id_x().to_vec();
        let into = self.s.customer_record.as_bytes_mut();
        let resp = self.cics.read(v.ws_custfilename(), &customer, into, false);
        self.read(resp, b"Customer:", &customer, b"CUST")
    }

    /// `GET-AUTH-SUMMARY` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:966-1000`).
    ///
    /// ```text
    ///        GET-AUTH-SUMMARY.
    ///       *****************************************************************
    ///
    ///            PERFORM SCHEDULE-PSB
    ///
    ///            MOVE CDEMO-ACCT-ID                   TO PA-ACCT-ID
    ///       *    MOVE XREF-ACCT-ID                    TO PA-ACCT-ID
    ///            EXEC DLI GU USING PCB(PAUT-PCB-NUM)
    ///                SEGMENT (PAUTSUM0)
    ///                INTO (PENDING-AUTH-SUMMARY)
    ///                WHERE (ACCNTID = PA-ACCT-ID)
    ///            END-EXEC
    ///
    ///            MOVE DIBSTAT                          TO IMS-RETURN-CODE
    ///            EVALUATE TRUE
    ///                WHEN STATUS-OK
    ///                   SET FOUND-PAUT-SMRY-SEG        TO TRUE
    ///                WHEN SEGMENT-NOT-FOUND
    ///                   SET NFOUND-PAUT-SMRY-SEG       TO TRUE
    ///                WHEN OTHER
    ///                   MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///                   STRING
    ///                   ' System error while reading AUTH Summary: Code:'
    ///                   IMS-RETURN-CODE
    ///                   DELIMITED BY SIZE
    ///                   INTO WS-MESSAGE
    ///                   END-STRING
    ///                   MOVE -1       TO ACCTIDL OF COPAU0AI
    ///                   PERFORM SEND-PAULST-SCREEN
    ///            END-EVALUATE
    ///            .
    ///       *****************************************************************
    ///       * SCHEDULE PSB                                                  *
    ///       *****************************************************************
    /// ```
    fn get_auth_summary(&mut self) -> Result<(), Leave> {
        self.schedule_psb()?;
        let account = self.s.carddemo_commarea.cdemo_acct_id_stored().packed(6);
        let p = &mut self.s.pending_auth_summary;
        p.as_bytes_mut()[..6].copy_from_slice(&account); // PA-ACCT-ID
        let path = Ssa::of("PAUTSUM0", &account);
        let status = self.cics.dli("GU", 1, &[path], p.as_bytes_mut())?;
        match &self.returned(status) {
            b"  " | b"FW" => self.s.ws_switches.set_ws_paut_smry_seg_flg(b"Y"),
            b"GE" => self.s.ws_switches.set_ws_paut_smry_seg_flg(b"N"),
            _ => self.dli_error(b" System error while reading AUTH Summary: Code:")?,
        }
        Ok(())
    }

    /// `SCHEDULE-PSB` (`app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:1001-1031`).
    ///
    /// ```text
    ///        SCHEDULE-PSB.
    ///            EXEC DLI SCHD
    ///                 PSB((PSB-NAME))
    ///                 NODHABEND
    ///            END-EXEC
    ///            MOVE DIBSTAT        TO IMS-RETURN-CODE
    ///            IF PSB-SCHEDULED-MORE-THAN-ONCE
    ///               EXEC DLI TERM
    ///               END-EXEC
    ///
    ///               EXEC DLI SCHD
    ///                    PSB((PSB-NAME))
    ///                    NODHABEND
    ///               END-EXEC
    ///               MOVE DIBSTAT     TO IMS-RETURN-CODE
    ///            END-IF
    ///            IF STATUS-OK
    ///               SET IMS-PSB-SCHD           TO TRUE
    ///            ELSE
    ///               MOVE 'Y'     TO WS-ERR-FLG
    ///
    ///               STRING
    ///                   ' System error while scheduling PSB: Code:'
    ///               IMS-RETURN-CODE
    ///               DELIMITED BY SIZE
    ///               INTO WS-MESSAGE
    ///               END-STRING
    ///               MOVE -1       TO ACCTIDL OF COPAU0AI
    ///               PERFORM SEND-PAULST-SCREEN
    ///            END-IF
    ///            .
    /// ```
    fn schedule_psb(&mut self) -> Result<(), Leave> {
        let psb = self.s.ws_ims_variables.psb_name().to_vec();
        let mut status = self.cics.schd(&psb);
        if &status == b"TC" {
            self.cics.term();
            status = self.cics.schd(&psb);
        }
        if ok(self.returned(status)) {
            self.s.ws_ims_variables.set_ws_ims_psb_schd_flg(b"Y");
            return Ok(());
        }
        self.dli_error(b" System error while scheduling PSB: Code:")
    }
}
