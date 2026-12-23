# What the goldens cover in COUSR03C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 54 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 11 of the 11 reachable ones.
- Statements run: 110 of 115.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COUSR03C.cbl:200` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/COUSR03C.cbl:324` (DELETE-USER-SEC-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COUSR03C.cbl:325` (DELETE-USER-SEC-FILE): `MOVE 'User ID NOT found...' TO`
- `cbl/COUSR03C.cbl:327` (DELETE-USER-SEC-FILE): `MOVE -1       TO USRIDINL OF COUSR3AI`
- `cbl/COUSR03C.cbl:328` (DELETE-USER-SEC-FILE): `PERFORM SEND-USRDEL-SCREEN`
