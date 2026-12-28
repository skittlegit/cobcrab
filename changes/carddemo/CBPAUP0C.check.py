"""The defects of CBPAUP0C, the purge of expired authorizations, told from what a
run leaves: the database must be as this file purges it, whole if the run ended
well, and up to one of its accounts if it stopped on an error."""

ROOT, CHILD = 100, 206  # a summary; an account's number and its authorization
HEADING = 4  # the lines it says before it reads anything
CRASH = 1041 & 0xFF  # U1041: IMS refused a DLET


def _rows(data: bytes | None, length: int) -> list[bytes]:
    data = data or b""
    return [data[i : i + length] for i in range(0, len(data), length)]


def _packed(data: bytes) -> int | None:
    digits, sign = data.hex()[:-1], data.hex()[-1]
    if not digits.isdigit() or sign not in "cdf":
        return None
    return -int(digits) if sign == "d" else int(digits)


def _pack(value: int, length: int) -> bytes:
    digits = f"{abs(value) % 10 ** (2 * length - 1):0{2 * length - 1}d}"
    return bytes.fromhex(digits + ("d" if value < 0 else "c"))


def _days(yyddd: int) -> int:
    years, days = divmod(yyddd, 1000)
    return years * 365 + (years + 3) // 4 + days


def _today(run) -> int:
    said = run.stdout.split(b"TODAYS DATE            :")[1]
    return _days(int(said[:5]))


def _purged(run) -> list[tuple[bytes, bytes | None, list[bytes], str]] | None:
    """Each account: its summary, what should be left of it, its authorizations
    that should be, and why it changes. None if a number is none."""

    days = run.files.get("SYSIN", b"")[:2]
    limit = int(days) if days.isdigit() else 5
    today = _today(run)
    under: dict[bytes, list[bytes]] = {}
    for row in _rows(run.files.get("PAUTDTL1"), CHILD):
        under.setdefault(row[:6], []).append(row)
    out = []
    for root in sorted(_rows(run.files.get("PAUTSUM0"), ROOT)):
        counts = [int.from_bytes(root[i : i + 2], "big", signed=True) for i in (50, 52)]
        amounts = [_packed(root[54:60]), _packed(root[60:66])]
        left, gone = [], 0
        for row in sorted(under.get(root[:6], [])):
            made = _packed(row[6:9])
            if made is None:
                return None
            if today - _days(abs(99999 - made) % 100000) < limit:
                left.append(row)
                continue
            which = 0 if row[6 + 62 : 6 + 64] == b"00" else 1
            amount = _packed(row[6 + 81 : 6 + 88] if which == 0 else row[80:87])
            if amount is None or amounts[which] is None:
                return None
            counts[which] -= 1
            amounts[which] -= amount
            gone += 1
        if not left and counts[0] <= 0 and counts[1] <= 0:
            out.append((root, None, left, "has nothing left"))
        elif not gone:
            out.append((root, root, left, ""))
        else:
            new = b"".join(n.to_bytes(2, "big", signed=True) for n in counts)
            new += b"".join(_pack(n, 6) for n in amounts)
            new = root[:50] + new + root[66:]
            out.append((root, new, left, f"has {gone} authorizations gone"))
    return out


def _image(accounts, done: int, under: dict[bytes, list[bytes]]):
    """The database with the first ``done`` accounts purged."""

    roots, children = [], []
    for n, (root, new, left, _) in enumerate(accounts):
        if n >= done:
            new, left = root, under.get(root[:6], [])
        if new is not None:
            roots.append(new)
        children += left
    return b"".join(roots), b"".join(children)


def _every(said: bytes, default: int) -> int:
    return int(said) if said.isdigit() and int(said) else default


def _checkpoints(run) -> list[str]:
    """One is due after so many accounts and one at the end, and every so many of
    them are told."""

    told = run.stdout.count(b"CHKP SUCCESS")
    parm = run.files.get("SYSIN", b"").split(b"\n")[0].ljust(16)
    read = int(run.stdout.split(b"# TOTAL SUMMARY READ  :")[1].split()[0])
    accounts, tell = _every(parm[3:8], 5), _every(parm[9:14], 10)
    due = (read // accounts + 1) // tell
    return [] if told == due else [f"it tells {told} checkpoints, and {due} are due"]


def defect(run) -> list[str]:
    if run.exit_code == CRASH and b"AO" in run.files.get("DLIFAULT", b""):
        return []  # an I/O error, which it was given
    if run.exit_code == CRASH:
        return ["it crashes on the DLET of a summary"]
    after = run.outputs.get("PAUTSUM0"), run.outputs.get("PAUTDTL1")
    if b"TODAYS DATE" not in run.stdout or None in after:
        return []
    accounts = _purged(run)
    if accounts is None:
        return []
    under: dict[bytes, list[bytes]] = {}
    for row in sorted(_rows(run.files.get("PAUTDTL1"), CHILD)):
        under.setdefault(row[:6], []).append(row)
    if run.exit_code == 0:
        if after == _image(accounts, len(accounts), under):
            return _checkpoints(run)
        roots = {row[:6]: row for row in _rows(after[0], ROOT)}
        return [
            f"account {root[:6].hex()} {why}, and its summary is not as it should be"
            for root, new, _, why in accounts
            if roots.get(root[:6]) != new
        ] or ["it keeps or deletes the wrong authorizations"]
    if any(after == _image(accounts, n, under) for n in range(len(accounts) + 1)):
        return []
    return ["it stops in the middle of an account, and keeps what it did to it"]


def apart(run) -> bool:
    """It makes more calls now, so a call given to fail is another one."""

    return "DLIFAULT" in run.files


def _said(run) -> list[bytes]:
    """Without what tells the deletions and counts them, and the checkpoints."""

    counts = (b"CHKP SUCCESS", b"# SUMMARY REC", b"# DETAILS REC", b"DEBUG: AUTH")
    lines = (x for x in run.stdout.split(b"\n") if not x.startswith(counts))
    return [x for x in lines if x.strip()]


def besides(was, now) -> list[str]:
    """Up to where the original crashes or goes wrong it says the same."""

    ours, theirs = _said(was), _said(now)
    if was.exit_code == now.exit_code == 0:
        return [] if ours == theirs else ["it says something else"]
    if was.exit_code == CRASH:
        same = theirs[: len(ours)] == ours
        return [] if same else ["it says something else before the crash"]
    if now.exit_code and not was.exit_code and "DLIFAULT" not in was.files:
        return ["it stops, though no call was made to fail"]
    return [] if ours[:HEADING] == theirs[:HEADING] else ["it starts otherwise"]
