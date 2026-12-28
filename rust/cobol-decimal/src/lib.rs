//! COBOL numeric fields with GnuCOBOL-exact arithmetic.
//!
//! The reference is GnuCOBOL 3.2.0 compiling with `-std=ibm`. The crate's
//! tests replay thousands of MOVE and COMPUTE cases recorded from `cobc` and
//! require the same display form, the same storage bytes, and the same
//! size-error outcome for every one of them.
//!
//! What `-std=ibm` means for arithmetic, all reproduced here:
//!
//! - **Intermediate results** are unbounded decimals ([`Decimal`]). Division
//!   keeps [`DIVISION_DIGITS`] extra digits and truncates, so `1 / 3 * 3` is
//!   `0.999…`. Adding or subtracting a zero of a different scale returns the
//!   other operand unchanged, without aligning scales (GnuCOBOL's shortcut).
//! - **`arithmetic-osvs: yes`**: cobc inserts `cob_decimal_align` calls
//!   between the operations of a COMPUTE expression, driven by a stack of
//!   decimal places that binary integer fields do not push onto. In 3.2 the
//!   align call divides instead of multiplying when the intermediate has
//!   fewer decimals than requested, so nested expressions can lose digits
//!   (`6 * (0.747 * -9)` is `-40.32`, not `-40.338`). [`compute`] replays
//!   this exactly; [`Decimal`]'s own operators do not.
//! - **`binary-truncate: no`**: a `COMP` field holds whatever fits its 2, 4
//!   or 8 bytes, not just its PIC digits; overflow wraps modulo 2^bits.
//! - **Storing** rounds half away from zero (`ROUNDED`) or truncates, takes
//!   the sign, and then drops high-order digits, so a negative value can
//!   leave a negative zero (`0000-`) in a DISPLAY or COMP-3 field.
//! - **Sign style** ([`SignStyle`]) follows cobc's `-fsign=`: GnuCOBOL's own
//!   ASCII overpunch, or the IBM letters (`{A-I}`, `}J-R`) that data converted
//!   from a mainframe carries. Reading data with the wrong style silently
//!   corrupts values, so it is part of the picture, not a global switch.

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use ethnum::I256;

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Extra digits GnuCOBOL keeps when dividing (`COB_MAX_DIGITS`).
pub const DIVISION_DIGITS: i64 = 38;

/// How a numeric field is stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Usage {
    /// Zoned decimal: one ASCII byte per digit, sign overpunched on the last.
    Display,
    /// Packed decimal: two digits per byte, sign in the last nibble.
    Comp3,
    /// Big-endian binary in 2, 4 or 8 bytes.
    Comp,
}

/// How the last byte of a signed DISPLAY field carries the sign (cobc's
/// `-fsign=`). Plain digits always read as positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SignStyle {
    /// GnuCOBOL's default on ASCII machines: negative is `0x70 + digit`
    /// (`p`..`y`); positive is stored as a plain digit.
    #[default]
    Ascii,
    /// `-fsign=EBCDIC`: the IBM zoned-decimal sign zones as ASCII letters,
    /// `{` and `A`..`I` for +0..+9, `}` and `J`..`R` for -0..-9. Every store
    /// into a signed field overpunches, positive values included.
    Ebcdic,
}

impl SignStyle {
    /// Decode the last byte of a signed field: `(digit, negative)`.
    fn decode(self, byte: u8) -> Option<(u8, bool)> {
        match (self, byte) {
            (_, b'0'..=b'9') => Some((byte - b'0', false)),
            (SignStyle::Ascii, 0x70..=0x79) => Some((byte - 0x70, true)),
            (SignStyle::Ebcdic, b'{') => Some((0, false)),
            (SignStyle::Ebcdic, b'A'..=b'I') => Some((byte - b'A' + 1, false)),
            (SignStyle::Ebcdic, b'}') => Some((0, true)),
            (SignStyle::Ebcdic, b'J'..=b'R') => Some((byte - b'J' + 1, true)),
            _ => None,
        }
    }

    /// Encode the last digit of a signed field (`cob_real_put_sign`).
    fn encode(self, digit: u8, negative: bool) -> u8 {
        match (self, negative, digit) {
            (SignStyle::Ascii, false, _) => b'0' + digit,
            (SignStyle::Ascii, true, _) => 0x70 + digit,
            (SignStyle::Ebcdic, false, 0) => b'{',
            (SignStyle::Ebcdic, false, _) => b'A' + digit - 1,
            (SignStyle::Ebcdic, true, 0) => b'}',
            (SignStyle::Ebcdic, true, _) => b'J' + digit - 1,
        }
    }
}

/// A numeric picture: `[S]9(int_digits)[V9(scale)]` plus a usage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pic {
    pub int_digits: u32,
    pub scale: u32,
    pub signed: bool,
    pub usage: Usage,
    /// Only matters for signed DISPLAY fields.
    pub sign_style: SignStyle,
}

impl Pic {
    pub const fn new(int_digits: u32, scale: u32, signed: bool, usage: Usage) -> Self {
        Pic {
            int_digits,
            scale,
            signed,
            usage,
            sign_style: SignStyle::Ascii,
        }
    }

    /// A picture as a data description writes it: `S9(7)V99 COMP-3`,
    /// `9999`, `S9(4) BINARY`. Usage words: DISPLAY (the default), COMP-3
    /// or PACKED-DECIMAL, COMP, COMP-4 or BINARY.
    pub fn parse(text: &str) -> Result<Pic, String> {
        let upper = text.trim().to_ascii_uppercase();
        let mut words = upper.split_whitespace();
        let picture = words.next().ok_or("an empty picture")?;
        let usage = match words.collect::<Vec<_>>().as_slice() {
            [] | ["DISPLAY"] => Usage::Display,
            ["COMP-3"] | ["PACKED-DECIMAL"] => Usage::Comp3,
            ["COMP"] | ["COMP-4"] | ["BINARY"] => Usage::Comp,
            other => return Err(format!("unknown usage {}", other.join(" "))),
        };
        let (signed, rest) = match picture.strip_prefix('S') {
            Some(rest) => (true, rest),
            None => (false, picture),
        };
        let (int_part, scale_part) = match rest.split_once('V') {
            Some((a, b)) => (a, b),
            None => (rest, ""),
        };
        let count = |part: &str| -> Result<u32, String> {
            let mut n = 0u32;
            let mut chars = part.chars().peekable();
            while let Some(c) = chars.next() {
                if c != '9' {
                    return Err(format!("{picture}: only 9, S and V are numeric"));
                }
                if chars.peek() == Some(&'(') {
                    chars.next();
                    let digits: String = chars.by_ref().take_while(|&c| c != ')').collect();
                    n += digits
                        .parse::<u32>()
                        .map_err(|_| format!("{picture}: bad repeat ({digits})"))?;
                } else {
                    n += 1;
                }
            }
            Ok(n)
        };
        let (int_digits, scale) = (count(int_part)?, count(scale_part)?);
        if int_digits + scale == 0 || int_digits + scale > 38 {
            return Err(format!("{picture}: 1 to 38 digits"));
        }
        Ok(Pic::new(int_digits, scale, signed, usage))
    }

    /// The same picture compiled with another `-fsign=` style.
    pub const fn with_sign_style(self, sign_style: SignStyle) -> Self {
        Pic { sign_style, ..self }
    }

    /// Total number of digit positions.
    pub const fn digits(&self) -> u32 {
        self.int_digits + self.scale
    }

    /// Storage size in bytes.
    pub const fn byte_len(&self) -> usize {
        let digits = self.digits() as usize;
        match self.usage {
            Usage::Display => digits,
            Usage::Comp3 => digits / 2 + 1,
            Usage::Comp => match digits {
                0..=4 => 2,
                5..=9 => 4,
                _ => 8,
            },
        }
    }

    /// Number of digits `DISPLAY` shows (binary fields show the width of
    /// their storage, not of their picture).
    const fn display_digits(&self) -> usize {
        match self.usage {
            Usage::Display | Usage::Comp3 => self.digits() as usize,
            Usage::Comp => match self.byte_len() {
                2 => 5,
                4 => 10,
                _ => 20,
            },
        }
    }

    /// Binary integer fields are loaded without pushing onto cobc's
    /// arithmetic-osvs decimal-places stack.
    const fn pushes_decimal_places(&self) -> bool {
        !(matches!(self.usage, Usage::Comp) && self.scale == 0)
    }
}

/// The result did not fit the receiving field (or a division by zero
/// occurred) and `ON SIZE ERROR` was given; the field is unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeError;

/// Errors when building a field from text or bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldError {
    BadNumber(String),
    DoesNotFit(String),
    BadBytes(String),
}

impl fmt::Display for FieldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FieldError::BadNumber(s) => write!(f, "not a number: {s}"),
            FieldError::DoesNotFit(s) => write!(f, "value does not fit the picture: {s}"),
            FieldError::BadBytes(s) => write!(f, "bad storage bytes: {s}"),
        }
    }
}

impl std::error::Error for FieldError {}

fn pow10(n: i64) -> BigInt {
    debug_assert!(n >= 0);
    BigInt::from(10u32).pow(n as u32)
}

/// Everything off the fixed-width paths: `I256` and then `BigInt`
/// arithmetic beyond `i128`, and digit strings for a value wider than its
/// field. Under Kani (X3) it is a panic instead, so CBMC never sees those
/// loops, and a proof that passes also shows that no value it covers
/// needs them.
#[inline(always)]
fn spill<T>(fallback: impl FnOnce() -> T) -> T {
    #[cfg(kani)]
    {
        let _ = fallback;
        panic!("beyond i128")
    }
    #[cfg(not(kani))]
    fallback()
}

/// Powers of ten that fit an `i128`: 10^0 to 10^38.
const SMALL_POWERS: usize = 39;

/// Powers of ten that fit an `I256`: 10^0 to 10^76.
const WIDE_POWERS: usize = 77;

/// 10^n while it fits an `i128`. Computed at compile time, so under Kani
/// it is a table lookup on a constant exponent.
fn small_pow10(n: i64) -> Option<i128> {
    const TABLE: [i128; SMALL_POWERS] = {
        let mut table = [1i128; SMALL_POWERS];
        let mut i = 1;
        while i < SMALL_POWERS {
            table[i] = table[i - 1] * 10;
            i += 1;
        }
        table
    };
    usize::try_from(n).ok().and_then(|n| TABLE.get(n).copied())
}

fn wide_pow10(n: i64) -> Option<I256> {
    static TABLE: OnceLock<[I256; WIDE_POWERS]> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [I256::ONE; WIDE_POWERS];
        for i in 1..WIDE_POWERS {
            table[i] = table[i - 1] * 10;
        }
        table
    });
    usize::try_from(n).ok().and_then(|n| table.get(n).copied())
}

/// An exact integer, in the narrowest of three forms that holds it: an
/// `i128` (every field of up to 38 digits, and the sums and most products
/// of CardDemo's), an `I256` (the quotients of cobc's division, which keeps
/// 38 extra digits), or a `BigInt`. Kept canonical (a value is never in a
/// wider form than it needs, and `MIN` of a fixed form never is in it), so
/// derived equality is value equality.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Int {
    Small(i128),
    Wide(I256),
    Big(BigInt),
}

impl Int {
    const ZERO: Int = Int::Small(0);

    fn small(value: i128) -> Int {
        if value == i128::MIN {
            spill(|| Int::Wide(I256::from(value)))
        } else {
            Int::Small(value)
        }
    }

    fn wide(value: I256) -> Int {
        match i128::try_from(value) {
            Ok(v) if v != i128::MIN => Int::Small(v),
            _ if value == I256::MIN => Int::Big(Self::big_of(value)),
            _ => Int::Wide(value),
        }
    }

    fn big_of(value: I256) -> BigInt {
        BigInt::from_signed_bytes_le(&value.to_le_bytes())
    }

    fn from_big(value: BigInt) -> Int {
        if value.bits() > 255 {
            return Int::Big(value);
        }
        let bytes = value.to_signed_bytes_le();
        let fill = if value.is_negative() { 0xFF } else { 0 };
        let mut wide = [fill; 32];
        wide[..bytes.len()].copy_from_slice(&bytes);
        Int::wide(I256::from_le_bytes(wide))
    }

    fn from_u128(value: u128) -> Int {
        match i128::try_from(value) {
            Ok(v) => Int::Small(v),
            Err(_) => spill(|| Int::Wide(I256::from(value))),
        }
    }

    /// The value as an `I256`, if it fits one.
    fn as_wide(&self) -> Option<I256> {
        match self {
            Int::Small(v) => Some(I256::from(*v)),
            Int::Wide(v) => Some(*v),
            Int::Big(_) => None,
        }
    }

    fn big(&self) -> BigInt {
        match self {
            Int::Small(v) => BigInt::from(*v),
            Int::Wide(v) => Self::big_of(*v),
            Int::Big(v) => v.clone(),
        }
    }

    fn is_zero(&self) -> bool {
        match self {
            Int::Small(v) => *v == 0,
            Int::Wide(_) | Int::Big(_) => false,
        }
    }

    fn is_negative(&self) -> bool {
        match self {
            Int::Small(v) => *v < 0,
            Int::Wide(v) => v.is_negative(),
            Int::Big(v) => v.is_negative(),
        }
    }

    fn abs(&self) -> Int {
        match self {
            Int::Small(v) => Int::Small(v.abs()),
            Int::Wide(v) => spill(|| Int::Wide(v.abs())),
            Int::Big(v) => spill(|| Int::from_big(v.abs())),
        }
    }

    fn neg(&self) -> Int {
        match self {
            Int::Small(v) => Int::Small(-*v),
            Int::Wide(v) => spill(|| Int::wide(-*v)),
            Int::Big(v) => spill(|| Int::from_big(-v)),
        }
    }

    fn combine(
        &self,
        other: &Int,
        small: fn(i128, i128) -> Option<i128>,
        wide: fn(I256, I256) -> Option<I256>,
        big: fn(BigInt, BigInt) -> BigInt,
    ) -> Int {
        if let (Int::Small(a), Int::Small(b)) = (self, other) {
            if let Some(v) = small(*a, *b) {
                return Int::small(v);
            }
        }
        spill(|| {
            if let (Some(a), Some(b)) = (self.as_wide(), other.as_wide()) {
                if let Some(v) = wide(a, b) {
                    return Int::wide(v);
                }
            }
            Int::from_big(big(self.big(), other.big()))
        })
    }

    fn add(&self, other: &Int) -> Int {
        self.combine(other, i128::checked_add, I256::checked_add, |a, b| a + b)
    }

    fn sub(&self, other: &Int) -> Int {
        self.combine(other, i128::checked_sub, I256::checked_sub, |a, b| a - b)
    }

    fn mul(&self, other: &Int) -> Int {
        self.combine(other, i128::checked_mul, I256::checked_mul, |a, b| a * b)
    }

    /// Division truncating toward zero; `other` is not zero.
    fn div(&self, other: &Int) -> Int {
        self.combine(other, i128::checked_div, I256::checked_div, |a, b| a / b)
    }

    /// Multiply by 10^n (n >= 0).
    fn mul_pow10(&self, n: i64) -> Int {
        if let (Int::Small(v), Some(p)) = (self, small_pow10(n)) {
            if let Some(v) = v.checked_mul(p) {
                return Int::small(v);
            }
        }
        spill(|| match (self.as_wide(), wide_pow10(n)) {
            (Some(v), Some(p)) => match v.checked_mul(p) {
                Some(v) => Int::wide(v),
                None => Int::from_big(Self::big_of(v) * pow10(n)),
            },
            _ => Int::from_big(self.big() * pow10(n)),
        })
    }

    /// Quotient and remainder by 10^n (n >= 0), truncating toward zero.
    fn div_rem_pow10(&self, n: i64) -> (Int, Int) {
        if let Int::Small(v) = self {
            return match small_pow10(n) {
                Some(p) => (Int::Small(v / p), Int::Small(v % p)),
                // |v| < 10^39 <= 10^n
                None => (Int::ZERO, self.clone()),
            };
        }
        spill(|| match (self.as_wide(), wide_pow10(n)) {
            (Some(v), Some(p)) => (Int::wide(v / p), Int::wide(v % p)),
            _ => {
                let (q, r) = self.big().div_rem(&pow10(n));
                (Int::from_big(q), Int::from_big(r))
            }
        })
    }

    /// Is |self| >= 10^n (n >= 0)?
    fn abs_reaches_pow10(&self, n: i64) -> bool {
        if let Int::Small(v) = self {
            return match small_pow10(n) {
                Some(p) => v.abs() >= p,
                None => false,
            };
        }
        spill(|| match (self.as_wide(), wide_pow10(n)) {
            (Some(v), Some(p)) => v.abs() >= p,
            (Some(_), None) => false,
            (None, _) => self.big().abs() >= pow10(n),
        })
    }

    fn to_u128(&self) -> Option<u128> {
        match self {
            Int::Small(v) => u128::try_from(*v).ok(),
            Int::Wide(v) => u128::try_from(*v).ok(),
            Int::Big(_) => None,
        }
    }

    fn to_i64(&self) -> Option<i64> {
        match self {
            Int::Small(v) => i64::try_from(*v).ok(),
            Int::Wide(_) | Int::Big(_) => None,
        }
    }
}

/// `value × 10^scale` as a fraction, exactly.
fn ratio(value: f64, scale: i64) -> (BigInt, BigInt) {
    let bits = value.to_bits();
    let (exponent, fraction) = (bits >> 52 & 0x7FF, bits & ((1 << 52) - 1));
    let hidden = u64::from(exponent > 0) << 52;
    let power = exponent.max(1) as i64 - 1075;
    let of = |base: u8, n: i64| BigInt::from(base).pow(n.max(0) as u32);
    (
        BigInt::from(fraction | hidden) * of(2, power) * of(10, scale),
        of(2, -power) * of(10, -scale),
    )
}

/// An intermediate arithmetic result: `value × 10^-scale` (a `cob_decimal`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    value: Int,
    scale: i64,
}

impl Decimal {
    pub fn new(value: BigInt, scale: i64) -> Self {
        Decimal::of(Int::from_big(value), scale)
    }

    fn of(value: Int, scale: i64) -> Self {
        Decimal { value, scale }
    }

    pub fn zero() -> Self {
        Decimal::of(Int::ZERO, 0)
    }

    pub fn value(&self) -> BigInt {
        self.value.big()
    }

    pub fn scale(&self) -> i64 {
        self.scale
    }

    /// The number as a COMP-2 item holds it: cut to its 53 bits, not
    /// rounded, as cobc does. A COMP-1 item has this one `as f32`.
    pub fn to_f64(&self) -> f64 {
        let text = format!("{}e{}", self.value(), -self.scale);
        let near: f64 = text.parse().expect("a number");
        // The nearest may be the one above; then it is the next below.
        let (top, bottom) = ratio(near.abs(), self.scale);
        if near.is_finite() && top > self.value().abs() * bottom {
            f64::from_bits(near.to_bits() - 1)
        } else {
            near
        }
    }

    /// A COMP-2 item (or a COMP-1 one) moved to an item with `scale`
    /// decimals: rounded, as IBM's compiler does ("Conversions that result in
    /// rounding", Enterprise COBOL Programming Guide), so that an amount
    /// comes back from it as it went in. cobc's MOVE cuts, and 782.08 comes
    /// back as 782.07; the model has this one in its place (`cobol-cics`).
    pub fn from_float(value: f64, scale: i64) -> Decimal {
        let (top, bottom) = ratio(value.abs(), scale);
        let rounded = (top * 2 + &bottom) / (bottom * 2);
        let sign = if value < 0.0 { -1 } else { 1 };
        Decimal::new(rounded * sign, scale)
    }

    /// `shift_decimal`: multiply by 10^n (n > 0) or truncate-divide (n < 0).
    fn shift(&self, n: i64) -> Decimal {
        if n >= 0 {
            Decimal::of(self.value.mul_pow10(n), self.scale + n)
        } else {
            Decimal::of(self.value.div_rem_pow10(-n).0, self.scale + n)
        }
    }

    fn aligned(&self, other: &Decimal) -> (Int, Int, i64) {
        let scale = self.scale.max(other.scale);
        (
            self.shift(scale - self.scale).value,
            other.shift(scale - other.scale).value,
            scale,
        )
    }

    /// `cob_decimal_add`, including its zero shortcuts.
    pub fn add(&self, other: &Decimal) -> Decimal {
        if self.scale != other.scale {
            if other.value.is_zero() {
                return self.clone();
            }
            if self.value.is_zero() {
                return other.clone();
            }
        }
        let (a, b, scale) = self.aligned(other);
        Decimal::of(a.add(&b), scale)
    }

    /// `cob_decimal_sub`, including its zero shortcut.
    pub fn sub(&self, other: &Decimal) -> Decimal {
        if self.scale != other.scale && other.value.is_zero() {
            return self.clone();
        }
        let (a, b, scale) = self.aligned(other);
        Decimal::of(a.sub(&b), scale)
    }

    /// The numeric comparison (`IF a < b`): by value, whatever the scales,
    /// so `-0` equals `0`.
    pub fn compare(&self, other: &Decimal) -> std::cmp::Ordering {
        let (a, b, _) = self.aligned(other);
        let difference = a.sub(&b);
        if difference.is_zero() {
            std::cmp::Ordering::Equal
        } else if difference.is_negative() {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    }

    /// `cob_decimal_mul`.
    pub fn mul(&self, other: &Decimal) -> Decimal {
        Decimal::of(self.value.mul(&other.value), self.scale + other.scale)
    }

    /// `cob_decimal_div`: shift the dividend by [`DIVISION_DIGITS`] (more if
    /// the scale went negative), then truncate the quotient toward zero.
    /// `None` on division by zero.
    pub fn div(&self, other: &Decimal) -> Option<Decimal> {
        if other.value.is_zero() {
            return None;
        }
        if self.value.is_zero() {
            return Some(Decimal::zero());
        }
        let scale = self.scale - other.scale;
        let shift = DIVISION_DIGITS + if scale < 0 { -scale } else { 0 };
        let dividend = self.value.mul_pow10(shift);
        Some(Decimal::of(dividend.div(&other.value), scale + shift))
    }

    /// `cob_decimal_align` as GnuCOBOL 3.2 implements it: truncate to
    /// `scale` places when there are more, and (sic) drop `scale - self.scale`
    /// low-order digits when there are fewer.
    fn osvs_align(&self, scale: i64) -> Decimal {
        match self.scale.cmp(&scale) {
            std::cmp::Ordering::Greater => self.shift(scale - self.scale),
            std::cmp::Ordering::Less => self.shift(self.scale - scale),
            std::cmp::Ordering::Equal => self.clone(),
        }
    }

    /// Bring to exactly `scale` decimal places, truncating toward zero or
    /// rounding half away from zero.
    pub fn rescale(&self, scale: i64, rounded: bool) -> Decimal {
        if self.scale <= scale {
            return self.shift(scale - self.scale);
        }
        let places = self.scale - scale;
        let (mut quotient, remainder) = self.value.div_rem_pow10(places);
        // |remainder| * 2 >= 10^places
        if rounded
            && remainder
                .abs()
                .add(&remainder.abs())
                .abs_reaches_pow10(places)
        {
            let one = Int::from_u128(1);
            quotient = if self.value.is_negative() {
                quotient.sub(&one)
            } else {
                quotient.add(&one)
            };
        }
        Decimal::of(quotient, scale)
    }
}

impl FromStr for Decimal {
    type Err = FieldError;

    /// Parse a COBOL numeric literal such as `-12.30`, `+7` or `.5`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || FieldError::BadNumber(text.to_string());
        let (negative, body) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() && fraction.is_empty() {
            return Err(bad());
        }
        if !whole
            .chars()
            .chain(fraction.chars())
            .all(|c| c.is_ascii_digit())
        {
            return Err(bad());
        }
        let digits = whole.bytes().chain(fraction.bytes()).map(|c| c - b'0');
        let value = Field::number(digits, whole.len() + fraction.len());
        let value = if negative { value.neg() } else { value };
        Ok(Decimal::of(value, fraction.len() as i64))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scale = self.scale.max(0);
        let normal = self.rescale(scale, false);
        let digits = normal.value.big().abs().to_string();
        let sign = if normal.value.is_negative() { "-" } else { "" };
        if scale == 0 {
            return write!(f, "{sign}{digits}");
        }
        let scale = scale as usize;
        let padded = format!("{digits:0>width$}", width = scale + 1);
        let (whole, fraction) = padded.split_at(padded.len() - scale);
        write!(f, "{sign}{whole}.{fraction}")
    }
}

/// How a store treats rounding and overflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Store {
    /// `ROUNDED`: round half away from zero instead of truncating.
    pub rounded: bool,
    /// `ON SIZE ERROR`: on overflow, leave the field unchanged and report it
    /// instead of truncating the high-order digits.
    pub on_size_error: bool,
}

impl Store {
    pub const TRUNCATE: Store = Store {
        rounded: false,
        on_size_error: false,
    };
    pub const ROUNDED: Store = Store {
        rounded: true,
        on_size_error: false,
    };
}

/// The four decimal digits of `chunk` (below 10^4), most significant
/// first. Public only so that the ports' proofs can use its contract in
/// place of its body (X3); `cobol-decimal`'s own proof checks the contract.
#[doc(hidden)]
#[cfg_attr(kani, kani::requires(chunk < 10_000))]
#[cfg_attr(kani, kani::ensures(|d: &[u8; 4]| d.iter().all(|&x| x <= 9)
    && d.iter().fold(0u16, |acc, &x| acc * 10 + u16::from(x)) == chunk))]
pub fn four_digits(chunk: u16) -> [u8; 4] {
    [
        (chunk / 1000) as u8,
        (chunk / 100 % 10) as u8,
        (chunk / 10 % 10) as u8,
        (chunk % 10) as u8,
    ]
}

#[cfg(kani)]
#[kani::proof_for_contract(four_digits)]
fn four_digits_meets_its_contract() {
    four_digits(kani::any());
}

/// `n` split into everything above its last four digits and those four
/// digits: `(n / 10^4, n % 10^4)`. Public only so that the ports' proofs
/// can use its contract in place of its body (X3): a division is the
/// costliest circuit CBMC builds, and the contract is two linear facts.
///
/// It is long division in base 2^16, one [`four_digit_step`] per 16 bits,
/// because a 64-bit division is beyond what CBMC proves in half an hour
/// while each 32-bit step takes seconds.
#[doc(hidden)]
#[cfg_attr(kani, kani::ensures(|&(high, low): &(u64, u16)| low < 10_000
    && u128::from(high) * 10_000 + u128::from(low) == u128::from(n)))]
pub fn last_four_digits(n: u64) -> (u64, u16) {
    let (q3, r) = four_digit_step((n >> 48) as u32);
    let (q2, r) = four_digit_step((u32::from(r) << 16) | u32::from((n >> 32) as u16));
    let (q1, r) = four_digit_step((u32::from(r) << 16) | u32::from((n >> 16) as u16));
    let (q0, r) = four_digit_step((u32::from(r) << 16) | u32::from(n as u16));
    let high = u64::from(q3) << 48 | u64::from(q2) << 32 | u64::from(q1) << 16 | u64::from(q0);
    (high, r)
}

/// One step of [`last_four_digits`]: `(r / 10^4, r % 10^4)` for `r` below
/// 10^4 * 2^16, so the quotient fits 16 bits.
#[doc(hidden)]
#[cfg_attr(kani, kani::requires(r < 10_000 << 16))]
#[cfg_attr(kani, kani::ensures(|&(q, rest): &(u16, u16)| rest < 10_000
    && u32::from(q) * 10_000 + u32::from(rest) == r))]
pub fn four_digit_step(r: u32) -> (u16, u16) {
    ((r / 10_000) as u16, (r % 10_000) as u16)
}

#[cfg(kani)]
#[kani::proof_for_contract(four_digit_step)]
#[kani::solver(cadical)]
fn four_digit_step_meets_its_contract() {
    four_digit_step(kani::any());
}

#[cfg(kani)]
#[kani::proof_for_contract(last_four_digits)]
#[kani::stub_verified(four_digit_step)]
#[kani::solver(cadical)]
fn last_four_digits_meets_its_contract() {
    last_four_digits(kani::any());
}

/// A numeric data item: a picture and the storage bytes that hold it.
///
/// The bytes are the source of truth, as in COBOL. Values are decoded from
/// them the way libcob does (a packed field's pad nibble is ignored), and
/// every store and MOVE writes them the way libcob does, including the
/// odd cases: negative zero, an unsigned `F` sign nibble copied into a
/// signed packed field, and digits written into a packed pad nibble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pic: Pic,
    bytes: Vec<u8>,
}

impl Field {
    /// A field holding zero.
    pub fn new(pic: Pic) -> Self {
        let mut field = Field {
            pic,
            bytes: Vec::new(),
        };
        field.write(&Int::ZERO, false);
        field
    }

    /// A field with a `VALUE` clause; the literal must fit the picture.
    pub fn with_value(pic: Pic, literal: &str) -> Result<Self, FieldError> {
        let decimal: Decimal = literal.parse()?;
        let exact = decimal.rescale(pic.scale as i64, false);
        if exact.rescale(decimal.scale, false) != decimal
            || (!pic.signed && decimal.value.is_negative())
            || exact.value.abs_reaches_pow10(pic.digits() as i64)
        {
            return Err(FieldError::DoesNotFit(literal.to_string()));
        }
        let mut field = Field::new(pic);
        field.write(&exact.value.abs(), exact.value.is_negative());
        Ok(field)
    }

    pub fn pic(&self) -> Pic {
        self.pic
    }

    /// The storage bytes (ASCII zoned, packed, or big-endian binary).
    pub fn to_bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// Take a field's storage bytes as they are (for example from a record).
    ///
    /// Under Kani (X3) bytes that are not valid for the picture are an
    /// assertion failure instead of an `Err`. CBMC merges the two outcomes
    /// where the function returns, which makes every part of the field,
    /// its picture included, depend on the bytes, and a whole port step no
    /// longer fits in memory; a failed path is dropped, not merged. Every
    /// proof treats an `Err` here as a failure anyway.
    pub fn from_bytes(pic: Pic, bytes: &[u8]) -> Result<Self, FieldError> {
        let invalid = Self::invalid(pic, bytes);
        #[cfg(kani)]
        if invalid.is_some() {
            panic!("the bytes are not valid for the picture")
        }
        #[cfg(not(kani))]
        if let Some(why) = invalid {
            return Err(FieldError::BadBytes(format!("{why}: {bytes:02X?}")));
        }
        Ok(Field {
            pic,
            bytes: bytes.to_vec(),
        })
    }

    /// Why `bytes` cannot be a field of picture `pic`, if they cannot.
    fn invalid(pic: Pic, bytes: &[u8]) -> Option<&'static str> {
        if bytes.len() != pic.byte_len() {
            return Some("wrong length");
        }
        match pic.usage {
            Usage::Display => {
                for (i, &byte) in bytes.iter().enumerate() {
                    let overpunch = i + 1 == bytes.len() && pic.signed;
                    let ok = if overpunch {
                        pic.sign_style.decode(byte).is_some()
                    } else {
                        byte.is_ascii_digit()
                    };
                    if !ok {
                        return Some("not a zoned digit");
                    }
                }
            }
            Usage::Comp3 => {
                let Some((last, body)) = bytes.split_last() else {
                    return Some("empty");
                };
                let digits_ok = body.iter().all(|b| b >> 4 <= 9 && b & 0xF <= 9) && last >> 4 <= 9;
                if !digits_ok || last & 0xF < 0xA {
                    return Some("not packed decimal");
                }
            }
            Usage::Comp => {}
        }
        None
    }

    /// The digit positions (`pic.digits()` of them) and the stored sign of a
    /// DISPLAY or COMP-3 field.
    fn digits_and_sign(&self) -> (Vec<u8>, bool) {
        match self.pic.usage {
            Usage::Display => {
                let mut digits: Vec<u8> = self.bytes.iter().map(|&b| b & 0x0F).collect();
                let mut negative = false;
                if self.pic.signed {
                    let last = digits.len() - 1;
                    let (digit, minus) = self
                        .pic
                        .sign_style
                        .decode(self.bytes[last])
                        .expect("fields only hold valid zoned bytes");
                    digits[last] = digit;
                    negative = minus;
                }
                (digits, negative)
            }
            Usage::Comp3 => {
                let mut nibbles: Vec<u8> =
                    self.bytes.iter().flat_map(|b| [b >> 4, b & 0xF]).collect();
                let sign = nibbles.pop().unwrap_or(0xC);
                let skip = nibbles.len() - self.pic.digits() as usize;
                (
                    nibbles.split_off(skip),
                    self.pic.signed && matches!(sign, 0xD | 0xB),
                )
            }
            Usage::Comp => unreachable!("binary fields have no digit positions"),
        }
    }

    /// The value scaled by `10^pic.scale` (negative zero reads as zero).
    fn units(&self) -> Int {
        match self.pic.usage {
            Usage::Comp => {
                let fill = if self.pic.signed && self.bytes[0] & 0x80 != 0 {
                    0xFF
                } else {
                    0
                };
                let mut wide = [fill; 16];
                wide[16 - self.bytes.len()..].copy_from_slice(&self.bytes);
                Int::Small(i128::from_be_bytes(wide))
            }
            Usage::Display => {
                // digits_and_sign without the allocation: this is the hot path.
                // The length comes from the picture (`from_bytes` checked
                // the bytes against it), a constant Kani can see (X3).
                let len = self.pic.byte_len();
                let last = len - 1;
                let mut negative = false;
                let digits = self.bytes.iter().enumerate().map(|(i, &b)| {
                    if i == last && self.pic.signed {
                        let (digit, minus) = self
                            .pic
                            .sign_style
                            .decode(b)
                            .expect("fields only hold valid zoned bytes");
                        negative = minus;
                        digit
                    } else {
                        b & 0x0F
                    }
                });
                let magnitude = Self::number(digits, len);
                if negative {
                    magnitude.neg()
                } else {
                    magnitude
                }
            }
            Usage::Comp3 => {
                let (digits, negative) = self.digits_and_sign();
                let magnitude = Self::number(digits.iter().copied(), digits.len());
                if negative {
                    magnitude.neg()
                } else {
                    magnitude
                }
            }
        }
    }

    /// The number whose decimal digits (each 0..=15, as libcob reads a
    /// digit position's low nibble) are `digits`, `count` of them.
    fn number(digits: impl Iterator<Item = u8>, count: usize) -> Int {
        // Four digits at a time, aligned on the last digit as `digits_of`
        // writes them: one wide step per four digits, in a `u64` while the
        // digits fit one (X3: half the circuit for Kani).
        macro_rules! chunked {
            ($wide:ty) => {{
                let mut value: $wide = 0;
                let mut chunk = 0u16;
                let mut left = (count.max(1) - 1) % 4 + 1;
                for digit in digits {
                    chunk = chunk * 10 + u16::from(digit);
                    left -= 1;
                    if left == 0 {
                        value = value * 10_000 + <$wide>::from(chunk);
                        chunk = 0;
                        left = 4;
                    }
                }
                value
            }};
        }
        if count <= 19 {
            // At most 19 positions of at most 15 each stay below 2^64.
            Int::Small(i128::from(chunked!(u64)))
        } else if count <= 38 {
            // At most 38 positions of at most 15 each stay below 2^128.
            Int::from_u128(chunked!(u128))
        } else {
            spill(|| {
                Int::from_big(digits.fold(BigInt::zero(), |acc, d| acc * 10u32 + u32::from(d)))
            })
        }
    }

    /// True for a stored negative sign, including negative zero.
    /// Does the field compare equal to zero (`IF item = 0`)? A negative
    /// zero does.
    pub fn is_zero(&self) -> bool {
        self.units().is_zero()
    }

    pub fn is_negative(&self) -> bool {
        match self.pic.usage {
            Usage::Comp => self.units().is_negative(),
            _ => self.digits_and_sign().1,
        }
    }

    /// The field's value as an intermediate decimal.
    pub fn decimal(&self) -> Decimal {
        Decimal::of(self.units(), self.pic.scale as i64)
    }

    /// Encode a magnitude (already within the picture) and sign.
    fn write(&mut self, magnitude: &Int, negative: bool) {
        let negative = negative && self.pic.signed;
        self.bytes = match self.pic.usage {
            Usage::Display => {
                let mut bytes = Self::digits_of(magnitude, self.pic.digits() as usize);
                for byte in &mut bytes {
                    *byte += b'0';
                }
                if self.pic.signed {
                    let last = bytes.len() - 1;
                    bytes[last] = self.pic.sign_style.encode(bytes[last] - b'0', negative);
                }
                bytes
            }
            Usage::Comp3 => {
                let sign = match (self.pic.signed, negative) {
                    (false, _) => 0xF,
                    (true, false) => 0xC,
                    (true, true) => 0xD,
                };
                Self::pack(Self::digits_of(magnitude, self.pic.digits() as usize), sign)
            }
            Usage::Comp => {
                let value = if negative {
                    magnitude.neg()
                } else {
                    magnitude.clone()
                };
                let value = match value {
                    Int::Small(v) => Some(v),
                    Int::Wide(v) => i128::try_from(v).ok(),
                    Int::Big(_) => None,
                }
                .expect("binary fields hold at most 8 bytes");
                let bytes = value.to_be_bytes();
                bytes[bytes.len() - self.pic.byte_len()..].to_vec()
            }
        };
    }

    /// The last `width` decimal digits of a magnitude, zero-filled on the
    /// left: the magnitude modulo 10^width, as COBOL's high-order
    /// truncation keeps it.
    fn digits_of(magnitude: &Int, width: usize) -> Vec<u8> {
        let width = width.max(1);
        // The usual case: four digits at a time from the right, with one
        // wide division per four digits, and the chunks left of the field
        // never computed, so truncation costs no division at all (X3: what
        // Kani can check, given the contracts on `last_four_digits` and
        // `four_digits`).
        if let Int::Small(m) = magnitude {
            let chunks = width.div_ceil(4);
            let mut digits = vec![0u8; 4 * chunks];
            let done = match u64::try_from(*m) {
                Ok(mut rest) if width <= 19 => {
                    for chunk in digits.as_chunks_mut::<4>().0.iter_mut().rev() {
                        let (high, low) = last_four_digits(rest);
                        *chunk = four_digits(low);
                        rest = high;
                    }
                    true
                }
                _ if width > 19 && width <= 38 && *m >= 0 => {
                    let mut rest = *m as u128;
                    for chunk in digits.as_chunks_mut::<4>().0.iter_mut().rev() {
                        *chunk = four_digits((rest % 10_000) as u16);
                        rest /= 10_000;
                    }
                    true
                }
                _ => false,
            };
            if done {
                // A copy, not `drain`: Kani models it in a fraction of the steps.
                return digits[4 * chunks - width..].to_vec();
            }
        }
        spill(|| Self::digits_of_any(magnitude, width))
    }

    /// [`Field::digits_of`] for any magnitude: one digit at a time.
    fn digits_of_any(magnitude: &Int, width: usize) -> Vec<u8> {
        let mut digits = match magnitude.to_u128() {
            Some(mut m) => {
                let mut reversed = Vec::with_capacity(width);
                loop {
                    reversed.push((m % 10) as u8);
                    m /= 10;
                    if m == 0 {
                        break;
                    }
                }
                reversed.reverse();
                reversed
            }
            None => magnitude
                .big()
                .to_string()
                .bytes()
                .map(|b| b - b'0')
                .collect(),
        };
        if digits.len() > width {
            digits.drain(..digits.len() - width);
        } else if digits.len() < width {
            digits.splice(0..0, std::iter::repeat_n(0, width - digits.len()));
        }
        digits
    }

    fn pack(mut nibbles: Vec<u8>, sign: u8) -> Vec<u8> {
        nibbles.push(sign);
        if nibbles.len() % 2 == 1 {
            nibbles.insert(0, 0);
        }
        nibbles
            .chunks(2)
            .map(|pair| (pair[0] << 4) | pair[1])
            .collect()
    }

    /// Store `value` as the receiving item of a COMPUTE (`cob_decimal_get_field`).
    pub fn store(&mut self, value: &Decimal, mode: Store) -> Result<(), SizeError> {
        let units = value.rescale(self.pic.scale as i64, mode.rounded).value;
        match self.pic.usage {
            Usage::Display | Usage::Comp3 => {
                let magnitude = units.abs();
                if mode.on_size_error && magnitude.abs_reaches_pow10(self.pic.digits() as i64) {
                    return Err(SizeError);
                }
                // Without ON SIZE ERROR the digits left of the field are
                // dropped as they are written (`digits_of`).
                self.write(&magnitude, units.is_negative());
            }
            Usage::Comp => {
                let units = if self.pic.signed { units } else { units.abs() };
                let total_bits = 8 * self.pic.byte_len() as u32;
                let value_bits = total_bits - u32::from(self.pic.signed);
                // At most 64 bits are kept, so the low 64 bits of the value
                // decide the stored bytes; only the size check needs it all.
                let (fits, low) = match &units {
                    Int::Small(v) => (v.unsigned_abs() >> value_bits == 0, *v as u64),
                    Int::Wide(v) => spill(|| (v.abs() >> value_bits == I256::ZERO, v.as_u64())),
                    Int::Big(v) => spill(|| {
                        let low = v.mod_floor(&(BigInt::one() << 64u32));
                        (
                            v.abs().bits() <= u64::from(value_bits),
                            low.to_u64().unwrap_or(0),
                        )
                    }),
                };
                if !fits && mode.on_size_error {
                    return Err(SizeError);
                }
                // Modulo 2^total_bits, read back as signed when the field is.
                let kept = if total_bits == 64 {
                    low
                } else {
                    low & ((1u64 << total_bits) - 1)
                };
                let value = if self.pic.signed && kept >> (total_bits - 1) == 1 {
                    i128::from(kept) - (1i128 << total_bits)
                } else {
                    i128::from(kept)
                };
                self.write(&Int::from_u128(value.unsigned_abs()), value.is_negative());
            }
        }
        Ok(())
    }

    /// Re-align a source's digit positions to this field's picture,
    /// truncating at both ends.
    fn aligned_digits(&self, source: &Field) -> Vec<u8> {
        let (digits, _) = source.digits_and_sign();
        let (src_int, src_scale) = (source.pic.int_digits as i64, source.pic.scale as i64);
        let (dst_int, dst_scale) = (self.pic.int_digits as i64, self.pic.scale as i64);
        (-dst_int..dst_scale)
            .map(|position| {
                // position counts digits after the decimal point; negative is the integer part.
                let index = src_int + position;
                if position < -src_int || position >= src_scale {
                    0
                } else {
                    digits[index as usize]
                }
            })
            .collect()
    }

    /// `MOVE source TO self`, following libcob's path for each pair of usages.
    pub fn move_from(&mut self, source: &Field) {
        use Usage::{Comp, Comp3, Display};
        match (source.pic.usage, self.pic.usage) {
            (Comp, Comp3) => self.move_binary_to_packed(source),
            (Comp, Display) => {
                // cob_move_binary_to_display: every digit of the binary value,
                // truncated at both ends; the sign comes from the value itself,
                // so a truncated negative value leaves negative zero.
                let units = source.units();
                let aligned = Decimal::of(units.abs(), source.pic.scale as i64)
                    .rescale(self.pic.scale as i64, false)
                    .value;
                let magnitude = aligned.div_rem_pow10(self.pic.digits() as i64).1;
                self.write(&magnitude, units.is_negative());
            }
            (Display, Comp) if source.bytes.iter().all(|b| b & 0x0F == 0) => {
                // cob_move_display_to_binary skips leading zeros by their low
                // nibble *before* removing the overpunch, so under
                // `-fsign=EBCDIC` a lone `P` (-7, 0x50) is skipped and the
                // MOVE stores zero.
                self.store(&Decimal::zero(), Store::TRUNCATE)
                    .expect("zero always fits");
            }
            (Comp, _) | (_, Comp) => {
                self.store(&source.decimal(), Store::TRUNCATE)
                    .expect("a MOVE without ON SIZE ERROR always stores");
            }
            (Comp3, Comp3) => {
                // cob_move_bcd: the source's sign nibble travels with the digits.
                let digits = self.aligned_digits(source);
                let source_sign = source.bytes.last().map_or(0xC, |b| b & 0xF);
                let sign = if self.pic.signed { source_sign } else { 0xF };
                self.bytes = Self::pack(digits, sign);
            }
            (Display | Comp3, Display | Comp3) => {
                let digits = self.aligned_digits(source);
                let magnitude = Self::number(digits.iter().copied(), digits.len());
                self.write(&magnitude, source.is_negative());
            }
        }
    }

    /// libcob's fast path: scale the binary value as a 64-bit integer and,
    /// if it fits an `int`, write its digits from the right two per byte,
    /// through the pad nibble and without truncating to the picture.
    fn move_binary_to_packed(&mut self, source: &Field) {
        let src_digits = source.pic.digits() as i64;
        let diff = source.pic.scale as i64 - self.pic.scale as i64;
        let fast = src_digits < 19 && src_digits - diff < 19;
        let value = source.units().to_i64().map(|v| {
            if diff <= 0 {
                v.checked_mul(10i64.pow((-diff) as u32))
            } else {
                Some(v / 10i64.pow(diff as u32))
            }
        });
        match value {
            Some(Some(v)) if fast && v >= i64::from(i32::MIN) && v <= i64::from(i32::MAX) => {
                let sign = match (self.pic.signed, v < 0) {
                    (false, _) => 0xF,
                    (true, false) => 0xC,
                    (true, true) => 0xD,
                };
                let mut n = v.unsigned_abs();
                let mut bytes = vec![0u8; self.pic.byte_len()];
                let last = bytes.len() - 1;
                bytes[last] = (((n % 10) as u8) << 4) | sign;
                n /= 10;
                for byte in bytes[..last].iter_mut().rev() {
                    if n == 0 {
                        break;
                    }
                    let pair = (n % 100) as u8;
                    *byte = ((pair / 10) << 4) | (pair % 10);
                    n /= 100;
                }
                self.bytes = bytes;
            }
            _ => {
                self.store(&source.decimal(), Store::TRUNCATE)
                    .expect("a MOVE without ON SIZE ERROR always stores");
            }
        }
    }

    /// What `DISPLAY` prints for this field under `-std=ibm`.
    pub fn display(&self) -> String {
        let width = self.pic.display_digits();
        let digits = match self.pic.usage {
            Usage::Comp => match self.units().abs() {
                Int::Small(v) => format!("{v:0>width$}"),
                Int::Wide(v) => format!("{v:0>width$}"),
                Int::Big(v) => format!("{v:0>width$}"),
            },
            _ => self
                .digits_and_sign()
                .0
                .iter()
                .map(|d| (b'0' + d) as char)
                .collect(),
        };
        if !self.pic.signed {
            return digits;
        }
        let sign = if self.is_negative() { '-' } else { '+' };
        match self.pic.usage {
            Usage::Display => format!("{digits}{sign}"),
            Usage::Comp3 | Usage::Comp => format!("{sign}{digits}"),
        }
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.decimal().fmt(f)
    }
}

/// An arithmetic operator in a COMPUTE expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
}

/// A COMPUTE expression over fields, in source order and grouping.
#[derive(Clone, Debug)]
pub enum Expr<'a> {
    Field(&'a Field),
    Binary(Op, Box<Expr<'a>>, Box<Expr<'a>>),
}

impl<'a> Expr<'a> {
    pub fn field(field: &'a Field) -> Self {
        Expr::Field(field)
    }

    fn binary(self, op: Op, other: Expr<'a>) -> Self {
        Expr::Binary(op, Box::new(self), Box::new(other))
    }

    #[allow(clippy::should_implement_trait)]
    pub fn add(self, other: Expr<'a>) -> Self {
        self.binary(Op::Add, other)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, other: Expr<'a>) -> Self {
        self.binary(Op::Sub, other)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, other: Expr<'a>) -> Self {
        self.binary(Op::Mul, other)
    }

    #[allow(clippy::should_implement_trait)]
    pub fn div(self, other: Expr<'a>) -> Self {
        self.binary(Op::Div, other)
    }

    /// The largest scale cobc sees in the expression (divisors excluded).
    fn max_scale(&self) -> i64 {
        match self {
            Expr::Field(f) => f.pic.scale as i64,
            Expr::Binary(Op::Div, left, _) => left.max_scale(),
            Expr::Binary(_, left, right) => left.max_scale().max(right.max_scale()),
        }
    }
}

/// cobc's arithmetic-osvs bookkeeping for one COMPUTE, replayed at run time.
struct Osvs {
    dmax: i64,
    registers: Vec<Option<Decimal>>,
    places: Vec<i64>,
    pending: Option<(usize, i64)>,
}

impl Osvs {
    fn flush(&mut self) {
        if let Some((register, scale)) = self.pending.take() {
            if let Some(value) = &self.registers[register] {
                self.registers[register] = Some(value.osvs_align(scale));
            }
        }
    }

    fn expand(&mut self, register: usize, expr: &Expr) {
        match expr {
            Expr::Field(field) => {
                self.flush();
                if self.registers.len() <= register {
                    self.registers.resize(register + 1, None);
                }
                self.registers[register] = Some(field.decimal());
                if field.pic.pushes_decimal_places() {
                    self.places.push(field.pic.scale as i64);
                }
            }
            Expr::Binary(op, left, right) => {
                self.expand(register, left);
                self.expand(register + 1, right);
                self.apply(*op, register, register + 1);
            }
        }
    }

    fn apply(&mut self, op: Op, x: usize, y: usize) {
        if matches!(self.pending, Some((register, _)) if register != x) {
            self.flush();
        }
        let mut places = self.dmax;
        if self.places.len() > 1 {
            let top = self.places.pop().expect("checked length");
            let below = self.places.last_mut().expect("checked length");
            match op {
                Op::Add | Op::Sub => *below = (*below).max(top),
                Op::Mul => *below += top,
                Op::Div => {
                    let d = *below - top;
                    *below = if d > self.dmax { d } else { self.dmax };
                }
            }
            places = *below;
        }
        let result = match (&self.registers[x], &self.registers[y]) {
            (Some(a), Some(b)) => match op {
                Op::Add => Some(a.add(b)),
                Op::Sub => Some(a.sub(b)),
                Op::Mul => Some(a.mul(b)),
                Op::Div => a.div(b),
            },
            _ => None,
        };
        self.registers[x] = result;
        self.pending = Some((x, places));
    }
}

/// `COMPUTE target [ROUNDED] = expr [ON SIZE ERROR]` exactly as GnuCOBOL
/// 3.2 `-std=ibm` executes it. A division by zero leaves the target
/// unchanged (reported as [`SizeError`] under `ON SIZE ERROR`).
pub fn compute(target: &mut Field, expr: &Expr, mode: Store) -> Result<(), SizeError> {
    let mut machine = Osvs {
        dmax: (target.pic.scale as i64).max(expr.max_scale()),
        registers: Vec::new(),
        places: Vec::new(),
        pending: None,
    };
    machine.expand(0, expr);
    match machine.registers[0].take() {
        Some(value) => target.store(&value, mode),
        None if mode.on_size_error => Err(SizeError),
        None => Ok(()),
    }
}

/// `MOVE source TO target` between two numeric DISPLAY items, on their
/// storage bytes, whatever those hold: digits, spaces, letters, NULs.
/// GnuCOBOL 3.2 under `-std=ibm` does it in one of two ways:
///
/// - identical pictures (digits, scale, sign): cobc compiles the MOVE to
///   `cob_move_ibm`, a byte copy;
/// - otherwise `cob_move_display_to_display`: the source's sign is read and
///   its overpunch undone, the digit positions the two items share (aligned
///   on the decimal point) are copied byte for byte, a space or NUL becoming
///   `0` and every other position `0`, then the sign is punched into the
///   target, and back into the source.
///
/// Returns the target's bytes. `source` is left as libcob leaves it: that
/// last step rewrites a signed source's sign byte (a plain `5` becomes `E`
/// under `-fsign=EBCDIC`, a space `{`).
///
/// Only the MOVE is lenient: reading such bytes as a number
/// ([`Field::from_bytes`]) still refuses anything libcob would have to
/// guess at.
pub fn move_display(source: &mut [u8], from: Pic, to: Pic) -> Vec<u8> {
    assert!(
        from.usage == Usage::Display && to.usage == Usage::Display,
        "move_display moves DISPLAY items"
    );
    assert_eq!(source.len(), from.byte_len(), "source length");
    let same = (from.int_digits, from.scale, from.signed) == (to.int_digits, to.scale, to.signed);
    if same {
        return source.to_vec();
    }
    let style = from.sign_style;
    let last = source.len() - 1;
    let sign = if from.signed {
        get_sign(&mut source[last], style)
    } else {
        0
    };
    // store_common_region (libcob/move.c), with unverified data.
    let mut target = vec![b'0'; to.byte_len()];
    let (lf1, lf2) = (-(from.scale as i64), -(to.scale as i64));
    let lcf = lf1.max(lf2);
    let (hf1, hf2) = (source.len() as i64 + lf1, target.len() as i64 + lf2);
    let gcf = hf1.min(hf2);
    if gcf > lcf {
        let (src, dst) = ((hf1 - gcf) as usize, (hf2 - gcf) as usize);
        for i in 0..(gcf - lcf) as usize {
            let byte = source[src + i];
            if byte != b' ' && byte != 0 {
                target[dst + i] = byte;
            }
        }
    }
    if from.signed {
        put_sign(&mut source[last], sign, style);
    }
    if to.signed {
        let at = target.len() - 1;
        put_sign(&mut target[at], sign, to.sign_style);
    }
    target
}

/// The digit and the sign (true: negative) libcob reads in the last byte of
/// a signed DISPLAY item, whatever that byte is.
pub fn unpunch(mut byte: u8, style: SignStyle) -> (u8, bool) {
    let sign = get_sign(&mut byte, style);
    (byte & 0x0F, sign < 0)
}

/// The last byte of a signed DISPLAY item, `byte` with the sign over it: a
/// byte that is no digit counts as `0`.
pub fn punch(mut byte: u8, negative: bool, style: SignStyle) -> u8 {
    put_sign(&mut byte, if negative { -1 } else { 1 }, style);
    byte
}

/// What a number read from a signed DISPLAY item leaves of the item's last
/// byte: a digit or a space as it is, any other punched again in the form
/// cobc writes, or, if `cut`, without its sign.
pub fn reread(byte: u8, cut: bool, style: SignStyle) -> u8 {
    let mut left = byte;
    if byte.is_ascii_digit() || byte == b' ' {
        return byte;
    }
    let sign = get_sign(&mut left, style);
    if !cut {
        put_sign(&mut left, sign, style);
    }
    left
}

/// `cob_real_get_sign` for a trailing overpunched sign: 1, -1, or (only
/// from `put_sign`'s point of view) 0; undoes the overpunch in place.
fn get_sign(p: &mut u8, style: SignStyle) -> i32 {
    if p.is_ascii_digit() || *p == b' ' {
        return 1;
    }
    match style {
        SignStyle::Ebcdic => match SignStyle::Ebcdic.decode(*p) {
            Some((digit, negative)) => {
                *p = b'0' + digit;
                if negative {
                    -1
                } else {
                    1
                }
            }
            None => {
                // "What to do here outside of 0 - 9?"
                *p = if *p & 0x0F > 9 {
                    b'0'
                } else {
                    b'0' + (*p & 0x0F)
                };
                1
            }
        },
        SignStyle::Ascii => {
            if (b'p'..=b'y').contains(p) {
                *p &= !0x40;
                -1
            } else {
                *p = b'0';
                1
            }
        }
    }
}

/// `cob_real_put_sign` for a trailing overpunched sign.
fn put_sign(p: &mut u8, sign: i32, style: SignStyle) {
    match style {
        SignStyle::Ebcdic => {
            let negative = sign == -1;
            *p = match (*p, negative) {
                (b'0'..=b'9', _) => SignStyle::Ebcdic.encode(*p - b'0', negative),
                (b'}' | b'J'..=b'R', true) | (b'{' | b'A'..=b'I', false) => *p,
                (_, true) => b'}',
                (_, false) => b'{',
            };
        }
        SignStyle::Ascii if sign == -1 => *p |= 0x40,
        SignStyle::Ascii => {}
    }
}

/// A numeric-edited picture (`-ZZZ,ZZZ,ZZZ.ZZ`, `----9`, `Z(9).99-`) as
/// cobc compiles it: runs of one symbol, `CR` and `DB` one symbol each.
/// Only the symbols of a standard picture: `9 Z * + - . , V B 0 / $ CR DB`
/// (`.` the decimal point, `$` the currency sign).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    symbols: Vec<(u8, usize)>,
    len: usize,
}

impl Edited {
    pub fn parse(picture: &str) -> Result<Edited, String> {
        let upper = picture.to_ascii_uppercase();
        let text = upper.as_bytes();
        let mut symbols: Vec<(u8, usize)> = Vec::new();
        let mut len = 0;
        let mut i = 0;
        while i < text.len() {
            let (symbol, width, mut step) =
                match text[i] {
                    b'C' | b'D' => {
                        let pair = &text[i..(i + 2).min(text.len())];
                        if pair != b"CR" && pair != b"DB" {
                            return Err(format!("PIC {picture}: {}", text[i] as char));
                        }
                        (text[i], 2, 2)
                    }
                    c @ (b'9' | b'Z' | b'*' | b'+' | b'-' | b'.' | b',' | b'B' | b'0' | b'/'
                    | b'$') => (c, 1, 1),
                    b'V' => (b'V', 0, 1),
                    c => return Err(format!("PIC {picture}: {}", c as char)),
                };
            let mut times = 1;
            if text.get(i + step) == Some(&b'(') {
                let close = text[i + step..]
                    .iter()
                    .position(|&c| c == b')')
                    .ok_or_else(|| format!("PIC {picture}: no )"))?;
                let count = std::str::from_utf8(&text[i + step + 1..i + step + close])
                    .ok()
                    .and_then(|n| n.parse().ok())
                    .ok_or_else(|| format!("PIC {picture}: bad repeat"))?;
                times = count;
                step += close + 1;
            }
            len += width * times;
            match symbols.last_mut() {
                Some((last, n)) if *last == symbol => *n += times,
                _ => symbols.push((symbol, times)),
            }
            i += step;
        }
        Ok(Edited { symbols, len })
    }

    /// Storage bytes (the print width).
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// What `INITIALIZE` (a MOVE of zero) leaves in the item.
    pub fn zero(&self) -> Vec<u8> {
        let mut zero = *b"0";
        move_edited(&mut zero, Pic::new(1, 0, false, Usage::Display), self)
    }
}

impl Field {
    /// `MOVE field TO edited-item`: the edited item's bytes. A DISPLAY field
    /// is edited from its bytes; COMP-3 and COMP go through a signed DISPLAY
    /// temporary of their digits and scale, as libcob's `indirect_move`.
    pub fn edited(&self, to: &Edited) -> Vec<u8> {
        match self.pic.usage {
            Usage::Display => move_edited(&mut self.to_bytes(), self.pic, to),
            Usage::Comp3 | Usage::Comp => {
                let pic = Pic::new(self.pic.int_digits, self.pic.scale, true, Usage::Display)
                    .with_sign_style(self.pic.sign_style);
                let mut temp = Field::new(pic);
                temp.store(&self.decimal(), Store::TRUNCATE)
                    .expect("a MOVE without ON SIZE ERROR always stores");
                move_edited(&mut temp.to_bytes(), pic, to)
            }
        }
    }
}

/// `MOVE source TO edited-item` from a numeric DISPLAY item, on its bytes,
/// transcribed from libcob 3.2's `cob_move_display_to_edited` (with `.` as
/// the decimal point, `$` as the currency sign, no BLANK WHEN ZERO). The
/// source's digits are taken as they are, aligned on the decimal point; a
/// signed source's overpunch is undone for the edit and put back after, as
/// [`move_display`] does. Returns the edited item's bytes.
pub fn move_edited(source: &mut [u8], from: Pic, to: &Edited) -> Vec<u8> {
    assert_eq!(
        from.usage,
        Usage::Display,
        "move_edited edits DISPLAY items"
    );
    assert_eq!(source.len(), from.byte_len(), "source length");
    const DEC: u8 = b'.';
    const CURRENCY: u8 = b'$';
    let last = source.len() - 1;
    let sign = if from.signed {
        get_sign(&mut source[last], from.sign_style)
    } else {
        0
    };
    let neg = sign < 0;
    let size = to.len;
    let mut out = vec![b' '; size];

    // Digit positions before the decimal point, sign and currency included.
    let mut count = 0usize;
    let (mut count_sign, mut count_curr) = (true, true);
    for &(c, repeat) in &to.symbols {
        match c {
            b'9' | b'Z' | b'*' => {
                count += repeat;
                count_sign = false;
                count_curr = false;
            }
            CURRENCY if count_curr => count += repeat,
            b'+' | b'-' if count_sign => count += repeat,
            b'V' | DEC => break,
            _ => {}
        }
    }

    let max = source.len() as i64;
    let mut src = max - from.scale as i64 - count as i64;
    let next = |src: &mut i64| -> u8 {
        let x = if (0..max).contains(src) {
            source[*src as usize]
        } else {
            b'0'
        };
        *src += 1;
        x
    };
    let mut dst: i64 = 0;
    let mut end: i64 = size as i64;
    let mut decimal_point: Option<i64> = None;
    let (mut trailing_sign, mut trailing_curr) = (false, false);
    let (mut is_zero, mut suppress_zero) = (true, true);
    let mut sign_first = 0;
    let mut has_b = false;
    let mut pad = b' ';
    let (mut sign_symbol, mut curr_symbol) = (0u8, 0u8);
    let mut floating_insertion = false;
    let mut last_fixed_insertion_pos: Option<i64> = None;
    let mut last_fixed_insertion_char = 0u8;

    for &(c, repeat) in &to.symbols {
        let mut n = repeat;
        while n > 0 {
            let at = dst as usize;
            match c {
                b'9' => {
                    let x = next(&mut src);
                    if x != b'0' {
                        is_zero = false;
                    }
                    suppress_zero = false;
                    trailing_sign = true;
                    trailing_curr = true;
                    out[at] = x;
                }
                b'Z' | b'*' => {
                    let x = next(&mut src);
                    if x != b'0' {
                        is_zero = false;
                        suppress_zero = false;
                    }
                    trailing_sign = true;
                    trailing_curr = true;
                    pad = if c == b'*' { b'*' } else { b' ' };
                    out[at] = if suppress_zero { pad } else { x };
                }
                b'+' | b'-' | CURRENCY => {
                    let x = next(&mut src);
                    if x != b'0' {
                        is_zero = false;
                        suppress_zero = false;
                    }
                    let trailing = if c == CURRENCY {
                        trailing_curr
                    } else {
                        trailing_sign
                    };
                    if trailing {
                        out[at] = if c == CURRENCY {
                            CURRENCY
                        } else if neg && !is_zero {
                            b'-'
                        } else if c == b'+' {
                            b'+'
                        } else {
                            b' '
                        };
                        end -= 1;
                    } else if dst == 0 || suppress_zero {
                        out[at] = pad;
                        if c == CURRENCY {
                            curr_symbol = CURRENCY;
                        } else {
                            sign_symbol = c;
                            if curr_symbol == 0 {
                                sign_first += 1;
                            }
                        }
                    } else {
                        out[at] = x;
                    }
                    if n > 1 || last_fixed_insertion_char == c {
                        floating_insertion = true;
                    } else if !trailing {
                        if let Some(pos) = last_fixed_insertion_pos {
                            out[pos as usize] = last_fixed_insertion_char;
                        }
                        last_fixed_insertion_pos = Some(dst);
                        last_fixed_insertion_char = c;
                    }
                }
                DEC => {
                    out[at] = DEC;
                    decimal_point = Some(dst);
                }
                b',' => out[at] = if suppress_zero { pad } else { b',' },
                b'V' => {
                    dst -= 1;
                    decimal_point = Some(dst);
                }
                b'0' | b'/' => out[at] = c,
                b'B' => {
                    if suppress_zero {
                        out[at] = pad;
                    } else {
                        out[at] = b'B';
                        has_b = true;
                    }
                }
                b'C' | b'D' => {
                    end = dst;
                    let text: &[u8; 2] = if !(neg && !is_zero) {
                        b"  "
                    } else if c == b'C' {
                        b"CR"
                    } else {
                        b"DB"
                    };
                    out[at..at + 2].copy_from_slice(text);
                    dst += 1;
                }
                _ => unreachable!("Edited::parse admits no other symbol"),
            }
            n -= 1;
            dst += 1;
        }
    }

    if sign_symbol != 0 {
        if neg && !is_zero {
            sign_symbol = b'-';
        } else if sign_symbol != b'+' {
            sign_symbol = b' ';
        }
    }

    if suppress_zero {
        // All digits are zeros.
        if pad == b' ' {
            out.fill(b' ');
        } else {
            for byte in out.iter_mut().filter(|b| **b != DEC) {
                *byte = pad;
            }
        }
    } else {
        // A zero after the decimal point where a suppressed digit was.
        if let Some(point) = decimal_point {
            for i in (point + 1)..end {
                let byte = &mut out[i as usize];
                if !matches!(byte, b'0'..=b'9' | b',' | b'.' | b'+' | b'-' | b'/' | b'B') {
                    *byte = b'0';
                }
            }
        }
        // The sign or currency symbol at the start.
        if sign_symbol != 0 || curr_symbol != 0 {
            if floating_insertion {
                let mut at = end - 1;
                while at > 0 && out[at as usize] != b' ' {
                    at -= 1;
                }
                out[at as usize] = if sign_symbol != 0 && curr_symbol != 0 {
                    if sign_first > 0 {
                        curr_symbol
                    } else {
                        sign_symbol
                    }
                } else if sign_symbol != 0 {
                    sign_symbol
                } else {
                    curr_symbol
                };
            } else if let Some(pos) = last_fixed_insertion_pos {
                out[pos as usize] = if last_fixed_insertion_char == CURRENCY {
                    curr_symbol
                } else {
                    sign_symbol
                };
            }
        }
        // Leading Bs become the pad, the others spaces.
        if has_b {
            let mut leading = true;
            for byte in &mut out[..end as usize] {
                if *byte == b'B' {
                    *byte = if leading { pad } else { b' ' };
                } else {
                    leading = false;
                }
            }
        }
    }

    if from.signed {
        put_sign(&mut source[last], sign, from.sign_style);
    }
    out
}

/// `MOVE alphanumeric TO numeric`, as libcob 3.2 does it
/// (`cob_move_alphanum_to_display`; for a COMP or COMP-3 target through a
/// signed DISPLAY temporary of 76 digits, 38 of them decimals, as
/// `indirect_move` does). Leading blanks and one `+` or `-` are skipped;
/// digits are counted up to the decimal point and aligned on it, the
/// high-order ones that do not fit dropped; blanks and commas among them
/// are ignored. Any other byte, or a second decimal point, among the digits
/// moved makes the result zero.
pub fn move_alphanumeric(source: &[u8], to: &mut Field) {
    let (pic, scale) = match to.pic.usage {
        Usage::Display => (to.pic, to.pic.scale as usize),
        Usage::Comp | Usage::Comp3 => (
            Pic::new(
                DIVISION_DIGITS as u32,
                DIVISION_DIGITS as u32,
                true,
                Usage::Display,
            ),
            DIVISION_DIGITS as usize,
        ),
    };
    let size = pic.digits() as usize;
    let mut digits = vec![0u8; size];
    let space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let mut s = source
        .iter()
        .position(|&b| !space(b))
        .unwrap_or(source.len());
    let mut negative = false;
    if s < source.len() && matches!(source[s], b'+' | b'-') {
        negative = source[s] == b'-';
        s += 1;
    }
    let count = source[s..]
        .iter()
        .take_while(|&&b| b != b'.')
        .filter(|b| b.is_ascii_digit())
        .count();
    let int_size = size - scale;
    let mut d = 0;
    if count < int_size {
        d = int_size - count;
    } else {
        for _ in int_size..count {
            while !source[s].is_ascii_digit() {
                s += 1;
            }
            s += 1;
        }
    }
    let mut points = 0;
    let mut valid = true;
    while s < source.len() && d < size {
        let b = source[s];
        if b.is_ascii_digit() {
            digits[d] = b - b'0';
            d += 1;
        } else if b == b'.' {
            points += 1;
            if points > 1 {
                valid = false;
                break;
            }
        } else if !(space(b) || b == b',') {
            valid = false;
            break;
        }
        s += 1;
    }
    if !valid {
        digits.iter_mut().for_each(|d| *d = 0);
        negative = false;
    }
    let mut moved = Field::new(pic);
    moved.write(&Field::number(digits.into_iter(), size), negative);
    if pic == to.pic {
        *to = moved;
    } else {
        to.move_from(&moved);
    }
}

/// FUNCTION RANDOM: the sequence the original and the port both draw from,
/// since cobc and z/OS each have one of their own (SplitMix64, of which the
/// high half is scaled down).
#[derive(Clone, Copy, Debug, Default)]
pub struct Random(u64);

impl Random {
    /// A run's, before any seed.
    pub const fn new() -> Self {
        Self(0)
    }

    /// The first number of the sequence `seed` starts, or the next one: in
    /// billionths, from 0 to 999,999,999.
    pub fn next(&mut self, seed: Option<i64>) -> i64 {
        self.0 = seed
            .map_or(self.0, |seed| seed as u64)
            .wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (((z >> 32) * 1_000_000_000) >> 32) as i64
    }
}

/// X3: Kani harnesses on the library itself. Run with
/// `cargo kani -p cobol-decimal -Z function-contracts -Z stubbing`.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// Formatting builds only error messages, which no value under proof
    /// depends on; without this stub Kani explores every Display and Debug
    /// impl reachable through `&dyn` calls.
    fn no_formatting(_: &mut dyn fmt::Write, _: fmt::Arguments<'_>) -> fmt::Result {
        Ok(())
    }

    /// Every `S9(09)V99` value under `-fsign=EBCDIC`, CardDemo's money
    /// picture, read from its zoned bytes and stored back: the same bytes,
    /// except that a negative zero is stored as a positive one (libcob
    /// reads it as zero). The bytes are built here, from IBM's format, not
    /// with the library's own sign encoding.
    #[kani::proof]
    #[kani::stub(std::fmt::write, no_formatting)]
    #[kani::stub_verified(four_digits)]
    #[kani::stub_verified(last_four_digits)]
    #[kani::unwind(13)]
    #[kani::solver(cadical)]
    fn money_fields_store_what_they_read() {
        let pic = Pic::new(9, 2, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        let mut bytes = [0u8; 11];
        let mut zero = true;
        for byte in &mut bytes {
            let digit: u8 = kani::any();
            kani::assume(digit <= 9);
            zero &= digit == 0;
            *byte = b'0' + digit;
        }
        let negative: bool = kani::any();
        let last = bytes[10] - b'0';
        let punched = |negative: bool| match (negative, last) {
            (false, 0) => b'{',
            (false, d) => b'A' + d - 1,
            (true, 0) => b'}',
            (true, d) => b'J' + d - 1,
        };
        let mut want = bytes;
        bytes[10] = punched(negative);
        want[10] = punched(negative && !zero);

        let Ok(field) = Field::from_bytes(pic, &bytes) else {
            panic!("valid zoned bytes do not read")
        };
        let mut stored = Field::new(pic);
        if stored.store(&field.decimal(), Store::TRUNCATE).is_err() {
            panic!("a store without ON SIZE ERROR failed")
        }
        assert!(stored.to_bytes() == want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What cobc stores: a MOVE of each to PIC S9(10)V99, cut, was a cent less.
    #[test]
    fn a_float_is_cut_when_stored_and_rounded_when_moved() {
        let amount = |cents: i64| Decimal::new(cents.into(), 2);
        assert_eq!(amount(78_208).to_f64().to_bits(), 4650090464249789808);
        assert_eq!(amount(736_460).to_f64().to_bits(), 4664819478035011993);
        assert_eq!(amount(153_762).to_f64().to_bits(), 4654477339722755604);
        for cents in (-200_000..200_000).chain([999_999_999_999, -999_999_999_999]) {
            let stored = amount(cents).to_f64();
            assert_eq!(Decimal::from_float(stored, 2), amount(cents));
            if cents.abs() < 1_000_000 {
                let short = f64::from(stored as f32);
                assert_eq!(Decimal::from_float(short, 2), amount(cents));
            }
        }
        for (value, scale, moved) in [(0.125, 2, 13), (-2.5, 0, -3), (0.0, 2, 0), (1e3, -2, 10)] {
            assert_eq!(
                Decimal::from_float(value, scale),
                Decimal::new(moved.into(), scale)
            );
        }
        assert_eq!(Decimal::new(BigInt::from(1), 400).to_f64(), 0.0);
    }

    /// The long division in `last_four_digits` is `/` and `%` by 10^4.
    #[test]
    fn last_four_digits_divides() {
        let mut x: u64 = 3;
        for n in [0, 1, 9_999, 10_000, 655_359_999, u64::MAX - 1, u64::MAX] {
            assert_eq!(last_four_digits(n), (n / 10_000, (n % 10_000) as u16));
        }
        for _ in 0..100_000 {
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            assert_eq!(last_four_digits(x), (x / 10_000, (x % 10_000) as u16));
        }
    }

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn f(int: u32, scale: u32, signed: bool, usage: Usage, value: &str) -> Field {
        Field::with_value(Pic::new(int, scale, signed, usage), value).unwrap()
    }

    #[test]
    fn pictures_parse_as_written() {
        let pic = |t| Pic::parse(t).unwrap();
        assert_eq!(pic("S9(7)V99 COMP-3"), Pic::new(7, 2, true, Usage::Comp3));
        assert_eq!(pic("9999"), Pic::new(4, 0, false, Usage::Display));
        assert_eq!(pic("s9(4) binary"), Pic::new(4, 0, true, Usage::Comp));
        assert_eq!(pic("SV9(3)"), Pic::new(0, 3, true, Usage::Display));
        assert_eq!(
            pic("99V9(2)9 PACKED-DECIMAL"),
            Pic::new(2, 3, false, Usage::Comp3)
        );
        for bad in ["", "X(3)", "S9(4) COMP-5", "9(39)", "9(x)", "S"] {
            assert!(Pic::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn division_truncates_after_38_extra_digits() {
        let third = d("1").div(&d("3")).unwrap();
        let mut x = Field::new(Pic::new(1, 30, false, Usage::Display));
        x.store(&third.mul(&d("3")), Store::TRUNCATE).unwrap();
        assert_eq!(x.display(), format!("0{}", "9".repeat(30)));
    }

    #[test]
    fn rounding_is_half_away_from_zero() {
        let mut g = Field::new(Pic::new(2, 1, true, Usage::Display));
        g.store(&d("-2.25"), Store::ROUNDED).unwrap();
        assert_eq!(g.display(), "023-");
        g.store(&d("-0.05"), Store::ROUNDED).unwrap();
        assert_eq!(g.display(), "001-");
    }

    #[test]
    fn overflow_truncates_or_reports() {
        let mut h = f(2, 1, true, Usage::Display, "-0.1");
        let big = d("1998");
        let guarded = Store {
            on_size_error: true,
            ..Store::TRUNCATE
        };
        assert_eq!(h.store(&big, guarded), Err(SizeError));
        assert_eq!(h.display(), "001-");
        h.store(&big, Store::TRUNCATE).unwrap();
        assert_eq!(h.display(), "980+");
    }

    #[test]
    fn truncation_can_leave_negative_zero() {
        let mut t = Field::new(Pic::new(1, 3, true, Usage::Display));
        t.store(&d("-6330"), Store::ROUNDED).unwrap();
        assert_eq!(t.display(), "0000-");
        let mut p = Field::new(Pic::new(2, 0, true, Usage::Comp3));
        p.move_from(&f(5, 4, true, Usage::Display, "-0.6885"));
        assert_eq!(
            (p.display(), p.to_bytes()),
            ("-00".into(), vec![0x00, 0x0D])
        );
    }

    #[test]
    fn binary_fields_hold_their_full_bytes() {
        let mut x = Field::new(Pic::new(6, 0, true, Usage::Comp));
        x.store(
            &d("99999999"),
            Store {
                on_size_error: true,
                ..Store::TRUNCATE
            },
        )
        .unwrap();
        assert_eq!(x.display(), "+0099999999");
        let mut small = Field::new(Pic::new(4, 0, true, Usage::Comp));
        assert_eq!(
            small.store(
                &d("40000"),
                Store {
                    on_size_error: true,
                    ..Store::TRUNCATE
                }
            ),
            Err(SizeError)
        );
        small.store(&d("40000"), Store::TRUNCATE).unwrap();
        assert_eq!(small.display(), "-25536");
    }

    #[test]
    fn osvs_align_drops_digits_in_nested_expressions() {
        let a0 = f(3, 0, true, Usage::Comp, "6");
        let a1 = f(2, 3, false, Usage::Display, "0.747");
        let a2 = f(1, 0, true, Usage::Comp, "-9");
        let mut u = Field::new(Pic::new(6, 4, false, Usage::Comp));
        let expr = Expr::field(&a0).mul(Expr::field(&a1).mul(Expr::field(&a2)));
        compute(&mut u, &expr, Store::TRUNCATE).unwrap();
        assert_eq!(u.display(), "00000000000000403200");
    }

    #[test]
    fn zero_operand_skips_alignment() {
        // ((-89 - 0.0) + 4814.4): the subtraction returns -89 at scale 0,
        // then the osvs align divides it to -8 at scale -1.
        let a = f(3, 0, true, Usage::Comp3, "-89");
        let b = f(6, 1, false, Usage::Comp3, "0.0");
        let c = f(6, 1, false, Usage::Comp3, "4814.4");
        let mut t = Field::new(Pic::new(9, 2, false, Usage::Comp));
        let expr = Expr::field(&a).sub(Expr::field(&b)).add(Expr::field(&c));
        compute(
            &mut t,
            &expr,
            Store {
                on_size_error: true,
                ..Store::TRUNCATE
            },
        )
        .unwrap();
        assert_eq!(t.display(), "00000000000000473440");
    }

    #[test]
    fn divide_by_zero_leaves_target() {
        let one = f(1, 0, false, Usage::Display, "1");
        let zero = f(1, 0, false, Usage::Display, "0");
        let mut t = f(2, 0, false, Usage::Display, "42");
        let expr = Expr::field(&one).div(Expr::field(&zero));
        assert_eq!(
            compute(
                &mut t,
                &expr,
                Store {
                    on_size_error: true,
                    ..Store::TRUNCATE
                }
            ),
            Err(SizeError)
        );
        assert_eq!(compute(&mut t, &expr, Store::TRUNCATE), Ok(()));
        assert_eq!(t.display(), "42");
    }

    #[test]
    fn storage_forms_match_gnucobol() {
        let a = f(3, 2, true, Usage::Display, "-12.34");
        assert_eq!(
            (a.display(), a.to_bytes()),
            ("01234-".into(), b"0123t".to_vec())
        );
        let p = f(3, 2, true, Usage::Comp3, "1.5");
        assert_eq!(
            (p.display(), p.to_bytes()),
            ("+00150".into(), vec![0x00, 0x15, 0x0C])
        );
        let b = f(4, 0, true, Usage::Comp, "7");
        assert_eq!(
            (b.display(), b.to_bytes()),
            ("+00007".into(), vec![0x00, 0x07])
        );
        let u = f(2, 1, false, Usage::Comp3, "7");
        assert_eq!(
            (u.display(), u.to_bytes()),
            ("070".into(), vec![0x07, 0x0F])
        );
    }

    #[test]
    fn bytes_round_trip() {
        for (pic, value) in [
            (Pic::new(5, 2, true, Usage::Display), "-123.45"),
            (Pic::new(5, 2, true, Usage::Comp3), "-123.45"),
            (Pic::new(6, 0, false, Usage::Comp3), "999999"),
            (Pic::new(9, 0, true, Usage::Comp), "-123456789"),
            (Pic::new(15, 3, false, Usage::Comp), "1.5"),
        ] {
            let field = Field::with_value(pic, value).unwrap();
            assert_eq!(Field::from_bytes(pic, &field.to_bytes()).unwrap(), field);
        }
    }

    #[test]
    fn value_clause_must_fit() {
        let pic = Pic::new(2, 1, false, Usage::Display);
        assert!(Field::with_value(pic, "99.9").is_ok());
        assert!(Field::with_value(pic, "100").is_err());
        assert!(Field::with_value(pic, "1.25").is_err());
        assert!(Field::with_value(pic, "-1").is_err());
    }

    #[test]
    fn decimal_text() {
        assert_eq!(d("-0.05").to_string(), "-0.05");
        assert_eq!(d("12").to_string(), "12");
        assert_eq!(d(".5").to_string(), "0.5");
    }

    #[test]
    fn ebcdic_sign_style_reads_carddemo_amounts() {
        // DALYTRAN-AMT, PIC S9(09)V99, from CardDemo's ASCII data files.
        let pic = Pic::new(9, 2, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        let amount = |bytes: &[u8]| Field::from_bytes(pic, bytes).unwrap();
        assert_eq!(amount(b"0000008351J").to_string(), "-835.11");
        assert_eq!(amount(b"0000003250{").to_string(), "325.00");
        assert_eq!(amount(b"0000004161A").to_string(), "416.11");
        assert_eq!(amount(b"0000009190}").display(), "00000091900-");
        // A plain digit (unsigned zone) is positive and kept as it is.
        assert_eq!(amount(b"00000194000").to_bytes(), b"00000194000");
        // The same bytes are not valid under GnuCOBOL's ASCII style.
        assert!(Field::from_bytes(Pic::new(9, 2, true, Usage::Display), b"0000003250{").is_err());
    }

    #[test]
    fn ebcdic_lone_p_moved_to_binary_is_lost() {
        // libcob reads `P` (0x50, -7) as a leading zero before unpunching it.
        let pic = Pic::new(4, 0, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        let mut target = Field::new(Pic::new(6, 1, false, Usage::Comp));
        target.move_from(&Field::with_value(pic, "-7").unwrap());
        assert_eq!(target.to_string(), "0.0");
        target.move_from(&Field::with_value(pic, "-17").unwrap());
        assert_eq!(target.to_string(), "17.0");
        target.move_from(&Field::with_value(pic, "-8").unwrap());
        assert_eq!(target.to_string(), "8.0");
    }

    #[test]
    fn ebcdic_sign_style_overpunches_every_store() {
        let pic = Pic::new(3, 0, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        let mut n = Field::new(pic);
        assert_eq!(n.to_bytes(), b"00{");
        n.store(&d("-21"), Store::TRUNCATE).unwrap();
        assert_eq!(n.to_bytes(), b"02J");
        n.store(&d("21"), Store::TRUNCATE).unwrap();
        assert_eq!(n.to_bytes(), b"02A");
        // Unsigned fields never carry a sign letter.
        let plain = Pic::new(3, 0, false, Usage::Display).with_sign_style(SignStyle::Ebcdic);
        assert_eq!(Field::with_value(plain, "21").unwrap().to_bytes(), b"021");
    }
}
