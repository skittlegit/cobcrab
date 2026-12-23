//! `cotrn00c`: COTRN00C in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[("COTRN00C", cotrn00c::run)];
    std::process::exit(cobol_cics::main_with(programs));
}
