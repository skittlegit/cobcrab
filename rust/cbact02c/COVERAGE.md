# What the goldens cover in CBACT02C

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
28 goldens: 26 generated from the layouts and 2 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 6 of the 6 reachable ones.
- Statements run: 48 of 63 (the generated goldens alone: 48).

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- cbl/CBACT02C.cbl:101 (1000-CARDFILE-GET-NEXT): `MOVE 12 TO APPL-RESULT`
- cbl/CBACT02C.cbl:110 (1000-CARDFILE-GET-NEXT): `DISPLAY 'ERROR READING CARDFILE'`
- cbl/CBACT02C.cbl:111 (1000-CARDFILE-GET-NEXT): `MOVE CARDFILE-STATUS TO IO-STATUS`
- cbl/CBACT02C.cbl:112 (1000-CARDFILE-GET-NEXT): `PERFORM 9910-DISPLAY-IO-STATUS`
- cbl/CBACT02C.cbl:113 (1000-CARDFILE-GET-NEXT): `PERFORM 9999-ABEND-PROGRAM`
- cbl/CBACT02C.cbl:142 (9000-CARDFILE-CLOSE): `ADD 12 TO ZERO GIVING APPL-RESULT`
- cbl/CBACT02C.cbl:147 (9000-CARDFILE-CLOSE): `DISPLAY 'ERROR CLOSING CARDFILE'`
- cbl/CBACT02C.cbl:148 (9000-CARDFILE-CLOSE): `MOVE CARDFILE-STATUS TO IO-STATUS`
- cbl/CBACT02C.cbl:149 (9000-CARDFILE-CLOSE): `PERFORM 9910-DISPLAY-IO-STATUS`
- cbl/CBACT02C.cbl:150 (9000-CARDFILE-CLOSE): `PERFORM 9999-ABEND-PROGRAM`
- cbl/CBACT02C.cbl:164 (9910-DISPLAY-IO-STATUS): `MOVE IO-STAT1 TO IO-STATUS-04(1:1)`
- cbl/CBACT02C.cbl:165 (9910-DISPLAY-IO-STATUS): `MOVE 0        TO TWO-BYTES-BINARY`
- cbl/CBACT02C.cbl:166 (9910-DISPLAY-IO-STATUS): `MOVE IO-STAT2 TO TWO-BYTES-RIGHT`
- cbl/CBACT02C.cbl:167 (9910-DISPLAY-IO-STATUS): `MOVE TWO-BYTES-BINARY TO IO-STATUS-0403`
- cbl/CBACT02C.cbl:168 (9910-DISPLAY-IO-STATUS): `DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04`
