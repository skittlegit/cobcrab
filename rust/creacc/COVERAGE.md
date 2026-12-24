# What the goldens cover in CREACC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 121 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 22 of the 22 reachable ones (2 dead: P999, GMOFH999).
- Statements run: 290 of 290.
