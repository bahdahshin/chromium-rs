// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of one slice of Chromium: `cc/base`,
//! `cc/scheduler`, `device/gamepad` and `device/vr`.
//!
//! - `cc/base/histograms.h` and `histograms.cc`: [`histograms`].
//! - `cc/base/index_rect.h` and `index_rect.cc`: [`index_rect`].
//! - `cc/base/reverse_spiral_iterator.h` and `.cc`: [`reverse_spiral_iterator`].
//! - `cc/base/rolling_time_delta_history.h` and `.cc`: [`rolling_time_delta_history`].
//! - `cc/base/rtree.h` (a template, no `.cc`): [`rtree`].
//! - `cc/scheduler/begin_frame_tracker.h` and `.cc`: [`begin_frame_tracker`].
//! - `cc/scheduler/scheduler_settings.h` and `.cc`: [`scheduler_settings`].
//! - `device/gamepad/public/cpp/gamepad_mojom_traits.h` and `.cc`:
//!   [`gamepad_mojom_traits`].
//! - `device/vr/create_anchor_request.h` and `.cc`: [`create_anchor_request`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `cc/base/rtree_perftest.cc` is a benchmark, not a unit test, and is not
//!   part of this slice.
//! - The trace events (`TRACE_EVENT...`) in `begin_frame_tracker.cc` are not
//!   written, since the crate has no tracing. The trace data is still built:
//!   `as_protozero_into` and `SchedulerSettings::as_value` fill a writer
//!   trait or a dictionary.
//! - The mojo wire format of `gamepad_mojom_traits`. The generated serializer
//!   and deserializer are not in the tree. Their side is the traits in
//!   [`gamepad_mojom_traits::mojom`], and the tests drive the `Read` logic
//!   through a fake that hands the values over without encoding them.
//! - `base::Location` is taken as its text, which is the only thing the C++
//!   uses.
//!
//! ## Tests not ported
//!
//! Every `TEST` of the four unit test files of the slice is ported. These
//! are the tests and their names in Rust:
//!
//! - `index_rect_unittest.cc`: `NumIndices`, `ClampTo`, `Contains`, `Equals`.
//! - `rolling_time_delta_history_unittest.cc`: `EmptyHistory`,
//!   `SizeOneHistory`, `LargeHistory`.
//! - `rtree_unittest.cc`: `ReserveNodesDoesntDcheck`, `NoOverlap`, `Overlap`,
//!   `SortedResults`, `GetBoundsEmpty`, `GetBoundsNonOverlapping`,
//!   `GetBoundsOverlapping`, `GetBoundsWithEmptyRect`, `Payload`,
//!   `InvalidBounds`, `InvalidBoundsSearch`, `InvalidBoundsGetAllBounds`,
//!   `BuildFromSpansMatchesFunctorBuild`,
//!   `BuildFromSpansMultiLeafInvalidBounds`, `LargeTreeDoesntCrash`. The
//!   `FUZZ_TEST` `BuildDoesNotCrash` is ported as
//!   `build_does_not_crash_on_arbitrary_rects`, with generated inputs that
//!   include the extreme values, since the fuzzer is not in the tree.
//! - `gamepad_mojom_traits_unittest.cc`: `GamepadCommon`,
//!   `GamepadPose_HasOrientation`, `GamepadPose_HasPosition`,
//!   `GamepadPose_Null`.
//!
//! ## Differences from the C++
//!
//! - The `LOG(WARNING)` of `SetClientNameForMetrics` is not written.
//! - The `DCHECK`s are `debug_assert!`s, and the `CHECK`s are `assert!`s.
//! - `IndexRect` arithmetic and the index arithmetic of
//!   `ReverseSpiralIterator` saturate where the C++ would overflow `int`.
//! - `RollingTimeDeltaHistory` compares percentiles with `==`. A NaN
//!   percentile is never found in the cache, so it is computed on each call,
//!   and its result is the smallest sample (or zero when there are none).
//! - `RTree` stores the nodes in one `Vec`, and the child pointers are
//!   indices into it. The tree built from the same input has the same shape.
//! - An inner entry of an `RTree` has no payload. Only leaf entries have one,
//!   so the payload is an `Option` there.
//! - `GamepadTraits::read` rejects a buttons or touch-events list that is
//!   longer than its array. The C++ copies it with a CHECK. Axes, buttons and
//!   touch events read from a `Gamepad` are cut to their cap.
//! - `CreateAnchorRequest` and the `BeginFrameTracker` take the clock that the
//!   C++ reads with `TimeTicks::Now()`.

pub mod begin_frame_tracker;
pub mod create_anchor_request;
pub mod gamepad_mojom_traits;
pub mod histograms;
pub mod index_rect;
pub mod reverse_spiral_iterator;
pub mod rolling_time_delta_history;
pub mod rtree;
pub mod scheduler_settings;
