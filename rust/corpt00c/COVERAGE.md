# What the goldens cover in CORPT00C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 81 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 10 of the 10 reachable ones.
- Statements run: 197 of 220.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/CORPT00C.cbl:199` (MAIN-PARA): `EXEC CICS RETURN`
- `cbl/CORPT00C.cbl:226` (PROCESS-ENTER-KEY): `ADD 1           TO WS-CURDATE-YEAR`
- `cbl/CORPT00C.cbl:227` (PROCESS-ENTER-KEY): `MOVE 1          TO WS-CURDATE-MONTH`
- `cbl/CORPT00C.cbl:348` (PROCESS-ENTER-KEY): `MOVE 'Start Date - Not a valid Year...'`
- `cbl/CORPT00C.cbl:350` (PROCESS-ENTER-KEY): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/CORPT00C.cbl:351` (PROCESS-ENTER-KEY): `MOVE -1       TO SDTYYYYL OF CORPT0AI`
- `cbl/CORPT00C.cbl:352` (PROCESS-ENTER-KEY): `PERFORM SEND-TRNRPT-SCREEN`
- `cbl/CORPT00C.cbl:374` (PROCESS-ENTER-KEY): `MOVE 'End Date - Not a valid Year...'`
- `cbl/CORPT00C.cbl:376` (PROCESS-ENTER-KEY): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/CORPT00C.cbl:377` (PROCESS-ENTER-KEY): `MOVE -1       TO EDTYYYYL OF CORPT0AI`
- `cbl/CORPT00C.cbl:378` (PROCESS-ENTER-KEY): `PERFORM SEND-TRNRPT-SCREEN`
- `cbl/CORPT00C.cbl:419` (PROCESS-ENTER-KEY): `IF CSUTLDTC-RESULT-MSG-NUM NOT = '2513'`
- `cbl/CORPT00C.cbl:420` (PROCESS-ENTER-KEY): `MOVE 'End Date - Not a valid date...'`
- `cbl/CORPT00C.cbl:422` (PROCESS-ENTER-KEY): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/CORPT00C.cbl:423` (PROCESS-ENTER-KEY): `MOVE -1       TO EDTMML OF CORPT0AI`
- `cbl/CORPT00C.cbl:424` (PROCESS-ENTER-KEY): `PERFORM SEND-TRNRPT-SCREEN`
- `cbl/CORPT00C.cbl:529` (WIRTE-JOBSUB-TDQ): `DISPLAY 'RESP:' WS-RESP-CD 'REAS:' WS-REAS-CD`
- `cbl/CORPT00C.cbl:530` (WIRTE-JOBSUB-TDQ): `MOVE 'Y'     TO WS-ERR-FLG`
- `cbl/CORPT00C.cbl:531` (WIRTE-JOBSUB-TDQ): `MOVE 'Unable to Write TDQ (JOBS)...' TO`
- `cbl/CORPT00C.cbl:533` (WIRTE-JOBSUB-TDQ): `MOVE -1       TO MONTHLYL OF CORPT0AI`
- `cbl/CORPT00C.cbl:534` (WIRTE-JOBSUB-TDQ): `PERFORM SEND-TRNRPT-SCREEN`
- `cbl/CORPT00C.cbl:543` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `cbl/CORPT00C.cbl:571` (SEND-TRNRPT-SCREEN): `EXEC CICS SEND`
