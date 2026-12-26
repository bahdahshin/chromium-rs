// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/activity_data_service.h`.

use std::collections::BTreeSet;

/// `OnceCallback<void(const std::set<std::string>&)>`.
pub type ActiveIdsCallback = Box<dyn FnOnce(&BTreeSet<String>)>;

pub const DATE_FIRST_TIME: i32 = -1;
pub const DAYS_FIRST_TIME: i32 = -1;
pub const DATE_UNKNOWN: i32 = -2;
pub const DAYS_UNKNOWN: i32 = -2;

/// `ActivityDataService`. The callbacks run on the caller's thread, as in C++.
pub trait ActivityDataService {
    /// Calls `callback` with the subset of `ids` that are active.
    fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback);

    /// Calls `callback` with the subset of `ids` that are active, after clearing
    /// their active setting.
    fn get_and_clear_active_bits(&mut self, ids: &[String], callback: ActiveIdsCallback);

    /// The number of days since the last active ping.
    fn get_days_since_last_active(&self, id: &str) -> i32;

    /// The number of days since the last roll call.
    fn get_days_since_last_roll_call(&self, id: &str) -> i32;
}
