"""What XFRFUN makes of an error of Db2 on the TO account. The log has no reason code,
and what the program calls the error is in its messages alone: `db2 locked` in a session
or a `db2 fault` of `-911 timeout` gives the reason of a timeout, a fault of plain -911
that of a deadlock."""

import re

SILENT = "it does not say that a timeout was one"
WRONG = "it calls a deadlock a timeout"
ON = "it goes on to update an account that it could not read"
CODE = "its abend record has another abend's code, or not the SQLCODE"
DEFECTS = (SILENT, WRONG, ON, CODE)


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    said = "TIMEOUT DETECTED!" in session["stdout"]
    kinds = {
        kind == "locked" or kind.endswith("timeout")
        for kind in re.findall(
            r"^db2 (locked|fault \d+ -911(?: timeout)?)", session["session"], re.M
        )
    }
    failed = read = 0  # the SQL statement that failed, and whether it was a SELECT
    for n, event in enumerate(session["events"]):
        if event.startswith("task "):
            failed = 0
        elif event.startswith("SQL "):
            if read and event.startswith("SQL UPDATE"):
                out.setdefault(ON, n)
            code = event.rpartition("sqlcode=")[2]
            failed = n + 1 if code.startswith("-") else 0
            read = failed and event.startswith("SQL SELECT")
            last = code
        elif event.startswith("LINK program=ABNDPROC") and failed:
            abend = re.search(r":\d\d(RUF[23]|WPCD)XFRFUN", event)
            if not abend:
                continue
            wrong = abend[1] == "RUF2" and not read
            if wrong or f"-{int(last[1:]):08d}" not in event.partition("resp=")[0]:
                out.setdefault(CODE, failed)
            if last == "-911" and kinds == {True} and not said:
                out.setdefault(SILENT, failed)
            if last == "-911" and kinds == {False} and said:
                out.setdefault(WRONG, failed)
    return out
