# What the goldens cover in COCRDSLC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 117 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 30 of the 30 reachable ones (6 dead: 0000-MAIN-EXIT, 9150-GETCARD-BYACCT, 9150-GETCARD-BYACCT-EXIT, SEND-LONG-TEXT, SEND-LONG-TEXT-EXIT, SEND-PLAIN-TEXT-EXIT).
- Statements run: 238 of 245.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COCRDSLC.cbl:386` (0000-MAIN): `IF INPUT-ERROR`
- `cbl/COCRDSLC.cbl:387` (0000-MAIN): `MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG`
- `cbl/COCRDSLC.cbl:388` (0000-MAIN): `PERFORM 1000-SEND-MAP`
- `cbl/COCRDSLC.cbl:390` (0000-MAIN): `GO TO COMMON-RETURN`
- `cbl/COCRDSLC.cbl:554` (1300-SETUP-SCREEN-ATTRS): `MOVE DFHBMDAR           TO INFOMSGC OF CCRDSLAO`
- `cbl/COCRDSLC.cbl:860` (ABEND-ROUTINE): `MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG`
- `cbl/COCRDSLC.cbl:872` (ABEND-ROUTINE): `CANCEL`
