"""X17: online programs that use MQ.

``CALL 'MQOPEN'`` and its like go to the model in ``rust/cobol-cics/src/mq.rs``,
which the cobc build of the original and the port share. MQ's copybooks are in
``cics/CMQ*.cpy``. This module says what a session of such a program is made of:

- its **queues**: those the program names itself, and the one its trigger
  message names. A queue a session leaves out is not defined;
- its **messages**: made from the record the program moves MQGET's buffer to
  (or UNSTRINGs it into);
- its **start**: MQ's trigger monitor starts the transaction with a trigger
  message (MQTM), which the program RETRIEVEs.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field

from .copybook import Field, Layout

CALLS = ("MQOPEN", "MQCLOSE", "MQGET", "MQPUT", "MQPUT1")
REQUEST, REPLY, REPORT, DATAGRAM = 1, 2, 4, 8  # MQMT

# What a call may fail with for a reason outside the program (MQRC): the
# connection broken, a user not allowed, a queue in use, inhibited or full, a
# queue manager that ends.
FAULTS = {
    "MQOPEN": ["2009", "2035", "2042", "2161"],
    "MQGET": ["2009", "2016", "2161"],
    "MQPUT": ["2009", "2051", "2053", "2161"],
    "MQPUT1": ["2009", "2035", "2051", "2053", "2161"],
    "MQCLOSE": ["2009"],
}


@dataclass(frozen=True)
class Message:
    """A message another application put on a queue (``mq::Message``)."""

    kind: int
    msgid: bytes
    correlid: bytes
    reply_to: str
    data: bytes

    def line(self, queue: str) -> str:
        fields = (self.msgid, self.correlid, self.reply_to.encode("ascii"), self.data)
        text = " ".join(f.hex().upper() or "-" for f in fields)
        return f"message {queue} {self.kind} {text}"


def trigger(queue: str, transid: str, data: bytes = b"") -> bytes:
    """An MQTM, the trigger message, as MQ's trigger monitor passes it:
    StrucId, Version, QName, ProcessName, TriggerData, ApplType (CICS), ApplId,
    EnvData and UserData."""

    one = (1).to_bytes(4, "big")
    return (
        b"TM  "
        + one
        + queue.encode("ascii").ljust(48)
        + f"{transid}.PROCESS".encode("ascii").ljust(48)
        + data[:64].ljust(64)
        + one
        + transid.encode("ascii").ljust(256)
        + b" " * 256
    )


@dataclass
class Form:
    """What a program takes a message for: a record, or fields of records
    with a delimiter between them."""

    layouts: list[Layout]
    parts: list[tuple[int, Field]] = field(default_factory=list)
    delimiter: bytes = b""

    def message(self, areas: bytes) -> bytes:
        """The message of these records, end to end as ``layouts`` has them."""

        if not self.parts:
            return areas
        starts = [
            sum(x.length for x in self.layouts[:n]) for n in range(len(self.layouts))
        ]
        fields = [
            areas[starts[n] + x.offset : starts[n] + x.offset + x.length].rstrip()
            for n, x in self.parts
        ]
        return self.delimiter.join(fields)


def queues(tokens: list) -> list[str]:
    """The queues a program names: its literals that are names with dots."""

    named = r"[A-Z0-9_%/]+(?:\.[A-Z0-9_%/]+)+"
    found = {t.value.strip() for t in tokens if t.literal}
    return sorted(q for q in found if len(q) <= 48 and re.fullmatch(named, q))


def _buffer(tokens: list) -> str | None:
    """The item MQGET's sixth argument is."""

    for i, t in enumerate(tokens):
        if t.literal and t.value.strip() == "MQGET" and tokens[i - 1].text == "CALL":
            args = [
                w.text
                for w in tokens[i + 2 : i + 24]
                if w.text not in {",", "BY", "REFERENCE", "CONTENT", "VALUE"}
            ]
            return args[5] if len(args) > 5 else None
    return None


def form(tokens: list, records: list) -> Form | None:
    """What the program takes MQGET's buffer for: followed through MOVEs to a
    record with fields, or through an UNSTRING ... DELIMITED BY a literal."""

    buffer = _buffer(tokens)
    text = [t.text if not t.literal else "" for t in tokens]
    layouts = {r.name: r.layout for r in records if r.layout}
    queue, seen = [buffer] if buffer else [], set()
    while queue:
        name = queue.pop(0)
        if name in seen:
            continue
        seen.add(name)
        layout = layouts.get(name)
        leaves = [x for x in layout.fields() if x.kind != "group"] if layout else []
        if layout and len({x.base for x in leaves}) > 1:
            return Form([layout])
        for i, word in enumerate(text[:-1]):
            if word == "MOVE" and text[i + 1] == name and "TO" in text[i : i + 12]:
                queue.append(text[text.index("TO", i) + 1])
            if word == "UNSTRING" and text[i + 1] == name:
                into = text.index("INTO", i)
                delimiter = next((t.value for t in tokens[i:into] if t.literal), None)
                end = text.index("END-UNSTRING", into)
                if delimiter:
                    return _delimited(text[into + 1 : end], layouts, delimiter)
    return None


def _delimited(names: list[str], layouts: dict[str, Layout], delimiter: str) -> Form:
    used: list[Layout] = []
    parts = []
    for name in names:
        for layout in layouts.values():
            x = next((x for x in layout.fields() if x.name == name), None)
            if x is not None:
                if layout not in used:
                    used.append(layout)
                parts.append((used.index(layout), x))
                break
    return Form(used, parts, delimiter.encode("latin-1"))
