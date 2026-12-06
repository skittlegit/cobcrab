      * BMS attribute and colour constants, after IBM's DFHBMSCA, for the
      * CICS model. The characters are IBM's; compiled in ASCII they are
      * the bytes a SEND MAP's output area carries. The model only records
      * them, so their values matter only in being the same for the
      * original and its port.
       01  DFHBMSCA.
           02  DFHBMPEM  PIC X VALUE X'19'.
           02  DFHBMPNL  PIC X VALUE X'15'.
           02  DFHBMASK  PIC X VALUE '0'.
           02  DFHBMUNP  PIC X VALUE ' '.
           02  DFHBMUNN  PIC X VALUE '&'.
           02  DFHBMPRO  PIC X VALUE '-'.
           02  DFHBMBRY  PIC X VALUE 'H'.
           02  DFHBMDAR  PIC X VALUE '<'.
           02  DFHBMFSE  PIC X VALUE 'A'.
           02  DFHBMPRF  PIC X VALUE '/'.
           02  DFHBMASF  PIC X VALUE '1'.
           02  DFHBMASB  PIC X VALUE '8'.
           02  DFHBMEOF  PIC X VALUE X'80'.
           02  DFHBMDET  PIC X VALUE LOW-VALUE.
           02  DFHDFCOL  PIC X VALUE LOW-VALUE.
           02  DFHBLUE   PIC X VALUE '1'.
           02  DFHRED    PIC X VALUE '2'.
           02  DFHPINK   PIC X VALUE '3'.
           02  DFHGREEN  PIC X VALUE '4'.
           02  DFHTURQ   PIC X VALUE '5'.
           02  DFHYELLO  PIC X VALUE '6'.
           02  DFHNEUTR  PIC X VALUE '7'.
           02  DFHBASE   PIC X VALUE LOW-VALUE.
           02  DFHDFHI   PIC X VALUE LOW-VALUE.
           02  DFHBLINK  PIC X VALUE '1'.
           02  DFHREVRS  PIC X VALUE '2'.
           02  DFHUNDLN  PIC X VALUE '4'.
           02  DFHDFT    PIC X VALUE X'FF'.
