"""The file status fixture is recorded from cobc and stays current."""

from __future__ import annotations

import pytest

from cobol2rust import cobc, filestatus


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


def test_programs_fit_fixed_format():
    for script in filestatus.SCRIPTS:
        lines = filestatus.program(script).splitlines()
        assert max(len(line) for line in lines) <= 72, script.header


@pytest.mark.skipif(not _have_cobc(), reason="cobc not installed")
def test_fixture_matches_a_fresh_recording():
    committed = filestatus.FIXTURE.read_text(encoding="utf-8")
    assert filestatus.fixture() == committed, (
        "re-record: python -m cobol2rust.filestatus"
    )
