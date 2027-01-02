// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/task_runner_context.h`.
//!
//! The C++ class is a base class: a context is a heap object that runs a chain
//! of actions on a sequenced task runner, and deletes itself when it responds
//! to its caller. Here the context is a value of a type `T` that implements
//! [`TaskRunnerContextImpl`]. `T` holds a [`TaskRunnerContext`] as its state.
//! [`start`] moves the value into an `Arc<Mutex<T>>`, and the actions of the
//! chain hold that `Arc`. The context ends when its response has been sent,
//! which drops the reference that the context keeps to itself.
//!
//! The C++ checks that the calls come from the sequence
//! (`SequenceChecker`) are not ported. Every action runs on the sequence, so
//! nothing needs checking.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chromium_base::time::TimeDelta;

use crate::sequenced_runner::SequencedTaskRunner;

/// A callback that receives the response of a context.
pub type ResponseCallback<R> = Box<dyn FnOnce(R) + Send + 'static>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The state of a context: its response callback, the sequence it runs on,
/// and the reference that keeps it alive until it responds.
pub struct TaskRunnerContext<T, R> {
    // Taken when the context responds.
    callback: Option<ResponseCallback<R>>,
    task_runner: Arc<SequencedTaskRunner>,
    // The context keeps itself alive until it responds, as the C++ actions
    // keep their `this` until `delete this`.
    self_ref: Option<Arc<Mutex<T>>>,
}

impl<T: Send + 'static, R: Send + 'static> TaskRunnerContext<T, R> {
    /// Creates the state of a context that responds to `callback` and runs on
    /// `task_runner`.
    pub fn new(callback: ResponseCallback<R>, task_runner: Arc<SequencedTaskRunner>) -> Self {
        Self {
            callback: Some(callback),
            task_runner,
            self_ref: None,
        }
    }

    /// `Schedule`: runs `action` on the context, after the actions that are
    /// already queued. Does nothing once the context has responded.
    pub fn schedule(&self, action: impl FnOnce(&mut T) + Send + 'static) {
        if let Some(me) = self.self_ref.clone() {
            self.task_runner.post_task(move || {
                let mut context = lock(&me);
                action(&mut context);
            });
        }
    }

    /// `ScheduleAfter`: runs `action` on the context after `delay`. Does
    /// nothing once the context has responded.
    pub fn schedule_after(&self, delay: TimeDelta, action: impl FnOnce(&mut T) + Send + 'static) {
        if let Some(me) = self.self_ref.clone() {
            let micros = delay.in_micros().max(0) as u64;
            self.task_runner
                .post_delayed_task(Duration::from_micros(micros), move || {
                    let mut context = lock(&me);
                    action(&mut context);
                });
        }
    }

    /// Returns a reference to the context, to be passed to a callback that
    /// runs on another thread. `None` once the context has responded.
    pub fn self_handle(&self) -> Option<Arc<Mutex<T>>> {
        self.self_ref.clone()
    }

    /// The sequence that the context runs on.
    pub fn task_runner(&self) -> &Arc<SequencedTaskRunner> {
        &self.task_runner
    }
}

impl<T, R> Drop for TaskRunnerContext<T, R> {
    fn drop(&mut self) {
        assert!(
            self.callback.is_none(),
            "Deleted without responding to the caller"
        );
    }
}

/// The virtual methods of the C++ `TaskRunnerContext`, and its `Response`.
pub trait TaskRunnerContextImpl: Send + Sized + 'static {
    /// The type of the response (`ResponseType`).
    type Response: Send + 'static;

    /// The state of the context.
    fn state(&self) -> &TaskRunnerContext<Self, Self::Response>;

    /// The state of the context, for writing.
    fn state_mut(&mut self) -> &mut TaskRunnerContext<Self, Self::Response>;

    /// `OnStart`: the first action, which runs on the sequence.
    fn on_start(&mut self);

    /// `OnCompletion`: called with the response before it is sent.
    fn on_completion(&mut self, _result: &Self::Response) {}

    /// `Response`: sends `result` to the caller, and ends the context. The
    /// callback runs before the context drops its reference to itself.
    ///
    /// # Panics
    ///
    /// Panics if the context has already responded.
    fn response(&mut self, result: Self::Response) {
        self.on_completion(&result);
        let Some(callback) = self.state_mut().callback.take() else {
            panic!("Already responded");
        };
        callback(result);
        // The context is deleted after the callback, as in C++.
        self.state_mut().self_ref = None;
    }

    /// `Schedule`, for the actions of the context.
    fn schedule(&self, action: impl FnOnce(&mut Self) + Send + 'static) {
        self.state().schedule(action);
    }

    /// `ScheduleAfter`, for the actions of the context.
    fn schedule_after(&self, delay: TimeDelta, action: impl FnOnce(&mut Self) + Send + 'static) {
        self.state().schedule_after(delay, action);
    }
}

/// `Start<ContextType>(args...)`: runs the first action of `context` on its
/// sequence. The context is moved to the heap, and it stays alive until it
/// responds.
pub fn start<T: TaskRunnerContextImpl>(context: T) {
    let task_runner = Arc::clone(context.state().task_runner());
    let shared = Arc::new(Mutex::new(context));
    lock(&shared).state_mut().self_ref = Some(Arc::clone(&shared));
    task_runner.post_task(move || {
        let mut context = lock(&shared);
        context.on_start();
    });
}
