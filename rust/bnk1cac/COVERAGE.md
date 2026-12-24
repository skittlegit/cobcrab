# What the goldens cover in BNK1CAC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 146 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 16 of the 17 reachable ones (1 dead: ATT999).
- Statements run: 303 of 388.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/BNK1CAC.cbl:317` (A999): `EXIT.`
- `src/base/cobol_src/BNK1CAC.cbl:479` (ED010): `MOVE 'ISA     ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:480` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:484` (ED010): `MOVE 'ISA     ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:485` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:490` (ED010): `MOVE 'CURRENT ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:491` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:495` (ED010): `MOVE 'CURRENT ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:496` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:501` (ED010): `MOVE 'LOAN    ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:502` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:504` (ED010): `MOVE 'LOAN    ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:505` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:512` (ED010): `MOVE 'SAVING  ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:513` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:515` (ED010): `MOVE 'SAVING  ' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:516` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:522` (ED010): `MOVE 'MORTGAGE' TO ACCTYPI`
- `src/base/cobol_src/BNK1CAC.cbl:523` (ED010): `CONTINUE`
- `src/base/cobol_src/BNK1CAC.cbl:595` (ED010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CAC.cbl:596` (ED010): `STRING 'Use one decimal point for interest rate only'`
- `src/base/cobol_src/BNK1CAC.cbl:599` (ED010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CAC.cbl:600` (ED010): `MOVE -1 TO INTRTL`
- `src/base/cobol_src/BNK1CAC.cbl:601` (ED010): `GO TO ED999`
- `src/base/cobol_src/BNK1CAC.cbl:615` (ED010): `MOVE ZERO TO WS-NUM-COUNT-TOTAL WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1CAC.cbl:616` (ED010): `INSPECT INTRTI(1:INTRTL) TALLYING`
- `src/base/cobol_src/BNK1CAC.cbl:619` (ED010): `ADD 2 TO WS-NUM-COUNT-POINT`
- `src/base/cobol_src/BNK1CAC.cbl:622` (ED010): `INSPECT INTRTI(WS-NUM-COUNT-POINT:INTRTL) TALLYING`
- `src/base/cobol_src/BNK1CAC.cbl:637` (ED010): `IF WS-NUM-COUNT-TOTAL > 2`
- `src/base/cobol_src/BNK1CAC.cbl:641` (ED010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CAC.cbl:642` (ED010): `STRING`
- `src/base/cobol_src/BNK1CAC.cbl:647` (ED010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CAC.cbl:648` (ED010): `MOVE -1 TO INTRTL`
- `src/base/cobol_src/BNK1CAC.cbl:649` (ED010): `GO TO ED999`
- `src/base/cobol_src/BNK1CAC.cbl:737` (ED010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CAC.cbl:738` (ED010): `MOVE 'Missing expected data.               ' TO`
- `src/base/cobol_src/BNK1CAC.cbl:740` (ED010): `MOVE 'N' TO VALID-DATA-SW`
- `src/base/cobol_src/BNK1CAC.cbl:741` (ED010): `GO TO ED999`
- `src/base/cobol_src/BNK1CAC.cbl:856` (CAD010): `STRING 'The customer data cannot be accessed, '`
- `src/base/cobol_src/BNK1CAC.cbl:870` (CAD010): `STRING 'Account record creation failed,'`
- `src/base/cobol_src/BNK1CAC.cbl:877` (CAD010): `STRING 'Account record creation failed,'`
- `src/base/cobol_src/BNK1CAC.cbl:884` (CAD010): `STRING 'Account record creation failed,'`
- `src/base/cobol_src/BNK1CAC.cbl:891` (CAD010): `STRING 'Account record creation failed,'`
- `src/base/cobol_src/BNK1CAC.cbl:912` (CAD010): `STRING 'Account record creation failed, '`
- `src/base/cobol_src/BNK1CAC.cbl:919` (CAD010): `MOVE 'The account was not created.'`
- `src/base/cobol_src/BNK1CAC.cbl:928` (CAD010): `MOVE SPACES TO MESSAGEO`
- `src/base/cobol_src/BNK1CAC.cbl:929` (CAD010): `MOVE 'The Account has been successfully created' TO`
- `src/base/cobol_src/BNK1CAC.cbl:932` (CAD010): `MOVE SUBPGM-SORTCODE          TO SRTCDO`
- `src/base/cobol_src/BNK1CAC.cbl:933` (CAD010): `MOVE SUBPGM-NUMBER            TO ACCNOO`
- `src/base/cobol_src/BNK1CAC.cbl:934` (CAD010): `MOVE SUBPGM-OPENED(1:2)       TO OPENDDO`
- `src/base/cobol_src/BNK1CAC.cbl:935` (CAD010): `MOVE SUBPGM-OPENED(3:2)       TO OPENMMO`
- `src/base/cobol_src/BNK1CAC.cbl:936` (CAD010): `MOVE SUBPGM-OPENED(5:4)       TO OPENYYO`
- `src/base/cobol_src/BNK1CAC.cbl:937` (CAD010): `MOVE SUBPGM-NEXT-STMT-DT(1:2) TO NSTMTDDO`
- `src/base/cobol_src/BNK1CAC.cbl:938` (CAD010): `MOVE SUBPGM-NEXT-STMT-DT(3:2) TO NSTMTMMO`
- `src/base/cobol_src/BNK1CAC.cbl:939` (CAD010): `MOVE SUBPGM-NEXT-STMT-DT(5:4) TO NSTMTYYO`
- `src/base/cobol_src/BNK1CAC.cbl:940` (CAD010): `MOVE SUBPGM-LAST-STMT-DT(1:2) TO LSTMDDO`
- `src/base/cobol_src/BNK1CAC.cbl:941` (CAD010): `MOVE SUBPGM-LAST-STMT-DT(3:2) TO LSTMMMO`
- `src/base/cobol_src/BNK1CAC.cbl:942` (CAD010): `MOVE SUBPGM-LAST-STMT-DT(5:4) TO LSTMYYO`
- `src/base/cobol_src/BNK1CAC.cbl:943` (CAD010): `MOVE SUBPGM-AVAIL-BAL         TO AVAILABLE-BALANCE-DISPLAY`
- `src/base/cobol_src/BNK1CAC.cbl:944` (CAD010): `MOVE SUBPGM-ACT-BAL           TO ACTUAL-BALANCE-DISPLAY`
- `src/base/cobol_src/BNK1CAC.cbl:945` (CAD010): `MOVE AVAILABLE-BALANCE-DISPLAY TO AVAILO`
- `src/base/cobol_src/BNK1CAC.cbl:946` (CAD010): `MOVE ACTUAL-BALANCE-DISPLAY   TO ACTBALO`
- `src/base/cobol_src/BNK1CAC.cbl:1041` (SM010): `EXEC CICS SEND MAP('BNK1CA')`
- `src/base/cobol_src/BNK1CAC.cbl:1051` (SM010): `IF WS-CICS-RESP NOT = DFHRESP(NORMAL)`
- `src/base/cobol_src/BNK1CAC.cbl:1052` (SM010): `INITIALIZE WS-FAIL-INFO`
- `src/base/cobol_src/BNK1CAC.cbl:1053` (SM010): `MOVE 'BNK1CAC - SM010 - SEND MAP DATAONLY FAIL '`
- `src/base/cobol_src/BNK1CAC.cbl:1055` (SM010): `MOVE WS-CICS-RESP  TO WS-CICS-RESP-DISP`
- `src/base/cobol_src/BNK1CAC.cbl:1056` (SM010): `MOVE WS-CICS-RESP2 TO WS-CICS-RESP2-DISP`
- `src/base/cobol_src/BNK1CAC.cbl:1064` (SM010): `INITIALIZE ABNDINFO-REC`
- `src/base/cobol_src/BNK1CAC.cbl:1065` (SM010): `MOVE EIBRESP    TO ABND-RESPCODE`
- `src/base/cobol_src/BNK1CAC.cbl:1066` (SM010): `MOVE EIBRESP2   TO ABND-RESP2CODE`
- `src/base/cobol_src/BNK1CAC.cbl:1070` (SM010): `EXEC CICS ASSIGN APPLID(ABND-APPLID)`
- `src/base/cobol_src/BNK1CAC.cbl:1073` (SM010): `MOVE EIBTASKN   TO ABND-TASKNO-KEY`
- `src/base/cobol_src/BNK1CAC.cbl:1074` (SM010): `MOVE EIBTRNID   TO ABND-TRANID`
- `src/base/cobol_src/BNK1CAC.cbl:1076` (SM010): `PERFORM POPULATE-TIME-DATE`
- `src/base/cobol_src/BNK1CAC.cbl:1078` (SM010): `MOVE WS-ORIG-DATE TO ABND-DATE`
- `src/base/cobol_src/BNK1CAC.cbl:1079` (SM010): `STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,`
- `src/base/cobol_src/BNK1CAC.cbl:1087` (SM010): `MOVE WS-U-TIME   TO ABND-UTIME-KEY`
- `src/base/cobol_src/BNK1CAC.cbl:1088` (SM010): `MOVE 'HBNK'      TO ABND-CODE`
- `src/base/cobol_src/BNK1CAC.cbl:1090` (SM010): `EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)`
- `src/base/cobol_src/BNK1CAC.cbl:1093` (SM010): `MOVE ZEROS      TO ABND-SQLCODE`
- `src/base/cobol_src/BNK1CAC.cbl:1095` (SM010): `STRING 'SM010 - SEND MAP DATAONLY Fail'`
- `src/base/cobol_src/BNK1CAC.cbl:1104` (SM010): `EXEC CICS LINK PROGRAM(WS-ABEND-PGM)`
- `src/base/cobol_src/BNK1CAC.cbl:1108` (SM010): `PERFORM ABEND-THIS-TASK`
- `src/base/cobol_src/BNK1CAC.cbl:1111` (SM010): `GO TO SM999`
