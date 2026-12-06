# CBACT03C: translation brief

Port `cbl/CBACT03C.cbl` to Rust in this crate, faithfully: the port must do
what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for
byte, defects included. `tests/goldens.rs` decides that; no reviewer
and no model does.

## Rules

- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each
  method's COBOL source comment; split or add helpers as you need.
- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with
  `python -m cobcrab.scaffold new <estate> CBACT03C --out <here>`
  and `... goldens ...`.
- Numbers go through `cobol_record::cobol_decimal` (`Field`, `compute`,
  `Store`), never floats. MOVE and arithmetic truncate high-order digits
  unless the source says ROUNDED or ON SIZE ERROR.
- A MOVE between numeric DISPLAY items copies bytes, whatever they hold:
  `target.move_x(&mut source.y_stored())` (and put a signed source back
  with `set_y_stored` when the pictures differ). Reading a value
  (`x()`, a `Field`) is for arithmetic and comparisons only.
- Arithmetic and comparisons on numeric items go through their unit
  classes (`src/generated/units.rs`): `x_unit()`, `set_x_unit()` and
  `cobol_record::units::Unit` (`add`, `subtract`, `compare`). A class
  is what the estate's code adds, compares or moves together; mixing
  two does not compile. A product or quotient (COMPUTE with `*`, `/`)
  uses the fields, `.0`.
- INITIALIZE of a record is its `initialize()`; READ into an FD area
  is `file.read(record.as_bytes_mut())`.
- Files go through `cobol_record::files`; status codes are GnuCOBOL's.
- DISPLAY writes through `self.display`; FUNCTION CURRENT-DATE is
  `self.clock.now()`; CALL 'CEE3ABD' is `Err(Stop::Abend(code))`.
- A MOVE of an alphanumeric item to a numeric one is
  `cobol_record::cobol_decimal::move_alphanumeric(bytes, &mut field)`.
- Done when `cargo test`, `cargo clippy --all-targets -- -D warnings`
  and `cargo fmt --check` pass. Never weaken a test to pass it; if the
  port cannot match, say where and why.

## Can the oracle run it

Yes: `tests/goldens.jsonl` holds its recorded runs. `COVERAGE.md` says which paragraphs and statements of the original they run; no golden checks the statements it lists, so translate those with extra care. Passing the goldens is not the end: `cobcrab.gate` also runs the port on scenarios it has never seen and on the estate's own data.

## Hazards

None found.

## Interface

No PARM and no USING.

CALLs: CEE3ABD.

## Files

| SELECT | DD | Organization | Access | Opens | Record | Key | Status | Data in |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| XREFFILE-FILE | XREFFILE | indexed | sequential | INPUT | 50 | FD-XREF-CARD-NUM (0, 16) | XREFFILE-STATUS | CARD-XREF-RECORD |

## Storage

`self.s` in `src/lib.rs`; each record starts as cobc starts it.

| Record | Where | Section | Bytes | Rust |
| --- | --- | --- | --- | --- |
| FD-XREFFILE-REC | cbl/CBACT03C.cbl:38 | FILE | 50 | `s.fd_xreffile_rec` |
| CARD-XREF-RECORD | cpy/CVACT03Y.cpy:4 | WORKING-STORAGE | 50 | `s.card_xref_record` |
| XREFFILE-STATUS | cbl/CBACT03C.cbl:46 | WORKING-STORAGE | 2 | `s.xreffile_status` |
| IO-STATUS | cbl/CBACT03C.cbl:50 | WORKING-STORAGE | 2 | `s.io_status` |
| TWO-BYTES-BINARY | cbl/CBACT03C.cbl:53 | WORKING-STORAGE | 2 | `s.two_bytes_binary` |
| TWO-BYTES-ALPHA | cbl/CBACT03C.cbl:54 | WORKING-STORAGE | 2 | `s.two_bytes_alpha()`, a view of `two_bytes_binary` |
| IO-STATUS-04 | cbl/CBACT03C.cbl:57 | WORKING-STORAGE | 4 | `s.io_status_04` |
| APPL-RESULT | cbl/CBACT03C.cbl:61 | WORKING-STORAGE | 4 | `s.appl_result` |
| END-OF-FILE | cbl/CBACT03C.cbl:65 | WORKING-STORAGE | 1 | `s.end_of_file` |
| ABCODE | cbl/CBACT03C.cbl:66 | WORKING-STORAGE | 4 | `s.abcode` |
| TIMING | cbl/CBACT03C.cbl:67 | WORKING-STORAGE | 4 | `s.timing` |

## Paragraphs

| Paragraph | Lines | Method |
| --- | --- | --- |
| (start) | cbl/CBACT03C.cbl:71-91 | `start` |
| 1000-XREFFILE-GET-NEXT | cbl/CBACT03C.cbl:92-117 | `p1000_xreffile_get_next` |
| 0000-XREFFILE-OPEN | cbl/CBACT03C.cbl:118-135 | `p0000_xreffile_open` |
| 9000-XREFFILE-CLOSE | cbl/CBACT03C.cbl:136-152 | `p9000_xreffile_close` |
| 9999-ABEND-PROGRAM | cbl/CBACT03C.cbl:154-160 | `p9999_abend_program` |
| 9910-DISPLAY-IO-STATUS | cbl/CBACT03C.cbl:161-178 | `p9910_display_io_status` |

## Commands

```bash
cargo test                                  # the goldens
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
