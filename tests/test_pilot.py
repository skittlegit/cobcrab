"""R4: the CBACT04C port against the GnuCOBOL build of the original."""

from __future__ import annotations

import shutil
from decimal import Decimal

import pytest

from cobol2rust import cobc, pilot


def _have_cobc() -> bool:
    try:
        cobc.find_cobc()
    except cobc.CobcMissing:
        return False
    return True


HAVE_CORPUS = (pilot.CORPUS / "cbl" / "CBACT04C.cbl").is_file()
needs_corpus = pytest.mark.skipif(
    not HAVE_CORPUS, reason="CardDemo corpus missing (scripts/fetch_corpora.sh)"
)
needs_everything = pytest.mark.skipif(
    not (HAVE_CORPUS and _have_cobc() and shutil.which("cargo")),
    reason="needs the CardDemo corpus, cobc and cargo",
)


def test_zoned_images_use_ibm_sign_letters():
    assert pilot.zoned(Decimal("-0.50"), 4, 2, signed=True) == b"00005}"
    assert pilot.zoned(Decimal("123.45"), 4, 2, signed=True) == b"01234E"
    assert pilot.zoned(Decimal("123.45"), 4, 2, signed=True, plain=True) == b"012345"
    assert pilot.zoned(7, 3) == b"007"
    with pytest.raises(ValueError):
        pilot.zoned(1000, 3)


@needs_corpus
def test_the_program_model_reads_cbact04c_as_r4_did():
    spec = pilot.spec()
    keys = {f.dd: f for f in pilot.ksds()}
    shape = {
        dd: (f.record_len, f.key.offset, f.key.length, f.key.picture)
        for dd, f in keys.items()
    }
    assert shape == {
        "TCATBALF": (50, 0, 17, "X(17)"),
        "XREFFILE": (50, 0, 16, "X(16)"),
        "DISCGRP": (50, 0, 16, "X(16)"),
        "ACCTFILE": (300, 0, 11, "9(11)"),
    }
    (alt,) = keys["XREFFILE"].alternates
    assert (alt.offset, alt.length, alt.picture) == (25, 11, "9(11)")
    assert spec.file("TRANSACT-FILE").record_len == pilot.TRANSACT_LEN
    assert spec.takes_parm and spec.calls == ["CEE3ABD"] and not spec.blockers


@needs_corpus
def test_inputs_must_load_like_repro():
    scenario = pilot.special_scenarios()[1]
    pilot.check_inputs(scenario)
    data = scenario.files["ACCTFILE"]
    if len(data) >= 600:
        swapped = data[300:600] + data[:300] + data[600:]
        scenario.files["ACCTFILE"] = swapped
        with pytest.raises(ValueError, match="ascending"):
            pilot.check_inputs(scenario)


def test_ebcdic_order():
    def tcat(*types: str) -> pilot.Scenario:
        rows = b"".join(
            b"00000000001" + t.encode() + b"0001" + b" " * 33 for t in types
        )
        return pilot.Scenario("x", {"TCATBALF": rows})

    assert not pilot.ebcdic_order_differs(tcat("01", "02"))
    # '0' sorts before 'A' in ASCII and after it in EBCDIC.
    assert pilot.ebcdic_order_differs(tcat("0A", "A0"))


@needs_corpus
def test_generated_record_modules_are_current():
    for name, code in pilot.record_modules().items():
        committed = (pilot.CRATE / "src" / "records" / name).read_text(encoding="utf-8")
        assert committed == code, (
            f"regenerate: python -m cobol2rust.pilot records ({name})"
        )


@needs_corpus
def test_differences_name_the_field():
    record = b"0" * 350
    changed = record[:132] + b"X" + record[133:]
    want = pilot.Outcome(b"A\nB\n", 0, record, None)
    got = pilot.Outcome(b"A\nC\n", 231, changed, None)
    found = pilot.differences(want, got)
    assert found[0].startswith("stdout line 2")
    assert found[1] == "exit code: cobc 0 port 231"
    assert found[2].startswith("TRANSACT record 1, TRAN-AMT")


@pytest.fixture(scope="module")
def tools(tmp_path_factory) -> pilot.Tools:
    return pilot.build(tmp_path_factory.mktemp("pilot") / "build")


@pytest.fixture(scope="module")
def results(tools, tmp_path_factory) -> list[pilot.Result]:
    return pilot.check(tools, tmp_path_factory.mktemp("runs"))


@needs_everything
def test_port_equals_the_original_on_every_scenario(results):
    assert len(results) == 1 + 10 + pilot.RANDOM_COUNT
    assert [(r.scenario.name, r.differences) for r in results if r.differences] == []
    # The scenarios reach the abend paths and write transactions.
    assert sum(r.abended for r in results) > 20
    assert sum(r.transactions for r in results) > 1000


@needs_everything
def test_carddemo_falls_back_to_the_default_rate(results):
    """ACCT-GROUP-ID is blank in every account (the group code sits in
    ACCT-ADDR-ZIP), so no account's own disclosure group is ever found."""

    (run,) = [r for r in results if r.scenario.name == "carddemo"]
    out = run.oracle.stdout.splitlines()
    assert out.count(b"DISCLOSURE GROUP RECORD MISSING") == 50
    assert run.transactions == 50
    # Every balance is zero, so every interest transaction is for 0.00.
    amounts = {
        run.oracle.transact[i + 132 : i + 143]
        for i in range(0, len(run.oracle.transact), 350)
    }
    assert amounts == {b"0000000000{"}


@needs_everything
def test_the_last_account_is_never_updated(results):
    """The ELSE branch at CBACT04C.cbl:219 never runs: the last account in
    TCATBALF keeps its balance and cycle totals."""

    checked = 0
    for r in results:
        tcat = r.scenario.files.get("TCATBALF", b"")
        if r.abended or not tcat or r.oracle.acctfile is None:
            continue
        before = r.scenario.files["ACCTFILE"]
        last = tcat[-50:-39]
        old = next(before[i : i + 300] for i in range(0, len(before), 300)
                   if before[i : i + 11] == last)  # fmt: skip
        after = r.oracle.acctfile
        new = next(after[i : i + 300] for i in range(0, len(after), 300)
                   if after[i : i + 11] == last)  # fmt: skip
        assert old == new, r.scenario.name
        checked += 1
    assert checked > 500


@needs_everything
def test_transaction_descriptions_end_in_low_values(results):
    (run,) = [r for r in results if r.scenario.name == "carddemo"]
    first = run.oracle.transact[:350]
    assert first[32:56] == b"Int. for a/c 00000000001"
    assert first[56:132] == b"\x00" * 76


@needs_everything
def test_goldens_are_current(tools, tmp_path):
    committed = pilot.GOLDENS.read_text(encoding="utf-8")
    assert pilot.goldens(tools, tmp_path) == committed, (
        "re-record: python -m cobol2rust.pilot goldens"
    )
