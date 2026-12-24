//! BNK1TFN, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1TFN.cbl`.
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
    all_digits, amount, cleared, ended, farewell, length, money, next, place, Refused, Screen,
};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Decimal;
use cobol_record::runtime::{digits, literal};
use generated::records::bnk1tfi;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1TF",
    mapset: b"BNK1TFM",
    cursor: false,
};

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
    /// WS-AMOUNT-AS-FLOAT, COMP-2.
    amount: f64,
}

/// Run BNK1TFN in a task: what the region calls.
pub fn run(cics: &mut Cics, _commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
        amount: 0.0,
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1TFN.cbl:173`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// After a command with RESP: go on, or say what failed and abend.
    fn check(&mut self, at: &str, what: &str) -> Result<(), Leave> {
        let text = format!("{at} - {what} FAIL. ");
        let message = format!("BNK1TFN - {at} - {what} FAIL");
        cbsa::check(self.cics, "BNK1TFN", &text, &message)
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1tfi.set_messagei(text);
    }

    /// A message, and `MOVE 'N' TO VALID-DATA-SW`.
    fn refuse(&mut self, text: &[u8]) {
        self.message(text);
        self.s.switches.set_valid_data_sw(b"N");
    }

    /// The accounts XFRFUN was given, as it left them, and the balances.
    fn show(&mut self) {
        let p = &self.s.subpgm_parms;
        let m = &mut self.s.bnk1tfi;
        m.set_faccno2i(&p.subpgm_faccno_stored().bytes);
        m.set_fsortci(&p.subpgm_fscode_stored().bytes);
        m.set_taccno2i(&p.subpgm_taccno_stored().bytes);
        m.set_tsortci(&p.subpgm_tscode_stored().bytes);
        m.set_factbali(self.s.from_actual_balance_display.as_bytes());
        m.set_favbali(self.s.from_available_balance_display.as_bytes());
        m.set_tactbali(self.s.to_actual_balance_display.as_bytes());
        m.set_tavbali(self.s.to_available_balance_display.as_bytes());
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1TFN.cbl:174-174`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1TFN.cbl:175-313`).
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
    ///                  MOVE LOW-VALUE TO BNK1TFO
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
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE LOW-VALUES TO BNK1TFO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///       *           MOVE 10 TO CUSTNOL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *     Now RETURN
    ///       *
    ///             EXEC CICS
    ///                RETURN TRANSID('OTFN')
    ///                COMMAREA(WS-COMMAREA)
    ///                LENGTH(29)
    ///                RESP(WS-CICS-RESP)
    ///                RESP2(WS-CICS-RESP2)
    ///             END-EXEC.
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
    ///               STRING 'A010 - RETURN TRANSID(OCCS) FAIL.'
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
    ///               MOVE 'BNK1TFN - A010 - RETURN TRANSID(OCCS) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.s.bnk1tfi.as_bytes_mut().fill(0);
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.send_map()?;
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
                    self.s.bnk1tfi.as_bytes_mut().fill(0);
                    self.message(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
        }
        // LENGTH(29), one more than WS-COMMAREA has.
        next(self.cics, b"OTFN", self.s.ws_commarea.as_bytes(), false)?;
        // It says OCCS, another screen's transaction.
        self.check("A010", "RETURN TRANSID(OCCS)")
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1TFN.cbl:319-319`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1TFN.cbl:320-345`).
    ///
    /// ```text
    ///        PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///
    ///            PERFORM RECEIVE-MAP.
    ///
    ///       *
    ///       *    Validate the received data
    ///       *
    ///            PERFORM EDIT-DATA.
    ///
    ///       *
    ///       *    If the data passes validation go on to
    ///       *    get an account
    ///       *
    ///            IF VALID-DATA
    ///               PERFORM GET-ACC-DATA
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
            self.get_acc_data()?;
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1TFN.cbl:351-351`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1TFN.cbl:352-422`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1TF')
    ///               MAPSET('BNK1TFM')
    ///               INTO(BNK1TFI)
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
    ///               STRING 'RM010 - RECEIVE MAP FAIL.'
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
    ///               MOVE 'BNK1TFN - RM010 - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        let into = self.s.bnk1tfi.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        self.check("RM010", "RECEIVE MAP")
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1TFN.cbl:428-428`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1TFN.cbl:429-472`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            EXEC CICS BIF DEEDIT
    ///               FIELD(FACCNOI)
    ///            END-EXEC.
    ///
    ///            IF FACCNOI NOT NUMERIC
    ///               MOVE 'Please enter a FROM account no  ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            EXEC CICS BIF DEEDIT
    ///               FIELD(TACCNOI)
    ///            END-EXEC.
    ///
    ///            IF TACCNOI NOT NUMERIC
    ///               MOVE 'Please enter a TO account no    ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF FACCNOI = TACCNOI
    ///               MOVE 'The FROM & TO account should be different ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///            IF FACCNOI = '00000000' OR TACCNOI = '00000000'
    ///               MOVE 'Account no 00000000 is not valid          ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO ED999
    ///            END-IF.
    ///
    ///       *
    ///       *    Validate the Amount entered
    ///       *
    ///            PERFORM VALIDATE-AMOUNT.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.bnk1tfi;
        let mut from = m.faccnoi().to_vec();
        let resp = self.cics.deedit(&mut from);
        self.cics.unhandled(resp)?;
        m.set_faccnoi(&from);
        if !all_digits(&from) {
            self.refuse(b"Please enter a FROM account no  ");
            return Ok(());
        }
        let mut to = m.taccnoi().to_vec();
        let resp = self.cics.deedit(&mut to);
        self.cics.unhandled(resp)?;
        m.set_taccnoi(&to);
        if !all_digits(&to) {
            self.refuse(b"Please enter a TO account no    ");
        } else if from == to {
            self.refuse(b"The FROM & TO account should be different ");
        } else if from == *b"00000000" || to == *b"00000000" {
            self.refuse(b"Account no 00000000 is not valid          ");
        } else {
            self.validate_amount()?;
        }
        Ok(())
    }

    /// `GET-ACC-DATA` (`src/base/cobol_src/BNK1TFN.cbl:478-478`).
    ///
    /// ```text
    ///        GET-ACC-DATA SECTION.
    /// ```
    fn get_acc_data(&mut self) -> Result<(), Leave> {
        self.gcd010()
    }

    /// `GCD010` (`src/base/cobol_src/BNK1TFN.cbl:479-656`).
    ///
    /// ```text
    ///        GCD010.
    ///       *
    ///       *    Set up the fields required by XFRFUN then link to it to
    ///       *    get account information and perform the transfer, then
    ///       *    check what gets returned.
    ///       *
    ///            INITIALIZE SUBPGM-PARMS.
    ///
    ///            MOVE FACCNOI TO  SUBPGM-FACCNO.
    ///            MOVE TACCNOI TO  SUBPGM-TACCNO.
    ///            MOVE 'N'     TO  SUBPGM-SUCCESS.
    ///
    ///       *
    ///       * Provide the correct Amount
    ///       *
    ///            MOVE WS-AMOUNT-AS-FLOAT TO SUBPGM-AMT.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('XFRFUN')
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
    ///               STRING 'GCD010 - LINK XFRFUN FAIL.'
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
    ///               MOVE 'BNK1TFN - GCD010 - LINK XFRFUN  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Map the returned data to the screen output fields
    ///       *
    ///            MOVE SUBPGM-FACCNO    TO FACCNO2O
    ///            MOVE SUBPGM-FSCODE    TO FSORTCO
    ///            MOVE SUBPGM-TACCNO    TO TACCNO2O
    ///            MOVE SUBPGM-TSCODE    TO TSORTCO
    ///            MOVE ZERO             TO FROM-ACTUAL-BALANCE-DISPLAY
    ///            MOVE ZERO             TO FROM-AVAILABLE-BALANCE-DISPLAY
    ///            MOVE ZERO             TO TO-ACTUAL-BALANCE-DISPLAY
    ///            MOVE ZERO             TO TO-AVAILABLE-BALANCE-DISPLAY
    ///            MOVE FROM-ACTUAL-BALANCE-DISPLAY TO FACTBALO
    ///            MOVE FROM-AVAILABLE-BALANCE-DISPLAY TO FAVBALO
    ///            MOVE TO-ACTUAL-BALANCE-DISPLAY    TO TACTBALO
    ///            MOVE TO-AVAILABLE-BALANCE-DISPLAY TO TAVBALO
    ///
    ///       *
    ///       *    If an error was flagged by XFRFUN then set up an appropriate
    ///       *    error message.
    ///            IF SUBPGM-SUCCESS = 'N'
    ///
    ///               MOVE 'N' TO VALID-DATA-SW
    ///
    ///               EVALUATE SUBPGM-FAIL-CODE
    ///                  WHEN '1'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry the FROM ACCOUNT no was not found'
    ///                            '. Transfer not applied. '
    ///                            DELIMITED BY SIZE
    ///                            INTO MESSAGEO
    ///                     GO TO GCD999
    ///
    ///                  WHEN '2'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry the TO ACCOUNT no was not found'
    ///                            '. Transfer not applied. '
    ///                            DELIMITED BY SIZE
    ///                            INTO MESSAGEO
    ///                     GO TO GCD999
    ///
    ///                  WHEN '3'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but the transfer could not be applied'
    ///                            ' due to an unexpected error.'
    ///                            DELIMITED BY SIZE
    ///                            INTO MESSAGEO
    ///
    ///                  WHEN '4'
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Please supply an amount greater than zero.'
    ///                            DELIMITED BY SIZE
    ///                            INTO MESSAGEO
    ///                     GO TO GCD999
    ///
    ///                  WHEN OTHER
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING 'Sorry but the transfer could not be applied'
    ///                            ' due to an error.'
    ///                            DELIMITED BY SIZE
    ///                            INTO MESSAGEO
    ///                     GO TO GCD999
    ///
    ///               END-EVALUATE
    ///
    ///            END-IF.
    ///
    ///            IF SUBPGM-SUCCESS NOT = 'Y'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry but the transfer could not be applied'
    ///                      ' unable to determine success.'
    ///                      DELIMITED BY SIZE
    ///                      INTO MESSAGEO
    ///               GO TO GCD999
    ///            ELSE
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Transfer successfully applied.             ' TO
    ///                  MESSAGEO
    ///            END-IF.
    ///
    ///       *
    ///       *    Map the remaining fields
    ///       *
    ///            MOVE SUBPGM-FACCNO    TO FACCNO2O.
    ///            MOVE SUBPGM-FSCODE    TO FSORTCO.
    ///            MOVE SUBPGM-TACCNO    TO TACCNO2O.
    ///            MOVE SUBPGM-TSCODE    TO TSORTCO.
    ///            MOVE SUBPGM-FACTBAL   TO FROM-ACTUAL-BALANCE-DISPLAY.
    ///            MOVE SUBPGM-FAVBAL    TO FROM-AVAILABLE-BALANCE-DISPLAY.
    ///            MOVE SUBPGM-TACTBAL   TO TO-ACTUAL-BALANCE-DISPLAY.
    ///            MOVE SUBPGM-TAVBAL    TO TO-AVAILABLE-BALANCE-DISPLAY.
    ///            MOVE FROM-ACTUAL-BALANCE-DISPLAY TO FACTBALO.
    ///            MOVE FROM-AVAILABLE-BALANCE-DISPLAY TO FAVBALO.
    ///            MOVE TO-ACTUAL-BALANCE-DISPLAY    TO TACTBALO.
    ///            MOVE TO-AVAILABLE-BALANCE-DISPLAY TO TAVBALO.
    /// ```
    fn gcd010(&mut self) -> Result<(), Leave> {
        let (m, p) = (&self.s.bnk1tfi, &mut self.s.subpgm_parms);
        p.initialize();
        p.set_subpgm_faccno(&digits(m.faccnoi(), 8));
        p.set_subpgm_taccno(&digits(m.taccnoi(), 8));
        p.set_subpgm_success(b"N");
        p.set_subpgm_amt(&money(&Decimal::from_float(self.amount, 2)));
        self.cics.link(b"XFRFUN", p.as_bytes_mut())?;
        cbsa::check(
            self.cics,
            "BNK1TFN",
            "GCD010 - LINK XFRFUN FAIL. ",
            "BNK1TFN - GCD010 - LINK XFRFUN  FAIL",
        )?;
        let zero = literal(0);
        let s = &mut self.s;
        s.from_actual_balance_display
            .edit_from_actual_balance_display(&zero);
        s.from_available_balance_display
            .edit_from_available_balance_display(&zero);
        s.to_actual_balance_display
            .edit_to_actual_balance_display(&zero);
        s.to_available_balance_display
            .edit_to_available_balance_display(&zero);
        self.show();
        let p = &self.s.subpgm_parms;
        if p.subpgm_success() == b"N" {
            let why: &[u8] = match p.subpgm_fail_code() {
                b"1" => b"Sorry the FROM ACCOUNT no was not found. Transfer not applied. ",
                b"2" => b"Sorry the TO ACCOUNT no was not found. Transfer not applied. ",
                // An unexpected error, it was to say; without a GO TO, the
                // next message is put over that one.
                b"3" => b"Sorry but the transfer could not be applied unable to determine success.",
                b"4" => b"Please supply an amount greater than zero.",
                _ => b"Sorry but the transfer could not be applied due to an error.",
            };
            self.refuse(why);
            return Ok(());
        }
        if p.subpgm_success() != b"Y" {
            self.message(
                b"Sorry but the transfer could not be applied unable to determine success.",
            );
            return Ok(());
        }
        let (p, s) = (self.s.subpgm_parms.clone(), &mut self.s);
        s.from_actual_balance_display
            .move_from_actual_balance_display(&mut p.subpgm_factbal_stored());
        s.from_available_balance_display
            .move_from_available_balance_display(&mut p.subpgm_favbal_stored());
        s.to_actual_balance_display
            .move_to_actual_balance_display(&mut p.subpgm_tactbal_stored());
        s.to_available_balance_display
            .move_to_available_balance_display(&mut p.subpgm_tavbal_stored());
        self.show();
        self.message(b"Transfer successfully applied.");
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1TFN.cbl:662-662`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1TFN.cbl:663-891`).
    ///
    /// ```text
    ///        SM010.
    ///       *
    ///       *    Send/show the MAP
    ///       *
    ///
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1TF')
    ///                  MAPSET('BNK1TFM')
    ///                  FROM(BNK1TFO)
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
    ///                  STRING 'SM010 - SEND MAP ERASE FAIL.'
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
    ///                  MOVE 'BNK1TFN - SM010 - SEND MAP ERASE FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1TF')
    ///                  MAPSET('BNK1TFM')
    ///                  FROM(BNK1TFO)
    ///                  DATAONLY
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY FAIL.'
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
    ///                  MOVE 'BNK1TFN - SM010 - SEND MAP DATAONLY FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1TF')
    ///                  MAPSET('BNK1TFM')
    ///                  FROM(BNK1TFO)
    ///                  DATAONLY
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
    ///                  STRING 'SM010 - SEND MAP DATAONLY ALARM FAIL.'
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
    ///                  MOVE 'BNK1TFN - SM010 - SEND MAP DATAONLY ALARM FAIL '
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
        SCREEN.send(self.cics, self.s.bnk1tfi.as_bytes(), erase);
        let how = if erase { "ERASE" } else { "DATAONLY ALARM" };
        self.check("SM010", &format!("SEND MAP {how}"))
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1TFN.cbl:897-897`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1TFN.cbl:898-967`).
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
    ///               MOVE 'BNK1TFN - STM010 - SEND TEXT FAIL'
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

    /// `VALIDATE-AMOUNT` (`src/base/cobol_src/BNK1TFN.cbl:988-988`).
    ///
    /// ```text
    ///        VALIDATE-AMOUNT SECTION.
    /// ```
    fn validate_amount(&mut self) -> Result<(), Leave> {
        self.va010()
    }

    /// `VA010` (`src/base/cobol_src/BNK1TFN.cbl:989-1204`).
    ///
    /// ```text
    ///        VA010.
    ///       *
    ///       *    Validate the amount entered.
    ///       *    Is it greater than 0?
    ///       *
    ///            IF AMTL = ZERO
    ///               MOVE 'The Amount entered must be numeric.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO AMTL
    ///               GO TO VA999
    ///            END-IF
    ///
    ///            IF AMTI(1:AMTL) IS NUMERIC
    ///       *
    ///       *       Is it a positive amount?
    ///       *
    ///               COMPUTE WS-AMOUNT-AS-FLOAT =
    ///                  FUNCTION NUMVAL(AMTI(1:AMTL))
    ///
    ///               IF WS-AMOUNT-AS-FLOAT <= 0
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Please supply a positive amount.'
    ///                     DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO AMTL
    ///                  GO TO VA999
    ///               END-IF
    ///               MOVE 'Y' TO VALID-DATA-SW
    ///               GO TO VA999
    ///            END-IF.
    ///
    ///            MOVE ZERO TO WS-NUM-COUNT-TOTAL.
    ///            INSPECT AMTI(1:AMTL) TALLYING WS-NUM-COUNT-TOTAL
    ///               FOR LEADING SPACES.
    ///
    ///       *
    ///       *    Check if it is numeric
    ///       *
    ///            IF WS-NUM-COUNT-TOTAL = AMTL
    ///               MOVE 'The Amount entered must be numeric.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO AMTL
    ///               GO TO VA999
    ///            END-IF.
    ///
    ///            COMPUTE WS-AMOUNT-UNSTR-L = AMTL - WS-NUM-COUNT-TOTAL.
    ///
    ///       D    DISPLAY 'There are ' ws-num-count-total ' leading spaces'
    ///            IF WS-NUM-COUNT-TOTAL = ZERO
    ///               MOVE SPACES TO WS-AMOUNT-UNSTR
    ///               UNSTRING AMTI(1:AMTL)
    ///                  INTO WS-AMOUNT-UNSTR
    ///            ELSE
    ///               MOVE SPACES TO WS-AMOUNT-UNSTR
    ///               ADD 1 TO WS-NUM-COUNT-TOTAL GIVING WS-NUM-COUNT-TOTAL
    ///               UNSTRING AMTI(WS-NUM-COUNT-TOTAL:AMTL)
    ///                  INTO WS-AMOUNT-UNSTR
    ///            END-IF.
    ///
    ///            MOVE ZERO TO WS-NUM-COUNT-TOTAL.
    ///
    ///            MOVE FUNCTION REVERSE(WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L))
    ///               TO WS-AMOUNT-UNSTR-REVERSE.
    ///
    ///            INSPECT WS-AMOUNT-UNSTR-REVERSE
    ///               TALLYING WS-NUM-COUNT-TOTAL
    ///               FOR LEADING SPACES.
    ///
    ///            SUBTRACT WS-NUM-COUNT-TOTAL FROM WS-AMOUNT-UNSTR-L
    ///               GIVING WS-AMOUNT-UNSTR-L.
    ///
    ///            MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-SPACE
    ///                         WS-NUM-COUNT-MINUS.
    ///
    ///            INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)
    ///               TALLYING
    ///               WS-NUM-COUNT-TOTAL FOR ALL '0'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '1'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '2'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '3'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '4'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '5'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '6'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '7'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '8'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '9'
    ///               WS-NUM-COUNT-TOTAL FOR ALL '.'
    ///               WS-NUM-COUNT-SPACE FOR ALL ' '
    ///               WS-NUM-COUNT-MINUS FOR ALL '-'.
    ///
    ///       *
    ///       *    We no longer support transferring negative amounts. Any -
    ///       *    sign is a deal breaker!
    ///       *
    ///            IF WS-NUM-COUNT-MINUS > 0
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a positive amount.'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO AMTL
    ///               GO TO VA999
    ///            END-IF.
    ///
    ///       *
    ///       *    The idea here is that if there is a decimal point,
    ///       *    the field is not numeric. But if it is 1.1 then it is valid.
    ///       *    So first of all we check to see that only the above chars are
    ///       *    OK.
    ///       *    We DO NOT tolerate embedded spaces too.
    ///       *
    ///            IF WS-NUM-COUNT-SPACE > 0
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING
    ///                  'Please supply a numeric amount without embedded'
    ///                  DELIMITED BY SIZE,
    ///                  '  spaces.' DELIMITED BY SIZE
    ///                INTO MESSAGEO
    ///                MOVE 'N' TO VALID-DATA-SW
    ///                MOVE -1 TO AMTL
    ///                GO TO VA999
    ///            END-IF.
    ///
    ///            IF WS-NUM-COUNT-TOTAL < WS-AMOUNT-UNSTR-L
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a numeric amount.'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO AMTL
    ///               GO TO VA999
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to make sure we only have 0 to 1 decimal points
    ///       *
    ///            MOVE ZERO TO WS-NUM-COUNT-POINT.
    ///            INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)
    ///               TALLYING
    ///               WS-NUM-COUNT-POINT FOR ALL '.'.
    ///
    ///            IF WS-NUM-COUNT-POINT > 1
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Use one decimal point for amount only.'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO AMTL
    ///               GO TO VA999
    ///            END-IF.
    ///       *
    ///       *    Check to see if we have too many decimals!
    ///       *
    ///            IF WS-NUM-COUNT-POINT = 1
    ///               MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///               INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)
    ///                  TALLYING
    ///                  WS-NUM-COUNT-TOTAL FOR CHARACTERS AFTER '.'
    ///
    ///               IF WS-NUM-COUNT-TOTAL > 2
    ///       D          DISPLAY 'WS-NUM-COUNT-TOTAL IS ' WS-NUM-COUNT-TOTAL
    ///                  MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-POINT
    ///                  INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)
    ///                     TALLYING WS-NUM-COUNT-POINT
    ///                     FOR CHARACTERS BEFORE '.'
    ///
    ///                  ADD 2 TO WS-NUM-COUNT-POINT GIVING WS-NUM-COUNT-POINT
    ///                  INSPECT WS-AMOUNT-UNSTR
    ///                     (WS-NUM-COUNT-POINT:WS-AMOUNT-UNSTR-L)
    ///                     TALLYING
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '0'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '1'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '2'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '3'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '4'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '5'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '6'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '7'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '8'
    ///                     WS-NUM-COUNT-TOTAL FOR ALL '9'
    ///                     AFTER '.'
    ///
    ///                  IF WS-NUM-COUNT-TOTAL > 2
    ///       *
    ///       *             More than two of them are numeric
    ///       *
    ///                     MOVE SPACES TO MESSAGEO
    ///                     STRING
    ///                        'Only up to two decimal places are supported.'
    ///                        DELIMITED BY SIZE,
    ///                     INTO MESSAGEO
    ///                     MOVE 'N' TO VALID-DATA-SW
    ///                     MOVE -1 TO AMTL
    ///                     GO TO VA999
    ///                  END-IF
    ///               END-IF
    ///            END-IF.
    ///
    ///            COMPUTE WS-AMOUNT-AS-FLOAT =
    ///               FUNCTION NUMVAL(WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)).
    ///
    ///            IF WS-AMOUNT-AS-FLOAT = ZERO
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a non-zero amount.'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO AMTL
    ///                  GO TO VA999
    ///            END-IF.
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///            MOVE 'Y' TO VALID-DATA-SW.
    /// ```
    fn va010(&mut self) -> Result<(), Leave> {
        let m = &self.s.bnk1tfi;
        let at = place(&bnk1tfi::SPECS, "AMTI");
        let why: &[u8] = match amount(m.as_bytes(), at, length(m.amtl()), true) {
            Ok(amount) => {
                self.amount = amount;
                self.message(b" ");
                self.s.switches.set_valid_data_sw(b"Y");
                return Ok(());
            }
            Err(Refused::NotNumeric) => b"The Amount entered must be numeric.",
            Err(Refused::Negative) => b"Please supply a positive amount.",
            Err(Refused::Spaces) => b"Please supply a numeric amount without embedded  spaces.",
            Err(Refused::Characters) => b"Please supply a numeric amount.",
            Err(Refused::Points) => b"Use one decimal point for amount only.",
            Err(Refused::Decimals) => b"Only up to two decimal places are supported.",
            Err(Refused::Zero) => b"Please supply a non-zero amount.",
        };
        self.refuse(why);
        self.s.bnk1tfi.set_amtl(&literal(-1));
        Ok(())
    }
}
