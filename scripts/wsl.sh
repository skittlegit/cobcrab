#!/usr/bin/env bash
# Run a command inside WSL, where GnuCOBOL 3.2.0 and the Rust toolchain live,
# from the repository root, with the project venv and cargo on PATH.
#
#   wsl -d Ubuntu -- bash scripts/wsl.sh python -m cobol2rust.goldens --out ...
#   wsl -d Ubuntu -- bash scripts/wsl.sh cargo test --manifest-path rust/Cargo.toml
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENV="${HOME}/.cache/cobol2rust/venv"
STAMP="${VENV}/.installed-from"

UV="${HOME}/.local/bin/uv"

if [ ! -x "${VENV}/bin/python" ]; then
    "${UV}" venv -q --python 3.12 --seed "${VENV}"
fi
WANT="$(sha256sum "${REPO}/pyproject.toml" | cut -d' ' -f1)"
if [ "$(cat "${STAMP}" 2>/dev/null || true)" != "${WANT}" ]; then
    "${UV}" pip install -q --python "${VENV}/bin/python" -e "${REPO}[dev]"
    echo "${WANT}" > "${STAMP}"
fi

export PATH="${VENV}/bin:${HOME}/.cargo/bin:${PATH}"
export CARGO_TARGET_DIR="${HOME}/.cache/cobol2rust/target"
cd "${REPO}"
exec "$@"
