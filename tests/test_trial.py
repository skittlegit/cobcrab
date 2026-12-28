"""H7, H10: the two arms get what they should and no more, and scoring is blind."""

from __future__ import annotations

import io
import json
import shutil
from pathlib import Path

import pytest

from cobcrab import cics, guide, scaffold, trial, trial_cics

pytestmark = pytest.mark.skipif(not shutil.which("bwrap"), reason="needs bwrap")

RIGHT = """\
use std::io::BufRead;
fn main() {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).unwrap();
    println!("{line}");
}
"""


@pytest.fixture(scope="module")
def home() -> Path:
    out = Path.home() / ".cache" / "cobcrab" / "trial-test"
    shutil.rmtree(out, ignore_errors=True)
    trial.prepare("plain-OTPYR1", out)
    trial.prepare("harness-OTPYR1", out)
    if scaffold.CARDDEMO.is_dir():
        for arm in (*trial_cics.ARMS, trial_cics.TESTER):
            trial.prepare(f"{arm}-COUSR01C", out)
    yield out
    shutil.rmtree(out, ignore_errors=True)


def test_a_session_runs_once(home: Path):
    with pytest.raises(FileExistsError):
        trial.prepare("plain-OTPYR1", home)


def test_the_kit_has_no_port_and_no_decision(home: Path):
    crates = {p.parent.name for p in (home / "kit").rglob("Cargo.toml")}
    runtime = {f"cobol-{x}" for x in ("decimal", "record", "cics", "sql", "ims")}
    assert crates == {"rust", *runtime, trial_cics.GIVEN, trial_cics.EXAMPLE}
    recorded = {p.parents[1].name for p in (home / "kit").rglob("goldens.jsonl")}
    assert recorded == {"cobol-decimal"}  # of its arithmetic, not of a program
    assert not (home / "kit" / "changes").exists()
    assert not list((home / "kit").rglob("cbact04c/src"))


def test_the_arms_get_the_same_task_but_for_the_tools(home: Path):
    plain = (home / "plain-OTPYR1" / "TASK.md").read_text("utf-8")
    harness = (home / "harness-OTPYR1" / "TASK.md").read_text("utf-8")
    same = harness.replace("harness-OTPYR1", "plain-OTPYR1")
    assert same == plain + trial.GUIDED.format(name="OTPYR1")
    assert "cobcrab" not in plain.replace("/.cache/cobcrab/", "")


@pytest.mark.parametrize("arm", trial.ARMS)
def test_the_shell_sees_its_folder_and_nothing_else(home: Path, arm: str):
    shell = trial.Shell(f"{arm}-OTPYR1", home)
    said, _ = shell(
        "bash",
        {
            "command": f"ls {scaffold.ROOT} {home}/kit/src {home}/estates/carddemo;"
            " ls /mnt; cargo --version; cobc --version | head -1; pwd;"
            f" touch {home}/estates/otpyr1/x; ls {home}/kit/rust"
        },
    )
    assert said.count("No such file or directory") == (4 if arm == "harness" else 5)
    assert "cargo 1." in said and "GnuCOBOL" in said and "Read-only" in said
    assert ("cobol-record" in said) == (arm == "harness")
    with pytest.raises(ValueError, match="outside"):
        shell("write", {"path": "../work/x", "content": ""})


def test_only_the_harness_has_the_guide(home: Path):
    names = {arm: [t["name"] for t in trial.tools(f"{arm}-OTPYR1", home)[0]]
             for arm in trial.ARMS}  # fmt: skip
    assert names["plain"] == ["bash", "write", "edit"]
    assert names["harness"] == [*names["plain"], "next", "scaffold", "test", "check"]


def test_the_server_scaffolds_and_tests_inside_the_sandbox(home: Path, monkeypatch):
    """The whole path of a session, but for Claude."""

    import subprocess
    import sys

    def ask(n: int, tool: str, **args: str) -> str:
        said = {"name": tool, "arguments": args}
        return json.dumps(
            {"jsonrpc": "2.0", "id": n, "method": "tools/call", "params": said}
        )

    asked = [
        ask(1, "scaffold", program="OTPYR1"),
        ask(2, "bash", command="cd otpyr1 && cargo build --quiet 2>&1 | tail -3; ls"),
        ask(3, "test", program="OTPYR1"),
        ask(4, "next", program="OTPYR1"),
    ]
    module = [sys.executable, "-m", "cobcrab.trial", "serve", "harness-OTPYR1"]
    ran = subprocess.run(
        [*module, "--home", str(home)],
        input="\n".join(asked) + "\n",
        capture_output=True,
        text=True,
        timeout=250,
    )
    replies = [json.loads(r)["result"] for r in ran.stdout.splitlines()]
    said = [r["content"][0]["text"] for r in replies]
    assert "paragraphs to translate" in said[0], said[0] + ran.stderr
    assert "BRIEF.md" in said[1] and "error" not in said[1], said[1]
    assert "not yet implemented" in said[2] or "todo" in said[2], said[2]
    assert "translate" in said[3]


def test_a_port_is_scored_on_what_it_does(home: Path):
    box = home / "plain-OTPYR1" / "box"
    row = trial.score("plain-OTPYR1", 5, home)
    assert not row["claimed"] and not trial.right(row)
    (box / "otpyr1" / "src").mkdir(parents=True)
    (box / "otpyr1" / "Cargo.toml").write_text(
        '[package]\nname = "otpyr1"\nversion = "0.1.0"\nedition = "2021"\n'
    )
    (box / "otpyr1" / "src" / "main.rs").write_text(RIGHT)
    (box / "DONE.json").write_text('{"done": true}')
    row = trial.score("plain-OTPYR1", 5, home)
    assert row["builds"] and row["claimed"] and not trial.right(row)
    assert row["runs"]["rule"] > 100 and row["different"]["rule"]
    assert "stdout line 1" in row["first"]


def test_no_claim_is_not_done(tmp_path: Path):
    for text in ("", "[]", '{"done": "true"}', '{"done": false}'):
        (tmp_path / "DONE.json").write_text(text)
        assert not trial.claimed(tmp_path)


def test_a_paid_run_needs_send(capsys):
    assert trial.main(["run", "plain-CBACT01C", "harness-CBACT01C"]) == 1
    assert "at most $10" in capsys.readouterr().out


def test_a_session_the_service_stopped_was_cut_off():
    said = {"type": "result", "subtype": "success", "total_cost_usd": 1.339}
    assert trial.spent(json.dumps(said))["ended"] == "success"
    assert trial.spent(json.dumps(said | {"is_error": True}))["ended"] == "cut off"


def test_the_report_counts_ports_called_done_that_are_wrong():
    def row(arm: str, claimed: bool, bad: int) -> dict:
        return {
            "arm": arm, "program": "OTPYR1", "claimed": claimed, "builds": True,
            "help": "", "runs": {"rule": 9}, "different": {"rule": bad},
            "first": "rule-1: a | b" if bad else "",
            "session": {"ended": "success", "usd": 1.5, "minutes": 3.0},
        }  # fmt: skip

    text = trial.markdown([row("plain", True, 2), row("harness", False, 1)])
    assert "| plain | 1 | 1 | **1** | 0 | $1.50 | 3 |" in text
    assert "| harness | 1 | 0 | **0** | 0 |" in text
    assert "done, WRONG | rule 2/9 | $1.50 | rule-1: a / b |" in text


def test_the_server_answers_through_the_generic_loop(home: Path):
    out = io.StringIO()
    listed, answer = trial.tools("plain-OTPYR1", home)
    asked = '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n'
    guide.serve(listed, answer, io.StringIO(asked), out)
    assert len(json.loads(out.getvalue())["result"]["tools"]) == 3


# H10: online programs


online = pytest.mark.skipif(
    not scaffold.CARDDEMO.is_dir(), reason="needs CardDemo (scripts/fetch_corpora.sh)"
)


@online
def test_the_online_arms_differ_only_in_the_guide(home: Path):
    plain, harness = (home / f"{arm}-COUSR01C" for arm in trial.ARMS)
    said = [(h / "TASK.md").read_text("utf-8") for h in (plain, harness)]
    same = said[1].replace("harness-COUSR01C", "plain-COUSR01C")
    assert same == said[0] + trial.GUIDED.format(name="COUSR01C")
    files = [
        {p.relative_to(h / "box"): p.read_bytes() for p in (h / "box").rglob("*.*")
         if p.is_file()}
        for h in (plain, harness)
    ]  # fmt: skip
    assert files[0] == files[1]
    assert (plain / "box" / "example" / "1" / "EVENTS").is_file()
    assert not (plain / "box" / "start" / "EVENTS").exists()
    library = (plain / "box" / "LIBRARY.md").read_text("utf-8")
    assert "ERASE, ERASEAUP" in library and "golden" not in library


@online
def test_the_bare_arm_is_plain_without_the_c_interface(home: Path):
    ports = f"{home}/kit/rust"
    see = {
        "command": f"grep -c CICSCALL {ports}/cobol-cics/src/ffi.rs;"
        f" cp -r {ports} /tmp/rust && cd /tmp/rust && cargo build --quiet -p cosgn00c"
        " && echo built"
    }
    said = {
        arm: trial.Shell(f"{arm}-COUSR01C", home)("bash", see)[0]
        for arm in ("plain", "bare")
    }
    assert said["bare"].startswith("0\n") and not said["plain"].startswith("0\n")
    assert all("built" in s for s in said.values()), said
    tasks = [(home / f"{arm}-COUSR01C" / "TASK.md").read_text("utf-8") for arm in said]
    assert tasks[1].replace("bare-", "plain-") == tasks[0]
    assert trial.tools("bare-COUSR01C", home)[0] == trial.SHELL


@online
def test_only_the_tester_can_run_the_original(home: Path):
    def names(arm: str) -> list[str]:
        return [t["name"] for t in trial.tools(f"{arm}-COUSR01C", home)[0]]

    assert names("plain") == ["bash", "write", "edit"]
    assert "original" not in names("harness")
    assert names("tester") == ["bash", "write", "edit", "original"]
    with pytest.raises(ValueError):
        trial.split("tester-OTPYR1")


@online
def test_an_online_port_is_scored_against_the_original(home: Path, monkeypatch):
    """The repository's own port of COUSR01C is right; with one message
    changed it is wrong, and that shows on the screen."""

    monkeypatch.setattr(trial_cics, "SEEDS", 1)
    monkeypatch.setattr(trial_cics, "RANDOM", 5)
    monkeypatch.setattr(trial_cics.online, "BUDGET", 48)
    box = home / "tester-COUSR01C" / "box"
    shutil.copytree(box / "start", box / "sessions" / "mine")
    (box / "sessions" / "empty").mkdir()
    crate = home / "plain-COUSR01C" / "box" / "cousr01c"
    guide.stage(scaffold.ROOT / "rust" / "cousr01c", crate)
    row = trial.score("plain-COUSR01C", 5, home)
    assert trial.right(row) and row["runs"]["tester"] == 1, row
    assert row["runs"]["generated"] > 5
    lib = crate / "src" / "lib.rs"
    text = lib.read_text("utf-8")
    said = 'b"First Name can NOT be empty...'
    assert said in text
    lib.write_text(text.replace(said, said.replace("NOT", "not")), encoding="utf-8")
    row = trial.score("plain-COUSR01C", 5, home)
    assert not trial.right(row) and row["noticed"]["generated"], row


def test_a_difference_in_reads_alone_is_not_noticed():
    want = {"events": ["READ a", "RETURN x"], "stdout": "", "datasets": {"F": "1"}}
    got = cics.Outcome(["READ b", "RETURN x"], {"F": b"1"}, 0, b"")
    assert not trial_cics.noticed(want, got)
    got.events[1] = "RETURN y"
    assert trial_cics.noticed(want, got)


@pytest.mark.skipif(not scaffold.CARDDEMO.is_dir(), reason="CardDemo missing")
def test_a_second_reader_sees_no_port(home: Path):
    """X14: two ports are given to the arms, and may be of its own program."""

    box = home / "tester-COUSR01C" / "box"
    assert not (box / trial_cics.GIVEN).exists()
    assert "finished port" not in (box / "LIBRARY.md").read_text("utf-8")
    ports = [str(home / "kit" / "rust" / p) for p in ("csutldtc", "cosgn00c")]
    look = {"command": f"find {' '.join(ports)} -type f | wc -l"}
    seen, _ = trial.Shell("tester-COUSR01C", home)("bash", look)
    assert seen.split()[0] == "0"
    seen, _ = trial.Shell("plain-COUSR01C", home)("bash", look)
    assert int(seen.split()[0]) > 4
