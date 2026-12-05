      * A record exercising every clause the layout supports.
       01  SAMPLE-RECORD.
           05  REC-TYPE                PIC X(01).
               88  REC-IS-ITEM         VALUE 'I'.
               88  REC-IS-NOTE         VALUES ARE 'N' 'M'.
           05  REC-STAMP               PIC X(10).
           05  REC-STAMP-R REDEFINES REC-STAMP.
               10  REC-YEAR            PIC 9(4).
               10  FILLER              PIC X.
               10  REC-MONTH           PIC 99.
               10  FILLER              PIC X(3).
           05  REC-SEQ                 PIC 9(9) COMP.
           05  REC-BODY                PIC X(40).
           05  REC-ITEM REDEFINES REC-BODY.
               10  ITEM-QTY            PIC S9(5) COMP-3.
               10  ITEM-PRICE          PIC S9(7)V99 USAGE IS
                                       COMPUTATIONAL-3.
               10  ITEM-TOTAL          PIC S9(9)V99.
               10  ITEM-TAGS OCCURS 3 TIMES.
                   15  ITEM-TAG        PIC X(4).
                   15  ITEM-WEIGHT     PIC 9V9 BINARY.
               10  FILLER              PIC X(3).
           05  FILLER                  PIC X(08).
