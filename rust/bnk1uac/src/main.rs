//! `bnk1uac`: BNK1UAC in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1UAC", bnk1uac::run),
        ("ABNDPROC", abndproc::run),
        ("INQACC", inqacc::run),
        ("UPDACC", updacc::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
