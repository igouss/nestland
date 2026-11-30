#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
scripts/no-comments crates gates.sh scripts/guarded-run scripts/pure-core scripts/bench scripts/stress-start scripts/dependency-check scripts/zero-copy
scripts/pure-core
scripts/dependency-check
scripts/zero-copy
cargo test --workspace --no-run
timeout 900 cargo test --workspace
