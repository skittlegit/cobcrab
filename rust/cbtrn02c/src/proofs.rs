//! X3: a Kani harness stating that the port's credit check equals a
//! reference for every value the pictures hold, where the goldens only
//! sample. It was not run to the end: CBACT04C's harness, through the
//! same `num-bigint` arithmetic, does not finish in 45 minutes
//! (`docs/tasks/X3.md`).
//! `cargo test` runs the same check on samples.
//!
//! The reference is integer arithmetic on cents, written from the COBOL
//! rules; inputs and outputs go through `cobol_record::reference`, not
//! through `cobol-decimal`'s conversions.
//!
//! ```text
//! cargo kani -p cbtrn02c -Z stubbing   # the proof
//! cargo test -p cbtrn02c      # the same check on samples
//! ```

use super::*;
use cobol_record::cobol_decimal::SignStyle;
use cobol_record::reference::{unzoned, zoned};

/// `S9(int)V99` as CardDemo stores it.
fn money(cents: i64, int_digits: u32) -> AcctCurrBal {
    let pic = Pic::new(int_digits, 2, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
    // Plain panics and asserts throughout: a formatted one (`unwrap`,
    // `assert_eq!`) would have Kani explore every Debug impl in the program.
    let Ok(field) = Field::from_bytes(pic, &zoned(cents, int_digits as usize + 2)) else {
        panic!("the value does not read back")
    };
    AcctCurrBal(field)
}

/// Lines 403-414 on one account and transaction, all in cents:
/// ACCT-CURR-CYC-CREDIT, ACCT-CURR-CYC-DEBIT and ACCT-CREDIT-LIMIT are
/// `S9(10)V99`, DALYTRAN-AMT `S9(09)V99`. WS-TEMP-BAL (`S9(09)V99`) gets
/// the exact sum with its high-order digits dropped and its sign kept,
/// and the transaction is over the limit when the limit is below it.
fn check_credit(credit: i64, debit: i64, amount: i64, limit: i64) {
    let mut counters = WsCounters::spaces();
    let Ok(temp) = temp_balance(
        &mut counters,
        &money(credit, 10),
        &money(debit, 10),
        &money(amount, 9),
    ) else {
        panic!("WS-TEMP-BAL does not read back")
    };
    let over = money(limit, 10).compare(&temp).is_lt();

    let want = (credit - debit + amount) % 100_000_000_000;
    assert!(unzoned(&temp.0.to_bytes()) == want);
    assert!(over == (limit < want));
}

/// Every credit, debit, amount and limit the pictures hold.
/// Formatting builds only error messages, which no value under proof
/// depends on; without this stub Kani explores every Display and Debug
/// impl in the program (through `&dyn` calls) and does not finish.
#[cfg(kani)]
fn no_formatting(_: &mut dyn std::fmt::Write, _: std::fmt::Arguments<'_>) -> std::fmt::Result {
    Ok(())
}

#[cfg(kani)]
#[kani::proof]
#[kani::stub(std::fmt::write, no_formatting)]
#[kani::unwind(13)]
fn credit_check_is_the_truncated_sum_against_the_limit() {
    let credit: i64 = kani::any();
    let debit: i64 = kani::any();
    let amount: i64 = kani::any();
    let limit: i64 = kani::any();
    kani::assume(credit.unsigned_abs() < 1_000_000_000_000);
    kani::assume(debit.unsigned_abs() < 1_000_000_000_000);
    kani::assume(amount.unsigned_abs() < 100_000_000_000);
    kani::assume(limit.unsigned_abs() < 1_000_000_000_000);
    check_credit(credit, debit, amount, limit);
}

/// The same check on a grid with every boundary, for `cargo test`.
#[test]
fn credit_check_matches_the_reference_on_samples() {
    let big = 999_999_999_999;
    let edges = [0, 1, -1, 50_000, 99_999_999_999, 100_000_000_000, big, -big];
    for &credit in &edges {
        for &debit in &edges {
            for &amount in &[0, 1, -1, 99_999_999_999, -99_999_999_999] {
                for &limit in &[0, 1, -1, 99_999_999_999, big, -big] {
                    check_credit(credit, debit, amount, limit);
                }
            }
        }
    }
    let mut x: u64 = 7;
    let mut next = |m: i64| {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let v = (x >> 16) as i64 % m;
        if x & 1 == 0 {
            v
        } else {
            -v
        }
    };
    for _ in 0..10_000 {
        let (c, d, a, l) = (
            next(big + 1),
            next(big + 1),
            next(big / 10 + 1),
            next(big + 1),
        );
        check_credit(c, d, a, l);
    }
}
