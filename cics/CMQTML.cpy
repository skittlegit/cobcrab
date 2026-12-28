      * MQTM, the trigger message, after IBM's CMQTML,
      * for the MQ model (rust/cobol-cics, mq.rs). Names, order and
      * values are those of IBM's MQ reference.
      * Without initial values, as IBM's L members are.
           10 MQTM.
             15 MQTM-STRUCID           PIC X(4).
             15 MQTM-VERSION           PIC S9(9) BINARY.
             15 MQTM-QNAME             PIC X(48).
             15 MQTM-PROCESSNAME       PIC X(48).
             15 MQTM-TRIGGERDATA       PIC X(64).
             15 MQTM-APPLTYPE          PIC S9(9) BINARY.
             15 MQTM-APPLID            PIC X(256).
             15 MQTM-ENVDATA           PIC X(128).
             15 MQTM-USERDATA          PIC X(128).
