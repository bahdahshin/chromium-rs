// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files from Chromium:
//!
//! - `components/segmentation_platform/internal/execution/`:
//!   `execution_request.{h,cc}`, `model_executor.h`, `model_manager.h`
//! - `components/segmentation_platform/internal/logging.{h,cc}`
//! - `components/segmentation_platform/internal/post_processor/post_processor.{h,cc}`
//! - `components/segmentation_platform/internal/scheduler/model_execution_scheduler.h`
//! - `components/segmentation_platform/internal/signals/histogram_signal_handler.{h,cc}`
//! - `components/segmentation_platform/internal/signals/user_action_signal_handler.{h,cc}`
//! - `components/segmentation_platform/public/prediction_options.{h,cc}`
//! - `components/segmentation_platform/public/result.{h,cc}`
//! - `components/signin/core/browser/account_preview_heuristic.{h,cc}`
//! - `components/signin/internal/identity_manager/account_info_fetcher.{h,cc}`
//! - `components/signin/public/browser/signin_internals_util.{h,cc}`
//!
//! The module of a file is its path under `components/segmentation_platform` or
//! `components/signin`, so `internal/post_processor/post_processor.h` is
//! `segmentation_platform::internal::post_processor`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `internal/scheduler/model_execution_scheduler_impl.{h,cc}` is not in this
//!   slice's manifest. It is ported in `scheduler/model_execution_scheduler_impl.rs`,
//!   because the C++ scheduler unit test tests it. Its database and signal config
//!   are traits (`SegmentInfoDatabase`, `SignalCollectionRequirement`) with only the
//!   methods the scheduler calls. The `mock_*.cc` files are not ported.
//! - The histogram calls of `internal/stats.cc` that the scheduler makes
//!   (`RecordModelExecutionStatus`, `RecordModelExecutionSaveResult`) are not
//!   ported. They only write metrics and do not change any result.
//! - `internal/post_processor/post_processing_test_utils.cc` is a test helper
//!   used by the C++ post processor tests. Its helper is copied into
//!   `post_processor/tests.rs`.
//! - `LOG(ERROR)` and other logging calls: chromium-base has no logging in this
//!   port, so the messages are dropped. The branches that log still return the
//!   same value.
//! - `base::HashMetricName` (MD5). The signal handlers take a
//!   `MetricNameHasher` trait instead. The tests use an FNV-1a hasher.
//! - `base::StatisticsRecorder` and the user-action recording of `base`. They are
//!   replaced by the `HistogramSampleRecorder` and `UserActionRecorder` traits.
//! - `base::Time::Now()`. The current time comes from `system_clock::now()`, which
//!   reads `std::time::SystemTime`.
//! - The `email` field of `AccountPreviewHeuristicContext` is kept only in C++
//!   debug builds (`DCHECK_IS_ON()`), so it is not in this port.
//!
//! ## Tests not ported
//!
//! - `account_preview_heuristic_unittest.cc` `ContextStoresEmail` is not ported.
//!   The C++ test is inside `#if DCHECK_IS_ON()`, and it checks the `email`
//!   field, which the C++ header also keeps only under `#if DCHECK_IS_ON()`.
//!
//! All other C++ `TEST` and `TEST_F` cases of the slice are ported in `#[cfg(test)]`
//! modules, with the same inputs and expected values. This includes the three
//! cases of `model_execution_scheduler_unittest.cc`, in
//! `scheduler/model_execution_scheduler_impl/tests.rs`.
//!
//! ## Differences from the C++
//!
//! - Feature parameters: C++ reads `switches::k*.Get()` from a global feature
//!   list. The Rust functions take the `FeatureList` as an explicit argument
//!   (`features: &FeatureList`), so the caller chooses the features.
//! - `ModelExecutionScheduler::Observer` is a separate trait
//!   (`ModelExecutionSchedulerObserver`), not a nested type.
//! - `ModelExecutionSchedulerImpl` holds its database, signal config, model
//!   manager, executor and clock as references. The C++ callback of a model
//!   execution (bound with a weak pointer) only queues its result in Rust, and
//!   `run_completed_executions` runs `on_model_execution_completed` for the queued
//!   results. A cancelled execution is not queued.
//! - `on_model_execution_completed` gets `None` only from a caller that passes no
//!   result. The C++ dereferences a null result. Rust deletes the stored result,
//!   as for a failed execution.
//! - The `SegmentInfoDatabase` callbacks run before the call returns, because the
//!   Rust trait is synchronous. Its `SegmentInfoList` holds copies, not pointers.
//! - `ExecutionRequest` borrows its `ModelProvider` (`Option<&dyn ModelProvider>`),
//!   so it has a lifetime. Callbacks are boxed `FnOnce`.
//! - `PredictionOptions::new` takes all three flags. C++ has the same
//!   constructor, but Rust has no default-argument syntax.
//! - Cases marked `NOTREACHED()` in C++ return an empty or invalid value in Rust.
//!   For example, `GetIndexOfTopLabel` returns -2 when no label fits, and
//!   `GetClassifierResults` returns an empty list for a non-classifier result.
//! - Indexing uses `.get(index)` or `zip`, not `.at()`, so an out-of-range index
//!   gives `None` or stops the loop, instead of throwing.
//! - The insertion sort in the post processor is stable. The order of NaN
//!   scores is not specified, as in the C++ sort.
//! - C++ `CHECK` becomes `assert!`, which panics in release builds too. The
//!   functions that can panic document it in `# Panics`.
//! - Static caches (`static const` feature params) are read on each call, so a
//!   test can use a different feature list without a process restart.
//! - Histogram and user-action observers are held through `Rc` with `Weak`
//!   callbacks, so no `RefCell` borrow is held while an observer is notified.
//! - `ModelManager::initialize` and the other model-manager methods are trait
//!   methods, not virtual methods of a base class.
//! - `TIMED_FIELDS_END` in `signin_internals_util` is a constant, not an enum
//!   sentinel.

pub(crate) mod system_clock;

pub mod segmentation_platform;
pub mod signin;
