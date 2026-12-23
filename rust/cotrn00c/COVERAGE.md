# What the goldens cover in COTRN00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 140 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones.
- Statements run: 291 of 294.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COTRN00C.cbl:444` (POPULATE-TRAN-DATA): `CONTINUE`
- `cbl/COTRN00C.cbl:504` (INITIALIZE-TRAN-DATA): `CONTINUE`
- `cbl/COTRN00C.cbl:513` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
