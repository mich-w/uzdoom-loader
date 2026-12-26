#!/usr/bin/env python3
"""Print the licence texts of the crates built into the program for a target (release archives include them)."""
import json
import subprocess
import sys
from pathlib import Path


def main():
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", sys.argv[1]]
    metadata = json.loads(subprocess.run(command, check=True, capture_output=True).stdout)
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}

    # What ends up in the program: normal dependencies only, no build or dev ones.
    root = metadata["resolve"]["root"]
    used, todo = set(), [root]
    while todo:
        package = todo.pop()
        if package not in used:
            used.add(package)
            todo += [d["pkg"] for d in nodes[package]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    used.remove(root)

    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print("uzdoom-loader is built with the Rust standard library (MIT or Apache-2.0, https://www.rust-lang.org)")
    print("and these crates:")
    texts = {}
    for package in sorted((packages[i] for i in used), key=lambda p: p["name"]):
        title = f"{package['name']} {package['version']} ({package['license']})"
        folder = Path(package["manifest_path"]).parent
        files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
        print(f"  {title}" + ("" if files else f", {package['repository']}"))
        for file in files:
            texts.setdefault(file.read_text(encoding="utf-8", errors="replace").strip(), []).append(title)
    for text, titles in texts.items():
        print("\n" + "=" * 100 + "\n" + "\n".join(titles) + "\n" + "-" * 100 + "\n\n" + text)


if __name__ == "__main__":
    main()
