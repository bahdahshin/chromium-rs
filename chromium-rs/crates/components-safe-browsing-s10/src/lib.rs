// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of slice `components-safe-browsing-s10`:
//!
//! - `components/safe_browsing/core/browser/ping_manager/ping_manager.{h,cc}`
//! - `chromeos/ash/components/sync/sync_service_provider.{h,cc}`
//! - `chromeos/ash/components/sync_wifi/wifi_configuration_sync_service_provider.{h,cc}`
//! - `chromeos/ash/components/system/scheduler_configuration_manager_base.{h,cc}`
//! - `chromeos/ash/components/telemetry_extension/diagnostics/mojo_utils.{h,cc}`
//! - `chromeos/ash/components/tether/disconnect_tethering_operation.{h,cc}`
//! - `chromeos/ash/components/tether/gms_core_notifications_state_tracker.{h,cc}`
//! - `chromeos/ash/components/throttle/throttle_observer.{h,cc}`
//! - `chromeos/ash/components/throttle/throttle_service.{h,cc}`
//! - `chromeos/ash/components/timezone/timezone_provider.{h,cc}`
//! - `chromeos/ash/components/trusted_vault/trusted_vault_service_provider.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `DisconnectTetheringOperation::Factory` (`Create`, `CreateInstance` and
//!   `SetFactoryForTesting`): a process-wide factory override of a generic
//!   class. It is not ported.
//! - `SchedulerConfigurationManagerBase::Create`: it returns the derived
//!   `SchedulerConfigurationManager`, which is defined in
//!   `chromeos/ash/components/scheduler_config/scheduler_configuration_manager.cc`
//!   and belongs to another slice.
//!
//! ## Tests not ported
//!
//! None. All 47 tests of the four unit test files are ported: 33 of
//! `ping_manager_unittest.cc`, 5 of `throttle_observer_unittest.cc`, 6 of
//! `throttle_service_unittest.cc` and 3 of `disconnect_tethering_operation_unittest.cc`
//! (`TestSuccess`, `TestFailure` and `DisconnectRequestSentOnceAuthenticated`,
//! in the `tests` module of `disconnect_tethering_operation.rs`). Their fake
//! connection factory is in that module, since the fakes of `chromeos-ash-s11`
//! are private. The fake timer factory of the C++ fixture is not needed: the
//! timers run on the task queue, which these tests never run, so no timer fires.
//!
//! The 33 `TEST_F` tests of `ping_manager_unittest.cc` (`PingManagerTest`) are
//! ported in the `tests` module of `ping_manager.rs`, with the same inputs and
//! expected values. The C++ `network::TestURLLoaderFactory` is a fake network
//! there (`FakeNetwork`), which keeps each request until the test answers it.
//! The token fetcher, the HaTS delegate and the field trials are fakes too. The
//! tests configure no API key, so the expected URLs have no `key` parameter.
//!
//! The tests of `throttle_observer_unittest.cc` (5 tests) and of
//! `throttle_service_unittest.cc` (6 tests) are ported, with the same inputs and
//! expected values.
//!
//! ## Differences from the C++
//!
//! - Process-wide singletons: the `*ServiceProvider` classes keep their instance in
//!   a [`provider_singleton::ProviderSingleton`] that the owner holds, since Rust
//!   has no process-wide static for a generic trait object. Constructor and
//!   destructor are `register` and dropping the `Registration`.
//! - Associated types: the `Find` methods return `Self::Service`, so the crate
//!   does not depend on the service crates. The services are in other crates.
//! - [`ping_manager::PingManager`] is created with `PingManager::create` and
//!   returned as an `Rc`, with the parameters in
//!   [`ping_manager::PingManagerParams`]. Two parameters that the C++ reads from
//!   global state are passed in: the API key cache, and the field trial lookup.
//!   The C++ clock is the `TaskQueue`, which is also the UI task runner.
//! - The C++ `SequenceBound<Persister>` runs the file operations on a thread
//!   pool. Here they run on the calling thread, synchronously. The persisted
//!   reports are read by the delayed task, then passed on in the same order.
//! - The token fetcher is optional. If the user should fetch a token but no
//!   fetcher is set, the report is sent without a token. The C++ calls a null
//!   pointer there.
//! - Histograms are recorded into a [`chromium_base::metrics::Histograms`] that
//!   the manager owns (`PingManager::histograms`), not the global UMA. The
//!   histogram bucket limits (`ReportType_MAX + 1`, from `csd.proto`) are not
//!   passed on. Histograms with the time unit (`UMA_HISTOGRAM_TIMES`) record
//!   milliseconds.
//! - `GetReportTypeSuffix` returns `"Unknown"` for the deprecated report types
//!   and for numbers that are not in the enum. The C++ reaches `NOTREACHED()`
//!   or ends without a return there.
//! - The elapsed time of the warning survey saturates instead of overflowing.
//! - `UmaHistogramCounts1M` and the other count histograms are plain `record`
//!   calls with the sample as an `i64`.
//! - The `mojo_utils` read gives the bytes of the file as a `Vec<u8>`, read
//!   from offset zero. A handle that is not a file descriptor gives an empty
//!   result, where the C++ takes the descriptor unchecked.
//! - `DisconnectTetheringOperation` owns a `MessageTransferOperation`, and its
//!   overrides are `MessageTransferHooks`. The default clock is
//!   `chromeos_ash_s11::default_clock::DefaultClock` (`base::DefaultClock`).
//! - `ThrottleService` takes its target and clock as parameters: the target
//!   replaces the virtual `ThrottleInstance` and `RecordCpuRestrictionDisabledUMA`,
//!   and the clock replaces `TimeTicks::Now()`. The browser context is held as a
//!   weak reference, since the C++ pointer is not owned.
//! - The UMA of a change of the effective throttle observer uses the name that
//!   the observer had when it became effective, so it is recorded even after
//!   the observer is dropped.
//! - Thread checkers are not ported. The types use `Rc` and are used on one
//!   thread.

pub mod disconnect_tethering_operation;
pub mod gms_core_notifications_state_tracker;
pub mod mojo_utils;
pub mod ping_manager;
pub mod provider_singleton;
pub mod scheduler_configuration_manager_base;
pub mod sync_service_provider;
pub mod throttle_observer;
pub mod throttle_service;
pub mod timezone_provider;
pub mod trusted_vault_service_provider;
pub mod wifi_configuration_sync_service_provider;
