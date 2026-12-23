# What the goldens cover in CSUTLDTC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 18 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 3 of the 3 reachable ones.
- Statements run: 22 of 27.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/CSUTLDTC.cbl:136` (A000-MAIN): `MOVE 'Invalid Era    '    TO WS-RESULT`
- `cbl/CSUTLDTC.cbl:140` (A000-MAIN): `MOVE 'Invalid month  '    TO WS-RESULT`
- `cbl/CSUTLDTC.cbl:142` (A000-MAIN): `MOVE 'Bad Pic String '    TO WS-RESULT`
- `cbl/CSUTLDTC.cbl:146` (A000-MAIN): `MOVE 'YearInEra is 0 '    TO WS-RESULT`
- `cbl/CSUTLDTC.cbl:148` (A000-MAIN): `MOVE 'Date is invalid'    TO WS-RESULT`
