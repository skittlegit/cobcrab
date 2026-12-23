# What the goldens cover in COBTUPDT

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
55 goldens: 27 generated from the layouts and 28 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 9 of the 9 reachable ones.
- Statements run: 57 of 58 (the generated goldens alone: 25).

## Comparisons on input data

Branch coverage cannot tell `<` from `<=`; these goldens put each
comparison of input fields on its boundary (equal, one below, one
above, negative zero) while it runs:

- app-transaction-type-db2/cbl/COBTUPDT.cbl:110: `INPUT-REC-TYPE = 'A'`: above, below, equal
- app-transaction-type-db2/cbl/COBTUPDT.cbl:110: `INPUT-REC-TYPE = 'U'`: above, below, equal
- app-transaction-type-db2/cbl/COBTUPDT.cbl:110: `INPUT-REC-TYPE = 'D'`: above, below, equal
- app-transaction-type-db2/cbl/COBTUPDT.cbl:110: `INPUT-REC-TYPE = '*'`: above, below, equal

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- app-transaction-type-db2/cbl/COBTUPDT.cbl:87 (0001-OPEN-FILES): `DISPLAY 'OPEN FILE NOT OK'`
