//! Replays `file_status.txt`, recorded from GnuCOBOL by
//! `python -m cobol2rust.filestatus`, against `cobol_record::files`.

use cobol_record::files::{Access, IndexedFile, Key, OpenMode, SequentialFile, Status};
use std::path::PathBuf;

enum File {
    Indexed(IndexedFile),
    Sequential(SequentialFile),
}

fn scratch(n: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("file_status_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn apply(file: &mut File, area: &mut [u8; 12], op: &str) -> Status {
    let (verb, arg) = op.split_once(' ').unwrap_or((op, ""));
    match file {
        File::Indexed(f) => match verb {
            "open-input" => f.open(OpenMode::Input),
            "open-output" => f.open(OpenMode::Output),
            "open-io" => f.open(OpenMode::InputOutput),
            "close" => f.close(),
            "write" => {
                area.copy_from_slice(arg.as_bytes());
                f.write(area)
            }
            "rewrite" => {
                area.copy_from_slice(arg.as_bytes());
                f.rewrite(area)
            }
            "read" => {
                area[..4].copy_from_slice(arg.as_bytes());
                f.read(area)
            }
            "read-alt" => {
                area[4..8].copy_from_slice(arg.as_bytes());
                f.read_by(0, area)
            }
            "next" => f.read_next(area),
            _ => panic!("unknown op {op}"),
        },
        File::Sequential(f) => match verb {
            "open-input" => f.open(OpenMode::Input),
            "open-output" => f.open(OpenMode::Output),
            "close" => f.close(),
            "write" => {
                area.copy_from_slice(arg.as_bytes());
                f.write(area)
            }
            "next" => f.read_next(area),
            _ => panic!("unknown op {op}"),
        },
    }
}

#[test]
fn statuses_match_gnucobol() {
    let fixture = include_str!("file_status.txt");
    let mut file: Option<File> = None;
    let mut area = [b' '; 12];
    let mut checked = 0;
    for (n, line) in fixture.lines().enumerate() {
        if line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix("== ") {
            let words: Vec<&str> = header.split(' ').collect();
            let dir = scratch(n);
            let path = dir.join("KFILE");
            if let Some(initial) = words.get(2).and_then(|w| w.strip_prefix("initial=")) {
                std::fs::write(&path, initial).unwrap();
            }
            file = Some(match (words[0], words[1]) {
                ("indexed", "random") => File::Indexed(IndexedFile::new(
                    path,
                    12,
                    Access::Random,
                    Key::new(0, 4),
                    &[Key::new(4, 4)],
                )),
                ("indexed", "sequential") => File::Indexed(IndexedFile::new(
                    path,
                    12,
                    Access::Sequential,
                    Key::new(0, 4),
                    &[],
                )),
                ("sequential", _) => File::Sequential(SequentialFile::new(path, 12)),
                other => panic!("unknown header {other:?}"),
            });
            area = [b' '; 12];
            continue;
        }
        let op = line.split(" | ").next().unwrap();
        let status = apply(file.as_mut().expect("a header first"), &mut area, op);
        let mut got = format!("{op} | {status} |");
        let reads = ["read", "read-alt", "next"].contains(&op.split(' ').next().unwrap());
        if reads && status.as_bytes()[0] == b'0' {
            got += &format!(" {}", String::from_utf8_lossy(&area));
        }
        assert_eq!(got.trim_end(), line, "line {}", n + 1);
        checked += 1;
    }
    assert!(checked > 50, "only {checked} operations checked");
}
