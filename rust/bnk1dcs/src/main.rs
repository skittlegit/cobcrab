//! `bnk1dcs`: BNK1DCS in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1DCS", bnk1dcs::run),
        ("ABNDPROC", abndproc::run),
        ("INQCUST", inqcust::run),
        ("DELCUS", delcus::run),
        ("UPDCUST", updcust::run),
        ("DELACC", delacc::run),
        ("INQACCCU", inqacccu::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
