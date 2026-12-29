#!/usr/bin/env python3
"""Creates an empty crate for each slice, ready for porting.

Usage: scaffold.py CHROMIUM_SRC MANIFEST order.tsv CRATES_DIR SLICE...

Each crate gets its dependencies, a PORTED.tsv to fill in, and a place in the
workspace. Needs the packages that functions.py needs.
"""

import os
import re
import subprocess
import sys

from slices import INCLUDE

HERE = os.path.dirname(os.path.abspath(__file__))


def index(crates):
    """{C++ file: crate} for everything that has been ported or partly ported."""
    out = {}
    for line in open(os.path.join(crates, "INDEX.tsv")):
        if not line.startswith("#"):
            file, crate, _ = line.rstrip("\n").split("\t")
            out.setdefault(file, crate)
    return out


def main():
    src, manifest, order, crates, *wanted = sys.argv[1:]
    rows = {row[0]: row for row in (line.rstrip("\n").split("\t") for line in open(order))}
    done = index(crates)
    for name in wanted:
        _, _, needs, files, _ = rows[name]
        files = files.split()
        text = "".join(open(os.path.join(src, f), errors="replace").read() for f in files)
        includes = set(INCLUDE.findall(text))
        needed = {"chromium-base"} | set(needs.split()) - {"-"}
        needed |= {done[i] for i in includes if i in done}
        if any(i.endswith(".pb.h") for i in includes):
            needed.add("chromium-proto")
        if any("mojom" in i or i.startswith("mojo/") for i in includes):
            needed.add("chromium-mojom")
        needed.discard(name)
        folder = os.path.join(crates, name)
        os.makedirs(os.path.join(folder, "src"), exist_ok=True)
        area = os.path.dirname(files[0])
        with open(os.path.join(folder, "Cargo.toml"), "w") as out:
            out.write(f'[package]\nname = "{name}"\nversion.workspace = true\nedition.workspace = true\n'
                      f'license.workspace = true\npublish.workspace = true\n'
                      f'description = "Rust port of files from Chromium\'s {area}"\n\n'
                      "[lints]\nworkspace = true\n\n[dependencies]\n")
            out.writelines(f'{d} = {{ path = "../{d}" }}\n' for d in sorted(needed))
        lib = os.path.join(folder, "src", "lib.rs")
        if not os.path.exists(lib):
            with open(lib, "w") as out:
                out.write("// Copyright 2026 The Chromium Authors\n"
                          "// Use of this source code is governed by a BSD-style license that can be\n"
                          "// found in the LICENSE file.\n")
        subprocess.run([sys.executable, os.path.join(HERE, "functions.py"), "list",
                        src, manifest, folder, *files], check=True)
        with open(os.path.join(crates, "INDEX.tsv"), "a") as out:
            out.writelines(f"{file}\t{name}\tplanned\n" for file in files if done.get(file) != name)
        path = os.path.join(crates, "Cargo.toml")
        workspace = open(path).read()
        if f'"{name}"' not in workspace:
            with open(path, "w") as out:
                out.write(re.sub(r"(members = \[\n(?:.*\n)*?)\]", rf'\1    "{name}",\n]', workspace, count=1))


if __name__ == "__main__":
    main()
