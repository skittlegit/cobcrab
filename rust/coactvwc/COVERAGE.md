# What the goldens cover in COACTVWC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 102 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 32 of the 32 reachable ones (5 dead: 0000-MAIN-EXIT, 0000-MAIN-EXIT, SEND-PLAIN-TEXT-EXIT, SEND-LONG-TEXT, SEND-LONG-TEXT-EXIT).
- Statements run: 261 of 270.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COACTVWC.cbl:387` (0000-MAIN): `IF INPUT-ERROR`
- `cbl/COACTVWC.cbl:388` (0000-MAIN): `MOVE WS-RETURN-MSG  TO CCARD-ERROR-MSG`
- `cbl/COACTVWC.cbl:389` (0000-MAIN): `PERFORM 1000-SEND-MAP`
- `cbl/COACTVWC.cbl:391` (0000-MAIN): `GO TO COMMON-RETURN`
- `cbl/COACTVWC.cbl:568` (1300-SETUP-SCREEN-ATTRS): `MOVE DFHBMDAR           TO INFOMSGC OF CACTVWAO`
- `cbl/COACTVWC.cbl:705` (9000-READ-ACCT): `GO TO 9000-READ-ACCT-EXIT`
- `cbl/COACTVWC.cbl:714` (9000-READ-ACCT): `GO TO 9000-READ-ACCT-EXIT`
- `cbl/COACTVWC.cbl:919` (ABEND-ROUTINE): `MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG`
- `cbl/COACTVWC.cbl:931` (ABEND-ROUTINE): `CANCEL`
