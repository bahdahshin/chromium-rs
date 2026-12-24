# Plan: convert 10% of Chromium to Rust

Status: the baseline is counted, and ten components and the slices of a [40-agent pilot](PILOT.md) have standalone Rust ports in [`crates`](crates/README.md). None is integrated into Chromium, so **0% is retired**. [`SWARM_PLAN.md`](SWARM_PLAN.md) proposes how to write the rest with a swarm of agents. Based on Chromium 162.0.8237.0 (`82fdee4bb47d`), the commit pinned in [`../chromium`](../chromium).

## 1. Summary

- **Target:** retire **1.17M lines** of first-party C/C++/Objective-C and replace them with Rust.
- **Baseline:** **11,662,882 lines** at the pinned commit, counted by [`tools/line-count`](tools/line-count/README.md). See [`BASELINE.md`](BASELINE.md).
- **Parsers alone are not enough.** The best security targets total about 0.14M lines, or 1.2%. Reaching 10% also needs networking, browser components, standalone services and GPU/media code.
- **Candidate pool:** 2.21M lines, of which about 1.32M are expected to be convertible. That is only 14% above target.
- **Scale:** a multi-year, team-sized programme. Each phase ends in a go/no-go decision and is useful on its own.

## 2. Measuring the 10%

**Progress = retired C++ lines ÷ frozen baseline lines**

| Term | Definition |
|---|---|
| Baseline | Non-blank, non-comment lines in hand-written `.c .cc .cpp .h .m .mm` files at the pinned commit |
| Included | First-party directories, plus `third_party/blink` |
| Excluded | Other `third_party`, V8, generated code, build tools, tests, fuzzers, mocks |
| Retired | Baseline lines deleted because Rust serves that function by default on every platform the C++ supported |

Rules that keep the number honest:

- Count **C++ removed**, not Rust written, so verbose Rust earns nothing.
- Subtract new C++ shim lines from the retired total.
- Code replaced by an existing crate counts, but is reported separately from hand-ported code.
- Dead-code deletion and moved files do not count.
- While both versions exist, the component counts as zero.
- Rust already in the tree does not count. It is about 47k lines in 253 files, including tests.
- The denominator stays frozen. Also report the share against current upstream, for context.

Secondary measures: share of untrusted-input parsers in Rust, `unsafe` lines per 1,000 Rust lines, FFI functions per component, and memory-safety bugs in converted areas.

**How the baseline was counted:** [`tools/line-count`](tools/line-count/README.md) reads every file in the pinned commit and applies the rules above. Its README lists the exact exclusions and their limits.

## 3. What Chromium already provides

| Need | Reuse |
|---|---|
| Build rules | `build/rust/rust_static_library.gni`, `build/rust/cargo_crate.gni`, `build/config/rust.gni` |
| C++/Rust interop | `cxx` (current recommendation); Crubit for C++ calling Rust |
| IPC without FFI | `mojo/public/rust` bindings |
| Tests | `testing/rust_gtest_interop` (Rust tests inside gtest binaries) |
| Crate imports | `tools/crates/run_gnrt.py`, `third_party/rust/chromium_crates_io/Cargo.toml` |
| Vendored crates | `png`, `zune-jpeg`, `image`, `symphonia`, `serde_json_lenient`, `sfv`, `xml`, `skrifa`, ICU4X, `prost` |
| In-tree examples | `components/cbor/rust`, `components/web_package/rust`, `media/formats/mp4`, `media/parsers/parse_jpeg.rs` |

Constraints that shape the order of work:

- **`base`, `net` and other Cronet dependencies cannot use Crubit for Rust calling C++**, because the Android build system lacks support. Use `cxx` there.
- Rust unit tests are not built for Android, so Android needs coverage through C++ tests that call the Rust code.
- Clippy is enforced by Chromium's commit queue. Unstable Rust features need approval.
- Blink's garbage-collected objects should not be owned by Rust. Convert the tokenising and parsing cores, and leave DOM construction in C++.

## 4. Components

Sizes are exact counts at the pinned commit, in thousands of lines. "Share" is a planning assumption for how much can realistically be retired.

| Wave | Components | Pool | Share | Retired | Running % |
|---|---|---:|---:|---:|---:|
| **A. Parsers and leaf libraries** | `media/{formats,parsers,muxers}`, Blink image decoders, CSS/HTML/XML parsers, `url`, `base/json`, `components/{cbor,web_package,zucchini,url_formatter,url_matcher,subresource_filter}`, `services/data_decoder` | 138 | 85% | 117 | 1.0% |
| **B. Network, storage, devices** | `net/{http,dns,cookies,disk_cache,websockets,spdy,quic,cert,ssl,filter}`, `crypto`, `sql`, `storage`, IndexedDB backend, `device/{fido,bluetooth}` | 339 | 65% | 221 | 2.9% |
| **C. Browser component logic** | `components/{autofill,sync,password_manager,omnibox,policy,safe_browsing,optimization_guide,signin,segmentation_platform,metrics,history}` and 14 smaller ones | 709 | 60% | 425 | 6.5% |
| **D. Separate processes** | `remoting`, `services` (network service included), `chrome/{updater,installer,services,utility}`, `printing` | 508 | 60% | 305 | 9.2% |
| **E. GPU, media, ChromeOS** | `gpu/command_buffer`, `media/{gpu,filters}`, `chromeos/ash/components`, Blink WebAudio, WebCodecs and IndexedDB, `platform/audio` | 513 | 50% | 256 | 11.4% |
| **Total** | | **2,207** | | **1,324** | **11.4%** |

The smaller components in Wave C are `bookmarks`, `variations`, `leveldb_proto`, `update_client`, `content_settings`, `paint_preview`, `trusted_vault`, `search_engines`, `commerce`, `feed`, `webcrypto`, `visitedlink`, `query_parser` and `crash`.

**Leave in C++:** V8, Skia, Blink layout/DOM/style, `cc`, UI toolkits, `content` core, `base` primitives (`raw_ptr`, task scheduling, PartitionAlloc), and platform-specific Objective-C. They are deeply entangled, or bound to C++ APIs.

**Ranking within a wave:** untrusted input × process privilege, then few C++ callers, good existing tests or fuzzers, an available crate, and low churn.

## 5. Phases

Durations assume a ramp to about 30 engineers and are to be recalibrated after Phase 1.

| Phase | Work | Exit gate |
|---|---|---|
| **0. Baseline** (2–3 months) | Exact line-count tool (done) and component manifest; full Chromium build and test baseline; confirm owners | Count reproduces exactly; target fixed |
| **1. Pilots** (about 6 months) | Three pilots: `url_matcher` (small, pure logic), `media/parsers` (untrusted bytes, partly Rust), one `services` target (Mojo boundary) | All three shipped by default; measured cost per 1,000 lines; no unresolved performance regression |
| **2. Wave A** (year 1–2) | Parsers and leaf libraries | 1% retired |
| **3. Waves B and C** (year 2–4) | Network, storage, browser components; `net` split into small state machines | 6% retired; FFI cost within budget |
| **4. Waves D and E** (year 3–5) | Separate processes, then GPU/media | 10% retired |
| **5. Close-out** | Delete remaining flags and shims; final audit | Independent recount confirms 10% or more |

**Effort:** at an assumed 5,000–15,000 retired lines per engineer-year, the target needs roughly **80–235 engineer-years**. This rate is a guess until the pilots measure it.

**Steps for every component**

1. Record scope, owners, callers, tests, fuzzers and performance baseline.
2. Fill test gaps against the C++ version.
3. Choose: existing crate, Mojo service, or port behind `cxx`.
4. Write safe Rust with a narrow, coarse-grained interface.
5. Run both versions side by side on the same inputs.
6. Roll out behind a `base::Feature` flag, in stages.
7. Delete the C++ and the flag, then update the count.

## 6. Dependencies

**Order:** Phase 0 → shared bindings → A → B and C → D and E.

- **Shared bindings first:** strings, spans, time, `GURL`, callbacks, feature flags, metrics. Without these, every team writes its own shims.
- **`url` before `net`, cookies and `url_formatter`.** `crypto` before `fido` and `webcrypto`.
- **`sql` and `leveldb_proto` before** history, sync and other storage-backed components.
- **`net` before the network service.** Mojo Rust bindings must cover the needed features before Wave D.
- **Outside the code:** component owners, third-party review for new crates, security review, and Crubit's Android support ([crbug.com/576651451](https://crbug.com/576651451)).

**Where the code lives:** new crates go in `chromium-rs/crates/<component>`, and build wiring is kept as a patch series in `chromium-rs/patches/`. The submodule points at upstream, so changes inside it cannot be pushed there from this repo. Retiring C++ for real needs either **upstream acceptance** (preferred) or a **long-lived fork**, which carries a permanent merge cost. Decide this in Phase 0.

**Machines:** Chromium builds need large dedicated builders, `depot_tools` and `gclient sync`. The cloud session used for planning (4 cores, 15 GB RAM) is too small.

## 7. Validation

| Check | Pass condition |
|---|---|
| Existing tests | All unit, browser and web platform tests pass, with none disabled |
| Side-by-side comparison | Same output and errors on real-world and fuzz inputs; differences are fixed or approved |
| Fuzzing | Existing fuzzers ported; at least two weeks with no new crash before rollout |
| `unsafe` | Kept to FFI edges, each with a safety comment; anything else needs security review |
| Sanitizers and Clippy | ASan, MSan and TSan builds pass where supported; Clippy clean |
| Performance | Speedometer, page load and memory within 1%; hot-path microbenchmarks within 5% |
| Binary size | Per-component budget agreed up front; Android tracked separately |
| Platforms | Windows, macOS, Linux, Android, ChromeOS and iOS wherever the C++ shipped |
| Rollout | Staged with crash and performance monitoring; flag rollback until C++ is deleted |
| Progress count | Recomputed automatically from the manifest and pinned commit |

Numeric thresholds are proposed starting points, to be agreed with owners in Phase 0.

## 8. Main risks

| Risk | Response |
|---|---|
| Upstream declines the changes | Get owner agreement in Phase 0; stop or accept fork costs |
| Expected conversion is only 14% above target | Reassess after each wave; reserves include `extensions`, `components/viz`, `pdf` |
| FFI cost or `unsafe` growth | Convert whole subsystems; batch calls; prefer Mojo boundaries |
| Subtle behaviour changes | Side-by-side comparison before rollout |
| Upstream moves during a port | Small slices; scheduled pin updates; avoid high-churn code |
| 10% becomes the goal instead of safety | Report parser coverage and bug trends alongside it |

**Stop conditions:** pilots cost more than twice the assumed upper bound, performance cannot be recovered, or there is no route to deleting the C++.

## 9. Decisions needed

1. Upstream contributions or a fork?
2. Is the first-party baseline accepted? Including all third-party code would raise the target substantially.
3. Who owns and funds the programme?
