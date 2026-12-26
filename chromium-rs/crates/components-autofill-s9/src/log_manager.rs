// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/logging/log_manager.{h,cc}`.
//!
//! The C++ `LogManager::Create` and `LogManager::CreateBuffering` are the free
//! functions [`create_routing_log_manager`] and [`create_buffering_log_manager`].
//! The C++ `base::PassKey<LogBufferSubmitter>` of `ProcessLog()` is not
//! modeled: [`LogManager::process_log`] is called by [`LogBufferSubmitter`]
//! only, by convention.

use crate::log_buffer_submitter::LogBufferSubmitter;
use crate::log_router::LogRouter;
use chromium_base::value::Dict;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `LogManager`: the interface used to receive and display logs about the
/// progress of actions such as saving a password.
pub trait LogManager {
    /// Returns whether logs recorded via `Log()` will be displayed.
    fn is_logging_active(&self) -> bool;

    /// The preferred way to submit log entries. Implementations return a
    /// submitter that borrows the manager: `LogBufferSubmitter::new(Some(self))`.
    fn log(&self) -> LogBufferSubmitter<'_>;

    /// Emits the log entry.
    fn process_log(&self, node: Dict);
}

/// `RoutingLogManager`: a [`LogManager`] that is connected to a `LogRouter`,
/// which passes logs to `LogReceiver`s.
pub trait RoutingLogManager: LogManager {
    /// Called by the `LogRouter` after the manager registers with it. If
    /// `router_can_be_used` is true, logs can be sent to the router and reach at
    /// least one receiver. Otherwise no logs should be sent to the router.
    fn on_log_router_availability_changed(&self, router_can_be_used: bool);

    /// Starts (`suspended` is true) or ends the suspension of the logging.
    fn set_suspended(&self, suspended: bool);
}

/// `BufferingLogManager`: a [`LogManager`] that stores logs in a buffer, which
/// can be flushed to another manager. It works across sequences outside of the
/// main thread in a thread-safe way in C++.
pub trait BufferingLogManager: LogManager {
    /// Passes the logs since the last `flush()` to `destination`.
    fn flush(&self, destination: &dyn LogManager);
}

/// `LogManager::Create(log_router, notification_callback)`: the production
/// implementation. If `log_router` is `None`, the manager does nothing.
/// `notification_callback` is called every time the activity status of logging
/// changes.
pub fn create_routing_log_manager(
    log_router: Option<&Rc<LogRouter>>,
    notification_callback: Option<Box<dyn Fn()>>,
) -> Rc<dyn RoutingLogManager> {
    Rc::new_cyclic(|weak: &Weak<RoutingLogManagerImpl>| {
        let can_use_log_router = log_router.is_some_and(|router| {
            let manager: Weak<dyn RoutingLogManager> = weak.clone();
            router.register_manager(manager)
        });
        RoutingLogManagerImpl {
            log_router: log_router.map(Rc::downgrade),
            can_use_log_router: Cell::new(can_use_log_router),
            is_suspended: Cell::new(false),
            notification_callback,
        }
    })
}

/// `LogManager::CreateBuffering()`.
pub fn create_buffering_log_manager() -> Rc<dyn BufferingLogManager> {
    Rc::new(BufferingLogManagerImpl::default())
}

/// `RoutingLogManagerImpl`.
struct RoutingLogManagerImpl {
    /// The router obtained on construction. May be absent. Weak, because the
    /// router must outlive the manager, as in C++.
    log_router: Option<Weak<LogRouter>>,
    /// True if this manager is registered with a router that can accept logs.
    can_use_log_router: Cell<bool>,
    is_suspended: Cell<bool>,
    /// Called every time the logging activity status changes.
    notification_callback: Option<Box<dyn Fn()>>,
}

impl RoutingLogManagerImpl {
    fn notify(&self) {
        if let Some(callback) = &self.notification_callback {
            callback();
        }
    }
}

impl Drop for RoutingLogManagerImpl {
    fn drop(&mut self) {
        if let Some(router) = self.log_router.as_ref().and_then(Weak::upgrade) {
            router.unregister_manager(self as *const Self as *const ());
        }
    }
}

impl RoutingLogManager for RoutingLogManagerImpl {
    fn on_log_router_availability_changed(&self, router_can_be_used: bool) {
        debug_assert!(self.log_router.is_some());
        if self.can_use_log_router.get() == router_can_be_used {
            return;
        }
        self.can_use_log_router.set(router_can_be_used);
        if !self.is_suspended.get() {
            // The availability of the logging changed as a result.
            self.notify();
        }
    }

    fn set_suspended(&self, suspended: bool) {
        if suspended == self.is_suspended.get() {
            return;
        }
        self.is_suspended.set(suspended);
        if self.can_use_log_router.get() {
            // The availability of the logging changed as a result.
            self.notify();
        }
    }
}

impl LogManager for RoutingLogManagerImpl {
    fn is_logging_active(&self) -> bool {
        self.can_use_log_router.get() && !self.is_suspended.get()
    }

    fn log(&self) -> LogBufferSubmitter<'_> {
        LogBufferSubmitter::new(Some(self))
    }

    fn process_log(&self, node: Dict) {
        if let Some(router) = self.log_router.as_ref().and_then(Weak::upgrade) {
            router.process_log(&node);
        }
    }
}

/// `BufferingLogManagerImpl`.
#[derive(Default)]
struct BufferingLogManagerImpl {
    nodes: RefCell<Vec<Dict>>,
}

impl BufferingLogManager for BufferingLogManagerImpl {
    fn flush(&self, destination: &dyn LogManager) {
        let nodes = std::mem::take(&mut *self.nodes.borrow_mut());
        for node in nodes {
            destination.process_log(node);
        }
    }
}

impl LogManager for BufferingLogManagerImpl {
    fn is_logging_active(&self) -> bool {
        true
    }

    fn log(&self) -> LogBufferSubmitter<'_> {
        LogBufferSubmitter::new(Some(self))
    }

    fn process_log(&self, node: Dict) {
        self.nodes.borrow_mut().push(node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_buffer_submitter::log_af_to_manager;
    use crate::log_router::LogReceiver;
    use std::cell::RefCell;

    #[derive(Default)]
    struct RecordingReceiver {
        entries: RefCell<Vec<Dict>>,
    }

    impl LogReceiver for RecordingReceiver {
        fn log_entry(&self, entry: &Dict) {
            self.entries.borrow_mut().push(entry.clone());
        }
    }

    impl RecordingReceiver {
        fn texts(&self) -> Vec<String> {
            self.entries
                .borrow()
                .iter()
                .map(|entry| {
                    entry
                        .get("value")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string()
                })
                .collect()
        }
    }

    // The manager is first, so that it is dropped before the router, as the C++
    // test requires.
    struct Fixture {
        manager: Rc<dyn RoutingLogManager>,
        buffering_manager: Rc<dyn BufferingLogManager>,
        router: Rc<LogRouter>,
        receiver: Rc<RecordingReceiver>,
        notifications: Rc<Cell<u32>>,
    }

    const TEST_TEXT: &str = "abcd1234";

    fn make_fixture() -> Fixture {
        let router = Rc::new(LogRouter::new());
        let notifications = Rc::new(Cell::new(0));
        let counter = notifications.clone();
        let manager = create_routing_log_manager(
            Some(&router),
            Some(Box::new(move || counter.set(counter.get() + 1))),
        );
        Fixture {
            manager,
            buffering_manager: create_buffering_log_manager(),
            router,
            receiver: Rc::new(RecordingReceiver::default()),
            notifications,
        }
    }

    fn routing(fixture: &Fixture) -> &dyn RoutingLogManager {
        fixture.manager.as_ref()
    }

    fn receiver_handle(fixture: &Fixture) -> Rc<dyn LogReceiver> {
        fixture.receiver.clone()
    }

    #[test]
    fn log_no_receiver() {
        let fixture = make_fixture();
        log_af_to_manager(routing(&fixture), |b| {
            b.text(TEST_TEXT);
        });
        assert!(fixture.receiver.texts().is_empty());
        assert!(!routing(&fixture).is_logging_active());
    }

    #[test]
    fn log_attach_receiver() {
        let fixture = make_fixture();
        assert!(!routing(&fixture).is_logging_active());
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert_eq!(fixture.notifications.get(), 1);
        assert!(routing(&fixture).is_logging_active());
        log_af_to_manager(routing(&fixture), |b| {
            b.text(TEST_TEXT);
        });
        assert_eq!(fixture.receiver.texts(), vec![TEST_TEXT.to_string()]);
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
        assert_eq!(fixture.notifications.get(), 2);
        assert!(!routing(&fixture).is_logging_active());
    }

    #[test]
    fn log_detach_receiver() {
        let fixture = make_fixture();
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert!(routing(&fixture).is_logging_active());
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
        assert!(!routing(&fixture).is_logging_active());
        log_af_to_manager(routing(&fixture), |b| {
            b.text(TEST_TEXT);
        });
        assert!(fixture.receiver.texts().is_empty());
    }

    #[test]
    fn log_buffering_entries_when_flushed() {
        let fixture = make_fixture();
        log_af_to_manager(fixture.buffering_manager.as_ref(), |b| {
            b.text(TEST_TEXT);
        });
        log_af_to_manager(fixture.buffering_manager.as_ref(), |b| {
            b.text(TEST_TEXT);
        });
        assert!(!routing(&fixture).is_logging_active());
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert!(routing(&fixture).is_logging_active());
        // After flushing the buffering log manager, text should be passed.
        fixture.buffering_manager.flush(routing(&fixture));
        assert_eq!(
            fixture.receiver.texts(),
            vec![TEST_TEXT.to_string(), TEST_TEXT.to_string()]
        );
        // Flushing a second time has no effect because the buffer is now empty.
        fixture.buffering_manager.flush(routing(&fixture));
        assert_eq!(fixture.receiver.texts().len(), 2);
        // After logging again and flushing, the new text is passed.
        log_af_to_manager(fixture.buffering_manager.as_ref(), |b| {
            b.text(TEST_TEXT);
        });
        log_af_to_manager(fixture.buffering_manager.as_ref(), |b| {
            b.text(TEST_TEXT);
        });
        fixture.buffering_manager.flush(routing(&fixture));
        assert_eq!(fixture.receiver.texts().len(), 4);
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
    }

    #[test]
    fn no_callback_does_not_crash() {
        let router = Rc::new(LogRouter::new());
        let manager = create_routing_log_manager(Some(&router), None);
        let receiver: Rc<dyn LogReceiver> = Rc::new(RecordingReceiver::default());
        router.register_receiver(&receiver);
        router.unregister_receiver(&receiver);
        assert!(!manager.is_logging_active());
    }

    #[test]
    fn set_suspended_with_active_logging() {
        let fixture = make_fixture();
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert!(routing(&fixture).is_logging_active());
        routing(&fixture).set_suspended(true);
        assert_eq!(fixture.notifications.get(), 2);
        assert!(!routing(&fixture).is_logging_active());
        routing(&fixture).set_suspended(false);
        assert_eq!(fixture.notifications.get(), 3);
        assert!(routing(&fixture).is_logging_active());
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
        assert_eq!(fixture.notifications.get(), 4);
        assert!(!routing(&fixture).is_logging_active());
    }

    #[test]
    fn set_suspended_with_inactive_logging() {
        let fixture = make_fixture();
        assert!(!routing(&fixture).is_logging_active());
        routing(&fixture).set_suspended(true);
        assert!(!routing(&fixture).is_logging_active());
        routing(&fixture).set_suspended(false);
        assert!(!routing(&fixture).is_logging_active());
        // Nothing changed, so no notification was sent.
        assert_eq!(fixture.notifications.get(), 0);
    }

    #[test]
    fn interleave_suspend_and_logging_activation_suspend_first() {
        let fixture = make_fixture();
        routing(&fixture).set_suspended(true);
        assert!(!routing(&fixture).is_logging_active());
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert!(!routing(&fixture).is_logging_active());
        // No notification while the manager is suspended.
        assert_eq!(fixture.notifications.get(), 0);
        routing(&fixture).set_suspended(false);
        assert!(routing(&fixture).is_logging_active());
        assert_eq!(fixture.notifications.get(), 1);
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
        assert!(!routing(&fixture).is_logging_active());
        assert_eq!(fixture.notifications.get(), 2);
    }

    #[test]
    fn interleave_suspend_and_logging_activation_active_first() {
        let fixture = make_fixture();
        assert!(!routing(&fixture).is_logging_active());
        fixture.router.register_receiver(&receiver_handle(&fixture));
        assert!(routing(&fixture).is_logging_active());
        assert_eq!(fixture.notifications.get(), 1);
        routing(&fixture).set_suspended(true);
        assert!(!routing(&fixture).is_logging_active());
        assert_eq!(fixture.notifications.get(), 2);
        fixture
            .router
            .unregister_receiver(&receiver_handle(&fixture));
        assert!(!routing(&fixture).is_logging_active());
        // Unregistering while suspended does not notify.
        assert_eq!(fixture.notifications.get(), 2);
        routing(&fixture).set_suspended(false);
        assert!(!routing(&fixture).is_logging_active());
        assert_eq!(fixture.notifications.get(), 2);
    }
}
