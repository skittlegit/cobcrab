"""The defects of PAUDBLOD: a run that ends with return code 0, though an
authorization it was given is not in the database, or it could not read a file; and
255 bytes of key feedback where there are 14."""

CHILD = 206  # an account's number and its authorization
FEEDBACK = 14  # the bytes of the key feedback, an account's number and a key


def _rows(data: bytes | None, length: int = CHILD) -> list[bytes]:
    data = data or b""
    return [data[i : i + length] for i in range(0, len(data) - length + 1, length)]


def _given(run) -> list[bytes]:
    """The authorizations of the file; a last one that is short is one too."""

    data = run.files.get("INFILE2") or b""
    return _rows(data.ljust(-(-len(data) // CHILD) * CHILD))


def _numeric(key: bytes) -> bool:
    text = key.hex()
    return text[:-1].isdigit() and text[-1] in "cdf"


def _shown(run) -> bytes:
    """What it shows of the key feedback."""

    said = run.stdout.partition(b"KFB AREA IN CHILD:")[2]
    return said.split(b"\nIMS LOAD ABENDING")[0]


def defect(run) -> list[str]:
    if len(_shown(run)) > FEEDBACK:
        return ["it shows storage that is not the PCB's"]
    if run.exit_code or run.outputs.get("PAUTDTL1") is None:
        return []
    if b"\nERROR READING" in run.stdout:
        return ["it goes on after a file it cannot read"]
    loaded = {row[:14] for row in _rows(run.outputs["PAUTDTL1"])}
    return [
        f"authorization {n} of the file, of account {row[:6].hex()}, is not loaded"
        for n, row in enumerate(_given(run), 1)
        if row[:14] not in loaded
    ]


def besides(was, now) -> list[str]:
    """Up to the first authorization it lost the original does the same, and
    after it no more than load those whose number is none, or stop."""

    if _shown(was) and _shown(now):
        shown = was.stdout.replace(_shown(was), _shown(was)[:FEEDBACK])
        same = (shown, was.exit_code, was.outputs)
        if same == (now.stdout, now.exit_code, now.outputs):
            return []
    if b"\nERROR READING" in now.stdout:
        said = now.stdout.partition(b"IMS LOAD ABENDING")[0]
        return [] if was.stdout.startswith(said) else ["it says something else"]
    out = []
    given = _given(now)
    odd = {row for row in given if not _numeric(row[:6])}
    first, then = (set(_rows(run.outputs.get("PAUTDTL1"))) for run in (was, now))
    if not then - first <= odd:
        out.append("it loads more than the original lost")
    lines, more = was.stdout.split(b"\n"), now.stdout.split(b"\n")
    if now.exit_code == 0:
        if not first <= then or was.outputs["PAUTSUM0"] != now.outputs["PAUTSUM0"]:
            out.append("it loads less than the original")
        rest = iter(more)
        if not all(line in rest for line in lines):
            out.append("it leaves out what the original says")
    elif now.exit_code != 16 or b"ROOT GU CALL FAIL:" not in now.stdout:
        out.append(f"it ends with {now.exit_code}")
    elif not odd:
        said = (
            more[: more.index(b"ROOT GU CALL FAIL:GE")]
            if (b"ROOT GU CALL FAIL:GE" in more)
            else []
        )
        if lines[: len(said)] != said:
            out.append("it says something else before it stops")
    return out
