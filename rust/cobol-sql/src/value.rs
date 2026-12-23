//! SQL types and values, and the bytes a COBOL program holds them in: the
//! declarations DCLGEN gives a table's columns.
//!
//! | SQL | COBOL |
//! | --- | --- |
//! | CHAR(n) | PIC X(n) |
//! | VARCHAR(n) | a halfword length, then PIC X(n) |
//! | SMALLINT, INTEGER | PIC S9(4) COMP, PIC S9(9) COMP |
//! | DECIMAL(p,s) | PIC S9(p-s)V9(s) COMP-3 |
//! | DATE, TIMESTAMP | PIC X(10), PIC X(26) |

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Char(usize),
    Varchar(usize),
    Smallint,
    Integer,
    Decimal(usize, u32),
    Date,
    Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Text(Vec<u8>),
    /// A number, unscaled, and its scale.
    Number(i128, u32),
}

impl Type {
    /// `CHAR 2`, `VARCHAR 50`, `SMALLINT`, `DECIMAL 12 2`, ...
    pub fn parse(words: &[&str]) -> Option<Type> {
        let n = |i: usize| words.get(i).and_then(|w| w.parse::<usize>().ok());
        match words {
            ["CHAR", _] => n(1).map(Type::Char),
            ["VARCHAR", _] => n(1).map(Type::Varchar),
            ["SMALLINT"] => Some(Type::Smallint),
            ["INTEGER"] => Some(Type::Integer),
            ["DECIMAL", _, _] => Some(Type::Decimal(n(1)?, n(2)? as u32)),
            ["DATE"] => Some(Type::Date),
            ["TIMESTAMP"] => Some(Type::Timestamp),
            _ => None,
        }
    }

    /// The bytes it takes in a program.
    pub fn width(self) -> usize {
        match self {
            Type::Char(n) => n,
            Type::Varchar(n) => n + 2,
            Type::Smallint => 2,
            Type::Integer => 4,
            Type::Decimal(p, _) => p / 2 + 1,
            Type::Date => 10,
            Type::Timestamp => 26,
        }
    }

    fn numeric(self) -> Option<(i128, u32)> {
        match self {
            Type::Smallint => Some((32_767, 0)),
            Type::Integer => Some((2_147_483_647, 0)),
            Type::Decimal(p, s) => Some((10i128.pow(p as u32) - 1, s)),
            _ => None,
        }
    }

    /// The value a program's bytes hold; `Err` is the SQLCODE of bytes that
    /// hold none.
    pub fn read(self, bytes: &[u8]) -> Result<Value, i32> {
        Ok(match self {
            Type::Char(_) | Type::Date | Type::Timestamp => Value::Text(bytes.to_vec()),
            Type::Varchar(n) => {
                let length = i16::from_be_bytes([bytes[0], bytes[1]]);
                let length = usize::try_from(length).map_err(|_| -311)?;
                if length > n {
                    return Err(-311);
                }
                Value::Text(bytes[2..2 + length].to_vec())
            }
            Type::Smallint => Value::Number(i16::from_be_bytes([bytes[0], bytes[1]]).into(), 0),
            Type::Integer => {
                let b = [bytes[0], bytes[1], bytes[2], bytes[3]];
                Value::Number(i32::from_be_bytes(b).into(), 0)
            }
            Type::Decimal(_, scale) => {
                let mut value = 0i128;
                let nibbles: Vec<u8> = bytes.iter().flat_map(|b| [b >> 4, b & 15]).collect();
                let (sign, digits) = nibbles.split_last().ok_or(-310)?;
                for &d in digits {
                    if d > 9 {
                        return Err(-310);
                    }
                    value = value * 10 + i128::from(d);
                }
                match sign {
                    0xB | 0xD => Value::Number(-value, scale),
                    0xA | 0xC | 0xE | 0xF => Value::Number(value, scale),
                    _ => return Err(-310),
                }
            }
        })
    }

    /// `value` as this type holds it: padded, scaled. `Err(true)`: cut
    /// short, characters lost; `Err(false)`: a number out of range.
    pub fn fit(self, value: &Value) -> Result<Value, bool> {
        match (self, value) {
            (_, Value::Null) => Ok(Value::Null),
            (Type::Char(n) | Type::Varchar(n), Value::Text(t)) => {
                let mut t = t.clone();
                if t.len() > n && t[n..].iter().any(|&b| b != b' ') {
                    return Err(true);
                }
                if t.len() > n || matches!(self, Type::Char(_)) {
                    t.resize(n, b' ');
                }
                Ok(Value::Text(t))
            }
            (Type::Date | Type::Timestamp, Value::Text(t)) => {
                let mut t = t.clone();
                t.resize(self.width(), b' ');
                Ok(Value::Text(t))
            }
            (_, Value::Number(v, from)) => {
                let (most, scale) = self.numeric().ok_or(true)?;
                let v = if scale >= *from {
                    v * 10i128.pow(scale - from)
                } else {
                    v / 10i128.pow(from - scale)
                };
                if v.abs() > most {
                    return Err(false);
                }
                Ok(Value::Number(v, scale))
            }
            _ => panic!("{value:?} is not a value of {self:?}"),
        }
    }

    /// The bytes of a value that fits. A VARCHAR's bytes past its length
    /// stay as they are: Db2 leaves them undefined.
    pub fn write(self, value: &Value, into: &mut [u8]) {
        match (self, value) {
            (Type::Varchar(_), Value::Text(t)) => {
                into[..2].copy_from_slice(&(t.len() as u16).to_be_bytes());
                into[2..2 + t.len()].copy_from_slice(t);
            }
            (_, Value::Text(t)) => into.copy_from_slice(t),
            (Type::Smallint, Value::Number(v, _)) => {
                into.copy_from_slice(&(*v as i16).to_be_bytes());
            }
            (Type::Integer, Value::Number(v, _)) => {
                into.copy_from_slice(&(*v as i32).to_be_bytes());
            }
            (_, Value::Number(v, _)) => {
                let digits = into.len() * 2 - 1;
                let sign = if *v < 0 { 'D' } else { 'C' };
                let text = format!("{:0digits$}{sign}", v.abs());
                for (i, b) in into.iter_mut().enumerate() {
                    *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("hex digits");
                }
            }
            (_, Value::Null) => panic!("a NULL has no bytes"),
        }
    }
}
