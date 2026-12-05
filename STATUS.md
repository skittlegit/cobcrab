# Status

Branch `main`: a standalone project (no shared history with `master`).
Tasks run in this order; each depends on the ones before it unless noted.

| ID | Task | State | Result |
| --- | --- | --- | --- |
| R1 | `cobol-decimal`: COBOL numeric fields in Rust | done | Matches GnuCOBOL 3.2.0 on 44,000/44,000 recorded MOVE/COMPUTE cases (20,000 held out). [R1](docs/tasks/R1.md) |
| R2 | Copybook records: Rust structs that round-trip CardDemo data files byte for byte | todo | |
| R3 | Faithful port of CBACT04C (interest calculator), checked against cobc output | todo | |
| R4 | Measure the port: speed, memory, size against the GnuCOBOL build | todo | |
| R5 | Regulation oracle: executable clause checks from the RBI clause values | todo | |
| R6 | Migration framework generator: scaffold per program, gates, shadow runner, cutover report | todo | |
| R7 | Slice translation: one finding's slice as a typed Rust function | todo | |
| R8 | Unit types (`Days`, `WorkingDays`, `Inr`, `RatePct`) that reject unit mix-ups at compile time | todo | |
| R9 | Kani: prove a translated slice equals the regulation oracle for all inputs | todo | |
| R10 | Translation benchmark: does a translator carry drift over or silently fix it? | todo | |
| R11 | WASM demo of the oracle and crate | todo | |
| R12 | COBOL interpreter with CICS stubs (cross-checked against cobc first) | todo | |
