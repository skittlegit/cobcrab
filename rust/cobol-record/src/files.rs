//! COBOL files as GnuCOBOL 3.2 runs them: indexed (VSAM KSDS) and fixed
//! record sequential files, with the file status codes GnuCOBOL sets.
//!
//! The status codes are not taken from the standard. They are recorded from
//! cobc (`cobcrab.filestatus`) and replayed by this crate's tests; where
//! GnuCOBOL's BDB handler differs from the standard or from IBM VSAM, the
//! GnuCOBOL code is the one returned here and the difference is noted.
//!
//! An indexed file lives on disk as its records in primary-key order, the
//! form IDCAMS REPRO unloads a KSDS to. The records stay there: OPEN builds
//! an index of the keys, READ reads a record, REWRITE writes it in place and
//! WRITE appends; CLOSE puts the file back in key order if a WRITE broke
//! it. So memory grows with the keys, not the records. A file is not shared
//! between programs while both have it open.
//!
//! Keys compare byte by byte on the storage image (ASCII), as GnuCOBOL's
//! default collation does. A mainframe compares the EBCDIC bytes, so keys
//! that mix letters and digits come back in a different order there.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::ops::Bound;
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

/// Make `position` stand after `key`, reusing its buffer.
fn place(position: &mut Position, key: &[u8]) {
    match position {
        Position::After(at) => {
            at.clear();
            at.extend_from_slice(key);
        }
        _ => *position = Position::After(key.to_vec()),
    }
}

/// The slot of a key whose record no longer carries it.
const GONE: u64 = u64::MAX;

/// No place in the sorted keys is known.
const NOWHERE: usize = usize::MAX;

/// Fixed-length keys and the slots of their records.
///
/// Most keys lie in one sorted array: those of a file loaded in key order
/// and those that WRITEs add in ascending order. A key written out of order
/// goes to a map beside it. A removed key keeps its place in the array with
/// the slot `GONE`, so adding it again needs no move.
#[derive(Debug)]
struct KeyIndex {
    len: usize,
    keys: Vec<u8>,
    slots: Vec<u64>,
    added: BTreeMap<Vec<u8>, u64>,
}

impl KeyIndex {
    fn new(len: usize) -> Self {
        KeyIndex {
            len,
            keys: Vec::new(),
            slots: Vec::new(),
            added: BTreeMap::new(),
        }
    }

    fn clear(&mut self) {
        self.keys = Vec::new();
        self.slots = Vec::new();
        self.added.clear();
    }

    fn count(&self) -> usize {
        self.slots.len()
    }

    fn key(&self, i: usize) -> &[u8] {
        &self.keys[i * self.len..(i + 1) * self.len]
    }

    /// `key`'s place in the array: `Ok` if it is there, else where it
    /// would go.
    fn search(&self, key: &[u8]) -> Result<usize, usize> {
        let (mut low, mut high) = (0, self.count());
        while low < high {
            let mid = low + (high - low) / 2;
            match self.key(mid).cmp(key) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return Ok(mid),
            }
        }
        Err(low)
    }

    fn get(&self, key: &[u8]) -> Option<u64> {
        match self.search(key) {
            Ok(i) => Some(self.slots[i]).filter(|&slot| slot != GONE),
            Err(_) => self.added.get(key).copied(),
        }
    }

    /// Add `key` at `slot`; false if it is there already.
    fn insert(&mut self, key: &[u8], slot: u64) -> bool {
        match self.search(key) {
            Ok(i) if self.slots[i] == GONE => self.slots[i] = slot,
            Ok(_) => return false,
            Err(_) if self.added.contains_key(key) => return false,
            Err(i) if i == self.count() => self.push(key, slot),
            Err(_) => {
                self.added.insert(key.to_vec(), slot);
            }
        }
        true
    }

    fn remove(&mut self, key: &[u8]) {
        match self.search(key) {
            Ok(i) => self.slots[i] = GONE,
            Err(_) => {
                self.added.remove(key);
            }
        }
    }

    /// Room for `n` more keys in the array.
    fn reserve(&mut self, n: usize) {
        self.keys.reserve_exact(n * self.len);
        self.slots.reserve_exact(n);
    }

    /// Append to the array, in any order: `sort` puts it right.
    fn push(&mut self, key: &[u8], slot: u64) {
        self.keys.extend_from_slice(key);
        self.slots.push(slot);
    }

    /// Sort the array; false if two keys are equal.
    fn sort(&mut self) -> bool {
        let n = self.count();
        if (1..n).all(|i| self.key(i - 1) < self.key(i)) {
            return true;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_unstable_by(|&a, &b| self.key(a).cmp(self.key(b)));
        if order.windows(2).any(|w| self.key(w[0]) == self.key(w[1])) {
            return false;
        }
        let mut keys = Vec::with_capacity(self.keys.len());
        let mut slots = Vec::with_capacity(n);
        for &i in &order {
            keys.extend_from_slice(self.key(i));
            slots.push(self.slots[i]);
        }
        self.keys = keys;
        self.slots = slots;
        true
    }

    /// The highest key (of a primary index, where no key is `GONE`).
    fn last(&self) -> Option<&[u8]> {
        let array = self.count().checked_sub(1).map(|i| self.key(i));
        let added = self.added.last_key_value().map(|(k, _)| k.as_slice());
        array.max(added)
    }

    /// The lowest key above `after` (above none: the lowest), its slot and
    /// its place in the array if it is there. `hint` is where `after` was
    /// found last.
    fn next_after(&self, after: Option<&[u8]>, hint: usize) -> Option<(&[u8], u64, usize)> {
        let mut i = match after {
            None => 0,
            Some(key) if hint < self.count() && self.key(hint) == key => hint + 1,
            Some(key) => match self.search(key) {
                Ok(i) => i + 1,
                Err(i) => i,
            },
        };
        while i < self.count() && self.slots[i] == GONE {
            i += 1;
        }
        let array = (i < self.count()).then(|| (self.key(i), self.slots[i], i));
        let added = match after {
            None => self.added.iter().next(),
            Some(key) => self
                .added
                .range::<[u8], _>((Bound::Excluded(key), Bound::Unbounded))
                .next(),
        }
        .map(|(k, &slot)| (k.as_slice(), slot, NOWHERE));
        match (array, added) {
            (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
            (a, b) => a.or(b),
        }
    }

    /// Every slot, in key order.
    fn for_each_in_order(&self, mut f: impl FnMut(u64) -> io::Result<()>) -> io::Result<()> {
        let mut added = self.added.iter().peekable();
        for i in 0..self.count() {
            if self.slots[i] == GONE {
                continue;
            }
            while let Some((_, &slot)) = added.next_if(|(k, _)| k.as_slice() < self.key(i)) {
                f(slot)?;
            }
            f(self.slots[i])?;
        }
        added.try_for_each(|(_, &slot)| f(slot))
    }
}

/// An indexed file (`ORGANIZATION IS INDEXED`) with unique keys.
///
/// The records stay on disk. OPEN reads the file once to build the key
/// index (each key and its record's place in the file); a keyed or
/// sequential READ reads that record, REWRITE writes it back in place, and
/// WRITE appends. CLOSE leaves the file in key order again, rewriting it
/// only if a WRITE broke the order. Memory grows with the keys, not with
/// the records.
#[derive(Debug)]
pub struct IndexedFile {
    path: PathBuf,
    record_len: usize,
    access: Access,
    key: Range<usize>,
    alternates: Vec<Range<usize>>,
    /// Primary key to the record's slot (its number in the file).
    index: KeyIndex,
    /// Per alternate key: its value to the slot of its record.
    indexes: Vec<KeyIndex>,
    /// The file the records are in while it is open: the data set itself,
    /// or for OPEN OUTPUT a new file that CLOSE puts in its place.
    store: Option<Box<Store>>,
    mode: Option<OpenMode>,
    position: Position,
    /// Where `position`'s key is in the primary index's array, if known.
    hint: usize,
    /// The last key written in sequential access: keys must ascend.
    last_written: Option<Vec<u8>>,
}

/// How much a read in slot order reads ahead, and how many appended bytes
/// are held before they are written.
const AHEAD: usize = 64 * 1024;

/// The open file. Reads and writes are positional; a read that follows the
/// one before it reads ahead, and appends are written in blocks.
#[derive(Debug)]
struct Store {
    file: fs::File,
    /// Bytes read ahead, from `window_at`.
    window: Vec<u8>,
    window_at: u64,
    /// Where the last read ended.
    next: u64,
    /// Appended records not yet written, from `tail_at`.
    tail: Vec<u8>,
    tail_at: u64,
    /// Records in the file.
    slots: u64,
    /// Slots are still in key order (no WRITE has broken it).
    sorted: bool,
    /// The path the records are written to before CLOSE renames it.
    working: Option<PathBuf>,
}

impl Store {
    fn new(file: fs::File, working: Option<PathBuf>) -> Self {
        Store {
            file,
            window: Vec::new(),
            window_at: 0,
            next: 0,
            tail: Vec::new(),
            tail_at: 0,
            slots: 0,
            sorted: true,
            working,
        }
    }

    fn read(&mut self, slot: u64, area: &mut [u8]) -> io::Result<()> {
        let len = area.len();
        let offset = slot * len as u64;
        if !self.tail.is_empty() && offset >= self.tail_at {
            let start = (offset - self.tail_at) as usize;
            area.copy_from_slice(&self.tail[start..start + len]);
            return Ok(());
        }
        let window_end = self.window_at + self.window.len() as u64;
        if offset >= self.window_at && offset + len as u64 <= window_end {
            let start = (offset - self.window_at) as usize;
            area.copy_from_slice(&self.window[start..start + len]);
        } else if offset == self.next {
            self.window.resize(AHEAD.max(len), 0);
            let n = read_full_at(&self.file, &mut self.window, offset)?;
            self.window.truncate(n);
            self.window_at = offset;
            if n < len {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            area.copy_from_slice(&self.window[..len]);
        } else if read_full_at(&self.file, area, offset)? < len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.next = offset + len as u64;
        Ok(())
    }

    fn write(&mut self, slot: u64, record: &[u8]) -> io::Result<()> {
        let offset = slot * record.len() as u64;
        if slot == self.slots {
            if self.tail.is_empty() {
                self.tail_at = offset;
            }
            self.tail.extend_from_slice(record);
            if self.tail.len() >= AHEAD {
                self.flush()?;
            }
            return Ok(());
        }
        if !self.tail.is_empty() && offset >= self.tail_at {
            let start = (offset - self.tail_at) as usize;
            self.tail[start..start + record.len()].copy_from_slice(record);
            return Ok(());
        }
        write_all_at(&self.file, record, offset)?;
        // Keep the bytes read ahead current.
        let end = offset + record.len() as u64;
        let window_end = self.window_at + self.window.len() as u64;
        let (from, to) = (offset.max(self.window_at), end.min(window_end));
        if from < to {
            let w = (from - self.window_at) as usize..(to - self.window_at) as usize;
            let r = (from - offset) as usize..(to - offset) as usize;
            self.window[w].copy_from_slice(&record[r]);
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.tail.is_empty() {
            write_all_at(&self.file, &self.tail, self.tail_at)?;
            self.tail.clear();
        }
        Ok(())
    }
}

impl Drop for Store {
    /// A program that ends without CLOSE still leaves its appends on disk.
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(unix)]
fn read_at(file: &fs::File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, offset)
}

#[cfg(windows)]
fn read_at(file: &fs::File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, offset)
}

#[cfg(unix)]
fn write_at(file: &fs::File, buf: &[u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::write_at(file, buf, offset)
}

#[cfg(windows)]
fn write_at(file: &fs::File, buf: &[u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_write(file, buf, offset)
}

/// Read until `buf` is full or the file ends; the bytes read.
fn read_full_at(file: &fs::File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match read_at(file, &mut buf[n..], offset + n as u64) {
            Ok(0) => break,
            Ok(read) => n += read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn write_all_at(file: &fs::File, buf: &[u8], offset: u64) -> io::Result<()> {
    let mut n = 0;
    while n < buf.len() {
        match write_at(file, &buf[n..], offset + n as u64) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(written) => n += written,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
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
            index: KeyIndex::new(key.len),
            indexes: alternates.iter().map(|k| KeyIndex::new(k.len)).collect(),
            store: None,
            mode: None,
            position: Position::Start,
            hint: NOWHERE,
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
        self.hint = NOWHERE;
        self.last_written = None;
        let opened = if mode == OpenMode::Output {
            let working = self.path.with_extension("new");
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&working)
                .map(|file| (file, Some(working)))
        } else {
            fs::OpenOptions::new()
                .read(true)
                .write(mode.writes())
                .open(&self.path)
                .map(|file| (file, None))
        };
        let (file, working) = match opened {
            Ok(opened) => opened,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Status::FILE_NOT_FOUND,
            Err(_) => return Status::PERMANENT_ERROR,
        };
        let mut store = Box::new(Store::new(file, working));
        if mode != OpenMode::Output && !self.load(&mut store) {
            self.clear();
            return Status::PERMANENT_ERROR;
        }
        self.store = Some(store);
        self.mode = Some(mode);
        Status::OK
    }

    /// Index every record of the file, in the order it holds them.
    fn load(&mut self, store: &mut Store) -> bool {
        let Ok(meta) = store.file.metadata() else {
            return false;
        };
        let len = self.record_len as u64;
        if meta.len() % len != 0 {
            return false;
        }
        let count = meta.len() / len;
        self.index.reserve(count as usize);
        for index in &mut self.indexes {
            index.reserve(count as usize);
        }
        let mut record = vec![0u8; self.record_len];
        for slot in 0..count {
            if store.read(slot, &mut record).is_err() {
                return false;
            }
            let key = &record[self.key.clone()];
            if store.sorted && self.index.last().is_some_and(|last| last >= key) {
                store.sorted = false;
            }
            self.index.push(key, slot);
            for (index, alt) in self.indexes.iter_mut().zip(&self.alternates) {
                index.push(&record[alt.clone()], slot);
            }
        }
        store.slots = count;
        (store.sorted || self.index.sort()) && self.indexes.iter_mut().all(KeyIndex::sort)
    }

    pub fn close(&mut self) -> Status {
        let Some(mode) = self.mode.take() else {
            return Status::NOT_OPEN;
        };
        let store = self.store.take().expect("an open file has its store");
        let status = if mode.writes() {
            match self.save(store) {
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
        self.index.clear();
        for index in &mut self.indexes {
            index.clear();
        }
    }

    /// Leave the data set as its records in primary-key order: as it is if
    /// no WRITE broke the order, else rewritten.
    fn save(&self, mut store: Box<Store>) -> io::Result<()> {
        store.flush()?;
        let target = store.working.clone().unwrap_or_else(|| self.path.clone());
        if !store.sorted {
            let partial = self.path.with_extension("partial");
            let mut out = io::BufWriter::new(fs::File::create(&partial)?);
            let mut record = vec![0u8; self.record_len];
            self.index.for_each_in_order(|slot| {
                store.read(slot, &mut record)?;
                out.write_all(&record)
            })?;
            out.flush()?;
            drop(out);
            drop(store);
            fs::rename(&partial, &self.path)?;
            if target != self.path {
                fs::remove_file(&target)?;
            }
            return Ok(());
        }
        drop(store);
        if target != self.path {
            fs::rename(&target, &self.path)?;
        }
        Ok(())
    }

    /// Does an alternate key of `record` belong to another record than the
    /// one at `own_slot`?
    fn alternate_clash(&self, record: &[u8], own_slot: Option<u64>) -> bool {
        self.indexes
            .iter()
            .zip(&self.alternates)
            .any(|(index, alt)| {
                index
                    .get(&record[alt.clone()])
                    .is_some_and(|slot| Some(slot) != own_slot)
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

    /// Read the record at `slot` into `area`.
    fn fetch(&mut self, slot: u64, area: &mut [u8]) -> Status {
        let store = self.store.as_mut().expect("an open file has its store");
        match store.read(slot, area) {
            Ok(()) => Status::OK,
            Err(_) => Status::PERMANENT_ERROR,
        }
    }

    /// `READ file NEXT` into the record area.
    pub fn read_next(&mut self, area: &mut [u8]) -> Status {
        assert_ne!(self.access, Access::Random, "READ NEXT in random access");
        self.check_record(area);
        if !self.mode.is_some_and(OpenMode::reads) {
            return Status::NOT_OPEN_FOR_READ;
        }
        let after = match &self.position {
            Position::Start => None,
            Position::After(key) => Some(key.as_slice()),
            Position::PastEnd => return Status::READ_AFTER_END,
        };
        let Some((key, slot, hint)) = self.index.next_after(after, self.hint) else {
            self.position = Position::PastEnd;
            return Status::AT_END;
        };
        place(&mut self.position, key);
        self.hint = hint;
        self.fetch(slot, area)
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
        let key = &area[self.key.clone()];
        let Some(slot) = self.index.get(key) else {
            return Status::NOT_FOUND;
        };
        place(&mut self.position, key);
        self.hint = NOWHERE;
        self.fetch(slot, area)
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
        let Some(slot) = self.indexes[alternate].get(&area[range]) else {
            return Status::NOT_FOUND;
        };
        let status = self.fetch(slot, area);
        place(&mut self.position, &area[self.key.clone()]);
        self.hint = NOWHERE;
        status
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
        if self.index.get(key).is_some() || self.alternate_clash(record, None) {
            return Status::DUPLICATE_KEY;
        }
        let ascending = self.index.last().is_none_or(|last| last < key);
        let store = self.store.as_mut().expect("an open file has its store");
        let slot = store.slots;
        if store.write(slot, record).is_err() {
            return Status::PERMANENT_ERROR;
        }
        store.slots += 1;
        store.sorted &= ascending;
        self.index.insert(key, slot);
        for (index, alt) in self.indexes.iter_mut().zip(&self.alternates) {
            index.insert(&record[alt.clone()], slot);
        }
        if self.access == Access::Sequential {
            match &mut self.last_written {
                Some(last) => {
                    last.clear();
                    last.extend_from_slice(key);
                }
                None => self.last_written = Some(key.to_vec()),
            }
        }
        Status::OK
    }

    /// `REWRITE record` in random or dynamic access: replaces the record
    /// with the same primary key, where it lies in the file.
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
        let Some(slot) = self.index.get(&record[self.key.clone()]) else {
            return Status::REWRITE_NOT_FOUND;
        };
        if self.alternate_clash(record, Some(slot)) {
            return Status::DUPLICATE_KEY;
        }
        if !self.alternates.is_empty() {
            let mut old = vec![0u8; self.record_len];
            let status = self.fetch(slot, &mut old);
            if !status.is_ok() {
                return status;
            }
            for (index, alt) in self.indexes.iter_mut().zip(&self.alternates) {
                index.remove(&old[alt.clone()]);
                index.insert(&record[alt.clone()], slot);
            }
        }
        let store = self.store.as_mut().expect("an open file has its store");
        match store.write(slot, record) {
            Ok(()) => Status::OK,
            Err(_) => Status::PERMANENT_ERROR,
        }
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
    reader: Option<io::BufReader<fs::File>>,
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
            reader: None,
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
        self.at_end = false;
        match mode {
            OpenMode::Input => match fs::File::open(&self.path) {
                Ok(file) => self.reader = Some(io::BufReader::with_capacity(64 * 1024, file)),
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
        self.reader = None;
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
        let reader = self.reader.as_mut().expect("open for input");
        let mut n = 0;
        while n < area.len() {
            match reader.read(&mut area[n..]) {
                Ok(0) => break,
                Ok(read) => n += read,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Status::PERMANENT_ERROR,
            }
        }
        if n == 0 {
            self.at_end = true;
            return Status::AT_END;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(index: &KeyIndex) -> Vec<(Vec<u8>, u64)> {
        let mut seen = Vec::new();
        let (mut after, mut hint) = (None::<Vec<u8>>, NOWHERE);
        while let Some((key, slot, at)) = index.next_after(after.as_deref(), hint) {
            seen.push((key.to_vec(), slot));
            after = Some(key.to_vec());
            hint = at;
        }
        seen
    }

    #[test]
    fn keys_written_out_of_order_merge_with_the_sorted_ones() {
        let mut index = KeyIndex::new(1);
        for (key, slot) in [(b"b", 0), (b"d", 1), (b"a", 2), (b"c", 3), (b"e", 4)] {
            assert!(index.insert(key, slot));
        }
        assert!(!index.insert(b"a", 9));
        assert!(!index.insert(b"d", 9));
        assert_eq!(index.added.len(), 2); // a and c
        assert_eq!(index.last(), Some(&b"e"[..]));
        index.remove(b"d");
        index.remove(b"a");
        assert_eq!(index.get(b"d"), None);
        let keys =
            |v: Vec<(Vec<u8>, u64)>| v.into_iter().map(|(k, s)| (k[0], s)).collect::<Vec<_>>();
        assert_eq!(keys(walk(&index)), [(b'b', 0), (b'c', 3), (b'e', 4)]);
        assert!(index.insert(b"d", 7));
        let mut order = Vec::new();
        index
            .for_each_in_order(|slot| {
                order.push(slot);
                Ok(())
            })
            .unwrap();
        assert_eq!(order, [0, 3, 7, 4]);
        assert_eq!(
            keys(walk(&index)),
            [(b'b', 0), (b'c', 3), (b'd', 7), (b'e', 4)]
        );
    }

    #[test]
    fn a_loaded_index_sorts_and_finds_duplicates() {
        let mut index = KeyIndex::new(2);
        for (key, slot) in [(b"30", 0), (b"10", 1), (b"20", 2)] {
            index.push(key, slot);
        }
        assert!(index.sort());
        assert_eq!(index.get(b"10"), Some(1));
        assert_eq!(index.search(b"20"), Ok(1));
        index.push(b"20", 3);
        assert!(!index.sort());
    }
}
