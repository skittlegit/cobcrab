//! `bnk1tfn`: BNK1TFN in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1TFN", bnk1tfn::run),
        ("ABNDPROC", abndproc::run),
        ("XFRFUN", xfrfun::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
