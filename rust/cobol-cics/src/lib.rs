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
//! - HANDLE ABEND LABEL: an abend (a condition not handled, ABEND) goes to
//!   the label once, not to the end of the task; a program check does not;
//! - EXEC SQL runs on a model of Db2 (`cobol_sql`), whose tables are the
//!   session's;
//! - a commarea is followed by low-values: what a program finds past
//!   EIBCALEN is not defined in CICS;
//! - CEEDAYS, the one Language Environment service, is in [`le`];
//! - a subprogram keeps its storage from one CALL to the next in a task,
//!   and starts the next task with fresh storage; a session can start one
//!   alone, on the bytes of its commarea (`returned`);
//! - no recovery of files: SYNCPOINT ROLLBACK and abends back out what was
//!   done to Db2 tables, and nothing done to files.
//!
//! Everything a program asks of CICS is a line of the session's log, with
//! the response; the log and the files afterwards are what a run is
//! compared on.

use std::collections::BTreeMap;
use std::fmt::Write as _;

pub mod ffi;
pub mod le;
pub mod session;

pub use cobol_sql::{Host, Into, Sqlca};
pub use session::{Dataset, Input, Map, MapField, Path, Session};

/// RESP values (IBM's DFHRESP).
pub mod resp {
    pub const NORMAL: i32 = 0;
    pub const FILENOTFOUND: i32 = 12;
    pub const NOTFND: i32 = 13;
    pub const DUPREC: i32 = 14;
    pub const DUPKEY: i32 = 15;
    pub const INVREQ: i32 = 16;
    pub const ENDFILE: i32 = 20;
    pub const LENGERR: i32 = 22;
    pub const PGMIDERR: i32 = 27;
    pub const MAPFAIL: i32 = 36;

    /// The condition's name, for the log.
    pub fn name(resp: i32) -> String {
        match resp {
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
    files: BTreeMap<String, BTreeMap<Vec<u8>, Vec<u8>>>,
    task: usize,
    next_input: usize,
    input: Option<Input>,
    ending: Option<Ending>,
    pending: Option<(Vec<u8>, Vec<u8>)>,
    browses: BTreeMap<String, Browse>,
    locks: BTreeMap<String, Vec<u8>>,
    /// The region's Db2 tables (`cobol_sql`). A unit of work ends with the
    /// task that began it: RETURN commits, an abend rolls back.
    db: cobol_sql::Db,
    /// HANDLE ABEND LABEL is in force in the program running.
    abend_exit: bool,
    /// XCTLs in the task so far.
    xctls: usize,
    done: bool,
}

/// A task that XCTLs this often is taken to be in a loop (a program that
/// goes to itself): the session ends, as an operator would purge the task.
const MAX_XCTLS: usize = 100;

impl Cics {
    pub fn new(session: Session) -> Cics {
        let files = session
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
        let db = session.database().expect("Session::parse has read it");
        Cics {
            db,
            session,
            log: Vec::new(),
            displayed: Vec::new(),
            eib: Eib([0; Eib::LEN]),
            files,
            task: 0,
            next_input: 0,
            input: None,
            ending: None,
            pending: None,
            browses: BTreeMap::new(),
            locks: BTreeMap::new(),
            abend_exit: false,
            xctls: 0,
            done: false,
        }
    }

    /// The files as they stand, each data set's records in key order, and
    /// the Db2 tables, each one's rows in key order.
    pub fn datasets(&self) -> Vec<(String, Vec<u8>)> {
        let files = self
            .files
            .iter()
            .map(|(name, records)| (name.clone(), records.values().flatten().copied().collect()));
        let tables = self.db.tables();
        let tables = tables.filter_map(|t| Some((t.short().to_string(), t.image()?)));
        files.chain(tables).collect()
    }

    fn event(&mut self, line: String) {
        self.log.push(line);
    }

    fn answer(&mut self, mut line: String, resp: i32) -> i32 {
        let _ = write!(line, " resp={}", resp::name(resp));
        self.event(line);
        self.eib.set_resp(resp, 0);
        resp
    }

    /// The next program to run, and the commarea it gets; None when the
    /// session is over. The program that ran before has returned.
    pub fn next_program(&mut self) -> Option<(String, Vec<u8>)> {
        if self.done {
            return None;
        }
        self.abend_exit = false;
        self.db.start();
        match &self.ending {
            Some(Ending::Xctl { .. }) => {}
            Some(Ending::Abend(_)) => self.db.rollback(),
            _ => self.db.commit(),
        }
        match self.ending.take() {
            Some(Ending::Xctl { program, commarea }) => {
                self.xctls += 1;
                if self.xctls > MAX_XCTLS {
                    self.event(format!("task {} purged: {MAX_XCTLS} XCTLs", self.task));
                    self.done = true;
                    return None;
                }
                self.set_calen(commarea.len());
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
            Some(Ending::Return { transid, commarea }) => {
                self.pending = transid.map(|t| (t, commarea));
            }
            None if self.task > 0 => {
                // GOBACK without RETURN ends the task as RETURN does.
                self.event("GOBACK".into());
                self.pending = None;
            }
            None => {}
        }
        let Some(input) = self.session.inputs.get(self.next_input).cloned() else {
            self.event("end of input".into());
            self.done = true;
            return None;
        };
        self.next_input += 1;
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
        self.task += 1;
        self.xctls = 0;
        self.browses.clear();
        self.locks.clear();
        self.eib = Eib([0; Eib::LEN]);
        let (date, time) = self.session.eib_date_time();
        self.eib.0[Eib::TIME..Eib::TIME + 4].copy_from_slice(&packed(time, 4));
        self.eib.0[Eib::DATE..Eib::DATE + 4].copy_from_slice(&packed(date, 4));
        put(&mut self.eib.0[Eib::TRNID..Eib::TRNID + 4], &transid, b' ');
        self.eib.0[Eib::TASKN..Eib::TASKN + 4].copy_from_slice(&packed(self.task as u64, 4));
        put(&mut self.eib.0[Eib::TRMID..Eib::TRMID + 4], b"T001", b' ');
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
        self.ending = Some(Ending::Abend(why.clone()));
        Err(Abend(why))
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
    /// (GOBACK) after it.
    pub fn return_(&mut self, transid: Option<&[u8]>, commarea: &[u8]) {
        let mut line = "RETURN".to_string();
        if let Some(t) = transid {
            let _ = write!(line, " transid={} commarea={}", show(t), show(commarea));
        }
        self.event(line);
        self.ending = Some(Ending::Return {
            transid: transid.map(<[u8]>::to_vec),
            commarea: commarea.to_vec(),
        });
    }

    /// XCTL: NORMAL, and the program returns; or PGMIDERR, and it goes on.
    pub fn xctl(&mut self, program: &[u8], commarea: &[u8]) -> i32 {
        let name = text(program);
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
        let why = format!("ABEND {}", text(code));
        self.ending = Some(Ending::Abend(why.clone()));
        Abend(why)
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
    pub fn returned(&mut self, program: &[u8], code: i32, items: &[u8]) {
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

    /// SYNCPOINT, with or without ROLLBACK, for the Db2 tables.
    pub fn syncpoint(&mut self, rollback: bool) {
        if rollback {
            self.db.rollback();
        } else {
            self.db.commit();
        }
        self.event(
            if rollback {
                "SYNCPOINT ROLLBACK"
            } else {
                "SYNCPOINT"
            }
            .into(),
        );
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
        self.answer(line, resp::NORMAL)
    }

    /// SEND TEXT, or SEND of a raw data stream (`text` false).
    pub fn send_text(&mut self, from: &[u8], text_: bool, flags: &[&str]) -> i32 {
        let what = if text_ { "SEND TEXT" } else { "SEND" };
        let line = format!("{what} flags={} from={}", flags.join(","), show(from));
        self.answer(line, resp::NORMAL)
    }

    /// RECEIVE MAP into the map's input area: each field typed gets its
    /// length (L), a null flag byte (F) and its text, left-justified and
    /// padded with spaces (I); a field not typed gets length 0 and nulls.
    /// No field typed, or a key that sends none (CLEAR, PA1 to PA3), is
    /// MAPFAIL, and the area is left as it was.
    pub fn receive_map(&mut self, map: &[u8], mapset: &[u8], into: &mut [u8]) -> i32 {
        let (map, mapset) = (text(map), text(mapset));
        let line = format!("RECEIVE MAP map={map} mapset={mapset}");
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
                    data.resize(field.len, b' ');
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
                    self.locks.insert(name, ridfld.to_vec());
                }
                Self::deliver(&record, into)
            }
        };
        self.answer(line, resp)
    }

    /// WRITE a new record with key RIDFLD: DUPREC if it is there.
    pub fn write(&mut self, dataset: &[u8], ridfld: &[u8], from: &[u8]) -> i32 {
        let line = format!(
            "WRITE dataset={} ridfld={} from={}",
            text(dataset),
            show(ridfld),
            show(from)
        );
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
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let resp = match self.locks.remove(&name) {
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
        let mut line = format!("DELETE dataset={}", text(dataset));
        if let Some(k) = ridfld {
            let _ = write!(line, " ridfld={}", show(k));
        }
        let Some(name) = self.file(dataset) else {
            return self.answer(line, resp::FILENOTFOUND);
        };
        let key = match ridfld {
            Some(k) => Some(k.to_vec()),
            None => self.locks.remove(&name),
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

    /// EXEC SQL: `text` with a `?` for each host variable of `hosts`; the
    /// row a SELECT or a FETCH gives goes `into` those named. OPEN names its
    /// cursor's query: `OPEN C FOR SELECT ...`. The SQLCODE; the rest is in
    /// `sqlca()`.
    pub fn sql(&mut self, text: &str, hosts: &[Host], into: &mut [Into]) -> i32 {
        let line = self.db.execute(text, hosts, into);
        self.event(line);
        self.db.sqlca.code()
    }

    /// The program's SQLCA, as its last EXEC SQL left it.
    pub fn sqlca(&self) -> &cobol_sql::Sqlca {
        &self.db.sqlca
    }

    /// CALL 'DSNTIAC', which writes the message of a SQLCODE in lines of
    /// `lrecl` bytes: its return code. The length is a fullword, 72 to 240;
    /// with any other it is 8 and nothing is written. The messages
    /// themselves are not modelled.
    pub fn dsntiac(&mut self, lrecl: [u8; 4]) -> i32 {
        let length = i32::from_be_bytes(lrecl);
        assert!(
            !(72..=240).contains(&length),
            "DSNTIAC with a valid length ({length}): its messages are not in the model"
        );
        self.event(format!("CALL DSNTIAC lrecl={length} code=8"));
        8
    }

    /// WRITEQ TD: recorded.
    pub fn writeq_td(&mut self, queue: &[u8], from: &[u8]) -> i32 {
        let line = format!("WRITEQ TD queue={} from={}", text(queue), show(from));
        self.answer(line, resp::NORMAL)
    }

    /// ASSIGN APPLID or SYSID.
    pub fn assign(&mut self, what: &str, into: &mut [u8]) -> i32 {
        let value = match what {
            "APPLID" => self.session.applid.clone(),
            _ => self.session.sysid.clone(),
        };
        put(into, value.as_bytes(), b' ');
        self.answer(format!("ASSIGN {what}"), resp::NORMAL)
    }

    /// ASKTIME ABSTIME: milliseconds since 1900-01-01, packed.
    pub fn asktime(&mut self, abstime: &mut [u8]) -> i32 {
        let value = packed(self.session.abstime(), abstime.len());
        abstime.copy_from_slice(&value);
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
