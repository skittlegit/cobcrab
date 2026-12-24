# What the goldens cover in UPDACC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 13 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 4 of the 4 reachable ones (5 dead: A999, GMOOH999, POPULATE-TIME-DATE, PTD010, PTD999).
- Statements run: 53 of 53.
