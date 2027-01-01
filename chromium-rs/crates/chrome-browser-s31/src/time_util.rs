// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the wall clock that `chromium-base` does not have.
//!
//! `base::Time::Now()` and `base::Time::FromMillisecondsSinceUnixEpoch()` are
//! not in `chromium-base`, so the ports use these instead.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

/// `base::Time::Now()`: the wall clock.
pub fn time_now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `base::Time::FromMillisecondsSinceUnixEpoch`.
pub fn time_from_millis_since_unix_epoch(millis: i64) -> Time {
    Time::UNIX_EPOCH + TimeDelta::from_millis(millis)
}

/// `base::Time::InMillisecondsSinceUnixEpoch`.
pub fn time_in_millis_since_unix_epoch(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_millis()
}
