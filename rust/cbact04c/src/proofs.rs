//! X3: Kani harnesses stating that the port's arithmetic equals a
//! reference for every input the pictures hold, where the goldens and
//! scenarios only sample. Kani does not finish them: the arithmetic goes
//! through `num-bigint`, whose loops it cannot get past in 45 minutes
//! (`docs/tasks/X3.md`). `cargo test` runs the same checks on samples.
//!
//! The reference is plain integer arithmetic on the values in their
//! smallest units (cents, hundredths of a percent), written from the
//! COBOL rules, not from `cobol-decimal`. Inputs are built and outputs read
//! through `cobol_record::reference`, so the proof does not trust the
//! library's own conversions either.
//!
//! ```text
//! cargo kani -p cbact04c -Z stubbing   # the proofs
//! cargo test -p cbact04c      # the same checks on samples
//! ```

use super::*;
use cobol_record::reference::{unzoned, zoned};

/// `COMPUTE WS-MONTHLY-INT = ( TRAN-CAT-BAL * DIS-INT-RATE) / 1200`
/// (CBACT04C.cbl:464-465) on one TRAN-CAT-BAL (`S9(09)V99`, in cents) and
/// DIS-INT-RATE (`S9(04)V99`, in hundredths): the exact quotient in
/// cents, truncated toward zero, then truncated to WS-MONTHLY-INT's 11
/// digits with its sign kept.
fn check_monthly_interest(cents: i64, hundredths: i64) {
    // Plain asserts: a formatted one (`unwrap`, `assert_eq!`) would have
    // Kani explore every Debug impl in the program.
    let Ok(balance) = Field::from_bytes(signed(9, 2), &zoned(cents, 11)) else {
        panic!("the balance does not read back")
    };
    let Ok(rate) = Field::from_bytes(signed(4, 2), &zoned(hundredths, 6)) else {
        panic!("the rate does not read back")
    };
    let mut monthly = Field::new(INTEREST);
    monthly_interest(&mut monthly, &balance, &rate);

    let exact = cents as i128 * hundredths as i128 / 120_000;
    let want = (exact % 100_000_000_000) as i64;
    assert!(unzoned(&monthly.to_bytes()) == want);
}

/// Every balance and every rate the pictures hold.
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
fn monthly_interest_is_the_truncated_quotient() {
    let cents: i64 = kani::any();
    let hundredths: i64 = kani::any();
    kani::assume(cents.unsigned_abs() < 100_000_000_000);
    kani::assume(hundredths.unsigned_abs() < 1_000_000);
    check_monthly_interest(cents, hundredths);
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
            check_monthly_interest(cents, hundredths);
        }
    }
    let mut x: u64 = 1;
    for _ in 0..10_000 {
        x = x
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let cents = (x >> 20) as i64 % 100_000_000_000;
        let hundredths = (x >> 4) as i64 % 1_000_000 * if x & 1 == 0 { 1 } else { -1 };
        check_monthly_interest(cents, hundredths);
    }
}
