//! EXEC DLI in a task: IMS's database (`cobol_ims`) on the CICS model.
//!
//! Written from IBM's IMS 13 application programming guides, as `cobol_ims`
//! is, and never checked against CICS and DBCTL. Its choices:
//!
//! - SCHD gives the task the region's one PSB: TC if it has it already, TA for
//!   any other. TE, TL and TJ are for a session to say (`fault DLI.SCHD 1 TE`).
//!   With NODHABEND the program gets the status; without, it abends;
//! - the PSB stays the task's over LINK and XCTL. TERM, SYNCPOINT and the end
//!   of the task give it back, and each ends the unit of work: the files, the
//!   Db2 tables and MQ's messages too;
//! - a command of a task without a PSB is TH, one for a PCB the PSB has not is
//!   TP. The program gets neither: any status `cobol_ims` does not return ends
//!   the task with the abend DHxx, xx being the status;
//! - PCBs are numbered from the first database's: a CICS program gets the I/O
//!   PCB with SYSSERVE alone, which is not here;
//! - a database without its data sets abends the task that asks for a segment,
//!   DHBA.
//!
//! The log has each command as `DLI.GU`, the segments it names with their keys,
//! what it writes, and the status, `ok` for blanks.

use crate::{show, Abend, Cics};
use cobol_ims::{Database, Ssa, Status, OK};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The region's PSB and its database.
#[derive(Clone, Debug)]
pub(crate) struct Dli {
    psb: String,
    pub(crate) db: Database,
    scheduled: bool,
}

/// What a session says of it.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub psb: String,
    /// `cobol_ims::Database::new`'s lines.
    pub lines: String,
    /// Each segment type's image. One missing: the database is not there.
    pub images: BTreeMap<String, Vec<u8>>,
}

impl Definition {
    pub(crate) fn open(&self) -> Result<Option<Dli>, String> {
        if self.psb.is_empty() {
            return Ok(None);
        }
        let mut db = Database::new(&self.lines)?;
        let image = |name: &str| self.images.get(name);
        if let (Some(roots), Some(children)) = (image(&db.root.name), image(&db.child.name)) {
            db.load(roots, children)?;
        }
        Ok(Some(Dli {
            psb: self.psb.clone(),
            db,
            scheduled: false,
        }))
    }
}

impl Dli {
    /// The end of a unit of work, which ends the PSB too.
    pub(crate) fn end(&mut self, commit: bool) {
        if commit {
            self.db.commit();
        } else {
            self.db.back_out();
        }
        self.scheduled = false;
    }

    /// Each segment type's data as it stands.
    pub(crate) fn images(&self) -> Vec<(String, Vec<u8>)> {
        let Some((roots, children)) = self.db.unload() else {
            return Vec::new();
        };
        let names = [&self.db.root.name, &self.db.child.name];
        names.into_iter().cloned().zip([roots, children]).collect()
    }
}

fn said(status: Status) -> String {
    match &status {
        b"  " => "ok".into(),
        other => String::from_utf8_lossy(other).into_owned(),
    }
}

impl Cics {
    fn dli_done(&mut self, mut line: String, status: Status) -> Status {
        let _ = write!(line, " status={}", said(status));
        self.log.push(line);
        status
    }

    fn dli_fault(&mut self, command: &str) -> Option<Status> {
        let found = self.fault(&format!("DLI.{command}"))?;
        Some((found as u16).to_be_bytes())
    }

    /// The abend DL/I ends a task with.
    fn dhxx(&mut self, status: Status) -> Abend {
        self.end_abended(&[b"DH", &status[..]].concat())
    }

    /// SCHD PSB NODHABEND: DIBSTAT.
    pub fn schd(&mut self, psb: &[u8]) -> Status {
        let name = crate::text(psb);
        let line = format!("DLI.SCHD psb={name}");
        if let Some(status) = self.dli_fault("SCHD") {
            return self.dli_done(line, status);
        }
        let status = match &mut self.dli {
            Some(dli) if dli.scheduled => *b"TC",
            Some(dli) if dli.psb == name => {
                dli.scheduled = true;
                OK
            }
            _ => *b"TA",
        };
        self.dli_done(line, status)
    }

    /// SCHD PSB: the same, but any status ends the task.
    pub fn schd_or_abend(&mut self, psb: &[u8]) -> Result<(), Abend> {
        match self.schd(psb) {
            OK => Ok(()),
            status => Err(self.dhxx(status)),
        }
    }

    /// TERM: DIBSTAT, TG if the task has no PSB.
    pub fn term(&mut self) -> Status {
        let scheduled = self.dli.as_ref().is_some_and(|dli| dli.scheduled);
        if scheduled {
            self.commit();
        }
        self.dli_done("DLI.TERM".into(), if scheduled { OK } else { *b"TG" })
    }

    /// GU, GN, GNP, ISRT, REPL or DLET: DIBSTAT, or the abend of a status the
    /// program does not get. `path`: the segments the command names, each with
    /// the key its WHERE asks for; the last is the one `area` is for.
    pub fn dli(
        &mut self,
        command: &str,
        pcb: usize,
        path: &[Ssa],
        area: &mut [u8],
    ) -> Result<Status, Abend> {
        let mut line = format!("DLI.{command}");
        for ssa in path {
            let _ = write!(line, " {}", ssa.segment);
            if let Some(key) = &ssa.key {
                let past = if ssa.past { ">" } else { "=" };
                let _ = write!(line, " key{past}{}", show(key));
            }
        }
        if matches!(command, "ISRT" | "REPL" | "DLET") {
            let _ = write!(line, " from={}", show(area));
        }
        let fault = self.dli_fault(command);
        let done = match &mut self.dli {
            Some(dli) if dli.scheduled => {
                if !(1..=dli.db.pcbs.len()).contains(&pcb) {
                    Err(*b"TP")
                } else if !dli.db.available() {
                    Err(*b"BA")
                } else if let Some(status) = fault {
                    dli.db.failed(command, pcb, status)
                } else {
                    dli.db.command(command, pcb, path, area)
                }
            }
            _ => Err(*b"TH"),
        };
        match done {
            Ok(status) => Ok(self.dli_done(line, status)),
            Err(status) => {
                self.dli_done(line, status);
                Err(self.dhxx(status))
            }
        }
    }
}
