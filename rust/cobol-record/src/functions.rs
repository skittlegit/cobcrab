//! Intrinsic functions as GnuCOBOL 3.2 computes them with `-std=ibm`:
//! NUMVAL and NUMVAL-C with their TEST functions, INTEGER-OF-DATE and
//! DATE-OF-INTEGER. IBM leaves NUMVAL of a text that is not a number
//! undefined; cobc makes something of every text, and so does this.
//! Measured on cobc over 500,000 arguments; `tests/numval.txt` keeps a
//! sample.

use crate::civil;
use cobol_decimal::Decimal;

/// `FUNCTION NUMVAL` and, in cobc the same, `FUNCTION NUMVAL-C`: the
/// digits in order, whatever stands between them, with the first point as
/// the decimal point and the first sign as the sign. CR or DB, in either
/// case, makes it negative and ends it. A number has 38 digits at most.
pub fn numval(text: &[u8]) -> Decimal {
    let mut value: i128 = 0;
    let mut digits = 0;
    let mut scale: Option<i64> = None;
    let mut negative: Option<bool> = None;
    for (at, &byte) in text.iter().enumerate() {
        match byte {
            b'0'..=b'9' if digits < 38 => {
                digits += i32::from(digits > 0 || byte != b'0');
                value = value * 10 + i128::from(byte - b'0');
                scale = scale.map(|places| places + 1);
            }
            b'.' if scale.is_none() => scale = Some(0),
            b'+' | b'-' if negative.is_none() => negative = Some(byte == b'-'),
            _ if text[at..].len() > 1
                && [b"CR", b"DB"]
                    .iter()
                    .any(|end| text[at..at + 2].eq_ignore_ascii_case(*end)) =>
            {
                negative = Some(true);
                break;
            }
            _ => {}
        }
    }
    if negative == Some(true) {
        value = -value;
    }
    Decimal::new(value.into(), scale.unwrap_or(0))
}

/// `FUNCTION TEST-NUMVAL`: 0 for a number, else the position of the first
/// byte that is wrong, one past the end when digits are missing.
pub fn test_numval(text: &[u8]) -> usize {
    test(text, false)
}

/// `FUNCTION TEST-NUMVAL-C`: `test_numval`, with `$` before the number and
/// commas in it.
pub fn test_numval_c(text: &[u8]) -> usize {
    test(text, true)
}

fn test(text: &[u8], currency: bool) -> usize {
    let (mut signed, mut digits, mut point, mut ended) = (false, false, false, false);
    let mut at = 0;
    while at < text.len() {
        let wrong = at + 1;
        let next = text.get(at + 1);
        match text[at] {
            b' ' if point && !digits => return wrong,
            b' ' => ended = ended || digits,
            b'0'..=b'9' if ended => return wrong,
            b'0'..=b'9' => digits = true,
            b'.' if point || ended => return wrong,
            b'.' => point = true,
            b',' if currency => {
                if !digits || point || ended {
                    return wrong;
                }
                if matches!(next, Some(b',' | b'.')) {
                    return wrong + 1;
                }
            }
            b'$' if currency => {
                if digits || point || next.is_none() {
                    return wrong;
                }
            }
            b'+' | b'-' => {
                if signed || (point && !digits) {
                    return wrong;
                }
                signed = true;
                ended = digits;
            }
            letter @ (b'C' | b'D') => {
                if signed || !digits {
                    return wrong;
                }
                if next != Some(if letter == b'C' { &b'R' } else { &b'B' }) {
                    return wrong + 1;
                }
                signed = true;
                ended = true;
                at += 1;
            }
            _ => return wrong,
        }
        at += 1;
    }
    if digits {
        0
    } else {
        text.len() + 1
    }
}

/// Day 1 of INTEGER-OF-DATE is 1601-01-01.
const DAY_ZERO: i64 = -134_775;

/// `FUNCTION INTEGER-OF-DATE` of a YYYYMMDD number; 0 for what is no date
/// from 1601 to 9999.
pub fn integer_of_date(date: i64) -> i64 {
    let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
    let days = civil::to_days(year, month, day);
    let real = civil::from_days(days) == (year, month as u32, day as u32);
    if (1601..=9999).contains(&year) && real {
        days - DAY_ZERO
    } else {
        0
    }
}

/// `FUNCTION DATE-OF-INTEGER` as a YYYYMMDD number; 0 for a day outside
/// 1601 to 9999.
pub fn date_of_integer(day: i64) -> i64 {
    if !(1..=3_067_671).contains(&day) {
        return 0;
    }
    let (year, month, day) = civil::from_days(day + DAY_ZERO);
    year * 10_000 + i64::from(month) * 100 + i64::from(day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_as_cobc_counts_them() {
        for (date, day) in [
            (16_010_101, 1),
            (20_000_229, 145_791),
            (20_001_231, 146_097),
            (20_261_223, 155_585),
            (99_991_231, 3_067_671),
        ] {
            assert_eq!(integer_of_date(date), day);
            assert_eq!(date_of_integer(day), date);
        }
        for no_date in [
            0, 16_001_231, 19_000_229, 20_240_431, 20_241_301, 20_240_001, 20_240_100,
        ] {
            assert_eq!(integer_of_date(no_date), 0, "{no_date}");
        }
        for no_day in [-1, 0, 3_067_672] {
            assert_eq!(date_of_integer(no_day), 0, "{no_day}");
        }
    }

    /// Every line of `tests/numval.txt`, measured on cobc.
    #[test]
    fn numval_as_cobc() {
        let mut lines = 0;
        for line in include_str!("../tests/numval.txt").lines() {
            if line.starts_with('#') {
                continue;
            }
            let part: Vec<&str> = line.split(' ').collect();
            let text: Vec<u8> = (0..part[0].len() / 2)
                .map(|at| u8::from_str_radix(&part[0][2 * at..2 * at + 2], 16).expect("hex"))
                .collect();
            let shown = String::from_utf8_lossy(&text);
            let millionths: i64 = part[1].parse().expect("a number");
            let value = numval(&text).rescale(6, false).value();
            assert_eq!(value, millionths.into(), "NUMVAL {shown:?}");
            let tests = [test_numval(&text), test_numval_c(&text)].map(|at| at.to_string());
            assert_eq!(tests, [part[2], part[3]], "TEST-NUMVAL {shown:?}");
            lines += 1;
        }
        assert!(lines > 1000);
    }
}
