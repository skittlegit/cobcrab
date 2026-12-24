# What the goldens cover in CRECUST

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 141 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 24 of the 24 reachable ones (2 dead: P999, GMOFH999).
- Statements run: 292 of 339.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/CRECUST.cbl:430` (P010): `MOVE 0 TO COMM-CREDIT-SCORE`
- `src/base/cobol_src/CRECUST.cbl:432` (P010): `STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,`
- `src/base/cobol_src/CRECUST.cbl:438` (P010): `MOVE 'N' TO COMM-SUCCESS`
- `src/base/cobol_src/CRECUST.cbl:439` (P010): `MOVE 'G' TO COMM-FAIL-CODE`
- `src/base/cobol_src/CRECUST.cbl:441` (P010): `DISPLAY 'WS-CREDIT-CHECK-ERROR = Y, '`
- `src/base/cobol_src/CRECUST.cbl:444` (P010): `DISPLAY '   Exiting CRECUST. COMMAREA='`
- `src/base/cobol_src/CRECUST.cbl:446` (P010): `PERFORM GET-ME-OUT-OF-HERE`
- `src/base/cobol_src/CRECUST.cbl:602` (CC010): `MOVE 'CIPF            ' TO WS-PUT-CONT-NAME`
- `src/base/cobol_src/CRECUST.cbl:604` (CC010): `MOVE 'CIPG            ' TO WS-PUT-CONT-NAME`
- `src/base/cobol_src/CRECUST.cbl:606` (CC010): `MOVE 'CIPH            ' TO WS-PUT-CONT-NAME`
- `src/base/cobol_src/CRECUST.cbl:608` (CC010): `MOVE 'CIPI            ' TO WS-PUT-CONT-NAME`
- `src/base/cobol_src/CRECUST.cbl:723` (CC010): `MOVE 'Y' TO WS-FINISHED-FETCHING`
- `src/base/cobol_src/CRECUST.cbl:724` (CC010): `MOVE 0 TO COMM-CREDIT-SCORE`
- `src/base/cobol_src/CRECUST.cbl:725` (CC010): `MOVE 'Y' TO WS-CREDIT-CHECK-ERROR`
- `src/base/cobol_src/CRECUST.cbl:727` (CC010): `STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,`
- `src/base/cobol_src/CRECUST.cbl:733` (CC010): `MOVE 'N' TO COMM-SUCCESS`
- `src/base/cobol_src/CRECUST.cbl:734` (CC010): `MOVE 'C' TO COMM-FAIL-CODE`
- `src/base/cobol_src/CRECUST.cbl:736` (CC010): `DISPLAY 'EXEC CICS FETCH ANY failed. RESP='`
- `src/base/cobol_src/CRECUST.cbl:738` (CC010): `DISPLAY '   NOTFINISHED (no data) was returned'`
- `src/base/cobol_src/CRECUST.cbl:739` (CC010): `DISPLAY '   Exiting CRECUST. COMMAREA='`
- `src/base/cobol_src/CRECUST.cbl:741` (CC010): `PERFORM GET-ME-OUT-OF-HERE`
- `src/base/cobol_src/CRECUST.cbl:808` (CC010): `MOVE 0 TO COMM-CREDIT-SCORE`
- `src/base/cobol_src/CRECUST.cbl:810` (CC010): `STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,`
- `src/base/cobol_src/CRECUST.cbl:816` (CC010): `MOVE 'N' TO COMM-SUCCESS`
- `src/base/cobol_src/CRECUST.cbl:817` (CC010): `MOVE 'D' TO COMM-FAIL-CODE`
- `src/base/cobol_src/CRECUST.cbl:819` (CC010): `DISPLAY 'EXEC CICS FETCH ANY failed. RESP='`
- `src/base/cobol_src/CRECUST.cbl:821` (CC010): `DISPLAY '   INVREQ (no data) was returned'`
- `src/base/cobol_src/CRECUST.cbl:822` (CC010): `DISPLAY '   Exiting CRECUST. COMMAREA='`
- `src/base/cobol_src/CRECUST.cbl:824` (CC010): `PERFORM GET-ME-OUT-OF-HERE`
- `src/base/cobol_src/CRECUST.cbl:839` (CC010): `MOVE 'Y' TO WS-FINISHED-FETCHING`
- `src/base/cobol_src/CRECUST.cbl:840` (CC010): `MOVE 0 TO COMM-CREDIT-SCORE`
- `src/base/cobol_src/CRECUST.cbl:842` (CC010): `STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,`
- `src/base/cobol_src/CRECUST.cbl:847` (CC010): `MOVE 'Y' TO WS-CREDIT-CHECK-ERROR`
- `src/base/cobol_src/CRECUST.cbl:935` (CC010): `MOVE 'CIPF            '`
- `src/base/cobol_src/CRECUST.cbl:938` (CC010): `MOVE 'CIPG            '`
- `src/base/cobol_src/CRECUST.cbl:941` (CC010): `MOVE 'CIPH            '`
- `src/base/cobol_src/CRECUST.cbl:944` (CC010): `MOVE 'CIPI            '`
- `src/base/cobol_src/CRECUST.cbl:1039` (CC010): `MOVE 0 TO COMM-CREDIT-SCORE`
- `src/base/cobol_src/CRECUST.cbl:1041` (CC010): `STRING WS-ORIG-DATE-DD DELIMITED BY SIZE,`
- `src/base/cobol_src/CRECUST.cbl:1047` (CC010): `MOVE 'N' TO COMM-SUCCESS`
- `src/base/cobol_src/CRECUST.cbl:1048` (CC010): `MOVE 'H' TO COMM-FAIL-CODE`
- `src/base/cobol_src/CRECUST.cbl:1050` (CC010): `DISPLAY 'EXEC CICS FETCH ANY worked, '`
- `src/base/cobol_src/CRECUST.cbl:1054` (CC010): `DISPLAY '   Exiting CRECUST. COMMAREA='`
- `src/base/cobol_src/CRECUST.cbl:1056` (CC010): `PERFORM GET-ME-OUT-OF-HERE`
- `src/base/cobol_src/CRECUST.cbl:1457` (DOBC010): `MOVE 'Y' TO WS-DATE-OF-BIRTH-ERROR`
- `src/base/cobol_src/CRECUST.cbl:1458` (DOBC010): `DISPLAY 'CEEDLOCT failed with msg '`
- `src/base/cobol_src/CRECUST.cbl:1460` (DOBC010): `GO TO DOBC999`
