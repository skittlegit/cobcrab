      * A batch program for the assess tests: reads a file loaded by
      * IDCAMS REPRO, calls a subprogram, has dead paragraphs, an unused
      * record and a NEXT SENTENCE that leaves its loop.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. MAINPGM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-FILE ASSIGN TO INFILE
               ORGANIZATION IS SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD  IN-FILE.
       01  IN-REC                 PIC X(20).
       WORKING-STORAGE SECTION.
       COPY RECLAY.
       01  WS-EOF                 PIC X VALUE 'N'.
       01  WS-TOTAL               PIC S9(7)V99 VALUE 0.
       01  WS-UNUSED              PIC X(10).
       01  WS-FLAGS.
           05  FILLER             PIC X VALUE 'N'.
               88  WS-DONE        VALUE 'Y'.
       LINKAGE SECTION.
       01  LK-PARM.
           05  LK-LEN             PIC S9(4) COMP.
           05  LK-TEXT            PIC X(10).
       PROCEDURE DIVISION USING LK-PARM.
       0000-MAIN.
           OPEN INPUT IN-FILE
           PERFORM UNTIL WS-EOF = 'Y'
               PERFORM 1000-READ
               IF WS-EOF = 'Y'
                   NEXT SENTENCE
               END-IF
               COMPUTE WS-TOTAL = WS-TOTAL + REC-AMT * 2
           END-PERFORM.
           CALL 'SUBPGM'.
           CLOSE IN-FILE.
           DISPLAY WS-TOTAL.
           GOBACK.
       1000-READ.
           READ IN-FILE INTO REC-LAYOUT
               AT END MOVE 'Y' TO WS-EOF
           END-READ.
       8000-DEAD.
           PERFORM 9000-ALSO-DEAD.
       9000-ALSO-DEAD.
           DISPLAY 'NEVER'.
