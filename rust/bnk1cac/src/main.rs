//! `bnk1cac`: BNK1CAC in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1CAC", bnk1cac::run),
        ("ABNDPROC", abndproc::run),
        ("CREACC", creacc::run),
        ("INQCUST", inqcust::run),
        ("INQACCCU", inqacccu::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
