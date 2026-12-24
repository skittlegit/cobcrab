//! `crdtagy2`: CRDTAGY2 in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] =
        &[("CRDTAGY2", crdtagy2::run), ("ABNDPROC", abndproc::run)];
    std::process::exit(cobol_cics::main_with(programs));
}
