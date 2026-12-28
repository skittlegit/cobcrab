# What the goldens cover in PAUDBLOD

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
38 goldens: 29 generated from the layouts and 9 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 16 of the 16 reachable ones (1 dead: 9999-EXIT).
- Statements run: 79 of 86 (the generated goldens alone: 78).

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:235 (2000-READ-ROOT-SEG-FILE): `DISPLAY 'ERROR READING ROOT SEG INFILE'`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:287 (3000-READ-CHILD-SEG-FILE): `DISPLAY 'ERROR READING CHILD SEG INFILE'`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:311 (3100-INSERT-CHILD-SEG): `DISPLAY 'ROOT GU CALL FAIL:' PAUT-PCB-STATUS`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:312 (3100-INSERT-CHILD-SEG): `DISPLAY 'KFB AREA IN CHILD:' PAUT-KEYFB`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:313 (3100-INSERT-CHILD-SEG): `PERFORM 9999-ABEND`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:348 (4000-FILE-CLOSE): `DISPLAY 'ERROR IN CLOSING 1ST FILE:'WS-INFIL1-STATUS`
- app-authorization-ims-db2-mq/cbl/PAUDBLOD.CBL:355 (4000-FILE-CLOSE): `DISPLAY 'ERROR IN CLOSING 2ND FILE:'WS-INFIL2-STATUS`
