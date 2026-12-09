#!/usr/bin/env bash
# CI locale de Kinetik : formatage, lints, build et tests de tout le workspace.
# Usage : scripts/ci.sh            (depuis n'importe où dans le dépôt)
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }

step "cargo fmt --check"
cargo fmt --all -- --check

step "cargo clippy -D warnings"
cargo clippy --workspace --all-targets -- -D warnings

step "cargo test"
cargo test --workspace

printf '\n\033[1;32mCI locale OK\033[0m\n'
