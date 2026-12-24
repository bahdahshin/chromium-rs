# chromium-rs

This folder is for the project's own code. The Chromium source is a separate
git submodule in [`../chromium`](../chromium), pinned to a specific commit.

## Getting the Chromium source

From the repository root:

```bash
git submodule update --init --depth 1 chromium
```

This skips Chromium's history but still needs many gigabytes of disk space.
It provides the source for reference only. Building Chromium also requires
`depot_tools` and `gclient sync`.

## Rust conversion plan

See [`CONVERSION_PLAN.md`](CONVERSION_PLAN.md) for the plan to convert 10% of
Chromium to Rust, and [`BASELINE.md`](BASELINE.md) for the current line counts.
[`SWARM_PLAN.md`](SWARM_PLAN.md) plans a larger port with 1,900 agents, and
[`PILOT.md`](PILOT.md) has the results of its first stage. The ported components, and
their status, are in [`crates`](crates/README.md).
