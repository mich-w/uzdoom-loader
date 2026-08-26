#!/usr/bin/env bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COVERAGE_DIR="$SCRIPT_DIR/target/coverage"
mkdir -p "$COVERAGE_DIR"

echo "Running tests with coverage..."
cargo llvm-cov --release --all-targets --lcov --output-path "$COVERAGE_DIR/lcov.info"

echo ""
echo "Generating HTML report..."
cargo llvm-cov --release --all-targets --html --output-dir "$COVERAGE_DIR/html"

echo ""
echo "Coverage report generated:"
echo "  LCOV: $COVERAGE_DIR/lcov.info"
echo "  HTML: $COVERAGE_DIR/html/"
echo ""
echo "Open the HTML report with:"
echo "  xdg-open \"$COVERAGE_DIR/html/index.html\""
