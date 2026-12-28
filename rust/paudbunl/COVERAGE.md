# What the goldens cover in PAUDBUNL

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
37 goldens: 27 generated from the layouts and 10 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 10 of the 10 reachable ones (1 dead: 9999-EXIT).
- Statements run: 65 of 71 (the generated goldens alone: 62).

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:190 (1000-INITIALIZE): `DISPLAY 'ERROR IN OPENING OPFILE1:' WS-OUTFL1-STATUS`
- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:191 (1000-INITIALIZE): `PERFORM 9999-ABEND`
- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:198 (1000-INITIALIZE): `DISPLAY 'ERROR IN OPENING OPFILE2:' WS-OUTFL2-STATUS`
- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:199 (1000-INITIALIZE): `PERFORM 9999-ABEND`
- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:296 (4000-FILE-CLOSE): `DISPLAY 'ERROR IN CLOSING 1ST FILE:'WS-OUTFL1-STATUS`
- app-authorization-ims-db2-mq/cbl/PAUDBUNL.CBL:303 (4000-FILE-CLOSE): `DISPLAY 'ERROR IN CLOSING 2ND FILE:'WS-OUTFL2-STATUS`
