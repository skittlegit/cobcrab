# What the goldens cover in CODATE01

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 50 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 13 of the 13 reachable ones.
- Statements run: 176 of 182.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-vsam-mq/cbl/CODATE01.cbl:454` (8000-TERMINATION): `GOBACK.`
- `app-vsam-mq/cbl/CODATE01.cbl:494` (5100-CLOSE-OUTPUT-QUEUE): `MOVE MQ-CONDITION-CODE TO MQ-APPL-CONDITION-CODE`
- `app-vsam-mq/cbl/CODATE01.cbl:495` (5100-CLOSE-OUTPUT-QUEUE): `MOVE MQ-REASON-CODE    TO MQ-APPL-REASON-CODE`
- `app-vsam-mq/cbl/CODATE01.cbl:496` (5100-CLOSE-OUTPUT-QUEUE): `MOVE INPUT-QUEUE-NAME  TO MQ-APPL-QUEUE-NAME`
- `app-vsam-mq/cbl/CODATE01.cbl:497` (5100-CLOSE-OUTPUT-QUEUE): `MOVE 'MQCLOSE ERR'     TO MQ-APPL-RETURN-MESSAGE`
- `app-vsam-mq/cbl/CODATE01.cbl:498` (5100-CLOSE-OUTPUT-QUEUE): `PERFORM 8000-TERMINATION`
