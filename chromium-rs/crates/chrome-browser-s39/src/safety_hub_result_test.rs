// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `safety_hub_result.rs`, ported from `safety_hub_result_unittest.cc`.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};

use crate::safety_hub_result::{
    time_to_value, SafetyHubResult, SafetyHubResultBase, SAFETY_HUB_TIMESTAMP_RESULT_KEY,
};

#[derive(Clone, Debug)]
struct MockSafetyHubResult {
    base: SafetyHubResultBase,
    val: i32,
}

impl MockSafetyHubResult {
    fn new(timestamp: Time) -> Self {
        Self {
            base: SafetyHubResultBase::new(timestamp),
            val: 0,
        }
    }

    fn get_val(&self) -> i32 {
        self.val
    }

    fn set_val(&mut self, val: i32) {
        self.val = val;
    }

    fn increase_val(&mut self) {
        self.val += 1;
    }
}

impl SafetyHubResult for MockSafetyHubResult {
    fn base(&self) -> &SafetyHubResultBase {
        &self.base
    }

    fn to_dict_value(&self) -> Dict {
        self.base.base_to_dict_value()
    }

    fn is_trigger_for_menu_notification(&self) -> bool {
        true
    }

    fn warrants_new_menu_notification(&self, _previous_result_dict: &Dict) -> bool {
        true
    }

    fn get_notification_string(&self) -> Vec<u16> {
        Vec::new()
    }

    fn get_notification_command_id(&self) -> i32 {
        0
    }

    fn clone_result(&self) -> Box<dyn SafetyHubResult> {
        Box::new(self.clone())
    }
}

#[test]
fn result_base_to_dict() {
    // `Time::Now() - base::Days(5)`, with a fixed time.
    let now = Time::UNIX_EPOCH + TimeDelta::from_secs(1_700_000_000);
    let time = now - TimeDelta::from_days(5);
    let result = MockSafetyHubResult::new(time);
    assert_eq!(result.timestamp(), time);

    // The timestamp saved in the dict should be the Value of time.
    let dict = result.to_dict_value();
    assert_eq!(
        dict.get(SAFETY_HUB_TIMESTAMP_RESULT_KEY),
        Some(&time_to_value(time))
    );
}

/// The mock's own functions, which the C++ test defines but does not call. They
/// are called here so that they are not dead code.
#[test]
fn mock_value_functions() {
    let mut result = MockSafetyHubResult::new(Time::default());
    assert_eq!(result.get_val(), 0);
    result.set_val(3);
    result.increase_val();
    assert_eq!(result.get_val(), 4);
}

/// `Clone()` gives a copy with the same timestamp.
#[test]
fn clone_keeps_the_timestamp() {
    let time = Time::UNIX_EPOCH + TimeDelta::from_secs(42);
    let result = MockSafetyHubResult::new(time);
    let copy = result.clone_result();
    assert_eq!(copy.timestamp(), time);
    assert_eq!(copy.to_dict_value(), result.to_dict_value());
}

#[test]
fn time_to_value_is_microseconds_since_the_windows_epoch() {
    assert_eq!(
        time_to_value(Time::UNIX_EPOCH),
        Value::String("11644473600000000".to_owned())
    );
}
