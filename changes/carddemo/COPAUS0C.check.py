"""The defects of COPAUS0C that a pattern cannot say: where the list is, by what the
commarea says and the calls to the database."""

import re

BACK = "PF7 goes back one page and then stays there"
TABLE = "page 21 and later write over what follows the table of pages"
CALLS = "it reads the database without a PSB or a summary, and abends"
CARDLESS = "it looks up an account without a card, and says something else is missing"
CARDS = "an account with two cards is a system error"
NEXT = "it says that there is another page, or keeps the place of another list"
TAIL = "a message ends with the end of another"
ENTRY = "a list that is asked for with PF7 is empty"
HIDDEN = "after an error it says that the list has no more pages"
DEFECTS = (BACK, TABLE, CALLS, CARDLESS, CARDS, NEXT, TAIL, ENTRY, HIDDEN)

ACCEPTED = ("ok", "FW")
PAGES = 20
NUM, FLAG, LAST = slice(337, 339), slice(339, 340), slice(329, 337)
PAGE_20 = slice(321, 329)
TOP = slice(340, 348)  # the key of the first line
MESSAGE = slice(986, 1064)  # ERRMSGO


def _bytes(event: str, name: str) -> bytes:
    """An area of an event, without the escapes of the log."""

    found = re.search(rf' {name}="([^"]*)"', event)
    text = found[1] if found else ""
    text = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), text)
    return text.encode("latin-1")


def _page(commarea: bytes) -> int:
    return int.from_bytes(commarea[NUM], "big", signed=True)


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    psb = root = gathers = failed = cardless = False
    key, before, last, rows, came = "", "", "", 0, b""
    tops: list[bytes] = []  # of the pages before this one, and of it
    for n, event in enumerate(session["events"]):
        status = event.rpartition("=")[2]
        if event.startswith("task ") and " COPAUS0C" in event:
            key = (re.search(r" aid=(\S+)", event) or ["", ""])[1]
            came = _bytes(event, "commarea")
            gathers = bool(came) and (key == "ENTER" or came[33] & 15 != 1)
            psb = root = failed = cardless = False
            last, rows = "", 0
        elif event.startswith("SYNCPOINT") or event.startswith("DLI.TERM"):
            psb = root = False
        elif event.startswith("DLI.SCHD"):
            psb, failed = status in ACCEPTED, failed or status not in (*ACCEPTED, "TC")
        elif event.startswith(("DLI.GU ", "DLI.GNP ")):
            if not psb or (event.startswith("DLI.GNP ") and not root):
                out.setdefault(CALLS, n)
            failed = failed or status not in (*ACCEPTED, "GE", "GB")
            if event.startswith("DLI.GU "):
                root = status in ACCEPTED
            elif key == "PF7" and gathers and " key=" in event:
                out.setdefault(ENTRY, n)
                last = status
            elif key == "PF7" and not gathers and not last and _page(came) > PAGES + 1:
                if _bytes(event, "key") != came[PAGE_20]:
                    out.setdefault(TABLE, n)
                last = status
            else:
                last = status
                rows += status in ACCEPTED
        elif event.startswith("READ dataset=CXACAIX "):
            cardless = status not in ("NORMAL", "DUPKEY")
        elif event.startswith("READ dataset=ACCTDAT ") and cardless:
            out.setdefault(CARDLESS, n)
        elif event.startswith("SEND MAP "):
            if before.startswith("READ dataset=CXACAIX ") and before.endswith("DUPKEY"):
                out.setdefault(CARDS, n)
            message = _bytes(event, "from")[MESSAGE]
            if re.search(rb"(Reas:\d{9}|Code:..) *[^ ]", message):
                out.setdefault(TAIL, n)
            if failed and message.startswith(b"You are already at the "):
                out.setdefault(HIDDEN, n)
        elif event.startswith("RETURN transid="):
            left = _bytes(event, "commarea")
            page, was = _page(left), _page(came)
            if rows and page > PAGES and page != was:
                out.setdefault(TABLE, n)
            if key == "PF7" and not gathers and was > 1:
                # From above page 20, which only the original gets to, it is page 20.
                if page != min(was if failed else was - 1, PAGES + failed):
                    out.setdefault(BACK, n)
            if key in ("PF7", "PF8") or gathers:
                if gathers or failed or not rows:
                    tops = []
                if key == "PF7" and len(tops) > 1:
                    del tops[-1]
                    if left[TOP] != tops[-1]:
                        out.setdefault(BACK, n)
                # PF8 reads the last line again before the next page, if any.
                elif (gathers and rows and not failed) or (
                    key == "PF8" and tops and rows > 1
                ):
                    tops.append(left[TOP])
            more = left[FLAG] == b"Y"
            kept = not rows and any(left[LAST])
            if gathers and (kept or (more and last not in ACCEPTED)):
                out.setdefault(NEXT, n)
            if key in ("PF7", "PF8") and more and last in ("GE", "GB"):
                out.setdefault(NEXT, n)
        before = event
    return out


def normal(event: str) -> str:
    """With N for a flag of the next page that is not Y: only that counts."""

    def flagged(found: re.Match) -> str:
        area = re.findall(r"\\x[0-9A-F]{2}|.", found[1], re.S)
        if len(area) > FLAG.start and area[FLAG.start] != "Y":
            area[FLAG.start] = "N"
        return f' commarea="{"".join(area)}"'

    return re.sub(r' commarea="([^"]*)"', flagged, event)
