//! X8: a model of the Language Environment service CEEDAYS, which turns a
//! date into its Lilian day (15 October 1582 is day 1).
//!
//! Written from IBM's description of the service, its feedback codes and its
//! picture strings (COBOL for Linux on x86 1.2, Programming Guide, "CEEDAYS:
//! convert date to Lilian format" and "Picture character terms and strings").
//! Nothing has checked it against z/OS. What IBM says, and the model does:
//!
//! - parsing begins at the first nonblank character; a picture that begins
//!   with blanks skips exactly that many positions instead;
//! - characters after the date are ignored;
//! - a delimiter in the picture is a placeholder: whatever the date has there
//!   is skipped. Before one, a number's leading zeros can be left out
//!   (`1988-5-16` for `YYYY-MM-DD`);
//! - ZM and ZD are read as MM and DD;
//! - 15 October 1582 to 31 December 9999, else message 2513;
//! - on an error the Lilian day is 0.
//!
//! What IBM does not say, and the model decides:
//!
//! - a date that ends before the picture's last term, a blank date among
//!   them, or one shorter than 5 characters, is 2507 (insufficient data);
//! - a month or day that the calendar does not have is 2508, before the
//!   range is looked at (`1500-13-01` is 2508, `1500-12-01` is 2513). 2517
//!   is CEEISEC's, by its text;
//! - anything but a digit in a number, a blank too, is 2520, and so is a
//!   letter where a number with its zeros left out ends (`20A2-07-19`).
//!
//! Pictures with other terms (two-digit years, day of the year, month names,
//! eras, times) are not in the model: it stops the run, as it does for an
//! EXEC CICS it does not have. No program of CardDemo passes one.

/// What CEELOCT gives: the Lilian day, the seconds since 14 October 1582 at
/// midnight, the time as `YYYYMMDDHHMISS999`, and the feedback code, always
/// CEE000's. (IBM's z/OS Language Environment Programming Reference; a
/// session's time has no thousandths.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub lilian: [u8; 4],
    pub seconds: f64,
    pub gregorian: [u8; 17],
    pub feedback: [u8; 12],
}

/// CEELOCT at a time: year, month, day, hour, minute, second.
pub fn ceeloct(now: (u32, u32, u32, u32, u32, u32)) -> Local {
    let (y, mo, d, h, mi, s) = now;
    let days = crate::session::days_from_civil;
    let lilian = days(y.into(), mo.into(), d.into()) - days(1582, 10, 14);
    let seconds = lilian * 86_400 + i64::from(h * 3600 + mi * 60 + s);
    let text = format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}000");
    Local {
        lilian: (lilian as i32).to_be_bytes(),
        seconds: seconds as f64,
        gregorian: text.as_bytes().try_into().expect("17 characters"),
        feedback: Feedback::Ok.token(),
    }
}

/// A feedback code, by its message number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feedback {
    /// CEE000.
    Ok,
    /// CEE2EB: insufficient data.
    Insufficient,
    /// CEE2EC: the date value is invalid.
    BadDate,
    /// CEE2EH: not within the supported range.
    Range,
    /// CEE2EM: an invalid picture string.
    BadPicture,
    /// CEE2EO: nonnumeric data in a number, or no match for the picture.
    NonNumeric,
}

impl Feedback {
    pub fn message(self) -> u16 {
        match self {
            Feedback::Ok => 0,
            Feedback::Insufficient => 2507,
            Feedback::BadDate => 2508,
            Feedback::Range => 2513,
            Feedback::BadPicture => 2518,
            Feedback::NonNumeric => 2520,
        }
    }

    /// The 12-byte token: severity 3, the message number, X'59' (case 1,
    /// severity 3, control 1), `CEE` in EBCDIC, no instance data. Zeros for
    /// CEE000.
    pub fn token(self) -> [u8; 12] {
        let mut out = [0; 12];
        if self != Feedback::Ok {
            out[1] = 3;
            out[2..4].copy_from_slice(&self.message().to_be_bytes());
            out[4..8].copy_from_slice(&[0x59, 0xC3, 0xC5, 0xC5]);
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Term {
    Year,
    Month,
    Day,
    /// Any other character: a placeholder.
    Delimiter,
}

fn terms(picture: &[u8]) -> Vec<Term> {
    let mut out = Vec::new();
    let mut rest = picture;
    while let Some(&first) = rest.first() {
        let run = rest.iter().take_while(|&&c| c == first).count();
        let (term, len) = match (first, run) {
            (b'Y', 4) => (Term::Year, 4),
            (b'M', 2) => (Term::Month, 2),
            (b'D', 2) => (Term::Day, 2),
            (b'Z', 1) if rest.starts_with(b"ZM") && !rest.starts_with(b"ZMM") => (Term::Month, 2),
            (b'Z', 1) if rest.starts_with(b"ZD") && !rest.starts_with(b"ZDD") => (Term::Day, 2),
            _ if first.is_ascii_alphanumeric() || first == b'<' => panic!(
                "CEEDAYS picture {:?} has a term that is not in the model",
                String::from_utf8_lossy(picture)
            ),
            _ => (Term::Delimiter, 1),
        };
        out.push(term);
        rest = &rest[len..];
    }
    out
}

/// The number at the start of `date`, at most `width` digits, and what
/// follows it. Fewer digits will do if `short`: in a picture with
/// delimiters, before one or at the end.
fn number(date: &[u8], width: usize, short: bool) -> Result<(u32, &[u8]), Feedback> {
    if date.is_empty() {
        return Err(Feedback::Insufficient);
    }
    let digits = date
        .iter()
        .take(width)
        .take_while(|c| c.is_ascii_digit())
        .count();
    let cut = digits < width && digits < date.len();
    if digits == 0 || cut && !(short && !date[digits].is_ascii_alphanumeric()) {
        return Err(Feedback::NonNumeric);
    }
    if digits < width && digits == date.len() && !short {
        return Err(Feedback::Insufficient);
    }
    let value = date[..digits]
        .iter()
        .fold(0, |n, d| n * 10 + u32::from(d - b'0'));
    Ok((value, &date[digits..]))
}

fn days_in(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The Lilian day of `date`, read by `picture`.
pub fn ceedays(date: &[u8], picture: &[u8]) -> Result<i32, Feedback> {
    let blanks = |s: &[u8]| s.iter().take_while(|&&c| c == b' ').count();
    let picture = picture.trim_ascii_end();
    if date.len() < 5 {
        return Err(Feedback::Insufficient);
    }
    let lead = blanks(picture);
    let terms = terms(&picture[lead..]);
    let has = |t| terms.iter().filter(|&&x| x == t).count() == 1;
    if !(has(Term::Year) && has(Term::Month) && has(Term::Day)) {
        return Err(Feedback::BadPicture);
    }
    let mut rest = if lead > 0 {
        &date[lead.min(date.len())..]
    } else {
        &date[blanks(date)..]
    };
    let delimited = terms.contains(&Term::Delimiter);
    let (mut year, mut month, mut day) = (0, 0, 0);
    for (n, term) in terms.iter().enumerate() {
        let next = terms.get(n + 1);
        let short = delimited && next.is_none_or(|t| *t == Term::Delimiter);
        let (into, width) = match term {
            Term::Year => (&mut year, 4),
            Term::Month => (&mut month, 2),
            Term::Day => (&mut day, 2),
            Term::Delimiter => {
                rest = rest.get(1..).unwrap_or(&[]);
                continue;
            }
        };
        (*into, rest) = number(rest, width, short)?;
    }
    if !(1..=12).contains(&month) || day < 1 || day > days_in(year, month) {
        return Err(Feedback::BadDate);
    }
    if (year, month, day) < (1582, 10, 15) {
        return Err(Feedback::Range);
    }
    let lilian = crate::session::days_from_civil(year.into(), month.into(), day.into())
        - crate::session::days_from_civil(1582, 10, 14);
    Ok(lilian as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time() {
        let now = ceeloct((1988, 5, 16, 1, 2, 3));
        assert_eq!(now.lilian, 148_138_i32.to_be_bytes());
        assert_eq!(now.seconds, 148_138.0 * 86_400.0 + 3723.0);
        assert_eq!(&now.gregorian, b"19880516010203000");
        assert_eq!(now.feedback, [0; 12]);
    }

    #[test]
    fn ibm_s_own_examples() {
        // 16 May 1988 is 148138, 2 June 1988 is 148155.
        assert_eq!(ceedays(b"19880516", b"YYYYMMDD"), Ok(148_138));
        assert_eq!(ceedays(b"1988-05-16", b"YYYY-MM-DD"), Ok(148_138));
        assert_eq!(ceedays(b"1988-5-16", b"YYYY-MM-DD"), Ok(148_138));
        assert_eq!(ceedays(b"6/2/1988", b"MM/DD/YYYY"), Ok(148_155));
        assert_eq!(ceedays(b"6/2/1988", b"ZM/ZD/YYYY"), Ok(148_155));
    }

    #[test]
    fn the_range_and_the_calendar() {
        let day = |d: &[u8]| ceedays(d, b"YYYY-MM-DD");
        assert_eq!(day(b"1582-10-15"), Ok(1));
        assert_eq!(day(b"1582-10-14"), Err(Feedback::Range));
        assert_eq!(day(b"0000-01-01"), Err(Feedback::Range));
        assert_eq!(day(b"9999-12-31"), Ok(3_074_324));
        assert_eq!(day(b"2000-02-29").map(|d| d > 0), Ok(true));
        assert_eq!(day(b"1900-02-29"), Err(Feedback::BadDate));
        assert_eq!(day(b"2022-13-01"), Err(Feedback::BadDate));
        assert_eq!(day(b"2022-00-01"), Err(Feedback::BadDate));
        assert_eq!(day(b"2022-04-31"), Err(Feedback::BadDate));
        assert_eq!(day(b"1500-13-01"), Err(Feedback::BadDate));
    }

    #[test]
    fn what_does_not_match_the_picture() {
        let day = |d: &[u8]| ceedays(d, b"YYYY-MM-DD");
        assert_eq!(day(b"          "), Err(Feedback::Insufficient));
        assert_eq!(day(b"2022-07"), Err(Feedback::Insufficient));
        assert_eq!(day(b"2022"), Err(Feedback::Insufficient));
        assert_eq!(day(b"20A2-07-19"), Err(Feedback::NonNumeric));
        assert_eq!(day(b"2022-  -19"), Err(Feedback::NonNumeric));
        assert_eq!(day(b"\0\0\0\0\0\0\0\0\0\0"), Err(Feedback::NonNumeric));
        assert_eq!(
            ceedays(b"2022071", b"YYYYMMDD"),
            Err(Feedback::Insufficient)
        );
        assert_eq!(
            ceedays(b"2022-07-19", b"YYYY-DD"),
            Err(Feedback::BadPicture)
        );
        assert_eq!(
            ceedays(b"2022-07-19", b"          "),
            Err(Feedback::BadPicture)
        );
        // What follows the date is ignored, and so are the blanks of an
        // eight-character picture in a ten-character item.
        assert_eq!(ceedays(b"19880516\0\x02", b"YYYYMMDD  "), Ok(148_138));
        assert_eq!(ceedays(b"  19880516", b"YYYYMMDD"), Ok(148_138));
        // A picture that begins with blanks skips that many positions.
        assert_eq!(ceedays(b"XX19880516", b"  YYYYMMDD"), Ok(148_138));
        assert_eq!(ceedays(b"  19880516", b"  YYYYMMDD"), Ok(148_138));
    }

    #[test]
    fn tokens_are_the_ones_programs_test() {
        assert_eq!(Feedback::Ok.token(), [0; 12]);
        let bad = [0, 3, 0x09, 0xCC, 0x59, 0xC3, 0xC5, 0xC5, 0, 0, 0, 0];
        assert_eq!(Feedback::BadDate.token(), bad);
    }

    #[test]
    #[should_panic(expected = "not in the model")]
    fn a_term_it_does_not_have() {
        let _ = ceedays(b"88154", b"YYDDD");
    }
}
