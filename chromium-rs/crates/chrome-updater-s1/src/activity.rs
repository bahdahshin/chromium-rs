// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/activity.h` and `activity.cc`.
//!
//! The C++ posts the file reads to the thread pool and runs the callback
//! when they are done. This port has no thread pool, so it reads the files at
//! once and runs the callback before the method returns. The results are the
//! same.

use std::collections::BTreeSet;
use std::rc::Rc;

use components_update_client_s1::activity_data_service::{
    ActiveIdsCallback, ActivityDataService as UpdateClientActivityDataService, DAYS_UNKNOWN,
};

use crate::activity_impl::{clear_active_bit, get_active_bit};
use crate::activity_impl_util_posix::ActivityUtilPosix;
use crate::updater_scope::UpdaterScope;

/// `updater::ActivityDataService`: the active bits of the apps, read from the
/// files of the home directories.
pub struct ActivityDataService {
    scope: UpdaterScope,
    util: Rc<dyn ActivityUtilPosix>,
}

impl ActivityDataService {
    /// `ActivityDataService(scope)`. `util` gives the home directories and the
    /// active files.
    pub fn new(scope: UpdaterScope, util: Rc<dyn ActivityUtilPosix>) -> Self {
        Self { scope, util }
    }
}

impl UpdateClientActivityDataService for ActivityDataService {
    fn get_active_bits(&self, ids: &[String], callback: ActiveIdsCallback) {
        let result: BTreeSet<String> = ids
            .iter()
            .filter(|id| get_active_bit(self.util.as_ref(), self.scope, id))
            .cloned()
            .collect();
        callback(&result);
    }

    fn get_and_clear_active_bits(&mut self, ids: &[String], callback: ActiveIdsCallback) {
        let mut result = BTreeSet::new();
        for id in ids {
            if get_active_bit(self.util.as_ref(), self.scope, id) {
                result.insert(id.clone());
            }
            clear_active_bit(self.util.as_ref(), self.scope, id);
        }
        callback(&result);
    }

    /// The updater does not report DaysSince data, only DateLast data.
    fn get_days_since_last_active(&self, _id: &str) -> i32 {
        DAYS_UNKNOWN
    }

    /// The updater does not report DaysSince data, only DateLast data.
    fn get_days_since_last_roll_call(&self, _id: &str) -> i32 {
        DAYS_UNKNOWN
    }
}
