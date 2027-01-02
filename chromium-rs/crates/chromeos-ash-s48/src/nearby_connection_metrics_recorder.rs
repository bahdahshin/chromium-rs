// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/nearby_connection_metrics_recorder.{h,cc}`.
//!
//! The histogram is recorded into the `Histograms` that the caller passes in,
//! and the timeout is a task of the `TaskQueue` that the caller passes in, as
//! the C++ uses the current thread's task runner.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s43::device_id_pair::DeviceIdPair;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};

/// The name of the histogram of the effective connection result.
const EFFECTIVE_CONNECTION_RESULT_HISTOGRAM: &str =
    "MultiDevice.SecureChannel.Nearby.EffectiveConnectionResult";

/// How long a failure may last before it is logged as a failed result.
const EFFECTIVE_SUCCESS_RATE_TIMEOUT: TimeDelta = TimeDelta::from_minutes(1);

/// `RecordEffectiveConnectionResult`.
fn record_effective_connection_result(histograms: &Histograms, success: bool) {
    histograms.record(EFFECTIVE_CONNECTION_RESULT_HISTOGRAM, i64::from(success));
}

struct State {
    /// The queue that timeouts are posted to, and that gives the time.
    task_queue: TaskQueue,
    /// Stores a null `Time` when the last attempt was successful.
    id_pair_to_first_unsuccessful_timestamp: HashMap<DeviceIdPair, Time>,
    histograms: Histograms,
}

/// `NearbyConnectionMetricsRecorder`.
pub struct NearbyConnectionMetricsRecorder {
    /// Shared with the timeout tasks through a `Weak`, so that a pending task
    /// does not keep the recorder alive.
    state: Rc<RefCell<State>>,
}

impl NearbyConnectionMetricsRecorder {
    /// The constructor. Timeouts are posted to `task_queue`, and results are
    /// recorded into `histograms`.
    pub fn new(task_queue: TaskQueue, histograms: Histograms) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                task_queue,
                id_pair_to_first_unsuccessful_timestamp: HashMap::new(),
                histograms,
            })),
        }
    }

    /// Records a successful connection.
    pub fn handle_connection_success(&self, device_id_pair: &DeviceIdPair) {
        let mut state = self.state.borrow_mut();
        record_effective_connection_result(&state.histograms, true);

        // If there was a previous unsuccessful attempt, clear the unsuccessful
        // timestamp since there was a successful retry.
        state
            .id_pair_to_first_unsuccessful_timestamp
            .insert(device_id_pair.clone(), Time::default());
    }

    /// Records a failed connection. Only the first failure in a period is
    /// timed: a failure is logged if no success follows it for a minute.
    pub fn handle_connection_failure(&self, device_id_pair: &DeviceIdPair) {
        let task_queue = {
            let mut state = self.state.borrow_mut();
            let now = state.task_queue.now();
            let first_unsuccessful_time = state
                .id_pair_to_first_unsuccessful_timestamp
                .entry(device_id_pair.clone())
                .or_default();

            // If the first unsuccessful timestamp for this ID pair is already
            // set, return early to ensure that we do not log multiple repeated
            // failures.
            if !first_unsuccessful_time.is_null() {
                return;
            }

            // Set the current time as the first unsuccessful timestamp.
            *first_unsuccessful_time = now;
            state.task_queue.clone()
        };

        // Start a timeout period; if no successful attempts occur before this
        // period, a failure is logged.
        let weak_state: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let device_id_pair = device_id_pair.clone();
        task_queue.post_delayed(EFFECTIVE_SUCCESS_RATE_TIMEOUT, move || {
            if let Some(state) = weak_state.upgrade() {
                on_timeout(&state, &device_id_pair);
            }
        });
    }
}

/// `OnTimeout`: logs a failure unless a success came in during the timeout
/// period.
fn on_timeout(state: &RefCell<State>, device_id_pair: &DeviceIdPair) {
    let state = state.borrow();
    let first_unsuccessful_time = state
        .id_pair_to_first_unsuccessful_timestamp
        .get(device_id_pair)
        .copied()
        .unwrap_or_default();

    // There was a successful retry during the timeout period; do not log a
    // failure result.
    if first_unsuccessful_time.is_null()
        || state.task_queue.now() - first_unsuccessful_time < EFFECTIVE_SUCCESS_RATE_TIMEOUT
    {
        return;
    }
    record_effective_connection_result(&state.histograms, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_REMOTE_DEVICE_ID: &str = "testRemoteDeviceId";
    const TEST_LOCAL_DEVICE_ID: &str = "testLocalDeviceId";

    struct Fixture {
        device_id_pair: DeviceIdPair,
        task_queue: TaskQueue,
        histograms: Histograms,
        recorder: NearbyConnectionMetricsRecorder,
    }

    impl Fixture {
        fn new() -> Self {
            let task_queue = TaskQueue::default();
            let histograms = Histograms::default();
            let recorder =
                NearbyConnectionMetricsRecorder::new(task_queue.clone(), histograms.clone());
            Self {
                device_id_pair: DeviceIdPair::new(TEST_REMOTE_DEVICE_ID, TEST_LOCAL_DEVICE_ID),
                task_queue,
                histograms,
                recorder,
            }
        }

        fn fast_forward_by(&self, delta: TimeDelta) {
            self.task_queue.fast_forward_by(delta);
        }

        /// `ExpectBucketCount`: the number of samples of `sample` recorded.
        fn expect_bucket_count(&self, sample: bool, count: usize) {
            assert_eq!(
                count,
                self.histograms
                    .count(EFFECTIVE_CONNECTION_RESULT_HISTOGRAM, i64::from(sample)),
                "sample {sample}"
            );
        }
    }

    #[test]
    fn test() {
        let f = Fixture::new();

        // Succeed; metric should be logged.
        f.recorder.handle_connection_success(&f.device_id_pair);
        f.expect_bucket_count(true, 1);
        f.fast_forward_by(TimeDelta::from_secs(10));

        // Succeed again; should be logged.
        f.recorder.handle_connection_success(&f.device_id_pair);
        f.expect_bucket_count(true, 2);
        f.fast_forward_by(TimeDelta::from_secs(10));

        // Fail; nothing should be logged since the failure just occurred.
        f.recorder.handle_connection_failure(&f.device_id_pair);
        f.expect_bucket_count(false, 0);

        // Fast forward 59 seconds (under 1min).
        f.fast_forward_by(TimeDelta::from_secs(59));

        // Fail; still nothing should have been logged.
        f.recorder.handle_connection_failure(&f.device_id_pair);
        f.expect_bucket_count(false, 0);

        // Fast forward 1 more second; a minute has passed, so a failure should
        // have been logged.
        f.fast_forward_by(TimeDelta::from_secs(1));
        f.expect_bucket_count(false, 1);
        f.fast_forward_by(TimeDelta::from_secs(10));

        // Succeed; this should reset any ongoing timer.
        f.recorder.handle_connection_success(&f.device_id_pair);
        f.expect_bucket_count(true, 3);
        f.fast_forward_by(TimeDelta::from_secs(10));

        // Fail; nothing should be logged.
        f.recorder.handle_connection_failure(&f.device_id_pair);
        f.expect_bucket_count(false, 1);

        // Move forward another minute and verify that another failure was
        // logged.
        f.fast_forward_by(TimeDelta::from_minutes(1));
        f.expect_bucket_count(false, 2);
    }
}
