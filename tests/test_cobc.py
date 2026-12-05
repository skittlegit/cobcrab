"""The GnuCOBOL oracle runner."""

from __future__ import annotations

import os
import shutil

import pytest

from cobol2rust import cobc

needs_cobc = pytest.mark.skipif(
    not (os.environ.get("COBC") or shutil.which("cobc")), reason="cobc not found"
)

HELLO = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. HELLO.
       PROCEDURE DIVISION.
           DISPLAY "HELLO".
           STOP RUN.
"""

COPY_FILE = """\
       IDENTIFICATION DIVISION.
       PROGRAM-ID. COPYF.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-FILE ASSIGN TO INFILE
               ORGANIZATION IS LINE SEQUENTIAL.
           SELECT OUT-FILE ASSIGN TO OUTFILE
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD IN-FILE.
       01 IN-REC PIC X(5).
       FD OUT-FILE.
       01 OUT-REC PIC X(5).
       PROCEDURE DIVISION.
           OPEN INPUT IN-FILE OUTPUT OUT-FILE
           READ IN-FILE
           MOVE IN-REC TO OUT-REC
           WRITE OUT-REC
           CLOSE IN-FILE OUT-FILE
           STOP RUN.
"""


def test_missing_cobc_is_an_error(monkeypatch):
    monkeypatch.delenv("COBC", raising=False)
    monkeypatch.setattr(shutil, "which", lambda name: None)
    with pytest.raises(cobc.CobcMissing):
        cobc.find_cobc()


@needs_cobc
def test_version_of_record():
    assert cobc.version() == cobc.VERSION_OF_RECORD


@needs_cobc
def test_run_displays():
    result = cobc.run(HELLO)
    assert result.ok and result.stdout == "HELLO\n"


@needs_cobc
def test_compile_failure_is_reported_not_raised():
    result = cobc.run(HELLO.replace("DISPLAY", "DISPLAYY"))
    assert not result.compiled and result.stderr


@needs_cobc
def test_files_in_and_out():
    result = cobc.run(
        COPY_FILE,
        files={"in.txt": b"ABCDE\n"},
        env={"DD_INFILE": "in.txt", "DD_OUTFILE": "out.txt"},
    )
    assert result.ok, result.stderr
    assert result.files["out.txt"] == b"ABCDE\n"
    assert result.files["in.txt"] == b"ABCDE\n"
