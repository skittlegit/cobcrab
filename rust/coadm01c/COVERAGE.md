# What the goldens cover in COADM01C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 52 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 8 of the 8 reachable ones.
- Statements run: 71 of 80.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COADM01C.cbl:150` (PROCESS-ENTER-KEY): `MOVE SPACES             TO WS-MESSAGE`
- `cbl/COADM01C.cbl:151` (PROCESS-ENTER-KEY): `MOVE DFHGREEN           TO ERRMSGC  OF COADM1AO`
- `cbl/COADM01C.cbl:152` (PROCESS-ENTER-KEY): `STRING 'This option '       DELIMITED BY SIZE`
- `cbl/COADM01C.cbl:157` (PROCESS-ENTER-KEY): `PERFORM SEND-MENU-SCREEN`
- `cbl/COADM01C.cbl:255` (BUILD-MENU-OPTIONS): `MOVE WS-ADMIN-OPT-TXT TO OPTN007O`
- `cbl/COADM01C.cbl:257` (BUILD-MENU-OPTIONS): `MOVE WS-ADMIN-OPT-TXT TO OPTN008O`
- `cbl/COADM01C.cbl:259` (BUILD-MENU-OPTIONS): `MOVE WS-ADMIN-OPT-TXT TO OPTN009O`
- `cbl/COADM01C.cbl:261` (BUILD-MENU-OPTIONS): `MOVE WS-ADMIN-OPT-TXT TO OPTN010O`
- `cbl/COADM01C.cbl:263` (BUILD-MENU-OPTIONS): `CONTINUE`
