//! DELCUS, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/DELCUS.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source; those that are only
//! EXIT, and those nothing performs, are left out. Each EXEC CICS is a call on
//! `self.cics`; a command that ends the task (RETURN, an XCTL that
//! works, ABEND, a condition not handled) returns `Err(Leave)`.

pub mod generated;

use cbsa::{binary, processed, report, resps, signed, INSERT_PROCTRAN, PROCTRAN};
use cobol_cics::{hosts, resp};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::Decimal;
use cobol_record::runtime::{digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;
use std::cmp::Ordering;

const FILE: &[u8] = b"CUSTOMER";

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run DELCUS in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<261>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"DELCUS", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/DELCUS.cbl:245`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// A command, again after three seconds while the file is out of reach
    /// (SYSIDERR), 100 times at most.
    fn retried(&mut self, command: impl Fn(&mut Self) -> i32) -> Result<i32, Leave> {
        let mut resp = command(self);
        for _ in 0..100 {
            if resp != resp::SYSIDERR {
                break;
            }
            let delayed = self.cics.delay(b"3");
            self.cics.unhandled(delayed)?;
            resp = command(self);
        }
        Ok(resp)
    }

    /// Write down that the customer's record cannot be read or deleted, say
    /// so, and abend.
    fn give_up(&mut self, resp: i32, code: &[u8], what: &[u8], said: &[u8]) -> Leave {
        let key = self.s.desired_key.as_bytes().to_vec();
        let (eib, eib2) = resps(self.cics);
        let text = [
            what,
            b"for key:",
            &key,
            b" EIBRESP=",
            &signed(eib),
            b" RESP2=",
            &signed(eib2),
        ];
        if let Err(abend) = report(self.cics, code, (eib, eib2), 0, &text) {
            return abend;
        }
        self.cics.display(&[
            said,
            b" RESP CODE=",
            binary(resp).as_bytes(),
            b" RESP2=",
            binary(0).as_bytes(),
            b"FOR KEY=",
            &key,
        ]);
        self.cics.abend(code).into()
    }

    /// `PREMIERE` (`src/base/cobol_src/DELCUS.cbl:246-246`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/DELCUS.cbl:247-292`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            MOVE SORTCODE TO REQUIRED-SORT-CODE
    ///                             REQUIRED-SORT-CODE OF CUSTOMER-KY
    ///                             DESIRED-KEY-SORTCODE.
    ///
    ///            MOVE COMM-CUSTNO OF DFHCOMMAREA
    ///              TO DESIRED-KEY-CUSTOMER.
    ///
    ///            INITIALIZE INQCUST-COMMAREA.
    ///            MOVE COMM-CUSTNO OF DFHCOMMAREA TO
    ///               INQCUST-CUSTNO.
    ///
    ///            EXEC CICS LINK PROGRAM(INQCUST-PROGRAM)
    ///                      COMMAREA(INQCUST-COMMAREA)
    ///            END-EXEC.
    ///
    ///            IF INQCUST-INQ-SUCCESS = 'N'
    ///              MOVE 'N' TO COMM-DEL-SUCCESS
    ///              MOVE INQCUST-INQ-FAIL-CD TO COMM-DEL-FAIL-CD
    ///              EXEC CICS RETURN
    ///              END-EXEC
    ///            END-IF.
    ///
    ///            PERFORM GET-ACCOUNTS
    ///       *
    ///       *          If there are related accounts found then delete
    ///       *          them.
    ///       *
    ///            IF NUMBER-OF-ACCOUNTS > 0
    ///              PERFORM DELETE-ACCOUNTS
    ///            END-IF
    ///
    ///       *
    ///       *    Having deleted the accounts and written the
    ///       *    details to the PROCTRAN datastore, if we haven't abended
    ///       *    then we must go on to delete the CUSTOMER record
    ///       *
    ///
    ///            PERFORM DEL-CUST-VSAM
    ///
    ///
    ///            MOVE 'Y' TO COMM-DEL-SUCCESS.
    ///            MOVE ' ' TO COMM-DEL-FAIL-CD.
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.customer_ky.set_required_sort_code(&sortcode);
        let asked = digits(self.s.dfhcommarea.comm_custno(), 10);
        let key = &mut self.s.desired_key;
        key.set_desired_key_sortcode(&sortcode);
        key.set_desired_key_customer(&asked);
        let i = &mut self.s.inqcust_commarea;
        i.initialize();
        i.set_inqcust_custno(&asked);
        let resp = self.cics.link(b"INQCUST ", i.as_bytes_mut())?;
        self.cics.unhandled(resp)?;
        if i.inqcust_inq_success() == b"N" {
            let c = &mut self.s.dfhcommarea;
            c.set_comm_del_success(b"N");
            c.set_comm_del_fail_cd(i.inqcust_inq_fail_cd());
            self.cics.return_(None, b"")?;
            return Err(Leave::Ended);
        }
        self.get_accounts()?;
        // The original does not ask whether INQACCCU could read the accounts, nor
        // below whether DELACC deleted each: the customer goes all the same, and
        // what was not deleted stays without one.
        let accounts = self.s.inqacccu_commarea.number_of_accounts();
        let accounts = accounts.expect("a COMP item").decimal();
        if accounts.compare(&Decimal::zero()) == Ordering::Greater {
            self.delete_accounts()?;
        }
        self.del_cust_vsam()?;
        self.s.dfhcommarea.set_comm_del_success(b"Y");
        self.s.dfhcommarea.set_comm_del_fail_cd(b" ");
        self.get_me_out_of_here()
    }

    /// `DELETE-ACCOUNTS` (`src/base/cobol_src/DELCUS.cbl:298-298`).
    ///
    /// ```text
    ///        DELETE-ACCOUNTS SECTION.
    /// ```
    fn delete_accounts(&mut self) -> Result<(), Leave> {
        self.da010()
    }

    /// `DA010` (`src/base/cobol_src/DELCUS.cbl:299-316`).
    ///
    /// ```text
    ///        DA010.
    ///
    ///       *
    ///       *    Go through the entries (accounts) in the array,
    ///       *    and for each one link to DELACC to delete that
    ///       *    account.
    ///       *
    ///            PERFORM VARYING WS-INDEX FROM 1 BY 1
    ///            UNTIL WS-INDEX > NUMBER-OF-ACCOUNTS
    ///               INITIALIZE DELACC-COMMAREA
    ///               MOVE WS-APPLID TO DELACC-COMM-APPLID
    ///               MOVE COMM-ACCNO(WS-INDEX) TO DELACC-COMM-ACCNO
    ///
    ///               EXEC CICS LINK PROGRAM('DELACC  ')
    ///                        COMMAREA(DELACC-COMMAREA)
    ///               END-EXEC
    ///
    ///            END-PERFORM.
    /// ```
    fn da010(&mut self) -> Result<(), Leave> {
        let accounts = self.s.inqacccu_commarea.number_of_accounts();
        let accounts = accounts.expect("a COMP item").decimal();
        let mut n = 1;
        while literal(n as i32).decimal().compare(&accounts) != Ordering::Greater {
            let d = &mut self.s.delacc_commarea;
            d.initialize();
            d.set_delacc_comm_applid(self.s.ws_applid.as_bytes());
            d.move_delacc_comm_accno(&mut self.s.inqacccu_commarea.comm_accno_stored(n));
            let resp = self.cics.link(b"DELACC  ", d.as_bytes_mut())?;
            self.cics.unhandled(resp)?;
            n += 1;
        }
        Ok(())
    }

    /// `GET-ACCOUNTS` (`src/base/cobol_src/DELCUS.cbl:322-322`).
    ///
    /// ```text
    ///        GET-ACCOUNTS SECTION.
    /// ```
    fn get_accounts(&mut self) -> Result<(), Leave> {
        self.gac010()
    }

    /// `GAC010` (`src/base/cobol_src/DELCUS.cbl:323-337`).
    ///
    /// ```text
    ///        GAC010.
    ///       *
    ///       *    Link to INQACCCU to get all of the accounts for a
    ///       *    given customer number.
    ///       *
    ///            MOVE COMM-CUSTNO OF DFHCOMMAREA
    ///               TO CUSTOMER-NUMBER OF INQACCCU-COMMAREA.
    ///            MOVE 20 TO NUMBER-OF-ACCOUNTS IN INQACCCU-COMMAREA.
    ///            SET COMM-PCB-POINTER OF INQACCCU-COMMAREA
    ///               TO DELACC-COMM-PCB1
    ///
    ///            EXEC CICS LINK PROGRAM('INQACCCU')
    ///                      COMMAREA(INQACCCU-COMMAREA)
    ///                      SYNCONRETURN
    ///            END-EXEC.
    /// ```
    fn gac010(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.inqacccu_commarea;
        i.set_customer_number(&digits(self.s.dfhcommarea.comm_custno(), 10));
        i.set_number_of_accounts(&literal(20));
        i.set_comm_pcb_pointer(self.s.delacc_commarea.delacc_comm_pcb1());
        let resp = self.cics.link(b"INQACCCU", i.as_bytes_mut())?;
        Ok(self.cics.unhandled(resp)?)
    }

    /// `DEL-CUST-VSAM` (`src/base/cobol_src/DELCUS.cbl:343-343`).
    ///
    /// ```text
    ///        DEL-CUST-VSAM SECTION.
    /// ```
    fn del_cust_vsam(&mut self) -> Result<(), Leave> {
        self.dcv010()
    }

    /// `DCV010` (`src/base/cobol_src/DELCUS.cbl:344-580`).
    ///
    /// ```text
    ///        DCV010.
    ///
    ///       *
    ///       *    Read the CUSTOMER record and store the details
    ///       *    for inclusion on PROCTRAN later, then delete the CUSTOMER
    ///       *    record and write to PROCTRAN.
    ///       *
    ///            INITIALIZE OUTPUT-CUST-DATA.
    ///
    ///            EXEC CICS READ FILE('CUSTOMER')
    ///                 RIDFLD(DESIRED-KEY)
    ///                 INTO(OUTPUT-CUST-DATA)
    ///                 UPDATE
    ///                 TOKEN(WS-TOKEN)
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS READ FILE('CUSTOMER')
    ///                     RIDFLD(DESIRED-KEY)
    ///                     INTO(OUTPUT-CUST-DATA)
    ///                     UPDATE
    ///                     TOKEN(WS-TOKEN)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///
    ///               END-PERFORM
    ///
    ///            END-IF
    ///
    ///            IF WS-CICS-RESP = DFHRESP(NOTFND)
    ///       *
    ///       *       Someone else has deleted it
    ///       *
    ///               GO TO DCV999
    ///            END-IF
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE EIBRESP    TO ABND-RESPCODE
    ///               MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *       Get supplemental information
    ///       *
    ///               EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///               END-EXEC
    ///
    ///               MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///               MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///               PERFORM POPULATE-TIME-DATE
    ///
    ///               MOVE WS-ORIG-DATE TO ABND-DATE
    ///               STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'WPV6'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS    TO ABND-SQLCODE
    ///
    ///               STRING 'DCV010 - Unable to READ CUSTOMER VSAM rec '
    ///                     DELIMITED BY SIZE,
    ///                     'for key:' DESIRED-KEY DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'In DELCUS (DCV010) '
    ///               'UNABLE TO READ CUSTOMER VSAM REC'
    ///               ' RESP CODE=' WS-CICS-RESP, ' RESP2=' WS-CICS-RESP2
    ///               'FOR KEY=' DESIRED-KEY
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE ('WPV6')
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///            MOVE CUSTOMER-EYECATCHER TO WS-STOREDC-EYECATCHER
    ///                                         COMM-EYE IN DFHCOMMAREA.
    ///            MOVE CUSTOMER-SORTCODE   TO WS-STOREDC-SORTCODE
    ///                                        COMM-SCODE IN DFHCOMMAREA.
    ///            MOVE CUSTOMER-NUMBER OF CUSTOMER-RECORD
    ///               TO WS-STOREDC-NUMBER COMM-CUSTNO IN DFHCOMMAREA.
    ///            MOVE CUSTOMER-NAME       TO WS-STOREDC-NAME
    ///                                        COMM-NAME IN DFHCOMMAREA.
    ///            MOVE CUSTOMER-ADDRESS    TO WS-STOREDC-ADDRESS
    ///                                        COMM-ADDR IN DFHCOMMAREA.
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(1:2)
    ///               TO WS-STOREDC-DATE-OF-BIRTH(1:2)
    ///                  COMM-BIRTH-DAY IN DFHCOMMAREA.
    ///            MOVE '/'                 TO WS-STOREDC-DATE-OF-BIRTH(3:1).
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(3:2)
    ///               TO WS-STOREDC-DATE-OF-BIRTH(4:2)
    ///                  COMM-BIRTH-MONTH IN DFHCOMMAREA.
    ///            MOVE '/'                 TO WS-STOREDC-DATE-OF-BIRTH(6:1).
    ///
    ///            MOVE CUSTOMER-DATE-OF-BIRTH(5:4)
    ///               TO WS-STOREDC-DATE-OF-BIRTH(7:4)
    ///                  COMM-BIRTH-YEAR IN DFHCOMMAREA.
    ///
    ///            MOVE CUSTOMER-CREDIT-SCORE TO WS-STOREDC-CREDIT-SCORE
    ///                                          COMM-CREDIT-SCORE.
    ///            MOVE CUSTOMER-CS-REVIEW-DATE(1:2)
    ///              TO WS-STOREDC-CS-REVIEW-DATE(1:2)
    ///                 COMM-CS-REVIEW-DD IN DFHCOMMAREA.
    ///            MOVE '/'                 TO WS-STOREDC-CS-REVIEW-DATE(3:1).
    ///            MOVE CUSTOMER-CS-REVIEW-DATE(3:2)
    ///              TO WS-STOREDC-CS-REVIEW-DATE(4:2)
    ///                 COMM-CS-REVIEW-MM IN DFHCOMMAREA.
    ///            MOVE '/'                 TO WS-STOREDC-CS-REVIEW-DATE(6:1).
    ///            MOVE CUSTOMER-CS-REVIEW-DATE(5:4)
    ///              TO WS-STOREDC-CS-REVIEW-DATE(7:4)
    ///                 COMM-CS-REVIEW-YYYY IN DFHCOMMAREA.
    ///
    ///            EXEC CICS
    ///               DELETE FILE ('CUSTOMER')
    ///               TOKEN(WS-TOKEN)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP = DFHRESP(SYSIDERR)
    ///
    ///               PERFORM VARYING SYSIDERR-RETRY FROM 1 BY 1
    ///               UNTIL SYSIDERR-RETRY > 100
    ///               OR WS-CICS-RESP = DFHRESP(NORMAL)
    ///               OR WS-CICS-RESP IS NOT EQUAL TO DFHRESP(SYSIDERR)
    ///
    ///                  EXEC CICS DELAY FOR SECONDS(3)
    ///                  END-EXEC
    ///
    ///                  EXEC CICS DELETE FILE ('CUSTOMER')
    ///                     TOKEN(WS-TOKEN)
    ///                     RESP(WS-CICS-RESP)
    ///                     RESP2(WS-CICS-RESP2)
    ///                  END-EXEC
    ///               END-PERFORM
    ///
    ///            END-IF
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE EIBRESP    TO ABND-RESPCODE
    ///               MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *       Get supplemental information
    ///       *
    ///               EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///               END-EXEC
    ///
    ///               MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///               MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///               PERFORM POPULATE-TIME-DATE
    ///
    ///               MOVE WS-ORIG-DATE TO ABND-DATE
    ///               STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'WPV7'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE ZEROS    TO ABND-SQLCODE
    ///
    ///               STRING 'DCV010(2) - Unbale to DELETE CUSTOMER VSAM rec '
    ///                     DELIMITED BY SIZE,
    ///                     'for key:' DESIRED-KEY DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'In DELCUS (DCV010) '
    ///               'UNABLE TO DELETE CUSTOMER VSAM REC'
    ///               ' RESP CODE=' WS-CICS-RESP, ' RESP2=' WS-CICS-RESP2
    ///               'FOR KEY=' DESIRED-KEY
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE ('WPV7')
    ///               END-EXEC
    ///
    ///            END-IF.
    ///
    ///            PERFORM WRITE-PROCTRAN-CUST.
    /// ```
    fn dcv010(&mut self) -> Result<(), Leave> {
        self.s.output_cust_data.initialize();
        let resp = self.retried(|p| {
            let key = p.s.desired_key.as_bytes();
            let into = p.s.output_cust_data.as_bytes_mut();
            p.cics
                .read_token(FILE, key, into, p.s.ws_token.as_bytes_mut())
        })?;
        if resp == resp::NOTFND {
            return Ok(());
        }
        if resp != resp::NORMAL {
            return Err(self.give_up(
                resp,
                b"WPV6",
                b"DCV010 - Unable to READ CUSTOMER VSAM rec ",
                b"In DELCUS (DCV010) UNABLE TO READ CUSTOMER VSAM REC",
            ));
        }
        let o = &self.s.output_cust_data;
        let w = &mut self.s.ws_storedc_customer;
        let c = &mut self.s.dfhcommarea;
        w.set_ws_storedc_eyecatcher(o.customer_eyecatcher());
        c.set_comm_eye(o.customer_eyecatcher());
        w.move_ws_storedc_sortcode(&mut o.customer_sortcode_stored());
        c.set_comm_scode(&o.customer_sortcode_stored().bytes);
        w.move_ws_storedc_number(&mut o.customer_number_stored());
        c.set_comm_custno(&o.customer_number_stored().bytes);
        w.set_ws_storedc_name(o.customer_name());
        c.set_comm_name(o.customer_name());
        w.set_ws_storedc_address(o.customer_address());
        c.set_comm_addr(o.customer_address());
        let slashed = |d: &[u8]| [&d[..2], b"/", &d[2..4], b"/", &d[4..]].concat();
        let born = o.customer_date_of_birth_stored().bytes;
        w.set_ws_storedc_date_of_birth(&slashed(&born));
        c.set_comm_birth_day(&digits(&born[..2], 2));
        c.set_comm_birth_month(&digits(&born[2..4], 2));
        c.set_comm_birth_year(&digits(&born[4..], 4));
        w.move_ws_storedc_credit_score(&mut o.customer_credit_score_stored());
        c.move_comm_credit_score(&mut o.customer_credit_score_stored());
        let review = o.customer_cs_review_date_stored().bytes;
        w.set_ws_storedc_cs_review_date(&slashed(&review));
        c.set_comm_cs_review_dd(&digits(&review[..2], 2));
        c.set_comm_cs_review_mm(&digits(&review[2..4], 2));
        c.set_comm_cs_review_yyyy(&digits(&review[4..], 4));
        let resp = self.retried(|p| {
            let token = p.s.ws_token.as_bytes();
            p.cics.delete_token(FILE, token)
        })?;
        if resp != resp::NORMAL {
            return Err(self.give_up(
                resp,
                b"WPV7",
                b"DCV010(2) - Unbale to DELETE CUSTOMER VSAM rec ",
                b"In DELCUS (DCV010) UNABLE TO DELETE CUSTOMER VSAM REC",
            ));
        }
        self.write_proctran_cust()
    }

    /// `WRITE-PROCTRAN-CUST` (`src/base/cobol_src/DELCUS.cbl:586-586`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN-CUST SECTION.
    /// ```
    fn write_proctran_cust(&mut self) -> Result<(), Leave> {
        self.wpc010()
    }

    /// `WPC010` (`src/base/cobol_src/DELCUS.cbl:587-592`).
    ///
    /// ```text
    ///        WPC010.
    ///
    ///       *
    ///       *    Record the CUSTOMER deletion on PROCTRAN
    ///       *
    ///               PERFORM WRITE-PROCTRAN-CUST-DB2.
    /// ```
    fn wpc010(&mut self) -> Result<(), Leave> {
        self.write_proctran_cust_db2()
    }

    /// `WRITE-PROCTRAN-CUST-DB2` (`src/base/cobol_src/DELCUS.cbl:597-597`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN-CUST-DB2 SECTION.
    /// ```
    fn write_proctran_cust_db2(&mut self) -> Result<(), Leave> {
        self.wpcd010()
    }

    /// `WPCD010` (`src/base/cobol_src/DELCUS.cbl:598-731`).
    ///
    /// ```text
    ///        WPCD010.
    ///
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR' TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE WS-STOREDC-SORTCODE
    ///               TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE ZEROS TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12 TO HV-PROCTRAN-REF.
    ///
    ///       *
    ///       * Populate the time and date
    ///       *
    ///            EXEC CICS ASKTIME
    ///               ABSTIME(WS-U-TIME)
    ///            END-EXEC.
    ///
    ///            EXEC CICS FORMATTIME
    ///                      ABSTIME(WS-U-TIME)
    ///                      DDMMYYYY(WS-ORIG-DATE)
    ///                      TIME(HV-PROCTRAN-TIME)
    ///                      DATESEP('.')
    ///            END-EXEC.
    ///
    ///            MOVE WS-ORIG-DATE TO WS-ORIG-DATE-GRP-X.
    ///            MOVE WS-ORIG-DATE-GRP-X TO HV-PROCTRAN-DATE.
    ///
    ///            MOVE WS-STOREDC-SORTCODE      TO HV-PROCTRAN-DESC(1:6).
    ///            MOVE WS-STOREDC-NUMBER        TO HV-PROCTRAN-DESC(7:10).
    ///            MOVE WS-STOREDC-NAME          TO HV-PROCTRAN-DESC(17:14).
    ///            MOVE WS-STOREDC-DATE-OF-BIRTH TO HV-PROCTRAN-DESC(31:10).
    ///
    ///            MOVE 'ODC'         TO HV-PROCTRAN-TYPE.
    ///            MOVE ZEROS         TO HV-PROCTRAN-AMOUNT.
    ///
    ///
    ///            EXEC SQL
    ///               INSERT INTO PROCTRAN
    ///                      (
    ///                       PROCTRAN_EYECATCHER,
    ///                       PROCTRAN_SORTCODE,
    ///                       PROCTRAN_NUMBER,
    ///                       PROCTRAN_DATE,
    ///                       PROCTRAN_TIME,
    ///                       PROCTRAN_REF,
    ///                       PROCTRAN_TYPE,
    ///                       PROCTRAN_DESC,
    ///                       PROCTRAN_AMOUNT
    ///                      )
    ///               VALUES
    ///                      (
    ///                       :HV-PROCTRAN-EYECATCHER,
    ///                       :HV-PROCTRAN-SORT-CODE,
    ///                       :HV-PROCTRAN-ACC-NUMBER,
    ///                       :HV-PROCTRAN-DATE,
    ///                       :HV-PROCTRAN-TIME,
    ///                       :HV-PROCTRAN-REF,
    ///                       :HV-PROCTRAN-TYPE,
    ///                       :HV-PROCTRAN-DESC,
    ///                       :HV-PROCTRAN-AMOUNT
    ///                      )
    ///            END-EXEC.
    ///
    ///       *
    ///       * Check the SQLCODE
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///       *
    ///       *       Preserve the RESP and RESP2, then set up the
    ///       *       standard ABEND info before getting the applid,
    ///       *       date/time etc. and linking to the Abend Handler
    ///       *       program.
    ///       *
    ///               INITIALIZE ABNDINFO-REC
    ///               MOVE EIBRESP    TO ABND-RESPCODE
    ///               MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *       Get supplemental information
    ///       *
    ///               EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///               END-EXEC
    ///
    ///               MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///               MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///               PERFORM POPULATE-TIME-DATE
    ///
    ///               MOVE WS-ORIG-DATE TO ABND-DATE
    ///               STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///               END-STRING
    ///
    ///               MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///               MOVE 'HWPT'      TO ABND-CODE
    ///
    ///               EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///               END-EXEC
    ///
    ///               MOVE SQLCODE-DISPLAY   TO ABND-SQLCODE
    ///
    ///               STRING 'WPCD010 - Unable to WRITE to PROCTRAN DB2 '
    ///                     DELIMITED BY SIZE,
    ///                     'datastore with the following data:'
    ///                     DELIMITED BY SIZE,
    ///                     HOST-PROCTRAN-ROW DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///               END-STRING
    ///
    ///               EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///               END-EXEC
    ///
    ///               DISPLAY 'In DELCUS(WPCD010) '
    ///               'UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE'
    ///               ' SQLCODE=' SQLCODE-DISPLAY
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///
    ///               EXEC CICS ABEND
    ///                  ABCODE('HWPT')
    ///                  NODUMP
    ///               END-EXEC
    ///
    ///            END-IF.
    /// ```
    fn wpcd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let w = &self.s.ws_storedc_customer;
        let p = &mut self.s.host_proctran_row;
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(&w.ws_storedc_sortcode_stored().bytes);
        p.set_hv_proctran_acc_number(b"00000000");
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        let desc = [
            &w.ws_storedc_sortcode_stored().bytes,
            &w.ws_storedc_number_stored().bytes,
            &w.ws_storedc_name()[..14],
            w.ws_storedc_date_of_birth(),
        ];
        p.set_hv_proctran_desc(&desc.concat());
        p.set_hv_proctran_type(b"ODC");
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            return Ok(());
        }
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 7] = [
            b"WPCD010 - Unable to WRITE to PROCTRAN DB2 ",
            b"datastore with the following data:",
            &row,
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(self.cics, b"HWPT", (resp, resp2), code, &text)?;
        self.cics.display(&[
            b"In DELCUS(WPCD010) UNABLE TO WRITE TO PROCTRAN DB2 DATASTORE SQLCODE=",
            &signed(code),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        Err(self.cics.abend(b"HWPT").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/DELCUS.cbl:737-737`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/DELCUS.cbl:738-740`).
    ///
    /// ```text
    ///        GMOFH010.
    ///
    ///            GOBACK.
    /// ```
    fn gmofh010(&mut self) -> Result<(), Leave> {
        Err(Leave::Ended) // GOBACK
    }
}
