"""What COTRTUPC does with a type that someone else changed or deleted since it was
read, and what it asks for over one it has just read. The description that was read is
in the commarea; the one in the table is kept here, from the table's image on."""

import re

OVER = "it writes over what someone else has changed"
BACK = "it brings back a type that someone else has deleted"
ASKS = "it asks for a type over the details of one"
DEFECTS = (OVER, BACK, ASKS)

STATE = 160  # TTUP-CHANGE-ACTION in the commarea, then TTUP-OLD-DETAILS
ROW = 54  # TR_TYPE, and TR_DESCRIPTION with its length
AS_READ = r'\((TR_TYPE = "[^"]*") AND TR_DESCRIPTION = "[^"]*"\)'


def _plain(text: str) -> str:
    return re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), text)


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    image = session["images"].get("TRANSACTION_TYPE", "")
    table = {}
    for row in (image[at : at + ROW] for at in range(0, len(image), ROW)):
        length = ord(row[2]) * 256 + ord(row[3])
        table[row[:2]] = row[4 : 4 + length].rstrip(" ")
    before, old, asks, missing = dict(table), "", 0, 0
    for n, event in enumerate(session["events"]):
        if event.startswith("task "):
            before, asks, missing = dict(table), 0, 0
            area = re.search(r'commarea="([^"]*)"', event)
            old = _plain(area[1])[STATE + 1 : STATE + 53] if area else ""
        elif event.startswith("SQL ") and not event.startswith("SQL SELECT"):
            given = [_plain(x) for x in re.findall(r'"([^"]*)"', event)]
            code = event.rpartition("sqlcode=")[2]
            read = old[:2].strip(" \0")
            if event.startswith("SQL UPDATE"):
                new, key = given[:2]
                missing = n if code == "100" and read else 0
                if code == "0":
                    if table.get(key) != old[2:].rstrip(" "):
                        out.setdefault(OVER, n)
                    table[key] = new.rstrip(" ")
            elif event.startswith("SQL INSERT"):
                if missing:
                    out.setdefault(BACK, missing)
                if code == "0":
                    table[given[0]] = given[1].rstrip(" ")
            elif code == "0":
                table.pop(given[0], None)
            if code == "-911":
                table = dict(before)
        elif event.startswith("ABEND "):
            table = dict(before)
        elif event.startswith("SEND MAP "):
            asks = n if "Enter transaction type to be maintained" in event else 0
        elif event.startswith("RETURN ") and asks:
            area = re.search(r'commarea="([^"]*)"', event)
            if area and _plain(area[1])[STATE : STATE + 1] == "S":
                out.setdefault(ASKS, asks)
    return out


def normal(event: str) -> str:
    """Without the condition that the description is still the one that was read."""

    if event.startswith("SQL UPDATE CARDDEMO.TRANSACTION_TYPE "):
        return re.sub(AS_READ, r"\1", event)
    return event
