//! A session: the region's definitions, its files, and the terminal's
//! inputs, one directive a line, as `cobcrab.cics` writes them:
//!
//! ```text
//! now 2022 07 19 01 02 03
//! applid CARDDEMO
//! sysid CICS
//! program COSGN00C                  a program in the session
//! elsewhere COMEN01C                a program in the region, not in the session
//! transaction CC00 COSGN00C
//! dataset USRSEC 80 0 8 USRSEC.IMG  name, record length, key offset and length, image
//! recoverable USRSEC                a data set SYNCPOINT ROLLBACK backs out
//! fault READ 2 NOTOPEN              the second READ fails with a condition
//! abend LINK 1 AFCR                 the program of the first LINK abends
//! child 2 LATE                      the second child task (RUN TRANSID) is not done in time;
//!                                   SECERROR, or the code it abends with
//! uctran                            the terminal's input is made upper case
//! path CXACAIX CCXREF 25 11         an alternate index's path: its base, key offset and length
//! map COSGN0A 316                   a map's input area and its length
//! field COSGN0A USERID 196 198 203 8    a field: where its L, F and I are, I's length
//! input CC00 ENTER                  a transaction typed (or -), and the AID key
//! start COADM01C ENTER 4343...       a program started with a commarea (hex; - for none)
//! type USERID 41444D494E303031      a field typed for that input, in hex
//! container CIPCREDCHANN CIPA 4355  a container of a child task's channel, for that input
//! begin CDRD 544D2020...            a task begun without a terminal, with this data (hex; -
//!                                   for none): START's, or MQ's trigger message, an MQTM
//! queue CARD.DEMO.ERROR             a local queue of the region's queue manager
//! message CARD.DEMO.IN 1 41 - 52 494E51   a message on it when the session starts, those
//!                                   put first first: MsgType, then in hex (- for none)
//!                                   MsgId, CorrelId, ReplyToQ and the data
//! fault MQGET 1 2016                the first MQGET fails with a reason, by its number
//! ```
//!
//! The lines `cobol_sql::Db::parse` takes (`table`, `column`, `foreign`,
//! `db2`) define the region's Db2 tables.
//!
//! Lines that begin with `dli` define its IMS database: `dli psb PSBPAUTB`, `dli
//! image PAUTSUM0 PAUTSUM0.IMG`, and what `cobol_ims::Database::new` reads. `fault
//! DLI.GU 2 BA` makes the second GU fail with a status.
//!
//! A data set's image is its records, end to end.

use crate::mq::Message;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub struct Dataset {
    pub name: String,
    pub reclen: usize,
    pub keyoff: usize,
    pub keylen: usize,
    pub records: Vec<u8>,
}

/// The path of an alternate index: `base`'s records by another key, which
/// need not be unique.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub base: String,
    pub keyoff: usize,
    pub keylen: usize,
}

#[derive(Clone, Debug, Default)]
pub struct MapField {
    pub name: String,
    pub l: usize,
    pub f: usize,
    pub i: usize,
    pub len: usize,
    /// What is typed goes to the right of the field (JUSTIFY=RIGHT, NUM).
    pub right: bool,
    /// Zeros, not blanks, fill the rest of it.
    pub zeros: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    pub name: String,
    pub len: usize,
    pub fields: Vec<MapField>,
}

/// What the terminal sends: a transaction typed on a clear screen (None:
/// the one the last task named in RETURN TRANSID), the AID key, and the
/// fields typed.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub transid: Option<Vec<u8>>,
    pub aid: String,
    pub fields: Vec<(String, Vec<u8>)>,
    /// A program started directly with this commarea (`start`), as an XCTL
    /// from a program outside the region would start it.
    pub start: Option<(String, Vec<u8>)>,
    /// The containers it is given, as a parent task gives its child: the
    /// channel, the name and the data of each.
    pub containers: Vec<(String, String, Vec<u8>)>,
    /// A task begun without a terminal, with this data (`begin`).
    pub data: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    /// Year, month, day, hour, minute, second.
    pub now: (u32, u32, u32, u32, u32, u32),
    pub applid: String,
    pub sysid: String,
    pub programs: BTreeSet<String>,
    /// Programs the region has and the session does not run.
    pub elsewhere: BTreeSet<String>,
    pub transactions: BTreeMap<String, String>,
    pub datasets: Vec<Dataset>,
    pub recoverable: BTreeSet<String>,
    /// The nth command of a kind (from 1) that fails, and its RESP.
    pub faults: BTreeMap<(String, usize), i32>,
    /// The nth LINK whose program abends before it does anything, and its
    /// code: an abend CICS or Db2 raises in it, as a deadlock's.
    pub abends: BTreeMap<usize, String>,
    /// The nth child task (RUN TRANSID) that does not end as it would:
    /// `LATE`, `SECERROR`, or the code it abends with before it does
    /// anything.
    pub children: BTreeMap<usize, String>,
    /// The terminal translates what is typed to upper case.
    pub uctran: bool,
    pub paths: BTreeMap<String, Path>,
    pub maps: BTreeMap<String, Map>,
    pub inputs: Vec<Input>,
    /// The queue manager's local queues, by name.
    pub queues: BTreeMap<String, Vec<Message>>,
    /// The database's definition and its tables' images, by their names.
    pub db: String,
    pub images: BTreeMap<String, Vec<u8>>,
    /// The region's IMS database.
    pub dli: crate::psb::Definition,
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err(format!("odd hex {text}"));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    // Howard Hinnant's algorithm: days since 1970-01-01.
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

impl Session {
    /// Parse a session; `image` reads a data set's image by its file name.
    pub fn parse(
        text: &str,
        image: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Session, String> {
        let mut s = Session::default();
        for (n, line) in text.lines().enumerate() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let bad = || format!("session line {}: {line}", n + 1);
            let num = |w: &str| w.parse::<usize>().map_err(|_| bad());
            match words.as_slice() {
                [] => {}
                ["now", y, mo, d, h, mi, sec] => {
                    let v: Vec<u32> = [y, mo, d, h, mi, sec]
                        .iter()
                        .map(|w| w.parse().map_err(|_| bad()))
                        .collect::<Result<_, _>>()?;
                    s.now = (v[0], v[1], v[2], v[3], v[4], v[5]);
                }
                ["applid", a] => s.applid = a.to_string(),
                ["sysid", a] => s.sysid = a.to_string(),
                ["program", p] => {
                    s.programs.insert(p.to_string());
                }
                ["elsewhere", p] => {
                    s.elsewhere.insert(p.to_string());
                }
                ["path", name, base, keyoff, keylen] => {
                    let path = Path {
                        base: base.to_string(),
                        keyoff: num(keyoff)?,
                        keylen: num(keylen)?,
                    };
                    s.paths.insert(name.to_string(), path);
                }
                ["transaction", t, p] => {
                    s.transactions.insert(t.to_string(), p.to_string());
                }
                ["dataset", name, reclen, keyoff, keylen, file] => {
                    let d = Dataset {
                        name: name.to_string(),
                        reclen: num(reclen)?,
                        keyoff: num(keyoff)?,
                        keylen: num(keylen)?,
                        records: image(file)?,
                    };
                    if d.reclen == 0 || !d.records.len().is_multiple_of(d.reclen) {
                        return Err(format!("{}: {file} is not whole records", bad()));
                    }
                    s.datasets.push(d);
                }
                ["recoverable", name] => {
                    s.recoverable.insert(name.to_string());
                }
                ["abend", "LINK", n, code] => {
                    s.abends.insert(num(n)?, code.to_string());
                }
                ["child", n, code] => {
                    s.children.insert(num(n)?, code.to_string());
                }
                ["uctran"] => s.uctran = true,
                ["fault", command, n, condition] => {
                    let resp = if let ("DLI", &[a, b]) = (
                        command.split('.').next().unwrap_or_default(),
                        condition.as_bytes(),
                    ) {
                        i32::from(u16::from_be_bytes([a, b]))
                    } else if command.starts_with("MQ") {
                        condition.parse().map_err(|_| bad())?
                    } else {
                        crate::resp::of(condition).ok_or_else(bad)?
                    };
                    s.faults.insert((command.to_string(), num(n)?), resp);
                }
                ["map", name, len] => {
                    let map = Map {
                        name: name.to_string(),
                        len: num(len)?,
                        fields: Vec::new(),
                    };
                    s.maps.insert(name.to_string(), map);
                }
                ["field", map, name, l, f, i, len, how @ ..] if how.len() < 2 => {
                    let how = how.first().copied().unwrap_or("left");
                    if !matches!(how, "left" | "left0" | "right" | "right0") {
                        return Err(bad());
                    }
                    let field = MapField {
                        name: name.to_string(),
                        l: num(l)?,
                        f: num(f)?,
                        i: num(i)?,
                        len: num(len)?,
                        right: how.starts_with("right"),
                        zeros: how.ends_with('0'),
                    };
                    s.maps.get_mut(*map).ok_or_else(bad)?.fields.push(field);
                }
                ["input", transid, aid] => s.inputs.push(Input {
                    transid: (*transid != "-").then(|| transid.as_bytes().to_vec()),
                    aid: aid.to_string(),
                    ..Input::default()
                }),
                ["start", program, aid, commarea] => s.inputs.push(Input {
                    aid: aid.to_string(),
                    start: Some((
                        program.to_string(),
                        unhex(commarea.trim_start_matches('-'))?,
                    )),
                    ..Input::default()
                }),
                ["begin", transid, data] => s.inputs.push(Input {
                    transid: Some(transid.as_bytes().to_vec()),
                    aid: "ENTER".into(),
                    data: Some(unhex(data.trim_start_matches('-'))?),
                    ..Input::default()
                }),
                ["queue", name] => {
                    s.queues.entry(name.to_string()).or_default();
                }
                ["message", queue, kind, msg_id, correl_id, reply_to, data] => {
                    let hex = |word: &str| unhex(word.trim_start_matches('-'));
                    let message = Message::new(
                        kind.parse().map_err(|_| bad())?,
                        &hex(msg_id)?,
                        &hex(correl_id)?,
                        &hex(reply_to)?,
                        &hex(data)?,
                    );
                    s.queues.get_mut(*queue).ok_or_else(bad)?.push(message);
                }
                ["container", channel, name, data] => {
                    let input = s.inputs.last_mut().ok_or_else(bad)?;
                    let (channel, name) = (channel.to_string(), name.to_string());
                    input.containers.push((channel, name, unhex(data)?));
                }
                ["type", field, value] => {
                    let input = s.inputs.last_mut().ok_or_else(bad)?;
                    input.fields.push((field.to_string(), unhex(value)?));
                }
                ["table" | "column" | "foreign" | "db2", ..] => {
                    if let ["table", _, file] = words.as_slice() {
                        if *file != "-" {
                            s.images.insert(file.to_string(), image(file)?);
                        }
                    }
                    s.db += line;
                    s.db.push('\n');
                }
                ["dli", "psb", name] => s.dli.psb = name.to_string(),
                ["dli", "image", segment, file] => {
                    s.dli.images.insert(segment.to_string(), image(file)?);
                }
                ["dli", ..] => {
                    s.dli.lines += line.trim_start().trim_start_matches("dli ");
                    s.dli.lines.push('\n');
                }
                _ => return Err(bad()),
            }
        }
        s.database()?;
        s.dli.open()?;
        Ok(s)
    }

    /// The database as the session starts.
    pub fn database(&self) -> Result<cobol_sql::Db, String> {
        let mut db = cobol_sql::Db::parse(&self.db, &|file| Ok(self.images[file].clone()))?;
        let (y, mo, d, ..) = self.now;
        db.today = format!("{y:04}-{mo:02}-{d:02}");
        Ok(db)
    }

    /// EIBDATE (0CYYDDD) and EIBTIME (0HHMMSS), as numbers.
    pub fn eib_date_time(&self) -> (u64, u64) {
        let (y, mo, d, h, mi, s) = self.now;
        let doy =
            days_from_civil(y as i64, mo as i64, d as i64) - days_from_civil(y as i64, 1, 1) + 1;
        let century = (y as u64 / 100).saturating_sub(19);
        let date = century * 100_000 + (y as u64 % 100) * 1000 + doy as u64;
        let time = h as u64 * 10_000 + mi as u64 * 100 + s as u64;
        (date, time)
    }

    /// ABSTIME: milliseconds since 1900-01-01 00:00.
    pub fn abstime(&self) -> u64 {
        let (y, mo, d, h, mi, s) = self.now;
        let days = days_from_civil(y as i64, mo as i64, d as i64) - days_from_civil(1900, 1, 1);
        ((days as u64 * 86_400) + h as u64 * 3600 + mi as u64 * 60 + s as u64) * 1000
    }
}
