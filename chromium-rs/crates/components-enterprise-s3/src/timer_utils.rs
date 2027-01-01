// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/timer_utils.{h,cc}`.

use chromium_base::time::{Time, TimeDelta};

/// `kDefaultExpirationTtl`: used when a response has no expiration time.
pub const DEFAULT_EXPIRATION_TTL: TimeDelta = TimeDelta::from_hours(1);

/// `kMinRefreshDelay`: floor for proactive refresh delays.
pub const MIN_REFRESH_DELAY: TimeDelta = TimeDelta::from_minutes(1);

/// `kProactiveRefreshRatio`: 80% of the TTL.
pub const PROACTIVE_REFRESH_RATIO: f64 = 0.8;

/// `kTransientInitialRetryDelay`.
pub const TRANSIENT_INITIAL_RETRY_DELAY: TimeDelta = TimeDelta::from_secs(15);

/// `kTransientBackoffFactor`.
pub const TRANSIENT_BACKOFF_FACTOR: i64 = 4;

/// `kTransientMaxRetryDelay`: 16 minutes.
pub const TRANSIENT_MAX_RETRY_DELAY: TimeDelta = TimeDelta::from_minutes(16);

/// `kMaxTransientRetries`.
pub const MAX_TRANSIENT_RETRIES: i32 = 5;

/// `CalculateProactiveRefreshDelay()`: 80% of the time left until `expires`,
/// at least `MIN_REFRESH_DELAY`. A null `expires` means `now` plus the
/// default TTL.
pub fn calculate_proactive_refresh_delay(expires: Time, now: Time) -> TimeDelta {
    let target_expires = if expires.is_null() {
        now + DEFAULT_EXPIRATION_TTL
    } else {
        expires
    };
    let ttl = target_expires - now;
    if ttl <= TimeDelta::ZERO {
        return MIN_REFRESH_DELAY;
    }
    // `TimeDelta * double` truncates toward zero.
    let raw_delay =
        TimeDelta::from_micros((ttl.in_micros() as f64 * PROACTIVE_REFRESH_RATIO) as i64);
    if raw_delay < MIN_REFRESH_DELAY {
        MIN_REFRESH_DELAY
    } else {
        raw_delay
    }
}

/// `CalculateTransientRetryDelay()`: 15 s, then times 4 per consecutive
/// failure, capped at 16 minutes.
pub fn calculate_transient_retry_delay(consecutive_failures: i32) -> TimeDelta {
    if consecutive_failures <= 1 {
        return TRANSIENT_INITIAL_RETRY_DELAY;
    }
    // Clamp the exponent to keep the multiplier in range.
    let exponent = (consecutive_failures - 1).min(6);
    let mut multiplier: i64 = 1;
    for _ in 0..exponent {
        multiplier *= TRANSIENT_BACKOFF_FACTOR;
    }
    let delay = TRANSIENT_INITIAL_RETRY_DELAY.mul(multiplier);
    if delay > TRANSIENT_MAX_RETRY_DELAY {
        TRANSIENT_MAX_RETRY_DELAY
    } else {
        delay
    }
}

#[cfg(test)]
#[path = "timer_utils_tests.rs"]
mod tests;
