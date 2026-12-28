//! CBPAUP0C, CardDemo's the purge of expired authorizations,
//! ported to Rust from `app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl`.
//!
//! Translated from AWS CardDemo (Copyright Amazon.com, Inc. or its
//! affiliates; Apache-2.0, see `LICENSE` and `NOTICE`). This crate is a
//! derivative work under the same licence.
//!
//! Scaffolded by `cobcrab.scaffold`: `src/generated/` holds the records,
//! storage and files (regenerated, never edited), and `tests/goldens.rs`
//! replays what the GnuCOBOL build of the original did. Each paragraph is
//! a method below with its COBOL source.
//!
//! The program walks CardDemo's IMS database of card authorizations that wait to
//! be settled, deletes those older than the days its control card says, and the
//! accounts' summaries (PAUTSUM0) with none approved left. Its DL/I runs on
//! `cobol-ims`, a model of IMS.
//!
//! Behaviour a reader would not guess from the COBOL alone:
//!
//! - it never deletes a summary. The GNP that finds no more authorizations is
//!   between the read of the summary and its DLET, so IMS rejects the DLET
//!   (DJ), and that ends the program: abend U1041, which backs out all it
//!   deleted since the last checkpoint;
//! - it takes the deleted authorizations off the summary's counts and amounts
//!   in its own storage, and never writes them back;
//! - a checkpoint loses the place in the database, so the next GN reads
//!   the first account again, and the run never ends;
//! - it compares its counters, eight digits, with the card's five characters as
//!   text. `00001` is not one: it takes 1,000 accounts to be more than that, and
//!   `5`, what it puts for a blank, is never reached;
//! - days are subtracted as `YYDDD`: from the last day of a year to the
//!   first of the next is 636 days or so, not one.

pub mod generated;

use cobol_ims::{Ims, Ssa};
use cobol_record::cobol_decimal::{Decimal, Field, Store};
use cobol_record::runtime::display;
use cobol_record::runtime::{blank, digits, literal, packed_digits, packed_operand, Sysin};
pub use cobol_record::runtime::{exit_code, Clock, Stop};
use cobol_record::RecordError;
use generated::files;
pub use generated::files::Files;
use generated::storage::Storage;
use std::cmp::Ordering;
use std::io::Write;

/// PAUT-PCB-NUM: the database's number in the PSB, after the I/O PCB.
const PAUT_PCB: usize = 2;
const SUMMARY: &str = "PAUTSUM0";
const DETAIL: &str = "PAUTDTL1";

/// How a run ends before its last statement.
enum End {
    /// GOBACK, in a paragraph that was performed.
    Goback,
    Stop(Stop),
}

impl From<Stop> for End {
    fn from(stop: Stop) -> Self {
        End::Stop(stop)
    }
}

/// An abend IMS ends the program with.
impl From<i32> for End {
    fn from(code: i32) -> Self {
        End::Stop(Stop::Abend(code))
    }
}

/// A numeric item's value, or a stop if its bytes are not a number libcob
/// would read the same way.
fn numeric(value: Result<Field, RecordError>) -> Result<Field, Stop> {
    value.map_err(|e| Stop::InvalidData(e.to_string()))
}

/// `COMPUTE item = value` without ON SIZE ERROR: high-order digits go.
fn compute(item: &mut Field, value: i64) {
    let value = Decimal::new(value.into(), 0);
    item.store(&value, Store::TRUNCATE)
        .expect("without ON SIZE ERROR a store always succeeds");
}

/// `ADD 1 TO item`.
fn one_more(item: Result<Field, RecordError>) -> Result<Field, Stop> {
    let mut item = numeric(item)?;
    let more = whole(&item) + 1;
    compute(&mut item, more);
    Ok(item)
}

/// An integer item of nine digits at most.
fn whole(item: &Field) -> i64 {
    item.decimal().to_string().parse().expect("an integer")
}

/// A counter against an item of the control card: both are text to COBOL, the
/// shorter one filled with spaces.
fn above(counter: &[u8], item: &[u8]) -> Ordering {
    let mut filled = vec![b' '; counter.len()];
    filled[..item.len()].copy_from_slice(item);
    counter.cmp(&filled)
}

/// `item = SPACES OR 0 OR LOW-VALUES`: the 0 is one character and spaces.
fn unset(item: &[u8]) -> bool {
    blank(item) || (item[0] == b'0' && item[1..].iter().all(|&b| b == b' '))
}

/// The program: its output, clock, files, database and storage.
pub struct Program<W: Write> {
    out: W,
    clock: Clock,
    ims: Ims,
    sysin: Sysin,
    s: Storage,
    end_of_authdb: bool,
    more_auths: bool,
    qualified_for_delete: bool,
    return_code: i32,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM, which is the region controller's.
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            clock,
            ims: files::ims(&files),
            sysin: Sysin::open(files.sysin.as_deref()).expect("SYSIN"),
            s: Storage::new(parm),
            end_of_authdb: false,
            more_auths: false,
            qualified_for_delete: false,
            return_code: 0,
        }
    }

    /// The run, from the PROCEDURE DIVISION (line 132) to GOBACK or an abend:
    /// RETURN-CODE.
    pub fn run(&mut self) -> Result<i32, Stop> {
        let done = self.main_para();
        match done {
            Ok(()) | Err(End::Goback) => Ok(self.return_code),
            Err(End::Stop(stop)) => Err(stop),
        }
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), End> {
        Ok(display(&mut self.out, items)?)
    }

    /// The lines it shows if the card asks for them.
    fn debug(&mut self, what: &[u8], value: &[u8]) -> Result<(), End> {
        if self.s.prm_info.p_debug_flag() == b"Y" {
            self.display(&[what, value])?;
        }
        Ok(())
    }

    /// PA-ACCT-ID as DISPLAY shows it, a number or not.
    fn account(&self) -> Vec<u8> {
        let id = &self.s.pending_auth_summary.as_bytes()[..6];
        let sign = if id[5] & 0x0F == 0x0D { b'-' } else { b'+' };
        [&[sign], &packed_digits(id)[..]].concat()
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:136-182`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///       *
    ///            PERFORM 1000-INITIALIZE                THRU 1000-EXIT
    ///       *
    ///            PERFORM 2000-FIND-NEXT-AUTH-SUMMARY    THRU 2000-EXIT
    ///
    ///            PERFORM UNTIL ERR-FLG-ON OR END-OF-AUTHDB
    ///
    ///               PERFORM 3000-FIND-NEXT-AUTH-DTL     THRU 3000-EXIT
    ///
    ///               PERFORM UNTIL NO-MORE-AUTHS
    ///                  PERFORM 4000-CHECK-IF-EXPIRED    THRU 4000-EXIT
    ///
    ///                  IF QUALIFIED-FOR-DELETE
    ///                     PERFORM 5000-DELETE-AUTH-DTL  THRU 5000-EXIT
    ///                  END-IF
    ///
    ///                  PERFORM 3000-FIND-NEXT-AUTH-DTL  THRU 3000-EXIT
    ///               END-PERFORM
    ///
    ///               IF PA-APPROVED-AUTH-CNT <= 0 AND PA-APPROVED-AUTH-CNT <= 0
    ///                  PERFORM 6000-DELETE-AUTH-SUMMARY THRU 6000-EXIT
    ///               END-IF
    ///
    ///               IF WS-AUTH-SMRY-PROC-CNT > P-CHKP-FREQ
    ///                  PERFORM 9000-TAKE-CHECKPOINT     THRU 9000-EXIT
    ///
    ///                  MOVE 0                         TO WS-AUTH-SMRY-PROC-CNT
    ///               END-IF
    ///               PERFORM 2000-FIND-NEXT-AUTH-SUMMARY THRU 2000-EXIT
    ///
    ///            END-PERFORM
    ///       *
    ///            PERFORM 9000-TAKE-CHECKPOINT           THRU 9000-EXIT
    ///       *
    ///            DISPLAY ' '
    ///            DISPLAY '*-------------------------------------*'
    ///            DISPLAY '# TOTAL SUMMARY READ  :' WS-NO-SUMRY-READ
    ///            DISPLAY '# SUMMARY REC DELETED :' WS-NO-SUMRY-DELETED
    ///            DISPLAY '# TOTAL DETAILS READ  :' WS-NO-DTL-READ
    ///            DISPLAY '# DETAILS REC DELETED :' WS-NO-DTL-DELETED
    ///            DISPLAY '*-------------------------------------*'
    ///            DISPLAY ' '
    ///       *
    ///            GOBACK.
    ///       *
    ///       *----------------------------------------------------------------*
    /// ```
    fn main_para(&mut self) -> Result<(), End> {
        self.p1000_initialize()?;
        self.p2000_find_next_auth_summary()?;
        while !self.end_of_authdb {
            self.p3000_find_next_auth_dtl()?;
            while self.more_auths {
                self.p4000_check_if_expired()?;
                if self.qualified_for_delete {
                    self.p5000_delete_auth_dtl()?;
                }
                self.p3000_find_next_auth_dtl()?;
            }
            let approved = numeric(self.s.pending_auth_summary.pa_approved_auth_cnt())?;
            if approved.is_zero() || approved.is_negative() {
                self.p6000_delete_auth_summary()?;
            }
            let read = self.s.ws_variables.ws_auth_smry_proc_cnt_stored();
            if above(&read.bytes, self.s.prm_info.p_chkp_freq()) == Ordering::Greater {
                self.p9000_take_checkpoint()?;
                let none = literal(0);
                self.s.ws_variables.set_ws_auth_smry_proc_cnt(&none);
            }
            self.p2000_find_next_auth_summary()?;
        }
        self.p9000_take_checkpoint()?;

        self.display(&[b" "])?;
        self.display(&[b"*-------------------------------------*"])?;
        let ws = &self.s.ws_variables;
        for (what, count) in [
            (&b"# TOTAL SUMMARY READ  :"[..], ws.ws_no_sumry_read()),
            (b"# SUMMARY REC DELETED :", ws.ws_no_sumry_deleted()),
            (b"# TOTAL DETAILS READ  :", ws.ws_no_dtl_read()),
            (b"# DETAILS REC DELETED :", ws.ws_no_dtl_deleted()),
        ] {
            display(&mut self.out, &[what, numeric(count)?.display().as_bytes()])?;
        }
        self.display(&[b"*-------------------------------------*"])?;
        self.display(&[b" "])
    }

    /// `1000-INITIALIZE` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:183-211`).
    ///
    /// ```text
    ///        1000-INITIALIZE.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            ACCEPT CURRENT-DATE     FROM DATE
    ///            ACCEPT CURRENT-YYDDD    FROM DAY
    ///
    ///            ACCEPT PRM-INFO FROM SYSIN
    ///            DISPLAY 'STARTING PROGRAM CBPAUP0C::'
    ///            DISPLAY '*-------------------------------------*'
    ///            DISPLAY 'CBPAUP0C PARM RECEIVED :' PRM-INFO
    ///            DISPLAY 'TODAYS DATE            :' CURRENT-YYDDD
    ///            DISPLAY ' '
    ///
    ///            IF P-EXPIRY-DAYS IS NUMERIC
    ///               MOVE P-EXPIRY-DAYS     TO WS-EXPIRY-DAYS
    ///            ELSE
    ///               MOVE 5                 TO WS-EXPIRY-DAYS
    ///            END-IF
    ///            IF P-CHKP-FREQ = SPACES OR 0 OR LOW-VALUES
    ///               MOVE 5                 TO P-CHKP-FREQ
    ///            END-IF
    ///            IF P-CHKP-DIS-FREQ = SPACES OR 0 OR LOW-VALUES
    ///               MOVE 10                TO P-CHKP-DIS-FREQ
    ///            END-IF
    ///            IF P-DEBUG-FLAG NOT = 'Y'
    ///               MOVE 'N'               TO P-DEBUG-FLAG
    ///            END-IF
    ///            .
    ///       *
    /// ```
    fn p1000_initialize(&mut self) -> Result<(), End> {
        let today = self.clock.day();
        self.s.ws_variables.set_current_yyddd(&digits(&today, 5));
        self.sysin.accept(self.s.prm_info.as_bytes_mut())?;
        self.display(&[b"STARTING PROGRAM CBPAUP0C::"])?;
        self.display(&[b"*-------------------------------------*"])?;
        let card = self.s.prm_info.as_bytes();
        display(&mut self.out, &[b"CBPAUP0C PARM RECEIVED :", card])?;
        self.display(&[b"TODAYS DATE            :", &today])?;
        self.display(&[b" "])?;

        let card = &mut self.s.prm_info;
        let days = &card.as_bytes()[..2];
        let days = match days.iter().all(u8::is_ascii_digit) {
            true => digits(days, 2),
            false => literal(5),
        };
        self.s.ws_variables.set_ws_expiry_days(&days);
        if unset(card.p_chkp_freq()) {
            card.set_p_chkp_freq(b"5");
        }
        if unset(card.p_chkp_dis_freq()) {
            card.set_p_chkp_dis_freq(b"10");
        }
        if card.p_debug_flag() != b"Y" {
            card.set_p_debug_flag(b"N");
        }
        Ok(())
    }

    /// `2000-FIND-NEXT-AUTH-SUMMARY` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:216-242`).
    ///
    /// ```text
    ///        2000-FIND-NEXT-AUTH-SUMMARY.
    ///       *----------------------------------------------------------------*
    ///       *
    ///             IF DEBUG-ON
    ///                DISPLAY 'DEBUG: AUTH SMRY READ : ' WS-NO-SUMRY-READ
    ///             END-IF
    ///
    ///             EXEC DLI GN USING PCB(PAUT-PCB-NUM)
    ///                  SEGMENT (PAUTSUM0)
    ///                  INTO (PENDING-AUTH-SUMMARY)
    ///             END-EXEC
    ///
    ///             EVALUATE DIBSTAT
    ///                WHEN '  '
    ///                     SET NOT-END-OF-AUTHDB TO TRUE
    ///                     ADD 1                 TO WS-NO-SUMRY-READ
    ///                     ADD 1                 TO WS-AUTH-SMRY-PROC-CNT
    ///                     MOVE PA-ACCT-ID       TO WS-CURR-APP-ID
    ///                WHEN 'GB'
    ///                     SET END-OF-AUTHDB     TO TRUE
    ///                WHEN OTHER
    ///                     DISPLAY 'AUTH SUMMARY READ FAILED  :' DIBSTAT
    ///                     DISPLAY 'SUMMARY READ BEFORE ABEND :'
    ///                                                         WS-NO-SUMRY-READ
    ///                     PERFORM 9999-ABEND
    ///             END-EVALUATE
    ///             .
    /// ```
    fn p2000_find_next_auth_summary(&mut self) -> Result<(), End> {
        let read = numeric(self.s.ws_variables.ws_no_sumry_read())?.display();
        self.debug(b"DEBUG: AUTH SMRY READ : ", read.as_bytes())?;
        let into = self.s.pending_auth_summary.as_bytes_mut();
        let status = self
            .ims
            .command("GN", PAUT_PCB, &[Ssa::all(SUMMARY)], into)?;
        match &status {
            b"  " => {
                self.end_of_authdb = false;
                let ws = &mut self.s.ws_variables;
                ws.set_ws_no_sumry_read(&one_more(ws.ws_no_sumry_read())?);
                ws.set_ws_auth_smry_proc_cnt(&one_more(ws.ws_auth_smry_proc_cnt())?);
                let mut account = ws.ws_curr_app_id_stored();
                account.bytes = packed_digits(&self.s.pending_auth_summary.as_bytes()[..6]);
                ws.set_ws_curr_app_id_stored(&account);
            }
            b"GB" => self.end_of_authdb = true,
            _ => {
                self.display(&[b"AUTH SUMMARY READ FAILED  :", &status])?;
                let read = numeric(self.s.ws_variables.ws_no_sumry_read())?.display();
                self.display(&[b"SUMMARY READ BEFORE ABEND :", read.as_bytes()])?;
                self.p9999_abend()?;
            }
        }
        Ok(())
    }

    /// `3000-FIND-NEXT-AUTH-DTL` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:248-272`).
    ///
    /// ```text
    ///        3000-FIND-NEXT-AUTH-DTL.
    ///       *----------------------------------------------------------------*
    ///       *
    ///             IF DEBUG-ON
    ///                DISPLAY 'DEBUG: AUTH DTL READ : ' WS-NO-DTL-READ
    ///             END-IF
    ///
    ///             EXEC DLI GNP USING PCB(PAUT-PCB-NUM)
    ///                  SEGMENT (PAUTDTL1)
    ///                  INTO (PENDING-AUTH-DETAILS)
    ///             END-EXEC
    ///             EVALUATE DIBSTAT
    ///                WHEN '  '
    ///                     SET MORE-AUTHS       TO TRUE
    ///                     ADD 1                TO WS-NO-DTL-READ
    ///                WHEN 'GE'
    ///                WHEN 'GB'
    ///                     SET NO-MORE-AUTHS    TO TRUE
    ///                WHEN OTHER
    ///                     DISPLAY 'AUTH DETAIL READ FAILED  :' DIBSTAT
    ///                     DISPLAY 'SUMMARY AUTH APP ID      :' PA-ACCT-ID
    ///                     DISPLAY 'DETAIL READ BEFORE ABEND :' WS-NO-DTL-READ
    ///                     PERFORM 9999-ABEND
    ///             END-EVALUATE
    ///             .
    /// ```
    fn p3000_find_next_auth_dtl(&mut self) -> Result<(), End> {
        let read = numeric(self.s.ws_variables.ws_no_dtl_read())?.display();
        self.debug(b"DEBUG: AUTH DTL READ : ", read.as_bytes())?;
        let into = self.s.pending_auth_details.as_bytes_mut();
        let status = self
            .ims
            .command("GNP", PAUT_PCB, &[Ssa::all(DETAIL)], into)?;
        match &status {
            b"  " => {
                self.more_auths = true;
                let ws = &mut self.s.ws_variables;
                ws.set_ws_no_dtl_read(&one_more(ws.ws_no_dtl_read())?);
            }
            b"GE" | b"GB" => self.more_auths = false,
            _ => {
                self.display(&[b"AUTH DETAIL READ FAILED  :", &status])?;
                self.display(&[b"SUMMARY AUTH APP ID      :", &self.account()])?;
                self.display(&[b"DETAIL READ BEFORE ABEND :", read.as_bytes()])?;
                self.p9999_abend()?;
            }
        }
        Ok(())
    }

    /// `4000-CHECK-IF-EXPIRED` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:277-298`).
    ///
    /// ```text
    ///        4000-CHECK-IF-EXPIRED.
    ///       *----------------------------------------------------------------*
    ///       *
    ///             COMPUTE WS-AUTH-DATE = 99999 - PA-AUTH-DATE-9C
    ///
    ///             COMPUTE WS-DAY-DIFF = CURRENT-YYDDD - WS-AUTH-DATE
    ///
    ///             IF WS-DAY-DIFF >= WS-EXPIRY-DAYS
    ///                SET QUALIFIED-FOR-DELETE       TO TRUE
    ///
    ///                IF PA-AUTH-RESP-CODE = '00'
    ///                   SUBTRACT 1                  FROM PA-APPROVED-AUTH-CNT
    ///                   SUBTRACT PA-APPROVED-AMT    FROM PA-APPROVED-AUTH-AMT
    ///                ELSE
    ///                   SUBTRACT 1                  FROM PA-DECLINED-AUTH-CNT
    ///                   SUBTRACT PA-TRANSACTION-AMT FROM PA-DECLINED-AUTH-AMT
    ///                END-IF
    ///             ELSE
    ///                SET NOT-QUALIFIED-FOR-DELETE   TO TRUE
    ///             END-IF
    ///
    ///             .
    /// ```
    fn p4000_check_if_expired(&mut self) -> Result<(), End> {
        let ws = &mut self.s.ws_variables;
        let detail = &self.s.pending_auth_details;
        // The date is kept as 99999 less it, so that the last comes first.
        let made = packed_operand(&detail.pa_authorization_key()[..3]);
        let mut date = digits(b"0", 5);
        compute(&mut date, 99_999 - made);
        ws.set_ws_auth_date(&date);
        let mut age = numeric(ws.ws_day_diff())?;
        compute(
            &mut age,
            whole(&numeric(ws.current_yyddd())?) - whole(&date),
        );
        ws.set_ws_day_diff(&age);
        let limit = numeric(ws.ws_expiry_days())?;
        self.qualified_for_delete = age.decimal().compare(&limit.decimal()).is_ge();
        // Of the summary's counts and amounts it changes here, in storage only,
        // the approved ones' count alone is looked at again.
        if self.qualified_for_delete && detail.pa_auth_resp_code() == b"00" {
            let summary = &mut self.s.pending_auth_summary;
            let mut approved = numeric(summary.pa_approved_auth_cnt())?;
            let less = whole(&approved) - 1;
            compute(&mut approved, less);
            summary.set_pa_approved_auth_cnt(&approved);
        }
        Ok(())
    }

    /// `5000-DELETE-AUTH-DTL` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:303-323`).
    ///
    /// ```text
    ///        5000-DELETE-AUTH-DTL.
    ///       *----------------------------------------------------------------*
    ///       *
    ///             IF DEBUG-ON
    ///                DISPLAY 'DEBUG: AUTH DTL DLET : ' PA-ACCT-ID
    ///             END-IF
    ///
    ///             EXEC DLI DLET USING PCB(PAUT-PCB-NUM)
    ///                  SEGMENT (PAUTDTL1)
    ///                  FROM (PENDING-AUTH-DETAILS)
    ///             END-EXEC
    ///
    ///             IF DIBSTAT = SPACES
    ///                ADD 1                     TO WS-NO-DTL-DELETED
    ///             ELSE
    ///                DISPLAY 'AUTH DETAIL DELETE FAILED :' DIBSTAT
    ///                DISPLAY 'AUTH APP ID               :' PA-ACCT-ID
    ///                PERFORM 9999-ABEND
    ///             END-IF
    ///
    ///             .
    /// ```
    fn p5000_delete_auth_dtl(&mut self) -> Result<(), End> {
        self.debug(b"DEBUG: AUTH DTL DLET : ", &self.account())?;
        let from = self.s.pending_auth_details.as_bytes_mut();
        let status = self
            .ims
            .command("DLET", PAUT_PCB, &[Ssa::all(DETAIL)], from)?;
        if &status == b"  " {
            let ws = &mut self.s.ws_variables;
            ws.set_ws_no_dtl_deleted(&one_more(ws.ws_no_dtl_deleted())?);
        } else {
            self.display(&[b"AUTH DETAIL DELETE FAILED :", &status])?;
            self.display(&[b"AUTH APP ID               :", &self.account()])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `6000-DELETE-AUTH-SUMMARY` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:328-347`).
    ///
    /// ```text
    ///        6000-DELETE-AUTH-SUMMARY.
    ///       *----------------------------------------------------------------*
    ///       *
    ///             IF DEBUG-ON
    ///                DISPLAY 'DEBUG: AUTH SMRY DLET : ' PA-ACCT-ID
    ///             END-IF
    ///
    ///             EXEC DLI DLET USING PCB(PAUT-PCB-NUM)
    ///                  SEGMENT (PAUTSUM0)
    ///                  FROM (PENDING-AUTH-SUMMARY)
    ///             END-EXEC
    ///
    ///             IF DIBSTAT = SPACES
    ///                ADD 1                     TO WS-NO-SUMRY-DELETED
    ///             ELSE
    ///                DISPLAY 'AUTH SUMMARY DELETE FAILED :' DIBSTAT
    ///                DISPLAY 'AUTH APP ID                :' PA-ACCT-ID
    ///                PERFORM 9999-ABEND
    ///             END-IF
    ///             .
    /// ```
    fn p6000_delete_auth_summary(&mut self) -> Result<(), End> {
        self.debug(b"DEBUG: AUTH SMRY DLET : ", &self.account())?;
        let from = self.s.pending_auth_summary.as_bytes_mut();
        let status = self
            .ims
            .command("DLET", PAUT_PCB, &[Ssa::all(SUMMARY)], from)?;
        if &status == b"  " {
            let ws = &mut self.s.ws_variables;
            ws.set_ws_no_sumry_deleted(&one_more(ws.ws_no_sumry_deleted())?);
        } else {
            self.display(&[b"AUTH SUMMARY DELETE FAILED :", &status])?;
            self.display(&[b"AUTH APP ID                :", &self.account()])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `9000-TAKE-CHECKPOINT` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:352-372`).
    ///
    /// ```text
    ///        9000-TAKE-CHECKPOINT.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            EXEC DLI CHKP ID(WK-CHKPT-ID)
    ///            END-EXEC
    ///       *
    ///            IF DIBSTAT = SPACES
    ///               ADD 1                      TO WS-NO-CHKP
    ///               IF WS-NO-CHKP >= P-CHKP-DIS-FREQ
    ///                  MOVE 0                  TO WS-NO-CHKP
    ///                  DISPLAY 'CHKP SUCCESS: AUTH COUNT - ' WS-NO-SUMRY-READ
    ///                       ', APP ID - ' WS-CURR-APP-ID
    ///               END-IF
    ///            ELSE
    ///               DISPLAY 'CHKP FAILED: DIBSTAT - ' DIBSTAT
    ///                       ', REC COUNT - ' WS-NO-SUMRY-READ
    ///                       ', APP ID - ' WS-CURR-APP-ID
    ///               PERFORM 9999-ABEND
    ///            END-IF
    ///       *
    ///             .
    /// ```
    fn p9000_take_checkpoint(&mut self) -> Result<(), End> {
        let status = self.ims.command("CHKP", 0, &[], &mut [])?;
        let ws = &mut self.s.ws_variables;
        let read = numeric(ws.ws_no_sumry_read())?.display();
        // Never set, it is low-values, which DISPLAY shows as zeros.
        let mut account = ws.ws_curr_app_id_stored().bytes;
        account
            .iter_mut()
            .filter(|b| **b == 0)
            .for_each(|b| *b = b'0');
        if &status == b"  " {
            ws.set_ws_no_chkp(&one_more(ws.ws_no_chkp())?);
            let taken = ws.ws_no_chkp_stored();
            if above(&taken.bytes, self.s.prm_info.p_chkp_dis_freq()).is_ge() {
                ws.set_ws_no_chkp(&literal(0));
                self.display(&[
                    b"CHKP SUCCESS: AUTH COUNT - ",
                    read.as_bytes(),
                    b", APP ID - ",
                    &account,
                ])?;
            }
        } else {
            self.display(&[
                b"CHKP FAILED: DIBSTAT - ",
                &status,
                b", REC COUNT - ",
                read.as_bytes(),
                b", APP ID - ",
                &account,
            ])?;
            self.p9999_abend()?;
        }
        Ok(())
    }

    /// `9999-ABEND` (`app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:377-384`).
    ///
    /// ```text
    ///        9999-ABEND.
    ///       *----------------------------------------------------------------*
    ///       *
    ///            DISPLAY 'CBPAUP0C ABENDING ...'
    ///
    ///            MOVE 16 TO RETURN-CODE
    ///            GOBACK.
    ///       *
    /// ```
    fn p9999_abend(&mut self) -> Result<(), End> {
        self.display(&[b"CBPAUP0C ABENDING ..."])?;
        self.return_code = 16;
        Err(End::Goback)
    }
}
