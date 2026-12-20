#!/bin/sh
# Regenerate the README screenshots in docs/screenshots/ from the real UI with demo data.
# Needs rsvg-convert (librsvg) and the DejaVu Sans Mono font.
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cargo run --quiet --example screenshots -- "$tmp"
mkdir -p docs/screenshots
for svg in "$tmp"/*.svg; do
    rsvg-convert --zoom 1.5 "$svg" -o "docs/screenshots/$(basename "${svg%.svg}").png"
done
ls docs/screenshots
