# Rust ports

Standalone Rust ports of parts of Chromium, for the
[conversion plan](../CONVERSION_PLAN.md):

- Ten small components, listed below.
- The slices of the [swarm pilot](../PILOT.md), whose crates end in a number.
  Many are only partly ported, and most have had less checking than the first ten.
- Slices of the [swarm plan](../SWARM_PLAN.md) after the pilot. Their names end in
  `-s` and a number, and each has a `PORTED.tsv` that lists every C++ function and
  what it became. 24 of them have not been accepted; their `src/lib.rs` says why.
  The plan lists them for [batch 1](../SWARM_PLAN.md#stage-1-batch-1), the
  [shared headers](../SWARM_PLAN.md#shared-headers-for-batch-2),
  [batch 2](../SWARM_PLAN.md#stage-1-batch-2) and
  [stage 2](../SWARM_PLAN.md#stage-2-proof-run).
- Shared crates:

  | Crate | What it has |
  |---|---|
  | `chromium-base` | Small stand-ins for `base` types |
  | `chromium-proto` | Types for 454 protocol buffer files, [generated](../tools/idl/README.md) |
  | `chromium-mojom` | Types and interfaces for 740 Mojo files, [generated](../tools/idl/README.md). Calls work only within one thread |
  | `url-parse-s1` | The URL parser. It has not been accepted, because most tests of the URL code are not ported |
  | `third-party-api` | Traits for libraries such as Skia and ICU, which are not ported |

[INDEX.tsv](INDEX.tsv) says which crate has each C++ file, and whether the file is
ported, partly ported or planned.

**Progress towards the 10% target is still 0%.** The plan counts C++ only once it
has been deleted because Rust replaced it. These crates are not connected to
Chromium. The C++ files of the first ten total 12,254 lines, about 0.1% of the
baseline.

## The first ten components

| Crate | Ported from | C++ lines | Main gaps |
|---|---|---:|---|
| `h264-parser` | `media/parsers/h264_*` | 2,196 | Encrypted streams, colour space |
| `vp9-parser` | `media/parsers/vp9_*` | 2,093 | Encrypted streams, colour space |
| `webm-parser` | `media/formats/webm` (core, info, colour, projection) | 1,702 | Colour metadata assembly |
| `http-util` | `net/http/{http_util,http_byte_range,http_security_headers}` | 1,330 | Functions that need dates, URLs or MIME parsing |
| `vp8-parser` | `media/parsers/{vp8_*,ivf_parser,webp_parser}` | 1,219 | None known |
| `websocket-frames` | `net/websockets` (frames, extensions, deflate parameters) | 1,065 | Masking key generation |
| `mp2t-parser` | `media/formats/mp2t` (packets, PSI, PAT, PMT, CAT) | 878 | PES and elementary streams; little C++ test coverage to port |
| `query-parser` | `components/query_parser` | 630 | **Approximates ICU word breaking**, so it cannot replace the C++ yet |
| `parsed-cookie` | `net/cookies/parsed_cookie`, cookie dates | 600 | `Max-Age` parsing |
| `substring-set-matcher` | `base/substring_set_matcher` | 541 | Uses more memory per node |

Line counts cover the whole C++ files, including parts not ported; the cookie
date code is not included. Each crate's documentation lists every known
difference from the C++.

## What has been checked

This is about the first ten. For the pilot, see its [results](../PILOT.md).

- The Chromium unit tests that apply were ported with the same inputs and
  expected values. Those that were not are listed in each crate, or need
  something listed as a gap above.
- The H.264, VP8 and VP9 parsers read Chromium's own test videos with the
  expected unit and frame counts.
- Each crate is fed random and truncated input to check that it does not panic.
- Every crate was compared with Chromium's compiled C++ on 200,000 to 1,000,000
  generated inputs. Nine had no unexplained mismatches. `query-parser` matches on
  ASCII text but not on many other scripts. See [COMPARISON.md](COMPARISON.md).
- `unsafe` code is forbidden, and there are no outside dependencies.

## What has not

- There has been no coverage-guided fuzzing or performance measurement.
- Nothing has been built with GN or run in Chromium. That needs `cxx` bindings
  and a full Chromium build.

## Tests

```bash
cargo test --workspace
```

Test videos and images in `tests/data` come from Chromium's `media/test/data`.
The code and test data are covered by Chromium's [licence](LICENSE).
