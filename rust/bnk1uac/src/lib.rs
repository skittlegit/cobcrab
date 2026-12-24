//! BNK1UAC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/BNK1UAC.cbl`.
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
use cobol_cics::passed;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{Decimal, Pic, SignStyle, Store, Usage};
use cobol_record::functions::numval;
use cobol_record::runtime::{digits, literal, string_into};
use cobol_record::Stored;
use generated::records::bnk1uai;
use generated::records::ws_comm_area::WsCommArea;
use generated::storage::Storage;

const SCREEN: Screen = Screen {
    map: b"BNK1UA",
    mapset: b"BNK1UAM",
    cursor: true,
};

/// The bytes of DFHCOMMAREA, what INQACC and UPDACC are passed: the items
/// of WS-COMM-AREA, and COMM-PCB1-POINTER, always NULL. The commarea it is
/// given has no room for the pointer, which it writes all the same.
const COMMAREA: usize = 107;

/// A day, a month and a year of the map in WS-DATE-SPLIT, and that in a PIC
/// 9(8).
fn date(parts: [&[u8]; 3]) -> Stored {
    let [day, month, year] = parts;
    let split = [digits(day, 2), digits(month, 2), digits(year, 4)];
    Stored {
        bytes: split.iter().flat_map(|part| part.to_bytes()).collect(),
        pic: Pic::new(8, 0, false, Usage::Display).with_sign_style(SignStyle::Ebcdic),
    }
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run BNK1UAC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/BNK1UAC.cbl:196`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// After a command with RESP: go on, or say what failed and abend.
    fn check(&mut self, at: &str, what: &str) -> Result<(), Leave> {
        let text = format!("{at} - {what} FAIL. ");
        let message = format!("BNK1UAC - {at} - {what} FAIL");
        cbsa::check(self.cics, "BNK1UAC", &text, &message)
    }

    /// The items of DFHCOMMAREA.
    fn comm(&self) -> WsCommArea {
        WsCommArea::from_bytes(&passed::<99>(&self.commarea)).expect("its length")
    }

    /// LINK to a program with these in DFHCOMMAREA, the pointer NULL.
    fn link(&mut self, program: &[u8], comm: &WsCommArea) -> Result<(), Leave> {
        self.commarea = passed::<COMMAREA>(comm.as_bytes()).to_vec();
        self.cics.link(program, &mut self.commarea)?;
        let (at, program) = match program {
            b"INQACC" => ("IAD010", "INQACC"),
            _ => ("UAD010", "UPDACC"),
        };
        cbsa::check(
            self.cics,
            "BNK1UAC",
            &format!("{at}  - LINK {program} FAIL. "),
            &format!("BNK1UAC - {at} - LINK {program}  FAIL"),
        )
    }

    /// `MOVE ... TO MESSAGEO`: the same bytes as MESSAGEI.
    fn message(&mut self, text: &[u8]) {
        self.s.bnk1uai.set_messagei(text);
    }

    /// A message, and `MOVE 'N' TO VALID-DATA-SW`.
    fn refuse(&mut self, text: &[u8]) {
        self.message(text);
        self.s.switches.set_valid_data_sw(b"N");
    }

    /// INTRTI-COMP-1, a COMP-1: the rate typed.
    fn interest(&self) -> f32 {
        numval(self.s.bnk1uai.intrti()).to_f64() as f32
    }

    /// The account in DFHCOMMAREA, on the map.
    fn show(&mut self) {
        let c = self.comm();
        let (a, b) = (
            &mut self.s.available_balance_display,
            &mut self.s.actual_balance_display,
        );
        a.move_available_balance_display(&mut c.ws_comm_avail_bal_stored());
        b.move_actual_balance_display(&mut c.ws_comm_actual_bal_stored());
        let interest = &mut self.s.intrt_pic9;
        interest.move_intrt_pic9(&mut c.ws_comm_int_rate_stored());
        let m = &mut self.s.bnk1uai;
        m.set_accno2i(&c.ws_comm_accno_stored().bytes);
        m.set_custnoi(c.ws_comm_custno());
        m.set_sortci(c.ws_comm_scode());
        m.set_actypei(c.ws_comm_acc_type());
        m.set_intrti(interest.as_bytes());
        // Each date is DDMMYYYY.
        let opened = c.ws_comm_opened_stored().bytes;
        m.set_openddi(&opened[..2]);
        m.set_openmmi(&opened[2..4]);
        m.set_openyyi(&opened[4..]);
        let last = c.ws_comm_last_stmt_dt_stored().bytes;
        m.set_lstmtddi(&last[..2]);
        m.set_lstmtmmi(&last[2..4]);
        m.set_lstmtyyi(&last[4..]);
        let next = c.ws_comm_next_stmt_dt_stored().bytes;
        m.set_nstmtddi(&next[..2]);
        m.set_nstmtmmi(&next[2..4]);
        m.set_nstmtyyi(&next[4..]);
        m.set_overdri(&c.ws_comm_overdraft_stored().bytes);
        m.set_avbali(a.as_bytes());
        m.set_actbali(b.as_bytes());
    }

    /// A balance as the map has it, `+9999999999.99`, a number again: in
    /// cents, for WS-CONVERTED-VAL4.
    fn balance(&mut self, shown: &[u8]) -> Decimal {
        const ROOM: i64 = 1_000_000_000_000; // PIC S9(10)V99
        let w = &mut self.s.ws_conversion;
        w.set_ws_convert_picx(shown);
        let cents = w.ws_convert_remain_stored().operand() % ROOM;
        let units = w.ws_convert_dec_stored().operand() * 100 % ROOM;
        let value = (cents + units) % ROOM;
        let minus = w.ws_convert_sign() == b"-";
        Decimal::new((if minus { -value } else { value }).into(), 2)
    }

    /// A date the program has nothing against, month by month: the days and
    /// months of a PIC 99.
    fn day_there_is(day: i64, month: i64) -> bool {
        !(day == 31 && matches!(month, 4 | 6 | 9 | 11) || day > 29 && month == 2)
    }

    /// `PREMIERE` (`src/base/cobol_src/BNK1UAC.cbl:197-197`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/BNK1UAC.cbl:198-360`).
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
    ///                  MOVE LOW-VALUE TO BNK1UAO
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
    ///                    ERASE
    ///                    FREEKB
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
    ///       *       When Pf5 is pressed then process the content
    ///       *
    ///               WHEN EIBAID = DFHPF5
    ///                  PERFORM PROCESS-MAP
    ///
    ///       *
    ///       *       When anything else happens, send the invalid key message
    ///       *
    ///               WHEN OTHER
    ///                  MOVE LOW-VALUES TO BNK1UAO
    ///                  MOVE 'Invalid key pressed.' TO MESSAGEO
    ///                  MOVE -1 TO ACCNOL
    ///                  SET SEND-DATAONLY-ALARM TO TRUE
    ///                  PERFORM SEND-MAP
    ///
    ///            END-EVALUATE.
    ///
    ///       *
    ///       *    If it is not the first time through, set the return
    ///       *    information accordingly.
    ///       *
    ///       *
    ///            IF EIBCALEN NOT = ZERO
    ///               MOVE COMM-EYE            TO WS-COMM-EYE
    ///               MOVE COMM-CUSTNO         TO WS-COMM-CUSTNO
    ///               MOVE COMM-SCODE          TO WS-COMM-SCODE
    ///               MOVE COMM-ACCNO          TO WS-COMM-ACCNO
    ///               MOVE COMM-ACC-TYPE       TO WS-COMM-ACC-TYPE
    ///               MOVE COMM-INT-RATE       TO WS-COMM-INT-RATE
    ///               MOVE COMM-OPENED         TO WS-COMM-OPENED
    ///               MOVE COMM-OVERDRAFT      TO WS-COMM-OVERDRAFT
    ///               MOVE COMM-LAST-STMT-DT   TO WS-COMM-LAST-STMT-DT
    ///               MOVE COMM-NEXT-STMT-DT   TO WS-COMM-NEXT-STMT-DT
    ///               MOVE COMM-AVAIL-BAL      TO WS-COMM-AVAIL-BAL
    ///               MOVE COMM-ACTUAL-BAL     TO WS-COMM-ACTUAL-BAL
    ///            END-IF.
    ///
    ///            EXEC CICS
    ///               RETURN TRANSID('OUAC')
    ///               COMMAREA(WS-COMM-AREA)
    ///               LENGTH(99)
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
    ///               STRING 'A010 - RETURN TRANSID(OUAC) FAIL.'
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
    ///               MOVE 'BNK1UAC - A010 - RETURN TRANSID(OUAC) FAIL' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        if self.cics.eib.calen() == 0 {
            self.s.bnk1uai.as_bytes_mut().fill(0);
            self.s.bnk1uai.set_accnol(&literal(-1));
            self.s.flags.set_send_flag(b"1"); // SEND-ERASE
            self.s.ws_comm_area.initialize();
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
                "ENTER" | "PF5" => self.process_map()?,
                _ => {
                    self.s.bnk1uai.as_bytes_mut().fill(0);
                    self.message(b"Invalid key pressed.");
                    self.s.bnk1uai.set_accnol(&literal(-1));
                    self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
                    self.send_map()?;
                }
            }
            // All but COMM-SUCCESS.
            let c = self.comm();
            let w = &mut self.s.ws_comm_area;
            w.set_ws_comm_eye(c.ws_comm_eye());
            w.set_ws_comm_custno(c.ws_comm_custno());
            w.set_ws_comm_scode(c.ws_comm_scode());
            w.move_ws_comm_accno(&mut c.ws_comm_accno_stored());
            w.set_ws_comm_acc_type(c.ws_comm_acc_type());
            w.move_ws_comm_int_rate(&mut c.ws_comm_int_rate_stored());
            w.move_ws_comm_opened(&mut c.ws_comm_opened_stored());
            w.move_ws_comm_overdraft(&mut c.ws_comm_overdraft_stored());
            w.move_ws_comm_last_stmt_dt(&mut c.ws_comm_last_stmt_dt_stored());
            w.move_ws_comm_next_stmt_dt(&mut c.ws_comm_next_stmt_dt_stored());
            w.move_ws_comm_avail_bal(&mut c.ws_comm_avail_bal_stored());
            w.move_ws_comm_actual_bal(&mut c.ws_comm_actual_bal_stored());
        }
        next(self.cics, b"OUAC", self.s.ws_comm_area.as_bytes(), false)?;
        self.check("A010", "RETURN TRANSID(OUAC)")
    }

    /// `PROCESS-MAP` (`src/base/cobol_src/BNK1UAC.cbl:366-366`).
    ///
    /// ```text
    ///        PROCESS-MAP SECTION.
    /// ```
    fn process_map(&mut self) -> Result<(), Leave> {
        self.pm010()
    }

    /// `PM010` (`src/base/cobol_src/BNK1UAC.cbl:367-408`).
    ///
    /// ```text
    ///        PM010.
    ///       *
    ///       *    Retrieve the data from the map
    ///       *
    ///            PERFORM RECEIVE-MAP.
    ///            MOVE 'Y' TO VALID-DATA-SW
    ///       *
    ///       *    If enter was pressed, validate the received data
    ///       *
    ///            IF EIBAID = DFHENTER
    ///               PERFORM EDIT-DATA
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       get the account
    ///       *
    ///               IF VALID-DATA-SW = 'Y'
    ///                  PERFORM INQ-ACC-DATA
    ///               END-IF
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If Pf5 was pressed, validate the received data
    ///       *
    ///            IF EIBAID = DFHPF5
    ///               PERFORM VALIDATE-DATA
    ///
    ///       *
    ///       *       If the data passes validation go on to
    ///       *       update the account
    ///       *
    ///               IF VALID-DATA-SW = 'Y'
    ///                  PERFORM UPD-ACC-DATA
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
        self.s.switches.set_valid_data_sw(b"Y");
        if self.cics.eib.key() == "ENTER" {
            self.edit_data()?;
            if self.s.switches.valid_data_sw() == b"Y" {
                self.inq_acc_data()?;
            }
        }
        if self.cics.eib.key() == "PF5" {
            self.validate_data()?;
            if self.s.switches.valid_data_sw() == b"Y" {
                self.upd_acc_data()?;
            }
        }
        self.s.flags.set_send_flag(b"3"); // SEND-DATAONLY-ALARM
        self.send_map()
    }

    /// `RECEIVE-MAP` (`src/base/cobol_src/BNK1UAC.cbl:414-414`).
    ///
    /// ```text
    ///        RECEIVE-MAP SECTION.
    /// ```
    fn receive_map(&mut self) -> Result<(), Leave> {
        self.rm010()
    }

    /// `RM010` (`src/base/cobol_src/BNK1UAC.cbl:415-485`).
    ///
    /// ```text
    ///        RM010.
    ///       *
    ///       *    Retrieve the data
    ///       *
    ///            EXEC CICS
    ///               RECEIVE MAP('BNK1UA')
    ///               MAPSET('BNK1UAM')
    ///               INTO(BNK1UAI)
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
    ///               MOVE 'BNKUAC - RM010 - RECEIVE MAP FAIL ' TO
    ///                  WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    /// ```
    fn rm010(&mut self) -> Result<(), Leave> {
        let into = self.s.bnk1uai.as_bytes_mut();
        self.cics.receive_map(SCREEN.map, SCREEN.mapset, into);
        cbsa::check(
            self.cics,
            "BNK1UAC",
            "RM010 - RECEIVE MAP FAIL. ",
            "BNKUAC - RM010 - RECEIVE MAP FAIL",
        )
    }

    /// `EDIT-DATA` (`src/base/cobol_src/BNK1UAC.cbl:491-491`).
    ///
    /// ```text
    ///        EDIT-DATA SECTION.
    /// ```
    fn edit_data(&mut self) -> Result<(), Leave> {
        self.ed010()
    }

    /// `ED010` (`src/base/cobol_src/BNK1UAC.cbl:492-500`).
    ///
    /// ```text
    ///        ED010.
    ///       *
    ///       *    Perform validation on the incoming fields
    ///       *
    ///            IF ACCNOI NOT NUMERIC
    ///               MOVE 'Please enter an account number.   ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    /// ```
    fn ed010(&mut self) -> Result<(), Leave> {
        if !all_digits(self.s.bnk1uai.accnoi()) {
            self.refuse(b"Please enter an account number.   ");
        }
        Ok(())
    }

    /// `VALIDATE-DATA` (`src/base/cobol_src/BNK1UAC.cbl:506-506`).
    ///
    /// ```text
    ///        VALIDATE-DATA SECTION.
    /// ```
    fn validate_data(&mut self) -> Result<(), Leave> {
        self.vd010()
    }

    /// `VD010` (`src/base/cobol_src/BNK1UAC.cbl:507-751`).
    ///
    /// ```text
    ///        VD010.
    ///       *
    ///       *    Perform more validation
    ///       *
    ///            IF ACTYPEI NOT = 'CURRENT ' AND
    ///            ACTYPEI NOT = 'SAVING  ' AND
    ///            ACTYPEI NOT = 'LOAN    ' AND
    ///            ACTYPEI NOT = 'MORTGAGE' AND
    ///            ACTYPEI NOT = 'ISA     '
    ///
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Account Type must be CURRENT, SAVING, LOAN, '
    ///                  'MORTGAGE or ISA' DELIMITED BY SIZE,
    ///                  '. Then press PF5.' DELIMITED BY SIZE
    ///               INTO MESSAGEO
    ///               MOVE -1 to ACTYPEL
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    ///
    ///            IF INTRTL = ZERO
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a numeric interest rate '
    ///                  'then press PF5.' DELIMITED BY SIZE
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF INTRTI(1:INTRTL) IS NOT NUMERIC
    ///               MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///               INSPECT INTRTI(1:INTRTL) TALLYING
    ///                  WS-NUM-COUNT-TOTAL for ALL '0'
    ///                  WS-NUM-COUNT-TOTAL for ALL '1'
    ///                  WS-NUM-COUNT-TOTAL for ALL '2'
    ///                  WS-NUM-COUNT-TOTAL for ALL '3'
    ///                  WS-NUM-COUNT-TOTAL for ALL '4'
    ///                  WS-NUM-COUNT-TOTAL for ALL '5'
    ///                  WS-NUM-COUNT-TOTAL for ALL '6'
    ///                  WS-NUM-COUNT-TOTAL for ALL '7'
    ///                  WS-NUM-COUNT-TOTAL for ALL '8'
    ///                  WS-NUM-COUNT-TOTAL for ALL '9'
    ///                  WS-NUM-COUNT-TOTAL for ALL '.'
    ///                  WS-NUM-COUNT-TOTAL for ALL '-'
    ///                  WS-NUM-COUNT-TOTAL for ALL '+'
    ///                  WS-NUM-COUNT-TOTAL for ALL ' '
    ///
    ///       *
    ///       *       So the idea here is that if there is a
    ///       *       decimal point, the field is not numeric. But if it is
    ///       *       1.1 then it is valid. So first of all we check to see
    ///       *       that only the above chars are OK. We also want to
    ///       *       tolerate the minus and plus signs. We don't support
    ///       *       negative interest though.
    ///       *       We tolerate trailing spaces too.
    ///       *
    ///               IF WS-NUM-COUNT-TOTAL < INTRTL
    ///                  MOVE SPACES TO MESSAGEO
    ///                  STRING 'Please supply a numeric interest rate'
    ///                       DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO INTRTL
    ///                  GO TO VD999
    ///               END-IF
    ///       *
    ///       *       And let's check to make sure we only have
    ///       *       0 to 1 decimal points.
    ///       *
    ///               MOVE ZERO TO WS-NUM-COUNT-POINT
    ///               INSPECT INTRTI(1:INTRTL) TALLYING
    ///                  WS-NUM-COUNT-POINT FOR ALL '.'
    ///
    ///               IF WS-NUM-COUNT-POINT > 1
    ///                  STRING 'Use one decimal point for interest rate '
    ///                     DELIMITED BY SIZE,
    ///                     'only' DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///                  MOVE 'N' TO VALID-DATA-SW
    ///                  MOVE -1 TO INTRTL
    ///                  GO TO VD999
    ///               END-If
    ///       *
    ///       *       Now let's check to see if we have too
    ///       *       many decimals!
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
    ///                     MOVE ZERO TO WS-NUM-COUNT-TOTAL
    ///                        WS-NUM-COUNT-POINT
    ///                     INSPECT INTRTI(1:INTRTL) TALLYING
    ///                        WS-NUM-COUNT-POINT FOR CHARACTERS BEFORE '.'
    ///
    ///                     ADD 2 TO WS-NUM-COUNT-POINT
    ///                        GIVING WS-NUM-COUNT-POINT
    ///
    ///                     INSPECT INTRTI(WS-NUM-COUNT-POINT:INTRTL) TALLYING
    ///                        WS-NUM-COUNT-TOTAL for ALL '0'
    ///                        WS-NUM-COUNT-TOTAL for ALL '1'
    ///                        WS-NUM-COUNT-TOTAL for ALL '2'
    ///                        WS-NUM-COUNT-TOTAL for ALL '3'
    ///                        WS-NUM-COUNT-TOTAL for ALL '4'
    ///                        WS-NUM-COUNT-TOTAL for ALL '5'
    ///                        WS-NUM-COUNT-TOTAL for ALL '6'
    ///                        WS-NUM-COUNT-TOTAL for ALL '7'
    ///                        WS-NUM-COUNT-TOTAL for ALL '8'
    ///                        WS-NUM-COUNT-TOTAL for ALL '9'
    ///                        WS-NUM-COUNT-TOTAL for ALL '-'
    ///                        WS-NUM-COUNT-TOTAL for ALL '+'
    ///                        AFTER '.'
    ///
    ///                     IF WS-NUM-COUNT-TOTAL > 2
    ///       *
    ///       *                More than two of them are numeric
    ///       *
    ///                        MOVE SPACES TO MESSAGEO
    ///                        STRING
    ///                           'Only up to two decimal places '
    ///                            DELIMITED BY SIZE,
    ///                           'are supported' DELIMITED BY SIZE,
    ///                        INTO MESSAGEO
    ///
    ///                        MOVE 'N' TO VALID-DATA-SW
    ///                        MOVE -1 TO INTRTL
    ///                        GO TO VD999
    ///                     END-IF
    ///                  END-IF
    ///               END-IF
    ///            END-IF.
    ///
    ///            COMPUTE INTRTI-COMP-1 = FUNCTION NUMVAL(INTRTI).
    ///
    ///            IF INTRTI-COMP-1 < 0
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply a zero or positive interest rate'
    ///                  DELIMITED BY SIZE,
    ///                  INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF INTRTI-COMP-1 > 9999.99
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING 'Please supply an interest rate less than '
    ///                      DELIMITED BY SIZE,
    ///                      '9999.99%' DELIMITED BY SIZE
    ///               INTO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1 TO INTRTL
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF (ACTYPEI = 'LOAN    ' AND INTRTI = '0000.00') OR
    ///            (ACTYPEI = 'MORTGAGE' AND INTRTI = '0000.00')
    ///               MOVE SPACES TO MESSAGEO
    ///               STRING
    ///               'Interest rate cannot be 0 with this account type.'
    ///               ' Correct and press PF5.' delimited by size into
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1  TO INTRTL
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF(OVERDRL = ZERO OR OVERDRI(1:OVERDRL) IS NOT NUMERIC)
    ///                MOVE 'Overdraft must be numeric. Correct and press PF5.'
    ///                   TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE -1  TO OVERDRL
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF LSTMTDDI NOT NUMERIC OR
    ///            LSTMTMMI NOT NUMERIC OR
    ///            LSTMTYYI NOT NUMERIC
    ///               MOVE 'Last statement date must be numeric      ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            IF NSTMTDDI NOT NUMERIC OR
    ///            NSTMTMMI NOT NUMERIC OR
    ///            NSTMTYYI NOT NUMERIC
    ///               MOVE 'Next statement date must be numeric      ' TO
    ///                  MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               GO TO VD999
    ///            END-IF.
    ///
    ///            MOVE LSTMTDDI TO WS-LSTMTDDI.
    ///            MOVE LSTMTMMI TO WS-LSTMTMMI.
    ///            MOVE LSTMTYYI TO WS-LSTMTYYI.
    ///
    ///            IF WS-LSTMTDDI > 31 OR
    ///            WS-LSTMTDDI = 0 OR
    ///            WS-LSTMTMMI > 12 OR
    ///            WS-LSTMTMMI = 0
    ///
    ///               MOVE 'Incorrect date for LAST STATEMENT.      '
    ///                  TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    ///
    ///            IF (WS-LSTMTDDI = 31 AND WS-LSTMTMMI = 9) OR
    ///            (WS-LSTMTDDI = 31 AND WS-LSTMTMMI = 4) OR
    ///            (WS-LSTMTDDI = 31 AND WS-LSTMTMMI = 6) OR
    ///            (WS-LSTMTDDI = 31 AND WS-LSTMTMMI = 11) OR
    ///            (WS-LSTMTDDI > 29 AND WS-LSTMTMMI = 2)
    ///                MOVE 'Incorrect date for LAST STATEMENT.      '
    ///                   TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    ///
    ///            MOVE NSTMTDDI TO WS-NSTMTDDI.
    ///            MOVE NSTMTMMI TO WS-NSTMTMMI.
    ///            MOVE NSTMTYYI TO WS-NSTMTYYI.
    ///
    ///            IF (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 9) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 4) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 6) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 11) OR
    ///            (WS-NSTMTDDI > 29 AND WS-NSTMTMMI = 2)
    ///               MOVE 'Incorrect date for NEXT STATEMENT.      '
    ///                  TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    ///
    ///            IF (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 9) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 4) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 6) OR
    ///            (WS-NSTMTDDI = 31 AND WS-NSTMTMMI = 11) OR
    ///            (WS-NSTMTDDI > 29 AND WS-NSTMTMMI = 2)
    ///                MOVE 'Incorrect date for NEXT STATEMENT.      '
    ///                   TO MESSAGEO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///            END-IF.
    /// ```
    fn vd010(&mut self) -> Result<(), Leave> {
        let away = literal(-1); // a length that puts the cursor there
        let types: [&[u8]; 5] = [
            b"CURRENT ",
            b"SAVING  ",
            b"LOAN    ",
            b"MORTGAGE",
            b"ISA     ",
        ];
        if !types.contains(&self.s.bnk1uai.actypei()) {
            self.refuse(
                b"Account Type must be CURRENT, SAVING, LOAN, MORTGAGE or ISA. Then press PF5.",
            );
            self.s.bnk1uai.set_actypel(&away);
            // And on: a later message may take the place of this one.
        }
        let m = &self.s.bnk1uai;
        let at = place(&bnk1uai::SPECS, "INTRTI");
        let long = length(m.intrtl());
        let typed = rate(m.as_bytes(), at, long);
        let lent = [&b"LOAN    "[..], b"MORTGAGE"].contains(&m.actypei());
        let why: Option<&[u8]> = match typed {
            Err(Refused::NotNumeric) => {
                Some(b"Please supply a numeric interest rate then press PF5.")
            }
            Err(Refused::Decimals) => Some(b"Only up to two decimal places are supported"),
            Err(Refused::Points) => {
                // STRING, without MOVE SPACES first: the end of the message
                // before stays.
                let mut over = m.messagei().to_vec();
                string_into(
                    &mut over,
                    &[b"Use one decimal point for interest rate only"],
                );
                self.refuse(&over);
                self.s.bnk1uai.set_intrtl(&away);
                return Ok(());
            }
            Err(_) => Some(b"Please supply a numeric interest rate"),
            Ok(()) if self.interest() < 0.0 => {
                Some(b"Please supply a zero or positive interest rate")
            }
            Ok(()) if self.interest() > 9999.99 => {
                Some(b"Please supply an interest rate less than 9999.99%")
            }
            Ok(()) if lent && m.intrti() == b"0000.00" => {
                Some(b"Interest rate cannot be 0 with this account type. Correct and press PF5.")
            }
            Ok(()) => None,
        };
        if let Some(why) = why {
            self.refuse(why);
            self.s.bnk1uai.set_intrtl(&away);
            return Ok(());
        }
        let limit = length(m.overdrl());
        if limit == 0 || !all_digits(&m.overdri()[..limit]) {
            self.refuse(b"Overdraft must be numeric. Correct and press PF5.");
            self.s.bnk1uai.set_overdrl(&away);
            return Ok(());
        }
        let last = [m.lstmtddi(), m.lstmtmmi(), m.lstmtyyi()].concat();
        let next = [m.nstmtddi(), m.nstmtmmi(), m.nstmtyyi()].concat();
        if !all_digits(&last) {
            self.refuse(b"Last statement date must be numeric      ");
            return Ok(());
        }
        if !all_digits(&next) {
            self.refuse(b"Next statement date must be numeric      ");
            return Ok(());
        }
        let number = |two: &[u8]| i64::from(two[0] & 0x0F) * 10 + i64::from(two[1] & 0x0F);
        let (day, month) = (number(&last[..2]), number(&last[2..4]));
        if !(1..=31).contains(&day) || !(1..=12).contains(&month) || !Self::day_there_is(day, month)
        {
            self.refuse(b"Incorrect date for LAST STATEMENT.");
        }
        // It looks at the days of the months twice here, and lets a day or
        // a month there is none of pass.
        if !Self::day_there_is(number(&next[..2]), number(&next[2..4])) {
            self.refuse(b"Incorrect date for NEXT STATEMENT.");
        }
        Ok(())
    }

    /// `INQ-ACC-DATA` (`src/base/cobol_src/BNK1UAC.cbl:757-757`).
    ///
    /// ```text
    ///        INQ-ACC-DATA SECTION.
    /// ```
    fn inq_acc_data(&mut self) -> Result<(), Leave> {
        self.iad010()
    }

    /// `IAD010` (`src/base/cobol_src/BNK1UAC.cbl:758-879`).
    ///
    /// ```text
    ///        IAD010.
    ///       *
    ///       *    Set up the fields required by INQACC then link to it
    ///       *
    ///            INITIALIZE DFHCOMMAREA.
    ///
    ///            MOVE ACCNOI TO COMM-ACCNO.
    ///            SET COMM-PCB1-POINTER TO NULL.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('INQACC')
    ///               COMMAREA(DFHCOMMAREA)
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
    ///               STRING 'IAD010  - LINK INQACC FAIL.'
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
    ///               MOVE 'BNK1UAC - IAD010 - LINK INQACC  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Is it a valid record or not?
    ///       *
    ///            IF COMM-ACC-TYPE = SPACES AND
    ///            COMM-LAST-STMT-DT = ZERO
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'This account number could not be found' TO
    ///                  MESSAGEO
    ///               MOVE -1 TO ACCNOL
    ///            ELSE
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Please amend fields and hit <pf5> to apply changes'
    ///                  TO MESSAGEO
    ///       *
    ///       *       Move fields to the associated output fields
    ///       *
    ///
    ///               MOVE COMM-ACCNO       TO ACCNO2O
    ///
    ///               MOVE COMM-CUSTNO      TO CUSTNOO
    ///               MOVE COMM-SCODE       TO SORTCO
    ///               MOVE COMM-ACC-TYPE    TO ACTYPEO
    ///               MOVE COMM-INT-RATE    TO INTRT-PIC9
    ///               MOVE INTRT-PIC9       TO INTRTO
    ///               MOVE COMM-OPENED      TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO OPENDDO
    ///               MOVE WS-DATE-SPLIT-MM TO OPENMMO
    ///               MOVE WS-DATE-SPLIT-YY TO OPENYYO
    ///               MOVE COMM-LAST-STMT-DT TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO LSTMTDDO
    ///               MOVE WS-DATE-SPLIT-MM TO LSTMTMMO
    ///               MOVE WS-DATE-SPLIT-YY TO LSTMTYYO
    ///               MOVE COMM-NEXT-STMT-DT TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO NSTMTDDO
    ///               MOVE WS-DATE-SPLIT-MM TO NSTMTMMO
    ///               MOVE WS-DATE-SPLIT-YY TO NSTMTYYO
    ///               MOVE COMM-OVERDRAFT   TO OVERDRO
    ///               MOVE COMM-AVAIL-BAL   TO AVAILABLE-BALANCE-DISPLAY
    ///               MOVE COMM-ACTUAL-BAL  TO ACTUAL-BALANCE-DISPLAY
    ///               MOVE AVAILABLE-BALANCE-DISPLAY TO AVBALO
    ///               MOVE ACTUAL-BALANCE-DISPLAY TO ACTBALO
    ///
    ///               MOVE -1 TO ACCNOL
    ///
    ///            END-IF.
    /// ```
    fn iad010(&mut self) -> Result<(), Leave> {
        let mut c = self.comm();
        c.initialize();
        c.set_ws_comm_accno(&digits(self.s.bnk1uai.accnoi(), 8));
        self.link(b"INQACC", &c)?;
        let c = self.comm();
        let last = c.ws_comm_last_stmt_dt_stored();
        if c.ws_comm_acc_type() == b"        " && last.whole() == 0 {
            self.refuse(b"This account number could not be found");
        } else {
            self.message(b"Please amend fields and hit <pf5> to apply changes");
            self.show();
        }
        self.s.bnk1uai.set_accnol(&literal(-1));
        Ok(())
    }

    /// `UPD-ACC-DATA` (`src/base/cobol_src/BNK1UAC.cbl:885-885`).
    ///
    /// ```text
    ///        UPD-ACC-DATA SECTION.
    /// ```
    fn upd_acc_data(&mut self) -> Result<(), Leave> {
        self.uad010()
    }

    /// `UAD010` (`src/base/cobol_src/BNK1UAC.cbl:886-1061`).
    ///
    /// ```text
    ///        UAD010.
    ///       *
    ///       *    Set up the fields required by UPDACC then link to it
    ///       *
    ///            INITIALIZE DFHCOMMAREA.
    ///
    ///            MOVE ACCNOI        TO COMM-ACCNO.
    ///            IF ACCNOI = 99999999
    ///              MOVE ACCNO2I        TO COMM-ACCNO
    ///            END-IF
    ///            MOVE CUSTNOI       TO COMM-CUSTNO.
    ///            MOVE SORTCI        TO COMM-SCODE.
    ///            MOVE ACTYPEI       TO COMM-ACC-TYPE.
    ///            COMPUTE INTRTI-COMP-1 = FUNCTION NUMVAL(INTRTI).
    ///            MOVE INTRTI-COMP-1 TO INT-RT-9.
    ///            MOVE INT-RT-9      TO COMM-INT-RATE.
    ///            MOVE OPENDDI       TO WS-DATE-SPLIT-DD.
    ///            MOVE OPENMMI       TO  WS-DATE-SPLIT-MM.
    ///            MOVE OPENYYI       TO WS-DATE-SPLIT-YY.
    ///            MOVE WS-DATE-SPLIT TO COMM-OPENED.
    ///            COMPUTE COMM-OVERDRAFT = FUNCTION NUMVAL(OVERDRI(1:OVERDRL)).
    ///            MOVE LSTMTDDI      TO WS-DATE-SPLIT-DD.
    ///            MOVE LSTMTMMI      TO WS-DATE-SPLIT-MM.
    ///            MOVE LSTMTYYI      TO WS-DATE-SPLIT-YY.
    ///            MOVE WS-DATE-SPLIT TO COMM-LAST-STMT-DT.
    ///            MOVE NSTMTDDI      TO WS-DATE-SPLIT-DD.
    ///            MOVE NSTMTMMI      TO WS-DATE-SPLIT-MM.
    ///            MOVE NSTMTYYI      TO WS-DATE-SPLIT-YY.
    ///            MOVE WS-DATE-SPLIT TO COMM-NEXT-STMT-DT.
    ///
    ///       *
    ///       *    Convert the screen formats for ACTBAL and AVBAL into proper
    ///       *    numeric format (handling the decimal point and sign).
    ///       *
    ///            MOVE 0 TO WS-CONVERTED-VAL1.
    ///            MOVE 0 TO WS-CONVERTED-VAL2.
    ///            MOVE 0 TO WS-CONVERTED-VAL3.
    ///            MOVE 0 TO WS-CONVERTED-VAL4.
    ///
    ///            MOVE AVBALI        TO WS-CONVERT-PICX.
    ///            COMPUTE WS-CONVERTED-VAL1 = WS-CONVERT-REMAIN / 100.
    ///            COMPUTE WS-CONVERTED-VAL2 = WS-CONVERT-DEC.
    ///            COMPUTE WS-CONVERTED-VAL3 = WS-CONVERTED-VAL1 +
    ///                                            WS-CONVERTED-VAL2.
    ///
    ///            IF WS-CONVERT-SIGN = '-'
    ///               COMPUTE WS-CONVERTED-VAL4 = 0 - WS-CONVERTED-VAL3
    ///            ELSE
    ///               COMPUTE WS-CONVERTED-VAL4 = 0 + WS-CONVERTED-VAL3
    ///            END-IF.
    ///
    ///            MOVE WS-CONVERTED-VAL4 TO COMM-AVAIL-BAL.
    ///
    ///            MOVE ACTBALI        TO WS-CONVERT-PICX.
    ///            COMPUTE WS-CONVERTED-VAL1 = WS-CONVERT-REMAIN / 100.
    ///            COMPUTE WS-CONVERTED-VAL2 = WS-CONVERT-DEC.
    ///            COMPUTE WS-CONVERTED-VAL3 = WS-CONVERTED-VAL1 +
    ///                                            WS-CONVERTED-VAL2.
    ///
    ///            IF WS-CONVERT-SIGN = '-'
    ///               COMPUTE WS-CONVERTED-VAL4 = 0 - WS-CONVERTED-VAL3
    ///            ELSE
    ///               COMPUTE WS-CONVERTED-VAL4 = 0 + WS-CONVERTED-VAL3
    ///            END-IF.
    ///
    ///            MOVE WS-CONVERTED-VAL4 TO COMM-ACTUAL-BAL.
    ///            MOVE ' '           TO COMM-SUCCESS.
    ///
    ///            EXEC CICS LINK
    ///               PROGRAM('UPDACC')
    ///               COMMAREA(DFHCOMMAREA)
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
    ///               STRING 'UAD010  - LINK UPDACC FAIL.'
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
    ///               MOVE 'BNK1UAC - UAD010 - LINK UPDACC  FAIL      '
    ///                  TO WS-CICS-FAIL-MSG
    ///               MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP
    ///               MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP
    ///               PERFORM ABEND-THIS-TASK
    ///            END-IF.
    ///
    ///       *
    ///       *    Has the update worked or not?
    ///       *
    ///            IF COMM-SUCCESS = 'N'
    ///
    ///               MOVE 'N' TO VALID-DATA-SW
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Update unsuccessful, try again later.    ' TO
    ///                  MESSAGEO
    ///            ELSE
    ///               MOVE SPACES TO MESSAGEO
    ///               MOVE 'Account update successfully applied.     '
    ///                  TO MESSAGEO
    ///       *
    ///       *       Move fields to the associated output fields
    ///       *
    ///               MOVE COMM-ACCNO       TO ACCNO2O
    ///               MOVE COMM-CUSTNO      TO CUSTNOO
    ///               MOVE COMM-SCODE       TO SORTCO
    ///               MOVE COMM-ACC-TYPE    TO ACTYPEO
    ///               MOVE COMM-INT-RATE    TO INTRT-PIC9
    ///               MOVE INTRT-PIC9       TO INTRTO
    ///               MOVE COMM-OPENED      TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO OPENDDO
    ///               MOVE WS-DATE-SPLIT-MM TO OPENMMO
    ///               MOVE WS-DATE-SPLIT-YY TO OPENYYO
    ///               MOVE COMM-LAST-STMT-DT TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO LSTMTDDO
    ///               MOVE WS-DATE-SPLIT-MM TO LSTMTMMO
    ///               MOVE WS-DATE-SPLIT-YY TO LSTMTYYO
    ///               MOVE COMM-NEXT-STMT-DT TO WS-DATE-SPLIT
    ///               MOVE WS-DATE-SPLIT-DD TO NSTMTDDO
    ///               MOVE WS-DATE-SPLIT-MM TO NSTMTMMO
    ///               MOVE WS-DATE-SPLIT-YY TO NSTMTYYO
    ///               MOVE COMM-OVERDRAFT   TO OVERDRO
    ///               MOVE COMM-AVAIL-BAL   TO AVAILABLE-BALANCE-DISPLAY
    ///               MOVE COMM-ACTUAL-BAL  TO ACTUAL-BALANCE-DISPLAY
    ///               MOVE AVAILABLE-BALANCE-DISPLAY TO AVBALO
    ///               MOVE ACTUAL-BALANCE-DISPLAY TO ACTBALO
    ///
    ///            END-IF.
    /// ```
    fn uad010(&mut self) -> Result<(), Leave> {
        let rate = f64::from(self.interest());
        let m = self.s.bnk1uai.clone();
        let mut c = self.comm();
        c.initialize();
        let account = match m.accnoi() {
            b"99999999" => m.accno2i(),
            account => account,
        };
        c.set_ws_comm_accno(&digits(account, 8));
        c.set_ws_comm_custno(m.custnoi());
        c.set_ws_comm_scode(m.sortci());
        c.set_ws_comm_acc_type(m.actypei());
        c.set_ws_comm_int_rate(&money(&Decimal::from_float(rate, 2)));
        c.set_ws_comm_opened_stored(&date([m.openddi(), m.openmmi(), m.openyyi()]));
        let mut limit = literal(0);
        let typed = &m.overdri()[..length(m.overdrl())];
        let stored = limit.store(&numval(typed), Store::TRUNCATE);
        stored.expect("no ON SIZE ERROR");
        c.set_ws_comm_overdraft(&limit);
        c.set_ws_comm_last_stmt_dt_stored(&date([m.lstmtddi(), m.lstmtmmi(), m.lstmtyyi()]));
        c.set_ws_comm_next_stmt_dt_stored(&date([m.nstmtddi(), m.nstmtmmi(), m.nstmtyyi()]));
        c.set_ws_comm_avail_bal(&money(&self.balance(m.avbali())));
        c.set_ws_comm_actual_bal(&money(&self.balance(m.actbali())));
        c.set_ws_comm_success(b" ");
        self.link(b"UPDACC", &c)?;
        if self.comm().ws_comm_success() == b"N" {
            self.refuse(b"Update unsuccessful, try again later.    ");
        } else {
            self.message(b"Account update successfully applied.     ");
            self.show();
        }
        Ok(())
    }

    /// `SEND-MAP` (`src/base/cobol_src/BNK1UAC.cbl:1068-1068`).
    ///
    /// ```text
    ///        SEND-MAP SECTION.
    /// ```
    fn send_map(&mut self) -> Result<(), Leave> {
        self.sm010()
    }

    /// `SM010` (`src/base/cobol_src/BNK1UAC.cbl:1069-1298`).
    ///
    /// ```text
    ///        SM010.
    ///       *
    ///       *    If the map needs to have its data erased
    ///       *
    ///            IF SEND-ERASE
    ///               EXEC CICS SEND MAP('BNK1UA')
    ///                  MAPSET('BNK1UAM')
    ///                  FROM(BNK1UAO)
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
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1UAC - SM010 - SEND MAP ERASE FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1UA')
    ///                  MAPSET('BNK1UAM')
    ///                  FROM(BNK1UAO)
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
    ///                  MOVE 'BNK1UAC - SM010 - SEND MAP DATAONLY FAIL '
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
    ///               EXEC CICS SEND MAP('BNK1UA')
    ///                  MAPSET('BNK1UAM')
    ///                  FROM(BNK1UAO)
    ///                  DATAONLY
    ///                  ALARM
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
    ///
    ///                  INITIALIZE WS-FAIL-INFO
    ///                  MOVE 'BNK1UAC - SM010 - SEND MAP DATAONLY ALARM FAIL '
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
        SCREEN.send(self.cics, self.s.bnk1uai.as_bytes(), erase);
        let how = if erase { "ERASE" } else { "DATAONLY ALARM" };
        self.check("SM010", &format!("SEND MAP {how}"))
    }

    /// `SEND-TERMINATION-MSG` (`src/base/cobol_src/BNK1UAC.cbl:1304-1304`).
    ///
    /// ```text
    ///        SEND-TERMINATION-MSG SECTION.
    /// ```
    fn send_termination_msg(&mut self) -> Result<(), Leave> {
        self.stm010()
    }

    /// `STM010` (`src/base/cobol_src/BNK1UAC.cbl:1305-1375`).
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
    ///               MOVE 'BNK1UAC - STM010 - SEND TEXT FAIL'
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
