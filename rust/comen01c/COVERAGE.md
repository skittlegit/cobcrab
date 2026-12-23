# What the goldens cover in COMEN01C

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 33 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 7 of the 7 reachable ones.
- Statements run: 82 of 91.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COMEN01C.cbl:138` (PROCESS-ENTER-KEY): `SET ERR-FLG-ON          TO TRUE`
- `cbl/COMEN01C.cbl:139` (PROCESS-ENTER-KEY): `MOVE SPACES             TO WS-MESSAGE`
- `cbl/COMEN01C.cbl:140` (PROCESS-ENTER-KEY): `MOVE 'No access - Admin Only option... ' TO`
- `cbl/COMEN01C.cbl:142` (PROCESS-ENTER-KEY): `PERFORM SEND-MENU-SCREEN`
- `cbl/COMEN01C.cbl:170` (PROCESS-ENTER-KEY): `MOVE SPACES             TO WS-MESSAGE`
- `cbl/COMEN01C.cbl:171` (PROCESS-ENTER-KEY): `MOVE DFHGREEN           TO ERRMSGC  OF COMEN1AO`
- `cbl/COMEN01C.cbl:172` (PROCESS-ENTER-KEY): `STRING 'This option '       DELIMITED BY SIZE`
- `cbl/COMEN01C.cbl:298` (BUILD-MENU-OPTIONS): `MOVE WS-MENU-OPT-TXT TO OPTN012O`
- `cbl/COMEN01C.cbl:300` (BUILD-MENU-OPTIONS): `CONTINUE`
