# What the goldens cover in BNKMENU

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 70 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 15 of the 17 reachable ones (1 dead: ATT999).
- Statements run: 340 of 365.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNKMENU.cbl:238` (A999): `EXIT.`
- `src/base/cobol_src/BNKMENU.cbl:969` (IOT999): `EXIT.`
- `src/base/cobol_src/BNKMENU.cbl:1054` (SMM010): `EXEC CICS SEND MAP('BNK1ME')`
- `src/base/cobol_src/BNKMENU.cbl:1063` (SMM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNKMENU.cbl:1071` (SMM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNKMENU.cbl:1072` (SMM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNKMENU.cbl:1073` (SMM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNKMENU.cbl:1077` (SMM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNKMENU.cbl:1080` (SMM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNKMENU.cbl:1081` (SMM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNKMENU.cbl:1083` (SMM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNKMENU.cbl:1085` (SMM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNKMENU.cbl:1086` (SMM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNKMENU.cbl:1094` (SMM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNKMENU.cbl:1095` (SMM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNKMENU.cbl:1097` (SMM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNKMENU.cbl:1100` (SMM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNKMENU.cbl:1102` (SMM010): `STRING 'SMM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNKMENU.cbl:1111` (SMM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNKMENU.cbl:1116` (SMM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNKMENU.cbl:1117` (SMM010): `MOVE 'BNKMENU - SMM010 - SEND MAP DATAONLY FAIL'`
- `src/base/cobol_src/BNKMENU.cbl:1119` (SMM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNKMENU.cbl:1120` (SMM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNKMENU.cbl:1121` (SMM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNKMENU.cbl:1124` (SMM010): `GO TO SMM999`
