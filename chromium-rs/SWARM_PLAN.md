# Plan: port 10% of Chromium with a swarm of 1,000 Haiku agents

**Status: the pilot (stage 1) is finished, and stage 2 has not started.** It shows that this plan does not reach 10% as written: most slices were accepted, but only just over a third of their lines could be fully ported. See the [results](PILOT.md). The rest of this document is the plan as it was before the pilot.

This covers how to **write** the Rust for the 10% target in the [conversion plan](CONVERSION_PLAN.md).

## 1. What this can and cannot deliver

| | Lines of C++ | Can the swarm do it? |
|---|---:|---|
| **Ported:** a standalone Rust version exists and passes its tests | 1,166,289 (10%) | Yes, this is the goal here |
| **Retired:** the C++ is deleted because Rust replaced it | 1,166,289 (10%) | No. It needs full Chromium builds, C++ bindings, rollout, and upstream approval or a fork |

The conversion plan counts only retired lines. After a fully successful swarm, **progress on that measure is still 0%**. Report "ported" as a separate number and never as the 10%.

Ported so far: 12,254 lines, about 0.1%.

## 2. Is 1,000 agents enough?

Just enough, if most agents write code and few review it. The first swarm gives measured rates:

| | First swarm | This plan |
|---|---:|---:|
| Agents | 20 | 1,000 |
| C++ lines | 12,254 | 1,154,035 |
| Lines per porting agent | 1,225 | about 1,520 |
| Slices per reviewer | 1 | about 5 |
| Tokens | 5.1 million | about 255 million |
| Running time, 8 agents at once | 26 minutes | about 22 hours |

Tokens and time are scaled up by agent count, so treat them as rough. They are more likely to be too low: the first ten components were chosen because they were easy.

| Role | Agents | Job |
|---|---:|---|
| Porters | 760 | One slice each: Rust code, ported unit tests, list of differences |
| Reviewers | 150 | Compare about five slices each with the C++, and fix what they find |
| Repair | 90 | Slices that do not compile, fail tests or were rejected |

1,000 is also the limit for one workflow run.

## 3. What to port

The conversion plan's five waves hold 2.20 million lines. Leaving out platform-specific, Objective-C and UI files leaves **1.95 million**, so about 60% of it must be ported.

| Wave | Portable lines | Slices of about 1,600 lines |
|---|---:|---:|
| A. Parsers and leaf libraries | 128,750 | 93 |
| B. Network, storage, devices | 310,312 | 199 |
| C. Browser component logic | 663,891 | 467 |
| D. Separate processes | 408,138 | 310 |
| E. GPU, media, ChromeOS | 441,884 | 316 |
| **Total** | **1,952,975** | **1,385** |

A slice is a group of neighbouring files, with each `.h` and `.cc` kept together. Pick the 760 with the fewest dependencies outside the pool, A first. The 21 files too large for one slice are split by hand or skipped.

## 4. Stages

Each stage ends with a decision to continue. The agent counts add up to 1,000.

| Stage | Agents | Work | Continue if |
|---|---:|---|---|
| **0. Prepare** | 0 | Slice list, shared crates, prompts, automatic checks per slice | One slice passes from start to finish |
| **1. Pilot** | 40 | 30 slices, six from each wave | At least 80% accepted, and tokens per slice within twice the estimate |
| **2. Waves A and B** | 260 | About 200 slices | At least 80% accepted; C++ comparison finds under one error per 1,000 lines |
| **3. Waves C to E** | 700 | About 530 slices | Final count |

**Shared crates come first.** Strings, time, URLs, callbacks, feature flags and Mojo types are used everywhere. Without one agreed version, hundreds of agents would each invent their own. These are written in stage 0, not by the swarm.

## 5. Rules for each slice

1. Read the C++ and its tests. If the slice mostly calls code that is not ported, report it as **blocked** and stop. Do not write stubs that only look finished.
2. Write safe Rust in `crates/<component>`, using the shared crates. No `unsafe` and no new outside dependencies.
3. Port the C++ unit tests with the same inputs and expected values.
4. List every difference from the C++ in the crate documentation.
5. Pass formatting, Clippy and all tests. A script checks this, not the agent's own report.

A slice counts as ported only when the checks pass and a reviewer accepts it. Lines in blocked or partly ported files do not count.

## 6. Checking the results

| Check | Coverage |
|---|---|
| Formatting, Clippy, tests, no `unsafe` | Every slice |
| Review against the C++ by a second agent | Every slice |
| Comparison with the compiled C++ on generated inputs | All parsers of untrusted data, and a random 5% of the rest |
| Line count of ported files | Automatic, from the slice list |

The [comparison tool](crates/COMPARISON.md) found three errors in the first ten ports after review had passed them. Most of the swarm's output will not get that check, so expect undetected errors in it.

## 7. Practical limits

- **Machine:** the current one has 4 cores and 15 GB of memory. Compiling for eight agents at once will slow down as the workspace grows. Each agent should build only its own crate.
- **Interruptions:** the session can be shut down when idle. Commit and push after every batch of about 25 slices, and make each batch restartable.
- **Review by people:** over a million lines cannot be reviewed in one PR. This PR holds the plan and the pilot. Later stages get one PR per component group.
- **Automatic checks:** the GitHub workflow stops after 20 minutes. Change it to test only the crates that changed.

## 8. Main risks

| Risk | Response |
|---|---|
| Waves C to E depend heavily on code outside the pool | Pilot includes all five waves; stop there if too many slices are blocked |
| Agents write plausible code that behaves differently | Ported tests, second-agent review, sampled C++ comparison |
| Under 760 slices succeed | Report the real percentage; do not relax the rules in section 5 |
| Chromium changes while ports wait | Stay on the pinned commit; ports go stale until integrated |
| Large cost for code that never ships | Settle the upstream-or-fork question before stage 3 |

## 9. Decisions needed

1. Approve the **pilot** (40 agents, about 10 million tokens), then decide on the rest from its results?
2. Is "ported" worth 255 million tokens or more before there is a route to retiring the C++?
