// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/unexportable_keys/background_task_impl.h`.
//!
//! The C++ `base::WeakPtr` of the task is a `Weak` of the shared state here.
//! A task whose owner is gone does nothing when its result arrives, as in C++.
//! The C++ `base::OnceCallback::IsCancelled` is the `is_cancelled` check of
//! [`Reply`], which the caller gives, since a Rust closure cannot report it.
//! The `base::ElapsedTimer`s read the [`Clock`] that is given.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::{Clock, TimeDelta, TimeTicks};

use crate::background_task::{
    BackgroundTask, BackgroundTaskStatus, OnCompleteCallback, SequencedTaskRunner,
};
use components_download_s1::background_task_type::BackgroundTaskType;
use components_prefs_s1::background_task_priority::BackgroundTaskPriority;

/// The reply callback of a task, and its cancellation check.
pub struct Reply<T> {
    /// The callback that receives the result.
    pub callback: Box<dyn FnOnce(T)>,
    /// `base::OnceCallback::IsCancelled`: whether the reply is no longer wanted.
    pub is_cancelled: Box<dyn Fn() -> bool>,
}

/// The `PreReplyCallback`: it gets the result and the number of retries, just
/// before the reply.
pub type PreReplyCallback<T> = Box<dyn FnOnce(&T, usize)>;

/// `BackgroundTaskImpl<T>::ShouldRetryBasedOnResult`. The C++ default returns
/// false, and subclasses override it.
pub type ShouldRetryBasedOnResult<T> = Box<dyn Fn(&T) -> bool>;

/// The slot where a background run leaves its result for the reply.
type ResultSlot<T> = Rc<RefCell<Option<T>>>;

/// The state that the tasks of a posted run share. It is kept alive by the
/// task, and the replies hold it weakly.
struct Inner<T> {
    task: Rc<dyn Fn() -> T>,
    reply: RefCell<Option<Reply<T>>>,
    pre_reply: RefCell<Option<PreReplyCallback<T>>>,
    should_retry_based_on_result: ShouldRetryBasedOnResult<T>,
    clock: Rc<dyn Clock>,
    retries: Cell<usize>,
    result: RefCell<Option<T>>,
    priority: BackgroundTaskPriority,
    task_type: BackgroundTaskType,
    max_retries: usize,
    scheduled_timer_start: Cell<Option<TimeTicks>>,
    run_timer_start: Cell<Option<TimeTicks>>,
}

/// `unexportable_keys::internal::BackgroundTaskImpl<T>`.
pub struct BackgroundTaskImpl<T: 'static> {
    inner: Rc<Inner<T>>,
}

impl<T: 'static> BackgroundTaskImpl<T> {
    /// `task` runs on the background sequence and returns the value. `reply`
    /// gets that value on the posting sequence. `pre_reply` runs just before
    /// `reply`, if given. The C++ `DCHECK`s that `task` and `reply` are set.
    pub fn new(
        clock: Rc<dyn Clock>,
        task: Rc<dyn Fn() -> T>,
        reply: Reply<T>,
        pre_reply: Option<PreReplyCallback<T>>,
        priority: BackgroundTaskPriority,
        task_type: BackgroundTaskType,
        max_retries: usize,
    ) -> Self {
        let scheduled_timer_start = clock.now_ticks();
        Self {
            inner: Rc::new(Inner {
                task,
                reply: RefCell::new(Some(reply)),
                pre_reply: RefCell::new(pre_reply),
                should_retry_based_on_result: Box::new(|_| false),
                clock,
                retries: Cell::new(0),
                result: RefCell::new(None),
                priority,
                task_type,
                max_retries,
                scheduled_timer_start: Cell::new(Some(scheduled_timer_start)),
                run_timer_start: Cell::new(None),
            }),
        }
    }

    /// Sets the `ShouldRetryBasedOnResult` of a subclass of the C++ template.
    pub fn with_should_retry_based_on_result(
        mut self,
        should_retry: ShouldRetryBasedOnResult<T>,
    ) -> Self {
        if let Some(inner) = Rc::get_mut(&mut self.inner) {
            inner.should_retry_based_on_result = should_retry;
        }
        self
    }

    /// `OnTaskComplete`: stores the result, and runs `on_complete` with this
    /// task. Does nothing if the task has been dropped.
    fn on_task_complete(
        weak: &Weak<Inner<T>>,
        result: T,
        on_complete_callback: OnCompleteCallback,
    ) {
        let Some(inner) = weak.upgrade() else {
            return;
        };
        *inner.result.borrow_mut() = Some(result);
        let task = BackgroundTaskImpl {
            inner: Rc::clone(&inner),
        };
        on_complete_callback(&task);
        // `this` might be destroyed after running the callback.
    }

    fn elapsed_since(start: Option<TimeTicks>, now: TimeTicks) -> Option<TimeDelta> {
        start.map(|start| now - start)
    }
}

impl<T: 'static> BackgroundTask for BackgroundTaskImpl<T> {
    fn run(
        &self,
        background_task_runner: &dyn SequencedTaskRunner,
        on_complete_callback: OnCompleteCallback,
    ) {
        assert!(
            self.inner.result.borrow().is_none(),
            "CHECK(!result_.has_value()) failed"
        );
        self.inner
            .run_timer_start
            .set(Some(self.inner.clock.now_ticks()));
        let slot: ResultSlot<T> = Rc::new(RefCell::new(None));
        let task_slot = Rc::clone(&slot);
        let task = Rc::clone(&self.inner.task);
        let weak = Rc::downgrade(&self.inner);
        background_task_runner.post_task_and_reply(
            Box::new(move || {
                let value = task();
                *task_slot.borrow_mut() = Some(value);
            }),
            Box::new(move || {
                let value = slot.borrow_mut().take();
                if let Some(value) = value {
                    BackgroundTaskImpl::on_task_complete(&weak, value, on_complete_callback);
                }
            }),
        );
    }

    fn reply_with_result(&self) {
        let result = self.inner.result.borrow_mut().take();
        let Some(result) = result else {
            panic!("CHECK(result_.has_value()) failed");
        };
        // The borrow ends before the callback runs, so that the callback may
        // look at this task again.
        let pre_reply = self.inner.pre_reply.borrow_mut().take();
        if let Some(pre_reply) = pre_reply {
            pre_reply(&result, self.inner.retries.get());
        }
        let reply = self.inner.reply.borrow_mut().take();
        if let Some(reply) = reply {
            (reply.callback)(result);
        }
    }

    fn reset_state_before_retry(&self) {
        *self.inner.result.borrow_mut() = None;
        self.inner.run_timer_start.set(None);
        self.inner
            .scheduled_timer_start
            .set(Some(self.inner.clock.now_ticks()));
        self.inner.retries.set(self.inner.retries.get() + 1);
    }

    fn get_status(&self) -> BackgroundTaskStatus {
        if self.inner.run_timer_start.get().is_some() {
            // `run_timer_` is started just before posting the task.
            return BackgroundTaskStatus::Posted;
        }
        let is_cancelled = self
            .inner
            .reply
            .borrow()
            .as_ref()
            .is_none_or(|reply| (reply.is_cancelled)());
        if is_cancelled {
            BackgroundTaskStatus::Canceled
        } else {
            BackgroundTaskStatus::Pending
        }
    }

    fn get_priority(&self) -> BackgroundTaskPriority {
        self.inner.priority
    }

    fn get_type(&self) -> BackgroundTaskType {
        self.inner.task_type
    }

    fn get_elapsed_time_since_scheduled(&self) -> TimeDelta {
        let start = self.inner.scheduled_timer_start.get();
        assert!(
            start.is_some(),
            "CHECK(scheduled_timer_.has_value()) failed"
        );
        BackgroundTaskImpl::<T>::elapsed_since(start, self.inner.clock.now_ticks())
            .unwrap_or_default()
    }

    fn get_elapsed_time_since_run(&self) -> Option<TimeDelta> {
        BackgroundTaskImpl::<T>::elapsed_since(
            self.inner.run_timer_start.get(),
            self.inner.clock.now_ticks(),
        )
    }

    fn get_retry_count(&self) -> usize {
        self.inner.retries.get()
    }

    fn should_retry(&self) -> bool {
        let result = self.inner.result.borrow();
        let Some(result) = result.as_ref() else {
            panic!("CHECK(result_.has_value()) failed");
        };
        let not_cancelled = self
            .inner
            .reply
            .borrow()
            .as_ref()
            .is_some_and(|reply| !(reply.is_cancelled)());
        not_cancelled
            && self.inner.retries.get() < self.inner.max_retries
            && (self.inner.should_retry_based_on_result)(result)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use chromium_base::time::{TestClock, TimeDelta};

    use super::*;

    type ReplyQueue = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

    /// Runs the task at once on this thread, and queues the reply. The queue
    /// runs the replies, as the posting sequence would.
    struct QueueRunner {
        replies: ReplyQueue,
    }

    impl SequencedTaskRunner for QueueRunner {
        fn post_task_and_reply(&self, task: Box<dyn FnOnce()>, reply: Box<dyn FnOnce()>) {
            task();
            self.replies.borrow_mut().push_back(reply);
        }
    }

    fn run_replies(replies: &ReplyQueue) {
        loop {
            let next = replies.borrow_mut().pop_front();
            match next {
                Some(reply) => reply(),
                None => break,
            }
        }
    }

    fn clock() -> TestClock {
        TestClock::default()
    }

    #[test]
    fn run_replies_and_reports_the_status() {
        let clock = clock();
        let value = Rc::new(Cell::new(0));
        let sink = Rc::clone(&value);
        let task = BackgroundTaskImpl::new(
            Rc::new(clock.clone()),
            Rc::new(|| 42),
            Reply {
                callback: Box::new(move |result: i32| sink.set(result)),
                is_cancelled: Box::new(|| false),
            },
            None,
            BackgroundTaskPriority::kBestEffort,
            BackgroundTaskType::Sign,
            0,
        );
        assert_eq!(BackgroundTaskStatus::Pending, task.get_status());
        assert_eq!(None, task.get_elapsed_time_since_run());

        let replies = Rc::new(RefCell::new(VecDeque::new()));
        let runner = QueueRunner {
            replies: Rc::clone(&replies),
        };
        let completed = Rc::new(Cell::new(false));
        let completed_sink = Rc::clone(&completed);
        task.run(
            &runner,
            Box::new(move |task: &dyn BackgroundTask| {
                completed_sink.set(true);
                assert!(!task.should_retry());
                task.reply_with_result();
            }),
        );
        assert_eq!(BackgroundTaskStatus::Posted, task.get_status());
        run_replies(&replies);
        assert!(completed.get());
        assert_eq!(42, value.get());
        assert_eq!(BackgroundTaskPriority::kBestEffort, task.get_priority());
        assert_eq!(BackgroundTaskType::Sign, task.get_type());
    }

    #[test]
    fn retries_while_the_result_asks_for_it() {
        let clock = clock();
        let attempts = Rc::new(Cell::new(0));
        let attempts_in_task = Rc::clone(&attempts);
        let replies = Rc::new(RefCell::new(VecDeque::new()));
        let runner = QueueRunner {
            replies: Rc::clone(&replies),
        };
        let pre_reply_retries = Rc::new(Cell::new(None));
        let pre_reply_sink = Rc::clone(&pre_reply_retries);
        let task = BackgroundTaskImpl::new(
            Rc::new(clock.clone()),
            Rc::new(move || {
                attempts_in_task.set(attempts_in_task.get() + 1);
                attempts_in_task.get()
            }),
            Reply {
                callback: Box::new(|_: i32| {}),
                is_cancelled: Box::new(|| false),
            },
            Some(Box::new(move |_: &i32, retries| {
                pre_reply_sink.set(Some(retries))
            })),
            BackgroundTaskPriority::kUserVisible,
            BackgroundTaskType::GenerateKey,
            2,
        )
        .with_should_retry_based_on_result(Box::new(|result: &i32| *result < 10));
        for expected_retries in 0..3 {
            task.run(
                &runner,
                Box::new(|task: &dyn BackgroundTask| {
                    if !task.should_retry() {
                        task.reply_with_result();
                    }
                }),
            );
            run_replies(&replies);
            if task.get_retry_count() < 2 {
                assert_eq!(expected_retries, task.get_retry_count());
                task.reset_state_before_retry();
            }
        }
        // Two retries, then the reply with the retry count.
        assert_eq!(3, attempts.get());
        assert_eq!(Some(2), pre_reply_retries.get());
    }

    #[test]
    fn elapsed_times_use_the_clock() {
        let clock = clock();
        let task = BackgroundTaskImpl::new(
            Rc::new(clock.clone()),
            Rc::new(|| 1),
            Reply {
                callback: Box::new(|_: i32| {}),
                is_cancelled: Box::new(|| false),
            },
            None,
            BackgroundTaskPriority::kBestEffort,
            BackgroundTaskType::Sign,
            0,
        );
        clock.advance(TimeDelta::from_secs(5));
        assert_eq!(
            TimeDelta::from_secs(5),
            task.get_elapsed_time_since_scheduled()
        );
    }

    #[test]
    fn a_cancelled_reply_is_reported_and_not_retried() {
        let clock = clock();
        let cancelled = Rc::new(Cell::new(true));
        let cancelled_check = Rc::clone(&cancelled);
        let task = BackgroundTaskImpl::new(
            Rc::new(clock),
            Rc::new(|| 1),
            Reply {
                callback: Box::new(|_: i32| {}),
                is_cancelled: Box::new(move || cancelled_check.get()),
            },
            None,
            BackgroundTaskPriority::kBestEffort,
            BackgroundTaskType::Sign,
            5,
        )
        .with_should_retry_based_on_result(Box::new(|_: &i32| true));
        assert_eq!(BackgroundTaskStatus::Canceled, task.get_status());
        let replies = Rc::new(RefCell::new(VecDeque::new()));
        let runner = QueueRunner {
            replies: Rc::clone(&replies),
        };
        task.run(&runner, Box::new(|_: &dyn BackgroundTask| {}));
        run_replies(&replies);
        assert!(!task.should_retry());
    }
}
