# What the goldens cover in INQCUST

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 105 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 15 of the 16 reachable ones (2 dead: P999, GMOFH999).
- Statements run: 156 of 160.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/INQCUST.cbl:561` (AH999): `EXIT.`
- `src/base/cobol_src/INQCUST.cbl:664` (GLCV010): `MOVE 'N' TO INQCUST-INQ-SUCCESS`
- `src/base/cobol_src/INQCUST.cbl:665` (GLCV010): `MOVE '9' TO INQCUST-INQ-FAIL-CD`
- `src/base/cobol_src/INQCUST.cbl:666` (GLCV010): `GO TO GLCVE999`
