# What the goldens cover in CBPAUP0C

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
43 goldens: 25 generated from the layouts and 18 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 15 of the 16 reachable ones (1 dead: 9999-EXIT).
- Statements run: 105 of 109 (the generated goldens alone: 86).

## Comparisons on input data

Branch coverage cannot tell `<` from `<=`; these goldens put each
comparison of input fields on its boundary (equal, one below, one
above, negative zero) while it runs:

- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:156: `PA-APPROVED-AUTH-CNT <= '0'`: above, below, equal
- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:156: `PA-APPROVED-AUTH-CNT <= '0'`: above, below, equal
- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:287: `PA-AUTH-RESP-CODE = '00'`: above, below, equal

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:341 (6000-DELETE-AUTH-SUMMARY): `ADD 1                     TO WS-NO-SUMRY-DELETED`
- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:349 (6000-EXIT): `EXIT.`
- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:366 (9000-TAKE-CHECKPOINT): `DISPLAY 'CHKP FAILED: DIBSTAT - ' DIBSTAT`
- app-authorization-ims-db2-mq/cbl/CBPAUP0C.cbl:369 (9000-TAKE-CHECKPOINT): `PERFORM 9999-ABEND`
