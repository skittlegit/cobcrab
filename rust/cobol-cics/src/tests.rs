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
    cics.return_(None, b"")?;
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
        cics.return_(Some(b"T001"), b"HELLO")?;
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
        b'S' => assert_eq!(cics.syncpoint(false), 0),
        b'R' => assert_eq!(cics.syncpoint(true), 0),
        _ => {}
    }
    assert_eq!(cics.dsntiac(*b"\0\x48DS", 720), 8);
    if commarea[2] == b'x' {
        assert_eq!(cics.dsntiac([0, 0, 0, 72], 720), 0);
        assert_eq!(cics.dsntiac([0, 0, 0, 72], 0), 12);
        assert_eq!(
            cics.dsntiac_text(),
            b" DSNT400I SQLCODE = 000, SUCCESSFUL EXECUTION"
        );
    }
    cics.return_(None, b"")?;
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

/// ONE LINKs to TWO on five bytes and to a program nobody has; the first of
/// them says whether ONE has an exit.
fn links(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut area = commarea.to_vec();
    if area[0] == b'H' {
        cics.handle("ABEND LABEL");
    }
    assert_eq!(cics.eib.calen(), 5);
    let resp = match cics.link(b"TWO     ", &mut area) {
        Ok(resp) => resp,
        Err(why) => {
            if !cics.take_abend_exit() {
                return Err(why);
            }
            let mut code = [0; 4];
            cics.assign("ABCODE", &mut code);
            cics.send_text(&code, true, &[]);
            cics.return_(None, b"")?;
            return Ok(());
        }
    };
    cics.send_text(&area, true, &[]);
    let (mut own, eib) = ([0; 8], cics.eib.clone());
    cics.assign("PROGRAM", &mut own);
    assert_eq!((&own, resp), (b"ONE     ", 0));
    assert_eq!(eib.calen(), 5);
    assert_eq!(cics.link(b"NOWHERE", &mut []), Ok(resp::PGMIDERR));
    cics.return_(None, b"")?;
    Ok(())
}

fn is_linked(cics: &mut Cics, commarea: &[u8]) -> Result<(), Abend> {
    let mut program = [0; 8];
    cics.assign("PROGRAM", &mut program);
    assert_eq!(&program, b"TWO     ");
    let key = *b"NN";
    assert_eq!(cics.write(b"FILE", &key, b"NN05"), 0);
    assert_eq!(cics.write(b"LOG", &key, b"NN05"), 0);
    if commarea[1] == b'A' {
        return Err(cics.abend(b"OOPS"));
    }
    if commarea[1] == b'C' {
        return Err(cics.abend_cancel(b"OOPS"));
    }
    let (mut into, mut token) = ([0; 4], [0; 4]);
    assert_eq!(cics.read_token(b"FILE", b"NN", &mut into, &mut token), 0);
    if commarea[1] == b'R' {
        assert_eq!(cics.syncpoint(true), 0);
        // The lock went with the unit of work.
        assert_eq!(cics.delete_token(b"FILE", &token), resp::INVREQ);
    } else {
        assert_eq!(cics.delete_token(b"FILE", &token), 0);
    }
    cics.returned(b"TWO", 0, &[commarea[0], b'!', b'?', b'?', b'?']);
    cics.return_(None, b"")?;
    Ok(())
}

fn linked(commarea: &str, more: &str) -> (Vec<String>, BTreeMap<String, String>) {
    let text = format!(
        "program TWO\ndataset FILE 4 0 2 FILE.IMG\ndataset LOG 4 0 2 FILE.IMG\n\
         recoverable FILE\n{more}start ONE ENTER {commarea}\n"
    );
    let find = |name: &str| match name {
        "ONE" => Some(links as Program),
        "TWO" => Some(is_linked as Program),
        _ => None,
    };
    let cics = run(session(&text), &find);
    let files = cics.datasets().into_iter();
    let files = files.map(|(name, image)| (name, String::from_utf8(image).unwrap()));
    (cics.log.clone(), files.collect())
}

const BEFORE: &str = "AA01BB02CC03DD04";
const AFTER: &str = "AA01BB02CC03DD04NN05";

#[test]
fn a_link_gives_the_commarea_back() {
    let (log, files) = linked("585A313233", "");
    let sent = "SEND TEXT flags= from=\"X!???\" resp=NORMAL";
    assert!(log.contains(&"LINK program=TWO commarea=\"XZ123\" resp=NORMAL".to_string()));
    assert!(log.contains(&"TWO returned commarea=\"X!???\"".to_string()));
    assert!(log.contains(&sent.to_string()), "{log:#?}");
    assert_eq!(
        (files["FILE"].as_str(), files["LOG"].as_str()),
        (BEFORE, AFTER)
    );
}

#[test]
fn a_rollback_takes_back_only_recoverable_files() {
    let (_, files) = linked("5852313233", "");
    assert_eq!(
        (files["FILE"].as_str(), files["LOG"].as_str()),
        (BEFORE, AFTER)
    );
}

#[test]
fn an_abend_goes_up_to_the_nearest_exit() {
    let (log, files) = linked("4841313233", "");
    assert!(log.contains(&"abend exit: ABEND OOPS".to_string()));
    let sent = "SEND TEXT flags= from=\"OOPS\" resp=NORMAL";
    assert!(log.contains(&sent.to_string()), "{log:#?}");
    // The exit went on to RETURN: the unit of work was committed.
    assert_eq!(files["FILE"], AFTER);
    // With no exit, or an ABEND CANCEL, the task ends and is backed out.
    for commarea in ["5841313233", "4843313233"] {
        let (log, files) = linked(commarea, "");
        assert_eq!(log.last().unwrap(), "task 1 abended: ABEND OOPS");
        assert_eq!(
            (files["FILE"].as_str(), files["LOG"].as_str()),
            (BEFORE, AFTER)
        );
    }
}

#[test]
fn a_session_makes_the_nth_command_fail() {
    let mut cics = Cics::new(session(
        "dataset FILE 4 0 2 FILE.IMG\nfault READ 2 SYSIDERR\nfault LINK 1 PGMIDERR\n",
    ));
    let mut into = [0; 4];
    let mut read = || cics.read(b"FILE", b"AA", &mut into, false);
    assert_eq!((read(), read(), read()), (0, resp::SYSIDERR, 0));
    assert_eq!(cics.link(b"ONE", &mut []), Ok(resp::PGMIDERR));
    assert!(Session::parse("fault READ 1 MAPFAIL", &|_| Ok(vec![])).is_err());
}

#[test]
fn a_seed_starts_the_random_numbers_again() {
    let mut cics = Cics::new(session(""));
    let first = [cics.random(Some(7)), cics.random(None), cics.random(None)];
    assert_eq!(
        first,
        [cics.random(Some(7)), cics.random(None), cics.random(None)]
    );
    assert_ne!(first[0], first[1]);
    let many: Vec<i64> = (0..10_000).map(|_| cics.random(None)).collect();
    assert!(many.iter().all(|n| (0..1_000_000_000).contains(n)));
    let mean = many.iter().sum::<i64>() / 10_000;
    assert!((490_000_000..510_000_000).contains(&mean), "{mean}");
}

/// Runs TWO four times as child tasks, with a container, then fetches them.
fn has_children(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    const CHANNEL: &[u8] = b"CHAN            ";
    let mut reply = [b'?'; 6];
    let mut length = 6;
    let mut token = [0; 16];
    assert_eq!(cics.fetch_any(true).0, resp::INVREQ);
    cics.put_container(b"IN", CHANNEL, b"ABCD");
    for _ in 0..4 {
        assert_eq!(cics.run_transid(b"T002", CHANNEL, &mut token), resp::NORMAL);
    }
    assert_eq!(
        cics.run_transid(b"T009", CHANNEL, &mut token),
        resp::TRANSIDERR
    );
    let mut ended = Vec::new();
    loop {
        let (code, fetched) = cics.fetch_any(true);
        let Some(child) = fetched else {
            assert_eq!(code, resp::NOTFINISHED, "one is late");
            break;
        };
        ended.push((child.status, child.abcode));
        if child.status == cvda::NORMAL {
            let got = cics.get_container(b"OUT", &child.channel, &mut reply, &mut length);
            // Two bytes came: what was past them stays.
            assert_eq!((got, length, &reply), (resp::NORMAL, 2, b"OK????"));
            let none = cics.get_container(b"NONE", &child.channel, &mut reply, &mut length);
            assert_eq!(none, resp::CONTAINERERR);
        }
    }
    let how = [
        (cvda::NORMAL, *b"    "),
        (cvda::SECERROR, *b"    "),
        (cvda::ABEND, *b"AICA"),
    ];
    assert_eq!(ended, how);
    let (code, last) = cics.fetch_any(false); // waits
    assert_eq!((code, last.unwrap().status), (resp::NORMAL, cvda::NORMAL));
    assert_eq!(cics.fetch_any(false).0, resp::NOTFND);
    // What a child was given it cannot change for its parent.
    assert_eq!(
        cics.get_container(b"IN", CHANNEL, &mut reply[..3], &mut length),
        resp::LENGERR
    );
    assert_eq!((&reply[..3], length), (&b"ABC"[..], 4));
    cics.return_(None, b"")?;
    Ok(())
}

fn is_a_child(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    const CHANNEL: &[u8] = b"CHAN            ";
    let (mut given, mut length) = ([0; 4], 4);
    cics.get_container(b"IN", CHANNEL, &mut given, &mut length);
    assert_eq!(&given, b"ABCD");
    cics.put_container(b"IN", CHANNEL, b"changed");
    cics.put_container(b"OUT", CHANNEL, b"OK");
    cics.return_(None, b"")?;
    Ok(())
}

#[test]
fn child_tasks_end_each_in_its_own_way() {
    let cics = run(
        session(
            "transaction T002 TWO\nchild 2 SECERROR\nchild 3 AICA\nchild 4 LATE\n\
             input T001 ENTER\n",
        ),
        &|name| match name {
            "ONE" => Some(has_children),
            "TWO" => Some(is_a_child),
            _ => None,
        },
    );
    let log = rec(&cics);
    let started = log.iter().filter(|e| e.ends_with("T002 TWO started"));
    assert_eq!(started.count(), 2, "{log:#?}");
    assert!(log.contains(&"TWO did not run: AICA".to_string()));
}

#[test]
fn deedit_keeps_the_digits_and_the_sign() {
    let mut cics = Cics::new(session(""));
    for (typed, digits) in [
        (&b" 1,234.50 "[..], &b"0000123450"[..]),
        (b"12-", b"01K"),
        (b"10-", b"01}"),
        (b"12CR", b"001K"),
        (b"-", b"-"),
        (b"  1A", b"001A"), // A is a 1 with a sign
        (b"    ", b"0000"),
    ] {
        let mut field = typed.to_vec();
        cics.deedit(&mut field);
        assert_eq!(field, digits, "{}", String::from_utf8_lossy(typed));
    }
}

/// Receives its map, and has the terminal translate no more to upper case.
fn receives(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut map = [b'?'; 14];
    let mut how = 0;
    cics.receive_map(b"M", b"M", &mut map);
    cics.send_text(&map, true, &[]);
    let term = cics.eib.trmid().to_vec();
    assert_eq!(cics.uctranst(&term, &mut how), resp::NORMAL);
    assert_eq!(cics.set_uctranst(&term, 0), resp::INVREQ);
    assert_eq!(
        cics.set_uctranst(&term, cvda::NOUCTRAN),
        resp::NORMAL,
        "from {how}"
    );
    if cics.return_resp(Some(b"T001"), b"", false) != resp::NORMAL {
        cics.send_control(&["FREEKB"]);
        cics.return_(None, b"")?;
    }
    Ok(())
}

#[test]
fn a_map_is_typed_into_as_its_fields_and_the_terminal_are() {
    let typed = "type F1 3461\ntype F2 6162\n";
    let log = rec(&run(
        session(&format!(
            "uctran\nmap M 14\nfield M F1 0 2 3 5 right0\nfield M F2 8 10 11 3\n\
             fault RETURN 2 INVREQ\ninput T001 ENTER\n{typed}input - ENTER\n{typed}"
        )),
        &|name| (name == "ONE").then_some(receives as Program),
    ));
    let sent: Vec<&String> = log.iter().filter(|e| e.starts_with("SEND")).collect();
    let map = |f1, f2| {
        let front = r"\x00\x02\x00";
        format!("SEND TEXT flags= from=\"{front}{f1}{front}{f2} \" resp=NORMAL")
    };
    assert_eq!(
        sent,
        [
            &map("0004A", "AB"),
            &map("0004a", "ab"),
            "SEND CONTROL flags=FREEKB resp=NORMAL"
        ]
    );
}

// ----------------------------------------------------------------------
// MQ (mq.rs)
// ----------------------------------------------------------------------

fn od(queue: &str) -> [u8; mq::OD_LEN] {
    let mut od = [b' '; mq::OD_LEN];
    od[..12].copy_from_slice(b"OD  \0\0\0\x01\0\0\0\x01");
    od[12..12 + queue.len()].copy_from_slice(queue.as_bytes());
    od
}

fn md(kind: u8) -> [u8; mq::MD_LEN] {
    let mut md = [0; mq::MD_LEN];
    md[..8].copy_from_slice(b"MD  \0\0\0\x01");
    md[15] = kind;
    md[100..196].fill(b' ');
    md
}

fn options<const N: usize>(id: &[u8; 4], value: i32) -> [u8; N] {
    let mut out = [0; N];
    out[..4].copy_from_slice(id);
    out[7] = 1;
    out[8..12].copy_from_slice(&value.to_be_bytes());
    out
}

fn result(comp_code: i32, reason: i32) -> mq::Result {
    mq::Result { comp_code, reason }
}

fn echoes(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let mut tm = [b'?'; 60];
    assert_eq!(cics.retrieve(&mut tm), (resp::NORMAL, 56));
    assert_eq!(&tm[54..], b"  ????"); // what is past its end stays
    assert_eq!(cics.retrieve(&mut tm).0, resp::ENDDATA);
    let (mut input, mut output) = (0, 0);
    assert_eq!(cics.mqopen(1, &od("IN.Q"), 2, &mut input), result(2, 2018));
    assert_eq!(cics.mqopen(0, &od("NO.Q"), 2, &mut input), result(2, 2085));
    assert_eq!(input, -1);
    assert_eq!(
        cics.mqopen(0, &od("IN.Q"), 2 + 16 + 8192, &mut input),
        result(0, 0)
    );
    assert_eq!(cics.mqopen(0, &od("OUT.Q"), 16, &mut output), result(0, 0));
    let mut buffer = *b"........";
    let mut length = 0;
    let mut get = |cics: &mut Cics, options_: i32, hobj: i32| {
        let mut gmo = options::<{ mq::GMO_LEN }>(b"GMO ", options_);
        let mut got = md(8);
        let r = cics.mqget(0, hobj, &mut got, &mut gmo, &mut buffer, &mut length);
        (r, got, buffer, length)
    };
    assert_eq!(get(cics, 2, output).0, result(2, 2037));
    // Longer than the buffer: it stays, whatever is asked, until truncation
    // is accepted.
    let (r, _, buffer, length) = get(cics, 2, input);
    assert_eq!((r, &buffer, length), (result(1, 2080), b"LONGMESS", 11));
    let (r, ..) = get(cics, 2 + 64, input);
    assert_eq!(r, result(1, 2079));
    // The next is shorter: what the buffer held past its end stays.
    let (r, mut request, buffer, length) = get(cics, 2, input);
    assert_eq!((r, &buffer, length), (result(0, 0), b"ABNGMESS", 2));
    assert_eq!(&request[100..107], b"OUT.Q  ");
    assert_eq!(get(cics, 1, input).0, result(2, 2033));
    let mut pmo = options::<{ mq::PMO_LEN }>(b"PMO ", 2 + 32);
    assert_eq!(
        cics.mqput(0, input, &mut request, &mut pmo, b"X"),
        result(0, 0)
    );
    // Not there for anyone before the syncpoint.
    assert_eq!(get(cics, 4, input).0, result(2, 2033));
    assert_eq!(cics.syncpoint(false), resp::NORMAL);
    let (r, got, ..) = get(cics, 2, input);
    assert_eq!((r, &got[48..72]), (result(0, 0), &request[48..72]));
    assert_eq!(cics.syncpoint(true), resp::NORMAL);
    let (r, got, ..) = get(cics, 4, input);
    assert_eq!((r, got[99]), (result(0, 0), 1)); // backed out once
    let mut pmo = options::<{ mq::PMO_LEN }>(b"PMO ", 4);
    let blank = &mut md(1); // a request that names no queue for its answer
    assert_eq!(
        cics.mqput(0, output, blank, &mut pmo, b"X"),
        result(2, 2027)
    );
    assert_eq!(
        cics.mqput1(0, &od("OUT.Q"), &mut md(2), &mut pmo, b"Y  "),
        result(0, 0)
    );
    assert_eq!(cics.mqclose(0, &mut output, 0), result(2, 2009)); // the session's fault
    assert_eq!(cics.mqclose(0, &mut output, 0), result(0, 0));
    assert_eq!(cics.mqclose(0, &mut output, 0), result(2, 2019));
    cics.return_(None, b"")?;
    Ok(())
}

#[test]
fn a_task_answers_the_messages_it_was_begun_for() {
    let tm = [&b"TM  \0\0\0\x01IN.Q"[..], &[b' '; 44]].concat();
    let hex: String = tm.iter().map(|b| format!("{b:02X}")).collect();
    let long = "4C4F4E474D455353414745";
    let cics = run(
        session(&format!(
            "queue IN.Q\nqueue OUT.Q\nmessage IN.Q 8 - - - {}\n\
             message IN.Q 1 41 42 4F55542E51 4142\nfault MQCLOSE 1 2009\nbegin T001 {hex}\n",
            &long[..22]
        )),
        &|n| (n == "ONE").then_some(echoes as Program),
    );
    let log = rec(&cics);
    assert!(
        log[0].starts_with("task 1 T001 ONE data=\"TM  \\x00"),
        "{}",
        log[0]
    );
    let left: Vec<_> = log.iter().filter(|l| l.starts_with("left on")).collect();
    assert_eq!(left.len(), 1);
    assert!(left[0].ends_with("data=\"Y\" length=3"), "{}", left[0]);
}

const SHOP: &str = "\
dli psb SHOP
dli segment BUYER 4 NO 0 2
dli segment ORDER 3 NO 0 1
dli pcb db SHOPDB AP
dli image BUYER B
dli image ORDER O
recoverable F
";

/// A session on `SHOP`'s database: buyers A1 and B2, B2 with orders 1 and 2.
fn shop(extra: &str) -> Session {
    let text = format!(
        "now 2022 07 19 01 02 03\nprogram ONE\ntransaction T001 ONE\n\
         dataset F 4 0 1 F\n{SHOP}{extra}input T001 ENTER\n"
    );
    let image = |file: &str| {
        Ok(match file {
            "B" => b"A1anB2bo".to_vec(),
            "O" => b"B21cuB22te".to_vec(),
            _ => b"1one".to_vec(),
        })
    };
    Session::parse(&text, &image).unwrap()
}

fn of(cics: &Cics, name: &str) -> String {
    let found = cics.datasets().into_iter().find(|(n, _)| n == name);
    String::from_utf8(found.unwrap().1).unwrap()
}

fn buys(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let (buyer, order) = (Ssa::of("BUYER", b"B2"), Ssa::all("ORDER"));
    let mut area = [0; 4];
    assert_eq!(cics.term(), *b"TG");
    assert_eq!(cics.schd(b"OTHER"), *b"TA");
    assert_eq!(cics.schd(b"SHOP    "), *b"  ");
    assert_eq!(cics.schd(b"SHOP"), *b"TC");
    assert_eq!(
        cics.dli("GU", 1, std::slice::from_ref(&buyer), &mut area)?,
        *b"  "
    );
    assert_eq!(&area, b"B2bo");
    assert_eq!(
        cics.dli("GNP", 1, std::slice::from_ref(&order), &mut area)?,
        *b"  "
    );
    assert_eq!(
        cics.dli(
            "REPL",
            1,
            std::slice::from_ref(&order),
            &mut b"1CU".to_vec()
        )?,
        *b"  "
    );
    assert_eq!(cics.write(b"F", b"2", b"2two"), resp::NORMAL);
    // TERM ends the unit of work, for the file too, and the PSB.
    assert_eq!(cics.term(), *b"  ");
    assert_eq!(cics.write(b"F", b"3", b"3thr"), resp::NORMAL);
    assert_eq!(cics.schd(b"SHOP"), *b"  ");
    let path = [buyer.clone(), order.clone()];
    assert_eq!(cics.dli("ISRT", 1, &path, &mut b"3mi".to_vec())?, *b"  ");
    assert_eq!(cics.syncpoint(true), resp::NORMAL);
    assert_eq!(cics.schd(b"SHOP"), *b"  "); // the rollback took the PSB
    assert_eq!(cics.dli("GU", 1, &[buyer], &mut area)?, *b"BA");
    cics.dli("GNP", 1, &[order], &mut area)?;
    unreachable!("no GU, no parentage: GP, which no program gets");
}

#[test]
fn dli_shares_the_tasks_unit_of_work() {
    let cics = run(shop("fault DLI.GU 2 BA\n"), &|_| Some(buys as Program));
    let log = rec(&cics);
    assert!(log.contains(&"DLI.GU BUYER key=\"B2\" status=ok".to_string()));
    assert!(log.contains(&"DLI.REPL ORDER from=\"1CU\" status=ok".to_string()));
    let end = &log[log.len() - 2..];
    assert_eq!(
        end,
        ["DLI.GNP ORDER status=GP", "task 1 abended: ABEND DHGP"]
    );
    assert_eq!(of(&cics, "ORDER"), "B21CUB22te");
    assert_eq!(of(&cics, "F"), "1one2two");
}

fn hurries(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    cics.dli("GU", 1, &[Ssa::of("BUYER", b"B2")], &mut [0; 4])?;
    unreachable!("no PSB");
}

#[test]
fn a_command_needs_a_psb_and_its_database() {
    let cics = run(shop(""), &|_| Some(hurries as Program));
    assert_eq!(rec(&cics).last().unwrap(), "task 1 abended: ABEND DHTH");
    fn gets(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
        cics.schd_or_abend(b"SHOP")?;
        cics.dli("GU", 1, &[Ssa::of("BUYER", b"B2")], &mut [0; 4])?;
        unreachable!("no database");
    }
    let mut without = shop("");
    without.dli.images.clear();
    let cics = run(without, &|_| Some(gets as Program));
    assert_eq!(rec(&cics).last().unwrap(), "task 1 abended: ABEND DHBA");
    let cics = run(shop("fault DLI.SCHD 1 TE\n"), &|_| Some(gets as Program));
    assert_eq!(rec(&cics).last().unwrap(), "task 1 abended: ABEND DHTE");
}

fn stamps(cics: &mut Cics, _: &[u8]) -> Result<(), Abend> {
    let (mut day, mut time, mut ms) = ([0; 6], [0; 6], [0; 4]);
    for n in 1..3_u32 {
        let _ = cics.asktime(&mut [0; 8]);
        let _ = cics.formattime_yy(("YYDDD", &mut day), Some(&mut time), Some(&mut ms));
        assert_eq!((&day, &time), (b"22200 ", b"010203"));
        assert_eq!(ms, n.to_be_bytes());
    }
    let _ = cics.formattime_yy(("YYMMDD", &mut day), None, None);
    assert_eq!(&day, b"220719");
    cics.return_(None, b"")
}

#[test]
fn milliseconds_tell_two_times_apart() {
    let cics = run(shop(""), &|_| Some(stamps as Program));
    assert_eq!(rec(&cics).last().unwrap(), "end of input");
}
