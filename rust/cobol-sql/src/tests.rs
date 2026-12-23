use super::*;

const TABLES: &str = "\
table D.TYPE TYPE
column T CHAR 2 key
column NAME VARCHAR 8 required
table D.CATEGORY CATEGORY
column C CHAR 1 key
column T CHAR 2 null
foreign FT T D.TYPE T
table D.PRICE PRICE
column N SMALLINT key
column AMOUNT DECIMAL 5 2 null
column AT TIMESTAMP null
column DAY DATE null
";

fn named(name: &[u8]) -> Vec<u8> {
    let mut out = (name.len() as u16).to_be_bytes().to_vec();
    out.extend(name);
    out.resize(10, b' ');
    out
}

fn db(around: &str) -> Db {
    let image = |file: &str| {
        Ok(match file {
            "TYPE" => {
                let rows = [("03", "Credit"), ("01", "Pur_ase"), ("02", "Pay")];
                let row = |(t, n): (&str, &str)| [t.as_bytes(), &named(n.as_bytes())].concat();
                rows.map(row).concat()
            }
            "CATEGORY" => b"X01".to_vec(),
            _ => Vec::new(),
        })
    };
    let mut db = Db::parse(&format!("{TABLES}{around}"), &image).unwrap();
    db.today = "2022-07-19".into();
    db
}

fn code(db: &mut Db, text: &str, hosts: &[Host]) -> i32 {
    db.execute(text, hosts, &mut []);
    db.sqlca.code()
}

/// Every row a query gives, its columns as CHAR(2) and VARCHAR(8).
fn rows(db: &mut Db, query: &str, hosts: &[Host]) -> Vec<(String, String)> {
    assert_eq!(code(db, &format!("OPEN C-1 FOR {query}"), hosts), 0);
    let mut out = Vec::new();
    loop {
        let (mut t, mut n) = ([0; 2], [0; 10]);
        let line = db.execute(
            "FETCH C-1",
            &[],
            &mut [Into::char(&mut t), Into::varchar(&mut n)],
        );
        if db.sqlca.code() == 100 {
            assert_eq!(line, "SQL FETCH C-1 sqlcode=100");
            break;
        }
        let length = usize::from(n[1]);
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
        out.push((text(&t), text(&n[2..2 + length])));
    }
    assert_eq!(code(db, "CLOSE C-1", &[]), 0);
    out
}

fn keys(found: Vec<(String, String)>) -> Vec<String> {
    found.into_iter().map(|(t, _)| t).collect()
}

#[test]
fn a_cursor_filters_and_orders() {
    let db = &mut db("");
    let all = "SELECT T, NAME FROM D.TYPE";
    let forward = format!("{all} WHERE T >= ? ORDER BY T");
    assert_eq!(keys(rows(db, &forward, &[Host::char(b"02")])), ["02", "03"]);
    let back = format!("{all} WHERE T < ? ORDER BY T DESC");
    assert_eq!(keys(rows(db, &back, &[Host::char(b"03")])), ["02", "01"]);
    let flag = format!("{all} WHERE (? = '1' AND T = ?) OR ? <> '1'");
    let hosts = |on: &'static [u8]| [Host::char(on), Host::char(b"02"), Host::char(on)];
    assert_eq!(keys(rows(db, &flag, &hosts(b"1"))), ["02"]);
    assert_eq!(rows(db, &flag, &hosts(b"0")).len(), 3);
}

#[test]
fn like_counts_blanks_and_trim_drops_them() {
    let db = &mut db("");
    let like = "SELECT T, NAME FROM D.TYPE WHERE NAME LIKE ?";
    assert_eq!(keys(rows(db, like, &[Host::char(b"P%")])), ["01", "02"]);
    assert!(rows(db, like, &[Host::char(b"P%  ")]).is_empty());
    let trimmed = "SELECT T, NAME FROM D.TYPE WHERE NAME LIKE TRIM(?)";
    assert_eq!(
        keys(rows(db, trimmed, &[Host::char(b" P%  ")])),
        ["01", "02"]
    );
    assert_eq!(keys(rows(db, trimmed, &[Host::char(b"Pa_  ")])), ["02"]);
    let not = "SELECT T, NAME FROM D.TYPE WHERE NAME NOT LIKE ?";
    assert_eq!(keys(rows(db, not, &[Host::char(b"%a%")])), ["03"]);
}

#[test]
fn a_select_is_one_row() {
    let db = &mut db("");
    let mut n = [0; 4];
    db.execute(
        "SELECT COUNT(*) FROM D.TYPE",
        &[],
        &mut [Into::integer(&mut n)],
    );
    assert_eq!(n, 3i32.to_be_bytes());
    let mut n = *b"\xFF\xFF\xFF";
    let one = "SELECT 1 FROM SYSIBM.SYSDUMMY1 FETCH FIRST 1 ROW ONLY";
    db.execute(one, &[], &mut [Into::decimal(&mut n, 4, 0)]);
    assert_eq!((db.sqlca.code(), &n), (0, b"\x00\x00\x1C"));
    let mut name = [b'?'; 10];
    let query = "SELECT NAME FROM D.TYPE WHERE T = ?";
    db.execute(query, &[Host::char(b"02")], &mut [Into::varchar(&mut name)]);
    // The bytes past the length are not touched.
    assert_eq!(&name, b"\x00\x03Pay?????");
    let mut short = [0; 3];
    db.execute(query, &[Host::char(b"01")], &mut [Into::char(&mut short)]);
    assert_eq!((&short, db.sqlca.0[121]), (b"Pur", b'W'));
    db.execute(query, &[Host::char(b"09")], &mut [Into::char(&mut short)]);
    assert_eq!((&short, db.sqlca.code()), (b"Pur", 100));
    db.execute(
        "SELECT NAME FROM D.TYPE",
        &[],
        &mut [Into::char(&mut short)],
    );
    assert_eq!(db.sqlca.code(), -811);
}

#[test]
fn changes_keep_the_keys() {
    let db = &mut db("");
    let insert = "INSERT INTO D.TYPE (T, NAME) VALUES (?, ?)";
    let new = |t: &'static [u8]| [Host::char(t), Host::char(b"New     ")];
    assert_eq!(code(db, insert, &new(b"01")), -803);
    assert_eq!(code(db, insert, &new(b"04")), 0);
    assert_eq!(db.sqlca.errd(3), 1);
    // A CHAR's blanks are part of the VARCHAR it goes into.
    assert_eq!(rows(db, "SELECT T, NAME FROM D.TYPE", &[])[3].1, "New     ");
    assert_eq!(code(db, "INSERT INTO D.TYPE (T) VALUES ('05')", &[]), -407);
    assert_eq!(code(db, "DELETE FROM D.TYPE WHERE T = '01'", &[]), -532);
    assert_eq!(db.sqlca.errm()[..15], *b"\x00\x0DFT\xFF0000000201");
    assert_eq!(db.sqlca.state(), b"23504");
    assert_eq!(
        code(db, "UPDATE D.TYPE SET T = '08' WHERE T = '01'", &[]),
        -531
    );
    assert_eq!(
        code(db, "UPDATE D.TYPE SET T = '03' WHERE T = '02'", &[]),
        -803
    );
    assert_eq!(code(db, "DELETE FROM D.TYPE WHERE T = '02'", &[]), 0);
    assert_eq!(code(db, "DELETE FROM D.TYPE WHERE T = '02'", &[]), 100);
    let child = "INSERT INTO D.CATEGORY (C, T) VALUES ('Y', ?)";
    assert_eq!(code(db, child, &[Host::char(b"02")]), -530);
    assert_eq!(code(db, child, &[Host::char(b"03")]), 0);
    let long = "UPDATE D.TYPE SET NAME = 'too long a name' WHERE T = '03'";
    assert_eq!(code(db, long, &[]), -302);
    let negative = [Host::varchar(b"\xFF\xFFx")];
    assert_eq!(code(db, "UPDATE D.TYPE SET NAME = ?", &negative), -311);
}

#[test]
fn a_unit_of_work_is_kept_or_not() {
    let db = &mut db("");
    let all = "SELECT T, NAME FROM D.TYPE";
    assert_eq!(code(db, "DELETE FROM D.TYPE WHERE T = '02'", &[]), 0);
    assert_eq!(code(db, &format!("OPEN C-1 FOR {all}"), &[]), 0);
    assert_eq!(code(db, &format!("OPEN C-1 FOR {all}"), &[]), -502);
    db.rollback();
    assert_eq!(code(db, "FETCH C-1", &[]), -501);
    assert_eq!(rows(db, all, &[]).len(), 3);
    assert_eq!(code(db, "DELETE FROM D.TYPE WHERE T = '02'", &[]), 0);
    assert_eq!(code(db, "COMMIT", &[]), 0);
    db.rollback();
    assert_eq!(rows(db, all, &[]).len(), 2);
}

#[test]
fn db2_can_be_locked_down_or_a_table_stopped() {
    let all = "SELECT T, NAME FROM D.TYPE";
    let locked = &mut db("db2 locked\n");
    assert_eq!(rows(locked, all, &[]).len(), 3);
    assert_eq!(code(locked, "DELETE FROM D.TYPE", &[]), -911);
    assert_eq!(locked.sqlca.errd(3), 0x00C9_008E);
    assert_eq!(code(&mut db("db2 down\n"), "COMMIT", &[]), -923);
    let text = TABLES.replace("D.TYPE TYPE", "D.TYPE -");
    let mut stopped = Db::parse(&text, &|_| Ok(Vec::new())).unwrap();
    assert_eq!(code(&mut stopped, "DELETE FROM D.TYPE", &[]), -904);
    assert!(stopped.tables().any(|t| t.image().is_none()));
}

#[test]
fn numbers_dates_and_timestamps() {
    let db = &mut db("");
    let insert = "INSERT INTO D.PRICE (N, AMOUNT, AT, DAY) VALUES \
                  (?, ?, TIMESTAMP_FORMAT(?, 'YY-MM-DD HH24.MI.SSNNNNNN'), CURRENT DATE)";
    let at = |t: &'static [u8]| {
        [
            Host::smallint(b"\xFF\xFE"),
            Host::decimal(b"\x01\x23\x45\x6D", 7, 3),
            Host::char(t),
        ]
    };
    assert_eq!(code(db, insert, &at(b"23-02-29 01.02.03000004   ")), -20448);
    assert_eq!(code(db, insert, &at(b"24-02-29 01.02.03000004   ")), 0);
    let price = db.tables().find(|t| t.short() == "PRICE").unwrap();
    // -123.456 is -123.45 with a scale of 2.
    let image = b"\xFF\xFE\x12\x34\x5D2024-02-29-01.02.03.0000042022-07-19";
    assert_eq!(price.image().unwrap(), image);
    assert_eq!(code(db, "DELETE FROM D.PRICE WHERE AMOUNT < 0", &[]), 0);
    assert_eq!(code(db, "INSERT INTO D.PRICE (N) VALUES (1)", &[]), 0);
    assert_eq!(
        code(db, "DELETE FROM D.PRICE WHERE NOT AMOUNT = 1", &[]),
        100
    );
    let mut amount = [0; 3];
    db.execute(
        "SELECT AMOUNT FROM D.PRICE",
        &[],
        &mut [Into::decimal(&mut amount, 5, 2)],
    );
    assert_eq!(db.sqlca.code(), -305);
}

#[test]
fn what_it_does_not_take_it_says() {
    for text in [
        "SELECT T FROM D.TYPE, D.CATEGORY",
        "SELECT MAX(T) FROM D.TYPE",
        "SELECT T FROM D.TYPE GROUP BY T",
        "DELETE FROM D.TYPE WHERE T IN ('1')",
        "MERGE INTO D.TYPE",
        "SELECT 'x FROM D.TYPE",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}

#[test]
fn the_log_shows_the_values() {
    let db = &mut db("");
    let text = "update D.TYPE set NAME = ? where (T = ?)";
    let line = db.execute(text, &[Host::char(b"a\"b"), Host::char(b"02")], &mut []);
    let want = "SQL UPDATE D.TYPE SET NAME=\"a\\x22b\" WHERE T = \"02\" sqlcode=0";
    assert_eq!(line, want);
}

#[test]
fn a_run_reads_and_writes_its_tables() {
    let dir = std::env::temp_dir().join(format!("cobol_sql_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (kept, lost) = (dir.join("TYPE"), dir.join("PRICE"));
    std::fs::write(&kept, [b"01".as_slice(), &named(b"One")].concat()).unwrap();
    let _ = std::fs::remove_file(&lost);
    let mut run = Database::open(TABLES, &|name| dir.join(name)).unwrap();
    assert_eq!(run.sql("DELETE FROM D.PRICE", &[], &mut []), -904);
    assert_eq!(run.sql("DELETE FROM D.TYPE", &[], &mut []), 0);
    run.close().unwrap();
    assert_eq!(std::fs::read(&kept).unwrap(), b"");
    assert!(!lost.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
