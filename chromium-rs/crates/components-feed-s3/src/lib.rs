// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files:
//!
//! - `components/feed/core/v2/metrics_reporter.{h,cc}`: [`metrics_reporter`].
//!
//! The unit tests are in `metrics_reporter_tests.rs`, compiled only for
//! `cargo test`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The verbose log lines (`VVLOG`, `VLOG_IS_ON`) and the `operator<<` output
//!   that they print. Logging is left out, as the rest of the port does.
//!   [`metrics_reporter::load_latency_step_name`] is ported, but only the
//!   verbose log lines of the C++ use it.
//! - `MetricsReporter::tracked_visit_time_in_feed_`: the header declares it, but
//!   the `.cc` file never reads or writes it, so the port has no field for it.
//! - The `base::UmaHistogram*` functions and `base::RecordAction` calls are not
//!   the real UMA system. They record into the per-thread recorder of
//!   [`metrics_reporter::histograms`] and [`metrics_reporter::user_actions`].
//! - `base::TaskRunner::GetCurrentDefault()`: the caller gives the
//!   [`chromium_base::task::TaskQueue`] to [`metrics_reporter::MetricsReporter::new`].
//!
//! ## Tests not ported
//!
//! None. Every `TEST_F` in `metrics_reporter_unittest.cc` is ported in
//! `metrics_reporter_tests.rs`.
//!
//! ## Differences from the C++
//!
//! - `base::Time::LocalMidnight()` is a trait, [`metrics_reporter::LocalTimeZone`],
//!   because `chromium-base` has no time zone. [`metrics_reporter::UtcTimeZone`]
//!   gives the local midnight in UTC.
//! - `base::Time::Now()` and `base::TimeTicks::Now()` read the clock of the
//!   [`chromium_base::task::TaskQueue`] that the reporter is given.
//! - The `MetricsReporter::Delegate` pointer is a `Weak` to a `RefCell`. If the
//!   delegate is gone when the user settings are reported, the field trial is
//!   not registered, and the histogram is still recorded.
//! - The `base::WeakPtr<MetricsReporter>` of `SurfaceOpened` is a `Weak` to the
//!   map of surfaces that wait for content, and a `Weak` to the clock. The
//!   timer that reports a failed open after 15 seconds reads only those. The
//!   timer does nothing after the reporter is dropped, as in C++.
//! - `GoodVisitState` keeps its data in an `Rc<RefCell<...>>` that the reporter
//!   also uses, because the C++ reference to the reporter's data cannot be
//!   kept in Rust.
//! - `LoadStreamResultSummary`, `SurfaceWaiting` and `GoodVisitState` are plain
//!   structs. Their C++ copy and move operations are the Rust ones.
//! - The C++ `std::map<SurfaceId, ...>` is a `BTreeMap`. `FinalizeMetrics`
//!   reports the surfaces in the same key order.
//! - A `Metadata` value is passed by reference, and `std::unique_ptr` of
//!   `LoadLatencyTimes` is `Option<Box<LoadLatencyTimes>>`.
//! - `RecordEngagement` takes the absolute value of the scroll distance with
//!   `wrapping_abs`. For `i32::MIN` the value stays negative, so it does not
//!   count as a scroll or as an engagement.
//! - `ContentSliceViewed` computes `stream_slice_count - 1` with `wrapping_sub`.
//! - The histogram recorder keeps only the samples. The bucket bounds of the
//!   C++ calls are not recorded: the `kMaxSuggestionsTotal` bound of the exact
//!   linear histograms, which is [`metrics_reporter::MAX_SUGGESTIONS_TOTAL`],
//!   and the minimum, maximum and bucket count of the custom time and count
//!   histograms. The port does not clamp samples to those bounds.
//!
//! [`metrics_reporter`]: crate::metrics_reporter

pub mod metrics_reporter;

#[cfg(test)]
mod metrics_reporter_tests;
