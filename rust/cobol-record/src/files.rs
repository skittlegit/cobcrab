//! COBOL files as GnuCOBOL 3.2 runs them: indexed (VSAM KSDS) and fixed
//! record sequential files, with the file status codes GnuCOBOL sets.
//!
//! The status codes are not taken from the standard. They are recorded from
//! cobc (`cobcrab.filestatus`) and replayed by this crate's tests; where
//! GnuCOBOL's BDB handler differs from the standard or from IBM VSAM, the
//! GnuCOBOL code is the one returned here and the difference is noted.
//!
//! An indexed file lives on disk as its records in primary-key order, the
//! form IDCAMS REPRO unloads a KSDS to. OPEN reads it into memory and CLOSE
//! of a file opened for output or I-O writes it back; that is enough for the
//! batch programs this crate serves, not for files larger than memory or
//! for sharing a file between programs while both have it open.
//!
//! Keys compare byte by byte on the storage image (ASCII), as GnuCOBOL's
//! default collation does. A mainframe compares the EBCDIC bytes, so keys
//! that mix letters and digits come back in a different order there.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// A two-character file status (`FILE STATUS IS ...`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Status(pub [u8; 2]);

impl Status {
    pub const OK: Status = Status(*b"00");
    /// End of file on a sequential READ.
    pub const AT_END: Status = Status(*b"10");
    /// A WRITE in sequential access whose key does not ascend.
    pub const SEQUENCE_ERROR: Status = Status(*b"21");
    /// GnuCOBOL's BDB handler returns this for a REWRITE whose key is not
    /// in the file, in random and dynamic access too; the standard and IBM
    /// VSAM return 23.
    pub const REWRITE_NOT_FOUND: Status = Status(*b"21");
    pub const DUPLICATE_KEY: Status = Status(*b"22");
    pub const NOT_FOUND: Status = Status(*b"23");
    /// A failure this crate has no GnuCOBOL code for (an unreadable file).
    pub const PERMANENT_ERROR: Status = Status(*b"30");
    pub const FILE_NOT_FOUND: Status = Status(*b"35");
    pub const ALREADY_OPEN: Status = Status(*b"41");
    pub const NOT_OPEN: Status = Status(*b"42");
    /// A WRITE of a variable-length record shorter than its minimum.
    pub const RECORD_LENGTH: Status = Status(*b"44");
    /// A sequential READ after the end-of-file condition.
    pub const READ_AFTER_END: Status = Status(*b"46");
    pub const NOT_OPEN_FOR_READ: Status = Status(*b"47");
    pub const NOT_OPEN_FOR_WRITE: Status = Status(*b"48");
    pub const NOT_OPEN_FOR_REWRITE: Status = Status(*b"49");

    pub fn as_bytes(&self) -> &[u8; 2] {
        &self.0
    }

    pub fn is_ok(&self) -> bool {
        *self == Status::OK
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.0[0] as char, self.0[1] as char)
    }
}

impl fmt::Debug for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Status({self})")
    }
}

/// `OPEN INPUT | OUTPUT | I-O | EXTEND`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Input,
    Output,
    InputOutput,
    Extend,
}

impl OpenMode {
    fn reads(self) -> bool {
        matches!(self, OpenMode::Input | OpenMode::InputOutput)
    }

    fn writes(self) -> bool {
        !matches!(self, OpenMode::Input)
    }
}

/// `ACCESS MODE IS SEQUENTIAL | RANDOM` (DYNAMIC has no recorded statuses
/// yet). It decides which statements a program may use, which cobc checks
/// at compile time; calling a statement the access mode does not allow
/// panics here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Sequential,
    Random,
}

/// Where `ASSIGN TO name` points, resolved as libcob does: the environment
/// variables `DD_name`, `dd_name` and `name`, else a file called `name` in
/// the working directory.
pub fn assigned(name: &str) -> PathBuf {
    for var in [format!("DD_{name}"), format!("dd_{name}"), name.to_string()] {
        if let Some(value) = std::env::var_os(var) {
            if !value.is_empty() {
                return PathBuf::from(value);
            }
        }
    }
    PathBuf::from(name)
}

/// A key of an indexed file: `len` bytes at `offset` in the record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub offset: usize,
    pub len: usize,
}

impl Key {
    pub const fn new(offset: usize, len: usize) -> Self {
        Key { offset, len }
    }

    fn range(&self) -> Range<usize> {
        self.offset..self.offset + self.len
    }
}

/// Where READ NEXT continues from.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Position {
    Start,
    After(Vec<u8>),
    /// A READ NEXT already returned end of file.
    PastEnd,
}

/// An indexed file (`ORGANIZATION IS INDEXED`) with unique keys.
#[derive(Debug)]
pub struct IndexedFile {
    path: PathBuf,
    record_len: usize,
    access: Access,
    key: Range<usize>,
    alternates: Vec<Range<usize>>,
    records: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Per alternate key: its value to the primary key of its record.
    indexes: Vec<BTreeMap<Vec<u8>, Vec<u8>>>,
    mode: Option<OpenMode>,
    position: Position,
    /// The last key written in sequential access: keys must ascend.
    last_written: Option<Vec<u8>>,
}

impl IndexedFile {
    /// `key` is the RECORD KEY; `alternates` are ALTERNATE RECORD KEYs
    /// without DUPLICATES.
    pub fn new(
        path: impl Into<PathBuf>,
        record_len: usize,
        access: Access,
        key: Key,
        alternates: &[Key],
    ) -> Self {
        IndexedFile {
            path: path.into(),
            record_len,
            access,
            key: key.range(),
            alternates: alternates.iter().map(Key::range).collect(),
            records: BTreeMap::new(),
            indexes: vec![BTreeMap::new(); alternates.len()],
            mode: None,
            position: Position::Start,
            last_written: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_open(&self) -> bool {
        self.mode.is_some()
    }

    pub fn open(&mut self, mode: OpenMode) -> Status {
        if self.mode.is_some() {
            return Status::ALREADY_OPEN;
        }
        self.clear();
        self.position = Position::Start;
        self.last_written = None;
        if mode != OpenMode::Output {
            let data = match fs::read(&self.path) {
                Ok(data) => data,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Status::FILE_NOT_FOUND;
                }
                Err(_) => return Status::PERMANENT_ERROR,
            };
            if !data.len().is_multiple_of(self.record_len) {
                return Status::PERMANENT_ERROR;
            }
            for record in data.chunks(self.record_len) {
                if !self.insert(record).is_ok() {
                    self.clear();
                    return Status::PERMANENT_ERROR;
                }
            }
        }
        self.mode = Some(mode);
        Status::OK
    }

    pub fn close(&mut self) -> Status {
        let Some(mode) = self.mode.take() else {
            return Status::NOT_OPEN;
        };
        let status = if mode.writes() {
            match self.save() {
                Ok(()) => Status::OK,
                Err(_) => Status::PERMANENT_ERROR,
            }
        } else {
            Status::OK
        };
        self.clear();
        status
    }

    fn clear(&mut self) {
        self.records.clear();
        for index in &mut self.indexes {
            index.clear();
        }
    }

    /// The records in primary-key order, as CLOSE writes them.
    fn save(&self) -> io::Result<()> {
        let mut data = Vec::with_capacity(self.records.len() * self.record_len);
        for record in self.records.values() {
            data.extend_from_slice(record);
        }
        let partial = self.path.with_extension("partial");
        fs::write(&partial, data)?;
        fs::rename(&partial, &self.path)
    }

    fn insert(&mut self, record: &[u8]) -> Status {
        let key = record[self.key.clone()].to_vec();
        if self.records.contains_key(&key) || self.alternate_clash(record, None) {
            return Status::DUPLICATE_KEY;
        }
        for (index, alt) in self.indexes.iter_mut().zip(&self.alternates) {
            index.insert(record[alt.clone()].to_vec(), key.clone());
        }
        self.records.insert(key, record.to_vec());
        Status::OK
    }

    /// Does an alternate key of `record` equal that of another record than
    /// the one stored under `own_key`?
    fn alternate_clash(&self, record: &[u8], own_key: Option<&[u8]>) -> bool {
        self.indexes
            .iter()
            .zip(&self.alternates)
            .any(|(index, alt)| match index.get(&record[alt.clone()]) {
                Some(key) => Some(key.as_slice()) != own_key,
                None => false,
            })
    }

    fn check_record(&self, record: &[u8]) {
        assert_eq!(
            record.len(),
            self.record_len,
            "{}: record length",
            self.path.display()
        );
    }

    /// `READ file NEXT` into the record area.
    pub fn read_next(&mut self, area: &mut [u8]) -> Status {
        assert_ne!(self.access, Access::Random, "READ NEXT in random access");
        self.check_record(area);
        if !self.mode.is_some_and(OpenMode::reads) {
            return Status::NOT_OPEN_FOR_READ;
        }
        let next = match &self.position {
            Position::Start => self.records.iter().next(),
            Position::After(key) => self
                .records
                .range::<Vec<u8>, _>((std::ops::Bound::Excluded(key), std::ops::Bound::Unbounded))
                .next(),
            Position::PastEnd => return Status::READ_AFTER_END,
        };
        match next {
            Some((key, record)) => {
                area.copy_from_slice(record);
                self.position = Position::After(key.clone());
                Status::OK
            }
            None => {
                self.position = Position::PastEnd;
                Status::AT_END
            }
        }
    }

    /// `READ file` by the primary key held in the record area.
    pub fn read(&mut self, area: &mut [u8]) -> Status {
        assert_ne!(
            self.access,
            Access::Sequential,
            "keyed READ in sequential access"
        );
        self.check_record(area);
        if !self.mode.is_some_and(OpenMode::reads) {
            return Status::NOT_OPEN_FOR_READ;
        }
        let key = area[self.key.clone()].to_vec();
        match self.records.get(&key) {
            Some(record) => {
                area.copy_from_slice(record);
                self.position = Position::After(key);
                Status::OK
            }
            None => Status::NOT_FOUND,
        }
    }

    /// `READ file KEY IS alternate` by the `alternate`-th alternate key
    /// held in the record area.
    pub fn read_by(&mut self, alternate: usize, area: &mut [u8]) -> Status {
        assert_ne!(
            self.access,
            Access::Sequential,
            "keyed READ in sequential access"
        );
        self.check_record(area);
        if !self.mode.is_some_and(OpenMode::reads) {
            return Status::NOT_OPEN_FOR_READ;
        }
        let range = self.alternates[alternate].clone();
        let found = self.indexes[alternate]
            .get(&area[range])
            .and_then(|key| self.records.get_key_value(key));
        match found {
            Some((key, record)) => {
                area.copy_from_slice(record);
                self.position = Position::After(key.clone());
                Status::OK
            }
            None => Status::NOT_FOUND,
        }
    }

    /// `WRITE record`. In sequential access each key must be higher than
    /// the one written before it (status 21 otherwise).
    pub fn write(&mut self, record: &[u8]) -> Status {
        self.check_record(record);
        if !self.mode.is_some_and(OpenMode::writes) {
            return Status::NOT_OPEN_FOR_WRITE;
        }
        let key = &record[self.key.clone()];
        if self.access == Access::Sequential
            && self.last_written.as_deref().is_some_and(|last| key <= last)
        {
            return Status::SEQUENCE_ERROR;
        }
        let status = self.insert(record);
        if status.is_ok() && self.access == Access::Sequential {
            self.last_written = Some(key.to_vec());
        }
        status
    }

    /// `REWRITE record` in random or dynamic access: replaces the record
    /// with the same primary key.
    pub fn rewrite(&mut self, record: &[u8]) -> Status {
        assert_ne!(
            self.access,
            Access::Sequential,
            "REWRITE in sequential access"
        );
        self.check_record(record);
        if self.mode != Some(OpenMode::InputOutput) {
            return Status::NOT_OPEN_FOR_REWRITE;
        }
        let key = record[self.key.clone()].to_vec();
        if !self.records.contains_key(&key) {
            return Status::REWRITE_NOT_FOUND;
        }
        if self.alternate_clash(record, Some(&key)) {
            return Status::DUPLICATE_KEY;
        }
        let old = self.records.insert(key.clone(), record.to_vec());
        let old = old.expect("checked above");
        for (index, alt) in self.indexes.iter_mut().zip(&self.alternates) {
            index.remove(&old[alt.clone()]);
            index.insert(record[alt.clone()].to_vec(), key.clone());
        }
        Status::OK
    }
}

/// A record sequential file (`ORGANIZATION IS SEQUENTIAL`). Fixed-length
/// records (RECFM=F) lie back to back, nothing between them; a file of
/// variable-length records ([`SequentialFile::varying`]) is written as
/// GnuCOBOL 3.2 writes one, each record after a 4-byte header.
#[derive(Debug)]
pub struct SequentialFile {
    path: PathBuf,
    record_len: usize,
    /// `RECORD IS VARYING IN SIZE FROM min`: the shortest record.
    min_len: Option<usize>,
    mode: Option<OpenMode>,
    data: Vec<u8>,
    offset: usize,
    at_end: bool,
    writer: Option<io::BufWriter<fs::File>>,
}

impl SequentialFile {
    pub fn new(path: impl Into<PathBuf>, record_len: usize) -> Self {
        SequentialFile {
            path: path.into(),
            record_len,
            min_len: None,
            mode: None,
            data: Vec::new(),
            offset: 0,
            at_end: false,
            writer: None,
        }
    }

    /// A file of variable-length records, `RECORD IS VARYING IN SIZE FROM
    /// min_len TO record_len DEPENDING ON item`; written with
    /// [`SequentialFile::write_varying`].
    pub fn varying(path: impl Into<PathBuf>, min_len: usize, record_len: usize) -> Self {
        SequentialFile {
            min_len: Some(min_len),
            ..SequentialFile::new(path, record_len)
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_open(&self) -> bool {
        self.mode.is_some()
    }

    pub fn open(&mut self, mode: OpenMode) -> Status {
        if self.mode.is_some() {
            return Status::ALREADY_OPEN;
        }
        self.offset = 0;
        self.at_end = false;
        match mode {
            OpenMode::Input => match fs::read(&self.path) {
                Ok(data) => self.data = data,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Status::FILE_NOT_FOUND;
                }
                Err(_) => return Status::PERMANENT_ERROR,
            },
            OpenMode::Output | OpenMode::Extend => {
                let file = if mode == OpenMode::Output {
                    fs::File::create(&self.path)
                } else {
                    fs::OpenOptions::new().append(true).open(&self.path)
                };
                match file {
                    Ok(file) => self.writer = Some(io::BufWriter::new(file)),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        return Status::FILE_NOT_FOUND;
                    }
                    Err(_) => return Status::PERMANENT_ERROR,
                }
            }
            OpenMode::InputOutput => unimplemented!("I-O on a sequential file"),
        }
        self.mode = Some(mode);
        Status::OK
    }

    pub fn close(&mut self) -> Status {
        if self.mode.take().is_none() {
            return Status::NOT_OPEN;
        }
        self.data.clear();
        match self.writer.take().map(|mut w| w.flush()) {
            Some(Err(_)) => Status::PERMANENT_ERROR,
            _ => Status::OK,
        }
    }

    /// `READ file [NEXT]` into the record area. A partial last record is
    /// returned with status 00, as GnuCOBOL does: only its bytes are moved,
    /// and the rest of the area keeps what it held before.
    pub fn read_next(&mut self, area: &mut [u8]) -> Status {
        assert_eq!(area.len(), self.record_len, "record length");
        if self.mode != Some(OpenMode::Input) {
            return Status::NOT_OPEN_FOR_READ;
        }
        if self.at_end {
            return Status::READ_AFTER_END;
        }
        let rest = &self.data[self.offset..];
        if rest.is_empty() {
            self.at_end = true;
            return Status::AT_END;
        }
        let n = rest.len().min(self.record_len);
        area[..n].copy_from_slice(&rest[..n]);
        self.offset += n;
        Status::OK
    }

    /// `WRITE record`.
    pub fn write(&mut self, record: &[u8]) -> Status {
        assert_eq!(record.len(), self.record_len, "record length");
        assert!(self.min_len.is_none(), "a varying file: write_varying");
        match &mut self.writer {
            Some(writer) => match writer.write_all(record) {
                Ok(()) => Status::OK,
                Err(_) => Status::PERMANENT_ERROR,
            },
            None => Status::NOT_OPEN_FOR_WRITE,
        }
    }

    /// `WRITE record` to a file of variable-length records, `len` the
    /// DEPENDING ON item's value, as GnuCOBOL 3.2 writes it: a header (the
    /// length in 2 bytes big-endian, then 2 NULs) and the record's first
    /// `len` bytes. Shorter than the minimum is status 44 and nothing is
    /// written; longer than the record, the whole record is written.
    pub fn write_varying(&mut self, record: &[u8], len: usize) -> Status {
        assert_eq!(record.len(), self.record_len, "record length");
        let min = self.min_len.expect("a file of variable-length records");
        let Some(writer) = &mut self.writer else {
            return Status::NOT_OPEN_FOR_WRITE;
        };
        if len < min {
            return Status::RECORD_LENGTH;
        }
        let len = len.min(self.record_len);
        let header = [(len >> 8) as u8, len as u8, 0, 0];
        match writer
            .write_all(&header)
            .and_then(|()| writer.write_all(&record[..len]))
        {
            Ok(()) => Status::OK,
            Err(_) => Status::PERMANENT_ERROR,
        }
    }
}
