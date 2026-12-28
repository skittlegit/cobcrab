//! `copaus1c`: COPAUS1C in the session in the working directory
//! (`SESSION` and the images it names), as the cobc build of the
//! original runs it; writes `EVENTS` and `<FILE>.OUT`.

fn main() {
    let programs: &[(&str, cobol_cics::Program)] =
        &[("COPAUS1C", copaus1c::run), ("COPAUS2C", copaus2c::run)];
    std::process::exit(cobol_cics::main_with(programs));
}
