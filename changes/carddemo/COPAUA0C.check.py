"""The defects of COPAUA0C that a pattern cannot say: what it held for one request and
uses for the next, against what the request, the account and its summary say."""

import re

REQUESTS = 500  # WS-REQSTS-PROCESS-LIMIT
REPLY = 63

UNKNOWN = "it approves a card it does not know"
GROWS = "a reply has the ones before it in front"
LONG = "a reply is a byte longer than what it says"
STALE = "it takes what a request leaves out from the one before it"
DECLINED = "a decline adds another amount than its own to the total declined"
LIMITS = "a summary gets the limits of another account"
TEXTS = "a new summary keeps the texts of another"
NAMED = "an error names another card, or takes MQ for CICS"
TWIN = "it gives up on a second authorization in the same millisecond"
MANY = f"it takes more than {REQUESTS} requests"
DEFECTS = (UNKNOWN, GROWS, LONG, STALE, DECLINED, LIMITS, TEXTS, NAMED, TWIN, MANY)

# The texts of a request: which field, and where PENDING-AUTH-DETAILS has it.
TEXT = {0: (8, 6), 1: (14, 6), 2: (20, 16), 3: (36, 4), 4: (40, 4), 5: (44, 6)}
TEXT |= {6: (50, 6), 9: (88, 4), 10: (92, 3), 12: (97, 15), 13: (112, 22)}
TEXT |= {14: (134, 13), 15: (147, 2), 16: (149, 9), 17: (158, 15)}
# Its numbers, and what they are where the request does not have them.
NUMBER = {7: (68, b"0" * 6), 8: (74, bytes(6) + b"\x0c"), 11: (95, b"0" * 2)}
LIMIT, STATUS, TOTAL = slice(26, 38), slice(15, 26), slice(60, 66)


def _bytes(event: str, name: str) -> bytes:
    """An area of an event, without the escapes of the log."""

    text = re.search(rf' {name}="([^"]*)"', event)[1]
    text = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), text)
    return text.encode("latin-1")


def _escaped(area: bytes) -> str:
    plain = (
        chr(b) if 32 <= b < 127 and b not in b'"\\' else f"\\x{b:02X}" for b in area
    )
    return "".join(plain)


def _cents(item: bytes) -> int | None:
    digits, sign = item.hex()[:-1], item[-1] & 15
    if not digits.isdigit() or sign < 10:
        return None
    return -int(digits) if sign == 13 else int(digits)


def _same(fields: list[bytes], details: bytes) -> bool:
    """Whether an authorization has the request's texts, and no number of its own."""

    for n, (at, size) in TEXT.items():
        said = fields[n] if n < len(fields) else b""
        if details[at : at + size] != said[:size].ljust(size):
            return False
    return all(
        n < len(fields) or details[at : at + len(none)] == none
        for n, (at, none) in NUMBER.items()
    )


def defects(session) -> dict[str, int | None]:
    out: dict[str, int | None] = {}
    rows = session["images"].get("PAUTSUM0", "").encode("latin-1")
    kept = {rows[n : n + 6]: rows[n : n + 100] for n in range(0, len(rows), 100)}
    live, fields, count = dict(kept), [], 0
    unknown = missing = found = read = False
    account, twin = b"", 0

    for n, event in enumerate(session["events"]):
        if twin and n == twin and not event.startswith("DLI.ISRT PAUTSUM0 key="):
            out.setdefault(TWIN, n)
        if event.startswith("task "):
            live, count = dict(kept), 0
        elif event == "SYNCPOINT" or event.startswith("RETURN"):
            kept = dict(live)
        elif event.startswith("MQGET ") and " compcode=0 " in event:
            fields = _bytes(event, "data").split(b",")
            fields = fields if fields[-1] else fields[:-1]
            if " msgtype=2 " in event and len(_bytes(event, "data")) % REPLY == 1:
                out[LONG] = n if out.get(LONG) is None else out[LONG]
            unknown = missing = found = False
            count += 1
            if count > REQUESTS:
                out.setdefault(MANY, n)
        elif event.startswith("READ dataset=CCXREF "):
            card = fields[2][:16] if len(fields) > 2 else b""
            if _bytes(event, "ridfld").rstrip() != card.rstrip():
                out.setdefault(STALE, n)
            unknown = event.endswith("resp=NOTFND")
        elif event.startswith("READ dataset=ACCTDAT "):
            missing = event.endswith("resp=NOTFND")
        elif event.startswith("DLI.GU PAUTSUM0 "):
            found = event.endswith(("status=ok", "status=FW"))
            read = event.endswith(("status=ok", "status=GE"))
            account = _bytes(event, "key")
        elif event.startswith("MQPUT1 ") and " data=" in event:
            reply = _bytes(event, "data")
            if len(reply) % REPLY:
                out.setdefault(LONG, None)
            if len(reply) > REPLY + 1:
                out[GROWS] = out.get(GROWS)
                if len(reply) % REPLY != 1 and out[GROWS] is None:
                    out[GROWS] = n
                    continue
            reply = reply[len(reply) // REPLY * REPLY - REPLY :]
            texts = [(fields + [b""] * 18)[i] for i in (2, 17, 1)]
            sizes = 16, 15, 6
            said = b"".join(
                x[:k].ljust(k) + b"," for x, k in zip(texts, sizes, strict=True)
            )
            if reply[: len(said)] != said:
                out.setdefault(STALE, n)
            if unknown and reply[len(said) :].startswith(b"00,"):
                out.setdefault(UNKNOWN, n)
        elif event.startswith("DLI.ISRT PAUTSUM0 key="):
            details = _bytes(event, "from")
            if not _same(fields, details):
                out.setdefault(STALE, n)
            twin = n + 1 if event.endswith("status=II") else 0
        elif event.startswith(("DLI.REPL PAUTSUM0 ", "DLI.ISRT PAUTSUM0 ")):
            now = _bytes(event, "from")
            was = live.get(account, b"") if found else b""
            if event.endswith(("status=ok", "status=FW")):
                live[account] = now
            if not read:  # the model gave it no summary, whatever it says
                continue
            if missing and now[LIMIT] != (was[LIMIT] or (bytes(5) + b"\x0c") * 2):
                out.setdefault(LIMITS, n)
            if now[STATUS] != (was[STATUS] or b" " * 11):
                out.setdefault(TEXTS, None)
            _total(out, was, now, fields)
        elif event.startswith("WRITEQ TD "):
            _named(out, n, _bytes(event, "from"), fields)
    return out


def _total(out: dict, was: bytes, now: bytes, fields: list[bytes]) -> None:
    """The total declined, where it and the amount are numbers."""

    before, after = (_cents(x[TOTAL]) if x else 0 for x in (was, now))
    amount = fields[8].strip() if len(fields) > 8 else b"0"
    told = re.fullmatch(rb"(\d{1,9})(?:\.(\d\d?))?", amount)
    if before is None or after is None or told is None:
        return
    cents = int(told[1]) * 100 + int((told[2] or b"").ljust(2, b"0"))
    declined = now[52:54] != (was[52:54] or bytes(2))
    if after != (before + cents * declined) % 10**11:
        out.setdefault(DECLINED, None)


def _named(out: dict, n: int, error: bytes, fields: list[bytes]) -> None:
    place, key = error[28:32], error[-20:].rstrip()
    card = fields[2][:16].rstrip() if len(fields) > 2 else b""
    if place == b"M003":
        wrong = key != b"" or error[33:34] != b"M"
    else:
        wrong = place in (b"I002", b"I003", b"I004", b"M004") and key != card
    if wrong:
        out.setdefault(NAMED, n)


def _plain(summary: bytes) -> bytes:
    area = bytearray(summary)
    area[STATUS], area[TOTAL] = b" " * 11, bytes(6)
    return bytes(area)


def normal_file(name: str, data: str) -> str:
    """The database without what ``normal`` takes out of a summary."""

    if name != "PAUTSUM0":
        return data
    rows = data.encode("latin-1")
    plain = (_plain(rows[n : n + 100]) for n in range(0, len(rows), 100))
    return b"".join(plain).decode("latin-1")


def normal(event: str) -> str:
    """A reply without the ones before it and the byte too many, and a summary
    without its texts and total declined, which ``defects`` looks at itself."""

    if event.startswith(("MQPUT1 ", "left on ")) and " data=" in event:
        reply = _bytes(event, "data")
        if len(reply) in (REPLY + 1, 2 * REPLY + 1, 3 * REPLY + 1):
            said = _escaped(reply[-REPLY - 1 : -1])
            event = re.sub(r' data="[^"]*"', lambda _: f' data="{said}"', event)
            event = re.sub(r" length=\d+", f" length={REPLY}", event)
    elif event.startswith(("DLI.REPL PAUTSUM0 from=", "DLI.ISRT PAUTSUM0 from=")):
        area = _plain(_bytes(event, "from"))
        event = re.sub(r' from="[^"]*"', lambda _: f' from="{_escaped(area)}"', event)
    return event
