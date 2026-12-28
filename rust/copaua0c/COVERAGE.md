# What the goldens cover in COPAUA0C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 141 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 41 of the 41 reachable ones (2 dead: 9500-EXIT, 9990-EXIT).
- Statements run: 333 of 342.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:299` (1200-SCHEDULE-PSB): `EXEC DLI TERM`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:302` (1200-SCHEDULE-PSB): `EXEC DLI SCHD`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:306` (1200-SCHEDULE-PSB): `MOVE DIBSTAT     TO IMS-RETURN-CODE`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:340` (2000-MAIN-PROCESS): `SET  WS-LOOP-END             TO TRUE`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:708` (6000-MAKE-DECISION): `MOVE '4200'         TO PA-RL-AUTH-RESP-REASON`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:710` (6000-MAKE-DECISION): `MOVE '4300'         TO PA-RL-AUTH-RESP-REASON`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:712` (6000-MAKE-DECISION): `MOVE '5100'         TO PA-RL-AUTH-RESP-REASON`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:714` (6000-MAKE-DECISION): `MOVE '5200'         TO PA-RL-AUTH-RESP-REASON`
- `app-authorization-ims-db2-mq/cbl/COPAUA0C.cbl:716` (6000-MAKE-DECISION): `MOVE '9000'         TO PA-RL-AUTH-RESP-REASON`
