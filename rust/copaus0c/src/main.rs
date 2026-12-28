//! `copaus0c`: COPAUS0C in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] = &[("COPAUS0C", copaus0c::run)];
    std::process::exit(cobol_cics::main_with(programs));
}
