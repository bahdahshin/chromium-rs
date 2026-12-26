// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form_prediction_waiter.h`
//! and `.cc`.
//!
//! The C++ timer runs on the current sequence. This port runs it on the
//! [`TaskQueue`] given to [`PasswordFormPredictionWaiter::new`]. The client is
//! owned elsewhere, and the C++ holds a raw pointer to it. This port holds a
//! weak reference, so a client that has been dropped gets no more calls. The
//! metrics go to the [`Histograms`] given to `new`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `kMaxFillingDelayForAsyncPredictions`.
pub const MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS: TimeDelta = TimeDelta::from_millis(500);

/// The histogram that records `WaitResult`.
const WAIT_RESULT_HISTOGRAM: &str = "PasswordManager.PredictionWaitResult";

/// `PasswordFormPredictionWaiter::Client`.
pub trait PasswordFormPredictionWaiterClient {
    /// All the awaited tasks completed, or the timeout expired and then they did.
    fn on_wait_completed(&mut self);
    /// The timeout expired.
    fn on_timeout(&mut self);
}

/// `PasswordFormPredictionWaiter::WaitResult`. Used in metrics, so the values
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WaitResult {
    NoTimeout = 0,
    TimeoutWaitingForOneClosure = 1,
    TimeoutWaitingForTwoOrMoreClosures = 2,
}

impl WaitResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TimeoutWaitingForTwoOrMoreClosures;
}

struct State {
    client: Weak<RefCell<dyn PasswordFormPredictionWaiterClient>>,
    queue: TaskQueue,
    histograms: Histograms,
    /// The running timer, if any.
    timer: Option<TaskId>,
    /// The number of closures that were issued and not yet run.
    outstanding_closures: i32,
    /// Changed by `reset` and when the wait completes. Closures issued before a
    /// change are then ignored, as `InvalidateWeakPtrs` makes them do in C++.
    weak_generation: u64,
}

impl State {
    fn timer_is_running(&self) -> bool {
        self.timer.is_some_and(|id| self.queue.is_pending(id))
    }
}

/// `PasswordFormPredictionWaiter`: waits for the closures it issued to run, or
/// for a timeout, and then tells its client.
pub struct PasswordFormPredictionWaiter {
    state: Rc<RefCell<State>>,
}

impl PasswordFormPredictionWaiter {
    /// Creates a waiter for `client`, which must be kept alive by its owner.
    pub fn new(
        client: Weak<RefCell<dyn PasswordFormPredictionWaiterClient>>,
        queue: TaskQueue,
        histograms: Histograms,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                client,
                queue,
                histograms,
                timer: None,
                outstanding_closures: 0,
                weak_generation: 0,
            })),
        }
    }

    /// Starts the timer. A running timer is replaced.
    pub fn start_timer(&self) {
        let weak = Rc::downgrade(&self.state);
        let mut state = self.state.borrow_mut();
        if let Some(old) = state.timer.take() {
            state.queue.cancel(old);
        }
        let id = state
            .queue
            .post_delayed(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS, move || {
                if let Some(state) = weak.upgrade() {
                    on_timeout(&state);
                }
            });
        state.timer = Some(id);
    }

    /// Resets the timer and the number of outstanding closures.
    pub fn reset(&self) {
        let (queue, timer) = {
            let mut state = self.state.borrow_mut();
            state.weak_generation += 1;
            state.outstanding_closures = 0;
            (state.queue.clone(), state.timer.take())
        };
        if let Some(id) = timer {
            queue.cancel(id);
        }
    }

    /// Returns whether the waiter is currently active and waiting.
    pub fn is_active(&self) -> bool {
        self.state.borrow().timer_is_running()
    }

    /// Issues a new closure that should be invoked when a task is completed. When
    /// the timer is active, all issued closures have to be invoked before the
    /// client's `on_wait_completed` is called. If the timer has expired or has not
    /// been set, then any single closure invocation results in a call to
    /// `on_wait_completed`.
    pub fn create_closure(&self) -> Box<dyn FnOnce()> {
        let (weak, generation) = {
            let mut state = self.state.borrow_mut();
            state.outstanding_closures += 1;
            (Rc::downgrade(&self.state), state.weak_generation)
        };
        Box::new(move || {
            if let Some(state) = weak.upgrade() {
                let current = state.borrow().weak_generation;
                if current == generation {
                    on_closure_complete(&state);
                }
            }
        })
    }
}

fn record_wait_result(histograms: &Histograms, result: WaitResult) {
    histograms.record(WAIT_RESULT_HISTOGRAM, result as i64);
}

/// `PasswordFormPredictionWaiter::OnTimeout`.
fn on_timeout(state: &RefCell<State>) {
    let client = {
        let state = state.borrow();
        let result = if state.outstanding_closures > 1 {
            WaitResult::TimeoutWaitingForTwoOrMoreClosures
        } else {
            WaitResult::TimeoutWaitingForOneClosure
        };
        record_wait_result(&state.histograms, result);
        // The barrier remains active. `on_wait_completed` is still called if the
        // closures complete after the timeout.
        state.client.clone()
    };
    if let Some(client) = client.upgrade() {
        client.borrow_mut().on_timeout();
    }
}

/// `PasswordFormPredictionWaiter::OnClosureComplete`.
fn on_closure_complete(state: &RefCell<State>) {
    let (client, notify) = {
        let mut state = state.borrow_mut();
        debug_assert!(state.outstanding_closures > 0);
        state.outstanding_closures -= 1;
        let notify = if state.outstanding_closures == 0 {
            record_wait_result(&state.histograms, WaitResult::NoTimeout);
            state.weak_generation += 1;
            if let Some(id) = state.timer.take() {
                state.queue.cancel(id);
            }
            true
        } else {
            // If the timer has already expired, this notifies the client even when
            // other closures are outstanding. That is why this does not use a
            // barrier closure.
            !state.timer_is_running()
        };
        (state.client.clone(), notify)
    };
    if notify {
        if let Some(client) = client.upgrade() {
            client.borrow_mut().on_wait_completed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct WaiterClient {
        wait_completed_count: i32,
        timed_out: bool,
    }

    impl PasswordFormPredictionWaiterClient for WaiterClient {
        fn on_wait_completed(&mut self) {
            self.wait_completed_count += 1;
        }

        fn on_timeout(&mut self) {
            self.timed_out = true;
        }
    }

    struct Fixture {
        queue: TaskQueue,
        histograms: Histograms,
        client: Rc<RefCell<WaiterClient>>,
        waiter: PasswordFormPredictionWaiter,
    }

    fn fixture() -> Fixture {
        let queue = TaskQueue::default();
        let histograms = Histograms::default();
        let client = Rc::new(RefCell::new(WaiterClient::default()));
        let dyn_client: Rc<RefCell<dyn PasswordFormPredictionWaiterClient>> = client.clone();
        let waiter = PasswordFormPredictionWaiter::new(
            Rc::downgrade(&dyn_client),
            queue.clone(),
            histograms.clone(),
        );
        Fixture {
            queue,
            histograms,
            client,
            waiter,
        }
    }

    fn timed_out(client: &Rc<RefCell<WaiterClient>>) -> bool {
        client.borrow().timed_out
    }

    fn completed(client: &Rc<RefCell<WaiterClient>>) -> i32 {
        client.borrow().wait_completed_count
    }

    #[test]
    fn wait_completed_on_timeout() {
        let f = fixture();
        f.waiter.start_timer();
        assert!(f.waiter.is_active());
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(!f.waiter.is_active());
        assert!(timed_out(&f.client));
    }

    #[test]
    fn reset() {
        let f = fixture();
        f.waiter.start_timer();
        let closure = f.waiter.create_closure();
        assert!(f.waiter.is_active());
        f.waiter.reset();
        assert!(!f.waiter.is_active());
        closure();
        // No calls happen to the client.
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(!timed_out(&f.client));
        assert_eq!(completed(&f.client), 0);
    }

    #[test]
    fn wait_completed_on_timeout_with_outstanding_callback() {
        let f = fixture();
        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        let _closure2 = f.waiter.create_closure();
        closure1();
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert_eq!(completed(&f.client), 0);
        assert!(timed_out(&f.client));
    }

    #[test]
    fn wait_completed_on_single_callback() {
        let f = fixture();
        let closure1 = f.waiter.create_closure();
        closure1();
        assert_eq!(completed(&f.client), 1);
        assert!(!timed_out(&f.client));
    }

    #[test]
    fn wait_completed_on_multiple_callbacks() {
        let f = fixture();
        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        let closure2 = f.waiter.create_closure();
        let closure3 = f.waiter.create_closure();
        closure1();
        closure2();
        closure3();
        assert!(!f.waiter.is_active());
        assert_eq!(completed(&f.client), 1);
        assert!(!timed_out(&f.client));
    }

    #[test]
    fn wait_completed_on_timeout_and_callback_completion() {
        let f = fixture();
        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(!f.waiter.is_active());
        assert!(timed_out(&f.client));
        assert_eq!(completed(&f.client), 0);
        closure1();
        assert_eq!(completed(&f.client), 1);
    }

    #[test]
    fn multiple_waits_completed_on_timeout_and_callback_completion() {
        let f = fixture();
        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        let closure2 = f.waiter.create_closure();
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(timed_out(&f.client));
        assert_eq!(completed(&f.client), 0);
        closure1();
        closure2();
        assert_eq!(completed(&f.client), 2);
    }

    #[test]
    fn wait_result_metrics_emitted() {
        let f = fixture();
        // Each block records one sample, as the C++ histogram tester does.
        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        let closure2 = f.waiter.create_closure();
        closure1();
        closure2();
        assert_eq!(f.histograms.samples(WAIT_RESULT_HISTOGRAM), vec![0]);
        f.waiter.reset();
        f.client.borrow_mut().wait_completed_count = 0;
        f.client.borrow_mut().timed_out = false;

        f.waiter.start_timer();
        let closure1 = f.waiter.create_closure();
        let _closure2 = f.waiter.create_closure();
        closure1();
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(timed_out(&f.client));
        assert_eq!(f.histograms.samples(WAIT_RESULT_HISTOGRAM), vec![0, 1]);
        f.waiter.reset();
        f.client.borrow_mut().timed_out = false;

        f.waiter.start_timer();
        let _closure1 = f.waiter.create_closure();
        let _closure2 = f.waiter.create_closure();
        f.queue
            .fast_forward_by(MAX_FILLING_DELAY_FOR_ASYNC_PREDICTIONS);
        assert!(timed_out(&f.client));
        assert_eq!(f.histograms.samples(WAIT_RESULT_HISTOGRAM), vec![0, 1, 2]);
    }
}
