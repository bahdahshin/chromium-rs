// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/page_load_metrics/common/page_load_metrics_util.h` and
//! `.cc`.

use chromium_base::time::TimeDelta;

/// Default timer delay value, in milliseconds.
const BASE_BUFFER_TIMER_DELAY_MILLIS: i32 = 100;

/// Additional delay for the browser timer relative to the renderer timer, to
/// allow for some variability in task queuing duration and IPC latency.
const EXTRA_BUFFER_TIMER_DELAY_MILLIS: i32 = 50;

/// `page_load_metrics::OptionalMin`: the smaller of the values that are set.
/// If neither is set, the result is not set.
pub fn optional_min(a: Option<TimeDelta>, b: Option<TimeDelta>) -> Option<TimeDelta> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// `page_load_metrics::TimerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerType {
    Renderer = 0,
    Browser = 1,
}

/// `page_load_metrics::GetBufferTimerDelayMillis`: the delay of the buffer
/// timer of the renderer or of the browser, in milliseconds.
pub fn get_buffer_timer_delay_millis(timer_type: TimerType) -> i32 {
    let mut result = BASE_BUFFER_TIMER_DELAY_MILLIS;
    if timer_type == TimerType::Browser {
        result += EXTRA_BUFFER_TIMER_DELAY_MILLIS;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_min_takes_the_smaller_value_that_is_set() {
        let one = Some(TimeDelta::from_millis(1));
        let two = Some(TimeDelta::from_millis(2));
        assert_eq!(optional_min(one, two), one);
        assert_eq!(optional_min(two, one), one);
        assert_eq!(optional_min(one, None), one);
        assert_eq!(optional_min(None, two), two);
        assert_eq!(optional_min(None, None), None);
    }

    #[test]
    fn buffer_timer_delays() {
        assert_eq!(get_buffer_timer_delay_millis(TimerType::Renderer), 100);
        assert_eq!(get_buffer_timer_delay_millis(TimerType::Browser), 150);
    }
}
