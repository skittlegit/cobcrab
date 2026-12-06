# What the goldens cover in COBSWAIT

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
25 goldens: 25 generated from the layouts and 0 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 1 of the 1 reachable ones.
- Statements run: 4 of 4 (the generated goldens alone: 4).
