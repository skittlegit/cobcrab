//! Replays `goldens.jsonl`: generated scenarios with the outputs the
//! GnuCOBOL build of the original CBACT04C produced for them, recorded by
//! `python -m cobol2rust.pilot goldens`. CardDemo's own data is not among
//! them (it is fetched, never vendored); `cobol2rust.pilot check` runs it.

use cbact04c::{exit_code, Cbact04c, Clock, Files};
use serde_json::Value;
use std::fs;
use std::path::Path;

fn latin1(value: &Value) -> Option<Vec<u8>> {
    value
        .as_str()
        .map(|s| s.chars().map(|c| c as u32 as u8).collect())
}

fn read(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

#[test]
fn port_reproduces_the_recorded_gnucobol_runs() {
    let text = include_str!("goldens.jsonl");
    let mut count = 0;
    for line in text.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let name = case["name"].as_str().unwrap();
        let dir = std::env::temp_dir().join(format!("cbact04c_{}_{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (dd, data) in case["files"].as_object().unwrap() {
            fs::write(dir.join(dd), latin1(data).unwrap()).unwrap();
        }
        let files = Files {
            tcatbalf: dir.join("TCATBALF"),
            xreffile: dir.join("XREFFILE"),
            discgrp: dir.join("DISCGRP"),
            acctfile: dir.join("ACCTFILE"),
            transact: dir.join("TRANSACT"),
        };
        let clock = Clock::parse(case["now"].as_str().unwrap()).unwrap();
        let parm = case["parm"].as_str().unwrap().as_bytes();
        let mut stdout = Vec::new();
        let result = Cbact04c::new(parm, clock, files, &mut stdout).run();
        assert_eq!(Some(stdout), latin1(&case["stdout"]), "{name}: stdout");
        // The shell sees the exit code modulo 256.
        assert_eq!(
            i64::from(exit_code(&result) & 0xFF),
            case["exit_code"].as_i64().unwrap(),
            "{name}: exit code"
        );
        assert_eq!(
            read(&dir.join("TRANSACT")),
            latin1(&case["TRANSACT"]),
            "{name}: TRANSACT"
        );
        if case["files"].get("ACCTFILE").is_some() {
            assert_eq!(
                read(&dir.join("ACCTFILE")),
                latin1(&case["ACCTFILE"]),
                "{name}: ACCTFILE"
            );
        }
        fs::remove_dir_all(&dir).unwrap();
        count += 1;
    }
    assert_eq!(count, 35);
}
