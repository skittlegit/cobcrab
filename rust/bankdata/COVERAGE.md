# What the goldens cover in BANKDATA

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
34 goldens: 27 generated from the layouts and 7 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones (4 dead: PD999, CALC-DAY-OF-WEEK, CDW010, CDW999).
- Statements run: 414 of 457 (the generated goldens alone: 404).

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- src/base/cobol_src/BANKDATA.cbl:451 (A010): `DISPLAY 'Error opening CUSTOMER file, status='`
- src/base/cobol_src/BANKDATA.cbl:453 (A010): `MOVE 12 TO RETURN-CODE`
- src/base/cobol_src/BANKDATA.cbl:454 (A010): `PERFORM PROGRAM-DONE`
- src/base/cobol_src/BANKDATA.cbl:565 (A010): `DISPLAY 'Error writing to VSAM file, status='`
- src/base/cobol_src/BANKDATA.cbl:567 (A010): `MOVE 12 TO RETURN-CODE`
- src/base/cobol_src/BANKDATA.cbl:568 (A010): `PERFORM PROGRAM-DONE`
- src/base/cobol_src/BANKDATA.cbl:596 (A010): `DISPLAY 'Error writing CUSTOMER-CONTROL-RECORD file'`
- src/base/cobol_src/BANKDATA.cbl:598 (A010): `MOVE 12 TO RETURN-CODE`
- src/base/cobol_src/BANKDATA.cbl:599 (A010): `PERFORM PROGRAM-DONE`
- src/base/cobol_src/BANKDATA.cbl:626 (A010): `MOVE SQLCODE TO WS-SQLCODE-DISPLAY`
- src/base/cobol_src/BANKDATA.cbl:627 (A010): `DISPLAY 'Error inserting last account control record '`
- src/base/cobol_src/BANKDATA.cbl:655 (A010): `MOVE SQLCODE TO WS-SQLCODE-DISPLAY`
- src/base/cobol_src/BANKDATA.cbl:656 (A010): `DISPLAY 'Error inserting account count control record '`
- src/base/cobol_src/BANKDATA.cbl:842 (PA010): `MOVE SQLCODE TO WS-SQLCODE-DISPLAY`
- src/base/cobol_src/BANKDATA.cbl:843 (PA010): `EVALUATE TRUE`
- src/base/cobol_src/BANKDATA.cbl:845 (PA010): `MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:847 (PA010): `MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:849 (PA010): `MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:851 (PA010): `DISPLAY DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:854 (PA010): `DISPLAY 'Error inserting rows on ACCOUNT table.'`
- src/base/cobol_src/BANKDATA.cbl:866 (PA010): `MOVE 12 TO RETURN-CODE`
- src/base/cobol_src/BANKDATA.cbl:867 (PA010): `PERFORM PROGRAM-DONE`
- src/base/cobol_src/BANKDATA.cbl:918 (GOD010): `MOVE 'Y' TO OPENED-DATE-VALID`
- src/base/cobol_src/BANKDATA.cbl:919 (GOD010): `MOVE CUSTOMER-BIRTH-DAY   TO HV-ACCOUNT-OPENED-DAY`
- src/base/cobol_src/BANKDATA.cbl:920 (GOD010): `MOVE CUSTOMER-BIRTH-MONTH TO HV-ACCOUNT-OPENED-MONTH`
- src/base/cobol_src/BANKDATA.cbl:921 (GOD010): `MOVE CUSTOMER-BIRTH-YEAR  TO HV-ACCOUNT-OPENED-YEAR`
- src/base/cobol_src/BANKDATA.cbl:1212 (DBR010): `MOVE '+' TO DISP-SIGN`
- src/base/cobol_src/BANKDATA.cbl:1216 (DBR010): `MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1218 (DBR010): `MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1278 (DBR010): `MOVE '+' TO DISP-SIGN`
- src/base/cobol_src/BANKDATA.cbl:1282 (DBR010): `MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1284 (DBR010): `MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1340 (DBR010): `MOVE SQLCODE TO DISP-SQLCD`
- src/base/cobol_src/BANKDATA.cbl:1341 (DBR010): `IF SQLCODE < 0`
- src/base/cobol_src/BANKDATA.cbl:1342 (DBR010): `MOVE '-' TO DISP-SIGN`
- src/base/cobol_src/BANKDATA.cbl:1344 (DBR010): `MOVE '+' TO DISP-SIGN`
- src/base/cobol_src/BANKDATA.cbl:1346 (DBR010): `EVALUATE TRUE`
- src/base/cobol_src/BANKDATA.cbl:1348 (DBR010): `MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1350 (DBR010): `MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1352 (DBR010): `MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE`
- src/base/cobol_src/BANKDATA.cbl:1355 (DBR010): `DISPLAY 'Error deleting rows from CONTROL table. For'`
- src/base/cobol_src/BANKDATA.cbl:1369 (DBR010): `MOVE 12 TO RETURN-CODE`
- src/base/cobol_src/BANKDATA.cbl:1370 (DBR010): `PERFORM PROGRAM-DONE`
