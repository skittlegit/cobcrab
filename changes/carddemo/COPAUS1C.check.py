"""The defects of COPAUS1C that a pattern cannot say: what it does and shows after a
read, a LINK or a REPL that failed."""

import re

GONE = "it reports a fraud on an authorization that it did not find"
SAID = "it shows a fraud mark that was not saved"
QUIET = "it says nothing when COPAUS2C does not run"
CALLS = "it reads the database without a PSB or an account, and abends"
EMPTY = "it shows an authorization that is not there, as a blank one"
FIRST = "PF8 goes on from an authorization that it did not find or could not read"
DEFECTS = (GONE, SAID, QUIET, CALLS, EMPTY, FIRST)

ACCEPTED = ("ok", "FW")
MARK, REASON, MESSAGE = slice(395, 397), slice(234, 238), slice(524, 602)
ACTION = 220  # WS-FRD-ACTION


def _bytes(event: str, name: str) -> bytes:
    """An area of an event, without the escapes of the log."""

    found = re.search(rf' {name}="([^"]*)"', event)
    text = found[1] if found else ""
    text = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), text)
    return text.encode("latin-1")


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    psb = root = there = saved = silent = False
    gone, lost, marked = False, False, b""
    for n, event in enumerate(session["events"]):
        status = event.rpartition("=")[2]
        if event.startswith("task ") and " COPAUS1C" in event:
            psb = root = there = saved = silent = gone = lost = False
            marked = b""
        elif event.startswith(("SYNCPOINT", "DLI.TERM")):
            psb = root = False
        elif event.startswith("DLI.SCHD"):
            psb = status in ACCEPTED
        elif event.startswith(("DLI.GU ", "DLI.GNP ")):
            if not psb or (event.startswith("DLI.GNP ") and not root):
                out.setdefault(CALLS, n)
            if event.startswith("DLI.GU "):
                root = status in ACCEPTED
            else:
                if lost:
                    out.setdefault(FIRST, n)
                there = status in ACCEPTED
            lost = status not in ACCEPTED
            gone = status in ("GE", "GB") and " key=" in event
        elif event.startswith("LINK program=COPAUS2C"):
            if not there:
                out.setdefault(GONE, n)
            action = _bytes(event, "commarea")[ACTION : ACTION + 1]
            marked, silent = action + b"-", not event.endswith("resp=NORMAL")
        elif event.startswith("DLI.REPL"):
            saved = status in ACCEPTED
        elif event.startswith("SEND MAP map=COPAU1A"):
            screen = _bytes(event, "from")
            if marked and not saved and screen[MARK] == marked:
                out.setdefault(SAID, n)
            if silent and not screen[MESSAGE].strip():
                out.setdefault(QUIET, n)
            blank = screen[MARK][:1] == b"-" and screen[REASON] == b"9999"
            told = screen[MESSAGE].startswith(b"Authorization not found")
            if gone and blank and not told:
                out.setdefault(EMPTY, n)
    return out
