//! BNKMENU, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNKMENU.cbl`.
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

use cbsa::{cleared, ended, farewell, next, Screen};
use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::literal;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1ME",
    mapset: b"BNK1MAI",
    cursor: false,
};

/// The transaction each choice starts.
const CHOICES: [(&[u8], &str); 8] = [
    (b"1", "ODCS"),
    (b"2", "ODAC"),
    (b"3", "OCCS"),
    (b"4", "OCAC"),
    (b"5", "OUAC"),
    (b"6", "OCRA"),
    (b"7", "OTFN"),
    (b"A", "OCCA"),
];

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run BNKMENU in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNKMENU.cbl:107`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// After a command with RESP: go on, or say what failed and abend.
    /// `gap`: what one of the abend records has a blank more.
    fn check(&mut self, at: &str, gap: &str, what: &str) -> Result<(), Leave> {
        let text = format!("{at}{gap} - {what} FAIL. ");
        let message = format!("BNKMENU - {at} - {what} FAIL");
        cbsa::check(self.cics, "BNKMENU", &text, &message)
    }

    /// `MOVE LOW-VALUES TO BNK1MEO` and the cursor to the choice.
    fn new_map(&mut self) {
        self.s.bnk1mei.as_bytes_mut().fill(0);
        self.s.bnk1mei.set_actionl(&literal(-1));
    }

    /// `PREMIERE` (`src/base/cobol_src/BNKMENU.cbl:108-108`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNKMENU.cbl:109-235`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            EVALUATE TRUE
    ///       *
    ///       *       Is it the first time through? If so, send the map
    ///       *       with erased (empty) data fields.
    ///       *
    ///               WHEN EIBCALEN = ZERO
    ///                  MOVE LOW-VALUE TO BNK1MEO
    ///                  MOVE -1 TO ACTIONL
    ///                  SET SEND-ERASE TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///       *
    ///       *       If a PA key is pressed, just carry on
    ///       *
    ///               WHEN EIBAID = DFHPA1 OR DFHPA2 OR DFHPA3
    ///                  CONTINUE
    ///
    ///       *
    ///       *       When Pf3 or Pf12 is pressed, terminate
    ///       *
    ///               WHEN EIBAID = DFHPF3 OR DFHPF12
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
    ///                 EXEC CICS SEND CONTROL
    ///                           ERASE
    ///                           FREEKB
    ///                 END-EXEC
    ///                 EXEC CICS RETURN
    ///                 END-EXEC
    ///
    ///       *
    ///       *       When enter is pressed then process the content
    ///       *
    ///               WHEN EIBAID = DFHENTER
    ///                  PERFORM PROCESS-MENU-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE LOW-VALUES TO BNK1MEO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  MOVE -1 TO ACTIONL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *    Now RETURN
    ///       *
    ///            EXEC CICS
    ///               RETURN TRANSID('OMEN')
    ///               COMMAREA(COMMUNICATION-AREA)
    ///               LENGTH(1)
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
    ///               STRING 'A010 - RETURN TRANSID(MENU) FAIL.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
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
    ///               MOVE 'BNKMENU - A010 - RETURN TRANSID(MENU) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        // DFHCOMMAREA is there to say that this is not the first time.
        if self.cics.eib.calen() == 0 {
            self.new_map();
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.send_map()?;
        } else {
            match self.cics.eib.key() {
                "PA1" | "PA2" | "PA3" => {}
                "PF3" | "PF12" => {
                    self.send_termination_msg()?;
                    ended(self.cics)?;
                }
                "CLEAR" => cleared(self.cics)?,
                "ENTER" => self.process_menu_map()?,
                _ => {
                    self.new_map();
                    // MESSAGEO, the same bytes.
                    self.s.bnk1mei.set_messagei(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
        }
        next(
            self.cics,
            b"OMEN",
            self.s.communication_area.as_bytes(),
            false,
        )?;
        self.check("A010", "", "RETURN TRANSID(MENU)")
    }

    /// `PROCESS-MENU-MAP` (`src/base/cobol_src/BNKMENU.cbl:241-241`).
    ///
    /// ```text
    ///        PROCESS-MENU-MAP SECTION.
    /// ```
    fn process_menu_map(&mut self) -> Result<(), Leave> {
        self.pmm010()
    }

    /// `PMM010` (`src/base/cobol_src/BNKMENU.cbl:242-263`).
    ///
    /// ```text
    ///        PMM010.
    ///       *
    ///       *    Retrieve the data from the map and validate it
    ///       *
    ///            PERFORM RECEIVE-MENU-MAP.
    ///
    ///            PERFORM EDIT-MENU-DATA.
    ///
    ///       *
    ///       *    If the data passes validation go on to
    ///       *    invoke other transactions
    ///       *
    ///            IF VALID-DATA
    ///               PERFORM INVOKE-OTHER-TXNS
    ///            END-IF.
    ///
    ///            SET SEND-DATAONLY-ALARM TO TRUE.
    ///
    ///       *
    ///       *    Output the data to the screen
    ///       *
    ///            PERFORM SEND-MAP.
    /// ```
    fn pmm010(&mut self) -> Result<(), Leave> {
        self.receive_menu_map()?;
        self.edit_menu_data()?;
        if self.s.switches.valid_data_sw() == b"Y" {
            self.invoke_other_txns()?;
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MENU-MAP` (`src/base/cobol_src/BNKMENU.cbl:269-269`).
    ///
    /// ```text
    ///        RECEIVE-MENU-MAP SECTION.
    /// ```
    fn receive_menu_map(&mut self) -> Result<(), Leave> {
        self.rmm010()
    }

    /// `RMM010` (`src/base/cobol_src/BNKMENU.cbl:270-349`).
    ///
    /// ```text
    ///        RMM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1ME')
    ///               MAPSET('BNK1MAI')
    ///               INTO(BNK1MEI)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
    ///               IF WS-CICS-RESP = DFHRESP(MAPFAIL)
    ///                  MOVE LOW-VALUES TO BNK1MEO
    ///                  MOVE -1 TO ACTIONL
    ///                  SET SEND-ERASE TO TRUE
    ///                  PERFORM SEND-MAP
    ///               ELSE
    ///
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
    ///                  STRING 'RMM010  - RECEIVE MAP FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - RMM010 - RECEIVE MAP FAIL' TO
    ///                     WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///            END-IF.
    /// ```
    fn rmm010(&mut self) -> Result<(), Leave> {
        let into = self.s.bnk1mei.as_bytes_mut();
        if self.cics.receive_map(SCREEN.map, SCREEN.mapset, into) == resp::MAPFAIL {
            self.new_map();
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            return self.send_map();
        }
        self.check("RMM010", " ", "RECEIVE MAP")
    }

    /// `EDIT-MENU-DATA` (`src/base/cobol_src/BNKMENU.cbl:355-355`).
    ///
    /// ```text
    ///        EDIT-MENU-DATA SECTION.
    /// ```
    fn edit_menu_data(&mut self) -> Result<(), Leave> {
        self.emd010()
    }

    /// `EMD010` (`src/base/cobol_src/BNKMENU.cbl:356-371`).
    ///
    /// ```text
    ///        EMD010.
    ///       *
    ///       *    Perform validation on the incoming field
    ///       *
    ///            IF ACTIONI NOT = '1' AND ACTIONI NOT = '2' AND
    ///            ACTIONI NOT = '3' AND ACTIONI NOT = '4' AND
    ///            ACTIONI NOT = '5' AND ACTIONI NOT = '6' AND
    ///            ACTIONI NOT = '7' AND ACTIONI NOT = 'A'
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'You must enter a valid value (1-7 or A).' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            ELSE
    ///               MOVE ACTIONI TO ACTION-ALPHA
    ///            END-IF.
    /// ```
    fn emd010(&mut self) -> Result<(), Leave> {
        let action = self.s.bnk1mei.actioni().to_vec();
        if CHOICES.iter().any(|(choice, _)| *choice == action) {
            self.s.action_alpha.as_bytes_mut().copy_from_slice(&action);
        } else {
            let message = b"You must enter a valid value (1-7 or A).";
            self.s.bnk1mei.set_messagei(message);
            self.s.switches.set_valid_data_sw(b"N");
        }
        Ok(())
    }

    /// `INVOKE-OTHER-TXNS` (`src/base/cobol_src/BNKMENU.cbl:377-377`).
    ///
    /// ```text
    ///        INVOKE-OTHER-TXNS SECTION.
    /// ```
    fn invoke_other_txns(&mut self) -> Result<(), Leave> {
        self.iot010()
    }

    /// `IOT010` (`src/base/cobol_src/BNKMENU.cbl:378-965`).
    ///
    /// ```text
    ///        IOT010.
    ///       *
    ///       *    Invoke the transaction that matches the chosen menu option
    ///       *
    ///
    ///       *
    ///       *    1 = Display CUSTOMER details
    ///       *
    ///            IF ACTIONI = '1'
    ///               EXEC CICS RETURN
    ///                  TRANSID('ODCS')
    ///                  IMMEDIATE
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
    ///                       ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                        INTO ABND-TIME
    ///                  END-STRING
    ///
    ///                  MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                  MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                 EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                  END-EXEC
    ///
    ///                  MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                  STRING 'IOT010 - RETURN TRANSID(ODCS) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                       ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(ODCS) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    2 = Display ACCOUNT details
    ///       *
    ///            IF ACTIONI = '2'
    ///               EXEC CICS RETURN
    ///                  TRANSID('ODAC')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(ODAC) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(ODAC) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    3 = Create a CUSTOMER
    ///       *
    ///            IF ACTIONI = '3'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OCCS')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OCCS) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OCCS) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    4 = Create an account
    ///       *
    ///            IF ACTIONI = '4'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OCAC')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OCAC) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OCAC) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    5 = Update an account
    ///       *
    ///            IF ACTIONI = '5'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OUAC')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OUAC) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OUAC) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    6 = Credit/Debit funds to an account
    ///       *
    ///            IF ACTIONI = '6'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OCRA')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OCRA) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OCRA) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    7 = Transfer funds between an account
    ///       *
    ///            IF ACTIONI = '7'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OTFN')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OTFN) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OTFN) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///
    ///       *
    ///       *    A = Look up accounts for a given customer
    ///       *
    ///            IF ACTIONI = 'A'
    ///               EXEC CICS RETURN
    ///                  TRANSID('OCCA')
    ///                  IMMEDIATE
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
    ///                   EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                   END-EXEC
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
    ///                  STRING 'IOT010 - RETURN TRANSID(OCCA) FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - IOT010 - RETURN TRANSID(OCCA) FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    /// ```
    fn iot010(&mut self) -> Result<(), Leave> {
        for (choice, transid) in CHOICES {
            if self.s.bnk1mei.actioni() == choice {
                next(self.cics, transid.as_bytes(), b"", true)?;
                self.check("IOT010", "", &format!("RETURN TRANSID({transid})"))?;
            }
        }
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNKMENU.cbl:972-972`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.smm010()
    }

    /// `SMM010` (`src/base/cobol_src/BNKMENU.cbl:973-1202`).
    ///
    /// ```text
    ///        SMM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1ME')
    ///                  MAPSET('BNK1MAI')
    ///                  FROM(BNK1MEO)
    ///                  ERASE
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
    ///                  STRING 'SMM010 - SEND MAP ERASE FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - SMM010 - SEND MAP ERASE FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///               GO TO SMM999
    ///            END-IF.
    ///
    ///       *
    ///       *    If the map just needs a resend of only the data
    ///       *
    ///            IF SEND-DATAONLY
    ///               EXEC CICS SEND MAP('BNK1ME')
    ///                  MAPSET('BNK1MAI')
    ///                  FROM(BNK1MEO)
    ///                  DATAONLY
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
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
    ///                  STRING 'SMM010 - SEND MAP DATAONLY FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - SMM010 - SEND MAP DATAONLY FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///               GO TO SMM999
    ///            END-IF.
    ///
    ///       *
    ///       *    If we have elected to send the map and a beep
    ///       *
    ///            IF SEND-DATAONLY-ALARM
    ///               EXEC CICS SEND MAP('BNK1ME')
    ///                  MAPSET('BNK1MAI')
    ///                  FROM(BNK1MEO)
    ///                  DATAONLY
    ///                  ALARM
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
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
    ///                  STRING 'SMM010 - SEND MAP DATAONLY ALARM FAIL.'
    ///                        DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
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
    ///                  MOVE 'BNKMENU - SMM010 - SEND MAP DATAONLY ALARM FAIL'
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    /// ```
    fn smm010(&mut self) -> Result<(), Leave> {
        let erase = self.s.flags.send_flag() == b"1";
        SCREEN.send(self.cics, self.s.bnk1mei.as_bytes(), erase);
        let how = if erase { "ERASE" } else { "DATAONLY ALARM" };
        self.check("SMM010", "", &format!("SEND MAP {how}"))
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNKMENU.cbl:1208-1208`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNKMENU.cbl:1209-1279`).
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
    ///                      ':' DELIMITED BY SIZE,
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
    ///               STRING 'STM010 - SEND TEXT FAIL.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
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
    ///               MOVE 'BNKMENU - STM010 - SEND TEXT FAIL'
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn stm010(&mut self) -> Result<(), Leave> {
        farewell(self.cics);
        self.check("STM010", "", "SEND TEXT")
    }
}
