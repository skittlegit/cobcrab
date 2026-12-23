# What the goldens cover in COBIL00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 64 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones.
- Statements run: 170 of 190.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COBIL00C.cbl:276` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/COBIL00C.cbl:391` (UPDATE-ACCTDAT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:392` (UPDATE-ACCTDAT-FILE): `MOVE 'Account ID NOT found...' TO`
- `cbl/COBIL00C.cbl:394` (UPDATE-ACCTDAT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:395` (UPDATE-ACCTDAT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
- `cbl/COBIL00C.cbl:397` (UPDATE-ACCTDAT-FILE): `DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD`
- `cbl/COBIL00C.cbl:398` (UPDATE-ACCTDAT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:399` (UPDATE-ACCTDAT-FILE): `MOVE 'Unable to Update Account...' TO`
- `cbl/COBIL00C.cbl:401` (UPDATE-ACCTDAT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:402` (UPDATE-ACCTDAT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
- `cbl/COBIL00C.cbl:455` (STARTBR-TRANSACT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:456` (STARTBR-TRANSACT-FILE): `MOVE 'Transaction ID NOT found...' TO`
- `cbl/COBIL00C.cbl:458` (STARTBR-TRANSACT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:459` (STARTBR-TRANSACT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
- `cbl/COBIL00C.cbl:488` (READPREV-TRANSACT-FILE): `MOVE ZEROS TO TRAN-ID`
- `cbl/COBIL00C.cbl:541` (WRITE-TRANSACT-FILE): `DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD`
- `cbl/COBIL00C.cbl:542` (WRITE-TRANSACT-FILE): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/COBIL00C.cbl:543` (WRITE-TRANSACT-FILE): `MOVE 'Unable to Add Bill pay Transaction...' TO`
- `cbl/COBIL00C.cbl:545` (WRITE-TRANSACT-FILE): `MOVE -1       TO ACTIDINL OF COBIL0AI`
- `cbl/COBIL00C.cbl:546` (WRITE-TRANSACT-FILE): `PERFORM SEND-BILLPAY-SCREEN`
