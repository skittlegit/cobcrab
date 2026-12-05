//! CBACT04C, CardDemo's interest calculator, ported to Rust.
//!
//! Translated from AWS CardDemo `app/cbl/CBACT04C.cbl` (Copyright
//! Amazon.com, Inc. or its affiliates; Apache-2.0, see `LICENSE` and
//! `NOTICE`). This crate is a derivative work under the same licence.
//!
//! For every category balance (TCATBALF, read in key order) the program
//! looks up the account (ACCTFILE), its card (XREFFILE, by account number)
//! and the interest rate of the account's disclosure group (DISCGRP, with a
//! fallback to the DEFAULT group). It writes one interest transaction per
//! balance with a non-zero rate (TRANSACT) and, when the account changes,
//! adds the interest to the account's balance and zeroes its cycle totals.
//!
//! The port is faithful: it does what the GnuCOBOL 3.2 build of the
//! original does (`-std=ibm -fsign=EBCDIC`), byte for byte, defects
//! included. `cobol2rust.pilot` checks that against the real program.
//! Each paragraph is a method named after it, with the original's lines.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - WORKING-STORAGE items without VALUE start as LOW-VALUES (`x'00'`)
//!   under `-std=ibm`. The STRINGs into TRAN-ID and TRAN-DESC do not pad,
//!   so the transaction description ends in LOW-VALUES, not spaces.
//! - Arithmetic truncates: no ROUNDED and no ON SIZE ERROR anywhere, so
//!   interest drops its third decimal and an overflowing amount loses its
//!   high-order digits silently.
//! - An account is updated when the next account's first balance is read.
//!   The ELSE branch meant to update the last one (line 219) never runs:
//!   PERFORM UNTIL tests END-OF-FILE before each pass, and the read that
//!   sets it to 'Y' is the last thing in the pass. So the last account in
//!   TCATBALF never gets its interest added or its cycle totals zeroed,
//!   though its interest transactions are written.
//! - File status codes are GnuCOBOL's (see `cobol_record::files`), so a
//!   REWRITE of a missing key reports 21 where IBM VSAM reports 23.

pub mod records;

use cobol_record::cobol_decimal::{compute, Expr, Field, Pic, SignStyle, Store, Usage};
use cobol_record::files::{assigned, Access, IndexedFile, Key, OpenMode, SequentialFile, Status};
use records::cvact01y::AccountRecord;
use records::cvact03y::CardXrefRecord;
use records::cvtra01y::TranCatBalRecord;
use records::cvtra02y::DisGroupRecord;
use records::cvtra05y::TranRecord;
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const fn signed(int_digits: u32, scale: u32) -> Pic {
    Pic::new(int_digits, scale, true, Usage::Display).with_sign_style(SignStyle::Ebcdic)
}

const fn unsigned(int_digits: u32) -> Pic {
    Pic::new(int_digits, 0, false, Usage::Display)
}

/// WS-MONTHLY-INT, WS-TOTAL-INT: `PIC S9(09)V99` (lines 168-169).
const INTEREST: Pic = signed(9, 2);
/// WS-RECORD-COUNT: `PIC 9(09) VALUE 0` (line 172).
const RECORD_COUNT: Pic = unsigned(9);
/// WS-TRANID-SUFFIX: `PIC 9(06) VALUE 0` (line 173).
const TRANID_SUFFIX: Pic = unsigned(6);

/// The abend code 9999-ABEND-PROGRAM passes to CEE3ABD (line 631).
pub const ABEND_CODE: i32 = 999;

/// Why the program stopped before its GOBACK.
#[derive(Debug)]
pub enum Stop {
    /// CEE3ABD was called: the run ends at once with this code.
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

/// The exit code the GnuCOBOL build gives for a stop: 0 after GOBACK, the
/// abend code from the CEE3ABD stub (the shell sees it modulo 256).
pub fn exit_code(result: &Result<(), Stop>) -> i32 {
    match result {
        Ok(()) => 0,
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

    fn now(&self) -> [u8; 21] {
        match self {
            Clock::Fixed(now) => *now,
            Clock::System => {
                let since = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                let secs = since.as_secs();
                let (y, m, d) = civil_from_days((secs / 86_400) as i64);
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
}

/// Days since 1970-01-01 to (year, month, day) in the Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The data sets the JCL assigns (INTCALC.jcl STEP15). An indexed file is
/// its records in key order; TRANSACT is written as fixed 350-byte records.
#[derive(Clone, Debug)]
pub struct Files {
    pub tcatbalf: PathBuf,
    pub xreffile: PathBuf,
    pub discgrp: PathBuf,
    pub acctfile: PathBuf,
    pub transact: PathBuf,
}

impl Files {
    /// Resolved as libcob resolves `ASSIGN TO name` (`DD_name`, ...).
    pub fn assigned() -> Self {
        Files {
            tcatbalf: assigned("TCATBALF"),
            xreffile: assigned("XREFFILE"),
            discgrp: assigned("DISCGRP"),
            acctfile: assigned("ACCTFILE"),
            transact: assigned("TRANSACT"),
        }
    }
}

/// STRING sources DELIMITED BY SIZE INTO target: the sources' bytes one
/// after another from the start of the target. STRING does not pad, so
/// positions after the last byte keep what they held; bytes that do not fit
/// are dropped (no ON OVERFLOW is coded).
fn string_into(target: &mut [u8], sources: &[&[u8]]) {
    let bytes = sources.iter().flat_map(|s| s.iter());
    for (slot, &byte) in target.iter_mut().zip(bytes) {
        *slot = byte;
    }
}

/// `ADD source TO target` without ON SIZE ERROR: the sum is stored with
/// its high-order digits truncated.
fn add(target: &Field, source: &Field) -> Field {
    let mut sum = target.clone();
    sum.store(&target.decimal().add(&source.decimal()), Store::TRUNCATE)
        .expect("without ON SIZE ERROR a store always succeeds");
    sum
}

fn numeric<E: fmt::Display>(value: Result<Field, E>, item: &str) -> Result<Field, Stop> {
    value.map_err(|e| Stop::InvalidData(format!("{item}: {e}")))
}

/// The program: its files, FILE SECTION record areas and WORKING-STORAGE.
pub struct Cbact04c<W: Write> {
    out: W,
    clock: Clock,
    /// PARM-DATE of EXTERNAL-PARMS (line 178): the first ten bytes of the
    /// JCL PARM, space-padded.
    parm_date: [u8; 10],

    tcatbal_file: IndexedFile,
    fd_tran_cat_bal_record: [u8; 50],
    xref_file: IndexedFile,
    fd_xreffile_rec: [u8; 50],
    discgrp_file: IndexedFile,
    fd_discgrp_rec: [u8; 50],
    account_file: IndexedFile,
    fd_acctfile_rec: [u8; 300],
    transact_file: SequentialFile,

    tran_cat_bal_record: TranCatBalRecord,
    tcatbalf_status: [u8; 2],
    card_xref_record: CardXrefRecord,
    xreffile_status: [u8; 2],
    dis_group_record: DisGroupRecord,
    discgrp_status: [u8; 2],
    account_record: AccountRecord,
    acctfile_status: [u8; 2],
    tran_record: TranRecord,
    tranfile_status: [u8; 2],
    io_status: [u8; 2],
    io_status_04: [u8; 4],
    appl_result: i32,
    end_of_file: u8,
    db2_format_ts: [u8; 26],
    ws_last_acct_num: [u8; 11],
    /// None while the item still holds its initial LOW-VALUES.
    ws_monthly_int: Option<Field>,
    ws_total_int: Option<Field>,
    ws_first_time: u8,
    ws_record_count: Field,
    ws_tranid_suffix: Field,
}

// FD record areas: the key fields CBACT04C names (lines 62-92).
const FD_ACCT_ID: std::ops::Range<usize> = 0..11;
const FD_XREF_ACCT_ID: std::ops::Range<usize> = 25..36;
const FD_DIS_ACCT_GROUP_ID: std::ops::Range<usize> = 0..10;
const FD_DIS_TRAN_TYPE_CD: std::ops::Range<usize> = 10..12;
const FD_DIS_TRAN_CAT_CD: std::ops::Range<usize> = 12..16;

impl<W: Write> Cbact04c<W> {
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        let mut parm_date = [b' '; 10];
        let n = parm.len().min(10);
        parm_date[..n].copy_from_slice(&parm[..n]);
        let low = |len: usize| vec![0u8; len];
        Cbact04c {
            out,
            clock,
            parm_date,
            // SELECT clauses, lines 28-56.
            tcatbal_file: IndexedFile::new(
                files.tcatbalf,
                50,
                Access::Sequential,
                Key::new(0, 17),
                &[],
            ),
            fd_tran_cat_bal_record: [0; 50],
            xref_file: IndexedFile::new(
                files.xreffile,
                50,
                Access::Random,
                Key::new(0, 16),
                &[Key::new(25, 11)],
            ),
            fd_xreffile_rec: [0; 50],
            discgrp_file: IndexedFile::new(files.discgrp, 50, Access::Random, Key::new(0, 16), &[]),
            fd_discgrp_rec: [0; 50],
            account_file: IndexedFile::new(
                files.acctfile,
                300,
                Access::Random,
                Key::new(0, 11),
                &[],
            ),
            fd_acctfile_rec: [0; 300],
            transact_file: SequentialFile::new(files.transact, 350),

            tran_cat_bal_record: TranCatBalRecord::from_bytes(&low(TranCatBalRecord::LEN))
                .expect("length"),
            tcatbalf_status: [0; 2],
            card_xref_record: CardXrefRecord::from_bytes(&low(CardXrefRecord::LEN))
                .expect("length"),
            xreffile_status: [0; 2],
            dis_group_record: DisGroupRecord::from_bytes(&low(DisGroupRecord::LEN))
                .expect("length"),
            discgrp_status: [0; 2],
            account_record: AccountRecord::from_bytes(&low(AccountRecord::LEN)).expect("length"),
            acctfile_status: [0; 2],
            tran_record: TranRecord::from_bytes(&low(TranRecord::LEN)).expect("length"),
            tranfile_status: [0; 2],
            io_status: [0; 2],
            // IO-STATUS-0401 PIC 9 VALUE 0, IO-STATUS-0403 PIC 999 VALUE 0.
            io_status_04: *b"0000",
            appl_result: 0,
            end_of_file: b'N',
            db2_format_ts: [0; 26],
            ws_last_acct_num: [b' '; 11],
            ws_monthly_int: None,
            ws_total_int: None,
            ws_first_time: b'Y',
            ws_record_count: Field::new(RECORD_COUNT),
            ws_tranid_suffix: Field::new(TRANID_SUFFIX),
        }
    }

    /// Run the program, then close whatever is still open: after GOBACK
    /// nothing is, and after an abend libcob closes the files at STOP RUN.
    pub fn run(&mut self) -> Result<(), Stop> {
        let result = self.procedure_division();
        self.tcatbal_file.close();
        self.xref_file.close();
        self.discgrp_file.close();
        self.account_file.close();
        self.transact_file.close();
        let flushed = self.out.flush();
        match (result, flushed) {
            (Ok(()), Err(e)) => Err(Stop::Io(e)),
            (result, _) => result,
        }
    }

    /// DISPLAY: the items' bytes and a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        for item in items {
            self.out.write_all(item)?;
        }
        self.out.write_all(b"\n")?;
        Ok(())
    }

    /// Lines 180-232.
    fn procedure_division(&mut self) -> Result<(), Stop> {
        self.display(&[b"START OF EXECUTION OF PROGRAM CBACT04C"])?;
        self.p0000_tcatbalf_open()?;
        self.p0100_xreffile_open()?;
        self.p0200_discgrp_open()?;
        self.p0300_acctfile_open()?;
        self.p0400_tranfile_open()?;

        while self.end_of_file != b'Y' {
            if self.end_of_file == b'N' {
                self.p1000_tcatbalf_get_next()?;
                if self.end_of_file == b'N' {
                    self.ws_record_count = add(
                        &self.ws_record_count,
                        &Field::with_value(unsigned(1), "1").expect("fits"),
                    );
                    let record = self.tran_cat_bal_record.as_bytes().to_vec();
                    self.display(&[&record])?;
                    // IF TRANCAT-ACCT-ID NOT= WS-LAST-ACCT-NUM: an unsigned
                    // integer against an alphanumeric item compares as text.
                    let acct_id = self.tran_cat_bal_record.as_bytes()[0..11].to_vec();
                    if acct_id[..] != self.ws_last_acct_num[..] {
                        if self.ws_first_time != b'Y' {
                            self.p1050_update_account()?;
                        } else {
                            self.ws_first_time = b'N';
                        }
                        self.ws_total_int = Some(Field::new(INTEREST));
                        self.ws_last_acct_num.copy_from_slice(&acct_id);
                        // MOVE TRANCAT-ACCT-ID TO FD-ACCT-ID / FD-XREF-ACCT-ID:
                        // the same unsigned picture, so libcob copies the digits.
                        self.fd_acctfile_rec[FD_ACCT_ID].copy_from_slice(&acct_id);
                        self.p1100_get_acct_data()?;
                        self.fd_xreffile_rec[FD_XREF_ACCT_ID].copy_from_slice(&acct_id);
                        self.p1110_get_xref_data()?;
                    }
                    let group = self.account_record.acct_group_id().to_vec();
                    self.fd_discgrp_rec[FD_DIS_ACCT_GROUP_ID].copy_from_slice(&group);
                    let cat = self.tran_cat_bal_record.as_bytes()[13..17].to_vec();
                    self.fd_discgrp_rec[FD_DIS_TRAN_CAT_CD].copy_from_slice(&cat);
                    let type_cd = self.tran_cat_bal_record.trancat_type_cd().to_vec();
                    self.fd_discgrp_rec[FD_DIS_TRAN_TYPE_CD].copy_from_slice(&type_cd);
                    self.p1200_get_interest_rate()?;
                    let rate = numeric(self.dis_group_record.dis_int_rate(), "DIS-INT-RATE")?;
                    if !rate.is_zero() {
                        self.p1300_compute_interest()?;
                        self.p1400_compute_fees();
                    }
                }
            } else {
                // Never taken: the loop ends as soon as END-OF-FILE is 'Y'.
                self.p1050_update_account()?;
            }
        }

        self.p9000_tcatbalf_close()?;
        self.p9100_xreffile_close()?;
        self.p9200_discgrp_close()?;
        self.p9300_acctfile_close()?;
        self.p9400_tranfile_close()?;

        self.display(&[b"END OF EXECUTION OF PROGRAM CBACT04C"])?;
        Ok(())
    }

    /// The pattern every OPEN, READ, WRITE and CLOSE paragraph follows:
    /// APPL-RESULT 0 if the status is acceptable, else 12, and on 12 a
    /// message, the status display and the abend.
    fn check(&mut self, ok: bool, message: &[&[u8]], status: [u8; 2]) -> Result<(), Stop> {
        self.appl_result = if ok { 0 } else { 12 };
        if self.appl_result == 0 {
            return Ok(());
        }
        self.display(message)?;
        self.io_status = status;
        self.p9910_display_io_status()?;
        self.p9999_abend_program()
    }

    /// Lines 234-250.
    fn p0000_tcatbalf_open(&mut self) -> Result<(), Stop> {
        self.appl_result = 8;
        self.tcatbalf_status = self.tcatbal_file.open(OpenMode::Input).0;
        let status = self.tcatbalf_status;
        self.check(
            status == *b"00",
            &[b"ERROR OPENING TRANSACTION CATEGORY BALANCE"],
            status,
        )
    }

    /// Lines 252-268.
    fn p0100_xreffile_open(&mut self) -> Result<(), Stop> {
        self.appl_result = 8;
        self.xreffile_status = self.xref_file.open(OpenMode::Input).0;
        let status = self.xreffile_status;
        self.check(
            status == *b"00",
            &[b"ERROR OPENING CROSS REF FILE", &status],
            status,
        )
    }

    /// Lines 270-286.
    fn p0200_discgrp_open(&mut self) -> Result<(), Stop> {
        self.appl_result = 8;
        self.discgrp_status = self.discgrp_file.open(OpenMode::Input).0;
        let status = self.discgrp_status;
        self.check(
            status == *b"00",
            &[b"ERROR OPENING DALY REJECTS FILE"],
            status,
        )
    }

    /// Lines 289-305.
    fn p0300_acctfile_open(&mut self) -> Result<(), Stop> {
        self.appl_result = 8;
        self.acctfile_status = self.account_file.open(OpenMode::InputOutput).0;
        let status = self.acctfile_status;
        self.check(
            status == *b"00",
            &[b"ERROR OPENING ACCOUNT MASTER FILE"],
            status,
        )
    }

    /// Lines 307-323.
    fn p0400_tranfile_open(&mut self) -> Result<(), Stop> {
        self.appl_result = 8;
        self.tranfile_status = self.transact_file.open(OpenMode::Output).0;
        let status = self.tranfile_status;
        self.check(
            status == *b"00",
            &[b"ERROR OPENING TRANSACTION FILE"],
            status,
        )
    }

    /// Lines 325-348: READ TCATBAL-FILE INTO TRAN-CAT-BAL-RECORD.
    fn p1000_tcatbalf_get_next(&mut self) -> Result<(), Stop> {
        let status = self
            .tcatbal_file
            .read_next(&mut self.fd_tran_cat_bal_record);
        if status.as_bytes()[0] == b'0' {
            self.tran_cat_bal_record
                .set_tran_cat_bal_record(&self.fd_tran_cat_bal_record);
        }
        self.tcatbalf_status = status.0;
        self.appl_result = match &status.0 {
            b"00" => 0,
            b"10" => 16,
            _ => 12,
        };
        match self.appl_result {
            0 => Ok(()),
            16 => {
                self.end_of_file = b'Y';
                Ok(())
            }
            _ => {
                self.display(&[b"ERROR READING TRANSACTION CATEGORY FILE"])?;
                self.io_status = status.0;
                self.p9910_display_io_status()?;
                self.p9999_abend_program()
            }
        }
    }

    /// Lines 350-370.
    fn p1050_update_account(&mut self) -> Result<(), Stop> {
        // ADD WS-TOTAL-INT TO ACCT-CURR-BAL. Only reached once an account
        // has been read, so both items hold numbers.
        let total = self
            .ws_total_int
            .clone()
            .ok_or_else(|| Stop::InvalidData("WS-TOTAL-INT never set".into()))?;
        let balance = numeric(self.account_record.acct_curr_bal(), "ACCT-CURR-BAL")?;
        self.account_record
            .set_acct_curr_bal(&add(&balance, &total));
        self.account_record
            .set_acct_curr_cyc_credit(&Field::new(signed(10, 2)));
        self.account_record
            .set_acct_curr_cyc_debit(&Field::new(signed(10, 2)));

        self.fd_acctfile_rec
            .copy_from_slice(self.account_record.as_bytes());
        let status = self.account_file.rewrite(&self.fd_acctfile_rec);
        self.acctfile_status = status.0;
        self.check(
            status.is_ok(),
            &[b"ERROR RE-WRITING ACCOUNT FILE"],
            status.0,
        )
    }

    /// Lines 372-391: READ ACCOUNT-FILE INTO ACCOUNT-RECORD.
    fn p1100_get_acct_data(&mut self) -> Result<(), Stop> {
        let status = self.account_file.read(&mut self.fd_acctfile_rec);
        self.acctfile_status = status.0;
        if status.is_ok() {
            self.account_record
                .set_account_record(&self.fd_acctfile_rec);
        } else if status == Status::NOT_FOUND {
            let key = self.fd_acctfile_rec[FD_ACCT_ID].to_vec();
            self.display(&[b"ACCOUNT NOT FOUND: ", &key])?;
        }
        self.check(status.is_ok(), &[b"ERROR READING ACCOUNT FILE"], status.0)
    }

    /// Lines 393-413: READ XREF-FILE INTO CARD-XREF-RECORD
    /// KEY IS FD-XREF-ACCT-ID.
    fn p1110_get_xref_data(&mut self) -> Result<(), Stop> {
        let status = self.xref_file.read_by(0, &mut self.fd_xreffile_rec);
        self.xreffile_status = status.0;
        if status.is_ok() {
            self.card_xref_record
                .set_card_xref_record(&self.fd_xreffile_rec);
        } else if status == Status::NOT_FOUND {
            let key = self.fd_xreffile_rec[FD_XREF_ACCT_ID].to_vec();
            self.display(&[b"ACCOUNT NOT FOUND: ", &key])?;
        }
        self.check(status.is_ok(), &[b"ERROR READING XREF FILE"], status.0)
    }

    /// READ DISCGRP-FILE INTO DIS-GROUP-RECORD, by the key in the record
    /// area. On failure the INTO item keeps its previous contents.
    fn read_discgrp(&mut self) -> Status {
        let status = self.discgrp_file.read(&mut self.fd_discgrp_rec);
        if status.is_ok() {
            self.dis_group_record
                .set_dis_group_record(&self.fd_discgrp_rec);
        }
        self.discgrp_status = status.0;
        status
    }

    /// Lines 415-440.
    fn p1200_get_interest_rate(&mut self) -> Result<(), Stop> {
        let status = self.read_discgrp();
        if status == Status::NOT_FOUND {
            self.display(&[b"DISCLOSURE GROUP RECORD MISSING"])?;
            self.display(&[b"TRY WITH DEFAULT GROUP CODE"])?;
        }
        let ok = status.is_ok() || status == Status::NOT_FOUND;
        self.check(ok, &[b"ERROR READING DISCLOSURE GROUP FILE"], status.0)?;
        if self.discgrp_status == *b"23" {
            let mut group = [b' '; 10];
            group[..7].copy_from_slice(b"DEFAULT");
            self.fd_discgrp_rec[FD_DIS_ACCT_GROUP_ID].copy_from_slice(&group);
            self.p1200_a_get_default_int_rate()?;
        }
        Ok(())
    }

    /// Lines 443-460. No INVALID KEY phrase: a missing DEFAULT record sets
    /// status 23 and the check below abends.
    fn p1200_a_get_default_int_rate(&mut self) -> Result<(), Stop> {
        let status = self.read_discgrp();
        self.check(
            status.is_ok(),
            &[b"ERROR READING DEFAULT DISCLOSURE GROUP"],
            status.0,
        )
    }

    /// Lines 462-470: COMPUTE WS-MONTHLY-INT = (TRAN-CAT-BAL * DIS-INT-RATE)
    /// / 1200, truncated; ADD WS-MONTHLY-INT TO WS-TOTAL-INT.
    fn p1300_compute_interest(&mut self) -> Result<(), Stop> {
        let balance = numeric(self.tran_cat_bal_record.tran_cat_bal(), "TRAN-CAT-BAL")?;
        let rate = numeric(self.dis_group_record.dis_int_rate(), "DIS-INT-RATE")?;
        let twelve_hundred = Field::with_value(unsigned(4), "1200").expect("fits");
        let mut monthly = self
            .ws_monthly_int
            .clone()
            .unwrap_or_else(|| Field::new(INTEREST));
        let expr = Expr::field(&balance)
            .mul(Expr::field(&rate))
            .div(Expr::field(&twelve_hundred));
        compute(&mut monthly, &expr, Store::TRUNCATE)
            .expect("without ON SIZE ERROR a store always succeeds");
        let total = self
            .ws_total_int
            .as_ref()
            .ok_or_else(|| Stop::InvalidData("WS-TOTAL-INT never set".into()))?;
        self.ws_total_int = Some(add(total, &monthly));
        self.ws_monthly_int = Some(monthly);
        self.p1300_b_write_tx()
    }

    /// Lines 473-515.
    fn p1300_b_write_tx(&mut self) -> Result<(), Stop> {
        self.ws_tranid_suffix = add(
            &self.ws_tranid_suffix,
            &Field::with_value(unsigned(1), "1").expect("fits"),
        );

        let mut tran_id = self.tran_record.tran_id().to_vec();
        let suffix = self.ws_tranid_suffix.to_bytes();
        string_into(&mut tran_id, &[&self.parm_date, &suffix]);
        self.tran_record.set_tran_id(&tran_id);

        self.tran_record.set_tran_type_cd(b"01");
        // MOVE '05' TO TRAN-CAT-CD: an alphanumeric literal into PIC 9(04).
        self.tran_record
            .set_tran_cat_cd(&Field::with_value(unsigned(2), "05").expect("fits"));
        self.tran_record.set_tran_source(b"System");
        let mut desc = self.tran_record.tran_desc().to_vec();
        let acct_id = self.account_record.as_bytes()[0..11].to_vec();
        string_into(&mut desc, &[b"Int. for a/c ", &acct_id]);
        self.tran_record.set_tran_desc(&desc);
        let monthly = self
            .ws_monthly_int
            .clone()
            .expect("computed before the write");
        self.tran_record.set_tran_amt(&monthly);
        self.tran_record
            .set_tran_merchant_id(&Field::new(unsigned(9)));
        self.tran_record.set_tran_merchant_name(b"");
        self.tran_record.set_tran_merchant_city(b"");
        self.tran_record.set_tran_merchant_zip(b"");
        let card = self.card_xref_record.xref_card_num().to_vec();
        self.tran_record.set_tran_card_num(&card);
        self.z_get_db2_format_timestamp();
        self.tran_record
            .set_tran_orig_ts(&self.db2_format_ts.clone());
        self.tran_record
            .set_tran_proc_ts(&self.db2_format_ts.clone());

        let record = self.tran_record.as_bytes().to_vec();
        let status = self.transact_file.write(&record);
        self.tranfile_status = status.0;
        self.check(
            status.is_ok(),
            &[b"ERROR WRITING TRANSACTION RECORD"],
            status.0,
        )
    }

    /// Lines 518-520: "To be implemented" in the original.
    fn p1400_compute_fees(&mut self) {}

    fn close(&mut self, which: u8) -> Result<(), Stop> {
        self.appl_result = 8;
        let (status, message): (Status, &[u8]) = match which {
            0 => (
                self.tcatbal_file.close(),
                b"ERROR CLOSING TRANSACTION BALANCE FILE",
            ),
            1 => (self.xref_file.close(), b"ERROR CLOSING CROSS REF FILE"),
            2 => (
                self.discgrp_file.close(),
                b"ERROR CLOSING DISCLOSURE GROUP FILE",
            ),
            3 => (self.account_file.close(), b"ERROR CLOSING ACCOUNT FILE"),
            _ => (
                self.transact_file.close(),
                b"ERROR CLOSING TRANSACTION FILE",
            ),
        };
        match which {
            0 => self.tcatbalf_status = status.0,
            1 => self.xreffile_status = status.0,
            2 => self.discgrp_status = status.0,
            3 => self.acctfile_status = status.0,
            _ => self.tranfile_status = status.0,
        }
        self.check(status.is_ok(), &[message], status.0)
    }

    /// Lines 522-538.
    fn p9000_tcatbalf_close(&mut self) -> Result<(), Stop> {
        self.close(0)
    }

    /// Lines 541-557.
    fn p9100_xreffile_close(&mut self) -> Result<(), Stop> {
        self.close(1)
    }

    /// Lines 559-575.
    fn p9200_discgrp_close(&mut self) -> Result<(), Stop> {
        self.close(2)
    }

    /// Lines 577-593.
    fn p9300_acctfile_close(&mut self) -> Result<(), Stop> {
        self.close(3)
    }

    /// Lines 595-611.
    fn p9400_tranfile_close(&mut self) -> Result<(), Stop> {
        self.close(4)
    }

    /// Lines 613-626: CURRENT-DATE as a DB2 timestamp,
    /// `YYYY-MM-DD-HH.MM.SS.hh0000`.
    fn z_get_db2_format_timestamp(&mut self) {
        let now = self.clock.now();
        let ts = &mut self.db2_format_ts;
        ts[0..4].copy_from_slice(&now[0..4]);
        ts[4] = b'-';
        ts[5..7].copy_from_slice(&now[4..6]);
        ts[7] = b'-';
        ts[8..10].copy_from_slice(&now[6..8]);
        ts[10] = b'-';
        ts[11..13].copy_from_slice(&now[8..10]);
        ts[13] = b'.';
        ts[14..16].copy_from_slice(&now[10..12]);
        ts[16] = b'.';
        ts[17..19].copy_from_slice(&now[12..14]);
        ts[19] = b'.';
        // MOVE COB-MIL (X(2)) TO DB2-MIL (9(2)): digits, copied as they are.
        ts[20..22].copy_from_slice(&now[14..16]);
        ts[22..26].copy_from_slice(b"0000");
    }

    /// Lines 628-632: DISPLAY, then CALL 'CEE3ABD' USING ABCODE, TIMING
    /// with ABCODE 999 and TIMING 0, which does not return.
    fn p9999_abend_program(&mut self) -> Result<(), Stop> {
        self.display(&[b"ABENDING PROGRAM"])?;
        Err(Stop::Abend(ABEND_CODE))
    }

    /// Lines 635-648.
    fn p9910_display_io_status(&mut self) -> Result<(), Stop> {
        let numeric = self.io_status.iter().all(u8::is_ascii_digit);
        if !numeric || self.io_status[0] == b'9' {
            self.io_status_04[0] = self.io_status[0];
            // TWO-BYTES-BINARY (PIC 9(4) BINARY) = 0, its right byte = IO-STAT2,
            // then MOVE it TO IO-STATUS-0403 (PIC 999): the low three digits.
            let value = u32::from(self.io_status[1]) % 1000;
            self.io_status_04[1..].copy_from_slice(format!("{value:03}").as_bytes());
        } else {
            self.io_status_04 = *b"0000";
            self.io_status_04[2..].copy_from_slice(&self.io_status);
        }
        let status = self.io_status_04;
        self.display(&[b"FILE STATUS IS: NNNN", &status])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_does_not_pad() {
        let mut target = [0u8; 8];
        string_into(&mut target, &[b"ab", b"cd"]);
        assert_eq!(&target, b"abcd\0\0\0\0");
        string_into(&mut target, &[b"0123456789"]);
        assert_eq!(&target, b"01234567");
    }

    #[test]
    fn clock_from_cob_current_date() {
        let Some(Clock::Fixed(now)) = Clock::parse("2022/07/19 01:02:03.00") else {
            panic!("parses")
        };
        assert_eq!(&now, b"2022071901020300+0000");
        assert_eq!(Clock::parse("2022/07/19"), None);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_192), (2022, 7, 19));
    }

    #[test]
    fn io_status_display() {
        let mut out = Vec::new();
        let mut program = Cbact04c::new(b"", Clock::System, Files::assigned(), &mut out);
        program.io_status = *b"23";
        program.p9910_display_io_status().unwrap();
        program.io_status = *b"9A";
        program.p9910_display_io_status().unwrap();
        assert_eq!(out, b"FILE STATUS IS: NNNN0023\nFILE STATUS IS: NNNN9065\n");
    }
}
