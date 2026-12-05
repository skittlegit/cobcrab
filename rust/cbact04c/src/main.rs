//! `cbact04c [PARM]`: the interest calculator, run as INTCALC.jcl STEP15
//! runs CBACT04C (`PARM='2022071800'`).
//!
//! The data sets are found as libcob finds them: `DD_TCATBALF` (or
//! `dd_TCATBALF`, `TCATBALF`) in the environment, else a file of that name
//! in the working directory; likewise XREFFILE, DISCGRP, ACCTFILE and
//! TRANSACT. `COB_CURRENT_DATE` fixes the clock. The exit code is 0, or the
//! abend code (999) as the shell sees it.

use cbact04c::{exit_code, Cbact04c, Clock, Files};
use std::io::{self, BufWriter};

fn main() {
    let parm = std::env::args_os()
        .nth(1)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let result = {
        let stdout = io::stdout();
        let out = BufWriter::new(stdout.lock());
        Cbact04c::new(parm.as_bytes(), Clock::from_env(), Files::assigned(), out).run()
    };
    if let Err(stop) = &result {
        eprintln!("cbact04c: {stop}");
    }
    std::process::exit(exit_code(&result));
}
