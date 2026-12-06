//! ACCEPT FROM SYSIN and the routine call log, as a cobc `-std=ibm` probe
//! of COBSWAIT with the MVSWAIT model gave them: the lines
//! `00003600      VALUE IN CENTISECONDS`, ` 12` and none at all were
//! ACCEPTed into a `PIC X(8)` and logged as `MVSWAIT|00000E10`,
//! `MVSWAIT|0000000C` and `MVSWAIT|00000000`, one line each, appended.

use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Usage};
use cobol_record::runtime::{CallLog, Sysin};

#[test]
fn accept_and_the_call_log_match_the_probe() {
    let dir = std::env::temp_dir().join(format!("sysin_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let log = CallLog::new(Some(dir.join("CALLS")));
    for input in [&b"00003600      VALUE IN CENTISECONDS\n"[..], b" 12\n", b""] {
        std::fs::write(dir.join("SYSIN"), input).unwrap();
        let mut sysin = Sysin::open(Some(&dir.join("SYSIN"))).unwrap();
        let mut parm = [0u8; 8];
        sysin.accept(&mut parm).unwrap();
        let mut time = Field::new(Pic::new(8, 0, false, Usage::Comp));
        move_alphanumeric(&parm, &mut time);
        log.log("MVSWAIT", &[&time.to_bytes()]).unwrap();
    }
    let calls = std::fs::read_to_string(dir.join("CALLS")).unwrap();
    assert_eq!(
        calls,
        "MVSWAIT|00000E10\nMVSWAIT|0000000C\nMVSWAIT|00000000\n"
    );
    let mut sysin = Sysin::open(Some(&dir.join("MISSING"))).unwrap();
    assert_eq!(sysin.line().unwrap(), b" ");
    assert!(!CallLog::new(None).is_logging());
    std::fs::remove_dir_all(&dir).unwrap();
}
