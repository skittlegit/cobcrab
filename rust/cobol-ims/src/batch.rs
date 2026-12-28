//! The database of a batch program: a data set per segment type, read when
//! the program starts and written when it ends.

use super::{Database, Fault, Get, Kind, Paths, Ssa, Status, OK};
use std::fs;
use std::path::PathBuf;

/// What a call that ends the program leaves: its user abend code.
type Ended = i32;

/// The region of a batch program, its PSB and database.
#[derive(Debug)]
pub struct Ims {
    pub db: Database,
    /// A BMP's changes are backed out by an abend, and an unavailable
    /// database is an abend to it.
    bmp: bool,
    root: PathBuf,
    child: PathBuf,
    /// Where each GSAM PCB writes, and what it has so far.
    gsam: Vec<Option<(PathBuf, Vec<u8>)>>,
    over: bool,
}

impl Ims {
    /// `definition`: `cobcrab.ims`'s text, its first line `region bmp` or
    /// `region dli`. `path`: where the data set of a segment type or a DD is;
    /// `DLIFAULT` is the list of calls to fail, if there is one.
    pub fn open(definition: &str, path: Paths) -> Result<Self, String> {
        let (region, rest) = definition.split_once('\n').unwrap_or_default();
        let bmp = match region {
            "region bmp" => true,
            "region dli" => false,
            other => return Err(format!("bad line {other}")),
        };
        let mut db = Database::new(rest)?;
        let (root, child) = (path(&db.root.name), path(&db.child.name));
        if let (Ok(roots), Ok(children)) = (fs::read(&root), fs::read(&child)) {
            db.load(&roots, &children)?;
        }
        if let Ok(text) = fs::read_to_string(path("DLIFAULT")) {
            db.fail(faults(&text)?);
        }
        let gsam = db.pcbs.iter().map(|p| match &p.kind {
            Kind::Gsam(dd, _) => Some((path(dd), Vec::new())),
            _ => None,
        });
        let gsam = gsam.collect();
        Ok(Ims {
            db,
            bmp,
            root,
            child,
            gsam,
            over: false,
        })
    }

    /// The end of the program: its changes stay, or are backed out.
    pub fn end(&mut self, abend: bool) {
        if self.over {
            return;
        }
        self.over = true;
        if abend {
            self.db.back_out();
        }
        let kinds = self.db.pcbs.iter().map(|p| &p.kind);
        let updates = kinds
            .filter(|k| **k == Kind::Database { updates: true })
            .count();
        if let Some((roots, children)) = self.db.unload().filter(|_| updates > 0) {
            fs::write(&self.root, roots).expect("the root segments' data set");
            fs::write(&self.child, children).expect("the dependents' data set");
        }
        for (path, records) in self.gsam.iter().flatten() {
            if !records.is_empty() {
                fs::write(path, records).expect("the GSAM data set");
            }
        }
    }

    /// The PCB mask as a program finds it before its first call: low-values
    /// where a program declares more than there is.
    pub fn pcb(&self, pcb: usize, mask: &mut [u8]) {
        mask.fill(0);
        self.db.mask(pcb - 1, mask);
    }

    fn abend(&mut self, code: Ended) -> Ended {
        self.end(true);
        code
    }

    /// `CALL 'CBLTDLI' USING function pcb i-o-area [ssa]`: the status is in
    /// `mask`, the PCB. `pcb` is its number in the PSB, from 1.
    pub fn call(
        &mut self,
        function: &[u8],
        pcb: usize,
        mask: &mut [u8],
        area: &mut [u8],
        ssa: Option<&[u8]>,
    ) -> Result<(), Ended> {
        let name = String::from_utf8_lossy(function).trim_end().to_string();
        let n = pcb - 1;
        if self.bmp && !self.db.available() {
            return Err(self.abend(3303));
        }
        if self.db.fault(n, &name).is_none() {
            self.db.pcbs[n].status = self.issue(&name, n, area, ssa);
        }
        self.db.mask(n, mask);
        Ok(())
    }

    fn issue(&mut self, name: &str, n: usize, area: &mut [u8], ssa: Option<&[u8]>) -> Status {
        if let (Some((_, records)), Kind::Gsam(_, len)) = (&mut self.gsam[n], &self.db.pcbs[n].kind)
        {
            assert!(name == "ISRT", "{name} of a GSAM PCB: not in the model");
            records.extend(&area[..*len]);
            return OK;
        }
        let ssa = match ssa.map(|bytes| Ssa::read(bytes, &self.db)) {
            Some(Ok(ssa)) => ssa,
            Some(Err(status)) => return status,
            None => panic!("{name} without an SSA: not in the model"),
        };
        let key = ssa.key.as_deref();
        let (call, hold) = match name {
            "GU" => (Get::Unique, false),
            "GHU" => (Get::Unique, true),
            "GN" => (Get::Next, false),
            "GHN" => (Get::Next, true),
            "GNP" => (Get::NextInParent, false),
            "GHNP" => (Get::NextInParent, true),
            "ISRT" => return self.db.insert(n, None, &ssa.segment, area),
            _ => panic!("the call {name} is not in the model of IMS"),
        };
        self.db.get(n, call, &ssa.segment, key, area, hold)
    }

    /// An `EXEC DLI` command on what `path` names: DIBSTAT, or the abend it
    /// ends the program with. A CHKP names nothing, and has no PCB.
    pub fn command(
        &mut self,
        name: &str,
        pcb: usize,
        path: &[Ssa],
        area: &mut [u8],
    ) -> Result<Status, Ended> {
        if !self.db.available() {
            return Err(self.abend(3303));
        }
        let done = self.db.command(name, pcb, path, area);
        done.map_err(|_| self.abend(1041))
    }
}

impl Drop for Ims {
    fn drop(&mut self) {
        self.end(std::thread::panicking());
    }
}

/// `DLIFAULT`: a line per call to fail, `GNP 2 AO`.
fn faults(text: &str) -> Result<Vec<Fault>, String> {
    let read = |line: &str| -> Option<Fault> {
        let mut words = line.split_whitespace();
        let (call, nth) = (words.next()?.to_string(), words.next()?.parse().ok()?);
        let status = words.next()?.as_bytes().try_into().ok()?;
        Some(Fault { call, nth, status })
    };
    text.lines()
        .map(|line| read(line).ok_or_else(|| format!("bad fault {line}")))
        .collect()
}
