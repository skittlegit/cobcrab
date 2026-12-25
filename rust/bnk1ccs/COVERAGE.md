# What the goldens cover in BNK1CCS

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 291 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 21 of the 22 reachable ones (2 dead: ATT999, HA999).
- Statements run: 516 of 571.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1CCS.cbl:346` (A999): `EXIT.`
- `src/base/cobol_src/BNK1CCS.cbl:474` (RM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCS.cbl:611` (ED010): `MOVE 'Mr' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:612` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:625` (ED010): `MOVE 'Mrs' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:626` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:654` (ED010): `MOVE 'Ms' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:655` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:657` (ED010): `MOVE 'Ms' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:658` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:738` (ED010): `MOVE 'Lady' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:739` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:747` (ED010): `MOVE 'Lady' TO CUSTTITI`
- `src/base/cobol_src/BNK1CCS.cbl:748` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CCS.cbl:902` (ED010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CCS.cbl:903` (ED010): `MOVE 'Missing expected data.               ' TO`
- `src/base/cobol_src/BNK1CCS.cbl:905` (ED010): `EVALUATE TRUE`
- `src/base/cobol_src/BNK1CCS.cbl:907` (ED010): `MOVE -1 TO CUSTTITL`
- `src/base/cobol_src/BNK1CCS.cbl:910` (ED010): `MOVE -1 TO CHRISTNL`
- `src/base/cobol_src/BNK1CCS.cbl:913` (ED010): `MOVE -1 TO CUSTSNL`
- `src/base/cobol_src/BNK1CCS.cbl:916` (ED010): `MOVE -1 TO CUSTAD1L`
- `src/base/cobol_src/BNK1CCS.cbl:919` (ED010): `MOVE -1 TO DOBDDL`
- `src/base/cobol_src/BNK1CCS.cbl:922` (ED010): `MOVE -1 TO DOBMML`
- `src/base/cobol_src/BNK1CCS.cbl:925` (ED010): `MOVE -1 TO DOBYYL`
- `src/base/cobol_src/BNK1CCS.cbl:929` (ED010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CCS.cbl:930` (ED010): `GO TO ED999`
- `src/base/cobol_src/BNK1CCS.cbl:1042` (CCD010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCS.cbl:1061` (CCD010): `MOVE 'Sorry, customer D.O.B. is invalid.'`
- `src/base/cobol_src/BNK1CCS.cbl:1193` (STD010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCS.cbl:1355` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCS.cbl:1365` (SM010): `EXEC CICS SEND MAP('BNK1CC')`
- `src/base/cobol_src/BNK1CCS.cbl:1375` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1CCS.cbl:1382` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1CCS.cbl:1383` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1CCS.cbl:1384` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1CCS.cbl:1388` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1CCS.cbl:1391` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1CCS.cbl:1392` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1CCS.cbl:1394` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1CCS.cbl:1396` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1CCS.cbl:1397` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1CCS.cbl:1405` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1CCS.cbl:1406` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1CCS.cbl:1408` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1CCS.cbl:1411` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1CCS.cbl:1413` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1CCS.cbl:1422` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1CCS.cbl:1426` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1CCS.cbl:1427` (SM010): `MOVE 'BNK1CCS - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1CCS.cbl:1429` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1CCS.cbl:1430` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1CCS.cbl:1432` (SM010): `PERFORM RESTORE-TERM-DEF`
- `src/base/cobol_src/BNK1CCS.cbl:1433` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCS.cbl:1436` (SM010): `GO TO SM999`
- `src/base/cobol_src/BNK1CCS.cbl:1592` (STM010): `PERFORM ABEND-THIS-TASK`
