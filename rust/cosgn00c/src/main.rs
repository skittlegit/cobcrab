//! `cosgn00c`: COSGN00C in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    std::process::exit(cobol_cics::main_with(&[("COSGN00C", cosgn00c::run)]));
}
