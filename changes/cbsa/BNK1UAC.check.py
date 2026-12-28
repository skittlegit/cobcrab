"""The commarea of BNK1UAC. Each task writes DFHCOMMAREA, which ends in a pointer, and
the task before it kept 99 bytes, without room for the pointer."""

import re

DEFECTS = ("it writes past the end of the commarea it kept",)

KEPT = r'^((?:RETURN|task \d+) .*commarea=")((?:\\x[0-9A-F]{2}|[^"\\]){99})'


def defects(session) -> dict[str, int | None]:
    for event in session["events"]:
        if event.startswith("RETURN ") and re.search(KEPT + '"', event):
            return {DEFECTS[0]: None}
    return {}


def normal(event: str) -> str:
    """Without what is past the 99 bytes."""

    return re.sub(KEPT + '[^"]*', r"\1\2", event)
