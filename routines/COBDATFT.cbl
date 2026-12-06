      ******************************************************************
      * COBDATFT, CardDemo's date-format routine, as a COBOL model for
      * the cobcrab oracle. The original is assembler
      * (app/asm/COBDATFT.asm, its record app/maclib/COCDATFT.mac), which
      * GnuCOBOL cannot run; each step below cites the line it models.
      *
      * Before it runs, it appends one line to the call log (CALLS):
      * COBDATFT|<the record's bytes in hex>, so the goldens record each
      * call and a port must make the same calls with the same record.
      *
      * Modelled from CardDemo, Copyright Amazon.com, Inc. or its
      * affiliates, licensed under the Apache License, Version 2.0.
      ******************************************************************
       IDENTIFICATION DIVISION.
       PROGRAM-ID. COBDATFT.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OPTIONAL CALL-LOG ASSIGN TO CALLS
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD  CALL-LOG.
       01  CALL-LINE                 PIC X(169).
       LINKAGE SECTION.
      * COCDATFT.mac:18-23
       01  COREC.
           05  COINTYPE              PIC X.
           05  COINPDT               PIC X(20).
           05  COOUTYPE              PIC X.
           05  COOUTDT               PIC X(20).
           05  COERMSG               PIC X(38).
       PROCEDURE DIVISION USING COREC.
           OPEN EXTEND CALL-LOG
           STRING 'COBDATFT|' FUNCTION HEX-OF(COREC)
               DELIMITED BY SIZE INTO CALL-LINE
           WRITE CALL-LINE
           CLOSE CALL-LOG
      * COBDATFT.asm:30-34
           EVALUATE COINTYPE
               WHEN '1'
                   PERFORM VALIDIN1
               WHEN '2'
                   PERFORM VALIDIN2
               WHEN OTHER
                   PERFORM GOTOERR
           END-EVALUATE
           GOBACK.
      * COBDATFT.asm:35-45: YYYYMMDD in, YYYY-MM-DD out. CLC with a
      * one-byte literal compares one byte.
       VALIDIN1.
           IF COINPDT(5:1) = '-' OR COOUTYPE = '2'
               PERFORM GOTOERR
           ELSE
               MOVE COINPDT(1:4) TO COOUTDT(1:4)
               MOVE '-'          TO COOUTDT(5:1)
               MOVE COINPDT(5:2) TO COOUTDT(6:2)
               MOVE '-'          TO COOUTDT(8:1)
               MOVE COINPDT(7:2) TO COOUTDT(9:2)
           END-IF.
      * COBDATFT.asm:46-54: YYYY-MM-DD in, YYYYMMDD out (the check for
      * the dash, lines 47-48, is commented out in the original).
       VALIDIN2.
           IF COOUTYPE = '1'
               PERFORM GOTOERR
           ELSE
               MOVE COINPDT(1:4) TO COOUTDT(1:4)
               MOVE COINPDT(6:2) TO COOUTDT(5:2)
               MOVE COINPDT(9:2) TO COOUTDT(7:2)
           END-IF.
      * COBDATFT.asm:55-56. MVC takes the length of COERMSG (38 bytes)
      * from a 13-byte literal: the original copies 25 bytes of whatever
      * follows the literal pool. The model pads with spaces.
       GOTOERR.
           MOVE 'INVALID INPUT' TO COERMSG.
