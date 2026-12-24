//! `bnk1cra`: BNK1CRA in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1CRA", bnk1cra::run),
        ("ABNDPROC", abndproc::run),
        ("DBCRFUN", dbcrfun::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
