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
