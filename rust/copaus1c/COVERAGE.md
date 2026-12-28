# What the goldens cover in COPAUS1C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 118 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 15 of the 15 reachable ones.
- Statements run: 187 of 193.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:325` (POPULATE-AUTH-DETAILS): `MOVE PA-AUTH-RESP-REASON        TO AUTHRSNO`
- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:326` (POPULATE-AUTH-DETAILS): `MOVE '-'                        TO AUTHRSNO(5:1)`
- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:327` (POPULATE-AUTH-DETAILS): `MOVE DECL-DESC(WS-DECL-RSN-IDX) TO AUTHRSNO(6:)`
- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:581` (SCHEDULE-PSB): `EXEC DLI TERM`
- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:584` (SCHEDULE-PSB): `EXEC DLI SCHD`
- `app-authorization-ims-db2-mq/cbl/COPAUS1C.cbl:588` (SCHEDULE-PSB): `MOVE DIBSTAT     TO IMS-RETURN-CODE`
