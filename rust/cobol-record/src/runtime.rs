//! What every ported batch program needs from its run time, as GnuCOBOL
//! 3.2 provides it to the original: how a run stops and the exit code the
//! shell sees, FUNCTION CURRENT-DATE (fixed by `COB_CURRENT_DATE` for
//! tests), DISPLAY, STRING ... DELIMITED BY SIZE, ACCEPT FROM SYSIN, and
//! the call log of the oracle's routine models.

use cobol_decimal::{Field, Pic, Usage};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Why a program stopped before its GOBACK.
#[derive(Debug)]
pub enum Stop {
    /// CEE3ABD was called: the run ends at once with this code. (The
    /// oracle's stub sets RETURN-CODE and stops; libcob then closes the
    /// open files, as [`crate::files`] users do in their `run`.)
    Abend(i32),
    /// Numeric data the port cannot read the way libcob would; the port
    /// stops instead of guessing (the gate then reports the run).
    InvalidData(String),
    Io(io::Error),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::Abend(code) => write!(f, "abend U{code:04}"),
            Stop::InvalidData(what) => write!(f, "invalid numeric data: {what}"),
            Stop::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Self {
        Stop::Io(e)
    }
}

/// What a program's `run` returns when it reaches GOBACK: `()` for a
/// program that never sets RETURN-CODE, else RETURN-CODE itself.
pub trait ReturnCode {
    fn return_code(&self) -> i32;
}

impl ReturnCode for () {
    fn return_code(&self) -> i32 {
        0
    }
}

impl ReturnCode for i32 {
    fn return_code(&self) -> i32 {
        *self
    }
}

/// The exit code the GnuCOBOL build gives for a stop: RETURN-CODE after
/// GOBACK, the abend code from the CEE3ABD stub (the shell sees either
/// modulo 256).
pub fn exit_code<T: ReturnCode>(result: &Result<T, Stop>) -> i32 {
    match result {
        Ok(done) => done.return_code(),
        Err(Stop::Abend(code)) => *code,
        Err(Stop::InvalidData(_)) => 70,
        Err(Stop::Io(_)) => 74,
    }
}

/// FUNCTION CURRENT-DATE: `YYYYMMDDHHMMSShh+hhmm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// The system clock, in UTC (`+0000`).
    System,
    /// A fixed time, as GnuCOBOL's `COB_CURRENT_DATE` gives one.
    Fixed([u8; 21]),
}

impl Clock {
    /// `COB_CURRENT_DATE` (`YYYY/MM/DD HH:MM:SS...`): the first fourteen
    /// digits are the date and time; hundredths are 00 and the offset
    /// +0000, as cobc gives them when the value carries a fraction. Without
    /// one cobc takes the hundredths from the real clock, which no port can
    /// match. Unparsable values fall back to the system clock, as cobc's do.
    pub fn from_env() -> Self {
        match std::env::var("COB_CURRENT_DATE") {
            Ok(value) => Clock::parse(&value).unwrap_or(Clock::System),
            Err(_) => Clock::System,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let digits: Vec<u8> = value.bytes().filter(u8::is_ascii_digit).collect();
        if digits.len() < 14 {
            return None;
        }
        let mut now = *b"0000000000000000+0000";
        now[..14].copy_from_slice(&digits[..14]);
        Some(Clock::Fixed(now))
    }

    /// The 21 bytes FUNCTION CURRENT-DATE returns.
    pub fn now(&self) -> [u8; 21] {
        match self {
            Clock::Fixed(now) => *now,
            Clock::System => {
                let since = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                let secs = since.as_secs();
                let (y, m, d) = crate::civil::from_days((secs / 86_400) as i64);
                let s = secs % 86_400;
                let text = format!(
                    "{y:04}{m:02}{d:02}{:02}{:02}{:02}{:02}+0000",
                    s / 3600,
                    s % 3600 / 60,
                    s % 60,
                    since.subsec_millis() / 10
                );
                text.as_bytes().try_into().expect("21 bytes")
            }
        }
    }

    /// ACCEPT ... FROM DATE: `YYMMDD`.
    pub fn date(&self) -> [u8; 6] {
        self.now()[2..8].try_into().expect("six bytes")
    }

    /// ACCEPT ... FROM DAY: `YYDDD`, the day of the year.
    pub fn day(&self) -> [u8; 5] {
        let now = self.now();
        let number = |at: std::ops::Range<usize>| {
            now[at].iter().fold(0, |n, b| n * 10 + i64::from(b - b'0'))
        };
        let (year, month, day) = (number(0..4), number(4..6), number(6..8));
        let days = |m, d| crate::civil::to_days(year, m, d);
        let text = format!("{:02}{:03}", year % 100, days(month, day) - days(1, 1) + 1);
        text.as_bytes().try_into().expect("five bytes")
    }
}

/// DISPLAY items: their bytes one after another, then a newline.
pub fn display(out: &mut impl Write, items: &[&[u8]]) -> Result<(), Stop> {
    for item in items {
        out.write_all(item)?;
    }
    out.write_all(b"\n")?;
    Ok(())
}

/// STRING sources DELIMITED BY SIZE INTO target: the sources' bytes one
/// after another from the start of the target. STRING does not pad, so
/// positions after the last byte keep what they held; bytes that do not fit
/// are dropped (as when no ON OVERFLOW is coded).
pub fn string_into(target: &mut [u8], sources: &[&[u8]]) {
    let bytes = sources.iter().flat_map(|s| s.iter());
    for (slot, &byte) in target.iter_mut().zip(bytes) {
        *slot = byte;
    }
}

/// A source DELIMITED BY SPACE: what comes before its first space.
pub fn before_space(source: &[u8]) -> &[u8] {
    source.split(|&b| b == b' ').next().unwrap_or_default()
}

/// `item = SPACES OR LOW-VALUES`: all spaces, or all low-values.
pub fn blank(item: &[u8]) -> bool {
    item.iter().all(|&b| b == b' ') || item.iter().all(|&b| b == 0)
}

/// A whole number (a literal, a RESP code) as a field a numeric MOVE takes
/// its value from; eighteen digits at most, as in a program.
pub fn literal(value: impl Into<i64>) -> Field {
    let value: i64 = value.into();
    let pic = Pic::new(18, 0, true, Usage::Display);
    Field::with_value(pic, &value.to_string()).expect("eighteen digits at most")
}

/// MOVE of an alphanumeric item to an unsigned DISPLAY one of so many
/// digits: what the MOVE leaves in it.
pub fn digits(source: &[u8], count: u32) -> Field {
    let mut to = Field::new(Pic::new(count, 0, false, Usage::Display));
    cobol_decimal::move_alphanumeric(source, &mut to);
    to
}

/// What COMPUTE takes a COMP-3 item of an odd number of digits for, whatever
/// its bytes are: each half byte is a digit, 10 to 15 too, and only a last
/// one of D makes it negative. libcob reads the byte 2F as 25. Measured
/// (`tests/packed.txt`).
pub fn packed_operand(bytes: &[u8]) -> i64 {
    let (last, whole) = bytes.split_last().expect("a COMP-3 item has a byte");
    let pair = |b: u8| match b {
        0x2F => 25,
        _ => i64::from(b >> 4) * 10 + i64::from(b & 0x0F),
    };
    let value = whole.iter().fold(0, |value, &b| value * 100 + pair(b));
    let value = value * 10 + i64::from(last >> 4);
    if last & 0x0F == 0x0D {
        -value
    } else {
        value
    }
}

/// What `ADD addend TO target` leaves in a COMP-3 target, whatever the bytes of
/// either are: both signed, with the same decimals and an odd number of
/// digits in the target. libcob adds the bytes as they are, two digits at a time, and
/// not as COMPUTE reads them: a pair whose first half byte is 10 to 15 counts
/// 0, and one whose second is counts 255. A sign of 0 is taken for no sign, and
/// moves the number a digit to the left. The result loses its high-order
/// digits. Measured (`tests/packed_added.txt`).
///
/// Where both numbers have such a byte in the same place, libcob reads past
/// the end of its own table, and what it stores is no function of the two
/// numbers: here that byte is FF.
pub fn packed_added(target: &[u8], addend: &[u8]) -> Vec<u8> {
    packed_sum(target, addend, false)
}

/// What `SUBTRACT less FROM target` leaves: libcob adds `less` with its sign
/// turned over. Measured (`tests/packed_subtracted.txt`).
pub fn packed_subtracted(target: &[u8], less: &[u8]) -> Vec<u8> {
    packed_sum(target, less, true)
}

fn packed_sum(target: &[u8], addend: &[u8], turned: bool) -> Vec<u8> {
    const MINUS: u8 = 0x0D;
    let size = target.len().max(addend.len()) + 2;
    let sign = |x: &[u8]| x.last().expect("a COMP-3 item has a byte") & 0x0F;
    let (to, from) = (sign(target), sign(addend));
    let left = |x: &mut Vec<u8>| {
        for i in 0..x.len() {
            x[i] = x[i] << 4 | x.get(i + 1).map_or(0, |next| next >> 4);
        }
    };
    let unsigned = to == 0 && from == 0;
    let digits = |x: &[u8], sign: u8| {
        let mut all = vec![0; size - x.len()];
        all.extend_from_slice(x);
        if sign != 0 {
            all[size - 1] &= 0xF0;
        } else if !unsigned {
            left(&mut all);
        }
        all
    };
    let pair = |b: u8| match b {
        0xA0.. => 0,
        _ if b & 0x0F > 9 => 255,
        _ => i32::from(b >> 4) * 10 + i32::from(b & 0x0F),
    };
    let byte = |n: i32| match u8::try_from(n) {
        Ok(n) if n < 100 => ((n / 10) << 4) | (n % 10),
        _ => 0xFF,
    };
    let (to_digits, from_digits) = (digits(target, to), digits(addend, from));
    let from = match turned {
        true if from == MINUS => 0x0C,
        true => MINUS,
        false => from,
    };
    let same = to == from || (to != MINUS && from != MINUS);
    let (large, small, minus) = if same || from_digits > to_digits {
        (&from_digits, &to_digits, from == MINUS)
    } else if from_digits < to_digits {
        (&to_digits, &from_digits, from != MINUS)
    } else {
        let mut zero = vec![0; target.len()];
        zero[target.len() - 1] = 0x0C;
        return zero;
    };
    let mut sum = vec![0; size];
    let mut carry = 0;
    for i in (0..size).rev() {
        let (a, b) = (pair(large[i]), pair(small[i]));
        let n = carry + if same { a + b } else { a - b };
        carry = match n {
            200.. if same => 2,
            100.. => 1,
            0.. => 0,
            _ => -1,
        };
        sum[i] = byte(n - 100 * carry);
    }
    if unsigned {
        left(&mut sum);
    }
    let last = &mut sum[size - 1];
    *last = *last & 0xF0 | if minus { MINUS } else { 0x0C };
    sum.split_off(size - target.len())
}

/// The digits of a COMP-3 item of an odd number of them as cobc's DISPLAY, and
/// a MOVE to an unsigned DISPLAY item of as many, give them, whatever its bytes
/// are: each half byte and `0`, so that 10 is `:`. Measured (cobc 3.2).
pub fn packed_digits(bytes: &[u8]) -> Vec<u8> {
    let halves = bytes.iter().flat_map(|b| [b >> 4, b & 0x0F]);
    halves.take(bytes.len() * 2 - 1).map(|h| b'0' + h).collect()
}

/// The LINKAGE area z/OS passes for a JCL PARM: a halfword length (big
/// endian, as COMP is under `-std=ibm`), then the text. The oracle's driver
/// passes the text in a space-filled 100-byte area, so bytes past the PARM
/// read as spaces.
pub fn parm_area(parm: &[u8], len: usize) -> Vec<u8> {
    let mut area = vec![b' '; len.max(2)];
    let text = &parm[..parm.len().min(100)];
    let length = text.iter().rposition(|&b| b != b' ').map_or(0, |i| i + 1);
    area[..2].copy_from_slice(&(length as i16).to_be_bytes());
    for (slot, &byte) in area[2..].iter_mut().zip(text) {
        *slot = byte;
    }
    area.truncate(len);
    area
}

/// The call log of the oracle's routine models (`routines/*.cbl`): a
/// routine the estate has only in assembler runs under the oracle as a
/// COBOL model that appends `NAME|HEX` (its arguments' bytes in hex) to
/// `CALLS` for each call. A port logs the same line before it does the
/// routine's work, so the goldens check every call and its arguments. With
/// no path (a run outside the gate) nothing is logged.
#[derive(Clone, Debug)]
pub struct CallLog {
    path: Option<PathBuf>,
}

impl CallLog {
    pub fn new(path: Option<PathBuf>) -> Self {
        CallLog { path }
    }

    /// Whether calls are logged: the gate's runs, where the oracle's model
    /// would log them (and, like MVSWAIT's model, not wait).
    pub fn is_logging(&self) -> bool {
        self.path.is_some()
    }

    /// Append `name|HEX` for one call, as the model's LINE SEQUENTIAL WRITE
    /// does (OPEN EXTEND of an OPTIONAL file creates it).
    pub fn log(&self, name: &str, arguments: &[&[u8]]) -> Result<(), Stop> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let mut line = format!("{name}|");
        for byte in arguments.iter().flat_map(|a| a.iter()) {
            line.push_str(&format!("{byte:02X}"));
        }
        line.push('\n');
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(line.as_bytes())?;
        Ok(())
    }
}

/// ACCEPT item FROM SYSIN, as libcob 3.2 does it (`cob_accept`): each
/// ACCEPT reads one line of standard input, without its newline, and MOVEs
/// it to the item; at the end of the input the line is a single space.
pub struct Sysin {
    input: Box<dyn BufRead>,
}

impl Sysin {
    /// SYSIN from `path` (a missing file reads as an empty one), or from
    /// standard input when there is no path.
    pub fn open(path: Option<&Path>) -> Result<Self, Stop> {
        let input: Box<dyn BufRead> = match path {
            None => Box::new(io::stdin().lock()),
            Some(path) => match File::open(path) {
                Ok(file) => Box::new(BufReader::new(file)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Box::new(io::empty()),
                Err(e) => return Err(e.into()),
            },
        };
        Ok(Sysin { input })
    }

    /// The next line, as libcob reads it.
    pub fn line(&mut self) -> Result<Vec<u8>, Stop> {
        let mut line = Vec::new();
        self.input.read_until(b'\n', &mut line)?;
        if line.last() == Some(&b'\n') {
            line.pop();
        } else if line.is_empty() {
            line.push(b' ');
        }
        Ok(line)
    }

    /// ACCEPT into an alphanumeric item: the line, cut or padded with
    /// spaces to the item's length.
    pub fn accept(&mut self, item: &mut [u8]) -> Result<(), Stop> {
        let line = self.line()?;
        let n = line.len().min(item.len());
        item[..n].copy_from_slice(&line[..n]);
        item[n..].fill(b' ');
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_items_digits_are_its_half_bytes() {
        let digits = |bytes: &[u8]| String::from_utf8(packed_digits(bytes)).unwrap();
        assert_eq!(digits(&[0x40; 6]), "40404040404");
        assert_eq!(digits(&[0xFF; 6]), "???????????");
        assert_eq!(digits(&[0, 0, 0, 0x0A, 0xB1, 0x2D]), "0000000:;12");
    }

    #[test]
    fn string_does_not_pad() {
        let mut target = *b"\0\0\0\0\0\0";
        string_into(&mut target, &[b"ab", b"c"]);
        assert_eq!(&target, b"abc\0\0\0");
        string_into(&mut target, &[b"1234567"]);
        assert_eq!(&target, b"123456");
    }

    #[test]
    fn blank_and_delimited() {
        assert!(blank(b"  ") && blank(b"\0\0") && !blank(b" \0") && !blank(b"a "));
        assert_eq!(before_space(b"ab cd"), b"ab");
        assert_eq!(before_space(b"abcd"), b"abcd");
        assert_eq!(before_space(b" abc"), b"");
    }

    #[test]
    fn a_literal_is_its_value() {
        for value in [0, -1, 13, i64::from(i32::MIN), 999_999_999_999_999_999] {
            assert_eq!(literal(value).decimal(), value.to_string().parse().unwrap());
        }
    }

    #[test]
    fn clock_from_cob_current_date() {
        let clock = Clock::parse("2022/07/19 01:02:03.00").unwrap();
        assert_eq!(&clock.now(), b"2022071901020300+0000");
        assert_eq!(Clock::parse("2022/07/19"), None);
        assert_eq!((&clock.date(), &clock.day()), (b"220719", b"22200"));
        let leap = Clock::parse("2024/12/31 00:00:00").unwrap();
        assert_eq!(&leap.day(), b"24366");
    }

    #[test]
    fn exit_codes() {
        assert_eq!(exit_code(&Ok::<(), Stop>(())), 0);
        assert_eq!(exit_code(&Ok::<i32, Stop>(4)), 4);
        assert_eq!(exit_code(&Err::<(), Stop>(Stop::Abend(999))), 999);
    }

    #[test]
    fn parm_area_is_length_then_text() {
        assert_eq!(parm_area(b"2022071800", 12), b"\x00\x0a2022071800".to_vec());
        assert_eq!(parm_area(b"20220718", 12), b"\x00\x0820220718  ".to_vec());
        assert_eq!(parm_area(b"", 4), b"\x00\x00  ".to_vec());
    }
}
