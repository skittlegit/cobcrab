//! CREACC, an online (CICS) program, ported to Rust from
//! `src/base/cobol_src/CREACC.cbl`.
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

use cbsa::{binary, processed, report, resps, signed, ACCOUNT, INSERT_PROCTRAN, PROCTRAN};
use cobol_cics::{hosts, resp, row, Host, Type};
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::functions::{date_of_integer, integer_of_date};
use cobol_record::runtime::{digits, literal};
use generated::records::dfhcommarea::Dfhcommarea;
use generated::storage::Storage;
use std::cmp::Ordering;

/// The columns of CONTROL, as HOST-CONTROL-ROW has them.
const CONTROL: [Type; 3] = [Type::Char(32), Type::Integer, Type::Char(40)];

const SELECT: &str = "\
    SELECT CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR FROM CONTROL \
    WHERE CONTROL_NAME = ?";

const UPDATE: &str = "UPDATE CONTROL SET CONTROL_VALUE_NUM = ? WHERE (CONTROL_NAME = ?)";

const INSERT: &str = "\
    INSERT INTO ACCOUNT (ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, \
    ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, \
    ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, \
    ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE ) \
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? )";

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run CREACC in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<100>(commarea)).expect("its length");
    let ended = cobol_cics::finished(program.main());
    // The program that LINKs to it gets the commarea back, abend or
    // not.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"CREACC", 0, given_back);
    ended
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`src/base/cobol_src/CREACC.cbl:286`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.premiere()
    }

    /// COMM-SUCCESS of an account not created, and why.
    fn failed(&mut self, why: &[u8]) {
        self.s.dfhcommarea.set_comm_success(b"N");
        self.s.dfhcommarea.set_comm_fail_code(why);
    }

    /// NCS-ACC-NO-NAME, the resource ENQ and DEQ name.
    fn counter(&mut self) -> Vec<u8> {
        let n = &mut self.s.ncs_acc_no_stuff;
        n.set_ncs_acc_no_test_sort(self.s.sortcode.as_bytes());
        n.ncs_acc_no_name().to_vec()
    }

    /// One more in a row of CONTROL (`-ACCOUNT-LAST`, `-ACCOUNT-COUNT`):
    /// what it is now. `at`: the original's names for the SELECT and the
    /// UPDATE, where one may fail.
    fn count_up(&mut self, row_name: &[u8], at: [&[u8]; 2]) -> Result<i64, Leave> {
        let h = &mut self.s.host_control_row;
        let name = [self.s.sortcode.as_bytes(), row_name].concat();
        h.set_hv_control_name(&name);
        h.set_hv_control_value_num(&literal(0));
        h.set_hv_control_value_str(b" ");
        let name = h.hv_control_name().to_vec();
        let code = self.cics.sql(
            SELECT,
            &[Host::char(&name)],
            &mut row(h.as_bytes_mut(), &CONTROL),
        );
        if code != 0 {
            return Err(self.no_counter(at[0], [b"SELECT failed.", b"SELECT FAILED."], code));
        }
        let h = &mut self.s.host_control_row;
        let was = h.as_bytes()[32..36].try_into().expect("a fullword");
        let now = i64::from(i32::from_be_bytes(was)) + 1;
        h.set_hv_control_value_num(&literal(now));
        let value = h.as_bytes()[32..36].to_vec();
        let given = [Host::integer(&value), Host::char(h.hv_control_name())];
        let code = self.cics.sql(UPDATE, &given, &mut []);
        if code != 0 {
            return Err(self.no_counter(at[1], [b"UPDATE failed.", b"UPDATE FAILED."], code));
        }
        Ok(now)
    }

    /// Write down that CONTROL could not be read or changed, say so, and
    /// abend.
    fn no_counter(&mut self, at: &[u8], [what, said]: [&[u8]; 2], code: i32) -> Leave {
        let name = self.s.ncs_acc_no_stuff.ncs_acc_no_name().to_vec();
        let (resp, resp2) = resps(self.cics);
        let text = [
            at,
            b" - ACCOUNT NCS ",
            &name,
            b" Cannot be accessed and DB2 ",
            what,
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        if let Err(abend) = report(self.cics, b"HNCS", (resp, resp2), code, &text) {
            return abend;
        }
        self.cics.display(&[
            b"CREACC - ACCOUNT NCS ",
            &name,
            b" CANNOT BE ACCESSED AND DB2 ",
            said,
            b" SQLCODE=",
            &signed(code),
        ]);
        self.cics.abend(b"HNCS").into()
    }

    /// `PREMIERE` (`src/base/cobol_src/CREACC.cbl:287-287`).
    ///
    /// ```text
    ///        PREMIERE SECTION.
    /// ```
    fn premiere(&mut self) -> Result<(), Leave> {
        self.p010()
    }

    /// `P010` (`src/base/cobol_src/CREACC.cbl:288-379`).
    ///
    /// ```text
    ///        P010.
    ///
    ///            MOVE SORTCODE TO
    ///               REQUIRED-SORT-CODE
    ///               REQUIRED-SORT-CODE2.
    ///
    ///            MOVE ZERO TO ACCOUNT-NUMBER.
    ///            INITIALIZE INQCUST-COMMAREA
    ///
    ///       *
    ///       *    We need to validate that the supplied CUSTOMER actually
    ///       *    exists by linking to INQCUST.
    ///       *
    ///
    ///            MOVE COMM-CUSTNO IN DFHCOMMAREA TO INQCUST-CUSTNO.
    ///
    ///            EXEC CICS LINK PROGRAM('INQCUST ')
    ///                      COMMAREA(INQCUST-COMMAREA)
    ///                      RESP(WS-CICS-RESP)
    ///            END-EXEC.
    ///
    ///       *
    ///       *    If the link failed for some reason, or the link to INQCUST
    ///       *    indicated that customer information could not be
    ///       *    successfully retrieved then set fail flags and finished.
    ///       *
    ///            IF EIBRESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///            OR INQCUST-INQ-SUCCESS IS NOT EQUAL TO 'Y'
    ///
    ///              MOVE 'N' TO COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE '1' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///
    ///            END-IF
    ///
    ///       *
    ///       *    Link to INQACCCU to  get account information
    ///       *
    ///            PERFORM CUSTOMER-ACCOUNT-COUNT.
    ///
    ///            IF WS-CICS-RESP IS NOT EQUAL TO DFHRESP(NORMAL)
    ///              DISPLAY 'Error counting accounts'
    ///              MOVE 'N' to COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE 'N' to COMM-SUCCESS IN INQACCCU-COMMAREA
    ///              MOVE '9' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF
    ///
    ///            IF COMM-SUCCESS IN INQACCCU-COMMAREA = 'N'
    ///              DISPLAY 'Error counting accounts'
    ///              MOVE 'N' to COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE '9' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF
    ///
    ///
    ///            IF NUMBER-OF-ACCOUNTS IN INQACCCU-COMMAREA > 9
    ///              MOVE 'N' TO COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE '8' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF
    ///
    ///       *
    ///       *    Validate the type of account e.g. MORTGAGE etc.
    ///       *
    ///            PERFORM ACCOUNT-TYPE-CHECK
    ///
    ///            IF COMM-SUCCESS OF DFHCOMMAREA = 'N'
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF
    ///
    ///
    ///       *
    ///       *    Having verified that the CUSTOMER exists we can now process
    ///       *    the ACCOUNT information.  Enqueue the Named Counter for
    ///       *    ACCOUNT.
    ///       *
    ///            PERFORM ENQ-NAMED-COUNTER.
    ///
    ///       *
    ///       *    Get the next ACCOUNT number from the ACCOUNT CONTROL Table
    ///       *
    ///            PERFORM FIND-NEXT-ACCOUNT.
    ///
    ///            PERFORM WRITE-ACCOUNT-DB2
    ///
    ///
    ///            PERFORM GET-ME-OUT-OF-HERE.
    /// ```
    fn p010(&mut self) -> Result<(), Leave> {
        let c = &self.s.dfhcommarea;
        let sortcode = digits(self.s.sortcode.as_bytes(), 6);
        self.s.customer_ky.set_required_sort_code(&sortcode);
        self.s.account_ky.set_required_sort_code2(&sortcode);
        let i = &mut self.s.inqcust_commarea;
        i.initialize();
        i.move_inqcust_custno(&mut c.comm_custno_stored());
        let resp = self.cics.link(b"INQCUST ", i.as_bytes_mut())?;
        if resp != resp::NORMAL || i.inqcust_inq_success() != b"Y" {
            self.failed(b"1");
            return self.get_me_out_of_here();
        }
        self.customer_account_count()?;
        let counted = self.cics.eib.resp() == resp::NORMAL;
        if !counted || self.s.inqacccu_commarea.comm_success() == b"N" {
            self.cics.display(&[b"Error counting accounts"]);
            self.failed(b"9");
            return self.get_me_out_of_here();
        }
        let accounts = self.s.inqacccu_commarea.number_of_accounts();
        let accounts = accounts.expect("a COMP item").decimal();
        if accounts.compare(&literal(9).decimal()) == Ordering::Greater {
            self.failed(b"8");
            return self.get_me_out_of_here();
        }
        self.account_type_check()?;
        if self.s.dfhcommarea.comm_success() == b"N" {
            return self.get_me_out_of_here();
        }
        self.enq_named_counter()?;
        self.find_next_account()?;
        self.write_account_db2()?;
        self.get_me_out_of_here()
    }

    /// `ENQ-NAMED-COUNTER` (`src/base/cobol_src/CREACC.cbl:385-385`).
    ///
    /// ```text
    ///        ENQ-NAMED-COUNTER SECTION.
    /// ```
    fn enq_named_counter(&mut self) -> Result<(), Leave> {
        self.enc010()
    }

    /// `ENC010` (`src/base/cobol_src/CREACC.cbl:386-401`).
    ///
    /// ```text
    ///        ENC010.
    ///
    ///            MOVE SORTCODE TO NCS-ACC-NO-TEST-SORT.
    ///
    ///            EXEC CICS ENQ
    ///               RESOURCE(NCS-ACC-NO-NAME)
    ///               LENGTH(16)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///              MOVE 'N' TO COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE '3' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    /// ```
    fn enc010(&mut self) -> Result<(), Leave> {
        let counter = self.counter();
        let resp = self.cics.enq(&counter);
        self.s.ws_cics_work_area.set_ws_cics_resp(&literal(resp));
        if resp != resp::NORMAL {
            self.failed(b"3");
            return self.get_me_out_of_here();
        }
        Ok(())
    }

    /// `DEQ-NAMED-COUNTER` (`src/base/cobol_src/CREACC.cbl:407-407`).
    ///
    /// ```text
    ///        DEQ-NAMED-COUNTER SECTION.
    /// ```
    fn deq_named_counter(&mut self) -> Result<(), Leave> {
        self.dnc010()
    }

    /// `DNC010` (`src/base/cobol_src/CREACC.cbl:408-423`).
    ///
    /// ```text
    ///        DNC010.
    ///
    ///            MOVE SORTCODE TO NCS-ACC-NO-TEST-SORT.
    ///
    ///            EXEC CICS DEQ
    ///               RESOURCE(NCS-ACC-NO-NAME)
    ///               LENGTH(16)
    ///               RESP(WS-CICS-RESP)
    ///               RESP2(WS-CICS-RESP2)
    ///            END-EXEC.
    ///
    ///            IF WS-CICS-RESP NOT = DFHRESP(NORMAL)
    ///              MOVE 'N' TO COMM-SUCCESS IN DFHCOMMAREA
    ///              MOVE '5' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///              PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    /// ```
    fn dnc010(&mut self) -> Result<(), Leave> {
        let counter = self.counter();
        let resp = self.cics.deq(&counter);
        if resp != resp::NORMAL {
            self.failed(b"5");
            return self.get_me_out_of_here();
        }
        Ok(())
    }

    /// `FIND-NEXT-ACCOUNT` (`src/base/cobol_src/CREACC.cbl:429-429`).
    ///
    /// ```text
    ///        FIND-NEXT-ACCOUNT SECTION.
    /// ```
    fn find_next_account(&mut self) -> Result<(), Leave> {
        self.fna010()
    }

    /// `FNA010` (`src/base/cobol_src/CREACC.cbl:430-765`).
    ///
    /// ```text
    ///        FNA010.
    ///
    ///            MOVE 1 TO NCS-ACC-NO-INC.
    ///
    ///            INITIALIZE OUTPUT-DATA.
    ///
    ///       * <<sortcode>>-ACCOUNT-LAST
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            MOVE ZERO TO HV-CONTROL-VALUE-NUM
    ///            MOVE SPACES TO HV-CONTROL-VALUE-STR
    ///            STRING REQUIRED-SORT-CODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-LAST' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///            EXEC SQL
    ///               SELECT CONTROL_NAME,
    ///                        CONTROL_VALUE_NUM,
    ///                        CONTROL_VALUE_STR
    ///               INTO :HV-CONTROL-NAME,
    ///                       :HV-CONTROL-VALUE-NUM,
    ///                       :HV-CONTROL-VALUE-STR
    ///               FROM CONTROL
    ///               WHERE CONTROL_NAME = :HV-CONTROL-NAME
    ///            END-EXEC.
    ///
    ///            IF SQLCODE IS NOT EQUAL TO ZERO
    ///
    ///              MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///       *
    ///       *      Preserve the RESP and RESP2, then set up the
    ///       *      standard ABEND info before getting the applid,
    ///       *      date/time etc. and linking to the Abend Handler
    ///       *      program.
    ///       *
    ///              INITIALIZE ABNDINFO-REC
    ///              MOVE EIBRESP    TO ABND-RESPCODE
    ///              MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *      Get supplemental information
    ///       *
    ///              EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///              END-EXEC
    ///
    ///              MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///              MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///              PERFORM POPULATE-TIME-DATE2
    ///
    ///              MOVE WS-ORIG-DATE TO ABND-DATE
    ///              STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///              END-STRING
    ///
    ///              MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///              MOVE 'HNCS'      TO ABND-CODE
    ///
    ///              EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///              END-EXEC
    ///
    ///              MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///              STRING 'FNAND010 - ACCOUNT NCS '
    ///                     DELIMITED BY SIZE,
    ///                     NCS-ACC-NO-NAME DELIMITED BY SIZE,
    ///                     ' Cannot be accessed and DB2 SELECT failed.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///              END-STRING
    ///
    ///              EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///              END-EXEC
    ///
    ///
    ///              DISPLAY 'CREACC - ACCOUNT NCS ' NCS-ACC-NO-NAME
    ///                 ' CANNOT BE ACCESSED AND DB2 SELECT FAILED. SQLCODE='
    ///                 SQLCODE-DISPLAY
    ///
    ///              EXEC CICS ABEND
    ///                        ABCODE('HNCS')
    ///                        NODUMP
    ///              END-EXEC
    ///            ELSE
    ///       D      MOVE SQLCODE TO SQLCODE-DISPLAY
    ///       D      DISPLAY 'SELECT WAS ' SQLCODE-DISPLAY ' AND FOUND '
    ///       D        HV-CONTROL-VALUE-NUM
    ///              ADD 1 TO HV-CONTROL-VALUE-NUM GIVING
    ///              COMM-NUMBER ACCOUNT-NUMBER REQUIRED-ACCT-NUMBER3
    ///              NCS-ACC-NO-VALUE HV-CONTROL-VALUE-NUM
    ///
    ///              EXEC SQL
    ///                UPDATE CONTROL
    ///                SET CONTROL_VALUE_NUM = :HV-CONTROL-VALUE-NUM
    ///                WHERE (CONTROL_NAME = :HV-CONTROL-NAME)
    ///              END-EXEC
    ///              IF SQLCODE IS NOT EQUAL TO ZERO
    ///                MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///       *
    ///       *        Preserve the RESP and RESP2, then set up the
    ///       *        standard ABEND info before getting the applid,
    ///       *        date/time etc. and linking to the Abend Handler
    ///       *        program.
    ///       *
    ///                INITIALIZE ABNDINFO-REC
    ///                MOVE EIBRESP    TO ABND-RESPCODE
    ///                MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *        Get supplemental information
    ///       *
    ///                EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                END-EXEC
    ///
    ///                MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                PERFORM POPULATE-TIME-DATE2
    ///
    ///                MOVE WS-ORIG-DATE TO ABND-DATE
    ///                STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///                END-STRING
    ///
    ///                MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                MOVE 'HNCS'      TO ABND-CODE
    ///
    ///                EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                END-EXEC
    ///
    ///                MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///                STRING 'FNAND010(2) - ACCOUNT NCS '
    ///                     DELIMITED BY SIZE,
    ///                     NCS-ACC-NO-NAME DELIMITED BY SIZE,
    ///                     ' Cannot be accessed and DB2 UPDATE failed.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///                END-STRING
    ///
    ///                EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///                END-EXEC
    ///
    ///
    ///                DISPLAY 'CREACC - ACCOUNT NCS ' NCS-ACC-NO-NAME
    ///                   ' CANNOT BE ACCESSED AND DB2 UPDATE FAILED. SQLCODE='
    ///                 SQLCODE-DISPLAY
    ///
    ///                EXEC CICS ABEND
    ///                          ABCODE('HNCS')
    ///                          NODUMP
    ///                END-EXEC
    ///              END-IF
    ///            END-IF
    ///
    ///            MOVE NCS-ACC-NO-VALUE TO
    ///            COMM-NUMBER ACCOUNT-NUMBER REQUIRED-ACCT-NUMBER3.
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            MOVE ZERO TO HV-CONTROL-VALUE-NUM
    ///            MOVE SPACES TO HV-CONTROL-VALUE-STR
    ///            STRING SORTCODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-COUNT' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///            EXEC SQL
    ///               SELECT CONTROL_NAME,
    ///                        CONTROL_VALUE_NUM,
    ///                        CONTROL_VALUE_STR
    ///               INTO :HV-CONTROL-NAME,
    ///                       :HV-CONTROL-VALUE-NUM,
    ///                       :HV-CONTROL-VALUE-STR
    ///               FROM CONTROL
    ///               WHERE CONTROL_NAME = :HV-CONTROL-NAME
    ///            END-EXEC.
    ///
    ///            IF SQLCODE IS NOT EQUAL TO ZERO
    ///              MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///       *
    ///       *      Preserve the RESP and RESP2, then set up the
    ///       *      standard ABEND info before getting the applid,
    ///       *      date/time etc. and linking to the Abend Handler
    ///       *      program.
    ///       *
    ///              INITIALIZE ABNDINFO-REC
    ///              MOVE EIBRESP    TO ABND-RESPCODE
    ///              MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *      Get supplemental information
    ///       *
    ///              EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///              END-EXEC
    ///
    ///              MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///              MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///              PERFORM POPULATE-TIME-DATE2
    ///
    ///              MOVE WS-ORIG-DATE TO ABND-DATE
    ///              STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///              END-STRING
    ///
    ///              MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///              MOVE 'HNCS'      TO ABND-CODE
    ///
    ///              EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///              END-EXEC
    ///
    ///              MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///              STRING 'FNAND010(3) - ACCOUNT NCS '
    ///                     DELIMITED BY SIZE,
    ///                     NCS-ACC-NO-NAME DELIMITED BY SIZE,
    ///                     ' Cannot be accessed and DB2 SELECT failed.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///              END-STRING
    ///
    ///              EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///              END-EXEC
    ///
    ///
    ///              DISPLAY 'CREACC - ACCOUNT NCS ' NCS-ACC-NO-NAME
    ///                 ' CANNOT BE ACCESSED AND DB2 SELECT FAILED. SQLCODE='
    ///                 SQLCODE-DISPLAY
    ///
    ///              EXEC CICS ABEND
    ///                        ABCODE('HNCS')
    ///                        NODUMP
    ///              END-EXEC
    ///            ELSE
    ///       D      MOVE SQLCODE TO SQLCODE-DISPLAY
    ///       D      DISPLAY 'SELECT WAS ' SQLCODE-DISPLAY ' AND FOUND '
    ///       D        HV-CONTROL-VALUE-NUM
    ///              ADD 1 TO HV-CONTROL-VALUE-NUM GIVING
    ///              HV-CONTROL-VALUE-NUM
    ///
    ///              EXEC SQL
    ///                UPDATE CONTROL
    ///                SET CONTROL_VALUE_NUM = :HV-CONTROL-VALUE-NUM
    ///                WHERE (CONTROL_NAME = :HV-CONTROL-NAME)
    ///              END-EXEC
    ///              IF SQLCODE IS NOT EQUAL TO ZERO
    ///                MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///       *
    ///       *        Preserve the RESP and RESP2, then set up the
    ///       *        standard ABEND info before getting the applid,
    ///       *        date/time etc. and linking to the Abend Handler
    ///       *        program.
    ///       *
    ///                INITIALIZE ABNDINFO-REC
    ///                MOVE EIBRESP    TO ABND-RESPCODE
    ///                MOVE EIBRESP2   TO ABND-RESP2CODE
    ///       *
    ///       *        Get supplemental information
    ///       *
    ///                EXEC CICS ASSIGN APPLID(ABND-APPLID)
    ///                END-EXEC
    ///
    ///                MOVE EIBTASKN   TO ABND-TASKNO-KEY
    ///                MOVE EIBTRNID   TO ABND-TRANID
    ///
    ///                PERFORM POPULATE-TIME-DATE2
    ///
    ///                MOVE WS-ORIG-DATE TO ABND-DATE
    ///                STRING WS-TIME-NOW-GRP-HH DELIMITED BY SIZE,
    ///                     ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE,
    ///                      ':' DELIMITED BY SIZE,
    ///                      WS-TIME-NOW-GRP-MM DELIMITED BY SIZE
    ///                      INTO ABND-TIME
    ///                END-STRING
    ///
    ///                MOVE WS-U-TIME   TO ABND-UTIME-KEY
    ///                MOVE 'HNCS'      TO ABND-CODE
    ///
    ///                EXEC CICS ASSIGN PROGRAM(ABND-PROGRAM)
    ///                END-EXEC
    ///
    ///                MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///                STRING 'FNAND010(4) - ACCOUNT NCS '
    ///                     DELIMITED BY SIZE,
    ///                     NCS-ACC-NO-NAME DELIMITED BY SIZE,
    ///                     ' Cannot be accessed and DB2 UPDATE failed.'
    ///                     DELIMITED BY SIZE,
    ///                     ' EIBRESP=' DELIMITED BY SIZE,
    ///                     ABND-RESPCODE DELIMITED BY SIZE,
    ///                     ' RESP2=' DELIMITED BY SIZE,
    ///                     ABND-RESP2CODE DELIMITED BY SIZE
    ///                     INTO ABND-FREEFORM
    ///                END-STRING
    ///
    ///                EXEC CICS LINK PROGRAM(WS-ABEND-PGM)
    ///                         COMMAREA(ABNDINFO-REC)
    ///                END-EXEC
    ///
    ///
    ///                DISPLAY 'CREACC - ACCOUNT NCS ' NCS-ACC-NO-NAME
    ///                   ' CANNOT BE ACCESSED AND DB2 UPDATE FAILED. SQLCODE='
    ///                 SQLCODE-DISPLAY
    ///
    ///                EXEC CICS ABEND
    ///                          ABCODE('HNCS')
    ///                          NODUMP
    ///                END-EXEC
    ///              END-IF
    ///            END-IF.
    /// ```
    fn fna010(&mut self) -> Result<(), Leave> {
        self.s.output_data.initialize();
        let number = self.count_up(b"-ACCOUNT-LAST", [b"FNAND010", b"FNAND010(2)"])?;
        let number = literal(number);
        self.s.ncs_acc_no_stuff.set_ncs_acc_no_value(&number);
        self.s.dfhcommarea.set_comm_number(&number);
        self.s.output_data.set_account_number(&number);
        self.count_up(b"-ACCOUNT-COUNT", [b"FNAND010(3)", b"FNAND010(4)"])?;
        Ok(())
    }

    /// `WRITE-ACCOUNT-DB2` (`src/base/cobol_src/CREACC.cbl:774-774`).
    ///
    /// ```text
    ///        WRITE-ACCOUNT-DB2 SECTION.
    /// ```
    fn write_account_db2(&mut self) -> Result<(), Leave> {
        self.wad010()
    }

    /// `WAD010` (`src/base/cobol_src/CREACC.cbl:775-914`).
    ///
    /// ```text
    ///        WAD010.
    ///
    ///            INITIALIZE HOST-ACCOUNT-ROW.
    ///            MOVE 'ACCT' TO HV-ACCOUNT-EYECATCHER.
    ///            MOVE COMM-CUSTNO IN DFHCOMMAREA  TO HV-ACCOUNT-CUST-NO.
    ///            MOVE SORTCODE  TO HV-ACCOUNT-SORTCODE.
    ///
    ///            MOVE NCS-ACC-NO-VALUE TO NCS-ACC-NO-DISP.
    ///            MOVE NCS-ACC-NO-DISP(9:8) TO HV-ACCOUNT-ACC-NO.
    ///            MOVE COMM-ACC-TYPE IN DFHCOMMAREA    TO HV-ACCOUNT-ACC-TYPE.
    ///            MOVE COMM-INT-RT      TO HV-ACCOUNT-INT-RATE.
    ///            MOVE COMM-OVERDR-LIM  TO HV-ACCOUNT-OVERDRAFT-LIM.
    ///            MOVE COMM-AVAIL-BAL IN DFHCOMMAREA   TO HV-ACCOUNT-AVAIL-BAL.
    ///            MOVE COMM-ACT-BAL     TO HV-ACCOUNT-ACTUAL-BAL.
    ///
    ///            PERFORM CALCULATE-DATES.
    ///
    ///       *
    ///       *    Convert gregorian date (YYYYMMDD) to an integer
    ///       *
    ///            STRING WS-ORIG-DATE-YYYY DELIMITED BY SIZE,
    ///                   WS-ORIG-DATE-MM   DELIMITED BY SIZE,
    ///                   WS-ORIG-DATE-DD   DELIMITED BY SIZE
    ///            INTO WS-STDT-X.
    ///
    ///            MOVE WS-STDT-9-NUM TO WS-STDT-9-NUMERIC.
    ///
    ///            COMPUTE WS-INTEGER =
    ///               FUNCTION INTEGER-OF-DATE(WS-STDT-9-NUMERIC).
    ///
    ///       *
    ///       *    Add 30 days to the date
    ///       *
    ///            COMPUTE WS-INTEGER = WS-INTEGER + 30.
    ///
    ///       *
    ///       *    Convert integer date back to a Gregorian date (YYYYMMDD)
    ///       *
    ///            COMPUTE WS-FUTURE-DATE =
    ///               FUNCTION DATE-OF-INTEGER (WS-INTEGER).
    ///
    ///       *
    ///       *    Store the answer back in the  Next Statement Date
    ///       *
    ///            MOVE WS-FUTURE-DATE      TO WS-FUT-9.
    ///            MOVE WS-FUT-X-YY         TO HV-ACCOUNT-NEXT-STMT-YEAR.
    ///            MOVE '.'                 TO HV-ACCOUNT-NEXT-STMT-DELIM2.
    ///            MOVE WS-FUT-X-MM         TO HV-ACCOUNT-NEXT-STMT-MONTH.
    ///            MOVE '.'                 TO HV-ACCOUNT-NEXT-STMT-DELIM1.
    ///            MOVE WS-FUT-X-DD         TO HV-ACCOUNT-NEXT-STMT-DAY.
    ///
    ///            EXEC SQL
    ///               INSERT INTO ACCOUNT
    ///                      (ACCOUNT_EYECATCHER,
    ///                       ACCOUNT_CUSTOMER_NUMBER,
    ///                       ACCOUNT_SORTCODE,
    ///                       ACCOUNT_NUMBER,
    ///                       ACCOUNT_TYPE,
    ///                       ACCOUNT_INTEREST_RATE,
    ///                       ACCOUNT_OPENED,
    ///                       ACCOUNT_OVERDRAFT_LIMIT,
    ///                       ACCOUNT_LAST_STATEMENT,
    ///                       ACCOUNT_NEXT_STATEMENT,
    ///                       ACCOUNT_AVAILABLE_BALANCE,
    ///                       ACCOUNT_ACTUAL_BALANCE
    ///                       )
    ///               VALUES (:HV-ACCOUNT-EYECATCHER,
    ///                       :HV-ACCOUNT-CUST-NO,
    ///                       :HV-ACCOUNT-SORTCODE,
    ///                       :HV-ACCOUNT-ACC-NO,
    ///                       :HV-ACCOUNT-ACC-TYPE,
    ///                       :HV-ACCOUNT-INT-RATE,
    ///                       :HV-ACCOUNT-OPENED,
    ///                       :HV-ACCOUNT-OVERDRAFT-LIM,
    ///                       :HV-ACCOUNT-LAST-STMT,
    ///                       :HV-ACCOUNT-NEXT-STMT,
    ///                       :HV-ACCOUNT-AVAIL-BAL,
    ///                       :HV-ACCOUNT-ACTUAL-BAL
    ///                      )
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Check if the INSERT was unsuccessful and take action.
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///               MOVE 'N' TO COMM-SUCCESS IN DFHCOMMAREA
    ///               MOVE '7' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///               PERFORM DEQ-NAMED-COUNTER
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
    ///               PERFORM GET-ME-OUT-OF-HERE
    ///            END-IF.
    ///
    ///       *
    ///       *    If the INSERT was successful the WRITE to PROCTRAN datastore
    ///       *
    ///            MOVE HV-ACCOUNT-SORTCODE       TO STORED-SORTCODE.
    ///            MOVE HV-ACCOUNT-ACC-NO         TO STORED-ACCNO.
    ///            MOVE HV-ACCOUNT-CUST-NO        TO STORED-CUSTNO.
    ///            MOVE HV-ACCOUNT-ACC-TYPE       TO STORED-ACCTYPE.
    ///            MOVE HV-ACCOUNT-LAST-STMT(1:2) TO STORED-LST-STMT(1:2).
    ///            MOVE HV-ACCOUNT-LAST-STMT(4:2) TO STORED-LST-STMT(3:2).
    ///            MOVE HV-ACCOUNT-LAST-STMT(7:4) TO STORED-LST-STMT(5:4).
    ///            MOVE HV-ACCOUNT-NEXT-STMT(1:2) TO STORED-NXT-STMT(1:2).
    ///            MOVE HV-ACCOUNT-NEXT-STMT(4:2) TO STORED-NXT-STMT(3:2).
    ///            MOVE HV-ACCOUNT-NEXT-STMT(7:4) TO STORED-NXT-STMT(5:4).
    ///
    ///            PERFORM WRITE-PROCTRAN.
    ///
    ///            PERFORM DEQ-NAMED-COUNTER.
    ///
    ///       *
    ///       *    Set up the missing data in the COMMAREA ready for return
    ///       *
    ///            MOVE HV-ACCOUNT-SORTCODE    TO COMM-SORTCODE.
    ///            MOVE HV-ACCOUNT-ACC-NO      TO COMM-NUMBER.
    ///
    ///            MOVE HV-ACCOUNT-OPENED-DAY(1:2)
    ///              TO COMM-OPENED IN DFHCOMMAREA(1:2).
    ///            MOVE HV-ACCOUNT-OPENED-MONTH(1:2)
    ///              TO COMM-OPENED IN DFHCOMMAREA(3:2).
    ///            MOVE HV-ACCOUNT-OPENED-YEAR(1:4)
    ///              TO COMM-OPENED IN DFHCOMMAREA(5:4).
    ///            MOVE HV-ACCOUNT-LAST-STMT-DAY(1:2)
    ///               TO COMM-LAST-STMT-DT IN DFHCOMMAREA(1:2).
    ///            MOVE HV-ACCOUNT-LAST-STMT-MONTH(1:2)
    ///               TO COMM-LAST-STMT-DT IN DFHCOMMAREA(3:2).
    ///            MOVE HV-ACCOUNT-LAST-STMT-YEAR(1:4)
    ///               TO COMM-LAST-STMT-DT IN DFHCOMMAREA(5:4).
    ///            MOVE HV-ACCOUNT-NEXT-STMT-DAY(1:2)
    ///               TO COMM-NEXT-STMT-DT IN DFHCOMMAREA(1:2).
    ///            MOVE HV-ACCOUNT-NEXT-STMT-MONTH(1:2)
    ///               TO COMM-NEXT-STMT-DT IN DFHCOMMAREA(3:2).
    ///            MOVE HV-ACCOUNT-NEXT-STMT-YEAR(1:4)
    ///               TO COMM-NEXT-STMT-DT IN DFHCOMMAREA(5:4).
    ///
    ///            MOVE 'ACCT'                 TO COMM-EYECATCHER.
    ///            MOVE 'Y' TO COMM-SUCCESS IN DFHCOMMAREA.
    ///            MOVE ' ' TO COMM-FAIL-CODE IN DFHCOMMAREA.
    /// ```
    fn wad010(&mut self) -> Result<(), Leave> {
        self.calculate_dates()?;
        let c = &mut self.s.dfhcommarea;
        let number = self.s.ncs_acc_no_stuff.ncs_acc_no_value();
        let number = number.expect("a COMP item");
        self.s.ncs_acc_no_disp.set_ncs_acc_no_disp(&number);
        let h = &mut self.s.host_account_row;
        h.set_hv_account_eyecatcher(b"ACCT");
        h.set_hv_account_cust_no(&c.comm_custno_stored().bytes);
        h.set_hv_account_sortcode(self.s.sortcode.as_bytes());
        h.set_hv_account_acc_no(&self.s.ncs_acc_no_disp.as_bytes()[8..]);
        h.set_hv_account_acc_type(c.comm_acc_type());
        h.set_hv_account_overdraft_lim(&literal(c.comm_overdr_lim_stored().whole()));
        let row_bytes = h.as_bytes_mut();
        row_bytes[36..40].copy_from_slice(&c.comm_int_rt_stored().packed(4));
        // These MOVEs rewrite the sign of what they read, too.
        let (mut available, mut actual) = (c.comm_avail_bal_stored(), c.comm_act_bal_stored());
        row_bytes[74..81].copy_from_slice(&available.packed(7));
        row_bytes[81..88].copy_from_slice(&actual.packed(7));
        available.moved();
        actual.moved();
        c.set_comm_avail_bal_stored(&available);
        c.set_comm_act_bal_stored(&actual);
        // The next statement is due in 30 days, whatever the month.
        let date = h.hv_account_opened().to_vec();
        let today = [&date[6..], &date[3..5], &date[..2]].concat();
        let today = std::str::from_utf8(&today).expect("digits");
        let due = date_of_integer(integer_of_date(today.parse().expect("a date")) + 30);
        let due = format!(
            "{:02}.{:02}.{:04}",
            due % 100,
            due / 100 % 100,
            due / 10_000
        );
        h.set_hv_account_next_stmt(due.as_bytes());
        let code = self
            .cics
            .sql(INSERT, &hosts(h.as_bytes(), &ACCOUNT), &mut []);
        if code != 0 {
            self.failed(b"7");
            self.deq_named_counter()?;
            return self.get_me_out_of_here();
        }
        self.write_proctran()?;
        self.deq_named_counter()?;
        let (h, c) = (&self.s.host_account_row, &mut self.s.dfhcommarea);
        let ddmmyyyy = |d: &[u8]| digits(&[&d[..2], &d[3..5], &d[6..]].concat(), 8);
        c.set_comm_sortcode(&digits(h.hv_account_sortcode(), 6));
        c.set_comm_number(&digits(h.hv_account_acc_no(), 8));
        c.set_comm_opened(&ddmmyyyy(h.hv_account_opened()));
        c.set_comm_last_stmt_dt(&ddmmyyyy(h.hv_account_last_stmt()));
        c.set_comm_next_stmt_dt(&ddmmyyyy(h.hv_account_next_stmt()));
        c.set_comm_eyecatcher(b"ACCT");
        c.set_comm_success(b"Y");
        c.set_comm_fail_code(b" ");
        Ok(())
    }

    /// `WRITE-PROCTRAN` (`src/base/cobol_src/CREACC.cbl:920-920`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN SECTION.
    /// ```
    fn write_proctran(&mut self) -> Result<(), Leave> {
        self.wp010()
    }

    /// `WP010` (`src/base/cobol_src/CREACC.cbl:921-923`).
    ///
    /// ```text
    ///        WP010.
    ///
    ///                PERFORM WRITE-PROCTRAN-DB2.
    /// ```
    fn wp010(&mut self) -> Result<(), Leave> {
        self.write_proctran_db2()
    }

    /// `WRITE-PROCTRAN-DB2` (`src/base/cobol_src/CREACC.cbl:928-928`).
    ///
    /// ```text
    ///        WRITE-PROCTRAN-DB2 SECTION.
    /// ```
    fn write_proctran_db2(&mut self) -> Result<(), Leave> {
        self.wpd010()
    }

    /// `WPD010` (`src/base/cobol_src/CREACC.cbl:929-1062`).
    ///
    /// ```text
    ///        WPD010.
    ///       *
    ///       *    Write the successfully processed transaction to the PROCTRAN
    ///       *    table.
    ///       *
    ///            INITIALIZE HOST-PROCTRAN-ROW.
    ///            INITIALIZE WS-EIBTASKN12.
    ///
    ///            MOVE 'PRTR'   TO HV-PROCTRAN-EYECATCHER.
    ///            MOVE SORTCODE TO HV-PROCTRAN-SORT-CODE.
    ///            MOVE STORED-ACCNO TO HV-PROCTRAN-ACC-NUMBER.
    ///            MOVE EIBTASKN TO WS-EIBTASKN12.
    ///            MOVE WS-EIBTASKN12 TO HV-PROCTRAN-REF.
    ///
    ///       *
    ///       *    Populate the time and date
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
    ///            MOVE STORED-CUSTNO     TO HV-PROCTRAN-DESC(1:10).
    ///            MOVE STORED-ACCTYPE    TO HV-PROCTRAN-DESC(11:8).
    ///            MOVE STORED-LST-STMT   TO HV-PROCTRAN-DESC(19:8).
    ///            MOVE STORED-NXT-STMT   TO HV-PROCTRAN-DESC(27:8).
    ///            MOVE SPACES            TO HV-PROCTRAN-DESC(35:6).
    ///
    ///            MOVE 'OCA'             TO HV-PROCTRAN-TYPE.
    ///            MOVE 0                 TO HV-PROCTRAN-AMOUNT.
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
    ///       *    Check the SQLCODE
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               DISPLAY 'In CREACC (WPD010) '
    ///               'UNABLE TO WRITE TO PROCTRAN ROW DATASTORE'
    ///               ' RESP CODE=' WS-CICS-RESP, ' RESP2=' WS-CICS-RESP2
    ///               'WITH THE FOLLOWING DATA:' HOST-PROCTRAN-ROW
    ///
    ///
    ///               PERFORM DEQ-NAMED-COUNTER
    ///               MOVE SQLCODE TO SQLCODE-DISPLAY
    ///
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
    ///               PERFORM POPULATE-TIME-DATE2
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
    ///               MOVE SQLCODE-DISPLAY    TO ABND-SQLCODE
    ///
    ///               STRING 'WPD010  - PROCTRAN DB2 INSERT issue.'
    ///                     DELIMITED BY SIZE,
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
    ///               EXEC CICS ABEND
    ///                  ABCODE ('HWPT')
    ///               END-EXEC
    ///            END-IF.
    /// ```
    fn wpd010(&mut self) -> Result<(), Leave> {
        let (task, date, time) = processed(self.cics);
        let h = &self.s.host_account_row;
        let p = &mut self.s.host_proctran_row;
        p.initialize();
        p.set_hv_proctran_eyecatcher(b"PRTR");
        p.set_hv_proctran_sort_code(h.hv_account_sortcode());
        p.set_hv_proctran_acc_number(h.hv_account_acc_no());
        p.set_hv_proctran_ref(&task);
        p.set_hv_proctran_time(&time);
        p.set_hv_proctran_date(&date);
        let ddmmyyyy = |d: &[u8]| [&d[..2], &d[3..5], &d[6..]].concat();
        let desc = [
            h.hv_account_cust_no(),
            h.hv_account_acc_type(),
            &ddmmyyyy(h.hv_account_last_stmt()),
            &ddmmyyyy(h.hv_account_next_stmt()),
        ];
        p.set_hv_proctran_desc(&desc.concat());
        p.set_hv_proctran_type(b"OCA");
        let row = p.as_bytes().to_vec();
        let code = self
            .cics
            .sql(INSERT_PROCTRAN, &hosts(&row, &PROCTRAN), &mut []);
        if code == 0 {
            return Ok(());
        }
        // The RESP it shows is the ENQ's.
        self.cics.display(&[
            b"In CREACC (WPD010) UNABLE TO WRITE TO PROCTRAN ROW DATASTORE",
            b" RESP CODE=",
            binary(resp::NORMAL).as_bytes(),
            b" RESP2=",
            binary(0).as_bytes(),
            b"WITH THE FOLLOWING DATA:",
            &row,
        ]);
        self.deq_named_counter()?;
        let (resp, resp2) = resps(self.cics);
        let text: [&[u8]; 5] = [
            b"WPD010  - PROCTRAN DB2 INSERT issue.",
            b" EIBRESP=",
            &signed(resp),
            b" RESP2=",
            &signed(resp2),
        ];
        report(self.cics, b"HWPT", (resp, resp2), code, &text)?;
        Err(self.cics.abend(b"HWPT").into())
    }

    /// `GET-ME-OUT-OF-HERE` (`src/base/cobol_src/CREACC.cbl:1068-1068`).
    ///
    /// ```text
    ///        GET-ME-OUT-OF-HERE SECTION.
    /// ```
    fn get_me_out_of_here(&mut self) -> Result<(), Leave> {
        self.gmofh010()
    }

    /// `GMOFH010` (`src/base/cobol_src/CREACC.cbl:1069-1074`).
    ///
    /// ```text
    ///        GMOFH010.
    ///       *
    ///       *    Finish
    ///       *
    ///            EXEC CICS RETURN
    ///            END-EXEC.
    /// ```
    fn gmofh010(&mut self) -> Result<(), Leave> {
        self.cics.return_(None, b"")?;
        Err(Leave::Ended)
    }

    /// `CUSTOMER-ACCOUNT-COUNT` (`src/base/cobol_src/CREACC.cbl:1080-1080`).
    ///
    /// ```text
    ///        CUSTOMER-ACCOUNT-COUNT SECTION.
    /// ```
    fn customer_account_count(&mut self) -> Result<(), Leave> {
        self.cac010()
    }

    /// `CAC010` (`src/base/cobol_src/CREACC.cbl:1081-1092`).
    ///
    /// ```text
    ///        CAC010.
    ///            MOVE 20 TO NUMBER-OF-ACCOUNTS IN INQACCCU-COMMAREA.
    ///            MOVE COMM-CUSTNO IN DFHCOMMAREA
    ///              TO CUSTOMER-NUMBER IN INQACCCU-COMMAREA.
    ///
    ///            SET COMM-PCB-POINTER TO NULL
    ///
    ///            EXEC CICS LINK PROGRAM('INQACCCU')
    ///                 COMMAREA(INQACCCU-COMMAREA)
    ///                 RESP(WS-CICS-RESP)
    ///                 SYNCONRETURN
    ///            END-EXEC.
    /// ```
    fn cac010(&mut self) -> Result<(), Leave> {
        let i = &mut self.s.inqacccu_commarea;
        i.set_number_of_accounts(&literal(20));
        i.move_customer_number(&mut self.s.dfhcommarea.comm_custno_stored());
        i.set_comm_pcb_pointer(&[0; 8]); // SET ... TO NULL
        self.cics.link(b"INQACCCU", i.as_bytes_mut())?;
        Ok(())
    }

    /// `CALCULATE-DATES` (`src/base/cobol_src/CREACC.cbl:1098-1098`).
    ///
    /// ```text
    ///        CALCULATE-DATES SECTION.
    /// ```
    fn calculate_dates(&mut self) -> Result<(), Leave> {
        self.cd010()
    }

    /// `CD010` (`src/base/cobol_src/CREACC.cbl:1099-1203`).
    ///
    /// ```text
    ///        CD010.
    ///       *
    ///       *    Store today's date as the ACCOUNT-OPENED date and calculate
    ///       *    the LAST-STMT-DATE (which should be today) and the
    ///       *    NEXT-STMT-DATE (which should be today + 30 days).
    ///       *
    ///
    ///       *
    ///       *    Populate the time and date
    ///       *
    ///            EXEC CICS ASKTIME
    ///               ABSTIME(WS-U-TIME)
    ///            END-EXEC.
    ///
    ///            EXEC CICS FORMATTIME
    ///                      ABSTIME(WS-U-TIME)
    ///                      DDMMYYYY(WS-ORIG-DATE)
    ///                      TIME(PROC-TRAN-TIME OF PROCTRAN-AREA)
    ///                      DATESEP
    ///            END-EXEC.
    ///
    ///       *
    ///       *    Convert gregorian date (YYYYMMDD) to an integer
    ///       *
    ///
    ///            STRING WS-ORIG-DATE-YYYY DELIMITED BY SIZE,
    ///                   WS-ORIG-DATE-MM   DELIMITED BY SIZE,
    ///                   WS-ORIG-DATE-DD   DELIMITED BY SIZE
    ///               INTO WS-STDT-X.
    ///
    ///            MOVE WS-STDT-9-NUM TO WS-STDT-9-NUMERIC.
    ///
    ///            COMPUTE WS-INTEGER =
    ///               FUNCTION INTEGER-OF-DATE(WS-STDT-9-NUMERIC).
    ///
    ///       *
    ///       *    Add 30 days to the date
    ///       *
    ///            EVALUATE WS-ORIG-DATE-MM
    ///               WHEN 1
    ///               WHEN 3
    ///               WHEN 5
    ///               WHEN 7
    ///               WHEN 8
    ///               WHEN 10
    ///               WHEN 12
    ///                  COMPUTE WS-INTEGER = WS-INTEGER + 30
    ///               WHEN 9
    ///               WHEN 4
    ///               WHEN 6
    ///               WHEN 11
    ///                  COMPUTE WS-INTEGER = WS-INTEGER + 30
    ///               WHEN 2
    ///                  COMPUTE WS-INTEGER = WS-INTEGER + 28
    ///                  DIVIDE WS-ORIG-DATE-YYYY BY 4 GIVING DONT-CARE
    ///                  REMAINDER LEAP-YEAR
    ///
    ///                  IF LEAP-YEAR = ZERO
    ///                     DIVIDE WS-ORIG-DATE-YYYY BY 100 GIVING DONT-CARE
    ///                        REMAINDER LEAP-YEAR
    ///
    ///                     IF LEAP-YEAR > 0
    ///                        ADD 1 TO WS-INTEGER GIVING WS-INTEGER
    ///                     ELSE
    ///                        DIVIDE WS-ORIG-DATE-YYYY BY 400 GIVING DONT-CARE
    ///                           REMAINDER LEAP-YEAR
    ///                        IF LEAP-YEAR = ZERO
    ///                          ADD 1 TO WS-INTEGER GIVING WS-INTEGER
    ///                        END-IF
    ///                     END-IF
    ///                  END-IF
    ///
    ///            END-EVALUATE.
    ///
    ///
    ///       *
    ///       *    Convert integer date back to a Gregorian date (YYYYMMDD)
    ///       *
    ///            COMPUTE WS-FUTURE-DATE =
    ///               FUNCTION DATE-OF-INTEGER (WS-INTEGER).
    ///
    ///       *
    ///       *    Store the answer back in the Next Statement Date
    ///       *
    ///
    ///            MOVE WS-FUTURE-DATE(1:4) TO ACCOUNT-NEXT-STMT-DATE(5:4).
    ///            MOVE WS-FUTURE-DATE(5:2) TO ACCOUNT-NEXT-STMT-DATE(3:2).
    ///            MOVE WS-FUTURE-DATE(7:2) TO ACCOUNT-NEXT-STMT-DATE(1:2).
    ///
    ///            MOVE WS-ORIG-DATE-DD   TO ACCOUNT-OPENED(1:2).
    ///            MOVE WS-ORIG-DATE-MM   TO ACCOUNT-OPENED(3:2).
    ///            MOVE WS-ORIG-DATE-YYYY TO ACCOUNT-OPENED(5:4).
    ///            MOVE ACCOUNT-OPENED    TO ACCOUNT-LAST-STMT-DATE.
    ///
    ///            MOVE WS-ORIG-DATE-DD   TO HV-ACCOUNT-OPENED-DAY.
    ///            MOVE '.'               TO HV-ACCOUNT-OPENED-DELIM1.
    ///            MOVE WS-ORIG-DATE-MM   TO HV-ACCOUNT-OPENED-MONTH.
    ///            MOVE '.'               TO HV-ACCOUNT-OPENED-DELIM2.
    ///            MOVE WS-ORIG-DATE-YYYY TO HV-ACCOUNT-OPENED-YEAR.
    ///
    ///            MOVE WS-ORIG-DATE-DD   TO HV-ACCOUNT-LAST-STMT-DAY.
    ///            MOVE '.'               TO HV-ACCOUNT-LAST-STMT-DELIM1.
    ///            MOVE WS-ORIG-DATE-MM   TO HV-ACCOUNT-LAST-STMT-MONTH.
    ///            MOVE '.'               TO HV-ACCOUNT-LAST-STMT-DELIM2.
    ///            MOVE WS-ORIG-DATE-YYYY TO HV-ACCOUNT-LAST-STMT-YEAR.
    /// ```
    fn cd010(&mut self) -> Result<(), Leave> {
        let mut date = [b' '; 10];
        self.cics.asktime(self.s.ws_u_time.as_bytes_mut());
        self.cics
            .formattime_ddmmyyyy(Some((&mut date, Some(b'/'))), Some((&mut [b' '; 6], None)));
        self.s.ws_orig_date.set_ws_orig_date(&date);
        // The original also works out here when a month from now is, by the
        // month's length and the leap year, for ACCOUNT-NEXT-STMT-DATE of
        // OUTPUT-DATA. Nothing reads it: WRITE-ACCOUNT-DB2 adds 30 days.
        let dotted = [&date[..2], b".", &date[3..5], b".", &date[6..]].concat();
        let h = &mut self.s.host_account_row;
        h.initialize();
        h.set_hv_account_opened(&dotted);
        h.set_hv_account_last_stmt(&dotted);
        Ok(())
    }

    /// `ACCOUNT-TYPE-CHECK` (`src/base/cobol_src/CREACC.cbl:1209-1209`).
    ///
    /// ```text
    ///        ACCOUNT-TYPE-CHECK SECTION.
    /// ```
    fn account_type_check(&mut self) -> Result<(), Leave> {
        self.atc010()
    }

    /// `ATC010` (`src/base/cobol_src/CREACC.cbl:1210-1225`).
    ///
    /// ```text
    ///        ATC010.
    ///       *
    ///       *    Validate that only ISA, MORTGAGE, SAVING, CURRENT and LOAN
    ///       *    are the only account types available.
    ///       *
    ///            EVALUATE TRUE
    ///               WHEN COMM-ACC-TYPE IN DFHCOMMAREA(1:3) = 'ISA'
    ///               WHEN COMM-ACC-TYPE IN DFHCOMMAREA(1:8) = 'MORTGAGE'
    ///               WHEN COMM-ACC-TYPE IN DFHCOMMAREA(1:6) = 'SAVING'
    ///               WHEN COMM-ACC-TYPE IN DFHCOMMAREA(1:7) = 'CURRENT'
    ///               WHEN COMM-ACC-TYPE IN DFHCOMMAREA(1:4) = 'LOAN'
    ///                  MOVE 'Y' TO COMM-SUCCESS OF DFHCOMMAREA
    ///               WHEN OTHER
    ///                  MOVE 'N' TO COMM-SUCCESS OF DFHCOMMAREA
    ///                  MOVE 'A' TO COMM-FAIL-CODE IN DFHCOMMAREA
    ///            END-EVALUATE.
    /// ```
    fn atc010(&mut self) -> Result<(), Leave> {
        const TYPES: [&[u8]; 5] = [b"ISA", b"MORTGAGE", b"SAVING", b"CURRENT", b"LOAN"];
        let c = &mut self.s.dfhcommarea;
        if TYPES.iter().any(|t| c.comm_acc_type().starts_with(t)) {
            c.set_comm_success(b"Y");
        } else {
            self.failed(b"A");
        }
        Ok(())
    }
}
