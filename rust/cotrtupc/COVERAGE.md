# What the goldens cover in COTRTUPC

Measured on the original under GnuCOBOL (`cobc -ftraceall`) and the
CICS model, over the 173 golden sessions: generated from the
files the program reads, the maps it receives and the commarea it
passes, and kept when they took a path no earlier one took. The port
is checked only where a golden goes.

- Paragraphs entered: 63 of the 63 reachable ones (2 dead: 0000-MAIN-EXIT, ABEND-ROUTINE-EXIT).
- Statements run: 413 of 435.

## Statements no golden runs

No golden checks these, so translate them with extra care.

- `app-transaction-type-db2/cbl/COTRTUPC.cbl:702` (1200-EDIT-MAP-INPUTS): `CONTINUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:722` (1200-EDIT-MAP-INPUTS): `SET NO-SEARCH-CRITERIA-RECEIVED TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:802` (1205-COMPARE-OLD-NEW): `CONTINUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:808` (1205-COMPARE-OLD-NEW): `CONTINUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1018` (2000-DECIDE-ACTION): `SET TTUP-CONFIRM-DELETE                 TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1029` (2000-DECIDE-ACTION): `SET TTUP-CHANGES-OK-NOT-CONFIRMED TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1042` (2000-DECIDE-ACTION): `SET TTUP-CHANGES-NOT-OK            TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1047` (2000-DECIDE-ACTION): `CONTINUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1055` (2000-DECIDE-ACTION): `SET TTUP-CREATE-NEW-RECORD TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1066` (2000-DECIDE-ACTION): `SET TTUP-SHOW-DETAILS TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1067` (2000-DECIDE-ACTION): `IF CDEMO-FROM-TRANID    EQUAL LOW-VALUES`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1069` (2000-DECIDE-ACTION): `MOVE ZEROES       TO CDEMO-ACCT-ID`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1071` (2000-DECIDE-ACTION): `MOVE LOW-VALUES   TO CDEMO-ACCT-STATUS`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1244` (3250-SETUP-INFOMSG): `SET INFORM-FAILURE             TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1388` (3390-SETUP-INFOMSG-ATTRS): `MOVE DFHBMDAR           TO INFOMSGA OF CTRTUPAI`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1584` (9600-WRITE-PROCESSING): `SET TTUP-CHANGES-OKAYED-BUT-FAILED TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1586` (9600-WRITE-PROCESSING): `SET TTUP-SHOW-DETAILS              TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1608` (9700-INSERT-RECORD): `SET TABLE-UPDATE-FAILED            TO TRUE`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1609` (9700-INSERT-RECORD): `STRING`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1618` (9700-INSERT-RECORD): `GO TO 9700-INSERT-RECORD-EXIT`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1678` (ABEND-ROUTINE): `MOVE 'UNEXPECTED ABEND OCCURRED.' TO ABEND-MSG`
- `app-transaction-type-db2/cbl/COTRTUPC.cbl:1692` (ABEND-ROUTINE): `CANCEL`
