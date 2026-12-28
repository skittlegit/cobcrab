# What the goldens cover in COPAUS0C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 199 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 20 of the 20 reachable ones.
- Statements run: 363 of 370.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:238` (MAIN-PARA): `PERFORM SEND-PAULST-SCREEN`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:604` (POPULATE-AUTH-LIST): `CONTINUE`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:659` (INITIALIZE-AUTH-DATA): `CONTINUE`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:669` (RETURN-TO-PREV-SCREEN): `MOVE 'COSGN00C' TO CDEMO-TO-PROGRAM`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:1008` (SCHEDULE-PSB): `EXEC DLI TERM`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:1011` (SCHEDULE-PSB): `EXEC DLI SCHD`
- `app-authorization-ims-db2-mq/cbl/COPAUS0C.cbl:1015` (SCHEDULE-PSB): `MOVE DIBSTAT     TO IMS-RETURN-CODE`
