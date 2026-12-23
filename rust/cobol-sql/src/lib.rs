//! X9: a model of the Db2 SQL CardDemo's programs use.
//!
//! GnuCOBOL cannot run `EXEC SQL`. `cobcrab.sql` translates each statement
//! into a `CALL 'SQLCALL'` on the same source lines, and the cobc build of
//! the original runs them on this model (through `cobol_cics::ffi`). A Rust
//! port runs the same statements on the same model, so a difference between
//! the two is a difference in the program, not in two databases.
//!
//! The model is not Db2. It covers the statements CardDemo issues, written
//! from IBM's Db2 for z/OS SQL reference and codes, and nothing has checked
//! it against Db2. Its choices:
//!
//! - tables are held in memory, defined by the estate's DDL: columns, the
//!   primary key, and foreign keys (which RESTRICT);
//! - SQLCODEs: 0; +100 (no row); -302, -311 (a host variable that does not
//!   fit); -304 (a number out of its host variable's range); -305 (NULL
//!   without an indicator); -310 (a decimal host variable whose bytes are
//!   none); -407 (NULL in a NOT NULL column); -501, -502 (a cursor not
//!   open, or open); -530, -531, -532 (foreign keys); -803 (a duplicate
//!   key); -811 (more than one row);
//!   -20448 (a string TIMESTAMP_FORMAT cannot read); and those of the
//!   states a session gives the database: a table stopped is -904, Db2 down
//!   is -923, and a table another application is reading under a lock
//!   (`locked`) lets SELECTs through and times out what would change it,
//!   -911, which rolls the unit of work back;
//! - a cursor's rows are those at its OPEN. A commit, a rollback and the
//!   end of a task close it: no cursor is WITH HOLD;
//! - a string is compared byte by byte, the shorter one padded with blanks.
//!   The bytes are ASCII, as in every file here, so letters sort after
//!   digits; in CardDemo's EBCDIC tables they sort before them;
//! - LIKE has blanks count, as is Db2's default, and no ESCAPE;
//! - an image of a table has no indicators, so it cannot hold a NULL;
//! - rows without an ORDER BY come in primary key order, which Db2 does not
//!   promise;
//! - a VARCHAR host variable keeps its bytes past the length a FETCH sets.
//!   Db2 leaves them undefined;
//! - in the SQLCA: SQLCODE, SQLSTATE, the message's tokens (SQLERRM; a RID is
//!   always X'0000000201'), the rows a change took (SQLERRD(3)) and
//!   SQLWARN0 and 1. The other SQLERRDs, a cost estimate and internal codes,
//!   are 0.

use std::collections::BTreeMap;
use std::fmt::Write as _;

mod batch;
mod parse;
mod value;

pub use batch::Database;
pub use parse::{parse, Condition, Expr, Item, Query, Relation, Statement};
pub use value::{Type, Value};

/// A host variable a statement reads: its type and its bytes.
#[derive(Clone, Copy, Debug)]
pub struct Host<'a>(pub Type, pub &'a [u8]);

/// A host variable a statement sets.
#[derive(Debug)]
pub struct Into<'a>(pub Type, pub &'a mut [u8]);

impl<'a> Host<'a> {
    /// A PIC X(n) item.
    pub fn char(bytes: &'a [u8]) -> Self {
        Host(Type::Char(bytes.len()), bytes)
    }
    /// A group of a halfword length and a PIC X(n) item.
    pub fn varchar(bytes: &'a [u8]) -> Self {
        Host(Type::Varchar(bytes.len() - 2), bytes)
    }
    pub fn smallint(bytes: &'a [u8]) -> Self {
        Host(Type::Smallint, bytes)
    }
    pub fn integer(bytes: &'a [u8]) -> Self {
        Host(Type::Integer, bytes)
    }
    /// A COMP-3 item of so many digits, `scale` of them after the point.
    pub fn decimal(bytes: &'a [u8], digits: usize, scale: u32) -> Self {
        Host(Type::Decimal(digits, scale), bytes)
    }
}

impl<'a> Into<'a> {
    /// A PIC X(n) item.
    pub fn char(bytes: &'a mut [u8]) -> Self {
        Into(Type::Char(bytes.len()), bytes)
    }
    /// A group of a halfword length and a PIC X(n) item.
    pub fn varchar(bytes: &'a mut [u8]) -> Self {
        Into(Type::Varchar(bytes.len() - 2), bytes)
    }
    pub fn smallint(bytes: &'a mut [u8]) -> Self {
        Into(Type::Smallint, bytes)
    }
    pub fn integer(bytes: &'a mut [u8]) -> Self {
        Into(Type::Integer, bytes)
    }
    /// A COMP-3 item of so many digits, `scale` of them after the point.
    pub fn decimal(bytes: &'a mut [u8], digits: usize, scale: u32) -> Self {
        Into(Type::Decimal(digits, scale), bytes)
    }
}

/// The SQLCA, laid out as `sql/SQLCA.cpy` declares it (after IBM's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sqlca(pub [u8; Sqlca::LEN]);

impl Default for Sqlca {
    /// As a program's storage starts.
    fn default() -> Self {
        let mut s = Sqlca([0; Sqlca::LEN]);
        for text in [0..8, 18..96, 120..136] {
            s.0[text].fill(b' ');
        }
        s
    }
}

impl Sqlca {
    pub const LEN: usize = 136;

    pub fn code(&self) -> i32 {
        i32::from_be_bytes(self.0[12..16].try_into().expect("a fullword"))
    }
    /// SQLERRM: SQLERRML, a halfword, and SQLERRMC, PIC X(70).
    pub fn errm(&self) -> &[u8] {
        &self.0[16..88]
    }
    /// SQLERRD(n), n from 1.
    pub fn errd(&self, n: usize) -> i32 {
        let at = 92 + 4 * n;
        i32::from_be_bytes(self.0[at..at + 4].try_into().expect("a fullword"))
    }
    pub fn state(&self) -> &[u8] {
        &self.0[131..136]
    }

    fn set(&mut self, code: i32, tokens: &[&str], rows: i32, cut: bool) {
        *self = Sqlca::default();
        self.0[..8].copy_from_slice(b"SQLCA   ");
        self.0[8..12].copy_from_slice(&(Sqlca::LEN as i32).to_be_bytes());
        self.0[12..16].copy_from_slice(&code.to_be_bytes());
        let mut errm = Vec::new();
        for (n, token) in tokens.iter().enumerate() {
            if n > 0 {
                errm.push(0xFF);
            }
            errm.extend_from_slice(token.as_bytes());
        }
        errm.truncate(70);
        self.0[16..18].copy_from_slice(&(errm.len() as u16).to_be_bytes());
        self.0[18..18 + errm.len()].copy_from_slice(&errm);
        self.0[88..96].copy_from_slice(b"DSN     ");
        self.0[104..108].copy_from_slice(&rows.to_be_bytes());
        if cut {
            self.0[120] = b'W';
            self.0[121] = b'W';
        }
        let state = match code {
            0 if cut => "01004",
            0 => "00000",
            100 => "02000",
            -302 => "22001",
            -304 => "22003",
            -305 => "22002",
            -310 => "22023",
            -311 => "22501",
            -407 => "23502",
            -501 => "24501",
            -502 => "24502",
            -530 => "23503",
            -531 | -532 => "23504",
            -803 => "23505",
            -811 => "21000",
            -904 => "57011",
            -911 => "40001",
            -923 => "57015",
            -20448 => "22007",
            other => unreachable!("SQLCODE {other}"),
        };
        self.0[131..136].copy_from_slice(state.as_bytes());
    }
}

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub ty: Type,
    pub key: bool,
    pub nullable: bool,
}

/// A foreign key: this table's columns, and the parent's they are of.
#[derive(Clone, Debug)]
pub struct Foreign {
    pub name: String,
    pub columns: Vec<String>,
    pub parent: String,
    pub parents: Vec<String>,
}

type Row = Vec<Value>;

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub foreign: Vec<Foreign>,
    /// By primary key; None for a table that is stopped.
    rows: Option<BTreeMap<Vec<Vec<u8>>, Row>>,
}

impl Table {
    fn column(&self, name: &str) -> usize {
        self.columns
            .iter()
            .position(|c| c.name == name)
            .unwrap_or_else(|| panic!("{} has no column {name}", self.name))
    }

    /// The table's name without its schema.
    pub fn short(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    fn key(&self, row: &Row) -> Vec<Vec<u8>> {
        let columns = self.columns.iter().zip(row).filter(|(c, _)| c.key);
        columns.map(|(c, v)| sortable(c.ty, v)).collect()
    }

    fn width(&self) -> usize {
        self.columns.iter().map(|c| c.ty.width()).sum()
    }

    /// Rows from an image: each as its DCLGEN declaration holds it, end to
    /// end.
    fn load(&mut self, image: &[u8]) -> Result<(), String> {
        let width = self.width();
        if width == 0 || !image.len().is_multiple_of(width) {
            return Err(format!(
                "{}: {} bytes, not whole rows",
                self.name,
                image.len()
            ));
        }
        let mut rows = BTreeMap::new();
        for record in image.chunks(width) {
            let (mut row, mut at) = (Row::new(), 0);
            for c in &self.columns {
                let bytes = &record[at..at + c.ty.width()];
                at += bytes.len();
                let value = c.ty.read(bytes);
                row.push(value.map_err(|e| format!("{} {}: SQLCODE {e}", self.name, c.name))?);
            }
            if rows.insert(self.key(&row), row).is_some() {
                return Err(format!("{}: two rows with one key", self.name));
            }
        }
        self.rows = Some(rows);
        Ok(())
    }

    /// The rows in primary key order, as `load` takes them; None for a
    /// table that is stopped.
    pub fn image(&self) -> Option<Vec<u8>> {
        let rows = self.rows.as_ref()?;
        let mut out = Vec::new();
        for row in rows.values() {
            for (c, v) in self.columns.iter().zip(row) {
                let mut bytes = vec![b' '; c.ty.width()];
                c.ty.write(v, &mut bytes);
                out.extend(bytes);
            }
        }
        Some(out)
    }
}

/// Bytes that sort as the value does.
fn sortable(ty: Type, value: &Value) -> Vec<u8> {
    match value {
        Value::Null => vec![0xFF; 40],
        Value::Number(v, _) => ((*v as u128) ^ (1 << 127)).to_be_bytes().to_vec(),
        Value::Text(t) => {
            let mut t = t.clone();
            if let Type::Varchar(n) = ty {
                t.resize(n, b' ');
            }
            t
        }
    }
}

struct Cursor {
    rows: std::vec::IntoIter<Row>,
}

/// What else is going on in Db2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Around {
    #[default]
    Nothing,
    /// Another application holds a share lock on every table.
    Locked,
    /// Db2 is not there.
    Down,
}

/// The database: its tables, and the program's unit of work.
#[derive(Default)]
pub struct Db {
    tables: BTreeMap<String, Table>,
    /// The tables' rows at the last commit.
    committed: BTreeMap<String, Table>,
    cursors: BTreeMap<String, Cursor>,
    pub around: Around,
    /// CURRENT DATE: `YYYY-MM-DD`.
    pub today: String,
    pub sqlca: Sqlca,
}

/// Why a statement did not work: its SQLCODE and its message's tokens.
struct Failed(i32, Vec<String>);

const RID: &str = "0000000201";
/// Reason codes and the type of a table space, as Db2 names them.
const STOPPED: &str = "00C90081";
const TIMEOUT: &str = "00C9008E";
const TABLE_SPACE: &str = "00000200";

fn failed<T>(code: i32, tokens: &[&str]) -> Result<T, Failed> {
    Err(Failed(code, tokens.iter().map(|t| t.to_string()).collect()))
}

/// Text for the log: printable ASCII as it is, anything else `\xNN`.
fn show(value: &Value) -> String {
    match value {
        Value::Null => "NULL".into(),
        Value::Number(v, 0) => v.to_string(),
        Value::Number(v, scale) => {
            let digits = format!("{:0width$}", v.abs(), width = *scale as usize + 1);
            let (whole, part) = digits.split_at(digits.len() - *scale as usize);
            format!("{}{whole}.{part}", if *v < 0 { "-" } else { "" })
        }
        Value::Text(t) => {
            let mut out = String::from("\"");
            for &b in t {
                if (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\' {
                    out.push(b as char);
                } else {
                    let _ = write!(out, "\\x{b:02X}");
                }
            }
            out + "\""
        }
    }
}

/// A statement's values: its host variables, and the date.
struct Given<'a> {
    hosts: Vec<Value>,
    today: &'a str,
}

impl Given<'_> {
    fn value(&self, x: &Expr, row: Option<(&Table, &Row)>) -> Result<Value, Failed> {
        Ok(match x {
            Expr::Column(name) => {
                let (table, row) = row.unwrap_or_else(|| panic!("no column {name} here"));
                row[table.column(name)].clone()
            }
            Expr::Host(n) => self.hosts[*n].clone(),
            Expr::Text(t) => Value::Text(t.clone()),
            Expr::Integer(n) => Value::Number(*n, 0),
            Expr::CurrentDate => Value::Text(self.today.as_bytes().to_vec()),
            Expr::Trim(x) => match self.value(x, row)? {
                Value::Text(t) => {
                    let start = t.iter().take_while(|&&b| b == b' ').count();
                    let end = t.iter().rposition(|&b| b != b' ').map_or(start, |n| n + 1);
                    Value::Text(t[start..end].to_vec())
                }
                other => other,
            },
            Expr::TimestampFormat(x, format) => match self.value(x, row)? {
                Value::Text(t) => match timestamp(&t, format, self.today) {
                    Some(t) => Value::Text(t.into_bytes()),
                    None => return failed(-20448, &[&String::from_utf8_lossy(&t), format]),
                },
                other => other,
            },
        })
    }

    /// SQL's three values: None is unknown, for a comparison with a NULL.
    fn holds(&self, c: &Condition, table: &Table, row: &Row) -> Result<Option<bool>, Failed> {
        Ok(match c {
            Condition::Compare(relation, a, b) => {
                let a = self.value(a, Some((table, row)))?;
                let b = self.value(b, Some((table, row)))?;
                compare(&a, &b).map(|order| match relation {
                    Relation::Equal => order.is_eq(),
                    Relation::NotEqual => order.is_ne(),
                    Relation::Less => order.is_lt(),
                    Relation::LessOrEqual => order.is_le(),
                    Relation::Greater => order.is_gt(),
                    Relation::GreaterOrEqual => order.is_ge(),
                })
            }
            Condition::Like(a, b) => {
                let a = self.value(a, Some((table, row)))?;
                let b = self.value(b, Some((table, row)))?;
                match (a, b) {
                    (Value::Text(a), Value::Text(b)) => Some(like(&a, &b)),
                    (Value::Null, _) | (_, Value::Null) => None,
                    _ => panic!("LIKE on a number"),
                }
            }
            Condition::And(a, b) => {
                match (self.holds(a, table, row)?, self.holds(b, table, row)?) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                }
            }
            Condition::Or(a, b) => match (self.holds(a, table, row)?, self.holds(b, table, row)?) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            Condition::Not(c) => self.holds(c, table, row)?.map(|b| !b),
        })
    }

    fn chosen(&self, filter: &Option<Condition>, table: &Table) -> Result<Vec<Row>, Failed> {
        let mut out = Vec::new();
        for row in table.rows.iter().flat_map(|r| r.values()) {
            let here = match filter {
                Some(c) => self.holds(c, table, row)? == Some(true),
                None => true,
            };
            if here {
                out.push(row.clone());
            }
        }
        Ok(out)
    }

    // -- the statement as the log shows it, its host variables' values in it

    fn expr(&self, x: &Expr) -> String {
        match x {
            Expr::Column(name) => name.clone(),
            Expr::Host(n) => show(&self.hosts[*n]),
            Expr::Text(t) => show(&Value::Text(t.clone())),
            Expr::Integer(n) => n.to_string(),
            Expr::CurrentDate => "CURRENT DATE".into(),
            Expr::Trim(x) => format!("TRIM({})", self.expr(x)),
            Expr::TimestampFormat(x, format) => {
                format!("TIMESTAMP_FORMAT({}, {format:?})", self.expr(x))
            }
        }
    }

    fn condition(&self, c: &Condition) -> String {
        match c {
            Condition::Compare(r, a, b) => {
                format!("{} {} {}", self.expr(a), r.sign(), self.expr(b))
            }
            Condition::Like(a, b) => format!("{} LIKE {}", self.expr(a), self.expr(b)),
            Condition::And(a, b) => format!("({} AND {})", self.condition(a), self.condition(b)),
            Condition::Or(a, b) => format!("({} OR {})", self.condition(a), self.condition(b)),
            Condition::Not(c) => format!("NOT {}", self.condition(c)),
        }
    }

    fn filter(&self, filter: &Option<Condition>) -> String {
        match filter {
            Some(c) => format!(" WHERE {}", self.condition(c)),
            None => String::new(),
        }
    }

    fn query(&self, q: &Query) -> String {
        let item = |i: &Item| match i {
            Item::Count => "COUNT(*)".to_string(),
            Item::Of(x) => self.expr(x),
        };
        let items: Vec<String> = q.items.iter().map(item).collect();
        let mut out = format!("SELECT {} FROM {}", items.join(", "), q.table);
        out += &self.filter(&q.filter);
        for (n, (column, descending)) in q.order.iter().enumerate() {
            out += if n == 0 { " ORDER BY " } else { ", " };
            out += column;
            out += if *descending { " DESC" } else { "" };
        }
        if let Some(n) = q.first {
            let _ = write!(out, " FETCH FIRST {n} ROWS ONLY");
        }
        out
    }

    fn statement(&self, s: &Statement) -> String {
        match s {
            Statement::Select(q) => self.query(q),
            Statement::Insert {
                table,
                columns,
                values,
            } => {
                let each = columns.iter().zip(values);
                let each: Vec<String> =
                    each.map(|(c, v)| format!("{c}={}", self.expr(v))).collect();
                format!("INSERT INTO {table} {}", each.join(" "))
            }
            Statement::Update {
                table,
                sets,
                filter,
            } => {
                let each = sets.iter().map(|(c, v)| format!("{c}={}", self.expr(v)));
                let each: Vec<String> = each.collect();
                format!(
                    "UPDATE {table} SET {}{}",
                    each.join(", "),
                    self.filter(filter)
                )
            }
            Statement::Delete { table, filter } => {
                format!("DELETE FROM {table}{}", self.filter(filter))
            }
            Statement::Open(cursor, q) => format!("OPEN {cursor} FOR {}", self.query(q)),
            Statement::Fetch(cursor) => format!("FETCH {cursor}"),
            Statement::Close(cursor) => format!("CLOSE {cursor}"),
            Statement::Commit => "COMMIT".into(),
            Statement::Rollback => "ROLLBACK".into(),
        }
    }
}

fn compare(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Null, _) | (_, Value::Null) => None,
        (Value::Text(a), Value::Text(b)) => {
            let n = a.len().max(b.len());
            let pad = |t: &[u8]| {
                let mut t = t.to_vec();
                t.resize(n, b' ');
                t
            };
            Some(pad(a).cmp(&pad(b)))
        }
        (Value::Number(a, sa), Value::Number(b, sb)) => {
            Some((a * 10i128.pow(*sb)).cmp(&(b * 10i128.pow(*sa))))
        }
        _ => panic!("{a:?} compared with {b:?}"),
    }
}

/// `%` is any characters, `_` one.
fn like(text: &[u8], pattern: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'%', rest)) => (0..=text.len()).any(|n| like(&text[n..], rest)),
        Some((b'_', rest)) => !text.is_empty() && like(&text[1..], rest),
        Some((b, rest)) => text.first() == Some(b) && like(&text[1..], rest),
    }
}

/// `TIMESTAMP_FORMAT`: `YYYY-MM-DD-HH.MM.SS.NNNNNN`, or None for a string
/// the format does not fit. A two-digit year is in the current century.
fn timestamp(text: &[u8], format: &str, today: &str) -> Option<String> {
    const PARTS: [(&str, usize); 8] = [
        ("NNNNNN", 6),
        ("HH24", 3),
        ("YYYY", 0),
        ("YY", 0),
        ("MM", 1),
        ("DD", 2),
        ("MI", 4),
        ("SS", 5),
    ];
    let text = std::str::from_utf8(text).ok()?.trim_matches(' ');
    let (mut found, mut at, mut f) = ([0u32; 7], 0, format);
    while let Some(c) = f.chars().next() {
        if let Some((name, n)) = PARTS.iter().find(|(name, _)| f.starts_with(name)) {
            let digits = if *name == "HH24" { 2 } else { name.len() };
            let part = text.get(at..at + digits)?;
            if !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            found[*n] = part.parse().ok()?;
            if *name == "YY" {
                found[*n] += today.get(..2)?.parse::<u32>().ok()? * 100;
            }
            at += digits;
            f = &f[name.len()..];
        } else if text[at..].starts_with(c) && c.is_ascii() {
            at += 1;
            f = &f[1..];
        } else {
            return None;
        }
    }
    let [y, mo, d, h, mi, s, n] = found;
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let last = match mo {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let good = at == text.len() && (1..=12).contains(&mo) && (1..=last).contains(&d);
    (good && y > 0 && h < 24 && mi < 60 && s < 60)
        .then(|| format!("{y:04}-{mo:02}-{d:02}-{h:02}.{mi:02}.{s:02}.{n:06}"))
}

impl Db {
    /// The database's definition, a line for each table, column and foreign
    /// key, and one for what else is going on in Db2:
    ///
    /// ```text
    /// table CARDDEMO.T T.IMG     its name and its image, - if it is stopped
    /// column C CHAR 2 key        the last table's: key, null or required
    /// foreign F C1,C2 PARENT P1,P2
    /// db2 locked                 or down
    /// ```
    ///
    /// `image` reads an image by its name.
    pub fn parse(
        text: &str,
        image: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Db, String> {
        let names = |w: &str| w.split(',').map(str::to_string).collect::<Vec<_>>();
        let mut db = Db::default();
        let mut tables: Vec<(Table, String)> = Vec::new();
        for line in text.lines() {
            let bad = || format!("the database's definition: {line}");
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                [] => {}
                ["db2", "locked"] => db.around = Around::Locked,
                ["db2", "down"] => db.around = Around::Down,
                ["table", name, file] => {
                    let table = Table {
                        name: name.to_string(),
                        ..Table::default()
                    };
                    tables.push((table, file.to_string()));
                }
                ["column", name, ty @ .., how] => {
                    let column = Column {
                        name: name.to_string(),
                        ty: Type::parse(ty).ok_or_else(bad)?,
                        key: *how == "key",
                        nullable: *how == "null",
                    };
                    tables.last_mut().ok_or_else(bad)?.0.columns.push(column);
                }
                ["foreign", name, columns, parent, parents] => {
                    let foreign = Foreign {
                        name: name.to_string(),
                        columns: names(columns),
                        parent: parent.to_string(),
                        parents: names(parents),
                    };
                    tables.last_mut().ok_or_else(bad)?.0.foreign.push(foreign);
                }
                _ => return Err(bad()),
            }
        }
        for (mut table, file) in tables {
            if file != "-" {
                table.load(&image(&file)?)?;
            }
            db.tables.insert(table.name.clone(), table);
        }
        db.committed = db.tables.clone();
        Ok(db)
    }

    pub fn tables(&self) -> impl Iterator<Item = &Table> {
        self.tables.values()
    }

    /// A task or a run starts: its SQLCA is as its storage starts.
    pub fn start(&mut self) {
        self.sqlca = Sqlca::default();
    }

    pub fn commit(&mut self) {
        self.committed = self.tables.clone();
        self.cursors.clear();
    }

    pub fn rollback(&mut self) {
        self.tables = self.committed.clone();
        self.cursors.clear();
    }

    /// Run one statement: `hosts` are the values of its `?`s, `into` where a
    /// SELECT's or a FETCH's row goes. The SQLCA (`sqlca`) says how it went;
    /// the line returned says so for a log.
    ///
    /// Panics on SQL the model does not take.
    pub fn execute(&mut self, text: &str, hosts: &[Host], into: &mut [Into]) -> String {
        let statement = parse(text).unwrap_or_else(|why| panic!("{why}, in {text}"));
        let mut given = Given {
            hosts: Vec::new(),
            today: &self.today.clone(),
        };
        let mut unread = None;
        for (n, Host(ty, bytes)) in hosts.iter().enumerate() {
            given.hosts.push(ty.read(bytes).unwrap_or_else(|code| {
                unread.get_or_insert(Failed(code, vec![format!("{:03}", n + 1)]));
                Value::Null
            }));
        }
        let mut line = format!("SQL {}", given.statement(&statement));
        let done = match (self.around, unread) {
            (Around::Down, _) => failed(-923, &["Db2 - CICS attachment not up"]),
            (_, Some(why)) => Err(why),
            (_, None) => self.perform(statement, &given),
        };
        let mut rows = 0;
        let mut cut = false;
        let stored = match done {
            Ok(Done::Row(row)) => Self::store(&row, into).map(|c| {
                cut = c;
                for value in &row {
                    let _ = write!(line, " {}", show(value));
                }
                0
            }),
            Ok(Done::Changed(n)) => {
                rows = n;
                Ok(if n == 0 { 100 } else { 0 })
            }
            Ok(Done::NoRow) => Ok(100),
            Ok(Done::Nothing) => Ok(0),
            Err(why) => Err(why),
        };
        match stored {
            Ok(code) => self.sqlca.set(code, &[], rows, cut),
            Err(Failed(code, tokens)) => {
                let tokens: Vec<&str> = tokens.iter().map(String::as_str).collect();
                if code == -911 {
                    self.rollback();
                    rows = i32::from_str_radix(TIMEOUT, 16).expect("a reason code");
                }
                self.sqlca.set(code, &tokens, rows, false);
            }
        }
        let _ = write!(line, " sqlcode={}", self.sqlca.code());
        line
    }

    /// A row into host variables; whether one was cut short.
    fn store(row: &Row, into: &mut [Into]) -> Result<bool, Failed> {
        assert_eq!(row.len(), into.len(), "a host variable for each column");
        let mut cut = false;
        for (value, Into(ty, bytes)) in row.iter().zip(into) {
            let fits = match ty.fit(value) {
                Ok(Value::Null) => return failed(-305, &["001"]),
                Ok(v) => v,
                Err(true) => {
                    cut = true;
                    let (Value::Text(t), Type::Char(n) | Type::Varchar(n)) = (value, *ty) else {
                        panic!("{value:?} does not go into {ty:?}");
                    };
                    Value::Text(t[..n].to_vec())
                }
                Err(false) => return failed(-304, &["001"]),
            };
            ty.write(&fits, bytes);
        }
        Ok(cut)
    }

    /// The table a statement is on, if it can be used that way.
    fn table(&self, name: &str, change: bool) -> Result<&Table, Failed> {
        let table = self.tables.get(name);
        let table = table.unwrap_or_else(|| panic!("no table {name}"));
        if table.rows.is_none() {
            return failed(-904, &[STOPPED, TABLE_SPACE, name]);
        }
        if change && self.around == Around::Locked {
            return failed(-911, &[TIMEOUT, TABLE_SPACE, name]);
        }
        Ok(table)
    }

    fn perform(&mut self, statement: Statement, given: &Given) -> Result<Done, Failed> {
        match statement {
            Statement::Select(q) => {
                let mut rows = self.select(&q, given)?;
                match rows.len() {
                    0 => Ok(Done::NoRow),
                    1 => Ok(Done::Row(rows.remove(0))),
                    _ => failed(-811, &[]),
                }
            }
            Statement::Open(cursor, q) => {
                if self.cursors.contains_key(&cursor) {
                    return failed(-502, &[]);
                }
                let rows = self.select(&q, given)?.into_iter();
                self.cursors.insert(cursor, Cursor { rows });
                Ok(Done::Nothing)
            }
            Statement::Fetch(cursor) => match self.cursors.get_mut(&cursor) {
                Some(open) => Ok(open.rows.next().map_or(Done::NoRow, Done::Row)),
                None => failed(-501, &[]),
            },
            Statement::Close(cursor) => match self.cursors.remove(&cursor) {
                Some(_) => Ok(Done::Nothing),
                None => failed(-501, &[]),
            },
            Statement::Commit => {
                self.commit();
                Ok(Done::Nothing)
            }
            Statement::Rollback => {
                self.rollback();
                Ok(Done::Nothing)
            }
            Statement::Insert {
                table,
                columns,
                values,
            } => {
                let t = self.table(&table, true)?;
                let mut row = vec![Value::Null; t.columns.len()];
                for (column, x) in columns.iter().zip(&values) {
                    let n = t.column(column);
                    row[n] = Self::hold(&t.columns[n], &given.value(x, None)?)?;
                }
                if let Some(c) = t.columns.iter().zip(&row).find(|(c, v)| lacks(c, v)) {
                    return failed(-407, &[&c.0.name]);
                }
                self.parents_of(t, &row)?;
                let key = t.key(&row);
                let rows = self.rows(&table);
                if rows.contains_key(&key) {
                    return failed(-803, &[&table, RID]);
                }
                rows.insert(key, row);
                Ok(Done::Changed(1))
            }
            Statement::Update {
                table,
                sets,
                filter,
            } => {
                let t = self.table(&table, true)?;
                let mut changed = Vec::new();
                for old in given.chosen(&filter, t)? {
                    let mut new = old.clone();
                    for (column, x) in &sets {
                        let n = t.column(column);
                        new[n] = Self::hold(&t.columns[n], &given.value(x, Some((t, &old)))?)?;
                        if lacks(&t.columns[n], &new[n]) {
                            return failed(-407, &[column]);
                        }
                    }
                    self.parents_of(t, &new)?;
                    if t.key(&old) != t.key(&new) {
                        if let Some(name) = self.child_of(t, &old) {
                            return failed(-531, &[&name]);
                        }
                    }
                    changed.push((t.key(&old), t.key(&new), new));
                }
                let mut rows = t.rows.clone().expect("a table that is there");
                for (old, _, _) in &changed {
                    rows.remove(old);
                }
                let count = changed.len();
                for (_, key, row) in changed {
                    if rows.insert(key, row).is_some() {
                        return failed(-803, &[&table, RID]);
                    }
                }
                *self.rows(&table) = rows;
                Ok(Done::Changed(count as i32))
            }
            Statement::Delete { table, filter } => {
                let t = self.table(&table, true)?;
                let gone = given.chosen(&filter, t)?;
                for row in &gone {
                    if let Some(name) = self.child_of(t, row) {
                        return failed(-532, &[&name, RID]);
                    }
                }
                let keys: Vec<_> = gone.iter().map(|row| t.key(row)).collect();
                for key in &keys {
                    self.rows(&table).remove(key);
                }
                Ok(Done::Changed(keys.len() as i32))
            }
        }
    }

    fn rows(&mut self, table: &str) -> &mut BTreeMap<Vec<Vec<u8>>, Row> {
        let rows = self.tables.get_mut(table).and_then(|t| t.rows.as_mut());
        rows.expect("a table that is there")
    }

    /// `value` as a column holds it.
    fn hold(column: &Column, value: &Value) -> Result<Value, Failed> {
        match column.ty.fit(value) {
            Ok(v) => Ok(v),
            Err(_) => failed(-302, &[&column.name]),
        }
    }

    fn select(&self, q: &Query, given: &Given) -> Result<Vec<Row>, Failed> {
        // SYSIBM.SYSDUMMY1 is one row, of which nobody reads a column.
        let dummy = Table {
            name: "SYSIBM.SYSDUMMY1".into(),
            rows: Some([(Vec::new(), Row::new())].into()),
            ..Table::default()
        };
        let table = if q.table == dummy.name {
            &dummy
        } else {
            self.table(&q.table, false)?
        };
        let mut rows = given.chosen(&q.filter, table)?;
        if q.items.contains(&Item::Count) {
            assert_eq!(q.items.len(), 1, "COUNT and a column");
            return Ok(vec![vec![Value::Number(rows.len() as i128, 0)]]);
        }
        for (column, descending) in q.order.iter().rev() {
            let n = table.column(column);
            let ty = table.columns[n].ty;
            rows.sort_by(|a, b| {
                let order = sortable(ty, &a[n]).cmp(&sortable(ty, &b[n]));
                if *descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        rows.truncate(q.first.unwrap_or(usize::MAX));
        let mut out = Vec::new();
        for row in &rows {
            let mut picked = Row::new();
            for item in &q.items {
                if let Item::Of(x) = item {
                    picked.push(given.value(x, Some((table, row)))?);
                }
            }
            out.push(picked);
        }
        Ok(out)
    }

    /// Whether every foreign key of a row has its parent.
    fn parents_of(&self, table: &Table, row: &Row) -> Result<(), Failed> {
        for f in &table.foreign {
            let has = |(_, parent): &(&Table, &Row)| {
                let pairs = f.columns.iter().zip(&f.parents);
                pairs.clone().all(|(c, p)| {
                    let at = self.tables[&f.parent].column(p);
                    compare(&row[table.column(c)], &parent[at]).is_none_or(|o| o.is_eq())
                })
            };
            let parent = &self.tables[&f.parent];
            let mut rows = parent.rows.iter().flat_map(|r| r.values());
            if !rows.any(|r| has(&(parent, r))) {
                return failed(-530, &[&f.name]);
            }
        }
        Ok(())
    }

    /// The foreign key by which another row depends on this one, if any.
    fn child_of(&self, table: &Table, row: &Row) -> Option<String> {
        for child in self.tables.values() {
            for f in child.foreign.iter().filter(|f| f.parent == table.name) {
                let depends = |r: &Row| {
                    f.columns.iter().zip(&f.parents).all(|(c, p)| {
                        let order = compare(&r[child.column(c)], &row[table.column(p)]);
                        order.is_some_and(|o| o.is_eq())
                    })
                };
                if child.rows.iter().flat_map(|r| r.values()).any(depends) {
                    return Some(f.name.clone());
                }
            }
        }
        None
    }
}

enum Done {
    Nothing,
    Row(Row),
    NoRow,
    /// So many rows; none is +100.
    Changed(i32),
}

fn lacks(column: &Column, value: &Value) -> bool {
    !column.nullable && *value == Value::Null
}

#[cfg(test)]
mod tests;
