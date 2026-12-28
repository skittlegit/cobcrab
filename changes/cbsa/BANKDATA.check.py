"""The defect of BANKDATA: the 24th surname of its table is set twice, so whoever should
be called Ramsbottom is called Lloyd, as the 34th is. The numbers it draws are the
model's (``cobol_decimal::Random``) and start from the seed in its PARM, so the draw a
customer's surname came from can be found: it is the fourth of the first eight, and the
date of birth and the credit score come from the four after those."""

import re

RECORD, NAME, BORN = 259, slice(20, 80), slice(240, 251)
WRONG, RIGHT = b" Lloyd     ", b" Ramsbottom"
MASK = 2**64 - 1


def _draw(seed: int, n: int) -> int:
    """The ``n``-th number of the sequence, in billionths."""

    z = (seed + n * 0x9E3779B97F4A7C15) & MASK
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9 & MASK
    z = (z ^ (z >> 27)) * 0x94D049BB133111EB & MASK
    return ((z ^ (z >> 31)) >> 32) * 10**9 >> 32


def _from(seed: int, n: int, most: int, least: int = 1) -> int:
    return most * _draw(seed, n) // 10**9 + least


def _seed(run) -> int:
    given = [*re.split("[ ,]", run.parm or ""), "", "", "", ""][3][:16].ljust(16)
    return int("".join(str(ord(c) & 15) for c in given))


def _wrong(run) -> list[int]:
    """Where a customer's record is whose name is the wrong one."""

    data, out, at = run.outputs.get("VSAM") or b"", [], 1
    seed = _seed(run)
    for start in range(0, len(data) - RECORD + 1, RECORD):
        record = data[start : start + RECORD]
        if record[:4] != b"CUST":
            continue
        while (
            b"%02d%02d%04d%03d"
            % (
                _from(seed, at + 8, 27),
                _from(seed, at + 9, 11),
                _from(seed, at + 10, 100, 1900),
                _from(seed, at + 11, 998),
            )
            != record[BORN]
        ):
            at += 1
            if at > 10**6:
                raise ValueError(f"{run.name}: these are not the numbers of its seed")
        if _from(seed, at + 3, 49) == 24 and WRONG.strip() in record[NAME]:
            out.append(start)
        at += 12
    return out


def defect(run) -> list[str]:
    return ["it sets a surname over another one"] if _wrong(run) else []


def besides(was, now) -> list[str]:
    out = []
    for name in sorted({*was.outputs, *now.outputs}):
        a, b = was.outputs.get(name) or b"", now.outputs.get(name) or b""
        if name == "VSAM":
            for start in _wrong(was):
                record = a[start : start + RECORD].replace(WRONG, RIGHT)
                a = a[:start] + record + a[start + RECORD :]
        if a != b:
            out.append(f"{name} differs in more")
    if (was.stdout, was.exit_code) != (now.stdout, now.exit_code):
        out.append("what it displays or its exit code differs")
    return out
