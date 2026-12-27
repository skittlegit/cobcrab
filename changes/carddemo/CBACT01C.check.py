"""The defect of CBACT01C: an account's cycle debit that is not zero is not
written; the record holds what was there before."""

ACCOUNT, OUT = 300, 107  # the records of ACCTFILE and OUTFILE
DEBIT = slice(90, 97)  # OUT-ACCT-CURR-CYC-DEBIT


def _records(data: bytes | None, length: int) -> list[bytes]:
    data = data or b""
    return [data[i : i + length] for i in range(0, len(data), length)]


def _packed(zoned: bytes) -> bytes | None:
    """An S9(10)V99 as COMP-3; None if it holds no number."""

    last = zoned[-1:]
    for sign, digits in ((0xC, b"{ABCDEFGHI"), (0xD, b"}JKLMNOPQR")):
        if last in digits:
            whole = zoned[:-1] + b"%d" % digits.index(last)
            if whole.isdigit():
                return bytes.fromhex(f"0{whole.decode()}{sign:X}")
    return None


def defect(run) -> list[str]:
    asked = _records(run.files.get("ACCTFILE"), ACCOUNT)
    wrong = []
    for want, got in zip(
        asked, _records(run.outputs.get("OUTFILE"), OUT), strict=False
    ):
        debit = _packed(want[90:102])
        if debit and debit[:6].strip(b"\0") + debit[6:] not in (b"\x0c", b"\x0d"):
            if got[DEBIT] != debit:
                account = want[:11].decode("latin-1")
                wrong.append(f"account {account} has {got[DEBIT].hex()} as its debit")
    return wrong


def besides(was, now) -> list[str]:
    def rest(run):
        out = dict(run.outputs)
        out["OUTFILE"] = [r[:90] + r[97:] for r in _records(out.get("OUTFILE"), OUT)]
        return run.stdout, run.exit_code, out

    return [] if rest(was) == rest(now) else ["more than the debit differs"]
