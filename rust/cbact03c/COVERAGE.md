# What the goldens cover in CBACT03C

Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the
28 goldens: 26 generated from the layouts and 2 added by
exploring (600 mutated runs; a run is added when it takes a path
no earlier one took). The port is checked only where a golden goes.

- Paragraphs entered: 6 of the 6 reachable ones.
- Statements run: 49 of 64 (the generated goldens alone: 49).

## Statements no golden runs

No golden checks these, so translate them with extra care. Most
are branches for I/O failures (an OPEN or a READ that fails
other than at end of file or on a missing key), which no input
file can cause under cobc.

- cbl/CBACT03C.cbl:101 (1000-XREFFILE-GET-NEXT): `MOVE 12 TO APPL-RESULT`
- cbl/CBACT03C.cbl:110 (1000-XREFFILE-GET-NEXT): `DISPLAY 'ERROR READING XREFFILE'`
- cbl/CBACT03C.cbl:111 (1000-XREFFILE-GET-NEXT): `MOVE XREFFILE-STATUS TO IO-STATUS`
- cbl/CBACT03C.cbl:112 (1000-XREFFILE-GET-NEXT): `PERFORM 9910-DISPLAY-IO-STATUS`
- cbl/CBACT03C.cbl:113 (1000-XREFFILE-GET-NEXT): `PERFORM 9999-ABEND-PROGRAM`
- cbl/CBACT03C.cbl:142 (9000-XREFFILE-CLOSE): `ADD 12 TO ZERO GIVING APPL-RESULT`
- cbl/CBACT03C.cbl:147 (9000-XREFFILE-CLOSE): `DISPLAY 'ERROR CLOSING XREFFILE'`
- cbl/CBACT03C.cbl:148 (9000-XREFFILE-CLOSE): `MOVE XREFFILE-STATUS TO IO-STATUS`
- cbl/CBACT03C.cbl:149 (9000-XREFFILE-CLOSE): `PERFORM 9910-DISPLAY-IO-STATUS`
- cbl/CBACT03C.cbl:150 (9000-XREFFILE-CLOSE): `PERFORM 9999-ABEND-PROGRAM`
- cbl/CBACT03C.cbl:164 (9910-DISPLAY-IO-STATUS): `MOVE IO-STAT1 TO IO-STATUS-04(1:1)`
- cbl/CBACT03C.cbl:165 (9910-DISPLAY-IO-STATUS): `MOVE 0        TO TWO-BYTES-BINARY`
- cbl/CBACT03C.cbl:166 (9910-DISPLAY-IO-STATUS): `MOVE IO-STAT2 TO TWO-BYTES-RIGHT`
- cbl/CBACT03C.cbl:167 (9910-DISPLAY-IO-STATUS): `MOVE TWO-BYTES-BINARY TO IO-STATUS-0403`
- cbl/CBACT03C.cbl:168 (9910-DISPLAY-IO-STATUS): `DISPLAY 'FILE STATUS IS: NNNN' IO-STATUS-04`
