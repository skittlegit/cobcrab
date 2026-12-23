//! What COACTUPC does alike with each field of its screen, as tables: the
//! input it keeps, what it shows, the check that puts the cursor on it.
//! From 1100-RECEIVE-MAP, 3202 and 3203 (the values shown), 3300, 3310 and
//! 3320 (attributes and cursor), `cbl/COACTUPC.cbl`.

use crate::generated::records::cactupai::Cactupai;
use crate::generated::records::cactupao::Cactupao;
use crate::generated::records::ws_misc_storage::WsMiscStorage;
use crate::generated::records::ws_this_progcommarea::WsThisProgcommarea as Kept;
use cobol_record::cobol_decimal::Field;
use cobol_record::Stored;

type Set<Area> = fn(&mut Area, &[u8]);

/// A value kept from one task to the next.
pub type Value = fn(&Kept) -> &[u8];

/// A text field: where it is typed, kept among the new values and among
/// the old ones, and shown.
pub struct Input {
    pub typed: fn(&Cactupai) -> &[u8],
    pub keep: Set<Kept>,
    pub new: Value,
    pub old: Value,
    pub show: Set<Cactupao>,
}

/// The account's text fields.
pub const ACCOUNT: &[Input] = &[
    Input {
        typed: Cactupai::acsttusi,
        keep: Kept::set_acup_new_active_status,
        new: Kept::acup_new_active_status,
        old: Kept::acup_old_active_status,
        show: Cactupao::set_acsttuso,
    },
    Input {
        typed: Cactupai::opnyeari,
        keep: Kept::set_acup_new_open_year,
        new: Kept::acup_new_open_year,
        old: Kept::acup_old_open_year,
        show: Cactupao::set_opnyearo,
    },
    Input {
        typed: Cactupai::opnmoni,
        keep: Kept::set_acup_new_open_mon,
        new: Kept::acup_new_open_mon,
        old: Kept::acup_old_open_mon,
        show: Cactupao::set_opnmono,
    },
    Input {
        typed: Cactupai::opndayi,
        keep: Kept::set_acup_new_open_day,
        new: Kept::acup_new_open_day,
        old: Kept::acup_old_open_day,
        show: Cactupao::set_opndayo,
    },
    Input {
        typed: Cactupai::expyeari,
        keep: Kept::set_acup_new_exp_year,
        new: Kept::acup_new_exp_year,
        old: Kept::acup_old_exp_year,
        show: Cactupao::set_expyearo,
    },
    Input {
        typed: Cactupai::expmoni,
        keep: Kept::set_acup_new_exp_mon,
        new: Kept::acup_new_exp_mon,
        old: Kept::acup_old_exp_mon,
        show: Cactupao::set_expmono,
    },
    Input {
        typed: Cactupai::expdayi,
        keep: Kept::set_acup_new_exp_day,
        new: Kept::acup_new_exp_day,
        old: Kept::acup_old_exp_day,
        show: Cactupao::set_expdayo,
    },
    Input {
        typed: Cactupai::risyeari,
        keep: Kept::set_acup_new_reissue_year,
        new: Kept::acup_new_reissue_year,
        old: Kept::acup_old_reissue_year,
        show: Cactupao::set_risyearo,
    },
    Input {
        typed: Cactupai::rismoni,
        keep: Kept::set_acup_new_reissue_mon,
        new: Kept::acup_new_reissue_mon,
        old: Kept::acup_old_reissue_mon,
        show: Cactupao::set_rismono,
    },
    Input {
        typed: Cactupai::risdayi,
        keep: Kept::set_acup_new_reissue_day,
        new: Kept::acup_new_reissue_day,
        old: Kept::acup_old_reissue_day,
        show: Cactupao::set_risdayo,
    },
    Input {
        typed: Cactupai::aaddgrpi,
        keep: Kept::set_acup_new_group_id,
        new: Kept::acup_new_group_id,
        old: Kept::acup_old_group_id,
        show: Cactupao::set_aaddgrpo,
    },
];

/// The customer's.
pub const CUSTOMER: &[Input] = &[
    Input {
        typed: Cactupai::acstnumi,
        keep: Kept::set_acup_new_cust_id_x,
        new: Kept::acup_new_cust_id_x,
        old: Kept::acup_old_cust_id_x,
        show: Cactupao::set_acstnumo,
    },
    Input {
        typed: Cactupai::actssn1i,
        keep: Kept::set_acup_new_cust_ssn_1,
        new: Kept::acup_new_cust_ssn_1,
        old: |old| &old.acup_old_cust_ssn_x()[..3],
        show: Cactupao::set_actssn1o,
    },
    Input {
        typed: Cactupai::actssn2i,
        keep: Kept::set_acup_new_cust_ssn_2,
        new: Kept::acup_new_cust_ssn_2,
        old: |old| &old.acup_old_cust_ssn_x()[3..5],
        show: Cactupao::set_actssn2o,
    },
    Input {
        typed: Cactupai::actssn3i,
        keep: Kept::set_acup_new_cust_ssn_3,
        new: Kept::acup_new_cust_ssn_3,
        old: |old| &old.acup_old_cust_ssn_x()[5..],
        show: Cactupao::set_actssn3o,
    },
    Input {
        typed: Cactupai::acstfcoi,
        keep: Kept::set_acup_new_cust_fico_score_x,
        new: Kept::acup_new_cust_fico_score_x,
        old: Kept::acup_old_cust_fico_score_x,
        show: Cactupao::set_acstfcoo,
    },
    Input {
        typed: Cactupai::dobyeari,
        keep: Kept::set_acup_new_cust_dob_year,
        new: Kept::acup_new_cust_dob_year,
        old: Kept::acup_old_cust_dob_year,
        show: Cactupao::set_dobyearo,
    },
    Input {
        typed: Cactupai::dobmoni,
        keep: Kept::set_acup_new_cust_dob_mon,
        new: Kept::acup_new_cust_dob_mon,
        old: Kept::acup_old_cust_dob_mon,
        show: Cactupao::set_dobmono,
    },
    Input {
        typed: Cactupai::dobdayi,
        keep: Kept::set_acup_new_cust_dob_day,
        new: Kept::acup_new_cust_dob_day,
        old: Kept::acup_old_cust_dob_day,
        show: Cactupao::set_dobdayo,
    },
    Input {
        typed: Cactupai::acsfnami,
        keep: Kept::set_acup_new_cust_first_name,
        new: Kept::acup_new_cust_first_name,
        old: Kept::acup_old_cust_first_name,
        show: Cactupao::set_acsfnamo,
    },
    Input {
        typed: Cactupai::acsmnami,
        keep: Kept::set_acup_new_cust_middle_name,
        new: Kept::acup_new_cust_middle_name,
        old: Kept::acup_old_cust_middle_name,
        show: Cactupao::set_acsmnamo,
    },
    Input {
        typed: Cactupai::acslnami,
        keep: Kept::set_acup_new_cust_last_name,
        new: Kept::acup_new_cust_last_name,
        old: Kept::acup_old_cust_last_name,
        show: Cactupao::set_acslnamo,
    },
    Input {
        typed: Cactupai::acsadl1i,
        keep: Kept::set_acup_new_cust_addr_line_1,
        new: Kept::acup_new_cust_addr_line_1,
        old: Kept::acup_old_cust_addr_line_1,
        show: Cactupao::set_acsadl1o,
    },
    Input {
        typed: Cactupai::acsadl2i,
        keep: Kept::set_acup_new_cust_addr_line_2,
        new: Kept::acup_new_cust_addr_line_2,
        old: Kept::acup_old_cust_addr_line_2,
        show: Cactupao::set_acsadl2o,
    },
    Input {
        typed: Cactupai::acscityi,
        keep: Kept::set_acup_new_cust_addr_line_3,
        new: Kept::acup_new_cust_addr_line_3,
        old: Kept::acup_old_cust_addr_line_3,
        show: Cactupao::set_acscityo,
    },
    Input {
        typed: Cactupai::acssttei,
        keep: Kept::set_acup_new_cust_addr_state_cd,
        new: Kept::acup_new_cust_addr_state_cd,
        old: Kept::acup_old_cust_addr_state_cd,
        show: Cactupao::set_acsstteo,
    },
    Input {
        typed: Cactupai::acszipci,
        keep: Kept::set_acup_new_cust_addr_zip,
        new: Kept::acup_new_cust_addr_zip,
        old: Kept::acup_old_cust_addr_zip,
        show: Cactupao::set_acszipco,
    },
    Input {
        typed: Cactupai::acsctryi,
        keep: Kept::set_acup_new_cust_addr_country_cd,
        new: Kept::acup_new_cust_addr_country_cd,
        old: Kept::acup_old_cust_addr_country_cd,
        show: Cactupao::set_acsctryo,
    },
    Input {
        typed: Cactupai::acsph1ai,
        keep: Kept::set_acup_new_cust_phone_num_1a,
        new: Kept::acup_new_cust_phone_num_1a,
        old: Kept::acup_old_cust_phone_num_1a,
        show: Cactupao::set_acsph1ao,
    },
    Input {
        typed: Cactupai::acsph1bi,
        keep: Kept::set_acup_new_cust_phone_num_1b,
        new: Kept::acup_new_cust_phone_num_1b,
        old: Kept::acup_old_cust_phone_num_1b,
        show: Cactupao::set_acsph1bo,
    },
    Input {
        typed: Cactupai::acsph1ci,
        keep: Kept::set_acup_new_cust_phone_num_1c,
        new: Kept::acup_new_cust_phone_num_1c,
        old: Kept::acup_old_cust_phone_num_1c,
        show: Cactupao::set_acsph1co,
    },
    Input {
        typed: Cactupai::acsph2ai,
        keep: Kept::set_acup_new_cust_phone_num_2a,
        new: Kept::acup_new_cust_phone_num_2a,
        old: Kept::acup_old_cust_phone_num_2a,
        show: Cactupao::set_acsph2ao,
    },
    Input {
        typed: Cactupai::acsph2bi,
        keep: Kept::set_acup_new_cust_phone_num_2b,
        new: Kept::acup_new_cust_phone_num_2b,
        old: Kept::acup_old_cust_phone_num_2b,
        show: Cactupao::set_acsph2bo,
    },
    Input {
        typed: Cactupai::acsph2ci,
        keep: Kept::set_acup_new_cust_phone_num_2c,
        new: Kept::acup_new_cust_phone_num_2c,
        old: Kept::acup_old_cust_phone_num_2c,
        show: Cactupao::set_acsph2co,
    },
    Input {
        typed: Cactupai::acsgovti,
        keep: Kept::set_acup_new_cust_govt_issued_id,
        new: Kept::acup_new_cust_govt_issued_id,
        old: Kept::acup_old_cust_govt_issued_id,
        show: Cactupao::set_acsgovto,
    },
    Input {
        typed: Cactupai::acseftci,
        keep: Kept::set_acup_new_cust_eft_account_id,
        new: Kept::acup_new_cust_eft_account_id,
        old: Kept::acup_old_cust_eft_account_id,
        show: Cactupao::set_acseftco,
    },
    Input {
        typed: Cactupai::acspflgi,
        keep: Kept::set_acup_new_cust_pri_holder_ind,
        new: Kept::acup_new_cust_pri_holder_ind,
        old: Kept::acup_old_cust_pri_holder_ind,
        show: Cactupao::set_acspflgo,
    },
];

/// An amount: as typed (`ACUP-NEW-...-X`), and as the number it is.
pub struct Amount {
    pub typed: fn(&Cactupai) -> &[u8],
    pub text: fn(&WsMiscStorage) -> &[u8],
    pub set_text: Set<WsMiscStorage>,
    pub new: fn(&Kept) -> Stored,
    pub keep: fn(&mut Kept, &Field),
    pub keep_new: fn(&mut Kept, &Stored),
    pub old: fn(&Kept) -> Stored,
    pub keep_old: fn(&mut Kept, &Stored),
    pub flag: fn(&WsMiscStorage) -> &[u8],
    pub set_flag: Set<WsMiscStorage>,
    pub show: Set<Cactupao>,
}

/// `ACUP-NEW-CREDIT-LIMIT`.
pub const CREDIT_LIMIT: Amount = Amount {
    typed: Cactupai::acrdlimi,
    text: WsMiscStorage::acup_new_credit_limit_x,
    set_text: WsMiscStorage::set_acup_new_credit_limit_x,
    new: Kept::acup_new_credit_limit_n_stored,
    keep: Kept::set_acup_new_credit_limit_n,
    keep_new: Kept::set_acup_new_credit_limit_n_stored,
    old: Kept::acup_old_credit_limit_n_stored,
    keep_old: Kept::set_acup_old_credit_limit_n_stored,
    flag: WsMiscStorage::ws_edit_credit_limit,
    set_flag: WsMiscStorage::set_ws_edit_credit_limit,
    show: Cactupao::set_acrdlimo,
};
/// `ACUP-NEW-CASH-CREDIT-LIMIT`.
pub const CASH_CREDIT_LIMIT: Amount = Amount {
    typed: Cactupai::acshlimi,
    text: WsMiscStorage::acup_new_cash_credit_limit_x,
    set_text: WsMiscStorage::set_acup_new_cash_credit_limit_x,
    new: Kept::acup_new_cash_credit_limit_n_stored,
    keep: Kept::set_acup_new_cash_credit_limit_n,
    keep_new: Kept::set_acup_new_cash_credit_limit_n_stored,
    old: Kept::acup_old_cash_credit_limit_n_stored,
    keep_old: Kept::set_acup_old_cash_credit_limit_n_stored,
    flag: WsMiscStorage::ws_edit_cash_credit_limit,
    set_flag: WsMiscStorage::set_ws_edit_cash_credit_limit,
    show: Cactupao::set_acshlimo,
};
/// `ACUP-NEW-CURR-BAL`.
pub const CURR_BAL: Amount = Amount {
    typed: Cactupai::acurbali,
    text: WsMiscStorage::acup_new_curr_bal_x,
    set_text: WsMiscStorage::set_acup_new_curr_bal_x,
    new: Kept::acup_new_curr_bal_n_stored,
    keep: Kept::set_acup_new_curr_bal_n,
    keep_new: Kept::set_acup_new_curr_bal_n_stored,
    old: Kept::acup_old_curr_bal_n_stored,
    keep_old: Kept::set_acup_old_curr_bal_n_stored,
    flag: WsMiscStorage::ws_edit_curr_bal,
    set_flag: WsMiscStorage::set_ws_edit_curr_bal,
    show: Cactupao::set_acurbalo,
};
/// `ACUP-NEW-CURR-CYC-CREDIT`.
pub const CURR_CYC_CREDIT: Amount = Amount {
    typed: Cactupai::acrcycri,
    text: WsMiscStorage::acup_new_curr_cyc_credit_x,
    set_text: WsMiscStorage::set_acup_new_curr_cyc_credit_x,
    new: Kept::acup_new_curr_cyc_credit_n_stored,
    keep: Kept::set_acup_new_curr_cyc_credit_n,
    keep_new: Kept::set_acup_new_curr_cyc_credit_n_stored,
    old: Kept::acup_old_curr_cyc_credit_n_stored,
    keep_old: Kept::set_acup_old_curr_cyc_credit_n_stored,
    flag: WsMiscStorage::ws_edit_curr_cyc_credit,
    set_flag: WsMiscStorage::set_ws_edit_curr_cyc_credit,
    show: Cactupao::set_acrcycro,
};
/// `ACUP-NEW-CURR-CYC-DEBIT`.
pub const CURR_CYC_DEBIT: Amount = Amount {
    typed: Cactupai::acrcydbi,
    text: WsMiscStorage::acup_new_curr_cyc_debit_x,
    set_text: WsMiscStorage::set_acup_new_curr_cyc_debit_x,
    new: Kept::acup_new_curr_cyc_debit_n_stored,
    keep: Kept::set_acup_new_curr_cyc_debit_n,
    keep_new: Kept::set_acup_new_curr_cyc_debit_n_stored,
    old: Kept::acup_old_curr_cyc_debit_n_stored,
    keep_old: Kept::set_acup_old_curr_cyc_debit_n_stored,
    flag: WsMiscStorage::ws_edit_curr_cyc_debit,
    set_flag: WsMiscStorage::set_ws_edit_curr_cyc_debit,
    show: Cactupao::set_acrcydbo,
};

pub const AMOUNTS: [&Amount; 5] = [
    &CREDIT_LIMIT,
    &CASH_CREDIT_LIMIT,
    &CURR_BAL,
    &CURR_CYC_CREDIT,
    &CURR_CYC_DEBIT,
];

/// A field some check can fail: its flag, and what then shows it.
pub struct Check {
    pub flag: fn(&WsMiscStorage) -> &[u8],
    pub cursor: fn(&mut Cactupai, &Field),
    pub color: Set<Cactupao>,
    pub show: Set<Cactupao>,
}

/// In the order the cursor looks for one that failed. The second address
/// line has a flag too, but no check sets it.
pub const CHECKS: &[Check] = &[
    Check {
        flag: WsMiscStorage::ws_edit_acct_status,
        cursor: Cactupai::set_acsttusl,
        color: Cactupao::set_acsttusc,
        show: Cactupao::set_acsttuso,
    },
    Check {
        flag: WsMiscStorage::ws_edit_open_year_flg,
        cursor: Cactupai::set_opnyearl,
        color: Cactupao::set_opnyearc,
        show: Cactupao::set_opnyearo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_open_month,
        cursor: Cactupai::set_opnmonl,
        color: Cactupao::set_opnmonc,
        show: Cactupao::set_opnmono,
    },
    Check {
        flag: WsMiscStorage::ws_edit_open_day,
        cursor: Cactupai::set_opndayl,
        color: Cactupao::set_opndayc,
        show: Cactupao::set_opndayo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_credit_limit,
        cursor: Cactupai::set_acrdliml,
        color: Cactupao::set_acrdlimc,
        show: Cactupao::set_acrdlimo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_expiry_year_flg,
        cursor: Cactupai::set_expyearl,
        color: Cactupao::set_expyearc,
        show: Cactupao::set_expyearo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_expiry_month,
        cursor: Cactupai::set_expmonl,
        color: Cactupao::set_expmonc,
        show: Cactupao::set_expmono,
    },
    Check {
        flag: WsMiscStorage::ws_edit_expiry_day,
        cursor: Cactupai::set_expdayl,
        color: Cactupao::set_expdayc,
        show: Cactupao::set_expdayo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_cash_credit_limit,
        cursor: Cactupai::set_acshliml,
        color: Cactupao::set_acshlimc,
        show: Cactupao::set_acshlimo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_reissue_year_flg,
        cursor: Cactupai::set_risyearl,
        color: Cactupao::set_risyearc,
        show: Cactupao::set_risyearo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_reissue_month,
        cursor: Cactupai::set_rismonl,
        color: Cactupao::set_rismonc,
        show: Cactupao::set_rismono,
    },
    Check {
        flag: WsMiscStorage::ws_edit_reissue_day,
        cursor: Cactupai::set_risdayl,
        color: Cactupao::set_risdayc,
        show: Cactupao::set_risdayo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_curr_bal,
        cursor: Cactupai::set_acurball,
        color: Cactupao::set_acurbalc,
        show: Cactupao::set_acurbalo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_curr_cyc_credit,
        cursor: Cactupai::set_acrcycrl,
        color: Cactupao::set_acrcycrc,
        show: Cactupao::set_acrcycro,
    },
    Check {
        flag: WsMiscStorage::ws_edit_curr_cyc_debit,
        cursor: Cactupai::set_acrcydbl,
        color: Cactupao::set_acrcydbc,
        show: Cactupao::set_acrcydbo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_us_ssn_part1_flgs,
        cursor: Cactupai::set_actssn1l,
        color: Cactupao::set_actssn1c,
        show: Cactupao::set_actssn1o,
    },
    Check {
        flag: WsMiscStorage::ws_edit_us_ssn_part2_flgs,
        cursor: Cactupai::set_actssn2l,
        color: Cactupao::set_actssn2c,
        show: Cactupao::set_actssn2o,
    },
    Check {
        flag: WsMiscStorage::ws_edit_us_ssn_part3_flgs,
        cursor: Cactupai::set_actssn3l,
        color: Cactupao::set_actssn3c,
        show: Cactupao::set_actssn3o,
    },
    Check {
        flag: WsMiscStorage::ws_edit_dt_of_birth_year_flg,
        cursor: Cactupai::set_dobyearl,
        color: Cactupao::set_dobyearc,
        show: Cactupao::set_dobyearo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_dt_of_birth_month,
        cursor: Cactupai::set_dobmonl,
        color: Cactupao::set_dobmonc,
        show: Cactupao::set_dobmono,
    },
    Check {
        flag: WsMiscStorage::ws_edit_dt_of_birth_day,
        cursor: Cactupai::set_dobdayl,
        color: Cactupao::set_dobdayc,
        show: Cactupao::set_dobdayo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_fico_score_flgs,
        cursor: Cactupai::set_acstfcol,
        color: Cactupao::set_acstfcoc,
        show: Cactupao::set_acstfcoo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_first_name_flgs,
        cursor: Cactupai::set_acsfnaml,
        color: Cactupao::set_acsfnamc,
        show: Cactupao::set_acsfnamo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_middle_name_flgs,
        cursor: Cactupai::set_acsmnaml,
        color: Cactupao::set_acsmnamc,
        show: Cactupao::set_acsmnamo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_last_name_flgs,
        cursor: Cactupai::set_acslnaml,
        color: Cactupao::set_acslnamc,
        show: Cactupao::set_acslnamo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_address_line_1_flgs,
        cursor: Cactupai::set_acsadl1l,
        color: Cactupao::set_acsadl1c,
        show: Cactupao::set_acsadl1o,
    },
    Check {
        flag: WsMiscStorage::ws_edit_state_flgs,
        cursor: Cactupai::set_acssttel,
        color: Cactupao::set_acssttec,
        show: Cactupao::set_acsstteo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_zipcode_flgs,
        cursor: Cactupai::set_acszipcl,
        color: Cactupao::set_acszipcc,
        show: Cactupao::set_acszipco,
    },
    Check {
        flag: WsMiscStorage::ws_edit_city_flgs,
        cursor: Cactupai::set_acscityl,
        color: Cactupao::set_acscityc,
        show: Cactupao::set_acscityo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_country_flgs,
        cursor: Cactupai::set_acsctryl,
        color: Cactupao::set_acsctryc,
        show: Cactupao::set_acsctryo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_1a_flg,
        cursor: Cactupai::set_acsph1al,
        color: Cactupao::set_acsph1ac,
        show: Cactupao::set_acsph1ao,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_1b,
        cursor: Cactupai::set_acsph1bl,
        color: Cactupao::set_acsph1bc,
        show: Cactupao::set_acsph1bo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_1c,
        cursor: Cactupai::set_acsph1cl,
        color: Cactupao::set_acsph1cc,
        show: Cactupao::set_acsph1co,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_2a_flg,
        cursor: Cactupai::set_acsph2al,
        color: Cactupao::set_acsph2ac,
        show: Cactupao::set_acsph2ao,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_2b,
        cursor: Cactupai::set_acsph2bl,
        color: Cactupao::set_acsph2bc,
        show: Cactupao::set_acsph2bo,
    },
    Check {
        flag: WsMiscStorage::ws_edit_phone_num_2c,
        cursor: Cactupai::set_acsph2cl,
        color: Cactupao::set_acsph2cc,
        show: Cactupao::set_acsph2co,
    },
    Check {
        flag: WsMiscStorage::ws_eft_account_id_flgs,
        cursor: Cactupai::set_acseftcl,
        color: Cactupao::set_acseftcc,
        show: Cactupao::set_acseftco,
    },
    Check {
        flag: WsMiscStorage::ws_edit_pri_cardholder,
        cursor: Cactupai::set_acspflgl,
        color: Cactupao::set_acspflgc,
        show: Cactupao::set_acspflgo,
    },
];

/// 3310-PROTECT-ALL-ATTRS: the fields closed to typing.
pub const CLOSED: &[Set<Cactupai>] = &[
    Cactupai::set_acctsida,
    Cactupai::set_acsttusa,
    Cactupai::set_acrdlima,
    Cactupai::set_acshlima,
    Cactupai::set_acurbala,
    Cactupai::set_acrcycra,
    Cactupai::set_acrcydba,
    Cactupai::set_opnyeara,
    Cactupai::set_opnmona,
    Cactupai::set_opndaya,
    Cactupai::set_expyeara,
    Cactupai::set_expmona,
    Cactupai::set_expdaya,
    Cactupai::set_risyeara,
    Cactupai::set_rismona,
    Cactupai::set_risdaya,
    Cactupai::set_aaddgrpa,
    Cactupai::set_acstnuma,
    Cactupai::set_actssn1a,
    Cactupai::set_actssn2a,
    Cactupai::set_actssn3a,
    Cactupai::set_acstfcoa,
    Cactupai::set_dobyeara,
    Cactupai::set_dobmona,
    Cactupai::set_dobdaya,
    Cactupai::set_acsfnama,
    Cactupai::set_acsmnama,
    Cactupai::set_acslnama,
    Cactupai::set_acsadl1a,
    Cactupai::set_acsadl2a,
    Cactupai::set_acscitya,
    Cactupai::set_acssttea,
    Cactupai::set_acszipca,
    Cactupai::set_acsctrya,
    Cactupai::set_acsph1aa,
    Cactupai::set_acsph1ba,
    Cactupai::set_acsph1ca,
    Cactupai::set_acsph2aa,
    Cactupai::set_acsph2ba,
    Cactupai::set_acsph2ca,
    Cactupai::set_acsgovta,
    Cactupai::set_acseftca,
    Cactupai::set_acspflga,
    Cactupai::set_infomsga,
];

/// 3320-UNPROTECT-FEW-ATTRS: those it opens. The account and customer
/// numbers, the country and the message line stay closed.
pub const OPENED: &[Set<Cactupai>] = &[
    Cactupai::set_acsttusa,
    Cactupai::set_acrdlima,
    Cactupai::set_acshlima,
    Cactupai::set_acurbala,
    Cactupai::set_acrcycra,
    Cactupai::set_acrcydba,
    Cactupai::set_opnyeara,
    Cactupai::set_opnmona,
    Cactupai::set_opndaya,
    Cactupai::set_expyeara,
    Cactupai::set_expmona,
    Cactupai::set_expdaya,
    Cactupai::set_risyeara,
    Cactupai::set_rismona,
    Cactupai::set_risdaya,
    Cactupai::set_aaddgrpa,
    Cactupai::set_actssn1a,
    Cactupai::set_actssn2a,
    Cactupai::set_actssn3a,
    Cactupai::set_acstfcoa,
    Cactupai::set_dobyeara,
    Cactupai::set_dobmona,
    Cactupai::set_dobdaya,
    Cactupai::set_acsfnama,
    Cactupai::set_acsmnama,
    Cactupai::set_acslnama,
    Cactupai::set_acsadl1a,
    Cactupai::set_acsadl2a,
    Cactupai::set_acscitya,
    Cactupai::set_acssttea,
    Cactupai::set_acszipca,
    Cactupai::set_acsph1aa,
    Cactupai::set_acsph1ba,
    Cactupai::set_acsph1ca,
    Cactupai::set_acsph2aa,
    Cactupai::set_acsph2ba,
    Cactupai::set_acsph2ca,
    Cactupai::set_acsgovta,
    Cactupai::set_acseftca,
    Cactupai::set_acspflga,
];
