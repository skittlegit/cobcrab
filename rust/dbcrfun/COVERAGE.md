# What the goldens cover in DBCRFUN

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 51 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 13 of the 14 reachable ones (2 dead: A999, GMOOH999).
- Statements run: 142 of 146.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/DBCRFUN.cbl:662` (GMOOH010): `GOBACK.`
- `src/base/cobol_src/DBCRFUN.cbl:678` (CFSDD010): `MOVE 'DB2 Connection lost ' TO STORM-DRAIN-CONDITION`
- `src/base/cobol_src/DBCRFUN.cbl:686` (CFSDD010): `DISPLAY 'DBCRFUN: Check-For-Storm-Drain-DB2: Storm '`
- `src/base/cobol_src/DBCRFUN.cbl:843` (AH999): `EXIT.`
