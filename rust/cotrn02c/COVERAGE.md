# What the goldens cover in COTRN02C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 183 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 18 of the 18 reachable ones.
- Statements run: 292 of 300.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COTRN02C.cbl:156` (MAIN-PARA): `EXEC CICS RETURN`
- `cbl/COTRN02C.cbl:238` (VALIDATE-INPUT-DATA-FIELDS): `MOVE SPACES      TO TTYPCDI  OF COTRN2AI`
- `cbl/COTRN02C.cbl:503` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/COTRN02C.cbl:656` (STARTBR-TRANSACT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COTRN02C.cbl:657` (STARTBR-TRANSACT-FILE): `MOVE 'Transaction ID NOT found...' TO`
- `cbl/COTRN02C.cbl:659` (STARTBR-TRANSACT-FILE): `MOVE -1       TO ACTIDINL OF COTRN2AI`
- `cbl/COTRN02C.cbl:660` (STARTBR-TRANSACT-FILE): `PERFORM SEND-TRNADD-SCREEN`
- `cbl/COTRN02C.cbl:689` (READPREV-TRANSACT-FILE): `MOVE ZEROS TO TRAN-ID`
