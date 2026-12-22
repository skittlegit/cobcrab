"""H4: add a regulation: from a document to a pack of rules.

The work is the rule engine's (COBOL Archaeologist's ``intake`` and
``packs``); this is its front door, so that cobcrab is the only thing to run.

    python -m cobcrab.regulations new my-pack policy.pdf \\
        --title "Card policy" --effective 2026-01-01
    python -m cobcrab.regulations sort my-pack --send     # clauses, sorted
    python -m cobcrab.regulations draft my-pack --send    # inputs and outputs
    python -m cobcrab.regulations encode my-pack --send   # two encodings
    python -m cobcrab.regulations review my-pack          # review.md
    python -m cobcrab.regulations settle my-pack RULE --use a --by NAME --why "..."
    python -m cobcrab.regulations correct my-pack RULE --by NAME --note "..."
    python -m cobcrab.regulations approve my-pack RULE --by NAME
    python -m cobcrab.regulations show my-pack

``--send`` sends the document's text to Claude; without it the step only
prepares what it would send. Where neither encoding is right, ``correct`` records
what the text means and ``encode --only RULE`` writes both again. ``settle``,
``correct`` and ``approve`` are a person's to run.
"""

from __future__ import annotations

import sys

from cobcrab.rules import EngineMissing, engine_root

PACK_STEPS = ("show", "approve")
INTAKE_STEPS = ("new", "sort", "draft", "encode", "review", "settle", "correct")


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    step = argv[0] if argv else ""
    if step not in PACK_STEPS + INTAKE_STEPS:
        print(__doc__)
        return 0 if step in ("-h", "--help") else 2
    try:
        engine_root()
    except EngineMissing as exc:
        print(exc)
        return 2
    from cobol_archaeologist import intake, packs

    try:
        return (packs if step in PACK_STEPS else intake).main(argv)
    except (FileNotFoundError, FileExistsError, ValueError, RuntimeError) as exc:
        print(exc)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
