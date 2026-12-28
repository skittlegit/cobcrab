//! What a COBOL program sees of a PCB, and the SSAs it calls with.

use super::{Database, Kind};

/// Where IBM has the fields of a database or GSAM PCB mask.
mod at {
    pub const LEVEL: usize = 8;
    pub const STATUS: usize = 10;
    pub const PROCOPT: usize = 12;
    pub const SEGMENT: usize = 20;
    pub const KEY_LENGTH: usize = 28;
    pub const SEGMENTS: usize = 32;
    pub const KEY: usize = 36;
}

fn text(area: &mut [u8], value: &str) {
    area.fill(b' ');
    area[..value.len()].copy_from_slice(value.as_bytes());
}

impl Database {
    /// The PCB mask, after a call or before the first. A program that
    /// declares less of it, or changes it, sees that part only.
    pub fn mask(&self, pcb: usize, area: &mut [u8]) {
        let p = &self.pcbs[pcb];
        let mut whole = area.to_vec();
        whole.resize(area.len().max(at::KEY + 14), 0);
        if p.kind == Kind::Io {
            // The logical terminal, blank in a batch region; the status.
            whole[..8].fill(b' ');
            whole[at::STATUS..at::STATUS + 2].copy_from_slice(&p.status);
        } else {
            text(&mut whole[..8], &p.name);
            text(&mut whole[at::PROCOPT..at::PROCOPT + 4], &p.procopt);
            whole[at::STATUS..at::STATUS + 2].copy_from_slice(&p.status);
            whole[at::SEGMENTS..at::KEY].copy_from_slice(&p.segments.to_be_bytes());
            let (level, name, key) = match &p.found {
                None => ("00", "", Vec::new()),
                Some((root, None)) => ("01", self.root.name.as_str(), root.clone()),
                Some((root, Some(child))) => {
                    let key = [root.as_slice(), child].concat();
                    ("02", self.child.name.as_str(), key)
                }
            };
            text(&mut whole[at::LEVEL..at::STATUS], level);
            text(&mut whole[at::SEGMENT..at::KEY_LENGTH], name);
            let n = i32::try_from(key.len()).expect("a short key");
            whole[at::KEY_LENGTH..at::SEGMENTS].copy_from_slice(&n.to_be_bytes());
            whole[at::KEY..at::KEY + key.len()].copy_from_slice(&key);
        }
        let n = area.len();
        area.copy_from_slice(&whole[..n]);
    }
}

/// A segment search argument: the segment's name, and the value its key must
/// equal, if it is qualified, or be greater than if it is `past` that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ssa {
    pub segment: String,
    pub key: Option<Vec<u8>>,
    pub past: bool,
}

impl Ssa {
    /// `SEGMENT(name)`.
    pub fn all(segment: &str) -> Ssa {
        Ssa {
            segment: segment.into(),
            key: None,
            past: false,
        }
    }

    /// `SEGMENT(name) WHERE(its key = value)`.
    pub fn of(segment: &str, key: &[u8]) -> Ssa {
        Ssa {
            segment: segment.into(),
            key: Some(key.to_vec()),
            past: false,
        }
    }

    /// `SEGMENT(name) WHERE(its key > value)`.
    pub fn past(segment: &str, key: &[u8]) -> Ssa {
        Ssa {
            past: true,
            ..Ssa::of(segment, key)
        }
    }

    /// From what the program has: the name in eight bytes, then a blank, or
    /// `(`, the field in eight, an operator in two, the value and `)`. The
    /// status is IMS's for one it cannot take.
    pub fn read(bytes: &[u8], ims: &Database) -> Result<Ssa, [u8; 2]> {
        let word = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_string();
        let segment = word(&bytes[..8]);
        let kind = [&ims.root, &ims.child]
            .into_iter()
            .find(|s| s.name == segment)
            .ok_or(*b"AC")?;
        if bytes[8] == b' ' {
            return Ok(Ssa::all(&segment));
        }
        if bytes[8] != b'(' {
            return Err(*b"AJ");
        }
        if word(&bytes[9..17]) != kind.key {
            return Err(*b"AK");
        }
        let operator = &bytes[17..19];
        let equal = [&b"EQ"[..], b"= ", b" ="].contains(&operator);
        assert!(
            equal,
            "SSA operator {operator:?}: not in the model, which has EQ"
        );
        let end = 19 + kind.key_len;
        if bytes[end] != b')' {
            return Err(*b"AJ");
        }
        Ok(Ssa::of(&segment, &bytes[19..end]))
    }

    /// How many bytes an SSA has: what a program passes only the start of.
    pub fn length(start: &[u8], ims: &Database) -> usize {
        if start.get(8) != Some(&b'(') {
            return 9;
        }
        let name = String::from_utf8_lossy(&start[..8]).trim_end().to_string();
        let key = if name == ims.root.name {
            ims.root.key_len
        } else {
            ims.child.key_len
        };
        9 + 8 + 2 + key + 1
    }
}
