# What the goldens cover in BNK1CCA

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 130 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 17 reachable ones (1 dead: ATT999).
- Statements run: 207 of 233.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1CCA.cbl:293` (A999): `EXIT.`
- `src/base/cobol_src/BNK1CCA.cbl:535` (GCD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CCA.cbl:536` (GCD010): `STRING 'Error accessing accounts for customer '`
- `src/base/cobol_src/BNK1CCA.cbl:697` (SM010): `EXEC CICS SEND MAP('BNK1ACC')`
- `src/base/cobol_src/BNK1CCA.cbl:706` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1CCA.cbl:714` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1CCA.cbl:715` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1CCA.cbl:716` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1CCA.cbl:720` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1CCA.cbl:723` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1CCA.cbl:724` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1CCA.cbl:726` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1CCA.cbl:728` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1CCA.cbl:729` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1CCA.cbl:737` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1CCA.cbl:738` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1CCA.cbl:740` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1CCA.cbl:743` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1CCA.cbl:745` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNK1CCA.cbl:754` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1CCA.cbl:759` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1CCA.cbl:760` (SM010): `MOVE 'BNK1CCA - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1CCA.cbl:762` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1CCA.cbl:763` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1CCA.cbl:764` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CCA.cbl:767` (SM010): `GO TO SM999`
