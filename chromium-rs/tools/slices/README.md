# Slices for the swarm

- `slices.py CHROMIUM_SRC MANIFEST > slices.tsv` splits the candidate C++ in the
  [conversion plan](../../CONVERSION_PLAN.md) into slices of about 1,600 lines.
  `MANIFEST` comes from [`line-count`](../line-count). Slices that need the fewest
  outside headers come first in each wave.
- `deps.py CHROMIUM_SRC MANIFEST slices.tsv` measures what the candidate C++
  depends on, for the [swarm plan](../../SWARM_PLAN.md). `CHROMIUM_SRC` is a full
  checkout. `pilot.tsv` lists the files of the pilot and whether each was fully
  ported.
- `order.py CHROMIUM_SRC MANIFEST LIST CRATES_DIR > order.tsv` makes slices in dependency
  order: each needs only slices that come before it. Includes of Blink count too.
- `scaffold.py CHROMIUM_SRC MANIFEST order.tsv CRATES_DIR SLICE...` creates an
  empty crate for each slice, with its dependencies and its `PORTED.tsv`.
- `functions.py` writes and checks `PORTED.tsv`, which says for every C++ function
  what it became in Rust. A file counts only if no function is missing. Functions
  that exist only for Windows, Apple, Android or Fuchsia are marked `other-system`;
  their files do not count either, but are reported separately. `functions.py
  list` and `scaffold.py` need the Python packages `tree-sitter` and
  `tree-sitter-cpp`.
- `changed.py CRATES_DIR BASE` prints the crates that a change affects. The GitHub
  checks test only those.
- `check.sh CRATE` checks one ported crate: formatting, Clippy, tests, no
  unfinished code, no ignored tests, no outside dependencies, every source file
  compiled, and `PORTED.tsv`.

[`crates/INDEX.tsv`](../../crates/INDEX.tsv) lists the crate of every C++ file that
is ported, partly ported or planned.
