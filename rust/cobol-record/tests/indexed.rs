//! X6: indexed files stay on disk. A WRITE out of key order is appended and
//! CLOSE puts the file back in key order; REWRITE writes in place; nothing
//! is left beside the data set. The statuses are `file_status.rs`'s.

use cobol_record::files::{Access, IndexedFile, Key, OpenMode, Status};
use std::path::Path;

fn record(key: u8, fill: u8) -> [u8; 8] {
    [b'0', key, fill, fill, fill, fill, fill, fill]
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn writes_rewrites_and_reads_leave_the_file_in_key_order() {
    let dir = std::env::temp_dir().join(format!("indexed_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("KSDS");
    let mut file = IndexedFile::new(&path, 8, Access::Random, Key::new(0, 2), &[Key::new(2, 1)]);

    assert_eq!(file.open(OpenMode::Output), Status::OK);
    for (key, fill) in [(b'3', b'c'), (b'1', b'a'), (b'2', b'b')] {
        assert_eq!(file.write(&record(key, fill)), Status::OK);
    }
    assert_eq!(file.write(&record(b'1', b'z')), Status::DUPLICATE_KEY);
    assert_eq!(file.write(&record(b'4', b'a')), Status::DUPLICATE_KEY); // alternate
    assert_eq!(file.close(), Status::OK);
    let sorted = [record(b'1', b'a'), record(b'2', b'b'), record(b'3', b'c')].concat();
    assert_eq!(std::fs::read(&path).unwrap(), sorted);
    assert_eq!(listing(&dir), ["KSDS"]);

    assert_eq!(file.open(OpenMode::InputOutput), Status::OK);
    assert_eq!(file.rewrite(&record(b'2', b'y')), Status::OK);
    assert_eq!(file.write(&record(b'0', b'x')), Status::OK);
    let mut area = record(b'2', b' ');
    assert_eq!(file.read(&mut area), Status::OK);
    assert_eq!(area, record(b'2', b'y'));
    let mut area = record(b' ', b'x');
    assert_eq!(file.read_by(0, &mut area), Status::OK);
    assert_eq!(area, record(b'0', b'x'));
    // The rewritten record's old alternate key is free again.
    assert_eq!(file.write(&record(b'5', b'b')), Status::OK);
    assert_eq!(file.close(), Status::OK);
    let want = [
        record(b'0', b'x'),
        record(b'1', b'a'),
        record(b'2', b'y'),
        record(b'3', b'c'),
        record(b'5', b'b'),
    ]
    .concat();
    assert_eq!(std::fs::read(&path).unwrap(), want);
    assert_eq!(listing(&dir), ["KSDS"]);

    let mut seq = IndexedFile::new(&path, 8, Access::Sequential, Key::new(0, 2), &[]);
    assert_eq!(seq.open(OpenMode::Input), Status::OK);
    let mut seen = Vec::new();
    let mut area = [0u8; 8];
    while seq.read_next(&mut area) == Status::OK {
        seen.extend_from_slice(&area);
    }
    assert_eq!(seen, want);
    assert_eq!(seq.close(), Status::OK);
    std::fs::remove_dir_all(&dir).unwrap();
}
