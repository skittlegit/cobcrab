"""The time in the abend records of CBSA's programs: ABNDINFO-REC has it twice, as
ASKTIME gives it and as text, and the text has the minutes again for the seconds."""

import re

DEFECTS = ("its abend record has the minutes where the seconds belong",)

CLOCK = r"(\d\d/\d\d/\d{4}\d\d:\d\d:)\d\d"  # ABND-DATE, ABND-TIME


def _bytes(text: str) -> bytes:
    """An area of an event, without the escapes of the log."""

    text = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), text)
    return text.encode("latin-1")


def defects(session) -> dict[str, int | None]:
    program = b""
    for event in session["events"]:
        if task := re.match(r"task \d+ \S+ (\S+)", event):
            program = program or task[1].encode()
        found = re.match(r'LINK program=ABNDPROC commarea="([^"]*)"', event)
        if not found:
            continue
        record = _bytes(found[1])
        # The programs it LINKs to, and the tasks it starts, write records too.
        if record[46:54].rstrip() != program:
            continue
        asked = int(record[:8].hex()[:-1]) // 1000 % 60
        if int(record[40:42]) != asked:
            return {DEFECTS[0]: None}
    return {}


def normal(event: str) -> str:
    """Without the seconds."""

    return re.sub(CLOCK, r"\1--", event)


def normal_file(name: str, data: str) -> str:
    return re.sub(CLOCK, r"\1--", data) if name == "ABNDFILE" else data
