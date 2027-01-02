// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/guest_os/infra/cached_callback.h.
//!
//! `CachedCallback` builds one object of type `T` on first use and hands it out
//! to every caller. Callers that arrive while the object is being built are
//! queued and answered together, in the order that the C++ `Finish` loop runs
//! them (last queued first).
//!
//! The C++ hands out `T*`, and `Invalidate` returns a `unique_ptr<T>`. Here
//! both use `Rc<T>`: an object that a caller still holds after `invalidate`
//! stays alive until that caller drops it.
//!
//! The C++ `virtual Build` is the [`Builder`] trait. The build may finish
//! later, on any thread in C++. Here the builder is called on the thread that
//! calls `get`, and the result is passed to the callback it was given.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The result of [`CachedCallback::get`]: the cached object or the error.
pub type CacheResult<T, E> = Result<Rc<T>, E>;

/// A callback of [`CachedCallback::get`].
pub type Callback<T, E> = Box<dyn FnOnce(CacheResult<T, E>)>;

/// The callback that a [`Builder`] runs with the object it built.
pub type RealCallback<T, E> = Box<dyn FnOnce(Result<T, E>)>;

/// The result of a successful build: `CachedCallback::Success`.
pub fn success<T, E>(value: T) -> Result<T, E> {
    Ok(value)
}

/// The result of a failed build: `CachedCallback::Failure`.
pub fn failure<T, E>(error: E) -> Result<T, E> {
    Err(error)
}

/// `CachedCallback<T, E>::Build` and `Reject`.
pub trait Builder<T, E> {
    /// Builds the object and runs `callback` with the result. Runs it once.
    fn build(&self, callback: RealCallback<T, E>);

    /// The error that callers get when the cache is dropped while they wait.
    /// The C++ default is a default-constructed `E`.
    fn reject(&self) -> E
    where
        E: Default,
    {
        E::default()
    }
}

/// Holds one object built by `B`, and the callers that wait for it.
pub struct CachedCallback<T: 'static, E: Clone + Default + 'static, B: Builder<T, E> + 'static> {
    inner: Rc<Inner<T, E, B>>,
}

struct Inner<T, E, B> {
    builder: B,
    state: RefCell<State<T, E>>,
}

struct State<T, E> {
    real_object: Option<Rc<T>>,
    // A slot is `None` while its callback runs, as the C++ keeps the entry in
    // the vector until the callback has returned.
    queued_callbacks: Vec<Option<Callback<T, E>>>,
}

impl<T: 'static, E: Clone + Default + 'static, B: Builder<T, E> + 'static> CachedCallback<T, E, B> {
    /// Creates an empty cache. The object is built on the first `get`.
    pub fn new(builder: B) -> Self {
        Self {
            inner: Rc::new(Inner {
                builder,
                state: RefCell::new(State {
                    real_object: None,
                    queued_callbacks: Vec::new(),
                }),
            }),
        }
    }

    /// Requests access to the cached object. Runs `callback` now if the object
    /// exists, and otherwise when it is built or when building fails.
    pub fn get(&self, callback: Callback<T, E>) {
        let cached = self.inner.state.borrow().real_object.clone();
        if let Some(object) = cached {
            callback(Ok(object));
            return;
        }
        let first = {
            let mut state = self.inner.state.borrow_mut();
            state.queued_callbacks.push(Some(callback));
            state.queued_callbacks.len() == 1
        };
        // Only the first waiting caller starts the build. This happens after the
        // callback is queued, in case the builder calls back synchronously.
        if first {
            let weak: Weak<Inner<T, E, B>> = Rc::downgrade(&self.inner);
            self.inner.builder.build(Box::new(move |result| {
                if let Some(inner) = weak.upgrade() {
                    on_real_result_found(&inner, result);
                }
            }));
        }
    }

    /// Returns the cached object if it exists.
    pub fn maybe_get(&self) -> Option<Rc<T>> {
        self.inner.state.borrow().real_object.clone()
    }

    /// Clears the cached object and returns it, if there was one.
    pub fn invalidate(&self) -> Option<Rc<T>> {
        self.inner.state.borrow_mut().real_object.take()
    }
}

impl<T: 'static, E: Clone + Default + 'static, B: Builder<T, E> + 'static> Drop
    for CachedCallback<T, E, B>
{
    fn drop(&mut self) {
        let pending = !self.inner.state.borrow().queued_callbacks.is_empty();
        if pending {
            let error = self.inner.builder.reject();
            finish(&self.inner, Err(error));
        }
    }
}

/// Runs the result of the build: stores the object, then answers the callers.
fn on_real_result_found<T, E: Clone, B>(inner: &Inner<T, E, B>, result: Result<T, E>) {
    match result {
        Err(error) => finish(inner, Err(error)),
        Ok(value) => {
            let object = Rc::new(value);
            inner.state.borrow_mut().real_object = Some(Rc::clone(&object));
            finish(inner, Ok(object));
        }
    }
}

/// Runs every queued callback with `result`, from the last queued to the first.
/// No borrow is held while a callback runs.
fn finish<T, E: Clone, B>(inner: &Inner<T, E, B>, result: CacheResult<T, E>) {
    loop {
        let next = {
            let mut state = inner.state.borrow_mut();
            match state.queued_callbacks.last_mut() {
                Some(slot) => slot.take(),
                None => return,
            }
        };
        if let Some(callback) = next {
            callback(result.clone());
        }
        inner.state.borrow_mut().queued_callbacks.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    enum TestError {
        #[default]
        Foo,
        Bar,
    }

    type Seen = Rc<RefCell<Vec<Result<String, TestError>>>>;
    type PendingBuild = Rc<RefCell<Option<RealCallback<String, TestError>>>>;

    /// Records each result of `get` in `seen`.
    fn record(seen: &Seen) -> Callback<String, TestError> {
        let seen = Rc::clone(seen);
        Box::new(move |result| {
            seen.borrow_mut().push(result.map(|value| (*value).clone()));
        })
    }

    #[derive(Default)]
    struct SuccessfulBuilder;

    impl Builder<String, TestError> for SuccessfulBuilder {
        fn build(&self, callback: RealCallback<String, TestError>) {
            callback(Ok("success".to_owned()));
        }
    }

    #[derive(Default)]
    struct CountingBuilder {
        count: Rc<Cell<usize>>,
    }

    impl Builder<String, TestError> for CountingBuilder {
        fn build(&self, callback: RealCallback<String, TestError>) {
            self.count.set(self.count.get() + 1);
            SuccessfulBuilder.build(callback);
        }
    }

    struct FailureBuilder;

    impl Builder<String, TestError> for FailureBuilder {
        fn build(&self, callback: RealCallback<String, TestError>) {
            callback(Err(TestError::Foo));
        }
    }

    /// Keeps the build callback until the test runs it, as a build that takes a
    /// while does.
    #[derive(Default)]
    struct DelayedBuilder {
        pending: PendingBuild,
    }

    impl Builder<String, TestError> for DelayedBuilder {
        fn build(&self, callback: RealCallback<String, TestError>) {
            *self.pending.borrow_mut() = Some(callback);
        }
    }

    /// Never completes the build. Its callback is dropped without running.
    struct NonCompletingBuilder;

    impl Builder<String, TestError> for NonCompletingBuilder {
        fn build(&self, _callback: RealCallback<String, TestError>) {}
    }

    #[test]
    fn is_null_initially() {
        let cache = CachedCallback::new(SuccessfulBuilder);
        assert!(cache.maybe_get().is_none());
        assert!(cache.invalidate().is_none());
    }

    #[test]
    fn success_is_propagated() {
        let seen = Seen::default();
        let cache = CachedCallback::new(SuccessfulBuilder);
        cache.get(record(&seen));
        assert_eq!(*seen.borrow(), vec![Ok("success".to_owned())]);
        assert!(cache.maybe_get().is_some());
    }

    #[test]
    fn re_uses_same_object() {
        let builder = CountingBuilder::default();
        let count = Rc::clone(&builder.count);
        let cache = CachedCallback::new(builder);
        assert_eq!(count.get(), 0);
        cache.get(Box::new(|_| {}));
        cache.get(Box::new(|_| {}));
        assert_eq!(count.get(), 1);
        cache.invalidate();
        cache.get(Box::new(|_| {}));
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn failure_is_propagated() {
        let seen = Seen::default();
        let cache = CachedCallback::new(FailureBuilder);
        cache.get(record(&seen));
        assert_eq!(*seen.borrow(), vec![Err(TestError::Foo)]);
        assert!(cache.maybe_get().is_none());
    }

    #[test]
    fn can_enqueue_callbacks() {
        let builder = DelayedBuilder::default();
        let pending = Rc::clone(&builder.pending);
        let cache = CachedCallback::new(builder);
        let seen = Seen::default();
        cache.get(record(&seen));
        cache.get(record(&seen));
        cache.get(record(&seen));
        assert!(seen.borrow().is_empty());
        assert!(pending.borrow().is_some());

        let complete = pending.borrow_mut().take();
        if let Some(complete) = complete {
            complete(Ok("success".to_owned()));
        }
        assert_eq!(
            *seen.borrow(),
            vec![
                Ok("success".to_owned()),
                Ok("success".to_owned()),
                Ok("success".to_owned()),
            ]
        );
    }

    #[test]
    fn can_abort() {
        let seen = Seen::default();
        let cache = CachedCallback::new(NonCompletingBuilder);
        cache.get(record(&seen));
        cache.get(record(&seen));
        cache.get(record(&seen));
        // Dropping the cache answers the waiting callers with Reject().
        drop(cache);
        assert_eq!(*seen.borrow(), vec![Err(TestError::Foo); 3]);
    }

    #[test]
    fn custom_reject_is_used_when_dropped() {
        struct RejectingBuilder;
        impl Builder<String, TestError> for RejectingBuilder {
            fn build(&self, _callback: RealCallback<String, TestError>) {}
            fn reject(&self) -> TestError {
                TestError::Bar
            }
        }
        let seen = Seen::default();
        let cache = CachedCallback::new(RejectingBuilder);
        cache.get(record(&seen));
        drop(cache);
        assert_eq!(*seen.borrow(), vec![Err(TestError::Bar)]);
    }
}
