#!/usr/bin/env bash
# Fetch the estates cobcrab is tried on into data/corpora, each at its pinned
# commit: AWS CardDemo (Apache-2.0) and IBM CBSA (EPL-2.0). Line-level
# fixtures are pinned to these commits, so a checkout at any other commit is an
# error, never silently accepted.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

fetch() {
    local name="$1" pin="$2" url="$3" dest="$ROOT/data/corpora/$1" head
    if [ -e "$dest" ]; then
        head="$(git -C "$dest" rev-parse HEAD 2>/dev/null || true)"
        if [ "$head" != "$pin" ]; then
            echo "ERROR: $dest is at ${head:-<not a checkout>}, expected $pin" >&2
            echo "Move it away and run this again." >&2
            exit 1
        fi
        echo "$name already at ${pin:0:12}"
        return
    fi
    mkdir -p "$dest"
    git -C "$dest" init -q
    git -C "$dest" remote add origin "$url"
    git -C "$dest" fetch -q --depth 1 origin "$pin"
    git -C "$dest" checkout -q FETCH_HEAD
    echo "$name fetched at ${pin:0:12}"
}

fetch carddemo 59cc6c2fd7ebd7ef7925cad552a01a4b8b6e4d5e \
    https://github.com/aws-samples/aws-mainframe-modernization-carddemo.git
fetch cbsa 46cbda52051d5cded017d72ad653df68b8ec1b60 \
    https://github.com/cicsdev/cics-banking-sample-application-cbsa.git
