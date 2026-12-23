# What the goldens cover in COTRTLIC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 217 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 59 of the 59 reachable ones (4 dead: 0000-MAIN-EXIT, SEND-PLAIN-TEXT, SEND-PLAIN-TEXT-EXIT, SEND-LONG-TEXT-EXIT).
- Statements run: 601 of 627.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-transaction-type-db2/cbl/COTRTLIC.cbl:690` (0000-MAIN): `GO TO COMMON-RETURN`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:993` (1210-EDIT-ARRAY): `INITIALIZE                 WS-EDIT-SELECT-FLAGS`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:994` (1210-EDIT-ARRAY): `GO TO 1210-EDIT-ARRAY-EXIT`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1455` (2400-SETUP-SCREEN-ATTRS): `MOVE LOW-VALUES       TO TRTYPEO OF CTRTLIAO`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1554` (2500-SETUP-MESSAGE): `SET WS-NO-INFO-MESSAGE         TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1684` (8000-READ-FORWARD): `SET READ-LOOP-EXIT      TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1685` (8000-READ-FORWARD): `IF WS-RETURN-MSG-OFF`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1686` (8000-READ-FORWARD): `MOVE 'C-TR-TYPE-FORWARD fetch'`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1689` (8000-READ-FORWARD): `PERFORM 9999-FORMAT-DB2-MESSAGE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1709` (8000-READ-FORWARD): `SET READ-LOOP-EXIT             TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1710` (8000-READ-FORWARD): `SET WS-DB2-ERROR               TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1711` (8000-READ-FORWARD): `IF WS-RETURN-MSG-OFF`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1712` (8000-READ-FORWARD): `MOVE 'C-TR-TYPE-FORWARD close'`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1715` (8000-READ-FORWARD): `PERFORM 9999-FORMAT-DB2-MESSAGE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1881` (9200-UPDATE-RECORD): `SET CA-UPDATE-REQUESTED           TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1882` (9200-UPDATE-RECORD): `IF WS-RETURN-MSG-OFF`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1883` (9200-UPDATE-RECORD): `MOVE 'Update failed with'`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1885` (9200-UPDATE-RECORD): `PERFORM 9999-FORMAT-DB2-MESSAGE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1888` (9200-UPDATE-RECORD): `GO TO 9200-UPDATE-RECORD-EXIT`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1983` (9450-CLOSE-FORWARD-CURSOR): `SET WS-DB2-ERROR        TO TRUE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1984` (9450-CLOSE-FORWARD-CURSOR): `IF WS-RETURN-MSG-OFF`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1985` (9450-CLOSE-FORWARD-CURSOR): `MOVE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:1988` (9450-CLOSE-FORWARD-CURSOR): `PERFORM 9999-FORMAT-DB2-MESSAGE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:2041` (9550-CLOSE-BACK-CURSOR): `MOVE`
- `app-transaction-type-db2/cbl/COTRTLIC.cbl:2044` (9550-CLOSE-BACK-CURSOR): `PERFORM 9999-FORMAT-DB2-MESSAGE`
- `app-transaction-type-db2/cpy/CSDB2RPY.cpy:68` (9999-FORMAT-DB2-MESSAGE): `CONTINUE`
