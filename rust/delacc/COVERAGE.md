# What the goldens cover in DELACC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 15 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 12 of the 12 reachable ones (2 dead: A999, GMOFH999).
- Statements run: 132 of 132.
