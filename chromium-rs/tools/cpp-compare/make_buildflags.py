#!/usr/bin/env python3
"""Writes stand-ins for the buildflag headers that GN would generate.

Usage: make_buildflags.py CHROMIUM_SRC OUT_DIR

Every generated flag that the sources mention is turned off, except those in
ENABLED. None of them affects the code being compared.
"""

import pathlib
import re
import sys

ENABLED = {"HAS_64_BIT_POINTERS"}

SOURCE_DIRS = [
    "base", "components/query_parser", "crypto", "media", "mojo", "net",
    "skia", "ui/gfx", "url",
]
INCLUDE = re.compile(r'^\s*#\s*include\s+"([^"]*buildflags\.h)"', re.M)
USE = re.compile(r"\b((?:PA_)?BUILDFLAG)\((\w+)\)")
DEFINE = re.compile(r"#\s*define\s+((?:PA_)?BUILDFLAG)_INTERNAL_(\w+)\(\)")


def main():
    src, out = map(pathlib.Path, sys.argv[1:3])
    headers, used, defined = set(), set(), set()
    files = [src / "build/build_config.h"]
    for directory in SOURCE_DIRS:
        files += (p for p in (src / directory).rglob("*")
                  if p.suffix in {".h", ".cc", ".inc"})
    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        headers.update(INCLUDE.findall(text))
        used.update(USE.findall(text))
        defined.update(DEFINE.findall(text))

    lines = ["#ifndef CPP_COMPARE_ALL_BUILDFLAGS_H_",
             "#define CPP_COMPARE_ALL_BUILDFLAGS_H_",
             '#include "build/buildflag.h"',
             '#include "partition_alloc/buildflag.h"']
    for macro, flag in sorted(used - defined):
        value = int(flag in ENABLED)
        lines.append(f"#define {macro}_INTERNAL_{flag}() ({value})")
    lines.append("#endif")
    out.mkdir(parents=True, exist_ok=True)
    (out / "all_buildflags.h").write_text("\n".join(lines) + "\n")

    search = [src, src / "base/allocator/partition_allocator/src"]
    for header in sorted(headers):
        if not any((root / header).exists() for root in search):
            path = out / header
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('#include "all_buildflags.h"\n')


main()
