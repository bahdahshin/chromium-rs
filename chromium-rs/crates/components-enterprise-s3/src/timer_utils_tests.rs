// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `timer_utils.rs`, ported from `timer_utils_unittest.cc`. The C++
//! tests use `base::Time::Now()`. The results depend only on the difference,
//! so a fixed time is used here.

use super::*;

fn now() -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_hours(1000)
}

#[test]
fn calculate_proactive_refresh_delay_default_expiration() {
    // With a null expiration, the default 1 hour TTL is used. 80% of it is 48
    // minutes.
    let delay = calculate_proactive_refresh_delay(Time::default(), now());
    assert_eq!(TimeDelta::from_minutes(48), delay);
}

#[test]
fn calculate_proactive_refresh_delay_standard_ttl() {
    let expires = now() + TimeDelta::from_hours(10);
    // 80% of 10 hours is 8 hours.
    assert_eq!(
        TimeDelta::from_hours(8),
        calculate_proactive_refresh_delay(expires, now())
    );
}

#[test]
fn calculate_proactive_refresh_delay_enforces_min_floor() {
    // 80% of 30 seconds is 24 seconds, below the 1 minute floor.
    let expires = now() + TimeDelta::from_secs(30);
    assert_eq!(
        MIN_REFRESH_DELAY,
        calculate_proactive_refresh_delay(expires, now())
    );
}

#[test]
fn calculate_proactive_refresh_delay_past_expiration() {
    let expires = now() - TimeDelta::from_minutes(5);
    assert_eq!(
        MIN_REFRESH_DELAY,
        calculate_proactive_refresh_delay(expires, now())
    );
}

#[test]
fn calculate_transient_retry_delay_exponential_backoff() {
    // 1st failure: 15s.
    assert_eq!(TimeDelta::from_secs(15), calculate_transient_retry_delay(1));
    assert_eq!(TimeDelta::from_secs(15), calculate_transient_retry_delay(0));
    // 2nd failure: 15s * 4 = 60s.
    assert_eq!(
        TimeDelta::from_minutes(1),
        calculate_transient_retry_delay(2)
    );
    // 3rd failure: 15s * 16 = 240s.
    assert_eq!(
        TimeDelta::from_minutes(4),
        calculate_transient_retry_delay(3)
    );
    // 4th and later failures: capped at 16 minutes.
    assert_eq!(
        TimeDelta::from_minutes(16),
        calculate_transient_retry_delay(4)
    );
    assert_eq!(
        TimeDelta::from_minutes(16),
        calculate_transient_retry_delay(5)
    );
    assert_eq!(
        TimeDelta::from_minutes(16),
        calculate_transient_retry_delay(10)
    );
}
