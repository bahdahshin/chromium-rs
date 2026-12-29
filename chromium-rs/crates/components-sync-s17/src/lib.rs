// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync/engine/net`, with the
//! sync scheduler, the engine components factory, the protocol events and the
//! history sync metrics recorder.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/feed/core/v2/operation_token.h` and `.cc`: [`operation_token`].
//! - `components/feed/core/v2/request_throttler.h` and `.cc`:
//!   [`request_throttler`]. The local midnight comes from a
//!   [`request_throttler::LocalTimeZone`], since the crate has no time zone
//!   database.
//! - `components/sync/engine/events/commit_response_event.h` and `.cc`:
//!   [`commit_response_event`].
//! - `components/sync/engine/events/configure_get_updates_request_event.h` and
//!   `.cc`: [`configure_get_updates_request_event`].
//! - `components/sync/engine/events/poll_get_updates_request_event.h` and `.cc`:
//!   [`poll_get_updates_request_event`].
//! - `components/sync/service/history_sync_session_durations_metrics_recorder.h`
//!   and `.cc`: [`history_sync_session_durations_metrics_recorder`]. The
//!   observation of the sync service is done by the owner.
//! - `components/sync/engine/sync_scheduler_impl.h` and `.cc`:
//!   [`sync_scheduler_impl`]. The syncer and the sync cycle context are behind
//!   [`sync_scheduler_impl::SchedulerEnvironment`].
//! - `components/sync/engine/net/sync_server_connection_manager.h` and `.cc`:
//!   [`sync_server_connection_manager`].
//! - `components/sync/engine/engine_components_factory_impl.h` and `.cc`:
//!   [`engine_components_factory_impl`]. The syncer and the cycle context are
//!   behind the [`engine_components_factory_impl::SyncCycleContextFactory`]
//!   trait.
//!
//! ## Not ported
//!
//! - `components/sync/engine/sync_scheduler_impl_unittest.cc`: 54 of its 55
//!   tests are ported in `sync_scheduler_impl::tests`. The test that is not
//!   ported is listed below.
//!
//! ## Tests not ported
//!
//! - `components/sync/engine/sync_scheduler_impl_unittest.cc`:
//!   `PartialFailureWillExponentialBackoff`. The test sets the blocking mode of
//!   a data type to `kExponentialBackoffRetrying` while the type is still
//!   backed off. The mode is private to `DataTypeTracker` in
//!   `components-sync-s4`. Its public `NudgeTracker` API changes the mode only
//!   after the backoff has expired, so this state cannot be reached through
//!   it. The length of the backoff is read with `get_type_last_backoff_interval`.
//!
//! The tests of `operation_token_unittest.cc` (5), `request_throttler_unittest.cc`
//! (2), `sync_server_connection_manager_unittest.cc` (10, in
//! [`sync_server_connection_manager`]) and
//! `history_sync_session_durations_metrics_recorder_unittest.cc` (7, in
//! [`history_sync_session_durations_metrics_recorder`]) are ported.
//!
//! ## Differences from the C++
//!
//! - `base::Time::LocalMidnight()` is the [`request_throttler::LocalTimeZone`]
//!   trait. [`request_throttler::UtcTimeZone`] is the time zone that tests use.
//! - The scheduler's timers run on [`chromium_base::task::TaskQueue`], which is
//!   also the clock. Posted callbacks from before `stop()` do nothing, as the
//!   C++ `InvalidateWeakPtrs()` makes them.
//! - The scheduler's delays come from a [`sync_scheduler_impl::DelayProvider`];
//!   `BackoffDelayProvider` implements it. `new` keeps the concrete type.
//! - [`sync_server_connection_manager`]: the post provider factory returns an
//!   [`sync_server_connection_manager::AbortHandle`] (`Send + Sync`) beside the
//!   provider, because the C++ `HttpPostProviderFactory::Create` returns an
//!   `Rc` that the cancelation observer cannot hold. The connection manager
//!   derefs to the base `ServerConnectionManager` but has no `DerefMut`, so the
//!   cached access token is only changed through this type.
//! - [`engine_components_factory_impl`]: `strip_trailing_slash` returns an empty
//!   input unchanged.
//! - [`history_sync_session_durations_metrics_recorder`] is generic over a
//!   [`history_sync_session_durations_metrics_recorder::HistorySyncState`] trait
//!   that has the three calls the C++ makes on the sync service. The default
//!   type parameter is `dyn SyncService`, so existing users compile unchanged.
//! - The scheduler tests replace the gmock syncer with a fake engine that runs
//!   scripted steps, and the gmock delay provider with a delay handle that
//!   uses `BackoffDelayProvider` until a test mocks it. The run loop moves the
//!   task queue's clock, as the C++ `TaskEnvironment` with mock time does.
//! - Logging (`SDVLOG`, `DVLOG`) is left out.

pub mod commit_response_event;
pub mod configure_get_updates_request_event;
pub mod engine_components_factory_impl;
pub mod history_sync_session_durations_metrics_recorder;
pub mod operation_token;
pub mod poll_get_updates_request_event;
pub mod request_throttler;
pub mod sync_scheduler_impl;
pub mod sync_server_connection_manager;

pub(crate) mod protocol_debug;
