"""X17: what a session of a program that uses MQ is made of. The model's own
tests are in ``rust/cobol-cics``."""

from __future__ import annotations

import random
from dataclasses import replace

import pytest

from cobcrab import estate, mq, online, program, scaffold

needs_corpus = pytest.mark.skipif(
    not (scaffold.CARDDEMO / "cbl").is_dir(), reason="CardDemo missing"
)
SOURCE = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. ASKER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  WS-QUEUE      PIC X(48) VALUE 'SHOP.ASK.QUEUE'.
       01  WS-BUFFER     PIC X(20).
       01  WS-WHAT       PIC X(4).
       01  WS-COUNT      PIC X(3).
       PROCEDURE DIVISION.
           CALL 'MQGET' USING HCONN HOBJ MQMD MQGMO LEN WS-BUFFER
                DATALEN CC RC
           UNSTRING WS-BUFFER DELIMITED BY ','
                INTO WS-WHAT WS-COUNT
           END-UNSTRING
           GOBACK.
"""


def test_a_message_is_a_line_of_a_session():
    m = mq.Message(mq.REQUEST, b"AB", b"", "SHOP.REPLY", b"x1")
    line = "message SHOP.ASK 1 4142 - 53484F502E5245504C59 7831"
    assert m.line("SHOP.ASK") == line


def test_a_trigger_message_is_as_long_as_an_mqtm():
    t = mq.trigger("SHOP.ASK", "ASK1", b"data")
    assert len(t) == 4 + 4 + 48 + 48 + 64 + 4 + 256 + 128 + 128
    assert t[:4] == b"TM  " and t[8:56].rstrip() == b"SHOP.ASK"
    assert t[172:176] == b"ASK1"


def test_a_message_is_what_the_program_unstrings_it_into(tmp_path):
    path = tmp_path / "shop" / "cbl" / "ASKER.cbl"
    path.parent.mkdir(parents=True)
    path.write_text(SOURCE, "ascii", newline="\n")
    (p,) = estate.load(tmp_path / "shop").programs
    assert mq.queues(p.tokens) == ["SHOP.ASK.QUEUE"]
    records = program.load(tmp_path / "shop", "ASKER").records
    form = mq.form(p.tokens, records)
    assert form is not None and form.delimiter == b","
    assert [x.name for _, x in form.parts] == ["WS-WHAT", "WS-COUNT"]
    assert form.message(b"tea 12 ") == b"tea,12"


@needs_corpus
def test_carddemos_mq_programs_get_messages():
    scanned = estate.load(scaffold.CARDDEMO)
    for name in ("CODATE01", "COACCT01", "COPAUA0C"):
        spec = program.of(scanned, name)
        assert spec.blockers == [] and spec.online, name
        ctx = online.context(scanned, spec)
        assert ctx.messages is not None, name
        rng = random.Random(5)
        made = [online.random_session(ctx, rng, "ebcdic") for _ in range(20)]
        assert any(s.queues for s in made), name


@needs_corpus
def test_a_number_in_a_message_is_tried_as_none():
    """COACCT01's port took a key that begins with low-values for none."""

    scanned = estate.load(scaffold.CARDDEMO)
    spec = program.of(scanned, "COACCT01")
    ctx = online.context(scanned, spec)
    asks = mq.Message(mq.REQUEST, b"1", b"", "", b"INQA00000000001".ljust(1000))
    queue = f"{ctx.transids[0]}.REQUEST"
    s = replace(online.random_session(ctx, random.Random(1), "ebcdic"), faults=[])
    s = replace(s, db2="", queues=s.queues | {queue: [asks]})
    made = online.odd(ctx, [s], {}, {}, random.Random(2))
    keys = {m.data[4:15] for t in made for m in t.queues[queue]}
    assert any(k[:1] in (b"\0", b"\xff") and k[1:] == b"0000000001" for k in keys)
    assert any(len(set(k)) == 1 for k in keys)
    assert all(m.data[:4] == b"INQA" for t in made for m in t.queues[queue])
