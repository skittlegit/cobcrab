# cobol2rust

Scaffolds and mechanical gates for moving COBOL batch programs to Rust.

Banks will use AI to translate COBOL whatever anyone builds. The hard part is
knowing whether a translation behaves like the original, down to the last
digit, sign and byte. This project treats GnuCOBOL as the behaviour oracle
and checks Rust ports against it mechanically.

## `cobol-decimal`

A Rust crate for COBOL numeric fields (DISPLAY, COMP-3, COMP) whose MOVE and
COMPUTE match GnuCOBOL 3.2.0 (`-std=ibm`) exactly. It was tested on 44,000
recorded cases: display form, storage bytes and size errors.

```rust
use cobol_decimal::{compute, Expr, Field, Pic, Store, Usage};

let rate = Field::with_value(Pic::new(2, 3, false, Usage::Display), "0.747")?;
let qty = Field::with_value(Pic::new(1, 0, true, Usage::Comp), "-9")?;
let base = Field::with_value(Pic::new(3, 0, true, Usage::Comp), "6")?;
let mut total = Field::new(Pic::new(6, 4, false, Usage::Comp));

// COMPUTE TOTAL = BASE * (RATE * QTY)
let expr = Expr::field(&base).mul(Expr::field(&rate).mul(Expr::field(&qty)));
compute(&mut total, &expr, Store::TRUNCATE).unwrap();
assert_eq!(total.to_string(), "40.3200"); // not 40.3380: see docs/tasks/R1.md
```

A naive exact-decimal implementation disagrees with GnuCOBOL on about 10% of
random COMPUTEs. [docs/tasks/R1.md](docs/tasks/R1.md) lists why.

## Layout and commands

See [CLAUDE.md](CLAUDE.md) for the layout and commands, and
[STATUS.md](STATUS.md) for the plan.

## Licence

MIT. AWS CardDemo (Apache-2.0) is fetched at a pinned commit, never vendored.
