"""X5: the demo page: `cobol-decimal` in the browser, and the CardDemo
assessment, cutover and silent-fix reports.

``python -m cobcrab.web`` builds ``rust/cobol-wasm`` for
``wasm32-unknown-unknown`` into ``web/cobol_wasm.wasm`` (not committed:
any build makes it) and writes ``web/index.html`` (committed; a test checks
it is current). Serve the directory, e.g. ``python -m http.server -d web``:
a browser will not load a module from a ``file://`` page.

The page asks the module what GnuCOBOL stores for a value in a picture,
what a MOVE leaves in another, and what a numeric-edited picture prints.
The tests replay the recorded cobc goldens through the compiled module
(``Module``, under ``wasmtime``), so the page answers as cobc does, not
merely as the native crate does.
"""

from __future__ import annotations

import argparse
import html
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

from . import scaffold

WEB = scaffold.ROOT / "web"
WASM = WEB / "cobol_wasm.wasm"
GOLDENS = [
    scaffold.ROOT / "rust" / "cobol-decimal" / "tests" / name
    for name in ("goldens.jsonl", "goldens-ebcdic.jsonl")
]
REPORTS = [
    ("assessment", scaffold.ROOT / "docs" / "assess" / "carddemo.md"),
    ("cutover", scaffold.ROOT / "docs" / "gate" / "carddemo.md"),
    ("bench", scaffold.ROOT / "docs" / "bench" / "carddemo.md"),
]


def build_wasm(out: Path = WASM) -> Path:
    """Build the module and copy it to ``out``."""

    rust = scaffold.ROOT / "rust"
    metadata = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=rust,
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    target = Path(json.loads(metadata)["target_directory"])
    subprocess.run(
        ["cargo", "build", "--quiet", "--release", "-p", "cobol-wasm"]
        + ["--target", "wasm32-unknown-unknown"],
        cwd=rust,
        check=True,
    )
    out.parent.mkdir(parents=True, exist_ok=True)
    built = target / "wasm32-unknown-unknown" / "release" / "cobol_wasm.wasm"
    shutil.copyfile(built, out)
    return out


def _pic(pic: dict) -> str:
    text = "S" if pic["signed"] else ""
    text += f"9({pic['int_digits']})" if pic["int_digits"] else ""
    text += f"V9({pic['scale']})" if pic["scale"] else ""
    usage = {"display": "", "comp": " COMP", "comp-3": " COMP-3"}[pic["usage"]]
    return text + usage


def golden_requests() -> list[tuple[str, str, str]]:
    """Every recorded cobc MOVE and editing case, as the page would ask it:
    (case id, request, what cobc answered). A MOVE answers its bytes and
    DISPLAY form; an edit, its bytes."""

    out = []
    for path in GOLDENS:
        for line in path.read_text().splitlines():
            case = json.loads(line)
            if case["kind"] not in ("move", "edit"):
                continue
            source = case["operands"][0]
            head = [case["kind"], case["sign"] or "ascii", _pic(source["pic"])]
            head.append(source["value"])
            want = case["expect"]
            if case["kind"] == "move":
                request = head + [_pic(case["target"]), case["initial"]]
                answer = f"ok	{want['hex']}	{want['display']}"
            else:
                request = head + [case["edited"]]
                answer = f"ok	{want['hex']}"
            out.append((case["case_id"], "	".join(request), answer))
    return out


class Module:
    """The compiled module, called as the page calls it."""

    def __init__(self, path: Path = WASM):
        import wasmtime

        self.store = wasmtime.Store()
        module = wasmtime.Module.from_file(self.store.engine, str(path))
        instance = wasmtime.Instance(self.store, module, [])
        self.exports = instance.exports(self.store)

    def call(self, request: str) -> str:
        s, x = self.store, self.exports
        data = request.encode()
        at = x["alloc"](s, len(data))
        x["memory"].write(s, data, at)
        answer = x["call"](s, at, len(data)) & 0xFFFF_FFFF_FFFF_FFFF
        x["dealloc"](s, at, len(data))
        ptr, length = answer >> 32, answer & 0xFFFF_FFFF
        text = bytes(x["memory"].read(s, ptr, ptr + length)).decode()
        x["dealloc"](s, ptr, length)
        return text


# --------------------------------------------------------------------------
# markdown, as much of it as the reports use
# --------------------------------------------------------------------------


def _inline(text: str) -> str:
    out = html.escape(text, quote=False)
    out = re.sub(r"`([^`]+)`", r"<code>\1</code>", out)
    out = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", out)
    return re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r"\1", out)  # links point at the repo


def markdown(text: str) -> str:
    out: list[str] = []
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
        elif m := re.match(r"(#+) (.*)", line):
            level = min(len(m.group(1)) + 1, 6)  # the page has the h1
            out.append(f"<h{level}>{_inline(m.group(2))}</h{level}>")
            i += 1
        elif line.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")])
                i += 1
            body = [r for r in rows[1:] if not all(set(c) <= set("-: ") for c in r)]
            out.append("<table><thead><tr>")
            out += [f"<th>{_inline(c)}</th>" for c in rows[0]]
            out.append("</tr></thead><tbody>")
            for r in body:
                out.append(
                    "<tr>" + "".join(f"<td>{_inline(c)}</td>" for c in r) + "</tr>"
                )
            out.append("</tbody></table>")
        elif re.match(r"\s*[-*] ", line):
            out.append("<ul>")
            while i < len(lines) and re.match(r"\s*[-*] ", lines[i]):
                item = re.sub(r"\s*[-*] ", "", lines[i], count=1)
                i += 1
                while i < len(lines) and lines[i].startswith("  ") and lines[i].strip():
                    item += " " + lines[i].strip()
                    i += 1
                out.append(f"<li>{_inline(item)}</li>")
            out.append("</ul>")
        else:
            para = [line.strip()]
            i += 1
            while (
                i < len(lines)
                and lines[i].strip()
                and not re.match(r"(#+ |\||\s*[-*] )", lines[i])
            ):
                para.append(lines[i].strip())
                i += 1
            out.append(f"<p>{_inline(' '.join(para))}</p>")
    return "\n".join(out)


# --------------------------------------------------------------------------
# the page
# --------------------------------------------------------------------------

STYLE = """
body { font: 15px/1.5 system-ui, sans-serif; margin: 0 auto; max-width: 70rem;
       padding: 1rem 1.5rem; color: #1b1b1b; background: #fff; }
h1 { margin-bottom: 0.2rem; }
nav a { margin-right: 1rem; }
code, .mono, input, select { font-family: ui-monospace, Consolas, monospace; }
table { border-collapse: collapse; margin: 0.5rem 0 1rem; font-size: 13px; }
th, td { border: 1px solid #ccc; padding: 0.2rem 0.5rem; text-align: left;
         vertical-align: top; }
th { background: #f2f2f2; }
form { display: grid; grid-template-columns: 9rem 22rem; gap: 0.4rem 1rem;
       align-items: center; margin: 1rem 0; }
#answer { font-size: 1.1rem; padding: 0.6rem; background: #f6f6f6;
          border: 1px solid #ddd; white-space: pre; }
.note { color: #555; font-size: 13px; }
section { border-top: 1px solid #ddd; margin-top: 2rem; }
@media (prefers-color-scheme: dark) {
  body { color: #e8e8e8; background: #161616; }
  th { background: #262626; } th, td { border-color: #444; }
  #answer { background: #222; border-color: #444; } .note { color: #aaa; }
}
"""

SCRIPT = """
let wasm;
function ask(request) {
  const x = wasm.exports, data = new TextEncoder().encode(request);
  const at = x.alloc(data.length);
  new Uint8Array(x.memory.buffer, at, data.length).set(data);
  const answer = x.call(at, data.length);
  x.dealloc(at, data.length);
  const ptr = Number(answer >> 32n), len = Number(answer & 0xffffffffn);
  const text = new TextDecoder().decode(new Uint8Array(x.memory.buffer, ptr, len));
  x.dealloc(ptr, len);
  return text;
}
function field(id) { return document.getElementById(id); }
function shown() {
  const op = field('op').value;
  field('to-row').hidden = field('to').hidden = op !== 'move';
  field('initial-row').hidden = field('initial').hidden = op !== 'move';
  field('edited-row').hidden = field('edited').hidden = op !== 'edit';
}
function run(event) {
  if (event) event.preventDefault();
  shown();
  if (!wasm) return;
  const op = field('op').value, parts = [op, field('sign').value,
    field('from').value, field('value').value];
  if (op === 'move') parts.push(field('to').value, field('initial').value);
  if (op === 'edit') parts.push(field('edited').value);
  const [status, hex, text] = ask(parts.join('\\t')).split('\\t');
  field('answer').textContent = status === 'ok'
    ? 'bytes   ' + hex.replace(/(..)/g, '$1 ').trim() + '\\n' +
      (op === 'edit' ? 'prints  ' : 'DISPLAY ') + text
    : 'error   ' + hex;
}
WebAssembly.instantiateStreaming(fetch('cobol_wasm.wasm')).then(r => {
  wasm = r.instance; run();
}).catch(e => {
  field('answer').textContent = 'The module did not load (' + e +
    '). Build it with python -m cobcrab.web and serve this directory.';
});
document.querySelector('form').addEventListener('input', run);
document.querySelector('form').addEventListener('submit', run);
"""


def page() -> str:
    cases = len(golden_requests())
    reports = []
    for name, path in REPORTS:
        reports += [f'<section id="{name}">', markdown(path.read_text()), "</section>"]
    form = [
        ("op", "Statement", "select", ["store", "move", "edit"], "store"),
        ("sign", "-fsign=", "select", ["ascii", "ebcdic"], "ebcdic"),
        ("from", "PIC", "input", None, "S9(7)V99 COMP-3"),
        ("value", "VALUE", "input", None, "-1234.5"),
        ("to", "MOVE to PIC", "input", None, "S9(3)V9"),
        ("initial", "which held", "input", None, "0"),
        ("edited", "edited PIC", "input", None, "$$,$$9.99CR"),
    ]
    rows = []
    for ident, label, kind, options, default in form:
        rows.append(f'<label id="{ident}-row" for="{ident}">{label}</label>')
        if kind == "select":
            opts = "".join(
                f"<option{' selected' if o == default else ''}>{o}</option>"
                for o in options or []
            )
            rows.append(f'<select id="{ident}">{opts}</select>')
        else:
            rows.append(f'<input id="{ident}" value="{html.escape(default)}">')
    return "\n".join(
        [
            "<!DOCTYPE html>",
            '<html lang="en">',
            "<head>",
            '<meta charset="utf-8">',
            '<meta name="viewport" content="width=device-width, initial-scale=1">',
            "<title>cobcrab: COBOL to Rust, checked against GnuCOBOL</title>",
            f"<style>{STYLE}</style>",
            "</head>",
            "<body>",
            "<!-- Generated by python -m cobcrab.web; do not edit. -->",
            "<h1>cobcrab</h1>",
            "<p>Point it at a COBOL estate: it assesses the code, pilots a port to"
            " Rust, scaffolds each program for an agent to translate, and gates"
            " the translation byte for byte against the original under GnuCOBOL"
            " 3.2. This page runs its numeric runtime in your browser, and shows"
            " what it found in AWS CardDemo.</p>",
            '<nav><a href="#try">Try the runtime</a><a href="#assessment">'
            'Assessment</a><a href="#cutover">Cutover</a>'
            '<a href="#bench">Silent fixes</a></nav>',
            '<section id="try">',
            "<h2>COBOL numbers, as GnuCOBOL stores them</h2>",
            "<p><code>cobol-decimal</code>, compiled to WebAssembly: the bytes a"
            " value takes in a picture, what a MOVE leaves in another, what a"
            f" numeric-edited picture prints. The same module answers all {cases:,}"
            " recorded GnuCOBOL MOVE and editing cases in the tests. A value"
            " that does not fit its picture is an error, as a VALUE clause"
            " would be.</p>",
            "<form>",
            *rows,
            "</form>",
            '<div id="answer" class="mono">loading the module...</div>',
            '<p class="note">GnuCOBOL 3.2 with <code>-std=ibm</code> on x86, not'
            " IBM Enterprise COBOL on z/OS. <code>-fsign=ebcdic</code> is how"
            " CardDemo's data is signed.</p>",
            "</section>",
            *reports,
            f"<script>{SCRIPT}</script>",
            "</body>",
            "</html>",
            "",
        ]
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.web", description=__doc__)
    parser.add_argument("--no-wasm", action="store_true", help="the page only")
    args = parser.parse_args(argv)
    WEB.mkdir(exist_ok=True)
    (WEB / "index.html").write_text(page())
    print(f"wrote {WEB / 'index.html'}")
    if not args.no_wasm:
        print(f"wrote {build_wasm()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
