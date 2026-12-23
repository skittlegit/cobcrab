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
//! `CICSCALL` returns 1 and the translation goes to the label.
//! `HANDLED=A,B` lists the conditions a HANDLE CONDITION before the command
//! branches on (the translation branches; the model only does not abend).
//!
//! Each `EXEC SQL` is a `CALL 'SQLCALL' USING SQLCA BY CONTENT '<id>' BY
//! REFERENCE <host variables>` (`cobcrab.sql`), its lines in `SQL.TAB`. A
//! batch program's run on tables of its own; an online one's on the
//! session's.
//!
//! A generated main program (`CICSMAIN`) calls `CICSNEXT` for the program
//! to run, calls it, CANCELs it (so the next call gets fresh storage, as
//! CICS gives each task), and asks again. At the end of the session the
//! log is written to `EVENTS` and each data set to `<NAME>.OUT`, in the
//! working directory, where `SESSION` and `CICS.TAB` are read from.

use crate::{resp, Cics};
use cobol_sql::{Database, Host, Into, Sqlca, Type};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone, Debug)]
enum Value {
    Flag,
    Data(usize),
    Int(usize),
    Text(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Command {
    name: String,
    options: Vec<(String, Value)>,
}

struct State {
    cics: Cics,
    table: HashMap<Vec<u8>, Command>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn parse_table(text: &str) -> HashMap<Vec<u8>, Command> {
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
struct Call<'a> {
    command: &'a Command,
    args: &'a [*mut u8],
}

impl Call<'_> {
    fn option(&self, name: &str) -> Option<&Value> {
        self.command
            .options
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v)
    }
    fn has(&self, name: &str) -> bool {
        self.option(name).is_some()
    }
    unsafe fn int(&self, n: usize) -> usize {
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
    unsafe fn bytes(&self, name: &str) -> Option<Vec<u8>> {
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
    unsafe fn store_resp(&self, eib_resp: i32) {
        for name in ["RESP", "RESP2"] {
            if let Some(Value::Data(n)) = self.option(name) {
                assert_eq!(self.int(n + 1), 4, "{name} must be a fullword");
                let value = if name == "RESP" { eib_resp } else { 0 };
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
            cics.return_(transid.as_deref(), &commarea);
            resp::NORMAL
        }
        "XCTL" => {
            let program = c.bytes("PROGRAM").unwrap_or_default();
            cics.xctl(&program, &c.sized("COMMAREA", "LENGTH"))
        }
        "ABEND" => {
            cics.abend(&c.bytes("ABCODE").unwrap_or_default());
            resp::NORMAL
        }
        "INQUIRE" => cics.inquire_program(&c.bytes("PROGRAM").unwrap_or_default()),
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
        "SYNCPOINT" => {
            cics.syncpoint(c.has("ROLLBACK"));
            resp::NORMAL
        }
        "SEND" => {
            let from = c.sized("FROM", "LENGTH");
            let flags = c.flags(SEND_FLAGS);
            if c.has("MAP") {
                let map = c.bytes("MAP").unwrap_or_default();
                let mapset = c.bytes("MAPSET").unwrap_or_default();
                cics.send_map(&map, &mapset, &from, &flags)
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
            let resp = cics.read(&dataset(), &ridfld, &mut into, c.has("UPDATE"));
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
        "REWRITE" => cics.rewrite(&dataset(), &c.sized("FROM", "LENGTH")),
        "DELETE" => {
            let ridfld = c.has("RIDFLD").then(|| c.sized("RIDFLD", "KEYLENGTH"));
            cics.delete(&dataset(), ridfld.as_deref())
        }
        "WRITEQ" => {
            let queue = c.bytes("QUEUE").unwrap_or_default();
            cics.writeq_td(&queue, &c.sized("FROM", "LENGTH"))
        }
        "ASSIGN" => {
            let what = if c.has("APPLID") { "APPLID" } else { "SYSID" };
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
            let n = area.len().min(32_767);
            std::ptr::copy_nonoverlapping(area.as_ptr(), commarea, n);
            std::ptr::write_bytes(commarea.add(n), 0, 32_767 - n);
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
    _message: *mut u8,
    lrecl: *const [u8; 4],
) -> i32 {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().expect("CICSNEXT runs first");
    state.cics.dsntiac(*lrecl)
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
    let resp = dispatch(&mut state.cics, &call);
    call.store_resp(resp);
    std::ptr::copy_nonoverlapping(state.cics.eib.0.as_ptr(), eib, crate::Eib::LEN);
    let abends = !call.handled(resp) && state.cics.unhandled(resp).is_err();
    if state.cics.take_abend_exit() {
        return 1;
    }
    if abends {
        // CICS abends the task; the session ends with it.
        let _ = state.cics.next_program();
        finish(&state.cics);
        std::process::exit(0);
    }
    0
}
