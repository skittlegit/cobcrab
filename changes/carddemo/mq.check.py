"""The defects of CODATE01 and COACCT01 that a pattern cannot say: a queue closed
twice, and a reply or an error message sent with the type of the request. MQ takes a
request only if it names a queue to reply to, and refuses a type it does not know."""

import re

DEFECTS = ("it closes a queue again", "it sends a reply with the type of the request")


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    twice, sent = DEFECTS
    closed: set[str] = set()
    failed = 0  # the first close that failed: what it does then is the defect
    for n, event in enumerate(session["events"]):
        if event.startswith("task "):
            closed, failed = set(), 0
        elif event.startswith("MQCLOSE"):
            handle = re.search(r"hobj=(\S+)", event)[1]
            if handle in closed:
                out.setdefault(twice, failed or n)
            closed.add(handle)
            if " compcode=0 " not in event:
                failed = failed or n + 1
        elif event.startswith("MQPUT "):
            if event.endswith(("reason=2027", "reason=2029")):
                out[sent] = n if out.get(sent) is None else out[sent]
            elif " msgtype=1 " in event:
                out.setdefault(sent, None)
    return out


def normal(event: str) -> str:
    """Without the types of the messages, as that of what it sends differs."""

    return re.sub(r" msgtype=\d+", "", event)
