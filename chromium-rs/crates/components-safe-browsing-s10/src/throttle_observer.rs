// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/throttle/throttle_observer.{h,cc}`.
//!
//! The C++ class is a base class with virtual `StartObserving` and
//! `StopObserving`. Here the state is [`ThrottleObserverBase`], and the
//! [`ThrottleObserver`] trait has the virtual methods, with the base behaviour as
//! defaults. A subclass overrides them and calls the defaults as the C++ does.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `ThrottleObserver::ObserverStateChangedCallback`. It receives the observer
/// whose state changed.
pub type ObserverStateChangedCallback = Rc<dyn Fn(&ThrottleObserverBase)>;

/// The state that all throttle observers share (`active_`, `enforced_`,
/// `name_`, `callback_` and `context_`).
pub struct ThrottleObserverBase {
    active: Cell<bool>,
    enforced: Cell<bool>,
    name: String,
    callback: RefCell<Option<ObserverStateChangedCallback>>,
    // The browser context, which the caller keeps alive. The C++ pointer is not
    // owned here, so this is a weak reference.
    context: RefCell<Option<Weak<dyn Any>>>,
}

impl ThrottleObserverBase {
    /// `ThrottleObserver(const std::string& name)`. The name is for logging.
    pub fn new(name: &str) -> Self {
        Self {
            active: Cell::new(false),
            enforced: Cell::new(false),
            name: name.to_string(),
            callback: RefCell::new(None),
            context: RefCell::new(None),
        }
    }

    /// `active()`.
    pub fn active(&self) -> bool {
        self.active.get()
    }

    /// `enforced()`.
    pub fn enforced(&self) -> bool {
        self.enforced.get()
    }

    /// `name()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The protected `context()`: the browser context given to
    /// `start_observing`, or `None` if it is gone or observing has not started.
    pub fn context(&self) -> Option<Rc<dyn Any>> {
        self.context.borrow().as_ref().and_then(Weak::upgrade)
    }

    /// `SetActive`: sets `active_` and runs the callback, if observing has
    /// started. When `active` is true, the target is unthrottled.
    pub fn set_active(&self, active: bool) {
        self.active.set(active);
        self.run_callback();
    }

    /// `SetEnforced`: sets `enforced_` and runs the callback, if observing has
    /// started.
    pub fn set_enforced(&self, enforced: bool) {
        self.enforced.set(enforced);
        self.run_callback();
    }

    fn run_callback(&self) {
        // The callback is cloned first, so that it may change this observer.
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(self);
        }
    }
}

/// `ThrottleObserver`: an observer of one condition that throttles a target.
pub trait ThrottleObserver {
    /// The state that the observer shares.
    fn base(&self) -> &ThrottleObserverBase;

    /// `StartObserving`. Sets the callback and the context. The base method
    /// must be called by an override, so that the callback is set.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the observer is already observing, or is
    /// already active when it starts (the C++ `DCHECK`s).
    fn start_observing(&self, context: Weak<dyn Any>, callback: ObserverStateChangedCallback) {
        let base = self.base();
        debug_assert!(base.callback.borrow().is_none());
        debug_assert!(!base.active());
        *base.callback.borrow_mut() = Some(callback);
        *base.context.borrow_mut() = Some(context);
    }

    /// `StopObserving`. The last place in which the context can be used.
    fn stop_observing(&self) {
        let base = self.base();
        *base.callback.borrow_mut() = None;
        *base.context.borrow_mut() = None;
    }

    /// `SetActive`. See [`ThrottleObserverBase::set_active`].
    fn set_active(&self, active: bool) {
        self.base().set_active(active);
    }

    /// `SetEnforced`. See [`ThrottleObserverBase::set_enforced`].
    fn set_enforced(&self, enforced: bool) {
        self.base().set_enforced(enforced);
    }

    /// `active()`.
    fn active(&self) -> bool {
        self.base().active()
    }

    /// `enforced()`.
    fn enforced(&self) -> bool {
        self.base().enforced()
    }

    /// `name()`.
    fn name(&self) -> &str {
        self.base().name()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBSERVER_NAME: &str = "TestObserver";

    /// A test observer that only has the base behaviour.
    struct TestObserver(ThrottleObserverBase);

    impl ThrottleObserver for TestObserver {
        fn base(&self) -> &ThrottleObserverBase {
            &self.0
        }
    }

    /// The fixture: an observer that observes with no browser context, and a
    /// count of the notifications.
    struct Fixture {
        observer: TestObserver,
        notify_count: Rc<Cell<usize>>,
    }

    impl Fixture {
        fn new() -> Self {
            let observer = TestObserver(ThrottleObserverBase::new(OBSERVER_NAME));
            let notify_count = Rc::new(Cell::new(0));
            let count = Rc::clone(&notify_count);
            // A null context: the weak reference never upgrades.
            let null_context = Weak::<()>::new() as Weak<dyn Any>;
            observer.start_observing(
                null_context,
                Rc::new(move |_observer: &ThrottleObserverBase| {
                    count.set(count.get() + 1);
                }),
            );
            Self {
                observer,
                notify_count,
            }
        }
    }

    #[test]
    fn test_construct_destruct() {
        let _fixture = Fixture::new();
    }

    #[test]
    fn test_observer_name() {
        let fixture = Fixture::new();
        assert_eq!(OBSERVER_NAME, fixture.observer.name());
    }

    #[test]
    fn test_set_active() {
        let fixture = Fixture::new();
        let observer = &fixture.observer;
        assert_eq!(0, fixture.notify_count.get());
        assert!(!observer.active());
        observer.set_active(true);
        assert!(observer.active());
        assert_eq!(1, fixture.notify_count.get());
        observer.set_active(true);
        assert!(observer.active());
        assert_eq!(2, fixture.notify_count.get());
        observer.set_active(false);
        assert!(!observer.active());
        assert_eq!(3, fixture.notify_count.get());
    }

    #[test]
    fn test_set_enforced() {
        let fixture = Fixture::new();
        let observer = &fixture.observer;
        assert_eq!(0, fixture.notify_count.get());
        assert!(!observer.enforced());
        observer.set_enforced(true);
        assert!(observer.enforced());
        assert_eq!(1, fixture.notify_count.get());
        observer.set_enforced(true);
        assert!(observer.enforced());
        assert_eq!(2, fixture.notify_count.get());
        observer.set_enforced(false);
        assert!(!observer.enforced());
        assert_eq!(3, fixture.notify_count.get());
    }

    #[test]
    fn test_stop_observing() {
        let fixture = Fixture::new();
        let observer = &fixture.observer;
        observer.stop_observing();
        assert_eq!(0, fixture.notify_count.get());
        observer.set_active(true);
        assert_eq!(0, fixture.notify_count.get());
        observer.set_enforced(true);
        assert_eq!(0, fixture.notify_count.get());
    }
}
