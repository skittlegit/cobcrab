use super::*;
use std::fs;
use std::path::Path;

const DEFINITION: &str = "\
segment ROOT 4 KEY 0 2
segment KID 5 NUM 1 3
pcb io
pcb db DBD AP
pcb db DBD GOTP
pcb gsam OUT LS OUTFIL 4
";

const DB: usize = 1;
const READER: usize = 2;

fn filled() -> Database {
    let mut db = Database::new(DEFINITION).unwrap();
    // Out of order: the database has them by key.
    db.load(b"BBr2AAr1CCr3", b"AAx002yAAx001yCCx001y").unwrap();
    db
}

fn get(db: &mut Database, call: Get, segment: &str, key: Option<&[u8]>) -> (String, String) {
    let mut into = *b"-----";
    let status = db.get(DB, call, segment, key, &mut into, true);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (text(&status), text(&into))
}

fn ok(data: &str) -> (String, String) {
    ("  ".into(), data.into())
}

fn none(status: &str) -> (String, String) {
    (status.into(), "-----".into())
}

#[test]
fn gn_and_gnp_go_through_the_database_in_hierarchic_order() {
    let mut db = filled();
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GP"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("AAr1-"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), ok("x001y"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), ok("x002y"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GE"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GE"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("BBr2-"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GE"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("CCr3-"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), none("GB"));
    // At the end the parentage is gone, and the next GN starts over.
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GP"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("AAr1-"));
}

#[test]
fn a_qualified_gnp_only_looks_forward() {
    let mut db = filled();
    assert_eq!(get(&mut db, Get::Unique, "ROOT", Some(b"AA")), ok("AAr1-"));
    let kid = |key: &'static [u8]| (Get::NextInParent, "KID", Some(key));
    let (call, name, two) = kid(b"002");
    assert_eq!(get(&mut db, call, name, two), ok("x002y"));
    assert_eq!(get(&mut db, call, name, kid(b"001").2), none("GE"));
    assert_eq!(get(&mut db, Get::Unique, "ROOT", Some(b"AA")), ok("AAr1-"));
    assert_eq!(get(&mut db, call, name, kid(b"001").2), ok("x001y"));
    assert_eq!(get(&mut db, call, name, None), ok("x002y"));
}

#[test]
fn a_gu_that_finds_nothing_cancels_the_parentage() {
    let mut db = filled();
    get(&mut db, Get::Unique, "ROOT", Some(b"AA"));
    assert_eq!(get(&mut db, Get::Unique, "ROOT", Some(b"AB")), none("GE"));
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GP"));
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("BBr2-"));
}

#[test]
fn only_the_segment_just_retrieved_is_deleted_or_replaced() {
    let mut db = filled();
    assert_eq!(db.delete(DB, "ROOT", b"AAr1"), *b"DJ");
    get(&mut db, Get::Next, "ROOT", None);
    get(&mut db, Get::NextInParent, "KID", None);
    assert_eq!(db.delete(DB, "ROOT", b"AAr1"), *b"DJ");
    assert_eq!(db.delete(DB, "KID", b"x001y"), OK);
    assert_eq!(db.delete(DB, "KID", b"x001y"), *b"DJ");
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), ok("x002y"));
    assert_eq!(db.replace(DB, "KID", b"z003z"), *b"DA");
    assert_eq!(db.replace(DB, "KID", b"z002z"), OK);
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GE"));
    // The GNP that found nothing let the root go too.
    assert_eq!(db.delete(DB, "ROOT", b"AAr1"), *b"DJ");
    assert_eq!(get(&mut db, Get::Unique, "ROOT", Some(b"AA")), ok("AAr1-"));
    assert_eq!(db.replace(DB, "ROOT", b"AAn1"), OK);
    assert_eq!(db.delete(DB, "ROOT", b"AAn1"), OK);
    assert_eq!(get(&mut db, Get::NextInParent, "KID", None), none("GP"));
    let (roots, kids) = db.unload().unwrap();
    assert_eq!((&roots[..], &kids[..]), (&b"BBr2CCr3"[..], &b"CCx001y"[..]));
}

#[test]
fn a_reader_changes_nothing() {
    let mut db = filled();
    let mut into = [0; 5];
    assert_eq!(db.get(READER, Get::Next, "ROOT", None, &mut into, true), OK);
    assert_eq!(db.delete(READER, "ROOT", b"AAr1"), *b"AM");
    assert_eq!(db.insert(READER, None, "ROOT", b"DDr4"), *b"AM");
}

#[test]
fn an_insert_goes_under_the_parent_named_or_the_one_it_is_on() {
    let mut db = filled();
    assert_eq!(db.insert(DB, None, "KID", b"x009y"), *b"GD");
    assert_eq!(db.insert(DB, Some(b"XX"), "KID", b"x009y"), *b"GE");
    assert_eq!(db.insert(DB, Some(b"BB"), "KID", b"x009y"), OK);
    assert_eq!(db.insert(DB, None, "KID", b"x008y"), OK);
    assert_eq!(db.insert(DB, None, "KID", b"x008z"), *b"II");
    assert_eq!(db.insert(DB, None, "ROOT", b"AAzz"), *b"II");
    assert_eq!(db.insert(DB, None, "ROOT", b"DDr4"), OK);
    let kids = db.unload().unwrap().1;
    assert_eq!(kids, b"AAx001yAAx002yBBx008yBBx009yCCx001y");
}

#[test]
fn a_checkpoint_keeps_the_changes_and_loses_the_position() {
    let mut db = filled();
    get(&mut db, Get::Next, "ROOT", None);
    db.commit();
    assert_eq!(db.delete(DB, "ROOT", b"AAr1"), *b"DJ");
    assert_eq!(get(&mut db, Get::Next, "ROOT", None), ok("AAr1-"));
    db.delete(DB, "ROOT", b"AAr1");
    db.commit();
    get(&mut db, Get::Next, "ROOT", None);
    db.delete(DB, "ROOT", b"BBr2");
    db.back_out();
    assert_eq!(db.unload().unwrap().0, b"BBr2CCr3");
}

#[test]
fn a_gu_past_a_key_goes_on_after_a_checkpoint_the_root_there_or_gone() {
    let past = |key: &[u8]| [Ssa::past("ROOT", key)];
    let mut db = filled();
    let mut area = [0; 4];
    let mut seen = Vec::new();
    let mut from = vec![0, 0];
    while db.command("GU", 2, &past(&from), &mut area) == Ok(OK) {
        seen.push(area.to_vec());
        from = area[..2].to_vec();
        if from == b"AA" {
            let gone = db.command("DLET", 2, &[Ssa::all("ROOT")], &mut area);
            assert_eq!(gone, Ok(OK));
        }
        db.command("CHKP", 0, &[], &mut []).unwrap();
    }
    assert_eq!(seen, [b"AAr1", b"BBr2", b"CCr3"]);
    assert_eq!(db.command("GU", 2, &past(b"CC"), &mut area), Ok(*b"GE"));
    // ROLB takes back what was not committed.
    db.command("GU", 2, &past(&[0, 0]), &mut area).unwrap();
    db.command("DLET", 2, &[Ssa::all("ROOT")], &mut area)
        .unwrap();
    assert_eq!(db.command("ROLB", 0, &[], &mut []), Ok(OK));
    db.command("GU", 2, &past(&[0, 0]), &mut area).unwrap();
    assert_eq!(&area, b"BBr2");
    // What it found is held, and has its dependents after it.
    db.command("GU", 2, &past(b"BB"), &mut area).unwrap();
    let kept = db.command("REPL", 2, &[Ssa::all("ROOT")], &mut area);
    assert_eq!(kept, Ok(OK));
    let mut kid = [0; 5];
    let under = db.command("GNP", 2, &[Ssa::all("KID")], &mut kid);
    assert_eq!((under, &kid), (Ok(OK), b"x001y"));
}

#[test]
fn a_dependent_without_its_root_is_no_database() {
    let mut db = Database::new(DEFINITION).unwrap();
    assert!(db.load(b"AAr1", b"BBx001y").is_err());
    assert!(db.load(b"AAr", b"").is_err());
}

#[test]
fn the_mask_has_the_last_call() {
    let mut db = filled();
    let mut mask = [b'?'; 50];
    get(&mut db, Get::Next, "ROOT", None);
    get(&mut db, Get::NextInParent, "KID", None);
    db.mask(DB, &mut mask);
    assert_eq!(&mask[..20], b"DBD     02  AP  ????");
    assert_eq!(&mask[20..36], b"KID     \0\0\0\x05\0\0\0\x02");
    assert_eq!(&mask[36..], b"AA001?????????");
    get(&mut db, Get::Next, "ROOT", None);
    get(&mut db, Get::NextInParent, "KID", None);
    db.mask(DB, &mut mask);
    assert_eq!(&mask[8..12], b"01GE");
    assert_eq!(&mask[20..32], b"ROOT    \0\0\0\x02");
    assert_eq!(&mask[36..], b"BB001?????????");
    let mut short = [0; 12];
    db.mask(DB, &mut short);
    assert_eq!(&short, b"DBD     01GE");
}

#[test]
fn an_ssa_names_a_segment_and_its_key() {
    let db = filled();
    let read = |text: &[u8]| Ssa::read(text, &db);
    assert_eq!(read(b"KID      "), Ok(Ssa::all("KID")));
    assert_eq!(read(b"ROOT    (KEY     EQAA)"), Ok(Ssa::of("ROOT", b"AA")));
    assert_eq!(read(b"NONE     "), Err(*b"AC"));
    assert_eq!(read(b"ROOT    ,"), Err(*b"AJ"));
    assert_eq!(read(b"ROOT    (NUM     EQAA)"), Err(*b"AK"));
    assert_eq!(read(b"ROOT    (KEY     EQAAA"), Err(*b"AJ"));
    assert_eq!(Ssa::length(b"ROOT    (", &db), 22);
    assert_eq!(Ssa::length(b"ROOT     ", &db), 9);
}

/// A directory of its own, gone when the test is.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("cobol-ims-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }

    fn write(&self, name: &str, data: &[u8]) {
        fs::write(self.0.join(name), data).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap_or_default()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn region(kind: &str, folder: &Path) -> Ims {
    Ims::open(&format!("region {kind}\n{DEFINITION}"), &|n| folder.join(n)).unwrap()
}

/// `CBLTDLI`, and the status it leaves in the mask.
fn call(
    ims: &mut Ims,
    name: &[u8],
    pcb: usize,
    area: &mut [u8],
    ssa: Option<&[u8]>,
) -> Result<Status, i32> {
    let mut mask = [0; 50];
    ims.call(name, pcb, &mut mask, area, ssa)?;
    Ok([mask[10], mask[11]])
}

#[test]
fn a_batch_program_ends_with_its_changes_in_the_data_sets() {
    let folder = Folder::new("end");
    folder.write("ROOT", b"AAr1");
    folder.write("KID", b"");
    let mut ims = region("bmp", &folder.0);
    let mut area = *b"BBr2--";
    let root = Some(&b"ROOT     "[..]);
    assert_eq!(call(&mut ims, b"ISRT", 2, &mut area, root), Ok(OK));
    let key = Some(&b"ROOT    (KEY     EQAA)"[..]);
    assert_eq!(call(&mut ims, b"GU  ", 2, &mut area, key), Ok(OK));
    assert_eq!(&area, b"AAr1--");
    assert_eq!(call(&mut ims, b"ISRT", 4, &mut area, None), Ok(OK));
    drop(ims);
    assert_eq!(folder.read("ROOT"), b"AAr1BBr2");
    assert_eq!(folder.read("OUTFIL"), b"AAr1");
}

#[test]
fn an_abend_backs_out_to_the_checkpoint_but_not_gsam() {
    let folder = Folder::new("abend");
    folder.write("ROOT", b"AAr1BBr2");
    folder.write("KID", b"AAx001y");
    let mut ims = region("bmp", &folder.0);
    let mut area = [0; 5];
    assert_eq!(ims.command("GN", 2, &[Ssa::all("ROOT")], &mut area), Ok(OK));
    assert_eq!(ims.command("GNP", 2, &[Ssa::all("KID")], &mut area), Ok(OK));
    assert_eq!(
        ims.command("DLET", 2, &[Ssa::all("KID")], &mut area),
        Ok(OK)
    );
    assert_eq!(ims.command("CHKP", 0, &[], &mut []), Ok(OK));
    assert_eq!(ims.command("GN", 2, &[Ssa::all("ROOT")], &mut area), Ok(OK));
    assert_eq!(
        ims.command("DLET", 2, &[Ssa::all("ROOT")], &mut area),
        Ok(OK)
    );
    call(&mut ims, b"ISRT", 4, &mut area, None).unwrap();
    // The delete has no segment: DJ, which a command does not return.
    assert_eq!(
        ims.command("DLET", 2, &[Ssa::all("ROOT")], &mut area),
        Err(1041)
    );
    drop(ims);
    assert_eq!(folder.read("ROOT"), b"AAr1BBr2");
    assert_eq!(folder.read("KID"), b"");
    assert_eq!(folder.read("OUTFIL"), b"AAr1");
}

#[test]
fn a_database_that_is_not_there() {
    let folder = Folder::new("none");
    let mut area = [0; 5];
    let ssa = Some(&b"ROOT     "[..]);
    let mut ims = region("dli", &folder.0);
    assert_eq!(call(&mut ims, b"GN", 2, &mut area, ssa), Ok(*b"AI"));
    drop(ims);
    let mut ims = region("bmp", &folder.0);
    assert_eq!(call(&mut ims, b"GN", 2, &mut area, ssa), Err(3303));
    let mut ims = region("bmp", &folder.0);
    assert_eq!(
        ims.command("GN", 2, &[Ssa::all("ROOT")], &mut area),
        Err(3303)
    );
    assert!(!folder.0.join("ROOT").exists());
}

#[test]
fn a_run_can_make_a_call_fail() {
    let folder = Folder::new("fault");
    folder.write("ROOT", b"AAr1BBr2");
    folder.write("KID", b"");
    folder.write("DLIFAULT", b"GN 2 AO\nCHKP 1 FH\nGNP 1 AO\n");
    let mut ims = region("dli", &folder.0);
    let mut area = [0; 5];
    let ssa = Some(&b"ROOT     "[..]);
    assert_eq!(call(&mut ims, b"GN", 2, &mut area, ssa), Ok(OK));
    assert_eq!(call(&mut ims, b"GN", 2, &mut area, ssa), Ok(*b"AO"));
    assert_eq!(call(&mut ims, b"GN", 2, &mut area, ssa), Ok(OK));
    assert_eq!(&area[..2], b"BB");
    assert_eq!(ims.command("CHKP", 0, &[], &mut []), Ok(*b"FH"));
    assert_eq!(
        ims.command("GNP", 2, &[Ssa::all("KID")], &mut area),
        Err(1041)
    );
}

#[test]
fn a_command_inserts_a_path_and_replaces() {
    let mut db = filled();
    let path = [Ssa::of("ROOT", b"BB"), Ssa::all("KID")];
    assert_eq!(db.command("ISRT", 2, &path, &mut b"x007y".to_vec()), Ok(OK));
    let root = [Ssa::of("ROOT", b"BB")];
    let mut area = [0; 5];
    assert_eq!(db.command("GU", 2, &root, &mut area), Ok(OK));
    area[2] = b'!';
    let any = [Ssa::all("ROOT")];
    assert_eq!(db.command("REPL", 2, &any, &mut area), Ok(OK));
    assert_eq!(db.command("DLET", 2, &any, &mut area), Ok(OK));
    // The PCB is on nothing: GP, which a command does not return.
    let kids = [Ssa::all("KID")];
    assert_eq!(db.command("GNP", 2, &kids, &mut area), Err(*b"GP"));
}
