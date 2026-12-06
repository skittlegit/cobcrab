      ******************************************************************
      * MVSWAIT, CardDemo's wait routine, as a COBOL model for the
      * cobcrab oracle. The original is assembler (app/asm/MVSWAIT.asm):
      * it loads the fullword it is passed (lines 20-22) and waits that
      * many hundredths of a second (STIMER WAIT, line 23 and
      * app/maclib/ASMWAIT.mac). It has no other effect a COBOL caller
      * can see (line 25 changes a byte of the caller's save area after
      * the registers are restored).
      *
      * The model does not wait. It appends one line to the call log
      * (CALLS): MVSWAIT|<the fullword in hex>, so the goldens record
      * each wait asked for and a port must ask for the same.
      *
      * Modelled from CardDemo, Copyright Amazon.com, Inc. or its
      * affiliates, licensed under the Apache License, Version 2.0.
      ******************************************************************
       IDENTIFICATION DIVISION.
       PROGRAM-ID. MVSWAIT.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OPTIONAL CALL-LOG ASSIGN TO CALLS
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD  CALL-LOG.
       01  CALL-LINE                 PIC X(16).
       LINKAGE SECTION.
       01  DELAY                     PIC X(4).
       PROCEDURE DIVISION USING DELAY.
           OPEN EXTEND CALL-LOG
           STRING 'MVSWAIT|' FUNCTION HEX-OF(DELAY)
               DELIMITED BY SIZE INTO CALL-LINE
           WRITE CALL-LINE
           CLOSE CALL-LOG
           GOBACK.
