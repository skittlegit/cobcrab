//! BANKDATA, ported to Rust from `src/base/cobol_src/BANKDATA.cbl`.
//!
//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,
//! `src/generated/` holds the records, storage and files (regenerated,
//! never edited), and `tests/goldens.rs` replays what the GnuCOBOL
//! build of the original did. Each paragraph is a method below with
//! its COBOL source; those that are only EXIT, and those nothing performs,
//! are left out. So are INITIALISE-ARRAYS, whose tables are the constants
//! here, and TIMESTAMP, which asks CEEGMT and CEEDATM for the time only for
//! a debugging line to show. FUNCTION RANDOM draws from the sequence the
//! original does when it is recorded (`Random`), not from z/OS's.
//! Its EXEC SQL runs on the model of Db2, `cobol-sql`.

pub mod generated;

use cobol_record::cobol_decimal::{Field, Pic, Random, Usage};
use cobol_record::files::{IndexedFile, OpenMode, Status};
use cobol_record::functions::{date_of_integer, integer_of_date};
use cobol_record::runtime::{before_space, digits, literal, string_into};
pub use cobol_record::runtime::{exit_code, Clock, Stop};
use cobol_sql::{hosts, Database, Host, Type};
pub use generated::files::Files;
use generated::storage::Storage;
use std::io::Write;

/// The sort code of the bank (SORTCODE).
const SORTCODE: &[u8] = b"987654";

const TITLES: [&str; 36] = [
    "Mr",
    "Mrs",
    "Miss",
    "Ms",
    "Mr",
    "Mrs",
    "Miss",
    "Ms",
    "Mr",
    "Mrs",
    "Miss",
    "Ms",
    "Mr",
    "Mrs",
    "Miss",
    "Ms",
    "Mr",
    "Mrs",
    "Miss",
    "Ms",
    "Dr",
    "Drs",
    "Dr",
    "Ms",
    "Dr",
    "Ms",
    "Dr",
    "Ms",
    "Professor",
    "Professor",
    "Professor",
    "Lord",
    "Sir",
    "Sir",
    "Lady",
    "Lady",
];

/// Only the first word of one goes into a name: the last is always "Zsa".
const FORENAMES: [&str; 50] = [
    "Michael",
    "Will",
    "Geoff",
    "Chris",
    "Dave",
    "Luke",
    "Adam",
    "Giuseppe",
    "James",
    "Jon",
    "Andy",
    "Lou",
    "Robert",
    "Sam",
    "Frederick",
    "Buford",
    "William",
    "Howard",
    "Anthony",
    "Bruce",
    "Peter",
    "Stephen",
    "Donald",
    "Dennis",
    "Harold",
    "Amy",
    "Belinda",
    "Charlotte",
    "Donna",
    "Felicia",
    "Gretchen",
    "Henrietta",
    "Imogen",
    "Josephine",
    "Kimberley",
    "Lucy",
    "Monica",
    "Natalie",
    "Ophelia",
    "Patricia",
    "Querida",
    "Rachel",
    "Samantha",
    "Tanya",
    "Ulrika",
    "Virginia",
    "Wendy",
    "Xaviera",
    "Yvonne",
    "Zsa Zsa",
];

/// J, L, K, M: the original has them in this order. The last four are no
/// initial at all, though the very last is never drawn.
const INITIALS: &[u8; 30] = b"ABCDEFGHIJLKMNOPQRSTUVWXYZ    ";

/// The original sets the 24th twice, to Ramsbottom first: nobody is called
/// that.
const SURNAMES: [&str; 50] = [
    "Jones", "Davidson", "Baker", "Smith", "Taylor", "Evans", "Roberts", "Wright", "Walker",
    "Green", "Price", "Downton", "Gatting", "Robinson", "Justice", "Tell", "Stark", "Strange",
    "Parker", "Blake", "Jackson", "Groves", "Palmer", "Lloyd", "Hughes", "Briggs", "Higins",
    "Goodwin", "Valmont", "Brown", "Hopkins", "Bonney", "Jenkins", "Lloyd", "Wilmore", "Franklin",
    "Renton", "Seward", "Morris", "Johnson", "Brennan", "Thomson", "Barker", "Corbett", "Weber",
    "Leigh", "Croft", "Walken", "Dubois", "Stephens",
];

const TREES: [&str; 26] = [
    "Acacia",
    "Birch",
    "Cypress",
    "Douglas",
    "Elm",
    "Fir",
    "Gorse",
    "Holly",
    "Ironwood",
    "Joshua",
    "Kapok",
    "Laburnam",
    "Maple",
    "Nutmeg",
    "Oak",
    "Pine",
    "Quercine",
    "Rowan",
    "Sycamore",
    "Thorn",
    "Ulmus",
    "Viburnum",
    "Willow",
    "Xylophone",
    "Yew",
    "Zebratree",
];

const ROADS: [&str; 19] = [
    "Avenue",
    "Boulevard",
    "Close",
    "Crescent",
    "Drive",
    "Escalade",
    "Frontage",
    "Lane",
    "Mews",
    "Rise",
    "Court",
    "Opening",
    "Loke",
    "Square",
    "Houses",
    "Gate",
    "Street",
    "Grove",
    "March",
];

const TOWNS: [&str; 50] = [
    "Norwich",
    "Acle",
    "Aylsham",
    "Wymondham",
    "Attleborough",
    "Cromer",
    "Cambridge",
    "Peterborough",
    "Weobley",
    "Wembley",
    "Hereford",
    "Ross-on-Wye",
    "Hay-on-Wye",
    "Nottingham",
    "Northampton",
    "Nuneaton",
    "Oxford",
    "Oswestry",
    "Ormskirk",
    "Royston",
    "Chilcomb",
    "Winchester",
    "Wrexham",
    "Crewe",
    "Plymouth",
    "Portsmouth",
    "Forfar",
    "Fife",
    "Aberdeen",
    "Glasgow",
    "Birmingham",
    "Bolton",
    "Whitby",
    "Manchester",
    "Chester",
    "Leicester",
    "Lowestoft",
    "Ipswich",
    "Colchester",
    "Dover",
    "Brighton",
    "Salisbury",
    "Bristol",
    "Bath",
    "Gloucester",
    "Cheltenham",
    "Durham",
    "Carlisle",
    "York",
    "Exeter",
];

/// The accounts a customer may have, the first of them first: type,
/// interest rate in hundredths of a percent, and overdraft limit.
const ACCOUNTS: [(&[u8; 8], i64, i32); 5] = [
    (b"ISA     ", 210, 0),
    (b"SAVING  ", 175, 0),
    (b"CURRENT ", 0, 100),
    (b"LOAN    ", 1790, 0),
    (b"MORTGAGE", 525, 0),
];

/// The columns of ACCOUNT, as HOST-ACCOUNT-ROW has them.
const ACCOUNT: [Type; 12] = [
    Type::Char(4),
    Type::Char(10),
    Type::Char(6),
    Type::Char(8),
    Type::Char(8),
    Type::Decimal(6, 2),
    Type::Char(10),
    Type::Integer,
    Type::Char(10),
    Type::Char(10),
    Type::Decimal(12, 2),
    Type::Decimal(12, 2),
];

const INSERT_ACCOUNT: &str = "\
    INSERT INTO ACCOUNT (ACCOUNT_EYECATCHER, ACCOUNT_CUSTOMER_NUMBER, ACCOUNT_SORTCODE, \
    ACCOUNT_NUMBER, ACCOUNT_TYPE, ACCOUNT_INTEREST_RATE, ACCOUNT_OPENED, \
    ACCOUNT_OVERDRAFT_LIMIT, ACCOUNT_LAST_STATEMENT, ACCOUNT_NEXT_STATEMENT, \
    ACCOUNT_AVAILABLE_BALANCE, ACCOUNT_ACTUAL_BALANCE ) \
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? )";

const INSERT_CONTROL: &str = "\
    INSERT INTO CONTROL (CONTROL_NAME, CONTROL_VALUE_NUM, CONTROL_VALUE_STR ) \
    VALUES (?, ?, ? )";

/// The CONTROL rows the online programs count accounts in.
const LAST: &[u8] = b"ACCOUNT-LAST";
const COUNT: &[u8] = b"ACCOUNT-COUNT";

/// The numbers FUNCTION RANDOM has: billionths.
const BILLION: i64 = 1_000_000_000;

/// How many customer numbers there are: a sum beyond them is cut.
const KEYS: i64 = 10_000_000_000;

/// Why a run ends before its last statement.
enum End {
    /// GOBACK, with RETURN-CODE 12 as every one of them sets it.
    Goback,
    Stop(Stop),
}

impl From<Stop> for End {
    fn from(stop: Stop) -> Self {
        End::Stop(stop)
    }
}

/// A name in CONTROL, which starts with the sort code.
fn control_name(name: &[u8]) -> [u8; 32] {
    let mut out = [b' '; 32];
    string_into(&mut out, &[SORTCODE, b"-", name]);
    out
}

/// The value of a whole number.
fn number(field: &Field) -> i64 {
    field.to_string().parse().expect("a whole number")
}

/// An amount of so many hundredths.
fn cents(value: i64) -> Field {
    Field::with_value(
        Pic::new(18, 2, true, Usage::Display),
        &format!(
            "{}{}.{:02}",
            if value < 0 { "-" } else { "" },
            value.abs() / 100,
            value.abs() % 100
        ),
    )
    .expect("eighteen digits")
}

/// The program: its output, clock, files, database and storage.
pub struct Program<W: Write> {
    out: W,
    clock: Clock,
    db: Database,
    customer_file: IndexedFile,
    random: Random,
    /// WS-TODAY-INT.
    today: i64,
    /// The accounts made, so also the last one's number.
    accounts: i32,
    s: Storage,
}

impl<W: Write> Program<W> {
    /// `parm`: the JCL PARM.
    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {
        Program {
            out,
            clock,
            db: generated::files::database(&files),
            customer_file: generated::files::customer_file(&files),
            random: Random::new(),
            today: 0,
            accounts: 0,
            s: Storage::new(parm),
        }
    }

    /// The run, from the PROCEDURE DIVISION (`src/base/cobol_src/BANKDATA.cbl:368`)
    /// to GOBACK or STOP RUN; return RETURN-CODE (`i32`) if it is set.
    pub fn run(&mut self) -> Result<i32, Stop> {
        let ended = self.main();
        if self.customer_file.is_open() {
            self.customer_file.close(); // as libcob does after a GOBACK
        }
        match ended {
            Ok(()) => Ok(0),
            Err(End::Goback) => Ok(12),
            Err(End::Stop(stop)) => Err(stop),
        }
    }

    fn main(&mut self) -> Result<(), End> {
        let parm = self.s.parm_buffer.as_bytes();
        let length = usize::from(u16::from_be_bytes([parm[0], parm[1]]));
        let parm = parm[2..2 + length].to_vec();
        // UNSTRING: an item its last piece does not reach keeps zeros, and
        // the seed blanks.
        let mut pieces = parm.split(|&b| b == b' ' || b == b',');
        if parm.is_empty() {
            pieces.next();
        }
        let mut key = || pieces.next().map_or(0, |piece| number(&digits(piece, 10)));
        let (start, end, step) = (key(), key(), key());
        self.s
            .random_seed
            .set_random_seed(pieces.next().unwrap_or(b""));
        if end < start {
            let first: &[u8] = b"Final customer number cannot be smaller than ";
            self.display(&[first, b"first customer number"])?;
            return Err(End::Goback);
        }
        if step == 0 {
            self.display(&[b"Gap between customers cannot be zero"])?;
            return Err(End::Goback);
        }
        self.gtd010();
        self.dbr010()?;
        self.a010(start, end, step)
    }

    /// FUNCTION RANDOM of a range: a whole number from 1 to `count`, though
    /// `count` itself never comes.
    fn pick(&mut self, count: i64) -> i64 {
        self.within(count - 1) + 1
    }

    /// FUNCTION RANDOM times `range`, its decimals cut.
    fn within(&mut self, range: i64) -> i64 {
        range * self.random.next(None) / BILLION
    }

    /// EXEC SQL: SQLCODE.
    fn sql(&mut self, text: &str, hosts: &[Host]) -> i32 {
        self.db.sql(text, hosts, &mut [])
    }

    /// `IF CUSTOMER-VSAM-STATUS NOT EQUAL '00'`, after an I/O that failed.
    fn checked(&mut self, status: Status, doing: &[u8]) -> Result<(), End> {
        if status.is_ok() {
            return Ok(());
        }
        self.display(&[doing, b" status=", status.as_bytes()])?;
        Err(End::Goback)
    }

    /// The customer `number`, and its accounts.
    fn customer(&mut self, number: i64) -> Result<(), End> {
        let title = TITLES[self.pick(36) as usize - 1];
        let forename = FORENAMES[self.pick(50) as usize - 1];
        let initial = INITIALS[self.pick(30) as usize - 1];
        let surname = SURNAMES[self.pick(50) as usize - 1];
        let house = self.within(99) + 1;
        let tree = TREES[self.pick(26) as usize - 1];
        let road = ROADS[self.pick(19) as usize - 1];
        let town = TOWNS[self.pick(50) as usize - 1];
        let (day, month) = (self.pick(28), self.pick(12));
        let year = self.within(100) + 1900;
        let score = self.pick(999);
        let review = date_of_integer(self.today + self.pick(21));

        let forename = before_space(forename.as_bytes());
        let mut name = [title.as_bytes(), b" ", forename, b" "].concat();
        name.extend(before_space(&[initial]));
        name.push(b' ');
        name.extend(surname.as_bytes());
        let c = &mut self.s.customer_record_structure;
        c.initialize();
        c.set_customer_eyecatcher(b"CUST");
        c.set_customer_sortcode(&digits(SORTCODE, 6));
        c.set_customer_number(&literal(number));
        c.set_customer_name(&name);
        c.set_customer_address(format!("{house:02} {tree} {road}, {town}").as_bytes());
        c.set_customer_birth_day(&literal(day));
        c.set_customer_birth_month(&literal(month));
        c.set_customer_birth_year(&literal(year));
        c.set_customer_credit_score(&literal(score));
        c.set_customer_cs_review_year(&literal(review / 10_000));
        c.set_customer_cs_review_month(&literal(review / 100 % 100));
        c.set_customer_cs_review_day(&literal(review % 100));
        let status = self
            .customer_file
            .write(self.s.customer_record_structure.as_bytes());
        self.checked(status, b"Error writing to VSAM file,")?;
        self.da010(number, year)
    }

    /// The row of CONTROL that keeps `value` under this name.
    fn control(&mut self, name: &[u8], value: i32, what: &[u8]) -> Result<(), End> {
        let name = control_name(name);
        let number = value.to_be_bytes();
        let hosts = [
            Host::char(&name),
            Host::integer(&number),
            Host::char(&[b' '; 40]),
        ];
        let code = self.sql(INSERT_CONTROL, &hosts);
        if code != 0 {
            let (code, value) = (format!("{code:+09}"), format!("{value:+010}"));
            let doing = [b"Error inserting ", what, b" control record "].concat();
            self.display(&[&doing, code.as_bytes(), b".", &name, b",", value.as_bytes()])?;
        }
        Ok(())
    }

    /// `DELETE` of the rows with this key, if there are any.
    fn delete(&mut self, text: &str, key: &[u8], shown: &[u8]) -> Result<(), End> {
        let code = self.sql(text, &[Host::char(key)]);
        if code == 0 || code == 100 {
            return Ok(());
        }
        let sign = if code < 0 { '-' } else { '+' };
        let code = format!("{sign}{:04}", code.unsigned_abs() % 10_000);
        let reason = self.reason();
        let third = format!("{:+011}", self.db.db.sqlca.errd(3));
        let sqlca = self.sqlca();
        let doing = [b"Error deleting rows from ", shown, key].concat();
        let because = [&b" SQLREASON="[..], reason, b" ( ", third.as_bytes(), b")"].concat();
        self.display(&[&doing, b" SQLCODE=", code.as_bytes(), &because, &sqlca])?;
        Err(End::Goback)
    }

    /// DISP-REASON-CODE: what a deadlock or a timeout left in the SQLCA.
    fn reason(&self) -> &'static [u8] {
        match self.db.db.sqlca.errd(3) {
            13_172_878 => b"TIMEOUT  (00C900E)",
            13_172_872 => b"DEADLOCK (00C9088)",
            _ => b"Unknown ReasonCode",
        }
    }

    /// The rest of the SQLCA, as the messages end with it.
    fn sqlca(&self) -> Vec<u8> {
        let sqlca = &self.db.db.sqlca;
        let errm = sqlca.errm();
        let length = usize::from(u16::from_be_bytes([errm[0], errm[1]]));
        let mut out = [
            b",SQLSTATE=",
            sqlca.state(),
            b",SQLERRMC=",
            &errm[2..2 + length],
        ]
        .concat();
        for n in 1..=6 {
            out.extend(format!(",sqlerrd({n})={:+011}", sqlca.errd(n)).bytes());
        }
        out
    }

    /// DISPLAY: the items' bytes, then a newline.
    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {
        cobol_record::runtime::display(&mut self.out, items)
    }

    /// `A010` (`src/base/cobol_src/BANKDATA.cbl:370-673`).
    ///
    /// ```text
    ///        A010.
    ///            MOVE 'Starting BANKDATA'
    ///              to TIMESTAMP-FUNCTION
    ///            perform TIMESTAMP
    ///
    ///       *
    ///       * Initialise the arrays
    ///       *
    ///       D    DISPLAY 'About to initialise arrays'.
    ///            PERFORM INITIALISE-ARRAYS.
    ///
    ///
    ///       *
    ///       * Get the parameters
    ///       *
    ///            UNSTRING PARM(1:PARM-LENGTH)
    ///                     DELIMITED BY SPACE OR ','
    ///                     INTO START-KEY
    ///                          END-KEY
    ///                          STEP-KEY
    ///                          RANDOM-SEED.
    ///
    ///
    ///       D    DISPLAY 'INPUT PARMS ARE: START-KEY=' START-KEY
    ///       D             ' END-KEY=' END-KEY ' STEP-KEY=' STEP-KEY
    ///       D             ' RANDOM-SEED=' RANDOM-SEED '
    ///
    ///            IF END-KEY < START-KEY
    ///              MOVE 12 TO RETURN-CODE
    ///              DISPLAY 'Final customer number cannot be smaller than '
    ///                'first customer number'
    ///              GOBACK
    ///            END-IF
    ///            IF step-key = zero
    ///              MOVE 12 TO RETURN-CODE
    ///              DISPLAY 'Gap between customers cannot be zero'
    ///              GOBACK
    ///            END-IF
    ///
    ///       *
    ///       * Get today's date and store it as an INTEGER
    ///       *
    ///            PERFORM GET-TODAYS-DATE.
    ///
    ///       *
    ///       * Delete the DB2 TABLE contents that match the SortCode
    ///       *
    ///       D    DISPLAY 'About to delete DB2 rows'.
    ///
    ///            PERFORM DELETE-DB2-ROWS.
    ///       D    DISPLAY 'Back from delete DB2 rows'.
    ///       *
    ///       * Initialise the random seed
    ///       *
    ///       *    MOVE FUNCTION CURRENT-DATE TO RDATE.
    ///
    ///
    ///       D    DISPLAY 'RANDOM SEED IS ' RANDOM-SEED-NUMERIC
    ///            COMPUTE FORENAMES-PTR = FORENAMES-CNT *
    ///                                    FUNCTION RANDOM(RANDOM-SEED-NUMERIC).
    ///       D    DISPLAY 'FORENAMES-PTR IS ' FORENAMES-PTR.
    ///            COMPUTE INITIALS-PTR =  INITIALS-CNT *
    ///                                    FUNCTION RANDOM.
    ///       D    DISPLAY 'INITIALS-PTR IS ' INITIALS-PTR
    ///            COMPUTE SURNAMES-PTR  =  SURNAMES-CNT *
    ///                                    FUNCTION RANDOM.
    ///            COMPUTE TOWN-PTR  =  TOWN-COUNT *
    ///                                    FUNCTION RANDOM.
    ///            COMPUTE STREET-NAME-R-PTR =  STREET-NAME-R-CNT *
    ///                                    FUNCTION RANDOM.
    ///            COMPUTE STREET-NAME-T-PTR =  STREET-NAME-T-CNT *
    ///                                    FUNCTION RANDOM.
    ///            COMPUTE ACCOUNT-TYPES-PTR = ACCOUNT-TYPES-COUNT *
    ///                                    FUNCTION RANDOM.
    ///
    ///       *
    ///       * Open the files
    ///       *
    ///
    ///            OPEN OUTPUT CUSTOMER-FILE.
    ///            IF CUSTOMER-VSAM-STATUS NOT EQUAL '00' THEN
    ///                DISPLAY 'Error opening CUSTOMER file, status='
    ///                        CUSTOMER-VSAM-STATUS
    ///                MOVE 12 TO RETURN-CODE
    ///                PERFORM PROGRAM-DONE
    ///            END-IF.
    ///
    ///
    ///       *
    ///       * Populate the CUSTOMER file
    ///       *
    ///            MOVE 'Populating Customer + Account files'
    ///              to TIMESTAMP-FUNCTION
    ///            perform TIMESTAMP
    ///            MOVE ZERO TO COMMIT-COUNT
    ///            MOVE ZERO TO LAST-CUSTOMER-NUMBER NUMBER-OF-CUSTOMERS
    ///            MOVE ZERO TO LAST-ACCOUNT-NUMBER NUMBER-OF-ACCOUNTS
    ///            PERFORM TEST BEFORE
    ///                    VARYING NEXT-KEY FROM START-KEY BY STEP-KEY
    ///                      UNTIL NEXT-KEY > END-KEY
    ///
    ///                INITIALIZE CUSTOMER-RECORD IN CUSTOMER-RECORD-STRUCTURE
    ///
    ///                SET CUSTOMER-EYECATCHER-VALUE TO TRUE
    ///
    ///                MOVE NEXT-KEY TO CUSTOMER-NUMBER
    ///                MOVE NEXT-KEY TO LAST-CUSTOMER-NUMBER
    ///                ADD 1 TO NUMBER-OF-CUSTOMERS GIVING NUMBER-OF-CUSTOMERS
    ///
    ///       D        DISPLAY 'Generating data for customer ' customer-number
    ///
    ///                COMPUTE TITLE-NUMBER = ((36 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE FORENAMES-PTR = ((FORENAMES-CNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE INITIALS-PTR  = ((INITIALS-CNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE SURNAMES-PTR  = ((SURNAMES-CNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE HOUSE-NUMBER  = (99
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE STREET-NAME-T-PTR  = ((STREET-NAME-T-CNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE STREET-NAME-R-PTR  = ((STREET-NAME-R-CNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE TOWN-PTR           = ((TOWN-COUNT - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///
    ///                MOVE SPACES TO CUSTOMER-NAME
    ///
    ///                STRING TITLE-WORD(TITLE-NUMBER) DELIMITED BY SPACE
    ///                ' '  DELIMITED BY SIZE
    ///                FORENAME(FORENAMES-PTR) DELIMITED BY SPACE
    ///                ' '  DELIMITED BY SIZE
    ///                INITIAL-CHARACTER(INITIALS-PTR) DELIMITED BY SPACE
    ///                ' '  DELIMITED BY SIZE
    ///                SURNAME(SURNAMES-PTR) DELIMITED BY SIZE
    ///                INTO CUSTOMER-NAME
    ///
    ///                MOVE SPACES TO CUSTOMER-ADDRESS
    ///                STRING
    ///                HOUSE-NUMBER DELIMITED BY SIZE
    ///                ' ' DELIMITED BY SIZE
    ///                STREET-NAME-TREE(STREET-NAME-T-PTR)
    ///                DELIMITED BY SPACE
    ///                ' ' DELIMITED BY SIZE
    ///                STREET-NAME-ROAD(STREET-NAME-R-PTR)
    ///                DELIMITED BY SPACE
    ///                ', ' DELIMITED BY SIZE
    ///                TOWN(TOWN-PTR)
    ///                DELIMITED BY SPACE
    ///                INTO CUSTOMER-ADDRESS
    ///
    ///                COMPUTE CUSTOMER-BIRTH-DAY =  ((28 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE CUSTOMER-BIRTH-MONTH =  ((12 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///                COMPUTE CUSTOMER-BIRTH-YEAR =  ((2000 - 1900)
    ///                                         * FUNCTION RANDOM) + 1900
    ///
    ///                MOVE SORTCODE TO
    ///                   CUSTOMER-SORTCODE
    ///
    ///
    ///                COMPUTE CUSTOMER-CREDIT-SCORE = ((999 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///
    ///       *
    ///       *        Generate the random credit score review date. This
    ///       *        should be a date between 1 and 21 days from today
    ///       *
    ///
    ///                COMPUTE WS-REVIEW-DATE-ADD = ((21 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///
    ///                COMPUTE WS-NEW-REVIEW-DATE-INT =
    ///                   WS-TODAY-INT + WS-REVIEW-DATE-ADD
    ///
    ///       *
    ///       *        Convert the integer date back to YYYYMMDD format
    ///       *        and store on the CUSTOMER record
    ///       *
    ///                COMPUTE WS-NEW-REVIEW-YYYYMMDD = FUNCTION
    ///                   DATE-OF-INTEGER (WS-NEW-REVIEW-DATE-INT)
    ///
    ///                MOVE WS-NEW-REVIEW-YYYYMMDD(1:4) TO
    ///                   CUSTOMER-CS-REVIEW-YEAR
    ///                MOVE WS-NEW-REVIEW-YYYYMMDD(5:2) TO
    ///                   CUSTOMER-CS-REVIEW-MONTH
    ///                MOVE WS-NEW-REVIEW-YYYYMMDD(7:2) TO
    ///                   CUSTOMER-CS-REVIEW-DAY
    ///
    ///                WRITE CUSTOMER-RECORD-STRUCTURE
    ///
    ///                IF CUSTOMER-VSAM-STATUS NOT EQUAL '00' THEN
    ///                    DISPLAY 'Error writing to VSAM file, status='
    ///                            CUSTOMER-VSAM-STATUS
    ///                    MOVE 12 TO RETURN-CODE
    ///                    PERFORM PROGRAM-DONE
    ///                END-IF
    ///       *
    ///       * Having written out to the CUSTOMER datastore we now need to
    ///       * use some of this information to populate related data on
    ///       * on the ACCOUNT datastore.
    ///       *
    ///
    ///                PERFORM DEFINE-ACC
    ///
    ///                ADD 1 TO COMMIT-COUNT GIVING COMMIT-COUNT
    ///                IF COMMIT-COUNT > 1000
    ///       D          DISPLAY 'Commit every 1,000 records or so'
    ///                  EXEC SQL
    ///                   COMMIT WORK
    ///                  END-EXEC
    ///                  MOVE ZERO TO COMMIT-COUNT
    ///                END-IF
    ///            END-PERFORM
    ///
    ///            MOVE '000000' TO CUSTOMER-CONTROL-SORTCODE
    ///            MOVE '9999999999' TO CUSTOMER-CONTROL-NUMBER
    ///            SET CUSTOMER-CONTROL-EYECATCHER-V TO TRUE
    ///       D    DISPLAY 'ABOUT TO WRITE CUSTOMER-CONTROL-RECORD'
    ///            MOVE CUSTOMER-CONTROL-RECORD
    ///              TO CUSTOMER-RECORD IN CUSTOMER-RECORD-STRUCTURE
    ///            WRITE CUSTOMER-RECORD-STRUCTURE
    ///            IF CUSTOMER-VSAM-STATUS NOT EQUAL '00' THEN
    ///                    DISPLAY 'Error writing CUSTOMER-CONTROL-RECORD file'
    ///                    ', status=' CUSTOMER-VSAM-STATUS
    ///                    MOVE 12 TO RETURN-CODE
    ///                    PERFORM PROGRAM-DONE
    ///            END-IF.
    ///       * We need to store 2 values in DB2
    ///       * <<sortcode>>-ACCOUNT-LAST
    ///       * <<sortcode>>-ACCOUNT-COUNT
    ///
    ///
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            MOVE LAST-ACCOUNT-NUMBER TO HV-CONTROL-VALUE-NUM
    ///            MOVE SPACES TO HV-CONTROL-VALUE-STR
    ///            STRING SORTCODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-LAST' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///            EXEC SQL
    ///               INSERT INTO CONTROL
    ///                       (CONTROL_NAME,
    ///                        CONTROL_VALUE_NUM,
    ///                        CONTROL_VALUE_STR
    ///                       )
    ///               VALUES (:HV-CONTROL-NAME,
    ///                       :HV-CONTROL-VALUE-NUM,
    ///                       :HV-CONTROL-VALUE-STR
    ///                      )
    ///            END-EXEC.
    ///
    ///            IF SQLCODE IS NOT EQUAL TO ZERO
    ///              MOVE SQLCODE TO WS-SQLCODE-DISPLAY
    ///              DISPLAY 'Error inserting last account control record '
    ///              ws-sqlcode-display
    ///              '.'
    ///              HV-CONTROL-NAME,
    ///              ','
    ///              HV-CONTROL-VALUE-NUM
    ///            END-IF
    ///
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            MOVE NUMBER-OF-ACCOUNTS TO HV-CONTROL-VALUE-NUM
    ///            MOVE SPACES TO HV-CONTROL-VALUE-STR
    ///            STRING SORTCODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-COUNT' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///            EXEC SQL
    ///               INSERT INTO CONTROL
    ///                       (CONTROL_NAME,
    ///                        CONTROL_VALUE_NUM,
    ///                        CONTROL_VALUE_STR
    ///                       )
    ///               VALUES (:HV-CONTROL-NAME,
    ///                       :HV-CONTROL-VALUE-NUM,
    ///                       :HV-CONTROL-VALUE-STR
    ///                      )
    ///            END-EXEC.
    ///
    ///            IF SQLCODE IS NOT EQUAL TO ZERO
    ///              MOVE SQLCODE TO WS-SQLCODE-DISPLAY
    ///              DISPLAY 'Error inserting account count control record '
    ///              ws-sqlcode-display
    ///              '.'
    ///              HV-CONTROL-NAME,
    ///              ','
    ///              HV-CONTROL-VALUE-NUM
    ///            END-IF
    ///
    ///
    ///
    ///       *
    ///       *** Close the files
    ///       *
    ///            CLOSE CUSTOMER-FILE.
    ///
    ///            MOVE 'Finishing BANKDATA'
    ///              to TIMESTAMP-FUNCTION
    ///            perform TIMESTAMP.
    /// ```
    fn a010(&mut self, start: i64, end: i64, step: i64) -> Result<(), End> {
        // The first number of the sequence has the seed, and with six more
        // is for nothing: each item they fill is filled again before it is
        // used.
        let seed = self.s.random_seed_numeric().random_seed_numeric_stored();
        self.random.next(Some(seed.whole()));
        for _ in 0..6 {
            self.random.next(None);
        }
        let status = self.customer_file.open(OpenMode::Output);
        self.checked(status, b"Error opening CUSTOMER file,")?;
        let (mut customers, mut last, mut next) = (0, 0, start);
        while next <= end {
            last = next;
            customers += 1;
            self.customer(next)?;
            next = (next + step) % KEYS;
        }
        let c = &mut self.s.customer_control;
        c.set_customer_control_eyecatcher(b"CTRL");
        c.set_customer_control_sortcode(&literal(0));
        c.set_customer_control_number(&literal(KEYS - 1));
        c.set_number_of_customers(&literal(customers));
        c.set_last_customer_number(&literal(last));
        let record = self.s.customer_control.customer_control_record();
        self.s.customer_record_structure.set_customer_record(record);
        let status = self
            .customer_file
            .write(self.s.customer_record_structure.as_bytes());
        self.checked(status, b"Error writing CUSTOMER-CONTROL-RECORD file,")?;
        // Account numbers start at 1 and are never left out.
        self.control(LAST, self.accounts, b"last account")?;
        self.control(COUNT, self.accounts, b"account count")?;
        self.customer_file.close();
        Ok(())
    }

    /// `DA010` (`src/base/cobol_src/BANKDATA.cbl:692-708`).
    ///
    /// ```text
    ///        DA010.
    ///       D    DISPLAY 'IN DEFINE-ACC SECTION'.
    ///
    ///       *
    ///       * Decide how many accounts this customer will have. To allow
    ///       * for growth make it between 1 and 5 (max is 10 at the moment
    ///       * this maximum is dictated by the alternate key index which is
    ///       * currently set to 10).
    ///       *
    ///            COMPUTE NO-OF-ACCOUNTS =  ((5 - 1)
    ///                                         * FUNCTION RANDOM) + 1
    ///       D    DISPLAY 'Creating accounts ' NO-OF-ACCOUNTS
    ///            PERFORM POPULATE-ACC VARYING WS-CNT FROM 1 BY 1
    ///                UNTIL WS-CNT > NO-OF-ACCOUNTS.
    ///            EXEC SQL
    ///              COMMIT WORK
    ///            END-EXEC.
    /// ```
    fn da010(&mut self, customer: i64, birth_year: i64) -> Result<(), End> {
        for account in 0..self.pick(5) as usize {
            self.pa010(customer, birth_year, account)?;
        }
        // So the COMMIT of the main loop, "every 1,000 records or so", never
        // has anything to commit: it is left out.
        self.sql("COMMIT", &[]);
        Ok(())
    }

    /// `PA010` (`src/base/cobol_src/BANKDATA.cbl:717-872`).
    ///
    /// ```text
    ///        PA010.
    ///
    ///       *
    ///       * Generate the account open date but it MUST be after
    ///       * the DOB (otherwise that would just be silly)
    ///       *
    ///            MOVE 0 TO HV-ACCOUNT-OPENED-DAY
    ///                      HV-ACCOUNT-OPENED-MONTH
    ///                      HV-ACCOUNT-OPENED-YEAR
    ///            MOVE 0 TO OPENED-DATE-ATTEMPTS
    ///       D    DISPLAY 'About to generate opened date'
    ///            MOVE 'N' TO OPENED-DATE-VALID
    ///            PERFORM GENERATE-OPENED-DATE
    ///                    UNTIL OPENED-DATE-VALID = 'Y'.
    ///       D    DISPLAY 'Back from generate opened date after '
    ///       D    OPENED-DATE-ATTEMPTS ' goes'
    ///
    ///
    ///
    ///       *
    ///       * Now insert the ACCOUNT record into the ACCOUNT table.
    ///       *
    ///
    ///            MOVE 'ACCT' TO
    ///               HV-ACCOUNT-EYECATCHER OF HOST-ACCOUNT-ROW.
    ///            MOVE CUSTOMER-NUMBER TO
    ///               HV-ACCOUNT-CUST-NO OF HOST-ACCOUNT-ROW.
    ///            MOVE SORTCODE TO
    ///               HV-ACCOUNT-SORT-CODE OF HOST-ACCOUNT-ROW.
    ///            MOVE WS-ACCOUNT-NUMBER TO
    ///               HV-ACCOUNT-NUMBER OF HOST-ACCOUNT-ROW.
    ///
    ///            MOVE WS-ACCOUNT-NUMBER TO LAST-ACCOUNT-NUMBER
    ///
    ///       *    ADD 1 TO NUMBER-OF-ACCOUNTS GIVING NUMBER-OF-ACCOUNTS
    ///
    ///       *    ADD 1 TO WS-ACCOUNT-NUMBER GIVING WS-ACCOUNT-NUMBER
    ///
    ///            MOVE WS-ACCOUNT-TYPE(WS-CNT) TO
    ///               HV-ACCOUNT-TYPE OF HOST-ACCOUNT-ROW.
    ///            MOVE WS-ACCOUNT-INT-RATE(WS-CNT) TO
    ///               HV-ACCOUNT-INTEREST-RATE OF HOST-ACCOUNT-ROW.
    ///            MOVE '.' TO HV-ACCOUNT-OPENED-DELIM1.
    ///            MOVE '.' TO HV-ACCOUNT-OPENED-DELIM2.
    ///       *
    ///       * Convert the overdraft into a field compatible with INTEGER on
    ///       * the table
    ///       *
    ///            MOVE WS-ACCOUNT-OVERDRAFT-LIM(WS-CNT) TO
    ///               WS-OVERDRAFT-CONVERSION.
    ///            MOVE WS-OVERDRAFT-CONVERSION TO
    ///               HV-ACCOUNT-OVERDRAFT-LIMIT OF HOST-ACCOUNT-ROW.
    ///            MOVE '2021' TO
    ///               HV-ACCOUNT-LAST-STMT-YEAR OF HOST-ACCOUNT-ROW.
    ///            MOVE '.' TO HV-ACCOUNT-LAST-STMT-DELIM1.
    ///            MOVE '07' TO
    ///               HV-ACCOUNT-LAST-STMT-MONTH OF HOST-ACCOUNT-ROW.
    ///            MOVE '.' TO HV-ACCOUNT-LAST-STMT-DELIM2.
    ///            MOVE '01' TO
    ///               HV-ACCOUNT-LAST-STMT-DAY OF HOST-ACCOUNT-ROW.
    ///            MOVE '2021' TO
    ///               HV-ACCOUNT-NEXT-STMT-YEAR OF HOST-ACCOUNT-ROW.
    ///            MOVE '.' TO HV-ACCOUNT-NEXT-STMT-DELIM1.
    ///            MOVE '08' TO
    ///               HV-ACCOUNT-NEXT-STMT-MONTH OF HOST-ACCOUNT-ROW.
    ///            MOVE '.' TO HV-ACCOUNT-NEXT-STMT-DELIM2.
    ///            MOVE '01' TO
    ///               HV-ACCOUNT-NEXT-STMT-DAY OF HOST-ACCOUNT-ROW.
    ///            COMPUTE HV-ACCOUNT-AVAILABLE-BALANCE
    ///                   = ((999999 - 1)
    ///                                    * FUNCTION RANDOM) + 1.
    ///            MOVE HV-ACCOUNT-AVAILABLE-BALANCE  TO
    ///               HV-ACCOUNT-ACTUAL-BALANCE.
    ///
    ///
    ///       *
    ///       *    If it is a LOAN or a MORTGAGE then it should really have
    ///       *    a negative balance (it doesn't make any sense for these
    ///       *    accounts to have a positive balance).
    ///       *
    ///            IF HV-ACCOUNT-TYPE OF HOST-ACCOUNT-ROW = 'LOAN    ' OR
    ///            HV-ACCOUNT-TYPE OF HOST-ACCOUNT-ROW = 'MORTGAGE'
    ///                 COMPUTE HV-ACCOUNT-ACTUAL-BALANCE =
    ///                    0 - HV-ACCOUNT-ACTUAL-BALANCE OF HOST-ACCOUNT-ROW
    ///
    ///                 COMPUTE HV-ACCOUNT-AVAILABLE-BALANCE
    ///                    OF HOST-ACCOUNT-ROW =
    ///                    0 - HV-ACCOUNT-AVAILABLE-BALANCE OF HOST-ACCOUNT-ROW
    ///
    ///            END-IF.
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
    ///                       :HV-ACCOUNT-SORT-CODE,
    ///                       :HV-ACCOUNT-NUMBER,
    ///                       :HV-ACCOUNT-TYPE,
    ///                       :HV-ACCOUNT-INTEREST-RATE,
    ///                       :HV-ACCOUNT-OPENED,
    ///                       :HV-ACCOUNT-OVERDRAFT-LIMIT,
    ///                       :HV-ACCOUNT-LAST-STMT-DATE,
    ///                       :HV-ACCOUNT-NEXT-STMT-DATE,
    ///                       :HV-ACCOUNT-AVAILABLE-BALANCE,
    ///                       :HV-ACCOUNT-ACTUAL-BALANCE
    ///                      )
    ///            END-EXEC.
    ///
    ///       *
    ///       * Check the SQLCODE
    ///       *
    ///            IF SQLCODE NOT = 0
    ///               MOVE SQLCODE TO WS-SQLCODE-DISPLAY
    ///               EVALUATE TRUE
    ///               WHEN SQLERRD(3) EQUAL 13172878
    ///                  MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE
    ///               WHEN SQLERRD(3) EQUAL 13172872
    ///                  MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE
    ///               WHEN OTHER
    ///                   MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE
    ///               END-EVALUATE
    ///               DISPLAY DISP-REASON-CODE
    ///
    ///
    ///               DISPLAY 'Error inserting rows on ACCOUNT table.'
    ///                   'For ACC no=' HV-ACCOUNT-NUMBER ' for SORTCODE='
    ///                   HV-ACCOUNT-SORT-CODE
    ///                   'SQLCODE=' WS-SQLCODE-DISPLAY
    ///                      ',SQLSTATE=' SQLSTATE
    ///                       ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
    ///                       ',sqlerrd(1)=' sqlerrd(1)
    ///                       ',sqlerrd(2)=' sqlerrd(2)
    ///                       ',sqlerrd(3)=' sqlerrd(3)
    ///                       ',sqlerrd(4)=' sqlerrd(4)
    ///                       ',sqlerrd(5)=' sqlerrd(5)
    ///                       ',sqlerrd(6)=' sqlerrd(6)
    ///               MOVE 12 TO RETURN-CODE
    ///               PERFORM PROGRAM-DONE
    ///
    ///            END-IF.
    ///            MOVE WS-ACCOUNT-NUMBER TO LAST-ACCOUNT-NUMBER
    ///            ADD 1 TO NUMBER-OF-ACCOUNTS GIVING NUMBER-OF-ACCOUNTS
    ///            ADD 1 TO WS-ACCOUNT-NUMBER.
    /// ```
    fn pa010(&mut self, customer: i64, birth_year: i64, account: usize) -> Result<(), End> {
        let opened = self.god010(birth_year);
        let (kind, rate, overdraft) = ACCOUNTS[account];
        // In hundredths: from 1.00 to 999,998.99.
        let mut balance = self.random.next(None) * 999_998 / (BILLION / 100) + 100;
        if matches!(kind, b"LOAN    " | b"MORTGAGE") {
            balance = -balance;
        }
        let number = self.accounts + 1;
        let row = &mut self.s.host_account_row;
        row.set_hv_account_eyecatcher(b"ACCT");
        row.set_hv_account_cust_no(format!("{customer:010}").as_bytes());
        row.set_hv_account_sort_code(SORTCODE);
        row.set_hv_account_number(format!("{number:08}").as_bytes());
        row.set_hv_account_type(kind);
        row.set_hv_account_interest_rate(&cents(rate));
        row.set_hv_account_opened(opened.as_bytes());
        row.set_hv_account_overdraft_limit(&literal(overdraft));
        row.set_hv_account_last_stmt_date(b"01.07.2021");
        row.set_hv_account_next_stmt_date(b"01.08.2021");
        row.set_hv_account_available_balance(&cents(balance));
        row.set_hv_account_actual_balance(&cents(balance));
        let row = self.s.host_account_row.as_bytes().to_vec();
        let code = self.sql(INSERT_ACCOUNT, &hosts(&row, &ACCOUNT));
        if code != 0 {
            self.display(&[self.reason()])?;
            let number = format!("{number:08}");
            let (code, sqlca) = (format!("{code:+09}"), self.sqlca());
            self.display(&[
                b"Error inserting rows on ACCOUNT table.For ACC no=",
                number.as_bytes(),
                b" for SORTCODE=",
                SORTCODE,
                b"SQLCODE=",
                code.as_bytes(),
                &sqlca,
            ])?;
            return Err(End::Goback);
        }
        self.accounts = number;
        Ok(())
    }

    /// `GOD010` (`src/base/cobol_src/BANKDATA.cbl:881-922`).
    ///
    /// ```text
    ///        GOD010.
    ///
    ///            COMPUTE WS-ACCOUNT-OPENED-DAY
    ///                   =  ((28 - 1)
    ///                                     * FUNCTION RANDOM) + 1.
    ///            MOVE WS-ACCOUNT-OPENED-DAY TO HV-ACCOUNT-OPENED-DAY.
    ///            COMPUTE WS-ACCOUNT-OPENED-MONTH
    ///                   =  ((12 - 1)
    ///                                     * FUNCTION RANDOM) + 1.
    ///            MOVE WS-ACCOUNT-OPENED-MONTH TO HV-ACCOUNT-OPENED-MONTH.
    ///            COMPUTE WS-ACCOUNT-OPENED-YEAR
    ///                   =  ((2014 -
    ///                                     CUSTOMER-BIRTH-YEAR)
    ///                                     * FUNCTION RANDOM) +
    ///                                     CUSTOMER-BIRTH-YEAR.
    ///            MOVE WS-ACCOUNT-OPENED-YEAR TO HV-ACCOUNT-OPENED-YEAR.
    ///       D    DISPLAY 'DATE OF BIRTH IS '
    ///       D             CUSTOMER-BIRTH-DAY
    ///       D             '/'
    ///       D             CUSTOMER-BIRTH-MONTH
    ///       D             '/'
    ///       D             CUSTOMER-BIRTH-YEAR
    ///
    ///       D    DISPLAY 'ACCOUNT OPENED  '
    ///       D             HV-ACCOUNT-OPENED-DAY
    ///       D             '/'
    ///       D             HV-ACCOUNT-OPENED-MONTH
    ///       D             '/'
    ///       D             HV-ACCOUNT-OPENED-YEAR
    ///
    ///            ADD 1 TO OPENED-DATE-ATTEMPTS GIVING OPENED-DATE-ATTEMPTS.
    ///            IF HV-ACCOUNT-OPENED-YEAR
    ///               > CUSTOMER-BIRTH-YEAR
    ///              MOVE 'Y' TO OPENED-DATE-VALID
    ///              GO TO GOD999
    ///            END-IF.
    ///            IF OPENED-DATE-ATTEMPTS > 100
    ///              MOVE 'Y' TO OPENED-DATE-VALID
    ///              MOVE CUSTOMER-BIRTH-DAY   TO HV-ACCOUNT-OPENED-DAY
    ///              MOVE CUSTOMER-BIRTH-MONTH TO HV-ACCOUNT-OPENED-MONTH
    ///              MOVE CUSTOMER-BIRTH-YEAR  TO HV-ACCOUNT-OPENED-YEAR
    ///            END-IF.
    /// ```
    fn god010(&mut self, birth_year: i64) -> String {
        // A hundred and one tries at a year after the customer's birth, then
        // the birth year itself, on the customer's birthday.
        let mut opened = String::new();
        for _ in 0..=100 {
            let (day, month) = (self.pick(28), self.pick(12));
            let year = self.within(2014 - birth_year) + birth_year;
            opened = format!("{day:02}.{month:02}.{year:04}");
            if year > birth_year {
                return opened;
            }
        }
        let c = &self.s.customer_record_structure;
        let day = c.customer_birth_day_stored().whole();
        let month = c.customer_birth_month_stored().whole();
        opened.replace_range(..5, &format!("{day:02}.{month:02}"));
        opened
    }

    /// `DBR010` (`src/base/cobol_src/BANKDATA.cbl:1184-1377`).
    ///
    /// ```text
    ///        DBR010.
    ///       *
    ///       * Delete the ACCOUNT table data
    ///       *
    ///            MOVE SORTCODE TO HV-ACCOUNT-SORT-CODE.
    ///            MOVE 'Deleting from ACCOUNT table'
    ///              to TIMESTAMP-FUNCTION
    ///            perform TIMESTAMP
    ///            EXEC SQL
    ///               DELETE FROM ACCOUNT
    ///               WHERE ACCOUNT_SORTCODE = :HV-ACCOUNT-SORT-CODE
    ///            END-EXEC.
    ///
    ///
    ///       *
    ///       * Check the SQL code if it was NOT OK (0) or NOTFND (+100)
    ///       * then abend
    ///       *
    ///            MOVE 'Deleting from ACCOUNT table COMPLETE'
    ///              to TIMESTAMP-FUNCTION
    ///            perform TIMESTAMP
    ///            IF SQLCODE NOT = +100 AND
    ///            SQLCODE NOT = 0
    ///
    ///               MOVE SQLCODE TO DISP-SQLCD
    ///               IF SQLCODE < 0
    ///                  MOVE '-' TO DISP-SIGN
    ///               ELSE
    ///                  MOVE '+' TO DISP-SIGN
    ///               END-IF
    ///               EVALUATE TRUE
    ///               WHEN SQLERRD(3) EQUAL 13172878
    ///                  MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE
    ///               WHEN SQLERRD(3) EQUAL 13172872
    ///                  MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE
    ///               WHEN OTHER
    ///                   MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE
    ///               END-EVALUATE
    ///
    ///               DISPLAY 'Error deleting rows from ACCOUNT table. For'
    ///                       ' SORTCODE=' HV-ACCOUNT-SORT-CODE
    ///                       ' SQLCODE=' DISP-LOT
    ///                       ' SQLREASON=' DISP-REASON-CODE ' ( '
    ///                       SQLERRD (3) ')'
    ///                       ',SQLSTATE=' SQLSTATE
    ///                       ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
    ///                       ',sqlerrd(1)=' sqlerrd(1)
    ///                       ',sqlerrd(2)=' sqlerrd(2)
    ///                       ',sqlerrd(3)=' sqlerrd(3)
    ///                       ',sqlerrd(4)=' sqlerrd(4)
    ///                       ',sqlerrd(5)=' sqlerrd(5)
    ///                       ',sqlerrd(6)=' sqlerrd(6)
    ///
    ///               MOVE 12 TO RETURN-CODE
    ///               PERFORM PROGRAM-DONE
    ///
    ///            END-IF.
    ///
    ///       *
    ///       * Delete the CONTROL table data
    ///       *
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            STRING SORTCODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-LAST' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///
    ///            MOVE 'Deleting from CONTROL table'
    ///              to TIMESTAMP-FUNCTION.
    ///
    ///            PERFORM TIMESTAMP.
    ///
    ///            EXEC SQL
    ///               DELETE FROM CONTROL
    ///               WHERE CONTROL_NAME = :HV-CONTROL-NAME
    ///            END-EXEC.
    ///
    ///
    ///       *
    ///       *    Check the SQL code if it was NOT OK (0) or NOTFND (+100)
    ///       *    then abend
    ///       *
    ///            MOVE 'Deleting from CONTROL table COMPLETE'
    ///              to TIMESTAMP-FUNCTION.
    ///
    ///            PERFORM TIMESTAMP.
    ///
    ///            IF SQLCODE NOT = +100 AND
    ///            SQLCODE NOT = 0
    ///
    ///               MOVE SQLCODE TO DISP-SQLCD
    ///               IF SQLCODE < 0
    ///                  MOVE '-' TO DISP-SIGN
    ///               ELSE
    ///                  MOVE '+' TO DISP-SIGN
    ///               END-IF
    ///               EVALUATE TRUE
    ///               WHEN SQLERRD(3) EQUAL 13172878
    ///                  MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE
    ///               WHEN SQLERRD(3) EQUAL 13172872
    ///                  MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE
    ///               WHEN OTHER
    ///                   MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE
    ///               END-EVALUATE
    ///
    ///               DISPLAY 'Error deleting rows from CONTROL table. For'
    ///                       ' CONTROL_NAME=' HV-CONTROL-NAME
    ///                       ' SQLCODE=' DISP-LOT
    ///                       ' SQLREASON=' DISP-REASON-CODE ' ( '
    ///                       SQLERRD (3) ')'
    ///                       ',SQLSTATE=' SQLSTATE
    ///                       ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
    ///                       ',sqlerrd(1)=' sqlerrd(1)
    ///                       ',sqlerrd(2)=' sqlerrd(2)
    ///                       ',sqlerrd(3)=' sqlerrd(3)
    ///                       ',sqlerrd(4)=' sqlerrd(4)
    ///                       ',sqlerrd(5)=' sqlerrd(5)
    ///                       ',sqlerrd(6)=' sqlerrd(6)
    ///
    ///               MOVE 12 TO RETURN-CODE
    ///               PERFORM PROGRAM-DONE
    ///
    ///            END-IF.
    ///
    ///       *
    ///       * Delete the CONTROL table data
    ///       *
    ///            MOVE SPACES TO HV-CONTROL-NAME
    ///            STRING SORTCODE DELIMITED BY SIZE
    ///            '-' DELIMITED BY SIZE
    ///            'ACCOUNT-COUNT' DELIMITED BY SIZE
    ///            INTO HV-CONTROL-NAME
    ///
    ///            MOVE 'Deleting from CONTROL table'
    ///              to TIMESTAMP-FUNCTION.
    ///
    ///            PERFORM TIMESTAMP.
    ///
    ///            EXEC SQL
    ///               DELETE FROM CONTROL
    ///               WHERE CONTROL_NAME = :HV-CONTROL-NAME
    ///            END-EXEC.
    ///
    ///
    ///       *
    ///       *    Check the SQL code if it was NOT OK (0) or NOTFND (+100)
    ///       *    then abend
    ///       *
    ///            MOVE 'Deleting from CONTROL table COMPLETE'
    ///              to TIMESTAMP-FUNCTION.
    ///
    ///            PERFORM TIMESTAMP.
    ///
    ///            IF SQLCODE NOT = +100 AND
    ///            SQLCODE NOT = 0
    ///
    ///               MOVE SQLCODE TO DISP-SQLCD
    ///               IF SQLCODE < 0
    ///                  MOVE '-' TO DISP-SIGN
    ///               ELSE
    ///                  MOVE '+' TO DISP-SIGN
    ///               END-IF
    ///               EVALUATE TRUE
    ///               WHEN SQLERRD(3) EQUAL 13172878
    ///                  MOVE 'TIMEOUT  (00C900E)' TO DISP-REASON-CODE
    ///               WHEN SQLERRD(3) EQUAL 13172872
    ///                  MOVE 'DEADLOCK (00C9088)' TO DISP-REASON-CODE
    ///               WHEN OTHER
    ///                   MOVE 'Unknown ReasonCode' TO DISP-REASON-CODE
    ///               END-EVALUATE
    ///
    ///               DISPLAY 'Error deleting rows from CONTROL table. For'
    ///                       ' CONTROL_NAME=' HV-CONTROL-NAME
    ///                       ' SQLCODE=' DISP-LOT
    ///                       ' SQLREASON=' DISP-REASON-CODE ' ( '
    ///                       SQLERRD (3) ')'
    ///                       ',SQLSTATE=' SQLSTATE
    ///                       ',SQLERRMC=' sqlerrmc(1:sqlerrmL)
    ///                       ',sqlerrd(1)=' sqlerrd(1)
    ///                       ',sqlerrd(2)=' sqlerrd(2)
    ///                       ',sqlerrd(3)=' sqlerrd(3)
    ///                       ',sqlerrd(4)=' sqlerrd(4)
    ///                       ',sqlerrd(5)=' sqlerrd(5)
    ///                       ',sqlerrd(6)=' sqlerrd(6)
    ///
    ///               MOVE 12 TO RETURN-CODE
    ///               PERFORM PROGRAM-DONE
    ///
    ///            END-IF.
    ///
    ///
    ///            EXEC SQL
    ///               COMMIT WORK
    ///            END-EXEC.
    /// ```
    fn dbr010(&mut self) -> Result<(), End> {
        const ACCOUNTS: &str = "DELETE FROM ACCOUNT WHERE ACCOUNT_SORTCODE = ?";
        const CONTROL: &str = "DELETE FROM CONTROL WHERE CONTROL_NAME = ?";
        self.delete(ACCOUNTS, SORTCODE, b"ACCOUNT table. For SORTCODE=")?;
        for name in [LAST, COUNT] {
            let shown = b"CONTROL table. For CONTROL_NAME=";
            self.delete(CONTROL, &control_name(name), shown)?;
        }
        self.sql("COMMIT", &[]);
        Ok(())
    }

    /// `GTD010` (`src/base/cobol_src/BANKDATA.cbl:1393-1401`).
    ///
    /// ```text
    ///        GTD010.
    ///       D    DISPLAY 'IN GET-TODAYS-DATE SECTION'.
    ///
    ///            MOVE FUNCTION CURRENT-DATE TO WS-CURRENT-DATE-DATA.
    ///
    ///            MOVE WS-CURRENT-DATE-DATA (1:8) TO WS-CURRENT-DATE-9.
    ///
    ///            COMPUTE WS-TODAY-INT =
    ///               FUNCTION INTEGER-OF-DATE (WS-CURRENT-DATE-9).
    /// ```
    fn gtd010(&mut self) {
        let now = self.clock.now();
        self.today = integer_of_date(number(&digits(&now[..8], 8)));
    }
}
