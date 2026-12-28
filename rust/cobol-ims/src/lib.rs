//! X18: a model of the IMS databases CardDemo's programs use.
//!
//! GnuCOBOL has no IMS. `cobcrab.ims` turns each `EXEC DLI` into a call and
//! gives the program its PCBs, and the cobc build of the original issues its
//! DL/I calls to this model (through `cobol_cics::ffi`). A Rust port issues
//! the same calls to the same model, so a difference between the two is a
//! difference in the program, not in two databases.
//!
//! The model is not IMS. It covers the calls CardDemo issues, written from
//! IBM's IMS 13 application programming guides and its message and code
//! manuals, and nothing has checked it against IMS. Its choices:
//!
//! - one full-function database of a root segment and one type of dependent,
//!   each with a unique sequence field. They are held in memory in hierarchic
//!   order; keys are compared byte by byte, packed ones too;
//! - each PCB has a position and a parentage of its own. A GN that reaches
//!   the end is GB, and the next one starts over; a GNP needs the parentage a
//!   GU or GN set (GP); a GNP that finds nothing stays on the parent (GE);
//! - a GU command can ask for the first root whose key is greater than a value
//!   (`WHERE(key > value)`), which is how a program goes on after a CHKP. That
//!   needs roots in the order of their keys, as an index gives them (HIDAM);
//! - ROLB backs out what a batch program changed since its last CHKP, and the
//!   program goes on;
//! - DLET and REPL take the segment the last call on that PCB retrieved, and
//!   nothing else: any call between, one that finds nothing too, frees it
//!   (DJ). IBM says so of the calls and of the commands. A changed key is DA;
//! - an ISRT of a dependent goes under the parent it names, or under the one
//!   the PCB is on (GD if none); it is II if there is one of its key;
//! - CHKP commits, and every position is at the start again;
//! - a command (`EXEC DLI`) gives the program the status codes IBM lists for
//!   it. Any other ends the program: abend U1041 in a batch region, DHxx
//!   under CICS;
//! - a program that ends commits, whatever its return code; one that abends
//!   has its changes since the last CHKP backed out;
//! - a database without its data set: a call of a batch (DLI) region gets AI,
//!   and a BMP or a CICS task abends (U3303, DHBA);
//! - a run can make the nth call of a kind fail with a status (`fault`): AO,
//!   an I/O error, or for a command BA, which IBM gives only after an
//!   ACCEPT, and FH, a DEDB's;
//! - a GSAM PCB only writes: its data set is opened at the first ISRT and
//!   holds what was inserted, abend or not;
//! - in the PCB mask: the names, level, status, PROCOPT, number of segments
//!   and the key feedback, whose area keeps what a shorter key does not cover.

use std::collections::BTreeMap;
use std::ops::Bound;
use std::path::PathBuf;

mod batch;
mod pcb;

pub use batch::Ims;
pub use pcb::Ssa;

/// A status code, blanks when all went well.
pub type Status = [u8; 2];
pub const OK: Status = *b"  ";

/// Where a segment is: its root's key, and its own for a dependent. The
/// order of these is the hierarchic order.
type Place = (Vec<u8>, Option<Vec<u8>>);

/// A segment type, as the DBD defines it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub name: String,
    pub len: usize,
    /// Its sequence field: the name, and where it is.
    pub key: String,
    pub start: usize,
    pub key_len: usize,
}

impl Segment {
    fn key_of(&self, data: &[u8]) -> Vec<u8> {
        data[self.start..self.start + self.key_len].to_vec()
    }
}

/// What a PCB is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The I/O PCB, first in the list of a BMP or a CMPAT=YES PSB.
    Io,
    Database {
        /// May it insert, replace and delete (PROCOPT A)?
        updates: bool,
    },
    /// A sequential data set: its DD name and record length.
    Gsam(String, usize),
}

/// Where a PCB is in the database.
#[derive(Clone, Debug, PartialEq, Eq)]
enum At {
    Start,
    After(Place),
    Before(Place),
}

/// A PCB: what the PSB says of it, and where it has got.
#[derive(Clone, Debug)]
pub struct Pcb {
    pub name: String,
    pub kind: Kind,
    pub procopt: String,
    segments: i32,
    at: At,
    parent: Option<Place>,
    held: Option<Place>,
    /// Of the last call: the status, and the lowest segment it got to.
    status: Status,
    found: Option<Place>,
}

/// A call that retrieves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Get {
    Unique,
    /// A GU of the first root past a key.
    Past,
    Next,
    NextInParent,
}

/// A call to fail: its kind, which one, and the status it gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub call: String,
    pub nth: u32,
    pub status: Status,
}

/// The database and the PSB's PCBs.
#[derive(Clone, Debug)]
pub struct Database {
    pub root: Segment,
    pub child: Segment,
    pub pcbs: Vec<Pcb>,
    /// None: its data sets are not there.
    data: Option<BTreeMap<Place, Vec<u8>>>,
    committed: Option<BTreeMap<Place, Vec<u8>>>,
    faults: Vec<Fault>,
    issued: BTreeMap<String, u32>,
}

impl Database {
    /// From `cobcrab.ims`'s text: a line per segment type and per PCB.
    pub fn new(definition: &str) -> Result<Self, String> {
        let mut segments = Vec::new();
        let mut pcbs = Vec::new();
        for line in definition.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let number = |n: usize| words[n].parse().map_err(|_| format!("bad line {line}"));
            let (kind, name, procopt, count) = match words[..] {
                ["segment", name, _, key, _, _] => {
                    segments.push(Segment {
                        name: name.into(),
                        len: number(2)?,
                        key: key.into(),
                        start: number(4)?,
                        key_len: number(5)?,
                    });
                    continue;
                }
                ["pcb", "io"] => (Kind::Io, "", "", 0),
                ["pcb", "db", name, procopt] => {
                    let updates = procopt.starts_with('A');
                    (Kind::Database { updates }, name, procopt, 2)
                }
                ["pcb", "gsam", name, procopt, dd, _] => {
                    (Kind::Gsam(dd.into(), number(5)?), name, procopt, 0)
                }
                _ => return Err(format!("bad line {line}")),
            };
            pcbs.push(Pcb {
                name: name.into(),
                kind,
                procopt: procopt.into(),
                segments: count,
                at: At::Start,
                parent: None,
                held: None,
                status: OK,
                found: None,
            });
        }
        let [root, child] = <[Segment; 2]>::try_from(segments)
            .map_err(|s| format!("{} segment types, the model has 2", s.len()))?;
        Ok(Database {
            root,
            child,
            pcbs,
            data: None,
            committed: None,
            faults: Vec::new(),
            issued: BTreeMap::new(),
        })
    }

    /// Fill it: the roots, and the dependents each after its root's key. A
    /// dependent without its root cannot be in the database.
    pub fn load(&mut self, roots: &[u8], children: &[u8]) -> Result<(), String> {
        let mut data = BTreeMap::new();
        for r in roots.chunks(self.root.len) {
            if r.len() < self.root.len {
                return Err(format!("{}: a short segment", self.root.name));
            }
            data.insert((self.root.key_of(r), None), r.to_vec());
        }
        let n = self.root.key_len;
        for c in children.chunks(n + self.child.len) {
            if c.len() < n + self.child.len {
                return Err(format!("{}: a short segment", self.child.name));
            }
            let (parent, c) = c.split_at(n);
            if !data.contains_key(&(parent.to_vec(), None)) {
                return Err(format!("{}: a segment without a root", self.child.name));
            }
            let place = (parent.to_vec(), Some(self.child.key_of(c)));
            data.insert(place, c.to_vec());
        }
        self.committed = Some(data.clone());
        self.data = Some(data);
        Ok(())
    }

    /// As `load` takes it.
    pub fn unload(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        let data = self.data.as_ref()?;
        let (mut roots, mut children) = (Vec::new(), Vec::new());
        for ((root, child), bytes) in data {
            if child.is_none() {
                roots.extend(bytes);
            } else {
                children.extend(root);
                children.extend(bytes);
            }
        }
        Some((roots, children))
    }

    /// How long a GSAM PCB's records are; None for any other PCB.
    pub fn gsam(&self, pcb: usize) -> Option<usize> {
        match self.pcbs[pcb].kind {
            Kind::Gsam(_, len) => Some(len),
            _ => None,
        }
    }

    /// How long a segment is, its name padded to eight; 0 if not this
    /// database's.
    pub fn length(&self, name: &[u8]) -> usize {
        let named = |s: &&Segment| format!("{:8}", s.name).as_bytes() == name;
        [&self.root, &self.child]
            .into_iter()
            .find(named)
            .map_or(0, |s| s.len)
    }

    pub fn fail(&mut self, faults: Vec<Fault>) {
        self.faults = faults;
    }

    /// Whether its data sets are there.
    pub fn available(&self) -> bool {
        self.data.is_some()
    }

    /// The end of a unit of work: position and holds go with it.
    pub fn commit(&mut self) {
        self.committed.clone_from(&self.data);
        self.lose_position();
    }

    pub fn back_out(&mut self) {
        self.data.clone_from(&self.committed);
        self.lose_position();
    }

    fn lose_position(&mut self) {
        for p in &mut self.pcbs {
            (p.at, p.parent, p.held) = (At::Start, None, None);
        }
    }

    /// The status a run gives this call, the nth of its kind.
    fn fault(&mut self, pcb: usize, call: &str) -> Option<Status> {
        let n = self.issued.entry(call.into()).or_default();
        *n += 1;
        let mut faults = self.faults.iter();
        let status = faults.find(|f| f.call == call && f.nth == *n)?.status;
        if let Some(p) = self.pcbs.get_mut(pcb) {
            (p.status, p.held) = (status, None);
        }
        Some(status)
    }

    /// A command: what `path` names, the parent of an ISRT first, and the
    /// status. `Err`: one the program does not get, which ends it.
    pub fn command(
        &mut self,
        name: &str,
        pcb: usize,
        path: &[Ssa],
        area: &mut [u8],
    ) -> Result<Status, Status> {
        let n = pcb.wrapping_sub(1);
        if let Some(status) = self.fault(n, name) {
            return Self::given(name, status);
        }
        let status = match path {
            [above @ .., on] => {
                let (segment, key) = (on.segment.as_str(), on.key.as_deref());
                let parent = above.last().and_then(|s| s.key.as_deref());
                assert!(
                    !on.past || name == "GU",
                    "{name} past a key: not in the model"
                );
                match name {
                    "GU" if on.past => self.get(n, Get::Past, segment, key, area, true),
                    "GU" => self.get(n, Get::Unique, segment, key, area, true),
                    "GN" => self.get(n, Get::Next, segment, key, area, true),
                    "GNP" => self.get(n, Get::NextInParent, segment, key, area, true),
                    "ISRT" => self.insert(n, parent, segment, area),
                    "REPL" => self.replace(n, segment, area),
                    "DLET" => self.delete(n, segment, area),
                    _ => panic!("EXEC DLI {name} is not in the model of IMS"),
                }
            }
            [] => {
                match name {
                    "CHKP" => self.commit(),
                    "ROLB" => self.back_out(),
                    _ => panic!("EXEC DLI {name} names no segment"),
                }
                OK
            }
        };
        Self::given(name, status)
    }

    /// A command that fails with `status` before it does anything: as
    /// `command` gives it.
    pub fn failed(&mut self, name: &str, pcb: usize, status: Status) -> Result<Status, Status> {
        let p = &mut self.pcbs[pcb - 1];
        (p.status, p.held) = (status, None);
        Self::given(name, status)
    }

    fn given(name: &str, status: Status) -> Result<Status, Status> {
        if Self::returned(name, status) {
            Ok(status)
        } else {
            Err(status)
        }
    }

    fn done(&mut self, pcb: usize, status: Status, found: Option<Place>) -> Status {
        let p = &mut self.pcbs[pcb];
        (p.status, p.found) = (status, found);
        status
    }

    fn segment(&self, name: &str) -> Option<bool> {
        match name {
            n if n == self.root.name => Some(true),
            n if n == self.child.name => Some(false),
            _ => None,
        }
    }

    /// GU, GN or GNP of one segment type, for a key if given: the segment
    /// goes to the start of `into`, and is held for a DLET or REPL if asked.
    pub fn get(
        &mut self,
        pcb: usize,
        call: Get,
        segment: &str,
        key: Option<&[u8]>,
        into: &mut [u8],
        hold: bool,
    ) -> Status {
        let p = &mut self.pcbs[pcb];
        p.held = None;
        let (at, parent) = (p.at.clone(), p.parent.clone());
        let Some(is_root) = self.segment(segment) else {
            return self.done(pcb, *b"AC", None);
        };
        let Some(data) = &self.data else {
            return self.done(pcb, *b"AI", None);
        };
        match (call, is_root, key) {
            (Get::Unique, true, Some(key)) => {
                let place = (key.to_vec(), None);
                let Some(found) = data.get(&place) else {
                    let p = &mut self.pcbs[pcb];
                    (p.at, p.parent) = (At::After(place), None);
                    return self.done(pcb, *b"GE", None);
                };
                into[..found.len()].copy_from_slice(found);
                self.got(pcb, call, place, hold)
            }
            (Get::Past, true, Some(key)) => {
                let after = (Bound::Excluded((key.to_vec(), None)), Bound::Unbounded);
                let mut after = data.range(after);
                let Some((place, found)) = after.find(|((_, child), _)| child.is_none()) else {
                    let p = &mut self.pcbs[pcb];
                    (p.at, p.parent) = (At::After((vec![0xFF; key.len()], None)), None);
                    return self.done(pcb, *b"GE", None);
                };
                into[..found.len()].copy_from_slice(found);
                let place = place.clone();
                self.got(pcb, call, place, hold)
            }
            (Get::Next, true, None) => {
                let from = match &at {
                    At::Start => Bound::Unbounded,
                    At::After(place) => Bound::Excluded(place),
                    At::Before(place) => Bound::Included(place),
                };
                let mut after = data.range((from, Bound::Unbounded));
                let Some((place, found)) = after.find(|((_, child), _)| child.is_none()) else {
                    let p = &mut self.pcbs[pcb];
                    (p.at, p.parent) = (At::Start, None);
                    return self.done(pcb, *b"GB", None);
                };
                into[..found.len()].copy_from_slice(found);
                let place = place.clone();
                self.got(pcb, call, place, hold)
            }
            (Get::NextInParent, false, _) => {
                let Some(parent) = parent else {
                    return self.done(pcb, *b"GP", None);
                };
                // Its dependents from here on: the PCB is on the parent, on
                // one of them, or past them.
                let from = match &at {
                    At::After(place) if *place > parent => Bound::Excluded(place),
                    At::Before(place) if *place > parent => Bound::Included(place),
                    _ => Bound::Excluded(&parent),
                };
                let mut under = data
                    .range((from, Bound::Unbounded))
                    .take_while(|((root, _), _)| *root == parent.0);
                let found = match key {
                    None => under.next(),
                    Some(key) => under.find(|((_, child), _)| child.as_deref() == Some(key)),
                };
                let Some((place, found)) = found else {
                    let last = data
                        .range(..=(parent.0.clone(), Some(vec![0xFF; self.child.key_len])))
                        .next_back();
                    let last = last.map(|(place, _)| place.clone());
                    let stopped = key.map(|k| (parent.0.clone(), Some(k.to_vec())));
                    let stopped = stopped.min(last.clone()).or(last);
                    let p = &mut self.pcbs[pcb];
                    if let Some(place) = stopped {
                        if !matches!(&at, At::After(was) | At::Before(was) if *was > place) {
                            p.at = At::After(place);
                        }
                    }
                    return self.done(pcb, *b"GE", Some(parent));
                };
                into[..found.len()].copy_from_slice(found);
                let place = place.clone();
                self.got(pcb, call, place, hold)
            }
            _ => panic!("{call:?} of {segment}, key {key:?}: not in the model of IMS"),
        }
    }

    fn got(&mut self, pcb: usize, call: Get, place: Place, hold: bool) -> Status {
        let p = &mut self.pcbs[pcb];
        p.at = At::After(place.clone());
        p.held = hold.then(|| place.clone());
        if call != Get::NextInParent {
            p.parent = Some(place.clone());
        }
        self.done(pcb, OK, Some(place))
    }

    /// ISRT. `parent`: the root a dependent goes under; None: the one the PCB
    /// is on.
    pub fn insert(
        &mut self,
        pcb: usize,
        parent: Option<&[u8]>,
        segment: &str,
        from: &[u8],
    ) -> Status {
        let p = &mut self.pcbs[pcb];
        p.held = None;
        if p.kind != (Kind::Database { updates: true }) {
            return self.done(pcb, *b"AM", None);
        }
        let on = match &p.at {
            At::Start => None,
            At::After((root, _)) | At::Before((root, _)) => Some(root.clone()),
        };
        let Some(is_root) = self.segment(segment) else {
            return self.done(pcb, *b"AC", None);
        };
        let Some(data) = &mut self.data else {
            return self.done(pcb, *b"AI", None);
        };
        let (place, bytes) = if is_root {
            let bytes = &from[..self.root.len];
            ((self.root.key_of(bytes), None), bytes)
        } else {
            let bytes = &from[..self.child.len];
            let missing = if parent.is_some() { *b"GE" } else { *b"GD" };
            let root = parent.map(<[u8]>::to_vec).or(on);
            let root = root.filter(|root| data.contains_key(&(root.clone(), None)));
            let Some(root) = root else {
                return self.done(pcb, missing, None);
            };
            ((root, Some(self.child.key_of(bytes))), bytes)
        };
        if data.contains_key(&place) {
            self.pcbs[pcb].at = At::Before(place.clone());
            let above = place.1.is_some().then_some((place.0, None));
            return self.done(pcb, *b"II", above);
        }
        data.insert(place.clone(), bytes.to_vec());
        let p = &mut self.pcbs[pcb];
        p.at = At::After(place.clone());
        // The parentage holds for a dependent of that parent.
        let under = p
            .parent
            .as_ref()
            .is_some_and(|parent| parent.1.is_none() && parent.0 == place.0 && place.1.is_some());
        if !under {
            p.parent = None;
        }
        self.done(pcb, OK, Some(place))
    }

    /// The held segment, if it is of this type; DJ if not.
    fn held(&mut self, pcb: usize, segment: &str) -> Result<Place, Status> {
        let is_root = self.segment(segment).ok_or(*b"AC")?;
        let p = &self.pcbs[pcb];
        if p.kind != (Kind::Database { updates: true }) {
            return Err(*b"AM");
        }
        let held = p.held.clone().filter(|(_, c)| c.is_none() == is_root);
        held.ok_or(*b"DJ")
    }

    pub fn replace(&mut self, pcb: usize, segment: &str, from: &[u8]) -> Status {
        let place = match self.held(pcb, segment) {
            Ok(place) => place,
            Err(status) => return self.done(pcb, status, None),
        };
        let kind = if place.1.is_none() {
            &self.root
        } else {
            &self.child
        };
        let bytes = &from[..kind.len];
        if place.1.as_ref().unwrap_or(&place.0) != &kind.key_of(bytes) {
            return self.done(pcb, *b"DA", Some(place));
        }
        let data = self.data.as_mut().expect("what holds a segment");
        data.insert(place.clone(), bytes.to_vec());
        self.done(pcb, OK, Some(place))
    }

    /// DLET: a root goes with its dependents.
    pub fn delete(&mut self, pcb: usize, segment: &str, from: &[u8]) -> Status {
        let place = match self.held(pcb, segment) {
            Ok(place) => place,
            Err(status) => return self.done(pcb, status, None),
        };
        let kind = if place.1.is_none() {
            &self.root
        } else {
            &self.child
        };
        if place.1.as_ref().unwrap_or(&place.0) != &kind.key_of(from) {
            return self.done(pcb, *b"DA", Some(place));
        }
        let data = self.data.as_mut().expect("what holds a segment");
        if place.1.is_none() {
            data.retain(|(root, _), _| *root != place.0);
        } else {
            data.remove(&place);
        }
        let p = &mut self.pcbs[pcb];
        p.held = None;
        if p.parent.as_ref() == Some(&place) {
            p.parent = None;
        }
        self.done(pcb, OK, Some(place))
    }

    /// The commands' status codes IBM lists: the program gets these, and any
    /// other ends it.
    fn returned(command: &str, status: Status) -> bool {
        let get = matches!(command, "GU" | "GN" | "GNP");
        let change = matches!(command, "DLET" | "REPL" | "ISRT");
        match &status {
            b"  " => true,
            b"BA" | b"FW" => get || change,
            b"BC" => change,
            b"FH" => get || change || command == "CHKP",
            b"GA" | b"GK" => matches!(command, "GN" | "GNP"),
            b"GB" => command == "GN",
            b"GD" | b"II" => command == "ISRT",
            b"GE" => get || command == "ISRT",
            b"GG" => get,
            b"NI" => matches!(command, "ISRT" | "REPL"),
            b"TG" => command == "TERM",
            _ => false,
        }
    }
}

/// Where a segment type's data set, or a GSAM PCB's, is.
pub type Paths<'a> = &'a dyn Fn(&str) -> PathBuf;

#[cfg(test)]
mod tests;
