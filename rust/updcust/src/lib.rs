//! UPDCUST, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/UPDCUST.cbl`.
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

use cobol_cics::resp;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::runtime::{before_space, digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;

/// The titles a name may start with; one that starts with a space passes
/// too.
const TITLES: [&[u8]; 11] = [
    b"Professor",
    b"Mr       ",
    b"Mrs      ",
    b"Miss     ",
    b"Ms       ",
    b"Dr       ",
    b"Drs      ",
    b"Lord     ",
    b"Sir      ",
    b"Lady     ",
    b"         ",
];

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run UPDCUST in a task: what the region calls.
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
    program.cics.returned(b"UPDCUST", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/UPDCUST.cbl:136`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// COMM-UPD-FAIL-CD, for a customer not updated.
    fn failed(&mut self, why: &[u8]) -> Result<(), Leave> {
        self.s.dfhcommarea.set_comm_upd_success(b"N");
        self.s.dfhcommarea.set_comm_upd_fail_cd(why);
        Ok(())
    }

    /// `PREMIERE` (`src/base/cobol_src/UPDCUST.cbl:137-137`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.a010()
    }

    /// `A010` (`src/base/cobol_src/UPDCUST.cbl:138-205`).
    ///
    /// ```text
    ///        A010.
    ///
    ///            MOVE SORTCODE TO COMM-SCODE
    ///                             DESIRED-SORT-CODE.
    ///
    ///       *
    ///       *    You can change the customer's name, but the title must
    ///       *    be a valid one. Check that here
    ///       *
    ///            MOVE SPACES TO WS-UNSTR-TITLE.
    ///            UNSTRING COMM-NAME DELIMITED BY SPACE
    ///               INTO WS-UNSTR-TITLE.
    ///
    ///            MOVE ' ' TO WS-TITLE-VALID.
    ///
    ///            EVALUATE WS-UNSTR-TITLE
    ///               WHEN 'Professor'
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Mrs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Miss     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Ms       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Dr       '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Drs      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lord     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Sir      '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN 'Lady     '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN '         '
    ///                  MOVE 'Y' TO WS-TITLE-VALID
    ///
    ///               WHEN OTHER
    ///                  MOVE 'N' TO WS-TITLE-VALID
    ///            END-EVALUATE.
    ///
    ///            IF WS-TITLE-VALID = 'N'
    ///              MOVE 'N' TO COMM-UPD-SUCCESS
    ///              MOVE 'T' TO COMM-UPD-FAIL-CD
    ///              GOBACK
    ///            END-IF
    ///
    ///       *
    ///       *          Update the CUSTOMER datastore
    ///       *
    ///            PERFORM UPDATE-CUSTOMER-VSAM
    ///       *
    ///       *    The COMMAREA values have now been set so all we need to do
    ///       *    is finish
    ///       *
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn a010(&mut self) -> Result<(), Leave> {
        let sortcode = self.s.sortcode.as_bytes().to_vec();
        let c = &mut self.s.dfhcommarea;
        c.set_comm_scode(&sortcode);
        self.s
            .desired_cust_key
            .set_desired_sort_code(&digits(&sortcode, 6));
        self.s
            .ws_unstr_title
            .set_ws_unstr_title(before_space(c.comm_name()));
        let valid = TITLES.contains(&self.s.ws_unstr_title.ws_unstr_title());
        self.s
            .ws_title_valid
            .set_ws_title_valid(if valid { b"Y" } else { b"N" });
        if !valid {
            self.failed(b"T")?;
            return Err(Leave::Ended); // GOBACK
        }
        self.update_customer_vsam()?;
        self.get_me_out_of_here()
    }

    /// `UPDATE-CUSTOMER-VSAM` (`src/base/cobol_src/UPDCUST.cbl:211-211`).
    ///
    /// ```text
    ///        UPDATE-CUSTOMER-VSAM SECTION.
    /// ```
    fn update_customer_vsam(&mut self) -> Result<(), Leave> {
        self.ucv010()
    }

    /// `UCV010` (`src/base/cobol_src/UPDCUST.cbl:212-333`).
    ///
    /// ```text
    ///        UCV010.
    ///
    ///       *
    ///       *    Position at the matching CUSTOMER record and
    ///       *    lock it.
    ///       *
    ///            MOVE COMM-CUSTNO TO DESIRED-CUSTNO.
    ///
    ///            EXEC CICS READ FILE('CUSTOMER')
    ///                 RIDFLD(DESIRED-CUST-KEY)
    ///                 INTO(WS-CUST-DATA)
    ///                 UPDATE
    ///                 RESP(WS-CICS-RESP)
    ///                 RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check that the READ was successful. If not mark the return
    ///       *    field as not successful
    ///       *
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///
    ///               MOVE 'N' TO COMM-UPD-SUCCESS
    ///
    ///               IF WS-CICS-RESP = DFHRESP(NOTFND)
    ///                  MOVE '1' TO COMM-UPD-FAIL-CD
    ///               ELSE
    ///                  MOVE '2' TO COMM-UPD-FAIL-CD
    ///               END-IF
    ///
    ///               GO TO UCV999
    ///
    ///            END-IF.
    ///
    ///       *
    ///       *    If the RESP CODE was OK then update the customer record
    ///       *    but only if the COMM-AREA supplied name or address has
    ///       *    been supplied. These fields will both be supplied every time
    ///       *    if the update is being made via the BMS screen, but if the
    ///       *    update is being made via the API, it is possible that neither
    ///       *    fields are supplied, in that instance it would corrupt the
    ///       *    backend data if we just updated it.
    ///       *    So we will include a check to reject the update if the
    ///       *    name and address are both empty or they both start with
    ///       *    a space (a COMM_UPD-FAIL-CD of '4' gets returned & we exit).
    ///       *    If the name is empty and not the address just update
    ///       *    the address. If the address is empty and not the name,
    ///       *    just update the name. If the name and address don't start
    ///       *    with a space, then update them both.
    ///       *
    ///            IF (COMM-NAME = SPACES OR COMM-NAME(1:1) = ' ') AND
    ///            (COMM-ADDR = SPACES OR COMM-ADDR(1:1) = ' ')
    ///               MOVE 'N' TO COMM-UPD-SUCCESS
    ///
    ///               MOVE '4' TO COMM-UPD-FAIL-CD
    ///
    ///               GO TO UCV999
    ///
    ///            END-IF.
    ///
    ///            IF (COMM-NAME = SPACES OR COMM-NAME(1:1) = ' ') AND
    ///            (COMM-ADDR NOT = SPACES OR COMM-ADDR(1:1) NOT = ' ')
    ///               MOVE COMM-ADDR TO CUSTOMER-ADDRESS OF WS-CUST-DATA
    ///            END-IF.
    ///
    ///            IF (COMM-ADDR = SPACES OR COMM-ADDR(1:1) = ' ') AND
    ///            (COMM-NAME NOT = SPACES OR COMM-NAME(1:1) NOT = ' ')
    ///               MOVE COMM-NAME TO CUSTOMER-NAME OF WS-CUST-DATA
    ///            END-IF.
    ///
    ///            IF COMM-ADDR(1:1) NOT = ' ' AND COMM-NAME(1:1) NOT = ' '
    ///               MOVE COMM-ADDR TO CUSTOMER-ADDRESS OF WS-CUST-DATA
    ///               MOVE COMM-NAME TO CUSTOMER-NAME OF WS-CUST-DATA
    ///            END-IF.
    ///
    ///
    ///       *     MOVE COMM-NAME TO CUSTOMER-NAME OF WS-CUST-DATA.
    ///       *     MOVE COMM-ADDR TO CUSTOMER-ADDRESS OF WS-CUST-DATA.
    ///
    ///
    ///            COMPUTE WS-CUST-REC-LEN = LENGTH OF WS-CUST-DATA.
    ///
    ///            EXEC CICS REWRITE
    ///               FILE ('CUSTOMER')
    ///               FROM (WS-CUST-DATA)
    ///               LENGTH(WS-CUST-REC-LEN)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the RESP CODE for the REWRITE was NOT OK then we
    ///       *    need to mark it as failed
    ///       *
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///               MOVE 'N' TO COMM-UPD-SUCCESS
    ///               MOVE '3' TO COMM-UPD-FAIL-CD
    ///               GO TO UCV999
    ///            END-IF.
    ///
    ///       *
    ///       *    If the RESP CODE was normal then we just need to set the
    ///       *    SUCCESS CODE
    ///       *
    ///            MOVE CUSTOMER-EYECATCHER OF WS-CUST-DATA
    ///               TO COMM-EYE.
    ///            MOVE CUSTOMER-SORTCODE OF WS-CUST-DATA
    ///               TO COMM-SCODE.
    ///            MOVE CUSTOMER-NUMBER OF WS-CUST-DATA
    ///               TO COMM-CUSTNO.
    ///            MOVE CUSTOMER-NAME OF WS-CUST-DATA
    ///               TO COMM-NAME.
    ///            MOVE CUSTOMER-ADDRESS OF WS-CUST-DATA
    ///               TO COMM-ADDR.
    ///            MOVE CUSTOMER-DATE-OF-BIRTH OF WS-CUST-DATA
    ///               TO COMM-DOB.
    ///            MOVE CUSTOMER-CREDIT-SCORE OF WS-CUST-DATA
    ///               TO COMM-CREDIT-SCORE.
    ///            MOVE CUSTOMER-CS-REVIEW-DATE OF WS-CUST-DATA
    ///               TO COMM-CS-REVIEW-DATE.
    ///
    ///            MOVE 'Y' TO COMM-UPD-SUCCESS.
    /// ```
    fn ucv010(&mut self) -> Result<(), Leave> {
        let d = &mut self.s.desired_cust_key;
        d.set_desired_custno(&digits(self.s.dfhcommarea.comm_custno(), 10));
        let key = d.as_bytes().to_vec();
        let customer = &mut self.s.ws_cust_data;
        let resp = self
            .cics
            .read(b"CUSTOMER", &key, customer.as_bytes_mut(), true);
        if resp != resp::NORMAL {
            return self.failed(if resp == resp::NOTFND { b"1" } else { b"2" });
        }
        let c = &self.s.dfhcommarea;
        let (named, addressed) = (c.comm_name()[0] != b' ', c.comm_addr()[0] != b' ');
        if !named && !addressed {
            return self.failed(b"4");
        }
        if addressed {
            customer.set_customer_address(c.comm_addr());
        }
        if named {
            customer.set_customer_name(c.comm_name());
        }
        let length = literal(customer.as_bytes().len() as i32);
        self.s.ws_cust_rec_len.set_ws_cust_rec_len(&length);
        let resp = self.cics.rewrite(b"CUSTOMER", customer.as_bytes());
        if resp != resp::NORMAL {
            return self.failed(b"3");
        }
        let c = &mut self.s.dfhcommarea;
        c.set_comm_eye(customer.customer_eyecatcher());
        c.set_comm_scode(&customer.customer_sortcode_stored().bytes);
        c.set_comm_custno(&customer.customer_number_stored().bytes);
        c.set_comm_name(customer.customer_name());
        c.set_comm_addr(customer.customer_address());
        c.move_comm_dob(&mut customer.customer_date_of_birth_stored());
        c.move_comm_credit_score(&mut customer.customer_credit_score_stored());
        c.move_comm_cs_review_date(&mut customer.customer_cs_review_date_stored());
        c.set_comm_upd_success(b"Y");
        Ok(())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/UPDCUST.cbl:339-339`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmooh010()
    }

    /// `GMOOH010` (`src/base/cobol_src/UPDCUST.cbl:340-343`).
    ///
    /// ```text
    ///        GMOOH010.
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    /// ```
    fn gmooh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }
}
