// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of three files of Chromium's sync and update client code:
//!
//! - `components/update_client/op_space_check.h` and `op_space_check.cc`:
//!   [`op_space_check`]. Complete, with all 24 tests of
//!   `op_space_check_unittest.cc`.
//! - `components/sync/service/sync_session_durations_metrics_recorder.h` and
//!   `.cc`: [`sync_session_durations_metrics_recorder`]. Complete, with all 20
//!   tests of `sync_session_durations_metrics_recorder_unittest.cc`.
//! - `components/sync/engine/net/http_bridge.h` and `.cc`: [`http_bridge`].
//!   Complete, with all 10 tests of `http_bridge_unittest.cc`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `SyncSessionDurationsMetricsRecorder::OnSyncShutdown` is `NOTREACHED()` in
//!   C++. It is a panic here.
//! - `SyncSessionDurationsMetricsRecorder` does not observe the sync service or
//!   the identity manager by itself. The C++ `ScopedObservation` is replaced by
//!   the owner, which forwards the events to the `on_*` methods.
//! - `HttpPostProviderFactory`. [`http_bridge::HttpBridgeFactory::create`]
//!   returns the bridge itself, because the C++ factory interface returns an
//!   `Rc` that the Rust trait does not carry.
//! - The gzip codec and the variations header. [`http_bridge`] takes a
//!   `GzipCodec` and a `SharedURLLoaderFactory` as traits. No crate of this port
//!   provides the real ones yet.
//!
//! ## Tests not ported
//!
//! None. The tests of the recorder use fakes, which are in
//! `sync_session_durations_metrics_recorder/tests/fakes.rs`. They replace
//! `TestSyncService`, `signin::IdentityTestEnvironment` and the
//! `TestSyncUserSettings` defaults that the tests read.
//!
//! ## Differences from the C++
//!
//! - `base::ThreadPool::PostTaskAndReplyWithResult` in `SpaceCheckOperation`:
//!   the disk measurements run on the calling thread before
//!   [`op_space_check::space_check_operation`] returns. Its reply (the event and
//!   the callback) is posted to the given `TaskQueue`, as the C++ reply runs on
//!   the calling sequence. The returned closure is `base::DoNothing()`.
//! - The feature `UrlFetcherPartialDownloadResume` is declared again in
//!   [`op_space_check`], with the same name and default, because its own file
//!   (`url_fetcher_downloader.cc`) is not ported by any crate yet.
//! - `base::Time::Now()` in `CheckAndReclaimDiskSpace` is `SystemClock` from
//!   `components-zucchini-s2`.
//! - Features are read from a `FeatureList` passed in, not from the global list.
//!   `SyncSessionDurationsMetricsRecorder` copies its `FeatureList` at
//!   construction.
//! - `UmaHistogramLongTimes` samples go to a `chromium_base::metrics::Histograms`
//!   passed to the recorder. `UmaHistogramCustomTimes` goes to the
//!   `ProfileMetricsService`.
//! - `SyncSessionDurationsMetricsRecorder` takes `IdentityManagerForSessionDurations`,
//!   a trait with the seven identity manager calls it makes. `IdentityManager`
//!   of `components-signin-s6` implements it.
//! - `OnIdentityManagerShutdown`: the C++ `CHECK_EQ` between the identity
//!   manager of the event and the one of the recorder is not kept. The owner
//!   forwards only the events of the one identity manager that the recorder
//!   was given, so no other identity manager can arrive.
//! - [`http_bridge`]: `VLOG`, `DVLOG` and `LOG(WARNING)` write nothing. The
//!   start and end times of the request are not kept, because nothing reads
//!   them. The clock is not used.
//! - [`http_bridge`]: `CallMakeAsynchronousPost`, `MakeAsynchronousPost` and
//!   `CreateSharedURLLoader` are not virtual, so a test cannot override them.
//!   The test network is a fake [`http_bridge::SharedURLLoaderFactory`] that
//!   plays the shunt of the C++ test.
//! - [`http_bridge`]: header values are converted lossily to `String`, because
//!   `HttpPostProvider::get_response_header_value` returns a `String`.
//!   [`http_bridge::HttpBridge::get_response_header_value`] returns an empty
//!   string when there are no response headers.
//! - [`http_bridge`]: the C++ bridge posts each request to a new sequenced
//!   task runner from `base::ThreadPool`. The Rust bridge posts every request
//!   to the one [`chromium_base::task::RemotePoster`] that its factory was
//!   given. The five-minute timeout runs on a watchdog thread, and it posts the
//!   timeout to that poster. If the thread cannot start, no timeout runs.
//! - [`http_bridge`]: a request made without a pending factory fails with
//!   `ERR_FAILED`.

pub mod http_bridge;
pub mod op_space_check;
pub mod sync_session_durations_metrics_recorder;
