"""The licenses of all crates that are compiled into a program, as one text.

    python3 licenses.py PACKAGE
"""

import json
import pathlib
import subprocess
import sys

TARGET = "x86_64-unknown-linux-gnu"

MIT = """\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def run(*args):
    return subprocess.run(["cargo", *args], check=True, capture_output=True, text=True).stdout


def main():
    tree = run("tree", "--locked", "-p", sys.argv[1], "--target", TARGET, "-e", "normal", "--prefix", "none", "-f", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    metadata = run("metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET)
    texts, missing = {}, []
    for p in sorted(json.loads(metadata)["packages"], key=lambda p: (p["name"], p["version"])):
        if (p["name"], "v" + p["version"]) not in used or p["source"] is None:
            continue
        folder = pathlib.Path(p["manifest_path"]).parent
        names = ("license", "licence", "copying", "notice", "copyright", "unlicense")
        files = [f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(names)]
        files += folder.glob("fonts/*.txt")
        who = f"{p['name']} {p['version']} ({p['license'] or 'see its text'})"
        if not any(f.parent == folder for f in files):
            missing.append(f"{who}\n    {', '.join(p['authors']) or 'its authors'}\n    {p['repository'] or ''}")
        for f in sorted(files):
            texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(who)
    print("Crates (Rust libraries) that are part of this program, with their licenses.\n")
    for text, who in sorted(texts.items(), key=lambda t: t[1]):
        print("=" * 80, *dict.fromkeys(who), "-" * 80, text, "", sep="\n")
    if missing:
        print("=" * 80, "These name their license but have no file with its text. The texts are below.", "", *missing, sep="\n")
        print("", "=" * 80, "MIT", "-" * 80, MIT, sep="\n")
        print("", "=" * 80, "Apache-2.0", "-" * 80, pathlib.Path("/usr/share/common-licenses/Apache-2.0").read_text(), sep="\n")


main()
