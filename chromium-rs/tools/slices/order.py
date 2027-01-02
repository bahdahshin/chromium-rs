#!/usr/bin/env python3
"""Groups C++ files into slices, and orders the slices by what they need.

Usage: order.py CHROMIUM_SRC MANIFEST LIST CRATES_DIR [LINES] > order.tsv

LIST has one file per line, without its extension: the .h and .cc are taken
together. With `<tab>interface` after it, only the .h is taken, to be ported as
types and traits; with `<tab>source`, only the .cc. Slices get names that CRATES_DIR does not have yet. MANIFEST
comes from tools/line-count. LINES is the size to aim
for, 1,900 if not given.

Files that include each other end up in the same slice, unless they are too many.
Then only what their headers include decides, and the slices have to agree on
interfaces. A slice only needs slices that come before it, so it can start when
those are done.

Output columns: slice, lines, slices it needs, files, unit tests.
"""

import collections
import functools
import os
import re
import sys

from deps import kind, stem
from slices import INCLUDE

sys.setrecursionlimit(20_000)


def groups(edges):
    """Strongly connected files (Tarjan), each group after the ones it needs."""
    index, low, stack, on, out = {}, {}, [], set(), []

    def visit(node):
        index[node] = low[node] = len(index)
        stack.append(node)
        on.add(node)
        for needed in sorted(edges[node]):
            if needed not in index:
                visit(needed)
                low[node] = min(low[node], low[needed])
            elif needed in on:
                low[node] = min(low[node], index[needed])
        if low[node] == index[node]:
            group = []
            while not group or group[-1] != node:
                group.append(stack.pop())
                on.discard(group[-1])
            out.append(sorted(group))

    for node in sorted(edges):
        if node not in index:
            visit(node)
    return out


def main():
    src, manifest, names, crates = sys.argv[1:5]
    target = int(sys.argv[5]) if len(sys.argv) > 5 else 1900
    lines = {}
    for line in open(manifest):
        if not line.startswith("#"):
            path, count = line.rstrip("\n").split("\t")[:2]
            lines[path] = int(count)
    units = {}
    for line in open(names):
        unit, _, how = line.rstrip("\n").partition("\t")
        ends = {"interface": (".h",), "source": (".cc",)}.get(
            how, (".h", "-inl.h", ".cc", ".cpp", ".c"))
        files = [unit + end for end in ends if unit + end in lines]
        if files:
            units[unit] = files
    edges, header_edges = {}, {}
    for unit, files in units.items():
        edges[unit], header_edges[unit] = set(), set()
        for path in files:
            text = open(os.path.join(src, path), errors="replace").read()
            found = {stem(i) for i in INCLUDE.findall(text) if kind(i) in ("code", "blink")}
            edges[unit] |= (found & units.keys()) - {unit}
            if path.endswith(".h"):
                header_edges[unit] |= (found & units.keys()) - {unit}
    # A .cc without a header, like url_canon_host.cc, implements part of another
    # header, url_canon.h. What uses that header needs it too.
    alone = {unit for unit, files in units.items() if not any(f.endswith(".h") for f in files)}
    for unit in alone:
        header = max((h for h in edges[unit] if unit.startswith(h + "_")), key=len, default=None)
        for user, files in units.items():
            if header in edges[user] and user not in alone and len(files) > 1:
                edges[user].add(unit)
    size = {unit: sum(lines[path] for path in files) for unit, files in units.items()}

    slices, slice_of, needs = [], {}, []
    open_slices = collections.defaultdict(list)

    ordered = []
    for group in groups(edges):
        if sum(size[unit] for unit in group) > 1.5 * target:
            inner = {unit: header_edges[unit] & set(group) for unit in group}
            for unit in group:
                edges[unit] = (edges[unit] - set(group)) | inner[unit]
            ordered += groups(inner)
        else:
            ordered.append(group)

    def reaches(start, goal):
        todo, seen = [start], set()
        while todo:
            at = todo.pop()
            if at == goal:
                return True
            if at not in seen:
                seen.add(at)
                todo += needs[at]
        return False

    for group in ordered:
        total = sum(size[unit] for unit in group)
        needed = {slice_of[n] for unit in group for n in edges[unit] if n in slice_of}
        area = "/".join(os.path.dirname(group[0]).split("/")[:2])
        place = None
        for number in open_slices[area]:
            # Joining must not make two slices need each other.
            if slices[number][0] + total <= target and not any(
                    n != number and reaches(n, number) for n in needed):
                place = number
                break
        if place is None:
            place = len(slices)
            slices.append([0, area, []])
            needs.append(set())
            open_slices[area].append(place)
        slices[place][0] += total
        slices[place][2] += group
        needs[place] |= needed - {place}
        for unit in group:
            slice_of[unit] = place

    @functools.cache
    def level(number):
        """How many slices have to be done one after another before this one."""
        return max((1 + level(n) for n in needs[number]), default=0)

    # Small slices join another one, from the same part of the tree if possible.
    for number in sorted(range(len(slices)), key=lambda n: slices[n][0]):
        total, area, members = slices[number]
        if total > target / 2:
            continue
        users = [n for n in range(len(slices)) if number in needs[n]]
        choices = []
        level.cache_clear()
        own = level(number)
        for other, (size_there, area_there, files_there) in enumerate(slices):
            if other == number or not files_there or size_there + total > target:
                continue
            if any(n != other and reaches(n, other) for n in needs[number]) or any(
                    n != number and reaches(n, number) for n in needs[other]):
                continue
            near = len(os.path.commonprefix([area.split("/"), area_there.split("/")]))
            # Joining a slice of another level makes the longest chain longer.
            choices.append((min(near, 1), -abs(level(other) - own), near, size_there, other))
        if not choices:
            continue
        other = max(choices)[-1]
        slices[other][0] += total
        slices[other][2] += members
        needs[other] = (needs[other] | needs[number]) - {number, other}
        for user in users:
            needs[user].discard(number)
            if user != other:
                needs[user].add(other)
        slices[number][0], slices[number][2] = 0, []
        needs[number] = set()

    counts, label = collections.Counter(), []
    for _, area, members in slices:
        name = re.sub(r"[^a-z0-9]+", "-", area.lower())
        counts[area] += bool(members)
        while members and os.path.exists(os.path.join(crates, f"{name}-s{counts[area]}")):
            counts[area] += 1
        label.append(f"{name}-s{counts[area]}")
    # Each slice after the ones it needs.
    sequence, placed = [], set()

    def place_after_needs(number):
        if number not in placed and slices[number][2]:
            placed.add(number)
            for needed in sorted(needs[number]):
                place_after_needs(needed)
            sequence.append(number)

    for number in range(len(slices)):
        place_after_needs(number)
    print("slice\tlines\tneeds\tfiles\ttests")
    for number in sequence:
        total, _, members = slices[number]
        files = [path for unit in members for path in units[unit]]
        # Blink calls its unit tests foo_test.cc.
        tests = sorted({unit + end for unit in members for end in ("_unittest.cc", "_test.cc")
                        if os.path.exists(os.path.join(src, unit + end))})
        print(label[number], total, " ".join(sorted(label[n] for n in needs[number])) or "-",
              " ".join(files), " ".join(tests) or "-", sep="\t")


if __name__ == "__main__":
    main()
