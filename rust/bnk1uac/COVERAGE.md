# What the goldens cover in BNK1UAC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 103 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 20 of the 21 reachable ones (1 dead: ATT999).
- Statements run: 390 of 440.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1UAC.cbl:363` (A999): `EXIT.`
- `src/base/cobol_src/BNK1UAC.cbl:581` (VD010): `STRING 'Use one decimal point for interest rate '`
- `src/base/cobol_src/BNK1UAC.cbl:585` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:586` (VD010): `MOVE -1 TO INTRTL`
- `src/base/cobol_src/BNK1UAC.cbl:587` (VD010): `GO TO VD999`
- `src/base/cobol_src/BNK1UAC.cbl:602` (VD010): `MOVE ZERO TO WS-NUM-COUNT-TOTAL`
- `src/base/cobol_src/BNK1UAC.cbl:604` (VD010): `INSPECT INTRTI(1:INTRTL) TALLYING`
- `src/base/cobol_src/BNK1UAC.cbl:607` (VD010): `ADD 2 TO WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1UAC.cbl:610` (VD010): `INSPECT INTRTI(WS-NUM-COUNT-POINT:INTRTL) TALLYING`
- `src/base/cobol_src/BNK1UAC.cbl:625` (VD010): `IF WS-NUM-COUNT-TOTAL > 2`
- `src/base/cobol_src/BNK1UAC.cbl:629` (VD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1UAC.cbl:630` (VD010): `STRING`
- `src/base/cobol_src/BNK1UAC.cbl:636` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:637` (VD010): `MOVE -1 TO INTRTL`
- `src/base/cobol_src/BNK1UAC.cbl:638` (VD010): `GO TO VD999`
- `src/base/cobol_src/BNK1UAC.cbl:647` (VD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1UAC.cbl:648` (VD010): `STRING 'Please supply a zero or positive interest rate'`
- `src/base/cobol_src/BNK1UAC.cbl:651` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:652` (VD010): `MOVE -1 TO INTRTL`
- `src/base/cobol_src/BNK1UAC.cbl:653` (VD010): `GO TO VD999`
- `src/base/cobol_src/BNK1UAC.cbl:724` (VD010): `MOVE 'Incorrect date for LAST STATEMENT.      '`
- `src/base/cobol_src/BNK1UAC.cbl:726` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:738` (VD010): `MOVE 'Incorrect date for NEXT STATEMENT.      '`
- `src/base/cobol_src/BNK1UAC.cbl:740` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:748` (VD010): `MOVE 'Incorrect date for NEXT STATEMENT.      '`
- `src/base/cobol_src/BNK1UAC.cbl:750` (VD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1UAC.cbl:932` (UAD010): `COMPUTE WS-CONVERTED-VAL4 = 0 - WS-CONVERTED-VAL3`
- `src/base/cobol_src/BNK1UAC.cbl:1151` (SM010): `EXEC CICS SEND MAP('BNK1UA')`
- `src/base/cobol_src/BNK1UAC.cbl:1161` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1UAC.cbl:1168` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1UAC.cbl:1169` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1UAC.cbl:1170` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1UAC.cbl:1174` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1UAC.cbl:1177` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1UAC.cbl:1178` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1UAC.cbl:1180` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1UAC.cbl:1182` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1UAC.cbl:1183` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1UAC.cbl:1191` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1UAC.cbl:1192` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1UAC.cbl:1194` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1UAC.cbl:1197` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1UAC.cbl:1199` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNK1UAC.cbl:1208` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1UAC.cbl:1212` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1UAC.cbl:1213` (SM010): `MOVE 'BNK1UAC - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1UAC.cbl:1215` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1UAC.cbl:1216` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1UAC.cbl:1217` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1UAC.cbl:1220` (SM010): `GO TO SM999`
