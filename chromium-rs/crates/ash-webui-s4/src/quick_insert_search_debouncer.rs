// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_insert/search/quick_insert_search_debouncer.{h,cc}`: runs a search
//! once no other search was requested for a delay.
//!
//! The C++ class owns a `base::OneShotTimer` on the current sequence. Here the
//! timer is a delayed task of a [`TaskQueue`] that the caller supplies.

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// Debounces search requests: only the last request within `delay` runs.
pub struct QuickInsertSearchDebouncer {
    delay: TimeDelta,
    queue: TaskQueue,
    /// The task of the timer, if one was started.
    timer: Option<TaskId>,
}

impl QuickInsertSearchDebouncer {
    /// `QuickInsertSearchDebouncer(delay)`. The timer runs on `queue`.
    pub fn new(delay: TimeDelta, queue: TaskQueue) -> Self {
        Self {
            delay,
            queue,
            timer: None,
        }
    }

    /// Requests that `search` runs if there are no other calls to
    /// `request_search` within the delay given to the constructor. A new request
    /// replaces the previous one, which does not run.
    pub fn request_search(&mut self, search: impl FnOnce() + 'static) {
        if let Some(previous) = self.timer.take() {
            self.queue.cancel(previous);
        }
        self.timer = Some(self.queue.post_delayed(self.delay, search));
    }

    /// True while a search is requested and has not run yet.
    pub fn is_search_pending(&self) -> bool {
        self.timer.is_some_and(|id| self.queue.is_pending(id))
    }
}

impl Drop for QuickInsertSearchDebouncer {
    fn drop(&mut self) {
        // Like the destructor of `base::OneShotTimer`: a pending search does not
        // run after the debouncer is gone.
        if let Some(id) = self.timer.take() {
            self.queue.cancel(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;

    use super::*;

    fn milliseconds(ms: i64) -> TimeDelta {
        TimeDelta::from_millis(ms)
    }

    /// A search that sets a flag when it runs, like `TestFuture<void>`.
    fn search_future() -> (impl FnOnce() + 'static, Rc<Cell<bool>>) {
        let ready = Rc::new(Cell::new(false));
        let ready_in_search = Rc::clone(&ready);
        (move || ready_in_search.set(true), ready)
    }

    #[test]
    fn request_search_does_not_trigger_search_until_delay() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        debouncer.request_search(search);
        queue.fast_forward_by(milliseconds(99));

        assert!(!ready.get());
    }

    #[test]
    fn request_search_triggers_search_after_delay() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        debouncer.request_search(search);
        queue.fast_forward_by(milliseconds(100));

        assert!(ready.get());
    }

    #[test]
    fn new_request_search_cancels_previous_request() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let (second_search, second_ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        debouncer.request_search(search);
        queue.fast_forward_by(milliseconds(99));
        debouncer.request_search(second_search);
        queue.fast_forward_by(milliseconds(99));

        assert!(!ready.get());
        assert!(!second_ready.get());
    }

    #[test]
    fn new_request_search_triggers_search_after_delay() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let (second_search, second_ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        debouncer.request_search(search);
        queue.fast_forward_by(milliseconds(99));
        debouncer.request_search(second_search);
        queue.fast_forward_by(milliseconds(100));

        assert!(!ready.get());
        assert!(second_ready.get());
    }

    #[test]
    fn is_search_pending_until_the_search_runs() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        assert!(!debouncer.is_search_pending());
        debouncer.request_search(search);
        assert!(debouncer.is_search_pending());
        queue.fast_forward_by(milliseconds(100));
        assert!(ready.get());
        assert!(!debouncer.is_search_pending());
    }

    #[test]
    fn dropping_the_debouncer_cancels_the_pending_search() {
        let queue = TaskQueue::default();
        let (search, ready) = search_future();
        let mut debouncer = QuickInsertSearchDebouncer::new(milliseconds(100), queue.clone());

        debouncer.request_search(search);
        drop(debouncer);
        queue.fast_forward_by(milliseconds(100));

        assert!(!ready.get());
    }
}
