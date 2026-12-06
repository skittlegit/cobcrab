# What the goldens cover in COSGN00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 24 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 6 of the 6 reachable ones.
- Statements run: 70 of 71.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COSGN00C.cbl:231` (READ-USER-SEC-FILE): `EXEC CICS XCTL`
