# What the goldens cover in COPAUS2C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 13 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 2 of the 2 reachable ones.
- Statements run: 52 of 56.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:234` (FRAUD-UPDATE): `SET WS-FRD-UPDT-FAILED  TO TRUE`
- `app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:236` (FRAUD-UPDATE): `MOVE SQLCODE            TO WS-SQLCODE`
- `app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:237` (FRAUD-UPDATE): `MOVE SQLSTATE           TO WS-SQLSTATE`
- `app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:239` (FRAUD-UPDATE): `STRING ' UPDT ERROR DB2: CODE:' WS-SQLCODE`
