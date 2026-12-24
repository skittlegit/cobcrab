# What the goldens cover in INQACCCU

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 66 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 13 of the 14 reachable ones (2 dead: A999, GMOFH999).
- Statements run: 180 of 184.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/INQACCCU.cbl:646` (GMOFH010): `GOBACK.`
- `src/base/cobol_src/INQACCCU.cbl:665` (CFSDD010): `MOVE 'DB2 Connection lost ' TO STORM-DRAIN-CONDITION`
- `src/base/cobol_src/INQACCCU.cbl:673` (CFSDD010): `DISPLAY 'INQACCCU: Check-For-Storm-Drain-DB2: Storm '`
- `src/base/cobol_src/INQACCCU.cbl:826` (AH999): `EXIT.`
