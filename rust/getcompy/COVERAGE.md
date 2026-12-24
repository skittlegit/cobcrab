# What the goldens cover in GETCOMPY

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 6 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 1 of the 1 reachable ones.
- Statements run: 2 of 3.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/GETCOMPY.cbl:43` (A010): `GOBACK.`
