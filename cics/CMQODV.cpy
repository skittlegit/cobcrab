      * MQOD, the object descriptor, after IBM's CMQODV,
      * for the MQ model (rust/cobol-cics, mq.rs). Names, order and
      * values are those of IBM's MQ reference.
      * Version 1 of it: MQ reads no further.
           10 MQOD.
             15 MQOD-STRUCID           PIC X(4) VALUE 'OD  '.
             15 MQOD-VERSION           PIC S9(9) BINARY VALUE 1.
             15 MQOD-OBJECTTYPE        PIC S9(9) BINARY VALUE 1.
             15 MQOD-OBJECTNAME        PIC X(48) VALUE SPACES.
             15 MQOD-OBJECTQMGRNAME    PIC X(48) VALUE SPACES.
             15 MQOD-DYNAMICQNAME      PIC X(48) VALUE 'CSQ.*'.
             15 MQOD-ALTERNATEUSERID   PIC X(12) VALUE SPACES.
