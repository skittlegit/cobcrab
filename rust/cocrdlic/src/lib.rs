//! COCRDLIC, an online (CICS) program, ported to Rust from
//! `cbl/COCRDLIC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method (GO TO one is `return Ok(())`) but for
//! 9100-READ-BACKWARDS-EXIT, which ends the browse; nor have SEND-PLAIN-TEXT
//! and SEND-LONG-TEXT, which nothing performs.

pub mod generated;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{blank, literal};
use cobol_record::Stored;
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ccrdliai::Ccrdliai;
use generated::records::ccrdliao::Ccrdliao;
use generated::records::ws_this_progcommarea::WsThisProgcommarea;

/// Attributes and extended colours (`cics/DFHBMSCA.cpy`).
const DFHBMFSE: &[u8] = b"A";
const DFHBMPRO: &[u8] = b"-";
const DFHBMPRF: &[u8] = b"/";
const DFHBMDAR: &[u8] = b"<";
const DFHRED: &[u8] = b"2";
const DFHNEUTR: &[u8] = b"7";

/// `WS-NO-RECORDS-FOUND`.
const NO_RECORDS_FOUND: &[u8] = b"NO RECORDS FOUND FOR THIS SEARCH CONDITION.";

/// `WS-MAX-SCREEN-LINES`.
const LINES: usize = 7;

/// One line of the screen: the selection's fields, then where the
/// selection, account, card and status are shown.
struct Row {
    typed: fn(&Ccrdliai) -> &[u8],
    attribute: fn(&mut Ccrdliai, &[u8]),
    cursor: fn(&mut Ccrdliai, &Field),
    colour: fn(&mut Ccrdliao, &[u8]),
    shown: [fn(&mut Ccrdliao, &[u8]); 4],
}

const ROWS: [Row; LINES] = [
    Row {
        typed: Ccrdliai::crdsel1i,
        attribute: Ccrdliai::set_crdsel1a,
        cursor: Ccrdliai::set_crdsel1l,
        colour: Ccrdliao::set_crdsel1c,
        shown: [
            Ccrdliao::set_crdsel1o,
            Ccrdliao::set_acctno1o,
            Ccrdliao::set_crdnum1o,
            Ccrdliao::set_crdsts1o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel2i,
        attribute: Ccrdliai::set_crdsel2a,
        cursor: Ccrdliai::set_crdsel2l,
        colour: Ccrdliao::set_crdsel2c,
        shown: [
            Ccrdliao::set_crdsel2o,
            Ccrdliao::set_acctno2o,
            Ccrdliao::set_crdnum2o,
            Ccrdliao::set_crdsts2o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel3i,
        attribute: Ccrdliai::set_crdsel3a,
        cursor: Ccrdliai::set_crdsel3l,
        colour: Ccrdliao::set_crdsel3c,
        shown: [
            Ccrdliao::set_crdsel3o,
            Ccrdliao::set_acctno3o,
            Ccrdliao::set_crdnum3o,
            Ccrdliao::set_crdsts3o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel4i,
        attribute: Ccrdliai::set_crdsel4a,
        cursor: Ccrdliai::set_crdsel4l,
        colour: Ccrdliao::set_crdsel4c,
        shown: [
            Ccrdliao::set_crdsel4o,
            Ccrdliao::set_acctno4o,
            Ccrdliao::set_crdnum4o,
            Ccrdliao::set_crdsts4o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel5i,
        attribute: Ccrdliai::set_crdsel5a,
        cursor: Ccrdliai::set_crdsel5l,
        colour: Ccrdliao::set_crdsel5c,
        shown: [
            Ccrdliao::set_crdsel5o,
            Ccrdliao::set_acctno5o,
            Ccrdliao::set_crdnum5o,
            Ccrdliao::set_crdsts5o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel6i,
        attribute: Ccrdliai::set_crdsel6a,
        cursor: Ccrdliai::set_crdsel6l,
        colour: Ccrdliao::set_crdsel6c,
        shown: [
            Ccrdliao::set_crdsel6o,
            Ccrdliao::set_acctno6o,
            Ccrdliao::set_crdnum6o,
            Ccrdliao::set_crdsts6o,
        ],
    },
    Row {
        typed: Ccrdliai::crdsel7i,
        attribute: Ccrdliai::set_crdsel7a,
        cursor: Ccrdliai::set_crdsel7l,
        colour: Ccrdliao::set_crdsel7c,
        shown: [
            Ccrdliao::set_crdsel7o,
            Ccrdliao::set_acctno7o,
            Ccrdliao::set_crdnum7o,
            Ccrdliao::set_crdsts7o,
        ],
    },
];
use generated::storage::Storage;

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
}

/// Run COCRDLIC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COCRDLIC.cbl:297`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.p0000_main()
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Ccrdliao)) {
        let mut view = self.s.ccrdliao();
        change(&mut view);
        self.s.set_ccrdliao(&view);
    }

    /// `CDEMO-PGM-CONTEXT`: 0 is `CDEMO-PGM-ENTER`, 1 `CDEMO-PGM-REENTER`.
    fn context(&self) -> i64 {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole()
    }

    /// `SET CDEMO-PGM-ENTER` or `CDEMO-PGM-REENTER TO TRUE`.
    fn set_context(&mut self, value: i32) {
        self.s
            .carddemo_commarea
            .set_cdemo_pgm_context(&literal(value));
    }

    /// `DFHCOMMAREA(from + 1:len)`: past EIBCALEN there are low-values.
    fn passed(&self, from: usize, len: usize) -> Vec<u8> {
        let given = self.commarea.iter().skip(from).copied();
        given.chain(std::iter::repeat(0)).take(len).collect()
    }

    /// RESP and RESP2 of a command into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) {
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        self.s.ws_misc_storage.set_ws_reas_cd(&literal(0));
    }

    /// WS-RESP-CD and WS-REAS-CD moved to ERROR-RESP and ERROR-RESP2: the
    /// nine digits, left-justified.
    fn show_resp(&mut self, resp: i32) {
        self.s
            .ws_misc_storage
            .set_error_resp(format!("{resp:09}").as_bytes());
        self.s.ws_misc_storage.set_error_resp2(b"000000000");
    }

    /// `INPUT-ERROR`.
    fn has_input_error(&self) -> bool {
        self.s.ws_misc_storage.ws_input_flag() == b"1"
    }

    /// `WS-EDIT-ACCT-FLAG`: 0 not ok, 1 valid, a space blank.
    fn acct_flag(&self) -> &[u8] {
        self.s.ws_misc_storage.ws_edit_acct_flag()
    }

    /// `WS-EDIT-CARD-FLAG`, likewise.
    fn card_flag(&self) -> &[u8] {
        self.s.ws_misc_storage.ws_edit_card_flag()
    }

    /// A message for the user, unless there is one already
    /// (`WS-ERROR-MSG-OFF`).
    fn message_if_off(&mut self, text: &[u8]) {
        let m = &mut self.s.ws_misc_storage;
        if m.ws_error_msg().iter().all(|&b| b == b' ') {
            m.set_ws_error_msg(text);
        }
    }

    /// A browse that failed: the message of the file error.
    fn read_failed(&mut self, resp: i32) {
        self.show_resp(resp);
        let m = &mut self.s.ws_misc_storage;
        m.set_error_opname(b"READ");
        m.set_error_file(self.s.ws_constants.lit_card_file());
        let error = m.ws_file_error_message().to_vec();
        m.set_ws_error_msg(&error);
    }

    /// The last program was this one: its screen is what came back.
    fn sent_by_itself(&self) -> bool {
        self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_constants.lit_thispgm()
    }

    /// `CA-FIRST-PAGE`.
    fn first_page(&self) -> bool {
        self.page() == 1
    }

    /// `WS-CA-SCREEN-NUM`.
    fn page(&self) -> i64 {
        self.s
            .ws_this_progcommarea
            .ws_ca_screen_num_stored()
            .whole()
    }

    /// ADD to it, or SUBTRACT: its one digit wraps.
    fn turn_page(&mut self, pages: i64) {
        let p = &mut self.s.ws_this_progcommarea;
        let page = p.ws_ca_screen_num_stored().operand() + pages;
        p.set_ws_ca_screen_num(&literal(page));
    }

    /// `CA-NEXT-PAGE-EXISTS`, or `CA-NEXT-PAGE-NOT-EXISTS` (low-values).
    fn set_next_page(&mut self, exists: bool) {
        let flag = if exists { b"Y" } else { b"\0" };
        self.s.ws_this_progcommarea.set_ws_ca_next_page_ind(flag);
    }

    /// `CA-LAST-PAGE-SHOWN` (0), or `CA-LAST-PAGE-NOT-SHOWN` (9).
    fn set_last_page_shown(&mut self, shown: bool) {
        self.s
            .ws_this_progcommarea
            .set_ws_ca_last_page_displayed(&literal(if shown { 0 } else { 9 }));
    }

    /// The browse starts at the card the page began with.
    fn start_at_first_card(&mut self) {
        let first = self.s.ws_this_progcommarea.ws_ca_first_card_num();
        self.s.ws_misc_storage.set_ws_card_rid_cardnum(first);
    }

    /// The card just read is the last (first) one of the page.
    fn card_is_last(&mut self) {
        let p = &mut self.s.ws_this_progcommarea;
        p.move_ws_ca_last_card_acct_id(&mut self.s.card_record.card_acct_id_stored());
        p.set_ws_ca_last_card_num(self.s.card_record.card_num());
    }

    fn card_is_first(&mut self) {
        let p = &mut self.s.ws_this_progcommarea;
        p.move_ws_ca_first_card_acct_id(&mut self.s.card_record.card_acct_id_stored());
        p.set_ws_ca_first_card_num(self.s.card_record.card_num());
    }

    /// The card just read goes on a line of the screen.
    fn show_card(&mut self, line: usize) {
        let card = &self.s.card_record;
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ws_row_card_num(line, card.card_num());
        p.set_ws_row_acctno(line, &card.card_acct_id_stored().bytes);
        p.set_ws_row_card_status(line, card.card_active_status());
    }

    /// STARTBR GTEQ at WS-CARD-RID-CARDNUM. (Nothing checks RESP: a browse
    /// that did not start fails at its first read.)
    fn start_browse(&mut self) {
        let resp = self.cics.startbr(
            self.s.ws_constants.lit_card_file(),
            self.s.ws_misc_storage.ws_card_rid_cardnum(),
            false,
        );
        self.responded(resp);
    }

    /// READNEXT, or READPREV, into CARD-RECORD.
    fn browse(&mut self, forward: bool) -> i32 {
        let mut key = self.s.ws_misc_storage.ws_card_rid_cardnum().to_vec();
        let file = self.s.ws_constants.lit_card_file();
        let into = self.s.card_record.as_bytes_mut();
        let resp = if forward {
            self.cics.readnext(file, into, &mut key)
        } else {
            self.cics.readprev(file, into, &mut key)
        };
        self.s.ws_misc_storage.set_ws_card_rid_cardnum(&key);
        self.responded(resp);
        resp
    }

    fn end_browse(&mut self) -> Result<(), Leave> {
        let resp = self.cics.endbr(self.s.ws_constants.lit_card_file());
        self.cics.unhandled(resp)?;
        Ok(())
    }

    /// The commarea as this program leaves it, the first page to come.
    fn start_afresh(&mut self) {
        self.s.carddemo_commarea.initialize();
        self.s.ws_this_progcommarea.initialize();
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(lit.lit_thistranid());
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_user_type(b"U");
        c.set_cdemo_pgm_context(&literal(0));
        c.set_cdemo_last_map(lit.lit_thismap());
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        self.s
            .ws_this_progcommarea
            .set_ws_ca_screen_num(&literal(1));
        self.set_last_page_shown(false);
    }

    /// XCTL to the program for the card on a line of the screen.
    fn go_to(&mut self, line: usize, program: &[u8]) -> Result<(), Leave> {
        let p = &self.s.ws_this_progcommarea;
        let mut acct = Field::new(Pic::new(11, 0, false, Usage::Display));
        move_alphanumeric(p.ws_row_acctno(line), &mut acct);
        let mut card = Field::new(Pic::new(16, 0, false, Usage::Display));
        move_alphanumeric(p.ws_row_card_num(line), &mut card);
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(lit.lit_thistranid());
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_user_type(b"U");
        c.set_cdemo_pgm_context(&literal(0));
        c.set_cdemo_last_map(lit.lit_thismap());
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        c.set_cdemo_acct_id(&acct);
        c.set_cdemo_card_num(&card);
        self.s.cc_work_areas.set_ccard_next_prog(program);
        let resp = self.cics.xctl(program, c.as_bytes());
        self.cics.unhandled(resp)?;
        Err(Leave::Ended)
    }

    /// `0000-MAIN` (`cbl/COCRDLIC.cbl:298-602`).
    ///
    /// ```text
    ///        0000-MAIN.
    ///
    ///            INITIALIZE CC-WORK-AREA
    ///                       WS-MISC-STORAGE
    ///                       WS-COMMAREA
    ///
    ///       *****************************************************************
    ///       * Store our context
    ///       *****************************************************************
    ///            MOVE LIT-THISTRANID       TO WS-TRANID
    ///       *****************************************************************
    ///       * Ensure error message is cleared                               *
    ///       *****************************************************************
    ///            SET WS-ERROR-MSG-OFF  TO TRUE
    ///       *****************************************************************
    ///       * Retrived passed data if  any. Initialize them if first run.
    ///       *****************************************************************
    ///            IF EIBCALEN = 0
    ///               INITIALIZE CARDDEMO-COMMAREA
    ///                          WS-THIS-PROGCOMMAREA
    ///               MOVE LIT-THISTRANID        TO CDEMO-FROM-TRANID
    ///               MOVE LIT-THISPGM           TO CDEMO-FROM-PROGRAM
    ///               SET CDEMO-USRTYP-USER      TO TRUE
    ///               SET CDEMO-PGM-ENTER        TO TRUE
    ///               MOVE LIT-THISMAP           TO CDEMO-LAST-MAP
    ///               MOVE LIT-THISMAPSET        TO CDEMO-LAST-MAPSET
    ///               SET CA-FIRST-PAGE          TO TRUE
    ///               SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    ///            ELSE
    ///               MOVE DFHCOMMAREA (1:LENGTH OF CARDDEMO-COMMAREA) TO
    ///                                 CARDDEMO-COMMAREA
    ///               MOVE DFHCOMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA )TO
    ///                                 WS-THIS-PROGCOMMAREA
    ///            END-IF
    ///       *****************************************************************
    ///       * If coming in from menu. Lets forget the past and start afresh *
    ///       *****************************************************************
    ///            IF (CDEMO-PGM-ENTER
    ///            AND CDEMO-FROM-PROGRAM NOT EQUAL LIT-THISPGM)
    ///                INITIALIZE WS-THIS-PROGCOMMAREA
    ///                SET CDEMO-PGM-ENTER      TO TRUE
    ///                MOVE LIT-THISMAP         TO CDEMO-LAST-MAP
    ///                SET CA-FIRST-PAGE        TO TRUE
    ///                SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    ///            END-IF
    ///
    ///       ******************************************************************
    ///       * Remap PFkeys as needed.
    ///       * Store the Mapped PF Key
    ///       *****************************************************************
    ///            PERFORM YYYY-STORE-PFKEY
    ///               THRU YYYY-STORE-PFKEY-EXIT
    ///
    ///       ******************************************************************
    ///       * If something is present in commarea
    ///       * and the from program is this program itself,
    ///       * read and edit the inputs given
    ///       *****************************************************************
    ///            IF  EIBCALEN > 0
    ///            AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    ///                PERFORM 2000-RECEIVE-MAP
    ///                THRU    2000-RECEIVE-MAP-EXIT
    ///
    ///            END-IF
    ///       *****************************************************************
    ///       * Check the mapped key  to see if its valid at this point       *
    ///       * F3    - Exit
    ///       * Enter - List of cards for current start key
    ///       * F8    - Page down
    ///       * F7    - Page up
    ///       *****************************************************************
    ///            SET PFK-INVALID TO TRUE
    ///            IF CCARD-AID-ENTER OR
    ///               CCARD-AID-PFK03 OR
    ///               CCARD-AID-PFK07 OR
    ///               CCARD-AID-PFK08
    ///                SET PFK-VALID TO TRUE
    ///            END-IF
    ///
    ///            IF PFK-INVALID
    ///               SET CCARD-AID-ENTER TO TRUE
    ///            END-IF
    ///       *****************************************************************
    ///       * If the user pressed PF3 go back to main menu
    ///       *****************************************************************
    ///            IF  (CCARD-AID-PFK03
    ///            AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM)
    ///               MOVE LIT-THISTRANID   TO CDEMO-FROM-TRANID
    ///               MOVE LIT-THISPGM      TO CDEMO-FROM-PROGRAM
    ///               SET  CDEMO-USRTYP-USER TO TRUE
    ///               SET  CDEMO-PGM-ENTER  TO TRUE
    ///               MOVE LIT-THISMAPSET   TO CDEMO-LAST-MAPSET
    ///               MOVE LIT-THISMAP      TO CDEMO-LAST-MAP
    ///               MOVE LIT-MENUPGM      TO CDEMO-TO-PROGRAM
    ///
    ///               MOVE LIT-MENUMAPSET   TO CCARD-NEXT-MAPSET
    ///               MOVE LIT-THISMAP      TO CCARD-NEXT-MAP
    ///               SET WS-EXIT-MESSAGE            TO TRUE
    ///
    ///       *       CALL MENU PROGRAM
    ///       *
    ///               SET CDEMO-PGM-ENTER   TO TRUE
    ///       *
    ///               EXEC CICS XCTL
    ///                         PROGRAM (LIT-MENUPGM)
    ///                         COMMAREA(CARDDEMO-COMMAREA)
    ///               END-EXEC
    ///            END-IF
    ///       *****************************************************************
    ///       * If the user did not press PF8, lets reset the last page flag
    ///       *****************************************************************
    ///            IF CCARD-AID-PFK08
    ///               CONTINUE
    ///            ELSE
    ///               SET CA-LAST-PAGE-NOT-SHOWN   TO TRUE
    ///            END-IF
    ///       *****************************************************************
    ///       * Now we decide what to do
    ///       *****************************************************************
    ///            EVALUATE TRUE
    ///                WHEN INPUT-ERROR
    ///       *****************************************************************
    ///       *        ASK FOR CORRECTIONS TO INPUTS
    ///       *****************************************************************
    ///                     MOVE WS-ERROR-MSG    TO CCARD-ERROR-MSG
    ///                     MOVE LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    ///                     MOVE LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    ///                     MOVE LIT-THISMAP     TO CDEMO-LAST-MAP
    ///
    ///                     MOVE LIT-THISPGM     TO CCARD-NEXT-PROG
    ///                     MOVE LIT-THISMAPSET  TO CCARD-NEXT-MAPSET
    ///                     MOVE LIT-THISMAP     TO CCARD-NEXT-MAP
    ///                     IF  NOT FLG-ACCTFILTER-NOT-OK
    ///                     AND NOT FLG-CARDFILTER-NOT-OK
    ///                        PERFORM 9000-READ-FORWARD
    ///                           THRU 9000-READ-FORWARD-EXIT
    ///                     END-IF
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP
    ///                     GO TO COMMON-RETURN
    ///                WHEN CCARD-AID-PFK07
    ///                     AND CA-FIRST-PAGE
    ///       *****************************************************************
    ///       *        PAGE UP - PF7 - BUT ALREADY ON FIRST PAGE
    ///       *****************************************************************
    ///                WHEN CCARD-AID-PFK07
    ///                     AND CA-FIRST-PAGE
    ///                     MOVE WS-CA-FIRST-CARD-NUM
    ///                                   TO WS-CARD-RID-CARDNUM
    ///       *             MOVE WS-CA-FIRST-CARD-ACCT-ID
    ///       *                           TO WS-CARD-RID-ACCT-ID
    ///                     PERFORM 9000-READ-FORWARD
    ///                        THRU 9000-READ-FORWARD-EXIT
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP
    ///                     GO TO COMMON-RETURN
    ///       *****************************************************************
    ///       *        BACK - PF3 IF WE CAME FROM SOME OTHER PROGRAM
    ///       *****************************************************************
    ///                WHEN CCARD-AID-PFK03
    ///                WHEN CDEMO-PGM-REENTER AND
    ///                     CDEMO-FROM-PROGRAM NOT EQUAL LIT-THISPGM
    ///
    ///                     INITIALIZE CARDDEMO-COMMAREA
    ///                                WS-THIS-PROGCOMMAREA
    ///                     MOVE LIT-THISTRANID      TO CDEMO-FROM-TRANID
    ///                     MOVE LIT-THISPGM         TO CDEMO-FROM-PROGRAM
    ///                     SET CDEMO-USRTYP-USER    TO TRUE
    ///                     SET CDEMO-PGM-ENTER      TO TRUE
    ///                     MOVE LIT-THISMAP         TO CDEMO-LAST-MAP
    ///                     MOVE LIT-THISMAPSET      TO CDEMO-LAST-MAPSET
    ///                     SET CA-FIRST-PAGE        TO TRUE
    ///                     SET CA-LAST-PAGE-NOT-SHOWN TO TRUE
    ///
    ///                     MOVE WS-CA-FIRST-CARD-NUM
    ///                                   TO WS-CARD-RID-CARDNUM
    ///       *             MOVE WS-CA-FIRST-CARD-ACCT-ID
    ///       *                           TO WS-CARD-RID-ACCT-ID
    ///
    ///                     PERFORM 9000-READ-FORWARD
    ///                        THRU 9000-READ-FORWARD-EXIT
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP
    ///                     GO TO COMMON-RETURN
    ///       *****************************************************************
    ///       *        PAGE DOWN
    ///       *****************************************************************
    ///                WHEN CCARD-AID-PFK08
    ///                     AND CA-NEXT-PAGE-EXISTS
    ///                     MOVE WS-CA-LAST-CARD-NUM
    ///                                   TO WS-CARD-RID-CARDNUM
    ///       *             MOVE WS-CA-LAST-CARD-ACCT-ID
    ///       *                           TO WS-CARD-RID-ACCT-ID
    ///                     ADD   +1       TO WS-CA-SCREEN-NUM
    ///                     PERFORM 9000-READ-FORWARD
    ///                        THRU 9000-READ-FORWARD-EXIT
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP-EXIT
    ///                     GO TO COMMON-RETURN
    ///       *****************************************************************
    ///       *        PAGE UP
    ///       *****************************************************************
    ///                WHEN CCARD-AID-PFK07
    ///                     AND NOT CA-FIRST-PAGE
    ///
    ///                     MOVE WS-CA-FIRST-CARD-NUM
    ///                                   TO WS-CARD-RID-CARDNUM
    ///       *             MOVE WS-CA-FIRST-CARD-ACCT-ID
    ///       *                           TO WS-CARD-RID-ACCT-ID
    ///                     SUBTRACT 1    FROM WS-CA-SCREEN-NUM
    ///                     PERFORM 9100-READ-BACKWARDS
    ///                        THRU 9100-READ-BACKWARDS-EXIT
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP-EXIT
    ///                     GO TO COMMON-RETURN
    ///       *****************************************************************
    ///       *        TRANSFER TO CARD DETAIL VIEW
    ///       *****************************************************************
    ///                WHEN CCARD-AID-ENTER
    ///                 AND VIEW-REQUESTED-ON(I-SELECTED)
    ///                 AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    ///                    MOVE LIT-THISTRANID    TO CDEMO-FROM-TRANID
    ///                    MOVE LIT-THISPGM       TO CDEMO-FROM-PROGRAM
    ///                    SET  CDEMO-USRTYP-USER TO TRUE
    ///                    SET  CDEMO-PGM-ENTER   TO TRUE
    ///                    MOVE LIT-THISMAPSET    TO CDEMO-LAST-MAPSET
    ///                    MOVE LIT-THISMAP       TO CDEMO-LAST-MAP
    ///                    MOVE LIT-CARDDTLPGM    TO CCARD-NEXT-PROG
    ///
    ///                    MOVE LIT-CARDDTLMAPSET TO CCARD-NEXT-MAPSET
    ///                    MOVE LIT-CARDDTLMAP    TO CCARD-NEXT-MAP
    ///
    ///                    MOVE WS-ROW-ACCTNO (I-SELECTED)
    ///                                           TO CDEMO-ACCT-ID
    ///                    MOVE WS-ROW-CARD-NUM (I-SELECTED)
    ///                                           TO CDEMO-CARD-NUM
    ///
    ///       *            CALL CARD DETAIL PROGRAM
    ///       *
    ///                    EXEC CICS XCTL
    ///                         PROGRAM (CCARD-NEXT-PROG)
    ///                         COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///       *****************************************************************
    ///       *        TRANSFER TO CARD UPDATED PROGRAM
    ///       *****************************************************************
    ///                WHEN CCARD-AID-ENTER
    ///                 AND UPDATE-REQUESTED-ON(I-SELECTED)
    ///                 AND CDEMO-FROM-PROGRAM  EQUAL LIT-THISPGM
    ///                    MOVE LIT-THISTRANID    TO CDEMO-FROM-TRANID
    ///                    MOVE LIT-THISPGM       TO CDEMO-FROM-PROGRAM
    ///                    SET  CDEMO-USRTYP-USER TO TRUE
    ///                    SET  CDEMO-PGM-ENTER   TO TRUE
    ///                    MOVE LIT-THISMAPSET    TO CDEMO-LAST-MAPSET
    ///                    MOVE LIT-THISMAP       TO CDEMO-LAST-MAP
    ///                    MOVE LIT-CARDUPDPGM    TO CCARD-NEXT-PROG
    ///
    ///                    MOVE LIT-CARDUPDMAPSET TO CCARD-NEXT-MAPSET
    ///                    MOVE LIT-CARDUPDMAP    TO CCARD-NEXT-MAP
    ///
    ///                    MOVE WS-ROW-ACCTNO (I-SELECTED)
    ///                                           TO CDEMO-ACCT-ID
    ///                    MOVE WS-ROW-CARD-NUM (I-SELECTED)
    ///                                           TO CDEMO-CARD-NUM
    ///
    ///       *            CALL CARD UPDATE PROGRAM
    ///       *
    ///                    EXEC CICS XCTL
    ///                         PROGRAM (CCARD-NEXT-PROG)
    ///                         COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///
    ///       *****************************************************************
    ///                WHEN OTHER
    ///       *****************************************************************
    ///                     MOVE WS-CA-FIRST-CARD-NUM
    ///                                   TO WS-CARD-RID-CARDNUM
    ///       *             MOVE WS-CA-FIRST-CARD-ACCT-ID
    ///       *                           TO WS-CARD-RID-ACCT-ID
    ///                     PERFORM 9000-READ-FORWARD
    ///                        THRU 9000-READ-FORWARD-EXIT
    ///                     PERFORM 1000-SEND-MAP
    ///                        THRU 1000-SEND-MAP
    ///                     GO TO COMMON-RETURN
    ///            END-EVALUATE
    ///
    ///       * If we had an error setup error message to display and return
    ///            IF INPUT-ERROR
    ///               MOVE WS-ERROR-MSG   TO CCARD-ERROR-MSG
    ///               MOVE LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    ///               MOVE LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    ///               MOVE LIT-THISMAP     TO CDEMO-LAST-MAP
    ///
    ///               MOVE LIT-THISPGM     TO CCARD-NEXT-PROG
    ///               MOVE LIT-THISMAPSET  TO CCARD-NEXT-MAPSET
    ///               MOVE LIT-THISMAP     TO CCARD-NEXT-MAP
    ///       *       PERFORM 1000-SEND-MAP
    ///       *          THRU 1000-SEND-MAP
    ///               GO TO COMMON-RETURN
    ///            END-IF
    ///
    ///            MOVE LIT-THISPGM        TO CCARD-NEXT-PROG
    ///            GO TO COMMON-RETURN
    ///            .
    /// ```
    fn p0000_main(&mut self) -> Result<(), Leave> {
        // CC-WORK-AREA is all of CC-WORK-AREAS.
        self.s.cc_work_areas.initialize();
        self.s.ws_misc_storage.initialize();
        self.s.ws_commarea.initialize();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_tranid(self.s.ws_constants.lit_thistranid());
        m.set_ws_error_msg(b" ");

        let calen = self.cics.eib.calen();
        if calen == 0 {
            self.start_afresh();
        } else {
            let first = self.passed(0, CarddemoCommarea::LEN);
            let second = self.passed(CarddemoCommarea::LEN, WsThisProgcommarea::LEN);
            self.s.carddemo_commarea.set_carddemo_commarea(&first);
            self.s
                .ws_this_progcommarea
                .as_bytes_mut()
                .copy_from_slice(&second);
        }

        // From the menu: the page shown before is forgotten.
        if self.context() == 0 && !self.sent_by_itself() {
            self.s.ws_this_progcommarea.initialize();
            self.set_context(0);
            self.s
                .carddemo_commarea
                .set_cdemo_last_map(self.s.ws_constants.lit_thismap());
            self.s
                .ws_this_progcommarea
                .set_ws_ca_screen_num(&literal(1));
            self.set_last_page_shown(false);
        }

        self.yyyy_store_pfkey()?;
        if calen > 0 && self.sent_by_itself() {
            self.p2000_receive_map()?;
        }

        // Any key but ENTER, PF3, PF7 and PF8 is taken for ENTER.
        let key = match self.s.cc_work_areas.ccard_aid() {
            b"PFK03" => "PFK03",
            b"PFK07" => "PFK07",
            b"PFK08" => "PFK08",
            _ => "ENTER",
        };
        self.s.cc_work_areas.set_ccard_aid(key.as_bytes());

        if key == "PFK03" && self.sent_by_itself() {
            let lit = &self.s.ws_constants;
            let c = &mut self.s.carddemo_commarea;
            c.set_cdemo_from_tranid(lit.lit_thistranid());
            c.set_cdemo_from_program(lit.lit_thispgm());
            c.set_cdemo_user_type(b"U");
            c.set_cdemo_pgm_context(&literal(0));
            c.set_cdemo_last_map(lit.lit_thismap());
            c.set_cdemo_last_mapset(lit.lit_thismapset());
            c.set_cdemo_to_program(lit.lit_menupgm());
            let w = &mut self.s.cc_work_areas;
            w.set_ccard_next_mapset(lit.lit_menumapset());
            w.set_ccard_next_map(lit.lit_thismap());
            self.s
                .ws_misc_storage
                .set_ws_error_msg(b"PF03 PRESSED.EXITING");
            let resp = self.cics.xctl(lit.lit_menupgm(), c.as_bytes());
            self.cics.unhandled(resp)?;
            return Err(Leave::Ended);
        }
        if key != "PFK08" {
            self.set_last_page_shown(false);
        }

        // I-SELECTED, the last line with an S or a U on it, and which. (With
        // none, VIEW-REQUESTED-ON(0) looks at a byte of a packed number.)
        let m = &self.s.ws_misc_storage;
        let selected = (1..=LINES)
            .rev()
            .map(|line| (line, m.ws_edit_select(line)[0]))
            .find(|(_, action)| matches!(action, b'S' | b'U'))
            .filter(|_| key == "ENTER" && self.sent_by_itself());
        if self.has_input_error() {
            let lit = &self.s.ws_constants;
            let w = &mut self.s.cc_work_areas;
            w.set_ccard_error_msg(self.s.ws_misc_storage.ws_error_msg());
            w.set_ccard_next_prog(lit.lit_thispgm());
            w.set_ccard_next_mapset(lit.lit_thismapset());
            w.set_ccard_next_map(lit.lit_thismap());
            let c = &mut self.s.carddemo_commarea;
            c.set_cdemo_from_program(lit.lit_thispgm());
            c.set_cdemo_last_mapset(lit.lit_thismapset());
            c.set_cdemo_last_map(lit.lit_thismap());
            if self.acct_flag() != b"0" && self.card_flag() != b"0" {
                self.p9000_read_forward()?;
            }
        } else if key == "PFK07" && self.first_page() {
            self.start_at_first_card();
            self.p9000_read_forward()?;
        } else if key == "PFK03" || (self.context() == 1 && !self.sent_by_itself()) {
            self.start_afresh();
            self.start_at_first_card();
            self.p9000_read_forward()?;
        } else if key == "PFK08" && self.s.ws_this_progcommarea.ws_ca_next_page_ind() == b"Y" {
            let last = self.s.ws_this_progcommarea.ws_ca_last_card_num();
            self.s.ws_misc_storage.set_ws_card_rid_cardnum(last);
            self.turn_page(1);
            self.p9000_read_forward()?;
        } else if key == "PFK07" {
            self.start_at_first_card();
            self.turn_page(-1);
            self.p9100_read_backwards()?;
            self.p9100_read_backwards_exit()?;
        } else if let Some((line, action)) = selected {
            let lit = &self.s.ws_constants;
            let program = match action {
                b'S' => lit.lit_carddtlpgm().to_vec(),
                _ => lit.lit_cardupdpgm().to_vec(),
            };
            return self.go_to(line, &program);
        } else {
            self.start_at_first_card();
            self.p9000_read_forward()?;
        }
        // Every arm that does not leave for a program sends the screen and
        // ends the task: what follows the EVALUATE is never reached.
        self.p1000_send_map()?;
        self.common_return()
    }

    /// `COMMON-RETURN` (`cbl/COCRDLIC.cbl:604-620`).
    ///
    /// ```text
    ///        COMMON-RETURN.
    ///            MOVE  LIT-THISTRANID TO CDEMO-FROM-TRANID
    ///            MOVE  LIT-THISPGM     TO CDEMO-FROM-PROGRAM
    ///            MOVE  LIT-THISMAPSET  TO CDEMO-LAST-MAPSET
    ///            MOVE  LIT-THISMAP     TO CDEMO-LAST-MAP
    ///            MOVE  CARDDEMO-COMMAREA    TO WS-COMMAREA
    ///            MOVE  WS-THIS-PROGCOMMAREA TO
    ///                   WS-COMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA )
    ///
    ///
    ///            EXEC CICS RETURN
    ///                 TRANSID (LIT-THISTRANID)
    ///                 COMMAREA (WS-COMMAREA)
    ///                 LENGTH(LENGTH OF WS-COMMAREA)
    ///            END-EXEC
    ///            .
    /// ```
    fn common_return(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_constants;
        let c = &mut self.s.carddemo_commarea;
        c.set_cdemo_from_tranid(lit.lit_thistranid());
        c.set_cdemo_from_program(lit.lit_thispgm());
        c.set_cdemo_last_mapset(lit.lit_thismapset());
        c.set_cdemo_last_map(lit.lit_thismap());
        let mut area = c.as_bytes().to_vec();
        area.extend_from_slice(self.s.ws_this_progcommarea.as_bytes());
        self.s.ws_commarea.set_ws_commarea(&area);
        self.cics
            .return_(Some(lit.lit_thistranid()), self.s.ws_commarea.as_bytes())?;
        Err(Leave::Ended)
    }

    /// `1000-SEND-MAP` (`cbl/COCRDLIC.cbl:624-637`).
    ///
    /// ```text
    ///        1000-SEND-MAP.
    ///            PERFORM 1100-SCREEN-INIT
    ///               THRU 1100-SCREEN-INIT-EXIT
    ///            PERFORM 1200-SCREEN-ARRAY-INIT
    ///               THRU 1200-SCREEN-ARRAY-INIT-EXIT
    ///            PERFORM 1250-SETUP-ARRAY-ATTRIBS
    ///               THRU 1250-SETUP-ARRAY-ATTRIBS-EXIT
    ///            PERFORM 1300-SETUP-SCREEN-ATTRS
    ///               THRU 1300-SETUP-SCREEN-ATTRS-EXIT
    ///            PERFORM 1400-SETUP-MESSAGE
    ///               THRU 1400-SETUP-MESSAGE-EXIT
    ///            PERFORM 1500-SEND-SCREEN
    ///               THRU 1500-SEND-SCREEN-EXIT
    ///            .
    /// ```
    fn p1000_send_map(&mut self) -> Result<(), Leave> {
        self.p1100_screen_init()?;
        self.p1200_screen_array_init()?;
        self.p1250_setup_array_attribs()?;
        self.p1300_setup_screen_attrs()?;
        self.p1400_setup_message()?;
        self.p1500_send_screen()
    }

    /// `1100-SCREEN-INIT` (`cbl/COCRDLIC.cbl:642-672`).
    ///
    /// ```text
    ///        1100-SCREEN-INIT.
    ///            MOVE LOW-VALUES             TO CCRDLIAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01           TO TITLE01O OF CCRDLIAO
    ///            MOVE CCDA-TITLE02           TO TITLE02O OF CCRDLIAO
    ///            MOVE LIT-THISTRANID         TO TRNNAMEO OF CCRDLIAO
    ///            MOVE LIT-THISPGM            TO PGMNAMEO OF CCRDLIAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE  TO WS-CURDATE-DATA
    ///
    ///            MOVE WS-CURDATE-MONTH       TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY         TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)   TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY    TO CURDATEO OF CCRDLIAO
    ///
    ///            MOVE WS-CURTIME-HOURS       TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE      TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND      TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS    TO CURTIMEO OF CCRDLIAO
    ///       *    PAGE NUMBER
    ///       *
    ///            MOVE WS-CA-SCREEN-NUM       TO PAGENOO  OF CCRDLIAO
    ///
    ///            SET WS-NO-INFO-MESSAGE      TO TRUE
    ///            MOVE WS-INFO-MSG            TO INFOMSGO OF CCRDLIAO
    ///            MOVE DFHBMDAR               TO INFOMSGC OF CCRDLIAO
    ///            .
    /// ```
    fn p1100_screen_init(&mut self) -> Result<(), Leave> {
        self.out(|o| o.as_bytes_mut().fill(0));
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_constants.lit_thistranid().to_vec();
        let pgmname = self.s.ws_constants.lit_thispgm().to_vec();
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
        let page = self.s.ws_this_progcommarea.ws_ca_screen_num_stored();
        self.s.ws_misc_storage.set_ws_info_msg(b" ");
        self.out(|o| {
            o.set_pagenoo(&page.bytes);
            o.set_infomsgo(b" ");
            o.set_infomsgc(DFHBMDAR);
        });
        Ok(())
    }

    /// `1200-SCREEN-ARRAY-INIT` (`cbl/COCRDLIC.cbl:678-743`).
    ///
    /// ```text
    ///        1200-SCREEN-ARRAY-INIT.
    ///       *    USE REDEFINES AND CLEAN UP REPETITIVE CODE !!
    ///            IF   WS-EACH-CARD(1)            EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(1)       TO CRDSEL1O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(1)        TO ACCTNO1O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(1)      TO CRDNUM1O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(1)   TO CRDSTS1O OF CCRDLIAO
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(2)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(2)       TO CRDSEL2O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(2)        TO ACCTNO2O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(2)      TO CRDNUM2O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(2)   TO CRDSTS2O OF CCRDLIAO
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(3)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(3)       TO CRDSEL3O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(3)        TO ACCTNO3O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(3)      TO CRDNUM3O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(3)   TO CRDSTS3O OF CCRDLIAO
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(4)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(4)       TO CRDSEL4O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(4)        TO ACCTNO4O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(4)      TO CRDNUM4O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(4)   TO CRDSTS4O OF CCRDLIAO
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(5)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(5)       TO CRDSEL5O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(5)        TO ACCTNO5O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(5)      TO CRDNUM5O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(5)   TO CRDSTS5O OF CCRDLIAO
    ///            END-IF
    ///
    ///
    ///            IF   WS-EACH-CARD(6)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(6)       TO CRDSEL6O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(6)        TO ACCTNO6O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(6)      TO CRDNUM6O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(6)   TO CRDSTS6O OF CCRDLIAO
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(7)        EQUAL LOW-VALUES
    ///               CONTINUE
    ///            ELSE
    ///               MOVE WS-EDIT-SELECT(7)       TO CRDSEL7O OF CCRDLIAO
    ///               MOVE WS-ROW-ACCTNO(7)        TO ACCTNO7O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-NUM(7)      TO CRDNUM7O OF CCRDLIAO
    ///               MOVE WS-ROW-CARD-STATUS(7)   TO CRDSTS7O OF CCRDLIAO
    ///            END-IF
    ///            .
    /// ```
    fn p1200_screen_array_init(&mut self) -> Result<(), Leave> {
        for (n, row) in ROWS.iter().enumerate() {
            let p = &self.s.ws_this_progcommarea;
            if p.ws_each_card(n + 1).iter().all(|&b| b == 0) {
                continue;
            }
            let values = [
                self.s.ws_misc_storage.ws_edit_select(n + 1).to_vec(),
                p.ws_row_acctno(n + 1).to_vec(),
                p.ws_row_card_num(n + 1).to_vec(),
                p.ws_row_card_status(n + 1).to_vec(),
            ];
            self.out(|o| {
                for (set, value) in row.shown.iter().zip(&values) {
                    set(o, value);
                }
            });
        }
        Ok(())
    }

    /// `1250-SETUP-ARRAY-ATTRIBS` (`cbl/COCRDLIC.cbl:748-832`).
    ///
    /// ```text
    ///        1250-SETUP-ARRAY-ATTRIBS.
    ///       *    USE REDEFINES AND CLEAN UP REPETITIVE CODE !!
    ///
    ///            IF   WS-EACH-CARD(1)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRF                TO CRDSEL1A OF CCRDLIAI
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(1) = '1'
    ///                  MOVE DFHRED               TO CRDSEL1C OF CCRDLIAO
    ///                  IF WS-EDIT-SELECT(1) = SPACE OR LOW-VALUES
    ///                     MOVE '*'               TO CRDSEL1O OF CCRDLIAO
    ///                  END-IF
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL1A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(2)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL2A OF CCRDLIAI
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(2) = '1'
    ///                  MOVE DFHRED               TO CRDSEL2C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL2L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL2A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(3)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL3A OF CCRDLIAI
    ///
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(3) = '1'
    ///                  MOVE DFHRED               TO CRDSEL3C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL3L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL3A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(4)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL4A OF CCRDLIAI
    ///               I
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(4) = '1'
    ///                  MOVE DFHRED               TO CRDSEL4C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL4L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL4A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(5)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL5A OF CCRDLIAI
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(5) = '1'
    ///                  MOVE DFHRED               TO CRDSEL5C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL5L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL5A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(6)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL6A OF CCRDLIAI
    ///
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(6) = '1'
    ///                  MOVE DFHRED               TO CRDSEL6C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL6L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL6A OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF   WS-EACH-CARD(7)            EQUAL LOW-VALUES
    ///            OR   FLG-PROTECT-SELECT-ROWS-YES
    ///               MOVE DFHBMPRO                TO CRDSEL7A OF CCRDLIAI
    ///            ELSE
    ///               IF WS-ROW-CRDSELECT-ERROR(7) = '1'
    ///                  MOVE DFHRED               TO CRDSEL7C OF CCRDLIAO
    ///                  MOVE -1                   TO CRDSEL7L OF CCRDLIAI
    ///               END-IF
    ///               MOVE DFHBMFSE                TO CRDSEL7A OF CCRDLIAI
    ///            END-IF
    ///            .
    /// ```
    fn p1250_setup_array_attribs(&mut self) -> Result<(), Leave> {
        // The source writes the seven lines out; the first differs.
        for (n, row) in ROWS.iter().enumerate() {
            let m = &self.s.ws_misc_storage;
            let card = self.s.ws_this_progcommarea.ws_each_card(n + 1);
            if card.iter().all(|&b| b == 0) || m.flg_protect_select_rows() == b"1" {
                let protected = if n == 0 { DFHBMPRF } else { DFHBMPRO };
                (row.attribute)(&mut self.s.ccrdliai, protected);
                continue;
            }
            if m.ws_row_crdselect_error(n + 1) == b"1" {
                let nothing = blank(m.ws_edit_select(n + 1));
                self.out(|o| {
                    (row.colour)(o, DFHRED);
                    if n == 0 && nothing {
                        (row.shown[0])(o, b"*");
                    }
                });
                if n > 0 {
                    (row.cursor)(&mut self.s.ccrdliai, &literal(-1));
                }
            }
            (row.attribute)(&mut self.s.ccrdliai, DFHBMFSE);
        }
        Ok(())
    }

    /// `1300-SETUP-SCREEN-ATTRS` (`cbl/COCRDLIC.cbl:837-889`).
    ///
    /// ```text
    ///        1300-SETUP-SCREEN-ATTRS.
    ///       *    INITIALIZE SEARCH CRITERIA
    ///            IF EIBCALEN = 0
    ///            OR (CDEMO-PGM-ENTER
    ///            AND CDEMO-FROM-PROGRAM = LIT-MENUPGM)
    ///               CONTINUE
    ///            ELSE
    ///               EVALUATE TRUE
    ///                   WHEN FLG-ACCTFILTER-ISVALID
    ///                   WHEN FLG-ACCTFILTER-NOT-OK
    ///                      MOVE CC-ACCT-ID   TO ACCTSIDO OF CCRDLIAO
    ///                      MOVE DFHBMFSE     TO ACCTSIDA OF CCRDLIAI
    ///                   WHEN CDEMO-ACCT-ID = 0
    ///                      MOVE LOW-VALUES   TO ACCTSIDO OF CCRDLIAO
    ///                   WHEN OTHER
    ///                     MOVE CDEMO-ACCT-ID TO ACCTSIDO OF CCRDLIAO
    ///                     MOVE DFHBMFSE      TO ACCTSIDA OF CCRDLIAI
    ///               END-EVALUATE
    ///
    ///               EVALUATE TRUE
    ///                   WHEN FLG-CARDFILTER-ISVALID
    ///                   WHEN FLG-CARDFILTER-NOT-OK
    ///                      MOVE CC-CARD-NUM  TO CARDSIDO OF CCRDLIAO
    ///                      MOVE DFHBMFSE     TO CARDSIDA OF CCRDLIAI
    ///                   WHEN CDEMO-CARD-NUM = 0
    ///                      MOVE LOW-VALUES   TO CARDSIDO OF CCRDLIAO
    ///                   WHEN OTHER
    ///                     MOVE CDEMO-CARD-NUM
    ///                                        TO CARDSIDO OF CCRDLIAO
    ///                     MOVE DFHBMFSE      TO CARDSIDA OF CCRDLIAI
    ///               END-EVALUATE
    ///            END-IF
    ///
    ///       *    POSITION CURSOR
    ///
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               MOVE  DFHRED             TO ACCTSIDC OF CCRDLIAO
    ///               MOVE  -1                 TO ACCTSIDL OF CCRDLIAI
    ///            END-IF
    ///
    ///            IF FLG-CARDFILTER-NOT-OK
    ///               MOVE  DFHRED             TO CARDSIDC OF CCRDLIAO
    ///               MOVE  -1                 TO CARDSIDL OF CCRDLIAI
    ///            END-IF
    ///
    ///       *    IF NO ERRORS POSITION CURSOR AT ACCTID
    ///
    ///            IF INPUT-OK
    ///              MOVE   -1                 TO ACCTSIDL OF CCRDLIAI
    ///            END-IF
    ///
    ///
    ///            .
    /// ```
    fn p1300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        let c = &self.s.carddemo_commarea;
        let from_menu = c.cdemo_from_program() == self.s.ws_constants.lit_menupgm();
        if self.cics.eib.calen() != 0 && !(self.context() == 0 && from_menu) {
            let (acct, card) = (c.cdemo_acct_id_stored(), c.cdemo_card_num_stored());
            let w = &self.s.cc_work_areas;
            let shown = |flag: &[u8], typed: &[u8], held: &Stored| match flag {
                b"0" | b"1" => Some(typed.to_vec()),
                _ if held.whole() == 0 => None,
                _ => Some(held.bytes.clone()),
            };
            let acct = shown(self.acct_flag(), w.cc_acct_id(), &acct);
            let card = shown(self.card_flag(), w.cc_card_num(), &card);
            if acct.is_some() {
                self.s.ccrdliai.set_acctsida(DFHBMFSE);
            }
            if card.is_some() {
                self.s.ccrdliai.set_cardsida(DFHBMFSE);
            }
            self.out(|o| {
                o.set_acctsido(&acct.unwrap_or(vec![0; 11]));
                o.set_cardsido(&card.unwrap_or(vec![0; 16]));
            });
        }

        if self.acct_flag() == b"0" {
            self.out(|o| o.set_acctsidc(DFHRED));
            self.s.ccrdliai.set_acctsidl(&literal(-1));
        }
        if self.card_flag() == b"0" {
            self.out(|o| o.set_cardsidc(DFHRED));
            self.s.ccrdliai.set_cardsidl(&literal(-1));
        }
        if !self.has_input_error() {
            self.s.ccrdliai.set_acctsidl(&literal(-1));
        }
        Ok(())
    }

    /// `1400-SETUP-MESSAGE` (`cbl/COCRDLIC.cbl:895-932`).
    ///
    /// ```text
    ///        1400-SETUP-MESSAGE.
    ///       *    SETUP MESSAGE
    ///            EVALUATE TRUE
    ///                 WHEN FLG-ACCTFILTER-NOT-OK
    ///                 WHEN FLG-CARDFILTER-NOT-OK
    ///                   CONTINUE
    ///                 WHEN CCARD-AID-PFK07
    ///                     AND CA-FIRST-PAGE
    ///                   MOVE 'NO PREVIOUS PAGES TO DISPLAY'
    ///                   TO WS-ERROR-MSG
    ///                 WHEN CCARD-AID-PFK08
    ///                  AND CA-NEXT-PAGE-NOT-EXISTS
    ///                  AND CA-LAST-PAGE-SHOWN
    ///                   MOVE 'NO MORE PAGES TO DISPLAY'
    ///                   TO WS-ERROR-MSG
    ///                 WHEN CCARD-AID-PFK08
    ///                  AND CA-NEXT-PAGE-NOT-EXISTS
    ///                   SET WS-INFORM-REC-ACTIONS TO TRUE
    ///                   IF  CA-LAST-PAGE-NOT-SHOWN
    ///                   AND CA-NEXT-PAGE-NOT-EXISTS
    ///                       SET CA-LAST-PAGE-SHOWN TO TRUE
    ///                   END-IF
    ///                 WHEN WS-NO-INFO-MESSAGE
    ///                 WHEN CA-NEXT-PAGE-EXISTS
    ///                   SET WS-INFORM-REC-ACTIONS TO TRUE
    ///                 WHEN OTHER
    ///                    SET WS-NO-INFO-MESSAGE TO TRUE
    ///            END-EVALUATE
    ///
    ///            MOVE WS-ERROR-MSG          TO ERRMSGO OF CCRDLIAO
    ///
    ///            IF  NOT WS-NO-INFO-MESSAGE
    ///            AND NOT WS-NO-RECORDS-FOUND
    ///               MOVE WS-INFO-MSG        TO INFOMSGO OF CCRDLIAO
    ///               MOVE DFHNEUTR           TO INFOMSGC OF CCRDLIAO
    ///            END-IF
    ///
    ///            .
    /// ```
    fn p1400_setup_message(&mut self) -> Result<(), Leave> {
        const ACTIONS: &[u8] = b"TYPE S FOR DETAIL, U TO UPDATE ANY RECORD";
        let p = &self.s.ws_this_progcommarea;
        let no_next_page = p.ws_ca_next_page_ind() == b"\0";
        let last_page = p.ws_ca_last_page_displayed_stored().whole();
        let key = self.s.cc_work_areas.ccard_aid().to_vec();
        let first_page = self.first_page();
        let filter_not_ok = self.acct_flag() == b"0" || self.card_flag() == b"0";
        let m = &mut self.s.ws_misc_storage;
        if filter_not_ok {
            // The message says which.
        } else if key == b"PFK07" && first_page {
            m.set_ws_error_msg(b"NO PREVIOUS PAGES TO DISPLAY");
        } else if key == b"PFK08" && no_next_page && last_page == 0 {
            m.set_ws_error_msg(b"NO MORE PAGES TO DISPLAY");
        } else {
            // 1100-SCREEN-INIT blanked WS-INFO-MSG, so WHEN OTHER, which
            // would blank it, is never reached.
            m.set_ws_info_msg(ACTIONS);
            if key == b"PFK08" && no_next_page && last_page == 9 {
                self.set_last_page_shown(true);
            }
        }

        let m = &self.s.ws_misc_storage;
        let (error, info) = (m.ws_error_msg().to_vec(), m.ws_info_msg().to_vec());
        self.out(|o| {
            o.set_errmsgo(&error);
            if !blank(&info) && !error.starts_with(NO_RECORDS_FOUND) {
                o.set_infomsgo(&info);
                o.set_infomsgc(DFHNEUTR);
            }
        });
        Ok(())
    }

    /// `1500-SEND-SCREEN` (`cbl/COCRDLIC.cbl:938-947`).
    ///
    /// ```text
    ///        1500-SEND-SCREEN.
    ///            EXEC CICS SEND MAP(LIT-THISMAP)
    ///                           MAPSET(LIT-THISMAPSET)
    ///                           FROM(CCRDLIAO)
    ///                           CURSOR
    ///                           ERASE
    ///                           RESP(WS-RESP-CD)
    ///                           FREEKB
    ///            END-EXEC
    ///            .
    /// ```
    fn p1500_send_screen(&mut self) -> Result<(), Leave> {
        let from = self.s.ccrdliao();
        let resp = self.cics.send_map(
            self.s.ws_constants.lit_thismap(),
            self.s.ws_constants.lit_thismapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `2000-RECEIVE-MAP` (`cbl/COCRDLIC.cbl:951-957`).
    ///
    /// ```text
    ///        2000-RECEIVE-MAP.
    ///            PERFORM 2100-RECEIVE-SCREEN
    ///               THRU 2100-RECEIVE-SCREEN-EXIT
    ///
    ///            PERFORM 2200-EDIT-INPUTS
    ///             THRU   2200-EDIT-INPUTS-EXIT
    ///            .
    /// ```
    fn p2000_receive_map(&mut self) -> Result<(), Leave> {
        self.p2100_receive_screen()?;
        self.p2200_edit_inputs()
    }

    /// `2100-RECEIVE-SCREEN` (`cbl/COCRDLIC.cbl:962-979`).
    ///
    /// ```text
    ///        2100-RECEIVE-SCREEN.
    ///            EXEC CICS RECEIVE MAP(LIT-THISMAP)
    ///                           MAPSET(LIT-THISMAPSET)
    ///                           INTO(CCRDLIAI)
    ///                           RESP(WS-RESP-CD)
    ///            END-EXEC
    ///
    ///            MOVE ACCTSIDI OF CCRDLIAI  TO CC-ACCT-ID
    ///            MOVE CARDSIDI OF CCRDLIAI  TO CC-CARD-NUM
    ///
    ///            MOVE CRDSEL1I OF CCRDLIAI  TO WS-EDIT-SELECT(1)
    ///            MOVE CRDSEL2I OF CCRDLIAI  TO WS-EDIT-SELECT(2)
    ///            MOVE CRDSEL3I OF CCRDLIAI  TO WS-EDIT-SELECT(3)
    ///            MOVE CRDSEL4I OF CCRDLIAI  TO WS-EDIT-SELECT(4)
    ///            MOVE CRDSEL5I OF CCRDLIAI  TO WS-EDIT-SELECT(5)
    ///            MOVE CRDSEL6I OF CCRDLIAI  TO WS-EDIT-SELECT(6)
    ///            MOVE CRDSEL7I OF CCRDLIAI  TO WS-EDIT-SELECT(7)
    ///            .
    /// ```
    fn p2100_receive_screen(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_constants.lit_thismap(),
            self.s.ws_constants.lit_thismapset(),
            self.s.ccrdliai.as_bytes_mut(),
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        let i = &self.s.ccrdliai;
        self.s.cc_work_areas.set_cc_acct_id(i.acctsidi());
        self.s.cc_work_areas.set_cc_card_num(i.cardsidi());
        for (n, row) in ROWS.iter().enumerate() {
            self.s
                .ws_misc_storage
                .set_ws_edit_select(n + 1, (row.typed)(i));
        }
        Ok(())
    }

    /// `2200-EDIT-INPUTS` (`cbl/COCRDLIC.cbl:985-997`).
    ///
    /// ```text
    ///        2200-EDIT-INPUTS.
    ///            SET INPUT-OK                   TO TRUE
    ///            SET FLG-PROTECT-SELECT-ROWS-NO TO TRUE
    ///
    ///            PERFORM 2210-EDIT-ACCOUNT
    ///               THRU 2210-EDIT-ACCOUNT-EXIT
    ///
    ///            PERFORM 2220-EDIT-CARD
    ///               THRU 2220-EDIT-CARD-EXIT
    ///
    ///            PERFORM 2250-EDIT-ARRAY
    ///               THRU 2250-EDIT-ARRAY-EXIT
    ///            .
    /// ```
    fn p2200_edit_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        self.s.ws_misc_storage.set_flg_protect_select_rows(b"0");
        self.p2210_edit_account()?;
        self.p2220_edit_card()?;
        self.p2250_edit_array()
    }

    /// `2210-EDIT-ACCOUNT` (`cbl/COCRDLIC.cbl:1003-1030`).
    ///
    /// ```text
    ///        2210-EDIT-ACCOUNT.
    ///            SET FLG-ACCTFILTER-BLANK TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-ACCT-ID   EQUAL LOW-VALUES
    ///            OR CC-ACCT-ID   EQUAL SPACES
    ///            OR CC-ACCT-ID-N EQUAL ZEROS
    ///               SET FLG-ACCTFILTER-BLANK  TO TRUE
    ///               MOVE ZEROES       TO CDEMO-ACCT-ID
    ///               GO TO  2210-EDIT-ACCOUNT-EXIT
    ///            END-IF
    ///       *
    ///       *    Not numeric
    ///       *    Not 11 characters
    ///            IF CC-ACCT-ID  IS NOT NUMERIC
    ///               SET INPUT-ERROR TO TRUE
    ///               SET FLG-ACCTFILTER-NOT-OK TO TRUE
    ///               SET FLG-PROTECT-SELECT-ROWS-YES TO TRUE
    ///               MOVE
    ///               'ACCOUNT FILTER,IF SUPPLIED MUST BE A 11 DIGIT NUMBER'
    ///                               TO WS-ERROR-MSG
    ///               MOVE ZERO       TO CDEMO-ACCT-ID
    ///               GO TO 2210-EDIT-ACCOUNT-EXIT
    ///            ELSE
    ///               MOVE CC-ACCT-ID TO CDEMO-ACCT-ID
    ///               SET FLG-ACCTFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2210_edit_account(&mut self) -> Result<(), Leave> {
        let w = &self.s.cc_work_areas;
        let c = &mut self.s.carddemo_commarea;
        let m = &mut self.s.ws_misc_storage;
        let acct = w.cc_acct_id();
        if blank(acct) || w.cc_acct_id_n_stored().whole() == 0 {
            m.set_ws_edit_acct_flag(b" ");
            c.set_cdemo_acct_id(&literal(0));
        } else if !acct.iter().all(u8::is_ascii_digit) {
            m.set_ws_input_flag(b"1");
            m.set_ws_edit_acct_flag(b"0");
            m.set_flg_protect_select_rows(b"1");
            m.set_ws_error_msg(b"ACCOUNT FILTER,IF SUPPLIED MUST BE A 11 DIGIT NUMBER");
            c.set_cdemo_acct_id(&literal(0));
        } else {
            c.move_cdemo_acct_id(&mut w.cc_acct_id_n_stored());
            m.set_ws_edit_acct_flag(b"1");
        }
        Ok(())
    }

    /// `2220-EDIT-CARD` (`cbl/COCRDLIC.cbl:1036-1067`).
    ///
    /// ```text
    ///        2220-EDIT-CARD.
    ///       *    Not numeric
    ///       *    Not 16 characters
    ///            SET FLG-CARDFILTER-BLANK TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-CARD-NUM   EQUAL LOW-VALUES
    ///            OR CC-CARD-NUM   EQUAL SPACES
    ///            OR CC-CARD-NUM-N EQUAL ZEROS
    ///               SET FLG-CARDFILTER-BLANK  TO TRUE
    ///               MOVE ZEROES       TO CDEMO-CARD-NUM
    ///               GO TO  2220-EDIT-CARD-EXIT
    ///            END-IF
    ///       *
    ///       *    Not numeric
    ///       *    Not 16 characters
    ///            IF CC-CARD-NUM  IS NOT NUMERIC
    ///               SET INPUT-ERROR TO TRUE
    ///               SET FLG-CARDFILTER-NOT-OK TO TRUE
    ///               SET FLG-PROTECT-SELECT-ROWS-YES TO TRUE
    ///               IF WS-ERROR-MSG-OFF
    ///                  MOVE
    ///               'CARD ID FILTER,IF SUPPLIED MUST BE A 16 DIGIT NUMBER'
    ///                               TO WS-ERROR-MSG
    ///               END-IF
    ///               MOVE ZERO       TO CDEMO-CARD-NUM
    ///               GO TO 2220-EDIT-CARD-EXIT
    ///            ELSE
    ///               MOVE CC-CARD-NUM-N TO CDEMO-CARD-NUM
    ///               SET FLG-CARDFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p2220_edit_card(&mut self) -> Result<(), Leave> {
        let w = &self.s.cc_work_areas;
        let c = &mut self.s.carddemo_commarea;
        let m = &mut self.s.ws_misc_storage;
        let card = w.cc_card_num();
        if blank(card) || w.cc_card_num_n_stored().whole() == 0 {
            m.set_ws_edit_card_flag(b" ");
            c.set_cdemo_card_num(&literal(0));
        } else if !card.iter().all(u8::is_ascii_digit) {
            m.set_ws_input_flag(b"1");
            m.set_ws_edit_card_flag(b"0");
            m.set_flg_protect_select_rows(b"1");
            c.set_cdemo_card_num(&literal(0));
            self.message_if_off(b"CARD ID FILTER,IF SUPPLIED MUST BE A 16 DIGIT NUMBER");
        } else {
            c.move_cdemo_card_num(&mut w.cc_card_num_n_stored());
            m.set_ws_edit_card_flag(b"1");
        }
        Ok(())
    }

    /// `2250-EDIT-ARRAY` (`cbl/COCRDLIC.cbl:1073-1117`).
    ///
    /// ```text
    ///        2250-EDIT-ARRAY.
    ///
    ///            IF INPUT-ERROR
    ///               GO TO 2250-EDIT-ARRAY-EXIT
    ///            END-IF
    ///
    ///            INSPECT  WS-EDIT-SELECT-FLAGS
    ///            TALLYING I
    ///            FOR ALL 'S'
    ///                ALL 'U'
    ///
    ///            IF I > +1
    ///                SET INPUT-ERROR      TO TRUE
    ///                SET WS-MORE-THAN-1-ACTION TO TRUE
    ///
    ///                MOVE WS-EDIT-SELECT-FLAGS
    ///                                    TO WS-EDIT-SELECT-ERROR-FLAGS
    ///                INSPECT WS-EDIT-SELECT-ERROR-FLAGS
    ///                  REPLACING ALL 'S' BY '1'
    ///                            ALL 'U' BY '1'
    ///                  CHARACTERS        BY '0'
    ///
    ///            END-IF
    ///
    ///            MOVE ZERO TO I-SELECTED
    ///
    ///            PERFORM VARYING I FROM 1 BY 1 UNTIL I > 7
    ///                EVALUATE TRUE
    ///                  WHEN SELECT-OK(I)
    ///                    MOVE I TO I-SELECTED
    ///                    IF WS-MORE-THAN-1-ACTION
    ///                       MOVE '1' TO WS-ROW-CRDSELECT-ERROR(I)
    ///                    END-IF
    ///                  WHEN SELECT-BLANK(I)
    ///                    CONTINUE
    ///                  WHEN OTHER
    ///                    SET INPUT-ERROR TO TRUE
    ///                    MOVE '1' TO WS-ROW-CRDSELECT-ERROR(I)
    ///                    IF WS-ERROR-MSG-OFF
    ///                       SET WS-INVALID-ACTION-CODE TO TRUE
    ///                    END-IF
    ///               END-EVALUATE
    ///            END-PERFORM
    ///
    ///            .
    /// ```
    fn p2250_edit_array(&mut self) -> Result<(), Leave> {
        if self.has_input_error() {
            return Ok(());
        }
        let m = &mut self.s.ws_misc_storage;
        let chosen = |b: u8| matches!(b, b'S' | b'U');
        let flags = m.ws_edit_select_flags().to_vec();
        let several = flags.iter().filter(|&&b| chosen(b)).count() > 1;
        if several {
            m.set_ws_input_flag(b"1");
            m.set_ws_error_msg(b"PLEASE SELECT ONLY ONE RECORD TO VIEW OR UPDATE");
            let errors: Vec<u8> = flags
                .iter()
                .map(|&b| if chosen(b) { b'1' } else { b'0' })
                .collect();
            m.set_ws_edit_select_error_flags(&errors);
        }
        // 0000-MAIN finds the line selected (I-SELECTED) itself.
        for (line, &flag) in (1..).zip(&flags) {
            if !chosen(flag) && flag != b' ' && flag != 0 {
                let m = &mut self.s.ws_misc_storage;
                m.set_ws_input_flag(b"1");
                m.set_ws_row_crdselect_error(line, b"1");
                self.message_if_off(b"INVALID ACTION CODE");
            }
        }
        Ok(())
    }

    /// `9000-READ-FORWARD` (`cbl/COCRDLIC.cbl:1123-1260`).
    ///
    /// ```text
    ///        9000-READ-FORWARD.
    ///            MOVE LOW-VALUES           TO WS-ALL-ROWS
    ///
    ///       *****************************************************************
    ///       *    Start Browse
    ///       *****************************************************************
    ///            EXEC CICS STARTBR
    ///                 DATASET(LIT-CARD-FILE)
    ///                 RIDFLD(WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 GTEQ
    ///                 RESP(WS-RESP-CD)
    ///                 RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///       *****************************************************************
    ///       *    Loop through records and fetch max screen records
    ///       *****************************************************************
    ///            MOVE ZEROES TO WS-SCRN-COUNTER
    ///            SET CA-NEXT-PAGE-EXISTS    TO TRUE
    ///            SET MORE-RECORDS-TO-READ   TO TRUE
    ///
    ///            PERFORM UNTIL READ-LOOP-EXIT
    ///
    ///            EXEC CICS READNEXT
    ///                 DATASET(LIT-CARD-FILE)
    ///                 INTO (CARD-RECORD)
    ///                 LENGTH(LENGTH OF CARD-RECORD)
    ///                 RIDFLD(WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 RESP(WS-RESP-CD)
    ///                 RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                WHEN DFHRESP(DUPREC)
    ///                    PERFORM 9500-FILTER-RECORDS
    ///                       THRU 9500-FILTER-RECORDS-EXIT
    ///
    ///                    IF WS-DONOT-EXCLUDE-THIS-RECORD
    ///                       ADD 1             TO WS-SCRN-COUNTER
    ///
    ///                       MOVE CARD-NUM     TO WS-ROW-CARD-NUM(
    ///                       WS-SCRN-COUNTER)
    ///                       MOVE CARD-ACCT-ID TO
    ///                       WS-ROW-ACCTNO(WS-SCRN-COUNTER)
    ///                       MOVE CARD-ACTIVE-STATUS
    ///                                         TO WS-ROW-CARD-STATUS(
    ///                                         WS-SCRN-COUNTER)
    ///
    ///                       IF WS-SCRN-COUNTER = 1
    ///                          MOVE CARD-ACCT-ID
    ///                                         TO WS-CA-FIRST-CARD-ACCT-ID
    ///                          MOVE CARD-NUM  TO WS-CA-FIRST-CARD-NUM
    ///                          IF   WS-CA-SCREEN-NUM = 0
    ///                            ADD   +1     TO WS-CA-SCREEN-NUM
    ///                          ELSE
    ///                            CONTINUE
    ///                          END-IF
    ///                       ELSE
    ///                          CONTINUE
    ///                       END-IF
    ///                    ELSE
    ///                        CONTINUE
    ///                    END-IF
    ///       ******************************************************************
    ///       *            Max Screen size
    ///       ******************************************************************
    ///                    IF WS-SCRN-COUNTER = WS-MAX-SCREEN-LINES
    ///                       SET READ-LOOP-EXIT  TO TRUE
    ///
    ///                       MOVE CARD-ACCT-ID     TO WS-CA-LAST-CARD-ACCT-ID
    ///                       MOVE CARD-NUM         TO WS-CA-LAST-CARD-NUM
    ///
    ///                       EXEC CICS READNEXT
    ///                         DATASET(LIT-CARD-FILE)
    ///                         INTO (CARD-RECORD)
    ///                         LENGTH(LENGTH OF CARD-RECORD)
    ///                         RIDFLD(WS-CARD-RID-CARDNUM)
    ///                         KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                         RESP(WS-RESP-CD)
    ///                         RESP2(WS-REAS-CD)
    ///                       END-EXEC
    ///
    ///                       EVALUATE WS-RESP-CD
    ///                          WHEN DFHRESP(NORMAL)
    ///                          WHEN DFHRESP(DUPREC)
    ///                               SET CA-NEXT-PAGE-EXISTS
    ///                                                 TO TRUE
    ///                               MOVE CARD-ACCT-ID TO
    ///                                    WS-CA-LAST-CARD-ACCT-ID
    ///                               MOVE CARD-NUM     TO WS-CA-LAST-CARD-NUM
    ///                         WHEN DFHRESP(ENDFILE)
    ///                             SET CA-NEXT-PAGE-NOT-EXISTS     TO TRUE
    ///
    ///                             IF WS-ERROR-MSG-OFF
    ///                                 MOVE 'NO MORE RECORDS TO SHOW'
    ///                                                 TO WS-ERROR-MSG
    ///                             END-IF
    ///                             WHEN OTHER
    ///       *                     This is some kind of error. Change to END BR
    ///       *                     And exit
    ///                             SET READ-LOOP-EXIT      TO TRUE
    ///                             MOVE 'READ'              TO ERROR-OPNAME
    ///                             MOVE LIT-CARD-FILE       TO ERROR-FILE
    ///                             MOVE WS-RESP-CD          TO ERROR-RESP
    ///                             MOVE WS-REAS-CD          TO ERROR-RESP2
    ///                           MOVE WS-FILE-ERROR-MESSAGE TO WS-ERROR-MSG
    ///                       END-EVALUATE
    ///                   END-IF
    ///                WHEN DFHRESP(ENDFILE)
    ///                   SET READ-LOOP-EXIT              TO TRUE
    ///                   SET CA-NEXT-PAGE-NOT-EXISTS     TO TRUE
    ///                   MOVE CARD-ACCT-ID     TO WS-CA-LAST-CARD-ACCT-ID
    ///                   MOVE CARD-NUM         TO WS-CA-LAST-CARD-NUM
    ///                   IF WS-ERROR-MSG-OFF
    ///                      MOVE 'NO MORE RECORDS TO SHOW'  TO WS-ERROR-MSG
    ///                   END-IF
    ///                   IF WS-CA-SCREEN-NUM = 1
    ///                   AND WS-SCRN-COUNTER = 0
    ///       *               MOVE 'NO RECORDS TO SHOW'  TO WS-ERROR-MSG
    ///                       SET WS-NO-RECORDS-FOUND    TO TRUE
    ///                   END-IF
    ///                WHEN OTHER
    ///       *           This is some kind of error. Change to END BR
    ///       *           And exit
    ///                   SET READ-LOOP-EXIT             TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CARD-FILE              TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-ERROR-MSG
    ///            END-EVALUATE
    ///            END-PERFORM
    ///
    ///            EXEC CICS ENDBR FILE(LIT-CARD-FILE)
    ///            END-EXEC
    ///            .
    /// ```
    fn p9000_read_forward(&mut self) -> Result<(), Leave> {
        self.s.ws_this_progcommarea.set_ws_all_rows(&[0; 196]);
        self.start_browse();
        self.set_next_page(true);
        // WS-SCRN-COUNTER, the lines of the screen filled.
        let mut line = 0;
        loop {
            match self.browse(true) {
                resp::NORMAL | resp::DUPREC => {
                    self.p9500_filter_records()?;
                    if self.s.ws_misc_storage.ws_filter_record_flag() == b"1" {
                        line += 1;
                        self.show_card(line);
                        if line == 1 {
                            self.card_is_first();
                            if self.page() == 0 {
                                self.turn_page(1);
                            }
                        }
                    }
                    if line < LINES {
                        continue;
                    }
                    // The page is full: is there a card for another?
                    self.card_is_last();
                    match self.browse(true) {
                        resp::NORMAL | resp::DUPREC => {
                            self.set_next_page(true);
                            self.card_is_last();
                        }
                        resp::ENDFILE => {
                            self.set_next_page(false);
                            self.message_if_off(b"NO MORE RECORDS TO SHOW");
                        }
                        resp => self.read_failed(resp),
                    }
                }
                resp::ENDFILE => {
                    self.set_next_page(false);
                    self.card_is_last();
                    self.message_if_off(b"NO MORE RECORDS TO SHOW");
                    if self.page() == 1 && line == 0 {
                        self.s.ws_misc_storage.set_ws_error_msg(NO_RECORDS_FOUND);
                    }
                }
                resp => self.read_failed(resp),
            }
            break;
        }
        self.end_browse()
    }

    /// `9100-READ-BACKWARDS` (`cbl/COCRDLIC.cbl:1264-1372`).
    ///
    /// ```text
    ///        9100-READ-BACKWARDS.
    ///
    ///            MOVE LOW-VALUES           TO WS-ALL-ROWS
    ///
    ///            MOVE WS-CA-FIRST-CARDKEY  TO WS-CA-LAST-CARDKEY
    ///
    ///       *****************************************************************
    ///       *    Start Browse
    ///       *****************************************************************
    ///            EXEC CICS STARTBR
    ///                 DATASET(LIT-CARD-FILE)
    ///                 RIDFLD(WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 GTEQ
    ///                 RESP(WS-RESP-CD)
    ///                 RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///       *****************************************************************
    ///       *    Loop through records and fetch max screen records
    ///       *****************************************************************
    ///            COMPUTE WS-SCRN-COUNTER =
    ///                                    WS-MAX-SCREEN-LINES + 1
    ///            END-COMPUTE
    ///            SET CA-NEXT-PAGE-EXISTS    TO TRUE
    ///            SET MORE-RECORDS-TO-READ   TO TRUE
    ///
    ///       *****************************************************************
    ///       *    Now we show the records from previous set.
    ///       *****************************************************************
    ///
    ///            EXEC CICS READPREV
    ///                 DATASET(LIT-CARD-FILE)
    ///                 INTO (CARD-RECORD)
    ///                 LENGTH(LENGTH OF CARD-RECORD)
    ///                 RIDFLD(WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 RESP(WS-RESP-CD)
    ///                 RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                WHEN DFHRESP(DUPREC)
    ///                    SUBTRACT 1          FROM WS-SCRN-COUNTER
    ///                WHEN OTHER
    ///       *           This is some kind of error. Change to END BR
    ///       *           And exit
    ///                   SET READ-LOOP-EXIT             TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CARD-FILE              TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-ERROR-MSG
    ///                   GO TO 9100-READ-BACKWARDS-EXIT
    ///            END-EVALUATE
    ///
    ///            PERFORM UNTIL READ-LOOP-EXIT
    ///
    ///            EXEC CICS READPREV
    ///                 DATASET(LIT-CARD-FILE)
    ///                 INTO (CARD-RECORD)
    ///                 LENGTH(LENGTH OF CARD-RECORD)
    ///                 RIDFLD(WS-CARD-RID-CARDNUM)
    ///                 KEYLENGTH(LENGTH OF WS-CARD-RID-CARDNUM)
    ///                 RESP(WS-RESP-CD)
    ///                 RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///
    ///            EVALUATE WS-RESP-CD
    ///                WHEN DFHRESP(NORMAL)
    ///                WHEN DFHRESP(DUPREC)
    ///                    PERFORM 9500-FILTER-RECORDS
    ///                       THRU 9500-FILTER-RECORDS-EXIT
    ///                    IF WS-DONOT-EXCLUDE-THIS-RECORD
    ///                       MOVE CARD-NUM
    ///                                   TO WS-ROW-CARD-NUM(WS-SCRN-COUNTER)
    ///                       MOVE CARD-ACCT-ID
    ///                                   TO WS-ROW-ACCTNO(WS-SCRN-COUNTER)
    ///                       MOVE CARD-ACTIVE-STATUS
    ///                                   TO
    ///                                   WS-ROW-CARD-STATUS(WS-SCRN-COUNTER)
    ///
    ///                       SUBTRACT 1  FROM WS-SCRN-COUNTER
    ///                       IF WS-SCRN-COUNTER = 0
    ///                          SET READ-LOOP-EXIT  TO TRUE
    ///
    ///                          MOVE CARD-ACCT-ID
    ///                                   TO WS-CA-FIRST-CARD-ACCT-ID
    ///                          MOVE CARD-NUM
    ///                                   TO WS-CA-FIRST-CARD-NUM
    ///                       ELSE
    ///                          CONTINUE
    ///                       END-IF
    ///                    ELSE
    ///                        CONTINUE
    ///                    END-IF
    ///
    ///                WHEN OTHER
    ///       *           This is some kind of error. Change to END BR
    ///       *           And exit
    ///                   SET READ-LOOP-EXIT             TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CARD-FILE              TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-ERROR-MSG
    ///            END-EVALUATE
    ///            END-PERFORM
    ///            .
    /// ```
    fn p9100_read_backwards(&mut self) -> Result<(), Leave> {
        let p = &mut self.s.ws_this_progcommarea;
        p.set_ws_all_rows(&[0; 196]);
        let first = p.ws_ca_first_cardkey().to_vec();
        p.set_ws_ca_last_cardkey(&first);
        self.start_browse();
        self.set_next_page(true);
        // The first card of the page left behind, read again.
        match self.browse(false) {
            resp::NORMAL | resp::DUPREC => {}
            resp => {
                self.read_failed(resp);
                return Ok(());
            }
        }
        let mut line = LINES;
        while line > 0 {
            match self.browse(false) {
                resp::NORMAL | resp::DUPREC => {
                    self.p9500_filter_records()?;
                    if self.s.ws_misc_storage.ws_filter_record_flag() == b"1" {
                        self.show_card(line);
                        line -= 1;
                        if line == 0 {
                            self.card_is_first();
                        }
                    }
                }
                resp => {
                    self.read_failed(resp);
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// `9100-READ-BACKWARDS-EXIT` (`cbl/COCRDLIC.cbl:1374-1380`).
    ///
    /// ```text
    ///        9100-READ-BACKWARDS-EXIT.
    ///            EXEC CICS
    ///                 ENDBR FILE(LIT-CARD-FILE)
    ///            END-EXEC
    ///
    ///            EXIT
    ///            .
    /// ```
    fn p9100_read_backwards_exit(&mut self) -> Result<(), Leave> {
        self.end_browse()
    }

    /// `9500-FILTER-RECORDS` (`cbl/COCRDLIC.cbl:1382-1407`).
    ///
    /// ```text
    ///        9500-FILTER-RECORDS.
    ///            SET WS-DONOT-EXCLUDE-THIS-RECORD TO TRUE
    ///
    ///            IF FLG-ACCTFILTER-ISVALID
    ///               IF  CARD-ACCT-ID = CC-ACCT-ID
    ///                   CONTINUE
    ///               ELSE
    ///                   SET WS-EXCLUDE-THIS-RECORD  TO TRUE
    ///                   GO TO 9500-FILTER-RECORDS-EXIT
    ///               END-IF
    ///            ELSE
    ///              CONTINUE
    ///            END-IF
    ///
    ///            IF FLG-CARDFILTER-ISVALID
    ///               IF  CARD-NUM = CC-CARD-NUM-N
    ///                   CONTINUE
    ///               ELSE
    ///                   SET WS-EXCLUDE-THIS-RECORD TO TRUE
    ///                   GO TO 9500-FILTER-RECORDS-EXIT
    ///               END-IF
    ///            ELSE
    ///              CONTINUE
    ///            END-IF
    ///
    ///            .
    /// ```
    fn p9500_filter_records(&mut self) -> Result<(), Leave> {
        // The filters hold digits when they are valid, as the record does.
        let (card, w) = (&self.s.card_record, &self.s.cc_work_areas);
        let other_acct =
            self.acct_flag() == b"1" && card.card_acct_id_stored().bytes != w.cc_acct_id();
        let other_card = self.card_flag() == b"1" && card.card_num() != w.cc_card_num();
        let keep = if other_acct || other_card { b"0" } else { b"1" };
        self.s.ws_misc_storage.set_ws_filter_record_flag(keep);
        Ok(())
    }

    /// `YYYY-STORE-PFKEY` (`cpy/CSSTRPFY.cpy:17-79`).
    ///
    /// ```text
    ///        YYYY-STORE-PFKEY.
    ///       *****************************************************************
    ///       * Map AID to PFKey in COMMON Area
    ///       *****************************************************************
    ///            EVALUATE TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHENTER
    ///                SET CCARD-AID-ENTER TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHCLEAR
    ///                SET CCARD-AID-CLEAR TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPA1
    ///                SET CCARD-AID-PA1  TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPA2
    ///                SET CCARD-AID-PA2  TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF1
    ///                SET CCARD-AID-PFK01 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF2
    ///                SET CCARD-AID-PFK02 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF3
    ///                SET CCARD-AID-PFK03 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF4
    ///                SET CCARD-AID-PFK04 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF5
    ///                SET CCARD-AID-PFK05 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF6
    ///                SET CCARD-AID-PFK06 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF7
    ///                SET CCARD-AID-PFK07 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF8
    ///                SET CCARD-AID-PFK08 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF9
    ///                SET CCARD-AID-PFK09 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF10
    ///                SET CCARD-AID-PFK10 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF11
    ///                SET CCARD-AID-PFK11 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF12
    ///                SET CCARD-AID-PFK12 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF13
    ///                SET CCARD-AID-PFK01 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF14
    ///                SET CCARD-AID-PFK02 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF15
    ///                SET CCARD-AID-PFK03 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF16
    ///                SET CCARD-AID-PFK04 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF17
    ///                SET CCARD-AID-PFK05 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF18
    ///                SET CCARD-AID-PFK06 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF19
    ///                SET CCARD-AID-PFK07 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF20
    ///                SET CCARD-AID-PFK08 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF21
    ///                SET CCARD-AID-PFK09 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF22
    ///                SET CCARD-AID-PFK10 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF23
    ///                SET CCARD-AID-PFK11 TO TRUE
    ///              WHEN EIBAID IS EQUAL TO DFHPF24
    ///                SET CCARD-AID-PFK12 TO TRUE
    ///            END-EVALUATE
    ///            .
    /// ```
    fn yyyy_store_pfkey(&mut self) -> Result<(), Leave> {
        let key = match self.cics.eib.key() {
            "ENTER" => "ENTER",
            "CLEAR" => "CLEAR",
            "PA1" => "PA1",
            "PA2" => "PA2",
            "PF1" | "PF13" => "PFK01",
            "PF2" | "PF14" => "PFK02",
            "PF3" | "PF15" => "PFK03",
            "PF4" | "PF16" => "PFK04",
            "PF5" | "PF17" => "PFK05",
            "PF6" | "PF18" => "PFK06",
            "PF7" | "PF19" => "PFK07",
            "PF8" | "PF20" => "PFK08",
            "PF9" | "PF21" => "PFK09",
            "PF10" | "PF22" => "PFK10",
            "PF11" | "PF23" => "PFK11",
            "PF12" | "PF24" => "PFK12",
            _ => return Ok(()),
        };
        self.s.cc_work_areas.set_ccard_aid(key.as_bytes());
        Ok(())
    }
}
