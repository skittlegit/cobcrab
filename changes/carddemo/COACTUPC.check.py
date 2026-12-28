"""What COACTUPC does with an account it could not read, with the number of the account
it saves, with the parts of a social security number, with the country, whose field it
protects, and with a date it passes on. The fields are found in the map a SEND shows."""

import re

READ = "it goes on with an account or a customer that it could not read"
KEY = "it saves to another account than the one it read"
SSN = "it does not check the end of a social security number whose start is wrong"
COUNTRY = "it refuses a country in a field that cannot be typed into"
DATE = "it passes a date to the check with two bytes of something else"
DEFECTS = (READ, KEY, SSN, COUNTRY, DATE)

STATE = 160  # ACUP-CHANGE-ACTION in the commarea, then ACUP-OLD-ACCT-ID
NEW_AT = 437  # ACUP-NEW-DETAILS
NEW = {"ACSCTRY": (779, 3), "ACTSSN2": (825, 2), "ACTSSN3": (827, 4)}  # from there
RED, PROTECTED = b"2", b"/"


def _bytes(event: str, name: str) -> bytes:
    """An area of an event, without the escapes of the log."""

    found = re.search(rf'{name}="([^"]*)"', event)
    text = re.sub(
        r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), found[1] if found else ""
    )
    return text.encode("latin-1")


def _refused(name: str, typed: bytes) -> bool:
    if name == "ACSCTRY":
        return not typed.strip(b" \0") or not typed.replace(b" ", b"").isalpha()
    return not typed.isdigit() or not int(typed)


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    fields = {
        name: int(at)
        for name, at in re.findall(
            r"^field CACTUPA (\S+) \d+ (\d+)", session["session"], re.M
        )
    }
    failed, old, color, closed, sent = 0, b"", {}, False, 0
    for n, event in enumerate(session["events"]):
        if event.startswith("task "):
            failed, old = 0, _bytes(event, "commarea")[STATE + 1 : STATE + 12]
            color = {}
        elif event.startswith("READ ") and " update " in event:
            if "dataset=ACCTDAT" in event and _bytes(event, "ridfld") != old:
                out.setdefault(KEY, n)
        elif event.startswith("READ "):
            if failed:  # the customer of an account that was not found
                out.setdefault(READ, failed)
            failed = 0 if event.endswith("resp=NORMAL") else n + 1
        elif event.startswith("RETURN "):
            area = _bytes(event, "commarea")[STATE:]
            old_data = area[12:NEW_AT].strip(b" \0")
            if failed and (area[:1] not in (b"\0", b" ", b"") or old_data):
                out.setdefault(READ, failed)
            if not color:
                continue
            wrong = {k: _refused(k, area[a : a + b]) for k, (a, b) in NEW.items()}
            if area[:1] == b"E" and closed and wrong["ACSCTRY"]:
                out.setdefault(COUNTRY, sent)
            if color["ACTSSN1"] == RED and any(
                wrong[k] and color[k] != RED for k in ("ACTSSN2", "ACTSSN3")
            ):
                out.setdefault(SSN, sent)
        elif event.startswith("CALL CEEDAYS "):
            if _bytes(event, "date")[8:] != b"  ":
                out.setdefault(DATE, n)
        elif event.startswith("SEND MAP "):
            shown = _bytes(event, "from")
            color = {k: shown[at + 1 : at + 2] for k, at in fields.items()}
            at = fields["ACSCTRY"]
            closed = (
                shown[at : at + 1] == PROTECTED and b"No change detected" not in shown
            )
            sent = n
    return out
