//! `bnk1ccs`: BNK1CCS in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[
        ("BNK1CCS", bnk1ccs::run),
        ("ABNDPROC", abndproc::run),
        ("CRECUST", crecust::run),
        ("CRDTAGY1", crdtagy1::run),
        ("CRDTAGY2", crdtagy2::run),
        ("CRDTAGY3", crdtagy3::run),
        ("CRDTAGY4", crdtagy4::run),
        ("CRDTAGY5", crdtagy5::run),
    ];
    std::process::exit(cobol_cics::main_with(programs));
}
