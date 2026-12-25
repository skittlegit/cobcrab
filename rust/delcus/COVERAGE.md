# What the goldens cover in DELCUS

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 100 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 14 of the 14 reachable ones (2 dead: A999, GMOFH999).
- Statements run: 138 of 138.
