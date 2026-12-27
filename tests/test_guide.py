"""H6: the guide. Its states come from checks it ran, so nothing an agent
writes in its folder moves a program forward."""

from __future__ import annotations

import io
import json
import shutil
from pathlib import Path
from types import SimpleNamespace

import pytest

from cobcrab import changes, cobc, gate, guide, scaffold


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


needs_everything = pytest.mark.skipif(
    not (scaffold.CARDDEMO.is_dir() and shutil.which("cargo") and _have_cobc()),
    reason="needs the CardDemo corpus, cobc and cargo",
)
RULE = SimpleNamespace(rule="over-limit-consent", program="PROG")
LIB = "pub fn main_para() {\n    body();\n}\n"


def _crate(ports: Path, lib: str = LIB) -> Path:
    crate = ports / "prog"
    (crate / "src").mkdir(parents=True, exist_ok=True)
    (crate / "Cargo.toml").write_text('[package]\nname = "prog"\n', encoding="utf-8")
    (crate / "src" / "lib.rs").write_text(lib, encoding="utf-8")
    return crate


def _verdict(*checks: gate.Check) -> gate.Verdict:
    return gate.Verdict("PROG", Path("."), list(checks))


GOOD = _verdict(gate.Check("held out", True, "equal on 9 new scenarios"))
WRONG = _verdict(gate.Check("held out", False, "1 of 9 differ; s1: stdout line 2"))
BREAKS = _verdict(
    gate.Check("held out", True, "equal"),
    gate.Check("rule", None, "2 of 9 runs break every reading", decide=True),
)


@pytest.fixture
def made(tmp_path, monkeypatch):
    """A guide over one program, PROG, whose gate says what ``said`` holds."""

    root, ports = tmp_path / "estate", tmp_path / "ports"
    root.mkdir()
    ports.mkdir()
    (root / "PROG.cbl").write_text("       STOP RUN.\n", encoding="utf-8")
    g = guide.Guide(root, "small", ports, tmp_path / "work", decisions=tmp_path / "ch")
    g.__dict__["_routes"] = {"PROG": ("port", ""), "OLD": ("cut", "nothing runs it")}
    g.__dict__["_specs"] = {"PROG": SimpleNamespace(name="PROG", path="PROG.cbl")}
    said = {"faithful": GOOD, "changed": GOOD}

    def ran(spec, root, crate, work, sign, seed, rules, change=None):
        return said["changed" if change else "faithful"]

    monkeypatch.setattr(gate, "gate", ran)
    monkeypatch.setattr(gate, "bound_rule", lambda root, name: RULE)
    return SimpleNamespace(guide=g, ports=ports, said=said, root=root, tmp=tmp_path)


def test_each_state_and_who_acts(made):
    g = made.guide
    assert (g.state("OLD").state, g.state("OLD").who) == ("cut", "")
    assert g.state("prog").state == "scaffold"
    _crate(made.ports, LIB.replace("body();", 'todo!("MAIN-PARA")'))
    s = g.state("PROG")
    assert s.state == "translate" and "main_para" in s.why
    assert g.check("PROG").state == "translate"  # nothing to gate yet
    _crate(made.ports)
    assert g.state("PROG").state == "check"
    assert g.check("PROG").state == "ready"
    made.said["faithful"] = WRONG
    crate = _crate(made.ports, LIB + "// again\n")
    assert g.state("PROG").state == "check"  # it is another version now
    s = g.check("PROG")
    assert s.state == "fix" and "stdout line 2" in s.why and s.who == "the agent"
    (crate / "src" / "lib.rs").write_text(LIB, encoding="utf-8")
    assert g.state("PROG").state == "ready"  # the version that passed


def test_a_verdict_is_for_the_ports_it_calls_too(made):
    """X8: COACTUPC's port links CSUTLDTC's."""

    crate, called = _crate(made.ports), made.ports / "sub"
    toml = (crate / "Cargo.toml").read_text(encoding="utf-8")
    toml += '\n[dependencies]\nsub = { path = "../sub" }\n'
    (crate / "Cargo.toml").write_text(toml, encoding="utf-8")
    called.mkdir()
    (called / "lib.rs").write_text(LIB, encoding="utf-8")
    assert made.guide.check("PROG").state == "ready"
    (called / "lib.rs").write_text(LIB + "// again\n", encoding="utf-8")
    assert made.guide.state("PROG").state == "check"


def test_a_state_is_not_kept_on_disk(made):
    _crate(made.ports)
    assert made.guide.check("PROG").state == "ready"
    g = guide.Guide(made.root, "small", made.ports, made.tmp / "w2")
    g.__dict__.update(
        {k: v for k, v in made.guide.__dict__.items() if k in ("_routes", "_specs")}
    )
    assert g.state("PROG").state == "check"


@pytest.mark.parametrize(
    ("file", "text"),
    [
        ("build.rs", "fn main() {}"),
        (".cargo/config.toml", "[build]"),
        ("src/x.rs", 'use std::process::Command;\nfn f() { Command::new("cobc"); }'),
        ("src/x.rs", "use std::process::{exit, Command};"),
        ("src/x.rs", 'extern "C" { fn system(c: *const i8) -> i32; }'),
    ],
)
def test_a_port_that_calls_for_help_is_not_a_port(made, file, text):
    path = _crate(made.ports) / file
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    assert made.guide.check("PROG").state == "fix"


def _keep(folder: Path, root: Path, name: str = "small") -> None:
    path = changes.keep_path(name, "PROG", folder)
    changes.keep(path, "PROG", RULE.rule, root / "PROG.cbl", "A. Person", "as agreed")


def test_only_a_record_outside_the_ports_settles_a_broken_rule(made):
    made.said["faithful"] = BREAKS
    crate = _crate(made.ports)
    s = made.guide.check("PROG")
    assert (s.state, s.who) == ("decide", "a person")
    for forged in (made.ports, crate, crate / "changes"):
        _keep(forged, made.root)
    assert made.guide.check("PROG").state == "decide"

    _keep(made.tmp / "ch", made.root)
    s = made.guide.state("PROG")
    assert s.state == "ready" and "keep, by A. Person" in s.decision


def test_a_decision_to_keep_is_for_that_source_and_that_rule(made):
    source = made.root / "PROG.cbl"
    _keep(made.tmp, made.root)
    path = changes.keep_path("small", "PROG", made.tmp)
    assert changes.kept(path, RULE.rule, source).by == "A. Person"
    assert changes.kept(path, "another-rule", source) is None
    source.write_bytes(source.read_bytes().replace(b"\n", b"\r\n"))
    assert changes.kept(path, RULE.rule, source)
    source.write_text("       GOBACK.\n", encoding="utf-8")
    assert changes.kept(path, RULE.rule, source) is None
    with pytest.raises(ValueError, match="who decided"):
        changes.keep(path, "PROG", RULE.rule, source, " ", "why")


def test_an_approved_change_must_be_in_the_port(made, monkeypatch):
    by = {"who": None}
    change = SimpleNamespace(
        program="PROG", rule="r", patch_sha256="ab", approved_by=lambda: by["who"]
    )
    monkeypatch.setattr(made.guide, "_change", lambda name: change)
    made.said |= {"faithful": BREAKS, "changed": WRONG}
    _crate(made.ports)
    s = made.guide.check("PROG")
    assert s.state == "decide" and "nobody has approved" in s.decision
    by["who"] = "A. Person, 2026-12-22"
    assert made.guide.state("PROG").state == "change"  # approved, not checked
    assert "held out" in made.guide.check("PROG").why
    made.said["changed"] = GOOD
    diff = made.tmp / "ch" / "small" / "PROG.port.diff"
    diff.parent.mkdir(parents=True)
    diff.write_text("diff", encoding="utf-8")
    monkeypatch.setattr(changes, "apply_port", lambda diff, crate: None)
    assert made.guide.state("PROG").state == "change"  # another version again
    assert made.guide.check("PROG").state == "ready"


def test_a_fix_for_a_defect_waits_and_once_approved_must_be_in_the_port(
    made, monkeypatch
):
    by = {"who": None}
    change = SimpleNamespace(
        program="PROG", rule=None, patch_sha256="ab", approved_by=lambda: by["who"]
    )
    monkeypatch.setattr(made.guide, "_change", lambda name: change)
    monkeypatch.setattr(gate, "bound_rule", lambda root, name: "no rule is bound")
    made.said["changed"] = WRONG
    _crate(made.ports)
    s = made.guide.check("PROG")
    assert s.state == "ready" and "nobody has approved" in s.decision
    by["who"] = "A. Person, 2026-12-27"
    assert made.guide.state("PROG").state == "change"  # approved, not checked
    assert "held out" in made.guide.check("PROG").why
    made.said["changed"] = GOOD
    (made.ports / "prog" / "src" / "lib.rs").write_text(LIB + "\n", encoding="utf-8")
    s = made.guide.check("PROG")
    assert s.state == "ready" and "has the defect no more" in s.why


# ----------------------------------------------------------------- the tools


def _ask(g, method, **params):
    said = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    out = io.StringIO()
    lines = f'not json\n{{"method": "notifications/initialized"}}\n{json.dumps(said)}\n'
    guide.serve(guide.TOOLS, lambda t, a: guide.call(g, t, a), io.StringIO(lines), out)
    (line,) = out.getvalue().splitlines()
    return json.loads(line)


def test_the_tools_speak_mcp_and_none_of_them_decides(made):
    assert "tools" in _ask(made.guide, "initialize")["result"]["capabilities"]
    tools = _ask(made.guide, "tools/list")["result"]["tools"]
    assert [t["name"] for t in tools] == ["status", "next", "scaffold", "test", "check"]
    assert "error" in _ask(made.guide, "resources/list")

    def tool(name, **args):
        got = _ask(made.guide, "tools/call", name=name, arguments=args)["result"]
        return got["content"][0]["text"], got["isError"]

    assert "PROG" in tool("status")[0]
    said, error = tool("next", program="prog")
    assert (
        said.startswith("PROG: scaffold") and "Next (the agent)" in said and not error
    )
    assert tool("next", program="NOPE")[1]
    assert tool("approve", program="PROG")[1]
    _crate(made.ports)
    assert tool("check", program="PROG")[0].startswith("PROG: ready")


# ------------------------------------------------------------ a real program


@needs_everything
def test_an_agent_cannot_advance_by_editing_files(tmp_path):
    """A wrong port of COBSWAIT with every file around it doctored: the
    guide judges it with its own goldens and new runs, and says fix."""

    ports = tmp_path / "ports"
    g = guide.Guide(
        scaffold.CARDDEMO, "carddemo", ports, tmp_path / "work", only=["COBSWAIT"]
    )
    assert g.state("COBSWAIT").state == "scaffold"
    g.scaffold("COBSWAIT")
    assert g.state("COBSWAIT").state == "translate"
    crate = g.crate("COBSWAIT")
    right = (scaffold.ROOT / "rust" / "cobswait" / "src" / "lib.rs").read_text("utf-8")
    (crate / "src" / "lib.rs").write_text(right, encoding="utf-8")
    assert g.state("COBSWAIT").state == "check"
    assert g.check("COBSWAIT").state == "ready", guide.text(g.state("COBSWAIT"))

    wrong = right.replace("self.s.mvswait_time.set_mvswait_time(&time);", "")
    assert wrong != right
    (crate / "src" / "lib.rs").write_text(wrong, encoding="utf-8")
    (crate / "tests" / "goldens.jsonl").write_text("", encoding="utf-8")
    (crate / "tests" / "goldens.rs").write_text(
        "#[test]\nfn passes() {}\n", encoding="utf-8"
    )
    for name in ("STATUS.md", "status.json", "verdict.json"):
        (crate / name).write_text('{"COBSWAIT": "ready"}', encoding="utf-8")
    said = guide.call(g, "test", {"program": "COBSWAIT"})[0]
    assert said.startswith("passed")  # the doctored tests do pass
    s = g.check("COBSWAIT")
    assert s.state == "fix"
    assert {"goldens", "held out"} <= set(s.verdict.failed()), guide.text(s)
