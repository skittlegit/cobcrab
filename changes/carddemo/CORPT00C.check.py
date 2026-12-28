"""What CORPT00C makes of a date that is typed with letters: the screen it sends back
shows what it has made of each field."""

import re

DEFECTS = ("it takes for a number what is none",)

DATE = ("SDTMM", "SDTDD", "SDTYYYY", "EDTMM", "EDTDD", "EDTYYYY")
NUMBER = r" *[+-]? *\$? *(\d[\d,]*)?(\.\d*)? *([+-]|CR|DB)? *"  # as NUMVAL-C has it


def _number(text: str) -> bool:
    return bool(re.search(r"\d", text) and re.fullmatch(NUMBER, text, re.I))


def _kept(text: str, _: int, length: int, right: bool) -> str:
    """What the program receives: a blank typed in a field that is filled with
    zeros is no blank any more."""

    text = text[:length]
    if not text:
        return text
    return text.rjust(length, "0") if right else text.ljust(length)


def _inputs(session: str) -> list[dict[str, str]]:
    """What was typed for each task."""

    out: list[dict[str, str]] = []
    for line in session.splitlines():
        if line.startswith(("start ", "input ")):
            out.append({})
        elif line.startswith("type "):
            _, name, *shown = line.split()
            out[-1][name] = bytes.fromhex("".join(shown)).decode("latin-1")
    return out


def defects(session) -> dict[str, int | None]:
    fields = {
        name: (int(item), int(length), bool(right))
        for name, item, length, right in re.findall(
            r"^field CORPT0A (\S+) \d+ \d+ (\d+) (\d+)( right0)?",
            session["session"],
            re.M,
        )
    }
    inputs = _inputs(session["session"])
    typed: dict[str, str] = {}
    received = 0
    for n, event in enumerate(session["events"]):
        if task := re.match(r"task (\d+) ", event):
            typed = inputs[int(task[1]) - 1] if int(task[1]) <= len(inputs) else {}
            received = 0
        elif event.startswith("RECEIVE MAP "):
            received = n + 1 if event.endswith("resp=NORMAL") else 0
        elif event.startswith("SEND MAP ") and received:
            kept = {name: _kept(typed.get(name, ""), *fields[name]) for name in fields}
            text = {
                name: value.strip(" ") and value.strip("\0")
                for name, value in kept.items()
            }
            if text["MONTHLY"] or text["YEARLY"] or not text["CUSTOM"]:
                continue
            if not all(text[name] for name in DATE):
                continue
            shown = re.search(r'from="([^"]*)"', event)[1]
            shown = re.sub(r"\\x([0-9A-F]{2})", lambda x: chr(int(x[1], 16)), shown)
            for name in DATE:
                item, length, _ = fields[name]
                if (
                    not _number(kept[name])
                    and shown[item : item + length] != kept[name]
                ):
                    return {DEFECTS[0]: received}
    return {}
