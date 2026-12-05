//! CBACT04C's interest arithmetic in a loop, without any file I/O, for
//! timing `cobol-decimal` against GnuCOBOL (`cobol2rust.measure`). The
//! COBOL twin is `ARITH` in that module; both print BAL and TOTAL, which
//! must agree before a time counts.
//!
//! ```text
//! PERFORM N TIMES
//!     ADD 0.37 TO BAL
//!     COMPUTE MONTHLY = (BAL * RATE) / 1200
//!     ADD MONTHLY TO TOTAL
//! END-PERFORM
//! ```

use cobol_decimal::{compute, Expr, Field, Pic, SignStyle, Store, Usage};

fn main() {
    let n: u64 = std::env::args()
        .nth(1)
        .and_then(|a| a.trim().parse().ok())
        .expect("usage: interest_loop N");
    let signed =
        |int, scale| Pic::new(int, scale, true, Usage::Display).with_sign_style(SignStyle::Ebcdic);
    let mut bal = Field::with_value(signed(9, 2), "1234.56").unwrap();
    let rate = Field::with_value(signed(4, 2), "15.25").unwrap();
    let mut monthly = Field::new(signed(9, 2));
    let mut total = Field::new(signed(9, 2));
    let step = Field::with_value(Pic::new(0, 2, false, Usage::Display), "0.37").unwrap();
    let divisor = Field::with_value(Pic::new(4, 0, false, Usage::Display), "1200").unwrap();
    // ADD is stored the way the CBACT04C port stores it: the exact sum,
    // truncated to the receiving picture.
    let step = step.decimal();
    for _ in 0..n {
        let sum = bal.decimal().add(&step);
        bal.store(&sum, Store::TRUNCATE).unwrap();
        let interest = Expr::field(&bal)
            .mul(Expr::field(&rate))
            .div(Expr::field(&divisor));
        compute(&mut monthly, &interest, Store::TRUNCATE).unwrap();
        let sum = total.decimal().add(&monthly.decimal());
        total.store(&sum, Store::TRUNCATE).unwrap();
    }
    println!("{}", bal.display());
    println!("{}", total.display());
}
