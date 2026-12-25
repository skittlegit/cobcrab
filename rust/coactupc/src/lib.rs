//! COACTUPC, an online (CICS) program, ported to Rust from
//! `cbl/COACTUPC.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.
//!
//! The EXIT paragraphs have no method: GO TO one is `return Ok(())`. Nor
//! have 1230-EDIT-ALPHANUM-REQD and 1240-EDIT-ALPHANUM-OPT, which nothing
//! performs. `screen.rs` has the screen's fields as tables, `codes.rs` the
//! code tables.

mod codes;
pub mod generated;
mod screen;

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Store, Usage};
use cobol_record::functions::{integer_of_date, numval, test_numval, test_numval_c};
use cobol_record::runtime::{blank, literal};
use cobol_record::Stored;
use codes::{AREA_CODES, STATES, STATE_ZIPS};
use generated::records::cactupao::Cactupao;
use generated::records::carddemo_commarea::CarddemoCommarea;
use generated::records::ws_misc_storage::LAYOUT;
use generated::records::ws_this_progcommarea::WsThisProgcommarea as Kept;
use generated::storage::Storage;
use screen::{
    Amount, Check, Input, Value, ACCOUNT, AMOUNTS, CASH_CREDIT_LIMIT, CHECKS, CLOSED, CREDIT_LIMIT,
    CURR_BAL, CURR_CYC_CREDIT, CURR_CYC_DEBIT, CUSTOMER, OPENED,
};

const DFHBMFSE: &[u8] = b"A";
const DFHBMDAR: &[u8] = b"<";
const DFHDFCOL: &[u8] = b"\0";
const DFHRED: &[u8] = b"2";
const DFHBMPRF: &[u8] = b"/";
const DFHBMASB: &[u8] = b"8";

// The condition names of WS-INFO-MSG.
const FOUND: &[u8] = b"Details of selected account shown above";
const PROMPT: &[u8] = b"Enter or update id of account to update";
const PROMPT_CHANGES: &[u8] = b"Update account details presented above.";
const PROMPT_CONFIRM: &[u8] = b"Changes validated.Press F5 to save";
const SUCCESS: &[u8] = b"Changes committed to database";
const FAILURE: &[u8] = b"Changes unsuccessful. Please try again";

// Those of WS-RETURN-MSG that are tested or set in more than one place.
const NO_CHANGES: &[u8] = b"No change detected with respect to values fetched.";
const NOT_LOCKED: &[u8] = b"Could not lock account record for update";
const CUST_NOT_LOCKED: &[u8] = b"Could not lock customer record for update";
const CHANGED: &[u8] = b"Record changed by some one else. Please review";
const NOT_UPDATED: &[u8] = b"Update of record failed";

// The flag an edit leaves for an item: `FLG-...-ISVALID`, `-NOT-OK` and
// `-BLANK`.
const VALID: &[u8] = b"\0";
const WRONG: &[u8] = b"0";
const BLANK: &[u8] = b"B";

const TRUNCATES: &str = "arithmetic that truncates";

/// A field as 1100-RECEIVE-MAP keeps it in an item of `len` bytes:
/// low-values, as many, for an asterisk or spaces.
fn typed(field: &[u8], len: usize) -> Vec<u8> {
    let star = field.starts_with(b"*") && field[1..].iter().all(|&b| b == b' ');
    if star || field.iter().all(|&b| b == b' ') {
        vec![0; len]
    } else {
        field.to_vec()
    }
}

/// `IS NUMERIC` of an alphanumeric item: digits only.
fn numeric(item: &[u8]) -> bool {
    item.iter().all(u8::is_ascii_digit)
}

/// `MOVE` of an alphanumeric item to an unsigned whole one of its length.
fn number(digits: &[u8]) -> Field {
    let mut number = Field::new(Pic::new(digits.len() as u32, 0, false, Usage::Display));
    move_alphanumeric(digits, &mut number);
    number
}

/// `COMPUTE item = FUNCTION NUMVAL(typed)`, or of NUMVAL-C: they are one in
/// cobc.
fn computed(typed: &[u8], item: Pic) -> Field {
    let mut number = Field::new(item);
    let stored = number.store(&numval(typed), Store::TRUNCATE);
    stored.expect(TRUNCATES);
    number
}

/// `FUNCTION UPPER-CASE(FUNCTION TRIM(new))` equal to that of `old`.
fn alike(new: &[u8], old: &[u8]) -> bool {
    let trim = |mut text: Vec<u8>| {
        text.truncate(text.iter().rposition(|&b| b != b' ').map_or(0, |n| n + 1));
        text.drain(..text.iter().position(|&b| b != b' ').unwrap_or(0));
        text
    };
    trim(new.to_ascii_uppercase()) == trim(old.to_ascii_uppercase())
}

/// The year, month and day of a file's YYYY-MM-DD, by their places.
fn undashed(date: &[u8]) -> Vec<u8> {
    [&date[..4], &date[5..7], &date[8..10]].concat()
}

/// YYYYMMDD as a file's YYYY-MM-DD.
fn dashed(date: &[u8]) -> Vec<u8> {
    [&date[..4], b"-", &date[4..6], b"-", &date[6..]].concat()
}

/// A telephone number's parts as `(aaa)bbb-cccc`.
fn telephone([area, prefix, line]: [&[u8]; 3]) -> Vec<u8> {
    [b"(", area, b")", prefix, b"-", line].concat()
}

/// The program in one task: the region, the commarea it was given
/// (DFHCOMMAREA, EIBCALEN bytes) and its storage, fresh each task.
pub struct Program<'a> {
    cics: &'a mut Cics,
    commarea: Vec<u8>,
    s: Storage,
    /// CSUTLDTC's storage, kept from one CALL to the next.
    csutldtc: csutldtc::Storage,
}

/// Run COACTUPC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        commarea: commarea.to_vec(),
        s: Storage::new(b""),
        csutldtc: csutldtc::Storage::new(b""),
    };
    cobol_cics::finished(program.main())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`cbl/COACTUPC.cbl:858`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        match self.p0000_main() {
            // HANDLE ABEND LABEL(ABEND-ROUTINE).
            Err(Leave::Abend(_)) if self.cics.take_abend_exit() => self.abend_routine(),
            done => done,
        }
    }

    /// Changes to the map's output view, which redefines its input view.
    fn out(&mut self, change: impl FnOnce(&mut Cactupao)) {
        let mut view = self.s.cactupao();
        change(&mut view);
        self.s.set_cactupao(&view);
    }

    /// CDEMO-PGM-CONTEXT: 0 for `CDEMO-PGM-ENTER`, 1 for `CDEMO-PGM-REENTER`.
    fn context(&self) -> i64 {
        self.s.carddemo_commarea.cdemo_pgm_context_stored().whole()
    }

    fn set_context(&mut self, value: i32) {
        self.s
            .carddemo_commarea
            .set_cdemo_pgm_context(&literal(value));
    }

    /// `CDEMO-FROM-PROGRAM = LIT-MENUPGM AND NOT CDEMO-PGM-REENTER`.
    fn sent_by_menu(&self) -> bool {
        self.s.carddemo_commarea.cdemo_from_program() == self.s.ws_literals.lit_menupgm()
            && self.context() != 1
    }

    /// `DFHCOMMAREA(from + 1:len)`; past its end, low-values.
    fn passed(&self, from: usize, len: usize) -> Vec<u8> {
        let given = self.commarea.iter().skip(from).copied();
        given.chain(std::iter::repeat(0)).take(len).collect()
    }

    /// RESP and RESP2 of a command into WS-RESP-CD and WS-REAS-CD.
    fn responded(&mut self, resp: i32) {
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        self.s.ws_misc_storage.set_ws_reas_cd(&literal(0));
    }

    /// WS-RESP-CD and WS-REAS-CD into the messages' ERROR-RESP items.
    fn show_resp(&mut self, resp: i32) {
        let m = &mut self.s.ws_misc_storage;
        m.set_error_resp(format!("{resp:09}").as_bytes());
        m.set_error_resp2(b"000000000");
    }

    /// `WS-RETURN-MSG-OFF`.
    fn return_msg_off(&self) -> bool {
        let message = self.s.ws_misc_storage.ws_return_msg();
        message.iter().all(|&b| b == b' ')
    }

    /// A message, if there is none yet.
    fn message_if_off(&mut self, text: &[u8]) {
        if self.return_msg_off() {
            self.s.ws_misc_storage.set_ws_return_msg(text);
        }
    }

    /// The message of a condition name is in WS-RETURN-MSG.
    fn returned(&self, message: &[u8]) -> bool {
        let shown = self.s.ws_misc_storage.ws_return_msg();
        shown.starts_with(message) && shown[message.len()..].iter().all(|&b| b == b' ')
    }

    /// A record no file has: `what`, then RESP and RESP2.
    fn not_found(&mut self, what: [&[u8]; 3], reas: &[u8]) {
        let m = &self.s.ws_misc_storage;
        let codes = [m.error_resp(), reas, m.error_resp2()].concat();
        self.message_if_off(&[&what.concat(), codes.as_slice()].concat());
    }

    /// Any other condition of a READ: WS-FILE-ERROR-MESSAGE, whatever
    /// message there was.
    fn read_failed(&mut self, file: &[u8], resp: i32) {
        self.show_resp(resp);
        let m = &mut self.s.ws_misc_storage;
        m.set_error_opname(b"READ");
        m.set_error_file(file);
        let message = m.ws_file_error_message().to_vec();
        m.set_ws_return_msg(&message);
    }

    /// `SET INPUT-ERROR TO TRUE`.
    fn input_error(&mut self) {
        self.s.ws_misc_storage.set_ws_input_flag(b"1");
    }

    /// `INPUT-ERROR`.
    fn wrong_input(&self) -> bool {
        self.s.ws_misc_storage.ws_input_flag() == b"1"
    }

    /// WS-EDIT-ACCT-FLAG: `1` valid, `0` not, a space for none.
    fn acct_flag(&self) -> &[u8] {
        self.s.ws_misc_storage.ws_edit_acct_flag()
    }

    /// `MOVE LOW-VALUES TO WS-NON-KEY-FLAGS`.
    fn no_flags(&mut self) {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_non_key_flags(&vec![0; m.ws_non_key_flags().len()]);
    }

    /// ACUP-CHANGE-ACTION: `S` shown, `E` changed and wrong, `N` changed and
    /// to be confirmed, `C` done, `L` not locked, `F` failed.
    fn action(&self) -> u8 {
        self.s.ws_this_progcommarea.acup_change_action()[0]
    }

    fn set_action(&mut self, action: u8) {
        self.s
            .ws_this_progcommarea
            .set_acup_change_action(&[action]);
    }

    /// `ACUP-DETAILS-NOT-FETCHED`.
    fn not_fetched(&self) -> bool {
        matches!(self.action(), 0 | b' ')
    }

    /// The item the edits are about: its name in messages and its text.
    fn about(&mut self, name: &[u8], text: &[u8]) {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_variable_name(name);
        m.set_ws_edit_alphanum_only(text);
        m.set_ws_edit_alphanum_length(&literal(text.len() as i64));
    }

    /// `WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)`.
    fn edited(&self) -> Vec<u8> {
        let m = &self.s.ws_misc_storage;
        let len = m.ws_edit_alphanum_length().expect("about() set it");
        let len = usize::try_from(len.decimal().value()).expect("a length");
        m.ws_edit_alphanum_only()[..len].to_vec()
    }

    /// An input that is wrong: WS-EDIT-VARIABLE-NAME and `text` for a
    /// message, if there is none yet.
    fn refuse(&mut self, text: &[u8]) {
        self.input_error();
        let name = self.s.ws_misc_storage.ws_edit_variable_name();
        let message = [name.trim_ascii_end(), text].concat();
        self.message_if_off(&message);
    }

    /// INSPECT CONVERTING the letters to spaces: nothing else may be left.
    fn edit_letters(&mut self) {
        self.s
            .lit_all_alpha_from
            .set_lit_all_alpha_from(self.s.ws_literals.lit_all_alpha_from_x());
        let mut text = self.edited();
        for byte in text.iter_mut().filter(|b| b.is_ascii_alphabetic()) {
            *byte = b' ';
        }
        self.s.ws_misc_storage.set_ws_edit_alphanum_only(&text);
        let flag = if text.iter().all(|&b| b == b' ') {
            VALID
        } else {
            self.refuse(b" can have alphabets only.");
            WRONG
        };
        self.s.ws_misc_storage.set_ws_edit_alpha_only_flags(flag);
    }

    /// WS-EDIT-ALPHA-ONLY-FLAGS, as an edit left it.
    fn alpha_flag(&self) -> Vec<u8> {
        self.s.ws_misc_storage.ws_edit_alpha_only_flags().to_vec()
    }

    /// 1220-EDIT-YESNO of an item: `Y` or `N` as it is, or a flag.
    fn edit_yesno(&mut self, name: &[u8], text: &[u8]) -> Result<Vec<u8>, Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_variable_name(name);
        m.set_ws_edit_yes_no(text);
        self.p1220_edit_yesno()?;
        Ok(self.s.ws_misc_storage.ws_edit_yes_no().to_vec())
    }

    /// 1245-EDIT-NUM-REQD of an item, and its flag.
    fn edit_number(&mut self, name: &[u8], text: &[u8]) -> Result<Vec<u8>, Leave> {
        self.about(name, text);
        self.p1245_edit_num_reqd()?;
        Ok(self
            .s
            .ws_misc_storage
            .ws_edit_alphanum_only_flags()
            .to_vec())
    }

    /// 1250-EDIT-SIGNED-9V2 of an amount, as typed.
    fn edit_amount(&mut self, name: &[u8], amount: &Amount) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let text = (amount.text)(m).to_vec();
        m.set_ws_edit_variable_name(name);
        m.set_ws_edit_signed_number_9v2_x(&text);
        self.p1250_edit_signed_9v2()?;
        let m = &mut self.s.ws_misc_storage;
        let flag = m.ws_flg_signed_number_edit().to_vec();
        (amount.set_flag)(m, &flag);
        Ok(())
    }

    /// EDIT-DATE-CCYYMMDD of a date, and its flags: year, month, day.
    fn edit_date(&mut self, name: &[u8], date: &[u8]) -> Result<Vec<u8>, Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_variable_name(name);
        m.set_ws_edit_date_ccyymmdd(date);
        self.edit_date_ccyymmdd()?;
        Ok(self.s.ws_misc_storage.ws_edit_date_flgs().to_vec())
    }

    /// 1260-EDIT-US-PHONE-NUM of a telephone number, and its flags.
    fn edit_phone(&mut self, name: &[u8], number: &[u8]) -> Result<Vec<u8>, Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_variable_name(name);
        m.set_ws_edit_us_phone_num(number);
        self.p1260_edit_us_phone_num()?;
        Ok(self.s.ws_misc_storage.ws_edit_us_phone_num_flgs().to_vec())
    }

    /// The new or the old values of text fields, onto the screen.
    fn show_inputs(&mut self, inputs: &[Input], value: fn(&Input) -> Value) {
        let mut view = self.s.cactupao();
        for input in inputs {
            (input.show)(&mut view, value(input)(&self.s.ws_this_progcommarea));
        }
        self.s.set_cactupao(&view);
    }

    /// An amount onto the screen, edited by WS-EDIT-CURRENCY-9-2-F.
    fn show_amount(&mut self, amount: &Amount, value: &mut Stored) {
        let m = &mut self.s.ws_misc_storage;
        m.move_ws_edit_currency_9_2_f(value);
        let text = m.ws_edit_currency_9_2_f().to_vec();
        self.out(|o| (amount.show)(o, &text));
    }

    /// `0000-MAIN` (`cbl/COACTUPC.cbl:859-1005`).
    ///
    /// ```text
    ///        0000-MAIN.
    ///
    ///
    ///            EXEC CICS HANDLE ABEND
    ///                      LABEL(ABEND-ROUTINE)
    ///            END-EXEC
    ///
    ///            INITIALIZE CC-WORK-AREA
    ///                       WS-MISC-STORAGE
    ///                       WS-COMMAREA
    ///       *****************************************************************
    ///       * Store our context
    ///       *****************************************************************
    ///            MOVE LIT-THISTRANID       TO WS-TRANID
    ///       *****************************************************************
    ///       * Ensure error message is cleared                               *
    ///       *****************************************************************
    ///            SET WS-RETURN-MSG-OFF  TO TRUE
    ///       *****************************************************************
    ///       * Store passed data if  any                *
    ///       *****************************************************************
    ///            IF EIBCALEN IS EQUAL TO 0
    ///                OR (CDEMO-FROM-PROGRAM = LIT-MENUPGM
    ///                AND NOT CDEMO-PGM-REENTER)
    ///               INITIALIZE CARDDEMO-COMMAREA
    ///                          WS-THIS-PROGCOMMAREA
    ///               SET CDEMO-PGM-ENTER TO TRUE
    ///               SET ACUP-DETAILS-NOT-FETCHED TO TRUE
    ///            ELSE
    ///               MOVE DFHCOMMAREA (1:LENGTH OF CARDDEMO-COMMAREA)  TO
    ///                                 CARDDEMO-COMMAREA
    ///               MOVE DFHCOMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA ) TO
    ///                                 WS-THIS-PROGCOMMAREA
    ///            END-IF
    ///       *****************************************************************
    ///       * Remap PFkeys as needed.
    ///       * Store the Mapped PF Key
    ///       *****************************************************************
    ///            PERFORM YYYY-STORE-PFKEY
    ///               THRU YYYY-STORE-PFKEY-EXIT
    ///       *****************************************************************
    ///       * Check the AID to see if its valid at this point               *
    ///       * F3 - Exit
    ///       * Enter show screen again
    ///       *****************************************************************
    ///            SET PFK-INVALID TO TRUE
    ///            IF CCARD-AID-ENTER OR
    ///               CCARD-AID-PFK03 OR
    ///               (CCARD-AID-PFK05 AND ACUP-CHANGES-OK-NOT-CONFIRMED)
    ///                               OR
    ///               (CCARD-AID-PFK12 AND NOT ACUP-DETAILS-NOT-FETCHED)
    ///               SET PFK-VALID TO TRUE
    ///            END-IF
    ///
    ///            IF PFK-INVALID
    ///               SET CCARD-AID-ENTER TO TRUE
    ///            END-IF
    ///
    ///       *****************************************************************
    ///       * Decide what to do based on inputs received
    ///       *****************************************************************
    ///            EVALUATE TRUE
    ///       ******************************************************************
    ///       *       USER PRESSES PF03 TO EXIT
    ///       *  OR   USER IS DONE WITH UPDATE
    ///       *            XCTL TO CALLING PROGRAM OR MAIN MENU
    ///       ******************************************************************
    ///               WHEN CCARD-AID-PFK03
    ///                    SET CCARD-AID-PFK03     TO TRUE
    ///
    ///                    IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    ///                    OR CDEMO-FROM-TRANID    EQUAL SPACES
    ///                       MOVE LIT-MENUTRANID  TO CDEMO-TO-TRANID
    ///                    ELSE
    ///                       MOVE CDEMO-FROM-TRANID  TO CDEMO-TO-TRANID
    ///                    END-IF
    ///
    ///                    IF CDEMO-FROM-PROGRAM   EQUAL LOW-VALUES
    ///                    OR CDEMO-FROM-PROGRAM   EQUAL SPACES
    ///                       MOVE LIT-MENUPGM     TO CDEMO-TO-PROGRAM
    ///                    ELSE
    ///                       MOVE CDEMO-FROM-PROGRAM TO CDEMO-TO-PROGRAM
    ///                    END-IF
    ///
    ///                    MOVE LIT-THISTRANID     TO CDEMO-FROM-TRANID
    ///                    MOVE LIT-THISPGM        TO CDEMO-FROM-PROGRAM
    ///
    ///                    SET  CDEMO-USRTYP-USER  TO TRUE
    ///                    SET  CDEMO-PGM-ENTER    TO TRUE
    ///                    MOVE LIT-THISMAPSET     TO CDEMO-LAST-MAPSET
    ///                    MOVE LIT-THISMAP        TO CDEMO-LAST-MAP
    ///
    ///                    EXEC CICS
    ///                         SYNCPOINT
    ///                    END-EXEC
    ///       *
    ///                    EXEC CICS XCTL
    ///                         PROGRAM (CDEMO-TO-PROGRAM)
    ///                         COMMAREA(CARDDEMO-COMMAREA)
    ///                    END-EXEC
    ///       ******************************************************************
    ///       *       FRESH ENTRY INTO PROGRAM
    ///       *            ASK THE USER FOR THE KEYS TO FETCH CARD TO BE UPDATED
    ///       ******************************************************************
    ///               WHEN ACUP-DETAILS-NOT-FETCHED
    ///                AND CDEMO-PGM-ENTER
    ///               WHEN CDEMO-FROM-PROGRAM   EQUAL LIT-MENUPGM
    ///                AND NOT CDEMO-PGM-REENTER
    ///                    INITIALIZE WS-THIS-PROGCOMMAREA
    ///                    PERFORM 3000-SEND-MAP THRU
    ///                            3000-SEND-MAP-EXIT
    ///                    SET CDEMO-PGM-REENTER        TO TRUE
    ///                    SET ACUP-DETAILS-NOT-FETCHED TO TRUE
    ///                    GO TO COMMON-RETURN
    ///       ******************************************************************
    ///       *       ACCT DATA CHANGES REVIEWED, OKAYED AND DONE SUCESSFULLY
    ///       *            RESET THE SEARCH KEYS
    ///       *            ASK THE USER FOR FRESH SEARCH CRITERIA
    ///       ******************************************************************
    ///               WHEN ACUP-CHANGES-OKAYED-AND-DONE
    ///               WHEN ACUP-CHANGES-FAILED
    ///                    INITIALIZE WS-THIS-PROGCOMMAREA
    ///                               WS-MISC-STORAGE
    ///                               CDEMO-ACCT-ID
    ///                    SET CDEMO-PGM-ENTER            TO TRUE
    ///                    PERFORM 3000-SEND-MAP THRU
    ///                            3000-SEND-MAP-EXIT
    ///                    SET CDEMO-PGM-REENTER          TO TRUE
    ///                    SET ACUP-DETAILS-NOT-FETCHED   TO TRUE
    ///                    GO TO COMMON-RETURN
    ///       ******************************************************************
    ///       *      ACCT DATA HAS BEEN PRESENTED TO USER
    ///       *            CHECK THE USER INPUTS
    ///       *            DECIDE WHAT TO DO
    ///       *            PRESENT NEXT STEPS TO USER
    ///       ******************************************************************
    ///               WHEN OTHER
    ///                    PERFORM 1000-PROCESS-INPUTS
    ///                       THRU 1000-PROCESS-INPUTS-EXIT
    ///                    PERFORM 2000-DECIDE-ACTION
    ///                       THRU 2000-DECIDE-ACTION-EXIT
    ///                    PERFORM 3000-SEND-MAP
    ///                       THRU 3000-SEND-MAP-EXIT
    ///                    GO TO COMMON-RETURN
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p0000_main(&mut self) -> Result<(), Leave> {
        self.cics.handle("ABEND LABEL");
        // CC-WORK-AREA is all of CC-WORK-AREAS.
        self.s.cc_work_areas.initialize();
        self.s.ws_misc_storage.initialize();
        self.s.ws_commarea.initialize();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_tranid(self.s.ws_literals.lit_thistranid());
        m.set_ws_return_msg(b" ");

        if self.cics.eib.calen() == 0 || self.sent_by_menu() {
            self.s.carddemo_commarea.initialize();
            self.s.ws_this_progcommarea.initialize();
            self.set_context(0);
            self.set_action(0);
        } else {
            let first = self.passed(0, CarddemoCommarea::LEN);
            let second = self.passed(CarddemoCommarea::LEN, Kept::LEN);
            self.s.carddemo_commarea.set_carddemo_commarea(&first);
            self.s
                .ws_this_progcommarea
                .set_ws_this_progcommarea(&second);
        }

        self.yyyy_store_pfkey()?;
        // Any other key is taken for ENTER.
        let valid = match self.s.cc_work_areas.ccard_aid() {
            b"PFK03" => true,
            b"PFK05" => self.action() == b'N',
            b"PFK12" => !self.not_fetched(),
            _ => false,
        };
        if !valid {
            self.s.cc_work_areas.set_ccard_aid(b"ENTER");
        }

        if self.s.cc_work_areas.ccard_aid() == b"PFK03" {
            // To the program that called this one, or the main menu.
            let lit = &self.s.ws_literals;
            let c = &mut self.s.carddemo_commarea;
            let tranid = if blank(c.cdemo_from_tranid()) {
                lit.lit_menutranid().to_vec()
            } else {
                c.cdemo_from_tranid().to_vec()
            };
            c.set_cdemo_to_tranid(&tranid);
            let program = if blank(c.cdemo_from_program()) {
                lit.lit_menupgm().to_vec()
            } else {
                c.cdemo_from_program().to_vec()
            };
            c.set_cdemo_to_program(&program);
            c.set_cdemo_from_tranid(lit.lit_thistranid());
            c.set_cdemo_from_program(lit.lit_thispgm());
            c.set_cdemo_user_type(b"U");
            c.set_cdemo_pgm_context(&literal(0));
            c.set_cdemo_last_mapset(lit.lit_thismapset());
            c.set_cdemo_last_map(lit.lit_thismap());
            let resp = self.cics.syncpoint(false);
            self.cics.unhandled(resp)?;
            let resp = self.cics.xctl(c.cdemo_to_program(), c.as_bytes());
            self.cics.unhandled(resp)?;
            return Err(Leave::Ended);
        }
        if (self.not_fetched() && self.context() == 0) || self.sent_by_menu() {
            self.s.ws_this_progcommarea.initialize();
            self.p3000_send_map()?;
            self.set_context(1);
            self.set_action(0);
        } else if matches!(self.action(), b'C' | b'L' | b'F') {
            // The next account to change.
            self.s.ws_this_progcommarea.initialize();
            self.s.ws_misc_storage.initialize();
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            self.set_context(0);
            self.p3000_send_map()?;
            self.set_context(1);
            self.set_action(0);
        } else {
            self.p1000_process_inputs()?;
            self.p2000_decide_action()?;
            self.p3000_send_map()?;
        }
        self.common_return()
    }

    /// `COMMON-RETURN` (`cbl/COACTUPC.cbl:1007-1020`).
    ///
    /// ```text
    ///        COMMON-RETURN.
    ///            MOVE WS-RETURN-MSG     TO CCARD-ERROR-MSG
    ///
    ///            MOVE  CARDDEMO-COMMAREA    TO WS-COMMAREA
    ///            MOVE  WS-THIS-PROGCOMMAREA TO
    ///                   WS-COMMAREA(LENGTH OF CARDDEMO-COMMAREA + 1:
    ///                                LENGTH OF WS-THIS-PROGCOMMAREA )
    ///
    ///            EXEC CICS RETURN
    ///                 TRANSID (LIT-THISTRANID)
    ///                 COMMAREA (WS-COMMAREA)
    ///                 LENGTH(LENGTH OF WS-COMMAREA)
    ///            END-EXEC
    ///            .
    /// ```
    fn common_return(&mut self) -> Result<(), Leave> {
        let error = self.s.ws_misc_storage.ws_return_msg();
        self.s.cc_work_areas.set_ccard_error_msg(error);
        let mut area = self.s.carddemo_commarea.as_bytes().to_vec();
        area.extend_from_slice(self.s.ws_this_progcommarea.as_bytes());
        self.s.ws_commarea.set_ws_commarea(&area);
        self.cics.return_(
            Some(self.s.ws_literals.lit_thistranid()),
            self.s.ws_commarea.as_bytes(),
        )?;
        Err(Leave::Ended)
    }

    /// `1000-PROCESS-INPUTS` (`cbl/COACTUPC.cbl:1025-1035`).
    ///
    /// ```text
    ///        1000-PROCESS-INPUTS.
    ///            PERFORM 1100-RECEIVE-MAP
    ///               THRU 1100-RECEIVE-MAP-EXIT
    ///            PERFORM 1200-EDIT-MAP-INPUTS
    ///               THRU 1200-EDIT-MAP-INPUTS-EXIT
    ///            MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG
    ///            MOVE LIT-THISPGM    TO CCARD-NEXT-PROG
    ///            MOVE LIT-THISMAPSET TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP    TO CCARD-NEXT-MAP
    ///            .
    ///       *
    /// ```
    fn p1000_process_inputs(&mut self) -> Result<(), Leave> {
        self.p1100_receive_map()?;
        self.p1200_edit_map_inputs()?;
        let lit = &self.s.ws_literals;
        let w = &mut self.s.cc_work_areas;
        w.set_ccard_error_msg(self.s.ws_misc_storage.ws_return_msg());
        w.set_ccard_next_prog(lit.lit_thispgm());
        w.set_ccard_next_mapset(lit.lit_thismapset());
        w.set_ccard_next_map(lit.lit_thismap());
        Ok(())
    }

    /// `1100-RECEIVE-MAP` (`cbl/COACTUPC.cbl:1039-1425`).
    ///
    /// ```text
    ///        1100-RECEIVE-MAP.
    ///            EXEC CICS RECEIVE MAP(LIT-THISMAP)
    ///                      MAPSET(LIT-THISMAPSET)
    ///                      INTO(CACTUPAI)
    ///                      RESP(WS-RESP-CD)
    ///                      RESP2(WS-REAS-CD)
    ///            END-EXEC
    ///       *
    ///            INITIALIZE ACUP-NEW-DETAILS
    ///       ******************************************************************
    ///       *    Account Master data
    ///       ******************************************************************
    ///            IF  ACCTSIDI OF CACTUPAI = '*'
    ///            OR  ACCTSIDI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO CC-ACCT-ID
    ///                                             ACUP-NEW-ACCT-ID-X
    ///            ELSE
    ///                MOVE ACCTSIDI OF CACTUPAI TO CC-ACCT-ID
    ///                                             ACUP-NEW-ACCT-ID-X
    ///            END-IF
    ///
    ///            IF ACUP-DETAILS-NOT-FETCHED
    ///               GO TO 1100-RECEIVE-MAP-EXIT
    ///            END-IF
    ///
    ///       * Active Status
    ///            IF  ACSTTUSI OF CACTUPAI = '*'
    ///            OR  ACSTTUSI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-ACTIVE-STATUS
    ///            ELSE
    ///                MOVE ACSTTUSI OF CACTUPAI TO ACUP-NEW-ACTIVE-STATUS
    ///            END-IF
    ///
    ///       * Credit Limit
    ///            IF  ACRDLIMI OF CACTUPAI = '*'
    ///            OR  ACRDLIMI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CREDIT-LIMIT-X
    ///            ELSE
    ///                MOVE ACRDLIMI OF CACTUPAI TO ACUP-NEW-CREDIT-LIMIT-X
    ///                IF FUNCTION TEST-NUMVAL-C(ACUP-NEW-CREDIT-LIMIT-X) = 0
    ///                   COMPUTE ACUP-NEW-CREDIT-LIMIT-N =
    ///                      FUNCTION NUMVAL-C(ACRDLIMI OF CACTUPAI)
    ///                ELSE
    ///                   CONTINUE
    ///                END-IF
    ///            END-IF
    ///
    ///       * Cash Limit
    ///            IF  ACSHLIMI OF CACTUPAI = '*'
    ///            OR  ACSHLIMI OF CACTUPAI = SPACES
    ///              MOVE LOW-VALUES           TO ACUP-NEW-CASH-CREDIT-LIMIT-X
    ///            ELSE
    ///              MOVE ACSHLIMI OF CACTUPAI TO ACUP-NEW-CASH-CREDIT-LIMIT-X
    ///              IF FUNCTION TEST-NUMVAL-C(ACUP-NEW-CASH-CREDIT-LIMIT-X) = 0
    ///                 COMPUTE ACUP-NEW-CASH-CREDIT-LIMIT-N =
    ///                      FUNCTION NUMVAL-C(ACSHLIMI OF CACTUPAI)
    ///              ELSE
    ///                 CONTINUE
    ///              END-IF
    ///            END-IF
    ///
    ///       * Current Balance
    ///            IF  ACURBALI OF CACTUPAI = '*'
    ///            OR  ACURBALI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CURR-BAL-X
    ///            ELSE
    ///                MOVE ACURBALI OF CACTUPAI TO ACUP-NEW-CURR-BAL-X
    ///                IF  FUNCTION TEST-NUMVAL-C(ACUP-NEW-CURR-BAL-X) = 0
    ///                    COMPUTE ACUP-NEW-CURR-BAL-N =
    ///                      FUNCTION NUMVAL-C(ACUP-NEW-CURR-BAL-X)
    ///                ELSE
    ///                    CONTINUE
    ///                END-IF
    ///            END-IF
    ///
    ///       *Current Cycle Credit
    ///            IF  ACRCYCRI OF CACTUPAI = '*'
    ///            OR  ACRCYCRI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CURR-CYC-CREDIT-X
    ///            ELSE
    ///                MOVE ACRCYCRI OF CACTUPAI TO ACUP-NEW-CURR-CYC-CREDIT-X
    ///                IF FUNCTION TEST-NUMVAL-C(ACUP-NEW-CURR-CYC-CREDIT-X) = 0
    ///                    COMPUTE ACUP-NEW-CURR-CYC-CREDIT-N =
    ///                      FUNCTION NUMVAL-C(ACRCYCRI OF CACTUPAI)
    ///                ELSE
    ///                    CONTINUE
    ///                END-IF
    ///            END-IF
    ///
    ///       *Current Cycle Debit
    ///            IF  ACRCYDBI OF CACTUPAI = '*'
    ///            OR  ACRCYDBI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CURR-CYC-DEBIT-X
    ///            ELSE
    ///                MOVE ACRCYDBI OF CACTUPAI TO ACUP-NEW-CURR-CYC-DEBIT-X
    ///                IF  FUNCTION TEST-NUMVAL-C(ACUP-NEW-CURR-CYC-DEBIT-X) = 0
    ///                    COMPUTE ACUP-NEW-CURR-CYC-DEBIT-N =
    ///                      FUNCTION NUMVAL-C(ACRCYDBI OF CACTUPAI)
    ///                ELSE
    ///                    CONTINUE
    ///                END-IF
    ///            END-IF
    ///
    ///       *Open date
    ///       *
    ///            IF  OPNYEARI OF CACTUPAI = '*'
    ///            OR  OPNYEARI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-OPEN-YEAR
    ///            ELSE
    ///                MOVE OPNYEARI OF CACTUPAI TO ACUP-NEW-OPEN-YEAR
    ///            END-IF
    ///
    ///            IF  OPNMONI OF CACTUPAI = '*'
    ///            OR  OPNMONI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-OPEN-MON
    ///            ELSE
    ///                MOVE OPNMONI OF CACTUPAI TO  ACUP-NEW-OPEN-MON
    ///            END-IF
    ///
    ///            IF  OPNDAYI OF CACTUPAI = '*'
    ///            OR  OPNDAYI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-OPEN-DAY
    ///            ELSE
    ///                MOVE OPNDAYI OF CACTUPAI TO  ACUP-NEW-OPEN-DAY
    ///            END-IF
    ///
    ///       *Expiry date
    ///       *
    ///            IF  EXPYEARI OF CACTUPAI = '*'
    ///            OR  EXPYEARI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-EXP-YEAR
    ///            ELSE
    ///                MOVE EXPYEARI OF CACTUPAI TO ACUP-NEW-EXP-YEAR
    ///            END-IF
    ///
    ///            IF  EXPMONI OF CACTUPAI = '*'
    ///            OR  EXPMONI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-EXP-MON
    ///            ELSE
    ///                MOVE EXPMONI OF CACTUPAI TO  ACUP-NEW-EXP-MON
    ///            END-IF
    ///
    ///            IF  EXPDAYI OF CACTUPAI = '*'
    ///            OR  EXPDAYI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-EXP-DAY
    ///            ELSE
    ///                MOVE EXPDAYI OF CACTUPAI TO  ACUP-NEW-EXP-DAY
    ///            END-IF
    ///
    ///       *Reissue date
    ///       *
    ///            IF  RISYEARI OF CACTUPAI = '*'
    ///            OR  RISYEARI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-REISSUE-YEAR
    ///            ELSE
    ///                MOVE RISYEARI OF CACTUPAI TO ACUP-NEW-REISSUE-YEAR
    ///            END-IF
    ///
    ///            IF  RISMONI OF CACTUPAI = '*'
    ///            OR  RISMONI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-REISSUE-MON
    ///            ELSE
    ///                MOVE RISMONI OF CACTUPAI TO  ACUP-NEW-REISSUE-MON
    ///            END-IF
    ///
    ///            IF  RISDAYI OF CACTUPAI = '*'
    ///            OR  RISDAYI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-REISSUE-DAY
    ///            ELSE
    ///                MOVE RISDAYI OF CACTUPAI TO  ACUP-NEW-REISSUE-DAY
    ///            END-IF
    ///
    ///       *Account Group
    ///       *
    ///            IF  AADDGRPI OF CACTUPAI = '*'
    ///            OR  AADDGRPI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-GROUP-ID
    ///            ELSE
    ///                MOVE AADDGRPI OF CACTUPAI TO ACUP-NEW-GROUP-ID
    ///            END-IF
    ///       ******************************************************************
    ///       *    Customer Master data
    ///       ******************************************************************
    ///       *Customer Id (actually not editable)
    ///       *
    ///            IF  ACSTNUMI OF CACTUPAI = '*'
    ///            OR  ACSTNUMI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ID-X
    ///            ELSE
    ///                MOVE ACSTNUMI OF CACTUPAI TO ACUP-NEW-CUST-ID-X
    ///            END-IF
    ///
    ///       *Social Security Number
    ///       *
    ///            IF  ACTSSN1I OF CACTUPAI = '*'
    ///            OR  ACTSSN1I OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-SSN-1
    ///            ELSE
    ///                MOVE ACTSSN1I OF CACTUPAI TO ACUP-NEW-CUST-SSN-1
    ///            END-IF
    ///
    ///            IF  ACTSSN2I OF CACTUPAI = '*'
    ///            OR  ACTSSN2I OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-SSN-2
    ///            ELSE
    ///                MOVE ACTSSN2I OF CACTUPAI TO ACUP-NEW-CUST-SSN-2
    ///            END-IF
    ///
    ///            IF  ACTSSN3I OF CACTUPAI = '*'
    ///            OR  ACTSSN3I OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-SSN-3
    ///            ELSE
    ///                MOVE ACTSSN3I OF CACTUPAI TO ACUP-NEW-CUST-SSN-3
    ///            END-IF
    ///       *
    ///       *Date of birth
    ///       *
    ///            IF  DOBYEARI OF CACTUPAI = '*'
    ///            OR  DOBYEARI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-DOB-YEAR
    ///            ELSE
    ///                MOVE DOBYEARI OF CACTUPAI TO ACUP-NEW-CUST-DOB-YEAR
    ///            END-IF
    ///
    ///            IF  DOBMONI OF CACTUPAI = '*'
    ///            OR  DOBMONI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-DOB-MON
    ///            ELSE
    ///                MOVE DOBMONI OF CACTUPAI  TO ACUP-NEW-CUST-DOB-MON
    ///            END-IF
    ///
    ///            IF  DOBDAYI OF CACTUPAI = '*'
    ///            OR  DOBDAYI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-DOB-DAY
    ///            ELSE
    ///                MOVE DOBDAYI OF CACTUPAI  TO ACUP-NEW-CUST-DOB-DAY
    ///            END-IF
    ///       *
    ///       *FICO
    ///       *
    ///            IF  ACSTFCOI OF CACTUPAI = '*'
    ///            OR  ACSTFCOI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-FICO-SCORE-X
    ///            ELSE
    ///                MOVE ACSTFCOI OF CACTUPAI TO ACUP-NEW-CUST-FICO-SCORE-X
    ///            END-IF
    ///       *
    ///       *First Name
    ///       *
    ///            IF  ACSFNAMI OF CACTUPAI = '*'
    ///            OR  ACSFNAMI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-FIRST-NAME
    ///            ELSE
    ///                MOVE ACSFNAMI OF CACTUPAI TO ACUP-NEW-CUST-FIRST-NAME
    ///            END-IF
    ///       *
    ///       *Middle Name
    ///       *
    ///            IF  ACSMNAMI OF CACTUPAI = '*'
    ///            OR  ACSMNAMI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-MIDDLE-NAME
    ///            ELSE
    ///                MOVE ACSMNAMI OF CACTUPAI TO ACUP-NEW-CUST-MIDDLE-NAME
    ///            END-IF
    ///       *
    ///       *Last Name
    ///       *
    ///            IF  ACSLNAMI OF CACTUPAI = '*'
    ///            OR  ACSLNAMI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-LAST-NAME
    ///            ELSE
    ///                MOVE ACSLNAMI OF CACTUPAI TO ACUP-NEW-CUST-LAST-NAME
    ///            END-IF
    ///       *
    ///       *Address
    ///       *
    ///            IF  ACSADL1I OF CACTUPAI = '*'
    ///            OR  ACSADL1I OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-LINE-1
    ///            ELSE
    ///                MOVE ACSADL1I OF CACTUPAI TO ACUP-NEW-CUST-ADDR-LINE-1
    ///            END-IF
    ///
    ///            IF  ACSADL2I OF CACTUPAI = '*'
    ///            OR  ACSADL2I OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-LINE-2
    ///            ELSE
    ///                MOVE ACSADL2I OF CACTUPAI TO ACUP-NEW-CUST-ADDR-LINE-2
    ///            END-IF
    ///
    ///            IF  ACSCITYI OF CACTUPAI = '*'
    ///            OR  ACSCITYI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-LINE-3
    ///            ELSE
    ///                MOVE ACSCITYI OF CACTUPAI TO ACUP-NEW-CUST-ADDR-LINE-3
    ///            END-IF
    ///
    ///            IF  ACSSTTEI OF CACTUPAI = '*'
    ///            OR  ACSSTTEI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-STATE-CD
    ///            ELSE
    ///                MOVE ACSSTTEI OF CACTUPAI TO ACUP-NEW-CUST-ADDR-STATE-CD
    ///            END-IF
    ///
    ///            IF  ACSCTRYI OF CACTUPAI = '*'
    ///            OR  ACSCTRYI OF CACTUPAI = SPACES
    ///               MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-COUNTRY-CD
    ///            ELSE
    ///               MOVE ACSCTRYI OF CACTUPAI TO ACUP-NEW-CUST-ADDR-COUNTRY-CD
    ///            END-IF
    ///
    ///            IF  ACSZIPCI OF CACTUPAI = '*'
    ///            OR  ACSZIPCI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-ADDR-ZIP
    ///            ELSE
    ///                MOVE ACSZIPCI OF CACTUPAI TO ACUP-NEW-CUST-ADDR-ZIP
    ///            END-IF
    ///
    ///            IF  ACSPH1AI OF CACTUPAI = '*'
    ///            OR  ACSPH1AI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-1A
    ///            ELSE
    ///                MOVE ACSPH1AI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-1A
    ///            END-IF
    ///
    ///            IF  ACSPH1BI OF CACTUPAI = '*'
    ///            OR  ACSPH1BI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-1B
    ///            ELSE
    ///                MOVE ACSPH1BI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-1B
    ///            END-IF
    ///
    ///            IF  ACSPH1CI OF CACTUPAI = '*'
    ///            OR  ACSPH1CI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-1C
    ///            ELSE
    ///                MOVE ACSPH1CI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-1C
    ///            END-IF
    ///
    ///            IF  ACSPH2AI OF CACTUPAI = '*'
    ///            OR  ACSPH2AI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-2A
    ///            ELSE
    ///                MOVE ACSPH2AI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-2A
    ///            END-IF
    ///
    ///            IF  ACSPH2BI OF CACTUPAI = '*'
    ///            OR  ACSPH2BI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-2B
    ///            ELSE
    ///                MOVE ACSPH2BI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-2B
    ///            END-IF
    ///
    ///            IF  ACSPH2CI OF CACTUPAI = '*'
    ///            OR  ACSPH2CI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-PHONE-NUM-2C
    ///            ELSE
    ///                MOVE ACSPH2CI OF CACTUPAI TO ACUP-NEW-CUST-PHONE-NUM-2C
    ///            END-IF
    ///       *
    ///       *Government Id
    ///       *
    ///            IF  ACSGOVTI OF CACTUPAI = '*'
    ///            OR  ACSGOVTI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-GOVT-ISSUED-ID
    ///            ELSE
    ///                MOVE ACSGOVTI OF CACTUPAI TO ACUP-NEW-CUST-GOVT-ISSUED-ID
    ///            END-IF
    ///       *
    ///       *EFT Code
    ///       *
    ///            IF  ACSEFTCI OF CACTUPAI = '*'
    ///            OR  ACSEFTCI OF CACTUPAI = SPACES
    ///                MOVE LOW-VALUES           TO ACUP-NEW-CUST-EFT-ACCOUNT-ID
    ///            ELSE
    ///                MOVE ACSEFTCI OF CACTUPAI TO ACUP-NEW-CUST-EFT-ACCOUNT-ID
    ///            END-IF
    ///       *
    ///       *Primary Holder Indicator
    ///       *
    ///            IF  ACSPFLGI OF CACTUPAI = '*'
    ///            OR  ACSPFLGI OF CACTUPAI = SPACES
    ///               MOVE LOW-VALUES            TO ACUP-NEW-CUST-PRI-HOLDER-IND
    ///            ELSE
    ///               MOVE ACSPFLGI OF CACTUPAI  TO ACUP-NEW-CUST-PRI-HOLDER-IND
    ///            END-IF
    ///            .
    /// ```
    fn p1100_receive_map(&mut self) -> Result<(), Leave> {
        let resp = self.cics.receive_map(
            self.s.ws_literals.lit_thismap(),
            self.s.ws_literals.lit_thismapset(),
            self.s.cactupai.as_bytes_mut(),
        );
        self.responded(resp);

        let not_fetched = self.not_fetched();
        let i = &self.s.cactupai;
        let new = &mut self.s.ws_this_progcommarea;
        new.set_acup_new_details(b" "); // all of its items are alphanumeric
        let acct = typed(i.acctsidi(), i.acctsidi().len());
        self.s.cc_work_areas.set_cc_acct_id(&acct);
        new.set_acup_new_acct_id_x(&acct);
        if not_fetched {
            return Ok(());
        }
        for input in ACCOUNT.iter().chain(CUSTOMER) {
            let len = (input.new)(new).len();
            (input.keep)(new, &typed((input.typed)(i), len));
        }
        for amount in AMOUNTS {
            let len = (amount.text)(&self.s.ws_misc_storage).len();
            let text = typed((amount.typed)(i), len);
            (amount.set_text)(&mut self.s.ws_misc_storage, &text);
            if test_numval_c(&text) == 0 {
                (amount.keep)(new, &computed(&text, (amount.new)(new).pic));
            }
        }
        Ok(())
    }

    /// `1200-EDIT-MAP-INPUTS` (`cbl/COACTUPC.cbl:1429-1676`).
    ///
    /// ```text
    ///        1200-EDIT-MAP-INPUTS.
    ///
    ///            SET INPUT-OK                  TO TRUE
    ///
    ///            IF  ACUP-DETAILS-NOT-FETCHED
    ///       *        VALIDATE THE SEARCH KEYS
    ///                PERFORM 1210-EDIT-ACCOUNT
    ///                   THRU 1210-EDIT-ACCOUNT-EXIT
    ///
    ///                MOVE LOW-VALUES           TO ACUP-OLD-ACCT-DATA
    ///
    ///       *       IF THE SEARCH CONDITIONS HAVE PROBLEMS FLAG THEM
    ///               IF  FLG-ACCTFILTER-BLANK
    ///                   SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE
    ///               END-IF
    ///
    ///       *       AT THIS STAGE. NO DETAILS FETCHED. NOTHING MORE TO EDIT.
    ///               GO TO 1200-EDIT-MAP-INPUTS-EXIT
    ///            ELSE
    ///                CONTINUE
    ///            END-IF
    ///       *
    ///       *    SEARCH KEYS ALREADY VALIDATED AND DATA FETCHED
    ///            SET FOUND-ACCOUNT-DATA        TO TRUE
    ///            SET FOUND-ACCT-IN-MASTER      TO TRUE
    ///            SET FLG-ACCTFILTER-ISVALID    TO TRUE
    ///
    ///            SET FOUND-CUST-IN-MASTER      TO TRUE
    ///            SET FLG-CUSTFILTER-ISVALID    TO TRUE
    ///
    ///       *
    ///            PERFORM 1205-COMPARE-OLD-NEW
    ///               THRU 1205-COMPARE-OLD-NEW-EXIT
    ///
    ///            IF  NO-CHANGES-FOUND
    ///            OR  ACUP-CHANGES-OK-NOT-CONFIRMED
    ///            OR  ACUP-CHANGES-OKAYED-AND-DONE
    ///                MOVE LOW-VALUES           TO WS-NON-KEY-FLAGS
    ///                GO TO 1200-EDIT-MAP-INPUTS-EXIT
    ///            END-IF
    ///
    ///            SET ACUP-CHANGES-NOT-OK       TO TRUE
    ///
    ///            MOVE 'Account Status'          TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-ACTIVE-STATUS    TO WS-EDIT-YES-NO
    ///            PERFORM 1220-EDIT-YESNO
    ///               THRU 1220-EDIT-YESNO-EXIT
    ///            MOVE WS-EDIT-YES-NO            TO WS-EDIT-ACCT-STATUS
    ///
    ///            MOVE 'Open Date'              TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-OPEN-DATE       TO WS-EDIT-DATE-CCYYMMDD
    ///            PERFORM EDIT-DATE-CCYYMMDD
    ///               THRU EDIT-DATE-CCYYMMDD-EXIT
    ///            MOVE WS-EDIT-DATE-FLGS        TO WS-EDIT-OPEN-DATE-FLGS
    ///
    ///            MOVE 'Credit Limit'           TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CREDIT-LIMIT-X  TO WS-EDIT-SIGNED-NUMBER-9V2-X
    ///            PERFORM 1250-EDIT-SIGNED-9V2
    ///               THRU 1250-EDIT-SIGNED-9V2-EXIT
    ///            MOVE WS-FLG-SIGNED-NUMBER-EDIT  TO WS-EDIT-CREDIT-LIMIT
    ///
    ///            MOVE 'Expiry Date'            TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-EXPIRAION-DATE  TO WS-EDIT-DATE-CCYYMMDD
    ///            PERFORM EDIT-DATE-CCYYMMDD
    ///               THRU EDIT-DATE-CCYYMMDD-EXIT
    ///            MOVE WS-EDIT-DATE-FLGS        TO WS-EXPIRY-DATE-FLGS
    ///
    ///            MOVE 'Cash Credit Limit'      TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CASH-CREDIT-LIMIT-X
    ///                                          TO WS-EDIT-SIGNED-NUMBER-9V2-X
    ///            PERFORM 1250-EDIT-SIGNED-9V2
    ///               THRU 1250-EDIT-SIGNED-9V2-EXIT
    ///            MOVE WS-FLG-SIGNED-NUMBER-EDIT TO WS-EDIT-CASH-CREDIT-LIMIT
    ///
    ///            MOVE 'Reissue Date'           TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-REISSUE-DATE    TO WS-EDIT-DATE-CCYYMMDD
    ///            PERFORM EDIT-DATE-CCYYMMDD
    ///               THRU EDIT-DATE-CCYYMMDD-EXIT
    ///            MOVE WS-EDIT-DATE-FLGS        TO WS-EDIT-REISSUE-DATE-FLGS
    ///
    ///            MOVE 'Current Balance'        TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CURR-BAL-X      TO WS-EDIT-SIGNED-NUMBER-9V2-X
    ///            PERFORM 1250-EDIT-SIGNED-9V2
    ///               THRU 1250-EDIT-SIGNED-9V2-EXIT
    ///            MOVE WS-FLG-SIGNED-NUMBER-EDIT   TO WS-EDIT-CURR-BAL
    ///
    ///            MOVE 'Current Cycle Credit Limit' TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CURR-CYC-CREDIT-X
    ///                                          TO WS-EDIT-SIGNED-NUMBER-9V2-X
    ///            PERFORM 1250-EDIT-SIGNED-9V2
    ///               THRU 1250-EDIT-SIGNED-9V2-EXIT
    ///            MOVE WS-FLG-SIGNED-NUMBER-EDIT   TO WS-EDIT-CURR-CYC-CREDIT
    ///
    ///            MOVE 'Current Cycle Debit Limit' TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CURR-CYC-DEBIT-X
    ///                                          TO WS-EDIT-SIGNED-NUMBER-9V2-X
    ///            PERFORM 1250-EDIT-SIGNED-9V2
    ///               THRU 1250-EDIT-SIGNED-9V2-EXIT
    ///            MOVE WS-FLG-SIGNED-NUMBER-EDIT   TO WS-EDIT-CURR-CYC-DEBIT
    ///
    ///            MOVE 'SSN'                    TO WS-EDIT-VARIABLE-NAME
    ///            PERFORM 1265-EDIT-US-SSN
    ///               THRU 1265-EDIT-US-SSN-EXIT
    ///
    ///            MOVE 'Date of Birth'          TO WS-EDIT-VARIABLE-NAME
    ///            MOVE   ACUP-NEW-CUST-DOB-YYYY-MM-DD
    ///                                          TO WS-EDIT-DATE-CCYYMMDD
    ///            PERFORM EDIT-DATE-CCYYMMDD
    ///               THRU EDIT-DATE-CCYYMMDD-EXIT
    ///            MOVE WS-EDIT-DATE-FLGS        TO WS-EDIT-DT-OF-BIRTH-FLGS
    ///            IF WS-EDIT-DT-OF-BIRTH-ISVALID
    ///               PERFORM  EDIT-DATE-OF-BIRTH
    ///                  THRU  EDIT-DATE-OF-BIRTH-EXIT
    ///               MOVE WS-EDIT-DATE-FLGS    TO WS-EDIT-DT-OF-BIRTH-FLGS
    ///            END-IF
    ///
    ///            MOVE 'FICO Score'             TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-FICO-SCORE-X
    ///                                          TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 3                        TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EDIT-FICO-SCORE-FLGS
    ///            IF FLG-FICO-SCORE-ISVALID
    ///               PERFORM  1275-EDIT-FICO-SCORE
    ///                  THRU  1275-EDIT-FICO-SCORE-EXIT
    ///            END-IF
    ///       ******************************************************************
    ///       *    Edit names
    ///       ******************************************************************
    ///            MOVE 'First Name'             TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-FIRST-NAME TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 25                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1225-EDIT-ALPHA-REQD
    ///               THRU 1225-EDIT-ALPHA-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                          TO WS-EDIT-FIRST-NAME-FLGS
    ///
    ///            MOVE 'Middle Name'            TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-MIDDLE-NAME TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 25                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1235-EDIT-ALPHA-OPT
    ///               THRU 1235-EDIT-ALPHA-OPT-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                          TO WS-EDIT-MIDDLE-NAME-FLGS
    ///
    ///            MOVE 'Last Name'              TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-LAST-NAME  TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 25                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1225-EDIT-ALPHA-REQD
    ///               THRU 1225-EDIT-ALPHA-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                         TO WS-EDIT-LAST-NAME-FLGS
    ///
    ///            MOVE 'Address Line 1'         TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-ADDR-LINE-1 TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 50                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1215-EDIT-MANDATORY
    ///               THRU 1215-EDIT-MANDATORY-EXIT
    ///            MOVE WS-EDIT-MANDATORY-FLAGS
    ///                                          TO WS-EDIT-ADDRESS-LINE-1-FLGS
    ///
    ///            MOVE 'State'                  TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-ADDR-STATE-CD TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 2                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1225-EDIT-ALPHA-REQD
    ///               THRU 1225-EDIT-ALPHA-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                          TO WS-EDIT-STATE-FLGS
    ///            IF FLG-ALPHA-ISVALID
    ///            PERFORM 1270-EDIT-US-STATE-CD
    ///               THRU 1270-EDIT-US-STATE-CD-EXIT
    ///            END-IF
    ///
    ///
    ///            MOVE 'Zip'                    TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-ADDR-ZIP   TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 5                        TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EDIT-ZIPCODE-FLGS
    ///
    ///       *    Address Line 2 is optional
    ///       *    MOVE 'Address Line 2'         TO WS-EDIT-VARIABLE-NAME
    ///            MOVE 'City'                   TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-ADDR-LINE-3 TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 50                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1225-EDIT-ALPHA-REQD
    ///               THRU 1225-EDIT-ALPHA-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                          TO WS-EDIT-CITY-FLGS
    ///
    ///            MOVE 'Country'                TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-ADDR-COUNTRY-CD
    ///                                         TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 3                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1225-EDIT-ALPHA-REQD
    ///               THRU 1225-EDIT-ALPHA-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHA-ONLY-FLAGS
    ///                                          TO WS-EDIT-COUNTRY-FLGS
    ///
    ///            MOVE 'Phone Number 1'         TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-1
    ///                                          TO WS-EDIT-US-PHONE-NUM
    ///            PERFORM 1260-EDIT-US-PHONE-NUM
    ///               THRU 1260-EDIT-US-PHONE-NUM-EXIT
    ///            MOVE WS-EDIT-US-PHONE-NUM-FLGS
    ///                                          TO  WS-EDIT-PHONE-NUM-1-FLGS
    ///
    ///            MOVE 'Phone Number 2'         TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-2
    ///                                          TO WS-EDIT-US-PHONE-NUM
    ///            PERFORM 1260-EDIT-US-PHONE-NUM
    ///               THRU 1260-EDIT-US-PHONE-NUM-EXIT
    ///            MOVE WS-EDIT-US-PHONE-NUM-FLGS
    ///                                          TO WS-EDIT-PHONE-NUM-2-FLGS
    ///
    ///            MOVE 'EFT Account Id'         TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-EFT-ACCOUNT-ID
    ///                                          TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 10                       TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EFT-ACCOUNT-ID-FLGS
    ///
    ///            MOVE 'Primary Card Holder'    TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-PRI-HOLDER-IND
    ///                                          TO WS-EDIT-YES-NO
    ///            PERFORM 1220-EDIT-YESNO
    ///               THRU 1220-EDIT-YESNO-EXIT
    ///            MOVE WS-EDIT-YES-NO           TO WS-EDIT-PRI-CARDHOLDER
    ///
    ///       *    Cross field edits begin here
    ///            IF  FLG-STATE-ISVALID
    ///            AND FLG-ZIPCODE-ISVALID
    ///                PERFORM 1280-EDIT-US-STATE-ZIP-CD
    ///                   THRU 1280-EDIT-US-STATE-ZIP-CD-EXIT
    ///            END-IF
    ///
    ///            IF INPUT-ERROR
    ///               CONTINUE
    ///            ELSE
    ///               SET ACUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p1200_edit_map_inputs(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_input_flag(b"0");
        if self.not_fetched() {
            self.p1210_edit_account()?;
            let old = &mut self.s.ws_this_progcommarea;
            old.set_acup_old_acct_data(&vec![0; old.acup_old_acct_data().len()]);
            if self.acct_flag() == b" " {
                self.s
                    .ws_misc_storage
                    .set_ws_return_msg(b"No input received");
            }
            return Ok(());
        }

        let m = &mut self.s.ws_misc_storage;
        m.set_ws_info_msg(FOUND);
        m.set_ws_account_master_read_flag(b"1");
        m.set_ws_edit_acct_flag(b"1");
        m.set_ws_cust_master_read_flag(b"1");
        m.set_ws_edit_cust_flag(b"1");
        self.p1205_compare_old_new()?;
        let same = self.s.ws_misc_storage.ws_datachanged_flag() == b"0";
        if same || matches!(self.action(), b'N' | b'C') {
            self.no_flags();
            return Ok(());
        }

        self.set_action(b'E');
        let new = self.s.ws_this_progcommarea.clone();
        let ok = self.edit_yesno(b"Account Status", new.acup_new_active_status())?;
        self.s.ws_misc_storage.set_ws_edit_acct_status(&ok);
        let ok = self.edit_date(b"Open Date", new.acup_new_open_date())?;
        self.s.ws_misc_storage.set_ws_edit_open_date_flgs(&ok);
        self.edit_amount(b"Credit Limit", &CREDIT_LIMIT)?;
        let ok = self.edit_date(b"Expiry Date", new.acup_new_expiraion_date())?;
        self.s.ws_misc_storage.set_ws_expiry_date_flgs(&ok);
        self.edit_amount(b"Cash Credit Limit", &CASH_CREDIT_LIMIT)?;
        let ok = self.edit_date(b"Reissue Date", new.acup_new_reissue_date())?;
        self.s.ws_misc_storage.set_ws_edit_reissue_date_flgs(&ok);
        self.edit_amount(b"Current Balance", &CURR_BAL)?;
        // One byte longer than WS-EDIT-VARIABLE-NAME: its messages say "Limi".
        self.edit_amount(b"Current Cycle Credit Limit", &CURR_CYC_CREDIT)?;
        self.edit_amount(b"Current Cycle Debit Limit", &CURR_CYC_DEBIT)?;

        self.p1265_edit_us_ssn()?;
        let born = new.acup_new_cust_dob_yyyy_mm_dd();
        let mut ok = self.edit_date(b"Date of Birth", born)?;
        if ok == VALID.repeat(3) {
            self.edit_date_of_birth()?;
            ok = self.s.ws_misc_storage.ws_edit_date_flgs().to_vec();
        }
        self.s.ws_misc_storage.set_ws_edit_dt_of_birth_flgs(&ok);
        let ok = self.edit_number(b"FICO Score", new.acup_new_cust_fico_score_x())?;
        self.s.ws_misc_storage.set_ws_edit_fico_score_flgs(&ok);
        if ok == VALID {
            self.p1275_edit_fico_score()?;
        }

        self.about(b"First Name", new.acup_new_cust_first_name());
        self.p1225_edit_alpha_reqd()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_first_name_flgs(&ok);
        self.about(b"Middle Name", new.acup_new_cust_middle_name());
        self.p1235_edit_alpha_opt()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_middle_name_flgs(&ok);
        self.about(b"Last Name", new.acup_new_cust_last_name());
        self.p1225_edit_alpha_reqd()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_last_name_flgs(&ok);

        self.about(b"Address Line 1", new.acup_new_cust_addr_line_1());
        self.p1215_edit_mandatory()?;
        let ok = self.s.ws_misc_storage.ws_edit_mandatory_flags().to_vec();
        self.s.ws_misc_storage.set_ws_edit_address_line_1_flgs(&ok);
        self.about(b"State", new.acup_new_cust_addr_state_cd());
        self.p1225_edit_alpha_reqd()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_state_flgs(&ok);
        if ok == VALID {
            self.p1270_edit_us_state_cd()?;
        }
        let ok = self.edit_number(b"Zip", &new.acup_new_cust_addr_zip()[..5])?;
        self.s.ws_misc_storage.set_ws_edit_zipcode_flgs(&ok);
        self.about(b"City", new.acup_new_cust_addr_line_3());
        self.p1225_edit_alpha_reqd()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_city_flgs(&ok);
        self.about(b"Country", new.acup_new_cust_addr_country_cd());
        self.p1225_edit_alpha_reqd()?;
        let ok = self.alpha_flag();
        self.s.ws_misc_storage.set_ws_edit_country_flgs(&ok);

        let ok = self.edit_phone(b"Phone Number 1", new.acup_new_cust_phone_num_1())?;
        self.s.ws_misc_storage.set_ws_edit_phone_num_1_flgs(&ok);
        let ok = self.edit_phone(b"Phone Number 2", new.acup_new_cust_phone_num_2())?;
        self.s.ws_misc_storage.set_ws_edit_phone_num_2_flgs(&ok);
        let ok = self.edit_number(b"EFT Account Id", new.acup_new_cust_eft_account_id())?;
        self.s.ws_misc_storage.set_ws_eft_account_id_flgs(&ok);
        let ok = self.edit_yesno(b"Primary Card Holder", new.acup_new_cust_pri_holder_ind())?;
        self.s.ws_misc_storage.set_ws_edit_pri_cardholder(&ok);

        let m = &self.s.ws_misc_storage;
        if m.ws_edit_state_flgs() == VALID && m.ws_edit_zipcode_flgs() == VALID {
            self.p1280_edit_us_state_zip_cd()?;
        }
        if !self.wrong_input() {
            self.set_action(b'N');
        }
        Ok(())
    }

    /// `1205-COMPARE-OLD-NEW` (`cbl/COACTUPC.cbl:1681-1775`).
    ///
    /// ```text
    ///        1205-COMPARE-OLD-NEW.
    ///            SET NO-CHANGES-FOUND           TO TRUE
    ///
    ///            IF  ACUP-NEW-ACCT-ID-X         = ACUP-OLD-ACCT-ID-X
    ///            AND FUNCTION UPPER-CASE (
    ///                ACUP-NEW-ACTIVE-STATUS)    =
    ///                FUNCTION UPPER-CASE (
    ///                ACUP-OLD-ACTIVE-STATUS)
    ///            AND ACUP-NEW-CURR-BAL          = ACUP-OLD-CURR-BAL
    ///            AND ACUP-NEW-CREDIT-LIMIT      = ACUP-OLD-CREDIT-LIMIT
    ///            AND ACUP-NEW-CASH-CREDIT-LIMIT = ACUP-OLD-CASH-CREDIT-LIMIT
    ///            AND ACUP-NEW-OPEN-DATE         = ACUP-OLD-OPEN-DATE
    ///            AND ACUP-NEW-EXPIRAION-DATE    = ACUP-OLD-EXPIRAION-DATE
    ///            AND ACUP-NEW-REISSUE-DATE      = ACUP-OLD-REISSUE-DATE
    ///            AND ACUP-NEW-CURR-CYC-CREDIT   = ACUP-OLD-CURR-CYC-CREDIT
    ///            AND ACUP-NEW-CURR-CYC-DEBIT    = ACUP-OLD-CURR-CYC-DEBIT
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-GROUP-ID))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-GROUP-ID))
    ///                CONTINUE
    ///            ELSE
    ///                SET CHANGE-HAS-OCCURRED   TO TRUE
    ///                GO TO 1205-COMPARE-OLD-NEW-EXIT
    ///            END-IF
    ///
    ///
    ///            IF  FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ID-X))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ID-X))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-FIRST-NAME))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-FIRST-NAME))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-MIDDLE-NAME))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-MIDDLE-NAME))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-LAST-NAME))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-LAST-NAME))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-LINE-1))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-LINE-1))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-LINE-2))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-LINE-2))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-LINE-3))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-LINE-3))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-STATE-CD))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-STATE-CD))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-COUNTRY-CD))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-COUNTRY-CD))
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-ADDR-ZIP))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-ADDR-ZIP))
    ///            AND ACUP-NEW-CUST-PHONE-NUM-1A = ACUP-OLD-CUST-PHONE-NUM-1A
    ///            AND ACUP-NEW-CUST-PHONE-NUM-1B = ACUP-OLD-CUST-PHONE-NUM-1B
    ///            AND ACUP-NEW-CUST-PHONE-NUM-1C = ACUP-OLD-CUST-PHONE-NUM-1C
    ///            AND ACUP-NEW-CUST-PHONE-NUM-2A = ACUP-OLD-CUST-PHONE-NUM-2A
    ///            AND ACUP-NEW-CUST-PHONE-NUM-2B = ACUP-OLD-CUST-PHONE-NUM-2B
    ///            AND ACUP-NEW-CUST-PHONE-NUM-2C = ACUP-OLD-CUST-PHONE-NUM-2C
    ///            AND ACUP-NEW-CUST-SSN-X       = ACUP-OLD-CUST-SSN-X
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-GOVT-ISSUED-ID ))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-GOVT-ISSUED-ID))
    ///            AND ACUP-NEW-CUST-DOB-YYYY-MM-DD
    ///                                      = ACUP-OLD-CUST-DOB-YYYY-MM-DD
    ///            AND ACUP-NEW-CUST-EFT-ACCOUNT-ID
    ///                                      = ACUP-OLD-CUST-EFT-ACCOUNT-ID
    ///            AND FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-NEW-CUST-PRI-HOLDER-IND))=
    ///                FUNCTION UPPER-CASE (
    ///                FUNCTION TRIM (ACUP-OLD-CUST-PRI-HOLDER-IND))
    ///            AND ACUP-NEW-CUST-FICO-SCORE-X
    ///                                      = ACUP-OLD-CUST-FICO-SCORE-X
    ///                SET NO-CHANGES-DETECTED   TO TRUE
    ///            ELSE
    ///                SET CHANGE-HAS-OCCURRED   TO TRUE
    ///                GO TO 1205-COMPARE-OLD-NEW-EXIT
    ///            END-IF
    ///
    ///            .
    /// ```
    fn p1205_compare_old_new(&mut self) -> Result<(), Leave> {
        let p = &self.s.ws_this_progcommarea;
        let account = p.acup_new_acct_id_x() == p.acup_old_acct_id_x()
            && p.acup_new_active_status()
                .eq_ignore_ascii_case(p.acup_old_active_status())
            && p.acup_new_curr_bal() == p.acup_old_curr_bal()
            && p.acup_new_credit_limit() == p.acup_old_credit_limit()
            && p.acup_new_cash_credit_limit() == p.acup_old_cash_credit_limit()
            && p.acup_new_open_date() == p.acup_old_open_date()
            && p.acup_new_expiraion_date() == p.acup_old_expiraion_date()
            && p.acup_new_reissue_date() == p.acup_old_reissue_date()
            && p.acup_new_curr_cyc_credit() == p.acup_old_curr_cyc_credit()
            && p.acup_new_curr_cyc_debit() == p.acup_old_curr_cyc_debit()
            && alike(p.acup_new_group_id(), p.acup_old_group_id());
        // Letter for letter: the telephone numbers' parts, the SSN, the date of
        // birth, the EFT account and the score.
        let exact = |new: &[u8], old: &[u8]| new == old;
        let customer = alike(p.acup_new_cust_id_x(), p.acup_old_cust_id_x())
            && alike(p.acup_new_cust_first_name(), p.acup_old_cust_first_name())
            && alike(p.acup_new_cust_middle_name(), p.acup_old_cust_middle_name())
            && alike(p.acup_new_cust_last_name(), p.acup_old_cust_last_name())
            && alike(p.acup_new_cust_addr_line_1(), p.acup_old_cust_addr_line_1())
            && alike(p.acup_new_cust_addr_line_2(), p.acup_old_cust_addr_line_2())
            && alike(p.acup_new_cust_addr_line_3(), p.acup_old_cust_addr_line_3())
            && alike(
                p.acup_new_cust_addr_state_cd(),
                p.acup_old_cust_addr_state_cd(),
            )
            && alike(
                p.acup_new_cust_addr_country_cd(),
                p.acup_old_cust_addr_country_cd(),
            )
            && alike(p.acup_new_cust_addr_zip(), p.acup_old_cust_addr_zip())
            && exact(
                p.acup_new_cust_phone_num_1a(),
                p.acup_old_cust_phone_num_1a(),
            )
            && exact(
                p.acup_new_cust_phone_num_1b(),
                p.acup_old_cust_phone_num_1b(),
            )
            && exact(
                p.acup_new_cust_phone_num_1c(),
                p.acup_old_cust_phone_num_1c(),
            )
            && exact(
                p.acup_new_cust_phone_num_2a(),
                p.acup_old_cust_phone_num_2a(),
            )
            && exact(
                p.acup_new_cust_phone_num_2b(),
                p.acup_old_cust_phone_num_2b(),
            )
            && exact(
                p.acup_new_cust_phone_num_2c(),
                p.acup_old_cust_phone_num_2c(),
            )
            && exact(p.acup_new_cust_ssn_x(), p.acup_old_cust_ssn_x())
            && alike(
                p.acup_new_cust_govt_issued_id(),
                p.acup_old_cust_govt_issued_id(),
            )
            && exact(
                p.acup_new_cust_dob_yyyy_mm_dd(),
                p.acup_old_cust_dob_yyyy_mm_dd(),
            )
            && exact(
                p.acup_new_cust_eft_account_id(),
                p.acup_old_cust_eft_account_id(),
            )
            && alike(
                p.acup_new_cust_pri_holder_ind(),
                p.acup_old_cust_pri_holder_ind(),
            )
            && exact(
                p.acup_new_cust_fico_score_x(),
                p.acup_old_cust_fico_score_x(),
            );
        let m = &mut self.s.ws_misc_storage;
        if account && customer {
            m.set_ws_datachanged_flag(b"0");
            m.set_ws_return_msg(NO_CHANGES);
        } else {
            m.set_ws_datachanged_flag(b"1");
        }
        Ok(())
    }

    /// `1210-EDIT-ACCOUNT` (`cbl/COACTUPC.cbl:1783-1818`).
    ///
    /// ```text
    ///        1210-EDIT-ACCOUNT.
    ///            SET FLG-ACCTFILTER-NOT-OK    TO TRUE
    ///
    ///       *    Not supplied
    ///            IF CC-ACCT-ID   EQUAL LOW-VALUES
    ///            OR CC-ACCT-ID   EQUAL SPACES
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ACCTFILTER-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  SET WS-PROMPT-FOR-ACCT TO TRUE
    ///               END-IF
    ///               MOVE ZEROES               TO CDEMO-ACCT-ID
    ///                                            ACUP-NEW-ACCT-ID
    ///               GO TO  1210-EDIT-ACCOUNT-EXIT
    ///            END-IF
    ///
    ///       *    Not numeric
    ///       *    Not 11 characters
    ///            MOVE CC-ACCT-ID              TO ACUP-NEW-ACCT-ID
    ///            IF CC-ACCT-ID   IS NOT NUMERIC
    ///            OR CC-ACCT-ID-N EQUAL ZEROS
    ///               SET INPUT-ERROR TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                 STRING
    ///                  'Account Number if supplied must be a 11 digit'
    ///                  ' Non-Zero Number'
    ///                 DELIMITED BY SIZE
    ///                 INTO WS-RETURN-MSG
    ///               END-IF
    ///               MOVE ZEROES               TO CDEMO-ACCT-ID
    ///               GO TO 1210-EDIT-ACCOUNT-EXIT
    ///            ELSE
    ///               MOVE CC-ACCT-ID TO CDEMO-ACCT-ID
    ///               SET FLG-ACCTFILTER-ISVALID TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn p1210_edit_account(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
        let acct = self.s.cc_work_areas.cc_acct_id().to_vec();
        if blank(&acct) {
            self.input_error();
            self.s.ws_misc_storage.set_ws_edit_acct_flag(b" ");
            self.message_if_off(b"Account number not provided");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
            self.s
                .ws_this_progcommarea
                .set_acup_new_acct_id(&literal(0));
            return Ok(());
        }
        self.s
            .ws_this_progcommarea
            .set_acup_new_acct_id(&number(&acct));
        let zero = self.s.cc_work_areas.cc_acct_id_n_stored().whole() == 0;
        if !numeric(&acct) || zero {
            self.input_error();
            self.message_if_off(b"Account Number if supplied must be a 11 digit Non-Zero Number");
            self.s.carddemo_commarea.set_cdemo_acct_id(&literal(0));
        } else {
            self.s.carddemo_commarea.set_cdemo_acct_id(&number(&acct));
            self.s.ws_misc_storage.set_ws_edit_acct_flag(b"1");
        }
        Ok(())
    }

    /// `1215-EDIT-MANDATORY` (`cbl/COACTUPC.cbl:1824-1851`).
    ///
    /// ```text
    ///        1215-EDIT-MANDATORY.
    ///       *    Initialize
    ///            SET FLG-MANDATORY-NOT-OK    TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                        EQUAL LOW-VALUES
    ///            OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                        EQUAL SPACES
    ///            OR FUNCTION LENGTH(FUNCTION TRIM(
    ///               WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    ///
    ///               SET INPUT-ERROR          TO TRUE
    ///               SET FLG-MANDATORY-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///
    ///               GO TO  1215-EDIT-MANDATORY-EXIT
    ///            END-IF
    ///
    ///            SET FLG-MANDATORY-ISVALID   TO TRUE
    ///            .
    /// ```
    fn p1215_edit_mandatory(&mut self) -> Result<(), Leave> {
        let flag = if blank(&self.edited()) {
            self.refuse(b" must be supplied.");
            BLANK
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_mandatory_flags(flag);
        Ok(())
    }

    /// `1220-EDIT-YESNO` (`cbl/COACTUPC.cbl:1856-1893`).
    ///
    /// ```text
    ///        1220-EDIT-YESNO.
    ///       *    Must be Y or N
    ///       *    SET FLG-YES-NO-NOT-OK         TO TRUE
    ///       *
    ///       *    Not supplied
    ///            IF WS-EDIT-YES-NO             EQUAL LOW-VALUES
    ///            OR WS-EDIT-YES-NO             EQUAL SPACES
    ///            OR WS-EDIT-YES-NO             EQUAL ZEROS
    ///               SET INPUT-ERROR            TO TRUE
    ///               SET FLG-YES-NO-BLANK       TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1220-EDIT-YESNO-EXIT
    ///            END-IF
    ///
    ///
    ///            IF FLG-YES-NO-ISVALID
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR             TO TRUE
    ///               SET FLG-YES-NO-NOT-OK       TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be Y or N.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1220-EDIT-YESNO-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1220_edit_yesno(&mut self) -> Result<(), Leave> {
        match self.s.ws_misc_storage.ws_edit_yes_no() {
            b"\0" | b" " | b"0" => {
                self.s.ws_misc_storage.set_ws_edit_yes_no(BLANK);
                self.refuse(b" must be supplied.");
            }
            b"Y" | b"N" => {}
            _ => {
                self.s.ws_misc_storage.set_ws_edit_yes_no(WRONG);
                self.refuse(b" must be Y or N.");
            }
        }
        Ok(())
    }

    /// `1225-EDIT-ALPHA-REQD` (`cbl/COACTUPC.cbl:1898-1950`).
    ///
    /// ```text
    ///        1225-EDIT-ALPHA-REQD.
    ///       *    Initialize
    ///            SET FLG-ALPHA-NOT-OK              TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                              EQUAL LOW-VALUES
    ///            OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                EQUAL SPACES
    ///            OR FUNCTION LENGTH(FUNCTION TRIM(
    ///               WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    ///
    ///               SET INPUT-ERROR                TO TRUE
    ///               SET FLG-ALPHA-BLANK            TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///
    ///               GO TO  1225-EDIT-ALPHA-REQD-EXIT
    ///            END-IF
    ///
    ///       *    Only Alphabets and space allowed
    ///            MOVE LIT-ALL-ALPHA-FROM-X   TO LIT-ALL-ALPHA-FROM
    ///            INSPECT WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///              CONVERTING LIT-ALL-ALPHA-FROM
    ///                      TO LIT-ALPHA-SPACES-TO
    ///
    ///            IF FUNCTION LENGTH(
    ///                    FUNCTION TRIM(
    ///                    WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                   )) = 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ALPHA-NOT-OK      TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' can have alphabets only.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1225-EDIT-ALPHA-REQD-EXIT
    ///            END-IF
    ///
    ///            SET FLG-ALPHA-ISVALID        TO TRUE
    ///            .
    /// ```
    fn p1225_edit_alpha_reqd(&mut self) -> Result<(), Leave> {
        if blank(&self.edited()) {
            self.s.ws_misc_storage.set_ws_edit_alpha_only_flags(BLANK);
            self.refuse(b" must be supplied.");
            return Ok(());
        }
        self.edit_letters();
        Ok(())
    }

    /// `1235-EDIT-ALPHA-OPT` (`cbl/COACTUPC.cbl:2012-2056`).
    ///
    /// ```text
    ///        1235-EDIT-ALPHA-OPT.
    ///       *    Initialize
    ///            SET FLG-ALPHA-NOT-OK              TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                              EQUAL LOW-VALUES
    ///            OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                EQUAL SPACES
    ///            OR FUNCTION LENGTH(FUNCTION TRIM(
    ///               WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    ///
    ///               SET FLG-ALPHA-ISVALID          TO TRUE
    ///               GO TO  1235-EDIT-ALPHA-OPT-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///       *    Only Alphabets and space allowed
    ///            MOVE LIT-ALL-ALPHA-FROM-X    TO LIT-ALL-ALPHA-FROM
    ///            INSPECT WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///              CONVERTING LIT-ALL-ALPHA-FROM
    ///                      TO LIT-ALPHA-SPACES-TO
    ///
    ///            IF FUNCTION LENGTH(
    ///                    FUNCTION TRIM(
    ///                    WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                   )) = 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ALPHA-NOT-OK      TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' can have alphabets only.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1235-EDIT-ALPHA-OPT-EXIT
    ///            END-IF
    ///
    ///            SET FLG-ALPHA-ISVALID        TO TRUE
    ///            .
    /// ```
    fn p1235_edit_alpha_opt(&mut self) -> Result<(), Leave> {
        if blank(&self.edited()) {
            self.s.ws_misc_storage.set_ws_edit_alpha_only_flags(VALID);
            return Ok(());
        }
        self.edit_letters();
        Ok(())
    }

    /// `1245-EDIT-NUM-REQD` (`cbl/COACTUPC.cbl:2109-2175`).
    ///
    /// ```text
    ///        1245-EDIT-NUM-REQD.
    ///       *    Initialize
    ///            SET FLG-ALPHNANUM-NOT-OK          TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                                              EQUAL LOW-VALUES
    ///            OR WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                EQUAL SPACES
    ///            OR FUNCTION LENGTH(FUNCTION TRIM(
    ///               WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH))) = 0
    ///
    ///               SET INPUT-ERROR                TO TRUE
    ///               SET FLG-ALPHNANUM-BLANK        TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///
    ///               GO TO  1245-EDIT-NUM-REQD-EXIT
    ///            END-IF
    ///
    ///       *    Only all numeric allowed
    ///
    ///            IF WS-EDIT-ALPHANUM-ONLY(1:WS-EDIT-ALPHANUM-LENGTH)
    ///                   IS NUMERIC
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be all numeric.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1245-EDIT-NUM-REQD-EXIT
    ///            END-IF
    ///
    ///       *    Must not be zero
    ///
    ///            IF FUNCTION NUMVAL(WS-EDIT-ALPHANUM-ONLY(1:
    ///                               WS-EDIT-ALPHANUM-LENGTH)) = 0
    ///               SET INPUT-ERROR           TO TRUE
    ///               SET FLG-ALPHNANUM-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must not be zero.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1245-EDIT-NUM-REQD-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///
    ///            SET FLG-ALPHNANUM-ISVALID    TO TRUE
    ///            .
    /// ```
    fn p1245_edit_num_reqd(&mut self) -> Result<(), Leave> {
        let text = self.edited();
        let flag = if blank(&text) {
            self.refuse(b" must be supplied.");
            BLANK
        } else if !numeric(&text) {
            self.refuse(b" must be all numeric.");
            WRONG
        } else if text.iter().all(|&b| b == b'0') {
            self.refuse(b" must not be zero.");
            WRONG
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_alphanum_only_flags(flag);
        Ok(())
    }

    /// `1250-EDIT-SIGNED-9V2` (`cbl/COACTUPC.cbl:2180-2219`).
    ///
    /// ```text
    ///        1250-EDIT-SIGNED-9V2.
    ///            SET FLG-SIGNED-NUMBER-NOT-OK    TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-SIGNED-NUMBER-9V2-X  EQUAL LOW-VALUES
    ///            OR WS-EDIT-SIGNED-NUMBER-9V2-X  EQUAL SPACES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-SIGNED-NUMBER-BLANK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1250-EDIT-SIGNED-9V2-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            IF FUNCTION TEST-NUMVAL-C(WS-EDIT-SIGNED-NUMBER-9V2-X) = 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR             TO TRUE
    ///               SET FLG-SIGNED-NUMBER-NOT-OK   TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' is not valid'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO  1250-EDIT-SIGNED-9V2-EXIT
    ///
    ///            END-IF
    ///
    ///       *    If we got here all edits were cleared
    ///            SET FLG-SIGNED-NUMBER-ISVALID  TO TRUE
    ///            .
    /// ```
    fn p1250_edit_signed_9v2(&mut self) -> Result<(), Leave> {
        let text = self.s.ws_misc_storage.ws_edit_signed_number_9v2_x();
        let (empty, bad) = (blank(text), test_numval_c(text) != 0);
        let flag = if empty {
            self.refuse(b" must be supplied.");
            BLANK
        } else if bad {
            self.refuse(b" is not valid");
            WRONG
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_flg_signed_number_edit(flag);
        Ok(())
    }

    /// `1260-EDIT-US-PHONE-NUM` (`cbl/COACTUPC.cbl:2225-2245`).
    ///
    /// ```text
    ///        1260-EDIT-US-PHONE-NUM.
    ///
    ///       *    The database stores date in X(15) format (999)999-9999
    ///       *                                             1234567890123
    ///       *    So we take the X(15) input into WS-EDIT-US-PHONE-NUM
    ///       *    and edit it
    ///
    ///            SET WS-EDIT-US-PHONE-IS-INVALID TO TRUE
    ///       *    Not mandatory to enter a phone number
    ///            IF  (WS-EDIT-US-PHONE-NUMA EQUAL SPACES
    ///            OR   WS-EDIT-US-PHONE-NUMA EQUAL LOW-VALUES)
    ///            AND (WS-EDIT-US-PHONE-NUMB EQUAL SPACES
    ///            OR   WS-EDIT-US-PHONE-NUMB EQUAL LOW-VALUES)
    ///            AND (WS-EDIT-US-PHONE-NUMA EQUAL SPACES
    ///            OR   WS-EDIT-US-PHONE-NUMC EQUAL LOW-VALUES)
    ///                 SET WS-EDIT-US-PHONE-IS-VALID TO TRUE
    ///                 GO TO EDIT-US-PHONE-EXIT
    ///            ELSE
    ///                 CONTINUE
    ///            END-IF
    ///            .
    /// ```
    fn p1260_edit_us_phone_num(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_us_phone_num_flgs(b"000");
        // A telephone number need not be given. (The third test reads the area
        // code for spaces where it means the line number: a line number of spaces
        // is not taken for none, but 1100 makes those low-values.)
        let area = m.ws_edit_us_phone_numa();
        if blank(area)
            && blank(m.ws_edit_us_phone_numb())
            && (area == b"   " || m.ws_edit_us_phone_numc() == [0; 4])
        {
            m.set_ws_edit_us_phone_num_flgs(&VALID.repeat(3));
            return Ok(());
        }
        self.edit_area_code()
    }

    /// `EDIT-AREA-CODE` (`cbl/COACTUPC.cbl:2246-2315`).
    ///
    /// ```text
    ///        EDIT-AREA-CODE.
    ///            IF WS-EDIT-US-PHONE-NUMA EQUAL SPACES
    ///            OR WS-EDIT-US-PHONE-NUMA EQUAL LOW-VALUES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-EDIT-US-PHONEA-BLANK    TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Area code must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-PREFIX
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMA       IS NUMERIC
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                 TO TRUE
    ///               SET  FLG-EDIT-US-PHONEA-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Area code must be A 3 digit number.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-PREFIX
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMA-N = 0
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-EDIT-US-PHONEA-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Area code cannot be zero'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-PREFIX
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            MOVE FUNCTION TRIM (WS-EDIT-US-PHONE-NUMA)
    ///              TO WS-US-PHONE-AREA-CODE-TO-EDIT
    ///            IF VALID-GENERAL-PURP-CODE
    ///                CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-EDIT-US-PHONEA-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Not valid North America general purpose area code'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-PREFIX
    ///            END-IF
    ///
    ///            SET FLG-EDIT-US-PHONEA-ISVALID    TO TRUE
    ///            .
    /// ```
    fn edit_area_code(&mut self) -> Result<(), Leave> {
        let area = self.s.ws_misc_storage.ws_edit_us_phone_numa().to_vec();
        let flag = if blank(&area) {
            self.refuse(b": Area code must be supplied.");
            BLANK
        } else if !numeric(&area) {
            self.refuse(b": Area code must be A 3 digit number.");
            WRONG
        } else if area == b"000" {
            self.refuse(b": Area code cannot be zero");
            WRONG
        } else {
            self.s
                .ws_us_phone_area_code_to_edit
                .set_ws_us_phone_area_code_to_edit(&area);
            if AREA_CODES.iter().any(|code| code[..] == area[..]) {
                VALID
            } else {
                self.refuse(b": Not valid North America general purpose area code");
                WRONG
            }
        };
        self.s.ws_misc_storage.set_ws_edit_us_phonea_flg(flag);
        self.edit_us_phone_prefix()
    }

    /// `EDIT-US-PHONE-PREFIX` (`cbl/COACTUPC.cbl:2316-2368`).
    ///
    /// ```text
    ///        EDIT-US-PHONE-PREFIX.
    ///
    ///            IF WS-EDIT-US-PHONE-NUMB EQUAL SPACES
    ///            OR WS-EDIT-US-PHONE-NUMB EQUAL LOW-VALUES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-EDIT-US-PHONEB-BLANK    TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Prefix code must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-LINENUM
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMB          IS NUMERIC
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                 TO TRUE
    ///               SET  FLG-EDIT-US-PHONEB-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Prefix code must be A 3 digit number.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-LINENUM
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMB-N = 0
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-EDIT-US-PHONEB-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Prefix code cannot be zero'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-LINENUM
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            SET FLG-EDIT-US-PHONEB-ISVALID    TO TRUE
    ///            .
    /// ```
    fn edit_us_phone_prefix(&mut self) -> Result<(), Leave> {
        let prefix = self.s.ws_misc_storage.ws_edit_us_phone_numb().to_vec();
        let flag = if blank(&prefix) {
            self.refuse(b": Prefix code must be supplied.");
            BLANK
        } else if !numeric(&prefix) {
            self.refuse(b": Prefix code must be A 3 digit number.");
            WRONG
        } else if prefix == b"000" {
            self.refuse(b": Prefix code cannot be zero");
            WRONG
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_edit_us_phoneb(flag);
        self.edit_us_phone_linenum()
    }

    /// `EDIT-US-PHONE-LINENUM` (`cbl/COACTUPC.cbl:2370-2422`).
    ///
    /// ```text
    ///        EDIT-US-PHONE-LINENUM.
    ///            IF WS-EDIT-US-PHONE-NUMC EQUAL SPACES
    ///            OR WS-EDIT-US-PHONE-NUMC EQUAL LOW-VALUES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-EDIT-US-PHONEC-BLANK    TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Line number code must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO EDIT-US-PHONE-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMC          IS NUMERIC
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                 TO TRUE
    ///               SET  FLG-EDIT-US-PHONEC-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Line number code must be A 4 digit number.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-EXIT
    ///            END-IF
    ///
    ///            IF  WS-EDIT-US-PHONE-NUMC-N = 0
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-EDIT-US-PHONEC-NOT-OK  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Line number code cannot be zero'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  EDIT-US-PHONE-EXIT
    ///            ELSE
    ///                CONTINUE
    ///            END-IF
    ///
    ///
    ///            SET FLG-EDIT-US-PHONEC-ISVALID    TO TRUE
    ///            .
    /// ```
    fn edit_us_phone_linenum(&mut self) -> Result<(), Leave> {
        let line = self.s.ws_misc_storage.ws_edit_us_phone_numc().to_vec();
        let flag = if blank(&line) {
            self.refuse(b": Line number code must be supplied.");
            BLANK
        } else if !numeric(&line) {
            self.refuse(b": Line number code must be A 4 digit number.");
            WRONG
        } else if line == b"0000" {
            self.refuse(b": Line number code cannot be zero");
            WRONG
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_edit_phonec(flag);
        Ok(())
    }

    /// `1265-EDIT-US-SSN` (`cbl/COACTUPC.cbl:2431-2488`).
    ///
    /// ```text
    ///        1265-EDIT-US-SSN.
    ///       *Format xxx-xx-xxxx
    ///       *Part1 :should have 3 digits
    ///       *Part2 :should have 2 digits and it should be from 01 to 99
    ///       *Part3 should have 4 digits from 0001 to 9999.
    ///       ******************************************************************
    ///       *    Edit SSN Part 1
    ///       ******************************************************************
    ///            MOVE 'SSN: First 3 chars'     TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-SSN-1      TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 3                        TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EDIT-US-SSN-PART1-FLGS
    ///
    ///       *Part1 :should not be 000, 666, or between 900 and 999
    ///            IF FLG-EDIT-US-SSN-PART1-ISVALID
    ///               MOVE ACUP-NEW-CUST-SSN-1   TO WS-EDIT-US-SSN-PART1
    ///               IF INVALID-SSN-PART1
    ///               SET INPUT-ERROR            TO TRUE
    ///               SET FLG-EDIT-US-SSN-PART1-NOT-OK
    ///                                  TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': should not be 000, 666, or between 900 and 999'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               ELSE
    ///                 CONTINUE
    ///               END-IF
    ///            END-IF
    ///
    ///       ******************************************************************
    ///       *    Edit SSN Part 2
    ///       ******************************************************************
    ///            MOVE 'SSN 4th & 5th chars'    TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-SSN-2      TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 2                        TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EDIT-US-SSN-PART2-FLGS
    ///
    ///
    ///       ******************************************************************
    ///       *    Edit SSN Part 3
    ///       ******************************************************************
    ///            MOVE 'SSN Last 4 chars'       TO WS-EDIT-VARIABLE-NAME
    ///            MOVE ACUP-NEW-CUST-SSN-3      TO WS-EDIT-ALPHANUM-ONLY
    ///            MOVE 4                        TO WS-EDIT-ALPHANUM-LENGTH
    ///            PERFORM 1245-EDIT-NUM-REQD
    ///               THRU 1245-EDIT-NUM-REQD-EXIT
    ///            MOVE WS-EDIT-ALPHANUM-ONLY-FLAGS
    ///                                          TO WS-EDIT-US-SSN-PART3-FLGS
    ///            .
    /// ```
    fn p1265_edit_us_ssn(&mut self) -> Result<(), Leave> {
        let new = self.s.ws_this_progcommarea.clone();
        let ok = self.edit_number(b"SSN: First 3 chars", new.acup_new_cust_ssn_1())?;
        self.s.ws_misc_storage.set_ws_edit_us_ssn_part1_flgs(&ok);
        // An END-IF is missing: the other two parts are looked at only if the
        // first is a number.
        if ok != VALID {
            return Ok(());
        }
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_edit_us_ssn_part1(new.acup_new_cust_ssn_1());
        if matches!(
            m.ws_edit_us_ssn_part1_n_stored().whole(),
            0 | 666 | 900..=999
        ) {
            m.set_ws_edit_us_ssn_part1_flgs(WRONG);
            self.refuse(b": should not be 000, 666, or between 900 and 999");
        }
        let ok = self.edit_number(b"SSN 4th & 5th chars", new.acup_new_cust_ssn_2())?;
        self.s.ws_misc_storage.set_ws_edit_us_ssn_part2_flgs(&ok);
        let ok = self.edit_number(b"SSN Last 4 chars", new.acup_new_cust_ssn_3())?;
        self.s.ws_misc_storage.set_ws_edit_us_ssn_part3_flgs(&ok);
        Ok(())
    }

    /// `1270-EDIT-US-STATE-CD` (`cbl/COACTUPC.cbl:2493-2510`).
    ///
    /// ```text
    ///        1270-EDIT-US-STATE-CD.
    ///            MOVE ACUP-NEW-CUST-ADDR-STATE-CD TO US-STATE-CODE-TO-EDIT
    ///            IF VALID-US-STATE-CODE
    ///                CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-STATE-NOT-OK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': is not a valid state code'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1270-EDIT-US-STATE-CD-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1270_edit_us_state_cd(&mut self) -> Result<(), Leave> {
        let state = self.s.ws_this_progcommarea.acup_new_cust_addr_state_cd();
        self.s
            .us_state_code_to_edit
            .set_us_state_code_to_edit(state);
        if !STATES.iter().any(|code| code[..] == *state) {
            self.s.ws_misc_storage.set_ws_edit_state_flgs(WRONG);
            self.refuse(b": is not a valid state code");
        }
        Ok(())
    }

    /// `1275-EDIT-FICO-SCORE` (`cbl/COACTUPC.cbl:2514-2530`).
    ///
    /// ```text
    ///        1275-EDIT-FICO-SCORE.
    ///            IF FICO-RANGE-IS-VALID
    ///                CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-FICO-SCORE-NOT-OK    TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': should be between 300 and 850'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1275-EDIT-FICO-SCORE-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1275_edit_fico_score(&mut self) -> Result<(), Leave> {
        let score = self
            .s
            .ws_this_progcommarea
            .acup_new_cust_fico_score_stored();
        if !(300..=850).contains(&score.whole()) {
            self.s.ws_misc_storage.set_ws_edit_fico_score_flgs(WRONG);
            self.refuse(b": should be between 300 and 850");
        }
        Ok(())
    }

    /// `1280-EDIT-US-STATE-ZIP-CD` (`cbl/COACTUPC.cbl:2536-2557`).
    ///
    /// ```text
    ///        1280-EDIT-US-STATE-ZIP-CD.
    ///            STRING ACUP-NEW-CUST-ADDR-STATE-CD
    ///                   ACUP-NEW-CUST-ADDR-ZIP(1:2)
    ///              DELIMITED BY SIZE
    ///              INTO US-STATE-AND-FIRST-ZIP2
    ///
    ///            IF VALID-US-STATE-ZIP-CD2-COMBO
    ///                CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-STATE-NOT-OK         TO TRUE
    ///               SET FLG-ZIPCODE-NOT-OK       TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    'Invalid zip code for state'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                  END-STRING
    ///               END-IF
    ///               GO TO  1280-EDIT-US-STATE-ZIP-CD-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p1280_edit_us_state_zip_cd(&mut self) -> Result<(), Leave> {
        let p = &self.s.ws_this_progcommarea;
        let pair = [
            p.acup_new_cust_addr_state_cd(),
            &p.acup_new_cust_addr_zip()[..2],
        ]
        .concat();
        self.s
            .us_state_zipcode_to_edit
            .set_us_state_and_first_zip2(&pair);
        if !STATE_ZIPS.iter().any(|code| code[..] == pair[..]) {
            self.input_error();
            let m = &mut self.s.ws_misc_storage;
            m.set_ws_edit_state_flgs(WRONG);
            m.set_ws_edit_zipcode_flgs(WRONG);
            self.message_if_off(b"Invalid zip code for state");
        }
        Ok(())
    }

    /// `2000-DECIDE-ACTION` (`cbl/COACTUPC.cbl:2562-2642`).
    ///
    /// ```text
    ///        2000-DECIDE-ACTION.
    ///            EVALUATE TRUE
    ///       ******************************************************************
    ///       *       NO DETAILS SHOWN.
    ///       *       SO GET THEM AND SETUP DETAIL EDIT SCREEN
    ///       ******************************************************************
    ///               WHEN ACUP-DETAILS-NOT-FETCHED
    ///       ******************************************************************
    ///       *       CHANGES MADE. BUT USER CANCELS
    ///       ******************************************************************
    ///               WHEN CCARD-AID-PFK12
    ///                  IF  FLG-ACCTFILTER-ISVALID
    ///                      SET WS-RETURN-MSG-OFF       TO TRUE
    ///                      PERFORM 9000-READ-ACCT
    ///                         THRU 9000-READ-ACCT-EXIT
    ///                      IF FOUND-CUST-IN-MASTER
    ///                         SET ACUP-SHOW-DETAILS    TO TRUE
    ///                      END-IF
    ///                  END-IF
    ///       ******************************************************************
    ///       *       DETAILS SHOWN
    ///       *       CHECK CHANGES AND ASK CONFIRMATION IF GOOD
    ///       ******************************************************************
    ///               WHEN ACUP-SHOW-DETAILS
    ///                  IF INPUT-ERROR
    ///                  OR NO-CHANGES-DETECTED
    ///                     CONTINUE
    ///                  ELSE
    ///                     SET ACUP-CHANGES-OK-NOT-CONFIRMED TO TRUE
    ///                  END-IF
    ///       ******************************************************************
    ///       *       DETAILS SHOWN
    ///       *       BUT INPUT EDIT ERRORS FOUND
    ///       ******************************************************************
    ///               WHEN ACUP-CHANGES-NOT-OK
    ///                   CONTINUE
    ///       ******************************************************************
    ///       *       DETAILS EDITED , FOUND OK, CONFIRM SAVE REQUESTED
    ///       *       CONFIRMATION GIVEN.SO SAVE THE CHANGES
    ///       ******************************************************************
    ///               WHEN ACUP-CHANGES-OK-NOT-CONFIRMED
    ///                AND CCARD-AID-PFK05
    ///                  PERFORM 9600-WRITE-PROCESSING
    ///                     THRU 9600-WRITE-PROCESSING-EXIT
    ///                  EVALUATE TRUE
    ///                     WHEN COULD-NOT-LOCK-ACCT-FOR-UPDATE
    ///                          SET ACUP-CHANGES-OKAYED-LOCK-ERROR TO TRUE
    ///                     WHEN LOCKED-BUT-UPDATE-FAILED
    ///                        SET ACUP-CHANGES-OKAYED-BUT-FAILED TO TRUE
    ///                     WHEN DATA-WAS-CHANGED-BEFORE-UPDATE
    ///                         SET ACUP-SHOW-DETAILS            TO TRUE
    ///                     WHEN OTHER
    ///                        SET ACUP-CHANGES-OKAYED-AND-DONE   TO TRUE
    ///                  END-EVALUATE
    ///       ******************************************************************
    ///       *       DETAILS EDITED , FOUND OK, CONFIRM SAVE REQUESTED
    ///       *       CONFIRMATION NOT GIVEN. SO SHOW DETAILS AGAIN
    ///       ******************************************************************
    ///               WHEN ACUP-CHANGES-OK-NOT-CONFIRMED
    ///                   CONTINUE
    ///       ******************************************************************
    ///       *       SHOW CONFIRMATION. GO BACK TO SQUARE 1
    ///       ******************************************************************
    ///               WHEN ACUP-CHANGES-OKAYED-AND-DONE
    ///                   SET ACUP-SHOW-DETAILS TO TRUE
    ///                   IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES
    ///                   OR CDEMO-FROM-TRANID    EQUAL SPACES
    ///                      MOVE ZEROES       TO CDEMO-ACCT-ID
    ///                                           CDEMO-CARD-NUM
    ///                      MOVE LOW-VALUES   TO CDEMO-ACCT-STATUS
    ///                   END-IF
    ///               WHEN OTHER
    ///                    MOVE LIT-THISPGM    TO ABEND-CULPRIT
    ///                    MOVE '0001'         TO ABEND-CODE
    ///                    MOVE SPACES         TO ABEND-REASON
    ///                    MOVE 'UNEXPECTED DATA SCENARIO'
    ///                                        TO ABEND-MSG
    ///                    PERFORM ABEND-ROUTINE
    ///                       THRU ABEND-ROUTINE-EXIT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p2000_decide_action(&mut self) -> Result<(), Leave> {
        let key = self.s.cc_work_areas.ccard_aid().to_vec();
        if self.not_fetched() || key == b"PFK12" {
            if self.acct_flag() == b"1" {
                self.s.ws_misc_storage.set_ws_return_msg(b" ");
                self.p9000_read_acct()?;
                if self.s.ws_misc_storage.ws_cust_master_read_flag() == b"1" {
                    self.set_action(b'S');
                }
            }
            return Ok(());
        }
        match self.action() {
            b'S' => {
                if !self.wrong_input() && !self.returned(NO_CHANGES) {
                    self.set_action(b'N');
                }
            }
            b'E' => {}
            b'N' if key == b"PFK05" => {
                self.p9600_write_processing()?;
                // A customer that could not be locked is none of these: the
                // screen then says the changes are committed, and none is.
                self.set_action(if self.returned(NOT_LOCKED) {
                    b'L'
                } else if self.returned(NOT_UPDATED) {
                    b'F'
                } else if self.returned(CHANGED) {
                    b'S'
                } else {
                    b'C'
                });
            }
            b'N' => {}
            // 0000-MAIN has dealt with C, L and F.
            _ => {
                let a = &mut self.s.abend_data;
                a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
                a.set_abend_code(b"0001");
                a.set_abend_reason(b" ");
                a.set_abend_msg(b"UNEXPECTED DATA SCENARIO");
                return self.abend_routine();
            }
        }
        Ok(())
    }

    /// `3000-SEND-MAP` (`cbl/COACTUPC.cbl:2649-2662`).
    ///
    /// ```text
    ///        3000-SEND-MAP.
    ///            PERFORM 3100-SCREEN-INIT
    ///               THRU 3100-SCREEN-INIT-EXIT
    ///            PERFORM 3200-SETUP-SCREEN-VARS
    ///               THRU 3200-SETUP-SCREEN-VARS-EXIT
    ///            PERFORM 3250-SETUP-INFOMSG
    ///               THRU 3250-SETUP-INFOMSG-EXIT
    ///            PERFORM 3300-SETUP-SCREEN-ATTRS
    ///               THRU 3300-SETUP-SCREEN-ATTRS-EXIT
    ///            PERFORM 3390-SETUP-INFOMSG-ATTRS
    ///               THRU 3390-SETUP-INFOMSG-ATTRS-EXIT
    ///            PERFORM 3400-SEND-SCREEN
    ///               THRU 3400-SEND-SCREEN-EXIT
    ///            .
    /// ```
    fn p3000_send_map(&mut self) -> Result<(), Leave> {
        self.p3100_screen_init()?;
        self.p3200_setup_screen_vars()?;
        self.p3250_setup_infomsg()?;
        self.p3300_setup_screen_attrs()?;
        self.p3390_setup_infomsg_attrs()?;
        self.p3400_send_screen()
    }

    /// `3100-SCREEN-INIT` (`cbl/COACTUPC.cbl:2668-2692`).
    ///
    /// ```text
    ///        3100-SCREEN-INIT.
    ///            MOVE LOW-VALUES TO CACTUPAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    ///
    ///            MOVE CCDA-TITLE01              TO TITLE01O OF CACTUPAO
    ///            MOVE CCDA-TITLE02              TO TITLE02O OF CACTUPAO
    ///            MOVE LIT-THISTRANID            TO TRNNAMEO OF CACTUPAO
    ///            MOVE LIT-THISPGM               TO PGMNAMEO OF CACTUPAO
    ///
    ///            MOVE FUNCTION CURRENT-DATE     TO WS-CURDATE-DATA
    ///
    ///            MOVE WS-CURDATE-MONTH          TO WS-CURDATE-MM
    ///            MOVE WS-CURDATE-DAY            TO WS-CURDATE-DD
    ///            MOVE WS-CURDATE-YEAR(3:2)      TO WS-CURDATE-YY
    ///
    ///            MOVE WS-CURDATE-MM-DD-YY       TO CURDATEO OF CACTUPAO
    ///
    ///            MOVE WS-CURTIME-HOURS          TO WS-CURTIME-HH
    ///            MOVE WS-CURTIME-MINUTE         TO WS-CURTIME-MM
    ///            MOVE WS-CURTIME-SECOND         TO WS-CURTIME-SS
    ///
    ///            MOVE WS-CURTIME-HH-MM-SS       TO CURTIMEO OF CACTUPAO
    ///
    ///            .
    /// ```
    fn p3100_screen_init(&mut self) -> Result<(), Leave> {
        self.out(|o| o.as_bytes_mut().fill(0));
        let now = self.cics.current_date();
        self.s.ws_date_time.set_ws_curdate_data(&now);

        let title01 = self.s.ccda_screen_title.ccda_title01().to_vec();
        let title02 = self.s.ccda_screen_title.ccda_title02().to_vec();
        let tranid = self.s.ws_literals.lit_thistranid().to_vec();
        let pgmname = self.s.ws_literals.lit_thispgm().to_vec();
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
        Ok(())
    }

    /// `3200-SETUP-SCREEN-VARS` (`cbl/COACTUPC.cbl:2698-2726`).
    ///
    /// ```text
    ///        3200-SETUP-SCREEN-VARS.
    ///       *    INITIALIZE SEARCH CRITERIA
    ///            IF CDEMO-PGM-ENTER
    ///               CONTINUE
    ///            ELSE
    ///               IF CC-ACCT-ID-N = 0
    ///               AND FLG-ACCTFILTER-ISVALID
    ///                  MOVE LOW-VALUES                TO ACCTSIDO OF CACTUPAO
    ///               ELSE
    ///                  MOVE CC-ACCT-ID                TO ACCTSIDO OF CACTUPAO
    ///               END-IF
    ///
    ///               EVALUATE TRUE
    ///                 WHEN ACUP-DETAILS-NOT-FETCHED
    ///                 WHEN CC-ACCT-ID-N =  0
    ///                   PERFORM 3201-SHOW-INITIAL-VALUES
    ///                      THRU 3201-SHOW-INITIAL-VALUES-EXIT
    ///                WHEN ACUP-SHOW-DETAILS
    ///                   PERFORM 3202-SHOW-ORIGINAL-VALUES
    ///                      THRU 3202-SHOW-ORIGINAL-VALUES-EXIT
    ///                WHEN ACUP-CHANGES-MADE
    ///                   PERFORM 3203-SHOW-UPDATED-VALUES
    ///                      THRU 3203-SHOW-UPDATED-VALUES-EXIT
    ///                WHEN OTHER
    ///                   PERFORM 3202-SHOW-ORIGINAL-VALUES
    ///                      THRU 3202-SHOW-ORIGINAL-VALUES-EXIT
    ///               END-EVALUATE
    ///             END-IF
    ///            .
    /// ```
    fn p3200_setup_screen_vars(&mut self) -> Result<(), Leave> {
        if self.context() == 0 {
            return Ok(());
        }
        let w = &self.s.cc_work_areas;
        let zero = w.cc_acct_id_n_stored().whole() == 0;
        if !(zero && self.acct_flag() == b"1") {
            let acct = w.cc_acct_id().to_vec();
            self.out(|o| o.set_acctsido(&acct));
        }
        if self.not_fetched() || zero {
            return self.p3201_show_initial_values();
        }
        if matches!(self.action(), b'E' | b'N' | b'C' | b'L' | b'F') {
            self.p3203_show_updated_values()
        } else {
            self.p3202_show_original_values()
        }
    }

    /// `3201-SHOW-INITIAL-VALUES` (`cbl/COACTUPC.cbl:2731-2781`).
    ///
    /// ```text
    ///        3201-SHOW-INITIAL-VALUES.
    ///            MOVE LOW-VALUES                     TO  ACSTTUSO OF CACTUPAO
    ///                                                    ACRDLIMO OF CACTUPAO
    ///       *Account Limits
    ///                                                    ACURBALO OF CACTUPAO
    ///                                                    ACSHLIMO OF CACTUPAO
    ///                                                    ACRCYCRO OF CACTUPAO
    ///                                                    ACRCYDBO OF CACTUPAO
    ///       *Account Dates
    ///                                                    OPNYEARO OF CACTUPAO
    ///                                                    OPNMONO  OF CACTUPAO
    ///                                                    OPNDAYO  OF CACTUPAO
    ///                                                    EXPYEARO OF CACTUPAO
    ///                                                    EXPMONO  OF CACTUPAO
    ///                                                    EXPDAYO  OF CACTUPAO
    ///                                                    RISYEARO OF CACTUPAO
    ///                                                    RISMONO  OF CACTUPAO
    ///                                                    RISDAYO  OF CACTUPAO
    ///                                                    AADDGRPO OF CACTUPAO
    ///       *Customer data
    ///                                                    ACSTNUMO OF CACTUPAO
    ///                                                    ACTSSN1O OF CACTUPAO
    ///                                                    ACTSSN2O OF CACTUPAO
    ///                                                    ACTSSN3O OF CACTUPAO
    ///                                                    ACSTFCOO OF CACTUPAO
    ///                                                    DOBYEARO OF CACTUPAO
    ///                                                    DOBMONO  OF CACTUPAO
    ///                                                    DOBDAYO  OF CACTUPAO
    ///                                                    ACSFNAMO OF CACTUPAO
    ///                                                    ACSMNAMO OF CACTUPAO
    ///                                                    ACSLNAMO OF CACTUPAO
    ///       *Customer address and contact info
    ///                                                    ACSADL1O OF CACTUPAO
    ///                                                    ACSADL2O OF CACTUPAO
    ///                                                    ACSCITYO OF CACTUPAO
    ///                                                    ACSSTTEO OF CACTUPAO
    ///                                                    ACSZIPCO OF CACTUPAO
    ///                                                    ACSCTRYO OF CACTUPAO
    ///
    ///                                                    ACSPH1AO OF CACTUPAO
    ///                                                    ACSPH1BO OF CACTUPAO
    ///                                                    ACSPH1CO OF CACTUPAO
    ///                                                    ACSPH2AO OF CACTUPAO
    ///                                                    ACSPH2BO OF CACTUPAO
    ///                                                    ACSPH2CO OF CACTUPAO
    ///
    ///       *Customer other good stuff
    ///                                                    ACSGOVTO OF CACTUPAO
    ///                                                    ACSEFTCO OF CACTUPAO
    ///                                                    ACSPFLGO OF CACTUPAO
    ///            .
    /// ```
    fn p3201_show_initial_values(&mut self) -> Result<(), Leave> {
        // Low-values in every field, which 3100-SCREEN-INIT has put there.
        Ok(())
    }

    /// `3202-SHOW-ORIGINAL-VALUES` (`cbl/COACTUPC.cbl:2787-2865`).
    ///
    /// ```text
    ///        3202-SHOW-ORIGINAL-VALUES.
    ///
    ///            MOVE LOW-VALUES                     TO WS-NON-KEY-FLAGS
    ///
    ///            SET PROMPT-FOR-CHANGES              TO TRUE
    ///
    ///            IF FOUND-ACCT-IN-MASTER
    ///            OR FOUND-CUST-IN-MASTER
    ///               MOVE ACUP-OLD-ACTIVE-STATUS      TO ACSTTUSO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-CURR-BAL-N         TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACURBALO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-CREDIT-LIMIT-N     TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRDLIMO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-CASH-CREDIT-LIMIT-N
    ///                                                TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACSHLIMO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-CURR-CYC-CREDIT-N  TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRCYCRO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-CURR-CYC-DEBIT-N   TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRCYDBO OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-OPEN-YEAR          TO OPNYEARO OF CACTUPAO
    ///               MOVE ACUP-OLD-OPEN-MON           TO OPNMONO  OF CACTUPAO
    ///               MOVE ACUP-OLD-OPEN-DAY           TO OPNDAYO  OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-EXP-YEAR           TO EXPYEARO OF CACTUPAO
    ///               MOVE ACUP-OLD-EXP-MON            TO EXPMONO  OF CACTUPAO
    ///               MOVE ACUP-OLD-EXP-DAY            TO EXPDAYO  OF CACTUPAO
    ///
    ///               MOVE ACUP-OLD-REISSUE-YEAR       TO RISYEARO OF CACTUPAO
    ///               MOVE ACUP-OLD-REISSUE-MON        TO RISMONO  OF CACTUPAO
    ///               MOVE ACUP-OLD-REISSUE-DAY        TO RISDAYO  OF CACTUPAO
    ///               MOVE ACUP-OLD-GROUP-ID           TO AADDGRPO OF CACTUPAO
    ///            END-IF
    ///
    ///            IF FOUND-CUST-IN-MASTER
    ///               MOVE ACUP-OLD-CUST-ID-X          TO ACSTNUMO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-SSN-X(1:3)    TO ACTSSN1O OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-SSN-X(4:2)    TO ACTSSN2O OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-SSN-X(6:4)    TO ACTSSN3O OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-FICO-SCORE-X  TO ACSTFCOO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-DOB-YEAR      TO DOBYEARO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-DOB-MON       TO DOBMONO  OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-DOB-DAY       TO DOBDAYO  OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-FIRST-NAME    TO ACSFNAMO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-MIDDLE-NAME   TO ACSMNAMO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-LAST-NAME     TO ACSLNAMO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-LINE-1   TO ACSADL1O OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-LINE-2   TO ACSADL2O OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-LINE-3   TO ACSCITYO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-STATE-CD TO ACSSTTEO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-ZIP      TO ACSZIPCO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-ADDR-COUNTRY-CD
    ///                                                TO ACSCTRYO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-1(2:3)
    ///                                                TO ACSPH1AO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-1(6:3)
    ///                                                TO ACSPH1BO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-1(10:4)
    ///                                                TO ACSPH1CO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-2(2:3)
    ///                                                TO ACSPH2AO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-2(6:3)
    ///                                                TO ACSPH2BO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PHONE-NUM-2(10:4)
    ///                                                TO ACSPH2CO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-GOVT-ISSUED-ID
    ///                                                TO ACSGOVTO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-EFT-ACCOUNT-ID
    ///                                                TO ACSEFTCO OF CACTUPAO
    ///               MOVE ACUP-OLD-CUST-PRI-HOLDER-IND
    ///                                                TO ACSPFLGO OF CACTUPAO
    ///            END-IF
    ///            .
    /// ```
    fn p3202_show_original_values(&mut self) -> Result<(), Leave> {
        self.no_flags();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_info_msg(PROMPT_CHANGES);
        let customer = m.ws_cust_master_read_flag() == b"1";
        if customer || m.ws_account_master_read_flag() == b"1" {
            self.show_inputs(ACCOUNT, |input| input.old);
            for amount in AMOUNTS {
                let mut old = (amount.old)(&self.s.ws_this_progcommarea);
                self.show_amount(amount, &mut old);
                (amount.keep_old)(&mut self.s.ws_this_progcommarea, &old);
            }
        }
        if customer {
            self.show_inputs(CUSTOMER, |input| input.old);
        }
        Ok(())
    }

    /// `3203-SHOW-UPDATED-VALUES` (`cbl/COACTUPC.cbl:2870-2949`).
    ///
    /// ```text
    ///        3203-SHOW-UPDATED-VALUES.
    ///
    ///            MOVE ACUP-NEW-ACTIVE-STATUS         TO ACSTTUSO OF CACTUPAO
    ///
    ///            IF FLG-CRED-LIMIT-ISVALID
    ///               MOVE ACUP-NEW-CREDIT-LIMIT-N     TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRDLIMO OF CACTUPAO
    ///            ELSE
    ///               MOVE ACUP-NEW-CREDIT-LIMIT-X     TO ACRDLIMO OF CACTUPAO
    ///            END-IF
    ///
    ///            IF FLG-CASH-CREDIT-LIMIT-ISVALID
    ///               MOVE ACUP-NEW-CASH-CREDIT-LIMIT-N
    ///                                                TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACSHLIMO OF CACTUPAO
    ///            ELSE
    ///               MOVE ACUP-NEW-CASH-CREDIT-LIMIT-X
    ///                                                TO ACSHLIMO OF CACTUPAO
    ///            END-IF
    ///
    ///            IF FLG-CURR-BAL-ISVALID
    ///               MOVE ACUP-NEW-CURR-BAL-N         TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACURBALO OF CACTUPAO
    ///            ELSE
    ///               MOVE ACUP-NEW-CURR-BAL-X         TO ACURBALO OF CACTUPAO
    ///            END-IF
    ///
    ///            IF FLG-CURR-CYC-CREDIT-ISVALID
    ///               MOVE ACUP-NEW-CURR-CYC-CREDIT-N  TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRCYCRO OF CACTUPAO
    ///            ELSE
    ///               MOVE ACUP-NEW-CURR-CYC-CREDIT-X  TO ACRCYCRO OF CACTUPAO
    ///            END-IF
    ///
    ///            IF FLG-CURR-CYC-DEBIT-ISVALID
    ///               MOVE ACUP-NEW-CURR-CYC-DEBIT-N   TO WS-EDIT-CURRENCY-9-2-F
    ///               MOVE WS-EDIT-CURRENCY-9-2-F      TO ACRCYDBO OF CACTUPAO
    ///            ELSE
    ///               MOVE ACUP-NEW-CURR-CYC-DEBIT-X   TO ACRCYDBO OF CACTUPAO
    ///            END-IF
    ///
    ///            MOVE ACUP-NEW-OPEN-YEAR             TO OPNYEARO OF CACTUPAO
    ///            MOVE ACUP-NEW-OPEN-MON              TO OPNMONO  OF CACTUPAO
    ///            MOVE ACUP-NEW-OPEN-DAY              TO OPNDAYO  OF CACTUPAO
    ///
    ///            MOVE ACUP-NEW-EXP-YEAR              TO EXPYEARO OF CACTUPAO
    ///            MOVE ACUP-NEW-EXP-MON               TO EXPMONO  OF CACTUPAO
    ///            MOVE ACUP-NEW-EXP-DAY               TO EXPDAYO  OF CACTUPAO
    ///            MOVE ACUP-NEW-REISSUE-YEAR          TO RISYEARO OF CACTUPAO
    ///            MOVE ACUP-NEW-REISSUE-MON           TO RISMONO  OF CACTUPAO
    ///            MOVE ACUP-NEW-REISSUE-DAY           TO RISDAYO  OF CACTUPAO
    ///            MOVE ACUP-NEW-GROUP-ID              TO AADDGRPO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ID-X             TO ACSTNUMO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-SSN-1            TO ACTSSN1O OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-SSN-2            TO ACTSSN2O OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-SSN-3            TO ACTSSN3O OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-FICO-SCORE-X     TO ACSTFCOO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-DOB-YEAR         TO DOBYEARO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-DOB-MON          TO DOBMONO  OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-DOB-DAY          TO DOBDAYO  OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-FIRST-NAME       TO ACSFNAMO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-MIDDLE-NAME      TO ACSMNAMO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-LAST-NAME        TO ACSLNAMO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-LINE-1      TO ACSADL1O OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-LINE-2      TO ACSADL2O OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-LINE-3      TO ACSCITYO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-STATE-CD    TO ACSSTTEO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-ZIP         TO ACSZIPCO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-ADDR-COUNTRY-CD  TO ACSCTRYO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-1A     TO ACSPH1AO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-1B     TO ACSPH1BO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-1C     TO ACSPH1CO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-2A     TO ACSPH2AO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-2B     TO ACSPH2BO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PHONE-NUM-2C     TO ACSPH2CO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-GOVT-ISSUED-ID   TO ACSGOVTO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-EFT-ACCOUNT-ID   TO ACSEFTCO OF CACTUPAO
    ///            MOVE ACUP-NEW-CUST-PRI-HOLDER-IND   TO ACSPFLGO OF CACTUPAO
    ///
    ///            .
    /// ```
    fn p3203_show_updated_values(&mut self) -> Result<(), Leave> {
        self.show_inputs(ACCOUNT, |input| input.new);
        for amount in AMOUNTS {
            if (amount.flag)(&self.s.ws_misc_storage) == VALID {
                let mut new = (amount.new)(&self.s.ws_this_progcommarea);
                self.show_amount(amount, &mut new);
                (amount.keep_new)(&mut self.s.ws_this_progcommarea, &new);
            } else {
                let text = (amount.text)(&self.s.ws_misc_storage).to_vec();
                self.out(|o| (amount.show)(o, &text));
            }
        }
        self.show_inputs(CUSTOMER, |input| input.new);
        Ok(())
    }

    /// `3250-SETUP-INFOMSG` (`cbl/COACTUPC.cbl:2955-2982`).
    ///
    /// ```text
    ///        3250-SETUP-INFOMSG.
    ///       *    SETUP INFORMATION MESSAGE
    ///            EVALUATE TRUE
    ///                WHEN CDEMO-PGM-ENTER
    ///                     SET  PROMPT-FOR-SEARCH-KEYS TO TRUE
    ///                WHEN ACUP-DETAILS-NOT-FETCHED
    ///                    SET PROMPT-FOR-SEARCH-KEYS      TO TRUE
    ///                WHEN ACUP-SHOW-DETAILS
    ///                     SET PROMPT-FOR-CHANGES         TO TRUE
    ///                WHEN ACUP-CHANGES-NOT-OK
    ///                     SET PROMPT-FOR-CHANGES         TO TRUE
    ///                WHEN ACUP-CHANGES-OK-NOT-CONFIRMED
    ///                     SET PROMPT-FOR-CONFIRMATION    TO TRUE
    ///                WHEN ACUP-CHANGES-OKAYED-AND-DONE
    ///                     SET CONFIRM-UPDATE-SUCCESS     TO TRUE
    ///
    ///                WHEN ACUP-CHANGES-OKAYED-LOCK-ERROR
    ///                     SET INFORM-FAILURE             TO TRUE
    ///                WHEN ACUP-CHANGES-OKAYED-BUT-FAILED
    ///                     SET INFORM-FAILURE             TO TRUE
    ///                WHEN WS-NO-INFO-MESSAGE
    ///                    SET PROMPT-FOR-SEARCH-KEYS      TO TRUE
    ///            END-EVALUATE
    ///
    ///            MOVE WS-INFO-MSG                    TO INFOMSGO OF CACTUPAO
    ///
    ///            MOVE WS-RETURN-MSG                  TO ERRMSGO OF CACTUPAO
    ///            .
    /// ```
    fn p3250_setup_infomsg(&mut self) -> Result<(), Leave> {
        let no_info = blank(self.s.ws_misc_storage.ws_info_msg());
        let info = match self.action() {
            _ if self.context() == 0 || self.not_fetched() => Some(PROMPT),
            b'S' | b'E' => Some(PROMPT_CHANGES),
            b'N' => Some(PROMPT_CONFIRM),
            b'C' => Some(SUCCESS),
            b'L' | b'F' => Some(FAILURE),
            _ if no_info => Some(PROMPT),
            _ => None,
        };
        let m = &mut self.s.ws_misc_storage;
        if let Some(info) = info {
            m.set_ws_info_msg(info);
        }
        let (error, info) = (m.ws_return_msg().to_vec(), m.ws_info_msg().to_vec());
        self.out(|o| {
            o.set_infomsgo(&info);
            o.set_errmsgo(&error);
        });
        Ok(())
    }

    /// `3300-SETUP-SCREEN-ATTRS` (`cbl/COACTUPC.cbl:2986-3436`).
    ///
    /// ```text
    ///        3300-SETUP-SCREEN-ATTRS.
    ///
    ///       *    PROTECT ALL FIELDS
    ///            PERFORM 3310-PROTECT-ALL-ATTRS
    ///               THRU 3310-PROTECT-ALL-ATTRS-EXIT
    ///
    ///       *    UNPROTECT BASED ON CONTEXT
    ///            EVALUATE TRUE
    ///               WHEN ACUP-DETAILS-NOT-FETCHED
    ///       *            Make Account Id editable
    ///                    MOVE DFHBMFSE      TO ACCTSIDA OF CACTUPAI
    ///               WHEN  ACUP-SHOW-DETAILS
    ///               WHEN  ACUP-CHANGES-NOT-OK
    ///                    PERFORM 3320-UNPROTECT-FEW-ATTRS
    ///                       THRU 3320-UNPROTECT-FEW-ATTRS-EXIT
    ///               WHEN ACUP-CHANGES-OK-NOT-CONFIRMED
    ///               WHEN ACUP-CHANGES-OKAYED-AND-DONE
    ///                    CONTINUE
    ///               WHEN OTHER
    ///                    MOVE DFHBMFSE      TO ACCTSIDA OF CACTUPAI
    ///            END-EVALUATE
    ///
    ///       *    POSITION CURSOR - ORDER BASED ON SCREEN LOCATION
    ///            EVALUATE TRUE
    ///               WHEN FOUND-ACCOUNT-DATA
    ///               WHEN NO-CHANGES-DETECTED
    ///                   MOVE -1              TO ACSTTUSL OF CACTUPAI
    ///               WHEN FLG-ACCTFILTER-NOT-OK
    ///               WHEN FLG-ACCTFILTER-BLANK
    ///                    MOVE -1             TO ACCTSIDL OF CACTUPAI
    ///       *    Account Status
    ///               WHEN FLG-ACCT-STATUS-NOT-OK
    ///               WHEN FLG-ACCT-STATUS-BLANK
    ///                   MOVE -1              TO ACSTTUSL OF CACTUPAI
    ///       *    Open Year
    ///               WHEN FLG-OPEN-YEAR-NOT-OK
    ///               WHEN FLG-OPEN-YEAR-BLANK
    ///                   MOVE -1              TO OPNYEARL OF CACTUPAI
    ///       *    Open Month
    ///               WHEN FLG-OPEN-MONTH-NOT-OK
    ///               WHEN FLG-OPEN-MONTH-BLANK
    ///                   MOVE -1              TO OPNMONL  OF CACTUPAI
    ///       *    Open Day
    ///               WHEN FLG-OPEN-DAY-NOT-OK
    ///               WHEN FLG-OPEN-DAY-BLANK
    ///                   MOVE -1              TO OPNDAYL  OF CACTUPAI
    ///       *    Credit Limit
    ///               WHEN FLG-CRED-LIMIT-NOT-OK
    ///               WHEN FLG-CRED-LIMIT-BLANK
    ///                   MOVE -1              TO ACRDLIML OF CACTUPAI
    ///       *    Expiry Year
    ///               WHEN FLG-EXPIRY-YEAR-NOT-OK
    ///               WHEN FLG-EXPIRY-YEAR-BLANK
    ///                   MOVE -1              TO EXPYEARL OF CACTUPAI
    ///       *    Expiry Month
    ///               WHEN FLG-EXPIRY-MONTH-NOT-OK
    ///               WHEN FLG-EXPIRY-MONTH-BLANK
    ///                   MOVE -1              TO EXPMONL  OF CACTUPAI
    ///       *    Expiry Day
    ///               WHEN FLG-EXPIRY-DAY-NOT-OK
    ///               WHEN FLG-EXPIRY-DAY-BLANK
    ///                   MOVE -1              TO EXPDAYL  OF CACTUPAI
    ///       *    Cash credit limit
    ///               WHEN FLG-CASH-CREDIT-LIMIT-NOT-OK
    ///               WHEN FLG-CASH-CREDIT-LIMIT-BLANK
    ///                   MOVE -1              TO ACSHLIML OF CACTUPAI
    ///       *    Reissue Year
    ///               WHEN FLG-REISSUE-YEAR-NOT-OK
    ///               WHEN FLG-REISSUE-YEAR-BLANK
    ///                   MOVE -1              TO RISYEARL OF CACTUPAI
    ///       *    Expiry Month
    ///               WHEN FLG-REISSUE-MONTH-NOT-OK
    ///               WHEN FLG-REISSUE-MONTH-BLANK
    ///                   MOVE -1              TO RISMONL  OF CACTUPAI
    ///       *    Expiry Day
    ///               WHEN FLG-REISSUE-DAY-NOT-OK
    ///               WHEN FLG-REISSUE-DAY-BLANK
    ///                   MOVE -1              TO RISDAYL  OF CACTUPAI
    ///
    ///       *    Current Balance
    ///               WHEN FLG-CURR-BAL-NOT-OK
    ///               WHEN FLG-CURR-BAL-BLANK
    ///                   MOVE -1              TO ACURBALL OF CACTUPAI
    ///       *    Current Cycle Credit
    ///               WHEN FLG-CURR-CYC-CREDIT-NOT-OK
    ///               WHEN FLG-CURR-CYC-CREDIT-BLANK
    ///                   MOVE -1              TO ACRCYCRL OF CACTUPAI
    ///       *    Current Cycle Debit
    ///               WHEN FLG-CURR-CYC-DEBIT-NOT-OK
    ///               WHEN FLG-CURR-CYC-DEBIT-BLANK
    ///                   MOVE -1              TO ACRCYDBL OF CACTUPAI
    ///       *    SSN Part 1
    ///               WHEN FLG-EDIT-US-SSN-PART1-NOT-OK
    ///               WHEN FLG-EDIT-US-SSN-PART1-BLANK
    ///                   MOVE -1              TO ACTSSN1L OF CACTUPAI
    ///       *    SSN Part 2
    ///               WHEN FLG-EDIT-US-SSN-PART2-NOT-OK
    ///               WHEN FLG-EDIT-US-SSN-PART2-BLANK
    ///                   MOVE -1              TO ACTSSN2L  OF CACTUPAI
    ///       *    SSN Part 3
    ///               WHEN FLG-EDIT-US-SSN-PART3-NOT-OK
    ///               WHEN FLG-EDIT-US-SSN-PART3-BLANK
    ///                   MOVE -1              TO ACTSSN3L  OF CACTUPAI
    ///       *    Date of Birth Year
    ///               WHEN FLG-DT-OF-BIRTH-YEAR-NOT-OK
    ///               WHEN FLG-DT-OF-BIRTH-YEAR-BLANK
    ///                   MOVE -1              TO DOBYEARL OF CACTUPAI
    ///       *    Date of Birth Month
    ///               WHEN FLG-DT-OF-BIRTH-MONTH-NOT-OK
    ///               WHEN FLG-DT-OF-BIRTH-MONTH-BLANK
    ///                   MOVE -1              TO DOBMONL  OF CACTUPAI
    ///       *    Date of Birth Day
    ///               WHEN FLG-DT-OF-BIRTH-DAY-NOT-OK
    ///               WHEN FLG-DT-OF-BIRTH-DAY-BLANK
    ///                   MOVE -1              TO DOBDAYL  OF CACTUPAI
    ///       *    FICO Score
    ///               WHEN FLG-FICO-SCORE-NOT-OK
    ///               WHEN FLG-FICO-SCORE-BLANK
    ///                   MOVE -1              TO ACSTFCOL OF CACTUPAI
    ///       *    First Name
    ///               WHEN FLG-FIRST-NAME-NOT-OK
    ///               WHEN FLG-FIRST-NAME-BLANK
    ///                   MOVE -1              TO ACSFNAML OF CACTUPAI
    ///       *    Middle Name
    ///               WHEN FLG-MIDDLE-NAME-NOT-OK
    ///                   MOVE -1              TO ACSMNAML OF CACTUPAI
    ///       *    Last Name
    ///               WHEN FLG-LAST-NAME-NOT-OK
    ///               WHEN FLG-LAST-NAME-BLANK
    ///                   MOVE -1              TO ACSLNAML OF CACTUPAI
    ///       *    Address Line 1
    ///               WHEN FLG-ADDRESS-LINE-1-NOT-OK
    ///               WHEN FLG-ADDRESS-LINE-1-BLANK
    ///                   MOVE -1              TO ACSADL1L OF CACTUPAI
    ///       *    State (appears next to Line 2 on screen before city)
    ///               WHEN FLG-STATE-NOT-OK
    ///               WHEN FLG-STATE-BLANK
    ///                   MOVE -1              TO ACSSTTEL OF CACTUPAI
    ///       *    Address Line 2 has no edits
    ///       *    Zip code
    ///               WHEN FLG-ZIPCODE-NOT-OK
    ///               WHEN FLG-ZIPCODE-BLANK
    ///                   MOVE -1              TO ACSZIPCL OF CACTUPAI
    ///       *    Address Line 3 (City)
    ///               WHEN FLG-CITY-NOT-OK
    ///               WHEN FLG-CITY-BLANK
    ///                   MOVE -1              TO ACSCITYL OF CACTUPAI
    ///       *    Country edits.
    ///               WHEN FLG-COUNTRY-NOT-OK
    ///               WHEN FLG-COUNTRY-BLANK
    ///                   MOVE -1              TO ACSCTRYL OF CACTUPAI
    ///       *    Phone 1
    ///               WHEN FLG-PHONE-NUM-1A-NOT-OK
    ///               WHEN FLG-PHONE-NUM-1A-BLANK
    ///                   MOVE -1              TO ACSPH1AL OF CACTUPAI
    ///               WHEN FLG-PHONE-NUM-1B-NOT-OK
    ///               WHEN FLG-PHONE-NUM-1B-BLANK
    ///                   MOVE -1              TO ACSPH1BL OF CACTUPAI
    ///               WHEN FLG-PHONE-NUM-1C-NOT-OK
    ///               WHEN FLG-PHONE-NUM-1C-BLANK
    ///                   MOVE -1              TO ACSPH1CL OF CACTUPAI
    ///       *    Phone 2
    ///               WHEN FLG-PHONE-NUM-2A-NOT-OK
    ///               WHEN FLG-PHONE-NUM-2A-BLANK
    ///                   MOVE -1              TO ACSPH2AL OF CACTUPAI
    ///               WHEN FLG-PHONE-NUM-2B-NOT-OK
    ///               WHEN FLG-PHONE-NUM-2B-BLANK
    ///                   MOVE -1              TO ACSPH2BL OF CACTUPAI
    ///               WHEN FLG-PHONE-NUM-2C-NOT-OK
    ///               WHEN FLG-PHONE-NUM-2C-BLANK
    ///                   MOVE -1              TO ACSPH2CL OF CACTUPAI
    ///       *    EFT Account Id
    ///               WHEN FLG-EFT-ACCOUNT-ID-NOT-OK
    ///               WHEN FLG-EFT-ACCOUNT-ID-BLANK
    ///                   MOVE -1              TO ACSEFTCL OF CACTUPAI
    ///       *    Primary Card Holder
    ///               WHEN FLG-PRI-CARDHOLDER-NOT-OK
    ///               WHEN FLG-PRI-CARDHOLDER-BLANK
    ///                   MOVE -1              TO ACSPFLGL OF CACTUPAI
    ///               WHEN OTHER
    ///                   MOVE -1              TO ACCTSIDL OF CACTUPAI
    ///             END-EVALUATE
    ///
    ///
    ///       *    SETUP COLOR
    ///            IF CDEMO-LAST-MAPSET   EQUAL LIT-CCLISTMAPSET
    ///               MOVE DFHDFCOL            TO ACCTSIDC OF CACTUPAO
    ///            END-IF
    ///
    ///       *    Account Filter
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               MOVE DFHRED              TO ACCTSIDC OF CACTUPAO
    ///            END-IF
    ///
    ///            IF  FLG-ACCTFILTER-BLANK
    ///            AND CDEMO-PGM-REENTER
    ///                MOVE '*'                TO ACCTSIDO OF CACTUPAO
    ///                MOVE DFHRED             TO ACCTSIDC OF CACTUPAO
    ///            END-IF
    ///
    ///            IF ACUP-DETAILS-NOT-FETCHED
    ///            OR FLG-ACCTFILTER-BLANK
    ///            OR FLG-ACCTFILTER-NOT-OK
    ///               GO TO 3300-SETUP-SCREEN-ATTRS-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///       ******************************************************************
    ///       *    Using Copy replacing to set attribs for remaining vars
    ///       *    Write specific code only if rules differ
    ///       ******************************************************************
    ///       *    IF (FLG-ACCT-STATUS-NOT-OK
    ///       *    OR  FLG-ACCT-STATUS-BLANK)
    ///       *    AND CDEMO-PGM-REENTER
    ///       *        MOVE DFHRED             TO ACSTTUSC OF CACTUPAO
    ///       *        IF  FLG-ACCT-STATUS-BLANK
    ///       *            MOVE '*'            TO ACSTTUSO OF CACTUPAO
    ///       *        END-IF
    ///       *    END-IF
    ///
    ///       *    Account Status
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==ACCT-STATUS==
    ///              ==(SCRNVAR2)== BY ==ACSTTUS==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Open Year
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==OPEN-YEAR==
    ///              ==(SCRNVAR2)== BY ==OPNYEAR==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Open Month
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==OPEN-MONTH==
    ///              ==(SCRNVAR2)== BY ==OPNMON==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Open Day
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==OPEN-DAY==
    ///              ==(SCRNVAR2)== BY ==OPNDAY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Credit Limit
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CRED-LIMIT==
    ///              ==(SCRNVAR2)== BY ==ACRDLIM==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Expiry Year
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EXPIRY-YEAR==
    ///              ==(SCRNVAR2)== BY ==EXPYEAR==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Expiry Month
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EXPIRY-MONTH==
    ///              ==(SCRNVAR2)== BY ==EXPMON==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Expiry Day
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EXPIRY-DAY==
    ///              ==(SCRNVAR2)== BY ==EXPDAY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Cash Credit Limit
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CASH-CREDIT-LIMIT==
    ///              ==(SCRNVAR2)== BY ==ACSHLIM==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Reissue Year
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==REISSUE-YEAR==
    ///              ==(SCRNVAR2)== BY ==RISYEAR==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Reissue Month
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==REISSUE-MONTH==
    ///              ==(SCRNVAR2)== BY ==RISMON==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Reissue Day
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==REISSUE-DAY==
    ///              ==(SCRNVAR2)== BY ==RISDAY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Current Balance
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CURR-BAL==
    ///              ==(SCRNVAR2)== BY ==ACURBAL==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Current Cycle Credit
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CURR-CYC-CREDIT==
    ///              ==(SCRNVAR2)== BY ==ACRCYCR==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Current Cycle Debit
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CURR-CYC-DEBIT==
    ///              ==(SCRNVAR2)== BY ==ACRCYDB==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    SSN Part 1
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EDIT-US-SSN-PART1==
    ///              ==(SCRNVAR2)== BY ==ACTSSN1==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    SSN Part 2
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EDIT-US-SSN-PART2==
    ///              ==(SCRNVAR2)== BY ==ACTSSN2==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    SSN Part 3
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EDIT-US-SSN-PART3==
    ///              ==(SCRNVAR2)== BY ==ACTSSN3==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Date of Birth Year
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==DT-OF-BIRTH-YEAR==
    ///              ==(SCRNVAR2)== BY ==DOBYEAR==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Date of Birth Month
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==DT-OF-BIRTH-MONTH==
    ///              ==(SCRNVAR2)== BY ==DOBMON==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Date of Birth Day
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==DT-OF-BIRTH-DAY==
    ///              ==(SCRNVAR2)== BY ==DOBDAY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    FICO Score
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==FICO-SCORE==
    ///              ==(SCRNVAR2)== BY ==ACSTFCO==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    First Name
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==FIRST-NAME==
    ///              ==(SCRNVAR2)== BY ==ACSFNAM==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Middle Name (no edits coded)
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==MIDDLE-NAME==
    ///              ==(SCRNVAR2)== BY ==ACSMNAM==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Last Name
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==LAST-NAME==
    ///              ==(SCRNVAR2)== BY ==ACSLNAM==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Address Line 1
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==ADDRESS-LINE-1==
    ///              ==(SCRNVAR2)== BY ==ACSADL1==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    State
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==STATE==
    ///              ==(SCRNVAR2)== BY ==ACSSTTE==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Address Line 2 (NO EDITS CODED AS YET)
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==ADDRESS-LINE-2==
    ///              ==(SCRNVAR2)== BY ==ACSADL2==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    State
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==ZIPCODE==
    ///              ==(SCRNVAR2)== BY ==ACSZIPC==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    City
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==CITY==
    ///              ==(SCRNVAR2)== BY ==ACSCITY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Country
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==COUNTRY==
    ///              ==(SCRNVAR2)== BY ==ACSCTRY==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Phone 1 Area Code
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-1A==
    ///              ==(SCRNVAR2)== BY ==ACSPH1A==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Phone 1 Prefix
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-1B==
    ///              ==(SCRNVAR2)== BY ==ACSPH1B==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///       *    Phone 1 Line number
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-1C==
    ///              ==(SCRNVAR2)== BY ==ACSPH1C==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Phone 2 Area Code
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-2A==
    ///              ==(SCRNVAR2)== BY ==ACSPH2A==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///
    ///       *    Phone 2 Prefix
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-2B==
    ///              ==(SCRNVAR2)== BY ==ACSPH2B==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///       *    Phone 2 Line number
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PHONE-NUM-2C==
    ///              ==(SCRNVAR2)== BY ==ACSPH2C==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///       *    EFT Account Id
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==PRI-CARDHOLDER==
    ///              ==(SCRNVAR2)== BY ==ACSPFLG==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///       *    Primary Card Holder
    ///            COPY CSSETATY REPLACING
    ///              ==(TESTVAR1)== BY ==EFT-ACCOUNT-ID==
    ///              ==(SCRNVAR2)== BY ==ACSEFTC==
    ///              ==(MAPNAME3)== BY ==CACTUPA== .
    ///            .
    /// ```
    fn p3300_setup_screen_attrs(&mut self) -> Result<(), Leave> {
        self.p3310_protect_all_attrs()?;
        match self.action() {
            b'S' | b'E' => self.p3320_unprotect_few_attrs()?,
            b'N' | b'C' => {}
            _ => self.s.cactupai.set_acctsida(DFHBMFSE),
        }

        // The cursor: at the first input that is wrong, else the account.
        let found = self.s.ws_misc_storage.ws_info_msg().starts_with(FOUND);
        let at_status = found || self.returned(NO_CHANGES);
        let no_account = self.acct_flag() != b"1";
        let m = &self.s.ws_misc_storage;
        let failed = |check: &&Check| [WRONG, BLANK].contains(&(check.flag)(m));
        let i = &mut self.s.cactupai;
        if at_status {
            i.set_acsttusl(&literal(-1));
        } else if no_account {
            i.set_acctsidl(&literal(-1));
        } else if let Some(check) = CHECKS.iter().find(failed) {
            (check.cursor)(i, &literal(-1));
        } else {
            i.set_acctsidl(&literal(-1));
        }

        let listed =
            self.s.carddemo_commarea.cdemo_last_mapset() == self.s.ws_literals.lit_cclistmapset();
        let again = self.context() == 1;
        let not_fetched = self.not_fetched();
        let m = self.s.ws_misc_storage.clone();
        self.out(|o| {
            if listed {
                o.set_acctsidc(DFHDFCOL);
            }
            if m.ws_edit_acct_flag() == b"0" {
                o.set_acctsidc(DFHRED);
            }
            if m.ws_edit_acct_flag() == b" " && again {
                o.set_acctsido(b"*");
                o.set_acctsidc(DFHRED);
            }
            if not_fetched || no_account || !again {
                return;
            }
            // CSSETATY: a field in red if it is wrong, with an asterisk if it is
            // blank.
            for check in CHECKS {
                let flag = (check.flag)(&m);
                if flag == WRONG || flag == BLANK {
                    (check.color)(o, DFHRED);
                }
                if flag == BLANK {
                    (check.show)(o, b"*");
                }
            }
        });
        Ok(())
    }

    /// `3310-PROTECT-ALL-ATTRS` (`cbl/COACTUPC.cbl:3441-3495`).
    ///
    /// ```text
    ///        3310-PROTECT-ALL-ATTRS.
    ///            MOVE DFHBMPRF              TO ACCTSIDA OF CACTUPAI
    ///                                          ACSTTUSA OF CACTUPAI
    ///       *Account Limits
    ///                                          ACRDLIMA OF CACTUPAI
    ///                                          ACSHLIMA OF CACTUPAI
    ///                                          ACURBALA OF CACTUPAI
    ///                                          ACRCYCRA OF CACTUPAI
    ///                                          ACRCYDBA OF CACTUPAI
    ///       *Account dates
    ///                                          OPNYEARA OF CACTUPAI
    ///                                          OPNMONA  OF CACTUPAI
    ///                                          OPNDAYA  OF CACTUPAI
    ///                                          EXPYEARA OF CACTUPAI
    ///                                          EXPMONA  OF CACTUPAI
    ///                                          EXPDAYA  OF CACTUPAI
    ///                                          RISYEARA OF CACTUPAI
    ///                                          RISMONA  OF CACTUPAI
    ///                                          RISDAYA  OF CACTUPAI
    ///
    ///                                          AADDGRPA OF CACTUPAI
    ///       *Customer data
    ///                                          ACSTNUMA OF CACTUPAI
    ///                                          ACTSSN1A OF CACTUPAI
    ///                                          ACTSSN2A OF CACTUPAI
    ///                                          ACTSSN3A OF CACTUPAI
    ///                                          ACSTFCOA OF CACTUPAI
    ///       *Date of Birth
    ///                                          DOBYEARA OF CACTUPAI
    ///                                          DOBMONA  OF CACTUPAI
    ///                                          DOBDAYA  OF CACTUPAI
    ///
    ///                                          ACSFNAMA OF CACTUPAI
    ///                                          ACSMNAMA OF CACTUPAI
    ///                                          ACSLNAMA OF CACTUPAI
    ///       *Address
    ///                                          ACSADL1A OF CACTUPAI
    ///                                          ACSADL2A OF CACTUPAI
    ///                                          ACSCITYA OF CACTUPAI
    ///                                          ACSSTTEA OF CACTUPAI
    ///                                          ACSZIPCA OF CACTUPAI
    ///                                          ACSCTRYA OF CACTUPAI
    ///
    ///                                          ACSPH1AA OF CACTUPAI
    ///                                          ACSPH1BA OF CACTUPAI
    ///                                          ACSPH1CA OF CACTUPAI
    ///                                          ACSPH2AA OF CACTUPAI
    ///                                          ACSPH2BA OF CACTUPAI
    ///                                          ACSPH2CA OF CACTUPAI
    ///
    ///                                          ACSGOVTA OF CACTUPAI
    ///                                          ACSEFTCA OF CACTUPAI
    ///                                          ACSPFLGA OF CACTUPAI
    ///                                          INFOMSGA OF CACTUPAI
    ///            .
    /// ```
    fn p3310_protect_all_attrs(&mut self) -> Result<(), Leave> {
        for attribute in CLOSED {
            attribute(&mut self.s.cactupai, DFHBMPRF);
        }
        Ok(())
    }

    /// `3320-UNPROTECT-FEW-ATTRS` (`cbl/COACTUPC.cbl:3500-3561`).
    ///
    /// ```text
    ///        3320-UNPROTECT-FEW-ATTRS.
    ///
    ///            MOVE DFHBMFSE              TO ACSTTUSA OF CACTUPAI
    ///       *Account Limits
    ///                                          ACRDLIMA OF CACTUPAI
    ///                                          ACSHLIMA OF CACTUPAI
    ///                                          ACURBALA OF CACTUPAI
    ///                                          ACRCYCRA OF CACTUPAI
    ///                                          ACRCYDBA OF CACTUPAI
    ///       *Account dates
    ///       *Open Date
    ///                                          OPNYEARA OF CACTUPAI
    ///                                          OPNMONA  OF CACTUPAI
    ///                                          OPNDAYA  OF CACTUPAI
    ///       *Expiry date
    ///                                          EXPYEARA OF CACTUPAI
    ///                                          EXPMONA  OF CACTUPAI
    ///                                          EXPDAYA  OF CACTUPAI
    ///       *Reissue date
    ///                                          RISYEARA OF CACTUPAI
    ///                                          RISMONA  OF CACTUPAI
    ///                                          RISDAYA  OF CACTUPAI
    ///       *Date of Birth
    ///                                          DOBYEARA OF CACTUPAI
    ///                                          DOBMONA  OF CACTUPAI
    ///                                          DOBDAYA  OF CACTUPAI
    ///
    ///
    ///
    ///                                          AADDGRPA OF CACTUPAI
    ///       *Customer data
    ///             MOVE DFHBMPRF            TO  ACSTNUMA OF CACTUPAI
    ///             MOVE DFHBMFSE            TO  ACTSSN1A OF CACTUPAI
    ///                                          ACTSSN2A OF CACTUPAI
    ///                                          ACTSSN3A OF CACTUPAI
    ///                                          ACSTFCOA OF CACTUPAI
    ///
    ///                                          ACSFNAMA OF CACTUPAI
    ///                                          ACSMNAMA OF CACTUPAI
    ///                                          ACSLNAMA OF CACTUPAI
    ///       *Address
    ///                                          ACSADL1A OF CACTUPAI
    ///                                          ACSADL2A OF CACTUPAI
    ///                                          ACSCITYA OF CACTUPAI
    ///                                          ACSSTTEA OF CACTUPAI
    ///                                          ACSZIPCA OF CACTUPAI
    ///       *Since most of the edits are USA specific protected country
    ///            MOVE DFHBMPRF              TO ACSCTRYA OF CACTUPAI
    ///
    ///            MOVE DFHBMFSE              TO ACSPH1AA OF CACTUPAI
    ///                                          ACSPH1BA OF CACTUPAI
    ///                                          ACSPH1CA OF CACTUPAI
    ///
    ///            MOVE DFHBMFSE              TO ACSPH2AA OF CACTUPAI
    ///                                          ACSPH2BA OF CACTUPAI
    ///                                          ACSPH2CA OF CACTUPAI
    ///
    ///                                          ACSGOVTA OF CACTUPAI
    ///                                          ACSEFTCA OF CACTUPAI
    ///                                          ACSPFLGA OF CACTUPAI
    ///            MOVE DFHBMPRF              TO INFOMSGA OF CACTUPAI
    ///            .
    /// ```
    fn p3320_unprotect_few_attrs(&mut self) -> Result<(), Leave> {
        for attribute in OPENED {
            attribute(&mut self.s.cactupai, DFHBMFSE);
        }
        Ok(())
    }

    /// `3390-SETUP-INFOMSG-ATTRS` (`cbl/COACTUPC.cbl:3566-3583`).
    ///
    /// ```text
    ///        3390-SETUP-INFOMSG-ATTRS.
    ///            IF  WS-NO-INFO-MESSAGE
    ///                MOVE DFHBMDAR           TO INFOMSGA OF CACTUPAI
    ///            ELSE
    ///                MOVE DFHBMASB           TO INFOMSGA OF CACTUPAI
    ///            END-IF
    ///
    ///            IF ACUP-CHANGES-MADE
    ///            AND NOT ACUP-CHANGES-OKAYED-AND-DONE
    ///                MOVE DFHBMASB           TO FKEY12A  OF CACTUPAI
    ///            END-IF
    ///
    ///            IF PROMPT-FOR-CONFIRMATION
    ///                MOVE DFHBMASB           TO FKEY05A  OF CACTUPAI
    ///                MOVE DFHBMASB           TO FKEY12A  OF CACTUPAI
    ///            END-IF
    ///
    ///            .
    /// ```
    fn p3390_setup_infomsg_attrs(&mut self) -> Result<(), Leave> {
        let action = self.action();
        let info = self.s.ws_misc_storage.ws_info_msg();
        let i = &mut self.s.cactupai;
        i.set_infomsga(if blank(info) { DFHBMDAR } else { DFHBMASB });
        if matches!(action, b'E' | b'N' | b'L' | b'F') {
            i.set_fkey12a(DFHBMASB);
        }
        if info.starts_with(PROMPT_CONFIRM) {
            i.set_fkey05a(DFHBMASB);
            i.set_fkey12a(DFHBMASB);
        }
        Ok(())
    }

    /// `3400-SEND-SCREEN` (`cbl/COACTUPC.cbl:3589-3602`).
    ///
    /// ```text
    ///        3400-SEND-SCREEN.
    ///
    ///            MOVE LIT-THISMAPSET         TO CCARD-NEXT-MAPSET
    ///            MOVE LIT-THISMAP            TO CCARD-NEXT-MAP
    ///
    ///            EXEC CICS SEND MAP(CCARD-NEXT-MAP)
    ///                           MAPSET(CCARD-NEXT-MAPSET)
    ///                           FROM(CACTUPAO)
    ///                           CURSOR
    ///                           ERASE
    ///                           FREEKB
    ///                           RESP(WS-RESP-CD)
    ///            END-EXEC
    ///            .
    /// ```
    fn p3400_send_screen(&mut self) -> Result<(), Leave> {
        let lit = &self.s.ws_literals;
        self.s
            .cc_work_areas
            .set_ccard_next_mapset(lit.lit_thismapset());
        self.s.cc_work_areas.set_ccard_next_map(lit.lit_thismap());
        let from = self.s.cactupao();
        let resp = self.cics.send_map(
            self.s.cc_work_areas.ccard_next_map(),
            self.s.cc_work_areas.ccard_next_mapset(),
            from.as_bytes(),
            &["ERASE", "CURSOR", "FREEKB"],
        );
        self.s.ws_misc_storage.set_ws_resp_cd(&literal(resp));
        Ok(())
    }

    /// `9000-READ-ACCT` (`cbl/COACTUPC.cbl:3608-3644`).
    ///
    /// ```text
    ///        9000-READ-ACCT.
    ///
    ///            INITIALIZE ACUP-OLD-DETAILS
    ///
    ///            SET  WS-NO-INFO-MESSAGE      TO TRUE
    ///
    ///            MOVE CC-ACCT-ID              TO ACUP-OLD-ACCT-ID
    ///                                            WS-CARD-RID-ACCT-ID
    ///
    ///            PERFORM 9200-GETCARDXREF-BYACCT
    ///               THRU 9200-GETCARDXREF-BYACCT-EXIT
    ///
    ///            IF FLG-ACCTFILTER-NOT-OK
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///            PERFORM 9300-GETACCTDATA-BYACCT
    ///               THRU 9300-GETACCTDATA-BYACCT-EXIT
    ///
    ///            IF DID-NOT-FIND-ACCT-IN-ACCTDAT
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///            MOVE CDEMO-CUST-ID TO WS-CARD-RID-CUST-ID
    ///
    ///            PERFORM 9400-GETCUSTDATA-BYCUST
    ///               THRU 9400-GETCUSTDATA-BYCUST-EXIT
    ///
    ///            IF DID-NOT-FIND-CUST-IN-CUSTDAT
    ///               GO TO 9000-READ-ACCT-EXIT
    ///            END-IF
    ///
    ///
    ///
    ///            PERFORM 9500-STORE-FETCHED-DATA
    ///               THRU 9500-STORE-FETCHED-DATA-EXIT
    ///            .
    /// ```
    fn p9000_read_acct(&mut self) -> Result<(), Leave> {
        let acct = number(self.s.cc_work_areas.cc_acct_id());
        let old = &mut self.s.ws_this_progcommarea;
        old.set_acup_old_details(b" "); // all of its items are alphanumeric
        old.set_acup_old_acct_id(&acct);
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_info_msg(b" ");
        m.set_ws_card_rid_acct_id(&acct);
        self.p9200_getcardxref_byacct()?;
        if self.acct_flag() == b"0" {
            return Ok(());
        }
        self.p9300_getacctdata_byacct()?;
        // DID-NOT-FIND-ACCT-IN-ACCTDAT and DID-NOT-FIND-CUST-IN-CUSTDAT are never
        // set: what the record areas hold is kept as the old values, read or not.
        self.s
            .ws_misc_storage
            .move_ws_card_rid_cust_id(&mut self.s.carddemo_commarea.cdemo_cust_id_stored());
        self.p9400_getcustdata_bycust()?;
        self.p9500_store_fetched_data()
    }

    /// `9200-GETCARDXREF-BYACCT` (`cbl/COACTUPC.cbl:3650-3697`).
    ///
    /// ```text
    ///        9200-GETCARDXREF-BYACCT.
    ///
    ///       *    Read the Card file. Access via alternate index ACCTID
    ///       *
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-CARDXREFNAME-ACCT-PATH)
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
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK       TO TRUE
    ///                   IF WS-RETURN-MSG-OFF
    ///                     MOVE WS-RESP-CD               TO ERROR-RESP
    ///                     MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                     STRING
    ///                     'Account:'
    ///                      WS-CARD-RID-ACCT-ID-X
    ///                     ' not found in'
    ///                     ' Cross ref file.  Resp:'
    ///                     ERROR-RESP
    ///                     ' Reas:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CARDXREFNAME-ACCT-PATH TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *          PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9200_getcardxref_byacct(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_cardxrefname_acct_path().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.card_xref_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        if resp == resp::NORMAL {
            let x = &self.s.card_xref_record;
            let c = &mut self.s.carddemo_commarea;
            c.move_cdemo_cust_id(&mut x.xref_cust_id_stored());
            c.set_cdemo_card_num(&number(x.xref_card_num()));
            return Ok(());
        }
        self.input_error();
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
        if resp == resp::NOTFND {
            if self.return_msg_off() {
                self.show_resp(resp);
            }
            self.not_found(
                [b"Account:", &rid, b" not found in Cross ref file.  Resp:"],
                b" Reas:",
            );
        } else {
            self.read_failed(&file, resp);
        }
        Ok(())
    }

    /// `9300-GETACCTDATA-BYACCT` (`cbl/COACTUPC.cbl:3701-3747`).
    ///
    /// ```text
    ///        9300-GETACCTDATA-BYACCT.
    ///
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-ACCTFILENAME)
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
    ///                   SET FOUND-ACCT-IN-MASTER        TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK       TO TRUE
    ///       *           SET DID-NOT-FIND-ACCT-IN-ACCTDAT TO TRUE
    ///                   IF WS-RETURN-MSG-OFF
    ///                     MOVE WS-RESP-CD               TO ERROR-RESP
    ///                     MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                     STRING
    ///                     'Account:'
    ///                      WS-CARD-RID-ACCT-ID-X
    ///                     ' not found in'
    ///                     ' Acct Master file.Resp:'
    ///                     ERROR-RESP
    ///                     ' Reas:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///       *
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-ACCTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-ACCTFILENAME           TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *           PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9300_getacctdata_byacct(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_acctfilename().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.account_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        if resp == resp::NORMAL {
            self.s.ws_misc_storage.set_ws_account_master_read_flag(b"1");
            return Ok(());
        }
        self.input_error();
        self.s.ws_misc_storage.set_ws_edit_acct_flag(b"0");
        if resp == resp::NOTFND {
            if self.return_msg_off() {
                self.show_resp(resp);
            }
            self.not_found(
                [b"Account:", &rid, b" not found in Acct Master file.Resp:"],
                b" Reas:",
            );
        } else {
            self.read_failed(&file, resp);
        }
        Ok(())
    }

    /// `9400-GETCUSTDATA-BYCUST` (`cbl/COACTUPC.cbl:3752-3796`).
    ///
    /// ```text
    ///        9400-GETCUSTDATA-BYCUST.
    ///            EXEC CICS READ
    ///                 DATASET   (LIT-CUSTFILENAME)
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
    ///                   SET FOUND-CUST-IN-MASTER        TO TRUE
    ///                WHEN DFHRESP(NOTFND)
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-CUSTFILTER-NOT-OK       TO TRUE
    ///       *           SET DID-NOT-FIND-CUST-IN-CUSTDAT TO TRUE
    ///                   MOVE WS-RESP-CD               TO ERROR-RESP
    ///                   MOVE WS-REAS-CD               TO ERROR-RESP2
    ///                   IF WS-RETURN-MSG-OFF
    ///                     STRING
    ///                     'CustId:'
    ///                      WS-CARD-RID-CUST-ID-X
    ///                     ' not found'
    ///                     ' in customer master.Resp: '
    ///                     ERROR-RESP
    ///                     ' REAS:'
    ///                     ERROR-RESP2
    ///                     DELIMITED BY SIZE
    ///                     INTO WS-RETURN-MSG
    ///                     END-STRING
    ///                   END-IF
    ///                WHEN OTHER
    ///                   SET INPUT-ERROR                 TO TRUE
    ///                   SET FLG-CUSTFILTER-NOT-OK                TO TRUE
    ///                   MOVE 'READ'                     TO ERROR-OPNAME
    ///                   MOVE LIT-CUSTFILENAME           TO ERROR-FILE
    ///                   MOVE WS-RESP-CD                 TO ERROR-RESP
    ///                   MOVE WS-REAS-CD                 TO ERROR-RESP2
    ///                   MOVE WS-FILE-ERROR-MESSAGE      TO WS-RETURN-MSG
    ///       *                                              WS-LONG-MSG
    ///       *           PERFORM SEND-LONG-TEXT
    ///            END-EVALUATE
    ///            .
    /// ```
    fn p9400_getcustdata_bycust(&mut self) -> Result<(), Leave> {
        let file = self.s.ws_literals.lit_custfilename().to_vec();
        let rid = self.s.ws_misc_storage.ws_card_rid_cust_id_x().to_vec();
        let into = self.s.customer_record.as_bytes_mut();
        let resp = self.cics.read(&file, &rid, into, false);
        self.responded(resp);
        if resp == resp::NORMAL {
            self.s.ws_misc_storage.set_ws_cust_master_read_flag(b"1");
            return Ok(());
        }
        self.input_error();
        self.s.ws_misc_storage.set_ws_edit_cust_flag(b"0");
        if resp == resp::NOTFND {
            self.show_resp(resp);
            self.not_found(
                [b"CustId:", &rid, b" not found in customer master.Resp: "],
                b" REAS:",
            );
        } else {
            self.read_failed(&file, resp);
        }
        Ok(())
    }

    /// `9500-STORE-FETCHED-DATA` (`cbl/COACTUPC.cbl:3801-3884`).
    ///
    /// ```text
    ///        9500-STORE-FETCHED-DATA.
    ///
    ///       *    Store Context in Commarea
    ///       *
    ///            MOVE ACCT-ID                   TO CDEMO-ACCT-ID
    ///            MOVE CUST-ID                   TO CDEMO-CUST-ID
    ///            MOVE CUST-FIRST-NAME           TO CDEMO-CUST-FNAME
    ///            MOVE CUST-MIDDLE-NAME          TO CDEMO-CUST-MNAME
    ///            MOVE CUST-LAST-NAME            TO CDEMO-CUST-LNAME
    ///            MOVE ACCT-ACTIVE-STATUS        TO CDEMO-ACCT-STATUS
    ///            MOVE XREF-CARD-NUM             TO CDEMO-CARD-NUM
    ///
    ///            INITIALIZE ACUP-OLD-DETAILS
    ///       ******************************************************************
    ///       *    Account Master data
    ///       ******************************************************************
    ///            MOVE ACCT-ID                  TO ACUP-OLD-ACCT-ID
    ///       * Active Status
    ///            MOVE ACCT-ACTIVE-STATUS       TO ACUP-OLD-ACTIVE-STATUS
    ///       * Current Balance
    ///            MOVE ACCT-CURR-BAL            TO ACUP-OLD-CURR-BAL-N
    ///       * Credit Limit
    ///            MOVE ACCT-CREDIT-LIMIT        TO ACUP-OLD-CREDIT-LIMIT-N
    ///       * Cash Limit
    ///            MOVE ACCT-CASH-CREDIT-LIMIT   TO ACUP-OLD-CASH-CREDIT-LIMIT-N
    ///       * Current Cycle Credit
    ///            MOVE ACCT-CURR-CYC-CREDIT     TO ACUP-OLD-CURR-CYC-CREDIT-N
    ///       * Current Cycle Debit
    ///            MOVE ACCT-CURR-CYC-DEBIT      TO ACUP-OLD-CURR-CYC-DEBIT-N
    ///       * Open date
    ///       *    MOVE ACCT-OPEN-DATE           TO ACUP-OLD-OPEN-DATE
    ///            MOVE ACCT-OPEN-DATE(1:4)      TO ACUP-OLD-OPEN-YEAR
    ///            MOVE ACCT-OPEN-DATE(6:2)      TO ACUP-OLD-OPEN-MON
    ///            MOVE ACCT-OPEN-DATE(9:2)      TO ACUP-OLD-OPEN-DAY
    ///       * Expiry date
    ///       *    MOVE ACCT-EXPIRAION-DATE      TO ACUP-OLD-EXPIRAION-DATE
    ///            MOVE ACCT-EXPIRAION-DATE(1:4) TO ACUP-OLD-EXP-YEAR
    ///            MOVE ACCT-EXPIRAION-DATE(6:2) TO ACUP-OLD-EXP-MON
    ///            MOVE ACCT-EXPIRAION-DATE(9:2) TO ACUP-OLD-EXP-DAY
    ///
    ///       * Reissue date
    ///       *    MOVE ACCT-REISSUE-DATE        TO ACUP-OLD-REISSUE-DATE
    ///            MOVE ACCT-REISSUE-DATE(1:4)   TO ACUP-OLD-REISSUE-YEAR
    ///            MOVE ACCT-REISSUE-DATE(6:2)   TO ACUP-OLD-REISSUE-MON
    ///            MOVE ACCT-REISSUE-DATE(9:2)   TO ACUP-OLD-REISSUE-DAY
    ///       * Account Group
    ///            MOVE ACCT-GROUP-ID            TO ACUP-OLD-GROUP-ID
    ///       ******************************************************************
    ///       *    Customer Master data
    ///       ******************************************************************
    ///       *Customer Id (actually not editable)
    ///            MOVE CUST-ID                  TO ACUP-OLD-CUST-ID
    ///       *Social Security Number
    ///            MOVE CUST-SSN                 TO ACUP-OLD-CUST-SSN
    ///       *Date of birth
    ///       *    MOVE CUST-DOB-YYYY-MM-DD      TO ACUP-OLD-CUST-DOB-YYYY-MM-DD
    ///            MOVE CUST-DOB-YYYY-MM-DD(1:4) TO ACUP-OLD-CUST-DOB-YEAR
    ///            MOVE CUST-DOB-YYYY-MM-DD(6:2) TO ACUP-OLD-CUST-DOB-MON
    ///            MOVE CUST-DOB-YYYY-MM-DD(9:2) TO ACUP-OLD-CUST-DOB-DAY
    ///       *FICO
    ///            MOVE CUST-FICO-CREDIT-SCORE   TO ACUP-OLD-CUST-FICO-SCORE
    ///       *First Name
    ///            MOVE CUST-FIRST-NAME          TO ACUP-OLD-CUST-FIRST-NAME
    ///       *Middle Name
    ///            MOVE CUST-MIDDLE-NAME         TO ACUP-OLD-CUST-MIDDLE-NAME
    ///       *Last Name
    ///            MOVE CUST-LAST-NAME           TO ACUP-OLD-CUST-LAST-NAME
    ///       *Address
    ///            MOVE CUST-ADDR-LINE-1         TO ACUP-OLD-CUST-ADDR-LINE-1
    ///            MOVE CUST-ADDR-LINE-2         TO ACUP-OLD-CUST-ADDR-LINE-2
    ///            MOVE CUST-ADDR-LINE-3         TO ACUP-OLD-CUST-ADDR-LINE-3
    ///            MOVE CUST-ADDR-STATE-CD       TO ACUP-OLD-CUST-ADDR-STATE-CD
    ///            MOVE CUST-ADDR-COUNTRY-CD     TO
    ///                                           ACUP-OLD-CUST-ADDR-COUNTRY-CD
    ///            MOVE CUST-ADDR-ZIP            TO ACUP-OLD-CUST-ADDR-ZIP
    ///            MOVE CUST-PHONE-NUM-1         TO ACUP-OLD-CUST-PHONE-NUM-1
    ///            MOVE CUST-PHONE-NUM-2         TO ACUP-OLD-CUST-PHONE-NUM-2
    ///       *Government Id
    ///            MOVE CUST-GOVT-ISSUED-ID      TO ACUP-OLD-CUST-GOVT-ISSUED-ID
    ///       *EFT Code
    ///            MOVE CUST-EFT-ACCOUNT-ID      TO ACUP-OLD-CUST-EFT-ACCOUNT-ID
    ///       *Primary Holder Indicator
    ///            MOVE CUST-PRI-CARD-HOLDER-IND TO ACUP-OLD-CUST-PRI-HOLDER-IND
    ///            .
    /// ```
    fn p9500_store_fetched_data(&mut self) -> Result<(), Leave> {
        let a = &self.s.account_record;
        let u = &self.s.customer_record;
        let c = &mut self.s.carddemo_commarea;
        c.move_cdemo_acct_id(&mut a.acct_id_stored());
        c.move_cdemo_cust_id(&mut u.cust_id_stored());
        c.set_cdemo_cust_fname(u.cust_first_name());
        c.set_cdemo_cust_mname(u.cust_middle_name());
        c.set_cdemo_cust_lname(u.cust_last_name());
        c.set_cdemo_acct_status(a.acct_active_status());
        c.set_cdemo_card_num(&number(self.s.card_xref_record.xref_card_num()));

        let old = &mut self.s.ws_this_progcommarea;
        old.set_acup_old_details(b" ");
        old.move_acup_old_acct_id(&mut a.acct_id_stored());
        old.set_acup_old_active_status(a.acct_active_status());
        old.move_acup_old_curr_bal_n(&mut a.acct_curr_bal_stored());
        old.move_acup_old_credit_limit_n(&mut a.acct_credit_limit_stored());
        old.move_acup_old_cash_credit_limit_n(&mut a.acct_cash_credit_limit_stored());
        old.move_acup_old_curr_cyc_credit_n(&mut a.acct_curr_cyc_credit_stored());
        old.move_acup_old_curr_cyc_debit_n(&mut a.acct_curr_cyc_debit_stored());
        old.set_acup_old_open_date(&undashed(a.acct_open_date()));
        old.set_acup_old_expiraion_date(&undashed(a.acct_expiraion_date()));
        old.set_acup_old_reissue_date(&undashed(a.acct_reissue_date()));
        old.set_acup_old_group_id(a.acct_group_id());

        old.move_acup_old_cust_id(&mut u.cust_id_stored());
        old.move_acup_old_cust_ssn(&mut u.cust_ssn_stored());
        old.set_acup_old_cust_dob_yyyy_mm_dd(&undashed(u.cust_dob_yyyy_mm_dd()));
        old.move_acup_old_cust_fico_score(&mut u.cust_fico_credit_score_stored());
        old.set_acup_old_cust_first_name(u.cust_first_name());
        old.set_acup_old_cust_middle_name(u.cust_middle_name());
        old.set_acup_old_cust_last_name(u.cust_last_name());
        old.set_acup_old_cust_addr_line_1(u.cust_addr_line_1());
        old.set_acup_old_cust_addr_line_2(u.cust_addr_line_2());
        old.set_acup_old_cust_addr_line_3(u.cust_addr_line_3());
        old.set_acup_old_cust_addr_state_cd(u.cust_addr_state_cd());
        old.set_acup_old_cust_addr_country_cd(u.cust_addr_country_cd());
        old.set_acup_old_cust_addr_zip(u.cust_addr_zip());
        old.set_acup_old_cust_phone_num_1(u.cust_phone_num_1());
        old.set_acup_old_cust_phone_num_2(u.cust_phone_num_2());
        old.set_acup_old_cust_govt_issued_id(u.cust_govt_issued_id());
        old.set_acup_old_cust_eft_account_id(u.cust_eft_account_id());
        old.set_acup_old_cust_pri_holder_ind(u.cust_pri_card_holder_ind());
        Ok(())
    }

    /// `9600-WRITE-PROCESSING` (`cbl/COACTUPC.cbl:3888-4104`).
    ///
    /// ```text
    ///        9600-WRITE-PROCESSING.
    ///
    ///       *    Read the account file for update
    ///
    ///            MOVE CC-ACCT-ID              TO WS-CARD-RID-ACCT-ID
    ///
    ///            EXEC CICS READ
    ///                 FILE      (LIT-ACCTFILENAME)
    ///                 UPDATE
    ///                 RIDFLD    (WS-CARD-RID-ACCT-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-ACCT-ID-X)
    ///                 INTO      (ACCOUNT-RECORD)
    ///                 LENGTH    (LENGTH OF ACCOUNT-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///       *****************************************************************
    ///       *    Could we lock the account record ?
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                    TO TRUE
    ///               IF  WS-RETURN-MSG-OFF
    ///                   SET COULD-NOT-LOCK-ACCT-FOR-UPDATE  TO TRUE
    ///               END-IF
    ///               GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///
    ///       *    Read the customer file for update
    ///
    ///            MOVE CDEMO-CUST-ID                   TO WS-CARD-RID-CUST-ID
    ///
    ///            EXEC CICS READ
    ///                 FILE      (LIT-CUSTFILENAME)
    ///                 UPDATE
    ///                 RIDFLD    (WS-CARD-RID-CUST-ID-X)
    ///                 KEYLENGTH (LENGTH OF WS-CARD-RID-CUST-ID-X)
    ///                 INTO      (CUSTOMER-RECORD)
    ///                 LENGTH    (LENGTH OF CUSTOMER-RECORD)
    ///                 RESP      (WS-RESP-CD)
    ///                 RESP2     (WS-REAS-CD)
    ///            END-EXEC
    ///       *****************************************************************
    ///       *    Could we lock the customer record ?
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                    TO TRUE
    ///               IF  WS-RETURN-MSG-OFF
    ///                   SET COULD-NOT-LOCK-CUST-FOR-UPDATE  TO TRUE
    ///               END-IF
    ///               GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///
    ///       *****************************************************************
    ///       *    Did someone change the record while we were out ?
    ///       *****************************************************************
    ///            PERFORM 9700-CHECK-CHANGE-IN-REC
    ///               THRU 9700-CHECK-CHANGE-IN-REC-EXIT
    ///
    ///            IF DATA-WAS-CHANGED-BEFORE-UPDATE
    ///               GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///       *****************************************************************
    ///       * Prepare the update
    ///       *****************************************************************
    ///            INITIALIZE ACCT-UPDATE-RECORD
    ///       ******************************************************************
    ///       *    Account Master data
    ///       ******************************************************************
    ///            MOVE ACUP-NEW-ACCT-ID         TO ACCT-UPDATE-ID
    ///       * Active Status
    ///            MOVE ACUP-NEW-ACTIVE-STATUS   TO ACCT-UPDATE-ACTIVE-STATUS
    ///       * Current Balance
    ///            MOVE ACUP-NEW-CURR-BAL-N      TO ACCT-UPDATE-CURR-BAL
    ///       * Credit Limit
    ///            MOVE ACUP-NEW-CREDIT-LIMIT-N  TO ACCT-UPDATE-CREDIT-LIMIT
    ///       * Cash Limit
    ///            MOVE ACUP-NEW-CASH-CREDIT-LIMIT-N
    ///                                       TO ACCT-UPDATE-CASH-CREDIT-LIMIT
    ///       * Current Cycle Credit
    ///            MOVE ACUP-NEW-CURR-CYC-CREDIT-N
    ///                                           TO ACCT-UPDATE-CURR-CYC-CREDIT
    ///       * Current Cycle Debit
    ///            MOVE ACUP-NEW-CURR-CYC-DEBIT-N TO ACCT-UPDATE-CURR-CYC-DEBIT
    ///       * Open date
    ///            STRING ACUP-NEW-OPEN-YEAR
    ///                   '-'
    ///                   ACUP-NEW-OPEN-MON
    ///                   '-'
    ///                   ACUP-NEW-OPEN-DAY
    ///            DELIMITED BY SIZE
    ///                                        INTO ACCT-UPDATE-OPEN-DATE
    ///       * Expiry date
    ///            STRING ACUP-NEW-EXP-YEAR
    ///                   '-'
    ///                   ACUP-NEW-EXP-MON
    ///                   '-'
    ///                   ACUP-NEW-EXP-DAY
    ///            DELIMITED BY SIZE
    ///                                        INTO ACCT-UPDATE-EXPIRAION-DATE
    ///
    ///       * Reissue date
    ///            MOVE ACCT-REISSUE-DATE        TO ACCT-UPDATE-REISSUE-DATE
    ///            STRING ACUP-NEW-REISSUE-YEAR
    ///                   '-'
    ///                   ACUP-NEW-REISSUE-MON
    ///                   '-'
    ///                   ACUP-NEW-REISSUE-DAY
    ///            DELIMITED BY SIZE
    ///                                        INTO ACCT-UPDATE-REISSUE-DATE
    ///       * Account Group
    ///            MOVE ACUP-NEW-GROUP-ID        TO ACCT-UPDATE-GROUP-ID
    ///
    ///       ******************************************************************
    ///       *    Customer data
    ///       ******************************************************************
    ///            INITIALIZE CUST-UPDATE-RECORD
    ///
    ///            MOVE  ACUP-NEW-CUST-ID        TO CUST-UPDATE-ID
    ///            MOVE  ACUP-NEW-CUST-FIRST-NAME
    ///                                    TO CUST-UPDATE-FIRST-NAME
    ///            MOVE  ACUP-NEW-CUST-MIDDLE-NAME
    ///                                    TO CUST-UPDATE-MIDDLE-NAME
    ///            MOVE  ACUP-NEW-CUST-LAST-NAME TO CUST-UPDATE-LAST-NAME
    ///            MOVE  ACUP-NEW-CUST-ADDR-LINE-1
    ///                                    TO CUST-UPDATE-ADDR-LINE-1
    ///            MOVE  ACUP-NEW-CUST-ADDR-LINE-2
    ///                                    TO CUST-UPDATE-ADDR-LINE-2
    ///            MOVE  ACUP-NEW-CUST-ADDR-LINE-3
    ///                                    TO CUST-UPDATE-ADDR-LINE-3
    ///            MOVE  ACUP-NEW-CUST-ADDR-STATE-CD
    ///                                    TO CUST-UPDATE-ADDR-STATE-CD
    ///            MOVE  ACUP-NEW-CUST-ADDR-COUNTRY-CD
    ///                                    TO CUST-UPDATE-ADDR-COUNTRY-CD
    ///            MOVE  ACUP-NEW-CUST-ADDR-ZIP  TO CUST-UPDATE-ADDR-ZIP
    ///
    ///            STRING '(',
    ///                   ACUP-NEW-CUST-PHONE-NUM-1A,
    ///                   ')',
    ///                   ACUP-NEW-CUST-PHONE-NUM-1B,
    ///                   '-',
    ///                   ACUP-NEW-CUST-PHONE-NUM-1C
    ///            DELIMITED BY SIZE    INTO CUST-UPDATE-PHONE-NUM-1
    ///
    ///            STRING '(',
    ///                   ACUP-NEW-CUST-PHONE-NUM-2A,
    ///                   ')',
    ///                   ACUP-NEW-CUST-PHONE-NUM-2B,
    ///                   '-',
    ///                   ACUP-NEW-CUST-PHONE-NUM-2C
    ///            DELIMITED BY SIZE    INTO CUST-UPDATE-PHONE-NUM-2
    ///
    ///
    ///            MOVE  ACUP-NEW-CUST-SSN       TO CUST-UPDATE-SSN
    ///            MOVE  ACUP-NEW-CUST-GOVT-ISSUED-ID
    ///                                    TO CUST-UPDATE-GOVT-ISSUED-ID
    ///            STRING ACUP-NEW-CUST-DOB-YEAR
    ///                   '-'
    ///                   ACUP-NEW-CUST-DOB-MON
    ///                   '-'
    ///                   ACUP-NEW-CUST-DOB-DAY
    ///            DELIMITED BY SIZE           INTO CUST-UPDATE-DOB-YYYY-MM-DD
    ///
    ///            MOVE ACUP-NEW-CUST-EFT-ACCOUNT-ID
    ///                                          TO CUST-UPDATE-EFT-ACCOUNT-ID
    ///            MOVE ACUP-NEW-CUST-PRI-HOLDER-IND
    ///                                          TO CUST-UPDATE-PRI-CARD-IND
    ///            MOVE ACUP-NEW-CUST-FICO-SCORE TO
    ///                                    CUST-UPDATE-FICO-CREDIT-SCORE
    ///       *****************************************************************
    ///       * Update account *
    ///       *****************************************************************
    ///
    ///
    ///            EXEC CICS
    ///                 REWRITE FILE(LIT-ACCTFILENAME)
    ///                         FROM(ACCT-UPDATE-RECORD)
    ///                         LENGTH(LENGTH OF ACCT-UPDATE-RECORD)
    ///                         RESP      (WS-RESP-CD)
    ///                         RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///       *
    ///       *****************************************************************
    ///       * Did account update succeed ?  *
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///              CONTINUE
    ///            ELSE
    ///              SET LOCKED-BUT-UPDATE-FAILED    TO TRUE
    ///              GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///       *****************************************************************
    ///       * Update customer *
    ///       *****************************************************************
    ///            EXEC CICS
    ///                         REWRITE FILE(LIT-CUSTFILENAME)
    ///                         FROM(CUST-UPDATE-RECORD)
    ///                         LENGTH(LENGTH OF CUST-UPDATE-RECORD)
    ///                         RESP      (WS-RESP-CD)
    ///                         RESP2     (WS-REAS-CD)
    ///            END-EXEC.
    ///       *****************************************************************
    ///       * Did customer update succeed ? *
    ///       *****************************************************************
    ///            IF WS-RESP-CD EQUAL TO DFHRESP(NORMAL)
    ///              CONTINUE
    ///            ELSE
    ///              SET LOCKED-BUT-UPDATE-FAILED    TO TRUE
    ///              EXEC CICS
    ///                 SYNCPOINT ROLLBACK
    ///              END-EXEC
    ///              GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p9600_write_processing(&mut self) -> Result<(), Leave> {
        let acct_file = self.s.ws_literals.lit_acctfilename().to_vec();
        let cust_file = self.s.ws_literals.lit_custfilename().to_vec();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_card_rid_acct_id(&number(self.s.cc_work_areas.cc_acct_id()));
        let rid = m.ws_card_rid_acct_id_x().to_vec();
        let into = self.s.account_record.as_bytes_mut();
        let resp = self.cics.read(&acct_file, &rid, into, true);
        self.responded(resp);
        if resp != resp::NORMAL {
            self.input_error();
            self.message_if_off(NOT_LOCKED);
            return Ok(());
        }
        let m = &mut self.s.ws_misc_storage;
        m.move_ws_card_rid_cust_id(&mut self.s.carddemo_commarea.cdemo_cust_id_stored());
        let rid = m.ws_card_rid_cust_id_x().to_vec();
        let into = self.s.customer_record.as_bytes_mut();
        let resp = self.cics.read(&cust_file, &rid, into, true);
        self.responded(resp);
        if resp != resp::NORMAL {
            self.input_error();
            self.message_if_off(CUST_NOT_LOCKED);
            return Ok(());
        }
        self.p9700_check_change_in_rec()?;
        if self.returned(CHANGED) {
            return Ok(());
        }

        // INITIALIZE leaves a record's FILLER as it was, and every other field is
        // set here. ACCT-UPDATE-RECORD has no zip code: the group is written where
        // the account's zip code is, and the group's own bytes come from FILLER.
        let new = &mut self.s.ws_this_progcommarea;
        let m = &mut self.s.ws_misc_storage;
        m.move_acct_update_id(&mut new.acup_new_acct_id_stored());
        m.set_acct_update_active_status(new.acup_new_active_status());
        let mut amount = new.acup_new_curr_bal_n_stored();
        m.move_acct_update_curr_bal(&mut amount);
        new.set_acup_new_curr_bal_n_stored(&amount);
        let mut amount = new.acup_new_credit_limit_n_stored();
        m.move_acct_update_credit_limit(&mut amount);
        new.set_acup_new_credit_limit_n_stored(&amount);
        let mut amount = new.acup_new_cash_credit_limit_n_stored();
        m.move_acct_update_cash_credit_limit(&mut amount);
        new.set_acup_new_cash_credit_limit_n_stored(&amount);
        let mut amount = new.acup_new_curr_cyc_credit_n_stored();
        m.move_acct_update_curr_cyc_credit(&mut amount);
        new.set_acup_new_curr_cyc_credit_n_stored(&amount);
        let mut amount = new.acup_new_curr_cyc_debit_n_stored();
        m.move_acct_update_curr_cyc_debit(&mut amount);
        new.set_acup_new_curr_cyc_debit_n_stored(&amount);
        m.set_acct_update_open_date(&dashed(new.acup_new_open_date()));
        m.set_acct_update_expiraion_date(&dashed(new.acup_new_expiraion_date()));
        m.set_acct_update_reissue_date(&dashed(new.acup_new_reissue_date()));
        m.set_acct_update_group_id(new.acup_new_group_id());

        m.move_cust_update_id(&mut new.acup_new_cust_id_stored());
        m.set_cust_update_first_name(new.acup_new_cust_first_name());
        m.set_cust_update_middle_name(new.acup_new_cust_middle_name());
        m.set_cust_update_last_name(new.acup_new_cust_last_name());
        m.set_cust_update_addr_line_1(new.acup_new_cust_addr_line_1());
        m.set_cust_update_addr_line_2(new.acup_new_cust_addr_line_2());
        m.set_cust_update_addr_line_3(new.acup_new_cust_addr_line_3());
        m.set_cust_update_addr_state_cd(new.acup_new_cust_addr_state_cd());
        m.set_cust_update_addr_country_cd(new.acup_new_cust_addr_country_cd());
        m.set_cust_update_addr_zip(new.acup_new_cust_addr_zip());
        m.set_cust_update_phone_num_1(&telephone([
            new.acup_new_cust_phone_num_1a(),
            new.acup_new_cust_phone_num_1b(),
            new.acup_new_cust_phone_num_1c(),
        ]));
        m.set_cust_update_phone_num_2(&telephone([
            new.acup_new_cust_phone_num_2a(),
            new.acup_new_cust_phone_num_2b(),
            new.acup_new_cust_phone_num_2c(),
        ]));
        m.move_cust_update_ssn(&mut new.acup_new_cust_ssn_stored());
        m.set_cust_update_govt_issued_id(new.acup_new_cust_govt_issued_id());
        m.set_cust_update_dob_yyyy_mm_dd(&dashed(new.acup_new_cust_dob_yyyy_mm_dd()));
        m.set_cust_update_eft_account_id(new.acup_new_cust_eft_account_id());
        m.set_cust_update_pri_card_ind(new.acup_new_cust_pri_holder_ind());
        m.move_cust_update_fico_credit_score(&mut new.acup_new_cust_fico_score_stored());

        let resp = self.cics.rewrite(&acct_file, m.acct_update_record());
        self.responded(resp);
        if resp != resp::NORMAL {
            self.s.ws_misc_storage.set_ws_return_msg(NOT_UPDATED);
            return Ok(());
        }
        let update = self.s.ws_misc_storage.cust_update_record();
        let resp = self.cics.rewrite(&cust_file, update);
        self.responded(resp);
        if resp != resp::NORMAL {
            self.s.ws_misc_storage.set_ws_return_msg(NOT_UPDATED);
            let resp = self.cics.syncpoint(true);
            self.cics.unhandled(resp)?;
        }
        Ok(())
    }

    /// `9700-CHECK-CHANGE-IN-REC` (`cbl/COACTUPC.cbl:4109-4192`).
    ///
    /// ```text
    ///        9700-CHECK-CHANGE-IN-REC.
    ///
    ///
    ///       ******************************************************************
    ///       *    Account Master data
    ///       ******************************************************************
    ///            IF  ACCT-ACTIVE-STATUS      EQUAL ACUP-OLD-ACTIVE-STATUS
    ///       * Current Balance
    ///            AND ACCT-CURR-BAL           EQUAL ACUP-OLD-CURR-BAL-N
    ///       * Credit Limit
    ///            AND ACCT-CREDIT-LIMIT       EQUAL ACUP-OLD-CREDIT-LIMIT-N
    ///       * Cash Limit
    ///            AND ACCT-CASH-CREDIT-LIMIT EQUAL ACUP-OLD-CASH-CREDIT-LIMIT-N
    ///       * Current Cycle Credit
    ///            AND ACCT-CURR-CYC-CREDIT    EQUAL ACUP-OLD-CURR-CYC-CREDIT-N
    ///       * Current Cycle Debit
    ///            AND ACCT-CURR-CYC-DEBIT     EQUAL ACUP-OLD-CURR-CYC-DEBIT-N
    ///       * Open date
    ///            AND ACCT-OPEN-DATE(1:4)     EQUAL ACUP-OLD-OPEN-YEAR
    ///            AND ACCT-OPEN-DATE(6:2)     EQUAL ACUP-OLD-OPEN-MON
    ///            AND ACCT-OPEN-DATE(9:2)     EQUAL ACUP-OLD-OPEN-DAY
    ///       * Expiry date
    ///            AND ACCT-EXPIRAION-DATE(1:4)EQUAL ACUP-OLD-EXP-YEAR
    ///            AND ACCT-EXPIRAION-DATE(6:2)EQUAL ACUP-OLD-EXP-MON
    ///            AND ACCT-EXPIRAION-DATE(9:2)EQUAL ACUP-OLD-EXP-DAY
    ///       * Reissue date
    ///            AND ACCT-REISSUE-DATE(1:4)  EQUAL ACUP-OLD-REISSUE-YEAR
    ///            AND ACCT-REISSUE-DATE(6:2)  EQUAL ACUP-OLD-REISSUE-MON
    ///            AND ACCT-REISSUE-DATE(9:2)  EQUAL ACUP-OLD-REISSUE-DAY
    ///       * Account Group
    ///            AND FUNCTION LOWER-CASE (ACCT-GROUP-ID)           EQUAL
    ///                FUNCTION LOWER-CASE (ACUP-OLD-GROUP-ID)
    ///                CONTINUE
    ///            ELSE
    ///               SET DATA-WAS-CHANGED-BEFORE-UPDATE TO TRUE
    ///               GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///
    ///       ******************************************************************
    ///       *    Customer  data - Split into 2 IFs for easier reading
    ///       *    And maybe put logic to update only 1 file if only date
    ///       *    pertaining to one of them is updated
    ///       ******************************************************************
    ///            IF  FUNCTION UPPER-CASE (CUST-FIRST-NAME          ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-FIRST-NAME )
    ///            AND FUNCTION UPPER-CASE (CUST-MIDDLE-NAME         ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-MIDDLE-NAME)
    ///            AND FUNCTION UPPER-CASE (CUST-LAST-NAME           ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-LAST-NAME  )
    ///            AND FUNCTION UPPER-CASE (CUST-ADDR-LINE-1         ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-ADDR-LINE-1)
    ///            AND FUNCTION UPPER-CASE (CUST-ADDR-LINE-2         ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-ADDR-LINE-2)
    ///            AND FUNCTION UPPER-CASE (CUST-ADDR-LINE-3         ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-ADDR-LINE-3)
    ///            AND FUNCTION UPPER-CASE (CUST-ADDR-STATE-CD       ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-ADDR-STATE-CD)
    ///            AND FUNCTION UPPER-CASE (CUST-ADDR-COUNTRY-CD     ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-ADDR-COUNTRY-CD )
    ///            AND CUST-ADDR-ZIP           EQUAL ACUP-OLD-CUST-ADDR-ZIP
    ///            AND CUST-PHONE-NUM-1        EQUAL ACUP-OLD-CUST-PHONE-NUM-1
    ///            AND CUST-PHONE-NUM-2        EQUAL ACUP-OLD-CUST-PHONE-NUM-2
    ///            AND CUST-SSN                EQUAL ACUP-OLD-CUST-SSN
    ///            AND FUNCTION UPPER-CASE (CUST-GOVT-ISSUED-ID      ) EQUAL
    ///                FUNCTION UPPER-CASE (ACUP-OLD-CUST-GOVT-ISSUED-ID )
    ///            AND CUST-DOB-YYYY-MM-DD (1:4)                       EQUAL
    ///                ACUP-OLD-CUST-DOB-YYYY-MM-DD (1:4)
    ///            AND CUST-DOB-YYYY-MM-DD (6:2)                       EQUAL
    ///                ACUP-OLD-CUST-DOB-YYYY-MM-DD (5:2)
    ///            AND CUST-DOB-YYYY-MM-DD (9:2)                       EQUAL
    ///                ACUP-OLD-CUST-DOB-YYYY-MM-DD (7:2)
    ///
    ///            AND CUST-EFT-ACCOUNT-ID     EQUAL
    ///                                             ACUP-OLD-CUST-EFT-ACCOUNT-ID
    ///            AND CUST-PRI-CARD-HOLDER-IND
    ///                                        EQUAL
    ///                                             ACUP-OLD-CUST-PRI-HOLDER-IND
    ///            AND CUST-FICO-CREDIT-SCORE  EQUAL ACUP-OLD-CUST-FICO-SCORE
    ///                CONTINUE
    ///            ELSE
    ///               SET DATA-WAS-CHANGED-BEFORE-UPDATE TO TRUE
    ///               GO TO 9600-WRITE-PROCESSING-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn p9700_check_change_in_rec(&mut self) -> Result<(), Leave> {
        let a = &self.s.account_record;
        let u = &self.s.customer_record;
        let old = &self.s.ws_this_progcommarea;
        let equal = |record: Stored, old: Stored| record.operand() == old.operand();
        let account = a.acct_active_status() == old.acup_old_active_status()
            && equal(a.acct_curr_bal_stored(), old.acup_old_curr_bal_n_stored())
            && equal(
                a.acct_credit_limit_stored(),
                old.acup_old_credit_limit_n_stored(),
            )
            && equal(
                a.acct_cash_credit_limit_stored(),
                old.acup_old_cash_credit_limit_n_stored(),
            )
            && equal(
                a.acct_curr_cyc_credit_stored(),
                old.acup_old_curr_cyc_credit_n_stored(),
            )
            && equal(
                a.acct_curr_cyc_debit_stored(),
                old.acup_old_curr_cyc_debit_n_stored(),
            )
            && undashed(a.acct_open_date()) == old.acup_old_open_date()
            && undashed(a.acct_expiraion_date()) == old.acup_old_expiraion_date()
            && undashed(a.acct_reissue_date()) == old.acup_old_reissue_date()
            && a.acct_group_id()
                .eq_ignore_ascii_case(old.acup_old_group_id());
        let alike = |record: &[u8], old: &[u8]| record.eq_ignore_ascii_case(old);
        let customer = alike(u.cust_first_name(), old.acup_old_cust_first_name())
            && alike(u.cust_middle_name(), old.acup_old_cust_middle_name())
            && alike(u.cust_last_name(), old.acup_old_cust_last_name())
            && alike(u.cust_addr_line_1(), old.acup_old_cust_addr_line_1())
            && alike(u.cust_addr_line_2(), old.acup_old_cust_addr_line_2())
            && alike(u.cust_addr_line_3(), old.acup_old_cust_addr_line_3())
            && alike(u.cust_addr_state_cd(), old.acup_old_cust_addr_state_cd())
            && alike(
                u.cust_addr_country_cd(),
                old.acup_old_cust_addr_country_cd(),
            )
            && u.cust_addr_zip() == old.acup_old_cust_addr_zip()
            && u.cust_phone_num_1() == old.acup_old_cust_phone_num_1()
            && u.cust_phone_num_2() == old.acup_old_cust_phone_num_2()
            && u.cust_ssn_stored().bytes == old.acup_old_cust_ssn_x()
            && alike(u.cust_govt_issued_id(), old.acup_old_cust_govt_issued_id())
            && undashed(u.cust_dob_yyyy_mm_dd()) == old.acup_old_cust_dob_yyyy_mm_dd()
            && u.cust_eft_account_id() == old.acup_old_cust_eft_account_id()
            && u.cust_pri_card_holder_ind() == old.acup_old_cust_pri_holder_ind()
            && u.cust_fico_credit_score_stored().bytes == old.acup_old_cust_fico_score_x();
        // GO TO 9600-WRITE-PROCESSING-EXIT, which 9600 then does itself.
        if !(account && customer) {
            self.s.ws_misc_storage.set_ws_return_msg(CHANGED);
        }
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

    /// `ABEND-ROUTINE` (`cbl/COACTUPC.cbl:4203-4225`).
    ///
    /// ```text
    ///        ABEND-ROUTINE.
    ///
    ///            IF ABEND-MSG EQUAL LOW-VALUES
    ///               MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG
    ///            END-IF
    ///
    ///            MOVE LIT-THISPGM       TO ABEND-CULPRIT
    ///
    ///            EXEC CICS SEND
    ///                             FROM (ABEND-DATA)
    ///                             LENGTH(LENGTH OF ABEND-DATA)
    ///                             NOHANDLE
    ///                             ERASE
    ///            END-EXEC
    ///
    ///            EXEC CICS HANDLE ABEND
    ///                 CANCEL
    ///            END-EXEC
    ///
    ///            EXEC CICS ABEND
    ///                 ABCODE('9999')
    ///            END-EXEC
    ///            .
    /// ```
    fn abend_routine(&mut self) -> Result<(), Leave> {
        let a = &mut self.s.abend_data;
        if a.abend_msg().iter().all(|&b| b == 0) {
            a.set_abend_msg(b"UNEXPECTED ABEND OCCURRED.");
        }
        a.set_abend_culprit(self.s.ws_literals.lit_thispgm());
        self.cics.send_text(a.as_bytes(), false, &["ERASE"]);
        self.cics.handle("ABEND CANCEL");
        Err(self.cics.abend(b"9999").into())
    }

    /// `EDIT-DATE-CCYYMMDD` (`cpy/CSUTLDPY.cpy:18-24`).
    ///
    /// ```text
    ///        EDIT-DATE-CCYYMMDD.
    ///            SET WS-EDIT-DATE-IS-INVALID   TO TRUE
    ///            .
    ///
    ///       ******************************************************************
    ///       *Check for valid year and century
    ///       ******************************************************************
    /// ```
    fn edit_date_ccyymmdd(&mut self) -> Result<(), Leave> {
        self.s.ws_misc_storage.set_ws_edit_date_flgs(b"000");
        self.edit_year_ccyy()?;
        self.edit_month()?;
        self.edit_day()?;
        self.edit_day_month_year()
    }

    /// `EDIT-YEAR-CCYY` (`cpy/CSUTLDPY.cpy:25-87`).
    ///
    /// ```text
    ///        EDIT-YEAR-CCYY.
    ///
    ///            SET FLG-YEAR-NOT-OK             TO TRUE
    ///
    ///       *    Not supplied
    ///            IF WS-EDIT-DATE-CCYY            EQUAL LOW-VALUES
    ///            OR WS-EDIT-DATE-CCYY            EQUAL SPACES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-YEAR-BLANK          TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' : Year must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///       *       Intentional violation of structured programming norms
    ///               GO TO EDIT-YEAR-CCYY-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///       *    Not numeric
    ///            IF WS-EDIT-DATE-CCYY            IS NOT NUMERIC
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-YEAR-NOT-OK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' must be 4 digit number.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-YEAR-CCYY-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///       ******************************************************************
    ///       *    Century not reasonable
    ///       ******************************************************************
    ///       *  Not having learnt our lesson from history and Y2K
    ///       *  And being unable to imagine COBOL in the 2100s
    ///       *  We code only 19 and 20 as valid century values
    ///       ******************************************************************
    ///            IF THIS-CENTURY
    ///            OR LAST-CENTURY
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-YEAR-NOT-OK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' : Century is not valid.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-YEAR-CCYY-EXIT
    ///            END-IF
    ///
    ///            SET FLG-YEAR-ISVALID            TO TRUE
    ///            .
    /// ```
    fn edit_year_ccyy(&mut self) -> Result<(), Leave> {
        let m = &self.s.ws_misc_storage;
        let year = m.ws_edit_date_ccyy().to_vec();
        let century = m.ws_edit_date_cc_n_stored().whole();
        let flag = if blank(&year) {
            self.refuse(b" : Year must be supplied.");
            BLANK
        } else if !numeric(&year) {
            self.refuse(b" must be 4 digit number.");
            WRONG
        } else if !matches!(century, 19 | 20) {
            self.refuse(b" : Century is not valid.");
            WRONG
        } else {
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_year_flg(flag);
        Ok(())
    }

    /// `EDIT-MONTH` (`cpy/CSUTLDPY.cpy:91-144`).
    ///
    /// ```text
    ///        EDIT-MONTH.
    ///            SET FLG-MONTH-NOT-OK            TO TRUE
    ///
    ///            IF WS-EDIT-DATE-MM              EQUAL LOW-VALUES
    ///            OR WS-EDIT-DATE-MM              EQUAL SPACES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-MONTH-BLANK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' : Month must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-MONTH-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///       *    Month not reasonable
    ///            IF WS-VALID-MONTH
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-MONTH-NOT-OK        TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Month must be a number between 1 and 12.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-MONTH-EXIT
    ///            END-IF
    ///
    ///            IF FUNCTION TEST-NUMVAL (WS-EDIT-DATE-MM) = 0
    ///               COMPUTE WS-EDIT-DATE-MM-N
    ///                           = FUNCTION NUMVAL (WS-EDIT-DATE-MM)
    ///               END-COMPUTE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-MONTH-NOT-OK        TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ': Month must be a number between 1 and 12.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-MONTH-EXIT
    ///            END-IF
    ///
    ///            SET FLG-MONTH-ISVALID           TO TRUE
    ///            .
    /// ```
    fn edit_month(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let month = m.ws_edit_date_mm().to_vec();
        let item = m.ws_edit_date_mm_n_stored();
        let flag = if blank(&month) {
            self.refuse(b" : Month must be supplied.");
            BLANK
        } else if !(1..=12).contains(&item.whole()) || test_numval(&month) != 0 {
            self.refuse(b": Month must be a number between 1 and 12.");
            WRONG
        } else {
            m.set_ws_edit_date_mm_n(&computed(&month, item.pic));
            VALID
        };
        self.s.ws_misc_storage.set_ws_edit_month(flag);
        Ok(())
    }

    /// `EDIT-DAY` (`cpy/CSUTLDPY.cpy:150-204`).
    ///
    /// ```text
    ///        EDIT-DAY.
    ///
    ///            SET FLG-DAY-ISVALID             TO TRUE
    ///
    ///            IF WS-EDIT-DATE-DD              EQUAL LOW-VALUES
    ///            OR WS-EDIT-DATE-DD              EQUAL SPACES
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-DAY-BLANK           TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ' : Day must be supplied.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DAY-EXIT
    ///            ELSE
    ///               CONTINUE
    ///            END-IF
    ///
    ///            IF FUNCTION TEST-NUMVAL (WS-EDIT-DATE-DD) = 0
    ///               COMPUTE WS-EDIT-DATE-DD-N
    ///                           = FUNCTION NUMVAL (WS-EDIT-DATE-DD)
    ///               END-COMPUTE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET  FLG-DAY-NOT-OK          TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ':day must be a number between 1 and 31.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DAY-EXIT
    ///            END-IF
    ///
    ///            IF WS-VALID-DAY
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-DAY-NOT-OK          TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ':day must be a number between 1 and 31.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DAY-EXIT
    ///            END-IF
    ///            .
    ///
    ///            SET FLG-DAY-ISVALID           TO TRUE
    ///            .
    /// ```
    fn edit_day(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let day = m.ws_edit_date_dd().to_vec();
        let flag = if blank(&day) {
            self.refuse(b" : Day must be supplied.");
            BLANK
        } else {
            let number = test_numval(&day) == 0;
            if number {
                let item = m.ws_edit_date_dd_n_stored().pic;
                m.set_ws_edit_date_dd_n(&computed(&day, item));
            }
            if number && (1..=31).contains(&m.ws_edit_date_dd_n_stored().whole()) {
                VALID
            } else {
                self.refuse(b":day must be a number between 1 and 31.");
                WRONG
            }
        };
        self.s.ws_misc_storage.set_ws_edit_day(flag);
        Ok(())
    }

    /// `EDIT-DAY-MONTH-YEAR` (`cpy/CSUTLDPY.cpy:209-279`).
    ///
    /// ```text
    ///        EDIT-DAY-MONTH-YEAR.
    ///       ******************************************************************
    ///       *    Checking for any other combinations
    ///       ******************************************************************
    ///            IF  NOT WS-31-DAY-MONTH
    ///            AND WS-DAY-31
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-DAY-NOT-OK           TO TRUE
    ///               SET FLG-MONTH-NOT-OK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ':Cannot have 31 days in this month.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DATE-CCYYMMDD-EXIT
    ///            END-IF
    ///
    ///            IF  WS-FEBRUARY
    ///            AND WS-DAY-30
    ///               SET INPUT-ERROR              TO TRUE
    ///               SET FLG-DAY-NOT-OK           TO TRUE
    ///               SET FLG-MONTH-NOT-OK         TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///                  STRING
    ///                    FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ':Cannot have 30 days in this month.'
    ///                    DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DATE-CCYYMMDD-EXIT
    ///            END-IF
    ///
    ///            IF  WS-FEBRUARY
    ///            AND WS-DAY-29
    ///                IF WS-EDIT-DATE-YY-N = 0
    ///                   MOVE 400                TO  WS-DIV-BY
    ///                ELSE
    ///                   MOVE 4                  TO  WS-DIV-BY
    ///                END-IF
    ///
    ///                DIVIDE WS-EDIT-DATE-CCYY-N
    ///                    BY WS-DIV-BY
    ///                GIVING WS-DIVIDEND
    ///                REMAINDER WS-REMAINDER
    ///
    ///                IF WS-REMAINDER = ZEROES
    ///                   CONTINUE
    ///                ELSE
    ///                   SET INPUT-ERROR          TO TRUE
    ///                   SET FLG-DAY-NOT-OK       TO TRUE
    ///                   SET FLG-MONTH-NOT-OK     TO TRUE
    ///                   SET FLG-YEAR-NOT-OK      TO TRUE
    ///                   IF WS-RETURN-MSG-OFF
    ///                   STRING
    ///                     FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                    ':Not a leap year.Cannot have 29 days in this month.'
    ///                     DELIMITED BY SIZE
    ///                    INTO WS-RETURN-MSG
    ///                   END-IF
    ///                   GO TO EDIT-DATE-CCYYMMDD-EXIT
    ///                END-IF
    ///            END-IF
    ///
    ///            IF WS-EDIT-DATE-IS-VALID
    ///               CONTINUE
    ///            ELSE
    ///               GO TO EDIT-DATE-CCYYMMDD-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn edit_day_month_year(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        let month = m.ws_edit_date_mm_n_stored().whole();
        let day = m.ws_edit_date_dd_n_stored().whole();
        if day == 31 && !matches!(month, 1 | 3 | 5 | 7 | 8 | 10 | 12) {
            m.set_ws_edit_day(WRONG);
            m.set_ws_edit_month(WRONG);
            self.refuse(b":Cannot have 31 days in this month.");
            return Ok(());
        }
        if day == 30 && month == 2 {
            m.set_ws_edit_day(WRONG);
            m.set_ws_edit_month(WRONG);
            self.refuse(b":Cannot have 30 days in this month.");
            return Ok(());
        }
        if day == 29 && month == 2 {
            let century = m.ws_edit_date_yy_n_stored().whole() == 0;
            let by = if century { 400 } else { 4 };
            if m.ws_edit_date_ccyy_n_stored().operand() % by != 0 {
                m.set_ws_edit_date_flgs(b"000");
                self.refuse(b":Not a leap year.Cannot have 29 days in this month.");
                return Ok(());
            }
        }
        // EDIT-DATE-CCYYMMDD-EXIT, or on to EDIT-DATE-LE.
        if m.ws_edit_date_flgs() != VALID.repeat(3) {
            return Ok(());
        }
        self.edit_date_le()
    }

    /// `EDIT-DATE-LE` (`cpy/CSUTLDPY.cpy:284-321`).
    ///
    /// ```text
    ///        EDIT-DATE-LE.
    ///       ******************************************************************
    ///       *    In case some one managed to enter a bad date that passsed all
    ///       *    the edits above ......
    ///       *                  Use LE Services to verify the supplied date
    ///       ******************************************************************
    ///            INITIALIZE WS-DATE-VALIDATION-RESULT
    ///            MOVE 'YYYYMMDD'                   TO WS-DATE-FORMAT
    ///
    /// 005100     CALL 'CSUTLDTC'
    ///            USING WS-EDIT-DATE-CCYYMMDD
    ///                , WS-DATE-FORMAT
    ///                , WS-DATE-VALIDATION-RESULT
    ///
    ///            IF WS-SEVERITY-N = 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                TO TRUE
    ///               SET FLG-DAY-NOT-OK             TO TRUE
    ///               SET FLG-MONTH-NOT-OK           TO TRUE
    ///               SET FLG-YEAR-NOT-OK            TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///               STRING
    ///                 FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                 ' validation error Sev code: '
    ///                 WS-SEVERITY
    ///                 ' Message code: '
    ///                 WS-MSG-NO
    ///                 DELIMITED BY SIZE
    ///                INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DATE-LE-EXIT
    ///            END-IF
    ///
    ///            IF NOT INPUT-ERROR
    ///               SET FLG-DAY-ISVALID           TO TRUE
    ///            END-IF
    ///            .
    /// ```
    fn edit_date_le(&mut self) -> Result<(), Leave> {
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_date_validation_result(b" ");
        // INITIALIZE leaves FILLER as it was, and CSUTLDTC writes all of it.
        m.set_ws_date_format(b"YYYYMMDD");
        // CSUTLDTC takes ten bytes for the date and its picture, and gets eight:
        // it reads on into what follows them.
        let from = |item: &str| {
            let at = LAYOUT
                .spec(item)
                .expect("an item of WS-MISC-STORAGE")
                .offset;
            cobol_cics::passed::<10>(&m.as_bytes()[at..at + 10])
        };
        let mut date = from("WS-EDIT-DATE-CCYYMMDD");
        let mut picture = from("WS-DATE-FORMAT");
        let mut result = cobol_cics::passed::<80>(m.ws_date_validation_result());
        csutldtc::call(
            self.cics,
            &mut self.csutldtc,
            &mut date,
            &mut picture,
            &mut result,
        )?;
        m.set_ws_date_validation_result(&result);
        if m.ws_severity_n_stored().whole() != 0 {
            let message = [
                b" validation error Sev code: ".as_slice(),
                m.ws_severity(),
                b" Message code: ",
                m.ws_msg_no(),
            ]
            .concat();
            self.refuse(&message);
        }
        // The flags the error set are undone: EDIT-DATE-LE-EXIT, where its GO TO
        // goes, ends with SET WS-EDIT-DATE-IS-VALID.
        self.s
            .ws_misc_storage
            .set_ws_edit_date_flgs(&VALID.repeat(3));
        Ok(())
    }

    /// `EDIT-DATE-OF-BIRTH` (`cpy/CSUTLDPY.cpy:341-369`).
    ///
    /// ```text
    ///        EDIT-DATE-OF-BIRTH.
    ///
    ///            MOVE FUNCTION CURRENT-DATE TO WS-CURRENT-DATE-YYYYMMDD
    ///
    ///            COMPUTE WS-EDIT-DATE-BINARY =
    ///                FUNCTION INTEGER-OF-DATE (WS-EDIT-DATE-CCYYMMDD-N)
    ///            COMPUTE WS-CURRENT-DATE-BINARY =
    ///                FUNCTION INTEGER-OF-DATE (WS-CURRENT-DATE-YYYYMMDD-N)
    ///
    ///            IF WS-CURRENT-DATE-BINARY > WS-EDIT-DATE-BINARY
    ///       *    IF FUNCTION FIND-DURATION(FUNCTION CURRENT-DATE
    ///       *                             ,WS-EDIT-DATE-CCYYMMDD)
    ///       *                             ,DAYS) > 0
    ///               CONTINUE
    ///            ELSE
    ///               SET INPUT-ERROR                TO TRUE
    ///               SET FLG-DAY-NOT-OK             TO TRUE
    ///               SET FLG-MONTH-NOT-OK           TO TRUE
    ///               SET FLG-YEAR-NOT-OK            TO TRUE
    ///               IF WS-RETURN-MSG-OFF
    ///               STRING
    ///                 FUNCTION TRIM(WS-EDIT-VARIABLE-NAME)
    ///                 ':cannot be in the future '
    ///                 DELIMITED BY SIZE
    ///                INTO WS-RETURN-MSG
    ///               END-IF
    ///               GO TO EDIT-DATE-OF-BIRTH-EXIT
    ///            END-IF
    ///            .
    /// ```
    fn edit_date_of_birth(&mut self) -> Result<(), Leave> {
        let today = self.cics.current_date();
        let m = &mut self.s.ws_misc_storage;
        m.set_ws_current_date_yyyymmdd(&today);
        let born = integer_of_date(m.ws_edit_date_ccyymmdd_n_stored().whole());
        let today = integer_of_date(m.ws_current_date_yyyymmdd_n_stored().whole());
        m.set_ws_edit_date_binary(&literal(born));
        m.set_ws_current_date_binary(&literal(today));
        if today <= born {
            m.set_ws_edit_date_flgs(b"000");
            self.refuse(b":cannot be in the future ");
        }
        Ok(())
    }
}
