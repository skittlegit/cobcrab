"""The defects of DBUNLDGS: an authorization has no account's number in its file,
and an account whose number is not numeric is in none. What it writes must be the
database from its start, and all of it if it ended well."""

FEEDBACK = {b"KEY FEEDBACK AREA    :": 14, b"KFB AREA IN CHILD:": 14}
FEEDBACK[b"KFB AREA IN GSAM:"] = 8  # a record's place in the data set


def _shown(run) -> list[tuple[bytes, int]]:
    """What it shows of the key feedback, and how long that is."""

    return [
        (run.stdout.split(label, 1)[1].split(b"\nDBUNLDGS ABENDING")[0], length)
        for label, length in FEEDBACK.items()
        if label in run.stdout
    ]


def defect(run) -> list[str]:
    out = []
    for file, segment in (("PASFILOP", "PAUTSUM0"), ("PADFILOP", "PAUTDTL1")):
        wrote, had = run.outputs.get(file), run.files.get(segment)
        if wrote is None or had is None:
            continue
        if not had.startswith(wrote) or (run.exit_code == 0 and wrote != had):
            out.append(f"{file} is not the database's {segment}")
    if any(len(shown) > length for shown, length in _shown(run)):
        out.append("it shows storage that is not the PCB's")
    return out


def besides(was, now) -> list[str]:
    """It says what it said, but for an account more and the key feedback, and
    writes the same authorizations."""

    def kinds(run) -> list[bytes]:
        text = run.stdout
        for shown, length in _shown(run):
            text = text.replace(shown, shown[:length], 1)
        return [x for x in text.split(b"\n") if not x.startswith(b"CHILD SEG FLAG")]

    out = []
    if was.exit_code == now.exit_code and kinds(was) != kinds(now):
        out.append("it says something else")
    before, after = (run.outputs.get("PADFILOP") or b"" for run in (was, now))
    rest = iter(after[i + 6 : i + 206] for i in range(0, len(after), 206))
    if now.exit_code == 0 and not all(
        before[i : i + 200] in rest for i in range(0, len(before), 200)
    ):
        out.append("an authorization is not in the file as it was")
    return out
