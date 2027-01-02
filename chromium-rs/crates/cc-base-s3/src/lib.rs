// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of one slice of Chromium: `cc/base`, `cc/benchmarks`,
//! `cc/mojom`, `cc/trees`, `chrome/browser/ui/webui/top_chrome`,
//! `chrome/enterprise_companion/mojom`, `chrome/common` and
//! `chrome/common/safe_browsing`.
//!
//! ## Ported
//!
//! - `cc/base/spiral_iterator.h` and `.cc`: [`spiral_iterator`]. The C++ test
//!   file `spiral_iterator_unittest.cc` drives `TilingData`'s spiral
//!   iterators, so its tests are in `spiral_iterator/tests.rs`.
//! - `cc/base/tiling_data.h` and `.cc`: [`tiling_data`], with all of its
//!   iterators. Its unit tests are in `tiling_data/tests.rs`.
//! - `cc/base/delayed_unique_notifier.h` and `.cc`: [`delayed_unique_notifier`].
//!   It posts to a [`task_runner::TaskRunner`] and reads the time from a
//!   `chromium_base` clock. Its 5 tests are in `delayed_unique_notifier/tests.rs`.
//! - `cc/trees/sticky_position_constraint.h` and `.cc`:
//!   [`sticky_position_constraint`]. Its 12 tests are in
//!   `sticky_position_constraint/tests.rs`.
//! - `chrome/browser/ui/webui/top_chrome/webui_contents_prerenderer.h` and
//!   `.cc`: [`webui_contents_prerenderer`]. Its 23 tests are in
//!   `webui_contents_prerenderer/tests.rs`.
//! - `chrome/common/safe_browsing/binary_feature_extractor.h` and `.cc`:
//!   [`binary_feature_extractor`]. Its 7 tests that run on Linux are in
//!   `binary_feature_extractor/tests.rs`.
//! - `cc/mojom/overscroll_behavior_mojom_traits.h`:
//!   [`overscroll_behavior_mojom_traits`].
//! - `chrome/enterprise_companion/mojom/policy_fetch_reason_traits.h` and
//!   `.cc`: [`policy_fetch_reason_traits`].
//! - `chrome/common/pref_names_util.h` and `.cc`: [`pref_names_util`].
//! - `chrome/common/search/instant_types.h` and `.cc`: [`instant_types`].
//!
//! ## Not ported
//!
//! - `cc/benchmarks/benchmark_instrumentation.cc`,
//!   `IssueImplThreadRenderingStatsEvent`: it only emits a trace event, so it
//!   is left out, as the porting rules allow. The constants and the
//!   `ScopedBeginFrameTask` of the header are ported in
//!   [`benchmark_instrumentation`], and the trace events are not written.
//!
//! ## Tests not ported
//!
//! - `chrome/common/safe_browsing/binary_feature_extractor_unittest.cc`:
//!   `ShareDeleteAllowsRenameOfOpenFile` is compiled only on Windows
//!   (`#if BUILDFLAG(IS_WIN)`), so it is not ported here. The other 7 tests
//!   are ported.
//!
//! The tests of the other ported files are all ported: every `TEST` and
//! `TEST_P` of `tiling_data_unittest.cc` (30 tests, each run with the four
//! offsets of `TilingDataTest`) and of `spiral_iterator_unittest.cc` (5 tests).
//! `pref_names_util_unittest.cc` has one test, which is ported as `basic`.
//! `instant_types` has no unit test in the tree.
//!
//! ## Differences from the C++
//!
//! - `TilingData` is `Copy`. The C++ `const TilingData&` arguments are values.
//!   The C++ `const gfx::Rect&` arguments of the iterators and of
//!   `TileAroundIndexRect` and `ExpandRectToTileBounds` are also values.
//! - The iterators are named `TileIterator` (`TilingData::Iterator`),
//!   `DifferenceIterator`, `SpiralDifferenceIterator` and
//!   `ReverseSpiralDifferenceIterator`. The C++ `operator++` is `advance`, and
//!   `operator bool` is `is_valid`. An iterator that is done has both indices
//!   equal to -1.
//! - `TilingData::TileSizeX` and `TileSizeY` end with `NOTREACHED()`, which
//!   is a `panic!` here. The index checks are `debug_assert!`s, as the
//!   `DCHECK`s of the C++ are.
//! - The default constructor of `SpiralIterator` and of the reverse spiral
//!   iterator leaves their direction and step counts uninitialized in C++.
//!   Here they are set to the values that an empty rect gives.
//! - `pref_names_util::ParseFontNamePrefPath` takes the path and returns its
//!   parts as bytes (`&[u8]` and `Vec<u8>`), because the C++ `std::string`
//!   may hold any bytes.
//! - `NtpTheme::theme_id` is a `String`, and `InstantMostVisitedItem::title`
//!   is a `Vec<u16>`, since a `std::u16string` may hold unpaired surrogates.
//! - `NtpTheme` has a default constructor with the default member values, and
//!   the other `= default` special members are derives.
//! - The C++ `base::SequencedTaskRunner` and the `base::TimeTicks::Now()`
//!   virtual are the [`task_runner::TaskRunner`] trait and a
//!   `chromium_base` clock, because `chromium_base::task::TaskQueue` cannot
//!   advance its clock in a test. Its `FakeTaskRunner` is the test runner.
//! - The C++ `content::WebContents` is the `PrerenderContents` trait of
//!   `webui_contents_prerenderer`. The `memory_coordinator` of the C++ has no
//!   crate, so [`memory_coordinator`] defines its consumer and registry
//!   traits, and the limits and traits that the prerenderer uses.
//! - `BinaryFeatureExtractor` takes the platform-specific functions as the
//!   [`binary_feature_extractor::ImageFeatureSource`] trait. Its default
//!   methods are the posix definitions. The C++ `base::File` and
//!   `base::MemoryMappedFile` calls are `std::fs` calls, and the temporary
//!   file is opened with mode 0600, and unlinked at once on POSIX.
//! - The `crypto::hash` of `ExtractDigest` is `crypto_s1`'s `Hasher`. The
//!   tests use the reference primitives of `crypto-s1`, through a
//!   `dev-dependency` with its `reference` feature.
//! - The overscroll mojom types are defined in [`overscroll_behavior_mojom_traits`]
//!   with the names and values of `overscroll_behavior.mojom`, since no crate
//!   holds their generated code. The mojo serialization is not ported.
//! - `policy_fetch_reason_traits::to_mojom` returns `None` for a reason the
//!   mojom does not have, where the C++ `ToMojom` hits `NOTREACHED()`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!

pub mod benchmark_instrumentation;
pub mod binary_feature_extractor;
pub mod delayed_unique_notifier;
pub mod instant_types;
pub mod memory_coordinator;
pub mod overscroll_behavior_mojom_traits;
pub mod policy_fetch_reason_traits;
pub mod pref_names_util;
pub mod spiral_iterator;
pub mod sticky_position_constraint;
pub mod task_runner;
pub mod tiling_data;
pub mod webui_contents_prerenderer;
