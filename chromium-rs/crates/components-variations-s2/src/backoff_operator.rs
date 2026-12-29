// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/utils/backoff_operator.{h,cc}`.
//!
//! The C++ timer runs on the current sequence. Here the caller passes the
//! [`TaskQueue`] that the timer posts to, and that also gives the time.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

/// The state that the backoff timer's task also changes.
#[derive(Debug)]
struct State {
    /// Count of consecutive failures to complete requests.
    consecutive_failures: usize,
    /// True if a request completed successfully since the last backoff, or
    /// backoff was never enabled.
    did_successful_request_since_last_backoff: bool,
    /// The current duration of backoff, in seconds.
    next_backoff_duration_secs: usize,
    /// The posted task that ends backoff. Set while backoff is in effect.
    timer: Option<TaskId>,
    /// The last time when the backoff timer started to run.
    last_backoff_start_time: Time,
}

/// Tracks and updates exponential backoff mode.
///
/// Consumers call [`BackoffOperator::report_error`] when a request fails and
/// [`BackoffOperator::report_success`] when it succeeds. Backoff mode is on
/// while [`BackoffOperator::is_in_backoff_mode`] is true.
pub struct BackoffOperator {
    queue: TaskQueue,
    state: Rc<RefCell<State>>,
    /// The number of consecutive failures that trigger backoff mode.
    num_failures_to_enforce_backoff: usize,
    /// The initial and minimum backoff mode duration.
    min_backoff_reset_duration_in_seconds: usize,
    /// The maximum duration that backoff mode can last.
    max_backoff_reset_duration_in_seconds: usize,
}

impl BackoffOperator {
    /// `num_failures_to_enforce_backoff` is the number of consecutive failures
    /// that trigger backoff mode. The two durations are in seconds: the first
    /// is the initial and minimum duration, the second the maximum.
    pub fn new(
        queue: TaskQueue,
        num_failures_to_enforce_backoff: usize,
        min_backoff_reset_duration_in_seconds: usize,
        max_backoff_reset_duration_in_seconds: usize,
    ) -> Self {
        let state = State {
            consecutive_failures: 0,
            did_successful_request_since_last_backoff: true,
            next_backoff_duration_secs: 0,
            timer: None,
            last_backoff_start_time: Time::default(),
        };
        Self {
            queue,
            state: Rc::new(RefCell::new(state)),
            num_failures_to_enforce_backoff,
            min_backoff_reset_duration_in_seconds,
            max_backoff_reset_duration_in_seconds,
        }
    }

    /// Returns true if backoff mode is on because of too many prior errors.
    /// The consumer then decides what to do instead of the main request.
    pub fn is_in_backoff_mode(&self) -> bool {
        let timer = self.state.borrow().timer;
        timer.is_some_and(|id| self.queue.is_pending(id))
    }

    /// Called when a request fails. May start or extend backoff. Returns true
    /// if this call turned backoff mode on.
    pub fn report_error(&mut self) -> bool {
        {
            let mut state = self.state.borrow_mut();
            state.consecutive_failures = state.consecutive_failures.wrapping_add(1);
        }

        // Any successful request clears both `consecutive_failures` and
        // `did_successful_request_since_last_backoff`.
        // On a failure, the following happens:
        // 1) if `consecutive_failures` < `num_failures_to_enforce_backoff`:
        //    do nothing more.
        // 2) if already in the backoff mode: do nothing more. This can happen
        //    if some requests were in flight when backoff started.
        // 3) if `did_successful_request_since_last_backoff` is true: enter
        //    backoff mode for `min_backoff_reset_duration_in_seconds` seconds.
        // 4) otherwise: `num_failures_to_enforce_backoff` failures happened
        //    since the last backoff with no success, so back off exponentially.
        if self.state.borrow().consecutive_failures < self.num_failures_to_enforce_backoff {
            return false;
        }
        if self.is_in_backoff_mode() {
            return false;
        }

        // Enter backoff mode and calculate the duration.
        let duration = self.get_backoff_duration_in_seconds();
        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let id = self
            .queue
            .post_delayed(TimeDelta::from_secs(duration as i64), move || {
                // ResetFailures, run by the timer.
                if let Some(state) = weak.upgrade() {
                    let mut state = state.borrow_mut();
                    state.consecutive_failures = 0;
                    state.timer = None;
                }
            });
        let now = self.queue.now();
        let mut state = self.state.borrow_mut();
        state.next_backoff_duration_secs = duration;
        state.timer = Some(id);
        state.last_backoff_start_time = now;
        state.did_successful_request_since_last_backoff = false;
        true
    }

    /// Called when a request succeeds. Resets the error count and ends
    /// backoff.
    pub fn report_success(&mut self) {
        self.reset_failures();
        // Only a completed successful request sets this to true.
        self.state
            .borrow_mut()
            .did_successful_request_since_last_backoff = true;
    }

    /// The time left in backoff mode, or zero if backoff is off.
    pub fn get_backoff_remaining_duration(&self) -> TimeDelta {
        if !self.is_in_backoff_mode() {
            return TimeDelta::from_secs(0);
        }
        let state = self.state.borrow();
        TimeDelta::from_secs(state.next_backoff_duration_secs as i64)
            - (self.queue.now() - state.last_backoff_start_time)
    }

    /// The duration of the next backoff. It starts at
    /// `min_backoff_reset_duration_in_seconds` and grows exponentially up to
    /// `max_backoff_reset_duration_in_seconds`.
    fn get_backoff_duration_in_seconds(&self) -> usize {
        let state = self.state.borrow();
        if state.did_successful_request_since_last_backoff {
            self.min_backoff_reset_duration_in_seconds
        } else {
            self.max_backoff_reset_duration_in_seconds
                .min(2usize.wrapping_mul(state.next_backoff_duration_secs))
        }
    }

    /// Resets the error count and ends backoff mode.
    fn reset_failures(&mut self) {
        let timer = {
            let mut state = self.state.borrow_mut();
            state.consecutive_failures = 0;
            state.timer.take()
        };
        if let Some(id) = timer {
            self.queue.cancel(id);
        }
    }
}

impl Drop for BackoffOperator {
    /// Stops the timer, as the C++ `OneShotTimer` destructor does.
    fn drop(&mut self) {
        let timer = self.state.borrow_mut().timer.take();
        if let Some(id) = timer {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUM_FAILURES_TO_ENFORCE_BACKOFF: usize = 3;
    const MIN_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 5 * 60; //  5 minutes.
    const MAX_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 30 * 60; // 30 minutes.

    fn make_operator() -> (TaskQueue, BackoffOperator) {
        let queue = TaskQueue::default();
        let operator = BackoffOperator::new(
            queue.clone(),
            NUM_FAILURES_TO_ENFORCE_BACKOFF,
            MIN_BACKOFF_RESET_DURATION_IN_SECONDS,
            MAX_BACKOFF_RESET_DURATION_IN_SECONDS,
        );
        (queue, operator)
    }

    fn secs(n: i64) -> TimeDelta {
        TimeDelta::from_secs(n)
    }

    /// Reports two failures, which do not turn backoff on.
    fn report_two_errors(op: &mut BackoffOperator) {
        assert!(!op.report_error());
        assert!(!op.is_in_backoff_mode());
        assert!(!op.report_error());
        assert!(!op.is_in_backoff_mode());
    }

    /// Reports the third failure, which turns backoff on for `duration`.
    fn report_error_enters_backoff(op: &mut BackoffOperator, duration: i64) {
        assert!(op.report_error());
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(duration));
    }

    /// Advances time to the end of backoff, checking the remaining time on
    /// the way. `duration` is the backoff length in seconds.
    fn wait_out_backoff(queue: &TaskQueue, op: &BackoffOperator, duration: i64) {
        // Backoff not reset after 1 second.
        queue.fast_forward_by(secs(1));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(duration - 1));

        // Backoff not reset after duration - 2 seconds.
        queue.fast_forward_by(secs(duration - 2));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(1));

        // Backoff should have been reset after `duration` seconds.
        queue.fast_forward_by(secs(1));
        assert!(!op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(0));
    }

    #[test]
    fn test_backoff_and_timer_reset() {
        let (queue, mut op) = make_operator();
        // Not in backoff at the beginning.
        assert!(!op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(0));

        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 300);

        queue.fast_forward_by(secs(1));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(299));

        queue.fast_forward_by(secs(298));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(1));

        queue.fast_forward_by(secs(1));
        assert!(!op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(0));

        // Backoff should still be reset after 310 seconds.
        queue.fast_forward_by(secs(10));
        assert!(!op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(0));
    }

    #[test]
    fn test_backoff_and_request_success_reset() {
        let (_queue, mut op) = make_operator();
        assert!(!op.is_in_backoff_mode());

        assert!(!op.report_error());
        assert!(!op.is_in_backoff_mode());

        // Request success resets the backoff counter.
        op.report_success();
        assert!(!op.is_in_backoff_mode());

        report_two_errors(&mut op);

        op.report_success();
        assert!(!op.is_in_backoff_mode());

        assert!(!op.report_error());
        assert!(!op.is_in_backoff_mode());
        assert!(!op.report_error());
        assert!(!op.is_in_backoff_mode());

        assert!(op.report_error());
        assert!(op.is_in_backoff_mode());

        // Request success resets the backoff counter.
        op.report_success();
        assert!(!op.is_in_backoff_mode());
    }

    #[test]
    fn test_exponential_backoff() {
        let (queue, mut op) = make_operator();
        assert!(!op.is_in_backoff_mode());

        // Initial backoff: 300 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 300);
        queue.fast_forward_by(secs(1));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(299));
        queue.fast_forward_by(secs(298));
        assert!(op.is_in_backoff_mode());
        assert_eq!(op.get_backoff_remaining_duration(), secs(1));
        queue.fast_forward_by(secs(1));
        assert!(!op.is_in_backoff_mode());

        // Exponential backoff 1: 600 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 600);
        wait_out_backoff(&queue, &op, 600);

        // Exponential backoff 2: 1200 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 1200);
        wait_out_backoff(&queue, &op, 1200);

        // Exponential backoff 3: 1800 seconds (30 minutes, the maximum).
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 1800);
        wait_out_backoff(&queue, &op, 1800);

        // Exponential backoff 4: still 1800 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 1800);
        wait_out_backoff(&queue, &op, 1800);
    }

    #[test]
    fn test_exponential_backoff_with_reset_on_success() {
        let (queue, mut op) = make_operator();
        assert!(!op.is_in_backoff_mode());

        // Initial backoff: 300 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 300);
        wait_out_backoff(&queue, &op, 300);

        // Exponential backoff 1: 600 seconds.
        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 600);
        wait_out_backoff(&queue, &op, 600);

        // The next request is a success. This resets the backoff duration to
        // `min_backoff_reset_duration_in_seconds`.
        op.report_success();

        report_two_errors(&mut op);
        report_error_enters_backoff(&mut op, 300);
        wait_out_backoff(&queue, &op, 300);
    }
}
