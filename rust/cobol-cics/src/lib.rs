//! X1: a model of the CICS services CardDemo's online programs use.
//!
//! GnuCOBOL cannot run `EXEC CICS`. `cobcrab.cics` translates each command
//! into a `CALL 'CICSCALL'` on the same source lines, and the cobc build of
//! the original links this crate (as a static library, through [`ffi`]).
//! A Rust port calls the same model through [`Cics`]. So the original and
//! the port run on one model of CICS, and a difference between them is a
//! difference in the program, not in two models. cobc stays the oracle for
//! the program's logic.
//!
//! The model is not CICS. It covers the commands CardDemo issues, with the
//! semantics IBM documents for them, and nothing has checked it against a
//! CICS region. Its choices are written down where they are made:
//!
//! - files are key-sequenced data sets held in memory: READ (UPDATE),
//!   WRITE, REWRITE, DELETE, and browses (STARTBR, READNEXT, READPREV,
//!   ENDBR);
//! - the terminal is a script of inputs (an AID key and the fields typed);
//!   RECEIVE MAP builds the map's input area from the fields typed, and
//!   SEND MAP records the output area;
//! - CLEAR and the PA keys send no fields, so RECEIVE MAP is MAPFAIL;
//! - an alternate index's path (`Path`) reads the base file's records by
//!   another key: the first in base key order, DUPKEY if more have it.
//!   Only READ is modelled on a path;
//! - a task ends with RETURN (TRANSID and COMMAREA start the next input's
//!   task, pseudo-conversationally), with XCTL (the next program runs in
//!   the same task, with fresh storage) or with an abend, which ends the
//!   session. A program defined in the region but not in the session
//!   (`elsewhere`) takes an XCTL and is not run;
//! - LINK runs a program of the session at a level of its own, with fresh
//!   storage and its own EIB, on a copy of the commarea that goes back when
//!   it returns (`level`). A program outside the session is PGMIDERR;
//! - HANDLE ABEND LABEL: an abend (a condition not handled, ABEND) goes to
//!   the label once, not to the end of the task: that of the level it
//!   happened at, or of the nearest above with one. ABEND CANCEL goes to
//!   none. A program check goes to none either;
//! - EXEC SQL runs on a model of Db2 (`cobol_sql`), whose tables are the
//!   session's;
//! - a commarea is followed by low-values: what a program finds past
//!   EIBCALEN is not defined in CICS;
//! - CEEDAYS and CEELOCT, the Language Environment services, are in [`le`];
//! - a subprogram keeps its storage from one CALL to the next in a task,
//!   and starts the next task with fresh storage; a session can start one
//!   alone, on the bytes of its commarea (`returned`);
//! - SYNCPOINT ROLLBACK, an abended task and a -911 back out what was done to
//!   Db2 tables, the IMS database (`psb`) and to files defined with
//!   RECOVERY (`recoverable`), and
//!   nothing done to the others. A deferred SEND is logged where it was
//!   issued, whatever comes after;
//! - DELAY takes no time: the clock of a session stands still. A task's
//!   delays are added up only to tell which of its children have ended. ENQ
//!   always gets its resource, as nothing else runs;
//! - RUN TRANSID: the child runs there and then, a task of its own with its
//!   own unit of work and a copy of the channel, and the parent learns how it
//!   went from FETCH, once the parent's delays are as long as the child's. A
//!   session can make a child late, abend or fail its security check
//!   (`Session::children`). Child tokens and reply channels are numbered;
//! - a channel is there for the program that made it, and for the task or the
//!   parent it is given to;
//! - the terminal translates what is typed to upper case if it is set to when
//!   the task starts (`uctranst`): IBM's ASIS changes nothing about the first
//!   RECEIVE of a task;
//! - RETURN TRANSID IMMEDIATE starts the transaction at once, with nothing
//!   typed;
//! - FUNCTION RANDOM is the model's (`random`): cobc and z/OS each have a
//!   generator of their own, and cobc's starts from an address in memory;
//! - a COMP-1 or COMP-2 item moved to a fixed-point one is rounded, as IBM's
//!   compiler does and cobc does not (`Decimal::from_float`);
//! - a task can be begun with data and no terminal, as START and MQ's trigger
//!   monitor begin one (`begin`): RETRIEVE gives the data once, then ENDDATA;
//! - MQ's calls, on the queues of the session, are in [`mq`];
//! - a session can make the nth command of a kind fail (`fault`): it does
//!   nothing and gives that condition.
//!
//! Everything a program asks of CICS is a line of the session's log, with
//! the response; the log and the files afterwards are what a run is
//! compared on.

use cobol_decimal::Random;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub mod dli;
pub mod ffi;
pub mod le;
pub mod mq;
pub mod psb;
pub mod session;

pub use cobol_ims::{Ssa, Status};
pub use cobol_sql::{hosts, row, Host, Into, Sqlca, Type};
pub use session::{Dataset, Input, Map, MapField, Path, Session};

/// RESP values (IBM's DFHRESP).
pub mod resp {
    pub const NORMAL: i32 = 0;
    pub const TERMIDERR: i32 = 11;
    pub const FILENOTFOUND: i32 = 12;
    pub const NOTFND: i32 = 13;
    pub const DUPREC: i32 = 14;
    pub const DUPKEY: i32 = 15;
    pub const INVREQ: i32 = 16;
    pub const IOERR: i32 = 17;
    pub const NOSPACE: i32 = 18;
    pub const NOTOPEN: i32 = 19;
    pub const ENDFILE: i32 = 20;
    pub const ILLOGIC: i32 = 21;
    pub const LENGERR: i32 = 22;
    pub const PGMIDERR: i32 = 27;
    pub const TRANSIDERR: i32 = 28;
    pub const ENDDATA: i32 = 29;
    pub const MAPFAIL: i32 = 36;
    pub const SYSIDERR: i32 = 53;
    pub const CONTAINERERR: i32 = 110;
    pub const NOTFINISHED: i32 = 113;
    pub const CHANNELERR: i32 = 122;

    /// A condition a fault names (`Session::faults`).
    pub fn of(name: &str) -> Option<i32> {
        let known = [
            FILENOTFOUND,
            NOTFND,
            DUPREC,
            INVREQ,
            IOERR,
            NOSPACE,
            NOTOPEN,
            ILLOGIC,
            LENGERR,
            PGMIDERR,
            TRANSIDERR,
            ENDDATA,
            SYSIDERR,
            CONTAINERERR,
            CHANNELERR,
        ];
        known.into_iter().find(|&resp| self::name(resp) == name)
    }

    /// The abend code of a task that did not handle the condition.
    pub fn abcode(resp: i32) -> &'static [u8; 4] {
        match resp {
            FILENOTFOUND => b"AEIL",
            NOTFND => b"AEIM",
            DUPREC => b"AEIN",
            DUPKEY => b"AEIO",
            INVREQ => b"AEIP",
            IOERR => b"AEIQ",
            NOSPACE => b"AEIR",
            NOTOPEN => b"AEIS",
            ENDFILE => b"AEIT",
            ILLOGIC => b"AEIU",
            LENGERR => b"AEIV",
            PGMIDERR => b"AEI0",
            MAPFAIL => b"AEI9",
            SYSIDERR => b"AEYQ",
            TERMIDERR => b"AEIK",
            TRANSIDERR => b"AEI1",
            other => panic!("the abend code of condition {other} is not in the model"),
        }
    }

    /// The condition's name, for the log.
    pub fn name(resp: i32) -> String {
        match resp {
            IOERR => "IOERR".into(),
            NOSPACE => "NOSPACE".into(),
            NOTOPEN => "NOTOPEN".into(),
            ILLOGIC => "ILLOGIC".into(),
            SYSIDERR => "SYSIDERR".into(),
            TERMIDERR => "TERMIDERR".into(),
            TRANSIDERR => "TRANSIDERR".into(),
            ENDDATA => "ENDDATA".into(),
            CONTAINERERR => "CONTAINERERR".into(),
            NOTFINISHED => "NOTFINISHED".into(),
            CHANNELERR => "CHANNELERR".into(),
            NORMAL => "NORMAL".into(),
            FILENOTFOUND => "FILENOTFOUND".into(),
            NOTFND => "NOTFND".into(),
            DUPREC => "DUPREC".into(),
            DUPKEY => "DUPKEY".into(),
            INVREQ => "INVREQ".into(),
            ENDFILE => "ENDFILE".into(),
            LENGERR => "LENGERR".into(),
            PGMIDERR => "PGMIDERR".into(),
            MAPFAIL => "MAPFAIL".into(),
            other => other.to_string(),
        }
    }
}

/// CICS-value data areas (IBM's DFHVALUE).
pub mod cvda {
    pub const TERMINAL: i32 = 213;
    pub const UCTRAN: i32 = 450;
    pub const NOUCTRAN: i32 = 451;
    pub const TRANIDONLY: i32 = 452;
    pub const ABEND: i32 = 900;
    pub const NORMAL: i32 = 1016;
    pub const SECERROR: i32 = 1214;
}

/// The EXEC interface block, laid out as `cics/DFHEIBLK.cpy` declares it
/// (after IBM's DFHEIBLK).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Eib(pub [u8; Eib::LEN]);

impl Eib {
    pub const LEN: usize = 85;
    const TIME: usize = 0;
    const DATE: usize = 4;
    const TRNID: usize = 8;
    const TASKN: usize = 12;
    const TRMID: usize = 16;
    const CALEN: usize = 24;
    const AID: usize = 26;
    const RESP: usize = 76;
    const RESP2: usize = 80;

    pub fn calen(&self) -> usize {
        u16::from_be_bytes([self.0[Self::CALEN], self.0[Self::CALEN + 1]]) as usize
    }
    pub fn aid(&self) -> u8 {
        self.0[Self::AID]
    }
    /// The key's name (`ENTER`, `PF3`, ...); empty for a byte that is none.
    pub fn key(&self) -> &'static str {
        let named = AIDS.iter().find(|(_, byte)| *byte == self.aid());
        named.map_or("", |(name, _)| name)
    }
    pub fn trnid(&self) -> &[u8] {
        &self.0[Self::TRNID..Self::TRNID + 4]
    }
    pub fn resp(&self) -> i32 {
        i32::from_be_bytes(self.0[Self::RESP..Self::RESP + 4].try_into().unwrap())
    }
    pub fn resp2(&self) -> i32 {
        i32::from_be_bytes(self.0[Self::RESP2..Self::RESP2 + 4].try_into().unwrap())
    }
    /// EIBTRMID, the terminal.
    pub fn trmid(&self) -> &[u8] {
        &self.0[Self::TRMID..Self::TRMID + 4]
    }
    /// EIBTASKN, a packed number of seven digits.
    pub fn taskn(&self) -> i32 {
        let packed = &self.0[Self::TASKN..Self::TASKN + 4];
        let digits = packed.iter().flat_map(|b| [b >> 4, b & 0x0F]).take(7);
        digits.fold(0, |value, digit| value * 10 + i32::from(digit))
    }
    fn set_resp(&mut self, resp: i32, resp2: i32) {
        self.0[Self::RESP..Self::RESP + 4].copy_from_slice(&resp.to_be_bytes());
        self.0[Self::RESP2..Self::RESP2 + 4].copy_from_slice(&resp2.to_be_bytes());
    }
}

/// AID keys (`cics/DFHAID.cpy`): the byte EIBAID holds for each.
const AIDS: [(&str, u8); 29] = [
    ("ENTER", b'\''),
    ("CLEAR", b'_'),
    ("PA1", b'%'),
    ("PA2", b'>'),
    ("PA3", b','),
    ("PF1", b'1'),
    ("PF2", b'2'),
    ("PF3", b'3'),
    ("PF4", b'4'),
    ("PF5", b'5'),
    ("PF6", b'6'),
    ("PF7", b'7'),
    ("PF8", b'8'),
    ("PF9", b'9'),
    ("PF10", b':'),
    ("PF11", b'#'),
    ("PF12", b'@'),
    ("PF13", b'A'),
    ("PF14", b'B'),
    ("PF15", b'C'),
    ("PF16", b'D'),
    ("PF17", b'E'),
    ("PF18", b'F'),
    ("PF19", b'G'),
    ("PF20", b'H'),
    ("PF21", b'I'),
    ("PF22", b'['),
    ("PF23", b'.'),
    ("PF24", b'<'),
];

/// The byte EIBAID holds for a key, by its name.
pub fn aid(name: &str) -> Option<u8> {
    let named = AIDS.iter().find(|(key, _)| *key == name);
    named.map(|(_, byte)| *byte)
}

/// How a task ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// RETURN; with TRANSID, the next input runs that transaction.
    Return {
        transid: Option<Vec<u8>>,
        commarea: Vec<u8>,
        /// The next transaction starts at once, without an input.
        immediate: bool,
    },
    /// XCTL: the program runs next, in the same task.
    Xctl { program: String, commarea: Vec<u8> },
    /// XCTL to a program outside the session: the task ends here.
    Left(String),
    /// The task abended; the session ends.
    Abend(String),
}

/// A task abended: return it up to the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abend(pub String);

/// How control leaves a program before its last statement: it ended
/// (after RETURN, a working XCTL, or GOBACK), or the task abended. A
/// port's paragraphs return `Result<(), Leave>` and pass it up with `?`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leave {
    Ended,
    Abend(Abend),
}

impl From<Abend> for Leave {
    fn from(abend: Abend) -> Leave {
        Leave::Abend(abend)
    }
}

/// The items a subprogram run alone is CALLed with, end to end: the bytes
/// the session starts it with, then low-values.
pub fn passed<const N: usize>(given: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    put(&mut out, given, 0);
    out
}

/// A program's result for the session: ending is not an error.
pub fn finished(result: Result<(), Leave>) -> Result<(), Abend> {
    match result {
        Ok(()) | Err(Leave::Ended) => Ok(()),
        Err(Leave::Abend(abend)) => Err(abend),
    }
}

#[derive(Clone, Debug)]
struct Browse {
    /// The key STARTBR asked for, until the first READNEXT or READPREV.
    asked: Option<Vec<u8>>,
    /// The key of the record STARTBR positioned at; None past the end.
    at: Option<Vec<u8>>,
    /// The key of the record last returned, and whether by READNEXT.
    last: Option<(Vec<u8>, bool)>,
}

/// A program above the one running: it LINKed, and waits.
#[derive(Clone, Debug)]
struct Level {
    program: String,
    eib: Eib,
    abend_exit: bool,
    /// The bytes of the commarea it passed.
    passed: usize,
    sqlca: Sqlca,
    channels: Channels,
    /// It ran a child task (RUN TRANSID), which has all of these to itself.
    parent: Option<Box<Parent>>,
}

/// What a task keeps while its child runs.
#[derive(Clone, Debug)]
struct Parent {
    task: usize,
    abcode: [u8; 4],
    browses: BTreeMap<String, Browse>,
    locks: BTreeMap<(String, u32), Vec<u8>>,
    tokens: u32,
    random: Random,
    elapsed: i64,
    children: Vec<Child>,
    /// The recoverable files as the child found them.
    files: BTreeMap<String, Records>,
    /// The name of the channel the child was given.
    channel: String,
    /// How much later than its delays the child ends.
    late: i64,
}

/// A task RUN TRANSID started, over by the time anyone asks.
#[derive(Clone, Debug)]
struct Child {
    token: [u8; 16],
    /// When it ends, in seconds of its parent's delays.
    ends: i64,
    channel: String,
    status: i32,
    abcode: [u8; 4],
    fetched: bool,
}

/// What FETCH ANY says of a child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fetched {
    pub token: [u8; 16],
    /// Its reply channel, or spaces.
    pub channel: [u8; 16],
    /// COMPSTATUS (`cvda`).
    pub status: i32,
    pub abcode: [u8; 4],
}

/// Where the task began (INQUIRE ASSOCIATION's OD options).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub applid: [u8; 8],
    pub userid: [u8; 8],
    pub facilname: [u8; 8],
    pub networkid: [u8; 8],
    /// The facility's type (`cvda`).
    pub faciltype: i32,
}

/// Channels by name, each its containers by name.
type Channels = BTreeMap<String, BTreeMap<String, Vec<u8>>>;

type Records = BTreeMap<Vec<u8>, Vec<u8>>;

/// Bytes for the log: printable ASCII as it is, anything else `\xNN`,
/// in quotes.
pub fn show(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for &b in bytes {
        if (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\' {
            out.push(b as char);
        } else {
            let _ = write!(out, "\\x{b:02X}");
        }
    }
    out.push('"');
    out
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end().to_string()
}

/// `value` in packed decimal, `len` bytes, sign C.
fn packed(value: u64, len: usize) -> Vec<u8> {
    let n = len * 2 - 1;
    let text = format!("{value:0n$}");
    let nibbles: Vec<u8> = text
        .bytes()
        .skip(text.len() - n)
        .map(|b| b - b'0')
        .chain([0xC])
        .collect();
    nibbles.chunks(2).map(|p| p[0] << 4 | p[1]).collect()
}

/// `value`, padded with spaces to a name's length.
fn name_<const N: usize>(value: &str) -> [u8; N] {
    let mut out = [b' '; N];
    put(&mut out, value.as_bytes(), b' ');
    out
}

fn put(into: &mut [u8], value: &[u8], pad: u8) {
    for (i, b) in into.iter_mut().enumerate() {
        *b = value.get(i).copied().unwrap_or(pad);
    }
}

/// The CICS region a session runs in, and the task running now.
pub struct Cics {
    session: Session,
    /// The log: what every task asked, and what it got.
    pub log: Vec<String>,
    /// What the programs DISPLAYed (`display`).
    pub displayed: Vec<u8>,
    pub eib: Eib,
    files: BTreeMap<String, Records>,
    /// The recoverable files at the last syncpoint.
    committed: BTreeMap<String, Records>,
    /// The number of the task running, and the last one given out.
    task: usize,
    tasks: usize,
    next_input: usize,
    input: Option<Input>,
    ending: Option<Ending>,
    pending: Option<(Vec<u8>, Vec<u8>)>,
    /// The pending transaction starts without an input.
    immediate: bool,
    /// What the task was begun with, until RETRIEVE takes it.
    data: Option<Vec<u8>>,
    mq: mq::Manager,
    /// The channels of the program running.
    channels: Channels,
    /// The children of the task, and how long it has delayed itself.
    children: Vec<Child>,
    elapsed: i64,
    /// Whether the terminal translates to upper case (`cvda`): now, and when
    /// the task started.
    uctranst: i32,
    upper: bool,
    browses: BTreeMap<String, Browse>,
    /// The key of the record read for UPDATE, by file and TOKEN (0: none).
    locks: BTreeMap<(String, u32), Vec<u8>>,
    /// The TOKENs given out in the task.
    tokens: u32,
    /// The program running, and those above it.
    program: String,
    levels: Vec<Level>,
    /// The commarea the program that returned leaves (`returned`).
    given_back: Vec<u8>,
    /// The code of the task's last abend, for ASSIGN ABCODE.
    abcode: [u8; 4],
    /// Commands run so far that a fault can be on, by name.
    counts: BTreeMap<String, usize>,
    /// The programs a port runs (`run`), for LINK.
    programs: BTreeMap<String, Program>,
    /// Where FUNCTION RANDOM's sequence is.
    random: Random,
    /// The region's Db2 tables (`cobol_sql`). A unit of work ends with the
    /// task that began it: RETURN commits, an abend rolls back.
    db: cobol_sql::Db,
    /// Its IMS database, if it has one (`psb`).
    dli: Option<psb::Dli>,
    /// ASKTIMEs so far (`formattime_yy`).
    asked: usize,
    /// HANDLE ABEND LABEL is in force in the program running.
    abend_exit: bool,
    /// XCTLs in the task so far.
    xctls: usize,
    done: bool,
}

/// The terminal's name (EIBTRMID).
const TERMINAL: &[u8] = b"T001";
/// How late a child is that a session makes late, in seconds.
const LATE: i64 = 60;

/// A task that XCTLs this often is taken to be in a loop (a program that
/// goes to itself): the session ends, as an operator would purge the task.
const MAX_XCTLS: usize = 100;

impl Cics {
    pub fn new(session: Session) -> Cics {
        let files: BTreeMap<String, Records> = session
            .datasets
            .iter()
            .map(|d| {
                let records = d
                    .records
                    .chunks(d.reclen)
                    .map(|r| (r[d.keyoff..d.keyoff + d.keylen].to_vec(), r.to_vec()))
                    .collect();
                (d.name.clone(), records)
            })
            .collect();
        let mut committed = files.clone();
        committed.retain(|name, _| session.recoverable.contains(name));
        let db = session.database().expect("Session::parse has read it");
        let dli = session.dli.open().expect("Session::parse has read it");
        Cics {
            db,
            dli,
            asked: 0,
            log: Vec::new(),
            displayed: Vec::new(),
            eib: Eib([0; Eib::LEN]),
            files,
            committed,
            task: 0,
            tasks: 0,
            next_input: 0,
            input: None,
            ending: None,
            pending: None,
            immediate: false,
            data: None,
            mq: mq::Manager::new(&session.queues),
            channels: Channels::new(),
            children: Vec::new(),
            elapsed: 0,
            uctranst: if session.uctran {
                cvda::UCTRAN
            } else {
                cvda::NOUCTRAN
            },
            upper: false,
            browses: BTreeMap::new(),
            locks: BTreeMap::new(),
            tokens: 0,
            program: String::new(),
            levels: Vec::new(),
            given_back: Vec::new(),
            abcode: *b"    ",
            counts: BTreeMap::new(),
            programs: BTreeMap::new(),
            random: Random::new(),
            abend_exit: false,
            xctls: 0,
            done: false,
            session,
        }
    }

    /// The files as they stand, each data set's records in key order, and
    /// the Db2 tables, each one's rows in key order; and the IMS database's
    /// segments, by type.
    pub fn datasets(&self) -> Vec<(String, Vec<u8>)> {
        let files = self
            .files
            .iter()
            .map(|(name, records)| (name.clone(), records.values().flatten().copied().collect()));
        let tables = self.db.tables();
        let tables = tables.filter_map(|t| Some((t.short().to_string(), t.image()?)));
        let segments = self.dli.iter().flat_map(psb::Dli::images);
        files.chain(tables).chain(segments).collect()
    }

    fn event(&mut self, line: String) {
        self.log.push(line);
    }

    fn answer(&mut self, line: String, resp: i32) -> i32 {
        self.answer2(line, resp, 0)
    }

    /// The same, with a RESP2.
    fn answer2(&mut self, mut line: String, resp: i32, resp2: i32) -> i32 {
        let _ = write!(line, " resp={}", resp::name(resp));
        if resp2 != 0 {
            let _ = write!(line, " resp2={resp2}");
        }
        self.event(line);
        self.eib.set_resp(resp, resp2);
        resp
    }

    /// The next program to run, and the commarea it gets; None when the
    /// session is over. The program that ran before has returned.
    pub fn next_program(&mut self) -> Option<(String, Vec<u8>)> {
        if self.done {
            return None;
        }
        let next = self.goes_on();
        if next.is_none() {
            self.log.extend(self.mq.left());
        }
        next
    }

    fn goes_on(&mut self) -> Option<(String, Vec<u8>)> {
        self.abend_exit = false;
        self.db.start();
        match &self.ending {
            Some(Ending::Xctl { .. }) => {}
            Some(Ending::Abend(_)) => self.back_out(),
            _ => self.commit(),
        }
        self.levels.clear();
        match self.ending.take() {
            Some(Ending::Xctl { program, commarea }) => {
                self.xctls += 1;
                if self.xctls > MAX_XCTLS {
                    self.event(format!("task {} purged: {MAX_XCTLS} XCTLs", self.task));
                    self.done = true;
                    return None;
                }
                self.set_calen(commarea.len());
                self.program.clone_from(&program);
                return Some((program, commarea));
            }
            Some(Ending::Abend(code)) => {
                self.event(format!("task {} abended: {code}", self.task));
                self.done = true;
                return None;
            }
            Some(Ending::Left(program)) => {
                self.event(format!("{program} runs, outside the session"));
                self.pending = None;
            }
            Some(Ending::Return {
                transid,
                commarea,
                immediate,
            }) => {
                self.pending = transid.map(|t| (t, commarea));
                self.immediate = immediate;
            }
            None if self.task > 0 => {
                // GOBACK without RETURN ends the task as RETURN does.
                self.event("GOBACK".into());
                self.pending = None;
            }
            None => {}
        }
        let input = if std::mem::take(&mut self.immediate) {
            Input {
                aid: "ENTER".into(),
                ..Input::default()
            }
        } else {
            let Some(input) = self.session.inputs.get(self.next_input).cloned() else {
                self.event("end of input".into());
                self.done = true;
                return None;
            };
            self.next_input += 1;
            input
        };
        let (transid, commarea, started) = match (&input.start, &input.transid) {
            // A program started with a commarea, as an XCTL from outside the
            // region would: its transaction is the one the CSD gives it.
            (Some((program, commarea)), _) => {
                self.pending = None;
                let tran = self
                    .session
                    .transactions
                    .iter()
                    .find(|(_, p)| *p == program)
                    .map_or("????".to_string(), |(t, _)| t.clone());
                (tran.into_bytes(), commarea.clone(), Some(program.clone()))
            }
            (None, Some(t)) => {
                self.pending = None;
                (t.clone(), Vec::new(), None)
            }
            (None, None) => match self.pending.take() {
                Some((t, c)) => (t, c, None),
                None => {
                    self.event("no transaction to run: the last task ended without TRANSID".into());
                    self.done = true;
                    return None;
                }
            },
        };
        let tran = text(&transid);
        let Some(program) = started.or_else(|| self.session.transactions.get(&tran).cloned())
        else {
            self.event(format!("no program for transaction {tran}"));
            self.done = true;
            return None;
        };
        if !self.session.programs.contains(&program) {
            self.event(format!("{tran} runs {program}, outside the session"));
            self.done = true;
            return None;
        }
        self.tasks += 1;
        self.task = self.tasks;
        self.xctls = 0;
        self.browses.clear();
        self.locks.clear();
        self.tokens = 0;
        self.abcode = *b"    ";
        self.channels.clear();
        for (channel, container, data) in &input.containers {
            let channel = self.channels.entry(channel.clone()).or_default();
            channel.insert(container.clone(), data.clone());
        }
        self.children.clear();
        self.mq.close_all();
        self.elapsed = 0;
        self.upper = self.uctranst == cvda::UCTRAN;
        self.program.clone_from(&program);
        self.start_eib(&transid);
        self.data.clone_from(&input.data);
        if let Some(data) = &self.data {
            let line = format!("task {} {tran} {program} data={}", self.task, show(data));
            self.event(line);
            self.input = Some(input);
            return Some((program, commarea));
        }
        put(&mut self.eib.0[Eib::TRMID..Eib::TRMID + 4], TERMINAL, b' ');
        self.eib.0[Eib::AID] = aid(&input.aid).unwrap_or(b'\'');
        self.set_calen(commarea.len());
        self.event(format!(
            "task {} {tran} {program} aid={} commarea={}",
            self.task,
            input.aid,
            show(&commarea)
        ));
        self.input = Some(input);
        Some((program, commarea))
    }

    /// The EIB of a new task, without a terminal.
    fn start_eib(&mut self, transid: &[u8]) {
        self.eib = Eib([0; Eib::LEN]);
        let (date, time) = self.session.eib_date_time();
        self.eib.0[Eib::TIME..Eib::TIME + 4].copy_from_slice(&packed(time, 4));
        self.eib.0[Eib::DATE..Eib::DATE + 4].copy_from_slice(&packed(date, 4));
        put(&mut self.eib.0[Eib::TRNID..Eib::TRNID + 4], transid, b' ');
        self.eib.0[Eib::TASKN..Eib::TASKN + 4].copy_from_slice(&packed(self.task as u64, 4));
        put(&mut self.eib.0[Eib::TRMID..Eib::TRMID + 4], b"", b' ');
    }

    fn set_calen(&mut self, len: usize) {
        self.eib.0[Eib::CALEN..Eib::CALEN + 2].copy_from_slice(&(len as u16).to_be_bytes());
    }

    /// FUNCTION CURRENT-DATE at the session's time, as the cobc build gives
    /// it with `COB_CURRENT_DATE` set to that time: hundredths and the
    /// offset from UTC are zeros.
    pub fn current_date(&self) -> [u8; 21] {
        let (y, mo, d, h, mi, s) = self.session.now;
        let text = format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}00+0000");
        let mut out = [b'0'; 21];
        out.copy_from_slice(&text.as_bytes()[..21]);
        out
    }

    /// The session is over: no more programs will run.
    pub fn done(&self) -> bool {
        self.done
    }

    /// A condition the program did not handle (no RESP, no NOHANDLE, no
    /// HANDLE CONDITION): CICS abends the task.
    pub fn unhandled(&mut self, resp: i32) -> Result<(), Abend> {
        if resp == resp::NORMAL {
            return Ok(());
        }
        let why = format!("condition {} not handled", resp::name(resp));
        self.abcode = *resp::abcode(resp);
        self.ending = Some(Ending::Abend(why.clone()));
        Err(Abend(why))
    }

    /// Whether the task is abending: a LINK gives the abend of the program
    /// it ran.
    pub fn abending(&self) -> Option<Abend> {
        match &self.ending {
            Some(Ending::Abend(why)) => Some(Abend(why.clone())),
            _ => None,
        }
    }

    /// Whether an abend of the program running ends it alone: a program
    /// above it has an exit, or the task is a child's.
    pub fn exit_above(&self) -> bool {
        let above = self.levels.iter().rev();
        above
            .into_iter()
            .any(|l| l.abend_exit || l.parent.is_some())
    }

    /// The task abended outside the model (a program error).
    pub fn abended(&mut self, why: &str) {
        self.ending = Some(Ending::Abend(why.to_string()));
    }

    /// After an abend: whether HANDLE ABEND LABEL is in force. If so the
    /// exit is taken, and is no longer in force: the program goes on at
    /// its label.
    pub fn take_abend_exit(&mut self) -> bool {
        if !self.abend_exit || !matches!(self.ending, Some(Ending::Abend(_))) {
            return false;
        }
        if let Some(Ending::Abend(why)) = self.ending.take() {
            self.event(format!("abend exit: {why}"));
        }
        self.abend_exit = false;
        true
    }

    // ----------------------------------------------------------------------
    // program control
    // ----------------------------------------------------------------------

    /// RETURN, with or without TRANSID and COMMAREA. The program returns
    /// (GOBACK) after it; one that was LINKed to, to the program above. It has
    /// no RESP, so one that fails abends the task: with TRANSID, a session can
    /// make it fail (`fault`).
    pub fn return_(&mut self, transid: Option<&[u8]>, commarea: &[u8]) -> Result<(), Abend> {
        let resp = self.return_resp(transid, commarea, false);
        self.unhandled(resp)
    }

    /// RETURN TRANSID with RESP, or with IMMEDIATE: the program goes on if
    /// it is not NORMAL, which only a session makes it (`fault`).
    #[must_use]
    pub fn return_resp(&mut self, transid: Option<&[u8]>, commarea: &[u8], immediate: bool) -> i32 {
        let mut line = "RETURN".to_string();
        if let Some(t) = transid {
            let _ = write!(line, " transid={} commarea={}", show(t), show(commarea));
        }
        if immediate {
            line.push_str(" immediate");
        }
        if transid.is_some() {
            if let Some(resp) = self.fault("RETURN") {
                return self.answer(line, resp);
            }
        }
        self.eib.set_resp(resp::NORMAL, 0);
        self.event(line);
        if !self.levels.is_empty() {
            assert!(transid.is_none(), "RETURN TRANSID from a LINKed program");
            return resp::NORMAL;
        }
        self.ending = Some(Ending::Return {
            transid: transid.map(<[u8]>::to_vec),
            commarea: commarea.to_vec(),
            immediate,
        });
        resp::NORMAL
    }

    /// XCTL: NORMAL, and the program returns; or PGMIDERR, and it goes on.
    pub fn xctl(&mut self, program: &[u8], commarea: &[u8]) -> i32 {
        let name = text(program);
        assert!(self.levels.is_empty(), "XCTL from a LINKed program");
        let line = format!("XCTL program={name} commarea={}", show(commarea));
        self.ending = Some(if self.session.programs.contains(&name) {
            Ending::Xctl {
                program: name,
                commarea: commarea.to_vec(),
            }
        } else if self.session.elsewhere.contains(&name) {
            Ending::Left(name)
        } else {
            return self.answer(line, resp::PGMIDERR);
        });
        self.answer(line, resp::NORMAL)
    }

    /// ABEND ABCODE: the task ends.
    pub fn abend(&mut self, code: &[u8]) -> Abend {
        self.event(format!("ABEND abcode={}", show(code)));
        self.end_abended(code)
    }

    /// ABEND ABCODE CANCEL: no abend exit of any level gets it.
    pub fn abend_cancel(&mut self, code: &[u8]) -> Abend {
        self.event(format!("ABEND abcode={} cancel", show(code)));
        self.abend_exit = false;
        for level in &mut self.levels {
            level.abend_exit = false;
        }
        self.end_abended(code)
    }

    fn end_abended(&mut self, code: &[u8]) -> Abend {
        put(&mut self.abcode, code, b' ');
        let why = format!("ABEND {}", text(code));
        self.ending = Some(Ending::Abend(why.clone()));
        Abend(why)
    }

    /// The first half of LINK, up to the program's first statement: NORMAL,
    /// and the program runs at a new level (`level`), until `unlink`; or
    /// PGMIDERR; or the program abends there and then (`abending`), if the
    /// session says so.
    pub fn begin_link(&mut self, program: &[u8], commarea: &[u8]) -> i32 {
        let name = text(program);
        let line = format!("LINK program={name} commarea={}", show(commarea));
        if let Some(resp) = self.fault("LINK") {
            return self.answer(line, resp);
        }
        if !self.session.programs.contains(&name) {
            return self.answer(line, resp::PGMIDERR);
        }
        self.answer(line, resp::NORMAL);
        if let Some(code) = self.session.abends.get(&self.counts["LINK"]).cloned() {
            self.event(format!("{name} abended: {code}"));
            self.end_abended(code.as_bytes());
            return resp::NORMAL;
        }
        self.go_down(name, commarea.len(), None);
        self.set_calen(commarea.len());
        self.given_back = commarea.to_vec();
        resp::NORMAL
    }

    fn go_down(&mut self, program: String, passed: usize, parent: Option<Box<Parent>>) {
        self.levels.push(Level {
            program: std::mem::replace(&mut self.program, program),
            eib: self.eib.clone(),
            abend_exit: std::mem::take(&mut self.abend_exit),
            passed,
            sqlca: std::mem::take(&mut self.db.sqlca),
            channels: std::mem::take(&mut self.channels),
            parent,
        });
    }

    /// The program LINKed to is over, `commarea` as it left it: the one
    /// above goes on. So does the parent of a child task.
    pub fn unlink(&mut self, commarea: &[u8]) {
        let mut level = self.levels.pop().expect("a program that LINKed");
        if let Some(parent) = level.parent.take() {
            self.end_child(*parent, &mut level.channels);
        } else if self.abending().is_none() {
            let line = format!("{} returned commarea={}", self.program, show(commarea));
            self.event(line);
        }
        self.program = level.program;
        self.eib = level.eib;
        self.abend_exit = level.abend_exit;
        self.db.sqlca = level.sqlca;
        self.channels = level.channels;
    }

    /// LINK: the program runs on the commarea and gives it back. `Err`: it
    /// abended, and the program that LINKed abends with it, unless it has
    /// an exit (`take_abend_exit`).
    pub fn link(&mut self, program: &[u8], commarea: &mut [u8]) -> Result<i32, Abend> {
        let resp = self.begin_link(program, commarea);
        if let Some(abend) = self.abending() {
            return Err(abend);
        }
        if resp != resp::NORMAL {
            return Ok(resp);
        }
        self.run_program(commarea);
        let back = std::mem::take(&mut self.given_back);
        let n = back.len().min(commarea.len());
        commarea[..n].copy_from_slice(&back[..n]);
        self.unlink(commarea);
        match self.abending() {
            Some(abend) => Err(abend),
            None => Ok(resp::NORMAL),
        }
    }

    /// Run the program at the level just begun, as the port has it.
    fn run_program(&mut self, commarea: &mut [u8]) {
        let name = &self.program;
        let run = *self
            .programs
            .get(name)
            .unwrap_or_else(|| panic!("{name} is not in this build"));
        let ended = run(self, commarea);
        if let (Err(Abend(why)), None) = (&ended, &self.ending) {
            self.abended(why);
        }
    }

    // ----------------------------------------------------------------------
    // child tasks, channels and containers
    // ----------------------------------------------------------------------

    /// The first half of RUN TRANSID, up to the child's first statement: its
    /// token, and whether its program is to run now (`unlink` ends it). It is
    /// not if the command failed or the session has the child fail.
    pub fn begin_run(&mut self, transid: &[u8], channel: &[u8], child: &mut [u8]) -> (i32, bool) {
        let (tran, channel) = (text(transid), text(channel));
        let line = format!("RUN TRANSID transid={tran} channel={channel}");
        if let Some(resp) = self.fault("RUN") {
            return (self.answer(line, resp), false);
        }
        let Some(program) = self.session.transactions.get(&tran).cloned() else {
            return (self.answer(line, resp::TRANSIDERR), false);
        };
        let n = self.counts["RUN"];
        let how = self.session.children.get(&n).cloned();
        let ran = how.as_deref().is_none_or(|how| how == "LATE");
        let mut new = Child {
            token: name_(&format!("CHILD{n:011}")),
            ends: self.elapsed,
            channel: format!("REPLY{n:011}"),
            status: cvda::NORMAL,
            abcode: *b"    ",
            fetched: false,
        };
        put(child, &new.token, b' ');
        self.answer(line, resp::NORMAL);
        let given = self.channels.entry(channel.clone()).or_default().clone();
        if !ran {
            let how = how.unwrap_or_default();
            if how == "SECERROR" {
                new.status = cvda::SECERROR;
                new.channel.clear();
            } else {
                new.status = cvda::ABEND;
                new.abcode = name_(&how);
                self.channels.insert(new.channel.clone(), given);
            }
            self.event(format!("{program} did not run: {how}"));
            self.children.push(new);
            return (resp::NORMAL, false);
        }
        assert!(
            self.session.programs.contains(&program),
            "{tran} runs {program}, outside the session"
        );
        let elapsed = self.elapsed;
        self.children.push(new);
        let parent = Parent {
            task: self.task,
            abcode: std::mem::replace(&mut self.abcode, *b"    "),
            browses: std::mem::take(&mut self.browses),
            locks: std::mem::take(&mut self.locks),
            tokens: std::mem::take(&mut self.tokens),
            random: self.random,
            elapsed,
            children: std::mem::take(&mut self.children),
            files: self.recoverable_files(),
            channel: channel.clone(),
            late: if how.is_some() { LATE } else { 0 },
        };
        self.go_down(program.clone(), 0, Some(Box::new(parent)));
        self.channels.insert(channel, given);
        self.tasks += 1;
        self.task = self.tasks;
        self.start_eib(transid);
        self.given_back.clear();
        self.event(format!("task {} {tran} {program} started", self.task));
        (resp::NORMAL, true)
    }

    /// RUN TRANSID: the child's program runs, to its end.
    pub fn run_transid(&mut self, transid: &[u8], channel: &[u8], child: &mut [u8]) -> i32 {
        let (resp, runs) = self.begin_run(transid, channel, child);
        if runs {
            self.run_program(&mut []);
            self.given_back.clear();
            self.unlink(&[]);
        }
        resp
    }

    fn recoverable_files(&self) -> BTreeMap<String, Records> {
        let kept = self.committed.keys();
        kept.map(|name| (name.clone(), self.files[name].clone()))
            .collect()
    }

    /// A child task is over: its unit of work ends, and it leaves its parent
    /// its channel and how it ended.
    fn end_child(&mut self, parent: Parent, channels: &mut Channels) {
        let abended = match self.ending.take() {
            Some(Ending::Abend(why)) => Some(why),
            _ => None,
        };
        match &abended {
            Some(why) => self.event(format!("task {} abended: {why}", self.task)),
            None => self.event(format!("task {} ended", self.task)),
        }
        for (name, before) in &parent.files {
            if abended.is_some() {
                self.files.insert(name.clone(), before.clone());
                continue;
            }
            // What it changed is committed; what its parent had is not.
            let committed = self.committed.get_mut(name).expect("recoverable");
            let after = &self.files[name];
            for key in before.keys().filter(|key| !after.contains_key(*key)) {
                committed.remove(key);
            }
            for (key, record) in after {
                if before.get(key) != Some(record) {
                    committed.insert(key.clone(), record.clone());
                }
            }
        }
        let ends = self.elapsed + parent.late;
        let abcode = self.abcode;
        let reply = self.channels.remove(&parent.channel);
        self.task = parent.task;
        self.abcode = parent.abcode;
        self.browses = parent.browses;
        self.locks = parent.locks;
        self.tokens = parent.tokens;
        self.random = parent.random;
        self.elapsed = parent.elapsed;
        self.children = parent.children;
        let child = self.children.last_mut().expect("the child that ran");
        child.ends = ends;
        if abended.is_some() {
            child.status = cvda::ABEND;
            child.abcode = abcode;
        }
        channels.insert(child.channel.clone(), reply.unwrap_or_default());
    }

    /// FETCH ANY: a child that has ended and was not fetched, the first to
    /// end; without one, NOTFND (all were fetched), INVREQ (there never was
    /// one) or, with NOSUSPEND, NOTFINISHED. Without it the task waits.
    pub fn fetch_any(&mut self, nosuspend: bool) -> (i32, Option<Fetched>) {
        let line = "FETCH ANY".to_string();
        if let Some(resp) = self.fault("FETCH") {
            return (self.answer(line, resp), None);
        }
        if self.children.is_empty() {
            return (self.answer2(line, resp::INVREQ, 52), None);
        }
        let left = self.children.iter_mut().filter(|c| !c.fetched);
        let Some(child) = left.min_by_key(|c| c.ends) else {
            return (self.answer2(line, resp::NOTFND, 1), None);
        };
        if child.ends > self.elapsed {
            if nosuspend {
                return (self.answer2(line, resp::NOTFINISHED, 52), None);
            }
            self.elapsed = child.ends;
        }
        child.fetched = true;
        let fetched = Fetched {
            token: child.token,
            channel: name_(&child.channel),
            status: child.status,
            abcode: child.abcode,
        };
        let line = format!(
            "{line} child={} channel={} status={} abcode={}",
            text(&fetched.token),
            text(&fetched.channel),
            fetched.status,
            show(&fetched.abcode)
        );
        (self.answer(line, resp::NORMAL), Some(fetched))
    }

    /// PUT CONTAINER CHANNEL: the container, and the channel, are made if
    /// they are not there.
    pub fn put_container(&mut self, container: &[u8], channel: &[u8], from: &[u8]) -> i32 {
        let (container, channel) = (text(container), text(channel));
        let line = format!(
            "PUT CONTAINER container={container} channel={channel} from={}",
            show(from)
        );
        if let Some(resp) = self.fault("PUT") {
            return self.answer(line, resp);
        }
        let there = self.channels.entry(channel).or_default();
        there.insert(container, from.to_vec());
        self.answer(line, resp::NORMAL)
    }

    /// GET CONTAINER CHANNEL INTO, `into` as long as FLENGTH says: LENGERR
    /// if the container has more, and what `into` has past its end stays.
    /// `flength` becomes the container's length.
    pub fn get_container(
        &mut self,
        container: &[u8],
        channel: &[u8],
        into: &mut [u8],
        flength: &mut i32,
    ) -> i32 {
        let (container, channel) = (text(container), text(channel));
        let line = format!("GET CONTAINER container={container} channel={channel}");
        if let Some(resp) = self.fault("GET") {
            return self.answer(line, resp);
        }
        let Some(there) = self.channels.get(&channel) else {
            return self.answer2(line, resp::CHANNELERR, 2);
        };
        let Some(data) = there.get(&container) else {
            return self.answer2(line, resp::CONTAINERERR, 10);
        };
        *flength = data.len() as i32;
        let resp = Self::deliver(data, into);
        self.answer2(line, resp, if resp == resp::LENGERR { 11 } else { 0 })
    }

    /// INQUIRE ASSOCIATION of the task running: its session started it, at
    /// the terminal, for the region's default user.
    pub fn origin(&mut self) -> Origin {
        let origin = Origin {
            applid: name_(&self.session.applid),
            userid: *b"CICSUSER",
            facilname: name_(&text(TERMINAL)),
            networkid: *b"LOCALNET",
            faciltype: cvda::TERMINAL,
        };
        self.answer("INQUIRE ASSOCIATION".into(), resp::NORMAL);
        origin
    }

    /// INQUIRE PROGRAM: NORMAL if the program is in the region.
    pub fn inquire_program(&mut self, program: &[u8]) -> i32 {
        let name = text(program);
        let found = self.session.programs.contains(&name) || self.session.elsewhere.contains(&name);
        let resp = if found { resp::NORMAL } else { resp::PGMIDERR };
        self.answer(format!("INQUIRE program={name}"), resp)
    }

    /// The subprogram a session runs alone has returned, with its
    /// RETURN-CODE and the items it was CALLed with, end to end.
    ///
    /// One a program LINKed to leaves its commarea here, for `link`.
    pub fn returned(&mut self, program: &[u8], code: i32, items: &[u8]) {
        if !self.levels.is_empty() {
            self.given_back = items.to_vec();
            return;
        }
        if self.abending().is_some() {
            return;
        }
        self.event(format!(
            "{} returned {code} items={}",
            text(program),
            show(items)
        ));
    }

    /// HANDLE ABEND (`ABEND LABEL`, `ABEND CANCEL`), in force from here
    /// (`take_abend_exit`); HANDLE CONDITION, recorded: the translation of
    /// the original branches on the conditions it names.
    pub fn handle(&mut self, what: &str) {
        match what {
            "ABEND LABEL" => self.abend_exit = true,
            "ABEND CANCEL" => self.abend_exit = false,
            _ => {}
        }
        self.event(format!("HANDLE {what}"));
    }

    /// DISPLAY: the items' bytes, then a newline. A port's way to it; the
    /// original writes to its own stdout, and `main_with` to the port's.
    pub fn display(&mut self, items: &[&[u8]]) {
        self.displayed.extend(items.concat());
        self.displayed.push(b'\n');
    }

    /// SYNCPOINT, with or without ROLLBACK, for the Db2 tables, the IMS
    /// database, MQ's messages and the recoverable files.
    #[must_use = "without RESP the original abends on a condition: see `unhandled`"]
    pub fn syncpoint(&mut self, rollback: bool) -> i32 {
        let line = if rollback {
            "SYNCPOINT ROLLBACK"
        } else {
            "SYNCPOINT"
        };
        if let Some(resp) = self.fault("SYNCPOINT") {
            return self.answer(line.into(), resp);
        }
        if rollback {
            self.back_out();
        } else {
            self.commit();
        }
        self.event(line.into());
        self.eib.set_resp(resp::NORMAL, 0);
        resp::NORMAL
    }

    fn commit(&mut self) {
        self.db.commit();
        if let Some(dli) = &mut self.dli {
            dli.end(true);
        }
        self.mq.commit();
        for (name, records) in &mut self.committed {
            records.clone_from(&self.files[name]);
        }
        self.locks.clear();
    }

    fn back_out(&mut self) {
        self.db.rollback();
        self.others_back();
    }

    /// What is not Db2's.
    fn others_back(&mut self) {
        self.mq.back_out();
        if let Some(dli) = &mut self.dli {
            dli.end(false);
        }
        for (name, records) in &self.committed {
            self.files.insert(name.clone(), records.clone());
        }
        self.locks.clear();
    }

    /// RETRIEVE: what the task was begun with, and its length; the data goes
    /// into the area as far as that goes, and what is past a shorter one's end
    /// stays.
    pub fn retrieve(&mut self, into: &mut [u8]) -> (i32, usize) {
        let line = format!("RETRIEVE area={}", into.len());
        if let Some(resp) = self.fault("RETRIEVE") {
            return (self.answer(line, resp), 0);
        }
        let Some(data) = self.data.take().filter(|d| !d.is_empty()) else {
            return (self.answer(line, resp::ENDDATA), 0);
        };
        let line = format!("{line} length={}", data.len());
        let resp = Self::deliver(&data, into);
        (self.answer(line, resp), data.len())
    }

    /// The condition a session gives this command, the nth of its kind, if
    /// it does.
    fn fault(&mut self, command: &str) -> Option<i32> {
        let n = self.counts.entry(command.to_string()).or_default();
        *n += 1;
        let found = self.session.faults.get(&(command.to_string(), *n));
        found.copied()
    }

    /// FUNCTION RANDOM, with the seed of a new sequence or the next of the
    /// one before: in billionths, from 0 to 999,999,999. The original has
    /// it from here too (`ffi`), as a number of nine decimals.
    pub fn random(&mut self, seed: Option<i64>) -> i64 {
        self.random.next(seed)
    }

    /// DELAY, by the seconds it was given: a number in text, or a fullword.
    pub fn delay(&mut self, time: &[u8]) -> i32 {
        let resp = self.nothing("DELAY", time);
        if resp == resp::NORMAL {
            let digits = std::str::from_utf8(time).ok().and_then(|t| t.parse().ok());
            let fullword = || time.try_into().ok().map(i32::from_be_bytes);
            self.elapsed += i64::from(digits.or_else(fullword).unwrap_or(0));
        }
        resp
    }

    /// ENQ: the resource is free.
    pub fn enq(&mut self, resource: &[u8]) -> i32 {
        self.nothing("ENQ", resource)
    }

    pub fn deq(&mut self, resource: &[u8]) -> i32 {
        self.nothing("DEQ", resource)
    }

    fn nothing(&mut self, command: &str, on: &[u8]) -> i32 {
        let resp = self.fault(command).unwrap_or(resp::NORMAL);
        self.answer(format!("{command} {}", show(on)), resp)
    }

    // ----------------------------------------------------------------------
    // the terminal
    // ----------------------------------------------------------------------

    /// SEND MAP: the output area, as the program filled it.
    pub fn send_map(&mut self, map: &[u8], mapset: &[u8], from: &[u8], flags: &[&str]) -> i32 {
        let line = format!(
            "SEND MAP map={} mapset={} flags={} from={}",
            text(map),
            text(mapset),
            flags.join(","),
            show(from)
        );
        self.sent(line)
    }

    /// SEND CONTROL.
    pub fn send_control(&mut self, flags: &[&str]) -> i32 {
        let line = format!("SEND CONTROL flags={}", flags.join(","));
        self.sent(line)
    }

    fn sent(&mut self, line: String) -> i32 {
        let resp = self.fault("SEND").unwrap_or(resp::NORMAL);
        self.answer(line, resp)
    }

    /// INQUIRE TERMINAL UCTRANST: whether what is typed is translated to
    /// upper case (`cvda`), of the only terminal there is.
    pub fn uctranst(&mut self, terminal: &[u8], into: &mut i32) -> i32 {
        let line = format!("INQUIRE TERMINAL {} UCTRANST", text(terminal));
        if let Some(resp) = self.fault("INQUIRE") {
            return self.answer(line, resp);
        }
        if text(terminal) != text(TERMINAL) {
            return self.answer(line, resp::TERMIDERR);
        }
        *into = self.uctranst;
        self.answer(line, resp::NORMAL)
    }

    /// SET TERMINAL UCTRANST, for what is typed from now on.
    pub fn set_uctranst(&mut self, terminal: &[u8], to: i32) -> i32 {
        let line = format!("SET TERMINAL {} UCTRANST {to}", text(terminal));
        if let Some(resp) = self.fault("SET") {
            return self.answer(line, resp);
        }
        if text(terminal) != text(TERMINAL) {
            return self.answer(line, resp::TERMIDERR);
        }
        if !(cvda::UCTRAN..=cvda::TRANIDONLY).contains(&to) {
            return self.answer2(line, resp::INVREQ, 43);
        }
        self.uctranst = to;
        self.answer(line, resp::NORMAL)
    }

    /// BIF DEEDIT: the digits of `field`, right-justified, zeros before
    /// them; the last with a minus sign (`}`, `J` to `R`) if the field ends
    /// with `-` or `CR`. A last byte that is a digit with some sign, as
    /// EBCDIC has it (so every letter), stays as it is, and so does a field
    /// of one byte.
    pub fn deedit(&mut self, field: &mut [u8]) -> i32 {
        let line = format!("BIF DEEDIT field={}", show(field));
        if field.len() > 1 {
            let last = field[field.len() - 1];
            let minus = last == b'-' || field.ends_with(b"CR");
            let zoned = matches!(last, b'0'..=b'9' | b'A'..=b'Z' | b's'..=b'z' | b'{' | b'}' | b'~' | b'\\');
            let signed = zoned && !minus;
            let edited = field.len() - usize::from(signed);
            let mut kept: Vec<u8> = field[..edited]
                .iter()
                .copied()
                .filter(u8::is_ascii_digit)
                .collect();
            if signed {
                kept.push(last);
            } else if minus {
                match kept.last_mut() {
                    Some(b'0') => *kept.last_mut().unwrap() = b'}',
                    Some(digit) => *digit += b'J' - b'1',
                    None => kept.push(b'}'),
                }
            }
            field.fill(b'0');
            let from = field.len() - kept.len();
            field[from..].copy_from_slice(&kept);
        }
        self.answer(format!("{line} to={}", show(field)), resp::NORMAL)
    }

    /// SEND TEXT, or SEND of a raw data stream (`text` false).
    pub fn send_text(&mut self, from: &[u8], text_: bool, flags: &[&str]) -> i32 {
        let what = if text_ { "SEND TEXT" } else { "SEND" };
        let line = format!("{what} flags={} from={}", flags.join(","), show(from));
        self.sent(line)
    }

    /// RECEIVE MAP into the map's input area: each field typed gets its
    /// length (L), a null flag byte (F) and its text (I), left-justified
    /// and padded with spaces, or as its JUSTIFY or NUM says; a field not
    /// typed gets length 0 and nulls.
    /// No field typed, or a key that sends none (CLEAR, PA1 to PA3), is
    /// MAPFAIL, and the area is left as it was.
    pub fn receive_map(&mut self, map: &[u8], mapset: &[u8], into: &mut [u8]) -> i32 {
        let (map, mapset) = (text(map), text(mapset));
        let line = format!("RECEIVE MAP map={map} mapset={mapset}");
        if let Some(resp) = self.fault("RECEIVE") {
            return self.answer(line, resp);
        }
        let typed = self
            .input
            .as_ref()
            .filter(|i| i.aid != "CLEAR" && !i.aid.starts_with("PA"))
            .map(|i| i.fields.clone())
            .unwrap_or_default();
        let Some(layout) = self.session.maps.get(&map).cloned() else {
            return self.answer(format!("{line} (map not in the session)"), resp::INVREQ);
        };
        if typed.is_empty() {
            return self.answer(line, resp::MAPFAIL);
        }
        into.fill(0);
        for field in &layout.fields {
            let value = typed.iter().find(|(name, _)| *name == field.name);
            let (len, data): (usize, Vec<u8>) = match value {
                Some((_, v)) => {
                    let n = v.len().min(field.len);
                    let mut data = v[..n].to_vec();
                    if self.upper {
                        data.make_ascii_uppercase();
                    }
                    data.resize(field.len, if field.zeros { b'0' } else { b' ' });
                    if field.right {
                        data.rotate_right(field.len - n);
                    }
                    (n, data)
                }
                None => (0, vec![0; field.len]),
            };
            if field.i + field.len > into.len() {
                continue;
            }
            into[field.l..field.l + 2].copy_from_slice(&(len as u16).to_be_bytes());
            into[field.f] = 0;
            into[field.i..field.i + field.len].copy_from_slice(&data);
        }
        self.answer(line, resp::NORMAL)
    }

    // ----------------------------------------------------------------------
    // files
    // ----------------------------------------------------------------------

    fn file(&self, dataset: &[u8]) -> Option<String> {
        let name = text(dataset);
        assert!(
            !self.session.paths.contains_key(&name),
            "{name} is an alternate index path: only READ is in the model"
        );
        self.files.contains_key(&name).then_some(name)
    }

    fn deliver(record: &[u8], into: &mut [u8]) -> i32 {
        let n = record.len().min(into.len());
        into[..n].copy_from_slice(&record[..n]);
        if record.len() > into.len() {
            resp::LENGERR
        } else {
            resp::NORMAL
        }
    }

    /// READ by full key, for UPDATE or not; through a path, by its key.
    pub fn read(&mut self, dataset: &[u8], ridfld: &[u8], into: &mut [u8], update: bool) -> i32 {
        let line = format!(
            "READ dataset={} ridfld={}{}",
            text(dataset),
            show(ridfld),
            if update { " update" } else { "" }
        );
        if let Some(resp) = self.fault("READ") {
            return self.answer(line, resp);
        }
        if let Some(path) = self.session.paths.get(&text(dataset)).cloned() {
            assert!(!update, "READ UPDATE through a path is not in the model");
            let Some(base) = self.files.get(&path.base) else {
                return self.answer(line, resp::FILENOTFOUND);
            };
            let key = path.keyoff..path.keyoff + path.keylen;
            let mut found = base.values().filter(|r| r.get(key.clone()) == Some(ridfld));
            let resp = match (found.next(), found.next()) {
                (None, _) => resp::NOTFND,
                (Some(record), more) => match (Self::deliver(record, into), more) {
                    (resp::NORMAL, Some(_)) => resp::DUPKEY,
                    (resp, _) => resp,
                },
            };
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let resp = match self.files[&name].get(ridfld).cloned() {
            None => resp::NOTFND,
            Some(record) => {
                if update {
                    self.locks.insert((name, 0), ridfld.to_vec());
                }
                Self::deliver(&record, into)
            }
        };
        self.answer(line, resp)
    }

    /// READ UPDATE with TOKEN, which it sets: REWRITE and DELETE name the
    /// record by it.
    pub fn read_token(
        &mut self,
        dataset: &[u8],
        ridfld: &[u8],
        into: &mut [u8],
        token: &mut [u8],
    ) -> i32 {
        let resp = self.read(dataset, ridfld, into, true);
        if let Some(key) = self.locks.remove(&(text(dataset), 0)) {
            self.tokens += 1;
            token.copy_from_slice(&self.tokens.to_be_bytes());
            self.locks.insert((text(dataset), self.tokens), key);
        }
        resp
    }

    /// WRITE a new record with key RIDFLD: DUPREC if it is there.
    pub fn write(&mut self, dataset: &[u8], ridfld: &[u8], from: &[u8]) -> i32 {
        let line = format!(
            "WRITE dataset={} ridfld={} from={}",
            text(dataset),
            show(ridfld),
            show(from)
        );
        if let Some(resp) = self.fault("WRITE") {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let records = self.files.get_mut(&name).unwrap();
        let resp = if records.contains_key(ridfld) {
            resp::DUPREC
        } else {
            records.insert(ridfld.to_vec(), from.to_vec());
            resp::NORMAL
        };
        self.answer(line, resp)
    }

    /// REWRITE the record read for UPDATE: INVREQ if none was.
    pub fn rewrite(&mut self, dataset: &[u8], from: &[u8]) -> i32 {
        let line = format!("REWRITE dataset={} from={}", text(dataset), show(from));
        if let Some(resp) = self.fault("REWRITE") {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let resp = match self.locks.remove(&(name.clone(), 0)) {
            None => resp::INVREQ,
            Some(key) => {
                self.files
                    .get_mut(&name)
                    .unwrap()
                    .insert(key, from.to_vec());
                resp::NORMAL
            }
        };
        self.answer(line, resp)
    }

    /// DELETE the record read for UPDATE, or the one with key RIDFLD.
    pub fn delete(&mut self, dataset: &[u8], ridfld: Option<&[u8]>) -> i32 {
        self.delete_record(dataset, ridfld, 0)
    }

    /// DELETE the record read for UPDATE with this TOKEN.
    pub fn delete_token(&mut self, dataset: &[u8], token: &[u8]) -> i32 {
        let token = u32::from_be_bytes(token.try_into().expect("a fullword"));
        self.delete_record(dataset, None, token)
    }

    fn delete_record(&mut self, dataset: &[u8], ridfld: Option<&[u8]>, token: u32) -> i32 {
        let mut line = format!("DELETE dataset={}", text(dataset));
        if let Some(k) = ridfld {
            let _ = write!(line, " ridfld={}", show(k));
        }
        if let Some(resp) = self.fault("DELETE") {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let key = match ridfld {
            Some(k) => Some(k.to_vec()),
            None => self.locks.remove(&(name.clone(), token)),
        };
        let resp = match key {
            None => resp::INVREQ,
            Some(k) => match self.files.get_mut(&name).unwrap().remove(&k) {
                Some(_) => resp::NORMAL,
                None => resp::NOTFND,
            },
        };
        self.answer(line, resp)
    }

    /// STARTBR at the first record whose key is at least RIDFLD (GTEQ, the
    /// default) or equal to it. RIDFLD of all X'FF' positions past the
    /// end, where READPREV reads the last record.
    pub fn startbr(&mut self, dataset: &[u8], ridfld: &[u8], equal: bool) -> i32 {
        let line = format!(
            "STARTBR dataset={} ridfld={}{}",
            text(dataset),
            show(ridfld),
            if equal { " equal" } else { "" }
        );
        if let Some(resp) = self.fault("STARTBR") {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let high = ridfld.iter().all(|&b| b == 0xFF);
        let at = self.files[&name]
            .range(ridfld.to_vec()..)
            .next()
            .map(|(k, _)| k.clone());
        let resp = match &at {
            _ if high => resp::NORMAL,
            None => resp::NOTFND,
            Some(k) if equal && k.as_slice() != ridfld => resp::NOTFND,
            Some(_) => resp::NORMAL,
        };
        if resp == resp::NORMAL {
            let browse = Browse {
                asked: Some(ridfld.to_vec()),
                at,
                last: None,
            };
            self.browses.insert(name, browse);
        }
        self.answer(line, resp)
    }

    /// READNEXT: the record after the last one returned (after STARTBR,
    /// the one it positioned at). After READPREV it returns the same
    /// record again, as VSAM does on a change of direction. A RIDFLD
    /// changed since the last record skips forward to it.
    pub fn readnext(&mut self, dataset: &[u8], into: &mut [u8], ridfld: &mut [u8]) -> i32 {
        self.browse_read(dataset, into, ridfld, true)
    }

    /// READPREV: the record before the last one returned. Straight after
    /// STARTBR it returns the record STARTBR positioned at if its key is
    /// the one asked for (the last record after a RIDFLD of all X'FF'),
    /// and NOTFND otherwise. After READNEXT it returns the same record
    /// again.
    pub fn readprev(&mut self, dataset: &[u8], into: &mut [u8], ridfld: &mut [u8]) -> i32 {
        self.browse_read(dataset, into, ridfld, false)
    }

    fn browse_read(
        &mut self,
        dataset: &[u8],
        into: &mut [u8],
        ridfld: &mut [u8],
        next: bool,
    ) -> i32 {
        let what = if next { "READNEXT" } else { "READPREV" };
        let mut line = format!("{what} dataset={} ridfld={}", text(dataset), show(ridfld));
        if let Some(resp) = self.fault(what) {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let Some(mut browse) = self.browses.get(&name).cloned() else {
            return self.answer(line, resp::INVREQ);
        };
        let records = &self.files[&name];
        if next {
            if let Some((last, _)) = &browse.last {
                if ridfld != last.as_slice() {
                    browse.asked = Some(ridfld.to_vec());
                    browse.at = records
                        .range(ridfld.to_vec()..)
                        .next()
                        .map(|(k, _)| k.clone());
                    browse.last = None;
                }
            }
        }
        let found: Option<Vec<u8>> = match (&browse.asked, &browse.last) {
            (Some(asked), None) => {
                if next {
                    browse.at.clone()
                } else if asked.iter().all(|&b| b == 0xFF) {
                    records.keys().next_back().cloned()
                } else {
                    browse.at.clone().filter(|k| k == asked)
                }
            }
            (_, Some((last, was_next))) => {
                if *was_next != next && records.contains_key(last) {
                    Some(last.clone())
                } else if next {
                    let mut after = records.range(last.clone()..);
                    after.find(|(k, _)| *k != last).map(|(k, _)| k.clone())
                } else {
                    records
                        .range(..last.clone())
                        .next_back()
                        .map(|(k, _)| k.clone())
                }
            }
            (None, None) => None,
        };
        let resp = match found {
            None if browse.last.is_none() && !next => resp::NOTFND,
            None => resp::ENDFILE,
            Some(key) => {
                let record = records[&key].clone();
                let n = key.len().min(ridfld.len());
                ridfld[..n].copy_from_slice(&key[..n]);
                let _ = write!(line, " key={}", show(&key));
                browse.asked = None;
                browse.last = Some((key, next));
                Self::deliver(&record, into)
            }
        };
        self.browses.insert(name, browse);
        self.answer(line, resp)
    }

    pub fn endbr(&mut self, dataset: &[u8]) -> i32 {
        let line = format!("ENDBR dataset={}", text(dataset));
        if let Some(resp) = self.fault("ENDBR") {
            return self.answer(line, resp);
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let resp = match self.browses.remove(&name) {
            Some(_) => resp::NORMAL,
            None => resp::INVREQ,
        };
        self.answer(line, resp)
    }

    // ----------------------------------------------------------------------
    // the rest
    // ----------------------------------------------------------------------

    /// CALL 'CEEDAYS' (`le`): the Lilian date and the feedback code, both
    /// as the caller's storage gets them.
    pub fn ceedays(&mut self, date: &[u8], picture: &[u8]) -> ([u8; 4], [u8; 12]) {
        let (lilian, code) = match le::ceedays(date, picture) {
            Ok(day) => (day, le::Feedback::Ok),
            Err(code) => (0, code),
        };
        self.event(format!(
            "CALL CEEDAYS date={} picture={} lilian={lilian} message={}",
            show(date),
            show(picture),
            code.message()
        ));
        (lilian.to_be_bytes(), code.token())
    }

    /// CALL 'CEELOCT': the session's time, as the caller's storage gets it.
    pub fn ceeloct(&mut self) -> le::Local {
        self.event("CALL CEELOCT".into());
        le::ceeloct(self.session.now)
    }

    /// EXEC SQL: `text` with a `?` for each host variable of `hosts`; the
    /// row a SELECT or a FETCH gives goes `into` those named. OPEN names its
    /// cursor's query: `OPEN C FOR SELECT ...`. The SQLCODE; the rest is in
    /// `sqlca()`.
    pub fn sql(&mut self, text: &str, hosts: &[Host], into: &mut [Into]) -> i32 {
        assert!(
            self.levels.iter().all(|l| l.parent.is_none()),
            "SQL in a child task is not in the model"
        );
        let line = self.db.execute(text, hosts, into);
        self.event(line);
        if self.db.sqlca.code() == -911 {
            // Db2 rolled back, and its attachment to CICS has CICS do so
            // (DROLLBACK(YES), the default).
            self.others_back();
        }
        self.db.sqlca.code()
    }

    /// The program's SQLCA, as its last EXEC SQL left it.
    pub fn sqlca(&self) -> &cobol_sql::Sqlca {
        &self.db.sqlca
    }

    /// CALL 'DSNTIAC', which writes the message of a SQLCODE in lines of
    /// `lrecl` bytes into an `area` that long: its return code. The length of
    /// a line is a fullword, 72 to 240; with any other the code is 8. With an
    /// area of less than 240 bytes it is 12. Nothing is written then. What it
    /// writes otherwise is `dsntiac_text`.
    pub fn dsntiac(&mut self, lrecl: [u8; 4], area: i64) -> i32 {
        let length = i32::from_be_bytes(lrecl);
        let code = match length {
            72..=240 if area >= 240 => 0,
            72..=240 => 12,
            _ => 8,
        };
        self.event(format!("CALL DSNTIAC lrecl={length} code={code}"));
        code
    }

    /// The message DSNTIAC writes, as far as it is modelled: a blank, as in
    /// every line, its number, the SQLCODE and what kind it is. The text of each code, the lines after it
    /// and the other fields of the SQLCA are not in the model.
    pub fn dsntiac_text(&self) -> Vec<u8> {
        let code = self.db.sqlca.code();
        let (number, kind) = match code {
            0 => ("DSNT400I", "SUCCESSFUL EXECUTION"),
            100 => ("DSNT404I", "NOT FOUND:"),
            1.. => ("DSNT404I", "WARNING:"),
            _ => ("DSNT408I", "ERROR:"),
        };
        format!(" {number} SQLCODE = {code:03}, {kind}").into_bytes()
    }

    /// WRITEQ TD: recorded.
    pub fn writeq_td(&mut self, queue: &[u8], from: &[u8]) -> i32 {
        let line = format!("WRITEQ TD queue={} from={}", text(queue), show(from));
        self.answer(line, resp::NORMAL)
    }

    /// ASSIGN APPLID, SYSID, PROGRAM (the one running) or ABCODE (blanks if
    /// the task has not abended).
    pub fn assign(&mut self, what: &str, into: &mut [u8]) -> i32 {
        let value = match what {
            "APPLID" => self.session.applid.clone(),
            "PROGRAM" => self.program.clone(),
            "ABCODE" => String::from_utf8_lossy(&self.abcode).into_owned(),
            "SYSID" => self.session.sysid.clone(),
            other => panic!("ASSIGN {other} is not in the model"),
        };
        put(into, value.as_bytes(), b' ');
        self.answer(format!("ASSIGN {what}"), resp::NORMAL)
    }

    /// ASKTIME ABSTIME: milliseconds since 1900-01-01, packed.
    pub fn asktime(&mut self, abstime: &mut [u8]) -> i32 {
        let value = packed(self.session.abstime(), abstime.len());
        abstime.copy_from_slice(&value);
        self.asked += 1;
        self.answer("ASKTIME".into(), resp::NORMAL)
    }

    /// FORMATTIME MMDDYY of the session's time, with DATESEP.
    pub fn formattime_mmddyy(&mut self, into: &mut [u8], sep: Option<u8>) -> i32 {
        let (y, mo, d, ..) = self.session.now;
        let sep = sep.map_or(String::new(), |c| (c as char).to_string());
        let value = format!("{mo:02}{sep}{d:02}{sep}{:02}", y % 100);
        put(into, value.as_bytes(), b' ');
        self.answer("FORMATTIME".into(), resp::NORMAL)
    }

    /// FORMATTIME MMDDYYYY (with DATESEP) and TIME (with TIMESEP).
    pub fn formattime_mmddyyyy(
        &mut self,
        date: Option<(&mut [u8], Option<u8>)>,
        time: Option<(&mut [u8], Option<u8>)>,
    ) -> i32 {
        let (y, mo, d, ..) = self.session.now;
        if let Some((into, sep)) = date {
            let sep = sep.map_or(String::new(), |c| (c as char).to_string());
            let value = format!("{mo:02}{sep}{d:02}{sep}{y:04}");
            put(into, value.as_bytes(), b' ');
        }
        self.formattime(None, time)
    }

    /// FORMATTIME DDMMYYYY (with DATESEP) and TIME (with TIMESEP).
    pub fn formattime_ddmmyyyy(
        &mut self,
        date: Option<(&mut [u8], Option<u8>)>,
        time: Option<(&mut [u8], Option<u8>)>,
    ) -> i32 {
        let (y, mo, d, ..) = self.session.now;
        if let Some((into, sep)) = date {
            let sep = sep.map_or(String::new(), |c| (c as char).to_string());
            let value = format!("{d:02}{sep}{mo:02}{sep}{y:04}");
            put(into, value.as_bytes(), b' ');
        }
        self.formattime(None, time)
    }

    /// FORMATTIME YYDDD or YYMMDD, TIME and MILLISECONDS (a fullword), without
    /// separators. The session's clock stands still but for the milliseconds:
    /// they are the ASKTIMEs of the region so far, so that two records with the
    /// time as their key are two.
    pub fn formattime_yy(
        &mut self,
        date: (&str, &mut [u8]),
        time: Option<&mut [u8]>,
        milliseconds: Option<&mut [u8]>,
    ) -> i32 {
        let (y, mo, d, ..) = self.session.now;
        let value = match date.0 {
            "YYDDD" => format!("{:05}", self.session.eib_date_time().0 % 100_000),
            "YYMMDD" => format!("{:02}{mo:02}{d:02}", y % 100),
            other => panic!("FORMATTIME {other} is not in the model"),
        };
        put(date.1, value.as_bytes(), b' ');
        if let Some(into) = milliseconds {
            let value = (self.asked % 1000) as u32;
            into.copy_from_slice(&value.to_be_bytes());
        }
        self.formattime(None, time.map(|into| (into, None)))
    }

    /// FORMATTIME of the session's time: YYYYMMDD (with DATESEP) and TIME
    /// (hhmmss, with TIMESEP).
    pub fn formattime(
        &mut self,
        yyyymmdd: Option<(&mut [u8], Option<u8>)>,
        time: Option<(&mut [u8], Option<u8>)>,
    ) -> i32 {
        let (y, mo, d, h, mi, s) = self.session.now;
        if let Some((into, sep)) = yyyymmdd {
            let value = match sep {
                Some(c) => format!("{y:04}{}{mo:02}{}{d:02}", c as char, c as char),
                None => format!("{y:04}{mo:02}{d:02}"),
            };
            put(into, value.as_bytes(), b' ');
        }
        if let Some((into, sep)) = time {
            let value = match sep {
                Some(c) => format!("{h:02}{}{mi:02}{}{s:02}", c as char, c as char),
                None => format!("{h:02}{mi:02}{s:02}"),
            };
            put(into, value.as_bytes(), b' ');
        }
        self.answer("FORMATTIME".into(), resp::NORMAL)
    }
}

/// A program the session can run: a port's entry point.
pub type Program = fn(&mut Cics, &[u8]) -> Result<(), Abend>;

/// Run a session with Rust programs; `find` gives the program for a name.
/// Returns the log and the data sets afterwards.
pub fn run(session: Session, find: &dyn Fn(&str) -> Option<Program>) -> Cics {
    let mut cics = Cics::new(session);
    let programs = cics.session.programs.iter();
    cics.programs = programs
        .filter_map(|name| Some((name.clone(), find(name)?)))
        .collect();
    while let Some((name, commarea)) = cics.next_program() {
        match find(&name) {
            Some(program) => {
                if let Err(Abend(why)) = program(&mut cics, &commarea) {
                    if cics.ending.is_none() {
                        cics.abended(&why);
                    }
                }
            }
            None => cics.abended(&format!("program {name} is not in this build")),
        }
    }
    cics
}

/// The session in the working directory (`SESSION`, and the images it
/// names).
pub fn read_session() -> Result<Session, String> {
    let text = std::fs::read_to_string("SESSION").map_err(|e| format!("SESSION: {e}"))?;
    Session::parse(&text, &|file| {
        std::fs::read(file).map_err(|e| format!("{file}: {e}"))
    })
}

/// Write what the session did to the working directory: the log to
/// `EVENTS`, each data set to `<NAME>.OUT`; what it DISPLAYed to stdout.
pub fn write_outcome(cics: &Cics) -> std::io::Result<()> {
    let mut events = cics.log.join("\n");
    events.push('\n');
    std::fs::write("EVENTS", events)?;
    std::io::Write::write_all(&mut std::io::stdout(), &cics.displayed)?;
    for (name, image) in cics.datasets() {
        std::fs::write(format!("{name}.OUT"), image)?;
    }
    Ok(())
}

/// A port's `main`: run the session in the working directory with these
/// programs, as the cobc build of the originals does. The exit code is 0,
/// or 70 if the session cannot be read or written.
pub fn main_with(programs: &[(&str, Program)]) -> i32 {
    let session = match read_session() {
        Ok(s) => s,
        Err(why) => {
            eprintln!("{why}");
            return 70;
        }
    };
    let find = |name: &str| programs.iter().find(|(n, _)| *n == name).map(|(_, p)| *p);
    let cics = run(session, &find);
    match write_outcome(&cics) {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("{why}");
            70
        }
    }
}

#[cfg(test)]
mod tests;
