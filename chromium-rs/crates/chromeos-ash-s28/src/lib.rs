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
//!
//! ## Not ported
//!
//! - `chromeos/ash/components/process_snapshot/process_snapshot_server.{h,cc}`
//! - `chromeos/ash/components/proximity_auth/messenger_impl.{h,cc}`
//! - `chromeos/ash/components/report/device_metrics/actives/one_day_impl.{h,cc}`
//! - `chromeos/ash/components/report/device_metrics/churn/cohort_impl.{h,cc}`
//! - `chromeos/ash/components/report/device_metrics/use_case/stub_psm_client_manager.{h,cc}`
//! - `chromeos/ash/components/report/utils/pref_utils.{h,cc}`
//! - `chromeos/ash/components/supervised_user/supervised_user_service_provider.{h,cc}`
//!
//! ## Tests not ported
//!
//! - All unit tests of the files listed above (`process_snapshot_server_unittest.cc`,
//!   `messenger_impl_unittest.cc`, `one_day_impl_unittest.cc`,
//!   `cohort_impl_unittest.cc`, `pref_utils_unittest.cc`).
//!
//! ## Differences from the C++
//!
//! - `ActiveStatus` takes the machine statistics and histograms as parameters.
//!   In C++, `GetFirstActiveWeek()` reads the statistics provider singleton.
//! - `LOG(ERROR)` messages are not written.
//! - `ActiveStatus::IsDeviceActiveInMonth` returns `false` for an index outside
//!   [0, 17] instead of throwing from `std::bitset::test`.

pub mod active_status;
