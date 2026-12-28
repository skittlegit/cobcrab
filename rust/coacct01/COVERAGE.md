# What the goldens cover in COACCT01

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 88 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 13 of the 13 reachable ones.
- Statements run: 199 of 205.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-vsam-mq/cbl/COACCT01.cbl:550` (8000-TERMINATION): `GOBACK.`
- `app-vsam-mq/cbl/COACCT01.cbl:590` (5100-CLOSE-OUTPUT-QUEUE): `MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE`
- `app-vsam-mq/cbl/COACCT01.cbl:591` (5100-CLOSE-OUTPUT-QUEUE): `MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE`
- `app-vsam-mq/cbl/COACCT01.cbl:592` (5100-CLOSE-OUTPUT-QUEUE): `MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME`
- `app-vsam-mq/cbl/COACCT01.cbl:593` (5100-CLOSE-OUTPUT-QUEUE): `MOVE 'MQCLOSE ERR'     TO MQ-APPL-RETURN-MESSAGE`
- `app-vsam-mq/cbl/COACCT01.cbl:594` (5100-CLOSE-OUTPUT-QUEUE): `PERFORM 8000-TERMINATION`
