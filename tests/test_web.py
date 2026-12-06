"""X5: the demo page is current, and its WebAssembly module answers every
recorded GnuCOBOL MOVE and editing case as cobc did."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

import pytest

from cobcrab import web


def test_the_page_is_current():
    assert (web.WEB / "index.html").read_text() == web.page(), (
        "web/index.html is stale: run python -m cobcrab.web"
    )


def test_the_page_counts_the_cases_it_claims():
    cases = web.golden_requests()
    moves = sum(r.startswith("move\t") for _, r, _ in cases)
    edits = sum(r.startswith("edit\t") for _, r, _ in cases)
    assert moves > 2000 and edits == 2000
    assert f"answers all {len(cases):,} recorded GnuCOBOL" in web.page()


def test_golden_cases_become_requests():
    by_id: dict[str, tuple[str, str]] = {}
    for case, request, answer in web.golden_requests():  # ascii file first
        by_id.setdefault(case, (request, answer))
    assert by_id["C00000"] == (
        "move\tascii\tS9(7) COMP-3\t7922960\tS9(4) COMP-3\t622",
        "ok\t02960C\t+2960",
    )
    assert by_id["C05000"] == (
        "edit\tascii\tS9(5)V9(4) COMP-3\t-9116.9328\t$999990999.99CR",
        "ok\t243030303039303131362E39334352",
    )


def test_markdown_renders_what_the_reports_use():
    out = web.markdown(
        "# Title\n\nA `code` and **bold** [link](x.md)\nwrapped.\n\n"
        "| a | b |\n| --- | --- |\n| 1 | <2> |\n\n- one\n  more\n- two\n"
    )
    assert out == "\n".join(
        [
            "<h2>Title</h2>",
            "<p>A <code>code</code> and <strong>bold</strong> link wrapped.</p>",
            "<table><thead><tr>",
            "<th>a</th>",
            "<th>b</th>",
            "</tr></thead><tbody>",
            "<tr><td>1</td><td>&lt;2&gt;</td></tr>",
            "</tbody></table>",
            "<ul>",
            "<li>one more</li>",
            "<li>two</li>",
            "</ul>",
        ]
    )


def _wasm_target() -> bool:
    if shutil.which("rustup") is None:
        return False
    installed = subprocess.run(
        ["rustup", "target", "list", "--installed"], capture_output=True, text=True
    ).stdout
    return "wasm32-unknown-unknown" in installed.split()


@pytest.fixture(scope="module")
def module(tmp_path_factory) -> web.Module:
    pytest.importorskip("wasmtime")
    if not _wasm_target():
        pytest.skip("needs rustup target add wasm32-unknown-unknown")
    path = web.build_wasm(tmp_path_factory.mktemp("wasm") / "cobol_wasm.wasm")
    return web.Module(path)


def test_the_module_answers_every_golden_as_cobc(module: web.Module):
    failures = []
    for case, request, want in web.golden_requests():
        # A move answers bytes and DISPLAY form; an edit, bytes (and text).
        got = module.call(request).split("\t")[: want.count("\t") + 1]
        if "\t".join(got) != want:
            failures.append(f"{case}: {request!r}: want {want!r}, got {got!r}")
    assert not failures, f"{len(failures)} cases differ:\n" + "\n".join(failures[:20])


def test_the_module_reports_errors(module: web.Module):
    assert module.call("store\tascii\tX(3)\t1").startswith("error\t")
    assert module.call("store\tascii\t9(2)\t123").startswith("error\t")


def test_the_built_module_is_not_committed():
    ignored = Path(web.scaffold.ROOT / ".gitignore").read_text().splitlines()
    assert "web/cobol_wasm.wasm" in ignored
