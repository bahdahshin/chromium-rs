#!/usr/bin/env python3
"""Prints the crates to test for a change, one per line.

Usage: changed.py CRATES_DIR BASE

These are the crates with a file that differs from the commit BASE, and all that
depend on them. Prints every crate if BASE is not known, or if the toolchain or
the settings of the workspace changed.
"""

import os
import re
import subprocess
import sys


def main():
    crates, base = sys.argv[1:3]
    root = open(os.path.join(crates, "Cargo.toml")).read()
    members = re.findall(r'^    "([\w-]+)",$', root, re.M)
    needs = {}
    for name in members:
        text = open(os.path.join(crates, name, "Cargo.toml")).read()
        needs[name] = set(re.findall(r'path = "\.\./([\w-]+)"', text))

    def git(*args):
        run = subprocess.run(["git", "-C", crates, *args], capture_output=True, text=True)
        return run.stdout if run.returncode == 0 else None

    files = git("diff", "--name-only", "--relative", f"{base}...HEAD")
    if files is None:
        print("\n".join(members))
        return
    changed = {path.split("/")[0] for path in files.split("\n") if "/" in path}
    old = git("show", f"{base}:./Cargo.toml") or ""
    member = re.compile(r'^    "[\w-]+",\n', re.M)
    if member.sub("", old) != member.sub("", root) or git(
            "diff", "--name-only", f"{base}...HEAD", "--", ":(top).github"):
        changed = set(members)
    while True:
        more = {name for name in members if needs[name] & changed} - changed
        if not more:
            break
        changed |= more
    for name in members:
        if name in changed:
            print(name)


if __name__ == "__main__":
    main()
