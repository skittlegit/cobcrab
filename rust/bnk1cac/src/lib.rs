//! BNK1CAC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1CAC.cbl`.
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
    all_digits, cleared, ended, farewell, length, money, next, place, rate, Refused, Screen,
};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Decimal;
use cobol_record::functions::numval;
use cobol_record::runtime::{digits, literal};
use generated::records::bnk1cai;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1CA",
    mapset: b"BNK1CAM",
    cursor: true,
};

/// The accounts there are, as ACCTYPI must have them: all capitals or all
/// small, and blanks or the field's underscores after them.
const TYPES: [&str; 5] = ["ISA", "CURRENT", "LOAN", "SAVING", "MORTGAGE"];

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run BNK1CAC in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1CAC.cbl:159`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// After a command with RESP: go on, or say what failed and abend.
    fn check(&mut self, at: &str, message: &str) -> Result<(), Leave> {
        let message = format!("BNK1CAC - {message}");
        cbsa::check(self.cics, "BNK1CAC", at, &message)
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1cai.set_messagei(text);
    }

    /// A message, and `MOVE 'N' TO VALID-DATA-SW`.
    fn refuse(&mut self, text: &[u8]) {
        self.message(text);
        self.s.switches.set_valid_data_sw(b"N");
    }

    /// INTRTI-COMP-1, a COMP-1: the rate typed.
    fn interest(&self) -> f32 {
        numval(self.s.bnk1cai.intrti()).to_f64() as f32
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1CAC.cbl:160-160`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1CAC.cbl:161-314`).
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
    ///                  MOVE LOW-VALUE TO BNK1CAO
    ///                  MOVE -1 TO CUSTNOL
    ///                  SET SEND-ERASE TO TRUE
    ///                  MOVE SPACES TO MESSAGEO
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
    ///       *       When enter is pressed then process the content
    ///       *
    ///               WHEN EIBAID = DFHENTER
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE LOW-VALUES TO BNK1CAO
    ///                  MOVE SPACES TO MESSAGEO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *     Having processed the input or processed the error check
    ///       *     to see if it is the first time through. If it is then
    ///       *     initialise the returned information. If it is not, set
    ///       *     the return information accordingly.
    ///       *
    ///             IF EIBCALEN NOT = 0
    ///                MOVE SUBPGM-CUSTNO     TO WS-COMM-CUSTNO
    ///                MOVE SUBPGM-ACC-TYPE   TO WS-COMM-ACCTYPE
    ///                MOVE SUBPGM-INT-RT     TO WS-COMM-INTRT
    ///                MOVE SUBPGM-OVERDR-LIM TO WS-COMM-OVERDR
    ///             ELSE
    ///                INITIALIZE WS-COMM-AREA
    ///             END-IF.
    ///
    ///             EXEC CICS
    ///                RETURN TRANSID('OCAC')
    ///                COMMAREA(WS-COMM-AREA)
    ///                LENGTH(32)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
    ///             END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CAC - A010 - RETURN TRANSID(OCAC) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
    ///       *
    ///       *         Preserve the RESP and RESP2, then set up the
    ///       *         standard ABEND info before getting the applid,
    ///       *         date/time etc. and linking to the Abend Handler
    ///       *         program.
    ///       *
    ///                 INITIALIZE ABNDINFO-REC
    ///                 MOVE EIBRESP    TO ABND-RESPCODE
    ///                 MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *         Get supplemental information
    ///       *
    ///                 EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                 END-EXEC
    ///
    ///                 MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                 MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                 PERFORM POPULATE-TIME-DATE
    ///
    ///
    ///                 MOVE WS-ORIG-DATE TO ABND-DATE
    ///                 STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                        INTO ABND-TIME
    ///                 END-STRING
    ///
    ///                 MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                 MOVE 'HBNK'      TO ABND-CODE
    ///
    ///                 EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                 END-EXEC
    ///
    ///                 MOVE ZEROS      TO ABND-SQLCODE
    ///
    ///                 STRING 'A010- RETURN TRANSID(OCAC) ' DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///                 END-STRING
    ///
    ///                 EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                           COMMAREA(ABNDINFO-REC)
    ///                 END-EXEC
    ///
    ///                 PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.s.bnk1cai.as_bytes_mut().fill(0);
            self.s.bnk1cai.set_custnol(&literal(-1));
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.message(b" ");
            self.send_map()?;
            self.s.ws_comm_area.initialize();
        } else {
            match self.cics.eib.key() {
                "PA1" | "PA2" | "PA3" => {}
                "PF3" => next(self.cics, b"OMEN", b"", true)?,
                // `EIBAID = DFHAID` too, which no key is: DFHAID is all of
                // the copybook.
                "PF12" => {
                    self.send_termination_msg()?;
                    ended(self.cics)?;
                }
                "CLEAR" => cleared(self.cics)?,
                "ENTER" => self.process_map()?,
                _ => {
                    self.s.bnk1cai.as_bytes_mut().fill(0);
                    self.message(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
            let (p, w) = (&self.s.subpgm_parms, &mut self.s.ws_comm_area);
            w.move_ws_comm_custno(&mut p.subpgm_custno_stored());
            w.set_ws_comm_acctype(p.subpgm_acc_type());
            w.move_ws_comm_intrt(&mut p.subpgm_int_rt_stored());
            w.move_ws_comm_overdr(&mut p.subpgm_overdr_lim_stored());
        }
        next(self.cics, b"OCAC", self.s.ws_comm_area.as_bytes(), false)?;
        self.check(
            "A010- RETURN TRANSID(OCAC)  ",
            "A010 - RETURN TRANSID(OCAC) FAIL",
        )
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1CAC.cbl:320-320`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1CAC.cbl:321-345`).
    ///
    /// ```text
    ///        PM010.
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
    ///       *    create an account
    ///       *
    ///            IF VALID-DATA
    ///               PERFORM CRE-ACC-DATA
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
            self.cre_acc_data()?;
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1CAC.cbl:351-351`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1CAC.cbl:352-422`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1CA')
    ///               MAPSET('BNK1CAM')
    ///               INTO(BNK1CAI)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CAC - RM010 - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///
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
    ///               STRING 'RM010 - RECEIVE MAP FAIL ' DELIMITED BY SIZE,
    ///                      ' EIBRESP=' DELIMITED BY SIZE,
    ///                      ABND-RESPCODE DELIMITED BY SIZE,
    ///                      ' RESP2=' DELIMITED BY SIZE,
    ///                      ABND-RESP2CODE DELIMITED BY SIZE
    ///                      INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                           COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               PERFORM ABEND-THIS-TASK
    ///
    ///            END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        let into = self.s.bnk1cai.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        self.check("RM010 - RECEIVE MAP FAIL  ", "RM010 - RECEIVE MAP FAIL")
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1CAC.cbl:428-428`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1CAC.cbl:429-742`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            EXEC CICS BIF DEEDIT
    ///               FIELD(CUSTNOI)
    ///            END-EXEC.
    ///
    ///            IF CUSTNOL < 1 OR CUSTNOI = '__________'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please enter a 10 digit Customer Number '
    ///                     DELIMITED BY SIZE,
    ///                      ' ' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO CUSTNOL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF CUSTNOI NOT NUMERIC
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please enter a numeric Customer number '
    ///                     DELIMITED BY SIZE,
    ///                      ' ' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO CUSTNOL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF ACCTYPI = '________' OR ACCTYPL < 1
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Account Type should be ISA,CURRENT,LOAN,'
    ///                  DELIMITED BY SIZE,
    ///                     'SAVING or MORTGAGE' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               move -1 to acctypl
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///
    ///            IF ACCTYPL > 0
    ///
    ///               EVALUATE ACCTYPI
    ///                  WHEN 'ISA_____'
    ///                     MOVE 'ISA     ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'isa_____'
    ///                     MOVE 'ISA     ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'ISA     '
    ///                     CONTINUE
    ///                  WHEN 'isa     '
    ///                     MOVE 'ISA     ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'CURRENT_'
    ///                     MOVE 'CURRENT ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'current_'
    ///                     MOVE 'CURRENT ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'CURRENT '
    ///                     CONTINUE
    ///                  WHEN 'current '
    ///                     MOVE 'CURRENT ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'LOAN____'
    ///                     MOVE 'LOAN    ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'loan____'
    ///                     MOVE 'LOAN    ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'loan    '
    ///                     MOVE 'LOAN    ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'LOAN    '
    ///                     CONTINUE
    ///                  WHEN 'SAVING__'
    ///                     MOVE 'SAVING  ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'saving__'
    ///                     MOVE 'SAVING  ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'saving  '
    ///                     MOVE 'SAVING  ' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN 'SAVING  '
    ///                     CONTINUE
    ///                  WHEN 'MORTGAGE'
    ///                     CONTINUE
    ///                  WHEN 'mortgage'
    ///                     MOVE 'MORTGAGE' TO ACCTYPI
    ///                     CONTINUE
    ///                  WHEN OTHER
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Account Type should be ISA,CURRENT,LOAN,'
    ///                        DELIMITED BY SIZE,
    ///                        'SAVING or MORTGAGE' DELIMITED BY SIZE
    ///                        INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE -1 TO ACCTYPL
    ///                     GO TO ED999
    ///
    ///               END-EVALUATE
    ///
    ///            END-IF.
    ///
    ///            IF INTRTL = ZERO
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a numeric interest rate'
    ///                     DELIMITED BY SIZE,
    ///               INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO ED999
    ///            END-IF
    ///
    ///            IF INTRTI(1:INTRTL) IS NOT NUMERIC
    ///               MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///               INSPECT INTRTI(1:INTRTL) TALLYING
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '0'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '1'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '2'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '3'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '4'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '5'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '6'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '7'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '8'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '9'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '.'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '-'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL '+'
    ///                  WS-NUM-COUNT-TOTAL FOR ALL ' '
    ///       *
    ///       *       So the idea here is that if there is a
    ///       *       decimal point, the field is not numeric. But if it
    ///       *       is 1.1 then it is valid. So first of all we check
    ///       *       to see that only the above chars are OK. We also
    ///       *       want to tolerate the minus and plus signs. We don't
    ///       *       support negative interest though. We tolerate
    ///       *       trailing spaces too.
    ///       *
    ///
    ///               IF WS-NUM-COUNT-TOTAL < INTRTL
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Please supply a numeric interest rate'
    ///                       DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO INTRTL
    ///                  GO TO ED999
    ///               END-IF
    ///       *
    ///       *       And let's check to make sure we only have 0 to 1
    ///       *       decimal points
    ///       *
    ///               MOVE ZERO TO WS-NUM-COUNT-POINT
    ///
    ///               INSPECT INTRTI(1:INTRTL) TALLYING
    ///                  WS-NUM-COUNT-POINT for ALL '.'
    ///
    ///
    ///               IF WS-NUM-COUNT-POINT > 1
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Use one decimal point for interest rate only'
    ///                       DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO INTRTL
    ///                  GO TO ED999
    ///               END-If
    ///       *
    ///       *       Now let's check to see if we have too many decimals!
    ///       *
    ///               IF WS-NUM-COUNT-POINT = 1
    ///                  MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///                  INSPECT INTRTI(1:INTRTL) TALLYING
    ///                     WS-NUM-COUNT-TOTAL FOR CHARACTERS AFTER '.'
    ///
    ///                  IF WS-NUM-COUNT-TOTAL > 2
    ///       *
    ///       *             There are more than 2 characters after the point
    ///       *
    ///                     MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-POINT
    ///                     INSPECT INTRTI(1:INTRTL) TALLYING
    ///                        WS-NUM-COUNT-POINT FOR CHARACTERS BEFORE '.'
    ///
    ///                     ADD 2 TO WS-NUM-COUNT-POINT
    ///                        GIVING WS-NUM-COUNT-POINT
    ///
    ///                     INSPECT INTRTI(WS-NUM-COUNT-POINT:INTRTL) TALLYING
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '0'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '1'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '2'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '3'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '4'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '5'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '6'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '7'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '8'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '9'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '-'
    ///                        WS-NUM-COUNT-TOTAL FOR ALL '+'
    ///                        AFTER '.'
    ///
    ///                     IF WS-NUM-COUNT-TOTAL > 2
    ///       *
    ///       *                More than two of them are numeric
    ///       *
    ///                        MOVE SPACES TO MESSAGEO
    ///                        STRING
    ///                          'Only up to two decimal places are supported'
    ///                          DELIMITED BY SIZE,
    ///                        INTO MESSAGEO
    ///
    ///                        MOVE 'N' TO VALID-DATA-SW
    ///                        MOVE -1 TO INTRTL
    ///                        GO TO ED999
    ///                     END-IF
    ///
    ///                  END-IF
    ///
    ///               END-IF
    ///
    ///            END-IF
    ///
    ///            COMPUTE INTRTI-COMP-1 = FUNCTION NUMVAL(INTRTI)
    ///
    ///       *
    ///       *    Validate the interest rate
    ///       *
    ///            IF INTRTI-COMP-1 < 0
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a zero or positive interest rate'
    ///                     DELIMITED BY SIZE,
    ///               INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO ED999
    ///            END-IF
    ///
    ///            IF INTRTI-COMP-1 > 9999.99
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply an interest rate less than 9999.99%'
    ///                     DELIMITED BY SIZE,
    ///               INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO ED999
    ///            END-IF
    ///       * Remove trailing spaces from OVERDRAFT
    ///            MOVE FUNCTION REVERSE(OVERDRI) TO WS-REVERSE
    ///            MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///            INSPECT WS-REVERSE TALLYING WS-NUM-COUNT-TOTAL
    ///            FOR LEADING SPACES
    ///            SUBTRACT WS-NUM-COUNT-TOTAL FROM OVERDRL
    ///              GIVING OVERDRL
    ///            MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///            INSPECT OVERDRI(1:OVERDRL) TALLYING
    ///               WS-NUM-COUNT-TOTAL FOR ALL '0'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '1'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '2'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '3'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '4'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '5'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '6'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '7'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '8'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '9'.
    ///            IF WS-NUM-COUNT-TOTAL < OVERDRL
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Overdraft Limit must be numeric positive int' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO OVERDRL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            EXEC CICS BIF DEEDIT FIELD(OVERDRI)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the overdraft limit hasn't been supplied then make it
    ///       *    zero
    ///       *
    ///            IF OVERDRL < 1 OR OVERDRI = '________' or overdri = spaces
    ///               MOVE ZERO TO OVERDRI
    ///            END-IF.
    ///
    ///       *
    ///       *    If the overdraft limit is supplied it must be numeric
    ///       *
    ///            IF OVERDRI NOT NUMERIC
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'The Overdraft Limit must be numeric ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO OVERDRL
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if we have all the data we expected
    ///       *
    ///            IF CUSTNOL < 1 OR ACCTYPL < 1
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Missing expected data.               ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        let away = literal(-1); // a length that puts the cursor there
        let m = &mut self.s.bnk1cai;
        let mut customer = m.custnoi().to_vec();
        let resp = self.cics.deedit(&mut customer);
        self.cics.unhandled(resp)?;
        m.set_custnoi(&customer);
        // Nor '__________', which DEEDIT leaves none of.
        if length(m.custnol()) == 0 {
            m.set_custnol(&away);
            self.refuse(b"Please enter a 10 digit Customer Number  ");
            return Ok(());
        }
        if !all_digits(&customer) {
            m.set_custnol(&away);
            self.refuse(b"Please enter a numeric Customer number  ");
            return Ok(());
        }
        let typed = m.acctypi();
        let is = |name: &&&str| {
            [' ', '_'].iter().any(|fill| {
                let capitals = format!("{name}{}", fill.to_string().repeat(8 - name.len()));
                typed == capitals.as_bytes() || typed == capitals.to_lowercase().as_bytes()
            })
        };
        let account = TYPES.iter().find(is);
        let Some(account) = account.filter(|_| length(m.acctypl()) > 0) else {
            m.set_acctypl(&away);
            self.refuse(b"Account Type should be ISA,CURRENT,LOAN,SAVING or MORTGAGE");
            return Ok(());
        };
        m.set_acctypi(account.as_bytes());
        self.message(b" ");
        let m = &mut self.s.bnk1cai;
        let at = place(&bnk1cai::SPECS, "INTRTI");
        let typed = rate(m.as_bytes(), at, length(m.intrtl()));
        let why: Option<&[u8]> = match typed {
            Err(Refused::Points) => Some(b"Use one decimal point for interest rate only"),
            Err(Refused::Decimals) => Some(b"Only up to two decimal places are supported"),
            Err(_) => Some(b"Please supply a numeric interest rate"),
            Ok(()) if self.interest() < 0.0 => {
                Some(b"Please supply a zero or positive interest rate")
            }
            Ok(()) if self.interest() > 9999.99 => {
                Some(b"Please supply an interest rate less than 9999.99%")
            }
            Ok(()) => None,
        };
        if let Some(why) = why {
            self.s.bnk1cai.set_intrtl(&away);
            self.refuse(why);
            return Ok(());
        }
        let m = &mut self.s.bnk1cai;
        // OVERDRL without the blanks at the end; only its digits count.
        let blanks = m.overdri().iter().rev().take_while(|&&b| b == b' ').count();
        let kept = length(m.overdrl()) as i64 - blanks as i64;
        m.set_overdrl(&literal(kept));
        let typed = &m.overdri()[..kept.max(0) as usize];
        if !all_digits(typed) {
            m.set_overdrl(&away);
            self.refuse(b"Overdraft Limit must be numeric positive int");
            return Ok(());
        }
        let mut limit = m.overdri().to_vec();
        let resp = self.cics.deedit(&mut limit);
        self.cics.unhandled(resp)?;
        if kept < 1 || limit == *b"        " {
            limit = b"00000000".to_vec();
        }
        m.set_overdri(&limit);
        if !all_digits(&limit) {
            m.set_overdrl(&away);
            self.refuse(b"The Overdraft Limit must be numeric ");
        }
        // It ends with a look at CUSTNOL and ACCTYPL, both above zero here.
        Ok(())
    }

    /// `CRE-ACC-DATA` (`src/base/cobol_src/BNK1CAC.cbl:748-748`).
    ///
    /// ```text
    ///        CRE-ACC-DATA SECTION.
    /// ```
    fn cre_acc_data(&mut self) -> Result<(), Leave> {
        self.cad010()
    }

    /// `CAD010` (`src/base/cobol_src/BNK1CAC.cbl:749-954`).
    ///
    /// ```text
    ///        CAD010.
    ///       *
    ///       *    Set up the fields required by CREACC then link to it
    ///       *
    ///            INITIALIZE SUBPGM-PARMS.
    ///            MOVE 'ACCT' TO SUBPGM-EYECATCHER.
    ///            MOVE 'N' TO SUBPGM-SUCCESS.
    ///
    ///            MOVE CUSTNOI      TO SUBPGM-CUSTNO.
    ///            MOVE ZEROS        TO SUBPGM-SORTCODE.
    ///            MOVE ZEROS        TO SUBPGM-NUMBER.
    ///
    ///            MOVE ACCTYPI      TO SUBPGM-ACC-TYPE.
    ///
    ///            COMPUTE INTRTI-COMP-1 = FUNCTION NUMVAL(INTRTI)
    ///
    ///            MOVE INTRTI-COMP-1 TO SUBPGM-INT-RT.
    ///
    ///            MOVE ZEROS        TO SUBPGM-OPENED.
    ///            MOVE OVERDRI      TO SUBPGM-OVERDR-LIM.
    ///            MOVE ZEROS        TO SUBPGM-LAST-STMT-DT.
    ///            MOVE ZEROS        TO SUBPGM-NEXT-STMT-DT.
    ///            MOVE ZEROS        TO SUBPGM-AVAIL-BAL.
    ///            MOVE ZEROS        TO SUBPGM-ACT-BAL.
    ///            MOVE ' '          TO SUBPGM-FAIL-CODE.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('CREACC')
    ///               COMMAREA(SUBPGM-PARMS)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///               SYNCONRETURN
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CAC - CAD010 - LINK CREACC FAILED    '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                        ':' DELIMITED BY SIZE,
    ///                        WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                        INTO ABND-TIME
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
    ///               STRING 'CAD010 - LINK CREACC FAILED ' DELIMITED BY SIZE,
    ///                        ' EIBRESP=' DELIMITED BY SIZE,
    ///                        ABND-RESPCODE DELIMITED BY SIZE,
    ///                        ' RESP2=' DELIMITED BY SIZE,
    ///                        ABND-RESP2CODE DELIMITED BY SIZE
    ///                        INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                           COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               PERFORM ABEND-THIS-TASK
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if the creation was successful or not
    ///       *
    ///            IF SUBPGM-SUCCESS = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///
    ///               EVALUATE SUBPGM-FAIL-CODE
    ///
    ///                  WHEN '1'
    ///                     MOVE 'The supplied customer number does not exist.'
    ///                        TO  MESSAGEO
    ///
    ///                  WHEN '2'
    ///                     STRING 'The customer data cannot be accessed, '
    ///                        DELIMITED BY SIZE,
    ///                        ' unable to create account.'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '3'
    ///                     STRING 'Account record creation failed.'
    ///                        DELIMITED BY SIZE,
    ///                        ' (unable to ENQ ACCOUNT NC).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '4'
    ///                     STRING 'Account record creation failed,'
    ///                        DELIMITED BY SIZE,
    ///                        ' (unable to increment ACCOUNT NC).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '5'
    ///                     STRING 'Account record creation failed,'
    ///                        DELIMITED BY SIZE,
    ///                        ' (unable to restore ACCOUNT NC).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '6'
    ///                     STRING 'Account record creation failed,'
    ///                        DELIMITED BY SIZE,
    ///                        ' (unable to WRITE to ACCOUNT file).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '7'
    ///                     STRING 'Account record creation failed,'
    ///                        DELIMITED BY SIZE,
    ///                        ' (unable to INSERT into ACCOUNT).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '8'
    ///                     STRING 'Account record creation failed,'
    ///                        DELIMITED BY SIZE,
    ///                        ' (too many accounts).'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN '9'
    ///                     STRING 'Account record creation failed, '
    ///                        DELIMITED BY SIZE,
    ///                        ' unable to count accounts.'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN 'A'
    ///                     STRING 'Account record creation failed, '
    ///                        DELIMITED BY SIZE,
    ///                        ' account type unsupported.'
    ///                        DELIMITED BY SIZE
    ///                     INTO MESSAGEO
    ///
    ///                  WHEN OTHER
    ///                     MOVE 'The account was not created.'
    ///                        TO  MESSAGEO
    ///
    ///               END-EVALUATE
    ///            ELSE
    ///       *
    ///       *       If the account creation was successful then set
    ///       *       the values on the map
    ///       *
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'The Account has been successfully created' TO
    ///                  MESSAGEO
    ///
    ///               MOVE SUBPGM-SORTCODE          TO SRTCDO
    ///               MOVE SUBPGM-NUMBER            TO ACCNOO
    ///               MOVE SUBPGM-OPENED(1:2)       TO OPENDDO
    ///               MOVE SUBPGM-OPENED(3:2)       TO OPENMMO
    ///               MOVE SUBPGM-OPENED(5:4)       TO OPENYYO
    ///               MOVE SUBPGM-NEXT-STMT-DT(1:2) TO NSTMTDDO
    ///               MOVE SUBPGM-NEXT-STMT-DT(3:2) TO NSTMTMMO
    ///               MOVE SUBPGM-NEXT-STMT-DT(5:4) TO NSTMTYYO
    ///               MOVE SUBPGM-LAST-STMT-DT(1:2) TO LSTMDDO
    ///               MOVE SUBPGM-LAST-STMT-DT(3:2) TO LSTMMMO
    ///               MOVE SUBPGM-LAST-STMT-DT(5:4) TO LSTMYYO
    ///               MOVE SUBPGM-AVAIL-BAL         TO AVAILABLE-BALANCE-DISPLAY
    ///               MOVE SUBPGM-ACT-BAL           TO ACTUAL-BALANCE-DISPLAY
    ///               MOVE AVAILABLE-BALANCE-DISPLAY TO AVAILO
    ///               MOVE ACTUAL-BALANCE-DISPLAY   TO ACTBALO
    ///            END-IF.
    ///
    ///
    ///            MOVE SUBPGM-CUSTNO               TO CUSTNOO.
    ///            MOVE SUBPGM-ACC-TYPE             TO ACCTYPO.
    ///            MOVE SUBPGM-INT-RT               TO INTRT-PIC9.
    ///            MOVE INTRT-PIC9                  TO INTRTO.
    ///            MOVE SUBPGM-OVERDR-LIM           TO OVERDRO.
    /// ```
    fn cad010(&mut self) -> Result<(), Leave> {
        let rate = f64::from(self.interest());
        let (m, p) = (&self.s.bnk1cai, &mut self.s.subpgm_parms);
        p.initialize();
        // MOVE ZEROS, which signs them; INITIALIZE does not.
        p.set_subpgm_avail_bal(&literal(0));
        p.set_subpgm_act_bal(&literal(0));
        p.set_subpgm_eyecatcher(b"ACCT");
        p.set_subpgm_success(b"N");
        p.set_subpgm_custno(&digits(m.custnoi(), 10));
        p.set_subpgm_acc_type(m.acctypi());
        p.set_subpgm_int_rt(&money(&Decimal::from_float(rate, 2)));
        p.set_subpgm_overdr_lim(&digits(m.overdri(), 8));
        self.cics.link(b"CREACC", p.as_bytes_mut())?;
        self.check(
            "CAD010 - LINK CREACC FAILED  ",
            "CAD010 - LINK CREACC FAILED",
        )?;
        let p = self.s.subpgm_parms.clone();
        if p.subpgm_success() == b"N" {
            let why: &[u8] = match p.subpgm_fail_code() {
                b"1" => b"The supplied customer number does not exist.",
                b"2" => b"The customer data cannot be accessed,  unable to create account.",
                b"3" => b"Account record creation failed. (unable to ENQ ACCOUNT NC).",
                b"4" => b"Account record creation failed, (unable to increment ACCOUNT NC).",
                b"5" => b"Account record creation failed, (unable to restore ACCOUNT NC).",
                b"6" => b"Account record creation failed, (unable to WRITE to ACCOUNT file).",
                b"7" => b"Account record creation failed, (unable to INSERT into ACCOUNT).",
                b"8" => b"Account record creation failed, (too many accounts).",
                b"9" => b"Account record creation failed,  unable to count accounts.",
                b"A" => b"Account record creation failed,  account type unsupported.",
                _ => b"The account was not created.",
            };
            self.refuse(why);
        } else {
            let (a, b) = (
                &mut self.s.available_balance_display,
                &mut self.s.actual_balance_display,
            );
            a.move_available_balance_display(&mut p.subpgm_avail_bal_stored());
            b.move_actual_balance_display(&mut p.subpgm_act_bal_stored());
            let m = &mut self.s.bnk1cai;
            m.set_srtcdi(&p.subpgm_sortcode_stored().bytes);
            m.set_accnoi(&p.subpgm_number_stored().bytes);
            // Each date is DDMMYYYY.
            let opened = p.subpgm_opened_stored().bytes;
            m.set_openddi(&opened[..2]);
            m.set_openmmi(&opened[2..4]);
            m.set_openyyi(&opened[4..]);
            let next = p.subpgm_next_stmt_dt_stored().bytes;
            m.set_nstmtddi(&next[..2]);
            m.set_nstmtmmi(&next[2..4]);
            m.set_nstmtyyi(&next[4..]);
            let last = p.subpgm_last_stmt_dt_stored().bytes;
            m.set_lstmddi(&last[..2]);
            m.set_lstmmmi(&last[2..4]);
            m.set_lstmyyi(&last[4..]);
            m.set_availi(a.as_bytes());
            m.set_actbali(b.as_bytes());
            self.message(b"The Account has been successfully created");
        }
        self.s
            .intrt_pic9
            .move_intrt_pic9(&mut p.subpgm_int_rt_stored());
        let m = &mut self.s.bnk1cai;
        m.set_custnoi(&p.subpgm_custno_stored().bytes);
        m.set_acctypi(p.subpgm_acc_type());
        m.set_intrti(self.s.intrt_pic9.as_bytes());
        m.set_overdri(&p.subpgm_overdr_lim_stored().bytes);
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1CAC.cbl:960-960`).
    ///
    /// ```text
    ///         SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1CAC.cbl:961-1189`).
    ///
    /// ```text
    ///         SM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1CA')
    ///                  MAPSET('BNK1CAM')
    ///                  FROM(BNK1CAO)
    ///                  ERASE
    ///                  CURSOR
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1CAC - SM010 - SEND MAP ERASE FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///                  STRING 'SM010 -SEND MAP ERASE FAIL' DELIMITED BY SIZE,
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
    ///               EXEC CICS SEND MAP('BNK1CA')
    ///                  MAPSET('BNK1CAM')
    ///                  FROM(BNK1CAO)
    ///                  DATAONLY
    ///                  CURSOR
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1CAC - SM010 - SEND MAP DATAONLY FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///                         ':' DELIMITED BY SIZE,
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY Fail'
    ///                       DELIMITED BY SIZE,
    ///                       ' EIBRESP=' DELIMITED BY SIZE,
    ///                       ABND-RESPCODE DELIMITED BY SIZE,
    ///                       ' RESP2=' DELIMITED BY SIZE,
    ///                       ABND-RESP2CODE DELIMITED BY SIZE
    ///                       INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///               GO TO SM999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If we have elected to send the map and a beep
    ///       *
    ///            IF SEND-DATAONLY-ALARM
    ///               EXEC CICS SEND MAP('BNK1CA')
    ///                  MAPSET('BNK1CAM')
    ///                  FROM(BNK1CAO)
    ///                  DATAONLY
    ///                  ALARM
    ///                  CURSOR
    ///                  FREEKB
    ///                  RESP(WS-CICS-RESP)
    ///                  RESP2(WS-CICS-RESP2)
    ///               END-EXEC
    ///
    ///               IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1CAC - SM010 - SEND MAP DATAONLY ALARM FAIL '
    ///                     TO WS-CICS-FAIL-MSG
    ///                  MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///                  MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///                         ':' DELIMITED BY SIZE,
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY ALARM fail'
    ///                       DELIMITED BY SIZE,
    ///                       ' EIBRESP=' DELIMITED BY SIZE,
    ///                       ABND-RESPCODE DELIMITED BY SIZE,
    ///                       ' RESP2=' DELIMITED BY SIZE,
    ///                       ABND-RESP2CODE DELIMITED BY SIZE
    ///                       INTO ABND-FREEFORM
    ///                  END-STRING
    ///
    ///                  EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///                  END-EXEC
    ///
    ///                  PERFORM ABEND-THIS-TASK
    ///               END-IF
    ///
    ///            END-IF.
    /// ```
    fn sm010(&mut self) -> Result<(), Leave> {
        let erase = self.s.flags.send_flag() == b"1";
        SCREEN.send(self.cics, self.s.bnk1cai.as_bytes(), erase);
        if erase {
            self.check("SM010 -SEND MAP ERASE FAIL ", "SM010 - SEND MAP ERASE FAIL")
        } else {
            self.check(
                "SM010 - SEND MAP DATAONLY ALARM fail ",
                "SM010 - SEND MAP DATAONLY ALARM FAIL",
            )
        }
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1CAC.cbl:1195-1195`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1CAC.cbl:1196-1266`).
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
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1CAC - STM010 - SEND TEXT FAIL'
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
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
    ///               STRING 'STM010 - SEND TEXT FAIL'
    ///                    DELIMITED BY SIZE,
    ///                    ' EIBRESP=' DELIMITED BY SIZE,
    ///                    ABND-RESPCODE DELIMITED BY SIZE,
    ///                    ' RESP2=' DELIMITED BY SIZE,
    ///                    ABND-RESP2CODE DELIMITED BY SIZE
    ///                    INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                            COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               PERFORM ABEND-THIS-TASK
    ///
    ///            END-IF.
    /// ```
    fn stm010(&mut self) -> Result<(), Leave> {
        farewell(self.cics);
        self.check("STM010 - SEND TEXT FAIL ", "STM010 - SEND TEXT FAIL")
    }
}
