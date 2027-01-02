// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/service_worker_startup_deferral.h` and
//! `.cc`.
//!
//! The C++ class is a `content::WebContentsObserver`, and it posts its callbacks
//! to the UI thread and arms a `base::OneShotTimer`. Here the contents are the
//! [`DeferralWebContents`] trait: it tells whether the contents are being
//! destroyed or have painted, and it calls the observer methods of
//! [`StartupDeferralObserver`]. The timer and the posted task are tasks of a
//! [`TaskQueue`], which also gives the time.
//!
//! The object is used on one thread. Its `Rc` fields make it `!Send`, which
//! replaces `CHECK_CURRENTLY_ON(BrowserThread::UI)`.
//!
//! The observer and the posted tasks hold a `Weak` pointer to the state, so
//! they do not keep the object alive, as the C++ `WeakPtr` does.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// The part of `content::WebContents` that the deferral uses.
pub trait DeferralWebContents {
    /// `WebContents::IsBeingDestroyed()`.
    fn is_being_destroyed(&self) -> bool;

    /// `WebContents::CompletedFirstVisuallyNonEmptyPaint()`.
    fn completed_first_visually_non_empty_paint(&self) -> bool;

    /// `WebContentsObserver::Observe`: the contents call `observer` until it is
    /// set to `None`. The contents hold only the `Weak` pointer.
    fn set_observer(&self, observer: Option<Weak<dyn StartupDeferralObserver>>);
}

/// The methods of `content::WebContentsObserver` that the deferral overrides.
pub trait StartupDeferralObserver {
    /// `DidFirstVisuallyNonEmptyPaint()`.
    fn did_first_visually_non_empty_paint(&self);

    /// `WebContentsDestroyed()`.
    fn web_contents_destroyed(&self);
}

/// `ServiceWorkerStartupDeferral`.
pub struct ServiceWorkerStartupDeferral<W: DeferralWebContents + 'static> {
    inner: Rc<Inner<W>>,
}

/// The state that the timer, the posted task and the observer reach through a
/// `Weak` pointer.
struct Inner<W: DeferralWebContents + 'static> {
    queue: TaskQueue,
    /// `timeout_`.
    timeout: TimeDelta,
    state: RefCell<State<W>>,
}

struct State<W: DeferralWebContents + 'static> {
    /// `is_deferring_`.
    is_deferring: bool,
    /// `timer_`: the pending failsafe task, if any.
    timer: Option<TaskId>,
    /// `web_contents()`: the observed contents. `None` when none is observed.
    contents: Option<Weak<W>>,
    /// The observer that the contents call. The contents hold only a `Weak`
    /// pointer to it, so this field keeps it alive.
    observer: Option<Rc<dyn StartupDeferralObserver>>,
    /// `callbacks_`. `None` after the deferral completed without callbacks.
    callbacks: Option<CallbackList<()>>,
}

/// The observer of the contents. It holds a `Weak` pointer to the state, so the
/// contents do not keep the deferral alive.
struct ObserverTarget<W: DeferralWebContents + 'static> {
    inner: Weak<Inner<W>>,
}

impl<W: DeferralWebContents + 'static> StartupDeferralObserver for ObserverTarget<W> {
    fn did_first_visually_non_empty_paint(&self) {
        if let Some(inner) = self.inner.upgrade() {
            complete(&inner);
        }
    }

    fn web_contents_destroyed(&self) {
        if let Some(inner) = self.inner.upgrade() {
            complete(&inner);
        }
    }
}

impl<W: DeferralWebContents + 'static> ServiceWorkerStartupDeferral<W> {
    /// `ServiceWorkerStartupDeferral(timeout)`. Starts the failsafe timer.
    ///
    /// # Panics
    ///
    /// Panics if `timeout` is not positive (`CHECK(timeout_.is_positive())`).
    pub fn new(queue: TaskQueue, timeout: TimeDelta) -> Self {
        assert!(timeout.in_micros() > 0, "CHECK(timeout_.is_positive())");
        let inner = Rc::new(Inner {
            queue,
            timeout,
            state: RefCell::new(State {
                is_deferring: true,
                timer: None,
                contents: None,
                observer: None,
                callbacks: Some(CallbackList::default()),
            }),
        });
        start_timer(&inner);
        Self { inner }
    }

    /// `is_deferring()`.
    pub fn is_deferring(&self) -> bool {
        self.inner.state.borrow().is_deferring
    }

    /// `RegisterCallback(callback)`: `callback` runs once, as a task of the
    /// queue, when the deferral completes. Dropping the subscription removes the
    /// callback.
    ///
    /// # Panics
    ///
    /// Panics if the deferral is not active (`CHECK(is_deferring_)`).
    pub fn register_callback(&self, callback: impl FnOnce() + 'static) -> Subscription {
        let state = self.inner.state.borrow();
        assert!(state.is_deferring, "CHECK(is_deferring_)");
        let Some(callbacks) = state.callbacks.as_ref() else {
            panic!("CHECK(callbacks_)");
        };
        // The list holds `Fn` closures, and each one runs the `FnOnce` once.
        let slot = Cell::new(Some(Box::new(callback) as Box<dyn FnOnce()>));
        callbacks.add(move |_: &()| {
            if let Some(callback) = slot.take() {
                callback();
            }
        })
    }

    /// `MonitorWebContents(contents)`: observes `contents` until its first
    /// visually non-empty paint, its destruction, or the timeout. Completes the
    /// deferral at once for `None`, or for contents that are being destroyed or
    /// have painted. Does nothing when the deferral is not active, or when it
    /// already observes contents.
    pub fn monitor_web_contents(&self, contents: Option<&Rc<W>>) {
        let inner = &self.inner;
        {
            let state = inner.state.borrow();
            if !state.is_deferring || state.contents.is_some() {
                return;
            }
        }
        match contents {
            Some(contents)
                if !contents.is_being_destroyed()
                    && !contents.completed_first_visually_non_empty_paint() =>
            {
                // Observe(contents)
                let target: Rc<dyn StartupDeferralObserver> = Rc::new(ObserverTarget {
                    inner: Rc::downgrade(inner),
                });
                let observer: Weak<dyn StartupDeferralObserver> = Rc::downgrade(&target);
                contents.set_observer(Some(observer));
                {
                    let mut state = inner.state.borrow_mut();
                    state.contents = Some(Rc::downgrade(contents));
                    state.observer = Some(target);
                }
                start_timer(inner);
            }
            _ => complete(inner),
        }
    }
}

impl<W: DeferralWebContents + 'static> Drop for ServiceWorkerStartupDeferral<W> {
    /// The C++ destructor: the observation ends, the timer is stopped, and the
    /// callbacks are dropped without running.
    fn drop(&mut self) {
        let inner = &self.inner;
        let (timer, contents) = {
            let mut state = inner.state.borrow_mut();
            (state.timer.take(), state.contents.take())
        };
        if let Some(timer) = timer {
            inner.queue.cancel(timer);
        }
        if let Some(contents) = contents.and_then(|weak| weak.upgrade()) {
            contents.set_observer(None);
        }
        // The observer is dropped last, with the rest of the state.
        inner.state.borrow_mut().observer = None;
    }
}

/// `StartTimer()`: restarts the failsafe timer, which completes the deferral
/// after `timeout_`.
fn start_timer<W: DeferralWebContents + 'static>(inner: &Rc<Inner<W>>) {
    let previous = inner.state.borrow_mut().timer.take();
    if let Some(previous) = previous {
        inner.queue.cancel(previous);
    }
    let weak = Rc::downgrade(inner);
    let id = inner.queue.post_delayed(inner.timeout, move || {
        if let Some(inner) = weak.upgrade() {
            complete(&inner);
        }
    });
    inner.state.borrow_mut().timer = Some(id);
}

/// `Complete()`: ends the deferral, stops the timer and the observation. The
/// callbacks run later, as a task of the queue.
fn complete<W: DeferralWebContents + 'static>(inner: &Rc<Inner<W>>) {
    let (timer, contents, has_callbacks) = {
        let mut state = inner.state.borrow_mut();
        assert!(state.is_deferring, "CHECK(is_deferring_)");
        state.is_deferring = false;
        let has_callbacks = state
            .callbacks
            .as_ref()
            .is_some_and(|callbacks| !callbacks.is_empty());
        (state.timer.take(), state.contents.take(), has_callbacks)
    };
    if let Some(timer) = timer {
        inner.queue.cancel(timer);
    }
    // Observe(nullptr)
    if let Some(contents) = contents.and_then(|weak| weak.upgrade()) {
        contents.set_observer(None);
    }
    if !has_callbacks {
        inner.state.borrow_mut().callbacks = None;
        return;
    }
    let weak = Rc::downgrade(inner);
    inner.queue.post(move || {
        if let Some(inner) = weak.upgrade() {
            notify_callbacks(&inner);
        }
    });
}

/// `NotifyCallbacks()`. The list is taken out of the state before it runs, so
/// a callback can drop the deferral without dropping the list while it runs.
fn notify_callbacks<W: DeferralWebContents + 'static>(inner: &Rc<Inner<W>>) {
    let callbacks = inner.state.borrow_mut().callbacks.take();
    if let Some(callbacks) = callbacks {
        callbacks.notify(&());
    }
}
