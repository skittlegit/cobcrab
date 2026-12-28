"""R6: a Rust crate per batch program for a translator to fill in.

``generate`` writes, for one program of an estate:

- ``src/generated/`` (regenerated every time; never edited by hand):
  one record module per FILE SECTION, WORKING-STORAGE and LINKAGE record
  (``cobcrab.records``); ``storage.rs``, which starts every record from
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

    python -m cobcrab.scaffold new carddemo CBTRN02C --out rust/cbtrn02c
    python -m cobcrab.scaffold goldens carddemo CBTRN02C --out rust/cbtrn02c
    python -m cobcrab.scaffold check carddemo     # every batch program
"""

from __future__ import annotations

import argparse
import functools
import os
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
from dataclasses import dataclass, field
from pathlib import Path

from . import (
    bms,
    cics,
    cobc,
    copybook,
    cover,
    estate,
    ims,
    online,
    oracle,
    program,
    records,
    scenarios,
    sql,
    units,
)
from .program import FileSpec, ParagraphSpec, ProgramSpec, Record

ROOT = Path(__file__).resolve().parents[2]
RUNTIME = ROOT / "rust" / "cobol-record"
CICS_RUNTIME = ROOT / "rust" / "cobol-cics"  # the CICS model, for online programs
SQL_RUNTIME = ROOT / "rust" / "cobol-sql"  # the model of Db2, for batch programs
IMS_RUNTIME = ROOT / "rust" / "cobol-ims"  # the model of IMS
CARDDEMO = ROOT / "data" / "corpora" / "carddemo" / "app"
CARDDEMO_NOTICE = ROOT / "rust" / "cbact04c"  # its LICENSE and NOTICE


@dataclass(frozen=True)
class Known:
    """An estate ``scripts/fetch_corpora.sh`` fetches, whose ports are in
    ``rust/``: they keep its licence, whose text and notice are in one."""

    title: str
    root: Path
    license: str
    notice: Path


ESTATES = {
    "carddemo": Known("AWS CardDemo", CARDDEMO, "Apache-2.0", CARDDEMO_NOTICE),
    "cbsa": Known(
        "IBM CBSA",
        ROOT / "data" / "corpora" / "cbsa",
        "EPL-2.0",
        ROOT / "rust" / "getcompy",
    ),
}


def known(root: Path) -> str | None:
    """The name of the estate at ``root``, if it is one of those."""

    return next((name for name, e in ESTATES.items() if e.root == root), None)


def has(root: Path, name: str) -> bool:
    """Whether the source of the program is under ``root``."""

    return any(root.rglob(f"{name}.[cC][bB][lL]"))


def estate_of(name: str) -> str:
    """Which of those has the program."""

    for known_as, e in ESTATES.items():
        if has(e.root, name):
            return known_as
    raise ValueError(f"no program {name} in {', '.join(ESTATES)}")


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


def paragraph_methods(spec: ProgramSpec) -> list[tuple[ParagraphSpec, str]]:
    """Each paragraph with its method. COBOL lets two paragraphs share a
    name if nothing refers to it (COACTVWC's 0000-MAIN-EXIT); the second
    one's method gets a number."""

    seen: dict[str, int] = {}
    out = []
    for p in spec.paragraphs:
        method = paragraph_method(p.name)
        seen[method] = n = seen.get(method, 0) + 1
        out.append((p, f"{method}_{n}" if n > 1 else method))
    return out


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
                s.view_of = base.view_of or base.ident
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


def probe_name(spec: ProgramSpec, r: Record) -> str:
    """What the probe calls a record: a FILLER, or one of two of a name (no
    statement can tell them apart), is renamed in place."""

    alike = [t for t in spec.records if t.name == r.name]
    unnamed = r.name == "FILLER" or len(alike) > 1 and len(r.name) >= 6
    return f"F{r.line:05d}" if unnamed and r.file == spec.path else r.name


def probe_source(spec: ProgramSpec, root: Path, names: list[str]) -> str:
    """The program's own source up to its PROCEDURE DIVISION, then one that
    DISPLAYs each record in hex. A FILLER ``01`` in the program's own source
    gets a name of the same width (``F`` and its line), so it can be shown;
    so does one whose name another has."""

    lines = (
        spec.translated.source
        if spec.translated
        else (root / spec.path).read_text(encoding="latin-1")
    ).splitlines()
    head = lines[: spec.procedure_line - 1]
    for r in spec.records:
        name = probe_name(spec, r)
        if name != r.name and name in names:
            i = r.line - 1
            called = rf"(?<![\w-]){re.escape(r.name)}(?![\w-])"
            head[i] = re.sub(called, f"{name:{len(r.name)}}", head[i], count=1)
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
        if probe_name(spec, r) != r.name:
            return True
        return sum(t.record.name == r.name for t in items) == 1

    names = [probe_name(spec, s.record) for s in items if probed(s.record)]
    if not names:
        return None
    work.mkdir(parents=True, exist_ok=True)
    source = work / f"{spec.name}-PROBE.cbl"
    text = probe_source(spec, root, names)
    if spec.online:  # a commarea's OCCURS DEPENDING ON EIBCALEN
        text = re.sub(
            r"(\bLINKAGE\s+SECTION\s*\.)", r"\1 COPY DFHEIBLK.", text, count=1
        )
    dirs = [(root / d).resolve() for d in spec.include_dirs]
    dirs = [d for d in dirs if d.is_dir()]  # not of a copybook of the CICS model
    includes = tuple(arg for d in dirs for arg in ("-I", str(d)))
    if spec.translated:
        sql.source_files(spec.translated, spec.name, dirs, work.resolve())
        includes = ("-I", str(work.resolve() / "copy"), *sql.FLAGS)
    made = work.resolve() / "maps"  # the copybooks a build makes of BMS maps
    for file in sorted({r.file for r in spec.records}):
        if Path(file).suffix.lower() in estate.MAPSET_SUFFIXES:
            made.mkdir(exist_ok=True)
            name, copy = bms.symbolic((root / file).read_text(encoding="latin-1"))
            (made / f"{name}.cpy").write_text(copy, encoding="latin-1")
            includes = ("-I", str(made), *includes)
    source.write_text(text, encoding="latin-1")
    if spec.online:  # DFHAID, DFHBMSCA: the CICS model's copybooks
        includes += ("-I", str(cics.CICS))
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
        if probed(s.record) and probe_name(spec, s.record) in images:
            s.image = images[probe_name(spec, s.record)]
    for s in items:
        if s.image is None and s.view_of and by_ident[s.view_of].image is not None:
            base = by_ident[s.view_of].image
            assert base is not None
            if s.length is not None and s.length <= len(base):
                s.image = base[: s.length]
    for s in items:
        # HEX-OF shows an OCCURS DEPENDING ON record at its length now; past
        # it cobc has the low-values it starts storage without a VALUE with.
        layout = s.record.layout
        if s.image is not None and layout and copybook.varies(layout.root):
            s.image = s.image.ljust(layout.length, b"\0")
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
        redefined = r.layout.root.redefines if r.layout else base.record.name
        what = (
            f"another record of FD {r.fd}"
            if r.section == "FILE"
            else f"`01 {r.name} REDEFINES {redefined}`"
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
        "//! Generated by `cobcrab.scaffold`; do not edit.",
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


def _extra_files(spec: ProgramSpec) -> list[tuple[str, str, str, str]]:
    """``Files`` fields besides the DDs: (name, doc, in a run, in ``dir``)."""

    extra = []
    if spec.modelled:
        extra.append(
            (
                "calls",
                f"The call log of {', '.join(spec.modelled)} (`cobol_record::"
                "runtime::CallLog`), where the oracle's models log each call:"
                " `COBCRAB_CALLS` when the gate runs the port, else none.",
                'std::env::var_os("COBCRAB_CALLS").map(PathBuf::from)',
                f'Some(dir.join("{oracle.CALL_LOG}"))',
            )
        )
    if spec.sysin:
        extra.append(
            (
                "sysin",
                "What ACCEPT ... FROM SYSIN reads (`cobol_record::runtime::"
                "Sysin`): standard input in a run, as libcob reads it.",
                "None",
                f'Some(dir.join("{oracle.SYSIN}"))',
            )
        )
    if spec.ims and not spec.online:
        extra.append(
            (
                "faults",
                "The DL/I calls that are to fail, a line each (`GNP 2 AO`), if the"
                " gate or a golden has any: no such file in a run.",
                f'Some(assigned("{ims.FAULTS}"))',
                f'Some(dir.join("{ims.FAULTS}"))',
            )
        )
    return extra


def files_rs(spec: ProgramSpec) -> str:
    dds = _dd_fields(spec)
    uses = {"std::path::Path"}
    if dds or _extra_files(spec):
        uses.add("std::path::PathBuf")
    makers: list[str] = []
    for f in spec.files:
        dd = _ident(f.dd)
        if f.organization in {"table", "segment", "gsam"}:
            continue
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
        elif f.organization == "sequential" and f.record_len and f.varying:
            uses.add("cobol_record::files::SequentialFile")
            low, high, item = f.varying
            makers += [
                head + f", RECORD IS VARYING IN SIZE FROM {low} TO {high}",
                f"/// DEPENDING ON {item}: write with `write_varying(record, len)`.",
                f"pub fn {_ident(f.select)}(files: &Files) -> SequentialFile {{",
                f"    SequentialFile::varying(&files.{dd}, {low}, {f.record_len})",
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
    if spec.tables and not spec.online:
        uses.add("cobol_sql::Database")
        makers += _database(spec)
    if spec.ims and not spec.online:
        uses.add("cobol_ims::Ims")
        makers += _region(spec)
    use_lines = sorted(f"use {u};" for u in uses)
    out = [
        f"//! The files of {spec.name}: where each DD points, and a constructor",
        "//! per SELECT with its organization, access, record length and keys.",
        "//! An indexed file is read and written as its records in key order.",
        "//!",
        "//! Generated by `cobcrab.scaffold`; do not edit.",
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
    extra = _extra_files(spec)
    for name, doc, _, _ in extra:
        out += [f"    /// {line}" for line in textwrap.wrap(doc, 72)]
        out.append(f"    pub {name}: Option<PathBuf>,")
    out += [
        "}",
        "",
        "impl Files {",
        "    /// Resolved as libcob resolves `ASSIGN TO name` (`DD_name`, ...).",
        "    pub fn assigned() -> Self {",
    ]
    if dds or extra:
        out.append("        Files {")
        out += [f'            {i}: assigned("{f.dd}"),' for i, f in dds]
        out += [f"            {name}: {run}," for name, _, run, _ in extra]
        out.append("        }")
    else:
        out.append("        Files {}")
    out += [
        "    }",
        "",
        "    /// Every DD a file of its name in `dir`.",
        f"    pub fn in_dir({'dir' if dds or extra else '_dir'}: &Path) -> Self {{",
    ]
    if dds or extra:
        out.append("        Files {")
        out += [f'            {i}: dir.join("{f.dd}"),' for i, f in dds]
        out += [f"            {name}: {test}," for name, _, _, test in extra]
        out.append("        }")
    else:
        out.append("        Files {}")
    out += ["    }", "}", ""]
    if makers:
        out += makers[:-1] if makers[-1] == "" else makers
        out.append("")
    return "\n".join(out)


def _database(spec: ProgramSpec) -> list[str]:
    assert spec.sql is not None
    text = sql.definitions(spec.sql.tables)
    return [
        "/// The Db2 tables, as the estate's DDL defines them.",
        f'pub const TABLES: &str = "\\\n{text}";',
        "",
        "/// The database: each table is the file of its rows (none: the table",
        "/// is stopped), read here and written back when this is dropped.",
        "pub fn database(files: &Files) -> Database {",
        "    let path = |name: &str| match name {",
        *[f'        "{t.dd}" => files.{_ident(t.dd)}.clone(),' for t in spec.tables],
        '        other => unreachable!("table {other}"),',
        "    };",
        '    Database::open(TABLES, &path).expect("the tables")',
        "}",
        "",
    ]


def _region(spec: ProgramSpec) -> list[str]:
    assert spec.ims is not None
    dds = [f.dd for f in spec.files if f.organization in {"segment", "gsam"}]
    return [
        f"/// The region, database and PCBs, from `{spec.ims.where}`",
        f"/// and the PSB {spec.ims.psb}.",
        f'pub const REGION: &str = "\\\n{spec.ims.definition}";',
        "",
        "/// The database: each segment type is a file, read here and written back",
        "/// when this is dropped; so is what a GSAM PCB wrote.",
        "pub fn ims(files: &Files) -> Ims {",
        "    let path = |name: &str| match name {",
        *[f'        "{dd}" => files.{_ident(dd)}.clone(),' for dd in dds],
        "        _ => files.faults.clone().unwrap_or_default(),",
        "    };",
        '    Ims::open(REGION, &path).expect("the database")',
        "}",
        "",
    ]


def generated_mod_rs(spec: ProgramSpec, items: list[Slot]) -> tuple[str, str]:
    mods = sorted(s.ident for s in items if s.module)
    top = "\n".join(
        [
            f"//! Generated from `{spec.path}` by `cobcrab.scaffold`; do not",
            "//! edit. Regenerate with `python -m cobcrab.scaffold new`.",
            "",
            "pub mod files;",
            "pub mod records;",
            "pub mod storage;",
            "pub mod units;",
            "",
        ]
    )
    rec = "\n".join(
        [
            "//! One module per record, from `cobcrab.records`.",
            "",
            *[f"pub mod {m};" for m in mods],
            "",
        ]
    )
    return top, rec


@functools.lru_cache(maxsize=4)
def estate_units(root: Path) -> tuple[units.UnitClass, ...]:
    """The estate's unit classes (one estate scan, kept for every program)."""

    return tuple(units.classes(estate.load(root)))


def units_rs(spec: ProgramSpec, items: list[Slot], classes, crate: str) -> str:
    """One type per unit class of the program's record items, and typed
    accessors on the records for each item of a class."""

    unit_of = units.unit_of(list(classes))
    members: dict[int, list[tuple[Slot, str]]] = {}
    for s in items:
        if s.module is None or s.record.layout is None:
            continue
        seen: set[str] = set()
        for f in s.record.layout.fields():
            if f.kind != "numeric" or f.pic is None or f.subscripts:
                continue
            if records._is_filler(f) or f.base in seen:
                continue
            seen.add(f.base)
            c = unit_of.get(units.Item(s.record.file, f.line, f.base))
            if c is not None:
                members.setdefault(id(c), []).append((s, f.base))
    named: list[tuple[units.UnitClass, str]] = []
    taken: set[str] = set()
    for c in classes:
        if id(c) not in members:
            continue
        name = records.type_name(c.name)
        if name in taken:
            name = f"{name}At{c.items[0].line}"
        taken.add(name)
        named.append((c, name))
    lib = crate.replace("-", "_")
    out = [
        f"//! Unit classes of {spec.name}'s numeric items, from `cobcrab.units`.",
        "//! Generated by `cobcrab.scaffold`; do not edit.",
        "//!",
        "//! Items the estate's programs add, subtract, compare or move into one",
        "//! another share a class, and each class here is a type",
        "//! (`cobol_record::units`). `x_unit()` and `set_x_unit()` read and set",
        "//! an item as its class; `Unit::add`, `subtract` and `compare` take two",
        "//! values of one class, so mixing classes does not compile. A product",
        "//! or quotient goes through the fields (`.0`).",
    ]
    if len(named) >= 2:
        first, second = named[0][1], named[1][1]
        out += [
            "//!",
            f"//! For instance, two `{first}` values add:",
            "//!",
            "//! ```",
            "//! use cobol_record::cobol_decimal::Store;",
            "//! use cobol_record::units::Unit;",
            f"//! use {lib}::generated::units::{{{first}, {second}}};",
            f"//! fn post(total: &mut {first}, amount: &{first}) {{",
            "//!     total.add(amount, Store::TRUNCATE).unwrap();",
            "//! }",
            "//! ```",
            "//!",
            f"//! but adding a `{second}` to a `{first}` does not compile:",
            "//!",
            "//! ```compile_fail",
            "//! use cobol_record::cobol_decimal::Store;",
            "//! use cobol_record::units::Unit;",
            f"//! use {lib}::generated::units::{{{first}, {second}}};",
            f"//! fn post(total: &mut {first}, amount: &{second}) {{",
            "//!     total.add(amount, Store::TRUNCATE).unwrap();",
            "//! }",
            "//! ```",
        ]
    out += ["", "#![allow(dead_code)]", ""]
    if named:
        out += ["use cobol_record::RecordError;", "", "use super::records;", ""]
    for c, name in named:
        here = [f"`{b}`" for _, b in members[id(c)]]
        elsewhere = len(c.items) - len(here)
        doc = textwrap.wrap(
            f"The unit of `{c.name}`: {', '.join(here)} here"
            + (f", and {elsewhere} more item(s) in the estate" if elsewhere > 0 else "")
            + f"; {len(c.links)} link(s) in all.",
            72,
        )
        out += ["cobol_record::unit! {"]
        out += [f"    /// {line}" for line in doc]
        out += [f"    pub struct {name};", "}", ""]
    by_slot: dict[str, list[tuple[str, str]]] = {}
    paths: dict[str, str] = {}
    for c, name in named:
        for s, base in members[id(c)]:
            by_slot.setdefault(s.ident, []).append((base, name))
            paths[s.ident] = s.type_path or ""
    for ident, fields in by_slot.items():
        out += [f"impl records::{paths[ident]} {{"]
        for base, name in fields:
            method = records.method_name(base)
            out += [
                f"    /// `{base}` as a [`{name}`].",
                f"    pub fn {method}_unit(&self) -> Result<{name}, RecordError> {{",
                f"        self.{method}().map({name})",
                "    }",
                "",
                f"    /// `MOVE value TO {base}`, a value of its class.",
                f"    pub fn set_{method}_unit(&mut self, value: &{name}) {{",
                f"        self.set_{method}(&value.0)",
                "    }",
                "",
            ]
        out[-1:] = ["}", ""]
    return "\n".join(out)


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
        "//! Scaffolded by `cobcrab.scaffold`: `BRIEF.md` says what to do,",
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
        *(["use cobol_sql::Database;"] if spec.sql else []),
        *(["use cobol_ims::Ims;"] if spec.ims else []),
        "pub use generated::files::Files;",
        "use generated::storage::Storage;",
        "use std::io::Write;",
        "",
        "/// The program: its output, clock, files"
        + (", database" if spec.translated else "")
        + " and storage.",
        "pub struct Program<W: Write> {",
        "    out: W,",
        "    clock: Clock,",
        "    files: Files,",
        *(["    db: Database,"] if spec.sql else []),
        *(["    ims: Ims,"] if spec.ims else []),
        "    s: Storage,",
        "}",
        "",
        "impl<W: Write> Program<W> {",
        f"    /// `parm`: {parm}.",
        "    pub fn new(parm: &[u8], clock: Clock, files: Files, out: W) -> Self {",
        "        Program {",
        "            out,",
        "            clock,",
        *(["            db: generated::files::database(&files),"] if spec.sql else []),
        *(["            ims: generated::files::ims(&files),"] if spec.ims else []),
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
    for p, method in paragraph_methods(spec):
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
            f"    fn {method}(&mut self) -> Result<(), Stop> {{",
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
    outputs = oracle.output_names(spec)
    return f"""\
//! Replays `goldens.jsonl`: generated scenarios with what the GnuCOBOL
//! build of the original {spec.name} did on each, recorded by
//! `python -m cobcrab.scaffold goldens`. Stdout, the exit code (as the
//! shell sees it) and every output file ({", ".join(outputs) or "none"})
//! must be equal byte for byte.
//!
//! Generated by `cobcrab.scaffold`; do not edit.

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
        "no goldens: python -m cobcrab.scaffold goldens"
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


def cargo_toml(
    crate: str,
    runtime: str,
    license: str | None,
    cics_runtime: str | None = None,
    linked: dict[str, str] | None = None,
    sql_runtime: str | None = None,
    ims_runtime: str | None = None,
) -> str:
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
        *([f'cobol-cics = {{ path = "{cics_runtime}" }}'] if cics_runtime else []),
        *([f'cobol-sql = {{ path = "{sql_runtime}" }}'] if sql_runtime else []),
        *([f'cobol-ims = {{ path = "{ims_runtime}" }}'] if ims_runtime else []),
        *[f'{name} = {{ path = "{path}" }}' for name, path in (linked or {}).items()],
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
        f"  `python -m cobcrab.scaffold new <estate> {spec.name} --out <here>`",
        "  and `... goldens ...`.",
        "- Numbers go through `cobol_record::cobol_decimal` (`Field`, `compute`,",
        "  `Store`), never floats. MOVE and arithmetic truncate high-order digits",
        "  unless the source says ROUNDED or ON SIZE ERROR.",
        "- A MOVE between numeric DISPLAY items copies bytes, whatever they hold:",
        "  `target.move_x(&mut source.y_stored())` (and put a signed source back",
        "  with `set_y_stored` when the pictures differ). Reading a value",
        "  (`x()`, a `Field`) is for arithmetic and comparisons only.",
        "- Arithmetic and comparisons on numeric items go through their unit",
        "  classes (`src/generated/units.rs`): `x_unit()`, `set_x_unit()` and",
        "  `cobol_record::units::Unit` (`add`, `subtract`, `compare`). A class",
        "  is what the estate's code adds, compares or moves together; mixing",
        "  two does not compile. A product or quotient (COMPUTE with `*`, `/`)",
        "  uses the fields, `.0`.",
        "- INITIALIZE of a record is its `initialize()`; READ into an FD area",
        "  is `file.read(record.as_bytes_mut())`.",
        "- Files go through `cobol_record::files`; status codes are GnuCOBOL's.",
        "- DISPLAY writes through `self.display`; FUNCTION CURRENT-DATE is",
        "  `self.clock.now()`; CALL 'CEE3ABD' is `Err(Stop::Abend(code))`.",
        "- A MOVE of an alphanumeric item to a numeric one is",
        "  `cobol_record::cobol_decimal::move_alphanumeric(bytes, &mut field)`.",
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
        out.append(
            "Yes: `tests/goldens.jsonl` holds its recorded runs. `COVERAGE.md`"
            " says which paragraphs and statements of the original they run;"
            " no golden checks the statements it lists, so translate those with"
            " extra care. Passing the goldens is not the end: `cobcrab.gate`"
            " also runs the port on scenarios it has never seen and on the"
            " estate's own data."
        )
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
    elif spec.ims:
        out.append(f"Run in an IMS region, USING {', '.join(spec.using)}: see DL/I.")
    elif spec.using:
        out.append(f"Called with USING {', '.join(spec.using)}.")
    else:
        out.append("No PARM and no USING.")
    if spec.calls:
        out.append("")
        out.append(f"CALLs: {', '.join(spec.calls)}.")
    for call in spec.modelled:
        out += [
            "",
            f"{call} is not COBOL. The oracle runs a COBOL model of it"
            f" (`routines/{call}.cbl`, which cites the original it models), and"
            f" the model logs each call: `{call}|` and its arguments' bytes in"
            f" hex, a line per call, in `{oracle.CALL_LOG}`. The goldens"
            " compare that log like an output file. Translate the routine from"
            " its model into the port, and log each call before it runs with"
            " `CallLog::new(files.calls.clone()).log(...)`, which does nothing"
            " outside the gate.",
        ]
    if spec.sysin:
        out += [
            "",
            f"ACCEPTs from SYSIN: {', '.join(spec.sysin)}. libcob reads a line"
            " of standard input per ACCEPT and MOVEs it to the item (a single"
            " space at the end of the input): `Sysin::open(files.sysin"
            ".as_deref())?.accept(item)`. The goldens give it as the `SYSIN`"
            " input; the gate's shadow run takes the JCL's in-stream data.",
        ]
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
    for p, method in paragraph_methods(spec):
        out.append(f"| {p.name} | {p.file}:{p.start}-{p.end} | `{method}` |")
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


def sql_md(spec: ProgramSpec) -> str:
    """What the brief adds for a program with EXEC SQL."""

    assert spec.sql is not None
    on = "self.cics" if spec.online else "self.db"
    out = f"""
## EXEC SQL

The original's EXEC SQL runs on `cobol-sql`, a model of Db2 for z/OS that
says what of it is there; the port runs on the same one. `{on}.sql(text,
hosts, into)` runs a statement: `text` as below, a `?` for each host
variable, with those it reads in `hosts` and those it sets in `into`, in
order, each its item's bytes as the type below (`Host::char(bytes)`,
`Into::char(bytes)`, `varchar`, `smallint`, `integer`,
`decimal(bytes, digits, scale)`; a VARCHAR's bytes are its group's, the
halfword length first). It returns SQLCODE. A host variable keeps what it
had when the row is not there, or the statement fails.

"""
    if spec.online:
        out += """- The SQLCA is `self.cics.sqlca()`: `code()`, `errm()` (the 72 bytes
  of SQLERRM), `errd(n)`, `state()`; the program's INITIALIZE of it is not
  modelled, and none is needed: every statement sets it.
- A program that ends its task commits, one that abends rolls back, and
  SYNCPOINT does as it says; `self.cics` does all three.
- `CALL 'DSNTIAC'` is `self.cics.dsntiac(length, area)`: the four bytes from the
  item the original passes as the length on, whatever the item's own size, and the
  halfword the message area starts with. It gives the return code; if that is 0,
  `self.cics.dsntiac_text()` is what the area then has.
"""
    else:
        out += """- The SQLCA is `self.db.db.sqlca`: `code()`, `errm()` (the 72 bytes of
  SQLERRM), `errd(n)`, `state()`.
- The database commits and writes its tables when `Program` is dropped.
"""
    out += """- After a statement RETURN-CODE is 0, whatever it was before.

| At | Statement | Reads | Sets |
| --- | --- | --- | --- |
"""
    types = spec.sql.types
    for s in spec.sql.statements:
        hosts, into = (
            ", ".join(f"{h} {types[h]}" for h in names) for names in (s.hosts, s.into)
        )
        out += f"| {s.file}:{s.line} | `{s.text}` | {hosts} | {into} |\n"
    return out


def ims_md(spec: ProgramSpec) -> str:
    """What the brief adds for a program with DL/I."""

    assert spec.ims is not None
    p = spec.ims
    if spec.online:
        return f"""
## DL/I

The original's EXEC DLI runs on `cobol-ims`, a model of IMS, as part of the CICS
region (`cobol_cics::psb` says how); the port runs on the same one. The PSB is
{p.psb}, its database's segments {" and ".join(s.name for s in p.segments)}.

- `SCHD PSB(..) NODHABEND` is `self.cics.schd(psb)`, `TERM` `self.cics.term()`.
- Any other is `self.cics.dli(name, pcb, &[path], area)?`: `path` a
  `cobol_cics::Ssa` for each SEGMENT, `Ssa::all(name)`, or `Ssa::of(name, key)`
  with WHERE; `area` the bytes of the INTO or FROM.
- Each returns DIBSTAT. A status IBM does not give the program is an abend, `Err`.
- SYNCPOINT and TERM end the unit of work and the PSB. XCTL and LINK keep it.
"""
    out = f"""
## DL/I

The original's DL/I runs on `cobol-ims`, a model of IMS that says what of it is
there; the port runs on the same one, `self.ims`. The JCL runs it in a
{"BMP" if p.bmp else "batch (DLI)"} region with the PSB {p.psb}. Its PCBs, by number:

| PCB | Database | PROCOPT | The program's |
| ---: | --- | --- | --- |
"""
    for n, q in enumerate(p.pcbs, 1):
        using = spec.using[n - 1] if n <= len(spec.using) else "not given"
        name = q.dbd.name if q.dbd else "the I/O PCB"
        out += f"| {n} | {name} | {q.procopt} | {using} |\n"
    out += """
- `CALL 'CBLTDLI' USING function pcb area ssa` is `self.ims.call(function, n,
  mask, area, Some(ssa))?`, each the item's own bytes, the mask the whole
  LINKAGE record of PCB `n`; an ISRT to a GSAM PCB has no SSA (`None`).
  Fill each mask with `self.ims.pcb(n, mask)` before the first statement.
- `EXEC DLI` is `self.ims.command(name, n, &[path], area)?`, `path` a
  `cobol_ims::Ssa`: `Ssa::all(segment)`, or `Ssa::of(segment, key)` with WHERE
  (`Ssa::past` where it says `>`).
  It returns DIBSTAT. CHKP and ROLB have PCB 0, no path and no area.
- `Err(code)` is an abend: `Stop::Abend(code)`. The model has backed out.
- The database is written when `Program` is dropped, whatever RETURN-CODE is.
"""
    if p.table:
        out += "\n| Command | Options |\n| --- | --- |\n"
        for line in p.table:
            _, name, *options = line.split("\t")
            out += f"| {name} | {', '.join(f'`{o}`' for o in options)} |\n"
    return out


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
    _write(gen / "units.rs", units_rs(spec, items, estate_units(root), crate))
    _write(gen / "files.rs", files_rs(spec))
    _write(
        out / "tests" / "goldens.rs",
        online.goldens_rs(spec, crate) if spec.online else goldens_rs(spec, crate),
    )
    goldens = out / "tests" / "goldens.jsonl"
    if not goldens.exists():
        _write(goldens, "")
    brief = brief_md(spec, items, probe_error, mismatches)
    if spec.online:
        brief += online.brief_md(spec)
    if spec.sql:
        brief += sql_md(spec)
    if spec.ims:
        brief += ims_md(spec)
    _write(out / "BRIEF.md", brief)
    cics_runtime = _relative(CICS_RUNTIME, out) if spec.online else None
    owned = {
        out / "Cargo.toml": cargo_toml(
            crate,
            _relative(RUNTIME, out),
            license,
            cics_runtime,
            # The ports of the programs it CALLs and LINKs to, next to it.
            {
                crate_name(n): f"../{crate_name(n)}"
                for n in sorted({*spec.linked, *spec.links})
            },
            _relative(SQL_RUNTIME, out) if spec.sql and not spec.online else None,
            _relative(IMS_RUNTIME, out) if spec.ims and not spec.online else None,
        ),
        out / "src" / "lib.rs": online.lib_rs(spec) if spec.online else lib_rs(spec),
        out / "src" / "main.rs": (
            online.main_rs(spec, crate) if spec.online else main_rs(spec, crate)
        ),
    }
    written = [gen / "mod.rs", gen / "units.rs", out / "tests" / "goldens.rs"]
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
# goldens
# --------------------------------------------------------------------------


@dataclass
class Recorded:
    goldens: int
    skipped: list[str]  # timed out under cobc
    explored: cover.Explored
    trace_differs: list[str]  # the traced build did something else: a bug


def _differs(a: oracle.Outcome, g: oracle.Golden) -> bool:
    return (a.stdout, a.exit_code & 0xFF, a.outputs) != (
        g.stdout,
        g.exit_code,
        g.outputs,
    )


def coverage_md(spec: ProgramSpec, recorded: Recorded) -> str:
    e = recorded.explored
    r = e.report
    out = [
        f"# What the goldens cover in {spec.name}",
        "",
        "Measured on the original under GnuCOBOL (`cobc -ftraceall`), over the",
        f"{recorded.goldens} goldens: {recorded.goldens - len(e.added)} generated "
        f"from the layouts and {len(e.added)} added by",
        f"exploring ({e.runs} mutated runs; a run is added when it takes a path",
        "no earlier one took). The port is checked only where a golden goes.",
        "",
        f"- Paragraphs entered: {r.entered} of the {r.paragraphs} reachable ones"
        + (f" ({len(r.dead)} dead: {', '.join(r.dead)})" if r.dead else "")
        + ".",
        f"- Statements run: {r.covered} of {r.statements} "
        f"(the generated goldens alone: {e.base_report.covered}).",
    ]
    if spec.comparisons:
        landed: dict[tuple[str, str], list[str]] = {}
        for where, op, how in e.boundaries:
            landed.setdefault((where, op), []).append(how)
        out += [
            "",
            "## Comparisons on input data",
            "",
            "Branch coverage cannot tell `<` from `<=`; these goldens put each",
            "comparison of input fields on its boundary (equal, one below, one",
            "above, negative zero) while it runs:",
            "",
        ]
        for c in spec.comparisons:
            other = c.other.field.name if c.other else repr(c.literal)
            hows = ", ".join(landed.get((c.where, c.op), [])) or "**none**"
            out.append(f"- {c.where}: `{c.field.field.name} {c.op} {other}`: {hows}")
    if r.unentered:
        out += ["", "## Paragraphs no golden enters", ""]
        out += [f"- {u}" for u in r.unentered]
    if r.missed:
        out += [
            "",
            "## Statements no golden runs",
            "",
            "No golden checks these, so translate them with extra care. Most",
            "are branches for I/O failures (an OPEN or a READ that fails",
            "other than at end of file or on a missing key), which no input",
            "file can cause under cobc.",
            "",
        ]
        for file, line in r.missed:
            p = spec.paragraph_at(file, line)
            text = p.text[line - p.start][6:72].strip() if p else ""
            where = f" ({p.name})" if p else ""
            out.append(f"- {file}:{line}{where}: `{text}`")
    return "\n".join(out) + "\n"


def record_goldens(
    spec: ProgramSpec,
    root: Path,
    out: Path,
    work: Path,
    sign: str = "ebcdic",
    count: int = scenarios.SCENARIOS,
    budget: int = cover.BUDGET,
) -> Recorded:
    """Generate scenarios, explore for more, record what the original does
    on each: ``tests/goldens.jsonl`` and ``COVERAGE.md``."""

    base = scenarios.scenarios(spec, sign, count)
    explored = cover.explore(spec, root, work / "explore", base, sign, budget)
    build = oracle.build(spec, root, work / "build", sign=sign)
    goldens, skipped = oracle.record(build, base + explored.added, work / "runs")
    oracle.write_goldens(out / "tests" / "goldens.jsonl", goldens)
    differs = [
        g.name
        for g in goldens
        if g.name in explored.outcomes and _differs(explored.outcomes[g.name], g)
    ]
    recorded = Recorded(len(goldens), skipped, explored, differs)
    _write(out / "COVERAGE.md", coverage_md(spec, recorded))
    return recorded


# --------------------------------------------------------------------------
# check every batch program
# --------------------------------------------------------------------------


def batch_programs(scanned: estate.Estate) -> list[str]:
    """Programs without EXEC CICS or MQ."""

    kinds = ([], ["SQL"], ["DLI"])
    return sorted(p.name for p in scanned.programs if p.kinds in kinds)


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
    recorded: Recorded | None = None


def cargo_build(crate: Path, target: Path) -> tuple[bool, str]:
    done = subprocess.run(
        ["cargo", "build", "--quiet", "--all-targets"],
        cwd=crate,
        env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        capture_output=True,
        text=True,
    )
    return done.returncode == 0, done.stderr[-3000:]


def check(
    root: Path, work: Path, sign: str = "ebcdic", count: int = scenarios.SCENARIOS
):
    scanned = estate.load(root)
    rows = []
    for name in batch_programs(scanned):
        spec = program.of(scanned, name)
        if spec.online:  # CALLed by CICS programs only: their model runs it
            continue
        out = work / "crates" / crate_name(name)
        made = generate(spec, root, out, sign, work=work / "probe" / name)
        recorded = None
        if not spec.blockers:
            recorded = record_goldens(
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
                recorded.goldens if recorded else None,
                spec.blockers,
                recorded.skipped if recorded else [],
                recorded,
            )
        )
    return rows


def report(rows: list[Row]) -> str:
    out = [
        "| Program | Paragraphs | Records (raw) | Probe | Builds | Goldens "
        "| Paragraphs entered | Statements run |",
        "| --- | ---: | --- | --- | --- | ---: | ---: | ---: |",
    ]
    for r in rows:
        probe_state = (
            "failed" if r.probe_error else "mismatch" if r.mismatches else "ok"
        )
        goldens = "blocked" if r.goldens is None else str(r.goldens)
        entered = ran = ""
        if r.recorded:
            c, b = r.recorded.explored.report, r.recorded.explored.base_report
            entered = f"{c.entered}/{c.paragraphs}"
            ran = f"{b.covered} → {c.covered} of {c.statements}"
        out.append(
            f"| {r.name} | {r.paragraphs} | {r.records} ({r.raw}) | {probe_state} | "
            f"{'yes' if r.built else 'no'} | {goldens} | {entered} | {ran} |"
        )
    return "\n".join(out)


def _estate_root(name: str) -> Path:
    return ESTATES[name].root if name in ESTATES else Path(name)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="cobcrab.scaffold")
    sub = parser.add_subparsers(dest="command", required=True)
    for command in ("new", "goldens"):
        p = sub.add_parser(command)
        p.add_argument("estate", help="carddemo, cbsa or an estate's root directory")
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
    ours = ESTATES.get(args.estate)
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
                license=ours.license if ours else None,
                notice=ours.notice if ours else None,
                work=work,
            )
            print(f"{args.out}: {len(spec.paragraphs)} paragraphs, "
                  f"{len(made.slots)} records")  # fmt: skip
            if spec.blockers:
                print("blocked: " + "; ".join(spec.blockers))
            return 0
        if spec.online:
            count, reached = online.record_goldens(
                estate.load(root), spec, args.out, work, args.sign
            )
            print(f"{count} golden sessions; {reached.line()}")
            return 0
        done = record_goldens(spec, root, args.out, work, args.sign)
        print(
            f"{done.goldens} goldens ({len(done.explored.added)} found exploring); "
            f"{done.explored.report.line()}"
            + (f"; timed out: {done.skipped}" if done.skipped else "")
        )
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
