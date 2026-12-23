use super::*;

fn session(extra: &str) -> Session {
    let text = format!(
        "now 2022 07 19 01 02 03\napplid CARDDEMO\nsysid CICS\n\
         program ONE\nprogram TWO\ntransaction T001 ONE\n\
         dataset KS 4 0 2 KS.IMG\n{extra}"
    );
    Session::parse(&text, &|_| Ok(b"AA01BB02CC03DD04".to_vec())).unwrap()
}

fn rec(cics: &Cics) -> Vec<String> {
    cics.log.clone()
}

#[test]
fn a_session_parses() {
    let s =
        session("map M 30\nfield M F1 12 14 19 5\ninput T001 ENTER\ntype F1 4142\ninput - PF3\n");
    assert_eq!(s.now, (2022, 7, 19, 1, 2, 3));
    assert_eq!(s.datasets[0].records.len(), 16);
    assert_eq!(s.maps["M"].fields[0].i, 19);
    assert_eq!(s.inputs[0].fields, vec![("F1".to_string(), b"AB".to_vec())]);
    assert_eq!(s.inputs[1].transid, None);
    // 2022-07-19 is day 200 of 2022: EIBDATE 0122200.
    assert_eq!(s.eib_date_time(), (122_200, 10_203));
}

#[test]
fn packed_values_are_sign_c() {
    assert_eq!(packed(122_200, 4), vec![0x01, 0x22, 0x20, 0x0C]);
    assert_eq!(packed(7, 2), vec![0x00, 0x7C]);
}

fn browse(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut into = [0u8; 4];
    let mut key = *b"BB";
    assert_eq!(cics.startbr(b"KS", &key, false), resp::NORMAL);
    assert_eq!(cics.readnext(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(&into, b"BB02");
    assert_eq!(cics.readnext(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(&into, b"CC03");
    // A change of direction returns the same record again.
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(&into, b"CC03");
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(&into, b"BB02");
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::ENDFILE);
    assert_eq!(cics.endbr(b"KS"), resp::NORMAL);
    // READPREV straight after STARTBR: only on the key asked for.
    assert_eq!(cics.startbr(b"KS", b"BC", false), resp::NORMAL);
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::NOTFND);
    assert_eq!(cics.startbr(b"KS", &[0xFF, 0xFF], false), resp::NORMAL);
    assert_eq!(cics.readprev(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!(&into, b"DD04");
    assert_eq!(cics.startbr(b"KS", b"ZZ", false), resp::NOTFND);
    assert_eq!(cics.startbr(b"KS", b"BC", true), resp::NOTFND);
    // A RIDFLD changed between READNEXTs skips to it.
    assert_eq!(cics.startbr(b"KS", b"AA", false), resp::NORMAL);
    assert_eq!(cics.readnext(b"KS", &mut into, &mut key), resp::NORMAL);
    key = *b"CD";
    assert_eq!(cics.readnext(b"KS", &mut into, &mut key), resp::NORMAL);
    assert_eq!((&into, &key), (b"DD04", b"DD"));
    cics.return_(None, b"");
    Ok(())
}

#[test]
fn browses_follow_the_documented_positions() {
    let cics = run(session("input T001 ENTER\n"), &|n| {
        (n == "ONE").then_some(browse as Program)
    });
    assert!(rec(&cics).contains(&"STARTBR dataset=KS ridfld=\"ZZ\" resp=NOTFND".to_string()));
}

fn update(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut into = [0u8; 4];
    assert_eq!(cics.rewrite(b"KS", b"BB99"), resp::INVREQ);
    assert_eq!(cics.read(b"KS", b"BB", &mut into, true), resp::NORMAL);
    assert_eq!(cics.rewrite(b"KS", b"BB99"), resp::NORMAL);
    assert_eq!(cics.write(b"KS", b"AA", b"AA00"), resp::DUPREC);
    assert_eq!(cics.write(b"KS", b"AB", b"AB05"), resp::NORMAL);
    assert_eq!(cics.read(b"KS", b"CC", &mut into, true), resp::NORMAL);
    assert_eq!(cics.delete(b"KS", None), resp::NORMAL);
    assert_eq!(cics.delete(b"KS", Some(b"CC")), resp::NOTFND);
    assert_eq!(
        cics.read(b"NO", b"CC", &mut into, false),
        resp::FILENOTFOUND
    );
    let mut short = [0u8; 3];
    assert_eq!(cics.read(b"KS", b"AA", &mut short, false), resp::LENGERR);
    let r = cics.read(b"KS", b"ZZ", &mut into, false);
    cics.unhandled(r)?;
    unreachable!("NOTFND without RESP abends");
}

#[test]
fn files_update_and_unhandled_conditions_abend() {
    let cics = run(session("input T001 ENTER\ninput T001 ENTER\n"), &|_| {
        Some(update as Program)
    });
    let image: Vec<u8> = cics.datasets()[0].1.clone();
    assert_eq!(image, b"AA01AB05BB99DD04");
    assert_eq!(
        cics.log.last().unwrap(),
        "task 1 abended: condition NOTFND not handled"
    );
}

fn conversation(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut area = [b'.'; 30];
    let r = cics.receive_map(b"M", b"MS", &mut area);
    if commarea.is_empty() {
        assert_eq!(r, resp::MAPFAIL);
        assert_eq!(cics.eib.calen(), 0);
        cics.return_(Some(b"T001"), b"HELLO");
        return Ok(());
    }
    assert_eq!(r, resp::NORMAL);
    assert_eq!(commarea, b"HELLO");
    assert_eq!(cics.eib.aid(), b'3');
    assert_eq!(cics.eib.key(), "PF3");
    cics.display(&[b"key ", &[cics.eib.aid()]]);
    assert_eq!(cics.displayed, b"key 3\n");
    assert_eq!(&area[12..14], &[0, 2]);
    assert_eq!(&area[19..24], b"AB   ");
    assert_eq!(cics.xctl(b"NONE", b""), resp::PGMIDERR);
    assert_eq!(cics.xctl(b"TWO", b"XY"), resp::NORMAL);
    Ok(())
}

fn two(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    assert_eq!((commarea, cics.eib.calen()), (&b"XY"[..], 2));
    Err(cics.abend(b"9999"))
}

#[test]
fn tasks_carry_the_commarea_and_xctl_runs_in_the_task() {
    let s = session(
        "map M 30\nfield M F1 12 14 19 5\ninput T001 ENTER\ninput - PF3\ntype F1 4142\ninput - ENTER\n",
    );
    let cics = run(s, &|n| match n {
        "ONE" => Some(conversation as Program),
        "TWO" => Some(two as Program),
        _ => None,
    });
    assert_eq!(
        cics.log,
        vec![
            "task 1 T001 ONE aid=ENTER commarea=\"\"",
            "RECEIVE MAP map=M mapset=MS resp=MAPFAIL",
            "RETURN transid=\"T001\" commarea=\"HELLO\"",
            "task 2 T001 ONE aid=PF3 commarea=\"HELLO\"",
            "RECEIVE MAP map=M mapset=MS resp=NORMAL",
            "XCTL program=NONE commarea=\"\" resp=PGMIDERR",
            "XCTL program=TWO commarea=\"XY\" resp=NORMAL",
            "ABEND abcode=\"9999\"",
            "task 2 abended: ABEND 9999",
        ]
    );
}

#[test]
fn time_services_use_the_session_clock() {
    let mut cics = Cics::new(session(""));
    let mut abstime = [0u8; 8];
    cics.asktime(&mut abstime);
    // 2022-07-19 01:02:03 is 44,759 days and 3,723 s after 1900-01-01.
    let ms: u64 = (44_759 * 86_400 + 3_723) * 1000;
    assert_eq!(abstime.to_vec(), packed(ms, 8));
    let (mut date, mut time) = ([0u8; 10], [0u8; 8]);
    cics.formattime(Some((&mut date, Some(b'-'))), Some((&mut time, Some(b':'))));
    assert_eq!((&date, &time), (b"2022-07-19", b"01:02:03"));
    let mut applid = [0u8; 8];
    cics.assign("APPLID", &mut applid);
    assert_eq!(&applid, b"CARDDEMO");
    assert_eq!(show(b"A\"\x00"), "\"A\\x22\\x00\"");
}

fn to_itself(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    cics.xctl(b"ONE", b"");
    Ok(())
}

#[test]
fn a_program_that_goes_to_itself_for_ever_is_purged() {
    let cics = run(session("input T001 ENTER\n"), &|n| {
        (n == "ONE").then_some(to_itself as Program)
    });
    assert_eq!(rec(&cics).last().unwrap(), "task 1 purged: 100 XCTLs");
}

fn by_path(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut into = [0u8; 4];
    assert_eq!(cics.read(b"KSAIX", b"02", &mut into, false), resp::NORMAL);
    assert_eq!(&into, b"BB02");
    assert_eq!(cics.read(b"KSAIX", b"77", &mut into, false), resp::NOTFND);
    assert_eq!(cics.write(b"KS", b"AB", b"AB02"), resp::NORMAL);
    // Two records with the key: the first in base key order.
    assert_eq!(cics.read(b"KSAIX", b"02", &mut into, false), resp::DUPKEY);
    assert_eq!(&into, b"AB02");
    assert_eq!(
        cics.read(b"NOAIX", b"02", &mut into, false),
        resp::FILENOTFOUND
    );
    Ok(())
}

#[test]
fn a_path_reads_the_base_files_records_by_another_key() {
    let cics = run(
        session("path KSAIX KS 2 2\npath NOAIX CLOSED 2 2\ninput T001 ENTER\n"),
        &|n| (n == "ONE").then_some(by_path as Program),
    );
    assert_eq!(rec(&cics).last().unwrap(), "end of input");
}

fn with_an_exit(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    cics.handle("ABEND LABEL");
    let resp = cics.xctl(b"NOWHERE", b"");
    assert!(cics.unhandled(resp).is_err());
    // The exit is taken once; an abend after it ends the task.
    assert!(cics.take_abend_exit());
    assert!(!cics.take_abend_exit());
    Err(cics.abend(b"9999"))
}

#[test]
fn an_abend_goes_to_the_exit_once() {
    let cics = run(session("input T001 ENTER\n"), &|n| {
        (n == "ONE").then_some(with_an_exit as Program)
    });
    let log = rec(&cics);
    assert!(log.contains(&"abend exit: condition PGMIDERR not handled".to_string()));
    assert_eq!(log.last().unwrap(), "task 1 abended: ABEND 9999");
}

fn leaves(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut into = [7u8; 30];
    assert_eq!(cics.receive_map(b"M", b"S", &mut into), resp::MAPFAIL);
    assert_eq!(cics.inquire_program(b"OTHER"), resp::NORMAL);
    assert_eq!(cics.xctl(b"OTHER   ", b"X"), resp::NORMAL);
    Ok(())
}

#[test]
fn a_program_elsewhere_takes_control_and_clear_sends_no_fields() {
    let text = "elsewhere OTHER\nmap M 30\nfield M F1 12 14 19 5\n\
                input T001 CLEAR\ntype F1 41\ninput - ENTER\n";
    let cics = run(session(text), &|n| {
        (n == "ONE").then_some(leaves as Program)
    });
    let log = rec(&cics);
    assert!(log.contains(&"OTHER runs, outside the session".to_string()));
    assert_eq!(
        log.last().unwrap(),
        "no transaction to run: the last task ended without TRANSID"
    );
}

fn deletes(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    use cobol_sql::Host;
    assert_eq!(cics.sqlca().code(), 0);
    let text = "DELETE FROM D.T WHERE K = ?";
    assert_eq!(cics.sql(text, &[Host::char(&commarea[..2])], &mut []), 0);
    match commarea[2] {
        b'A' => return finished(Err(cics.abend(b"9999").into())),
        b'S' => cics.syncpoint(false),
        b'R' => cics.syncpoint(true),
        _ => {}
    }
    assert_eq!(cics.dsntiac(*b"\0\x48DS"), 8);
    cics.return_(None, b"");
    Ok(())
}

#[test]
fn a_task_is_a_unit_of_work_on_the_tables() {
    let starts = |last: &[u8]| {
        let mut text = "table D.T T.IMG\ncolumn K CHAR 2 key\n".to_string();
        for commarea in [b"AAx", b"BBR", last] {
            let hex: String = commarea.iter().map(|b| format!("{b:02X}")).collect();
            text += &format!("start ONE ENTER {hex}\n");
        }
        let find = |_: &str| Some(deletes as Program);
        let cics = run(session(&text), &find);
        let tables = cics.datasets();
        let left = tables.iter().find(|(name, _)| name == "T").unwrap();
        (String::from_utf8(left.1.clone()).unwrap(), cics.log)
    };
    // The image is AA01BB02CC03DD04, two bytes a row.
    let (left, log) = starts(b"CCS");
    assert_eq!(left, "01020304BBDD");
    assert_eq!(log[1], "SQL DELETE FROM D.T WHERE K = \"AA\" sqlcode=0");
    assert_eq!(log[2], "CALL DSNTIAC lrecl=4736083 code=8");
    assert_eq!(starts(b"CCA").0, "01020304BBCCDD");
}
