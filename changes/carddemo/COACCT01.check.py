"""The name COACCT01 gives a failed RETRIEVE, in the message it puts on the error queue,
or in what it displays if that fails too."""

DEFECTS = ("it misspells the name of the command that failed",)

WRONG = "CICS RETREIVE"


def defects(session) -> dict[str, int | None]:
    events = session["events"]
    if WRONG not in session["stdout"] and not any(WRONG in e for e in events):
        return {}
    at = next((n for n, event in enumerate(events) if WRONG in event), len(events))
    return {DEFECTS[0]: at}
