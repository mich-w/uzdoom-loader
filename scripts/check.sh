#!/usr/bin/env bash
# Lint (warnings are errors) and run all tests. Used by .githooks/pre-commit; also fine to run by hand.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

echo "check: cargo clippy --all-targets -- -D warnings"
cargo clippy --quiet --all-targets -- -D warnings

echo "check: cargo test"
if ! output=$(cargo test --quiet 2>&1); then
    echo "$output"
    echo "check: tests failed"
    exit 1
fi
echo "$output" | grep -E "^test result" | awk '{passed += $4} END {print "check: " passed " tests passed"}'
