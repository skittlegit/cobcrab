      * MQGMO, the get-message options, after IBM's CMQGMOV,
      * for the MQ model (rust/cobol-cics, mq.rs). Names, order and
      * values are those of IBM's MQ reference.
      * Version 1 of it: MQ reads no further.
           10 MQGMO.
             15 MQGMO-STRUCID          PIC X(4) VALUE 'GMO '.
             15 MQGMO-VERSION          PIC S9(9) BINARY VALUE 1.
             15 MQGMO-OPTIONS          PIC S9(9) BINARY VALUE 0.
             15 MQGMO-WAITINTERVAL     PIC S9(9) BINARY VALUE 0.
             15 MQGMO-SIGNAL1          PIC S9(9) BINARY VALUE 0.
             15 MQGMO-SIGNAL2          PIC S9(9) BINARY VALUE 0.
             15 MQGMO-RESOLVEDQNAME    PIC X(48) VALUE SPACES.
