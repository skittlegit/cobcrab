# What the goldens cover in COUSR02C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 46 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 11 of the 11 reachable ones.
- Statements run: 143 of 148.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COUSR02C.cbl:253` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/COUSR02C.cbl:378` (UPDATE-USER-SEC-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COUSR02C.cbl:379` (UPDATE-USER-SEC-FILE): `MOVE 'User ID NOT found...' TO`
- `cbl/COUSR02C.cbl:381` (UPDATE-USER-SEC-FILE): `MOVE -1       TO USRIDINL OF COUSR2AI`
- `cbl/COUSR02C.cbl:382` (UPDATE-USER-SEC-FILE): `PERFORM SEND-USRUPD-SCREEN`
