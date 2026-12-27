"""The defect of CBTRN03C: a report that does not hold each transaction in the
range once, or whose totals are not theirs."""

TRANSACTION, LINE = 350, 133  # the records of TRANFILE and TRANREPT
HEADING = b"Daily Transaction Report"
MOST = 10**11  # cents an S9(9)V99 drops


def _records(data: bytes | None, length: int) -> list[bytes]:
    data = data or b""
    return [data[i : i + length] for i in range(0, len(data), length)]


def _zoned(text: bytes) -> int | None:
    for sign, digits in ((1, b"{ABCDEFGHI"), (-1, b"}JKLMNOPQR")):
        if text[-1:] in digits:
            whole = text[:-1] + b"%d" % digits.index(text[-1:])
            return sign * int(whole) if whole.isdigit() else None
    return None


def _edited(text: bytes) -> int:
    """Cents of ``-ZZZ,ZZZ,ZZZ.ZZ`` or ``+ZZZ,ZZZ,ZZZ.ZZ``."""

    digits = bytes(c for c in text if c in b"0123456789") or b"0"
    return -int(digits) if text[:1] == b"-" else int(digits)


def _total(amounts: list[int]) -> int:
    total = 0
    for a in amounts:
        total += a
        total = abs(total) % MOST * (-1 if total < 0 else 1)
    return total


def _asked(run) -> list[tuple[bytes, int | None, bytes]]:
    """Number, amount and card of each transaction in the range."""

    dates = run.files.get("DATEPARM") or b""
    read = _records(run.files.get("TRANFILE"), TRANSACTION)
    if len(read) > 1:  # a last record cut short leaves the end of the one before
        read[-1] += read[-2][len(read[-1]) :]
    return [
        (t[:16], _zoned(t[132:143]), t[262:278])
        for t in read
        if dates[:10] <= t[304:314] <= dates[11:21]
    ]


def defect(run) -> list[str]:
    asked = _asked(run)
    ended = run.exit_code == 0 and run.files.get("DATEPARM")
    if not ended or any(amount is None for _, amount, _ in asked):
        return []  # it did not come to the end, or an amount is no number
    details, pages, accounts, grand = [], [], [], []
    for line in _records(run.outputs.get("TRANREPT"), LINE):
        if line.startswith(b"Page Total"):
            pages.append(_edited(line[97:112]))
        elif line.startswith(b"Account Total"):
            accounts.append(_edited(line[97:112]))
        elif line.startswith(b"Grand Total"):
            grand.append(_edited(line[97:112]))
        elif line.strip(b"-") and line.strip() and line[38:62] != HEADING:
            if not line.startswith(b"Transaction ID   Account ID  "):
                details.append((line[:16], _edited(line[97:112])))
    wrong = []
    if details != [(number, amount) for number, amount, _ in asked]:
        wrong.append(
            f"{len(asked)} transactions are in the range, {len(details)} shown"
        )
    if not asked:
        return wrong
    of: list[list[int]] = []
    card = None
    for _, amount, on in asked:
        if on != card:
            of.append([])
            card = on
        of[-1].append(amount)
    if accounts != [_total(a) for a in of]:
        wrong.append(f"account totals {accounts} for {[_total(a) for a in of]}")
    if grand != [_total([a for _, a, _ in asked])] or _total(pages) != grand[0]:
        wrong.append(f"grand total {grand} for {_total([a for _, a, _ in asked])}")
    return wrong


def besides(was, now) -> list[str]:
    """The report and the log go on where the original's ended."""

    end = b"END OF EXECUTION OF PROGRAM CBTRN03C\n"
    log = was.stdout.removesuffix(end)
    out = _records(was.outputs.get("TRANREPT"), LINE)
    if out and out[-1].startswith(b"Grand Total"):
        out = out[:-3]  # the last page's total, a rule, the grand total
    wrong = []
    if not now.stdout.startswith(log):
        wrong.append("what it displays differs before the original's end")
    if _records(now.outputs.get("TRANREPT"), LINE)[: len(out)] != out:
        wrong.append("the report differs before the original's end")
    return wrong
