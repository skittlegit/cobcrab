//! Variable-length records (`RECORD IS VARYING IN SIZE FROM 10 TO 80
//! DEPENDING ON len`), as a cobc `-std=ibm` probe wrote them: WRITEs of
//! 12, 39, 5, 90 and 0 bytes gave statuses 00 00 44 00 44 and the file
//!
//! ```text
//! 000c 0000 41*12   0027 0000 42*39   0050 0000 42*80
//! ```
//!
//! (a 4-byte header before each record, nothing for the short ones, 80
//! bytes for the long one). CBACT01C's goldens check the same against cobc
//! on every run they record.

use cobol_record::files::{OpenMode, SequentialFile, Status};

#[test]
fn varying_records_are_written_as_gnucobol_writes_them() {
    let dir = std::env::temp_dir().join(format!("varying_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("VBRCFILE");
    let mut file = SequentialFile::varying(&path, 10, 80);
    assert_eq!(file.open(OpenMode::Output), Status::OK);
    let writes = [(b'A', 12), (b'B', 39), (b'B', 5), (b'B', 90), (b'B', 0)];
    let statuses: Vec<Status> = writes
        .iter()
        .map(|&(fill, len)| file.write_varying(&[fill; 80], len))
        .collect();
    assert_eq!(file.close(), Status::OK);
    let (ok, short) = (Status::OK, Status::RECORD_LENGTH);
    assert_eq!(statuses, [ok, ok, short, ok, short]);
    let mut want = vec![0, 12, 0, 0];
    want.extend([b'A'; 12]);
    want.extend([0, 39, 0, 0]);
    want.extend([b'B'; 39]);
    want.extend([0, 80, 0, 0]);
    want.extend([b'B'; 80]);
    assert_eq!(std::fs::read(&path).unwrap(), want);
    std::fs::remove_dir_all(&dir).unwrap();
}
