//! `cbact04c-data import|export COPYBOOK IN OUT`: convert a data set
//! between EBCDIC (cp037, as it comes off z/OS) and the storage image the
//! program reads, record by record with the copybook's layout.

use cbact04c::records::{cvact01y, cvact03y, cvtra01y, cvtra02y, cvtra05y};
use cobol_record::{fixed_records, Layout};
use std::{env, fs, process};

fn layout(copybook: &str) -> Option<&'static Layout> {
    match copybook {
        "CVTRA01Y" => Some(&cvtra01y::LAYOUT),
        "CVACT03Y" => Some(&cvact03y::LAYOUT),
        "CVTRA02Y" => Some(&cvtra02y::LAYOUT),
        "CVACT01Y" => Some(&cvact01y::LAYOUT),
        "CVTRA05Y" => Some(&cvtra05y::LAYOUT),
        _ => None,
    }
}

fn fail(message: String) -> ! {
    eprintln!("cbact04c-data: {message}");
    process::exit(2)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 5 {
        fail("usage: cbact04c-data import|export COPYBOOK IN OUT".into());
    }
    let layout = layout(&args[2]).unwrap_or_else(|| fail(format!("no layout {}", args[2])));
    let data = fs::read(&args[3]).unwrap_or_else(|e| fail(format!("{}: {e}", args[3])));
    let records = fixed_records(&data, layout.len).unwrap_or_else(|e| fail(e.to_string()));
    let mut out = Vec::with_capacity(data.len());
    for (n, record) in records.iter().enumerate() {
        let converted = match args[1].as_str() {
            "import" => layout.from_ebcdic(record),
            "export" => layout.to_ebcdic(record),
            other => fail(format!("unknown command {other}")),
        };
        out.extend(converted.unwrap_or_else(|e| fail(format!("record {}: {e}", n + 1))));
    }
    fs::write(&args[4], out).unwrap_or_else(|e| fail(format!("{}: {e}", args[4])));
}
