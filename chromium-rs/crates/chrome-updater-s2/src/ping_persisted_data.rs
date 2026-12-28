// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/updater/ping_persisted_data.h and .cc.
//!
//! `PingPersistedData` is a `PersistedData` with few dependencies. Most of its
//! methods are `NOTREACHED` in C++: the C++ process ends if one of them is
//! called. The Rust methods panic in the same case. Only the methods that
//! return an empty value (cohorts, install id, install date) return that value.
//!
//! Differences from the C++:
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported. The Rust version does
//!   not check the sequence or the thread that calls it.
//! - The callback of `SetDateLastData` and `GetActiveBits` is dropped without
//!   being run, because the C++ method is `NOTREACHED`, and so is the Rust one.

use chromium_base::time::Time;
use components_leveldb_proto_s1::persisted_data::PersistedData;
use components_update_client_s1::activity_data_service::ActiveIdsCallback;
use components_update_client_s1::update_client_errors::CategorizedError;
use components_update_client_s1::version::Version;

/// `NOTREACHED()`: ends the process, as in the C++.
#[cold]
#[track_caller]
fn not_reached(method: &str) -> ! {
    panic!("NOTREACHED: PingPersistedData::{method}")
}

/// `updater::PingPersistedData`.
#[derive(Debug, Default)]
struct PingPersistedData;

impl PersistedData for PingPersistedData {
    fn get_product_version(&self, _id: &str) -> Version {
        not_reached("GetProductVersion")
    }

    fn set_product_version(&mut self, _id: &str, _pv: &Version) {
        not_reached("SetProductVersion")
    }

    fn get_max_previous_product_version(&self, _id: &str) -> Version {
        not_reached("GetMaxPreviousProductVersion")
    }

    fn set_max_previous_product_version(&mut self, _id: &str, _max_version: &Version) {
        not_reached("SetMaxPreviousProductVersion")
    }

    fn get_fingerprint(&self, _id: &str) -> String {
        not_reached("GetFingerprint")
    }

    fn set_fingerprint(&mut self, _id: &str, _fingerprint: &str) {
        not_reached("SetFingerprint")
    }

    fn get_date_last_active(&self, _id: &str) -> i32 {
        not_reached("GetDateLastActive")
    }

    fn get_days_since_last_active(&self, _id: &str) -> i32 {
        not_reached("GetDaysSinceLastActive")
    }

    fn set_date_last_active(&mut self, _id: &str, _dla: i32) {
        not_reached("SetDateLastActive")
    }

    fn get_date_last_roll_call(&self, _id: &str) -> i32 {
        not_reached("GetDateLastRollCall")
    }

    fn get_days_since_last_roll_call(&self, _id: &str) -> i32 {
        not_reached("GetDaysSinceLastRollCall")
    }

    fn set_date_last_roll_call(&mut self, _id: &str, _dlrc: i32) {
        not_reached("SetDateLastRollCall")
    }

    fn get_cohort(&self, _id: &str) -> String {
        String::new()
    }

    fn set_cohort(&mut self, _id: &str, _cohort: &str) {
        not_reached("SetCohort")
    }

    fn get_cohort_name(&self, _id: &str) -> String {
        String::new()
    }

    fn set_cohort_name(&mut self, _id: &str, _cohort_name: &str) {
        not_reached("SetCohortName")
    }

    fn get_cohort_hint(&self, _id: &str) -> String {
        String::new()
    }

    fn set_cohort_hint(&mut self, _id: &str, _cohort_hint: &str) {
        not_reached("SetCohortHint")
    }

    fn get_ping_freshness(&self, _id: &str) -> String {
        not_reached("GetPingFreshness")
    }

    fn get_ping_freshness_write_time(&self, _id: &str) -> Time {
        not_reached("GetPingFreshnessWriteTime")
    }

    fn rotate_ping_freshness(&mut self, _id: &str) {
        not_reached("RotatePingFreshness")
    }

    fn set_date_last_data(&mut self, _ids: &[String], _datenum: i32, _callback: Box<dyn FnOnce()>) {
        not_reached("SetDateLastData")
    }

    fn get_install_date(&self, _id: &str) -> i32 {
        0
    }

    fn set_install_date(&mut self, _id: &str, _install_date: i32) {
        not_reached("SetInstallDate")
    }

    fn get_install_id(&self, _app_id: &str) -> String {
        String::new()
    }

    fn set_install_id(&mut self, _app_id: &str, _install_id: &str) {
        // Do nothing.
    }

    fn get_active_bits(&self, _ids: &[String], _callback: ActiveIdsCallback) {
        not_reached("GetActiveBits")
    }

    fn get_throttle_updates_until(&self) -> Time {
        not_reached("GetThrottleUpdatesUntil")
    }

    fn set_throttle_updates_until(&mut self, _time: Time) {
        not_reached("SetThrottleUpdatesUntil")
    }

    fn set_last_update_check_error(&mut self, _error: &CategorizedError) {
        not_reached("SetLastUpdateCheckError")
    }
}

/// `updater::CreatePingPersistedData()`.
pub fn create_ping_persisted_data() -> Box<dyn PersistedData> {
    Box::new(PingPersistedData)
}
