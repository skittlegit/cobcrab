#!/usr/bin/env bash
# Run a command inside WSL, where GnuCOBOL 3.2.0 and the Rust toolchain live,
# from the repository root, with the project venv and cargo on PATH.
# COBOL Archaeologist (skittlegit/cobol) checked out next to this repository
# is installed too: `cobcrab.rules` needs it, nothing else does.
#
#   wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobcrab.goldens --out ...
#   wsl -d Ubuntu -- bash scripts/wsl.sh cargo test --manifest-path rust/Cargo.toml
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENV="${HOME}/.cache/cobcrab/venv"
STAMP="${VENV}/.installed-from"

ENGINE="$(dirname "${REPO}")/cobol"

UV="${HOME}/.local/bin/uv"

if [ ! -x "${VENV}/bin/python" ]; then
    "${UV}" venv -q --python 3.12 --seed "${VENV}"
fi
PACKAGES=(-e "${REPO}[dev]")
PROJECTS=("${REPO}/pyproject.toml")
if [ -d "${ENGINE}/src/cobol_archaeologist" ]; then
    PACKAGES+=(-e "${ENGINE}")
    PROJECTS+=("${ENGINE}/pyproject.toml")
fi
WANT="$(sha256sum "${PROJECTS[@]}" | sha256sum | cut -d' ' -f1)"
if [ "$(cat "${STAMP}" 2>/dev/null || true)" != "${WANT}" ]; then
    "${UV}" pip install -q --python "${VENV}/bin/python" "${PACKAGES[@]}"
    echo "${WANT}" > "${STAMP}"
fi

export PATH="${VENV}/bin:${HOME}/.cargo/bin:${PATH}"
export CARGO_TARGET_DIR="${HOME}/.cache/cobcrab/target"
cd "${REPO}"
exec "$@"
