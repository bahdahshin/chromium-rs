// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of five C++ files of `components/signin/public/browser` and
//! `components/sync/service`:
//!
//! - `google_web_account_alignment_recorder.{h,cc}`: [`google_web_account_alignment_recorder`].
//! - `signin_status_metrics_provider_helpers.{h,cc}`: [`signin_status_metrics_provider_helpers`].
//! - `device_statistics_scheduler.{h,cc}`: [`device_statistics_scheduler`].
//! - `sync_feature_status_for_migrations_recorder.{h,cc}`: [`sync_feature_status_for_migrations_recorder`].
//! - `sync_stopped_reporter.{h,cc}`: [`sync_stopped_reporter`].
//!
//! Every function of these files has a row in PORTED.tsv.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The `IdentityManager` observer registration, `ScopedObservation` and the
//!   `PrefService` registration of the profile. The embedder calls the `on_*`
//!   methods of the recorder and of the scheduler, and calls
//!   `SyncFeatureStatusForMigrationsRecorder::on_state_changed` and
//!   `on_sync_shutdown` from its `SyncServiceObserver`.
//! - The real `google_util` and `gaia` URL checks. The recorder takes them as
//!   [`google_web_account_alignment_recorder::GoogleUrlChecks`], and the embedder
//!   implements them with those functions.
//! - The real `PersistentRepeatingTimer`, `AccountPreviewDataService`,
//!   `ProfileMetricsService` and `SigninPrefs`. The recorder takes them as the
//!   traits of its module: [`google_web_account_alignment_recorder::PersistentTimerFactory`],
//!   [`google_web_account_alignment_recorder::AccountPreviewSource`],
//!   [`google_web_account_alignment_recorder::ProfileMetrics`] and
//!   [`google_web_account_alignment_recorder::AlignmentPrefs`].
//! - The `base::WallClockTimer` and the task queue of the scheduler, which are
//!   [`device_statistics_scheduler::WallClockTimer`] and `TaskPoster`.
//! - The `SimpleURLLoader` of the sync stopped reporter, which is
//!   [`sync_stopped_reporter::SharedUrlLoaderFactory`] with the
//!   `download_headers_only` call only, and the one-shot timer, which is
//!   [`sync_stopped_reporter::OneShotTimerFactory`].
//!
//! ## Tests
//!
//! None of the C++ `TEST_F` and `TEST_P` tests of these five files is left out.
//! The fakes of each test module are documented in the module.
//!
//! The tests that are ported:
//!
//! - `google_web_account_alignment_recorder_unittest.cc`: all 25 `TEST_F` tests,
//!   with the same names in snake case. The fakes of the identity manager, the
//!   account preview service, the profile metrics, the prefs and the timers are
//!   in `google_web_account_alignment_recorder/tests.rs`. The account preview
//!   requests never time out in the fake, and the DST transitions of the
//!   persistent timer are not simulated. The test
//!   `does_not_trigger_network_fetch_when_cookie_jar_is_stale` does not assert
//!   the pending request count, because the recorder has no loader to count.
//! - `device_statistics_scheduler_unittest.cc`: all 7 `TEST_F` tests, as
//!   `does_not_start_tracker_if_feature_is_disabled`,
//!   `does_not_start_tracker_if_pref_is_recent`,
//!   `starts_tracker_if_pref_is_unset`, `starts_tracker_if_pref_is_old`,
//!   `waits_for_refresh_tokens_loaded`, `starts_tracker_periodically` and
//!   `does_not_loop_on_dst_fall_back_day`. The fixture is in
//!   `device_statistics_scheduler/tests.rs`, which also has a test of the month
//!   and year rollover of `next_local_midnight` that the C++ tests do not have.
//! - `signin_status_metrics_provider_helpers_unittest.cc`: `HistogramEmit`
//!   (20 cases, as `histogram_emit`) and
//!   `UpdateProfilesStatusBasedOnSignInAndSyncStatus`, as
//!   `update_profiles_status_tracks_each_profile`.
//! - `sync_stopped_reporter_unittest.cc`: `EventURL`, `EventURLWithSlash`,
//!   `FetcherConfiguration`, `HappyCase`, `ServerNotFound`, and `Timeout`, with the
//!   same names in snake case.
//! - `sync_feature_status_for_migrations_recorder_unittest.cc`: all 7 tests, as
//!   `all_enabled`, `no_sync_consent`, `initializing`, `types_disabled`,
//!   `sync_paused`, `startup_sequence` and `records_metrics_on_startup`. The fake
//!   sync service implements [`sync_feature_status_for_migrations_recorder::MigrationSyncStatus`],
//!   and the prefs are a `PrefService` over an in-memory user store.
//!
//! ## Differences from the C++
//!
//! - The `UmaHistogram*` calls record to [`chromium_base::metrics::Histograms`],
//!   which is passed in. The histogram names and samples are the C++ ones.
//! - `DeviceStatisticsScheduler` picks the platform `LocalBuild::Linux` for its
//!   tracker. The Windows, Apple, Android and iOS builds are not ported.
//! - `base::RandTimeDeltaUpTo(1 hour)` is drawn from `SecureRandom::fill` as an
//!   8-byte little-endian integer modulo the range. The modulo has a small bias.
//! - `base::Time::NextLocalMidnight()` uses `explode` and `from_exploded` in the
//!   zone of `SchedulerDeps::local_time_zone`, which is UTC unless the embedder
//!   sets it. The day rolls over into the next month and year by hand, since
//!   `from_exploded` rejects a day past the end of the month.
//! - `base::ThreadLocal`-like state: the startup delay override is thread local,
//!   so that tests on several threads do not share it.
//! - The `WeakPtr` of the recorder is a `Weak` reference, and the callbacks that
//!   the C++ `InvalidateWeakPtrs` cancels check a generation counter.
//! - `SyncStoppedReporter` returns the request as a [`sync_stopped_reporter::SyncStoppedRequest`]
//!   value. The C++ `network::ResourceRequest` and the traffic annotation are not
//!   represented.
//! - `SyncFeatureStatusForMigrationsRecorder::new` does not register the observer.
//!   The C++ `sync->AddObserver(this)` is done by the embedder.
//! - `register_profile_prefs` of the migrations recorder takes a `PrefRegistry`,
//!   which `PrefRegistrySimple` is a subclass of in C++.

pub mod device_statistics_scheduler;
pub mod google_web_account_alignment_recorder;
pub mod signin_status_metrics_provider_helpers;
pub mod sync_feature_status_for_migrations_recorder;
pub mod sync_stopped_reporter;
