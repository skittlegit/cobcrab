# What the goldens cover in ABNDPROC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 11 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 2 of the 2 reachable ones (2 dead: A999, GMOOH999).
- Statements run: 10 of 11.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `src/base/cobol_src/ABNDPROC.cbl:173` (GMOOH010): `GOBACK.`
