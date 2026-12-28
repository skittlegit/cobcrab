"""H2: intended changes, their approval, and the baseline they move."""

from __future__ import annotations

import json
import shutil
import subprocess

import pytest

from cobcrab import changes, scaffold, tester
from cobcrab.rules import EngineMissing, engine_root

BEFORE = "           05 WS-BAL  PIC S9(9)V99.      "
AFTER = "           05 WS-BAL  PIC S9(11)V99.\n           05 WS-NEW  PIC 9."
PROGRAM = ["       IDENTIFICATION DIVISION.", BEFORE.rstrip(), "           STOP RUN."]
COPYBOOK = ["       01 REC.", "           05 A PIC 9."]

needs_git = pytest.mark.skipif(not shutil.which("git"), reason="needs git")


def _engine(tmp_path, passes=True, **extra):
    engine = tmp_path / "engine"
    fix = engine / "data" / "fix"
    fix.mkdir(parents=True)
    patch = {
        "program": "PROG",
        "why": "too narrow",
        "edits": [
            {"file": "PROG.cbl", "line": 2, "end": 2, "before": BEFORE, "after": AFTER},
            {
                "file": "REC.cpy",
                "line": 2,
                "end": 2,
                "before": COPYBOOK[1],
                "after": "           05 A PIC 99.",
            },
        ],
        **extra,
    }
    (fix / "PROG.json").write_text(json.dumps(patch, indent=1))
    (fix / "results.json").write_text(json.dumps([{"program": "PROG", "pass": passes}]))
    return engine


def _estate(tmp_path):
    root = tmp_path / "estate"
    (root / "cbl").mkdir(parents=True)
    (root / "cpy").mkdir()
    # Fixed-format source as CardDemo ships it: CR LF.
    (root / "cbl" / "PROG.CBL").write_bytes("\r\n".join([*PROGRAM, ""]).encode())
    (root / "cpy" / "REC.cpy").write_bytes("\n".join([*COPYBOOK, ""]).encode())
    return root


def _record(tmp_path, engine, **fields):
    patch = json.loads((engine / "data" / "fix" / "PROG.json").read_text())
    record = {
        "program": "PROG",
        "rule": "some-rule",
        "cite": "Directions, para 1",
        "why": "too narrow",
        "patch": "data/fix/PROG.json",
        "patch_sha256": changes.digest(patch),
        "approved": None,
        **fields,
    }
    path = tmp_path / "PROG.json"
    path.write_text(json.dumps(record))
    return path


def _repatch(engine):
    """Change the engine's patch; its new hash."""
    path = engine / "data" / "fix" / "PROG.json"
    patch = json.loads(path.read_text())
    patch["edits"][0]["after"] = "           05 WS-BAL  PIC S9(13)V99."
    path.write_text(json.dumps(patch))
    return changes.digest(patch)


def test_the_hash_ignores_how_the_patch_is_laid_out(tmp_path):
    engine = _engine(tmp_path)
    record = _record(tmp_path, engine)
    path = engine / "data" / "fix" / "PROG.json"
    path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n"))
    change = changes.load(record, engine)
    assert (change.program, change.rule) == ("PROG", "some-rule")
    assert change.approved_by() is None


def test_load_refuses_a_missing_changed_or_failing_patch(tmp_path):
    engine = _engine(tmp_path)
    record = _record(tmp_path, engine)
    _repatch(engine)
    with pytest.raises(ValueError, match="has changed since"):
        changes.load(record, engine)
    (engine / "data" / "fix" / "PROG.json").unlink()
    with pytest.raises(ValueError, match="no patch"):
        changes.load(record, engine)

    failing = _engine(tmp_path / "b", passes=False)
    with pytest.raises(ValueError, match="patch gate"):
        changes.load(_record(tmp_path / "b", failing), failing)


def test_load_refuses_a_patch_outside_the_engine_or_for_another_program(tmp_path):
    engine = _engine(tmp_path)
    with pytest.raises(ValueError, match="outside"):
        changes.load(_record(tmp_path, engine, patch="../PROG.json"), engine)
    with pytest.raises(ValueError, match="is for PROG"):
        changes.load(_record(tmp_path, engine, program="OTHER"), engine)
    path = tmp_path / "short.json"
    path.write_text('{"program": "PROG"}')
    with pytest.raises(ValueError, match="fields"):
        changes.load(path, engine)


def _defect(tmp_path, **fields):
    """A record of a fix for no rule, its patch next to it."""

    source = json.loads((_engine(tmp_path) / "data/fix/PROG.json").read_text())
    patch = source | {"keeps": {"file": "F", "item": "A"}} | fields
    path = tmp_path / "PROG.patch.json"
    path.write_text(json.dumps(patch))
    return _record(
        tmp_path,
        tmp_path / "engine",
        rule=None,
        cite=None,
        patch=path.name,
        patch_sha256=changes.digest(patch),
    )


def test_a_defect_needs_no_rule_engine_but_must_say_what_it_keeps(
    tmp_path, monkeypatch
):
    def missing():
        raise EngineMissing("no engine")

    monkeypatch.setattr(changes, "engine_root", missing)
    record = _defect(tmp_path)
    change = changes.load(record)
    assert change.rule is None and change.approved_by() is None
    assert "a defect; no rule" in changes.describe(change)
    assert changes.approve(record, "A. Person", on="2026-12-27").approved_by()
    with pytest.raises(ValueError, match="must say what the program keeps"):
        changes.load(_defect(tmp_path / "b", keeps={}))
    with pytest.raises(ValueError, match="needs then, why"):
        changes.load(_defect(tmp_path / "c", never=[{"then": "x"}]))
    changes.load(_defect(tmp_path / "d", keeps={}, never=[{"then": "x", "why": "y"}]))


def test_a_batch_defect_names_its_check_by_hash(tmp_path):
    judge = tmp_path / "PROG.check.py"
    judge.write_text("def defect(run): return []\n")
    named = {"file": judge.name, "sha256": changes.source_digest(judge)}
    record = _defect(tmp_path, keeps={}, check=named)
    assert changes.load(record).content["check"] == named
    both = _defect(tmp_path / "e", keeps={}, check=[named | {"file": "PROG.check.py"}])
    with pytest.raises(ValueError, match="is missing"):
        changes.load(both)
    shutil.copy2(judge, tmp_path / "e" / judge.name)
    assert changes.check_paths(changes.load(both)) == [tmp_path / "e" / judge.name]
    judge.write_text("def defect(run): return ['x']\n")
    with pytest.raises(ValueError, match="has changed since the patch"):
        changes.load(record)
    judge.unlink()
    with pytest.raises(ValueError, match="is missing"):
        changes.load(record)
    outside = named | {"file": "../PROG.check.py"}
    with pytest.raises(ValueError, match="a file next to it"):
        changes.load(_defect(tmp_path / "b", keeps={}, check=outside))
    away = json.loads(record.read_text()) | {"patch": "../PROG.patch.json"}
    record.write_text(json.dumps(away))
    with pytest.raises(ValueError, match="outside the record's folder"):
        changes.load(record)


def test_a_defect_may_be_that_a_run_never_ends(tmp_path):
    record = _defect(tmp_path, keeps={}, ends="It never ends.")
    assert changes.load(record).content["ends"] == "It never ends."
    for nothing in (" ", 3):
        with pytest.raises(ValueError, match="ends needs the words"):
            changes.load(_defect(tmp_path / str(nothing), keeps={}, ends=nothing))


def test_a_change_may_bring_sessions_of_its_own(tmp_path):
    change = changes.load(_defect(tmp_path))
    assert changes.sessions(change) == []
    asked = [{"name": "a-long-list", "session": "input - PF8\n", "images": {}}]
    tester.save(tmp_path / "PROG.sessions.jsonl", {"why": "too long"}, asked)
    assert changes.sessions(change) == asked


def test_an_approval_is_void_once_the_patch_changes(tmp_path):
    engine = _engine(tmp_path)
    record = _record(tmp_path, engine)
    changes.approve(record, "A. Person", engine, on="2026-12-22")
    change = changes.load(record, engine)
    assert change.approved_by() == "A. Person, 2026-12-22"

    # The record is brought up to the new patch, the approval is not.
    data = json.loads(record.read_text())
    data["patch_sha256"] = _repatch(engine)
    record.write_text(json.dumps(data))
    assert changes.load(record, engine).approved_by() is None


def test_an_approval_needs_a_name(tmp_path):
    engine = _engine(tmp_path)
    record = _record(tmp_path, engine)
    with pytest.raises(ValueError, match="who approves"):
        changes.approve(record, "  ", engine)
    data = json.loads(record.read_text())
    data["approved"] = {"by": "", "on": "", "patch_sha256": data["patch_sha256"]}
    record.write_text(json.dumps(data))
    assert changes.load(record, engine).approved_by() is None


def test_baseline_patches_a_copy_and_keeps_line_endings(tmp_path):
    engine, root = _engine(tmp_path), _estate(tmp_path)
    was = (root / "cbl" / "PROG.CBL").read_bytes()
    change = changes.load(_record(tmp_path, engine), engine)
    out = changes.baseline(change, root, tmp_path / "out")
    assert out == tmp_path / "out"
    want = [PROGRAM[0], *AFTER.split("\n"), PROGRAM[2], ""]
    assert (out / "cbl" / "PROG.CBL").read_bytes() == "\r\n".join(want).encode()
    assert (out / "cpy" / "REC.cpy").read_text() == (
        "       01 REC.\n           05 A PIC 99.\n"
    )
    assert (root / "cbl" / "PROG.CBL").read_bytes() == was


def test_baseline_refuses_source_the_patch_was_not_written_for(tmp_path):
    engine, root = _engine(tmp_path), _estate(tmp_path)
    change = changes.load(_record(tmp_path, engine), engine)
    source = root / "cbl" / "PROG.CBL"
    source.write_bytes(source.read_bytes().replace(b"WS-BAL", b"WS-BOX"))
    with pytest.raises(ValueError, match="line 2"):
        changes.baseline(change, root, tmp_path / "out")
    source.unlink()
    with pytest.raises(ValueError, match="0 files named PROG.cbl"):
        changes.baseline(change, root, tmp_path / "out2")


@pytest.mark.parametrize("key", ["add", "binding"])
def test_baseline_refuses_patches_that_add_files_or_inputs(tmp_path, key):
    engine, root = _engine(tmp_path, **{key: ["X"]}), _estate(tmp_path)
    change = changes.load(_record(tmp_path, engine), engine)
    with pytest.raises(ValueError, match=key):
        changes.baseline(change, root, tmp_path / "out")


def _crate(tmp_path, name):
    crate = tmp_path / name
    (crate / "src").mkdir(parents=True)
    (crate / "src" / "lib.rs").write_bytes(b"fn a() {}\nfn b() {}\nfn c() {}\n")
    (crate / "src" / "x.bin").write_bytes(bytes(range(256)))
    return crate


@needs_git
def test_apply_port_applies_text_and_binary_or_fails_whole(tmp_path):
    repo = _crate(tmp_path, "repo")

    def git(*args):
        command = ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args]
        return subprocess.run(command, cwd=repo, check=True, capture_output=True).stdout

    git("init", "-q")
    git("add", ".")
    git("commit", "-qm", "x")
    (repo / "src" / "lib.rs").write_bytes(b"fn a() {}\nfn fixed() {}\nfn c() {}\n")
    (repo / "src" / "x.bin").write_bytes(b"\0" * 300)
    diff = tmp_path / "port.diff"
    diff.write_bytes(git("diff", "--binary"))

    # A crate inside another repository: git must not look at that one.
    git("checkout", "-q", ".")
    crate = _crate(repo, "inner")
    changes.apply_port(diff, crate)
    assert b"fn fixed" in (crate / "src" / "lib.rs").read_bytes()
    assert (crate / "src" / "x.bin").read_bytes() == b"\0" * 300

    other = _crate(tmp_path, "other")
    (other / "src" / "lib.rs").write_bytes(b"fn a() {}\nfn z() {}\nfn c() {}\n")
    with pytest.raises(ValueError, match="does not apply"):
        changes.apply_port(diff, other)
    assert (other / "src" / "x.bin").read_bytes() == bytes(range(256))


def test_the_command_shows_approves_and_writes_a_baseline(
    tmp_path, monkeypatch, capsys
):
    engine, root = _engine(tmp_path), _estate(tmp_path)
    record = _record(tmp_path, engine)
    monkeypatch.setattr(changes, "engine_root", lambda: engine)
    assert changes.main(["show", str(record)]) == 0
    assert "not approved" in capsys.readouterr().out
    assert changes.main(["approve", str(record), "--by", "A. Person"]) == 0
    assert changes.main(["show", str(record)]) == 0
    assert "approved by A. Person" in capsys.readouterr().out
    out = tmp_path / "out"
    assert (
        changes.main(
            ["baseline", str(record), "--estate", str(root), "--out", str(out)]
        )
        == 0
    )
    assert b"S9(11)" in (out / "cbl" / "PROG.CBL").read_bytes()
    _repatch(engine)
    assert changes.main(["show", str(record)]) == 1


@pytest.mark.parametrize("name", ["CBTRN02C", "CBACT04C", "COCRDUPC"])
def test_the_committed_changes_load_and_apply(name, tmp_path):
    try:
        engine = engine_root()
    except EngineMissing as exc:
        pytest.skip(str(exc))
    change = changes.load(changes.CHANGES / "carddemo" / f"{name}.json", engine)
    assert change.program == name
    if not scaffold.CARDDEMO.is_dir():
        pytest.skip("CardDemo corpus missing (scripts/fetch_corpora.sh)")
    out = changes.baseline(change, scaffold.CARDDEMO, tmp_path / "out")
    was = (scaffold.CARDDEMO / "cbl" / f"{name}.cbl").read_bytes()
    now = (out / "cbl" / f"{name}.cbl").read_bytes()
    assert now != was
    assert now.count(b"\n") == now.count(b"\r\n")
