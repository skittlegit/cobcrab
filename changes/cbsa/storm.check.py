"""CHECK-FOR-STORM-DRAIN-DB2 of four of CBSA's programs: it is there to say that Db2 is
gone, SQLCODE -923. What it says is a DISPLAY, in no event. INQACC writes its abend
record first for an OPEN or a CLOSE, and an abend of ABNDPROC ends the task there."""

DEFECTS = ("it does not say that the connection to Db2 is lost",)


def defects(session) -> dict[str, int | None]:
    lost: list[int] = []
    inqacc = " INQACC " in session["events"][0]
    for n, event in enumerate(session["events"]):
        if event.startswith("SQL "):
            cursor = event.startswith(("SQL OPEN", "SQL CLOSE"))
            if event.endswith("sqlcode=-923"):
                lost.append(n)
        elif lost and event.startswith("ABNDPROC abended") and inqacc and cursor:
            lost.pop()
    if lost and "Check-For-Storm-Drain-DB2: Storm Drain" not in session["stdout"]:
        return {DEFECTS[0]: lost[0] + 1}
    return {}
