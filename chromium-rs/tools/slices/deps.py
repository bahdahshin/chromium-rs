#!/usr/bin/env python3
"""Measures what the candidate C++ depends on, for SWARM_PLAN.md.

Usage: deps.py CHROMIUM_SRC MANIFEST slices.tsv

MANIFEST is written by tools/line-count, and slices.tsv by slices.py.
pilot.tsv, next to this script, lists the files of the pilot. The needs of a
file are the needs of the .h and .cc pair it belongs to, judged by #include.
"""

import collections
import os
import re
import sys

from slices import INCLUDE

BASELINE = 11_662_882
GROUPS = ["Only base or its own slice", "Other candidate files",
          "Code outside the candidates", "Mojo or protocol buffer types"]


def stem(path):
    return re.sub(r"(-inl)?\.(h|cc|c|cpp)$", "", path)


def kind(include):
    """Classifies an include that is not a candidate file."""
    if (include.startswith(("base/", "build/", "testing/", "third_party/abseil",
                            "third_party/perfetto"))
            or include.endswith("_export.h") or "buildflags" in include):
        return "base"
    if "mojom" in include or include.endswith(".pb.h") or include.startswith("mojo/"):
        return "generated"
    if include.startswith("third_party/blink"):
        return "blink"
    return "library" if include.startswith("third_party/") else "code"


def main():
    src, manifest, slices = sys.argv[1:4]
    lines = {}
    for line in open(manifest):
        if not line.startswith("#"):
            path, count = line.rstrip("\n").split("\t")[:2]
            lines[path] = int(count)
    units, slice_of = collections.defaultdict(list), {}
    for row in list(open(slices))[1:]:
        cells = row.rstrip("\n").split("\t")
        for path in cells[7].split():
            units[stem(path)].append(path)
            slice_of[stem(path)] = cells[2]

    outside, inside = collections.defaultdict(set), collections.defaultdict(set)
    for unit, paths in units.items():
        for path in paths:
            for include in INCLUDE.findall(open(os.path.join(src, path), errors="replace").read()):
                if stem(include) in units:
                    inside[unit].add(stem(include))
                else:
                    outside[unit].add(include)
    size = {unit: sum(lines[path] for path in paths) for unit, paths in units.items()}
    total = sum(size.values())

    def group(unit):
        kinds = {kind(include) for include in outside[unit]} - {"base"}
        if "generated" in kinds:
            return GROUPS[3]
        if kinds:
            return GROUPS[2]
        other = any(slice_of[needed] != slice_of[unit] for needed in inside[unit])
        return GROUPS[1] if other else GROUPS[0]

    share = collections.Counter()
    for unit in units:
        share[group(unit)] += size[unit]
    pilot, ported = collections.Counter(), collections.Counter()
    for row in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pilot.tsv")):
        if row.startswith("#"):
            continue
        _, path, done = row.rstrip("\n").split("\t")
        pilot[group(stem(path))] += lines[path]
        ported[group(stem(path))] += lines[path] * (done == "yes")
    print(f"Candidate lines: {total:,}\n\nneeds\tlines\tshare\tpilot lines\tported\trate")
    for name in GROUPS:
        print(name, f"{share[name]:,}", f"{share[name] / total:.0%}", f"{pilot[name]:,}",
              f"{ported[name]:,}", f"{ported[name] / pilot[name]:.0%}", sep="\t")
    print(f"Pilot\t\t\t{pilot.total():,}\t{ported.total():,}")

    use = collections.Counter()
    for unit in units:
        for include in outside[unit]:
            if kind(include) == "code":
                use[include] += size[unit]
    # Ties are broken by name, so that the result does not depend on set order.
    order = sorted(use, key=lambda include: (-use[include], include))
    print("\nheaders\tsize with .cc\tcandidate lines with outside needs met\tof baseline")
    for count in (0, 300, 800, 1200, 2000, len(order)):
        ready = set(order[:count])
        met = sum(size[unit] for unit in units
                  if all(kind(i) in ("base", "generated", "library") or i in ready
                         for i in outside[unit]))
        code = sum(lines.get(path, 0) for path in
                   {stem(include) + end for include in ready for end in (".h", ".cc")})
        print(f"{count}\t{code:,}\t{met:,}\t{met / BASELINE:.1%}")

    # What the outside code needs in turn, with and without its .cc files. Candidate
    # files are followed too, but only the outside code is counted.
    print("\nheaders\tfollowed\tfile pairs needed\tlines")
    for count in (300, 1200):
        for ends in ((".h",), (".h", ".cc")):
            seen, front = set(), {stem(include) for include in order[:count]}
            while front:
                seen |= front
                needed = set()
                for path in (unit + end for unit in front for end in ends):
                    if path in lines:
                        text = open(os.path.join(src, path), errors="replace").read()
                        needed |= {stem(i) for i in INCLUDE.findall(text) if kind(i) == "code"}
                front = needed - seen
            code = sum(lines.get(unit + end, 0) for unit in seen - units.keys() for end in ends)
            print(count, " and ".join(ends), f"{len(seen - units.keys()):,}", f"{code:,}", sep="\t")


if __name__ == "__main__":
    main()
