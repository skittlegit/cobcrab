//! BNK1CCS, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1CCS.cbl`.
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
    all_digits, as_before, as_typed, ended, farewell, length, next, resps, write_down, Screen,
};
use cobol_cics::{passed, resp};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{blank, digits, literal};
use generated::records::ws_comm_area::WsCommArea;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1CC",
    mapset: b"BNK1CCM",
    cursor: true,
};

/// The titles there are; whether each may be typed all small with
/// underscores after it, and with blanks. As it is here and in capitals, it
/// may be with either.
const TITLES: [(&str, bool, bool); 10] = [
    ("Mr", true, false),
    ("Mrs", true, false),
    ("Miss", true, false),
    ("Ms", true, true),
    ("Dr", true, true),
    ("Drs", true, true),
    ("Professor", false, false),
    ("Lord", true, true),
    ("Lady", true, true),
    ("Sir", true, true),
];

/// `DELIMITED BY SPACE`: an item up to its first blank.
fn word(item: &[u8]) -> &[u8] {
    item.split(|&b| b == b' ').next().unwrap_or(item)
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run BNK1CCS in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1CCS.cbl:157`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.premiere() {
            // HANDLE ABEND LABEL(HANDLE-ABEND)
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.handle_abend(),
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
        info.set_ws_cics_fail_msg(format!("BNK1CCS - {message}").as_bytes());
        info.set_ws_cics_resp_disp(&literal(resp));
        info.set_ws_cics_resp2_disp(&literal(resp2));
        Ok(())
    }

    /// `MOVE DFHCOMMAREA TO WS-COMM-AREA`.
    fn take_commarea(&mut self) {
        let given = WsCommArea::from_bytes(&passed::<5>(&self.commarea));
        self.s.ws_comm_area = given.expect("its length");
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1cci.set_messagei(text);
    }

    /// A message, and `MOVE 'N' TO VALID-DATA-SW`.
    fn refuse(&mut self, text: &[u8]) {
        self.message(text);
        self.s.switches.set_valid_data_sw(b"N");
    }

    /// The fields one types into, but for the date of birth: MOVE SPACES.
    fn clear_fields(&mut self) {
        let m = &mut self.s.bnk1cci;
        m.set_custtiti(b" ");
        m.set_christni(b" ");
        m.set_custinsi(b" ");
        m.set_custsni(b" ");
        m.set_custad1i(b" ");
        m.set_custad2i(b" ");
        m.set_custad3i(b" ");
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1CCS.cbl:158-158`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1CCS.cbl:159-343`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            EXEC CICS HANDLE ABEND
    ///               LABEL(HANDLE-ABEND)
    ///            END-EXEC.
    ///
    ///            EVALUATE TRUE
    ///       *
    ///       *       Is it the first time through? If so, send the map
    ///       *       with erased (empty) data fields.
    ///       *
    ///               WHEN EIBCALEN = ZERO
    ///                  MOVE LOW-VALUE TO BNK1CCO
    ///                  MOVE SPACES TO CUSTTITO
    ///                  MOVE SPACES TO CHRISTNO
    ///                  MOVE SPACES TO CUSTINSO
    ///                  MOVE SPACES TO CUSTSNO
    ///                  MOVE SPACES TO CUSTAD1O
    ///                  MOVE SPACES TO CUSTAD2O
    ///                  MOVE SPACES TO CUSTAD3O
    ///
    ///                  MOVE -1 TO CUSTTITL
    ///                  SET SEND-ERASE TO TRUE
    ///                  MOVE SPACES TO MESSAGEO
    ///
    ///                  PERFORM STORE-TERM-DEF
    ///
    ///                  PERFORM SEND-MAP
    ///
    ///                  MOVE ' '            TO WS-COMM-AREA
    ///                  MOVE STORED-UCTRANS TO WS-COMM-TERM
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
    ///       *          Set the terminal UCTRAN back to
    ///       *          its starting position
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
    ///       *       If Pf12 is pressed, then send a termination
    ///       *       message.
    ///       *
    ///               WHEN EIBAID = DFHPF12
    ///                  PERFORM SEND-TERMINATION-MSG
    ///
    ///       *
    ///       *          Set the terminal UCTRAN back to
    ///       *          its starting position
    ///       *
    ///                  PERFORM RESTORE-TERM-DEF
    ///
    ///                  EXEC CICS
    ///                     RETURN
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When CLEAR is pressed
    ///       *
    ///               WHEN EIBAID = DFHCLEAR
    ///                  EXEC CICS SEND MAP('BNK1CCM')
    ///                            MAPONLY
    ///                            ERASE
    ///                            FREEKB
    ///                  END-EXEC
    ///
    ///       *
    ///       *          Set the terminal UCTRAN back to
    ///       *          its starting position
    ///       *
    ///                  PERFORM RESTORE-TERM-DEF
    ///
    ///
    ///                  EXEC CICS RETURN TRANSID('OCCS')
    ///                            COMMAREA(WS-COMM-AREA)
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
    ///                  MOVE DFHCOMMAREA TO WS-COMM-AREA
    ///                  MOVE LOW-VALUES TO BNK1CCO
    ///                  MOVE SPACES TO MESSAGEO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       * Now RETURN
    ///       *
    ///            EXEC CICS
    ///               RETURN TRANSID('OCCS')
    ///               COMMAREA(WS-COMM-AREA)
    ///               LENGTH(248)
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
    ///               STRING 'A010 -RETURN TRANSID(OCCS) FAIL'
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
    ///               MOVE 'BNK1CCS - A010 - RETURN TRANSID(OCCS) FAIL' TO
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
            self.s.bnk1cci.as_bytes_mut().fill(0);
            self.clear_fields();
            self.s.bnk1cci.set_custtitl(&literal(-1));
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.message(b" ");
            self.store_term_def()?;
            self.send_map()?;
            let term = self.s.stored_uctrans.stored_uctrans();
            let w = &mut self.s.ws_comm_area;
            w.as_bytes_mut().fill(b' ');
            w.set_ws_comm_term(&term.expect("a fullword"));
        } else {
            match self.cics.eib.key() {
                // WS-COMM-AREA stays as it was: UCTRANST 0, to be restored.
                "PA1" | "PA2" | "PA3" => {}
                "PF3" => {
                    self.restore_term_def()?;
                    next(self.cics, b"OMEN", b"", true)?;
                }
                "PF12" => {
                    self.send_termination_msg()?;
                    self.restore_term_def()?;
                    ended(self.cics)?;
                }
                "CLEAR" => {
                    // SEND MAP MAPONLY, of a map that has the mapset's name.
                    let flags = ["ERASE", "FREEKB", "MAPONLY"];
                    let resp = self.cics.send_map(b"BNK1CCM", b"", b"", &flags);
                    self.cics.unhandled(resp)?;
                    self.restore_term_def()?;
                    next(self.cics, b"OCCS", self.s.ws_comm_area.as_bytes(), false)?;
                    let resp = self.cics.eib.resp();
                    self.cics.unhandled(resp)?;
                }
                "ENTER" => self.process_map()?,
                _ => {
                    self.take_commarea();
                    self.s.bnk1cci.as_bytes_mut().fill(0);
                    self.message(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
        }
        // LENGTH(248), of the five bytes that WS-COMM-AREA has.
        next(self.cics, b"OCCS", self.s.ws_comm_area.as_bytes(), false)?;
        self.check(
            "A010 -RETURN TRANSID(OCCS) FAIL",
            "A010 - RETURN TRANSID(OCCS) FAIL",
        )
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1CCS.cbl:349-349`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1CCS.cbl:350-374`).
    ///
    /// ```text
    ///        PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///            MOVE DFHCOMMAREA TO WS-COMM-AREA.
    ///
    ///            PERFORM RECEIVE-MAP.
    ///
    ///       *
    ///       *    Validate the received data
    ///       *
    ///            PERFORM EDIT-DATA.
    ///       *
    ///       *    If the data passes validation go on to
    ///       *    create a CUSTOMER
    ///       *
    ///            IF VALID-DATA
    ///               PERFORM CRE-CUST-DATA
    ///            END-IF.
    ///
    ///            SET SEND-DATAONLY-ALARM TO TRUE.
    ///       *
    ///       *    Output the data to the screen
    ///       *
    ///            PERFORM SEND-MAP.
    /// ```
    fn pm010(&mut self) -> Result<(), Leave> {
        self.take_commarea();
        self.receive_map()?;
        self.edit_data()?;
        if self.s.switches.valid_data_sw() == b"Y" {
            self.cre_cust_data()?;
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1CCS.cbl:380-380`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1CCS.cbl:381-570`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///
    ///       *
    ///       *    To ensure that we get the correct case and the terminal
    ///       *    doesn't change the case from ower case to upper case we
    ///       *    we need to turn off upper case translation, do the receive
    ///       *    and then turn it on again.
    ///       *
    ///            EXEC CICS INQUIRE
    ///                 TERMINAL(EIBTRMID)
    ///                 UCTRANST(WS-UCTRANS)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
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
    ///                  STRING 'RM010 -RM010 (1) - SET TERMINAL '
    ///                       DELIMITED BY SIZE,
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
    ///                  MOVE 'BNK1CCS - RM010 (1) - SET TERMINAL UC FAIL ' TO
    ///                     WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///       D          DISPLAY 'Set terminal UC fail, going to'
    ///       D                  'restore terminal.'
    ///                  PERFORM RESTORE-TERM-DEF
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///            END-IF.
    ///
    ///       *
    ///       *    Receive the map AS IS
    ///       *
    ///            MOVE LOW-VALUES TO BNK1CCI.
    ///            MOVE SPACES TO CUSTTITI.
    ///            MOVE SPACES TO CHRISTNI.
    ///            MOVE SPACES TO CUSTINSI.
    ///            MOVE SPACES TO CUSTSNI.
    ///            MOVE SPACES TO CUSTAD1I.
    ///            MOVE SPACES TO CUSTAD2I.
    ///            MOVE SPACES TO CUSTAD3I.
    ///            MOVE 0 TO DOBDDI.
    ///            MOVE 0 TO DOBMMI.
    ///            MOVE 0 TO DOBYYI.
    ///            MOVE 0 TO SORTCI.
    ///            MOVE 0 TO CUSTNO2I.
    ///            MOVE 0 TO CREDSCI.
    ///            MOVE 0 TO SCRDTDDI.
    ///            MOVE 0 TO SCRDTMMI.
    ///            MOVE 0 TO SCRDTYYI.
    ///            MOVE SPACES TO MESSAGEI.
    ///
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1CC')
    ///               MAPSET('BNK1CCM')
    ///               INTO(BNK1CCI)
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
    ///               STRING 'RM010 - RM010 (2) - RECEIVE MAP FAIL '
    ///                    DELIMITED BY SIZE,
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
    ///               MOVE 'BNK1CCS - RM010 (2) - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        if as_typed(self.cics).1 {
            self.check(
                "RM010 -RM010 (1) - SET TERMINAL ",
                "RM010 (1) - SET TERMINAL UC FAIL",
            )?;
        }
        // The MOVEs of SPACES and 0 to its fields are lost: RECEIVE MAP
        // fills all of the map.
        let into = self.s.bnk1cci.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        self.check(
            "RM010 - RM010 (2) - RECEIVE MAP FAIL ",
            "RM010 (2) - RECEIVE MAP FAIL",
        )
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1CCS.cbl:576-576`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1CCS.cbl:577-931`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            IF CUSTNO2L > 0
    ///               MOVE 'Please clear screen before creating new user'
    ///                  TO MESSAGEO
    ///               MOVE -1  TO CUSTTITL
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF
    ///
    ///            IF CUSTTITL < 1 OR CUSTTITI = SPACES
    ///            OR CUSTTITI = LOW-VALUES
    ///               MOVE SPACES TO MESSAGEO
    ///
    ///               STRING 'Valid titles are: Mr,Mrs,Miss,Ms,Dr,Professor,'
    ///                     DELIMITED BY SIZE,
    ///                      'Drs,Lord,Sir,Lady' DELIMITED BY SIZE
    ///               INTO MESSAGEO
    ///               MOVE -1 TO CUSTTITL
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///
    ///            IF CUSTTITL > 0
    ///
    ///               EVALUATE CUSTTITI
    ///                  WHEN 'MR________'
    ///                     MOVE 'Mr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Mr________'
    ///                     MOVE 'Mr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MR        '
    ///                     MOVE 'Mr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Mr         '
    ///                     CONTINUE
    ///                  WHEN 'mr________'
    ///                     MOVE 'Mr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MRS_______'
    ///                     MOVE 'Mrs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Mrs_______'
    ///                     MOVE 'Mrs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MRS       '
    ///                     MOVE 'Mrs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Mrs       '
    ///                     CONTINUE
    ///                  WHEN 'mrs_______'
    ///                     MOVE 'Mrs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MISS______'
    ///                     MOVE 'Miss' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Miss______'
    ///                     MOVE 'Miss' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MISS      '
    ///                     MOVE 'Miss' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Miss      '
    ///                     MOVE 'Miss' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'miss______'
    ///                     MOVE 'Miss' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MS________'
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Ms________'
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'ms________'
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'MS        '
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Ms        '
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'ms        '
    ///                     MOVE 'Ms' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'DR________'
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Dr________'
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'DR        '
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Dr        '
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'dr        '
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'dr________'
    ///                     MOVE 'Dr' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'DRS_______'
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Drs_______'
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'DRS       '
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Drs       '
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'drs       '
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'drs_______'
    ///                     MOVE 'Drs' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'PROFESSOR_'
    ///                     MOVE 'Professor' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Professor_'
    ///                     MOVE 'Professor' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'PROFESSOR '
    ///                     MOVE 'Professor' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Professor '
    ///                     MOVE 'Professor' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'LORD______'
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Lord______'
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'LORD      '
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Lord      '
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'lord      '
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'lord______'
    ///                     MOVE 'Lord' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'LADY______'
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Lady______'
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'LADY      '
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Lady      '
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'lady      '
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'lady______'
    ///                     MOVE 'Lady' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'SIR_______'
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Sir_______'
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'SIR       '
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'Sir       '
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'sir       '
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN 'sir_______'
    ///                     MOVE 'Sir' TO CUSTTITI
    ///                     CONTINUE
    ///                  WHEN OTHER
    ///                     MOVE SPACES TO MESSAGEO
    ///
    ///                     STRING 'Valid titles are: Mr,Mrs,Miss,Ms,Dr,Drs,'
    ///                        DELIMITED BY SIZE,
    ///                        'Professor,Lord,Sir,Lady' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE -1 TO CUSTTITL
    ///                     GO TO ED999
    ///               END-EVALUATE
    ///            END-IF.
    ///
    ///            IF CHRISTNL < 1 OR CHRISTNI = '____________________'
    ///               OR CHRISTNI = SPACES
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid First Name  ' TO
    ///                  MESSAGEO
    ///               MOVE -1 TO CHRISTNL
    ///
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF CUSTSNL < 1 OR CUSTSNI = '____________________'
    ///               OR CUSTSNI = SPACES
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Surname ' TO
    ///                  MESSAGEO
    ///
    ///               MOVE -1 TO CUSTSNL
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF CUSTAD1I(1:1)= '_'  OR CUSTAD1L < 1
    ///               OR CUSTAD1I = SPACES
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Address Line 1 ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO CUSTAD1L
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBDDL < 1 OR DOBDDI = '__'
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Date of Birth DD' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBDDL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBMML < 1 OR DOBMMI = '__'
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Date of Birth MM' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBMML
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBYYL < 4 OR DOBYYI = '____'
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Date of Birth YYYY' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBYYL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBDDI NOT NUMERIC
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Non numeric Date of Birth DD entered      ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBDDL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBMMI NOT NUMERIC
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Non numeric Date of Birth MM entered      ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBMML
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF DOBYYI NOT NUMERIC
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Non numeric Date of Birth YYYY entered  ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBYYL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            MOVE DOBDDI TO DOBDDI-CHAR.
    ///
    ///            IF DOBDDI-NUM < 01 OR DOBDDI-NUM > 31
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Date of Birth (DD)    ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBDDL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            MOVE DOBMMI TO DOBMMI-CHAR.
    ///            IF DOBMMI-NUM < 01 OR DOBMMI-NUM > 12
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please supply a valid Date of Birth (MM)    ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO DOBMML
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF CUSTTITL < 1 OR CHRISTNL < 1 OR CUSTSNL < 1
    ///            OR CUSTAD1L < 1 OR DOBDDL < 1 OR DOBMML < 1
    ///            OR DOBYYL < 1
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Missing expected data.               ' TO
    ///                  MESSAGEO
    ///               EVALUATE TRUE
    ///                  WHEN CUSTTITL < 1
    ///                     MOVE -1 TO CUSTTITL
    ///
    ///                  WHEN CHRISTNL < 1
    ///                     MOVE -1 TO CHRISTNL
    ///
    ///                  WHEN CUSTSNL < 1
    ///                     MOVE -1 TO CUSTSNL
    ///
    ///                  WHEN CUSTAD1L < 1
    ///                     MOVE -1 TO CUSTAD1L
    ///
    ///                  WHEN DOBDDL < 1
    ///                     MOVE -1 TO DOBDDL
    ///
    ///                  WHEN DOBMML < 1
    ///                     MOVE -1 TO DOBMML
    ///
    ///                  WHEN DOBYYL < 1
    ///                     MOVE -1 TO DOBYYL
    ///
    ///               END-EVALUATE
    ///
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        let away = literal(-1); // a length that puts the cursor there
        let m = &mut self.s.bnk1cci;
        if length(m.custno2l()) > 0 {
            m.set_custtitl(&away);
            self.refuse(b"Please clear screen before creating new user");
            return Ok(());
        }
        if length(m.custtitl()) == 0 || blank(m.custtiti()) {
            m.set_custtitl(&away);
            self.refuse(b"Valid titles are: Mr,Mrs,Miss,Ms,Dr,Professor,Drs,Lord,Sir,Lady");
            return Ok(());
        }
        let typed = m.custtiti();
        let is = |&&(title, small_, small): &&(&str, bool, bool)| {
            let as_ = |t: &str, fill: char| {
                let padded = format!("{t}{}", fill.to_string().repeat(10 - t.len()));
                typed == padded.as_bytes()
            };
            let (capitals, letters) = (title.to_uppercase(), title.to_lowercase());
            ['_', ' ']
                .iter()
                .any(|&f| as_(title, f) || as_(&capitals, f))
                || small_ && as_(&letters, '_')
                || small && as_(&letters, ' ')
        };
        let Some((title, ..)) = TITLES.iter().find(is) else {
            m.set_custtitl(&away);
            self.refuse(b"Valid titles are: Mr,Mrs,Miss,Ms,Dr,Drs,Professor,Lord,Sir,Lady");
            return Ok(());
        };
        m.set_custtiti(title.as_bytes());
        self.message(b" ");
        let m = &mut self.s.bnk1cci;
        let missing = |l: usize, item: &[u8]| {
            l == 0 || item.iter().all(|&b| b == b'_') || item.iter().all(|&b| b == b' ')
        };
        if missing(length(m.christnl()), m.christni()) {
            m.set_christnl(&away);
            self.refuse(b"Please supply a valid First Name  ");
            return Ok(());
        }
        if missing(length(m.custsnl()), m.custsni()) {
            m.set_custsnl(&away);
            self.refuse(b"Please supply a valid Surname ");
            return Ok(());
        }
        if m.custad1i()[0] == b'_' || missing(length(m.custad1l()), m.custad1i()) {
            m.set_custad1l(&away);
            self.refuse(b"Please supply a valid Address Line 1 ");
            return Ok(());
        }
        if length(m.dobddl()) < 1 || m.dobddi() == b"__" {
            m.set_dobddl(&away);
            self.refuse(b"Please supply a valid Date of Birth DD");
            return Ok(());
        }
        if length(m.dobmml()) < 1 || m.dobmmi() == b"__" {
            m.set_dobmml(&away);
            self.refuse(b"Please supply a valid Date of Birth MM");
            return Ok(());
        }
        if length(m.dobyyl()) < 4 || m.dobyyi() == b"____" {
            m.set_dobyyl(&away);
            self.refuse(b"Please supply a valid Date of Birth YYYY");
            return Ok(());
        }
        if !all_digits(m.dobddi()) {
            m.set_dobddl(&away);
            self.refuse(b"Non numeric Date of Birth DD entered      ");
            return Ok(());
        }
        if !all_digits(m.dobmmi()) {
            m.set_dobmml(&away);
            self.refuse(b"Non numeric Date of Birth MM entered      ");
            return Ok(());
        }
        if !all_digits(m.dobyyi()) {
            m.set_dobyyl(&away);
            self.refuse(b"Non numeric Date of Birth YYYY entered  ");
            return Ok(());
        }
        if !(&b"01"[..]..=b"31").contains(&m.dobddi()) {
            m.set_dobddl(&away);
            self.refuse(b"Please supply a valid Date of Birth (DD)    ");
            return Ok(());
        }
        if !(&b"01"[..]..=b"12").contains(&m.dobmmi()) {
            m.set_dobmml(&away);
            self.refuse(b"Please supply a valid Date of Birth (MM)    ");
        }
        // It ends with a look for a length below 1, and all are above it here.
        Ok(())
    }

    /// `CRE-CUST-DATA` (`src/base/cobol_src/BNK1CCS.cbl:937-937`).
    ///
    /// ```text
    ///        CRE-CUST-DATA SECTION.
    /// ```
    fn cre_cust_data(&mut self) -> Result<(), Leave> {
        self.ccd010()
    }

    /// `CCD010` (`src/base/cobol_src/BNK1CCS.cbl:938-1093`).
    ///
    /// ```text
    ///        CCD010.
    ///       *
    ///       *    Set up the fields required by CRECUST then link to it
    ///       *
    ///            INITIALIZE SUBPGM-PARMS.
    ///            MOVE 'CUST' TO SUBPGM-EYECATCHER.
    ///            MOVE 'N' TO SUBPGM-SUCCESS.
    ///
    ///       *
    ///       *    Get rid of any underscores which may be present
    ///       *
    ///            INSPECT CUSTTITI REPLACING ALL '_' BY ' '.
    ///            INSPECT CHRISTNI REPLACING ALL '_' BY ' '.
    ///            INSPECT CUSTINSI REPLACING ALL '_' BY ' '.
    ///            INSPECT CUSTSNI  REPLACING ALL '_' BY ' '.
    ///
    ///            STRING CUSTTITI DELIMITED BY SPACE,
    ///                   ' ' DELIMITED BY SIZE,
    ///                   CHRISTNI DELIMITED BY SPACE,
    ///                   ' ' DELIMITED BY SIZE,
    ///                   CUSTINSI  DELIMITED BY SPACE,
    ///                   ' ' DELIMITED BY SIZE,
    ///                   CUSTSNI   DELIMITED BY SIZE
    ///            INTO SUBPGM-NAME.
    ///
    ///            INSPECT CUSTAD1I REPLACING ALL '_' BY ' '.
    ///            INSPECT CUSTAD2I REPLACING ALL '_' BY ' '.
    ///            INSPECT CUSTAD3I REPLACING ALL '_' BY ' '.
    ///
    ///            STRING CUSTAD1I   DELIMITED BY SIZE,
    ///                   CUSTAD2I   DELIMITED BY SIZE,
    ///                   CUSTAD3I   DELIMITED BY SIZE
    ///                   INTO SUBPGM-ADDRESS.
    ///
    ///            MOVE DOBDDI TO SUBPGM-BIRTH-DAY.
    ///            MOVE DOBMMI TO SUBPGM-BIRTH-MONTH.
    ///            MOVE DOBYYI TO SUBPGM-BIRTH-YEAR.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('CRECUST')
    ///               COMMAREA(SUBPGM-PARMS)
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
    ///               STRING 'CCD010 - LINK CRECUST FAIL  '
    ///                    DELIMITED BY SIZE,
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
    ///               MOVE 'BNK1CCS - CCD010 - LINK CRECUST FAIL     '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///               PERFORM RESTORE-TERM-DEF
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if the creation was successful or not
    ///       *
    ///            IF SUBPGM-SUCCESS = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Sorry but unable to create Customer record '
    ///                 TO MESSAGEO
    ///               IF SUBPGM-FAIL-CODE = 'O'
    ///                 MOVE 'Sorry, customer is too old. Please check D.O.B.'
    ///                   to messageo
    ///               END-IF
    ///               IF SUBPGM-FAIL-CODE = 'Y'
    ///                 MOVE 'Sorry, customer D.O.B. is in the future.'
    ///                   to messageo
    ///               END-IF
    ///               IF SUBPGM-FAIL-CODE = 'Z'
    ///                 MOVE 'Sorry, customer D.O.B. is invalid.'
    ///                   to messageo
    ///               END-IF
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    ///
    ///            IF SUBPGM-SUCCESS = 'Y'
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE
    ///                 'The Customer record has been successfully created'
    ///                 TO MESSAGEO
    ///
    ///               MOVE SUBPGM-SORTCODE    TO SORTCO
    ///               MOVE SUBPGM-NUMBER      TO CUSTNO2O
    ///            END-IF.
    ///
    ///       *
    ///       *    Set the values on the map
    ///       *
    ///            MOVE SUBPGM-BIRTH-YEAR     TO DOBYYO.
    ///            MOVE SUBPGM-BIRTH-MONTH    TO DOBMMO.
    ///            MOVE SUBPGM-BIRTH-DAY      TO DOBDDO.
    ///            MOVE SUBPGM-ADDRESS        TO WS-ADDR-SPLIT.
    ///            MOVE WS-ADDR-SPLIT1        TO CUSTAD1O.
    ///            MOVE WS-ADDR-SPLIT2        TO CUSTAD2O.
    ///            MOVE WS-ADDR-SPLIT3        TO CUSTAD3O.
    ///            MOVE SUBPGM-CREDIT-SCORE   TO CREDSCO.
    ///            MOVE SUBPGM-CS-REVIEW-DATE(1:2)
    ///                                       TO SCRDTDDO.
    ///            MOVE SUBPGM-CS-REVIEW-DATE(3:2)
    ///                                       TO SCRDTMMO.
    ///            MOVE SUBPGM-CS-REVIEW-DATE(5:4)
    ///                                       TO SCRDTYYO.
    /// ```
    fn ccd010(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.bnk1cci;
        let blanks = |item: &[u8]| -> Vec<u8> {
            let blank = item.iter().map(|&b| if b == b'_' { b' ' } else { b });
            blank.collect()
        };
        m.set_custtiti(&blanks(m.custtiti()));
        m.set_christni(&blanks(m.christni()));
        m.set_custinsi(&blanks(m.custinsi()));
        m.set_custsni(&blanks(m.custsni()));
        m.set_custad1i(&blanks(m.custad1i()));
        m.set_custad2i(&blanks(m.custad2i()));
        m.set_custad3i(&blanks(m.custad3i()));
        let words = [word(m.custtiti()), word(m.christni()), word(m.custinsi())];
        let name = [&words.join(&b' ')[..], b" ", m.custsni()].concat();
        let address = [m.custad1i(), m.custad2i(), m.custad3i()].concat();
        let p = &mut self.s.subpgm_parms;
        p.initialize();
        p.set_subpgm_eyecatcher(b"CUST");
        p.set_subpgm_success(b"N");
        p.set_subpgm_name(&name);
        p.set_subpgm_address(&address);
        p.set_subpgm_birth_day(&digits(m.dobddi(), 2));
        p.set_subpgm_birth_month(&digits(m.dobmmi(), 2));
        p.set_subpgm_birth_year(&digits(m.dobyyi(), 4));
        self.cics.link(b"CRECUST", p.as_bytes_mut())?;
        self.check("CCD010 - LINK CRECUST FAIL  ", "CCD010 - LINK CRECUST FAIL")?;
        let p = self.s.subpgm_parms.clone();
        if p.subpgm_success() == b"N" {
            let why: &[u8] = match p.subpgm_fail_code() {
                b"O" => b"Sorry, customer is too old. Please check D.O.B.",
                b"Y" => b"Sorry, customer D.O.B. is in the future.",
                b"Z" => b"Sorry, customer D.O.B. is invalid.",
                _ => b"Sorry but unable to create Customer record ",
            };
            self.refuse(why);
        }
        if p.subpgm_success() == b"Y" {
            self.message(b"The Customer record has been successfully created");
            let m = &mut self.s.bnk1cci;
            m.set_sortci(&p.subpgm_sortcode_stored().bytes);
            m.set_custno2i(&p.subpgm_number_stored().bytes);
        }
        let m = &mut self.s.bnk1cci;
        m.set_dobyyi(&p.subpgm_birth_year_stored().bytes);
        m.set_dobmmi(&p.subpgm_birth_month_stored().bytes);
        m.set_dobddi(&p.subpgm_birth_day_stored().bytes);
        let address = p.subpgm_address();
        m.set_custad1i(&address[..60]);
        m.set_custad2i(&address[60..120]);
        m.set_custad3i(&address[120..]);
        m.set_credsci(&p.subpgm_credit_score_stored().bytes);
        // DDMMYYYY
        let review = p.subpgm_cs_review_date_stored().bytes;
        m.set_scrdtddi(&review[..2]);
        m.set_scrdtmmi(&review[2..4]);
        m.set_scrdtyyi(&review[4..]);
        Ok(())
    }

    /// `STORE-TERM-DEF` (`src/base/cobol_src/BNK1CCS.cbl:1099-1099`).
    ///
    /// ```text
    ///        STORE-TERM-DEF SECTION.
    /// ```
    fn store_term_def(&mut self) -> Result<(), Leave> {
        self.std010()
    }

    /// `STD010` (`src/base/cobol_src/BNK1CCS.cbl:1100-1195`).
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
    ///
    ///            MOVE WS-UCTRANS TO STORED-UCTRANS.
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
    ///                  STRING 'STD010 - SET TERMINAL UC FAIL '
    ///                       DELIMITED BY SIZE,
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
    ///                  MOVE 'BNK1CCS - STD010 - SET TERMINAL UC FAIL ' TO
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

    /// `RESTORE-TERM-DEF` (`src/base/cobol_src/BNK1CCS.cbl:1201-1201`).
    ///
    /// ```text
    ///        RESTORE-TERM-DEF SECTION.
    /// ```
    fn restore_term_def(&mut self) -> Result<(), Leave> {
        self.rtd010()
    }

    /// `RTD010` (`src/base/cobol_src/BNK1CCS.cbl:1202-1274`).
    ///
    /// ```text
    ///        RTD010.
    ///       *
    ///       *    We must now restore the UCTRAN setting back to what it
    ///       *    was at the start
    ///       *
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
    ///               STRING 'RTD010 - SET TERMINAL UC FAIL '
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
    ///               MOVE 'BNK1CCS - RTD010 - SET TERMINAL UC FAIL '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rtd010(&mut self) -> Result<(), Leave> {
        self.take_commarea();
        let term = self.s.ws_comm_area.ws_comm_term();
        if as_before(self.cics, term) != resp::NORMAL {
            self.failed(
                "RTD010 - SET TERMINAL UC FAIL ",
                "RTD010 - SET TERMINAL UC FAIL",
            )?;
            self.abend_this_task()?;
        }
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1CCS.cbl:1280-1280`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1CCS.cbl:1281-1515`).
    ///
    /// ```text
    ///        SM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1CC')
    ///                   MAPSET('BNK1CCM')
    ///                   FROM(BNK1CCO)
    ///                   ERASE
    ///                   CURSOR
    ///                   FREEKB
    ///                   RESP(WS-CICS-RESP)
    ///                   RESP2(WS-CICS-RESP2)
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
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1CCS - SM010 - SEND MAP ERASE FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1CC')
    ///                  MAPSET('BNK1CCM')
    ///                  FROM(BNK1CCO)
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
    ///                  MOVE 'BNK1CCS - SM010 - SEND MAP DATAONLY FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1CC')
    ///                  MAPSET('BNK1CCM')
    ///                  FROM(BNK1CCO)
    ///                  ALARM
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
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1CCS - SM010 - SEND MAP DATAONLY ALARM FAIL '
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
        SCREEN.send(self.cics, self.s.bnk1cci.as_bytes(), erase);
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

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1CCS.cbl:1521-1521`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1CCS.cbl:1522-1593`).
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
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CCS - STM010 - SEND TEXT FAIL'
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

    /// `ABEND-THIS-TASK` (`src/base/cobol_src/BNK1CCS.cbl:1599-1599`).
    ///
    /// ```text
    ///        ABEND-THIS-TASK SECTION.
    /// ```
    fn abend_this_task(&mut self) -> Result<(), Leave> {
        self.att010()
    }

    /// `ATT010` (`src/base/cobol_src/BNK1CCS.cbl:1600-1620`).
    ///
    /// ```text
    ///        ATT010.
    ///
    ///       *
    ///       *    Restore the terminal UCTRAN back to its starting position
    ///       *
    ///            MOVE DFHCOMMAREA  TO WS-COMM-AREA.
    ///            MOVE WS-COMM-TERM TO WS-UCTRANS.
    ///
    ///            EXEC CICS SET TERMINAL(EIBTRMID)
    ///                UCTRANST(WS-UCTRANS)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            DISPLAY WS-FAIL-INFO.
    ///
    ///            EXEC CICS ABEND
    ///               ABCODE('HBNK')
    ///               NODUMP
    ///               CANCEL
    ///            END-EXEC.
    /// ```
    fn att010(&mut self) -> Result<(), Leave> {
        self.take_commarea();
        as_before(self.cics, self.s.ws_comm_area.ws_comm_term());
        self.cics.display(&[self.s.ws_fail_info.as_bytes()]);
        Err(self.cics.abend_cancel(b"HBNK").into())
    }

    /// `HANDLE-ABEND` (`src/base/cobol_src/BNK1CCS.cbl:1644-1644`).
    ///
    /// ```text
    ///        HANDLE-ABEND SECTION.
    /// ```
    fn handle_abend(&mut self) -> Result<(), Leave> {
        self.ha010()
    }

    /// `HA010` (`src/base/cobol_src/BNK1CCS.cbl:1645-1657`).
    ///
    /// ```text
    ///        HA010.
    ///
    ///            PERFORM RESTORE-TERM-DEF.
    ///
    ///            EXEC CICS ASSIGN ABCODE(WS-ABCODE)
    ///            END-EXEC.
    ///
    ///            EXEC CICS HANDLE ABEND CANCEL
    ///            END-EXEC.
    ///
    ///            EXEC CICS ABEND ABCODE(WS-ABCODE)
    ///               NODUMP
    ///            END-EXEC.
    /// ```
    fn ha010(&mut self) -> Result<(), Leave> {
        self.restore_term_def()?;
        let mut code = [b' '; 4];
        self.cics.assign("ABCODE", &mut code);
        self.cics.handle("ABEND CANCEL");
        Err(self.cics.abend(&code).into())
    }
}
