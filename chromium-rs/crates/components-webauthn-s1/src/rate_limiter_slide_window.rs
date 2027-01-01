// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/rate_limiter_slide_window.{h,cc}`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};

/// The state that the delayed bucket shifts of one limiter share. Posted tasks
/// hold a `Weak` reference to it, so dropping the limiter stops them, as the
/// weak pointer factory does in C++.
struct State {
    /// Total size of all events to be accepted in the window.
    total_size: usize,
    /// Window bucket time period. Positive.
    time_bucket: TimeDelta,
    /// Window time span is `bucket_count * time_bucket`. Positive.
    bucket_count: usize,
    /// The events size aggregated over `bucket_count * time_bucket`.
    current_size: usize,
    /// Events sizes per bucket, oldest first.
    bucket_events_size: VecDeque<usize>,
    /// First bucket timestamp.
    start_timestamp: Time,
    /// The queue that runs the delayed shifts. It is also the clock: its
    /// `now()` is `base::Time::Now()` in C++.
    task_queue: TaskQueue,
}

/// Rate limiter implementation of the bucket slide window algorithm.
///
/// It limits the total size of the events by `total_size` and tracks them
/// using `bucket_count` buckets comprising `time_window` (thus each bucket
/// tracks a period of `time_window / bucket_count`).
///
/// This is a copy of the reporting::RateLimiterSlideWindow class.
///
/// Differences from the C++: the time source and the task runner are given at
/// construction. C++ reads `base::Time::Now()` and posts to the current
/// sequenced task runner. Here the [`TaskQueue`] provides both.
pub struct RateLimiterSlideWindow {
    state: Rc<RefCell<State>>,
}

impl RateLimiterSlideWindow {
    /// Creates a limiter. Panics if `total_size`, `time_window` or
    /// `bucket_count` is zero, or if `time_window` is not positive (CHECK in C++).
    pub fn new(
        total_size: usize,
        time_window: TimeDelta,
        bucket_count: usize,
        task_queue: TaskQueue,
    ) -> Self {
        assert!(total_size > 0);
        assert!(time_window > TimeDelta::ZERO);
        assert!(bucket_count > 0);
        let bucket_count_i64 = i64::try_from(bucket_count).unwrap_or(i64::MAX);
        let time_bucket = TimeDelta::from_micros(time_window.in_micros() / bucket_count_i64);
        Self {
            state: Rc::new(RefCell::new(State {
                total_size,
                time_bucket,
                bucket_count,
                current_size: 0,
                bucket_events_size: VecDeque::new(),
                start_timestamp: Time::from_origin(TimeDelta::MIN),
                task_queue,
            })),
        }
    }

    /// If the event is allowed, returns `true` and updates the state to prepare
    /// for the next call. Otherwise returns `false`.
    pub fn acquire(&mut self, event_size: usize) -> bool {
        let (now, queue, time_bucket) = {
            let s = self.state.borrow();
            (s.task_queue.now(), s.task_queue.clone(), s.time_bucket)
        };
        let mut s = self.state.borrow_mut();
        // Drop all obsolete buckets.
        trim_buckets(&mut s, now);
        // Check whether the new event size fits.
        if s.current_size.wrapping_add(event_size) > s.total_size {
            return false; // Too large, cannot add.
        }
        // Event size fits in the window.
        if s.bucket_events_size.is_empty() {
            // Window is empty, populate it with the new event only.
            s.bucket_events_size.push_back(event_size);
            s.current_size = event_size;
            s.start_timestamp = now;
            drop(s);
            // Initiate bucket purging, there are non-empty buckets now.
            schedule_shift(Rc::downgrade(&self.state), &queue, time_bucket);
        } else {
            // Window is not empty. `trim_buckets` guarantees its start is recent
            // enough.
            let window_end =
                s.start_timestamp + s.time_bucket.mul(bucket_count_i64(s.bucket_count));
            assert!(window_end > now);
            // Pad window with 0 buckets if necessary.
            let mut next_timestamp =
                s.start_timestamp + s.time_bucket.mul(len_i64(s.bucket_events_size.len()));
            while next_timestamp <= now {
                assert!(s.bucket_events_size.len() < s.bucket_count);
                s.bucket_events_size.push_back(0);
                next_timestamp = next_timestamp + s.time_bucket;
            }
            // Add the new event to the last bucket (which could be empty).
            assert!(s.bucket_events_size.len() <= s.bucket_count);
            if let Some(last) = s.bucket_events_size.back_mut() {
                *last = last.wrapping_add(event_size);
            }
            s.current_size = s.current_size.wrapping_add(event_size);
            // No need to initiate bucket purging - it is already scheduled.
        }
        true
    }
}

fn bucket_count_i64(bucket_count: usize) -> i64 {
    i64::try_from(bucket_count).unwrap_or(i64::MAX)
}

fn len_i64(len: usize) -> i64 {
    i64::try_from(len).unwrap_or(i64::MAX)
}

/// Trims `bucket_events_size` to make sure it fits the
/// (now - `bucket_count` * `time_bucket`, now] sliding window.
fn trim_buckets(s: &mut State, now: Time) {
    assert!(s.bucket_events_size.len() <= s.bucket_count);
    let earliest_time = now - s.time_bucket.mul(bucket_count_i64(s.bucket_count));
    // Drop all obsolete buckets.
    while !s.bucket_events_size.is_empty() && s.start_timestamp <= earliest_time {
        let Some(front) = s.bucket_events_size.pop_front() else {
            break;
        };
        assert!(s.current_size >= front);
        s.current_size -= front;
        s.start_timestamp = s.start_timestamp + s.time_bucket;
    }
}

/// Shifts the buckets by one and posts the next shift while buckets remain.
fn buckets_shift(state: &Weak<RefCell<State>>) {
    let Some(strong) = state.upgrade() else {
        return;
    };
    let (queue, time_bucket) = {
        let s = strong.borrow();
        (s.task_queue.clone(), s.time_bucket)
    };
    let again = {
        let mut s = strong.borrow_mut();
        // Drop all obsolete buckets, if any.
        trim_buckets(&mut s, queue.now());
        // If any buckets are still there, repeat once the earliest bucket
        // becomes obsolete.
        !s.bucket_events_size.is_empty()
    };
    drop(strong);
    if again {
        schedule_shift(state.clone(), &queue, time_bucket);
    }
}

fn schedule_shift(state: Weak<RefCell<State>>, queue: &TaskQueue, delay: TimeDelta) {
    queue.post_delayed(delay, move || buckets_shift(&state));
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    const TOTAL_SIZE: usize = 1024;
    const BUCKET_COUNT: usize = 8;

    fn time_window() -> TimeDelta {
        TimeDelta::from_secs(16)
    }

    fn bucket() -> TimeDelta {
        TimeDelta::from_micros(time_window().in_micros() / 8)
    }

    fn limiter(queue: &TaskQueue) -> RateLimiterSlideWindow {
        RateLimiterSlideWindow::new(TOTAL_SIZE, time_window(), BUCKET_COUNT, queue.clone())
    }

    #[test]
    fn singular_event() {
        let queue = TaskQueue::default();
        let mut rate_limiter = limiter(&queue);
        assert!(!rate_limiter.acquire(TOTAL_SIZE + 1));
        assert!(rate_limiter.acquire(TOTAL_SIZE));
        assert!(!rate_limiter.acquire(1));
        queue.fast_forward_by(time_window() - bucket());
        assert!(!rate_limiter.acquire(TOTAL_SIZE));
        queue.fast_forward_by(bucket());
        assert!(rate_limiter.acquire(TOTAL_SIZE));
        assert!(!rate_limiter.acquire(1));
    }

    #[test]
    fn steady_events_stream() {
        let queue = TaskQueue::default();
        let mut rate_limiter = limiter(&queue);
        for i in 0..2 * BUCKET_COUNT {
            assert!(rate_limiter.acquire(TOTAL_SIZE / BUCKET_COUNT));
            if i >= BUCKET_COUNT {
                assert!(!rate_limiter.acquire(1));
            }
            queue.fast_forward_by(bucket());
        }
    }

    #[test]
    fn randomized_events_stream() {
        // The C++ test adds a random 0 to 100 ms. A fixed sequence of the
        // same range is used here, so that the test is repeatable.
        let queue = TaskQueue::default();
        let mut rate_limiter = limiter(&queue);
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        for i in 0..2 * BUCKET_COUNT {
            assert!(rate_limiter.acquire(TOTAL_SIZE / BUCKET_COUNT));
            if i >= BUCKET_COUNT {
                assert!(!rate_limiter.acquire(1));
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let jitter_ms = i64::try_from(seed % 101).unwrap_or(0);
            queue.fast_forward_by(bucket() + TimeDelta::from_millis(jitter_ms));
        }
    }

    #[test]
    fn sparse_events_stream() {
        let queue = TaskQueue::default();
        let mut rate_limiter = limiter(&queue);
        for _ in 0..2 * BUCKET_COUNT {
            assert!(rate_limiter.acquire(1));
            queue.fast_forward_by(time_window() - TimeDelta::from_millis(1));
        }
    }
}
