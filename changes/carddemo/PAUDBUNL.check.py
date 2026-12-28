"""The defect of PAUDBUNL: an account whose number is not numeric is not in its
files. What it writes must be the database from its start, and all of it if it
ended well."""

FEEDBACK = 14  # the bytes of the key feedback, an account's number and a key


def _shown(run) -> list[bytes]:
    """The lines with the key feedback, which may have a newline in it."""

    return [
        run.stdout.split(label, 1)[1].split(b"\nIMSUNLOD ABENDING")[0]
        for label in (b"KEY FEEDBACK AREA    :", b"KFB AREA IN CHILD:")
        if label in run.stdout
    ]


def defect(run) -> list[str]:
    out = []
    for file, segment in (("OUTFIL1", "PAUTSUM0"), ("OUTFIL2", "PAUTDTL1")):
        wrote, had = run.outputs.get(file), run.files.get(segment)
        if wrote is None or had is None:
            continue
        if not had.startswith(wrote) or (run.exit_code == 0 and wrote != had):
            out.append(f"{file} is not the database's {segment}")
    if any(len(shown) > FEEDBACK for shown in _shown(run)):
        out.append("it shows storage that is not the PCB's")
    return out


def besides(was, now) -> list[str]:
    """It says what it said, but for an account more and the key feedback."""

    def kinds(run) -> list[bytes]:
        text = run.stdout
        for shown in _shown(run):
            text = text.replace(shown, shown[:FEEDBACK], 1)
        return [x for x in text.split(b"\n") if not x.startswith(b"CHILD SEG FLAG")]

    if was.exit_code == now.exit_code and kinds(was) != kinds(now):
        return ["it says something else"]
    return []
