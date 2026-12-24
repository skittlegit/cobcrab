//! BNK1DCS, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1DCS.cbl`.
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

use cbsa::{
    all_digits, as_before, as_typed, cleared, ended, farewell, length, next, place, resps,
    write_down, Screen,
};
use cobol_cics::{passed, resp};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{digits, literal};
use generated::records::ws_comm_area::{self, WsCommArea};
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1DC",
    mapset: b"BNK1DCM",
    cursor: true,
};

// Colours, underlining and attributes, from DFHBMSCA.
const GREEN: &[u8] = b"4";
const NEUTRAL: &[u8] = b"7";
const UNDERLINE: &[u8] = b"4";
const NO_HIGHLIGHT: &[u8] = b"\xFF"; // HIGH-VALUES
const PROTECTED: &[u8] = b"/";
const ASKIP: &[u8] = b"0";
const UNPROTECTED: &[u8] = b"A"; // with the MDT on

const TITLES: [&[u8]; 10] = [
    b"Professor",
    b"Mr",
    b"Mrs",
    b"Miss",
    b"Ms",
    b"Dr",
    b"Drs",
    b"Lord",
    b"Sir",
    b"Lady",
];

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
    /// DFHCOMMAREA, whose items are those of WS-COMM-AREA. The program changes it.
    comm: WsCommArea,
}

/// Run BNK1DCS in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
        comm: WsCommArea::from_bytes(&passed::<266>(commarea)).expect("its length"),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1DCS.cbl:188`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(ABEND-HANDLING)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_handling(),
            ended => ended,
        }
    }

    /// After a command with RESP: go on, or say what failed and abend.
    fn check(&mut self, at: &str, message: &str) -> Result<(), Leave> {
        if self.cics.eib.resp() == resp::NORMAL {
            return Ok(());
        }
        self.failed(at, message)?;
        self.restore_term_def()?;
        self.abend_this_task()
    }

    /// The abend record, and WS-FAIL-INFO.
    fn failed(&mut self, at: &str, message: &str) -> Result<(), Leave> {
        let (resp, resp2) = resps(self.cics);
        write_down(self.cics, at)?;
        let info = &mut self.s.ws_fail_info;
        info.set_ws_cics_fail_msg(format!("BNK1DCS - {message}").as_bytes());
        info.set_ws_cics_resp_disp(&literal(resp));
        info.set_ws_cics_resp2_disp(&literal(resp2));
        Ok(())
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1dci.set_messagei(text);
    }

    /// A message, and `MOVE 'N' TO VALID-DATA-SW`.
    fn refuse(&mut self, text: &[u8]) {
        self.message(text);
        self.s.switches.set_valid_data_sw(b"N");
    }

    fn valid(&self) -> bool {
        self.s.switches.valid_data_sw() == b"Y"
    }

    /// CUSTNOI is zeros or nines, which ask INQCUST for some customer.
    fn any_customer(&self) -> bool {
        let typed = self.s.bnk1dci.custnoi();
        typed == b"0000000000" || typed == b"9999999999"
    }

    /// The customer's fields: MOVE SPACES.
    fn clear_fields(&mut self) {
        let m = &mut self.s.bnk1dci;
        m.set_sortci(b" ");
        m.set_custno2i(b" ");
        m.set_custnami(b" ");
        m.set_custad1i(b" ");
        m.set_custad2i(b" ");
        m.set_custad3i(b" ");
        m.set_dobddi(b" ");
        m.set_dobmmi(b" ");
        m.set_dobyyi(b" ");
        m.set_credsci(b" ");
        m.set_scrdtddi(b" ");
        m.set_scrdtmmi(b" ");
        m.set_scrdtyyi(b" ");
    }

    /// The date of birth on the map, DDMMYYYY.
    fn birth(&self) -> Vec<u8> {
        let m = &self.s.bnk1dci;
        [m.dobddi(), m.dobmmi(), m.dobyyi()].concat()
    }

    /// The date of the credit score's review on the map, DDMMYYYY.
    fn review(&self) -> Vec<u8> {
        let m = &self.s.bnk1dci;
        [m.scrdtddi(), m.scrdtmmi(), m.scrdtyyi()].concat()
    }

    /// The customer on the map, in DFHCOMMAREA, and whether the next ENTER
    /// is to change it (COMM-UPD).
    fn keep(&mut self, update: &[u8]) {
        let (birth, review) = (self.birth(), self.review());
        let (m, c) = (&self.s.bnk1dci, &mut self.comm);
        c.set_ws_comm_eye(b"CUST");
        c.set_ws_comm_scode(m.sortci());
        c.set_ws_comm_custno(m.custno2i());
        c.set_ws_comm_name(m.custnami());
        c.set_ws_comm_addr(&[m.custad1i(), m.custad2i(), m.custad3i()].concat());
        let score = &mut self.s.credit_score_upd_format;
        score.set_credit_score_x(m.credsci());
        c.move_ws_comm_credit_score(&mut score.credit_score_9_stored());
        c.set_ws_comm_update(update);
        // Group moves to PIC 9(8): the bytes as they are.
        for (name, date) in [("WS-COMM-DOB", birth), ("WS-COMM-CS-REVIEW-DATE", review)] {
            let at = place(&ws_comm_area::SPECS, name);
            c.as_bytes_mut()[at..at + 8].copy_from_slice(&date);
        }
    }

    /// The customer in UPDCUST-COMMAREA, on the map.
    fn show_updated(&mut self) {
        let (u, m) = (&self.s.updcust_commarea, &mut self.s.bnk1dci);
        m.set_sortci(u.comm_scode());
        m.set_custno2i(u.comm_custno());
        m.set_custnami(u.comm_name());
        let (address, birth) = (u.comm_addr(), u.comm_dob_group());
        m.set_custad1i(&address[..60]);
        m.set_custad2i(&address[60..120]);
        m.set_custad3i(&address[120..]);
        m.set_dobddi(&birth[..2]);
        m.set_dobmmi(&birth[2..4]);
        m.set_dobyyi(&birth[4..]);
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1DCS.cbl:189-189`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1DCS.cbl:190-394`).
    ///
    /// ```text
    ///        A010.
    ///
    ///       *
    ///       *    Set up the Abend handling
    ///       *
    ///            EXEC CICS HANDLE ABEND
    ///                 LABEL(ABEND-HANDLING)
    ///            END-EXEC.
    ///
    ///            EVALUATE TRUE
    ///
    ///       *
    ///       *       Is it the first time through? If so, send the map
    ///       *       with erased (empty) data fields.
    ///       *
    ///               WHEN EIBCALEN = ZERO
    ///                  MOVE LOW-VALUE TO BNK1DCO
    ///                  MOVE -1 TO CUSTNOL
    ///                  SET SEND-ERASE TO TRUE
    ///                  INITIALIZE WS-COMM-AREA
    ///
    ///                  PERFORM STORE-TERM-DEF
    ///
    ///                  MOVE STORED-UCTRANS TO WS-COMM-TERM
    ///
    ///                  PERFORM SEND-MAP
    ///
    ///       *
    ///       *       If a PA key is pressed, just carry on
    ///       *
    ///               WHEN EIBAID = DFHPA1 OR DFHPA2 OR DFHPA3
    ///                  CONTINUE
    ///
    ///       *
    ///       *       When Pf3 is pressed, return to the main menu
    ///       *
    ///               WHEN EIBAID = DFHPF3
    ///
    ///       *
    ///       *          Set the terminal UCTRAN back to its starting position
    ///       *
    ///                  PERFORM RESTORE-TERM-DEF
    ///
    ///                  EXEC CICS RETURN
    ///                     TRANSID('OMEN')
    ///                     IMMEDIATE
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When Pf5 is pressed (delete customer record), process the
    ///       *       incoming data
    ///       *
    ///               WHEN EIBAID = DFHPF5
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When Pf10 is pressed (update customer record), process the
    ///       *       incoming data
    ///       *
    ///               WHEN EIBAID = DFHPF10
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       If the aid or Pf12 is pressed, then send a termination
    ///       *       message.
    ///       *
    ///               WHEN EIBAID = DFHAID OR DFHPF12
    ///       *
    ///       *          Set the terminal UCTRAN back to its starting position
    ///       *
    ///                  PERFORM RESTORE-TERM-DEF
    ///
    ///                  PERFORM SEND-TERMINATION-MSG
    ///
    ///                  EXEC CICS
    ///                     RETURN
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When CLEAR is pressed
    ///       *
    ///               WHEN EIBAID = DFHCLEAR
    ///       *
    ///       *          Set the terminal UCTRAN back to its starting position
    ///       *
    ///                  PERFORM RESTORE-TERM-DEF
    ///
    ///                  EXEC CICS SEND CONTROL
    ///                           ERASE
    ///                           FREEKB
    ///                  END-EXEC
    ///
    ///                  EXEC CICS RETURN
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When enter is pressed then process the content
    ///       *
    ///               WHEN EIBAID = DFHENTER
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE SPACES                 TO MESSAGEO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  MOVE -1 TO CUSTNOL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *     Having processed the input or processed the error, check
    ///       *     to see if it is the first time through and if it is NOT
    ///       *     the first time through, then set the return information
    ///       *     accordingly.
    ///       *
    ///            IF EIBCALEN NOT = ZERO
    ///               MOVE COMM-TERM OF DFHCOMMAREA   TO WS-COMM-TERM
    ///               MOVE COMM-EYE OF DFHCOMMAREA    TO WS-COMM-EYE
    ///               MOVE COMM-SCODE OF DFHCOMMAREA  TO WS-COMM-SCODE
    ///               MOVE COMM-CUSTNO OF DFHCOMMAREA TO WS-COMM-CUSTNO
    ///               MOVE COMM-NAME OF DFHCOMMAREA   TO WS-COMM-NAME
    ///               MOVE COMM-ADDR OF DFHCOMMAREA   TO WS-COMM-ADDR
    ///               MOVE COMM-DOB OF DFHCOMMAREA    TO WS-COMM-DOB
    ///               MOVE COMM-CREDIT-SCORE OF DFHCOMMAREA
    ///                  TO WS-COMM-CREDIT-SCORE
    ///               MOVE COMM-CS-REVIEW-DATE OF DFHCOMMAREA
    ///                  TO WS-COMM-CS-REVIEW-DATE
    ///                MOVE COMM-UPD OF DFHCOMMAREA   TO WS-COMM-UPDATE
    ///            END-IF.
    ///
    ///            EXEC CICS
    ///               RETURN TRANSID('ODCS')
    ///               COMMAREA(WS-COMM-AREA)
    ///               LENGTH(266)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'A010 - RETURN TRANSID(ODCS) FAIL'
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - A010 - RETURN TRANSID(ODCS) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        self.cics.handle("ABEND LABEL");
        if self.cics.eib.calen() == 0 {
            self.s.bnk1dci.as_bytes_mut().fill(0);
            self.s.bnk1dci.set_custnol(&literal(-1));
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.s.ws_comm_area.initialize();
            self.store_term_def()?;
            let term = self.s.stored_uctrans.stored_uctrans();
            let term = term.expect("a fullword");
            self.s.ws_comm_area.set_ws_comm_term(&term);
            self.send_map()?;
        } else {
            match self.cics.eib.key() {
                "PA1" | "PA2" | "PA3" => {}
                "PF3" => {
                    self.restore_term_def()?;
                    next(self.cics, b"OMEN", b"", true)?;
                }
                // `EIBAID = DFHAID` too, which no key is: DFHAID is all of
                // the copybook.
                "PF12" => {
                    self.restore_term_def()?;
                    self.send_termination_msg()?;
                    ended(self.cics)?;
                }
                "CLEAR" => {
                    self.restore_term_def()?;
                    cleared(self.cics)?;
                }
                "ENTER" | "PF5" | "PF10" => self.process_map()?,
                _ => {
                    self.message(b"Invalid key pressed.");
                    self.s.bnk1dci.set_custnol(&literal(-1));
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
            let (c, w) = (&self.comm, &mut self.s.ws_comm_area);
            w.set_ws_comm_term(&c.ws_comm_term().expect("a fullword"));
            w.set_ws_comm_eye(c.ws_comm_eye());
            w.set_ws_comm_scode(c.ws_comm_scode());
            w.set_ws_comm_custno(c.ws_comm_custno());
            w.set_ws_comm_name(c.ws_comm_name());
            w.set_ws_comm_addr(c.ws_comm_addr());
            w.move_ws_comm_dob(&mut c.ws_comm_dob_stored());
            w.move_ws_comm_credit_score(&mut c.ws_comm_credit_score_stored());
            w.move_ws_comm_cs_review_date(&mut c.ws_comm_cs_review_date_stored());
            w.set_ws_comm_update(c.ws_comm_update());
        }
        next(self.cics, b"ODCS", self.s.ws_comm_area.as_bytes(), false)?;
        self.check(
            "A010 - RETURN TRANSID(ODCS) FAIL",
            "A010 - RETURN TRANSID(ODCS) FAIL",
        )
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1DCS.cbl:400-400`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1DCS.cbl:401-490`).
    ///
    /// ```text
    ///        PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///            PERFORM RECEIVE-MAP.
    ///
    ///       *
    ///       *    Check to see if it just DFHENTER by itself
    ///       *    if it is, then validate the data.
    ///       *
    ///            IF EIBAID = DFHENTER AND COMM-UPD NOT = 'Y'
    ///               MOVE -1 TO CUSTNOL
    ///
    ///               PERFORM EDIT-DATA
    ///
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       get the customer record
    ///       *
    ///               IF VALID-DATA
    ///
    ///                  PERFORM GET-CUST-DATA
    ///               ELSE
    ///                  INITIALIZE INQCUST-COMMAREA
    ///                  SET INQCUST-PCB-POINTER TO NULL
    ///               END-IF
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if it DFHENTER with the UPDATE flag set.
    ///       *    If it is then, we need to validate and process the
    ///       *    updated data.
    ///       *
    ///            IF EIBAID = DFHENTER AND COMM-UPD = 'Y'
    ///               PERFORM EDIT-DATA2
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       update the customer record
    ///       *
    ///               IF VALID-DATA
    ///                  PERFORM UPDATE-CUST-DATA
    ///               END-IF
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if it is pF5 (delete customer), validate
    ///       *    & process accordingly (delete the record).
    ///       *
    ///            IF EIBAID = DFHPF5
    ///               PERFORM EDIT-DATA
    ///
    ///               PERFORM VALIDATE-DATA
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       delete the customer record
    ///       *
    ///               IF VALID-DATA
    ///                  PERFORM DEL-CUST-DATA
    ///               END-IF
    ///               MOVE -1 TO CUSTNOL
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If it is pf10 (update customer) request to
    ///       *    unlock the fields to allow an update to take place.
    ///       *
    ///            IF EIBAID = DFHPF10
    ///               PERFORM EDIT-DATA
    ///               PERFORM VALIDATE-DATA
    ///       *
    ///       *       If the data passes both sets of validation unprotect
    ///       *       the data on the screen
    ///       *
    ///               IF VALID-DATA
    ///                  PERFORM UNPROT-CUST-DATA
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Amend data then press <ENTER>.'
    ///                     DELIMITED BY SIZE,
    ///                     ' '
    ///                     DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///               END-IF
    ///            END-IF.
    ///
    ///            SET SEND-DATAONLY-ALARM TO TRUE.
    ///       *
    ///       *    Output the data to the screen
    ///       *
    ///            PERFORM SEND-MAP.
    /// ```
    fn pm010(&mut self) -> Result<(), Leave> {
        self.receive_map()?;
        let away = literal(-1); // a length that puts the cursor there
        match self.cics.eib.key() {
            "ENTER" if self.comm.ws_comm_update() != b"Y" => {
                self.s.bnk1dci.set_custnol(&away);
                self.edit_data()?;
                if self.valid() {
                    self.get_cust_data()?;
                }
            }
            "ENTER" => {
                self.edit_data2()?;
                if self.valid() {
                    self.update_cust_data()?;
                }
            }
            "PF5" => {
                self.edit_data()?;
                self.validate_data()?;
                if self.valid() {
                    self.del_cust_data()?;
                }
                self.s.bnk1dci.set_custnol(&away);
            }
            _ => {
                // PF10
                self.edit_data()?;
                self.validate_data()?;
                if self.valid() {
                    self.unprot_cust_data()?;
                    self.message(b"Amend data then press <ENTER>.");
                }
            }
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1DCS.cbl:496-496`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1DCS.cbl:497-669`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///
    ///       *
    ///       *    To ensure that we get the correct case and the
    ///       *    terminal doesn't change the case from ower case to
    ///       *    upper case we need to turn off upper case translation, do
    ///       *    the receive and then turn it on again.
    ///       *
    ///
    ///            EXEC CICS INQUIRE
    ///                 TERMINAL(EIBTRMID)
    ///                 UCTRANST(WS-UCTRANS)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If Uppercase translation is switched on, then set it to
    ///       *    NOUCTRAN(451).
    ///       *
    ///            IF WS-UCTRANS = DFHVALUE(UCTRAN) OR
    ///            WS-UCTRANS = DFHVALUE(TRANIDONLY)
    ///
    ///               MOVE DFHVALUE(NOUCTRAN) TO WS-UCTRANS
    ///
    ///               EXEC CICS SET TERMINAL(EIBTRMID)
    ///                  UCTRANST(WS-UCTRANS)
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'RM010 (1) - SET TERMINAL UC FAIL '
    ///                        DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1DCS - RM010 (1) - SET TERMINAL UC FAIL ' TO
    ///                     WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///            END-IF.
    ///
    ///       *
    ///       *    RECEIVE map ASIS
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1DC')
    ///               MAPSET('BNK1DCM')
    ///               INTO(BNK1DCI)
    ///               TERMINAL
    ///               ASIS
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'RM010 - RECEIVE MAP FAIL '
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - RM010 - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///            MOVE CUSTNOI TO INQCUST-CUSTNO.
    ///            MOVE SORTCI  TO INQCUST-SCODE.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        if as_typed(self.cics).1 {
            self.check(
                "RM010 (1) - SET TERMINAL UC FAIL ",
                "RM010 (1) - SET TERMINAL UC FAIL",
            )?;
        }
        let into = self.s.bnk1dci.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        self.check("RM010 - RECEIVE MAP FAIL ", "RM010 - RECEIVE MAP FAIL")?;
        let (m, q) = (&self.s.bnk1dci, &mut self.s.inqcust_commarea);
        q.set_inqcust_custno(&digits(m.custnoi(), 10));
        q.set_inqcust_scode(m.sortci());
        Ok(())
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1DCS.cbl:675-675`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1DCS.cbl:676-700`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            IF CUSTNOL = ZERO OR CUSTNOI = LOW-VALUES
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please enter a customer number.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1  TO CUSTNOL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///
    ///            EXEC CICS BIF DEEDIT
    ///               FIELD(CUSTNOI)
    ///            END-EXEC
    ///
    ///            IF CUSTNOI NOT NUMERIC
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please enter a customer number.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1  TO CUSTNOL
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        let away = literal(-1);
        let m = &mut self.s.bnk1dci;
        if length(m.custnol()) == 0 || m.custnoi().iter().all(|&b| b == 0) {
            m.set_custnol(&away);
            self.refuse(b"Please enter a customer number.");
            return Ok(());
        }
        let mut customer = m.custnoi().to_vec();
        let resp = self.cics.deedit(&mut customer);
        self.cics.unhandled(resp)?;
        m.set_custnoi(&customer);
        if !all_digits(&customer) {
            m.set_custnol(&away);
            self.refuse(b"Please enter a customer number.");
        }
        Ok(())
    }

    /// `EDIT-DATA2` (`src/base/cobol_src/BNK1DCS.cbl:706-706`).
    ///
    /// ```text
    ///        EDIT-DATA2 SECTION.
    /// ```
    fn edit_data2(&mut self) -> Result<(), Leave> {
        self.ed2010()
    }

    /// `ED2010` (`src/base/cobol_src/BNK1DCS.cbl:707-788`).
    ///
    /// ```text
    ///        ED2010.
    ///       *
    ///       *    Perform more validation
    ///       *
    ///
    ///       *
    ///       *    Validate the amended data from the update starting with
    ///       *    Customer Name, this must have a valid title at the begining.
    ///       *
    ///            MOVE CUSTNAMI TO WS-VALIDATE-NAME.
    ///
    ///            UNSTRING WS-VALIDATE-NAME DELIMITED BY SPACE
    ///               INTO WS-UNSTR-TITLE.
    ///
    ///            MOVE ' ' TO WS-TITLE-VALID.
    ///
    ///            EVALUATE WS-UNSTR-TITLE
    ///
    ///               WHEN 'Professor'
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mrs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Miss     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Ms       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Dr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Drs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lord     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Sir      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lady     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN OTHER
    ///                  MOVE 'N' TO WS-TITLE-VALID
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *    Check to see if the title was valid or not
    ///       *
    ///            IF WS-TITLE-VALID = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Valid titles are: Mr,Mrs,Miss,Ms,Dr,Professor,'
    ///                     DELIMITED BY SIZE,
    ///                      'Drs,Lord,Sir,Lady' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               move -1 to custnaml
    ///            END-IF.
    ///
    ///       *
    ///       *    Ensure that the address hasn't been set to spaces,
    ///       *    anything else (other than spaces) is considered to
    ///       *    be valid.
    ///       *
    ///            IF CUSTAD1I = SPACES AND
    ///            CUSTAD2I = SPACES AND
    ///            CUSTAD3I = SPACES
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Address must not be all spaces'
    ///                     DELIMITED BY SIZE,
    ///                      ' - please reenter' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               move -1 to CUSTAD1L
    ///            END-IF.
    /// ```
    fn ed2010(&mut self) -> Result<(), Leave> {
        let away = literal(-1);
        let m = &mut self.s.bnk1dci;
        let name = m.custnami();
        let title = name.split(|&b| b == b' ').next().unwrap_or(name);
        // WS-UNSTR-TITLE has room for nine: Professors will do.
        if !TITLES.contains(&&title[..title.len().min(9)]) {
            m.set_custnaml(&away);
            self.refuse(b"Valid titles are: Mr,Mrs,Miss,Ms,Dr,Professor,Drs,Lord,Sir,Lady");
        }
        let m = &mut self.s.bnk1dci;
        let address = [m.custad1i(), m.custad2i(), m.custad3i()].concat();
        if address.iter().all(|&b| b == b' ') {
            m.set_custad1l(&away);
            self.refuse(b"Address must not be all spaces - please reenter");
        }
        Ok(())
    }

    /// `VALIDATE-DATA` (`src/base/cobol_src/BNK1DCS.cbl:794-794`).
    ///
    /// ```text
    ///        VALIDATE-DATA SECTION.
    /// ```
    fn validate_data(&mut self) -> Result<(), Leave> {
        self.vd010()
    }

    /// `VD010` (`src/base/cobol_src/BNK1DCS.cbl:795-817`).
    ///
    /// ```text
    ///        VD010.
    ///       *
    ///       *    Perform even more attribute validation
    ///       *
    ///       *
    ///       *    This hasn't been set, so we're relying on it being random!
    ///       *
    ///            IF INQCUST-SCODE = '000000'
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'The Sort code / Customer number combination is'
    ///                   DELIMITED BY SIZE,
    ///                   ' not VALID.' DELIMITED BY SIZE
    ///                   INTO MESSAGEO
    ///            END-IF.
    ///            IF CUSTNOI = ZERO OR CUSTNOI = '9999999999'
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'The customer number is'
    ///                   DELIMITED BY SIZE,
    ///                   ' not VALID.' DELIMITED BY SIZE
    ///                   INTO MESSAGEO
    ///            END-IF.
    /// ```
    fn vd010(&mut self) -> Result<(), Leave> {
        if self.s.inqcust_commarea.inqcust_scode() == b"000000" {
            self.refuse(b"The Sort code / Customer number combination is not VALID.");
        }
        if self.any_customer() {
            self.refuse(b"The customer number is not VALID.");
        }
        Ok(())
    }

    /// `GET-CUST-DATA` (`src/base/cobol_src/BNK1DCS.cbl:823-823`).
    ///
    /// ```text
    ///        GET-CUST-DATA SECTION.
    /// ```
    fn get_cust_data(&mut self) -> Result<(), Leave> {
        self.gcd010()
    }

    /// `GCD010` (`src/base/cobol_src/BNK1DCS.cbl:824-956`).
    ///
    /// ```text
    ///        GCD010.
    ///       *
    ///       *    Set up the fields required by INQCUST then link to it
    ///       *
    ///            INITIALIZE INQCUST-COMMAREA.
    ///            SET INQCUST-PCB-POINTER TO NULL.
    ///
    ///            MOVE CUSTNOI TO INQCUST-CUSTNO.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('INQCUST')
    ///               COMMAREA(INQCUST-COMMAREA)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///               SYNCONRETURN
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'GCD010 - LINK INQCUST  FAIL '
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - GCD010 - LINK INQCUST  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if there was any data returned,
    ///       *    if not output an error message
    ///       *
    ///            IF INQCUST-NAME = SPACES AND INQCUST-ADDR = SPACES
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Sorry, but that customer number was not found.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES   TO SORTCO
    ///               MOVE SPACES TO CUSTNO2O CUSTNAMO
    ///               MOVE SPACES TO CUSTAD1O CUSTAD2O CUSTAD3O
    ///               MOVE SPACES TO DOBDDO DOBMMO DOBYYO
    ///               MOVE SPACES TO CREDSCO SCRDTDDO SCRDTMMO SCRDTYYO
    ///               move -1 to custnol
    ///               GO TO GCD999
    ///            END-IF.
    ///       *
    ///       *    Set the values on the map
    ///       *
    ///            MOVE INQCUST-SCODE       TO SORTCO.
    ///            MOVE INQCUST-CUSTNO      TO CUSTNO2O.
    ///            MOVE INQCUST-NAME        TO CUSTNAMO.
    ///
    ///            MOVE INQCUST-ADDR TO COMM-ADDR-SPLIT.
    ///            MOVE COMM-ADDR-SPLIT1 TO CUSTAD1O.
    ///            MOVE COMM-ADDR-SPLIT2 TO CUSTAD2O.
    ///            MOVE COMM-ADDR-SPLIT3 TO CUSTAD3O.
    ///
    ///            MOVE INQCUST-DOB          TO COMM-DOB-SPLIT.
    ///            MOVE COMM-DOB-SPLIT-DD   TO DOBDDO.
    ///            MOVE COMM-DOB-SPLIT-MM   TO DOBMMO.
    ///            MOVE COMM-DOB-SPLIT-YYYY TO DOBYYO.
    ///
    ///            MOVE INQCUST-CREDIT-SCORE TO CREDIT-SCORE-9.
    ///            MOVE CREDIT-SCORE-X TO CREDSCO.
    ///
    ///            MOVE INQCUST-CS-REVIEW-DD  TO
    ///               SCRDTDDO.
    ///            MOVE INQCUST-CS-REVIEW-MM TO
    ///               SCRDTMMO.
    ///            MOVE INQCUST-CS-REVIEW-YYYY TO
    ///               SCRDTYYO.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///            IF CUSTNOI = ZERO OR CUSTNOI = '9999999999'
    ///              MOVE   'Customer lookup successful.'
    ///                      TO MESSAGEO
    ///            ELSE
    ///            STRING 'Customer lookup successful. <PF5> to Delete. <PF10'
    ///                  DELIMITED BY SIZE,
    ///                 '> to Update.                       '
    ///                  DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///            END-IF.
    /// ```
    fn gcd010(&mut self) -> Result<(), Leave> {
        let (m, q) = (&self.s.bnk1dci, &mut self.s.inqcust_commarea);
        q.initialize();
        q.set_inqcust_pcb_pointer(&[0; 8]);
        q.set_inqcust_custno(&digits(m.custnoi(), 10));
        self.cics.link(b"INQCUST", q.as_bytes_mut())?;
        self.check(
            "GCD010 - LINK INQCUST  FAIL ",
            "GCD010 - LINK INQCUST  FAIL",
        )?;
        let blank = |item: &[u8]| item.iter().all(|&b| b == b' ');
        let q = self.s.inqcust_commarea.clone();
        if blank(q.inqcust_name()) && blank(q.inqcust_addr()) {
            self.refuse(b"Sorry, but that customer number was not found.");
            self.clear_fields();
            self.s.bnk1dci.set_custnol(&literal(-1));
            return Ok(());
        }
        let score = &mut self.s.credit_score_upd_format;
        score.move_credit_score_9(&mut q.inqcust_credit_score_stored());
        let m = &mut self.s.bnk1dci;
        m.set_sortci(q.inqcust_scode());
        m.set_custno2i(&q.inqcust_custno_stored().bytes);
        m.set_custnami(q.inqcust_name());
        let (address, birth) = (q.inqcust_addr(), q.inqcust_dob());
        m.set_custad1i(&address[..60]);
        m.set_custad2i(&address[60..120]);
        m.set_custad3i(&address[120..]);
        m.set_dobddi(&birth[..2]);
        m.set_dobmmi(&birth[2..4]);
        m.set_dobyyi(&birth[4..]);
        m.set_credsci(score.credit_score_x());
        m.set_scrdtddi(&q.inqcust_cs_review_dd_stored().bytes);
        m.set_scrdtmmi(&q.inqcust_cs_review_mm_stored().bytes);
        m.set_scrdtyyi(&q.inqcust_cs_review_yyyy_stored().bytes);
        self.message(if self.any_customer() {
            b"Customer lookup successful."
        } else {
            b"Customer lookup successful. <PF5> to Delete. <PF10> to Update."
        });
        Ok(())
    }

    /// `DEL-CUST-DATA` (`src/base/cobol_src/BNK1DCS.cbl:961-961`).
    ///
    /// ```text
    ///        DEL-CUST-DATA SECTION.
    /// ```
    fn del_cust_data(&mut self) -> Result<(), Leave> {
        self.dcd010()
    }

    /// `DCD010` (`src/base/cobol_src/BNK1DCS.cbl:962-1115`).
    ///
    /// ```text
    ///        DCD010.
    ///       *
    ///       *    Set up the fields required by DELCUS then link to it
    ///       *
    ///            INITIALIZE DELCUS-COMMAREA
    ///            MOVE CUSTNO2I TO COMM-CUSTNO OF DELCUS-COMMAREA.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('DELCUS')
    ///               COMMAREA(DELCUS-COMMAREA)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///               SYNCONRETURN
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'DCD010 - LINK DELCUS  FAIL '
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - DCD010 - LINK DELCUS  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if there was any data returned,
    ///       *    if not output an error message
    ///       *
    ///            IF COMM-DEL-SUCCESS OF DELCUS-COMMAREA = 'N' AND
    ///            COMM-DEL-FAIL-CD OF DELCUS-COMMAREA = '1'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry but that Cust no was not found.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Customer NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1  TO CUSTNO2L
    ///               MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO
    ///               GO TO DCD999
    ///            END-IF.
    ///
    ///            IF COMM-DEL-SUCCESS OF DELCUS-COMMAREA = 'N' AND
    ///            COMM-DEL-FAIL-CD OF DELCUS-COMMAREA = '2'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry but a datastore error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Action NOT applied.  ' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO
    ///               GO TO DCD999
    ///            END-IF.
    ///
    ///            IF COMM-DEL-SUCCESS OF DELCUS-COMMAREA = 'N' AND
    ///            COMM-DEL-FAIL-CD OF DELCUS-COMMAREA = '3'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry but a delete error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Customer NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO
    ///               GO TO DCD999
    ///            END-IF.
    ///
    ///            IF COMM-DEL-SUCCESS OF DELCUS-COMMAREA = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry but an error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Customer NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO
    ///               GO TO DCD999
    ///            END-IF.
    ///
    ///       *
    ///       *    Set up map data
    ///       *
    ///            MOVE SPACES TO SORTCO.
    ///            MOVE SPACES TO CUSTNO2O.
    ///            MOVE SPACES TO CUSTNAMO.
    ///            MOVE SPACES TO CUSTAD1O.
    ///            MOVE SPACES TO CUSTAD2O.
    ///            MOVE SPACES TO CUSTAD3O.
    ///            MOVE SPACES TO DOBDDO.
    ///            MOVE SPACES TO DOBMMO.
    ///            MOVE SPACES TO DOBYYO.
    ///            MOVE SPACES TO CREDSCO.
    ///            MOVE SPACES TO SCRDTDDO.
    ///            MOVE SPACES TO SCRDTMMO.
    ///            MOVE SPACES TO SCRDTYYO.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///
    ///            STRING 'Customer ' DELIMITED BY SIZE,
    ///               COMM-CUSTNO OF DELCUS-COMMAREA DELIMITED BY SIZE,
    ///               ' and associated accounts were successfully'
    ///               DELIMITED BY SIZE,
    ///               ' deleted.'
    ///               DELIMITED BY SIZE,
    ///            INTO MESSAGEO.
    /// ```
    fn dcd010(&mut self) -> Result<(), Leave> {
        let d = &mut self.s.delcus_commarea;
        d.initialize();
        d.set_comm_custno(self.s.bnk1dci.custno2i());
        self.cics.link(b"DELCUS", d.as_bytes_mut())?;
        self.check("DCD010 - LINK DELCUS  FAIL ", "DCD010 - LINK DELCUS  FAIL")?;
        let d = self.s.delcus_commarea.clone();
        if d.comm_del_success() == b"N" {
            let why: &[u8] = match d.comm_del_fail_cd() {
                b"1" => {
                    self.s.bnk1dci.set_custno2l(&literal(-1));
                    b"Sorry but that Cust no was not found. Customer NOT deleted."
                }
                b"2" => b"Sorry but a datastore error occurred. Action NOT applied.  ",
                b"3" => b"Sorry but a delete error occurred. Customer NOT deleted.",
                _ => b"Sorry but an error occurred. Customer NOT deleted.",
            };
            self.refuse(why);
            self.s.bnk1dci.set_sortci(d.comm_scode());
            return Ok(());
        }
        self.clear_fields();
        let done = [
            b"Customer ",
            d.comm_custno(),
            b" and associated accounts were successfully deleted.",
        ];
        self.message(&done.concat());
        Ok(())
    }

    /// `UPDATE-CUST-DATA` (`src/base/cobol_src/BNK1DCS.cbl:1121-1121`).
    ///
    /// ```text
    ///        UPDATE-CUST-DATA SECTION.
    /// ```
    fn update_cust_data(&mut self) -> Result<(), Leave> {
        self.updcd010()
    }

    /// `UPDCD010` (`src/base/cobol_src/BNK1DCS.cbl:1122-1315`).
    ///
    /// ```text
    ///        UPDCD010.
    ///       *
    ///       *    Set up the fields required by UPDUCUST then link to it
    ///       *
    ///            INITIALIZE UPDCUST-COMMAREA.
    ///
    ///            MOVE SORTCI TO COMM-SCODE OF UPDCUST-COMMAREA.
    ///            MOVE CUSTNO2I TO COMM-CUSTNO OF UPDCUST-COMMAREA.
    ///            MOVE CUSTNAMI TO COMM-NAME OF UPDCUST-COMMAREA.
    ///            STRING CUSTAD1I
    ///                     DELIMITED BY SIZE,
    ///                   CUSTAD2I
    ///                     DELIMITED BY SIZE,
    ///                   CUSTAD3I
    ///                     DELIMITED BY SIZE,
    ///            INTO COMM-ADDR OF UPDCUST-COMMAREA.
    ///
    ///            MOVE DOBDDI TO COMM-DOBX-DD.
    ///            MOVE DOBMMI TO COMM-DOBX-MM.
    ///            MOVE DOBYYI TO COMM-DOBX-YYYY.
    ///            MOVE COMM-DOB-UPD-9 TO COMM-DOB OF UPDCUST-COMMAREA.
    ///            MOVE CREDSCI TO CREDIT-SCORE-X.
    ///            MOVE CREDIT-SCORE-9 TO COMM-CREDIT-SCORE OF UPDCUST-COMMAREA.
    ///
    ///            MOVE SCRDTDDI TO COMM-CS-REVIEWX-DD.
    ///            MOVE SCRDTMMI TO COMM-CS-REVIEWX-MM.
    ///            MOVE SCRDTYYI TO COMM-CS-REVIEWX-YYYY.
    ///            MOVE COMM-CS-REVIEW-UPD-9
    ///              TO COMM-CS-REVIEW-DATE OF UPDCUST-COMMAREA.
    ///
    ///            MOVE SPACE TO COMM-UPD-SUCCESS.
    ///            MOVE SPACE TO COMM-UPD-FAIL-CD.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('UPDCUST')
    ///               COMMAREA(UPDCUST-COMMAREA)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///               SYNCONRETURN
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'UAPDC010 - LINK UPDCUST  FAIL'
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - UPDCD010 - LINK UPDCUST  FAIL    '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    Check to see if there was any data returned,
    ///       *    if not output an error message
    ///       *
    ///            IF COMM-UPD-SUCCESS = 'N'
    ///
    ///               EVALUATE COMM-UPD-FAIL-CD
    ///                  WHEN '1'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but that Cust no was not found.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Customer NOT updated.' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE -1 TO CUSTNO2L
    ///                     MOVE COMM-SCODE OF UPDCUST-COMMAREA   TO SORTCO
    ///                     GO TO UPDCD999
    ///
    ///                  WHEN '2'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but a datastore error occurred.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Customer NOT updated.' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE -1 TO CUSTNO2L
    ///                     MOVE COMM-SCODE OF UPDCUST-COMMAREA   TO SORTCO
    ///                     GO TO UPDCD999
    ///
    ///                  WHEN '3'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but an update error occurred.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Customer NOT updated.' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE COMM-SCODE OF UPDCUST-COMMAREA   TO SORTCO
    ///                     MOVE -1 TO CUSTNO2L
    ///                     GO TO UPDCD999
    ///
    ///                  WHEN OTHER
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but an unknown error occurred.'
    ///                        DELIMITED BY SIZE,
    ///                        ' Customer NOT updated.' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE COMM-SCODE OF UPDCUST-COMMAREA   TO SORTCO
    ///                     MOVE -1 TO CUSTNO2L
    ///                     GO TO UPDCD999
    ///
    ///               END-EVALUATE
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    Set up the map data
    ///       *
    ///            MOVE COMM-SCODE  OF UPDCUST-COMMAREA TO SORTCO.
    ///            MOVE COMM-CUSTNO OF UPDCUST-COMMAREA TO CUSTNO2O.
    ///            MOVE COMM-NAME   OF UPDCUST-COMMAREA TO CUSTNAMO.
    ///
    ///            MOVE COMM-ADDR  OF UPDCUST-COMMAREA TO COMM-ADDR-SPLIT.
    ///            MOVE COMM-ADDR-SPLIT1     TO CUSTAD1O.
    ///            MOVE COMM-ADDR-SPLIT2     TO CUSTAD2O.
    ///            MOVE COMM-ADDR-SPLIT3     TO CUSTAD3O.
    ///
    ///            MOVE COMM-DOB   OF UPDCUST-COMMAREA TO COMM-DOB-SPLIT.
    ///            MOVE COMM-DOB-SPLIT-DD    TO DOBDDO.
    ///            MOVE COMM-DOB-SPLIT-MM    TO DOBMMO.
    ///            MOVE COMM-DOB-SPLIT-YYYY  TO DOBYYO.
    ///
    ///            MOVE COMM-CREDIT-SCORE OF UPDCUST-COMMAREA TO CREDIT-SCORE-9.
    ///            MOVE CREDIT-SCORE-X TO CREDSCO.
    ///
    ///            MOVE COMM-CS-DAY   OF UPDCUST-COMMAREA
    ///               TO SCRDTDDO.
    ///            MOVE COMM-CS-MONTH OF UPDCUST-COMMAREA
    ///               TO SCRDTMMO.
    ///            MOVE COMM-CS-YEAR  OF UPDCUST-COMMAREA
    ///               TO SCRDTYYO.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///            STRING 'Customer ' DELIMITED BY SIZE,
    ///                  COMM-CUSTNO OF UPDCUST-COMMAREA DELIMITED BY SIZE,
    ///                  ' was updated successfully'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO.
    ///            MOVE -1  TO CUSTNOL.
    ///            PERFORM  PROT-CUST-DATA.
    /// ```
    fn updcd010(&mut self) -> Result<(), Leave> {
        let (birth, review) = (self.birth(), self.review());
        let (m, u) = (&self.s.bnk1dci, &mut self.s.updcust_commarea);
        u.initialize();
        u.set_comm_scode(m.sortci());
        u.set_comm_custno(m.custno2i());
        u.set_comm_name(m.custnami());
        u.set_comm_addr(&[m.custad1i(), m.custad2i(), m.custad3i()].concat());
        u.set_comm_dob_group(&birth);
        let score = &mut self.s.credit_score_upd_format;
        score.set_credit_score_x(m.credsci());
        u.move_comm_credit_score(&mut score.credit_score_9_stored());
        u.set_comm_cs_group(&review);
        self.cics.link(b"UPDCUST", u.as_bytes_mut())?;
        self.check(
            "UAPDC010 - LINK UPDCUST  FAIL",
            "UPDCD010 - LINK UPDCUST  FAIL",
        )?;
        let u = self.s.updcust_commarea.clone();
        if u.comm_upd_success() == b"N" {
            self.refuse(match u.comm_upd_fail_cd() {
                b"1" => b"Sorry but that Cust no was not found. Customer NOT updated.",
                b"2" => b"Sorry but a datastore error occurred. Customer NOT updated.",
                b"3" => b"Sorry but an update error occurred. Customer NOT updated.",
                _ => b"Sorry but an unknown error occurred. Customer NOT updated.",
            });
            self.s.bnk1dci.set_custno2l(&literal(-1));
            self.s.bnk1dci.set_sortci(u.comm_scode());
            return Ok(());
        }
        self.show_updated();
        let score = &mut self.s.credit_score_upd_format;
        score.move_credit_score_9(&mut u.comm_credit_score_stored());
        let m = &mut self.s.bnk1dci;
        m.set_credsci(score.credit_score_x());
        m.set_scrdtddi(&u.comm_cs_day_stored().bytes);
        m.set_scrdtmmi(&u.comm_cs_month_stored().bytes);
        m.set_scrdtyyi(&u.comm_cs_year_stored().bytes);
        m.set_custnol(&literal(-1));
        let done = [b"Customer ", u.comm_custno(), b" was updated successfully"];
        self.message(&done.concat());
        self.prot_cust_data()
    }

    /// `UNPROT-CUST-DATA` (`src/base/cobol_src/BNK1DCS.cbl:1321-1321`).
    ///
    /// ```text
    ///        UNPROT-CUST-DATA SECTION.
    /// ```
    fn unprot_cust_data(&mut self) -> Result<(), Leave> {
        self.ucd010()
    }

    /// `UCD010` (`src/base/cobol_src/BNK1DCS.cbl:1322-1398`).
    ///
    /// ```text
    ///        UCD010.
    ///
    ///       *
    ///       *    Unprotect the fields on the screen to allow
    ///       *    editing. Preserve the information on the screen in
    ///       *    the comm area
    ///       *
    ///            MOVE 'CUST'   TO COMM-EYE OF DFHCOMMAREA.
    ///            MOVE SORTCO   TO COMM-SCODE OF DFHCOMMAREA.
    ///            MOVE CUSTNO2O TO COMM-CUSTNO OF DFHCOMMAREA.
    ///            MOVE CUSTNAMO TO COMM-NAME OF DFHCOMMAREA.
    ///
    ///            MOVE CUSTAD1O TO COMM-ADDR-UPD1 .
    ///            MOVE CUSTAD2O TO COMM-ADDR-UPD2.
    ///            MOVE CUSTAD3O TO COMM-ADDR-UPD3.
    ///            MOVE COMM-ADDR-UPD-SPLIT TO COMM-ADDR OF DFHCOMMAREA.
    ///
    ///            MOVE DOBDDO   TO COMM-DOBX-DD.
    ///            MOVE DOBMMO   TO COMM-DOBX-MM.
    ///            MOVE DOBYYO   TO COMM-DOBX-YYYY.
    ///            MOVE COMM-DOB-UPD-9 TO COMM-DOB OF DFHCOMMAREA.
    ///
    ///            MOVE CREDSCO  TO CREDIT-SCORE-X.
    ///            MOVE CREDIT-SCORE-9 TO COMM-CREDIT-SCORE OF DFHCOMMAREA.
    ///
    ///            MOVE SCRDTDDO TO COMM-CS-REVIEWX-DD.
    ///            MOVE SCRDTMMO TO COMM-CS-REVIEWX-MM.
    ///            MOVE SCRDTYYO TO COMM-CS-REVIEWX-YYYY.
    ///            MOVE COMM-CS-REVIEW-UPD-9
    ///               TO COMM-CS-REVIEW-DATE OF DFHCOMMAREA.
    ///
    ///       *
    ///       *    Set a flag to indicate that this is preserved
    ///       *    UPDATE data
    ///       *
    ///            MOVE 'Y'      TO COMM-UPD.
    ///
    ///       *
    ///       *    At the moment the fields are protected, but we
    ///       *    need to allow editing on the map for Customer Name
    ///       *    and Customer Address, the remaining fields
    ///       *    (Customer Sortcode, and DOB) are already protected.
    ///       *
    ///
    ///            MOVE DFHGREEN TO CUSTNAMC.
    ///            MOVE 'A' TO CUSTNAMA.
    ///            MOVE DFHUNDLN TO CUSTNAMH.
    ///
    ///       *
    ///       *    Postion the cursor at the customer name
    ///       *
    ///            MOVE -1 TO CUSTNAML.
    ///
    ///            MOVE DFHGREEN TO CUSTAD1C.
    ///            MOVE 'A' TO CUSTAD1A.
    ///            MOVE DFHUNDLN TO CUSTAD1H.
    ///
    ///            MOVE DFHGREEN TO CUSTAD2C.
    ///            MOVE 'A' TO CUSTAD2A.
    ///            MOVE DFHUNDLN TO CUSTAD2H.
    ///
    ///            MOVE DFHGREEN TO CUSTAD3C.
    ///            MOVE 'A' TO CUSTAD3A.
    ///            MOVE DFHUNDLN TO CUSTAD3H.
    ///
    ///       *
    ///       *    The Customer Number field is editable and we
    ///       *    need to dynamically protect that (to stop editing of it).
    ///       *
    ///            MOVE DFHBMASK TO CUSTNOA.
    ///
    ///       *
    ///       *    Also, make the Customer Number field white (neutral) the
    ///       *    same as other protected fields and remove the underscore.
    ///       *
    ///            MOVE DFHNEUTR TO CUSTNOC.
    ///            MOVE HIGH-VALUES  TO CUSTNOH.
    /// ```
    fn ucd010(&mut self) -> Result<(), Leave> {
        self.keep(b"Y");
        let mut o = self.s.bnk1dco();
        o.set_custnamc(GREEN);
        o.set_custnamh(UNDERLINE);
        o.set_custad1c(GREEN);
        o.set_custad1h(UNDERLINE);
        o.set_custad2c(GREEN);
        o.set_custad2h(UNDERLINE);
        o.set_custad3c(GREEN);
        o.set_custad3h(UNDERLINE);
        o.set_custnoc(NEUTRAL);
        o.set_custnoh(NO_HIGHLIGHT);
        self.s.set_bnk1dco(&o);
        let m = &mut self.s.bnk1dci;
        m.set_custnama(UNPROTECTED);
        m.set_custnaml(&literal(-1));
        m.set_custad1a(UNPROTECTED);
        m.set_custad2a(UNPROTECTED);
        m.set_custad3a(UNPROTECTED);
        m.set_custnoa(ASKIP);
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1DCS.cbl:1404-1404`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1DCS.cbl:1405-1639`).
    ///
    /// ```text
    ///        SM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1DC')
    ///                  MAPSET('BNK1DCM')
    ///                  FROM(BNK1DCO)
    ///                  ERASE
    ///                  CURSOR
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'SM010 - SEND MAP ERASE FAIL '
    ///                        DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1DCS - SM010 - SEND MAP ERASE FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///               GO TO SM999
    ///            END-IF.
    ///
    ///       *
    ///       *    If the map just needs a resend of only the data
    ///       *
    ///            IF SEND-DATAONLY
    ///               EXEC CICS SEND MAP('BNK1DC')
    ///                  MAPSET('BNK1DCM')
    ///                  FROM(BNK1DCO)
    ///                  DATAONLY
    ///                  CURSOR
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'SM010 - SEND MAP DATAONLY FAIL '
    ///                        DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1DCS - SM010 - SEND MAP DATAONLY FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///               GO TO SM999
    ///            END-IF.
    ///
    ///       *
    ///       *    If we have elected to send the map and a beep
    ///       *
    ///            IF SEND-DATAONLY-ALARM
    ///               EXEC CICS SEND MAP('BNK1DC')
    ///                  MAPSET('BNK1DCM')
    ///                  FROM(BNK1DCO)
    ///                  DATAONLY
    ///                  CURSOR
    ///                  ALARM
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                         ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'SM010 - SEND MAP DATAONLY ALARM FAIL '
    ///                        DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1DCS - SM010 - SEND MAP DATAONLY ALARM FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    /// ```
    fn sm010(&mut self) -> Result<(), Leave> {
        let erase = self.s.flags.send_flag() == b"1";
        SCREEN.send(self.cics, self.s.bnk1dci.as_bytes(), erase);
        if erase {
            self.check(
                "SM010 - SEND MAP ERASE FAIL ",
                "SM010 - SEND MAP ERASE FAIL",
            )
        } else {
            self.check(
                "SM010 - SEND MAP DATAONLY ALARM FAIL ",
                "SM010 - SEND MAP DATAONLY ALARM FAIL",
            )
        }
    }

    /// `STORE-TERM-DEF` (`src/base/cobol_src/BNK1DCS.cbl:1645-1645`).
    ///
    /// ```text
    ///        STORE-TERM-DEF SECTION.
    /// ```
    fn store_term_def(&mut self) -> Result<(), Leave> {
        self.std010()
    }

    /// `STD010` (`src/base/cobol_src/BNK1DCS.cbl:1646-1740`).
    ///
    /// ```text
    ///        STD010.
    ///
    ///       *
    ///       *    Inquire on the terminal and store the UCTRANS settings
    ///       *
    ///            EXEC CICS INQUIRE
    ///                 TERMINAL(EIBTRMID)
    ///                 UCTRANST(WS-UCTRANS)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Store the original UCTRAN value
    ///       *
    ///            MOVE WS-UCTRANS TO STORED-UCTRANS.
    ///
    ///       *
    ///       *    If Uppercase translation is switched on,
    ///       *    then set it to NOUCTRAN(451).
    ///       *
    ///            IF WS-UCTRANS = DFHVALUE(UCTRAN) OR
    ///            WS-UCTRANS = DFHVALUE(TRANIDONLY)
    ///
    ///               MOVE DFHVALUE(NOUCTRAN) TO WS-UCTRANS
    ///
    ///               EXEC CICS SET TERMINAL(EIBTRMID)
    ///                  UCTRANST(WS-UCTRANS)
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *          Preserve the RESP and RESP2, then set up the
    ///       *          standard ABEND info before getting the applid,
    ///       *          date/time etc. and linking to the Abend Handler
    ///       *          program.
    ///       *
    ///                  INITIALIZE ABNDINFO-REC
    ///                  MOVE EIBRESP    TO ABND-RESPCODE
    ///                  MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *          Get supplemental information
    ///       *
    ///                  EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                  END-EXEC
    ///
    ///                  MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                  MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                  PERFORM POPULATE-TIME-DATE
    ///
    ///                  MOVE WS-ORIG-DATE TO ABND-DATE
    ///                  STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                         WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                         INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                  EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'STD010 - SET TERMINAL UC FAIL '
    ///                        DELIMITED BY SIZE,
    ///                        'EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1DCS - STD010 - SET TERMINAL UC FAIL ' TO
    ///                     WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///            END-IF.
    /// ```
    fn std010(&mut self) -> Result<(), Leave> {
        let (before, refused) = as_typed(self.cics);
        self.s.stored_uctrans.set_stored_uctrans(&literal(before));
        if refused {
            self.check(
                "STD010 - SET TERMINAL UC FAIL ",
                "STD010 - SET TERMINAL UC FAIL",
            )?;
        }
        Ok(())
    }

    /// `RESTORE-TERM-DEF` (`src/base/cobol_src/BNK1DCS.cbl:1746-1746`).
    ///
    /// ```text
    ///        RESTORE-TERM-DEF SECTION.
    /// ```
    fn restore_term_def(&mut self) -> Result<(), Leave> {
        self.rtd010()
    }

    /// `RTD010` (`src/base/cobol_src/BNK1DCS.cbl:1747-1825`).
    ///
    /// ```text
    ///        RTD010.
    ///       *
    ///       *    We must now restore the UCTRAN setting back to what it
    ///       *    was at the start
    ///       *
    ///
    ///            MOVE DFHCOMMAREA TO WS-COMM-AREA.
    ///
    ///            MOVE WS-COMM-TERM TO WS-UCTRANS.
    ///
    ///            EXEC CICS SET TERMINAL(EIBTRMID)
    ///                UCTRANST(WS-UCTRANS)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'RTD010 - SET TERMINAL UC FAIL'
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - RTD010 - SET TERMINAL UC FAIL '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///       *
    ///       *       If restoring the terminal definition
    ///       *       doesn't work, we can't
    ///       *       do it again. This led to AICA abends!
    ///       *
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rtd010(&mut self) -> Result<(), Leave> {
        self.s.ws_comm_area = self.comm.clone();
        let term = self.s.ws_comm_area.ws_comm_term();
        if as_before(self.cics, term) != resp::NORMAL {
            self.failed(
                "RTD010 - SET TERMINAL UC FAIL",
                "RTD010 - SET TERMINAL UC FAIL",
            )?;
            self.abend_this_task()?;
        }
        Ok(())
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1DCS.cbl:1831-1831`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1DCS.cbl:1832-1904`).
    ///
    /// ```text
    ///        STM010.
    ///       *
    ///       *    Send the termination message
    ///       *
    ///            EXEC CICS SEND TEXT
    ///               FROM(END-OF-SESSION-MESSAGE)
    ///               ERASE
    ///               FREEKB
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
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
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HBNK'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///               STRING 'STM010 - SEND TEXT FAIL'
    ///                     DELIMITED BY SIZE,
    ///                     'EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DCS - STM010 - SEND TEXT FAIL'
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn stm010(&mut self) -> Result<(), Leave> {
        farewell(self.cics);
        self.check("STM010 - SEND TEXT FAIL", "STM010 - SEND TEXT FAIL")
    }

    /// `ABEND-THIS-TASK` (`src/base/cobol_src/BNK1DCS.cbl:1910-1910`).
    ///
    /// ```text
    ///        ABEND-THIS-TASK SECTION.
    /// ```
    fn abend_this_task(&mut self) -> Result<(), Leave> {
        self.att010()
    }

    /// `ATT010` (`src/base/cobol_src/BNK1DCS.cbl:1911-1918`).
    ///
    /// ```text
    ///        ATT010.
    ///            DISPLAY WS-FAIL-INFO.
    ///
    ///            EXEC CICS ABEND
    ///               ABCODE('HBNK')
    ///               NODUMP
    ///               CANCEL
    ///            END-EXEC.
    /// ```
    fn att010(&mut self) -> Result<(), Leave> {
        self.cics.display(&[self.s.ws_fail_info.as_bytes()]);
        Err(self.cics.abend_cancel(b"HBNK").into())
    }

    /// `PROT-CUST-DATA` (`src/base/cobol_src/BNK1DCS.cbl:1943-1943`).
    ///
    /// ```text
    ///        PROT-CUST-DATA SECTION.
    /// ```
    fn prot_cust_data(&mut self) -> Result<(), Leave> {
        self.pcd010()
    }

    /// `PCD010` (`src/base/cobol_src/BNK1DCS.cbl:1944-2038`).
    ///
    /// ```text
    ///        PCD010.
    ///       *
    ///       *    Resolve data on the map
    ///       *
    ///            MOVE COMM-SCODE OF UPDCUST-COMMAREA TO SORTCO.
    ///            MOVE COMM-CUSTNO OF UPDCUST-COMMAREA TO CUSTNO2O.
    ///            MOVE COMM-NAME OF UPDCUST-COMMAREA   TO CUSTNAMO.
    ///
    ///            MOVE COMM-ADDR OF UPDCUST-COMMAREA TO COMM-ADDR-SPLIT.
    ///            MOVE COMM-ADDR-SPLIT1     TO CUSTAD1O.
    ///            MOVE COMM-ADDR-SPLIT2     TO CUSTAD2O.
    ///            MOVE COMM-ADDR-SPLIT3     TO CUSTAD3O.
    ///
    ///            MOVE COMM-DOB OF UPDCUST-COMMAREA TO COMM-DOB-SPLIT.
    ///            MOVE COMM-DOB-SPLIT-DD    TO DOBDDO.
    ///            MOVE COMM-DOB-SPLIT-MM    TO DOBMMO.
    ///            MOVE COMM-DOB-SPLIT-YYYY  TO DOBYYO.
    ///
    ///            MOVE 'CUST'   TO COMM-EYE OF DFHCOMMAREA.
    ///            MOVE SORTCO   TO COMM-SCODE OF DFHCOMMAREA.
    ///            MOVE CUSTNO2O TO COMM-CUSTNO OF DFHCOMMAREA.
    ///            MOVE CUSTNAMO TO COMM-NAME OF DFHCOMMAREA.
    ///
    ///            MOVE CUSTAD1O TO COMM-ADDR-UPD1.
    ///            MOVE CUSTAD2O TO COMM-ADDR-UPD2.
    ///            MOVE CUSTAD3O TO COMM-ADDR-UPD3.
    ///            MOVE COMM-ADDR-UPD-SPLIT TO COMM-ADDR OF DFHCOMMAREA.
    ///
    ///
    ///            MOVE DOBDDO   TO COMM-DOBX-DD.
    ///            MOVE DOBMMO   TO COMM-DOBX-MM.
    ///            MOVE DOBYYO   TO COMM-DOBX-YYYY.
    ///            MOVE COMM-DOB-UPD-9 TO COMM-DOB OF DFHCOMMAREA.
    ///
    ///            MOVE CREDSCO  TO CREDIT-SCORE-X.
    ///            MOVE CREDIT-SCORE-9 TO COMM-CREDIT-SCORE OF DFHCOMMAREA.
    ///
    ///            MOVE SCRDTDDO TO COMM-CS-REVIEWX-DD.
    ///            MOVE SCRDTMMO TO COMM-CS-REVIEWX-MM.
    ///            MOVE SCRDTYYO TO COMM-CS-REVIEWX-YYYY.
    ///
    ///            MOVE COMM-CS-REVIEW-UPD-9
    ///               TO COMM-CS-REVIEW-DATE OF DFHCOMMAREA.
    ///
    ///       *
    ///       *    Set a flag to indicate that this is preserved UPDATE data
    ///       *
    ///            MOVE 'N'      TO COMM-UPD.
    ///
    ///       *
    ///       *    At the moment the fields are protected, but we need to allow
    ///       *    editing on the map for Customer Name and Customer Address,
    ///       *    the remaining fields (Customer Sortcode, and DOB) are already
    ///       *    protected.
    ///       *
    ///            MOVE DFHNEUTR TO CUSTNO2C.
    ///            MOVE DFHBMPRF TO CUSTNO2A.
    ///
    ///            MOVE DFHNEUTR TO CUSTNAMC.
    ///            MOVE DFHBMPRF TO CUSTNAMA.
    ///            MOVE HIGH-VALUES  TO CUSTNAMH.
    ///
    ///       *
    ///       *    Postion the cursor at the customer number
    ///       *
    ///            MOVE -1 TO CUSTNOL.
    ///
    ///
    ///            MOVE DFHNEUTR TO CUSTAD1C.
    ///            MOVE DFHBMPRF TO CUSTAD1A.
    ///            MOVE HIGH-VALUES  TO CUSTAD1H.
    /// .
    ///
    ///            MOVE DFHNEUTR TO CUSTAD2C.
    ///            MOVE DFHBMPRF TO CUSTAD2A.
    ///            MOVE HIGH-VALUES  TO CUSTAD2H.
    ///
    ///
    ///            MOVE DFHNEUTR TO CUSTAD3C.
    ///            MOVE DFHBMPRF TO CUSTAD3A.
    ///            MOVE HIGH-VALUES  TO CUSTAD3H.
    ///
    ///       *
    ///       *    The Customer Number field is editable and we
    ///       *    need to allow this again
    ///       *
    ///            MOVE DFHBMFSE TO CUSTNOA.
    ///
    ///       *
    ///       *    Also, make the Customer Number field green the
    ///       *    same as other unprotected fields and add the underscore.
    ///       *
    ///            MOVE DFHGREEN TO CUSTNOC.
    ///            MOVE DFHUNDLN TO CUSTNOH.
    ///            MOVE COMM-CUSTNO OF UPDCUST-COMMAREA TO CUSTNOO CUSTNO2O.
    /// ```
    fn pcd010(&mut self) -> Result<(), Leave> {
        self.show_updated();
        self.keep(b"N");
        let mut o = self.s.bnk1dco();
        o.set_custno2c(NEUTRAL);
        o.set_custnamc(NEUTRAL);
        o.set_custnamh(NO_HIGHLIGHT);
        o.set_custad1c(NEUTRAL);
        o.set_custad1h(NO_HIGHLIGHT);
        o.set_custad2c(NEUTRAL);
        o.set_custad2h(NO_HIGHLIGHT);
        o.set_custad3c(NEUTRAL);
        o.set_custad3h(NO_HIGHLIGHT);
        o.set_custnoc(GREEN);
        o.set_custnoh(UNDERLINE);
        self.s.set_bnk1dco(&o);
        let (u, m) = (&self.s.updcust_commarea, &mut self.s.bnk1dci);
        m.set_custno2a(PROTECTED);
        m.set_custnama(PROTECTED);
        m.set_custnol(&literal(-1));
        m.set_custad1a(PROTECTED);
        m.set_custad2a(PROTECTED);
        m.set_custad3a(PROTECTED);
        m.set_custnoa(UNPROTECTED);
        m.set_custnoi(u.comm_custno());
        m.set_custno2i(u.comm_custno());
        Ok(())
    }

    /// `ABEND-HANDLING` (`src/base/cobol_src/BNK1DCS.cbl:2044-2044`).
    ///
    /// ```text
    ///        ABEND-HANDLING SECTION.
    /// ```
    fn abend_handling(&mut self) -> Result<(), Leave> {
        self.ah010()
    }

    /// `AH010` (`src/base/cobol_src/BNK1DCS.cbl:2045-2053`).
    ///
    /// ```text
    ///        AH010.
    ///            PERFORM RESTORE-TERM-DEF.
    ///
    ///            EXEC CICS HANDLE
    ///               ABEND
    ///               CANCEL
    ///            END-EXEC.
    ///
    ///            PERFORM ABEND-THIS-TASK.
    /// ```
    fn ah010(&mut self) -> Result<(), Leave> {
        self.restore_term_def()?;
        self.cics.handle("ABEND CANCEL");
        self.abend_this_task()
    }
}
