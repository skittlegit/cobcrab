//! The model of IMS, for the cobc build of the original.
//!
//! A generated main program (`DLIDRV`) has an area per PCB, `SLOT` bytes
//! each, and calls `DLISTART`, which opens the database (`cobol_ims::Ims`)
//! and fills them, then the program with the addresses of those the PSB
//! gives it, as the region controller does. The program CALLs `CBLTDLI`
//! itself; which PCB it names is where that is. `cobcrab.ims` translates
//! each `EXEC DLI` into `CALL 'DLICALL' USING DLZDIB '<id>' <arguments>`,
//! what each id's options are being in `DLI.TAB` (as `CICS.TAB`'s; `WHERE`
//! is the key of the `SEGMENT` before it).
//!
//! In a CICS program it is the region's database `DLICALL` works on (`psb`), and
//! an abend returns as `CICSCALL`'s does.
//!
//! `DLIPSB` has the region, segments and PCBs. The data sets are in the
//! working directory, by segment and DD name.

use crate::ffi::{parse_table, Call, Command, Value};
use crate::{Abend, Cics};
use cobol_ims::{Ims, Ssa, Status, OK};
use std::collections::HashMap;
use std::sync::Mutex;

/// A PCB's area: the mask, and room for the 255 bytes of key feedback the
/// programs declare, whatever the PCB has. What is past it is low-values.
const SLOT: usize = 512;
const MASK: usize = 36 + 255;

struct Run {
    ims: Ims,
    /// Where the first PCB's area is.
    pcbs: usize,
    commands: HashMap<Vec<u8>, Command>,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
/// An online program's commands.
static ONLINE: Mutex<Option<HashMap<Vec<u8>, Command>>> = Mutex::new(None);

fn table() -> HashMap<Vec<u8>, Command> {
    parse_table(&std::fs::read_to_string("DLI.TAB").expect("DLI.TAB"))
}

extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

extern "C" fn close() {
    if let Some(run) = RUN.lock().unwrap().as_mut() {
        run.ims.end(false);
    }
}

/// End the run as an abend does, this its code: libcob closes the files.
fn stop(code: i32) -> ! {
    #[cfg(target_os = "linux")]
    unsafe {
        let found = crate::ffi::dlsym(std::ptr::null_mut(), c"cob_stop_run".as_ptr().cast());
        assert!(!found.is_null(), "libcob has cob_stop_run");
        let run: extern "C" fn(i32) -> ! =
            std::mem::transmute::<*mut std::ffi::c_void, extern "C" fn(i32) -> !>(found);
        run(code)
    }
    #[cfg(not(target_os = "linux"))]
    std::process::exit(code)
}

/// Open the database and fill the PCBs.
///
/// # Safety
///
/// `pcbs` is `DLIDRV`'s, with an area for each PCB of `DLIPSB`.
#[no_mangle]
pub unsafe extern "C" fn DLISTART(pcbs: *mut u8) -> i32 {
    let definition = std::fs::read_to_string("DLIPSB").expect("DLIPSB");
    let ims = Ims::open(&definition, &|name| name.into()).unwrap_or_else(|e| panic!("{e}"));
    for n in 0..ims.db.pcbs.len() {
        let area = std::slice::from_raw_parts_mut(pcbs.add(n * SLOT), SLOT);
        area.fill(0);
        ims.pcb(n + 1, &mut area[..MASK]);
    }
    atexit(close);
    *RUN.lock().unwrap() = Some(Run {
        ims,
        pcbs: pcbs as usize,
        commands: table(),
    });
    0
}

/// A DL/I call.
///
/// # Safety
///
/// The program passes a function code, one of its PCBs, the I/O area and,
/// but for a GSAM PCB, one SSA.
#[no_mangle]
pub unsafe extern "C" fn CBLTDLI(
    function: *const u8,
    pcb: *mut u8,
    area: *mut u8,
    ssa: *const u8,
) -> i32 {
    let done = {
        let mut guard = RUN.lock().unwrap();
        let run = guard.as_mut().expect("DLISTART runs first");
        let n = (pcb as usize).wrapping_sub(run.pcbs) / SLOT;
        assert!(n < run.ims.db.pcbs.len(), "not a PCB");
        let function = std::slice::from_raw_parts(function, 4);
        let mask = std::slice::from_raw_parts_mut(pcb, MASK);
        let (len, ssa) = match run.ims.db.gsam(n) {
            Some(len) => (len, None),
            None => {
                let start = std::slice::from_raw_parts(ssa, 9);
                let len = Ssa::length(start, &run.ims.db);
                let ssa = std::slice::from_raw_parts(ssa, len);
                (run.ims.db.length(&ssa[..8]), Some(ssa))
            }
        };
        let area = std::slice::from_raw_parts_mut(area, len);
        run.ims.call(function, n + 1, mask, area, ssa)
    };
    done.map_or_else(|code| stop(code), |()| 0)
}

/// An `EXEC DLI` command: DIBSTAT is its status.
///
/// # Safety
///
/// `dib` is `ims/DLZDIB.cpy`'s; the arguments are as `DLI.TAB` has them, and
/// the translation passes no more than 10.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn DLICALL(
    dib: *mut u8,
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
) -> i32 {
    let args = [a0, a1, a2, a3, a4, a5, a6, a7, a8, a9];
    let missing = |key: &[u8]| panic!("{} is not in DLI.TAB", String::from_utf8_lossy(key));
    if let Some(state) = crate::ffi::STATE.lock().unwrap().as_mut() {
        let mut commands = ONLINE.lock().unwrap();
        let commands = commands.get_or_insert_with(table);
        let key = std::slice::from_raw_parts(id, 12);
        let call = Call {
            command: commands.get(key).unwrap_or_else(|| missing(key)),
            args: &args,
        };
        return match online(&mut state.cics, &call) {
            Ok(status) => {
                std::ptr::copy_nonoverlapping(status.as_ptr(), dib.add(2), 2);
                0
            }
            Err(_) => crate::ffi::after_abend(&mut state.cics),
        };
    }
    let done = {
        let mut guard = RUN.lock().unwrap();
        let run = guard.as_mut().expect("DLISTART runs first");
        let key = std::slice::from_raw_parts(id, 12);
        let command = run.commands.get(key).unwrap_or_else(|| missing(key));
        let call = Call {
            command,
            args: &args,
        };
        let (pcb, path) = (number(&call, "PCB"), path(&call));
        let area = area(&call);
        run.ims.command(&command.name, pcb, &path, area)
    };
    match done {
        Ok(status) => std::ptr::copy_nonoverlapping(status.as_ptr(), dib.add(2), 2),
        Err(code) => stop(code),
    }
    0
}

/// A command of a CICS task: DIBSTAT, or its abend.
unsafe fn online(cics: &mut Cics, call: &Call) -> Result<Status, Abend> {
    match call.command.name.as_str() {
        "SCHD" => {
            let psb = call.bytes("PSB").unwrap_or_default();
            if call.has("NODHABEND") {
                return Ok(cics.schd(&psb));
            }
            cics.schd_or_abend(&psb).map(|()| OK)
        }
        "TERM" => Ok(cics.term()),
        name => cics.dli(name, number(call, "PCB"), &path(call), area(call)),
    }
}

/// A halfword or a literal.
unsafe fn number(call: &Call, name: &str) -> usize {
    let Some(bytes) = call.bytes(name) else {
        return 0;
    };
    match bytes[..] {
        [a, b] if !a.is_ascii_digit() => usize::from(u16::from_be_bytes([a, b])),
        _ => String::from_utf8_lossy(&bytes).parse().expect("a number"),
    }
}

/// The segments a command names, each with the key asked for.
unsafe fn path(call: &Call) -> Vec<Ssa> {
    let mut path: Vec<Ssa> = Vec::new();
    for (name, value) in &call.command.options {
        match (name.as_str(), value) {
            ("SEGMENT", Value::Text(segment)) => {
                path.push(Ssa::all(&String::from_utf8_lossy(segment)));
            }
            ("WHERE" | "PAST", Value::Data(n)) => {
                let key = std::slice::from_raw_parts(call.args[*n], call.int(n + 1));
                let on = path.last_mut().expect("a segment");
                (on.key, on.past) = (Some(key.to_vec()), name == "PAST");
            }
            _ => {}
        }
    }
    path
}

/// INTO or FROM, where the program has it.
unsafe fn area<'a>(call: &Call) -> &'a mut [u8] {
    let mut options = call.command.options.iter();
    match options.find(|(name, _)| name == "INTO" || name == "FROM") {
        Some((_, Value::Data(n))) => std::slice::from_raw_parts_mut(call.args[*n], call.int(n + 1)),
        _ => &mut [],
    }
}
