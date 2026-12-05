//! `cbtrn02c [PARM]`: CBTRN02C, run as its JCL step runs it.
//!
//! Data sets are found as libcob finds them (`DD_name`, `dd_name`,
//! `name`, else a file of that name): DALYTRAN, TRANFILE, XREFFILE, DALYREJS, ACCTFILE, TCATBALF. `COB_CURRENT_DATE`
//! fixes the clock. The exit code is RETURN-CODE or the abend code.

use cbtrn02c::{exit_code, Clock, Files, Program};
use std::io::{self, BufWriter};

fn main() {
    let parm = std::env::args_os()
        .nth(1)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let result = {
        let stdout = io::stdout();
        let out = BufWriter::new(stdout.lock());
        Program::new(parm.as_bytes(), Clock::from_env(), Files::assigned(), out).run()
    };
    if let Err(stop) = &result {
        eprintln!("cbtrn02c: {stop}");
    }
    std::process::exit(exit_code(&result));
}
