# What the goldens cover in BNK1TFN

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 111 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 18 of the 19 reachable ones (1 dead: ATT999).
- Statements run: 298 of 348.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1TFN.cbl:316` (A999): `EXIT.`
- `src/base/cobol_src/BNK1TFN.cbl:604` (GCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:605` (GCD010): `STRING 'Sorry but the transfer could not be applied'`
- `src/base/cobol_src/BNK1TFN.cbl:611` (GCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:612` (GCD010): `STRING 'Please supply an amount greater than zero.'`
- `src/base/cobol_src/BNK1TFN.cbl:615` (GCD010): `GO TO GCD999`
- `src/base/cobol_src/BNK1TFN.cbl:618` (GCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:619` (GCD010): `STRING 'Sorry but the transfer could not be applied'`
- `src/base/cobol_src/BNK1TFN.cbl:623` (GCD010): `GO TO GCD999`
- `src/base/cobol_src/BNK1TFN.cbl:630` (GCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:631` (GCD010): `STRING 'Sorry but the transfer could not be applied'`
- `src/base/cobol_src/BNK1TFN.cbl:635` (GCD010): `GO TO GCD999`
- `src/base/cobol_src/BNK1TFN.cbl:747` (SM010): `EXEC CICS SEND MAP('BNK1TF')`
- `src/base/cobol_src/BNK1TFN.cbl:756` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1TFN.cbl:763` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1TFN.cbl:764` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1TFN.cbl:765` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1TFN.cbl:769` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1TFN.cbl:772` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1TFN.cbl:773` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1TFN.cbl:775` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1TFN.cbl:777` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1TFN.cbl:778` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1TFN.cbl:786` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1TFN.cbl:787` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1TFN.cbl:789` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1TFN.cbl:792` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1TFN.cbl:794` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNK1TFN.cbl:803` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1TFN.cbl:807` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1TFN.cbl:808` (SM010): `MOVE 'BNK1TFN - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1TFN.cbl:810` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1TFN.cbl:811` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1TFN.cbl:812` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1TFN.cbl:815` (SM010): `GO TO SM999`
- `src/base/cobol_src/BNK1TFN.cbl:1134` (VA010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:1135` (VA010): `STRING 'Use one decimal point for amount only.'`
- `src/base/cobol_src/BNK1TFN.cbl:1138` (VA010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1TFN.cbl:1139` (VA010): `MOVE -1 TO AMTL`
- `src/base/cobol_src/BNK1TFN.cbl:1140` (VA010): `GO TO VA999`
- `src/base/cobol_src/BNK1TFN.cbl:1153` (VA010): `MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1TFN.cbl:1154` (VA010): `INSPECT WS-AMOUNT-UNSTR(1:WS-AMOUNT-UNSTR-L)`
- `src/base/cobol_src/BNK1TFN.cbl:1158` (VA010): `ADD 2 TO WS-NUM-COUNT-POINT GIVING WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1TFN.cbl:1159` (VA010): `INSPECT WS-AMOUNT-UNSTR`
- `src/base/cobol_src/BNK1TFN.cbl:1174` (VA010): `IF WS-NUM-COUNT-TOTAL > 2`
- `src/base/cobol_src/BNK1TFN.cbl:1178` (VA010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1TFN.cbl:1179` (VA010): `STRING`
- `src/base/cobol_src/BNK1TFN.cbl:1183` (VA010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1TFN.cbl:1184` (VA010): `MOVE -1 TO AMTL`
- `src/base/cobol_src/BNK1TFN.cbl:1185` (VA010): `GO TO VA999`
