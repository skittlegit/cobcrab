//! What the ports of IBM's CBSA (CICS Bank Sample Application) share.
//!
//! Its programs do some things alike, each in its own copy: they fill
//! ABNDINFO-REC and LINK to ABNDPROC with it before they give up (37 times,
//! in eight programs, alike but for the code, the SQLCODE and the text),
//! say what a deadlock left in the SQLCA, and read and write the same two
//! Db2 tables. The ports do them here.

use std::cell::RefCell;
use std::collections::BTreeSet;

use abndproc::generated::records::ws_abnd_area::WsAbndArea;
use cobol_cics::{cvda, resp, Cics, Leave, Sqlca, Type};
use cobol_record::cobol_decimal::{Decimal, Edited, Field, Pic, Store, Usage};
use cobol_record::functions::numval;
use cobol_record::runtime::literal;
use cobol_record::{RecordError, Spec};

/// The columns of ACCOUNT, as HOST-ACCOUNT-ROW has them.
pub const ACCOUNT: [Type; 12] = [
    Type::Char(4),
    Type::Char(10),
    Type::Char(6),
    Type::Char(8),
    Type::Char(8),
    Type::Decimal(6, 2),
    Type::Char(10),
    Type::Integer,
    Type::Char(10),
    Type::Char(10),
    Type::Decimal(12, 2),
    Type::Decimal(12, 2),
];

/// An account's key: its sort code and number.
pub const ACCOUNT_KEY: [Type; 2] = [Type::Char(6), Type::Char(8)];

pub const SELECT_ACCOUNT: &str = "\
    SELECT ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, ACCOUNT_NUMBER, \
    ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, ACCOUNT_OVERDRAFT_LIMIT, \
    ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, ACCOUNT_AVAILABLE_BALANCE, \
    ACCOUNT_ACTUAL_BALANCE FROM ACCOUNT \
    WHERE (ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?)";

/// Every column of an account: its row, then its key.
pub const UPDATE_ACCOUNT: &str = "\
    UPDATE ACCOUNT SET ACCOUNT_EYECATCHER = ?, ACCOUNT_CUSTOMER_NUMBER = ?, \
    ACCOUNT_SORTCODE = ?, ACCOUNT_NUMBER = ?, ACCOUNT_TYPE = ?, ACCOUNT_INTEREST_RATE = ?, \
    ACCOUNT_OPENED = ?, ACCOUNT_OVERDRAFT_LIMIT = ?, ACCOUNT_LAST_STATEMENT = ?, \
    ACCOUNT_NEXT_STATEMENT = ?, ACCOUNT_AVAILABLE_BALANCE = ?, ACCOUNT_ACTUAL_BALANCE = ? \
    WHERE (ACCOUNT_SORTCODE = ? AND ACCOUNT_NUMBER = ?)";

/// The columns of PROCTRAN, the transactions processed, as
/// HOST-PROCTRAN-ROW has them.
pub const PROCTRAN: [Type; 9] = [
    Type::Char(4),
    Type::Char(6),
    Type::Char(8),
    Type::Char(10),
    Type::Char(6),
    Type::Char(12),
    Type::Char(3),
    Type::Char(40),
    Type::Decimal(12, 2),
];

pub const INSERT_PROCTRAN: &str = "\
    INSERT INTO PROCTRAN ( PROCTRAN_EYECATCHER, PROCTRAN_SORTCODE, PROCTRAN_NUMBER, \
    PROCTRAN_DATE, PROCTRAN_TIME, PROCTRAN_REF, PROCTRAN_TYPE, PROCTRAN_DESC, \
    PROCTRAN_AMOUNT ) VALUES ( ?, ?, ?, ?, ?, ?, ?, ?, ? )";

/// A number as SQLCODE-DISPLAY, ABND-RESPCODE and their like show it, PIC
/// S9(8) SIGN LEADING SEPARATE.
pub fn signed(number: i32) -> Vec<u8> {
    let picture = Edited::parse("+9(8)").expect("a picture");
    literal(number).edited(&picture)
}

/// The RESP and RESP2 of the last command, for the abend record.
pub fn resps(cics: &Cics) -> (i32, i32) {
    (cics.eib.resp(), cics.eib.resp2())
}

/// A number as DISPLAY shows a PIC S9(8) or S9(9) COMP item.
pub fn binary(number: i32) -> String {
    let mut item = Field::new(Pic::new(9, 0, true, Usage::Comp));
    item.move_from(&literal(number));
    item.display()
}

thread_local! {
    static PUT_RIGHT: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Two slips that the originals share are made here, for all of them: the time in
/// an abend record ([`abend_record`]) and [`storm_drain`]. A port with a fix for them
/// (`changes/cbsa`) says so when it starts. The programs it LINKs to have their own.
pub fn put_right(program: &str) {
    PUT_RIGHT.with_borrow_mut(|all| all.insert(program.to_string()));
}

fn is_right(program: &str) -> bool {
    PUT_RIGHT.with_borrow(|all| all.contains(program))
}

/// CHECK-FOR-STORM-DRAIN-DB2: say so if Db2 is gone. It tests for +923,
/// and Db2's code for a lost connection is -923, so it never does ([`put_right`]).
pub fn storm_drain(cics: &mut Cics, program: &str) {
    let code = cics.sqlca().code();
    if code == if is_right(program) { -923 } else { 923 } {
        cics.display(&[
            program.as_bytes(),
            b": Check-For-Storm-Drain-DB2: Storm Drain condition (",
            b"DB2 Connection lost ) has been met (",
            &signed(code),
            b").",
        ]);
    }
}

/// What CBSA's abend handlers DISPLAY of the SQLCA after a deadlock, with
/// `errd` for SQLERRD, in the case they write it in.
pub fn deadlock(sqlca: &Sqlca, errd: &str) -> Vec<u8> {
    let errm = sqlca.errm();
    let length = usize::from(u16::from_be_bytes([errm[0], errm[1]]));
    let mut said = [
        b"SQLSTATE=",
        sqlca.state(),
        b",SQLERRMC=",
        &errm[2..2 + length],
    ]
    .concat();
    for n in 1..=6 {
        said.extend(format!(",{errd}({n})={}", binary(sqlca.errd(n))).bytes());
    }
    said
}

/// Write down an abend that is to come: its code, the RESP and RESP2 and the
/// SQLCODE there is, and what the program says of it, end to end.
pub fn report(
    cics: &mut Cics,
    code: &[u8],
    resps: (i32, i32),
    sqlcode: i32,
    freeform: &[&[u8]],
) -> Result<(), Leave> {
    let mut record = abend_record(cics, code, resps, sqlcode, freeform);
    let resp = cics.link(b"ABNDPROC", record.as_bytes_mut())?;
    Ok(cics.unhandled(resp)?)
}

/// ABNDINFO-REC, filled.
pub fn abend_record(
    cics: &mut Cics,
    code: &[u8],
    (resp, resp2): (i32, i32),
    sqlcode: i32,
    freeform: &[&[u8]],
) -> WsAbndArea {
    let mut r = WsAbndArea::spaces();
    r.initialize();
    r.edit_abnd_respcode(&literal(resp));
    r.edit_abnd_resp2code(&literal(resp2));
    let mut applid = [b' '; 8];
    cics.assign("APPLID", &mut applid);
    r.set_abnd_applid(&applid);
    r.set_abnd_taskno_key(&literal(cics.eib.taskn()));
    r.set_abnd_tranid(cics.eib.trnid());
    // POPULATE-TIME-DATE
    let (mut stamp, mut date, mut time) = ([0; 8], [b' '; 10], [b' '; 6]);
    cics.asktime(&mut stamp);
    cics.formattime_ddmmyyyy(Some((&mut date, Some(b'/'))), Some((&mut time, None)));
    r.set_abnd_date(&date);
    let packed = Pic::new(15, 0, true, Usage::Comp3);
    r.set_abnd_utime_key(&Field::from_bytes(packed, &stamp).expect("ASKTIME's number"));
    r.set_abnd_code(code);
    let mut program = [b' '; 8];
    cics.assign("PROGRAM", &mut program);
    r.set_abnd_program(&program);
    // The originals' own slip, in all 37: the minutes again, for the seconds
    // ([`put_right`]).
    let (hh, mm) = (&time[..2], &time[2..4]);
    let right = is_right(String::from_utf8_lossy(&program).trim_end());
    let ss = if right { &time[4..6] } else { mm };
    r.set_abnd_time(&[hh, b":", mm, b":", ss].concat());
    r.edit_abnd_sqlcode(&literal(sqlcode));
    r.set_abnd_freeform(&freeform.concat());
    r
}

/// The abend record of a SYNCPOINT ROLLBACK, after another abend, that
/// failed itself: code HROL.
pub fn rollback_failed(cics: &mut Cics) -> Result<(), Leave> {
    let (resp, resp2) = (cics.eib.resp(), cics.eib.resp2());
    let text: [&[u8]; 7] = [
        b"AH010 -Unable to perform SYNCPOINT ROLLBACK.",
        b" Possible integrity issue following VSAM RLS ",
        b" abend.",
        b" EIBRESP=",
        &signed(resp),
        b" RESP2=",
        &signed(resp2),
    ];
    report(cics, b"HROL", (resp, resp2), 0, &text)
}

/// When a transaction is processed, as PROCTRAN has it: EIBTASKN in twelve
/// digits, then ASKTIME's date, dd.mm.yyyy, and time.
pub fn processed(cics: &mut Cics) -> ([u8; 12], [u8; 10], [u8; 6]) {
    let task = format!("{:012}", cics.eib.taskn());
    let (mut date, mut time) = ([b' '; 10], [b' '; 6]);
    cics.asktime(&mut [0; 8]);
    cics.formattime_ddmmyyyy(Some((&mut date, Some(b'.'))), Some((&mut time, None)));
    (task.as_bytes().try_into().expect("12 digits"), date, time)
}

/// An abend record and the DISPLAY of WS-FAIL-INFO, as CBSA's screens give
/// up: `at` is what the record says before `EIBRESP=`, `program` and
/// `message` what the line has.
pub fn gave_up(cics: &mut Cics, program: &str, at: &str, message: &str) -> Result<(), Leave> {
    let resps = resps(cics);
    write_down(cics, at)?;
    fail_info(cics, program, message, resps);
    Ok(())
}

/// The abend record of code HBNK alone.
pub fn write_down(cics: &mut Cics, at: &str) -> Result<(), Leave> {
    let (resp, resp2) = resps(cics);
    let (shown, shown2) = (signed(resp), signed(resp2));
    let text: [&[u8]; 5] = [at.as_bytes(), b"EIBRESP=", &shown, b" RESP2=", &shown2];
    report(cics, b"HBNK", (resp, resp2), 0, &text)
}

/// DISPLAY WS-FAIL-INFO.
pub fn fail_info(cics: &mut Cics, program: &str, message: &str, (resp, resp2): (i32, i32)) {
    let line = format!("{program:9}{message:70} RESP={resp:010} RESP2={resp2:010} ABENDING TASK.");
    cics.display(&[line.as_bytes()]);
}

/// After a command with RESP: go on, or give up and ABEND HBNK.
pub fn check(cics: &mut Cics, program: &str, at: &str, message: &str) -> Result<(), Leave> {
    if cics.eib.resp() == resp::NORMAL {
        return Ok(());
    }
    gave_up(cics, program, at, message)?;
    Err(cics.abend(b"HBNK").into())
}

/// The channel CRECUST passes the credit agencies the new customer on.
const CREDIT: &[u8] = b"CIPCREDCHANN    ";

/// CRDTAGY1 to CRDTAGY5, the credit agencies, alike but for the container
/// each scores and what it calls itself in its two messages: wait one or
/// two seconds, then put a score between 1 and 998 into the customer's
/// record. `record`: WS-CONT-IN.
pub fn credit_agency(
    cics: &mut Cics,
    record: &mut [u8],
    container: &[u8; 16],
    [unread, unput]: [&str; 2],
) -> Result<(), Leave> {
    let seed = i64::from(cics.eib.taskn());
    let seconds = (2 * cics.random(Some(seed)) / BILLION) as i32 + 1;
    if cics.delay(&seconds.to_be_bytes()) != resp::NORMAL {
        let (resp, resp2) = resps(cics);
        let text: [&[u8]; 5] = [
            b"A010  - *** The delay messed up! ***",
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(cics, b"PLOP", (resp, resp2), 0, &text)?;
        cics.display(&[b"*** The delay messed up ! ***"]);
        return Err(cics.abend(b"PLOP").into());
    }
    let mut length = record.len() as i32;
    let got = cics.get_container(container, CREDIT, record, &mut length);
    if got != resp::NORMAL {
        no_container(cics, unread, container, length);
        return ended(cics);
    }
    let score = 998 * cics.random(None) / BILLION + 1;
    // WS-CONT-IN-CREDIT-SCORE, after the key, the name, the address and the
    // date of birth.
    record[248..251].copy_from_slice(format!("{score:03}").as_bytes());
    if cics.put_container(container, CREDIT, record) != resp::NORMAL {
        no_container(cics, unput, container, record.len() as i32);
    }
    ended(cics)
}

/// What [`Cics::random`] counts in.
pub const BILLION: i64 = 1_000_000_000;

fn no_container(cics: &mut Cics, what: &str, container: &[u8], length: i32) {
    let (resp, resp2) = resps(cics);
    let (resp, resp2) = (binary(resp), binary(resp2));
    let line = format!("{what} CONTAINER. RESP={resp}, RESP2={resp2}");
    cics.display(&[line.as_bytes()]);
    let length = binary(length);
    cics.display(&[
        b"CONTAINER=",
        container,
        b" CHANNEL=",
        CREDIT,
        b" FLENGTH=",
        length.as_bytes(),
    ]);
}

/// GET-ME-OUT-OF-HERE: a plain RETURN.
pub fn ended(cics: &mut Cics) -> Result<(), Leave> {
    cics.return_(None, b"")?;
    Err(Leave::Ended)
}

/// The map a screen of CBSA's shows.
pub struct Screen {
    pub map: &'static [u8],
    pub mapset: &'static [u8],
    /// Whether it says where the cursor goes, with CURSOR and a length of -1.
    pub cursor: bool,
}

impl Screen {
    /// SEND-MAP: the whole of it on a clear screen (`SEND-ERASE`), or its
    /// data with the alarm (`SEND-DATAONLY-ALARM`). No program sets the
    /// third way they all have, SEND-DATAONLY.
    pub fn send(&self, cics: &mut Cics, from: &[u8], erase: bool) -> i32 {
        let flags: &[&str] = match (erase, self.cursor) {
            (true, true) => &["ERASE", "CURSOR", "FREEKB"],
            (true, false) => &["ERASE", "FREEKB"],
            (false, true) => &["CURSOR", "FREEKB", "ALARM", "DATAONLY"],
            (false, false) => &["FREEKB", "ALARM", "DATAONLY"],
        };
        cics.send_map(self.map, self.mapset, from, flags)
    }
}

/// SEND TEXT of END-OF-SESSION-MESSAGE, before the last RETURN.
pub fn farewell(cics: &mut Cics) -> i32 {
    cics.send_text(b"Session Ended", true, &["ERASE", "FREEKB"])
}

/// CLEAR: clear the screen too, and leave.
pub fn cleared(cics: &mut Cics) -> Result<(), Leave> {
    let resp = cics.send_control(&["ERASE", "FREEKB"]);
    cics.unhandled(resp)?;
    ended(cics)
}

/// RETURN TRANSID with RESP: the task is over if it works, and goes on if
/// not. PF3 goes back to the menu so, and no screen looks whether it did.
pub fn next(
    cics: &mut Cics,
    transid: &[u8],
    commarea: &[u8],
    immediate: bool,
) -> Result<(), Leave> {
    match cics.return_resp(Some(transid), commarea, immediate) {
        resp::NORMAL => Err(Leave::Ended),
        _ => Ok(()),
    }
}

/// Have what is typed at the terminal left in its capitals and small
/// letters, as BNK1CCS and BNK1DCS want it: INQUIRE its UCTRANST, and SET it
/// if there is a translation. What it was, 0 if INQUIRE failed, which
/// neither looks at; and whether the SET failed.
pub fn as_typed(cics: &mut Cics) -> (i32, bool) {
    let terminal = cics.eib.trmid().to_vec();
    let mut before = 0;
    cics.uctranst(&terminal, &mut before);
    if ![cvda::UCTRAN, cvda::TRANIDONLY].contains(&before) {
        return (before, false);
    }
    let resp = cics.set_uctranst(&terminal, cvda::NOUCTRAN);
    (before, resp != resp::NORMAL)
}

/// SET the terminal's UCTRANST back to what the commarea says, `term`, a
/// PIC S9(8) COMP item.
pub fn as_before(cics: &mut Cics, term: Result<Field, RecordError>) -> i32 {
    let bytes = term.expect("a fullword").to_bytes();
    let term = i32::from_be_bytes(bytes.try_into().expect("four bytes"));
    let terminal = cics.eib.trmid().to_vec();
    cics.set_uctranst(&terminal, term)
}

/// `NUMERIC`, of an alphanumeric item.
pub fn all_digits(item: &[u8]) -> bool {
    item.iter().all(u8::is_ascii_digit)
}

/// Where an item is in its record: a reference modification of the
/// screens' may read on past the item's end.
pub fn place(specs: &[Spec], name: &str) -> usize {
    let spec = specs.iter().find(|s| s.name == name);
    spec.expect("an item of the map").offset
}

/// A field's length (`...L`, PIC S9(4) COMP), as it is.
pub fn length(item: Result<Field, RecordError>) -> usize {
    let bytes = item.expect("a halfword").to_bytes();
    usize::from(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// A number with two decimals, for a MOVE.
pub fn money(value: &Decimal) -> Field {
    let mut item = Field::new(Pic::new(16, 2, true, Usage::Display));
    let stored = item.store(value, Store::TRUNCATE);
    stored.expect("no ON SIZE ERROR");
    item
}

/// Why a screen turns down an amount or a rate typed into it.
pub enum Refused {
    NotNumeric,
    /// It has other characters than digits and points.
    Characters,
    Negative,
    Spaces,
    Points,
    Decimals,
    Zero,
}

/// What `INSPECT ... TALLYING n FOR ALL a n FOR ALL b ... n FOR ALL last
/// AFTER '.'` counts: the AFTER is the last one's alone.
fn tally(region: &[u8], all: &[u8], last: u8) -> usize {
    let after = region.iter().skip_while(|&&b| b != b'.').skip(1);
    region.iter().filter(|b| all.contains(b)).count() + after.filter(|&&b| b == last).count()
}

/// Whether there are more than two decimals. The programs count what
/// follows the point, then, if that is too many, the digits of it over
/// again, `length` characters from the first decimal on, and stop only at
/// more than two there. `all` and `last` are what that INSPECT looks for:
/// it misses `last`.
fn too_precise(typed: &[u8], region: &dyn Fn(usize) -> Vec<u8>, all: &[u8], last: u8) -> bool {
    let Some(before) = typed.iter().position(|&b| b == b'.') else {
        return false;
    };
    typed.len() - before - 1 > 2 && tally(&region(before + 1), all, last) > 2
}

/// VALIDATE-AMOUNT of BNK1CRA and BNK1TFN: the amount typed, AMTI, at `at`
/// in the map, `length` long, as WS-AMOUNT-AS-FLOAT holds it. BNK1TFN wants
/// it `positive`; BNK1CRA has a field for the sign, and lets a zero of
/// digits alone pass. An amount of three decimals, one of them a 9, passes
/// too (`too_precise`).
pub fn amount(map: &[u8], at: usize, length: usize, positive: bool) -> Result<f64, Refused> {
    let typed = &map[at..at + length];
    let blanks = typed.iter().take_while(|&&b| b == b' ').count();
    if blanks == length {
        return Err(Refused::NotNumeric);
    }
    if all_digits(typed) {
        let amount = numval(typed).to_f64();
        if positive && amount <= 0.0 {
            return Err(Refused::Negative);
        }
        return Ok(amount);
    }
    // WS-AMOUNT-UNSTR, PIC X(13): the text without the blanks before it, and
    // as many characters after the field instead of them.
    let mut text = [b' '; 13];
    let from = &map[at + blanks..at + blanks + length];
    text[..length].copy_from_slice(from);
    let kept = text[..length - blanks].iter().rposition(|&b| b != b' ');
    let kept = &text[..=kept.expect("not all blanks")];
    let has = |wanted: &dyn Fn(u8) -> bool| kept.iter().filter(|&&b| wanted(b)).count();
    if positive && has(&|b| b == b'-') > 0 {
        return Err(Refused::Negative);
    }
    if has(&|b| b == b' ') > 0 {
        return Err(Refused::Spaces);
    }
    if has(&|b| b == b'.' || b.is_ascii_digit()) < kept.len() {
        return Err(Refused::Characters);
    }
    if has(&|b| b == b'.') > 1 {
        return Err(Refused::Points);
    }
    // Past WS-AMOUNT-UNSTR there are binary counts, no digits.
    let region = |from: usize| text[from..(from + kept.len()).min(13)].to_vec();
    if too_precise(kept, &region, b"012345678", b'9') {
        return Err(Refused::Decimals);
    }
    let amount = numval(kept).to_f64();
    if amount == 0.0 {
        return Err(Refused::Zero);
    }
    Ok(amount)
}

/// The checks BNK1CAC and BNK1UAC make of the characters of an interest
/// rate, INTRTI, at `at` in the map: the `length` first of them.
pub fn rate(map: &[u8], at: usize, length: usize) -> Result<(), Refused> {
    let typed = &map[at..at + length];
    if typed.is_empty() {
        return Err(Refused::NotNumeric);
    }
    if all_digits(typed) {
        return Ok(());
    }
    if !typed.iter().all(|b| b"0123456789.-+ ".contains(b)) {
        return Err(Refused::Characters);
    }
    if typed.iter().filter(|&&b| b == b'.').count() > 1 {
        return Err(Refused::Points);
    }
    // This one reads on in the map.
    let region = |from: usize| map[at + from..at + from + length].to_vec();
    if too_precise(typed, &region, b"0123456789-", b'+') {
        return Err(Refused::Decimals);
    }
    Ok(())
}
