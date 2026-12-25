# What the goldens cover in XFRFUN

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 103 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 17 of the 18 reachable ones (2 dead: A999, GMOOH999).
- Statements run: 380 of 424.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/XFRFUN.cbl:486` (UAD010): `DISPLAY 'Error updating TO account'`
- `src/base/cobol_src/XFRFUN.cbl:488` (UAD010): `EXEC CICS ABEND`
- `src/base/cobol_src/XFRFUN.cbl:773` (UAD010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/XFRFUN.cbl:774` (UAD010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/XFRFUN.cbl:775` (UAD010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/XFRFUN.cbl:779` (UAD010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/XFRFUN.cbl:782` (UAD010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/XFRFUN.cbl:783` (UAD010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/XFRFUN.cbl:785` (UAD010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/XFRFUN.cbl:787` (UAD010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/XFRFUN.cbl:788` (UAD010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/XFRFUN.cbl:796` (UAD010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/XFRFUN.cbl:797` (UAD010): `MOVE 'TO  '      TO ABND-CODE`
- `src/base/cobol_src/XFRFUN.cbl:799` (UAD010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/XFRFUN.cbl:802` (UAD010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/XFRFUN.cbl:804` (UAD010): `STRING 'UAD010(6) - Error updating TO account '`
- `src/base/cobol_src/XFRFUN.cbl:813` (UAD010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/XFRFUN.cbl:817` (UAD010): `DISPLAY 'Error updating TO account'`
- `src/base/cobol_src/XFRFUN.cbl:819` (UAD010): `EXEC CICS ABEND`
- `src/base/cobol_src/XFRFUN.cbl:1288` (UADT010): `IF SQLERRD(3) = 13172894`
- `src/base/cobol_src/XFRFUN.cbl:1289` (UADT010): `DISPLAY 'TIMEOUT DETECTED!'`
- `src/base/cobol_src/XFRFUN.cbl:1298` (UADT010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/XFRFUN.cbl:1299` (UADT010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/XFRFUN.cbl:1300` (UADT010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/XFRFUN.cbl:1304` (UADT010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/XFRFUN.cbl:1307` (UADT010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/XFRFUN.cbl:1308` (UADT010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/XFRFUN.cbl:1310` (UADT010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/XFRFUN.cbl:1312` (UADT010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/XFRFUN.cbl:1313` (UADT010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/XFRFUN.cbl:1321` (UADT010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/XFRFUN.cbl:1322` (UADT010): `MOVE 'RUF2'      TO ABND-CODE`
- `src/base/cobol_src/XFRFUN.cbl:1324` (UADT010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/XFRFUN.cbl:1327` (UADT010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/XFRFUN.cbl:1329` (UADT010): `IF SQLERRD(3) = 13172894`
- `src/base/cobol_src/XFRFUN.cbl:1330` (UADT010): `STRING 'UAD010-TO(3) - timeout detected '`
- `src/base/cobol_src/XFRFUN.cbl:1341` (UADT010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/XFRFUN.cbl:1345` (UADT010): `EXEC CICS ABEND`
- `src/base/cobol_src/XFRFUN.cbl:1486` (UADT010): `DISPLAY 'TIMEOUT DETECTED!'`
- `src/base/cobol_src/XFRFUN.cbl:1530` (UADT010): `STRING 'UAD010-TO(5) - timeout detected '`
- `src/base/cobol_src/XFRFUN.cbl:1731` (GMOOH010): `GOBACK.`
- `src/base/cobol_src/XFRFUN.cbl:1747` (CFSDD010): `MOVE 'DB2 Connection lost ' TO STORM-DRAIN-CONDITION`
- `src/base/cobol_src/XFRFUN.cbl:1756` (CFSDD010): `DISPLAY 'XFRFUN: Check-For-Storm-Drain-DB2: Storm '`
- `src/base/cobol_src/XFRFUN.cbl:1906` (AH999): `EXIT.`
