// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Deduplicates incoming messages by ID.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};

/// IDs older than now minus this interval are eventually removed. They are
/// not removed at once when the interval passes.
pub const CLEANUP_INTERVAL: TimeDelta = TimeDelta::from_minutes(2);

/// FTL messaging does not guarantee that a message is received only once, so
/// this type deduplicates messages by their message ID.
///
/// The C++ class uses the global task runner and clock. Here the caller
/// supplies a [`TaskQueue`], which is both the clock and the timer.
pub struct MessageTracker {
    queue: TaskQueue,
    // Shared with the cleanup task, which runs on the same queue.
    tracked_ids: Rc<RefCell<BTreeMap<String, Time>>>,
    // The pending cleanup task. Like a one-shot timer, it is "running" while
    // the task is pending. It is not restarted when it fires. The next call
    // to track_id() starts it again.
    cleanup_task: Option<TaskId>,
}

impl MessageTracker {
    pub fn new(queue: TaskQueue) -> Self {
        Self {
            queue,
            tracked_ids: Rc::new(RefCell::new(BTreeMap::new())),
            cleanup_task: None,
        }
    }

    /// Tracks `id`. If `id` is already tracked, its tracking time is updated
    /// to now.
    pub fn track_id(&mut self, id: &str) {
        self.tracked_ids
            .borrow_mut()
            .insert(id.to_string(), self.queue.now());
        let running = self
            .cleanup_task
            .is_some_and(|task| self.queue.is_pending(task));
        if !running {
            let tracked_ids = Rc::clone(&self.tracked_ids);
            let queue = self.queue.clone();
            self.cleanup_task = Some(self.queue.post_delayed(CLEANUP_INTERVAL, move || {
                remove_expired_ids(&tracked_ids, queue.now());
            }));
        }
    }

    /// Returns true if `id` has been tracked and not yet removed.
    ///
    /// The tracking window is at least (now - CLEANUP_INTERVAL, now), and can
    /// be up to (now - 2 * CLEANUP_INTERVAL, now).
    pub fn is_id_tracked(&self, id: &str) -> bool {
        self.tracked_ids.borrow().contains_key(id)
    }
}

impl Drop for MessageTracker {
    fn drop(&mut self) {
        // The C++ timer is destroyed with the tracker, so it does not run
        // afterwards.
        if let Some(task) = self.cleanup_task.take() {
            self.queue.cancel(task);
        }
    }
}

/// Removes every ID tracked at or before `now - CLEANUP_INTERVAL`.
fn remove_expired_ids(tracked_ids: &RefCell<BTreeMap<String, Time>>, now: Time) {
    let expire_time = now - CLEANUP_INTERVAL;
    tracked_ids
        .borrow_mut()
        .retain(|_, tracked_time| *tracked_time > expire_time);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        queue: TaskQueue,
        message_tracker: MessageTracker,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            Self {
                message_tracker: MessageTracker::new(queue.clone()),
                queue,
            }
        }
    }

    #[test]
    fn test_is_id_tracked_untracked_id_returns_true() {
        let fixture = Fixture::new();
        assert!(!fixture.message_tracker.is_id_tracked("1"));
    }

    #[test]
    fn track_id_once_id_is_tracked() {
        let mut fixture = Fixture::new();
        fixture.message_tracker.track_id("1");
        assert!(fixture.message_tracker.is_id_tracked("1"));
    }

    #[test]
    fn track_id_and_advance_timer_expired_id_not_rejected() {
        let mut fixture = Fixture::new();
        fixture.message_tracker.track_id("1");
        assert!(fixture.message_tracker.is_id_tracked("1"));
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(4));
        assert!(!fixture.message_tracker.is_id_tracked("1"));
    }

    #[test]
    fn track_id_and_advance_timer_not_expired_id_rejected() {
        let mut fixture = Fixture::new();
        fixture.message_tracker.track_id("1");
        assert!(fixture.message_tracker.is_id_tracked("1"));
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(1));
        assert!(fixture.message_tracker.is_id_tracked("1"));
    }

    #[test]
    fn retracking_restarts_the_tracking_time() {
        // Derived from the C++ code: tracking an ID again updates its time,
        // and the cleanup timer keeps its original schedule.
        let mut fixture = Fixture::new();
        fixture.message_tracker.track_id("1");
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(1));
        fixture.message_tracker.track_id("1");
        // The timer fires at 2 minutes. The ID was re-tracked at 1 minute, so
        // it is 1 minute old then and is kept. Without the re-track it would
        // be removed.
        fixture.queue.fast_forward_by(TimeDelta::from_secs(61));
        assert!(fixture.message_tracker.is_id_tracked("1"));
    }

    #[test]
    fn cleanup_timer_is_not_restarted_after_it_fires() {
        // Derived from the C++ code: the cleanup timer is one-shot. Once it
        // has fired, nothing removes IDs until the next TrackId() call.
        let mut fixture = Fixture::new();
        fixture.message_tracker.track_id("1");
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(1));
        fixture.message_tracker.track_id("2");
        // The timer fires at 2 minutes. "1" is expired and removed. "2" was
        // tracked at 1 minute, so it is kept.
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(1));
        assert!(!fixture.message_tracker.is_id_tracked("1"));
        assert!(fixture.message_tracker.is_id_tracked("2"));
        // "2" is now expired, but no timer is running, so it is still
        // reported as tracked.
        fixture.queue.fast_forward_by(TimeDelta::from_minutes(10));
        assert!(fixture.message_tracker.is_id_tracked("2"));
    }
}
