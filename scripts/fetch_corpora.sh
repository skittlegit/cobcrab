#!/usr/bin/env bash
# Fetch AWS CardDemo (Apache-2.0) at its pinned commit into data/corpora/carddemo.
# Line-level fixtures are pinned to this commit, so a checkout at any other
# commit is an error, never silently accepted.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/data/corpora/carddemo"
PIN="59cc6c2fd7ebd7ef7925cad552a01a4b8b6e4d5e"
URL="https://github.com/aws-samples/aws-mainframe-modernization-carddemo.git"

if [ -e "$DEST" ]; then
    HEAD="$(git -C "$DEST" rev-parse HEAD 2>/dev/null || true)"
    if [ "$HEAD" != "$PIN" ]; then
        echo "ERROR: $DEST is at ${HEAD:-<not a checkout>}, expected $PIN" >&2
        echo "Re-fetch with: rm -rf data/corpora/carddemo && bash scripts/fetch_corpora.sh" >&2
        exit 1
    fi
    echo "carddemo already at ${PIN:0:12}"
    exit 0
fi
mkdir -p "$DEST"
git -C "$DEST" init -q
git -C "$DEST" remote add origin "$URL"
git -C "$DEST" fetch -q --depth 1 origin "$PIN"
git -C "$DEST" checkout -q FETCH_HEAD
echo "carddemo fetched at ${PIN:0:12}"
