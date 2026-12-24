# Slices for the swarm

- `slices.py CHROMIUM_SRC MANIFEST > slices.tsv` splits the candidate C++ in the
  [conversion plan](../../CONVERSION_PLAN.md) into slices of about 1,600 lines.
  `MANIFEST` comes from [`line-count`](../line-count). Slices that need the fewest
  outside headers come first in each wave.
- `check.sh CRATE` checks one ported crate: formatting, Clippy, tests, no
  unfinished code, no ignored tests and no outside dependencies.
