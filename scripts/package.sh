#!/usr/bin/env bash
# Build a release archive for one target: dist/uzdoom-loader-<version>-<name>.{tar.gz,zip} and its .sha256.
#
#   scripts/package.sh x86_64-unknown-linux-musl linux-x86_64
#   scripts/package.sh x86_64-pc-windows-msvc windows-x86_64
#
# Used by .github/workflows/release.yml; needs `rustup target add <target>`, Python 3 and (for Windows) 7z or zip.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

target=$1
name=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
python=$(command -v python3 || command -v python)
folder="uzdoom-loader-$version-$name"
exe=uzdoom-loader
[[ $target == *windows* ]] && exe=uzdoom-loader.exe

cargo build --release --locked --target "$target"

rm -rf "dist/$folder"
mkdir -p "dist/$folder"
cp "target/$target/release/$exe" LICENSE CHANGELOG.md docs/MANUAL.md "dist/$folder/"
"$python" scripts/third_party_licenses.py "$target" > "dist/$folder/THIRD-PARTY-LICENSES.txt"

cd dist
if [[ $target == *windows* ]]; then
    archive="$folder.zip"
    rm -f "$archive"
    if command -v 7z > /dev/null; then 7z a -bso0 "$archive" "$folder"; else zip -qr "$archive" "$folder"; fi
else
    archive="$folder.tar.gz"
    tar --owner=0 --group=0 -czf "$archive" "$folder"
fi
sha256sum "$archive" > "$archive.sha256"
echo "dist/$archive"
