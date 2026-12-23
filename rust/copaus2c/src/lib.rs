//! COPAUS2C, an online (CICS) program, ported to Rust from
//! `app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records and storage (regenerated, never
//! edited), and `tests/goldens.rs` replays sessions the GnuCOBOL build
//! of the original ran under the CICS model (`cobol-cics`). Each
//! paragraph is a method below with its COBOL source. Each EXEC CICS and
//! EXEC SQL is a call on `self.cics`; a command that ends the task (RETURN)
//! returns `Err(Leave)`.

pub mod generated;

use cobol_cics::Host;
pub use cobol_cics::{Abend, Cics, Leave};
use cobol_record::cobol_decimal::{move_alphanumeric, Field, Pic, Store, Usage};
use cobol_record::runtime::{literal, string_into};
use cobol_record::Spec;
use generated::records::dclauthfrds::SPECS as TO;
use generated::records::dfhcommarea::{Dfhcommarea, SPECS as FROM};
use generated::storage::Storage;

/// Where an item is in its record.
fn at(specs: &[Spec], name: &str) -> Range<usize> {
    let spec = specs.iter().find(|s| s.name == name);
    let spec = spec.expect("an item of the record");
    spec.offset..spec.offset + spec.len
}

/// MOVE of an unsigned DISPLAY item to a packed one of as many digits, an
/// odd number: the low half of each byte is a digit, whatever it is, as
/// cobc's is.
fn packed(digits: &[u8]) -> Vec<u8> {
    let mut halves: Vec<u8> = digits.iter().map(|b| b & 0x0F).collect();
    halves.push(0x0C);
    halves.chunks(2).map(|h| h[0] << 4 | h[1]).collect()
}

const INSERT: &str = "\
    INSERT INTO CARDDEMO.AUTHFRDS (CARD_NUM ,AUTH_TS ,AUTH_TYPE ,CARD_EXPIRY_DATE \
    ,MESSAGE_TYPE ,MESSAGE_SOURCE ,AUTH_ID_CODE ,AUTH_RESP_CODE ,AUTH_RESP_REASON \
    ,PROCESSING_CODE ,TRANSACTION_AMT ,APPROVED_AMT ,MERCHANT_CATAGORY_CODE \
    ,ACQR_COUNTRY_CODE ,POS_ENTRY_MODE ,MERCHANT_ID ,MERCHANT_NAME ,MERCHANT_CITY \
    ,MERCHANT_STATE ,MERCHANT_ZIP ,TRANSACTION_ID ,MATCH_STATUS ,AUTH_FRAUD ,FRAUD_RPT_DATE \
    ,ACCT_ID ,CUST_ID) VALUES ( ? ,TIMESTAMP_FORMAT (?, 'YY-MM-DD HH24.MI.SSNNNNNN') ,? ,? \
    ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,? ,CURRENT DATE ,? ,? )";

const UPDATE: &str = "\
    UPDATE CARDDEMO.AUTHFRDS SET AUTH_FRAUD = ?, FRAUD_RPT_DATE = CURRENT DATE WHERE \
    CARD_NUM = ? AND AUTH_TS = TIMESTAMP_FORMAT (?, 'YY-MM-DD HH24.MI.SSNNNNNN')";
use std::ops::Range;

/// The program in one task: the region and its storage, fresh each task,
/// DFHCOMMAREA in it.
pub struct Program<'a> {
    cics: &'a mut Cics,
    s: Storage,
}

/// Run COPAUS2C in a task: what the region calls.
pub fn run(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = Program {
        cics,
        s: Storage::new(b""),
    };
    program.s.dfhcommarea =
        Dfhcommarea::from_bytes(&cobol_cics::passed::<272>(commarea)).expect("its length");
    cobol_cics::finished(program.main())?;
    // The program that LINKs to it gets the commarea back.
    let given_back = program.s.dfhcommarea.as_bytes();
    program.cics.returned(b"COPAUS2C", 0, given_back);
    Ok(())
}

impl Program<'_> {
    /// The task, from the PROCEDURE DIVISION (`app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:88`) to GOBACK
    /// or a command that ends it.
    fn main(&mut self) -> Result<(), Leave> {
        self.main_para()
    }

    /// WS-FRD-UPDT-SUCCESS and what to say of it.
    fn succeeded(&mut self, message: &[u8]) {
        self.s.dfhcommarea.set_ws_frd_update_status(b"S");
        self.s.dfhcommarea.set_ws_frd_act_msg(message);
    }

    /// WS-FRD-UPDT-FAILED, with the SQLCODE and SQLSTATE after `what`. The
    /// message keeps what the caller had after it.
    fn failed(&mut self, what: &[u8], code: i32) {
        let mut state = Field::new(Pic::new(5, 0, false, Usage::Display));
        move_alphanumeric(self.cics.sqlca().state(), &mut state);
        let v = &mut self.s.ws_variables;
        v.edit_ws_sqlcode(&literal(code));
        v.edit_ws_sqlstate(&state);
        let c = &mut self.s.dfhcommarea;
        c.set_ws_frd_update_status(b"F");
        let mut message = c.ws_frd_act_msg().to_vec();
        let parts = [what, v.ws_sqlcode(), b", STATE: ", v.ws_sqlstate()];
        string_into(&mut message, &parts);
        c.set_ws_frd_act_msg(&message);
    }

    /// `MAIN-PARA` (`app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:89-220`).
    ///
    /// ```text
    ///        MAIN-PARA.
    ///
    ///            EXEC CICS ASKTIME NOHANDLE
    ///               ABSTIME(WS-ABS-TIME)
    ///               NOHANDLE
    ///            END-EXEC
    ///            EXEC CICS FORMATTIME
    ///              ABSTIME(WS-ABS-TIME)
    ///              MMDDYY(WS-CUR-DATE)
    ///              DATESEP
    ///              NOHANDLE
    ///            END-EXEC
    ///            MOVE WS-CUR-DATE       TO PA-FRAUD-RPT-DATE
    ///
    ///            MOVE PA-AUTH-ORIG-DATE(1:2) TO WS-AUTH-YY
    ///            MOVE PA-AUTH-ORIG-DATE(3:2) TO WS-AUTH-MM
    ///            MOVE PA-AUTH-ORIG-DATE(5:2) TO WS-AUTH-DD
    ///
    ///            COMPUTE WS-AUTH-TIME = 999999999 - PA-AUTH-TIME-9C
    ///            MOVE WS-AUTH-TIME-AN(1:2) TO WS-AUTH-HH
    ///            MOVE WS-AUTH-TIME-AN(3:2) TO WS-AUTH-MI
    ///            MOVE WS-AUTH-TIME-AN(5:2) TO WS-AUTH-SS
    ///            MOVE WS-AUTH-TIME-AN(7:3) TO WS-AUTH-SSS
    ///
    ///            MOVE PA-CARD-NUM          TO CARD-NUM
    ///            MOVE WS-AUTH-TS           TO AUTH-TS
    ///            MOVE PA-AUTH-TYPE         TO AUTH-TYPE
    ///            MOVE PA-CARD-EXPIRY-DATE  TO CARD-EXPIRY-DATE
    ///            MOVE PA-MESSAGE-TYPE      TO MESSAGE-TYPE
    ///            MOVE PA-MESSAGE-SOURCE    TO MESSAGE-SOURCE
    ///            MOVE PA-AUTH-ID-CODE      TO AUTH-ID-CODE
    ///            MOVE PA-AUTH-RESP-CODE    TO AUTH-RESP-CODE
    ///            MOVE PA-AUTH-RESP-REASON  TO AUTH-RESP-REASON
    ///            MOVE PA-PROCESSING-CODE   TO PROCESSING-CODE
    ///            MOVE PA-TRANSACTION-AMT   TO TRANSACTION-AMT
    ///            MOVE PA-APPROVED-AMT      TO APPROVED-AMT
    ///            MOVE PA-MERCHANT-CATAGORY-CODE
    ///                                      TO MERCHANT-CATAGORY-CODE
    ///            MOVE PA-ACQR-COUNTRY-CODE TO ACQR-COUNTRY-CODE
    ///            MOVE PA-POS-ENTRY-MODE    TO POS-ENTRY-MODE
    ///            MOVE PA-MERCHANT-ID       TO MERCHANT-ID
    ///            MOVE LENGTH OF PA-MERCHANT-NAME TO MERCHANT-NAME-LEN
    ///            MOVE PA-MERCHANT-NAME     TO MERCHANT-NAME-TEXT
    ///            MOVE PA-MERCHANT-CITY     TO MERCHANT-CITY
    ///            MOVE PA-MERCHANT-STATE    TO MERCHANT-STATE
    ///            MOVE PA-MERCHANT-ZIP      TO MERCHANT-ZIP
    ///            MOVE PA-TRANSACTION-ID    TO TRANSACTION-ID
    ///            MOVE PA-MATCH-STATUS      TO MATCH-STATUS
    ///            MOVE WS-FRD-ACTION        TO AUTH-FRAUD
    ///            MOVE WS-ACCT-ID           TO ACCT-ID
    ///            MOVE WS-CUST-ID           TO CUST-ID
    ///
    ///            EXEC SQL
    ///                 INSERT INTO CARDDEMO.AUTHFRDS
    ///                       (CARD_NUM
    ///                       ,AUTH_TS
    ///                       ,AUTH_TYPE
    ///                       ,CARD_EXPIRY_DATE
    ///                       ,MESSAGE_TYPE
    ///                       ,MESSAGE_SOURCE
    ///                       ,AUTH_ID_CODE
    ///                       ,AUTH_RESP_CODE
    ///                       ,AUTH_RESP_REASON
    ///                       ,PROCESSING_CODE
    ///                       ,TRANSACTION_AMT
    ///                       ,APPROVED_AMT
    ///                       ,MERCHANT_CATAGORY_CODE
    ///                       ,ACQR_COUNTRY_CODE
    ///                       ,POS_ENTRY_MODE
    ///                       ,MERCHANT_ID
    ///                       ,MERCHANT_NAME
    ///                       ,MERCHANT_CITY
    ///                       ,MERCHANT_STATE
    ///                       ,MERCHANT_ZIP
    ///                       ,TRANSACTION_ID
    ///                       ,MATCH_STATUS
    ///                       ,AUTH_FRAUD
    ///                       ,FRAUD_RPT_DATE
    ///                       ,ACCT_ID
    ///                       ,CUST_ID)
    ///                   VALUES
    ///                     ( :CARD-NUM
    ///                      ,TIMESTAMP_FORMAT (:AUTH-TS,
    ///                                         'YY-MM-DD HH24.MI.SSNNNNNN')
    ///                      ,:AUTH-TYPE
    ///                      ,:CARD-EXPIRY-DATE
    ///                      ,:MESSAGE-TYPE
    ///                      ,:MESSAGE-SOURCE
    ///                      ,:AUTH-ID-CODE
    ///                      ,:AUTH-RESP-CODE
    ///                      ,:AUTH-RESP-REASON
    ///                      ,:PROCESSING-CODE
    ///                      ,:TRANSACTION-AMT
    ///                      ,:APPROVED-AMT
    ///                      ,:MERCHANT-CATAGORY-CODE
    ///                      ,:ACQR-COUNTRY-CODE
    ///                      ,:POS-ENTRY-MODE
    ///                      ,:MERCHANT-ID
    ///                      ,:MERCHANT-NAME
    ///                      ,:MERCHANT-CITY
    ///                      ,:MERCHANT-STATE
    ///                      ,:MERCHANT-ZIP
    ///                      ,:TRANSACTION-ID
    ///                      ,:MATCH-STATUS
    ///                      ,:AUTH-FRAUD
    ///                      ,CURRENT DATE
    ///                      ,:ACCT-ID
    ///                      ,:CUST-ID
    ///                     )
    ///            END-EXEC
    ///            IF SQLCODE = ZERO
    ///               SET WS-FRD-UPDT-SUCCESS TO TRUE
    ///               MOVE 'ADD SUCCESS'      TO WS-FRD-ACT-MSG
    ///            ELSE
    ///               IF SQLCODE = -803
    ///                  PERFORM FRAUD-UPDATE
    ///               ELSE
    ///                  SET WS-FRD-UPDT-FAILED  TO TRUE
    ///
    ///                  MOVE SQLCODE            TO WS-SQLCODE
    ///                  MOVE SQLSTATE           TO WS-SQLSTATE
    ///
    ///                  STRING ' SYSTEM ERROR DB2: CODE:' WS-SQLCODE
    ///                         ', STATE: ' WS-SQLSTATE   DELIMITED BY SIZE
    ///                  INTO WS-FRD-ACT-MSG
    ///                  END-STRING
    ///               END-IF
    ///            END-IF
    ///
    ///            EXEC CICS RETURN
    ///            END-EXEC
    ///            .
    /// ```
    fn main_para(&mut self) -> Result<(), Leave> {
        let mut abs_time = [0; 8];
        self.cics.asktime(&mut abs_time);
        let mut date = [b' '; 8];
        self.cics.formattime_mmddyy(&mut date, Some(b'/'));
        let v = &mut self.s.ws_variables;
        v.set_ws_cur_date(&date);
        let c = &mut self.s.dfhcommarea;
        c.set_pa_fraud_rpt_date(&date);

        let day = c.pa_auth_orig_date();
        v.set_ws_auth_yy(&day[..2]);
        v.set_ws_auth_mm(&day[2..4]);
        v.set_ws_auth_dd(&day[4..6]);
        // The time is kept as its complement, so that the latest comes first.
        // Bytes that are no packed number (a commarea too short) count as 0.
        let kept = c.pa_auth_time_9c().unwrap_or_else(|_| literal(0));
        let time = literal(999_999_999).decimal().sub(&kept.decimal());
        let mut shown = Field::new(Pic::new(9, 0, false, Usage::Display));
        shown.store(&time, Store::TRUNCATE).expect("it truncates");
        v.set_ws_auth_time(&shown);
        let digits = v.ws_auth_time_an().to_vec();
        v.set_ws_auth_hh(&digits[..2]);
        v.set_ws_auth_mi(&digits[2..4]);
        v.set_ws_auth_ss(&digits[4..6]);
        v.set_ws_auth_sss(&digits[6..9]);

        let d = &mut self.s.dclauthfrds;
        d.set_card_num(c.pa_card_num());
        d.set_auth_ts(v.ws_auth_ts());
        d.set_auth_type(c.pa_auth_type());
        d.set_card_expiry_date(c.pa_card_expiry_date());
        d.set_message_type(c.pa_message_type());
        d.set_message_source(c.pa_message_source());
        d.set_auth_id_code(c.pa_auth_id_code());
        d.set_auth_resp_code(c.pa_auth_resp_code());
        d.set_auth_resp_reason(c.pa_auth_resp_reason());
        d.set_processing_code(&c.pa_processing_code_stored().bytes);
        // The same picture: the bytes, whatever they are.
        let (from, to) = (c.as_bytes(), d.as_bytes_mut());
        to[at(&TO, "TRANSACTION-AMT")].copy_from_slice(&from[at(&FROM, "PA-TRANSACTION-AMT")]);
        to[at(&TO, "APPROVED-AMT")].copy_from_slice(&from[at(&FROM, "PA-APPROVED-AMT")]);
        d.set_merchant_catagory_code(c.pa_merchant_catagory_code());
        d.set_acqr_country_code(c.pa_acqr_country_code());
        d.set_pos_entry_mode(&literal(c.pa_pos_entry_mode_stored().whole()));
        d.set_merchant_id(c.pa_merchant_id());
        d.set_merchant_name_len(&literal(c.pa_merchant_name().len() as i32));
        d.set_merchant_name_text(c.pa_merchant_name());
        d.set_merchant_city(c.pa_merchant_city());
        d.set_merchant_state(c.pa_merchant_state());
        d.set_merchant_zip(c.pa_merchant_zip());
        d.set_transaction_id(c.pa_transaction_id());
        d.set_match_status(c.pa_match_status());
        d.set_auth_fraud(c.ws_frd_action());
        let to = d.as_bytes_mut();
        to[at(&TO, "ACCT-ID")].copy_from_slice(&packed(&c.ws_acct_id_stored().bytes));
        to[at(&TO, "CUST-ID")].copy_from_slice(&packed(&c.ws_cust_id_stored().bytes));

        let row = d.as_bytes();
        let code = self.cics.sql(
            INSERT,
            &[
                Host::char(d.card_num()),
                Host::char(d.auth_ts()),
                Host::char(d.auth_type()),
                Host::char(d.card_expiry_date()),
                Host::char(d.message_type()),
                Host::char(d.message_source()),
                Host::char(d.auth_id_code()),
                Host::char(d.auth_resp_code()),
                Host::char(d.auth_resp_reason()),
                Host::char(d.processing_code()),
                Host::decimal(&row[at(&TO, "TRANSACTION-AMT")], 12, 2),
                Host::decimal(&row[at(&TO, "APPROVED-AMT")], 12, 2),
                Host::char(d.merchant_catagory_code()),
                Host::char(d.acqr_country_code()),
                Host::smallint(&row[at(&TO, "POS-ENTRY-MODE")]),
                Host::char(d.merchant_id()),
                Host::varchar(d.merchant_name()),
                Host::char(d.merchant_city()),
                Host::char(d.merchant_state()),
                Host::char(d.merchant_zip()),
                Host::char(d.transaction_id()),
                Host::char(d.match_status()),
                Host::char(d.auth_fraud()),
                Host::decimal(&row[at(&TO, "ACCT-ID")], 11, 0),
                Host::decimal(&row[at(&TO, "CUST-ID")], 9, 0),
            ],
            &mut [],
        );
        match code {
            0 => self.succeeded(b"ADD SUCCESS"),
            -803 => self.fraud_update(),
            code => self.failed(b" SYSTEM ERROR DB2: CODE:", code),
        }
        self.cics.return_(None, b"");
        Err(Leave::Ended)
    }

    /// `FRAUD-UPDATE` (`app-authorization-ims-db2-mq/cbl/COPAUS2C.cbl:221-244`).
    ///
    /// ```text
    ///        FRAUD-UPDATE.
    ///            EXEC SQL
    ///                 UPDATE CARDDEMO.AUTHFRDS
    ///                    SET   AUTH_FRAUD     = :AUTH-FRAUD,
    ///                          FRAUD_RPT_DATE = CURRENT DATE
    ///                    WHERE CARD_NUM = :CARD-NUM
    ///                      AND AUTH_TS  = TIMESTAMP_FORMAT (:AUTH-TS,
    ///                                            'YY-MM-DD HH24.MI.SSNNNNNN')
    ///            END-EXEC
    ///            IF SQLCODE = ZERO
    ///               SET WS-FRD-UPDT-SUCCESS TO TRUE
    ///               MOVE 'UPDT SUCCESS'     TO WS-FRD-ACT-MSG
    ///            ELSE
    ///               SET WS-FRD-UPDT-FAILED  TO TRUE
    ///
    ///               MOVE SQLCODE            TO WS-SQLCODE
    ///               MOVE SQLSTATE           TO WS-SQLSTATE
    ///
    ///               STRING ' UPDT ERROR DB2: CODE:' WS-SQLCODE
    ///                      ', STATE: ' WS-SQLSTATE   DELIMITED BY SIZE
    ///               INTO WS-FRD-ACT-MSG
    ///               END-STRING
    ///            END-IF
    ///            .
    /// ```
    fn fraud_update(&mut self) {
        let d = &self.s.dclauthfrds;
        let hosts = [
            Host::char(d.auth_fraud()),
            Host::char(d.card_num()),
            Host::char(d.auth_ts()),
        ];
        match self.cics.sql(UPDATE, &hosts, &mut []) {
            0 => self.succeeded(b"UPDT SUCCESS"),
            code => self.failed(b" UPDT ERROR DB2: CODE:", code),
        }
    }
}
