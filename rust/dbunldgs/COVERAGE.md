# What the goldens cover in DBUNLDGS

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
34 goldens: 27 generated from the layouts and 7 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 14 of the 14 reachable ones (1 dead: 9999-EXIT).
- Statements run: 65 of 65 (the generated goldens alone: 59).
