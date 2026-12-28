// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/components`: process
//! snapshots, proximity auth messenger, device metrics (churn and active
//! status), PSM use cases, report pref utilities and supervised user service
//! provider.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/components/report/device_metrics/churn/active_status.{h,cc}`
//!   in `active_status`. The local state is the `LocalState` trait; its
//!   implementation for `PrefService` is in this module.
//! - `chromeos/ash/components/report/device_metrics/churn/cohort_impl.{h,cc}`
//!   in `cohort_impl`, with its tests in `cohort_impl/object_tests.rs`.
//! - `chromeos/ash/components/report/device_metrics/actives/one_day_impl.{h,cc}`
//!   in `one_day_impl`, with its tests in `one_day_impl/object_tests.rs`.
//! - `chromeos/ash/components/proximity_auth/messenger_impl.{h,cc}` in
//!   `messenger_impl`, with its tests in `messenger_impl/object_tests.rs`.
//! - `chromeos/ash/components/report/utils/pref_utils.{h,cc}` in `pref_utils`,
//!   with its tests in `pref_utils/tests.rs`.
//! - `chromeos/ash/components/report/device_metrics/use_case/stub_psm_client_manager.{h,cc}`
//!   in `stub_psm_client_manager`.
//! - `chromeos/ash/components/process_snapshot/process_snapshot_server.{h,cc}`
//!   in `process_snapshot_server`, with its tests.
//! - `chromeos/ash/components/supervised_user/supervised_user_service_provider.{h,cc}`
//!   in `supervised_user_service_provider`.
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/proximity_auth/messenger_impl.h`:
//!   `MessengerImpl::OnMessageEncoded` is declared but has no definition in the
//!   `.cc` file, so it has no port.
//!
//! ## Tests not ported
//!
//! - None. Every unit test of the files listed above is ported.
//!
//! ## Differences from the C++
//!
//! - `ActiveStatus` takes the machine statistics and histograms as parameters.
//!   In C++, `GetFirstActiveWeek()` reads the statistics provider singleton.
//! - `LOG(ERROR)` messages are not written.
//! - `ActiveStatus::IsDeviceActiveInMonth` returns `false` for an index outside
//!   [0, 17] instead of throwing from `std::bitset::test`.
//! - The process snapshot is taken on the calling thread, and the timer is driven
//!   by the caller, since no crate provides a sequenced runner or a repeating
//!   timer. The traits `ProcessSnapshotSource` and `RepeatingTimer` stand for them.
//!   The singleton `ProcessSnapshotServer::Get` is `get_process_snapshot_server`:
//!   one server per thread, which reads `/proc` and uses `ManualTimer`. A
//!   `ProcessEntry` name is the `comm` field of `/proc/<pid>/stat`.
//! - The PSM client library is the `PsmClientLibrary` trait, and client creation
//!   is the `RlweClientFactory` trait. The C++ code calls the library directly.
//! - The `SupervisedUserService` class is not in this tree, so the provider has an
//!   associated type for it. The process-wide singleton is per thread: `register`,
//!   `unregister` and `get`. Where C++ CHECKs, a failure is an error result or
//!   `None`. The owner can also keep a `SupervisedUserServiceProviderSlot`.
//! - `pref_utils` uses its own stand-in types for the `private_computing` protos,
//!   and `UtcTimeParser` for `base::Time::FromUTCString`. A last ping date is read
//!   up to its first NUL byte, as `c_str()` gives it. Where C++ calls
//!   `GetPreviousMonth(ts).value()` and no previous month exists, the C++ CHECK
//!   stops the process, and here nothing is written.

pub mod active_status;
pub mod cohort_impl;
pub mod messenger_impl;
pub mod one_day_impl;
pub mod pref_utils;
pub mod process_snapshot_server;
pub mod stub_psm_client_manager;
pub mod supervised_user_service_provider;

#[cfg(test)]
pub(crate) mod object_test_support;
