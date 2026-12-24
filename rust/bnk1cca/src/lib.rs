//! BNK1CCA, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1CCA.cbl`.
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

use cbsa::{all_digits, cleared, ended, farewell, next, Screen};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{digits, literal};
use cobol_record::Stored;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1ACC",
    mapset: b"BNK1ACC",
    cursor: false,
};

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run BNK1CCA in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1CCA.cbl:152`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// MOVE of a balance to an unsigned item, and its sign.
    fn shown(&mut self, mut balance: Stored) -> (Vec<u8>, &'static [u8]) {
        let sign: &[u8] = if balance.operand() < 0 { b"-" } else { b"+" };
        let w = &mut self.s.ws_conversion;
        w.move_ws_avail_bal_9(&mut balance);
        (w.ws_avail_bal_conv_x().to_vec(), sign)
    }

    /// After a command with RESP: go on, or say what failed and abend.
    fn check(&mut self, at: &str, what: &str) -> Result<(), Leave> {
        let text = format!("{at} - {what} FAIL.");
        let message = format!("BNK1CCA - {at} - {what} FAIL");
        cbsa::check(self.cics, "BNK1CCA", &text, &message)
    }

    /// `MOVE LOW-VALUES TO BNK1ACCO` and the cursor to the customer.
    fn new_map(&mut self) {
        self.s.bnk1acci.as_bytes_mut().fill(0);
        self.s.bnk1acci.set_custnol(&literal(-1));
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1acci.set_messagei(text);
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1CCA.cbl:153-153`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1CCA.cbl:154-290`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            EVALUATE TRUE
    ///
    ///       *
    ///       *       Is it the first time through? If so, send the map
    ///       *       with erased (empty) data fields.
    ///       *
    ///               WHEN EIBCALEN = ZERO
    ///                  MOVE LOW-VALUE TO BNK1ACCO
    ///                  MOVE -1 TO CUSTNOL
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
    ///       *       When Pf3 is pressed, return to the main menu
    ///       *
    ///               WHEN EIBAID = DFHPF3
    ///                  EXEC CICS RETURN
    ///                     TRANSID('OMEN')
    ///                     IMMEDIATE
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///       *
    ///       *       If the aid or Pf12 is pressed, then send a termination
    ///       *       message.
    ///       *
    ///               WHEN EIBAID = DFHAID OR DFHPF12
    ///                  PERFORM SEND-TERMINATION-MSG
    ///                  EXEC CICS
    ///                     RETURN
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When CLEAR is pressed
    ///       *
    ///               WHEN EIBAID = DFHCLEAR
    ///                  EXEC CICS SEND CONTROL
    ///                           ERASE
    ///                           FREEKB
    ///                  END-EXEC
    ///
    ///                  EXEC CICS RETURN
    ///                  END-EXEC
    ///
    ///       *
    ///       *       When enter is presseed then process the content
    ///       *
    ///               WHEN EIBAID = DFHENTER
    ///                   PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE LOW-VALUES TO BNK1ACCO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                   MOVE -1 TO CUSTNOL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///            EXEC CICS
    ///                RETURN TRANSID('OCCA')
    ///                COMMAREA(WS-COMM-AREA)
    ///                LENGTH(248)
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
    ///               STRING 'A010 - RETURN TRANSID(OCCA) FAIL'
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
    ///               MOVE 'BNK1CCA - A010 - RETURN TRANSID(OCCA) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.new_map();
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.send_map()?;
        } else {
            match self.cics.eib.key() {
                "PA1" | "PA2" | "PA3" => {}
                "PF3" => next(self.cics, b"OMEN", b"", true)?,
                // The original's test for PF12 is `EIBAID = DFHAID OR
                // DFHPF12`; no key is the whole of DFHAID, the copybook.
                "PF12" => {
                    self.send_termination_msg()?;
                    ended(self.cics)?;
                }
                "CLEAR" => cleared(self.cics)?,
                "ENTER" => self.process_map()?,
                _ => {
                    self.new_map();
                    self.message(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
        }
        next(self.cics, b"OCCA", self.s.ws_comm_area.as_bytes(), false)?;
        cbsa::check(
            self.cics,
            "BNK1CCA",
            "A010 - RETURN TRANSID(OCCA) FAIL",
            "BNK1CCA - A010 - RETURN TRANSID(OCCA) FAIL",
        )
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1CCA.cbl:296-296`).
    ///
    /// ```text
    ///         PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1CCA.cbl:297-321`).
    ///
    /// ```text
    ///         PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///            PERFORM RECEIVE-MAP.
    ///
    ///       *
    ///       *    Validate the received data
    ///       *
    ///            PERFORM EDIT-DATA.
    ///
    ///       *
    ///       *    If the data passes validation go on to
    ///       *    retrieve the CUSTOMER information
    ///       *
    ///            IF VALID-DATA
    ///               PERFORM GET-CUST-DATA
    ///            END-IF.
    ///
    ///            SET SEND-DATAONLY-ALARM TO TRUE.
    ///
    ///       *
    ///       *    Output the data to the screen
    ///       *
    ///            PERFORM SEND-MAP.
    /// ```
    fn pm010(&mut self) -> Result<(), Leave> {
        self.receive_map()?;
        self.edit_data()?;
        if self.s.switches.valid_data_sw() == b"Y" {
            self.get_cust_data()?;
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1CCA.cbl:327-327`).
    ///
    /// ```text
    ///         RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1CCA.cbl:328-400`).
    ///
    /// ```text
    ///         RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///             INITIALIZE BNK1ACCI.
    ///             EXEC CICS
    ///                RECEIVE MAP('BNK1ACC')
    ///                MAPSET('BNK1ACC')
    ///                INTO(BNK1ACCI)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
    ///             END-EXEC.
    ///
    ///             IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
    ///       *
    ///       *        Preserve the RESP and RESP2, then set up the
    ///       *        standard ABEND info before getting the applid,
    ///       *        date/time etc. and linking to the Abend Handler
    ///       *        program.
    ///       *
    ///                INITIALIZE ABNDINFO-REC
    ///                MOVE EIBRESP    TO ABND-RESPCODE
    ///                MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *        Get supplemental information
    ///       *
    ///                EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                END-EXEC
    ///
    ///                MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                PERFORM POPULATE-TIME-DATE
    ///
    ///                MOVE WS-ORIG-DATE TO ABND-DATE
    ///                STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                       WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                       ':' DELIMITED BY SIZE,
    ///                       WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                       INTO ABND-TIME
    ///                END-STRING
    ///
    ///                MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                END-EXEC
    ///
    ///                MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                STRING 'RM010 - RECEIVE MAP FAIL.'
    ///                      DELIMITED BY SIZE,
    ///                      'EIBRESP=' DELIMITED BY SIZE,
    ///                      ABND-RESPCODE DELIMITED BY SIZE,
    ///                      ' RESP2=' DELIMITED BY SIZE,
    ///                      ABND-RESP2CODE DELIMITED BY SIZE
    ///                      INTO ABND-FREEFORM
    ///                END-STRING
    ///
    ///                EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                          COMMAREA(ABNDINFO-REC)
    ///                END-EXEC
    ///
    ///
    ///                INITIALIZE WS-FAIL-INFO
    ///                MOVE 'BNKMENU - RM010 - RECEIVE MAP FAIL ' TO
    ///                   WS-CICS-FAIL-MSG
    ///                MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                PERFORM ABEND-THIS-TASK
    ///             END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        self.s.bnk1acci.initialize();
        let into = self.s.bnk1acci.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        cbsa::check(
            self.cics,
            "BNK1CCA",
            "RM010 - RECEIVE MAP FAIL.",
            "BNKMENU - RM010 - RECEIVE MAP FAIL",
        )
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1CCA.cbl:406-406`).
    ///
    /// ```text
    ///         EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1CCA.cbl:407-415`).
    ///
    /// ```text
    ///         ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            IF CUSTNOI NOT NUMERIC
    ///               MOVE 'Please enter a customer number.' TO
    ///                   MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        if !all_digits(self.s.bnk1acci.custnoi()) {
            self.message(b"Please enter a customer number.");
            self.s.switches.set_valid_data_sw(b"N");
        }
        Ok(())
    }

    /// `GET-CUST-DATA` (`src/base/cobol_src/BNK1CCA.cbl:421-421`).
    ///
    /// ```text
    ///         GET-CUST-DATA SECTION.
    /// ```
    fn get_cust_data(&mut self) -> Result<(), Leave> {
        self.gcd010()
    }

    /// `GCD010` (`src/base/cobol_src/BNK1CCA.cbl:422-609`).
    ///
    /// ```text
    ///         GCD010.
    ///       *
    ///       *    Set up the fields required by INQACCCU then link to it
    ///       *
    ///            MOVE 20 TO NUMBER-OF-ACCOUNTS.
    ///            MOVE 'N' TO COMM-SUCCESS OF INQACCCU-COMMAREA.
    ///
    ///            MOVE CUSTNOI TO CUSTOMER-NUMBER OF INQACCCU-COMMAREA.
    ///            SET COMM-PCB-POINTER TO NULL.
    ///
    ///       *
    ///       *    Link to INQACCCU
    ///       *
    ///            EXEC CICS LINK
    ///                PROGRAM(INQACCCU-PROGRAM)
    ///                COMMAREA(INQACCCU-COMMAREA)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
    ///                SYNCONRETURN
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
    ///                              WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                       ':' DELIMITED BY SIZE,
    ///                       WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                       INTO ABND-TIME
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
    ///               STRING 'GCD010 - LINK INQACCCU FAIL.'
    ///                      DELIMITED BY SIZE,
    ///                      'EIBRESP=' DELIMITED BY SIZE,
    ///                      ABND-RESPCODE DELIMITED BY SIZE,
    ///                      ' RESP2=' DELIMITED BY SIZE,
    ///                      ABND-RESP2CODE DELIMITED BY SIZE
    ///                      INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                          COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CCA - GCD010 - LINK INQACCCU  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    If no matching customer was found
    ///       *
    ///            IF CUSTOMER-FOUND = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Unable to find customer '
    ///                  CUSTOMER-NUMBER DELIMITED BY SIZE
    ///               INTO MESSAGEO
    ///
    ///       *
    ///       *       Empty the account numbers in the on screen array
    ///       *
    ///               PERFORM VARYING WS-INDEX FROM 1 BY 1 UNTIL
    ///               WS-INDEX > 10
    ///                  MOVE SPACES TO ACCOUNTO(WS-INDEX)
    ///               END-PERFORM
    ///
    ///               GO TO GCD999
    ///            END-IF.
    ///
    ///       *
    ///       *    If a customer was found, empty the account numbers
    ///       *    in the on screen array
    ///       *
    ///            PERFORM VARYING WS-INDEX FROM 1 BY 1 UNTIL
    ///            WS-INDEX > 10
    ///               MOVE SPACES to ACCOUNTO(ws-index)
    ///            END-PERFORM.
    ///
    ///            IF NUMBER-OF-ACCOUNTS = ZERO
    ///               MOVE 'No accounts found for customer' to MESSAGEO
    ///            ELSE
    ///               IF COMM-SUCCESS = 'N'
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Error accessing accounts for customer '
    ///                     CUSTOMER-NUMBER '.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               ELSE
    ///                  MOVE NUMBER-OF-ACCOUNTS TO NUMBER-OF-ACCOUNTS-DISPLAY
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING NUMBER-OF-ACCOUNTS-DISPLAY
    ///                     DELIMITED BY SIZE,
    ///                     ' accounts found' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               END-IF
    ///
    ///       *
    ///       *       Populate the account number/s on screen (along
    ///       *       with other information returned from INQACCCU).
    ///       *
    ///               PERFORM VARYING WS-INDEX FROM 1 BY 1 UNTIL
    ///               WS-INDEX > NUMBER-OF-ACCOUNTS
    ///               OR WS-INDEX > 10
    ///                  MOVE COMM-SCODE OF INQACCCU-COMMAREA(WS-INDEX)
    ///                     TO SCODE-CHAR
    ///                  MOVE COMM-ACCNO(WS-INDEX) TO ACCNO-CHAR
    ///                  MOVE SPACES TO ACCOUNTO(WS-INDEX)
    ///                  MOVE ' ' TO WS-AVAIL-BAL-SIGN
    ///                  MOVE ' ' TO WS-ACT-BAL-SIGN
    ///
    ///                  IF COMM-AVAIL-BAL(WS-INDEX) < 0
    ///                     MOVE '-' TO WS-AVAIL-BAL-SIGN
    ///                  ELSE
    ///                     MOVE '+' TO WS-AVAIL-BAL-SIGN
    ///                  END-IF
    ///
    ///                  IF COMM-ACTUAL-BAL(WS-INDEX) < 0
    ///                     MOVE '-' TO WS-ACT-BAL-SIGN
    ///                  ELSE
    ///                     MOVE '+' TO WS-ACT-BAL-SIGN
    ///                  END-IF
    ///
    ///                  MOVE COMM-AVAIL-BAL(WS-INDEX) TO
    ///                     WS-AVAIL-BAL-9
    ///                  MOVE COMM-ACTUAL-BAL(WS-INDEX) TO
    ///                     WS-ACT-BAL-9
    ///
    ///                  STRING
    ///                     SCODE-CHAR  DELIMITED BY SIZE
    ///                     '      '    DELIMITED BY SIZE
    ///                     ACCNO-CHAR  DELIMITED BY SIZE
    ///                     '         ' DELIMITED BY SIZE
    ///                     COMM-ACC-TYPE(WS-INDEX)
    ///                                 DELIMITED BY SIZE
    ///                     '       '
    ///                                 DELIMITED BY SIZE
    ///                     WS-AVAIL-BAL-SIGN
    ///                                 DELIMITED BY SIZE
    ///                     WS-AVAIL-BAL-X-PND
    ///                                 DELIMITED BY SIZE
    ///                     '.'
    ///                                 DELIMITED BY SIZE
    ///                     WS-AVAIL-BAL-X-PNCE
    ///                                 DELIMITED BY SIZE
    ///                     '  '
    ///                                 DELIMITED BY SIZE
    ///                     WS-ACT-BAL-SIGN
    ///                                 DELIMITED BY SIZE
    ///                     WS-ACT-BAL-X-PND
    ///                                DELIMITED BY SIZE
    ///                     '.'
    ///                                DELIMITED BY SIZE
    ///                     WS-ACT-BAL-X-PNCE
    ///                                DELIMITED BY SIZE
    ///                  INTO ACCOUNTO(WS-INDEX)
    ///               END-PERFORM
    ///
    ///            END-IF.
    /// ```
    fn gcd010(&mut self) -> Result<(), Leave> {
        let c = &mut self.s.inqacccu_commarea;
        c.set_number_of_accounts(&literal(20));
        c.set_comm_success(b"N");
        c.set_customer_number(&digits(self.s.bnk1acci.custnoi(), 10));
        c.set_comm_pcb_pointer(&[0; 8]);
        self.cics.link(b"INQACCCU", c.as_bytes_mut())?;
        cbsa::check(
            self.cics,
            "BNK1CCA",
            "GCD010 - LINK INQACCCU FAIL.",
            "BNK1CCA - GCD010 - LINK INQACCCU  FAIL",
        )?;
        let c = self.s.inqacccu_commarea.clone();
        let m = &mut self.s.bnk1acci;
        for line in 1..=10 {
            m.set_accounti(line, b" ");
        }
        let customer = c.customer_number_stored().bytes;
        if c.customer_found() == b"N" {
            m.set_messagei(&[b"Unable to find customer ", &customer[..]].concat());
            return Ok(());
        }
        let accounts = i32::from_be_bytes(c.as_bytes()[..4].try_into().expect("a fullword"));
        if accounts == 0 {
            m.set_messagei(b"No accounts found for customer");
            return Ok(());
        }
        if c.comm_success() == b"N" {
            let text = [
                b"Error accessing accounts for customer ",
                &customer[..],
                b".",
            ];
            m.set_messagei(&text.concat());
        } else {
            let n = &mut self.s.number_of_accounts_display;
            n.edit_number_of_accounts_display(&literal(accounts));
            m.set_messagei(&[n.as_bytes(), b" accounts found"].concat());
        }
        for line in 1..=accounts.min(10) as usize {
            let (available, available_sign) = self.shown(c.comm_avail_bal_stored(line));
            let (actual, actual_sign) = self.shown(c.comm_actual_bal_stored(line));
            let text: [&[u8]; 14] = [
                c.comm_scode(line),
                b"      ",
                &c.comm_accno_stored(line).bytes,
                b"         ",
                c.comm_acc_type(line),
                b"       ",
                available_sign,
                &available[..10],
                b".",
                &available[10..],
                b"  ",
                actual_sign,
                &actual[..10],
                b".",
            ];
            let m = &mut self.s.bnk1acci;
            m.set_accounti(line, &[&text.concat(), &actual[10..]].concat());
        }
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1CCA.cbl:615-615`).
    ///
    /// ```text
    ///         SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1CCA.cbl:616-846`).
    ///
    /// ```text
    ///         SM010.
    ///
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///                EXEC CICS SEND MAP('BNK1ACC')
    ///                   MAPSET('BNK1ACC')
    ///                   FROM(BNK1ACCO)
    ///                   ERASE
    ///                   FREEKB
    ///                   RESP(WS-CICS-RESP)
    ///                   RESP2(WS-CICS-RESP2)
    ///                END-EXEC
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
    ///                  STRING 'SM010 - SEND MAP ERASE FAIL.'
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
    ///                  MOVE 'BNK1CCA - SM010 - SEND MAP ERASE FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///               EXEC CICS SEND MAP('BNK1ACC')
    ///                  MAPSET('BNK1ACC')
    ///                  FROM(BNK1ACCO)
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY FAIL.'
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
    ///                  MOVE 'BNK1CCA - SM010 - SEND MAP DATAONLY FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///               EXEC CICS SEND MAP('BNK1ACC')
    ///                  MAPSET('BNK1ACC')
    ///                  FROM(BNK1ACCO)
    ///                  DATAONLY
    ///                  ALARM
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY ALARM FAIL.'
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
    ///                  MOVE 'BNK1CCA - SM010 - SEND MAP DATAONLY ALARM FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    /// ```
    fn sm010(&mut self) -> Result<(), Leave> {
        let erase = self.s.flags.send_flag() == b"1";
        SCREEN.send(self.cics, self.s.bnk1acci.as_bytes(), erase);
        let how = if erase { "ERASE" } else { "DATAONLY ALARM" };
        self.check("SM010", &format!("SEND MAP {how}"))
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1CCA.cbl:852-852`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1CCA.cbl:853-922`).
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
    ///               STRING 'STM010 - SEND TEXT FAIL.'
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
    ///               MOVE 'BNK1CCA - STM010 - SEND TEXT FAIL'
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn stm010(&mut self) -> Result<(), Leave> {
        farewell(self.cics);
        self.check("STM010", "SEND TEXT")
    }
}
