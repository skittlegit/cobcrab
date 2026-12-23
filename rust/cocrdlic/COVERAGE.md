# What the goldens cover in COCRDLIC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 170 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 36 of the 36 reachable ones (5 dead: 0000-MAIN-EXIT, SEND-PLAIN-TEXT, SEND-PLAIN-TEXT-EXIT, SEND-LONG-TEXT, SEND-LONG-TEXT-EXIT).
- Statements run: 474 of 493.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `cbl/COCRDLIC.cbl:586` (0000-MAIN): `IF INPUT-ERROR`
- `cbl/COCRDLIC.cbl:587` (0000-MAIN): `MOVE WS-ERROR-MSG   TO CCARD-ERROR-MSG`
- `cbl/COCRDLIC.cbl:588` (0000-MAIN): `MOVE LIT-THISPGM     TO CDEMO-FROM-PROGRAM`
- `cbl/COCRDLIC.cbl:589` (0000-MAIN): `MOVE LIT-THISMAPSET  TO CDEMO-LAST-MAPSET`
- `cbl/COCRDLIC.cbl:590` (0000-MAIN): `MOVE LIT-THISMAP     TO CDEMO-LAST-MAP`
- `cbl/COCRDLIC.cbl:592` (0000-MAIN): `MOVE LIT-THISPGM     TO CCARD-NEXT-PROG`
- `cbl/COCRDLIC.cbl:593` (0000-MAIN): `MOVE LIT-THISMAPSET  TO CCARD-NEXT-MAPSET`
- `cbl/COCRDLIC.cbl:594` (0000-MAIN): `MOVE LIT-THISMAP     TO CCARD-NEXT-MAP`
- `cbl/COCRDLIC.cbl:597` (0000-MAIN): `GO TO COMMON-RETURN`
- `cbl/COCRDLIC.cbl:600` (0000-MAIN): `MOVE LIT-THISPGM        TO CCARD-NEXT-PROG`
- `cbl/COCRDLIC.cbl:601` (0000-MAIN): `GO TO COMMON-RETURN`
- `cbl/COCRDLIC.cbl:758` (1250-SETUP-ARRAY-ATTRIBS): `MOVE '*'               TO CRDSEL1O OF CCRDLIAO`
- `cbl/COCRDLIC.cbl:921` (1400-SETUP-MESSAGE): `SET WS-NO-INFO-MESSAGE TO TRUE`
- `cbl/COCRDLIC.cbl:1225` (9000-READ-FORWARD): `SET READ-LOOP-EXIT      TO TRUE`
- `cbl/COCRDLIC.cbl:1226` (9000-READ-FORWARD): `MOVE 'READ'              TO ERROR-OPNAME`
- `cbl/COCRDLIC.cbl:1227` (9000-READ-FORWARD): `MOVE LIT-CARD-FILE       TO ERROR-FILE`
- `cbl/COCRDLIC.cbl:1228` (9000-READ-FORWARD): `MOVE WS-RESP-CD          TO ERROR-RESP`
- `cbl/COCRDLIC.cbl:1229` (9000-READ-FORWARD): `MOVE WS-REAS-CD          TO ERROR-RESP2`
- `cbl/COCRDLIC.cbl:1230` (9000-READ-FORWARD): `MOVE WS-FILE-ERROR-MESSAGE TO WS-ERROR-MSG`
