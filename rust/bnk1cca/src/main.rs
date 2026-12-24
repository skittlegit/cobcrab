//! `bnk1cca`: BNK1CCA in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1CCA", bnk1cca::run),
        ("ABNDPROC", abndproc::run),
        ("INQACCCU", inqacccu::run),
        ("INQCUST", inqcust::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
