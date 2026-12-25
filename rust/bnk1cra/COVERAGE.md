# What the goldens cover in BNK1CRA

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 108 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 18 of the 19 reachable ones (1 dead: ATT999).
- Statements run: 274 of 316.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1CRA.cbl:331` (A999): `EXIT.`
- `src/base/cobol_src/BNK1CRA.cbl:605` (UCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CRA.cbl:606` (UCD010): `STRING 'Sorry insufficient funds available to pro'`
- `src/base/cobol_src/BNK1CRA.cbl:610` (UCD010): `GO TO UCD999`
- `src/base/cobol_src/BNK1CRA.cbl:724` (SM010): `EXEC CICS SEND MAP('BNK1CD')`
- `src/base/cobol_src/BNK1CRA.cbl:733` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1CRA.cbl:740` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1CRA.cbl:741` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1CRA.cbl:742` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1CRA.cbl:746` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1CRA.cbl:749` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1CRA.cbl:750` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1CRA.cbl:752` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1CRA.cbl:754` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1CRA.cbl:755` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1CRA.cbl:763` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1CRA.cbl:764` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1CRA.cbl:766` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1CRA.cbl:769` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1CRA.cbl:771` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNK1CRA.cbl:780` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1CRA.cbl:784` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1CRA.cbl:785` (SM010): `MOVE 'BNK1CRA - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1CRA.cbl:787` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1CRA.cbl:788` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1CRA.cbl:789` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CRA.cbl:792` (SM010): `GO TO SM999`
- `src/base/cobol_src/BNK1CRA.cbl:1078` (VA010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CRA.cbl:1079` (VA010): `STRING 'Use one decimal point for amount only.'`
- `src/base/cobol_src/BNK1CRA.cbl:1083` (VA010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CRA.cbl:1084` (VA010): `MOVE -1 TO AMTL`
- `src/base/cobol_src/BNK1CRA.cbl:1085` (VA010): `GO TO VA999`
- `src/base/cobol_src/BNK1CRA.cbl:1097` (VA010): `MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1CRA.cbl:1098` (VA010): `INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)`
- `src/base/cobol_src/BNK1CRA.cbl:1101` (VA010): `ADD 2 TO WS-NUM-COUNT-POINT GIVING WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1CRA.cbl:1103` (VA010): `INSPECT`
- `src/base/cobol_src/BNK1CRA.cbl:1117` (VA010): `IF WS-NUM-COUNT-TOTAL > 2`
- `src/base/cobol_src/BNK1CRA.cbl:1121` (VA010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CRA.cbl:1122` (VA010): `STRING`
- `src/base/cobol_src/BNK1CRA.cbl:1126` (VA010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CRA.cbl:1127` (VA010): `MOVE -1 TO AMTL`
- `src/base/cobol_src/BNK1CRA.cbl:1128` (VA010): `GO TO VA999`
