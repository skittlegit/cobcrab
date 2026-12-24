//! BNK1DAC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1DAC.cbl`.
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
use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Store;
use cobol_record::functions::numval;
use cobol_record::runtime::{digits, literal};
use generated::records::bnk1dao::Bnk1dao;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1DA",
    mapset: b"BNK1DAM",
    cursor: false,
};

const NOT_FOUND: &[u8] = b"Sorry, but that account number was not found.";

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run BNK1DAC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1DAC.cbl:187`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// After a command with RESP: go on, or write down what failed and
    /// abend. This program does not DISPLAY its WS-FAIL-INFO.
    fn check(&mut self, at: &str) -> Result<(), Leave> {
        if self.cics.eib.resp() == resp::NORMAL {
            return Ok(());
        }
        cbsa::write_down(self.cics, at)?;
        Err(self.cics.abend(b"HBNK").into())
    }

    /// `MOVE LOW-VALUES TO BNK1DAO` and the cursor to the account.
    fn new_map(&mut self) {
        self.s.bnk1dai.as_bytes_mut().fill(0);
        self.s.bnk1dai.set_accnol(&literal(-1));
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1dai.set_messagei(text);
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Bnk1dao)) {
        let mut view = self.s.bnk1dao();
        change(&mut view);
        self.s.set_bnk1dao(&view);
    }

    /// `MOVE SPACES` to what the map shows of an account; the numbers of it
    /// to zero.
    fn no_account(&mut self) {
        let zero = literal(0);
        let (a, b) = (
            &mut self.s.available_balance_display,
            &mut self.s.actual_balance_display,
        );
        a.edit_available_balance_display(&zero);
        b.edit_actual_balance_display(&zero);
        let none = a.as_bytes().to_vec();
        self.out(|o| {
            o.set_sortco(b" ");
            o.set_custnoo(b" ");
            o.set_accno2o(b" ");
            o.set_actypeo(b" ");
            o.edit_intrto(&zero);
            o.set_openddo(b" ");
            o.set_openmmo(b" ");
            o.set_openyyo(b" ");
            o.set_overdro(b" ");
            o.set_lstmtddo(b" ");
            o.set_lstmtmmo(b" ");
            o.set_lstmtyyo(b" ");
            o.set_nstmtddo(b" ");
            o.set_nstmtmmo(b" ");
            o.set_nstmtyyo(b" ");
            o.set_avbalo(&none);
            o.set_actbalo(&none);
        });
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1DAC.cbl:188-188`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1DAC.cbl:189-360`).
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
    ///                  MOVE LOW-VALUE TO BNK1DAO
    ///                  MOVE -1 TO ACCNOL
    ///                  SET SEND-ERASE TO TRUE
    ///                  INITIALIZE WS-COMM-AREA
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
    ///       *       When Pf5 is pressed, process the map
    ///       *
    ///               WHEN EIBAID = DFHPF5
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When Pf12 is pressed, send a termination
    ///       *       message.
    ///       *
    ///               WHEN EIBAID = DFHPF12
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
    ///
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
    ///                  MOVE LOW-VALUES TO BNK1DAO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  MOVE -1 TO ACCNOL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *    Provided that we have been around this way before (i.e. it is
    ///       *    NOT the first time through, put the data returned from the
    ///       *    sub program into the area that we use as the COMMAREA on the
    ///       *    RETURN.
    ///       *
    ///            IF EIBCALEN NOT = ZERO
    ///               IF INQACC-EYE = 'ACCT'
    ///                  MOVE INQACC-EYE          TO WS-COMM-EYE
    ///                  MOVE INQACC-CUSTNO       TO WS-COMM-CUSTNO
    ///                  MOVE INQACC-SCODE        TO WS-COMM-SCODE
    ///                  MOVE INQACC-ACCNO        TO WS-COMM-ACCNO
    ///                  MOVE INQACC-ACC-TYPE     TO WS-COMM-ACC-TYPE
    ///                  MOVE INQACC-INT-RATE     TO WS-COMM-INT-RATE
    ///                  MOVE INQACC-OPENED       TO WS-COMM-OPENED
    ///                  MOVE INQACC-OVERDRAFT    TO WS-COMM-OVERDRAFT
    ///                  MOVE INQACC-LAST-STMT-DT TO WS-COMM-LAST-STMT-DT
    ///                  MOVE INQACC-NEXT-STMT-DT TO WS-COMM-NEXT-STMT-DT
    ///                  MOVE INQACC-AVAIL-BAL    TO WS-COMM-AVAIL-BAL
    ///                  MOVE INQACC-ACTUAL-BAL   TO WS-COMM-ACTUAL-BAL
    ///                  MOVE INQACC-SUCCESS      TO WS-COMM-SUCCESS
    ///               ELSE
    ///                  INITIALIZE WS-COMM-AREA
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///            EXEC CICS
    ///               RETURN TRANSID('ODAC')
    ///               COMMAREA(WS-COMM-AREA)
    ///               LENGTH(102)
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
    ///               STRING 'A010 - RETURN TRANSID(ODAC) FAIL.'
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
    ///               MOVE 'BNK1DAC - A010 - RETURN TRANSID(ODAC) FAIL' TO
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
            self.s.ws_comm_area.initialize();
            self.send_map()?;
        } else {
            match self.cics.eib.key() {
                "PA1" | "PA2" | "PA3" => {}
                "PF3" => next(self.cics, b"OMEN", b"", true)?,
                "ENTER" | "PF5" => self.process_map()?,
                "PF12" => {
                    self.send_termination_msg()?;
                    ended(self.cics)?;
                }
                "CLEAR" => cleared(self.cics)?,
                _ => {
                    self.new_map();
                    self.message(b"Invalid key pressed.");
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
            let (i, w) = (&self.s.inqacc_commarea, &mut self.s.ws_comm_area);
            if i.inqacc_eye() == b"ACCT" {
                w.set_ws_comm_eye(i.inqacc_eye());
                w.set_ws_comm_custno(&i.inqacc_custno_stored().bytes);
                w.set_ws_comm_scode(&i.inqacc_scode_stored().bytes);
                w.move_ws_comm_accno(&mut i.inqacc_accno_stored());
                w.set_ws_comm_acc_type(i.inqacc_acc_type());
                w.move_ws_comm_int_rate(&mut i.inqacc_int_rate_stored());
                w.move_ws_comm_opened(&mut i.inqacc_opened_stored());
                w.move_ws_comm_overdraft(&mut i.inqacc_overdraft_stored());
                w.move_ws_comm_last_stmt_dt(&mut i.inqacc_last_stmt_dt_stored());
                w.move_ws_comm_next_stmt_dt(&mut i.inqacc_next_stmt_dt_stored());
                w.move_ws_comm_avail_bal(&mut i.inqacc_avail_bal_stored());
                w.move_ws_comm_actual_bal(&mut i.inqacc_actual_bal_stored());
                w.set_ws_comm_success(i.inqacc_success());
            } else {
                w.initialize();
            }
        }
        next(self.cics, b"ODAC", self.s.ws_comm_area.as_bytes(), false)?;
        self.check("A010 - RETURN TRANSID(ODAC) FAIL.")
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1DAC.cbl:366-366`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1DAC.cbl:367-415`).
    ///
    /// ```text
    ///        PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///            PERFORM RECEIVE-MAP.
    ///
    ///       *
    ///       *    If enter is pressed validate the data
    ///       *
    ///            IF EIBAID = DFHENTER
    ///       *
    ///       *       Validate the received data
    ///       *
    ///               PERFORM EDIT-DATA
    ///
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       retrieve account information.
    ///       *
    ///               IF VALID-DATA
    ///                  PERFORM GET-ACC-DATA
    ///               ELSE
    ///                  INITIALIZE PARMS-SUBPGM
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If pF5 (delete) is pressed validate the data
    ///       *
    ///
    ///            IF EIBAID = DFHPF5
    ///               PERFORM VALIDATE-DATA
    ///
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       delete the account.
    ///       *
    ///               IF VALID-DATA
    ///                  PERFORM DEL-ACC-DATA
    ///               END-IF
    ///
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
        if self.cics.eib.key() == "ENTER" {
            self.edit_data()?;
            if self.s.switches.valid_data_sw() == b"Y" {
                self.get_acc_data()?;
            } else {
                self.s.parms_subpgm.initialize();
            }
        }
        if self.cics.eib.key() == "PF5" {
            self.validate_data()?;
            if self.s.switches.valid_data_sw() == b"Y" {
                self.del_acc_data()?;
            }
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1DAC.cbl:421-421`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1DAC.cbl:422-492`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1DA')
    ///               MAPSET('BNK1DAM')
    ///               INTO(BNK1DAI)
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
    ///               MOVE 'BNK1DAC - RM010 - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        let into = self.s.bnk1dai.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        self.check("RM010 - RECEIVE MAP FAIL.")
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1DAC.cbl:498-498`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1DAC.cbl:499-519`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            IF ACCNOI = LOW-VALUES
    ///            OR ACCNOL = 0
    ///              MOVE 'Please enter an account number.' TO
    ///                  MESSAGEO
    ///              MOVE 'N' TO VALID-DATA-SW
    ///              GO TO ED999
    ///            END-IF
    ///
    ///            EXEC CICS BIF DEEDIT
    ///               FIELD(ACCNOI)
    ///            END-EXEC
    ///
    ///            IF ACCNOI NOT NUMERIC
    ///               MOVE 'Please enter an account number.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.bnk1dai;
        let mut account = m.accnoi().to_vec();
        let typed = account.iter().any(|&b| b != 0) && m.accnol().is_ok_and(|n| !n.is_zero());
        if typed {
            let resp = self.cics.deedit(&mut account);
            self.cics.unhandled(resp)?;
            m.set_accnoi(&account);
        }
        if !typed || !all_digits(&account) {
            self.message(b"Please enter an account number.");
            self.s.switches.set_valid_data_sw(b"N");
        }
        Ok(())
    }

    /// `VALIDATE-DATA` (`src/base/cobol_src/BNK1DAC.cbl:525-525`).
    ///
    /// ```text
    ///        VALIDATE-DATA SECTION.
    /// ```
    fn validate_data(&mut self) -> Result<(), Leave> {
        self.vd010()
    }

    /// `VD010` (`src/base/cobol_src/BNK1DAC.cbl:526-538`).
    ///
    /// ```text
    ///        VD010.
    ///       *
    ///       *    Perform further validation on the incoming fields
    ///       *
    ///            IF COMM-SCODE = ZEROES OR LOW-VALUES
    ///            OR COMM-ACCNO = ZEROES OR LOW-VALUES
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please enter an account number.'
    ///                   DELIMITED BY SIZE,
    ///                   INTO MESSAGEO
    ///               MOVE -1 TO ACCNOL
    ///             END-IF.
    /// ```
    fn vd010(&mut self) -> Result<(), Leave> {
        // COMM-SCODE and COMM-ACCNO, past an EIBCALEN too short for them
        // too.
        let passed = cobol_cics::passed::<102>(&self.commarea);
        let (sort_code, account) = (&passed[14..20], &passed[20..28]);
        let zeros = |item: &[u8]| item.iter().all(|&b| b == b'0');
        let nulls = |item: &[u8]| item.iter().all(|&b| b == 0);
        // COMM-ACCNO is a number: any byte whose low half is 0 is a zero.
        let nought = account.iter().all(|&b| b & 0x0F == 0);
        if zeros(sort_code) || nulls(sort_code) || nought {
            self.s.switches.set_valid_data_sw(b"N");
            self.message(b"Please enter an account number.");
            self.s.bnk1dai.set_accnol(&literal(-1));
        }
        Ok(())
    }

    /// `GET-ACC-DATA` (`src/base/cobol_src/BNK1DAC.cbl:544-544`).
    ///
    /// ```text
    ///        GET-ACC-DATA SECTION.
    /// ```
    fn get_acc_data(&mut self) -> Result<(), Leave> {
        self.gad010()
    }

    /// `GAD010` (`src/base/cobol_src/BNK1DAC.cbl:545-696`).
    ///
    /// ```text
    ///        GAD010.
    ///       *
    ///       *    Set up the fields required by INQACC then link to it
    ///       *
    ///            INITIALIZE PARMS-SUBPGM INQACC-COMMAREA
    ///            SET INQACC-PCB1-POINTER TO NULL
    ///            MOVE ACCNOI TO PARMS-SUBPGM-ACCNO INQACC-ACCNO.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('INQACC')
    ///               COMMAREA(INQACC-COMMAREA)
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
    ///               STRING 'GAD010  - LINK INQACC FAIL.'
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
    ///               MOVE 'BNK1DAC - GAD010 - LINK INQACC  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if there was any data returned, if not output
    ///       *    an error message
    ///       *
    ///            IF INQACC-ACC-TYPE  = SPACES AND
    ///            INQACC-INT-RATE  = 0
    ///            AND INQACC-SUCCESS = 'N'
    ///
    ///               MOVE 'Sorry, but that account number was not found.' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES   TO SORTCO
    ///               MOVE SPACES   TO CUSTNOO
    ///               MOVE SPACES   TO ACCNO2O
    ///               MOVE SPACES   TO ACTYPEO
    ///               MOVE zero     TO INTRTO
    ///               MOVE SPACES   TO COMM-OPENED-SPLIT
    ///               MOVE SPACES   TO OPENDDO
    ///               MOVE SPACES   TO OPENMMO
    ///               MOVE SPACES   TO OPENYYO
    ///
    ///               MOVE SPACES   TO OVERDRO
    ///
    ///               MOVE SPACES   TO COMM-LAST-ST-SPLIT
    ///               MOVE SPACES   TO LSTMTDDO
    ///               MOVE SPACES   TO LSTMTMMO
    ///               MOVE SPACES   TO LSTMTYYO
    ///
    ///               MOVE SPACES   TO COMM-NEXT-ST-SPLIT
    ///               MOVE SPACES   TO NSTMTDDO
    ///               MOVE SPACES   TO NSTMTMMO
    ///               MOVE SPACES   TO NSTMTYYO
    ///
    ///               MOVE zero     TO AVAILABLE-BALANCE-DISPLAY
    ///               MOVE zero     TO ACTUAL-BALANCE-DISPLAY
    ///               MOVE available-balance-display TO AVBALO
    ///               MOVE actual-balance-display    TO ACTBALO
    ///
    ///               GO TO GAD999
    ///            END-IF.
    ///
    ///       *
    ///       *    Set the values on the map
    ///       *
    ///            MOVE INQACC-SCODE             TO SORTCO.
    ///            MOVE INQACC-CUSTNO            TO CUSTNOO.
    ///            MOVE INQACC-ACCNO             TO ACCNO2O.
    ///            MOVE INQACC-ACC-TYPE          TO ACTYPEO.
    ///            MOVE INQACC-INT-RATE          TO INTRTO.
    ///
    ///            MOVE INQACC-OPENED            TO COMM-OPENED-SPLIT.
    ///            MOVE COMM-OPENED-SPLIT-DD     TO OPENDDO.
    ///            MOVE COMM-OPENED-SPLIT-MM     TO OPENMMO.
    ///            MOVE COMM-OPENED-SPLIT-YY     TO OPENYYO.
    ///
    ///            MOVE INQACC-OVERDRAFT    TO OVERDRO.
    ///
    ///            MOVE INQACC-LAST-STMT-DT TO COMM-LAST-ST-SPLIT.
    ///            MOVE COMM-LAST-ST-DD           TO LSTMTDDO.
    ///            MOVE COMM-LAST-ST-MM           TO LSTMTMMO.
    ///            MOVE COMM-LAST-ST-YY           TO LSTMTYYO.
    ///
    ///            MOVE INQACC-NEXT-STMT-DT TO COMM-NEXT-ST-SPLIT.
    ///            MOVE COMM-NEXT-ST-DD           TO NSTMTDDO.
    ///            MOVE COMM-NEXT-ST-MM           TO NSTMTMMO.
    ///            MOVE COMM-NEXT-ST-YY           TO NSTMTYYO.
    ///
    ///            MOVE INQACC-AVAIL-BAL      TO AVAILABLE-BALANCE-DISPLAY.
    ///            MOVE INQACC-ACTUAL-BAL     TO ACTual-balance-display.
    ///            MOVE available-balance-display TO AVBALO
    ///            MOVE actual-balance-display    TO ACTBALO
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///            STRING 'If you wish to delete the Account press <PF5>.'
    ///                  DELIMITED BY SIZE,
    ///                  ' ' DELIMITED BY SIZE
    ///                  INTO MESSAGEO.
    /// ```
    fn gad010(&mut self) -> Result<(), Leave> {
        self.s.parms_subpgm.initialize();
        let account = digits(self.s.bnk1dai.accnoi(), 8);
        self.s.parms_subpgm.set_parms_subpgm_accno(&account);
        let i = &mut self.s.inqacc_commarea;
        i.initialize(); // INQACC-PCB1-POINTER to NULL with the rest
        i.set_inqacc_accno(&account);
        self.cics.link(b"INQACC", i.as_bytes_mut())?;
        self.check("GAD010  - LINK INQACC FAIL.")?;
        let i = self.s.inqacc_commarea.clone();
        if i.inqacc_acc_type() == [b' '; 8]
            && i.inqacc_int_rate_stored().operand() == 0
            && i.inqacc_success() == b"N"
        {
            self.message(NOT_FOUND);
            self.s.switches.set_valid_data_sw(b"N");
            self.no_account();
            return Ok(());
        }
        let (a, b) = (
            &mut self.s.available_balance_display,
            &mut self.s.actual_balance_display,
        );
        a.move_available_balance_display(&mut i.inqacc_avail_bal_stored());
        b.move_actual_balance_display(&mut i.inqacc_actual_bal_stored());
        let (available, actual) = (a.as_bytes().to_vec(), b.as_bytes().to_vec());
        self.out(|o| {
            o.set_sortco(&i.inqacc_scode_stored().bytes);
            o.set_custnoo(&i.inqacc_custno_stored().bytes);
            o.set_accno2o(&i.inqacc_accno_stored().bytes);
            o.set_actypeo(i.inqacc_acc_type());
            o.move_intrto(&mut i.inqacc_int_rate_stored());
            // Each date is DDMMYYYY.
            let opened = i.inqacc_opened_stored().bytes;
            o.set_openddo(&opened[..2]);
            o.set_openmmo(&opened[2..4]);
            o.set_openyyo(&opened[4..]);
            o.set_overdro(&i.inqacc_overdraft_stored().bytes);
            let last = i.inqacc_last_stmt_dt_stored().bytes;
            o.set_lstmtddo(&last[..2]);
            o.set_lstmtmmo(&last[2..4]);
            o.set_lstmtyyo(&last[4..]);
            let next = i.inqacc_next_stmt_dt_stored().bytes;
            o.set_nstmtddo(&next[..2]);
            o.set_nstmtmmo(&next[2..4]);
            o.set_nstmtyyo(&next[4..]);
            o.set_avbalo(&available);
            o.set_actbalo(&actual);
        });
        self.message(b"If you wish to delete the Account press <PF5>. ");
        Ok(())
    }

    /// `DEL-ACC-DATA` (`src/base/cobol_src/BNK1DAC.cbl:701-701`).
    ///
    /// ```text
    ///        DEL-ACC-DATA SECTION.
    /// ```
    fn del_acc_data(&mut self) -> Result<(), Leave> {
        self.dad010()
    }

    /// `DAD010` (`src/base/cobol_src/BNK1DAC.cbl:702-814`).
    ///
    /// ```text
    ///        DAD010.
    ///       *
    ///       *    Set up the fields required by DELACC then link to it
    ///       *
    ///            INITIALIZE PARMS-SUBPGM
    ///            COMPUTE PARMS-SUBPGM-ACCNO = FUNCTION NUMVAL(ACCNO2I)
    ///            SET PARMS-SUBPGM-DEL-PCB1 TO NULL.
    ///            SET PARMS-SUBPGM-DEL-PCB2 TO NULL.
    ///            SET PARMS-SUBPGM-DEL-PCB3 TO NULL.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('DELACC')
    ///               COMMAREA(PARMS-SUBPGM)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///               SYNCONRETURN
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               INITIALIZE WS-FAIL-INFO
    ///               MOVE 'BNK1DAC - DAD010 - LINK DELACC  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Check to see if there was any data returned, if not output
    ///       *    an error message
    ///       *
    ///            IF PARMS-SUBPGM-DEL-SUCCESS = 'N' AND
    ///            PARMS-SUBPGM-DEL-FAIL-CD = '1'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry, but that account number was not found.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Account NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE PARMS-SUBPGM-SCODE   TO SORTCO
    ///               GO TO DAD999
    ///            END-IF.
    ///
    ///            IF PARMS-SUBPGM-DEL-SUCCESS = 'N' AND
    ///            PARMS-SUBPGM-DEL-FAIL-CD = '2'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry, but a datastore error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Account NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE PARMS-SUBPGM-SCODE   TO SORTCO
    ///               GO TO DAD999
    ///            END-IF.
    ///
    ///            IF PARMS-SUBPGM-DEL-SUCCESS = 'N' AND
    ///            PARMS-SUBPGM-DEL-FAIL-CD = '3'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry, but a delete error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Account NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE PARMS-SUBPGM-SCODE   TO SORTCO
    ///               GO TO DAD999
    ///            END-IF.
    ///
    ///            IF PARMS-SUBPGM-DEL-SUCCESS = 'N'
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Sorry, but a delete error occurred.'
    ///                  DELIMITED BY SIZE,
    ///                  ' Account NOT deleted.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE PARMS-SUBPGM-SCODE   TO SORTCO
    ///               GO TO DAD999
    ///            END-IF.
    ///
    ///       *
    ///       *    Set the values on the map
    ///       *
    ///            MOVE SPACES TO SORTCO.
    ///            MOVE SPACES TO CUSTNOO.
    ///            MOVE SPACES TO ACCNO2O.
    ///            MOVE SPACES TO ACTYPEO.
    ///            MOVE ZERO TO INTRTO.
    ///
    ///            MOVE SPACES TO OPENDDO.
    ///            MOVE SPACES TO OPENMMO.
    ///            MOVE SPACES TO OPENYYO.
    ///
    ///            MOVE SPACES TO OVERDRO.
    ///            MOVE SPACES TO LSTMTDDO.
    ///            MOVE SPACES TO LSTMTMMO.
    ///            MOVE SPACES TO LSTMTYYO.
    ///
    ///            MOVE SPACES TO NSTMTDDO.
    ///            MOVE SPACES TO NSTMTMMO.
    ///            MOVE SPACES TO NSTMTYYO.
    ///
    ///            MOVE ZERO TO AVAILABLE-BALANCE-DISPLAY.
    ///            MOVE ZERO TO ACTUAL-BALANCE-DISPLAY.
    ///            MOVE AVAILABLE-BALANCE-DISPLAY TO AVBALO
    ///            MOVE ACTUAL-BALANCE-DISPLAY    TO ACTBALO
    ///
    ///            MOVE SPACES TO MESSAGEO.
    ///
    ///            STRING 'Account ' DELIMITED BY SIZE,
    ///                  PARMS-SUBPGM-ACCNO DELIMITED BY SIZE,
    ///                  ' was successfully deleted.'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///            END-STRING.
    /// ```
    fn dad010(&mut self) -> Result<(), Leave> {
        let p = &mut self.s.parms_subpgm;
        p.initialize(); // the three pointers to NULL with the rest
        let mut account = literal(0);
        let stored = account.store(&numval(self.s.bnk1dai.accno2i()), Store::TRUNCATE);
        stored.expect("no ON SIZE ERROR");
        p.set_parms_subpgm_accno(&account);
        self.cics.link(b"DELACC", p.as_bytes_mut())?;
        if self.cics.eib.resp() != resp::NORMAL {
            return Err(self.cics.abend(b"HBNK").into());
        }
        let p = &self.s.parms_subpgm;
        if p.parms_subpgm_del_success() == b"N" {
            let why: &[u8] = match p.parms_subpgm_del_fail_cd() {
                b"1" => NOT_FOUND,
                b"2" => b"Sorry, but a datastore error occurred.",
                _ => b"Sorry, but a delete error occurred.",
            };
            let sort_code = p.parms_subpgm_scode().to_vec();
            self.message(&[why, b" Account NOT deleted."].concat());
            self.s.switches.set_valid_data_sw(b"N");
            self.s.bnk1dai.set_sortci(&sort_code);
            return Ok(());
        }
        let account = p.parms_subpgm_accno_stored().bytes;
        self.no_account();
        self.message(&[b"Account ", &account[..], b" was successfully deleted."].concat());
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1DAC.cbl:820-820`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1DAC.cbl:821-1052`).
    ///
    /// ```text
    ///        SM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///
    ///               EXEC CICS SEND MAP('BNK1DA')
    ///                  MAPSET('BNK1DAM')
    ///                  FROM(BNK1DAO)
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
    ///                  MOVE 'BNK1DAC - SM010 - SEND MAP ERASE FAIL '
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
    ///               IF MESSAGEO IS NOT EQUAL SPACES
    ///               AND MESSAGEO IS NOT EQUAL LOW-VALUES
    ///                  MOVE 'Account lookup successful.' TO MESSAGEO
    ///               END-IF
    ///
    ///               EXEC CICS SEND MAP('BNK1DA')
    ///                  MAPSET('BNK1DAM')
    ///                  FROM(BNK1DAO)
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
    ///                  MOVE 'BNK1DAC - SM010 - SEND MAP DATAONLY FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1DA')
    ///                  MAPSET('BNK1DAM')
    ///                  FROM(BNK1DAO)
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
    ///                  MOVE 'BNK1DAC - SM010 - SEND MAP DATAONLY ALARM FAIL '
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
        SCREEN.send(self.cics, self.s.bnk1dai.as_bytes(), erase);
        let how = if erase { "ERASE" } else { "DATAONLY ALARM" };
        self.check(&format!("SM010 - SEND MAP {how} FAIL."))
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1DAC.cbl:1058-1058`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1DAC.cbl:1059-1128`).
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
    ///               MOVE 'BNK1DAC - STM010 - SEND TEXT FAIL'
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn stm010(&mut self) -> Result<(), Leave> {
        farewell(self.cics);
        self.check("STM010 - SEND TEXT FAIL.")
    }
}
