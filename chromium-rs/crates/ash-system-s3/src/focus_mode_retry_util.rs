// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/focus_mode/focus_mode_retry_util.{h,cc}`.

use chromium_base::time::TimeDelta;
use google_apis_common_s1::api_error_codes::ApiErrorCode;

/// Max number of retries.
pub const MAX_RETRY_OVERALL: i32 = 5;

/// Max number of retries for the too-many-requests error.
pub const MAX_RETRY_TOO_MANY_REQUESTS: i32 = 3;

/// Max number of retries for an explicit track.
pub const MAX_RETRY_EXPLICIT_TRACK: i32 = 10;

/// Initial wait time of the exponential backoff policy for overall errors.
pub const WAIT_TIME_OVERALL: TimeDelta = TimeDelta::from_secs(1);

/// Wait time when the client runs out of quota.
pub const WAIT_TIME_TOO_MANY_REQUESTS: TimeDelta = TimeDelta::from_secs(30);

/// Wait time when the track is explicit.
pub const WAIT_TIME_EXPLICIT_TRACK: TimeDelta = TimeDelta::from_secs(1);

/// Whether a timer is running. The owner schedules the retry on its task
/// queue, and uses this state to cancel it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OneShotTimer {
    running: bool,
}

impl OneShotTimer {
    pub fn start(&mut self) {
        self.running = true;
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
}

/// Keeps track of the state of a focus mode request retry.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusModeRetryState {
    pub retry_index: i32,
    pub timer: OneShotTimer,
}

impl FocusModeRetryState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.retry_index = 0;
        self.timer.stop();
    }
}

/// Whether the given HTTP error should be retried.
pub fn should_retry_http_error(http_error_code: ApiErrorCode) -> bool {
    matches!(http_error_code.0, 408 | 500 | 502 | 503 | 504)
}

/// The wait time of the exponential backoff. Each new attempt doubles it:
/// 1s, 2s, 4s, 8s, 16s.
///
/// # Panics
///
/// Panics if `retry_index` is not positive.
pub fn get_exponential_backoff_retry_wait_time(retry_index: i32) -> TimeDelta {
    assert!(retry_index > 0);
    let shift = (retry_index - 1) as u32;
    // A shift of 63 or more gives the largest multiplier, which saturates.
    let multiplier = if shift < 63 { 1i64 << shift } else { i64::MAX };
    WAIT_TIME_OVERALL.mul(multiplier)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_clears_index_and_stops_timer() {
        let mut state = FocusModeRetryState::new();
        state.retry_index = 3;
        state.timer.start();
        state.reset();
        assert_eq!(state.retry_index, 0);
        assert!(!state.timer.is_running());
    }

    #[test]
    fn retries_only_the_server_errors() {
        for code in [408, 500, 502, 503, 504] {
            assert!(should_retry_http_error(ApiErrorCode(code)));
        }
        for code in [200, 400, 404, 429, 505] {
            assert!(!should_retry_http_error(ApiErrorCode(code)));
        }
    }

    #[test]
    fn backoff_doubles() {
        assert_eq!(
            get_exponential_backoff_retry_wait_time(1),
            TimeDelta::from_secs(1)
        );
        assert_eq!(
            get_exponential_backoff_retry_wait_time(2),
            TimeDelta::from_secs(2)
        );
        assert_eq!(
            get_exponential_backoff_retry_wait_time(3),
            TimeDelta::from_secs(4)
        );
        assert_eq!(
            get_exponential_backoff_retry_wait_time(4),
            TimeDelta::from_secs(8)
        );
        assert_eq!(
            get_exponential_backoff_retry_wait_time(5),
            TimeDelta::from_secs(16)
        );
    }

    #[test]
    #[should_panic]
    fn backoff_needs_a_positive_index() {
        let _ = get_exponential_backoff_retry_wait_time(0);
    }
}
