"""The defects of COBTUPDT, the load of transaction types, told from what a run says:
the return code must tell of a record that failed, and a message be only its own."""

import re

ACCESS = rb"Error accessing: TRANSACTION_TYPE table\. SQLCODE:[- \d]{5}"
MESSAGE = re.compile(
    rb"(ERROR: TYPE NOT VALID|No records found\.|" + ACCESS + rb")(.*)"
)
FAILED = 4


def _messages(run) -> list[tuple[bytes, bytes]]:
    """Each error message, and what stands after it on its line."""

    found = (MESSAGE.fullmatch(line) for line in run.stdout.split(b"\n"))
    return [(m[1], m[2].strip()) for m in found if m]


def defect(run) -> list[str]:
    said = _messages(run)
    out = []
    if said and run.exit_code == 0:
        out.append("it returns 0, though a record failed")
    if any(rest for _, rest in said):
        out.append("a message ends with the end of another")
    return out


def _said(run) -> bytes:
    return re.sub(rb"(?m)^" + MESSAGE.pattern + rb"$", rb"\1", run.stdout)


def besides(was, now) -> list[str]:
    out = []
    if _said(was) != _said(now) or was.outputs != now.outputs:
        out.append("it says or stores something else")
    if now.exit_code != (FAILED if _messages(was) else was.exit_code):
        out.append(f"it returns {now.exit_code}")
    return out
