"""Generate Rust record types from copybooks and check them against cobc.

``rust_module`` turns a copybook layout into a Rust module: a ``Spec`` table
(every item occurrence with offset, length, picture, REDEFINES views and
copybook line), a ``Layout`` with any view selectors, and a record struct
with one typed getter and one MOVE-semantics setter per named item. The
module depends only on the ``cobol-record`` crate.

``cobol_dump`` writes the matching cobc program: it reads a data file
through the same copybook and DISPLAYs every live item as
``record|name|hex[|display|value]``, the format ``Layout::dump`` prints on
the Rust side, so the two can be compared line by line.

    python -m cobcrab.records sample      # regenerate the committed sample
    python -m cobcrab.records carddemo    # check every CardDemo data file
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from decimal import Decimal
from pathlib import Path

from cobcrab import cobc
from cobcrab.copybook import Field, Layout, parse

ROOT = Path(__file__).resolve().parents[2]
SIGN_STYLE = {"ascii": "SignStyle::Ascii", "ebcdic": "SignStyle::Ebcdic"}
_USAGE = {"display": "Usage::Display", "comp-3": "Usage::Comp3", "comp": "Usage::Comp"}
_RUST_KEYWORDS = set(
    "as async await break const continue crate dyn else enum extern false fn for "
    "gen if impl in let loop match mod move mut pub ref return self static struct "
    "super trait true try type unsafe use where while abstract become box do final "
    "macro override priv typeof unsized virtual yield".split()
)
_DUMP_VALUE_SCALE = 9  # DUMP-V is S9(18)V9(9) COMP-3


@dataclass(frozen=True)
class SelectorSpec:
    """Which member of a REDEFINES set is live, keyed on a discriminator."""

    field: str
    cases: dict[str, str]


# --------------------------------------------------------------------------
# names
# --------------------------------------------------------------------------


def method_name(cobol: str) -> str:
    name = cobol.lower().replace("-", "_")
    if name[0].isdigit():
        name = "f_" + name
    return name + "_" if name in _RUST_KEYWORDS else name


def type_name(cobol: str) -> str:
    name = "".join(part.capitalize() for part in cobol.lower().split("-"))
    return "R" + name if name[0].isdigit() else name


def _const_name(cobol: str) -> str:
    return method_name(cobol).rstrip("_").upper()


def _is_filler(f: Field) -> bool:
    return f.base == "FILLER"


def _picture_text(f: Field) -> str:
    if f.kind == "group":
        return "group"
    if f.edited:
        return f"PIC {f.edited}"
    if f.pointer:
        return "POINTER"
    if f.floating:
        return f.floating
    if f.pic is None:
        return f"PIC X({f.length})" + (" JUSTIFIED" if f.justified else "")
    return "PIC " + f.pic.clause()


# --------------------------------------------------------------------------
# selectors
# --------------------------------------------------------------------------


def _members(layout: Layout, base: str) -> list[str]:
    """The redefined item ``base`` and every item that REDEFINES it."""

    def search(item):
        names = [c.name for c in item.children]
        if base in names:
            return [base] + [c.name for c in item.children if c.redefines == base]
        for child in item.children:
            found = search(child)
            if found:
                return found
        return None

    found = search(layout.root)
    if not found or len(found) < 2:
        raise ValueError(f"{base} is not a redefined item of {layout.name}")
    return found


def _check_selectors(layout: Layout, selectors: dict[str, SelectorSpec]) -> None:
    names = {f.base for f in layout.fields()}
    for base, selector in selectors.items():
        if selector.field not in names:
            raise ValueError(f"selector field {selector.field} not in {layout.name}")
        members = _members(layout, base)
        for value, member in selector.cases.items():
            if member not in members:
                raise ValueError(f"{member} ({value!r}) is not a member of {base}")


def _guards(
    layout: Layout, selectors: dict[str, SelectorSpec], f: Field
) -> list[str] | None:
    """COBOL conditions under which ``f`` is live; None if it never is."""

    conditions = []
    for view in f.views:
        for base, selector in selectors.items():
            if view in _members(layout, base):
                values = [v for v, m in selector.cases.items() if m == view]
                if not values:
                    return None
                conditions.append(
                    " OR ".join(f"{selector.field} = '{v}'" for v in values)
                )
    return conditions


# --------------------------------------------------------------------------
# Rust
# --------------------------------------------------------------------------


def _kind(f: Field) -> str:
    if f.kind == "group":
        return "Kind::Group"
    if f.edited:
        return f'Kind::Edited("{f.edited}")'
    if f.pointer:
        return "Kind::Pointer"
    if f.floating:
        return "Kind::Float"
    if f.pic is None:
        return "Kind::Justified" if f.justified else "Kind::Alnum"
    p = f.pic
    return (
        f"Kind::Numeric(Pic::new({p.int_digits}, {p.scale}, "
        f"{'true' if p.signed else 'false'}, {_USAGE[p.usage]})"
        ".with_sign_style(SIGN))"
    )


def _str_list(items) -> str:
    return "&[" + ", ".join(f'"{i}"' for i in items) + "]"


def _imports(fields: list[Field], selectors: bool, sign: str) -> list[str]:
    numeric = any(f.kind == "numeric" for f in fields)
    edited = any(f.edited and not _is_filler(f) for f in fields)
    lines = []
    if numeric:
        lines.append("use cobol_record::cobol_decimal::{Field, Pic, SignStyle, Usage};")
    elif edited:
        lines.append("use cobol_record::cobol_decimal::Field;")
    names = ["Kind", "Layout", "RecordError"] + (["Selector"] if selectors else [])
    names.append("Spec")
    if any(_zoned(f) for f in fields) or edited:
        names.append("Stored")
    lines.append(f"use cobol_record::{{{', '.join(names)}}};")
    if numeric:
        lines += ["", f"const SIGN: SignStyle = {SIGN_STYLE[sign]};"]
    return lines


def _zoned(f: Field) -> bool:
    return f.kind == "numeric" and f.pic is not None and f.pic.usage == "display"


def _redefining(item) -> set[str]:
    names = {item.name} if item.redefines else set()
    for child in item.children:
        names |= _redefining(child)
    return names


def _initialize(layout: Layout, fields: list[Field]) -> list[str]:
    """``INITIALIZE`` of the whole record: every elementary item but FILLER
    and those in a REDEFINES view, numeric to zero, the rest to spaces."""

    views = _redefining(layout.root)
    out = [
        "",
        f"    /// `INITIALIZE {layout.name}`: numeric items to zero (edited ones",
        "    /// to zero edited), the others to spaces; FILLER and REDEFINES",
        "    /// views keep their bytes.",
        *["    /// POINTER items to NULL."] * any(f.pointer for f in fields),
        "    pub fn initialize(&mut self) {",
    ]
    for index, f in enumerate(fields):
        if f.kind != "group" and not _is_filler(f) and not views & set(f.views):
            out.append(
                f"        cobol_record::initialize(&mut self.bytes, &SPECS[{index}]);"
            )
    return out + ["    }"]


def rust_module(
    layout: Layout,
    sign: str,
    selectors: dict[str, SelectorSpec] | None = None,
) -> str:
    selectors = selectors or {}
    _check_selectors(layout, selectors)
    fields = layout.fields()
    struct = type_name(layout.name)
    # A big screen's table is past the size clippy wants in a `const`.
    allow = ", clippy::large_const_arrays" if len(fields) > 150 else ""
    out: list[str] = [
        f"//! `01 {layout.name}` from `{layout.source}`.",
        "//!",
        "//! Generated by `cobcrab.records`; do not edit.",
        "",
        f"#![allow(dead_code{allow})]",
        "",
        *_imports(fields, bool(selectors), sign),
        "",
        "/// Every item occurrence, in record order.",
        # A `const`, not a `static`: Kani (X3) reads a static's values as
        # unknowns, and then builds every picture's store path for one MOVE.
        f"pub const SPECS: [Spec; {len(fields)}] = [",
    ]
    for f in fields:
        out += [
            "    Spec {",
            f'        name: "{f.name}",',
            f"        offset: {f.offset},",
            f"        len: {f.length},",
            f"        kind: {_kind(f)},",
            f"        views: {_str_list(f.views)},",
            f"        line: {f.line},",
            "    },",
        ]
    out += ["];", ""]
    out += [
        "pub static LAYOUT: Layout = Layout {",
        f'    name: "{layout.name}",',
        f"    len: {layout.length},",
        "    specs: &SPECS,",
        "    selectors: &[",
    ]
    for base, selector in selectors.items():
        cases = ", ".join(f'("{v}", "{m}")' for v, m in selector.cases.items())
        out += [
            "        Selector {",
            f'            field: "{selector.field}",',
            f"            members: {_str_list(_members(layout, base))},",
            f"            cases: &[{cases}],",
            "        },",
        ]
    out += ["    ],", "};", ""]

    length = layout.length
    out += [
        f"/// `01 {layout.name}` (`{layout.source}:{layout.root.line}`), "
        f"{length} bytes.",
        "#[derive(Clone, Debug, PartialEq, Eq)]",
        f"pub struct {struct} {{",
        f"    bytes: [u8; {length}],",
        "}",
        "",
        f"impl Default for {struct} {{",
        "    fn default() -> Self {",
        "        Self::spaces()",
        "    }",
        "}",
        "",
        f"impl {struct} {{",
        f"    pub const LEN: usize = {length};",
        "",
        "    /// A record of spaces.",
        "    pub fn spaces() -> Self {",
        "        Self {",
        f"            bytes: [b' '; {length}],",
        "        }",
        "    }",
        "",
        "    pub fn from_bytes(bytes: &[u8]) -> Result<Self, RecordError> {",
        "        let bytes = bytes.try_into().map_err(|_| RecordError::Length {",
        "            expected: Self::LEN,",
        "            got: bytes.len(),",
        "        })?;",
        "        Ok(Self { bytes })",
        "    }",
        "",
        "    pub fn as_bytes(&self) -> &[u8] {",
        "        &self.bytes",
        "    }",
        "",
        "    /// The record area itself, e.g. for a READ into it.",
        "    pub fn as_bytes_mut(&mut self) -> &mut [u8] {",
        "        &mut self.bytes",
        "    }",
    ]
    out += _initialize(layout, fields)

    groups: dict[str, list[tuple[int, Field]]] = defaultdict(list)
    for index, f in enumerate(fields):
        if not _is_filler(f):
            groups[f.base].append((index, f))
    lines_of: dict[str, set[int]] = defaultdict(set)
    for f in fields:
        lines_of[f.base].add(f.line)
    for base, entries in groups.items():
        if len(lines_of[base]) > 1:
            at = ", ".join(str(line) for line in sorted(lines_of[base]))
            out += [
                "",
                f"    // `{base}` is defined twice (`{layout.source}`, lines {at}):",
                "    // no accessors; read and write its bytes.",
            ]
            continue
        out += _accessors(layout, base, entries)
    out += ["}", ""]
    return "\n".join(out)


def _accessors(
    layout: Layout, base: str, entries: list[tuple[int, Field]]
) -> list[str]:
    first = entries[0][1]
    method = method_name(base)
    numeric = first.kind == "numeric"
    doc = f"    /// `{base}` {_picture_text(first)} (`{layout.source}:{first.line}`)"
    dims = len(first.subscripts)
    if dims == 0:
        index = f"&SPECS[{entries[0][0]}]"
        params = ""
        pre: list[str] = []
    else:
        sizes = [max(f.subscripts[d] for _, f in entries) for d in range(dims)]
        table = [i for i, _ in sorted(entries, key=lambda e: e[1].subscripts)]
        const = _const_name(base)
        strides = [1] * dims
        for d in range(dims - 2, -1, -1):
            strides[d] = strides[d + 1] * sizes[d + 1]
        terms = " + ".join(
            f"(i{d + 1} - 1) * {strides[d]}" if strides[d] != 1 else f"i{d + 1} - 1"
            for d in range(dims)
        )
        params = ", " + ", ".join(f"i{d + 1}: usize" for d in range(dims))
        pre = [f"        let spec = &SPECS[Self::{const}[{terms}]];"]
        index = "spec"
        doc += f", subscripts from 1 (OCCURS {' x '.join(map(str, sizes))})"
    lines = [""]
    if dims:
        lines += [
            f"    const {_const_name(base)}: [usize; {len(table)}] = "
            f"[{', '.join(map(str, table))}];",
            "",
        ]
    if numeric:
        lines += [
            doc + ".",
            f"    pub fn {method}(&self{params}) -> Result<Field, RecordError> {{",
            *pre,
            f"        cobol_record::numeric(&self.bytes, {index})",
            "    }",
            "",
            f"    /// `MOVE value TO {base}`.",
            f"    pub fn set_{method}(&mut self{params}, value: &Field) {{",
            *pre,
            f"        cobol_record::set_numeric(&mut self.bytes, {index}, value)",
            "    }",
        ]
    else:
        lines += [
            doc + ".",
            f"    pub fn {method}(&self{params}) -> &[u8] {{",
            *pre,
            f"        cobol_record::bytes(&self.bytes, {index})",
            "    }",
            "",
            f"    /// `MOVE value TO {base}`.",
            f"    pub fn set_{method}(&mut self{params}, value: &[u8]) {{",
            *pre,
            f"        cobol_record::set_bytes(&mut self.bytes, {index}, value)",
            "    }",
        ]
    if first.edited:
        lines += [
            "",
            f"    /// `MOVE source TO {base}` from a numeric DISPLAY item: its digits",
            "    /// edited as cobc edits them; `source` is left as the MOVE leaves",
            "    /// it.",
            f"    pub fn move_{method}(&mut self{params}, source: &mut Stored) {{",
            *pre,
            f"        cobol_record::move_edited(&mut self.bytes, {index}, source)",
            "    }",
            "",
            f"    /// `MOVE value TO {base}` from a numeric item of any usage, edited.",
            f"    pub fn edit_{method}(&mut self{params}, value: &Field) {{",
            *pre,
            f"        cobol_record::edit(&mut self.bytes, {index}, value)",
            "    }",
        ]
    if _zoned(first):
        lines += [
            "",
            f"    /// `{base}` as stored, whatever its bytes hold: the source of a",
            "    /// MOVE to another DISPLAY item (`move_...`).",
            f"    pub fn {method}_stored(&self{params}) -> Stored {{",
            *pre,
            f"        cobol_record::stored(&self.bytes, {index})",
            "    }",
            "",
            f"    /// `MOVE source TO {base}`, byte for byte as cobc does it between",
            "    /// DISPLAY items; `source` is left as the MOVE leaves it (a signed",
            "    /// source's sign byte rewritten), to put back with `set_..._stored`.",
            f"    pub fn move_{method}(&mut self{params}, source: &mut Stored) {{",
            *pre,
            f"        cobol_record::move_stored(&mut self.bytes, {index}, source)",
            "    }",
            "",
            f"    /// Put `{base}`'s bytes back as a MOVE left them.",
            f"    pub fn set_{method}_stored(&mut self{params}, value: &Stored) {{",
            *pre,
            f"        cobol_record::set_stored(&mut self.bytes, {index}, value)",
            "    }",
        ]
    return lines


# --------------------------------------------------------------------------
# cobc side
# --------------------------------------------------------------------------


def _wrap(tokens: list[str], indent: int) -> list[str]:
    lines: list[str] = []
    pad = " " * indent
    current = pad
    for token in tokens:
        candidate = current + ("" if current == pad else " ") + token
        if len(candidate) > 72 and current != pad:
            lines.append(current)
            candidate = pad + "    " + token
        current = candidate
    lines.append(current)
    return lines


def cobol_dump(
    layout: Layout,
    copybook: str,
    path: str,
    organization: str,
    selectors: dict[str, SelectorSpec] | None = None,
) -> str:
    """A program that DISPLAYs every live named item of every record."""

    selectors = selectors or {}
    _check_selectors(layout, selectors)
    org = {"line": "LINE SEQUENTIAL", "fixed": "SEQUENTIAL"}[organization]
    body: list[str] = []
    for f in layout.fields():
        if _is_filler(f):
            continue
        guards = _guards(layout, selectors, f)
        if guards is None:
            continue
        indent = 15 if guards else 11
        tokens = ["DISPLAY", "DUMP-N", f'"|{f.name}|"', f"FUNCTION HEX-OF({f.name})"]
        statements = []
        if f.kind == "numeric":
            # Take the bytes before the MOVE: libcob rewrites an invalid sign
            # byte of the source while reading it.
            statements += _wrap(
                ["MOVE", f"FUNCTION HEX-OF({f.name})", "TO", "DUMP-H"], indent
            )
            statements += _wrap(["MOVE", f.name, "TO", "DUMP-V"], indent)
            tokens = ["DISPLAY", "DUMP-N", f'"|{f.name}|"', "FUNCTION TRIM(DUMP-H)"]
            tokens += ['"|"', f.name, '"|"', "FUNCTION HEX-OF(DUMP-V)"]
        statements += _wrap(tokens, indent)
        if guards:
            condition = " AND ".join(f"({g})" if len(guards) > 1 else g for g in guards)
            body += _wrap(["IF", *condition.split()], 11)
            body += statements
            body.append(" " * 11 + "END-IF")
        else:
            body += statements
    return "\n".join(
        [
            "       IDENTIFICATION DIVISION.",
            "       PROGRAM-ID. RECDUMP.",
            "       ENVIRONMENT DIVISION.",
            "       INPUT-OUTPUT SECTION.",
            "       FILE-CONTROL.",
            f'           SELECT DATA-FILE ASSIGN TO "{path}"',
            f"               ORGANIZATION {org}.",
            "       DATA DIVISION.",
            "       FILE SECTION.",
            "       FD DATA-FILE.",
            f"       COPY {copybook}.",
            "       WORKING-STORAGE SECTION.",
            '       01 DUMP-EOF PIC X VALUE "N".',
            "       01 DUMP-N PIC 9(6) VALUE 0.",
            "       01 DUMP-V PIC S9(18)V9(9) COMP-3.",
            "       01 DUMP-H PIC X(64).",
            "       PROCEDURE DIVISION.",
            "           OPEN INPUT DATA-FILE",
            '           PERFORM UNTIL DUMP-EOF = "Y"',
            "               READ DATA-FILE",
            '                   AT END MOVE "Y" TO DUMP-EOF',
            "                   NOT AT END",
            "                       ADD 1 TO DUMP-N",
            "                       PERFORM DUMP-RECORD",
            "               END-READ",
            "           END-PERFORM",
            "           CLOSE DATA-FILE",
            "           STOP RUN.",
            "       DUMP-RECORD.",
            *body,
            "           .",
            "",
        ]
    )


def _plain(value: Decimal) -> str:
    text = format(value.normalize(), "f")
    return "0" if text in ("-0", "0") else text


def _packed_value(hex_text: str, scale: int) -> str:
    digits, sign = hex_text[:-1], hex_text[-1]
    value = Decimal(int(digits)).scaleb(-scale)
    return _plain(-value if sign in "DB" else value)


def parse_dump_line(
    line: str, rust: bool = False
) -> tuple[int, str, str, str | None, str | None]:
    """Normalise one dump line from either side for comparison."""

    parts = line.rstrip("\n").split("|")
    number, name, raw = int(parts[0]), parts[1], parts[2]
    if len(parts) == 3:
        return number, name, raw, None, None
    display, value = parts[3], parts[4]
    if value != "ERR":
        value = _plain(Decimal(value)) if rust else _packed_value(value, 9)
    return number, name, raw, display, value


# --------------------------------------------------------------------------
# CardDemo check
# --------------------------------------------------------------------------


@dataclass(frozen=True)
class DataSet:
    copybook: str
    ascii: str | None
    ebcdic: tuple[str, ...] = ()
    selectors: dict[str, SelectorSpec] = field(default_factory=dict)


EXPORT_VIEWS = SelectorSpec(
    field="EXPORT-REC-TYPE",
    cases={
        "C": "EXPORT-CUSTOMER-DATA",
        "A": "EXPORT-ACCOUNT-DATA",
        "X": "EXPORT-CARD-XREF-DATA",
        "T": "EXPORT-TRANSACTION-DATA",
        "D": "EXPORT-CARD-DATA",
    },
)

# Data sets and the copybooks their programs read them with; the EXPORT
# record type values come from CBIMPORT.cbl's EVALUATE EXPORT-REC-TYPE.
CARDDEMO = (
    DataSet(
        "CVACT01Y",
        "acctdata.txt",
        ("AWS.M2.CARDDEMO.ACCTDATA.PS", "AWS.M2.CARDDEMO.ACCDATA.PS"),
    ),
    DataSet("CVACT02Y", "carddata.txt", ("AWS.M2.CARDDEMO.CARDDATA.PS",)),
    DataSet("CVACT03Y", "cardxref.txt", ("AWS.M2.CARDDEMO.CARDXREF.PS",)),
    DataSet("CVCUS01Y", "custdata.txt", ("AWS.M2.CARDDEMO.CUSTDATA.PS",)),
    DataSet(
        "CVTRA06Y",
        "dailytran.txt",
        ("AWS.M2.CARDDEMO.DALYTRAN.PS", "AWS.M2.CARDDEMO.DALYTRAN.PS.INIT"),
    ),
    DataSet("CVTRA02Y", "discgrp.txt", ("AWS.M2.CARDDEMO.DISCGRP.PS",)),
    DataSet("CVTRA01Y", "tcatbal.txt", ("AWS.M2.CARDDEMO.TCATBALF.PS",)),
    DataSet("CVTRA04Y", "trancatg.txt", ("AWS.M2.CARDDEMO.TRANCATG.PS",)),
    DataSet("CVTRA03Y", "trantype.txt", ("AWS.M2.CARDDEMO.TRANTYPE.PS",)),
    DataSet("CSUSR01Y", None, ("AWS.M2.CARDDEMO.USRSEC.PS",)),
    DataSet(
        "CVEXPORT",
        None,
        ("AWS.M2.CARDDEMO.EXPORT.DATA.PS",),
        {"EXPORT-RECORD-DATA": EXPORT_VIEWS},
    ),
)

_BIN = """\
//! Command-line access to the generated record layouts.
//!
//! records dump <COPYBOOK> line|fixed <file>
//! records ebcdic <COPYBOOK> <ebcdic file> <image file>
//! records lines <COPYBOOK> <line-sequential file>

use cobol_record::{fixed_records, line_sequential};
use std::{env, fs, process};

fn main() {
    let args: Vec<String> = env::args().collect();
    let layout = carddemo_records::layout(&args[2]).unwrap_or_else(|| {
        eprintln!("unknown copybook {}", args[2]);
        process::exit(2)
    });
    match args[1].as_str() {
        "dump" => {
            let data = fs::read(&args[4]).expect("readable input");
            let records = match args[3].as_str() {
                "line" => line_sequential::read(&data, layout.len),
                _ => fixed_records(&data, layout.len).expect("whole records"),
            };
            for (i, record) in records.iter().enumerate() {
                for line in layout.dump(i + 1, record) {
                    println!("{line}");
                }
            }
        }
        "ebcdic" => {
            let data = fs::read(&args[3]).expect("readable input");
            let mut image = Vec::new();
            let mut exact = 0;
            let records = fixed_records(&data, layout.len).expect("whole records");
            for record in &records {
                let converted = layout.from_ebcdic(record).expect("convertible");
                let back = layout.to_ebcdic(&converted).expect("convertible");
                exact += usize::from(&back == record);
                image.extend_from_slice(&converted);
            }
            fs::write(&args[4], image).expect("writable output");
            println!("STAT records={} roundtrip={}", records.len(), exact);
        }
        "lines" => {
            let data = fs::read(&args[3]).expect("readable input");
            let records = line_sequential::read(&data, layout.len);
            let format = match line_sequential::detect(&data, &records) {
                Some(f) => format!(
                    "{}{}",
                    if f.crlf { "crlf" } else { "lf" },
                    if f.trimmed { "+trimmed" } else { "" }
                ),
                None => "none".to_string(),
            };
            println!("STAT records={} format={format}", records.len());
            for record in &records {
                for spec in layout.non_canonical(record) {
                    println!("NONCANON {}", spec.name);
                }
            }
        }
        other => {
            eprintln!("unknown command {other}");
            process::exit(2)
        }
    }
}
"""


def generate_crate(
    out: Path, corpus: Path, data_sets=CARDDEMO, sign: str = "ebcdic"
) -> None:
    """Write a crate with one module per data set's copybook."""

    (out / "src" / "bin").mkdir(parents=True, exist_ok=True)
    record_crate = (ROOT / "rust" / "cobol-record").as_posix()
    (out / "Cargo.toml").write_text(
        "\n".join(
            [
                "[package]",
                'name = "carddemo-records"',
                'version = "0.1.0"',
                'edition = "2021"',
                "publish = false",
                "",
                "[dependencies]",
                f'cobol-record = {{ path = "{record_crate}" }}',
                "",
                "[workspace]",
                "",
            ]
        ),
        encoding="utf-8",
    )
    lib = ["//! CardDemo record layouts, generated by `cobcrab.records`.", ""]
    registry = []
    for data_set in data_sets:
        text = (corpus / "cpy" / f"{data_set.copybook}.cpy").read_text(
            encoding="latin-1"
        )
        layout = parse(text, source=f"{data_set.copybook}.cpy")
        module = data_set.copybook.lower()
        (out / "src" / f"{module}.rs").write_text(
            rust_module(layout, sign, data_set.selectors), encoding="utf-8"
        )
        lib.append(f"pub mod {module};")
        registry.append(f'        "{data_set.copybook}" => Some(&{module}::LAYOUT),')
    lib += [
        "",
        "pub fn layout(copybook: &str) -> Option<&'static cobol_record::Layout> {",
        "    match copybook {",
        *registry,
        "        _ => None,",
        "    }",
        "}",
        "",
    ]
    (out / "src" / "lib.rs").write_text("\n".join(lib), encoding="utf-8")
    (out / "src" / "bin" / "records.rs").write_text(_BIN, encoding="utf-8")


def _compare(cobc_out: str, rust_out: str) -> tuple[int, list[str]]:
    want = Counter(parse_dump_line(line) for line in cobc_out.splitlines() if line)
    got = Counter(
        parse_dump_line(line, rust=True) for line in rust_out.splitlines() if line
    )
    differences = [f"cobc only: {k}" for k in sorted(want - got)]
    differences += [f"rust only: {k}" for k in sorted(got - want)]
    return sum(want.values()), differences


@dataclass
class Result:
    data_set: str
    file: str
    records: int = 0
    items: int = 0
    differences: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)


def _against_cobc(
    tool,
    layout: Layout,
    data_set: DataSet,
    copy_dir: Path,
    path: Path,
    organization: str,
    result: Result,
) -> None:
    """Dump ``path`` with cobc and with the generated Rust; record differences."""

    program = cobol_dump(
        layout, data_set.copybook, "in.dat", organization, data_set.selectors
    )
    run = cobc.run(
        program,
        files={"in.dat": path.read_bytes()},
        copy_dirs=(copy_dir,),
        flags=("-fsign=EBCDIC",),
        timeout=120,
    )
    if not run.ok:
        raise RuntimeError(f"cobc dump of {path.name} failed: {run.stderr[-800:]}")
    rust = tool("dump", data_set.copybook, organization, str(path))
    result.items, result.differences = _compare(run.stdout, rust)


def check_carddemo(corpus: Path, work: Path) -> list[Result]:
    """Every CardDemo data file through the generated types and cobc."""

    crate = work / "carddemo-records"
    generate_crate(crate, corpus)
    subprocess.run(
        [
            "cargo",
            "build",
            "--release",
            "--quiet",
            "--manifest-path",
            str(crate / "Cargo.toml"),
        ],
        check=True,
    )
    target = Path(
        subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--manifest-path",
                str(crate / "Cargo.toml"),
            ],
            check=True,
            capture_output=True,
            text=True,
        )
        .stdout.split('"target_directory":"')[1]
        .split('"')[0]
    )
    binary = target / "release" / "records"

    def tool(*args: str) -> str:
        return subprocess.run(
            [str(binary), *args], check=True, capture_output=True, text=True
        ).stdout

    copy_dir = corpus / "cpy"
    results: list[Result] = []
    for data_set in CARDDEMO:
        layout = parse(
            (copy_dir / f"{data_set.copybook}.cpy").read_text(encoding="latin-1"),
            source=f"{data_set.copybook}.cpy",
        )

        ascii_records: list[bytes] = []
        if data_set.ascii:
            path = corpus / "data" / "ASCII" / data_set.ascii
            result = Result(data_set.copybook, data_set.ascii)
            _against_cobc(tool, layout, data_set, copy_dir, path, "line", result)
            stats = tool("lines", data_set.copybook, str(path)).splitlines()
            head = dict(kv.split("=", 1) for kv in stats[0].split()[1:])
            result.records = int(head["records"])
            result.notes.append(f"line format: {head['format']}")
            noncanon = Counter(line.split()[1] for line in stats[1:])
            for name, count in sorted(noncanon.items()):
                result.notes.append(f"{count} x {name} not in the form a MOVE writes")
            data = path.read_bytes().split(b"\n")
            ascii_records = [
                line.rstrip(b"\r").ljust(layout.length)[: layout.length]
                for line in data
                if line
            ]
            results.append(result)
        for name in data_set.ebcdic:
            path = corpus / "data" / "EBCDIC" / name
            result = Result(data_set.copybook, name)
            image = work / (name + ".image")
            stat = tool("ebcdic", data_set.copybook, str(path), str(image))
            numbers = dict(kv.split("=") for kv in stat.split()[1:])
            result.records = int(numbers["records"])
            if numbers["roundtrip"] != numbers["records"]:
                result.differences.append(
                    f"EBCDIC round trip exact for {numbers['roundtrip']} "
                    f"of {numbers['records']}"
                )
            _against_cobc(tool, layout, data_set, copy_dir, image, "fixed", result)
            converted = image.read_bytes()
            records = [
                converted[i : i + layout.length]
                for i in range(0, len(converted), layout.length)
            ]
            if ascii_records and not name.endswith(".INIT"):
                same = sum(a == b for a, b in zip(records, ascii_records, strict=False))
                result.notes.append(
                    f"{same} of {len(records)} records equal {data_set.ascii} "
                    f"({len(ascii_records)} lines)"
                )
            results.append(result)
    return results


def _report(results: list[Result]) -> str:
    lines = [
        "| Copybook | File | Records | Items compared | Differences | Notes |",
        "| --- | --- | ---: | ---: | ---: | --- |",
    ]
    for r in results:
        lines.append(
            f"| {r.data_set} | {r.file} | {r.records} | {r.items} | "
            f"{len(r.differences)} | {'; '.join(r.notes)} |"
        )
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("sample", help="regenerate the committed sample module")
    check = sub.add_parser("carddemo", help="check every CardDemo data file")
    check.add_argument(
        "--corpus", type=Path, default=ROOT / "data" / "corpora" / "carddemo" / "app"
    )
    args = parser.parse_args(argv)
    if args.command == "sample":
        layout = parse(
            (ROOT / "tests" / "data" / "SAMPLE.cpy").read_text(encoding="utf-8"),
            source="SAMPLE.cpy",
        )
        out = ROOT / "rust" / "cobol-record" / "tests" / "sample" / "mod.rs"
        out.parent.mkdir(parents=True, exist_ok=True)
        selectors = {
            "REC-BODY": SelectorSpec(
                field="REC-TYPE", cases={"I": "REC-ITEM", "N": "REC-BODY"}
            )
        }
        out.write_text(rust_module(layout, "ebcdic", selectors), encoding="utf-8")
        print(f"wrote {out}")
        return 0
    with tempfile.TemporaryDirectory(prefix="records_") as name:
        results = check_carddemo(args.corpus, Path(name))
    print(_report(results))
    failed = False
    for r in results:
        for difference in r.differences[:10]:
            print(f"{r.file}: {difference}")
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
