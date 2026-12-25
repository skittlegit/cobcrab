# What the goldens cover in COBIL00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 107 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones.
- Statements run: 180 of 190.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COBIL00C.cbl:276` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/COBIL00C.cbl:391` (UPDATE-ACCTDAT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:392` (UPDATE-ACCTDAT-FILE): `MOVE 'Account ID NOT found...' TO`
- `cbl/COBIL00C.cbl:394` (UPDATE-ACCTDAT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:395` (UPDATE-ACCTDAT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
- `cbl/COBIL00C.cbl:455` (STARTBR-TRANSACT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:456` (STARTBR-TRANSACT-FILE): `MOVE 'Transaction ID NOT found...' TO`
- `cbl/COBIL00C.cbl:458` (STARTBR-TRANSACT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:459` (STARTBR-TRANSACT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
- `cbl/COBIL00C.cbl:488` (READPREV-TRANSACT-FILE): `MOVE ZEROS TO TRAN-ID`
