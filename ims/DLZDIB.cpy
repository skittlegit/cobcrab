      * The DL/I interface block, which IBM's CICS translator adds to a
      * program with EXEC DLI, as IBM's IMS application programming guide
      * for EXEC DLI describes it. The model sets DIBSTAT alone.
       01  DLZDIB.
           05  DIBVER          PIC X(2) VALUE SPACES.
           05  DIBSTAT         PIC X(2) VALUE SPACES.
           05  DIBSEGM         PIC X(8) VALUE SPACES.
           05  DIBFIL01        PIC X VALUE SPACES.
           05  DIBFIL02        PIC X VALUE SPACES.
           05  DIBSEGLV        PIC X(2) VALUE SPACES.
           05  DIBKFBL         PIC S9(4) COMP VALUE 0.
           05  DIBDBDNM        PIC X(8) VALUE SPACES.
           05  DIBDBORG        PIC X(8) VALUE SPACES.
           05  DIBFIL03        PIC X(6) VALUE SPACES.
