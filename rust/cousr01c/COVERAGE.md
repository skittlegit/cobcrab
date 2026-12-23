# What the goldens cover in COUSR01C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 54 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 9 of the 9 reachable ones.
- Statements run: 93 of 94.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COUSR01C.cbl:168` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
