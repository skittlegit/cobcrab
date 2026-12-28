"""Which type COTRTLIC deletes or updates: that of the row the list showed, which its
commarea has, or what came back from the screen in the field beside the mark."""

import re

DEFECTS = ("it acts on another type than that of the row marked",)

ROWS, ROW = 160 + 52, 52  # WS-CA-SCREEN-ROWS-OUT in the commarea


def defects(session) -> dict[str, int | None]:
    inputs: list[int] = []
    for line in session["session"].splitlines():
        if line.startswith(("start ", "input ")):
            inputs.append(0)
        elif mark := re.match(r"type TRTSEL(\d) (44|55)$", line):
            inputs[-1] = int(mark[1])
    kept, marked = "", 0
    for n, event in enumerate(session["events"]):
        if task := re.match(r'task (\d+) .*commarea="([^"]*)"', event):
            kept = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), task[2])
            at = int(task[1]) - 1
            marked = inputs[at] if at < len(inputs) else 0
        elif event.startswith(("SQL DELETE", "SQL UPDATE")) and marked:
            key = re.search(r'TR_TYPE = "([^"]*)"', event)[1]
            key = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), key)
            at = ROWS + ROW * (marked - 1)
            if key != kept[at : at + 2].ljust(2, "\0"):
                return {DEFECTS[0]: n}
    return {}
