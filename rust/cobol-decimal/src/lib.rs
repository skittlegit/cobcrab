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

/// An intermediate arithmetic result: `value × 10^-scale` (a `cob_decimal`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    value: BigInt,
    scale: i64,
}

impl Decimal {
    pub fn new(value: BigInt, scale: i64) -> Self {
        Decimal { value, scale }
    }

    pub fn zero() -> Self {
        Decimal::new(BigInt::zero(), 0)
    }

    pub fn value(&self) -> &BigInt {
        &self.value
    }

    pub fn scale(&self) -> i64 {
        self.scale
    }

    /// `shift_decimal`: multiply by 10^n (n > 0) or truncate-divide (n < 0).
    fn shift(&self, n: i64) -> Decimal {
        if n >= 0 {
            Decimal::new(&self.value * pow10(n), self.scale + n)
        } else {
            Decimal::new(&self.value / pow10(-n), self.scale + n)
        }
    }

    fn aligned(&self, other: &Decimal) -> (BigInt, BigInt, i64) {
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
        Decimal::new(a + b, scale)
    }

    /// `cob_decimal_sub`, including its zero shortcut.
    pub fn sub(&self, other: &Decimal) -> Decimal {
        if self.scale != other.scale && other.value.is_zero() {
            return self.clone();
        }
        let (a, b, scale) = self.aligned(other);
        Decimal::new(a - b, scale)
    }

    /// `cob_decimal_mul`.
    pub fn mul(&self, other: &Decimal) -> Decimal {
        Decimal::new(&self.value * &other.value, self.scale + other.scale)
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
        let dividend = &self.value * pow10(shift);
        Some(Decimal::new(dividend / &other.value, scale + shift))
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
        let divisor = pow10(self.scale - scale);
        let (mut quotient, remainder) = self.value.div_rem(&divisor);
        if rounded && remainder.abs() * 2u32 >= divisor {
            if self.value.is_negative() {
                quotient -= 1;
            } else {
                quotient += 1;
            }
        }
        Decimal::new(quotient, scale)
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
        let digits = format!("{whole}{fraction}");
        let mut value =
            BigInt::from_str(if digits.is_empty() { "0" } else { &digits }).map_err(|_| bad())?;
        if negative {
            value = -value;
        }
        Ok(Decimal::new(value, fraction.len() as i64))
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scale = self.scale.max(0);
        let normal = self.rescale(scale, false);
        let digits = normal.value.abs().to_string();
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
        field.write(&BigInt::zero(), false);
        field
    }

    /// A field with a `VALUE` clause; the literal must fit the picture.
    pub fn with_value(pic: Pic, literal: &str) -> Result<Self, FieldError> {
        let decimal: Decimal = literal.parse()?;
        let exact = decimal.rescale(pic.scale as i64, false);
        if exact.rescale(decimal.scale, false) != decimal
            || (!pic.signed && decimal.value.is_negative())
            || exact.value.abs() >= pow10(pic.digits() as i64)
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
    pub fn from_bytes(pic: Pic, bytes: &[u8]) -> Result<Self, FieldError> {
        let bad = |why: &str| FieldError::BadBytes(format!("{why}: {bytes:02X?}"));
        if bytes.len() != pic.byte_len() {
            return Err(bad("wrong length"));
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
                        return Err(bad("not a zoned digit"));
                    }
                }
            }
            Usage::Comp3 => {
                let (last, body) = bytes.split_last().ok_or_else(|| bad("empty"))?;
                let digits_ok = body.iter().all(|b| b >> 4 <= 9 && b & 0xF <= 9) && last >> 4 <= 9;
                if !digits_ok || last & 0xF < 0xA {
                    return Err(bad("not packed decimal"));
                }
            }
            Usage::Comp => {}
        }
        Ok(Field {
            pic,
            bytes: bytes.to_vec(),
        })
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
    fn units(&self) -> BigInt {
        match self.pic.usage {
            Usage::Comp => {
                let fill = if self.pic.signed && self.bytes[0] & 0x80 != 0 {
                    0xFF
                } else {
                    0
                };
                let mut wide = [fill; 16];
                wide[16 - self.bytes.len()..].copy_from_slice(&self.bytes);
                BigInt::from(i128::from_be_bytes(wide))
            }
            _ => {
                let (digits, negative) = self.digits_and_sign();
                let magnitude = digits
                    .iter()
                    .fold(BigInt::zero(), |acc, &d| acc * 10u32 + u32::from(d));
                if negative {
                    -magnitude
                } else {
                    magnitude
                }
            }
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
        Decimal::new(self.units(), self.pic.scale as i64)
    }

    /// Encode a magnitude (already within the picture) and sign.
    fn write(&mut self, magnitude: &BigInt, negative: bool) {
        let width = self.pic.digits() as usize;
        let text = format!("{:0>width$}", magnitude.to_string());
        let negative = negative && self.pic.signed;
        self.bytes = match self.pic.usage {
            Usage::Display => {
                let mut bytes = text.into_bytes();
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
                Self::pack(text.bytes().map(|b| b - b'0').collect(), sign)
            }
            Usage::Comp => {
                let value = if negative {
                    -magnitude.clone()
                } else {
                    magnitude.clone()
                };
                let value = value.to_i128().expect("binary fields hold at most 8 bytes");
                let bytes = value.to_be_bytes();
                bytes[bytes.len() - self.pic.byte_len()..].to_vec()
            }
        };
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
                let mut magnitude = units.abs();
                let limit = pow10(self.pic.digits() as i64);
                if magnitude >= limit {
                    if mode.on_size_error {
                        return Err(SizeError);
                    }
                    magnitude %= &limit;
                }
                self.write(&magnitude, units.is_negative());
            }
            Usage::Comp => {
                let mut units = if self.pic.signed { units } else { units.abs() };
                let total_bits = 8 * self.pic.byte_len() as u64;
                let value_bits = total_bits - u64::from(self.pic.signed);
                if !units.is_zero() && units.abs().bits() > value_bits {
                    if mode.on_size_error {
                        return Err(SizeError);
                    }
                    let modulus = BigInt::one() << total_bits;
                    units = units.mod_floor(&modulus);
                    if self.pic.signed && units >= (BigInt::one() << (total_bits - 1)) {
                        units -= modulus;
                    }
                }
                self.write(&units.abs(), units.is_negative());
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
                let aligned = Decimal::new(units.abs(), source.pic.scale as i64)
                    .rescale(self.pic.scale as i64, false)
                    .value;
                let magnitude = aligned % pow10(self.pic.digits() as i64);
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
                let magnitude = digits
                    .iter()
                    .fold(BigInt::zero(), |acc, &d| acc * 10u32 + u32::from(d));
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
            Usage::Comp => format!("{:0>width$}", self.units().abs().to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        text.parse().unwrap()
    }

    fn f(int: u32, scale: u32, signed: bool, usage: Usage, value: &str) -> Field {
        Field::with_value(Pic::new(int, scale, signed, usage), value).unwrap()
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
