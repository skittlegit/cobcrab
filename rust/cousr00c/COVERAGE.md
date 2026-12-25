# What the goldens cover in COUSR00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 138 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones.
- Statements run: 285 of 288.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COUSR00C.cbl:440` (POPULATE-USER-DATA): `CONTINUE`
- `cbl/COUSR00C.cbl:500` (INITIALIZE-USER-DATA): `CONTINUE`
- `cbl/COUSR00C.cbl:509` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
