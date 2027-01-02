// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/borealis/infra/transition.h`.
//!
//! The C++ class is a template with one pure virtual method, `Start`. Here
//! that method is the trait [`TransitionStart`], and [`Transition`] holds it
//! with the completion state. `Succeed` and `Fail` post the callback to the
//! task queue of the transition, as the C++ posts it to the current sequence.

use chromium_base::task::TaskQueue;

/// The result of a transition: the final state, or the error state.
pub type TransitionResult<T, E> = Result<Box<T>, E>;

/// The callback of a transition, run once with its result.
pub type OnCompleteCallback<T, E> = Box<dyn FnOnce(TransitionResult<T, E>)>;

/// `Transition::Start`: the work of one transition. The implementation must
/// call `Succeed` or `Fail` on `completion` as the last thing it does.
pub trait TransitionStart<S, T, E> {
    /// Begins the work with the initial state, which the transition owns.
    fn start(&mut self, start_instance: Box<S>, completion: &mut Completion<T, E>);
}

/// The completion state of a transition: its callback, and the queue that the
/// callback is posted to.
pub struct Completion<T, E> {
    /// `callback_`: taken by the first completion.
    callback: Option<OnCompleteCallback<T, E>>,
    /// The queue of the sequence that the transition runs on.
    task_queue: TaskQueue,
}

impl<T: 'static, E: 'static> Completion<T, E> {
    /// `Succeed`: posts the callback with the final state. Does nothing if the
    /// transition has already completed.
    pub fn succeed(&mut self, terminating_instance: Box<T>) {
        let Some(callback) = self.callback.take() else {
            return;
        };
        self.task_queue
            .post(move || callback(Ok(terminating_instance)));
    }

    /// `Fail`: posts the callback with `error`. Does nothing if the transition
    /// has already completed.
    pub fn fail(&mut self, error: E) {
        let Some(callback) = self.callback.take() else {
            return;
        };
        self.task_queue.post(move || callback(Err(error)));
    }
}

/// `borealis::Transition`: runs a `TransitionStart` once, with a callback.
pub struct Transition<S, T, E, B: TransitionStart<S, T, E>> {
    /// The work of the transition.
    behavior: B,
    /// The completion state.
    completion: Completion<T, E>,
    _initial: std::marker::PhantomData<S>,
}

impl<S, T: 'static, E: 'static, B: TransitionStart<S, T, E>> Transition<S, T, E, B> {
    /// Creates a transition with `behavior`, whose callbacks are posted to
    /// `task_queue`.
    #[must_use]
    pub fn new(behavior: B, task_queue: TaskQueue) -> Self {
        Self {
            behavior,
            completion: Completion {
                callback: None,
                task_queue,
            },
            _initial: std::marker::PhantomData,
        }
    }

    /// `Begin`: gives the transition the initial state, and the callback that
    /// receives the result. The work starts at once.
    pub fn begin(&mut self, start_instance: Box<S>, callback: OnCompleteCallback<T, E>) {
        self.completion.callback = Some(callback);
        self.behavior.start(start_instance, &mut self.completion);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Parses a string into an integer, as the test transition of the C++ does.
    struct ParseIntTransition;

    impl TransitionStart<String, i32, bool> for ParseIntTransition {
        fn start(&mut self, start_instance: Box<String>, completion: &mut Completion<i32, bool>) {
            match start_instance.parse::<i32>() {
                Ok(value) => completion.succeed(Box::new(value)),
                Err(_) => completion.fail(false),
            }
        }
    }

    /// Fails and then succeeds, so that the callback must run once.
    struct MultiCompletionTransition;

    impl TransitionStart<String, String, String> for MultiCompletionTransition {
        fn start(
            &mut self,
            _start_instance: Box<String>,
            completion: &mut Completion<String, String>,
        ) {
            completion.fail("foo".to_string());
            completion.succeed(Box::new("bar".to_string()));
        }
    }

    type Recorded<T, E> = Rc<RefCell<Vec<TransitionResult<T, E>>>>;

    fn recorder<T: 'static, E: 'static>() -> (Recorded<T, E>, OnCompleteCallback<T, E>) {
        let results: Recorded<T, E> = Rc::new(RefCell::new(Vec::new()));
        let sink = results.clone();
        (
            results,
            Box::new(move |result| sink.borrow_mut().push(result)),
        )
    }

    #[test]
    fn transition_can_transform_input_to_output() {
        let queue = TaskQueue::default();
        let mut transition = Transition::new(ParseIntTransition, queue.clone());
        let (results, callback) = recorder();
        transition.begin(Box::new("12345".to_string()), callback);
        queue.run_until_idle();
        let results = results.borrow();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].as_ref().map(|value| **value), Ok(12345));
    }

    #[test]
    fn transition_can_fail() {
        let queue = TaskQueue::default();
        let mut transition = Transition::new(ParseIntTransition, queue.clone());
        let (results, callback) = recorder();
        transition.begin(Box::new("not a number".to_string()), callback);
        queue.run_until_idle();
        let results = results.borrow();
        assert_eq!(results.len(), 1);
        assert!(results[0].is_err());
    }

    #[test]
    fn multiple_completion_fires_callback_once() {
        let queue = TaskQueue::default();
        let mut transition = Transition::new(MultiCompletionTransition, queue.clone());
        let (results, callback) = recorder();
        transition.begin(Box::new(String::new()), callback);
        queue.run_until_idle();
        let results = results.borrow();
        // The transition completes twice but only the first one is used.
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].as_ref().err().map(String::as_str), Some("foo"));
    }

    #[test]
    fn callback_is_not_run_before_the_queue_runs() {
        let queue = TaskQueue::default();
        let mut transition = Transition::new(ParseIntTransition, queue.clone());
        let (results, callback) = recorder();
        transition.begin(Box::new("7".to_string()), callback);
        assert!(results.borrow().is_empty());
        queue.run_until_idle();
        assert_eq!(results.borrow().len(), 1);
    }
}
