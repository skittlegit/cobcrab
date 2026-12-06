//! X3: a Kani harness stating that the port's arithmetic equals a
//! reference for every input the pictures hold, where the goldens and
//! scenarios only sample. It cannot pass as `cobol-decimal` stands: cobc's
//! division keeps 38 extra digits, so the quotient here reaches 10^55,
//! beyond `i128`, and under Kani everything beyond `i128` is a panic
//! (`docs/tasks/X3.md`). `cargo test` runs the same check on samples.
//!
//! The reference is plain integer arithmetic on the values in their
//! smallest units (cents, hundredths of a percent), written from the
//! COBOL rules, not from `cobol-decimal`. Inputs are built from any digits
//! through `cobol_record::reference::overpunch`, and values read with
//! `unzoned`, so the proof does not trust the library's own conversions.
//!
//! ```text
//! cargo kani -p cbact04c -Z function-contracts -Z stubbing   # the proof
//! cargo test -p cbact04c      # the same check on samples
//! ```

use super::*;
use cobol_record::reference::{unzoned, zoned};

/// `COMPUTE WS-MONTHLY-INT = ( TRAN-CAT-BAL * DIS-INT-RATE) / 1200`
/// (CBACT04C.cbl:464-465) on one TRAN-CAT-BAL (`S9(09)V99`) and
/// DIS-INT-RATE (`S9(04)V99`), given as their zoned bytes. In cents and
/// hundredths: the exact quotient in cents, truncated toward zero, then
/// truncated to WS-MONTHLY-INT's 11 digits with its sign kept.
fn check_monthly_interest(balance: &[u8], rate: &[u8]) {
    // Plain asserts: a formatted one (`unwrap`, `assert_eq!`) would have
    // Kani explore every Debug impl in the program.
    let Ok(balance_field) = Field::from_bytes(signed(9, 2), balance) else {
        panic!("the balance does not read back")
    };
    let Ok(rate_field) = Field::from_bytes(signed(4, 2), rate) else {
        panic!("the rate does not read back")
    };
    let mut monthly = Field::new(INTEREST);
    monthly_interest(&mut monthly, &balance_field, &rate_field);

    let exact = unzoned(balance) as i128 * unzoned(rate) as i128 / 120_000;
    let want = (exact % 100_000_000_000) as i64;
    assert!(unzoned(&monthly.to_bytes()) == want);
}

/// [`check_monthly_interest`] on values in cents and hundredths.
#[cfg(test)]
fn check_values(cents: i64, hundredths: i64) {
    check_monthly_interest(&zoned(cents, 11), &zoned(hundredths, 6));
}

/// Formatting builds only error messages, which no value under proof
/// depends on; without this stub Kani explores every Display and Debug
/// impl in the program (through `&dyn` calls) and does not finish.
#[cfg(kani)]
fn no_formatting(_: &mut dyn std::fmt::Write, _: std::fmt::Arguments<'_>) -> std::fmt::Result {
    Ok(())
}

/// The contract the proof below uses in place of `four_digits`' body.
/// `cobol-decimal` proves it too; Kani wants it proved in this crate.
#[cfg(kani)]
#[kani::proof_for_contract(cobol_record::cobol_decimal::four_digits)]
fn four_digits_meets_its_contract() {
    cobol_record::cobol_decimal::four_digits(kani::any());
}

/// Zoned bytes of `len` digits, any sign, any digits.
#[cfg(kani)]
fn any_zoned(len: usize) -> Vec<u8> {
    let mut digits = vec![0u8; len];
    for digit in &mut digits {
        *digit = kani::any();
        kani::assume(*digit <= 9);
    }
    cobol_record::reference::overpunch(&digits, kani::any())
}

/// Every balance and every rate the pictures hold.
#[cfg(kani)]
#[kani::proof]
#[kani::stub(std::fmt::write, no_formatting)]
#[kani::stub_verified(cobol_record::cobol_decimal::four_digits)]
#[kani::unwind(40)]
fn monthly_interest_is_the_truncated_quotient() {
    check_monthly_interest(&any_zoned(11), &any_zoned(6));
}

/// The same check on a grid that includes every boundary, for `cargo
/// test`: a wrong reference fails here before Kani runs.
#[test]
fn monthly_interest_matches_the_reference_on_samples() {
    let balances = [
        0,
        1,
        -1,
        99,
        119_999,
        120_000,
        99_999_999_999,
        -99_999_999_999,
    ];
    let rates = [0, 1, -1, 1_200, 2_500, 999_999, -999_999];
    for &cents in &balances {
        for &hundredths in &rates {
            check_values(cents, hundredths);
        }
    }
    let mut x: u64 = 1;
    for _ in 0..10_000 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let cents = (x >> 20) as i64 % 100_000_000_000;
        let hundredths = (x >> 4) as i64 % 1_000_000 * if x & 1 == 0 { 1 } else { -1 };
        check_values(cents, hundredths);
    }
}
