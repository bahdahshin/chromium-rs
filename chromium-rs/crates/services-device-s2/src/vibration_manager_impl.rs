// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/vibration/vibration_manager_impl.h` and
//! `vibration_manager_impl.cc`.
//!
//! The C++ `MakeSelfOwnedReceiver()` deletes the implementation when its pipe
//! closes. Here [`create`] keeps the receiver in a thread-local registry, and
//! the registry drops it when the client disconnects.
//!
//! The statics `milli_seconds_for_testing_` and `cancelled_for_testing_` are
//! thread-local, so each test thread has its own. The C++ `PlatformVibrate()`
//! and `PlatformCancel()` are empty on Linux, and are the default methods of
//! [`VibrationPlatform`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::device::public::mojom::vibration_manager::{
    VibrationManager, VibrationManagerListener,
};

/// The platform calls of the vibration manager. Linux has no vibrator, so the
/// defaults do nothing.
pub trait VibrationPlatform {
    /// `PlatformVibrate()`.
    fn platform_vibrate(&self, _milliseconds: i64) {}

    /// `PlatformCancel()`.
    fn platform_cancel(&self) {}
}

/// The platform of the base class: no vibrator.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoVibrator;

impl VibrationPlatform for NoVibrator {}

thread_local! {
    /// `VibrationManagerImpl::milli_seconds_for_testing_`.
    static MILLI_SECONDS_FOR_TESTING: Cell<i64> = const { Cell::new(-1) };
    /// `VibrationManagerImpl::cancelled_for_testing_`.
    static CANCELLED_FOR_TESTING: Cell<bool> = const { Cell::new(false) };
    /// The receivers of the self-owned implementations, by id.
    static SELF_OWNED: RefCell<BTreeMap<u64, Receiver<dyn VibrationManager>>> =
        const { RefCell::new(BTreeMap::new()) };
    static NEXT_SELF_OWNED_ID: Cell<u64> = const { Cell::new(1) };
}

/// `VibrationManagerImpl::milli_seconds_for_testing_`.
pub fn milli_seconds_for_testing() -> i64 {
    MILLI_SECONDS_FOR_TESTING.with(Cell::get)
}

/// Sets `VibrationManagerImpl::milli_seconds_for_testing_`.
pub fn set_milli_seconds_for_testing(milliseconds: i64) {
    MILLI_SECONDS_FOR_TESTING.with(|value| value.set(milliseconds));
}

/// `VibrationManagerImpl::cancelled_for_testing_`.
pub fn cancelled_for_testing() -> bool {
    CANCELLED_FOR_TESTING.with(Cell::get)
}

/// Sets `VibrationManagerImpl::cancelled_for_testing_`.
pub fn set_cancelled_for_testing(cancelled: bool) {
    CANCELLED_FOR_TESTING.with(|value| value.set(cancelled));
}

/// `VibrationManagerImpl`.
pub struct VibrationManagerImpl {
    /// The listener of the `Vibrate()` calls. It is set by the render frame.
    listener: Remote<dyn VibrationManagerListener>,
    platform: Box<dyn VibrationPlatform>,
}

impl VibrationManagerImpl {
    /// The constructor, which binds the listener.
    pub fn new(
        listener: PendingRemote<dyn VibrationManagerListener>,
        platform: Box<dyn VibrationPlatform>,
    ) -> Self {
        Self {
            listener: listener.bind(),
            platform,
        }
    }

    /// `Create()`: serves `VibrationManager` calls on `receiver`, and keeps the
    /// implementation alive until the client disconnects.
    pub fn create(
        receiver: PendingReceiver<dyn VibrationManager>,
        listener: PendingRemote<dyn VibrationManagerListener>,
    ) {
        Self::create_with_platform(receiver, listener, Box::new(NoVibrator));
    }

    /// `Create()` with a platform. The C++ subclasses supply their own.
    pub fn create_with_platform(
        receiver: PendingReceiver<dyn VibrationManager>,
        listener: PendingRemote<dyn VibrationManagerListener>,
        platform: Box<dyn VibrationPlatform>,
    ) {
        let target: Rc<dyn VibrationManager> = Rc::new(Self::new(listener, platform));
        let bound = receiver.bind(target);
        let id = NEXT_SELF_OWNED_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        // When the client disconnects, the registry drops the receiver, which
        // drops the implementation.
        bound.set_disconnect_handler(move || {
            let removed = SELF_OWNED.with(|owned| owned.borrow_mut().remove(&id));
            drop(removed);
        });
        SELF_OWNED.with(|owned| {
            owned.borrow_mut().insert(id, bound);
        });
    }

    /// The number of self-owned implementations that are alive on this thread.
    pub fn self_owned_count() -> usize {
        SELF_OWNED.with(|owned| owned.borrow().len())
    }
}

impl VibrationManager for VibrationManagerImpl {
    /// `Vibrate()`.
    fn vibrate(&self, milliseconds: i64, callback: Box<dyn FnOnce()>) {
        self.platform.platform_vibrate(milliseconds);
        set_milli_seconds_for_testing(milliseconds);
        if self.listener.is_connected() {
            self.listener.call(|listener| listener.on_vibrate());
        }
        callback();
    }

    /// `Cancel()`.
    fn cancel(&self, callback: Box<dyn FnOnce()>) {
        set_cancelled_for_testing(true);
        callback();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;

    use super::*;

    #[derive(Default)]
    struct MockListener {
        vibrations: Cell<u32>,
    }

    impl VibrationManagerListener for MockListener {
        fn on_vibrate(&self) {
            self.vibrations.set(self.vibrations.get() + 1);
        }
    }

    /// The fixture: a vibration manager that is served on a pipe, and a
    /// listener. The client side is a `Remote`.
    struct Fixture {
        tasks: TaskQueue,
        manager: Remote<dyn VibrationManager>,
        listener: Rc<MockListener>,
        _listener_receiver: Receiver<dyn VibrationManagerListener>,
    }

    impl Fixture {
        fn new() -> Self {
            let tasks = TaskQueue::default();
            let listener = Rc::new(MockListener::default());
            let (listener_remote, listener_pending) = pipe::<dyn VibrationManagerListener>(&tasks);
            let listener_receiver = listener_pending.bind(listener.clone());
            let (manager_remote, manager_pending) = pipe::<dyn VibrationManager>(&tasks);
            VibrationManagerImpl::create(manager_pending, listener_remote);
            Self {
                tasks,
                manager: manager_remote.bind(),
                listener,
                _listener_receiver: listener_receiver,
            }
        }

        /// `Vibrate()` through the client, and waiting for the reply.
        fn vibrate(&self, milliseconds: i64) {
            let replied = Rc::new(Cell::new(false));
            let replied_for_callback = replied.clone();
            self.manager.call(move |manager| {
                manager.vibrate(
                    milliseconds,
                    Box::new(move || replied_for_callback.set(true)),
                );
            });
            self.tasks.run_until_idle();
            assert!(replied.get(), "Vibrate() was not answered");
        }

        fn cancel(&self) {
            let replied = Rc::new(Cell::new(false));
            let replied_for_callback = replied.clone();
            self.manager.call(move |manager| {
                manager.cancel(Box::new(move || replied_for_callback.set(true)));
            });
            self.tasks.run_until_idle();
            assert!(replied.get(), "Cancel() was not answered");
        }
    }

    #[test]
    fn vibrate_then_cancel() {
        assert_ne!(milli_seconds_for_testing(), 10000);
        let fixture = Fixture::new();
        fixture.vibrate(10000);
        assert_eq!(milli_seconds_for_testing(), 10000);
        assert!(!cancelled_for_testing());
        fixture.cancel();
        assert!(cancelled_for_testing());
    }

    #[test]
    fn vibrate_notifies_listener() {
        let fixture = Fixture::new();
        fixture.vibrate(10000);
        assert_eq!(fixture.listener.vibrations.get(), 1);
    }

    #[test]
    fn disconnect_drops_the_implementation() {
        let before = VibrationManagerImpl::self_owned_count();
        let fixture = Fixture::new();
        assert_eq!(VibrationManagerImpl::self_owned_count(), before + 1);
        drop(fixture.manager);
        fixture.tasks.run_until_idle();
        assert_eq!(VibrationManagerImpl::self_owned_count(), before);
    }

    #[test]
    fn platform_calls_are_made_in_order() {
        #[derive(Default)]
        struct Recording {
            calls: RefCell<Vec<i64>>,
        }
        impl VibrationPlatform for Recording {
            fn platform_vibrate(&self, milliseconds: i64) {
                self.calls.borrow_mut().push(milliseconds);
            }
        }
        let recording = Rc::new(Recording::default());
        struct Shared(Rc<Recording>);
        impl VibrationPlatform for Shared {
            fn platform_vibrate(&self, milliseconds: i64) {
                self.0.platform_vibrate(milliseconds);
            }
        }
        let tasks = TaskQueue::default();
        let (listener_remote, _listener_pending) = pipe::<dyn VibrationManagerListener>(&tasks);
        let manager =
            VibrationManagerImpl::new(listener_remote, Box::new(Shared(recording.clone())));
        manager.vibrate(5, Box::new(|| {}));
        manager.vibrate(7, Box::new(|| {}));
        assert_eq!(*recording.calls.borrow(), vec![5, 7]);
    }
}
