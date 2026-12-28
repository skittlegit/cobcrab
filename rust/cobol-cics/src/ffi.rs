//! The model, for the cobc build of the original program.
//!
//! `cobcrab.cics` translates each `EXEC CICS` into
//! `CALL 'CICSCALL' USING DFHEIBLK BY CONTENT '<id>' <arguments>` and
//! writes what each id's options are to `CICS.TAB`, a line per command,
//! tab-separated: the id, the command, then each option as
//!
//! - `NAME`: a flag (`ERASE`, `UPDATE`, `RESP` is not one: see below);
//! - `NAME=@n`: a data item, argument `n`, its length (`LENGTH OF`) in
//!   argument `n + 1`;
//! - `NAME=#n`: a number, argument `n` (a `LENGTH OF`, as cobc passes it:
//!   a native 32-bit integer);
//! - `NAME='text'`: a literal.
//!
//! `RESP=@n` and `RESP2=@n` name fullwords the response goes to.
//! After an abend the program has an exit for (HANDLE ABEND LABEL),
//! `CICSCALL` returns 1 and the translation goes to the label; if only a
//! program above it (LINK) has one, 2, and the program returns.
//!
//! LINK returns 3 if the program is there, and RUN if the child is to run:
//! the translation then CALLs
//! `CICSLINK`, a generated program, which asks `CICSDOWN` what to run,
//! CALLs it and tells `CICSUP`, whose result is as `CICSCALL`'s.
//!
//! `HANDLED=A,B` lists the conditions a HANDLE CONDITION before the command
//! branches on (the translation branches; the model only does not abend).
//!
//! Each `EXEC SQL` is a `CALL 'SQLCALL' USING SQLCA BY CONTENT '<id>' BY
//! REFERENCE <host variables>` (`cobcrab.sql`), its lines in `SQL.TAB`. A
//! batch program's run on tables of its own; an online one's on the
//! session's.
//!
//! `cob_intr_random` is here in place of libcob's: FUNCTION RANDOM draws from
//! the sequence the port draws from (`Cics::random`). `cob_move` is here too:
//! it is libcob's, but for a floating-point item moved to a fixed-point one,
//! which IBM's compiler rounds and libcob cuts (`Decimal::from_float`).
//!
//! A generated main program (`CICSMAIN`) calls `CICSNEXT` for the program
//! to run, calls it, CANCELs it (so the next call gets fresh storage, as
//! CICS gives each task), and asks again. At the end of the session the
//! log is written to `EVENTS` and each data set to `<NAME>.OUT`, in the
//! working directory, where `SESSION` and `CICS.TAB` are read from.

use crate::{resp, Cics};
use cobol_decimal::{Decimal, Random};
use cobol_sql::{Database, Host, Into, Sqlca, Type};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Debug)]
pub(crate) enum Value {
    Flag,
    Data(usize),
    Int(usize),
    Text(Vec<u8>),
}

#[derive(Clone, Debug)]
pub(crate) struct Command {
    pub(crate) name: String,
    pub(crate) options: Vec<(String, Value)>,
}

pub(crate) struct State {
    pub(crate) cics: Cics,
    table: HashMap<Vec<u8>, Command>,
}

pub(crate) static STATE: Mutex<Option<State>> = Mutex::new(None);

pub(crate) fn parse_table(text: &str) -> HashMap<Vec<u8>, Command> {
    let mut table = HashMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let mut fields = line.split('\t');
        let id = fields.next().unwrap().as_bytes().to_vec();
        let name = fields.next().expect("a command").to_string();
        let options = fields
            .map(|f| match f.split_once('=') {
                None => (f.to_string(), Value::Flag),
                Some((k, v)) => {
                    let value = if let Some(n) = v.strip_prefix('@') {
                        Value::Data(n.parse().expect("an argument number"))
                    } else if let Some(n) = v.strip_prefix('#') {
                        Value::Int(n.parse().expect("an argument number"))
                    } else if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
                        Value::Text(v.as_bytes()[1..v.len() - 1].to_vec())
                    } else {
                        Value::Text(v.as_bytes().to_vec())
                    };
                    (k.to_string(), value)
                }
            })
            .collect();
        table.insert(id, Command { name, options });
    }
    table
}

fn load() -> State {
    let session = crate::read_session().unwrap_or_else(|e| panic!("{e}"));
    let table = parse_table(&std::fs::read_to_string("CICS.TAB").expect("CICS.TAB"));
    State {
        cics: Cics::new(session),
        table,
    }
}

fn finish(cics: &Cics) {
    crate::write_outcome(cics).expect("EVENTS and the data sets written");
}

/// The arguments of one call, as the table describes them.
pub(crate) struct Call<'a> {
    pub(crate) command: &'a Command,
    pub(crate) args: &'a [*mut u8],
}

impl Call<'_> {
    fn option(&self, name: &str) -> Option<&Value> {
        self.command
            .options
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }
    pub(crate) fn has(&self, name: &str) -> bool {
        self.option(name).is_some()
    }
    pub(crate) unsafe fn int(&self, n: usize) -> usize {
        let p = self.args[n] as *const i32;
        p.read_unaligned().max(0) as usize
    }
    unsafe fn data_len(&self, name: &str) -> Option<usize> {
        match self.option(name)? {
            Value::Data(n) => Some(self.int(n + 1)),
            _ => None,
        }
    }
    /// An input value: a data item's bytes, a literal, or a number.
    pub(crate) unsafe fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        match self.option(name)? {
            Value::Data(n) => {
                let len = self.int(n + 1);
                Some(std::slice::from_raw_parts(self.args[*n], len).to_vec())
            }
            Value::Text(t) => Some(t.clone()),
            Value::Int(n) => Some(self.int(*n).to_string().into_bytes()),
            Value::Flag => None,
        }
    }
    /// A length option's value.
    unsafe fn length(&self, name: &str) -> Option<usize> {
        match self.option(name)? {
            Value::Int(n) => Some(self.int(*n)),
            Value::Data(n) => {
                // A halfword data item, as CICS takes LENGTH.
                let p = self.args[*n];
                Some(u16::from_be_bytes([*p, *p.add(1)]) as usize)
            }
            Value::Text(t) => std::str::from_utf8(t).ok()?.parse().ok(),
            Value::Flag => None,
        }
    }
    /// A fullword option's value.
    unsafe fn fullword(&self, name: &str) -> Option<i32> {
        match self.option(name)? {
            Value::Data(n) if self.int(n + 1) == 4 => {
                let p = self.args[*n] as *const [u8; 4];
                Some(i32::from_be_bytes(p.read_unaligned()))
            }
            Value::Data(_) => panic!("{name} must be a fullword"),
            Value::Int(n) => Some(self.int(*n) as i32),
            Value::Text(t) => std::str::from_utf8(t).ok()?.parse().ok(),
            Value::Flag => None,
        }
    }
    /// `name`'s bytes, cut to the length option if there is one.
    unsafe fn sized(&self, name: &str, length: &str) -> Vec<u8> {
        let mut data = self.bytes(name).unwrap_or_default();
        if let Some(n) = self.length(length) {
            data.truncate(n);
        }
        data
    }
    /// A buffer for an output area, `len` long or as long as the item.
    unsafe fn area(&self, name: &str, length: Option<usize>) -> Option<Vec<u8>> {
        let full = self.data_len(name)?;
        let len = length.unwrap_or(full).min(full);
        let Value::Data(n) = self.option(name)? else {
            return None;
        };
        Some(std::slice::from_raw_parts(self.args[*n], len).to_vec())
    }
    /// Copy an output buffer back to its data item.
    unsafe fn store(&self, name: &str, data: &[u8]) {
        if let Some(Value::Data(n)) = self.option(name) {
            let len = self.int(n + 1).min(data.len());
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.args[*n], len);
        }
    }
    unsafe fn store_resp(&self, eib: &crate::Eib) {
        for name in ["RESP", "RESP2"] {
            if let Some(Value::Data(n)) = self.option(name) {
                assert_eq!(self.int(n + 1), 4, "{name} must be a fullword");
                let value = if name == "RESP" {
                    eib.resp()
                } else {
                    eib.resp2()
                };
                std::ptr::copy_nonoverlapping(value.to_be_bytes().as_ptr(), self.args[*n], 4);
            }
        }
    }
    fn flags(&self, names: &[&'static str]) -> Vec<&'static str> {
        names.iter().copied().filter(|n| self.has(n)).collect()
    }
    fn handled(&self, resp: i32) -> bool {
        if self.has("RESP") || self.has("NOHANDLE") {
            return true;
        }
        match self.option("HANDLED") {
            Some(Value::Text(t)) => String::from_utf8_lossy(t)
                .split(',')
                .any(|c| c == resp::name(resp)),
            _ => false,
        }
    }
}

const SEND_FLAGS: &[&str] = &[
    "ERASE", "ERASEAUP", "CURSOR", "FREEKB", "ALARM", "DATAONLY", "MAPONLY", "FRSET",
];

unsafe fn dispatch(cics: &mut Cics, c: &Call) -> i32 {
    let dataset = || {
        c.bytes("DATASET")
            .or_else(|| c.bytes("FILE"))
            .unwrap_or_default()
    };
    match c.command.name.as_str() {
        "RETURN" => {
            let transid = c.bytes("TRANSID");
            let commarea = c.sized("COMMAREA", "LENGTH");
            cics.return_resp(transid.as_deref(), &commarea, c.has("IMMEDIATE"))
        }
        "XCTL" => {
            let program = c.bytes("PROGRAM").unwrap_or_default();
            cics.xctl(&program, &c.sized("COMMAREA", "LENGTH"))
        }
        "ABEND" => {
            let code = c.bytes("ABCODE").unwrap_or_default();
            if c.has("CANCEL") {
                cics.abend_cancel(&code);
            } else {
                cics.abend(&code);
            }
            resp::NORMAL
        }
        "LINK" => {
            let program = c.bytes("PROGRAM").unwrap_or_default();
            cics.begin_link(&program, &c.sized("COMMAREA", "LENGTH"))
        }
        "DELAY" => {
            let time = c.bytes("SECONDS").or_else(|| c.bytes("INTERVAL"));
            cics.delay(&time.unwrap_or_default())
        }
        "ENQ" => cics.enq(&c.sized("RESOURCE", "LENGTH")),
        "DEQ" => cics.deq(&c.sized("RESOURCE", "LENGTH")),
        "INQUIRE" if c.has("TERMINAL") => {
            let mut to = 0;
            let resp = cics.uctranst(&c.bytes("TERMINAL").unwrap_or_default(), &mut to);
            if resp == resp::NORMAL {
                c.store("UCTRANST", &to.to_be_bytes());
            }
            resp
        }
        "INQUIRE" if c.has("ASSOCIATION") => {
            let origin = cics.origin();
            for (option, value) in [
                ("ODAPPLID", &origin.applid),
                ("ODUSERID", &origin.userid),
                ("ODFACILNAME", &origin.facilname),
                ("ODNETWORKID", &origin.networkid),
            ] {
                c.store(option, value);
            }
            c.store("ODFACILTYPE", &origin.faciltype.to_be_bytes());
            resp::NORMAL
        }
        "INQUIRE" => cics.inquire_program(&c.bytes("PROGRAM").unwrap_or_default()),
        "SET" => {
            let terminal = c.bytes("TERMINAL").unwrap_or_default();
            cics.set_uctranst(&terminal, c.fullword("UCTRANST").unwrap_or(0))
        }
        "BIF" => {
            let mut field = c.area("FIELD", c.length("LENGTH")).unwrap_or_default();
            let resp = cics.deedit(&mut field);
            c.store("FIELD", &field);
            resp
        }
        "RUN" => {
            let transid = c.bytes("TRANSID").unwrap_or_default();
            let channel = c.bytes("CHANNEL").unwrap_or_default();
            let mut child = c.area("CHILD", None).unwrap_or_default();
            let (resp, _) = cics.begin_run(&transid, &channel, &mut child);
            c.store("CHILD", &child);
            resp
        }
        "FETCH" => {
            let (resp, fetched) = cics.fetch_any(c.has("NOSUSPEND"));
            if let Some(child) = fetched {
                c.store("ANY", &child.token);
                c.store("CHANNEL", &child.channel);
                c.store("COMPSTATUS", &child.status.to_be_bytes());
                c.store("ABCODE", &child.abcode);
            }
            resp
        }
        "PUT" => {
            let container = c.bytes("CONTAINER").unwrap_or_default();
            let channel = c.bytes("CHANNEL").unwrap_or_default();
            let mut from = c.bytes("FROM").unwrap_or_default();
            if let Some(n) = c.fullword("FLENGTH") {
                from.truncate(n.max(0) as usize);
            }
            cics.put_container(&container, &channel, &from)
        }
        "GET" => {
            let container = c.bytes("CONTAINER").unwrap_or_default();
            let channel = c.bytes("CHANNEL").unwrap_or_default();
            let mut flength = c.fullword("FLENGTH").unwrap_or(i32::MAX);
            let most = flength.max(0) as usize;
            let mut into = c.area("INTO", Some(most)).unwrap_or_default();
            let resp = cics.get_container(&container, &channel, &mut into, &mut flength);
            c.store("INTO", &into);
            c.store("FLENGTH", &flength.to_be_bytes());
            resp
        }
        "HANDLE" => {
            let what: Vec<&str> = c
                .command
                .options
                .iter()
                .map(|(k, _)| k.as_str())
                .filter(|k| *k != "HANDLED")
                .collect();
            cics.handle(&what.join(" "));
            resp::NORMAL
        }
        "SYNCPOINT" => cics.syncpoint(c.has("ROLLBACK")),
        "SEND" => {
            let from = c.sized("FROM", "LENGTH");
            let flags = c.flags(SEND_FLAGS);
            if c.has("MAP") {
                let map = c.bytes("MAP").unwrap_or_default();
                let mapset = c.bytes("MAPSET").unwrap_or_default();
                cics.send_map(&map, &mapset, &from, &flags)
            } else if c.has("CONTROL") {
                cics.send_control(&flags)
            } else {
                cics.send_text(&from, c.has("TEXT"), &flags)
            }
        }
        "RECEIVE" => {
            let map = c.bytes("MAP").unwrap_or_default();
            let mapset = c.bytes("MAPSET").unwrap_or_default();
            let mut into = c.area("INTO", None).unwrap_or_default();
            let resp = cics.receive_map(&map, &mapset, &mut into);
            c.store("INTO", &into);
            resp
        }
        "READ" => {
            let ridfld = c.sized("RIDFLD", "KEYLENGTH");
            let mut into = c.area("INTO", c.length("LENGTH")).unwrap_or_default();
            let resp = if let Some(mut token) = c.area("TOKEN", None) {
                let resp = cics.read_token(&dataset(), &ridfld, &mut into, &mut token);
                c.store("TOKEN", &token);
                resp
            } else {
                cics.read(&dataset(), &ridfld, &mut into, c.has("UPDATE"))
            };
            c.store("INTO", &into);
            resp
        }
        "READNEXT" | "READPREV" => {
            let mut ridfld = c.sized("RIDFLD", "KEYLENGTH");
            let mut into = c.area("INTO", c.length("LENGTH")).unwrap_or_default();
            let resp = if c.command.name == "READNEXT" {
                cics.readnext(&dataset(), &mut into, &mut ridfld)
            } else {
                cics.readprev(&dataset(), &mut into, &mut ridfld)
            };
            c.store("INTO", &into);
            c.store("RIDFLD", &ridfld);
            resp
        }
        "STARTBR" => {
            let ridfld = c.sized("RIDFLD", "KEYLENGTH");
            cics.startbr(&dataset(), &ridfld, c.has("EQUAL"))
        }
        "ENDBR" => cics.endbr(&dataset()),
        "WRITE" => {
            let ridfld = c.sized("RIDFLD", "KEYLENGTH");
            cics.write(&dataset(), &ridfld, &c.sized("FROM", "LENGTH"))
        }
        "REWRITE" if c.has("TOKEN") => {
            panic!("REWRITE TOKEN is not in the model")
        }
        "DELETE" if c.has("TOKEN") => {
            cics.delete_token(&dataset(), &c.bytes("TOKEN").unwrap_or_default())
        }
        "REWRITE" => cics.rewrite(&dataset(), &c.sized("FROM", "LENGTH")),
        "DELETE" => {
            let ridfld = c.has("RIDFLD").then(|| c.sized("RIDFLD", "KEYLENGTH"));
            cics.delete(&dataset(), ridfld.as_deref())
        }
        "RETRIEVE" => {
            let mut into = c.area("INTO", c.length("LENGTH")).unwrap_or_default();
            let (resp, length) = cics.retrieve(&mut into);
            c.store("INTO", &into);
            if matches!(resp, resp::NORMAL | resp::LENGERR) {
                c.store("LENGTH", &(length as u16).to_be_bytes());
            }
            resp
        }
        "WRITEQ" => {
            let queue = c.bytes("QUEUE").unwrap_or_default();
            cics.writeq_td(&queue, &c.sized("FROM", "LENGTH"))
        }
        "ASSIGN" => {
            let known = ["APPLID", "SYSID", "PROGRAM", "ABCODE"];
            let [what] = c.flags(&known)[..] else {
                panic!("ASSIGN of other than one of {known:?}");
            };
            let mut into = c.area(what, None).unwrap_or_default();
            let resp = cics.assign(what, &mut into);
            c.store(what, &into);
            resp
        }
        "ASKTIME" => {
            let mut abstime = c.area("ABSTIME", None).unwrap_or_default();
            let resp = cics.asktime(&mut abstime);
            c.store("ABSTIME", &abstime);
            resp
        }
        "FORMATTIME" => {
            // DATESEP and TIMESEP without a value are IBM's: / and :.
            let sep = |name| match c.option(name) {
                Some(Value::Flag) if name == "DATESEP" => Some(b'/'),
                Some(Value::Flag) => Some(b':'),
                _ => c.bytes(name).and_then(|s| s.first().copied()),
            };
            if let Some(mut date) = c.area("MMDDYY", None) {
                let resp = cics.formattime_mmddyy(&mut date, sep("DATESEP"));
                c.store("MMDDYY", &date);
                return resp;
            }
            if c.has("MMDDYYYY") {
                let mut date = c.area("MMDDYYYY", None);
                let mut time = c.area("TIME", None);
                let resp = cics.formattime_mmddyyyy(
                    date.as_deref_mut().map(|d| (d, sep("DATESEP"))),
                    time.as_deref_mut().map(|t| (t, sep("TIMESEP"))),
                );
                c.store("MMDDYYYY", &date.unwrap_or_default());
                c.store("TIME", &time.unwrap_or_default());
                return resp;
            }
            if c.has("DDMMYYYY") {
                let mut date = c.area("DDMMYYYY", None);
                let mut time = c.area("TIME", None);
                let resp = cics.formattime_ddmmyyyy(
                    date.as_deref_mut().map(|d| (d, sep("DATESEP"))),
                    time.as_deref_mut().map(|t| (t, sep("TIMESEP"))),
                );
                c.store("DDMMYYYY", &date.unwrap_or_default());
                c.store("TIME", &time.unwrap_or_default());
                return resp;
            }
            if let Some(form) = ["YYDDD", "YYMMDD"].into_iter().find(|f| c.has(f)) {
                let mut date = c.area(form, None).unwrap_or_default();
                let mut time = c.area("TIME", None);
                let mut ms = c.area("MILLISECONDS", None);
                let resp =
                    cics.formattime_yy((form, &mut date), time.as_deref_mut(), ms.as_deref_mut());
                c.store(form, &date);
                c.store("TIME", &time.unwrap_or_default());
                c.store("MILLISECONDS", &ms.unwrap_or_default());
                return resp;
            }
            let mut date = c.area("YYYYMMDD", None);
            let mut time = c.area("TIME", None);
            let resp = cics.formattime(
                date.as_deref_mut().map(|d| (d, sep("DATESEP"))),
                time.as_deref_mut().map(|t| (t, sep("TIMESEP"))),
            );
            if let Some(d) = date {
                c.store("YYYYMMDD", &d);
            }
            if let Some(t) = time {
                c.store("TIME", &t);
            }
            resp
        }
        other => panic!("EXEC CICS {other} is not in the model"),
    }
}

/// The next program to run: its name in `program` (8 bytes; spaces when
/// the session is over), its commarea in `commarea` (32,767 bytes) and
/// the EIB in `eib`.
///
/// # Safety
///
/// The pointers are CICSMAIN's DFHEIBLK, a PIC X(32767) and a PIC X(8).
#[no_mangle]
pub unsafe extern "C" fn CICSNEXT(eib: *mut u8, commarea: *mut u8, program: *mut u8) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.get_or_insert_with(load);
    let name = match state.cics.next_program() {
        Some((name, area)) => {
            give(&area, commarea);
            name
        }
        None => {
            finish(&state.cics);
            String::new()
        }
    };
    let mut padded = name.into_bytes();
    padded.resize(8, b' ');
    std::ptr::copy_nonoverlapping(padded.as_ptr(), program, 8);
    std::ptr::copy_nonoverlapping(state.cics.eib.0.as_ptr(), eib, crate::Eib::LEN);
    0
}

/// Copy a program's commarea into a generated program's 32,767 bytes, the
/// rest low-values.
unsafe fn give(area: &[u8], commarea: *mut u8) {
    let n = area.len().min(32_767);
    std::ptr::copy_nonoverlapping(area.as_ptr(), commarea, n);
    std::ptr::write_bytes(commarea.add(n), 0, 32_767 - n);
}

/// The program a LINK runs: its name, its EIB and its commarea.
///
/// # Safety
///
/// The pointers are CICSLINK's DFHEIBLK, PIC X(32767) and PIC X(8).
#[no_mangle]
pub unsafe extern "C" fn CICSDOWN(eib: *mut u8, commarea: *mut u8, program: *mut u8) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let cics = &guard.as_mut().expect("CICSNEXT runs first").cics;
    give(&cics.given_back, commarea);
    let mut name = cics.program.clone().into_bytes();
    name.resize(8, b' ');
    std::ptr::copy_nonoverlapping(name.as_ptr(), program, 8);
    std::ptr::copy_nonoverlapping(cics.eib.0.as_ptr(), eib, crate::Eib::LEN);
    0
}

/// The program a LINK ran is over: its commarea goes back to the program
/// above, `caller`'s, if it has one. The result is `CICSCALL`'s.
///
/// # Safety
///
/// `eib` and `caller` are those of the program that LINKed, `commarea`
/// CICSLINK's PIC X(32767); `caller` is as long as the LINK said.
#[no_mangle]
pub unsafe extern "C" fn CICSUP(eib: *mut u8, commarea: *const u8, caller: *mut u8) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let cics = &mut guard.as_mut().expect("CICSNEXT runs first").cics;
    let length = cics.levels.last().map_or(0, |level| level.passed);
    let area = std::slice::from_raw_parts(commarea, length);
    if length > 0 {
        std::ptr::copy_nonoverlapping(area.as_ptr(), caller, length);
    }
    cics.unlink(area);
    std::ptr::copy_nonoverlapping(cics.eib.0.as_ptr(), eib, crate::Eib::LEN);
    match cics.abending() {
        Some(_) => after_abend(cics),
        None => 0,
    }
}

/// Where a program goes after an abend: 1, to its exit; 2, back to the
/// program above, which has one or leads to one. With none, the task and
/// the session are over.
pub(crate) unsafe fn after_abend(cics: &mut Cics) -> i32 {
    if cics.take_abend_exit() {
        return 1;
    }
    if cics.exit_above() {
        return 2;
    }
    let _ = cics.next_program();
    finish(cics);
    std::process::exit(0);
}

/// The subprogram `program` a session runs alone has returned `code`;
/// `items` is what it was CALLed with, end to end, as it left them.
///
/// # Safety
///
/// The pointers are CICSMAIN's PIC X(8), PIC X(32767) and two fullwords.
#[no_mangle]
pub unsafe extern "C" fn CICSBACK(
    program: *const u8,
    items: *const u8,
    length: *const i32,
    code: *const i32,
) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    let program = std::slice::from_raw_parts(program, 8);
    let length = length.read_unaligned().clamp(0, 32_767) as usize;
    let items = std::slice::from_raw_parts(items, length);
    state.cics.returned(program, code.read_unaligned(), items);
    0
}

/// The Language Environment service (`le`): a length-prefixed date and
/// picture, a fullword and a 12-byte feedback code.
///
/// # Safety
///
/// The pointers are what a program CALLs CEEDAYS with, as IBM declares them.
#[no_mangle]
pub unsafe extern "C" fn CEEDAYS(
    date: *const u8,
    picture: *const u8,
    lilian: *mut u8,
    feedback: *mut u8,
) -> i32 {
    let text = |p: *const u8| {
        let length = u16::from_be_bytes([*p, *p.add(1)]) as usize;
        std::slice::from_raw_parts(p.add(2), length)
    };
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    let (day, token) = state.cics.ceedays(text(date), text(picture));
    std::ptr::copy_nonoverlapping(day.as_ptr(), lilian, 4);
    std::ptr::copy_nonoverlapping(token.as_ptr(), feedback, 12);
    0
}

/// The Language Environment service (`le`): a fullword, a COMP-2, 17
/// characters and a 12-byte feedback code.
///
/// # Safety
///
/// The pointers are what a program CALLs CEELOCT with, as IBM declares them.
#[no_mangle]
pub unsafe extern "C" fn CEELOCT(
    lilian: *mut u8,
    seconds: *mut f64,
    gregorian: *mut u8,
    feedback: *mut u8,
) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    let now = state.cics.ceeloct();
    std::ptr::copy_nonoverlapping(now.lilian.as_ptr(), lilian, 4);
    seconds.write_unaligned(now.seconds);
    std::ptr::copy_nonoverlapping(now.gregorian.as_ptr(), gregorian, 17);
    std::ptr::copy_nonoverlapping(now.feedback.as_ptr(), feedback, 12);
    0
}

/// A fullword item of the original's, big-endian as cobc keeps it.
type Fullword = [u8; 4];

unsafe fn full(from: *const Fullword) -> i32 {
    i32::from_be_bytes(from.read_unaligned())
}

/// One of MQ's calls: the model runs it, and CompCode and Reason are set.
unsafe fn mq_call(
    comp_code: *mut Fullword,
    reason: *mut Fullword,
    call: impl FnOnce(&mut Cics) -> crate::mq::Result,
) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    let result = call(&mut state.cics);
    comp_code.write_unaligned(result.comp_code.to_be_bytes());
    reason.write_unaligned(result.reason.to_be_bytes());
    0
}

/// MQOPEN (`mq`).
///
/// # Safety
///
/// The pointers are what a program CALLs MQOPEN with, as IBM declares them,
/// with an MQOD of version 1 or longer. So with the calls that follow.
#[no_mangle]
pub unsafe extern "C" fn MQOPEN(
    hconn: *const Fullword,
    od: *const u8,
    options: *const Fullword,
    hobj: *mut Fullword,
    comp_code: *mut Fullword,
    reason: *mut Fullword,
) -> i32 {
    mq_call(comp_code, reason, |cics| {
        let od = std::slice::from_raw_parts(od, crate::mq::OD_LEN);
        let mut handle = 0;
        let result = cics.mqopen(full(hconn), od, full(options), &mut handle);
        hobj.write_unaligned(handle.to_be_bytes());
        result
    })
}

/// MQCLOSE (`mq`).
///
/// # Safety
///
/// As with MQOPEN.
#[no_mangle]
pub unsafe extern "C" fn MQCLOSE(
    hconn: *const Fullword,
    hobj: *mut Fullword,
    options: *const Fullword,
    comp_code: *mut Fullword,
    reason: *mut Fullword,
) -> i32 {
    mq_call(comp_code, reason, |cics| {
        let mut handle = full(hobj);
        let result = cics.mqclose(full(hconn), &mut handle, full(options));
        hobj.write_unaligned(handle.to_be_bytes());
        result
    })
}

/// MQGET (`mq`).
///
/// # Safety
///
/// As with MQOPEN; the buffer is as long as the BufferLength says.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn MQGET(
    hconn: *const Fullword,
    hobj: *const Fullword,
    md: *mut u8,
    gmo: *mut u8,
    buffer_length: *const Fullword,
    buffer: *mut u8,
    data_length: *mut Fullword,
    comp_code: *mut Fullword,
    reason: *mut Fullword,
) -> i32 {
    mq_call(comp_code, reason, |cics| {
        let mut length = full(data_length);
        let into = std::slice::from_raw_parts_mut(buffer, full(buffer_length).max(0) as usize);
        let md = std::slice::from_raw_parts_mut(md, crate::mq::MD_LEN);
        let gmo = std::slice::from_raw_parts_mut(gmo, crate::mq::GMO_LEN);
        let result = cics.mqget(full(hconn), full(hobj), md, gmo, into, &mut length);
        data_length.write_unaligned(length.to_be_bytes());
        result
    })
}

/// MQPUT (`mq`).
///
/// # Safety
///
/// As with MQGET.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn MQPUT(
    hconn: *const Fullword,
    hobj: *const Fullword,
    md: *mut u8,
    pmo: *mut u8,
    buffer_length: *const Fullword,
    buffer: *const u8,
    comp_code: *mut Fullword,
    reason: *mut Fullword,
) -> i32 {
    mq_call(comp_code, reason, |cics| {
        let data = std::slice::from_raw_parts(buffer, full(buffer_length).max(0) as usize);
        let md = std::slice::from_raw_parts_mut(md, crate::mq::MD_LEN);
        let pmo = std::slice::from_raw_parts_mut(pmo, crate::mq::PMO_LEN);
        cics.mqput(full(hconn), full(hobj), md, pmo, data)
    })
}

/// MQPUT1 (`mq`).
///
/// # Safety
///
/// As with MQGET.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn MQPUT1(
    hconn: *const Fullword,
    od: *const u8,
    md: *mut u8,
    pmo: *mut u8,
    buffer_length: *const Fullword,
    buffer: *const u8,
    comp_code: *mut Fullword,
    reason: *mut Fullword,
) -> i32 {
    mq_call(comp_code, reason, |cics| {
        let data = std::slice::from_raw_parts(buffer, full(buffer_length).max(0) as usize);
        let od = std::slice::from_raw_parts(od, crate::mq::OD_LEN);
        let md = std::slice::from_raw_parts_mut(md, crate::mq::MD_LEN);
        let pmo = std::slice::from_raw_parts_mut(pmo, crate::mq::PMO_LEN);
        cics.mqput1(full(hconn), od, md, pmo, data)
    })
}

/// The message of a SQLCODE (`Cics::dsntiac`): its return code.
///
/// # Safety
///
/// The pointers are what a program CALLs DSNTIAC with: the EIB, its
/// commarea, the SQLCA, a message area and the length of its lines, which
/// DSNTIAC reads as a fullword whatever the program declares.
#[no_mangle]
pub unsafe extern "C" fn DSNTIAC(
    _eib: *const u8,
    _commarea: *const u8,
    _sqlca: *const u8,
    message: *mut u8,
    lrecl: *const [u8; 4],
) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    // The area starts with its length, a halfword, without these two bytes.
    let length = i16::from_be_bytes([*message, *message.add(1)]);
    let code = state.cics.dsntiac(*lrecl, length.into());
    if code == 0 {
        let length = length as usize;
        let area = std::slice::from_raw_parts_mut(message.add(2), length);
        let text = state.cics.dsntiac_text();
        let shown = text.len().min(length);
        area.fill(b' ');
        area[..shown].copy_from_slice(&text[..shown]);
    }
    code
}

/// A statement of `SQL.TAB`, a line each, tab-separated: the id, the
/// statement, and the types of the host variables it reads and of those it
/// sets, each list separated by semicolons.
#[derive(Clone)]
struct Sql {
    text: String,
    hosts: Vec<Type>,
    into: Vec<Type>,
}

/// The statements, and a batch run's database: its tables are defined in
/// `TABLES` and are files of their names, in the working directory.
struct Statements {
    table: HashMap<Vec<u8>, Sql>,
    batch: Option<Database>,
}

static SQL: Mutex<Option<Statements>> = Mutex::new(None);

extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

/// The end of a batch run: STOP RUN exits, and the unit of work commits.
extern "C" fn close() {
    let mut guard = SQL.lock().unwrap();
    if let Some(run) = guard.as_mut().and_then(|s| s.batch.as_mut()) {
        run.close().expect("the tables written");
    }
}

fn statements(batch: bool) -> Statements {
    let text = std::fs::read_to_string("SQL.TAB").expect("SQL.TAB");
    let types = |list: &str| {
        let each = list.split(';').filter(|t| !t.is_empty());
        let ty = |t: &str| Type::parse(&t.split(' ').collect::<Vec<_>>()).expect("a type");
        each.map(ty).collect::<Vec<_>>()
    };
    let mut table = HashMap::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, text, hosts, into] = fields[..] else {
            panic!("SQL.TAB: {line}");
        };
        let sql = Sql {
            text: text.to_string(),
            hosts: types(hosts),
            into: types(into),
        };
        table.insert(id.as_bytes().to_vec(), sql);
    }
    let batch = batch.then(|| {
        let tables = std::fs::read_to_string("TABLES").expect("TABLES");
        unsafe { atexit(close) };
        Database::open(&tables, &|name| name.into()).unwrap_or_else(|e| panic!("{e}"))
    });
    Statements { table, batch }
}

/// One `EXEC SQL` statement: `id` names its line in `SQL.TAB`; its host
/// variables follow, those it reads and then those it sets. It returns 0,
/// which goes to RETURN-CODE.
///
/// # Safety
///
/// `sqlca` is `sql/SQLCA.cpy`'s, and cobc passes the host variables
/// `SQL.TAB` describes, by reference; the translation passes no more than 32.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn SQLCALL(
    sqlca: *mut u8,
    id: *const u8,
    a0: *mut u8,
    a1: *mut u8,
    a2: *mut u8,
    a3: *mut u8,
    a4: *mut u8,
    a5: *mut u8,
    a6: *mut u8,
    a7: *mut u8,
    a8: *mut u8,
    a9: *mut u8,
    a10: *mut u8,
    a11: *mut u8,
    a12: *mut u8,
    a13: *mut u8,
    a14: *mut u8,
    a15: *mut u8,
    a16: *mut u8,
    a17: *mut u8,
    a18: *mut u8,
    a19: *mut u8,
    a20: *mut u8,
    a21: *mut u8,
    a22: *mut u8,
    a23: *mut u8,
    a24: *mut u8,
    a25: *mut u8,
    a26: *mut u8,
    a27: *mut u8,
    a28: *mut u8,
    a29: *mut u8,
    a30: *mut u8,
    a31: *mut u8,
) -> i32 {
    let args = [
        a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19,
        a20, a21, a22, a23, a24, a25, a26, a27, a28, a29, a30, a31,
    ];
    let mut guard = STATE.lock().unwrap();
    let mut sql = SQL.lock().unwrap();
    let sql = sql.get_or_insert_with(|| statements(guard.is_none()));
    let key = std::slice::from_raw_parts(id, 12);
    let missing = || panic!("{} is not in SQL.TAB", String::from_utf8_lossy(key));
    let statement = sql.table.get(key).unwrap_or_else(missing).clone();
    // Copies: an item can be read and set by one statement.
    let bytes = |(ty, at): (&Type, &*mut u8)| {
        let bytes = std::slice::from_raw_parts(*at, ty.width());
        (*ty, bytes.to_vec())
    };
    let (read, set) = args.split_at(statement.hosts.len());
    let read: Vec<_> = statement.hosts.iter().zip(read).map(bytes).collect();
    let mut into: Vec<_> = statement.into.iter().zip(set).map(bytes).collect();
    let hosts: Vec<Host> = read.iter().map(|(ty, b)| Host(*ty, b)).collect();
    let mut rows: Vec<Into> = into.iter_mut().map(|(ty, b)| Into(*ty, b)).collect();
    let left = match (guard.as_mut(), sql.batch.as_mut()) {
        (Some(state), _) => {
            state.cics.sql(&statement.text, &hosts, &mut rows);
            state.cics.sqlca().clone()
        }
        (None, Some(run)) => {
            run.sql(&statement.text, &hosts, &mut rows);
            run.db.sqlca.clone()
        }
        (None, None) => unreachable!("a run is one or the other"),
    };
    for ((_, bytes), at) in into.iter().zip(set) {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), *at, bytes.len());
    }
    std::ptr::copy_nonoverlapping(left.0.as_ptr(), sqlca, Sqlca::LEN);
    0
}

/// One `EXEC CICS` command: `id` names its line in `CICS.TAB`, the
/// arguments follow as that line describes.
///
/// # Safety
///
/// cobc passes the arguments `CICS.TAB` describes, by reference; the
/// translation never passes more than 24.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn CICSCALL(
    eib: *mut u8,
    id: *const u8,
    a0: *mut u8,
    a1: *mut u8,
    a2: *mut u8,
    a3: *mut u8,
    a4: *mut u8,
    a5: *mut u8,
    a6: *mut u8,
    a7: *mut u8,
    a8: *mut u8,
    a9: *mut u8,
    a10: *mut u8,
    a11: *mut u8,
    a12: *mut u8,
    a13: *mut u8,
    a14: *mut u8,
    a15: *mut u8,
    a16: *mut u8,
    a17: *mut u8,
    a18: *mut u8,
    a19: *mut u8,
    a20: *mut u8,
    a21: *mut u8,
    a22: *mut u8,
    a23: *mut u8,
) -> i32 {
    let args = [
        a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19,
        a20, a21, a22, a23,
    ];
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    let key = std::slice::from_raw_parts(id, 12).to_vec();
    let command = state
        .table
        .get(&key)
        .unwrap_or_else(|| panic!("{} is not in CICS.TAB", String::from_utf8_lossy(&key)))
        .clone();
    let call = Call {
        command: &command,
        args: &args,
    };
    let depth = state.cics.levels.len();
    let resp = dispatch(&mut state.cics, &call);
    call.store_resp(&state.cics.eib);
    std::ptr::copy_nonoverlapping(state.cics.eib.0.as_ptr(), eib, crate::Eib::LEN);
    let abends = !call.handled(resp) && state.cics.unhandled(resp).is_err();
    let abends = abends || (command.name == "LINK" && state.cics.abending().is_some());
    if abends || command.name == "ABEND" {
        return after_abend(&mut state.cics);
    }
    if state.cics.levels.len() > depth {
        return 3; // LINK or RUN: the program at the new level runs
    }
    0
}

/// libcob's `cob_field_attr` and `cob_field` (its `common.h`).
#[cfg(target_os = "linux")]
#[repr(C)]
pub struct CobAttr {
    kind: u16,
    digits: u16,
    scale: i16,
    flags: u16,
    picture: *const std::ffi::c_void,
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub struct CobField {
    size: usize,
    data: *mut u8,
    attr: *const CobAttr,
}

#[cfg(target_os = "linux")]
extern "C" {
    pub(crate) fn dlsym(handle: *mut std::ffi::c_void, symbol: *const u8) -> *mut std::ffi::c_void;
}

/// MOVE in the original, where it is a call: libcob's, but that a COMP-1 or
/// COMP-2 item is rounded to the places of a fixed-point one first. (IBM's
/// also keeps only 9 digits of a COMP-1, or 18 of a COMP-2, in a longer
/// item; no program here has one.)
///
/// # Safety
///
/// cobc's generated code and libcob call it, with fields of theirs.
#[cfg(target_os = "linux")]
#[no_mangle]
pub unsafe extern "C" fn cob_move(from: *mut CobField, to: *mut CobField) {
    type Move = unsafe extern "C" fn(*mut CobField, *mut CobField);
    static LIBCOB: std::sync::OnceLock<Move> = std::sync::OnceLock::new();
    let libcob = LIBCOB.get_or_init(|| {
        const RTLD_NEXT: isize = -1;
        let found = dlsym(RTLD_NEXT as *mut _, c"cob_move".as_ptr().cast());
        assert!(!found.is_null(), "libcob has cob_move");
        std::mem::transmute::<*mut std::ffi::c_void, Move>(found)
    });
    let (source, target) = (&*from, &*to);
    let (kind, into) = ((*source.attr).kind, (*target.attr).kind);
    let value = match kind {
        0x13 => f64::from(source.data.cast::<f32>().read_unaligned()),
        0x14 => source.data.cast::<f64>().read_unaligned(),
        _ => return libcob(from, to),
    };
    // DISPLAY, COMP, COMP-3, COMP-5 or numeric edited.
    let rounded = matches!(into, 0x10 | 0x11 | 0x12 | 0x1B | 0x24)
        .then(|| Decimal::from_float(value, i64::from((*target.attr).scale)))
        .and_then(|d| i64::try_from(d.value()).ok());
    let Some(mut number) = rounded else {
        return libcob(from, to);
    };
    let attr = CobAttr {
        kind: 0x11, // COB_TYPE_NUMERIC_BINARY, COB_FLAG_HAVE_SIGN | REAL_BINARY
        digits: 18,
        scale: (*target.attr).scale,
        flags: 0x41,
        picture: std::ptr::null(),
    };
    let mut field = CobField {
        size: 8,
        data: (&raw mut number).cast(),
        attr: &attr,
    };
    libcob(&mut field, to);
}

/// Where a batch program's FUNCTION RANDOM is.
static RANDOM: Mutex<Random> = Mutex::new(Random::new());

/// FUNCTION RANDOM in the original, instead of libcob's: a PIC V9(9).
///
/// # Safety
///
/// cobc's generated code calls it: `params` is 1 if there is a seed. libcob
/// declares it `(int, ...)`; its one argument comes as a fixed one's would.
#[cfg(target_os = "linux")]
#[no_mangle]
pub unsafe extern "C" fn cob_intr_random(params: i32, seed: *mut CobField) -> *mut CobField {
    // Its number, whatever its USAGE, as libcob reads it: looked up when run,
    // so that a port, which has no libcob, links.
    let seed = (params > 0).then(|| {
        let found = dlsym(std::ptr::null_mut(), c"cob_get_llint".as_ptr().cast());
        assert!(!found.is_null(), "libcob has cob_get_llint");
        let number: extern "C" fn(*mut CobField) -> i64 = std::mem::transmute(found);
        number(seed)
    });
    let number = match STATE.lock().unwrap().as_mut() {
        Some(state) => state.cics.random(seed),
        None => RANDOM.lock().unwrap().next(seed), // a batch program
    };
    let digits = format!("{number:09}").into_bytes();
    let attr = Box::new(CobAttr {
        kind: 0x10, // COB_TYPE_NUMERIC_DISPLAY
        digits: 9,
        scale: 9,
        flags: 0,
        picture: std::ptr::null(),
    });
    let field = CobField {
        size: digits.len(),
        data: digits.leak().as_mut_ptr(),
        attr: Box::leak(attr),
    };
    Box::leak(Box::new(field))
}
