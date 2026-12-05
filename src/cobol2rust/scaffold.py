"""R6: a Rust crate per batch program for a translator to fill in.

``generate`` writes, for one program of an estate:

- ``src/generated/`` (regenerated every time; never edited by hand):
  one record module per FILE SECTION, WORKING-STORAGE and LINKAGE record
  (``cobol2rust.records``); ``storage.rs``, which starts every record from
  the bytes GnuCOBOL gives it at the start of a run (probed by compiling the
  program's own DATA DIVISION with a PROCEDURE DIVISION that DISPLAYs
  ``FUNCTION HEX-OF`` of each record); ``files.rs``, the DD names and a
  constructor per file with its organization, access, record length and
  keys;
- ``src/lib.rs`` and ``src/main.rs`` (written once, then the translator's):
  a ``Program`` with one ``todo!()`` method per paragraph, each carrying
  its COBOL source and line range;
- ``tests/goldens.rs`` and ``tests/goldens.jsonl``: generated scenarios
  with what the GnuCOBOL build of the original did on each (``oracle``),
  replayed against the port: stdout, exit code and every output file must
  be equal byte for byte;
- ``BRIEF.md``: the program's files, records, paragraphs, blockers and
  hazards, and the rules of the translation.

A program the oracle cannot run (``ProgramSpec.blockers``) still gets its
scaffold, with no goldens and its blockers in the brief.

    python -m cobol2rust.scaffold new carddemo CBTRN02C --out rust/cbtrn02c
    python -m cobol2rust.scaffold goldens carddemo CBTRN02C --out rust/cbtrn02c
    python -m cobol2rust.scaffold check carddemo     # every batch program
"""

from __future__ import annotations

import argparse
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

from . import cobc, estate, oracle, program, records
from .copybook import Field, Item, Layout
from .program import FileSpec, ProgramSpec, Record

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "rust" / "cobol-record"
CARDDEMO = ROOT / "data" / "corpora" / "carddemo" / "app"
CARDDEMO_NOTICE = ROOT / "rust" / "cbact04c"  # its LICENSE and NOTICE
SCENARIOS = 24  # random scenarios besides the special ones
SEED = 6

_KEYWORDS = records._RUST_KEYWORDS


# --------------------------------------------------------------------------
# names
# --------------------------------------------------------------------------


def crate_name(name: str) -> str:
    return re.sub(r"[^a-z0-9_]", "_", name.lower())


def paragraph_method(name: str) -> str:
    """``1000-DALYTRAN-GET-NEXT`` to ``p1000_dalytran_get_next``."""

    if name == "(start)":
        return "start"
    method = re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")
    if method[0].isdigit():
        method = "p" + method
    return method + "_" if method in _KEYWORDS else method


def _ident(cobol: str) -> str:
    ident = re.sub(r"[^a-z0-9]+", "_", cobol.lower()).strip("_")
    if ident[0].isdigit():
        ident = "r" + ident
    return ident + "_" if ident in _KEYWORDS else ident


# --------------------------------------------------------------------------
# storage
# --------------------------------------------------------------------------


@dataclass
class Slot:
    """One record of the program as the scaffold stores it."""

    record: Record
    ident: str  # storage field, module and image file name
    view_of: str | None = None  # ident of the record whose bytes it shares
    module: str | None = None  # the generated record module, if typed
    why_raw: str | None = None  # why it has no typed accessors
    image: bytes | None = None  # its bytes at the start of a run
    length: int | None = None

    @property
    def type_path(self) -> str | None:
        if self.module is None:
            return None
        assert self.record.layout is not None
        return f"{self.ident}::{records.type_name(self.record.layout.name)}"


def slots(spec: ProgramSpec, sign: str) -> list[Slot]:
    out: list[Slot] = []
    seen: set[str] = set()
    for r in spec.records:
        ident = _ident(r.name)
        if r.name == "FILLER" or ident in seen:
            ident = f"{ident}_{r.line}"
        seen.add(ident)
        slot = Slot(r, ident)
        if r.layout is None:
            slot.why_raw = r.unsupported
        else:
            slot.length = r.layout.length
            try:
                slot.module = records.rust_module(r.layout, sign)
            except ValueError as error:
                slot.why_raw = str(error)
        out.append(slot)
    by_name = {s.record.name: s for s in out if s.record.name != "FILLER"}
    for s in out:
        layout = s.record.layout
        if layout is not None and layout.root.redefines:
            base = by_name.get(layout.root.redefines)
            if base is not None:
                s.view_of = base.ident
    # The records of one FD share its record area: the longest is the area.
    fds: dict[str, list[Slot]] = {}
    for s in out:
        if s.record.section == "FILE" and s.record.fd:
            fds.setdefault(s.record.fd, []).append(s)
    for group in fds.values():
        area = max(group, key=lambda s: s.length or 0)
        for s in group:
            if s is not area:
                s.view_of = area.ident
    return out


def probe_name(r: Record) -> str:
    """What the probe calls a record: a FILLER is renamed in place."""

    return f"F{r.line:05d}" if r.name == "FILLER" else r.name


def probe_source(spec: ProgramSpec, root: Path, names: list[str]) -> str:
    """The program's own source up to its PROCEDURE DIVISION, then one that
    DISPLAYs each record in hex. A FILLER ``01`` in the program's own source
    gets a name of the same width (``F`` and its line), so it can be shown."""

    lines = (root / spec.path).read_text(encoding="latin-1").splitlines()
    head = lines[: spec.procedure_line - 1]
    for r in spec.records:
        if r.name == "FILLER" and r.file == spec.path and probe_name(r) in names:
            i = r.line - 1
            head[i] = re.sub(r"\bFILLER\b", probe_name(r), head[i], count=1)
    body = ["       PROCEDURE DIVISION."]
    for name in names:
        body += [
            f"           DISPLAY '{name}='",
            f"               FUNCTION HEX-OF({name})",
        ]
    body.append("           GOBACK.")
    return "\n".join(head + body) + "\n"


def probe(
    spec: ProgramSpec, root: Path, work: Path, sign: str, items: list[Slot]
) -> str | None:
    """Fill in each slot's start-of-run image; None, or why it failed."""

    def probed(r: Record) -> bool:
        if r.section == "LINKAGE":
            return False
        if r.name == "FILLER":
            return r.file == spec.path
        return sum(t.record.name == r.name for t in items) == 1

    names = [probe_name(s.record) for s in items if probed(s.record)]
    if not names:
        return None
    work.mkdir(parents=True, exist_ok=True)
    source = work / f"{spec.name}-PROBE.cbl"
    source.write_text(probe_source(spec, root, names), encoding="latin-1")
    includes = tuple(
        arg for d in spec.include_dirs for arg in ("-I", str((root / d).resolve()))
    )
    flags = ("-std=ibm", *oracle.SIGN_FLAGS[sign], *includes)
    try:
        exe = oracle.compile_executable(work, "probe", [source], flags)
    except cobc.CobcMissing:
        return "cobc not found"
    except RuntimeError as error:
        errors = [line for line in str(error).splitlines() if "error:" in line]
        return "cobc rejects the DATA DIVISION: " + (
            errors[0].split("error:", 1)[1].strip() if errors else "see cobc"
        )
    ran = subprocess.run([str(exe)], cwd=work, capture_output=True, timeout=60)
    if ran.returncode != 0:
        return f"the probe exited {ran.returncode}"
    images: dict[str, bytes] = {}
    for line in ran.stdout.decode("latin-1").splitlines():
        name, _, hexed = line.partition("=")
        images[name] = bytes.fromhex(hexed.strip())
    by_ident = {s.ident: s for s in items}
    for s in items:
        if probed(s.record) and probe_name(s.record) in images:
            s.image = images[probe_name(s.record)]
    for s in items:
        if s.image is None and s.view_of and by_ident[s.view_of].image is not None:
            base = by_ident[s.view_of].image
            assert base is not None
            if s.length is not None and s.length <= len(base):
                s.image = base[: s.length]
    return None


def image_mismatches(items: list[Slot]) -> list[str]:
    """Records whose layout length is not the length cobc gives them."""

    return [
        f"{s.record.name} ({s.record.file}:{s.record.line}): layout "
        f"{s.length} bytes, cobc {len(s.image)}"
        for s in items
        if s.image is not None and s.length is not None and s.length != len(s.image)
    ]


# --------------------------------------------------------------------------
# Rust
# --------------------------------------------------------------------------


def _doc_where(r: Record) -> str:
    where = f"`{r.file}:{r.line}`"
    if r.section == "FILE":
        return f"{where}, FD {r.fd}"
    return f"{where}, {r.section}"


def _rust_bytes(value: bytes) -> str:
    return 'b"' + "".join(f"\\x{b:02x}" for b in value) + '"'


def storage_rs(spec: ProgramSpec, items: list[Slot]) -> str:
    parm_record = spec.using[0] if spec.takes_parm else None
    fields, inits, views = [], [], []
    for s in items:
        r = s.record
        if s.view_of:
            continue
        typed = s.type_path
        length = s.length if s.length is not None else (len(s.image or b"") or None)
        doc = f"    /// `01 {r.name}` ({_doc_where(r)})" + (
            f", {length} bytes." if length else "."
        )
        if s.why_raw:
            doc += f"\n    /// Raw bytes: {s.why_raw}."
        fields += [doc, f"    pub {s.ident}: {typed or 'Vec<u8>'},"]
        if r.section == "LINKAGE":
            if r.name == parm_record and length:
                source = f"&parm_area(parm, {length})"
            else:
                source = f"&[b' '; {length or 0}]"  # set by the caller
        elif s.image is not None:
            source = f'include_bytes!("images/{s.ident}.bin")'
        else:
            source = f'unprobed("{r.name}")'
        if typed:
            inits.append(
                f"            {s.ident}: {typed}::from_bytes({source})"
                '.expect("cobc\'s length"),'
            )
        else:
            inits.append(f"            {s.ident}: ({source}).to_vec(),")
    by_ident = {s.ident: s for s in items}
    for s in items:
        if not s.view_of:
            continue
        base = by_ident[s.view_of]
        r = s.record
        length = s.length or 0
        kind = "REDEFINES " + (base.record.name if r.section != "FILE" else "")
        what = (
            f"another record of FD {r.fd}"
            if r.section == "FILE"
            else f"`01 {r.name} {kind.strip()}`"
        )
        get = (
            f"self.{base.ident}.as_bytes()"
            if base.type_path
            else f"&self.{base.ident}[..]"
        )
        doc = (
            f"    /// `01 {r.name}` ({_doc_where(r)}): {what}, a view of the "
            f"first {length} bytes of `{base.ident}`."
        )
        if s.type_path is None or not length:
            views += [doc, f"    /// Raw bytes: {s.why_raw}.", ""]
            continue
        views += [
            doc,
            f"    pub fn {s.ident}(&self) -> {s.type_path} {{",
            f"        {s.type_path}::from_bytes(&{get}[..{length}])"
            '.expect("cobc\'s length")',
            "    }",
            "",
            f"    pub fn set_{s.ident}(&mut self, view: &{s.type_path}) {{",
        ]
        if base.type_path:
            views += [
                f"        let mut bytes = self.{base.ident}.as_bytes().to_vec();",
                f"        bytes[..{length}].copy_from_slice(view.as_bytes());",
                f"        self.{base.ident} = {base.type_path}::from_bytes(&bytes)"
                '.expect("same length");',
            ]
        else:
            views.append(
                f"        self.{base.ident}[..{length}]"
                ".copy_from_slice(view.as_bytes());"
            )
        views += ["    }", ""]
    uses = ["use super::records::*;"] if any(s.module for s in items) else []
    if parm_record:
        uses.append("use cobol_record::runtime::parm_area;")
    parm = "parm" if parm_record else "_parm"
    out = [
        f"//! The storage of {spec.name}: its FILE SECTION record areas,",
        "//! WORKING-STORAGE and LINKAGE, each starting from the bytes the",
        "//! GnuCOBOL build gives it (`images/`, probed under cobc).",
        "//!",
        "//! Generated by `cobol2rust.scaffold`; do not edit.",
        "",
        "#![allow(dead_code)]",
        "",
        *uses,
        "",
        "#[derive(Clone, Debug)]",
        "pub struct Storage {",
        *fields,
        "}",
        "",
        "/// A record whose start-of-run bytes the probe could not get.",
        "fn unprobed(name: &str) -> &'static [u8] {",
        '    panic!("the start-of-run bytes of {name} were not probed; see BRIEF.md")',
        "}",
        "",
        "impl Storage {",
        "    /// `parm`: the JCL PARM text, for a program run with one.",
        f"    pub fn new({parm}: &[u8]) -> Self {{",
        "        Storage {",
        *inits,
        "        }",
        "    }",
    ]
    if views:
        out += ["", *views[:-1]]
    out += ["}", ""]
    text = "\n".join(out)
    if "unprobed(" not in text.split("impl Storage")[1]:
        text = text.replace(
            "/// A record whose start-of-run bytes the probe could not get.\n"
            "fn unprobed(name: &str) -> &'static [u8] {\n"
            '    panic!("the start-of-run bytes of {name} were not probed; '
            'see BRIEF.md")\n}\n\n',
            "",
        )
    return text


_ACCESS = {"sequential": "Sequential", "random": "Random", "dynamic": "Random"}


def _dd_fields(spec: ProgramSpec) -> list[tuple[str, FileSpec]]:
    seen: dict[str, FileSpec] = {}
    for f in spec.files:
        seen.setdefault(f.dd, f)
    return [(_ident(dd), f) for dd, f in seen.items()]


def files_rs(spec: ProgramSpec) -> str:
    dds = _dd_fields(spec)
    uses = {"std::path::Path", "std::path::PathBuf"}
    makers: list[str] = []
    for f in spec.files:
        dd = _ident(f.dd)
        head = (
            f"/// `SELECT {f.select} ASSIGN TO {f.dd}` (`{f.file}:{f.line}`): "
            f"{f.organization.upper()}, ACCESS {f.access.upper()}"
        )
        if f.organization == "indexed" and f.key and f.record_len:
            uses.add("cobol_record::files::{Access, IndexedFile, Key}")
            keys = ", ".join(f"Key::new({k.offset}, {k.length})" for k in f.alternates)
            makers += [
                head
                + f", RECORD KEY {f.key.name}"
                + "".join(f", ALTERNATE KEY {k.name}" for k in f.alternates)
                + ".",
                f"pub fn {_ident(f.select)}(files: &Files) -> IndexedFile {{",
                "    IndexedFile::new(",
                f"        &files.{dd},",
                f"        {f.record_len},",
                f"        Access::{_ACCESS[f.access]},",
                f"        Key::new({f.key.offset}, {f.key.length}),",
                f"        &[{keys}],",
                "    )",
                "}",
                "",
            ]
        elif f.organization == "sequential" and f.record_len:
            uses.add("cobol_record::files::SequentialFile")
            makers += [
                head + ".",
                f"pub fn {_ident(f.select)}(files: &Files) -> SequentialFile {{",
                f"    SequentialFile::new(&files.{dd}, {f.record_len})",
                "}",
                "",
            ]
        else:
            why = "no key in its FD" if f.organization == "indexed" else "unsupported"
            makers += [
                "// " + head[4:] + f": no constructor ({why}; see BRIEF.md).",
                "",
            ]
    if dds:
        uses.add("cobol_record::files::assigned")
    use_lines = sorted(f"use {u};" for u in uses)
    out = [
        f"//! The files of {spec.name}: where each DD points, and a constructor",
        "//! per SELECT with its organization, access, record length and keys.",
        "//! An indexed file is read and written as its records in key order.",
        "//!",
        "//! Generated by `cobol2rust.scaffold`; do not edit.",
        "",
        "#![allow(dead_code)]",
        "",
        *use_lines,
        "",
        "/// The data sets, by DD name.",
        "#[derive(Clone, Debug)]",
        "pub struct Files {",
    ]
    for ident, f in dds:
        out += [f"    /// DD {f.dd}.", f"    pub {ident}: PathBuf,"]
    out += [
        "}",
        "",
        "impl Files {",
        "    /// Resolved as libcob resolves `ASSIGN TO name` (`DD_name`, ...).",
        "    pub fn assigned() -> Self {",
    ]
    if dds:
        out.append("        Files {")
        out += [f'            {i}: assigned("{f.dd}"),' for i, f in dds]
        out.append("        }")
    else:
        out.append("        Files {}")
    out += [
        "    }",
        "",
        "    /// Every DD a file of its name in `dir`.",
        f"    pub fn in_dir({'dir' if dds else '_dir'}: &Path) -> Self {{",
    ]
    if dds:
        out.append("        Files {")
        out += [f'            {i}: dir.join("{f.dd}"),' for i, f in dds]
        out.append("        }")
    else:
        out.append("        Files {}")
    out += ["    }", "}", ""]
    if makers:
        out += makers[:-1] if makers[-1] == "" else makers
        out.append("")
    return "\n".join(out)


def generated_mod_rs(spec: ProgramSpec, items: list[Slot]) -> tuple[str, str]:
    mods = sorted(s.ident for s in items if s.module)
    top = "\n".join(
        [
            f"//! Generated from `{spec.path}` by `cobol2rust.scaffold`; do not",
            "//! edit. Regenerate with `python -m cobol2rust.scaffold new`.",
            "",
            "pub mod files;",
            "pub mod records;",
            "pub mod storage;",
            "",
        ]
    )
    rec = "\n".join(
        [
            "//! One module per record, from `cobol2rust.records`.",
            "",
            *[f"pub mod {m};" for m in mods],
            "",
        ]
    )
    return top, rec


def _source_doc(lines: list[str]) -> list[str]:
    out = ["    /// ```text"]
    for line in lines:
        text = line.expandtabs(4).rstrip()[:72]
        out.append(f"    /// {text}".rstrip())
    out.append("    /// ```")
    return out


def lib_rs(spec: ProgramSpec) -> str:
    parm = f"PARM='{spec.parm}' at {spec.parm_where}" if spec.parm else "the JCL PARM"
    start = next((p for p in spec.paragraphs), None)
    begin = (
        f"{start.name}, {start.file}:{start.start}" if start else "the first statement"
    )
    out = [
        f"//! {spec.name}, ported to Rust from `{spec.path}`.",
        "//!",
        "//! Scaffolded by `cobol2rust.scaffold`: `BRIEF.md` says what to do,",
        "//! `src/generated/` holds the records, storage and files (regenerated,",
        "//! never edited), and `tests/goldens.rs` replays what the GnuCOBOL",
        "//! build of the original did. Each paragraph is a method below with",
        "//! its COBOL source; replace every `todo!()` with its translation.",
        "",
        "// The scaffold's stubs; remove once every paragraph is translated.",
        "#![allow(dead_code, unreachable_code, unused_variables, unused_mut)]",
        "",
        "pub mod generated;",
        "",
        "pub use cobol_record::runtime::{exit_code, Clock, Stop};",
        "pub use generated::files::Files;",
        "use generated::storage::Storage;",
        "use std::io::Write;",
        "",
        "/// The program: its output, clock, files and storage.",
        "pub struct Program<W: Write> {",
        "    out: W,",
        "    clock: Clock,",
        "    files: Files,",
        "    s: Storage,",
        "}",
        "",
        "impl<W: Write> Program<W> {",
        f"    /// `parm`: {parm}.",
        "    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {",
        "        Program {",
        "            out,",
        "            clock,",
        "            files,",
        "            s: Storage::new(parm),",
        "        }",
        "    }",
        "",
        f"    /// The run, from the PROCEDURE DIVISION (`{spec.path}:"
        f"{spec.procedure_line}`)",
        "    /// to GOBACK or STOP RUN; return RETURN-CODE (`i32`) if it is set.",
        "    pub fn run(&mut self) -> Result<(), Stop> {",
        f'        todo!("start at {begin}")',
        "    }",
        "",
        "    /// DISPLAY: the items' bytes, then a newline.",
        "    fn display(&mut self, items: &[&[u8]]) -> Result<(), Stop> {",
        "        cobol_record::runtime::display(&mut self.out, items)",
        "    }",
    ]
    for p in spec.paragraphs:
        where = f"{p.file}:{p.start}-{p.end}"
        title = (
            "Statements before the first paragraph"
            if p.name == "(start)"
            else f"`{p.name}`"
        )
        out += [
            "",
            f"    /// {title} (`{where}`).",
            "    ///",
            *_source_doc(p.text),
            f"    fn {paragraph_method(p.name)}(&mut self) -> Result<(), Stop> {{",
            f'        todo!("{p.name}, {where}")',
            "    }",
        ]
    out += ["}", ""]
    return "\n".join(out)


def main_rs(spec: ProgramSpec, crate: str) -> str:
    dds = ", ".join(f.dd for f in spec.files) or "none"
    return "\n".join(
        [
            f"//! `{crate} [PARM]`: {spec.name}, run as its JCL step runs it.",
            "//!",
            "//! Data sets are found as libcob finds them (`DD_name`, `dd_name`,",
            f"//! `name`, else a file of that name): {dds}. `COB_CURRENT_DATE`",
            "//! fixes the clock. The exit code is RETURN-CODE or the abend code.",
            "",
            f"use {crate}::{{exit_code, Clock, Files, Program}};",
            "use std::io::{self, BufWriter};",
            "",
            "fn main() {",
            "    let parm = std::env::args_os()",
            "        .nth(1)",
            "        .map(|p| p.to_string_lossy().into_owned())",
            "        .unwrap_or_default();",
            "    let result = {",
            "        let stdout = io::stdout();",
            "        let out = BufWriter::new(stdout.lock());",
            "        Program::new(parm.as_bytes(), Clock::from_env(), "
            "Files::assigned(), out).run()",
            "    };",
            "    if let Err(stop) = &result {",
            f'        eprintln!("{crate}: {{stop}}");',
            "    }",
            "    std::process::exit(exit_code(&result));",
            "}",
            "",
        ]
    )


def goldens_rs(spec: ProgramSpec, crate: str) -> str:
    outputs = [f.dd for f in oracle.outputs(spec)]
    return f"""\
//! Replays `goldens.jsonl`: generated scenarios with what the GnuCOBOL
//! build of the original {spec.name} did on each, recorded by
//! `python -m cobol2rust.scaffold goldens`. Stdout, the exit code (as the
//! shell sees it) and every output file ({", ".join(outputs) or "none"})
//! must be equal byte for byte.
//!
//! Generated by `cobol2rust.scaffold`; do not edit.

use {crate}::{{exit_code, Clock, Files, Program}};
use serde_json::Value;
use std::fs;
use std::panic::{{catch_unwind, AssertUnwindSafe}};

fn latin1(value: &Value) -> Option<Vec<u8>> {{
    value
        .as_str()
        .map(|s| s.chars().map(|c| c as u32 as u8).collect())
}}

fn replay(case: &Value) -> Vec<String> {{
    let name = case["name"].as_str().unwrap();
    let dir = std::env::temp_dir()
        .join(format!("{crate}_{{}}_{{name}}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (dd, data) in case["files"].as_object().unwrap() {{
        fs::write(dir.join(dd), latin1(data).unwrap()).unwrap();
    }}
    let clock = Clock::parse(case["now"].as_str().unwrap()).unwrap();
    let parm = case["parm"].as_str().unwrap_or("").as_bytes().to_vec();
    let mut stdout = Vec::new();
    let ran = catch_unwind(AssertUnwindSafe(|| {{
        Program::new(&parm, clock, Files::in_dir(&dir), &mut stdout).run()
    }}));
    let mut differences = Vec::new();
    match ran {{
        Err(_) => differences.push("the port panicked".to_string()),
        Ok(result) => {{
            if Some(&stdout) != latin1(&case["stdout"]).as_ref() {{
                differences.push("stdout".to_string());
            }}
            let code = i64::from(exit_code(&result) & 0xFF);
            if code != case["exit_code"].as_i64().unwrap() {{
                let cobc = &case["exit_code"];
                differences.push(format!("exit code {{code}}, cobc {{cobc}}"));
            }}
            for (dd, want) in case["outputs"].as_object().unwrap() {{
                if fs::read(dir.join(dd)).ok() != latin1(want) {{
                    differences.push(dd.clone());
                }}
            }}
        }}
    }}
    let _ = fs::remove_dir_all(&dir);
    differences
}}

#[test]
fn port_reproduces_the_recorded_gnucobol_runs() {{
    let text = include_str!("goldens.jsonl");
    let cases: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        !cases.is_empty(),
        "no goldens: python -m cobol2rust.scaffold goldens"
    );
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| {{
            let differences = replay(case);
            (!differences.is_empty())
                .then(|| format!("{{}}: {{}}", case["name"], differences.join(", ")))
        }})
        .collect();
    assert!(
        failed.is_empty(),
        "{{}} of {{}} scenarios differ:\\n{{}}",
        failed.len(),
        cases.len(),
        failed.join("\\n")
    );
}}
"""


def cargo_toml(crate: str, runtime: str, license: str | None) -> str:
    lines = [
        "[package]",
        f'name = "{crate}"',
        'version = "0.1.0"',
        'edition = "2021"',
    ]
    if license:
        lines.append(f'license = "{license}"')
    lines += [
        "publish = false",
        "",
        "[dependencies]",
        f'cobol-record = {{ path = "{runtime}" }}',
        "",
        "[dev-dependencies]",
        'serde_json = "1"',
        "",
        "# Its own workspace until it joins one.",
        "[workspace]",
        "",
    ]
    return "\n".join(lines)


# --------------------------------------------------------------------------
# the brief
# --------------------------------------------------------------------------


def brief_md(
    spec: ProgramSpec,
    items: list[Slot],
    probe_error: str | None,
    mismatches: list[str],
) -> str:
    out = [
        f"# {spec.name}: translation brief",
        "",
        f"Port `{spec.path}` to Rust in this crate, faithfully: the port must do",
        "what the GnuCOBOL 3.2 build of the original does (`-std=ibm`), byte for",
        "byte, defects included. `tests/goldens.rs` decides that; no reviewer",
        "and no model does.",
        "",
        "## Rules",
        "",
        "- Fill in `src/lib.rs`: `run` and one method per paragraph. Keep each",
        "  method's COBOL source comment; split or add helpers as you need.",
        "- Never edit `src/generated/` or `tests/goldens.*`; regenerate them with",
        f"  `python -m cobol2rust.scaffold new <estate> {spec.name} --out <here>`",
        "  and `... goldens ...`.",
        "- Numbers go through `cobol_record::cobol_decimal` (`Field`, `compute`,",
        "  `Store`), never floats. MOVE and arithmetic truncate high-order digits",
        "  unless the source says ROUNDED or ON SIZE ERROR.",
        "- Files go through `cobol_record::files`; status codes are GnuCOBOL's.",
        "- DISPLAY writes through `self.display`; FUNCTION CURRENT-DATE is",
        "  `self.clock.now()`; CALL 'CEE3ABD' is `Err(Stop::Abend(code))`.",
        "- Done when `cargo test`, `cargo clippy --all-targets -- -D warnings`",
        "  and `cargo fmt --check` pass. Never weaken a test to pass it; if the",
        "  port cannot match, say where and why.",
        "",
        "## Can the oracle run it",
        "",
    ]
    if spec.blockers:
        out += ["No. There are no goldens until these are resolved:", ""]
        out += [f"- {b}" for b in spec.blockers]
    else:
        out.append("Yes: `tests/goldens.jsonl` holds its recorded runs.")
    if probe_error:
        out += ["", f"The start-of-run bytes were not probed: {probe_error}."]
    if mismatches:
        out += ["", "Layout lengths that differ from cobc's:", ""]
        out += [f"- {m}" for m in mismatches]
    out += ["", "## Hazards", ""]
    if spec.hazards:
        out += [f"- {kind} at {where}: {why}" for kind, why, where in spec.hazards]
    else:
        out.append("None found.")
    out += ["", "## Interface", ""]
    if spec.takes_parm:
        found = (
            f"`{spec.parm}` at {spec.parm_where}" if spec.parm else "none in the JCL"
        )
        out.append(
            f"Run with a JCL PARM ({found}) passed as `{spec.using[0]}`:"
            " a halfword length, then the text."
        )
    elif spec.using:
        out.append(f"Called with USING {', '.join(spec.using)}.")
    else:
        out.append("No PARM and no USING.")
    if spec.calls:
        out.append("")
        out.append(f"CALLs: {', '.join(spec.calls)}.")
    out += [
        "",
        "## Files",
        "",
        "| SELECT | DD | Organization | Access | Opens | Record | Key | Status"
        " | Data in |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for f in spec.files:
        key = f"{f.key.name} ({f.key.offset}, {f.key.length})" if f.key else ""
        if f.alternates:
            key += "; alt " + ", ".join(
                f"{k.name} ({k.offset}, {k.length})" for k in f.alternates
            )
        out.append(
            f"| {f.select} | {f.dd} | {f.organization} | {f.access} | "
            f"{' '.join(sorted(f.opens))} | {f.record_len} | {key} | "
            f"{f.status or ''} | {', '.join(f.views)} |"
        )
    out += [
        "",
        "## Storage",
        "",
        "`self.s` in `src/lib.rs`; each record starts as cobc starts it.",
        "",
        "| Record | Where | Section | Bytes | Rust |",
        "| --- | --- | --- | --- | --- |",
    ]
    by_ident = {s.ident: s for s in items}
    for s in items:
        r = s.record
        length = s.length or (len(s.image) if s.image else "")
        if s.view_of:
            rust = f"`s.{s.ident}()`, a view of `{by_ident[s.view_of].ident}`"
        else:
            rust = f"`s.{s.ident}`"
        if s.why_raw:
            rust += f" (raw: {s.why_raw})"
        out.append(
            f"| {r.name} | {r.file}:{r.line} | {r.section} | {length} | {rust} |"
        )
    out += [
        "",
        "## Paragraphs",
        "",
        "| Paragraph | Lines | Method |",
        "| --- | --- | --- |",
    ]
    for p in spec.paragraphs:
        out.append(
            f"| {p.name} | {p.file}:{p.start}-{p.end} | `{paragraph_method(p.name)}` |"
        )
    out += [
        "",
        "## Commands",
        "",
        "```bash",
        "cargo test                                  # the goldens",
        "cargo clippy --all-targets -- -D warnings",
        "cargo fmt --check",
        "```",
        "",
    ]
    return "\n".join(out)


# --------------------------------------------------------------------------
# generate
# --------------------------------------------------------------------------


@dataclass
class Scaffold:
    spec: ProgramSpec
    out: Path
    crate: str
    slots: list[Slot]
    probe_error: str | None
    mismatches: list[str]
    goldens: int = 0
    skipped: list[str] = field(default_factory=list)  # scenarios that timed out


def _write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def _relative(target: Path, start: Path) -> str:
    try:
        return Path(os.path.relpath(target.resolve(), start.resolve())).as_posix()
    except ValueError:  # another drive
        return target.resolve().as_posix()


def rustfmt(paths) -> None:
    """Lay the generated Rust out as ``cargo fmt`` would, if rustfmt is
    installed (``mod.rs`` brings its modules along)."""

    tool = shutil.which("rustfmt")
    if tool is not None:
        subprocess.run([tool, "--edition", "2021", *map(str, paths)], check=True)


def generate(
    spec: ProgramSpec,
    root: Path,
    out: Path,
    sign: str = "ebcdic",
    license: str | None = None,
    notice: Path | None = None,
    work: Path | None = None,
) -> Scaffold:
    """Write the scaffold; the translator's files only if they are absent."""

    crate = crate_name(spec.name)
    items = slots(spec, sign)
    with tempfile.TemporaryDirectory() as tmp:
        probe_error = probe(spec, root, (work or Path(tmp)) / "probe", sign, items)
    mismatches = image_mismatches(items)
    gen = out / "src" / "generated"
    if gen.exists():
        shutil.rmtree(gen)
    top, rec = generated_mod_rs(spec, items)
    _write(gen / "mod.rs", top)
    _write(gen / "records" / "mod.rs", rec)
    for s in items:
        if s.module:
            _write(gen / "records" / f"{s.ident}.rs", s.module)
        if s.image is not None and not s.view_of and s.record.section != "LINKAGE":
            (gen / "images").mkdir(parents=True, exist_ok=True)
            (gen / "images" / f"{s.ident}.bin").write_bytes(s.image)
    _write(gen / "storage.rs", storage_rs(spec, items))
    _write(gen / "files.rs", files_rs(spec))
    _write(out / "tests" / "goldens.rs", goldens_rs(spec, crate))
    goldens = out / "tests" / "goldens.jsonl"
    if not goldens.exists():
        _write(goldens, "")
    _write(out / "BRIEF.md", brief_md(spec, items, probe_error, mismatches))
    owned = {
        out / "Cargo.toml": cargo_toml(crate, _relative(RUNTIME, out), license),
        out / "src" / "lib.rs": lib_rs(spec),
        out / "src" / "main.rs": main_rs(spec, crate),
    }
    written = [gen / "mod.rs", out / "tests" / "goldens.rs"]
    for path, text in owned.items():
        if not path.exists():
            _write(path, text)
            written.append(path)
    rustfmt(p for p in written if p.suffix == ".rs")
    if notice is not None:
        for name in ("LICENSE", "NOTICE"):
            if (notice / name).exists() and not (out / name).exists():
                shutil.copyfile(notice / name, out / name)
    return Scaffold(spec, out, crate, items, probe_error, mismatches)


# --------------------------------------------------------------------------
# scenarios
# --------------------------------------------------------------------------

_ID_WORDS = re.compile(
    r"(^|-)(ID|NUM|NO|KEY|CD|CODE|TYPE|CAT|ACCT|CARD|CUST|GROUP|SEQ)(-|$)"
)
_TEXT = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789     "


def zoned(value: int, digits: int, signed: bool, sign: str) -> bytes:
    text = f"{abs(value):0{digits}d}"[-digits:] if digits else ""
    if not signed or not text:
        return text.encode()
    last = int(text[-1])
    if sign == "ebcdic":
        ch = ("{ABCDEFGHI" if value >= 0 else "}JKLMNOPQR")[last]
    else:  # GnuCOBOL's ASCII convention: negative sets 0x40 over the digit
        ch = chr(0x30 + last + (0x40 if value < 0 else 0))
    return (text[:-1] + ch).encode("latin-1")


def packed(value: int, length: int, signed: bool) -> bytes:
    digits = 2 * length - 1
    text = f"{abs(value):0{digits}d}"[-digits:]
    nibble = ("C" if value >= 0 else "D") if signed else "F"
    return bytes.fromhex(text + nibble)


def binary(value: int, length: int, signed: bool) -> bytes:
    if not signed:
        value = abs(value)
    return value.to_bytes(length, "big", signed=signed)


def _items(layout: Layout) -> dict[str, Item]:
    found: dict[str, Item] = {}
    stack = [layout.root]
    while stack:
        item = stack.pop()
        found.setdefault(item.name, item)
        stack.extend(item.children)
    return found


def _literal(token: str) -> str | None:
    if token[:1] in "'\"" and token[-1:] == token[:1] and len(token) >= 2:
        return token[1:-1]
    if re.fullmatch(r"[+-]?\d+", token):
        return token
    return None


class Values:
    """Field values for generated records.

    Identifiers (fields named ``...-ID``, ``-CD``, ``-NUM`` and the like)
    come from small pools per kind and length, seeded with the program's own
    literals that fit, and prefer values already used in the scenario: files
    are filled driving files first, so a lookup file mostly holds the keys
    the driving records ask for. Items with 88 levels mostly take one of
    their condition values; everything else is random digits and text."""

    def __init__(self, rng: random.Random, sign: str, literals: list[str] = ()):
        self.rng = rng
        self.sign = sign
        self.literals = list(literals)
        self.pools: dict[tuple, list] = {}
        self.used: dict[tuple, list] = {}

    def _pool(self, key: tuple, make) -> object:
        if key not in self.pools:
            pool = [make() for _ in range(3)]
            if key[0] == "x":
                n = key[1]
                pool += [
                    lit.ljust(n).encode("latin-1")
                    for lit in self.literals
                    if 2 <= len(lit) <= n
                ]
            self.pools[key] = pool
        used = self.used.setdefault(key, [])
        if used and self.rng.random() < 0.75:
            value = self.rng.choice(used)
        else:
            value = self.rng.choice(self.pools[key])
            used.append(value)
        return value

    def number(self, f: Field) -> int:
        assert f.pic is not None
        digits = f.pic.int_digits + f.pic.scale
        if digits == 0:
            return 0
        if _ID_WORDS.search(f.base):
            return self._pool(  # type: ignore[return-value]
                ("n", digits), lambda: self.rng.randint(1, 10 ** min(digits, 6) - 1)
            )
        if self.rng.random() < 0.2:
            return 0
        value = self.rng.randint(0, 10 ** self.rng.randint(1, digits) - 1)
        if f.pic.signed and self.rng.random() < 0.3:
            value = -value
        return value

    def text(self, f: Field) -> bytes:
        n = f.length
        if _ID_WORDS.search(f.base):
            return self._pool(  # type: ignore[return-value]
                ("x", n),
                lambda: "".join(
                    self.rng.choice("0123456789") for _ in range(n)
                ).encode(),
            )
        if "DATE" in f.base and n == 10:
            y, m, d = (
                self.rng.randint(2018, 2026),
                self.rng.randint(1, 12),
                self.rng.randint(1, 28),
            )
            return f"{y:04d}-{m:02d}-{d:02d}".encode()
        used = self.rng.randint(0, n)
        body = "".join(self.rng.choice(_TEXT) for _ in range(used))
        return body.ljust(n).encode()

    def field(self, f: Field, item: Item | None) -> bytes:
        if item is not None and item.conditions and self.rng.random() < 0.7:
            values = [
                v
                for vs in item.conditions.values()
                for v in map(_literal, vs)
                if v is not None
            ]
            if values:
                v = self.rng.choice(values)
                if f.pic is None:
                    return v.encode("latin-1")[: f.length].ljust(f.length)
                return self.encode(f, int(v))
        if f.pic is None:
            return self.text(f)
        return self.encode(f, self.number(f))

    def encode(self, f: Field, value: int) -> bytes:
        assert f.pic is not None
        digits = f.pic.int_digits + f.pic.scale
        sign = -1 if value < 0 else 1
        value = sign * (abs(value) % 10**digits) if digits else 0
        if f.pic.usage == "comp-3":
            return packed(value, f.length, f.pic.signed)
        if f.pic.usage == "comp":
            return binary(value, f.length, f.pic.signed)
        return zoned(value, digits, f.pic.signed, self.sign)

    def record(self, layout: Layout, length: int) -> bytes:
        data = bytearray(b" " * length)
        filled = [False] * length
        items = _items(layout)
        for f in layout.fields():
            if f.kind == "group" or f.base == "FILLER":
                continue
            span = range(f.offset, min(f.offset + f.length, length))
            if any(filled[i] for i in span):
                continue  # a REDEFINES view of bytes already filled
            value = self.field(f, items.get(f.base))
            data[span.start : span.stop] = value[: len(span)]
            for i in span:
                filled[i] = True
        return bytes(data)


def _data_layout(spec: ProgramSpec, f: FileSpec) -> Layout | None:
    """The layout a file's data is read with: a WORKING-STORAGE record it
    is read into (or written from) of its length, else its FD's longest."""

    for name in f.views:
        r = spec.record(name)
        if r and r.layout and r.layout.length == f.record_len:
            return r.layout
    fd = [
        r.layout
        for r in spec.records
        if r.section == "FILE" and r.fd == f.select and r.layout
    ]
    return max(fd, key=lambda lay: lay.length, default=None)


def _file_data(spec: ProgramSpec, f: FileSpec, values: Values, count: int) -> bytes:
    layout = _data_layout(spec, f)
    assert f.record_len is not None
    rows: dict[bytes, bytes] = {}
    alternates: set[bytes] = set()
    # A file without a key still has records that name themselves: its
    # first field is unique, so (say) no transaction id is posted twice.
    first = next(
        (x for x in layout.fields() if x.kind != "group" and x.base != "FILLER"),
        None,
    ) if layout else None  # fmt: skip
    seen: set[bytes] = set()
    for _ in range(count * 4):
        if len(rows) >= count:
            break
        row = (
            values.record(layout, f.record_len)
            if layout
            else bytes(values.rng.choice(_TEXT.encode()) for _ in range(f.record_len))
        )
        if f.key is None:
            own = row[first.offset : first.offset + first.length] if first else b""
            if own and own in seen:
                continue
            seen.add(own)
            rows[len(rows).to_bytes(4, "big")] = row
            continue
        key = row[f.key.offset : f.key.offset + f.key.length]
        alts = [row[k.offset : k.offset + k.length] for k in f.alternates]
        if key in rows or any(a in alternates for a in alts):
            continue
        rows[key] = row
        alternates.update(alts)
    return b"".join(rows[k] for k in sorted(rows))


@dataclass
class Scenario:
    name: str
    files: dict[str, bytes]
    parm: str = ""
    now: str = oracle.NOW


def scenarios(spec: ProgramSpec, sign: str, count: int = SCENARIOS, seed: int = SEED):
    """Every input empty; each input missing in turn; then random ones.
    Files read in sequence drive the run and are filled first; files read
    by key are lookups and get more records, mostly with the keys used."""

    inputs = sorted(
        (f for f in oracle.inputs(spec) if f.record_len),
        key=lambda f: f.access != "sequential",
    )
    parm = spec.parm or ""
    rng = random.Random(f"{spec.name}-{seed}")

    def fill(driving: int) -> dict[str, bytes]:
        values = Values(rng, sign, spec.literals)
        sizes = {
            f.dd: driving if f.access == "sequential" else 3 * driving for f in inputs
        }
        files = {f.dd: _file_data(spec, f, values, sizes[f.dd]) for f in inputs}
        return {f.dd: files[f.dd] for f in spec.files if f.dd in files}

    out = [Scenario("empty", {f.dd: b"" for f in inputs}, parm)]
    for missing in inputs:
        files = fill(3)
        del files[missing.dd]
        out.append(Scenario(f"missing-{missing.dd}", files, parm))
    for n in range(count):
        out.append(Scenario(f"random-{n:03d}", fill(rng.randint(1, 8)), parm))
    return out


# --------------------------------------------------------------------------
# goldens
# --------------------------------------------------------------------------


def _latin1(data: bytes | None) -> str | None:
    return None if data is None else data.decode("latin-1")


def record_goldens(
    spec: ProgramSpec,
    root: Path,
    out: Path,
    work: Path,
    sign: str = "ebcdic",
    count: int = SCENARIOS,
) -> tuple[int, list[str]]:
    """Run every scenario under the oracle; write ``tests/goldens.jsonl``."""

    build = oracle.build(spec, root, work / "build", sign=sign)
    lines, skipped = [], []
    for scenario in scenarios(spec, sign, count):
        try:
            ran = oracle.run(
                build,
                scenario.files,
                work / "runs" / scenario.name,
                parm=scenario.parm,
                now=scenario.now,
                timeout=30,
            )
        except subprocess.TimeoutExpired:
            skipped.append(scenario.name)
            continue
        case = {
            "name": scenario.name,
            "parm": scenario.parm,
            "now": scenario.now,
            "files": {dd: _latin1(d) for dd, d in scenario.files.items()},
            "stdout": _latin1(ran.stdout),
            "exit_code": ran.exit_code & 0xFF,
            "outputs": {dd: _latin1(d) for dd, d in ran.outputs.items()},
        }
        lines.append(json.dumps(case, sort_keys=True))
    _write(out / "tests" / "goldens.jsonl", "\n".join(lines) + "\n" if lines else "")
    return len(lines), skipped


# --------------------------------------------------------------------------
# check every batch program
# --------------------------------------------------------------------------


def batch_programs(scanned: estate.Estate) -> list[str]:
    """Programs without EXEC CICS, EXEC SQL, IMS or MQ."""

    return sorted(p.name for p in scanned.programs if not p.kinds)


@dataclass
class Row:
    name: str
    paragraphs: int
    records: int
    raw: int
    probe_error: str | None
    mismatches: list[str]
    built: bool
    goldens: int | None  # None: the oracle cannot run it
    blockers: list[str]
    skipped: list[str]


def cargo_build(crate: Path, target: Path) -> tuple[bool, str]:
    done = subprocess.run(
        ["cargo", "build", "--quiet", "--all-targets"],
        cwd=crate,
        env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        capture_output=True,
        text=True,
    )
    return done.returncode == 0, done.stderr[-3000:]


def check(root: Path, work: Path, sign: str = "ebcdic", count: int = SCENARIOS):
    scanned = estate.load(root)
    rows = []
    for name in batch_programs(scanned):
        spec = program.of(scanned, name)
        out = work / "crates" / crate_name(name)
        made = generate(spec, root, out, sign, work=work / "probe" / name)
        goldens, skipped = None, []
        if not spec.blockers:
            goldens, skipped = record_goldens(
                spec, root, out, work / "oracle" / name, sign, count
            )
        built, log = cargo_build(out, work / "target")
        if not built:
            print(f"{name}: cargo build failed\n{log}", file=sys.stderr)
        rows.append(
            Row(
                name,
                len(spec.paragraphs),
                len(made.slots),
                sum(1 for s in made.slots if s.why_raw),
                made.probe_error,
                made.mismatches,
                built,
                goldens,
                spec.blockers,
                skipped,
            )
        )
    return rows


def report(rows: list[Row]) -> str:
    out = [
        "| Program | Paragraphs | Records (raw) | Probe | Builds | Goldens |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for r in rows:
        probe_state = (
            "failed" if r.probe_error else "mismatch" if r.mismatches else "ok"
        )
        goldens = "blocked" if r.goldens is None else str(r.goldens)
        out.append(
            f"| {r.name} | {r.paragraphs} | {r.records} ({r.raw}) | {probe_state} | "
            f"{'yes' if r.built else 'no'} | {goldens} |"
        )
    return "\n".join(out)


def _estate_root(name: str) -> Path:
    return CARDDEMO if name == "carddemo" else Path(name)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobol2rust.scaffold")
    sub = parser.add_subparsers(dest="command", required=True)
    for command in ("new", "goldens"):
        p = sub.add_parser(command)
        p.add_argument("estate", help="carddemo, or an estate's root directory")
        p.add_argument("program")
        p.add_argument("--out", type=Path, required=True)
        p.add_argument("--sign", default="ebcdic", choices=sorted(oracle.SIGN_FLAGS))
        p.add_argument("--work", type=Path)
    p = sub.add_parser("check")
    p.add_argument("estate")
    p.add_argument("--sign", default="ebcdic", choices=sorted(oracle.SIGN_FLAGS))
    p.add_argument("--work", type=Path)
    args = parser.parse_args(argv)
    root = _estate_root(args.estate)
    carddemo = args.estate == "carddemo"
    with tempfile.TemporaryDirectory() as tmp:
        work = args.work or Path(tmp)
        if args.command == "check":
            print(report(check(root, work, args.sign)))
            return 0
        spec = program.load(root, args.program)
        if args.command == "new":
            made = generate(
                spec,
                root,
                args.out,
                args.sign,
                license="Apache-2.0" if carddemo else None,
                notice=CARDDEMO_NOTICE if carddemo else None,
                work=work,
            )
            print(f"{args.out}: {len(spec.paragraphs)} paragraphs, "
                  f"{len(made.slots)} records")  # fmt: skip
            if spec.blockers:
                print("blocked: " + "; ".join(spec.blockers))
            return 0
        count, skipped = record_goldens(spec, root, args.out, work, args.sign)
        print(f"{count} goldens" + (f", timed out: {skipped}" if skipped else ""))
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
