# Slices for the swarm

- `slices.py CHROMIUM_SRC MANIFEST > slices.tsv` splits the candidate C++ in the
  [conversion plan](../../CONVERSION_PLAN.md) into slices of about 1,600 lines.
  `MANIFEST` comes from [`line-count`](../line-count). Slices that need the fewest
  outside headers come first in each wave.
- `deps.py CHROMIUM_SRC MANIFEST slices.tsv` measures what the candidate C++
  depends on, for the [swarm plan](../../SWARM_PLAN.md). `CHROMIUM_SRC` is a full
  checkout. `pilot.tsv` lists the files of the pilot and whether each was fully
  ported.
- `check.sh CRATE` checks one ported crate: formatting, Clippy, tests, no
  unfinished code, no ignored tests and no outside dependencies.
