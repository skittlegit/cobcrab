# What the goldens cover in BNK1DCS

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 234 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 33 of the 34 reachable ones (2 dead: ATT999, AH999).
- Statements run: 597 of 646.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1DCS.cbl:397` (A999): `EXIT.`
- `src/base/cobol_src/BNK1DCS.cbl:590` (RM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1DCS.cbl:781` (ED2010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DCS.cbl:782` (ED2010): `STRING 'Address must not be all spaces'`
- `src/base/cobol_src/BNK1DCS.cbl:786` (ED2010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DCS.cbl:787` (ED2010): `move -1 to CUSTAD1L`
- `src/base/cobol_src/BNK1DCS.cbl:1057` (DCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DCS.cbl:1058` (DCD010): `STRING 'Sorry but a datastore error occurred.'`
- `src/base/cobol_src/BNK1DCS.cbl:1062` (DCD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DCS.cbl:1063` (DCD010): `MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO`
- `src/base/cobol_src/BNK1DCS.cbl:1064` (DCD010): `GO TO DCD999`
- `src/base/cobol_src/BNK1DCS.cbl:1069` (DCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DCS.cbl:1070` (DCD010): `STRING 'Sorry but a delete error occurred.'`
- `src/base/cobol_src/BNK1DCS.cbl:1074` (DCD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DCS.cbl:1075` (DCD010): `MOVE COMM-SCODE OF DELCUS-COMMAREA   TO SORTCO`
- `src/base/cobol_src/BNK1DCS.cbl:1076` (DCD010): `GO TO DCD999`
- `src/base/cobol_src/BNK1DCS.cbl:1222` (UPDCD010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1DCS.cbl:1267` (UPDCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DCS.cbl:1268` (UPDCD010): `STRING 'Sorry but an unknown error occurred.'`
- `src/base/cobol_src/BNK1DCS.cbl:1272` (UPDCD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DCS.cbl:1273` (UPDCD010): `MOVE COMM-SCODE OF UPDCUST-COMMAREA   TO SORTCO`
- `src/base/cobol_src/BNK1DCS.cbl:1274` (UPDCD010): `MOVE -1 TO CUSTNO2L`
- `src/base/cobol_src/BNK1DCS.cbl:1275` (UPDCD010): `GO TO UPDCD999`
- `src/base/cobol_src/BNK1DCS.cbl:1478` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1DCS.cbl:1488` (SM010): `EXEC CICS SEND MAP('BNK1DC')`
- `src/base/cobol_src/BNK1DCS.cbl:1498` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1DCS.cbl:1505` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1DCS.cbl:1506` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1DCS.cbl:1507` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1DCS.cbl:1511` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1DCS.cbl:1514` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1DCS.cbl:1515` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1DCS.cbl:1517` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1DCS.cbl:1519` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1DCS.cbl:1520` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1DCS.cbl:1528` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1DCS.cbl:1529` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1DCS.cbl:1531` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1DCS.cbl:1534` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1DCS.cbl:1536` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1DCS.cbl:1545` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1DCS.cbl:1549` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1DCS.cbl:1550` (SM010): `MOVE 'BNK1DCS - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1DCS.cbl:1552` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1DCS.cbl:1553` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1DCS.cbl:1555` (SM010): `PERFORM RESTORE-TERM-DEF`
- `src/base/cobol_src/BNK1DCS.cbl:1556` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1DCS.cbl:1559` (SM010): `GO TO SM999`
- `src/base/cobol_src/BNK1DCS.cbl:1738` (STD010): `PERFORM ABEND-THIS-TASK`
