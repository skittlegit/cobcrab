      * MQPMO, the put-message options, after IBM's CMQPMOV,
      * for the MQ model (rust/cobol-cics, mq.rs). Names, order and
      * values are those of IBM's MQ reference.
      * Version 1 of it: MQ reads no further.
           10 MQPMO.
             15 MQPMO-STRUCID          PIC X(4) VALUE 'PMO '.
             15 MQPMO-VERSION          PIC S9(9) BINARY VALUE 1.
             15 MQPMO-OPTIONS          PIC S9(9) BINARY VALUE 0.
             15 MQPMO-TIMEOUT          PIC S9(9) BINARY VALUE -1.
             15 MQPMO-CONTEXT          PIC S9(9) BINARY VALUE 0.
             15 MQPMO-KNOWNDESTCOUNT   PIC S9(9) BINARY VALUE 0.
             15 MQPMO-UNKNOWNDESTCOUNT PIC S9(9) BINARY VALUE 0.
             15 MQPMO-INVALIDDESTCOUNT PIC S9(9) BINARY VALUE 0.
             15 MQPMO-RESOLVEDQNAME    PIC X(48) VALUE SPACES.
             15 MQPMO-RESOLVEDQMGRNAME PIC X(48) VALUE SPACES.
