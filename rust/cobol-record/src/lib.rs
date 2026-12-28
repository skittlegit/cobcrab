//! Fixed-length COBOL records as Rust values.
//!
//! A record is its storage image as GnuCOBOL holds it in memory: a byte
//! array, with text and zoned digits in ASCII/Latin-1 and binary and packed
//! fields as raw bytes. Generated record types (`cobcrab.records`) wrap
//! such an image and describe their layout with a table of [`Spec`]s, which
//! this crate uses for field access, file conversion and checking.
//!
//! - [`Spec`]: one data item (group, alphanumeric or numeric) with its
//!   offset, length, REDEFINES views and copybook line.
//! - [`Selector`]: which REDEFINES view is live in a given record, decided by
//!   a discriminator field (e.g. `EXPORT-REC-TYPE` 'C' selects the customer
//!   view). Without one, every view is live.
//! - [`line_sequential`]: GnuCOBOL's LINE SEQUENTIAL reading rules.
//! - [`files`]: indexed (KSDS) and fixed sequential files with the file
//!   status codes GnuCOBOL sets.
//! - [`from_ebcdic`] / [`to_ebcdic`]: cp037 conversion of the text and zoned
//!   bytes of the live fields only; binary and packed bytes are left alone,
//!   which a whole-file code page conversion would corrupt.

pub mod civil;
pub mod ebcdic;
pub mod files;
pub mod functions;
pub mod reference;
pub mod runtime;
pub mod units;

pub use cobol_decimal;
use cobol_decimal::{Decimal, Edited, Field, FieldError, Pic, Usage};
use std::fmt;

/// What kind of item a [`Spec`] describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Group,
    Alnum,
    /// `PIC X(n) JUSTIFIED RIGHT`.
    Justified,
    Numeric(Pic),
    /// A numeric-edited item, its picture as written (`-ZZZ,ZZZ,ZZZ.ZZ`):
    /// text in storage, but a MOVE of a number into it edits.
    Edited(&'static str),
    /// `POINTER`, its bytes: a commarea may carry one, a port never follows it.
    Pointer,
    /// `COMP-1` or `COMP-2`, its bytes: only in a program's own storage.
    Float,
}

/// One data item occurrence of a record layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    /// COBOL name with subscripts, e.g. `EXP-CUST-ADDR-LINE(2)`.
    pub name: &'static str,
    pub offset: usize,
    pub len: usize,
    pub kind: Kind,
    /// The REDEFINES bases and views this item lies in, outermost first.
    pub views: &'static [&'static str],
    /// Line of the item in its copybook.
    pub line: u32,
}

impl Spec {
    pub fn is_filler(&self) -> bool {
        self.name == "FILLER" || self.name.starts_with("FILLER(")
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.offset..self.offset + self.len
    }

    /// Text and zoned-decimal bytes convert with the code page; binary and
    /// packed bytes do not.
    fn is_raw(&self) -> bool {
        matches!(self.kind, Kind::Numeric(pic) if pic.usage != Usage::Display)
    }
}

/// Chooses the live member of one REDEFINES set from a discriminator field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selector {
    /// Name of the discriminator item (outside the REDEFINES set).
    pub field: &'static str,
    /// Every member of the set: the redefined item and all its views.
    pub members: &'static [&'static str],
    /// Discriminator value (compared space-padded) to live member.
    pub cases: &'static [(&'static str, &'static str)],
}

/// A record layout: the item table and any view selectors.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub name: &'static str,
    pub len: usize,
    pub specs: &'static [Spec],
    pub selectors: &'static [Selector],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Length { expected: usize, got: usize },
    UnknownField(String),
    Overlap { text: String, raw: String },
    Field(String, FieldError),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecordError::Length { expected, got } => {
                write!(f, "record is {got} bytes, layout needs {expected}")
            }
            RecordError::UnknownField(name) => write!(f, "no field {name}"),
            RecordError::Overlap { text, raw } => write!(
                f,
                "live text item {text} overlaps live binary/packed item {raw}; \
                 a selector must choose between them"
            ),
            RecordError::Field(name, error) => write!(f, "{name}: {error}"),
        }
    }
}

impl std::error::Error for RecordError {}

impl Layout {
    pub fn spec(&self, name: &str) -> Result<&'static Spec, RecordError> {
        self.specs
            .iter()
            .find(|s| s.name == name)
            .ok_or_else(|| RecordError::UnknownField(name.to_string()))
    }

    /// Is `spec` part of the live view of `record`?
    pub fn is_live(&self, spec: &Spec, record: &[u8]) -> bool {
        spec.views.iter().all(|view| {
            match self.selectors.iter().find(|s| s.members.contains(view)) {
                None => true,
                Some(selector) => self.selected(selector, record) == Some(*view),
            }
        })
    }

    fn selected(&self, selector: &Selector, record: &[u8]) -> Option<&'static str> {
        let key = self.spec(selector.field).ok()?;
        let value = &record[key.range()];
        selector.cases.iter().find_map(|(case, member)| {
            let mut padded = case.as_bytes().to_vec();
            padded.resize(key.len, b' ');
            (padded == value).then_some(*member)
        })
    }

    /// Elementary items (FILLER included) live in `record`.
    pub fn live_elementary<'a>(
        &'a self,
        record: &'a [u8],
    ) -> impl Iterator<Item = &'static Spec> + 'a {
        self.specs
            .iter()
            .filter(move |s| s.kind != Kind::Group && self.is_live(s, record))
    }

    /// Which bytes are raw (binary/packed) in this record's live view.
    fn raw_map(&self, record: &[u8]) -> Result<Vec<bool>, RecordError> {
        let mut owner: Vec<Option<(&Spec, bool)>> = vec![None; self.len];
        for spec in self.live_elementary(record) {
            for slot in &mut owner[spec.range()] {
                if let Some((other, raw)) = *slot {
                    if raw != spec.is_raw() {
                        let (text, raw) = if raw { (spec, other) } else { (other, spec) };
                        return Err(RecordError::Overlap {
                            text: text.name.to_string(),
                            raw: raw.name.to_string(),
                        });
                    }
                }
                *slot = Some((spec, spec.is_raw()));
            }
        }
        Ok(owner
            .into_iter()
            .map(|slot| slot.is_some_and(|(_, raw)| raw))
            .collect())
    }

    fn check_len(&self, bytes: &[u8]) -> Result<(), RecordError> {
        if bytes.len() == self.len {
            Ok(())
        } else {
            Err(RecordError::Length {
                expected: self.len,
                got: bytes.len(),
            })
        }
    }

    /// Convert one EBCDIC (cp037) record to its GnuCOBOL storage image.
    pub fn from_ebcdic(&self, bytes: &[u8]) -> Result<Vec<u8>, RecordError> {
        self.check_len(bytes)?;
        // Discriminators are text outside the REDEFINES sets: read them from
        // a whole-record conversion, then convert by the live view.
        let provisional: Vec<u8> = bytes
            .iter()
            .map(|&b| ebcdic::TO_LATIN1[b as usize])
            .collect();
        let raw = self.raw_map(&provisional)?;
        Ok(bytes
            .iter()
            .zip(raw)
            .map(|(&b, raw)| {
                if raw {
                    b
                } else {
                    ebcdic::TO_LATIN1[b as usize]
                }
            })
            .collect())
    }

    /// Convert one storage image back to EBCDIC (cp037).
    pub fn to_ebcdic(&self, record: &[u8]) -> Result<Vec<u8>, RecordError> {
        self.check_len(record)?;
        let raw = self.raw_map(record)?;
        Ok(record
            .iter()
            .zip(raw)
            .map(|(&b, raw)| {
                if raw {
                    b
                } else {
                    ebcdic::FROM_LATIN1[b as usize]
                }
            })
            .collect())
    }

    /// One line per live, named item: `record|name|hex`, plus
    /// `|display|value` for numeric items (`ERR|ERR` if the bytes are not
    /// valid for the picture). The cobc side prints the same lines.
    pub fn dump(&self, number: usize, record: &[u8]) -> Vec<String> {
        self.specs
            .iter()
            .filter(|s| !s.is_filler() && self.is_live(s, record))
            .map(|spec| {
                let bytes = &record[spec.range()];
                let mut line = format!("{number}|{}|{}", spec.name, hex(bytes));
                if let Kind::Numeric(pic) = spec.kind {
                    match Field::from_bytes(pic, bytes) {
                        Ok(field) => line += &format!("|{}|{}", field.display(), field),
                        Err(_) => line += "|ERR|ERR",
                    }
                }
                line
            })
            .collect()
    }

    /// Numeric items whose bytes change when their own value is moved back
    /// into them: valid data that a COBOL program rewrites in another form
    /// (e.g. an unsigned zone in a signed field becomes an overpunch).
    pub fn non_canonical(&self, record: &[u8]) -> Vec<&'static Spec> {
        self.live_elementary(record)
            .filter(|spec| {
                let Kind::Numeric(pic) = spec.kind else {
                    return false;
                };
                let bytes = &record[spec.range()];
                match Field::from_bytes(pic, bytes) {
                    Ok(field) => {
                        let mut copy = Field::new(pic);
                        copy.move_from(&field);
                        copy.to_bytes() != bytes
                    }
                    Err(_) => false,
                }
            })
            .collect()
    }
}

/// `MOVE source TO dest` for alphanumeric items: left-justified, padded
/// with spaces, truncated on the right.
pub fn move_alnum(dest: &mut [u8], source: &[u8]) {
    let n = source.len().min(dest.len());
    dest[..n].copy_from_slice(&source[..n]);
    dest[n..].fill(b' ');
}

/// `MOVE source TO dest`, `dest` JUSTIFIED RIGHT, from a group or an
/// alphanumeric item: right-justified, padded with spaces and truncated on
/// the left. (cobc cuts a numeric source on the right all the same: PIC
/// 9(3) 012 to PIC X(2) JUST is `01`. No port needs that yet.)
pub fn move_justified(dest: &mut [u8], source: &[u8]) {
    let n = source.len().min(dest.len());
    let pad = dest.len() - n;
    dest[..pad].fill(b' ');
    dest[pad..].copy_from_slice(&source[source.len() - n..]);
}

/// Read a numeric item of a record image.
pub fn numeric(record: &[u8], spec: &Spec) -> Result<Field, RecordError> {
    let Kind::Numeric(pic) = spec.kind else {
        unreachable!("{} is not numeric", spec.name)
    };
    Field::from_bytes(pic, &record[spec.range()])
        .map_err(|e| RecordError::Field(spec.name.to_string(), e))
}

/// `MOVE value TO item` for a numeric item of a record image.
pub fn set_numeric(record: &mut [u8], spec: &Spec, value: &Field) {
    let Kind::Numeric(pic) = spec.kind else {
        unreachable!("{} is not numeric", spec.name)
    };
    let mut field = Field::new(pic);
    field.move_from(value);
    record[spec.range()].copy_from_slice(&field.to_bytes());
}

/// A numeric DISPLAY item as stored, whatever its bytes hold, with its
/// picture: what a MOVE to another DISPLAY item takes. cobc copies such
/// bytes without reading them as a number, so a port must too
/// ([`cobol_decimal::move_display`]); reading them as a number
/// ([`numeric`]) refuses what libcob would have to guess at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub bytes: Vec<u8>,
    pub pic: Pic,
}

impl Stored {
    /// The signed DISPLAY item libcob puts a signed COMP-3 one in on the way to a
    /// numeric-edited item, whatever its bytes are: each half byte and `0`, so
    /// that 10 is `:`, except in the last digit, where it is 0. Only a last
    /// half of D is a minus. Measured (`tests/edited.txt`).
    pub fn unpacked(bytes: &[u8], from: Pic) -> Stored {
        let pic = Pic::new(from.int_digits, from.scale, true, Usage::Display)
            .with_sign_style(from.sign_style);
        let halves = bytes.iter().flat_map(|b| [b >> 4, b & 0x0F]);
        let mut halves: Vec<u8> = halves.map(|h| b'0' + h).collect();
        let negative = halves.pop() == Some(b'0' + 0x0D);
        let mut bytes = halves.split_off(halves.len() - pic.byte_len());
        let last = bytes.last_mut().expect("an item has a digit");
        *last = cobol_decimal::punch(*last, negative, pic.sign_style);
        Stored { bytes, pic }
    }

    /// What cobc's comparisons with a literal read in an unsigned whole
    /// item whatever its bytes are (a commarea another program filled can
    /// hold anything): the low half of each byte is its digit, 10 to 15
    /// too. Measured on cobc 3.2 for all 256 bytes. (Two items of one
    /// picture it compares byte by byte instead.)
    pub fn whole(&self) -> i64 {
        assert!(!self.pic.signed && self.pic.scale == 0, "{:?}", self.pic);
        let digits = self.bytes.iter().map(|&b| i64::from(b & 0x0F));
        digits.fold(0, |value, digit| value * 10 + digit)
    }

    /// What COMPUTE, and ADD or SUBTRACT of a literal, take the item for,
    /// the decimal point left out: `whole`, except that libcob takes a
    /// first byte of X'00' for LOW-VALUES, a number below all of the
    /// item's, and X'FF' for HIGH-VALUES, one above them. In a signed item
    /// the last byte also gives the sign, and a comparison with a literal
    /// reads the item so too. Measured likewise, an amount's first, second,
    /// middle and last bytes.
    pub fn operand(&self) -> i64 {
        let beyond = 10_i64.pow(self.pic.digits());
        let last = self.bytes.len() - 1;
        match self.bytes[0] {
            0x00 => return -beyond,
            0xFF => return beyond,
            _ => {}
        }
        let read = |value: i64, &byte: &u8| value * 10 + i64::from(byte & 0x0F);
        if !self.pic.signed {
            return self.bytes.iter().fold(0, read);
        }
        let (digit, negative) = cobol_decimal::unpunch(self.bytes[last], self.pic.sign_style);
        let value = self.bytes[..last].iter().fold(0, read) * 10 + i64::from(digit);
        if negative {
            -value
        } else {
            value
        }
    }

    /// What `operand` does to the item itself: libcob takes the sign off a
    /// signed item to read it, and puts it back in its own form, except from
    /// an item that begins with X'00' or X'FF'. In an item others see (a
    /// commarea, a file's record) a port has to put that back with
    /// `set_..._stored`. Measured (`tests/sign.txt`).
    pub fn read(&mut self) {
        self.reread(matches!(self.bytes[0], 0x00 | 0xFF));
    }

    /// `read`, for a MOVE to an item that is not DISPLAY (`packed`): the sign
    /// is put back whatever the first byte.
    pub fn moved(&mut self) {
        self.reread(false);
    }

    fn reread(&mut self, cut: bool) {
        if let (true, Some(last)) = (self.pic.signed, self.bytes.last_mut()) {
            *last = cobol_decimal::reread(*last, cut, self.pic.sign_style);
        }
    }

    /// MOVE to a COMP-3 item of `len` bytes, signed, with as many decimals
    /// and room for the digits: the low half of each byte is a digit,
    /// whatever it is, as cobc's is.
    pub fn packed(&self, len: usize) -> Vec<u8> {
        let last = self.bytes.len() - 1;
        let mut halves: Vec<u8> = self.bytes.iter().map(|b| b & 0x0F).collect();
        let mut sign = 0x0C;
        if self.pic.signed {
            let (digit, negative) = cobol_decimal::unpunch(self.bytes[last], self.pic.sign_style);
            halves[last] = digit;
            sign = if negative { 0x0D } else { 0x0C };
        }
        halves.push(sign);
        let mut all = vec![0; 2 * len - halves.len()];
        all.extend(halves);
        all.chunks(2).map(|h| h[0] << 4 | h[1]).collect()
    }

    /// `operand`, with its decimal point.
    pub fn decimal(&self) -> Decimal {
        Decimal::new(self.operand().into(), i64::from(self.pic.scale))
    }
}

fn zoned_pic(spec: &Spec) -> Pic {
    match spec.kind {
        Kind::Numeric(pic) if pic.usage == Usage::Display => pic,
        _ => unreachable!("{} is not a numeric DISPLAY item", spec.name),
    }
}

/// A numeric DISPLAY item's bytes, for a MOVE.
pub fn stored(record: &[u8], spec: &Spec) -> Stored {
    Stored {
        bytes: record[spec.range()].to_vec(),
        pic: zoned_pic(spec),
    }
}

/// A signed COMP-3 item, for a MOVE to a numeric-edited one ([`Stored::unpacked`]).
pub fn unpacked(record: &[u8], spec: &Spec) -> Stored {
    match spec.kind {
        Kind::Numeric(pic) if pic.usage == Usage::Comp3 && pic.signed => {
            Stored::unpacked(&record[spec.range()], pic)
        }
        _ => unreachable!("{} is not a signed COMP-3 item", spec.name),
    }
}

/// `MOVE source TO item` between numeric DISPLAY items, as cobc does it;
/// `source.bytes` is left as libcob leaves the source.
pub fn move_stored(record: &mut [u8], spec: &Spec, source: &mut Stored) {
    let to = zoned_pic(spec);
    let moved = cobol_decimal::move_display(&mut source.bytes, source.pic, to);
    record[spec.range()].copy_from_slice(&moved);
}

/// Put a numeric DISPLAY item's bytes back (a MOVE's source as it left it).
pub fn set_stored(record: &mut [u8], spec: &Spec, value: &Stored) {
    assert_eq!(value.pic, zoned_pic(spec), "{}: another picture", spec.name);
    record[spec.range()].copy_from_slice(&value.bytes);
}

/// `INITIALIZE` of one elementary item: zero if numeric, else spaces.
/// (Generated `initialize` methods call it for every item INITIALIZE sets:
/// not FILLER and not in a REDEFINES view.) cobc sets a DISPLAY item's
/// bytes to `0`, signed or not and under either `-fsign`: no overpunch.
pub fn initialize(record: &mut [u8], spec: &Spec) {
    match spec.kind {
        Kind::Numeric(pic) if pic.usage == Usage::Display => record[spec.range()].fill(b'0'),
        Kind::Numeric(pic) => {
            record[spec.range()].copy_from_slice(&Field::new(pic).to_bytes());
        }
        Kind::Alnum | Kind::Justified => record[spec.range()].fill(b' '),
        Kind::Pointer | Kind::Float => record[spec.range()].fill(0),
        Kind::Edited(_) => record[spec.range()].copy_from_slice(&edited(spec).zero()),
        Kind::Group => unreachable!("{} is a group", spec.name),
    }
}

fn edited(spec: &Spec) -> Edited {
    let Kind::Edited(picture) = spec.kind else {
        unreachable!("{} is not a numeric-edited item", spec.name)
    };
    let edited = Edited::parse(picture).unwrap_or_else(|e| panic!("{}: {e}", spec.name));
    assert_eq!(edited.len(), spec.len, "{}: picture width", spec.name);
    edited
}

/// `MOVE source TO item` from a numeric DISPLAY item into a numeric-edited
/// one, on the source's bytes as cobc edits them; `source` is left as the
/// MOVE leaves it.
pub fn move_edited(record: &mut [u8], spec: &Spec, source: &mut Stored) {
    let to = edited(spec);
    let bytes = cobol_decimal::move_edited(&mut source.bytes, source.pic, &to);
    record[spec.range()].copy_from_slice(&bytes);
}

/// `MOVE value TO item` from a numeric item of any usage into a
/// numeric-edited one.
pub fn edit(record: &mut [u8], spec: &Spec, value: &Field) {
    record[spec.range()].copy_from_slice(&value.edited(&edited(spec)));
}

/// Bytes of a group or alphanumeric item.
pub fn bytes<'a>(record: &'a [u8], spec: &Spec) -> &'a [u8] {
    &record[spec.range()]
}

/// `MOVE value TO item` for a group or alphanumeric item.
pub fn set_bytes(record: &mut [u8], spec: &Spec, value: &[u8]) {
    let item = &mut record[spec.range()];
    match spec.kind {
        Kind::Justified => move_justified(item, value),
        _ => move_alnum(item, value),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Line-sequential files as GnuCOBOL reads them.
pub mod line_sequential {
    /// How a file's lines were written, so it can be written back exactly.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Format {
        pub crlf: bool,
        /// Trailing spaces were removed from each line.
        pub trimmed: bool,
    }

    /// Split into records of `len` bytes: a trailing CR is dropped, short
    /// lines are padded with spaces, long lines are cut.
    pub fn read(data: &[u8], len: usize) -> Vec<Vec<u8>> {
        let mut lines: Vec<&[u8]> = data.split(|&b| b == b'\n').collect();
        if lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines
            .into_iter()
            .map(|line| {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                let mut record = line[..line.len().min(len)].to_vec();
                record.resize(len, b' ');
                record
            })
            .collect()
    }

    pub fn write(records: &[Vec<u8>], format: Format) -> Vec<u8> {
        let mut out = Vec::new();
        for record in records {
            let mut line: &[u8] = record;
            if format.trimmed {
                while let [rest @ .., b' '] = line {
                    line = rest;
                }
            }
            out.extend_from_slice(line);
            out.extend_from_slice(if format.crlf { b"\r\n" } else { b"\n" });
        }
        out
    }

    /// The format that writes `records` back to exactly `data`, if any.
    pub fn detect(data: &[u8], records: &[Vec<u8>]) -> Option<Format> {
        [true, false]
            .into_iter()
            .flat_map(|crlf| [true, false].map(|trimmed| Format { crlf, trimmed }))
            .find(|&format| write(records, format) == data)
    }
}

/// Split a fixed-length file into records; a partial last record is an error.
pub fn fixed_records(data: &[u8], len: usize) -> Result<Vec<Vec<u8>>, RecordError> {
    if !data.len().is_multiple_of(len) {
        return Err(RecordError::Length {
            expected: len,
            got: data.len() % len,
        });
    }
    Ok(data.chunks(len).map(<[u8]>::to_vec).collect())
}

#[cfg(test)]
mod tests {
    /// A cobc probe (`-std=ibm`, with and without `-fsign=EBCDIC`):
    /// INITIALIZE of S9(4), S9(4) OCCURS 2, S9(3) COMP-3, 9(3) COMP-3,
    /// S9(4) COMP and S9(2)V9 items gave
    /// `303030303030303030303030000C000F0000303030` either way.
    #[test]
    fn initialize_writes_what_cobc_writes() {
        let display = |digits, scale| {
            Pic::new(digits, scale, true, Usage::Display).with_sign_style(SignStyle::Ebcdic)
        };
        let items = [
            (0, 4, display(4, 0)),
            (4, 4, display(4, 0)),
            (8, 4, display(4, 0)),
            (12, 2, Pic::new(3, 0, true, Usage::Comp3)),
            (14, 2, Pic::new(3, 0, false, Usage::Comp3)),
            (16, 2, Pic::new(4, 0, true, Usage::Comp)),
            (18, 3, display(2, 1)),
        ];
        let mut record = [0xFFu8; 21];
        for (offset, len, pic) in items {
            let spec = Spec {
                name: "X",
                offset,
                len,
                kind: Kind::Numeric(pic),
                views: &[],
                line: 0,
            };
            initialize(&mut record, &spec);
        }
        let hex: String = record.iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(hex, "303030303030303030303030000C000F0000303030");
    }

    use super::*;
    use cobol_decimal::SignStyle;

    /// A cobc probe: MOVE of `7`, `ABCDEFG` and a group `XYZ` to PIC X(2)
    /// and PIC X(5) JUST RIGHT.
    #[test]
    fn justified_right_as_cobc() {
        for (source, two, five) in [
            (&b"7"[..], b" 7", b"    7"),
            (b"ABCDEFG", b"FG", b"CDEFG"),
            (b"XYZ", b"YZ", b"  XYZ"),
        ] {
            let mut item = *b"??";
            move_justified(&mut item, source);
            assert_eq!(&item, two);
            let spec = Spec {
                name: "J5",
                offset: 1,
                len: 5,
                kind: Kind::Justified,
                views: &[],
                line: 0,
            };
            let mut record = *b"-?????-";
            set_bytes(&mut record, &spec, source);
            assert_eq!(&record[1..6], five);
            assert_eq!((record[0], record[6]), (b'-', b'-'));
        }
    }

    /// INITIALIZE sets a pointer to NULL, where SET ... TO NULL does too.
    #[test]
    fn initialize_of_a_pointer_is_null() {
        let spec = Spec {
            name: "P",
            offset: 1,
            len: 8,
            kind: Kind::Pointer,
            views: &[],
            line: 0,
        };
        let mut record = *b"-????????-";
        initialize(&mut record, &spec);
        assert_eq!(&record, b"-\0\0\0\0\0\0\0\0-");
    }

    const SIGNED: Pic = Pic::new(3, 0, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
    const PACKED: Pic = Pic::new(3, 0, true, Usage::Comp3);

    // 01 R. 05 R-TYPE X. 05 R-BODY X(4).
    // 05 R-NUM REDEFINES R-BODY. 10 R-N S9(3) COMP-3. 10 FILLER X(2).
    // 05 R-TXT REDEFINES R-BODY. 10 R-Z S999. 10 FILLER X.
    static SPECS: [Spec; 9] = [
        Spec {
            name: "R",
            offset: 0,
            len: 5,
            kind: Kind::Group,
            views: &[],
            line: 1,
        },
        Spec {
            name: "R-TYPE",
            offset: 0,
            len: 1,
            kind: Kind::Alnum,
            views: &[],
            line: 2,
        },
        Spec {
            name: "R-BODY",
            offset: 1,
            len: 4,
            kind: Kind::Alnum,
            views: &["R-BODY"],
            line: 3,
        },
        Spec {
            name: "R-NUM",
            offset: 1,
            len: 4,
            kind: Kind::Group,
            views: &["R-NUM"],
            line: 4,
        },
        Spec {
            name: "R-N",
            offset: 1,
            len: 2,
            kind: Kind::Numeric(PACKED),
            views: &["R-NUM"],
            line: 5,
        },
        Spec {
            name: "FILLER",
            offset: 3,
            len: 2,
            kind: Kind::Alnum,
            views: &["R-NUM"],
            line: 6,
        },
        Spec {
            name: "R-TXT",
            offset: 1,
            len: 4,
            kind: Kind::Group,
            views: &["R-TXT"],
            line: 7,
        },
        Spec {
            name: "R-Z",
            offset: 1,
            len: 3,
            kind: Kind::Numeric(SIGNED),
            views: &["R-TXT"],
            line: 8,
        },
        Spec {
            name: "FILLER",
            offset: 4,
            len: 1,
            kind: Kind::Alnum,
            views: &["R-TXT"],
            line: 9,
        },
    ];
    static LAYOUT: Layout = Layout {
        name: "R",
        len: 5,
        specs: &SPECS,
        selectors: &[Selector {
            field: "R-TYPE",
            members: &["R-BODY", "R-NUM", "R-TXT"],
            cases: &[("N", "R-NUM"), ("T", "R-TXT")],
        }],
    };

    #[test]
    fn selector_picks_the_live_view() {
        let numeric = b"N\x12\x3D  ";
        let live: Vec<_> = LAYOUT.live_elementary(numeric).map(|s| s.name).collect();
        assert_eq!(live, ["R-TYPE", "R-N", "FILLER"]);
        assert_eq!(numeric_value("R-N", numeric), "-123");
        let text = b"T12J ";
        assert_eq!(numeric_value("R-Z", text), "-121");
    }

    fn numeric_value(name: &str, record: &[u8]) -> String {
        numeric(record, LAYOUT.spec(name).unwrap())
            .unwrap()
            .to_string()
    }

    #[test]
    fn ebcdic_converts_text_but_not_packed_bytes() {
        // 'N' is D5 in cp037; the packed bytes 12 3D stay as they are.
        let ebcdic = [0xD5, 0x12, 0x3D, 0x40, 0x40];
        let image = LAYOUT.from_ebcdic(&ebcdic).unwrap();
        assert_eq!(image, b"N\x12\x3D  ");
        assert_eq!(LAYOUT.to_ebcdic(&image).unwrap(), ebcdic);
        // Zoned digits with a D zone become the overpunch letter.
        let ebcdic = [0xE3, 0xF1, 0xF2, 0xD1, 0x40];
        assert_eq!(LAYOUT.from_ebcdic(&ebcdic).unwrap(), b"T12J ");
    }

    #[test]
    fn overlapping_live_text_and_packed_views_are_refused() {
        let no_selector = Layout {
            selectors: &[],
            ..LAYOUT
        };
        assert!(matches!(
            no_selector.from_ebcdic(&[0xD5, 0x12, 0x3D, 0x40, 0x40]),
            Err(RecordError::Overlap { .. })
        ));
    }

    #[test]
    fn a_whole_number_is_the_low_half_of_each_byte() {
        let item = |bytes: &[u8]| {
            let pic = Pic::new(bytes.len() as u32, 0, false, Usage::Display);
            let bytes = bytes.to_vec();
            Stored { bytes, pic }
        };
        let whole = |bytes: &[u8]| item(bytes).whole();
        assert_eq!(item(b"B 2").operand(), 202);
        assert_eq!(item(b"\x002").operand(), -100);
        assert_eq!(item(b"\xFF2").operand(), 100);
        assert_eq!(whole(b"00000012"), 12);
        assert_eq!(whole(b"  \0\0  \x001"), 1);
        assert_eq!(whole(b"BE946   "), 25_946_000);
        assert_eq!(whole(b"1?"), 25);
    }

    #[test]
    fn an_amount_reads_whatever_its_bytes_are() {
        let read = |bytes: &[u8]| {
            let pic = Pic::new(bytes.len() as u32 - 2, 2, true, Usage::Display)
                .with_sign_style(SignStyle::Ebcdic);
            let bytes = bytes.to_vec();
            Stored { bytes, pic }.operand()
        };
        assert_eq!(read(b"0000009621H"), 96_218);
        assert_eq!(read(b"0000009621Q"), -96_218);
        assert_eq!(read(b"Y          "), 90_000_000_000);
        assert_eq!(read(b"0 1?"), 10);
        assert_eq!(read(b"\x0012{"), -10_000);
        assert_eq!(read(b"\xFF12}"), 10_000);
        let pic = Pic::new(1, 2, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        let bytes = b"12E".to_vec();
        assert_eq!(Stored { bytes, pic }.decimal().to_string(), "1.25");
    }

    #[test]
    fn dump_and_canonical_forms() {
        let record = b"T120 ";
        assert_eq!(
            LAYOUT.dump(7, record),
            [
                "7|R|5431323020",
                "7|R-TYPE|54",
                "7|R-TXT|31323020",
                "7|R-Z|313230|120+|120"
            ]
        );
        // A plain digit in a signed EBCDIC-style field is rewritten as '{'.
        let rewritten: Vec<_> = LAYOUT
            .non_canonical(record)
            .iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(rewritten, ["R-Z"]);
        assert!(LAYOUT.non_canonical(b"T12{ ").is_empty());
    }

    #[test]
    fn setters_move_like_cobol() {
        let mut record = *b"T12{ ";
        let spec = LAYOUT.spec("R-Z").unwrap();
        let value = Field::with_value(Pic::new(5, 2, true, Usage::Display), "-4.5").unwrap();
        set_numeric(&mut record, spec, &value);
        assert_eq!(&record, b"T00M ");
        set_bytes(&mut record, LAYOUT.spec("R-TYPE").unwrap(), b"NX");
        assert_eq!(&record, b"N00M ");
    }

    #[test]
    fn line_sequential_pads_strips_cr_and_writes_back() {
        let data = b"AB\r\nABCDEF\r\n";
        let records = line_sequential::read(data, 4);
        assert_eq!(records, [b"AB  ".to_vec(), b"ABCD".to_vec()]);
        let exact = b"AB\r\nABCD\r\n";
        let format = line_sequential::detect(exact, &records).unwrap();
        assert_eq!(
            format,
            line_sequential::Format {
                crlf: true,
                trimmed: true
            }
        );
        assert_eq!(line_sequential::detect(b"AB\n", &records), None);
    }
}
