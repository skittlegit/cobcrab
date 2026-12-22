"""H4's front door: the steps from a document to a pack, run by the engine."""

from __future__ import annotations

import importlib.util
import json

import pytest

from cobcrab import regulations, rules

POLICY = """1. This policy applies to every card.

2. The late fee shall not exceed $25.

3. The Board shall review this policy every year.
"""


def test_an_unknown_step_shows_the_help(capsys):
    assert regulations.main(["upload"]) == 2
    assert "python -m cobcrab.regulations new" in capsys.readouterr().out


def test_without_the_engine_it_says_what_to_install(monkeypatch, capsys):
    def missing():
        raise rules.EngineMissing("the rule engine is not installed")

    monkeypatch.setattr(regulations, "engine_root", missing)
    assert regulations.main(["show", "rbi"]) == 2
    assert "not installed" in capsys.readouterr().out


@pytest.mark.skipif(
    importlib.util.find_spec("cobol_archaeologist") is None,
    reason="needs the rule engine",
)
def test_a_document_becomes_a_pack_and_nothing_is_sent(tmp_path, capsys):
    document, folder = tmp_path / "policy.txt", tmp_path / "pack"
    document.write_text(POLICY, encoding="utf-8")
    new = ["new", str(folder), str(document), "--title", "T", "--effective"]
    assert regulations.main([*new, "2026-01-01"]) == 0
    assert json.loads((folder / "pack.json").read_text())["rules"] == []
    work = ["--work", str(tmp_path / "work")]
    assert regulations.main(["sort", str(folder), *work]) == 1
    assert "nothing sent" in capsys.readouterr().out
    assert regulations.main(["draft", str(folder)]) == 2  # sort comes first
    assert regulations.main(["show", "rbi"]) == 0
    assert "over-limit-consent" in capsys.readouterr().out
