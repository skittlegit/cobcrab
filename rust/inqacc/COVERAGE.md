# What the goldens cover in INQACC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 47 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 15 of the 16 reachable ones (2 dead: A999, GMOFH999).
- Statements run: 221 of 225.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/INQACC.cbl:587` (GMOFH010): `GOBACK.`
- `src/base/cobol_src/INQACC.cbl:607` (CFSDCD010): `MOVE 'DB2 Connection lost ' TO STORM-DRAIN-CONDITION`
- `src/base/cobol_src/INQACC.cbl:617` (CFSDCD010): `DISPLAY 'INQACC: Check-For-Storm-Drain-DB2: Storm '`
- `src/base/cobol_src/INQACC.cbl:822` (AH999): `EXIT.`
