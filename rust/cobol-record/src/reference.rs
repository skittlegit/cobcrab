//! A reference codec for zoned decimal, for proofs (X3) and tests that must
//! not trust `cobol-decimal`'s own conversions: written from IBM's zoned
//! format, not from the library.

/// `value` as `digits` zoned decimal bytes with the sign overpunched on
/// the last digit, as `-fsign=EBCDIC` stores it in ASCII: `{`, `A`-`I` for
/// +0 to +9 and `}`, `J`-`R` for -0 to -9.
pub fn zoned(value: i64, digits: usize) -> Vec<u8> {
    let mut values = vec![0; digits];
    let mut rest = value.unsigned_abs();
    for digit in values.iter_mut().rev() {
        *digit = (rest % 10) as u8;
        rest /= 10;
    }
    overpunch(&values, value < 0)
}

/// Digit values (0 to 9), most significant first, as zoned bytes with the
/// sign overpunched on the last, as [`zoned`] writes them. The proofs build
/// their inputs here, from any digits, so that no division stands between
/// an input and its value.
pub fn overpunch(digits: &[u8], negative: bool) -> Vec<u8> {
    let mut bytes: Vec<u8> = digits.iter().map(|d| b'0' + d).collect();
    let last = digits.len() - 1;
    bytes[last] = match (negative, digits[last]) {
        (false, 0) => b'{',
        (false, d) => b'A' + d - 1,
        (true, 0) => b'}',
        (true, d) => b'J' + d - 1,
    };
    bytes
}

/// The value of overpunched zoned decimal bytes.
pub fn unzoned(bytes: &[u8]) -> i64 {
    let (last, negative) = match bytes[bytes.len() - 1] {
        b'{' => (0, false),
        b @ b'A'..=b'I' => (b - b'A' + 1, false),
        b'}' => (0, true),
        b @ b'J'..=b'R' => (b - b'J' + 1, true),
        b => (b - b'0', false),
    };
    let mut value: i64 = 0;
    for &b in &bytes[..bytes.len() - 1] {
        value = value * 10 + (b - b'0') as i64;
    }
    value = value * 10 + last as i64;
    if negative {
        -value
    } else {
        value
    }
}

/// Every value of up to 11 digits survives the reference codec. Kani does
/// not finish this in 20 minutes: taking a number apart by tens is what
/// CBMC cannot do at this width (`docs/tasks/X3.md`). The port proofs no
/// longer depend on it: they build their inputs with [`overpunch`].
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(12)]
fn zoned_round_trips() {
    let value: i64 = kani::any();
    kani::assume(value.unsigned_abs() < 100_000_000_000);
    assert!(unzoned(&zoned(value, 11)) == value);
}
