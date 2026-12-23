      * The SQL communication area, as IBM's Db2 for z/OS SQL reference
      * describes it. IBM declares its binary items COMP-5, which on z/OS
      * is big-endian; they are COMP here so that cobc keeps those bytes.
       01  SQLCA.
           05  SQLCAID         PIC X(8).
           05  SQLCABC         PIC S9(9) COMP.
           05  SQLCODE         PIC S9(9) COMP.
           05  SQLERRM.
               49  SQLERRML    PIC S9(4) COMP.
               49  SQLERRMC    PIC X(70).
           05  SQLERRP         PIC X(8).
           05  SQLERRD         PIC S9(9) COMP OCCURS 6 TIMES.
           05  SQLWARN.
               10  SQLWARN0    PIC X.
               10  SQLWARN1    PIC X.
               10  SQLWARN2    PIC X.
               10  SQLWARN3    PIC X.
               10  SQLWARN4    PIC X.
               10  SQLWARN5    PIC X.
               10  SQLWARN6    PIC X.
               10  SQLWARN7    PIC X.
           05  SQLEXT.
               10  SQLWARN8    PIC X.
               10  SQLWARN9    PIC X.
               10  SQLWARNA    PIC X.
               10  SQLSTATE    PIC X(5).
