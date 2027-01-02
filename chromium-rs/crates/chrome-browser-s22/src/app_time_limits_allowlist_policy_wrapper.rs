// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limits/app_time_limits_allowlist_policy_wrapper.{h,cc}`.
//!
//! Reads the list of apps that the allowlist policy names, from the policy
//! dictionary.

use chrome_browser_s3::app_time_policy_helpers::{app_id_from_dict, APP_LIST};
use chrome_browser_s3::app_types::AppId;
use chromium_base::value::{Dict, Value};

/// Wraps the allowlist policy dictionary. The dictionary must outlive the
/// wrapper, as the C++ `raw_ptr` needs.
pub struct AppTimeLimitsAllowlistPolicyWrapper<'a> {
    /// `dict_`: the policy dictionary.
    dict: &'a Dict,
}

impl<'a> AppTimeLimitsAllowlistPolicyWrapper<'a> {
    /// `AppTimeLimitsAllowlistPolicyWrapper(dict)`.
    pub fn new(dict: &'a Dict) -> Self {
        Self { dict }
    }

    /// `GetAllowlistAppList()`: the apps of the `app_list` entry, in order. Each
    /// entry that is not a valid app is skipped. Without a list, the result is
    /// empty.
    pub fn get_allowlist_app_list(&self) -> Vec<AppId> {
        let mut return_value = Vec::new();
        let Some(Value::List(app_list)) = self.dict.get(APP_LIST) else {
            // VLOG(1): "Invalid allowlist application list."
            return return_value;
        };
        for value in app_list {
            let dict = match value {
                Value::Dict(dict) => Some(dict),
                _ => None,
            };
            if let Some(app_id) = app_id_from_dict(dict) {
                return_value.push(app_id);
            }
        }
        return_value
    }
}
