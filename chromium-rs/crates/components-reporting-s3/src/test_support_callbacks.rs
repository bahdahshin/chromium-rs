// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/util/test_support_callbacks.{h,cc}`.
//!
//! The C++ callbacks post their argument to the sequence of the caller, and
//! `result()` runs that sequence until the value is there. Here the callback
//! stores the value at once, from any thread, and `result()` waits for it on a
//! condition variable. A test that waits for a value that nothing sends fails
//! after [`RESULT_TIMEOUT`] instead of hanging.
//!
//! `TestMultiEvent` takes the tuple of the C++ arguments as one value `T`: its
//! callback takes the tuple, and `result()` returns the tuple.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long `result()` waits for a value before the test fails.
pub const RESULT_TIMEOUT: Duration = Duration::from_secs(60);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Shared<T> {
    slot: Mutex<Slot<T>>,
    ready: Condvar,
}

struct Slot<T> {
    value: Option<T>,
    result_retrieved: bool,
}

/// `reporting::test::TestMultiEvent`: stores one result set by a callback.
pub struct TestMultiEvent<T> {
    shared: Arc<Shared<T>>,
}

impl<T: Send + 'static> Default for TestMultiEvent<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + 'static> TestMultiEvent<T> {
    /// Creates an event without a result.
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared {
                slot: Mutex::new(Slot {
                    value: None,
                    result_retrieved: false,
                }),
                ready: Condvar::new(),
            }),
        }
    }

    /// Returns the result, waiting for it if necessary. It can be taken only once.
    ///
    /// # Panics
    ///
    /// Panics if the result was taken before, or if no result arrives within
    /// [`RESULT_TIMEOUT`].
    pub fn result(&self) -> T {
        let slot = lock(&self.shared.slot);
        assert!(!slot.result_retrieved, "Result already retrieved");
        let (mut slot, timeout) = self
            .shared
            .ready
            .wait_timeout_while(slot, RESULT_TIMEOUT, |s| s.value.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!timeout.timed_out(), "Result must have been set");
        let value = slot.value.take();
        slot.result_retrieved = true;
        drop(slot);
        value.unwrap_or_else(|| panic!("Result must have been set"))
    }

    /// Returns true while no result has been set, or after it was taken.
    pub fn no_result(&self) -> bool {
        lock(&self.shared.slot).value.is_none()
    }

    /// Returns the callback that sets the result. It can be called only once.
    pub fn cb(&self) -> Box<dyn FnOnce(T) + Send + 'static> {
        let shared = Arc::clone(&self.shared);
        Box::new(move |value: T| set_result(&shared, value))
    }

    /// Returns a callback that sets the result the first time it is called.
    /// A second call fails, as in the C++ code.
    pub fn repeating_cb(&self) -> Box<dyn FnMut(T) + Send + 'static> {
        let shared = Arc::clone(&self.shared);
        let mut called = false;
        Box::new(move |value: T| {
            assert!(
                !called,
                "repeating_cb() called more than once, but it is only intended to be called once."
            );
            called = true;
            set_result(&shared, value);
        })
    }
}

fn set_result<T>(shared: &Shared<T>, value: T) {
    let mut slot = lock(&shared.slot);
    assert!(slot.value.is_none(), "Can only be called once");
    slot.value = Some(value);
    drop(slot);
    shared.ready.notify_all();
}

/// `reporting::test::TestEvent`: a [`TestMultiEvent`] with one value.
pub struct TestEvent<T> {
    inner: TestMultiEvent<T>,
}

impl<T: Send + 'static> Default for TestEvent<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + 'static> TestEvent<T> {
    /// Creates an event without a result.
    pub fn new() -> Self {
        Self {
            inner: TestMultiEvent::new(),
        }
    }

    /// Returns the result. See [`TestMultiEvent::result`].
    pub fn result(&self) -> T {
        self.inner.result()
    }

    /// See [`TestMultiEvent::no_result`].
    pub fn no_result(&self) -> bool {
        self.inner.no_result()
    }

    /// See [`TestMultiEvent::cb`].
    pub fn cb(&self) -> Box<dyn FnOnce(T) + Send + 'static> {
        self.inner.cb()
    }

    /// See [`TestMultiEvent::repeating_cb`].
    pub fn repeating_cb(&self) -> Box<dyn FnMut(T) + Send + 'static> {
        self.inner.repeating_cb()
    }
}

/// The callback that a waiter runs when it is signaled.
type SignalCallback = Option<Box<dyn FnOnce(bool) + Send + 'static>>;

/// `reporting::test::TestCallbackWaiter`: waits until every attached
/// operation has signalled, and the constructor's own count is released by
/// [`TestCallbackWaiter::wait`].
pub struct TestCallbackWaiter {
    event: TestEvent<bool>,
    // Starts at 1: the ownership of the constructor.
    counter: AtomicI64,
    signaled_cb: Mutex<SignalCallback>,
}

impl Default for TestCallbackWaiter {
    fn default() -> Self {
        Self::new()
    }
}

impl TestCallbackWaiter {
    /// Creates a waiter that counts the constructor's ownership.
    pub fn new() -> Self {
        let event = TestEvent::new();
        let signaled_cb = event.cb();
        Self {
            event,
            counter: AtomicI64::new(1),
            signaled_cb: Mutex::new(Some(signaled_cb)),
        }
    }

    /// Adds `more` operations that must signal before the wait ends.
    ///
    /// # Panics
    ///
    /// Panics if the waiter is already being released.
    pub fn attach(&self, more: i64) {
        let old_counter = self.counter.fetch_add(more, Ordering::SeqCst);
        assert!(old_counter > 0, "Cannot attach when already being released");
    }

    /// One operation is done. The last signal releases the waiter.
    pub fn signal(&self) {
        if self.counter.fetch_sub(1, Ordering::SeqCst) - 1 != 0 {
            return;
        }
        let cb = lock(&self.signaled_cb).take();
        if let Some(cb) = cb {
            cb(true);
        }
    }

    /// Releases the constructor's count and waits for the result.
    ///
    /// # Panics
    ///
    /// Panics if the result is not `true`.
    pub fn wait(&self) {
        self.signal(); // Rid of the constructor's ownership.
        assert!(self.event.result());
    }

    /// See [`TestEvent::result`].
    pub fn result(&self) -> bool {
        self.event.result()
    }
}

/// `reporting::test::TestCallbackAutoWaiter`: attaches one operation when it is
/// created and waits for it when it is dropped.
pub struct TestCallbackAutoWaiter {
    waiter: TestCallbackWaiter,
}

impl Default for TestCallbackAutoWaiter {
    fn default() -> Self {
        Self::new()
    }
}

impl TestCallbackAutoWaiter {
    /// Creates the waiter and attaches one operation.
    pub fn new() -> Self {
        let waiter = TestCallbackWaiter::new();
        waiter.attach(1);
        Self { waiter }
    }

    /// The waiter, for the operation to signal.
    pub fn waiter(&self) -> &TestCallbackWaiter {
        &self.waiter
    }
}

impl Drop for TestCallbackAutoWaiter {
    fn drop(&mut self) {
        self.waiter.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn event_result_from_another_thread() {
        let event = TestEvent::new();
        let cb = event.cb();
        thread::spawn(move || cb(42));
        assert_eq!(event.result(), 42);
    }

    #[test]
    fn event_result_set_synchronously() {
        let event = TestEvent::new();
        assert!(event.no_result());
        (event.cb())("value".to_string());
        assert!(!event.no_result());
        assert_eq!(event.result(), "value");
    }

    #[test]
    #[should_panic(expected = "Result already retrieved")]
    fn event_result_twice_fails() {
        let event = TestEvent::new();
        (event.cb())(1);
        let _ = event.result();
        let _ = event.result();
    }

    #[test]
    #[should_panic(expected = "repeating_cb() called more than once")]
    fn event_callback_twice_fails() {
        let event = TestEvent::new();
        let mut cb = event.repeating_cb();
        cb(1);
        cb(2);
    }

    #[test]
    fn multi_event_takes_tuple() {
        let event: TestMultiEvent<(i32, String)> = TestMultiEvent::new();
        (event.cb())((7, "seven".to_string()));
        assert_eq!(event.result(), (7, "seven".to_string()));
    }

    #[test]
    fn callback_waiter_waits_for_attached_operations() {
        let waiter = Arc::new(TestCallbackWaiter::new());
        waiter.attach(2);
        for _ in 0..2 {
            let waiter = Arc::clone(&waiter);
            thread::spawn(move || waiter.signal());
        }
        waiter.wait();
    }

    #[test]
    fn auto_waiter_waits_on_drop() {
        let auto = TestCallbackAutoWaiter::new();
        // The attached operation signals, then the drop releases the constructor's count.
        auto.waiter().signal();
        drop(auto);
    }
}
