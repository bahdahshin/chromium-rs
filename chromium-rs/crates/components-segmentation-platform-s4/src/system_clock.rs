// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Time::Now()`: the wall clock, read through `std::time::SystemTime`.

use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

/// `base::Time::Now()`. A clock before 1970 gives the Unix epoch.
pub fn now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_micros()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(since_epoch)
}
