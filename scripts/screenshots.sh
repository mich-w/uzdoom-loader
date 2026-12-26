#!/bin/sh
# Regenerate the README screenshots in docs/screenshots/ and docs/art/demo.gif from the real UI with demo data.
# Needs rsvg-convert (librsvg), the DejaVu Sans Mono font, and for the GIF what scripts/readme_art.py needs.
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
printf '%s\n' "$tmp"/demo/*.svg | xargs -P 8 -I{} rsvg-convert {} -o {}.png
for png in "$tmp"/demo/*.svg.png; do mv "$png" "${png%.svg.png}.png"; done
scripts/readme_art.py --demo "$tmp/demo"
