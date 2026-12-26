// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files from Chromium:
//!
//! - `components/segmentation_platform/internal/database/client_result_prefs.{h,cc}`
//! - `components/segmentation_platform/internal/execution/processing/feature_aggregator.h`
//! - `components/segmentation_platform/internal/execution/processing/processing_utils.{h,cc}`
//! - `components/segmentation_platform/internal/migration/`: `adaptive_toolbar_migration`,
//!   `binary_classifier_migration`, `result_migration_utils`, `prefs_migrator`
//! - `components/segmentation_platform/internal/selection/segment_selector.h`
//! - `components/segmentation_platform/internal/signals/ukm_config.{h,cc}`
//! - `components/segmentation_platform/internal/signals/url_signal_handler.{h,cc}`
//! - `components/history/core/browser/page_usage_data.{h,cc}`
//! - `components/history/core/browser/segment_scorer.{h,cc}`
//! - `components/url_formatter/spoof_checks/skeleton_generator.{h,cc}`
//! - `components/variations/active_field_trials.{h,cc}`
//!
//! The module of a file is its path under `components/`, so
//! `components/history/core/browser/segment_scorer.h` is
//! `history::core::browser::segment_scorer`, and the segmentation platform
//! files are under `segmentation_platform`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `SegmentSelector` is only the trait. `SegmentSelectorImpl`
//!   (`segment_selector_impl.cc`) is not in this slice, so there is no
//!   implementation of the trait here.
//! - `ExecutionService` (`scheduler/execution_service.h`) is not in this slice.
//!   `SegmentSelector::on_platform_initialized` takes a `&dyn ExecutionService`
//!   of an empty placeholder trait.
//! - `ScopedObservationTraits` of `url_signal_handler.h`: the history delegates
//!   are added and removed with `add_history_delegate` and
//!   `remove_history_delegate`, so no `base::ScopedObservation` is needed.
//! - Time zones. `base::Time::LocalMidnight` is not in chromium-base, so the
//!   local midnight comes from the `LocalTimeZone` trait. The port has
//!   `UtcTimeZone`. The test module of `segment_scorer` has a Los Angeles time
//!   zone with the US daylight saving rules of the years since 2007, which
//!   only the test uses.
//! - `base::system_clock` (`segmentation_platform/internal/scheduler`) is
//!   `pub(crate)` in its crate. `now()` in `result_migration_utils` uses
//!   `std::time::SystemTime`.
//! - ICU: the transliterators, `UnicodeSet` and the spoof checker of
//!   `skeleton_generator.cc` are traits (`Transliterator`, `UnicodeSet`,
//!   `SpoofChecker`, `SkeletonIcu`). The ICU implementations are not ported.
//! - `SetVariationsSeedVersionCrashKey` (`variations_crash_keys.h`) is not
//!   ported, since there is no crash-key support.
//! - `base::FieldTrialList` and `base::FieldTrial` are not in chromium-base.
//!   `FieldTrialList`, `FieldTrialLaunchState` and
//!   `SyntheticTrialsActiveGroupIdProvider` are traits, and `OverrideType` and
//!   `ActiveGroup` are local types.
//! - `PopulateLaunchOptionsWithVariationsInfo` takes a `CommandLine`, not a
//!   `base::LaunchOptions` and its shared memory switch.
//! - `LOG`, `DVLOG` and `DCHECK_CALLED_ON_VALID_SEQUENCE`: logging is not
//!   ported, and the sequence checks are not needed for `Rc`/`RefCell` types.
//! - The mock files of the C++ tests are not ported. The tests use small fakes
//!   (`test_support`) instead.
//!
//! ## Tests not ported
//!
//! - `segment_selector_unittest.cc`: all 9 `SegmentSelectorTest` tests
//!   (`FindBestSegmentFlowWithTwoSegments`, `NewSegmentResultOverridesThePreviousBest`,
//!   `UnknownSegmentTtlExpiryForBooleanModel`, `DoesNotMeetSignalCollectionRequirement`,
//!   `GetSelectedSegmentReturnsResultFromPreviousSession`,
//!   `GetSelectedSegmentUpdatedWhenUnused`, `UpdateSelectedSegment`,
//!   `UpdateSelectedSegmentWithoutMapping`, `SubsegmentRecording`). They test
//!   `SegmentSelectorImpl` (`segment_selector_impl.cc`), which is in no slice,
//!   so this crate has no implementation to run them against.
//!
//! ## Differences from the C++
//!
//! - `LocalTimeZone` (`segment_scorer`) replaces the local-midnight call of
//!   `base::Time`. The score is the same when the local time zone is UTC.
//! - `PageUsageData` titles are `Vec<u16>`, since they are UTF-16 in C++.
//! - Functions that C++ marks `NOTREACHED()` return `Option` (for example
//!   `create_client_result_from_old_result`) or `false`/`None`.
//! - The seed version of the variations is a process-wide `Mutex<String>`.
//! - The synthetic trial tests (`HasSyntheticTrial` and `IsInSyntheticTrialGroup`
//!   in `active_field_trials`) give the IDs of the synthetic trials to a fake
//!   `SyntheticTrialsActiveGroupIdProvider`, since the C++ provider is not in
//!   any crate. The functions under test are the ported ones.
//! - `UrlSignalHandler` shares its UKM database with `Rc<RefCell<dyn UkmDatabase>>`,
//!   and its continuations hold a `Weak` to the state. When the handler was
//!   dropped, the database update of a pending check does not run, as with a
//!   `WeakPtr` in C++. A search that finds the URL still calls the caller's
//!   callback, which then does nothing.
//! - The `delegates_checked` set of `ContinueCheckingHistory` is a `Vec` of
//!   `Rc`s, compared by pointer. The result does not depend on its order.
//! - `SegmentScorer::compute` takes the recency window as `Option<usize>`
//!   and panics if the time and count slices differ in length, as the C++
//!   `DCHECK` does.
//! - The `SegmentScorerTest` tests pass their time zone to the scorer: the
//!   four ranking tests use `UtcTimeZone`, and `DstFallBack25HourDay` uses the
//!   test-only Los Angeles time zone. C++ sets the time zone of the process
//!   with `ScopedRestoreDefaultTimezone` and `ScopedLibcTimezoneOverride`.

pub mod history;
pub mod segmentation_platform;
pub mod url_formatter;
pub mod variations;

#[cfg(test)]
mod test_support;
