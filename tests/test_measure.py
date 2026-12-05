"""R5: measuring the CBACT04C port against the GnuCOBOL build."""

from __future__ import annotations

import os
import shutil
import sys

import pytest

from cobol2rust import cobc, measure, pilot


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


needs_everything = pytest.mark.skipif(
    not (
        (pilot.CORPUS / "cbl" / "CBACT04C.cbl").is_file()
        and _have_cobc()
        and shutil.which("cargo")
    ),
    reason="needs the CardDemo corpus, cobc and cargo",
)
# The pilot's key layouts come from CBACT04C's source (R6's program model).
needs_corpus = pytest.mark.skipif(
    not (pilot.CORPUS / "cbl" / "CBACT04C.cbl").is_file(),
    reason="CardDemo corpus missing (scripts/fetch_corpora.sh)",
)
needs_cc = pytest.mark.skipif(
    os.name != "posix" or not shutil.which("cc"), reason="needs POSIX and cc"
)


def test_scaled_estate_has_carddemo_proportions():
    estate = measure.scaled_estate(1)
    assert len(estate.accounts) == measure.BASE_ACCOUNTS
    assert len(estate.xref) == measure.BASE_ACCOUNTS
    per_account = {}
    for acct, _, _ in estate.tcatbal:
        per_account[acct] = per_account.get(acct, 0) + 1
    assert set(per_account) == set(estate.accounts)
    assert set(per_account.values()) <= {1, 2, 3}
    # Every account's group has rates, so no lookup falls back to DEFAULT.
    groups = {g for g, _, _ in estate.discgrp}
    assert {a["group"] for a in estate.accounts.values()} <= groups


def test_scaled_estate_is_deterministic_and_linear():
    assert measure.scaled_estate(2).accounts == measure.scaled_estate(2).accounts
    assert len(measure.scaled_estate(3).accounts) == 3 * measure.BASE_ACCOUNTS


@needs_corpus
def test_scaled_estate_loads_like_repro_and_collates_the_same_in_ebcdic():
    scenario = measure.scenario(2)
    pilot.check_inputs(scenario)
    assert not pilot.ebcdic_order_differs(scenario)


def test_arith_source_fits_fixed_format():
    assert max(len(line) for line in measure.ARITH.splitlines()) <= 72


@needs_cc
def test_timed_reports_cpu_and_peak_memory(tmp_path):
    code = "x = bytearray(64 * 1024 * 1024); x[::4096] = b'1' * len(x[::4096])"
    sample, status = measure.timed([sys.executable, "-c", code], tmp_path, None)
    assert status == 0
    assert sample.rss_mib >= 64
    # Linux splits CPU time between user and sys by sampled ticks, so a
    # short run that mostly faults pages in can report no user time at all.
    cpu = sample.user + sample.sys
    assert 0 < cpu <= sample.wall + 0.02, sample
    _, status = measure.timed(
        [sys.executable, "-c", "raise SystemExit(3)"], tmp_path, None
    )
    assert status == 3


@needs_cc
def test_timed_peak_memory_is_the_programs_own(tmp_path):
    """Not the high-water mark of the Python process that started it."""

    ballast = bytearray(256 * 1024 * 1024)
    ballast[::4096] = b"1" * len(ballast[::4096])
    sample, _ = measure.timed(["true"], tmp_path, None)
    assert sample.rss_mib < 32
    del ballast


def test_median():
    assert measure.median([3.0, 1.0, 2.0]) == 2.0
    assert measure.median([4.0, 1.0, 2.0, 3.0]) == 2.5


@needs_everything
def test_a_small_measurement_is_gated_on_equal_output(tmp_path):
    builds = measure.build(tmp_path / "build")
    rows = measure.measure_scale(builds, 1, tmp_path / "runs", reps=1)
    assert {row.build for row in rows} == {b.name for b in builds.programs}
    assert all(row.differences == [] for row in rows)
    assert all(row.balances > measure.BASE_ACCOUNTS for row in rows)
    arith = measure.measure_arith(builds, 1000, tmp_path / "arith", reps=1)
    assert all(row.differences == [] for row in arith)
