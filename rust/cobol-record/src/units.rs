//! Unit classes (X2): one type per class of numeric items that the estate
//! adds, subtracts, compares or moves into one another (`cobcrab.units`).
//!
//! A scaffold's `src/generated/units.rs` declares the classes with
//! [`unit!`](crate::unit) and gives each record item of a class typed
//! accessors (`x_unit`, `set_x_unit`). The operations here take two values
//! of one type, so a port that adds a value of one class to another, or
//! compares across classes, does not compile. What a product or quotient
//! of two classes is, the types do not say: a COMPUTE goes through the
//! fields themselves (`.0`), where a reader sees it.
//!
//! ```
//! use cobol_record::cobol_decimal::{Field, Pic, Store, Usage};
//! use cobol_record::units::Unit;
//!
//! cobol_record::unit! {
//!     /// What the program adds to a balance.
//!     pub struct Balance;
//! }
//! cobol_record::unit! {
//!     /// An account number.
//!     pub struct AccountId;
//! }
//!
//! let pic = Pic::new(10, 2, true, Usage::Display);
//! let mut balance = Balance(Field::with_value(pic, "100.50").unwrap());
//! let amount = Balance(Field::with_value(pic, "-0.75").unwrap());
//! balance.add(&amount, Store::TRUNCATE).unwrap();
//! assert_eq!(balance.0.display(), "000000009975+"); // as DISPLAY shows it
//! let id = AccountId(Field::with_value(Pic::new(11, 0, false, Usage::Display), "42").unwrap());
//! assert!(balance.compare(&amount).is_gt());
//! # let _ = id;
//! ```
//!
//! ```compile_fail
//! # use cobol_record::cobol_decimal::{Field, Pic, Store, Usage};
//! # use cobol_record::units::Unit;
//! # cobol_record::unit! { pub struct Balance; }
//! # cobol_record::unit! { pub struct AccountId; }
//! # let pic = Pic::new(10, 2, true, Usage::Display);
//! let mut balance = Balance(Field::new(pic));
//! let id = AccountId(Field::new(Pic::new(11, 0, false, Usage::Display)));
//! balance.add(&id, Store::TRUNCATE).unwrap(); // a different class
//! ```

use crate::cobol_decimal::{Field, SizeError, Store};
use std::cmp::Ordering;

/// A numeric value of one unit class.
pub trait Unit {
    fn field(&self) -> &Field;
    fn field_mut(&mut self) -> &mut Field;

    /// `ADD source TO self`: the exact sum, stored in this item's picture.
    fn add(&mut self, source: &Self, mode: Store) -> Result<(), SizeError> {
        let sum = self.field().decimal().add(&source.field().decimal());
        self.field_mut().store(&sum, mode)
    }

    /// `SUBTRACT source FROM self`.
    fn subtract(&mut self, source: &Self, mode: Store) -> Result<(), SizeError> {
        let difference = self.field().decimal().sub(&source.field().decimal());
        self.field_mut().store(&difference, mode)
    }

    /// `IF self < other` and the rest: a numeric comparison.
    fn compare(&self, other: &Self) -> Ordering {
        self.field().decimal().compare(&other.field().decimal())
    }
}

/// Declare a unit class: a newtype over [`Field`] that implements
/// [`Unit`].
#[macro_export]
macro_rules! unit {
    ($(#[$meta:meta])* $vis:vis struct $name:ident;) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq)]
        $vis struct $name(pub $crate::cobol_decimal::Field);

        impl $crate::units::Unit for $name {
            fn field(&self) -> &$crate::cobol_decimal::Field {
                &self.0
            }

            fn field_mut(&mut self) -> &mut $crate::cobol_decimal::Field {
                &mut self.0
            }
        }
    };
}
