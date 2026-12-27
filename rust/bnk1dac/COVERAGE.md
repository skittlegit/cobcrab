# What the goldens cover in BNK1DAC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 107 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 20 of the 21 reachable ones (1 dead: ATT999).
- Statements run: 295 of 344.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1DAC.cbl:276` (A010): `MOVE INQACC-EYE          TO WS-COMM-EYE`
- `src/base/cobol_src/BNK1DAC.cbl:277` (A010): `MOVE INQACC-CUSTNO       TO WS-COMM-CUSTNO`
- `src/base/cobol_src/BNK1DAC.cbl:278` (A010): `MOVE INQACC-SCODE        TO WS-COMM-SCODE`
- `src/base/cobol_src/BNK1DAC.cbl:279` (A010): `MOVE INQACC-ACCNO        TO WS-COMM-ACCNO`
- `src/base/cobol_src/BNK1DAC.cbl:280` (A010): `MOVE INQACC-ACC-TYPE     TO WS-COMM-ACC-TYPE`
- `src/base/cobol_src/BNK1DAC.cbl:281` (A010): `MOVE INQACC-INT-RATE     TO WS-COMM-INT-RATE`
- `src/base/cobol_src/BNK1DAC.cbl:282` (A010): `MOVE INQACC-OPENED       TO WS-COMM-OPENED`
- `src/base/cobol_src/BNK1DAC.cbl:283` (A010): `MOVE INQACC-OVERDRAFT    TO WS-COMM-OVERDRAFT`
- `src/base/cobol_src/BNK1DAC.cbl:284` (A010): `MOVE INQACC-LAST-STMT-DT TO WS-COMM-LAST-STMT-DT`
- `src/base/cobol_src/BNK1DAC.cbl:285` (A010): `MOVE INQACC-NEXT-STMT-DT TO WS-COMM-NEXT-STMT-DT`
- `src/base/cobol_src/BNK1DAC.cbl:286` (A010): `MOVE INQACC-AVAIL-BAL    TO WS-COMM-AVAIL-BAL`
- `src/base/cobol_src/BNK1DAC.cbl:287` (A010): `MOVE INQACC-ACTUAL-BAL   TO WS-COMM-ACTUAL-BAL`
- `src/base/cobol_src/BNK1DAC.cbl:288` (A010): `MOVE INQACC-SUCCESS      TO WS-COMM-SUCCESS`
- `src/base/cobol_src/BNK1DAC.cbl:363` (A999): `EXIT.`
- `src/base/cobol_src/BNK1DAC.cbl:747` (DAD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DAC.cbl:748` (DAD010): `STRING 'Sorry, but a datastore error occurred.'`
- `src/base/cobol_src/BNK1DAC.cbl:752` (DAD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DAC.cbl:753` (DAD010): `MOVE PARMS-SUBPGM-SCODE   TO SORTCO`
- `src/base/cobol_src/BNK1DAC.cbl:754` (DAD010): `GO TO DAD999`
- `src/base/cobol_src/BNK1DAC.cbl:770` (DAD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1DAC.cbl:771` (DAD010): `STRING 'Sorry, but a delete error occurred.'`
- `src/base/cobol_src/BNK1DAC.cbl:775` (DAD010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1DAC.cbl:776` (DAD010): `MOVE PARMS-SUBPGM-SCODE   TO SORTCO`
- `src/base/cobol_src/BNK1DAC.cbl:777` (DAD010): `GO TO DAD999`
- `src/base/cobol_src/BNK1DAC.cbl:902` (SM010): `IF MESSAGEO IS NOT EQUAL SPACES`
- `src/base/cobol_src/BNK1DAC.cbl:904` (SM010): `MOVE 'Account lookup successful.' TO MESSAGEO`
- `src/base/cobol_src/BNK1DAC.cbl:907` (SM010): `EXEC CICS SEND MAP('BNK1DA')`
- `src/base/cobol_src/BNK1DAC.cbl:916` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1DAC.cbl:923` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1DAC.cbl:924` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1DAC.cbl:925` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1DAC.cbl:929` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1DAC.cbl:932` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1DAC.cbl:933` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1DAC.cbl:935` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1DAC.cbl:937` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1DAC.cbl:938` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1DAC.cbl:946` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1DAC.cbl:947` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1DAC.cbl:949` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1DAC.cbl:952` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1DAC.cbl:954` (SM010): `STRING 'SM010 - SEND MAP DATAONLY FAIL.'`
- `src/base/cobol_src/BNK1DAC.cbl:963` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1DAC.cbl:967` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1DAC.cbl:968` (SM010): `MOVE 'BNK1DAC - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1DAC.cbl:970` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1DAC.cbl:971` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1DAC.cbl:972` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1DAC.cbl:975` (SM010): `GO TO SM999`
