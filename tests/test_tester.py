"""X12: sessions a second reader wrote, kept and run by the gate."""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from cobcrab import (
    cics,
    cobc,
    estate,
    online,
    program,
    scaffold,
    tester,
    trial,
    trial_cics,
)


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


runs = pytest.mark.skipif(
    not (scaffold.CARDDEMO / "cbl").is_dir()
    or not _have_cobc()
    or shutil.which("cargo") is None,
    reason="CardDemo, cobc or cargo missing",
)


def test_sessions_are_kept_with_each_file_once(tmp_path: Path):
    found = [
        {"name": n, "session": f"now {n}", "images": {"F": "\xff\0a", "G": g}}
        for n, g in (("one", "x"), ("two", "y"))
    ]
    out = tmp_path / "carddemo" / "P.jsonl"
    tester.save(out, {"model": "m"}, found)
    assert tester.load(out) == found
    head = json.loads(out.read_text("utf-8").splitlines()[0])
    assert head["by"] == {"model": "m"} and len(head["images"]) == 3


def test_no_second_reader_is_said_and_is_no_failure(tmp_path: Path):
    passed, said = tester.check(tmp_path / "none", None, tmp_path, tmp_path)
    assert passed is None and "no second reader" in said


def test_any_online_program_can_have_one_but_no_arm():
    assert trial.split("tester-COUSR02C") == ("tester", "COUSR02C")
    assert trial.home_of("tester-COUSR02C").name == "tester"
    for wrong in ("plain-COUSR02C", "tester-OTPYR1", "tester-"):
        with pytest.raises(ValueError):
            trial.split(wrong)


def test_a_paid_reader_needs_send(capsys):
    assert tester.main(["run", "COUSR02C"]) == 1
    assert "Add --send" in capsys.readouterr().out


@runs
def test_a_port_that_drops_a_failing_return_is_caught(tmp_path: Path):
    """What X12 is about: COSGN00C's port as it was, and as it is."""

    scanned = estate.load(scaffold.CARDDEMO)
    ctx = online.context(scanned, program.of(scanned, "COSGN00C"))
    start = cics.Input(None, start=("COSGN00C", b""))
    s = cics.Session({"USRSEC": b""}, [start], faults=[("RETURN", 1, "INVREQ")])
    nothing = cics.Outcome([], {}, 0, b"")
    kept = tmp_path / "COSGN00C.jsonl"
    tester.save(kept, {}, [online.golden("return", ctx, ["COSGN00C"], s, nothing)])
    b = cics.build(scanned, ["COSGN00C"], tmp_path / "build")

    crate = tmp_path / "cosgn00c"
    from cobcrab import guide

    guide.stage(scaffold.ROOT / "rust" / "cosgn00c", crate)
    lib = crate / "src" / "lib.rs"
    right = lib.read_text("utf-8")
    call = "self.cics.return_(Some(&tranid), &commarea)?;"
    assert call in right
    drops = "let _ = self.cics.return_resp(Some(&tranid), &commarea, false);"
    said = []
    for n, text in enumerate((right, right.replace(call, drops))):
        lib.write_text(text, encoding="utf-8")
        subprocess.run(
            ["cargo", "build", "--quiet", "--target-dir", str(tmp_path / "target")],
            cwd=crate,
            check=True,
        )
        binary = tmp_path / "target" / "debug" / "cosgn00c"
        said.append(tester.check(kept, b, binary, tmp_path / f"run{n}"))
    assert said[0] == (True, "equal on 1 sessions written from the COBOL")
    assert said[1][0] is False and "INVREQ not handled" in said[1][1]


@pytest.mark.skipif(
    not (scaffold.ESTATES["cbsa"].root / "src").is_dir(), reason="CBSA missing"
)
@pytest.mark.parametrize("name", ["CREACC", "CRECUST"])
def test_a_reader_starts_with_the_linked_programs_and_no_trouble(name: str):
    """Without them every LINK fails, and a reader sees no path past one."""

    scanned = estate.load(scaffold.ESTATES["cbsa"].root)
    g = trial_cics.start(scanned, program.of(scanned, name))
    lines = g["session"].splitlines()
    ran = {x.split()[1] for x in lines if x.startswith("program ")}
    assert ran == {name, *cics.links(scanned, name)} and len(ran) > 1
    assert not [x for x in lines if x.split()[0] in ("db2", "fault", "abend", "child")]
