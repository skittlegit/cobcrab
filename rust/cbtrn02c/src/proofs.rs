//! X3: Kani harnesses stating that the port's credit check equals a
//! reference for every value the pictures hold, where the goldens only
//! sample. `credit_check_up_to_4_digits` is proved (2,667 checks, about
//! 3 minutes and 9.6 GB); `credit_check_every_value` does not finish in 50
//! minutes (`docs/tasks/X3.md`). `cargo test` runs the same check on
//! samples.
//!
//! The reference is integer arithmetic on cents, written from the COBOL
//! rules. Inputs are built from any digits through
//! `cobol_record::reference::overpunch`, and values read with `unzoned`,
//! not with `cobol-decimal`'s conversions.
//!
//! ```text
//! cargo kani -p cbtrn02c -Z function-contracts -Z stubbing   # the proofs
//! cargo test -p cbtrn02c      # the same check on samples
//! ```

use super::*;
use cobol_record::cobol_decimal::SignStyle;
use cobol_record::reference::{unzoned, zoned};

/// `S9(int)V99` as CardDemo stores it. The picture is built from the
/// constant `int`, not from the length of `bytes`, so that Kani sees it as
/// a constant and builds one store path, not one for every picture.
fn money(int: u32, bytes: &[u8]) -> AcctCurrBal {
    let pic = Pic::new(int, 2, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
    // Plain panics and asserts throughout: a formatted one (`unwrap`,
    // `assert_eq!`) would have Kani explore every Debug impl in the program.
    let Ok(field) = Field::from_bytes(pic, bytes) else {
        panic!("the value does not read back")
    };
    AcctCurrBal(field)
}

/// Lines 403-414 on one account and transaction, given as their zoned
/// bytes: ACCT-CURR-CYC-CREDIT, ACCT-CURR-CYC-DEBIT and ACCT-CREDIT-LIMIT
/// are `S9(10)V99`, DALYTRAN-AMT `S9(09)V99`. In cents, WS-TEMP-BAL
/// (`S9(09)V99`) gets the exact sum with its high-order digits dropped and
/// its sign kept, and the transaction is over the limit when the limit is
/// below it.
///
/// "The sum with its high-order digits dropped and its sign kept" is said
/// without a division, which a SAT solver handles worst: the stored value
/// differs from the sum by a whole multiple of 10^11, has at most 11
/// digits (its picture), and is zero or has the sum's sign. Only the sum
/// truncated toward zero meets all three.
fn check_credit(credit: &[u8], debit: &[u8], amount: &[u8], limit: &[u8]) {
    let mut counters = WsCounters::spaces();
    let Ok(temp) = temp_balance(
        &mut counters,
        &money(10, credit),
        &money(10, debit),
        &money(9, amount),
    ) else {
        panic!("WS-TEMP-BAL does not read back")
    };
    let over = money(10, limit).compare(&temp).is_lt();

    let sum = unzoned(credit) - unzoned(debit) + unzoned(amount);
    let got = unzoned(&temp.0.to_bytes());
    // |sum| < 2.1 * 10^12, so the multiple is at most 21 either way.
    let dropped = sum - got;
    assert!((-21..=21).any(|k| dropped == k * 100_000_000_000));
    assert!(got == 0 || (got < 0) == (sum < 0));
    assert!(over == (unzoned(limit) < got));
}

/// Formatting builds only error messages, which no value under proof
/// depends on; without this stub Kani explores every Display and Debug
/// impl in the program (through `&dyn` calls) and does not finish.
#[cfg(kani)]
fn no_formatting(_: &mut dyn std::fmt::Write, _: std::fmt::Arguments<'_>) -> std::fmt::Result {
    Ok(())
}

/// Zoned bytes of `len` digits, any sign, of which the last `free` are any
/// digit and the rest zero.
#[cfg(kani)]
fn any_zoned(len: usize, free: usize) -> Vec<u8> {
    let mut digits = vec![0u8; len];
    for digit in &mut digits[len - free..] {
        *digit = kani::any();
        kani::assume(*digit <= 9);
    }
    cobol_record::reference::overpunch(&digits, kani::any())
}

/// The contracts the proofs below use in place of `four_digits`' and
/// `last_four_digits`' bodies (and `last_four_digits`' proof uses in place
/// of `four_digit_step`'s). `cobol-decimal` proves them too; Kani wants
/// them proved in this crate.
#[cfg(kani)]
#[kani::proof_for_contract(cobol_record::cobol_decimal::four_digits)]
fn four_digits_meets_its_contract() {
    cobol_record::cobol_decimal::four_digits(kani::any());
}

#[cfg(kani)]
#[kani::proof_for_contract(cobol_record::cobol_decimal::four_digit_step)]
#[kani::solver(cadical)]
fn four_digit_step_meets_its_contract() {
    cobol_record::cobol_decimal::four_digit_step(kani::any());
}

#[cfg(kani)]
#[kani::proof_for_contract(cobol_record::cobol_decimal::last_four_digits)]
#[kani::stub_verified(cobol_record::cobol_decimal::four_digit_step)]
#[kani::solver(cadical)]
fn last_four_digits_meets_its_contract() {
    cobol_record::cobol_decimal::last_four_digits(kani::any());
}

/// Every credit, debit, amount and limit of up to `free` digits.
#[cfg(kani)]
fn credit_check_up_to(free: usize) {
    check_credit(
        &any_zoned(12, free),
        &any_zoned(12, free),
        &any_zoned(11, free.min(11)),
        &any_zoned(12, free),
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::stub(std::fmt::write, no_formatting)]
#[kani::stub_verified(cobol_record::cobol_decimal::four_digits)]
#[kani::stub_verified(cobol_record::cobol_decimal::last_four_digits)]
#[kani::unwind(44)]
#[kani::solver(cadical)]
fn credit_check_up_to_4_digits() {
    credit_check_up_to(4);
}

#[cfg(kani)]
#[kani::proof]
#[kani::stub(std::fmt::write, no_formatting)]
#[kani::stub_verified(cobol_record::cobol_decimal::four_digits)]
#[kani::stub_verified(cobol_record::cobol_decimal::last_four_digits)]
#[kani::unwind(44)]
#[kani::solver(cadical)]
fn credit_check_every_value() {
    credit_check_up_to(12);
}

/// [`check_credit`] on values in cents.
#[cfg(test)]
fn check_values(credit: i64, debit: i64, amount: i64, limit: i64) {
    check_credit(
        &zoned(credit, 12),
        &zoned(debit, 12),
        &zoned(amount, 11),
        &zoned(limit, 12),
    );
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
                    check_values(credit, debit, amount, limit);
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
        check_values(c, d, a, l);
    }
}
