// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/eche_connection_status_handler.h` and `.cc`.
//!
//! The handler receives connection status from the phone through a mojo
//! `ConnectionStatusObserver`, and tells its observers what the UI should show.
//! Time comes from the [`TaskQueue`] it is given, which is also where its timer
//! runs, so tests can move time forward.
//!
//! The handler is used through an `Rc`, because its mojo receiver and its timer
//! hold weak references to it. Its methods take `&self`: the C++ state is kept in
//! `Cell`s and `RefCell`s, and no borrow is held while an observer runs.
//!
//! Logging (`PA_LOG`) is not ported.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_mojom::ash::webui::eche_app_ui::mojom::eche_app::{
    ConnectionStatus, ConnectionStatusObserver,
};
use chromium_mojom::bindings::{PendingReceiver, Receiver};

use crate::feature_status::FeatureStatus;

/// `kBackgroundConnectionAttemptThrottleTimeout`.
const BACKGROUND_CONNECTION_ATTEMPT_THROTTLE_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);

/// `kConnectionStatusResetTimeout`.
const CONNECTION_STATUS_RESET_TIMEOUT: TimeDelta = TimeDelta::from_minutes(10);

/// `EcheConnectionStatusHandler::Observer`. The methods that an observer does not
/// need do nothing, as in C++.
pub trait Observer {
    /// Includes connection status changes for all connections (app stream +
    /// pre-warm).
    fn on_connection_status_changed(&self, _connection_status: ConnectionStatus) {}

    /// For determining when app streaming is allowed in UI.
    fn on_connection_status_for_ui_changed(&self, _connection_status: ConnectionStatus) {}

    fn on_request_background_connection_attempt(&self) {}

    fn on_request_close_connection(&self) {}

    fn on_connection_closed(&self) {}
}

/// `EcheConnectionStatusHandler`.
pub struct EcheConnectionStatusHandler {
    /// The handler as an `Rc`, for the timer and the receiver.
    self_weak: Weak<Self>,
    task_queue: TaskQueue,
    observer_list: ObserverList<dyn Observer>,
    connection_status_for_ui: Cell<ConnectionStatus>,
    last_update_timestamp: Cell<Time>,
    /// Tracks the current status of the eche connection (app stream or
    /// background).
    is_connecting_or_connected: Cell<bool>,
    /// The timer of `CheckConnectionStatusForUi`, while it is pending.
    status_check_delay_timer: Cell<Option<TaskId>>,
    feature_status: Cell<FeatureStatus>,
    connection_status_receiver: RefCell<Option<Receiver<dyn ConnectionStatusObserver>>>,
}

/// The mojo target of the receiver. It holds a `Weak`, so that the receiver does
/// not keep the handler alive.
struct ReceiverTarget(Weak<EcheConnectionStatusHandler>);

impl ConnectionStatusObserver for ReceiverTarget {
    fn on_connection_status_changed(&self, connection_status: ConnectionStatus) {
        if let Some(handler) = self.0.upgrade() {
            ConnectionStatusObserver::on_connection_status_changed(&*handler, connection_status);
        }
    }
}

impl EcheConnectionStatusHandler {
    /// `EcheConnectionStatusHandler()`.
    pub fn new(task_queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|self_weak| Self {
            self_weak: self_weak.clone(),
            task_queue,
            observer_list: ObserverList::default(),
            connection_status_for_ui: Cell::new(ConnectionStatus::kConnectionStatusDisconnected),
            last_update_timestamp: Cell::new(Time::default()),
            is_connecting_or_connected: Cell::new(false),
            status_check_delay_timer: Cell::new(None),
            feature_status: Cell::new(FeatureStatus::Disconnected),
            connection_status_receiver: RefCell::new(None),
        })
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observer_list.remove(observer);
    }

    /// `CheckConnectionStatusForUi`. Checks on the status of the connection to be
    /// used for deciding whether app streaming should be allowed on the current
    /// connection. Triggers `OnConnectionStatusForUiChanged()`.
    pub fn check_connection_status_for_ui(&self) {
        if self.feature_status.get() != FeatureStatus::Connected {
            return;
        }
        if self.is_connecting_or_connected.get() {
            // Already have an active connection (connecting or connected), new
            // background connection attempt is not required.
            return;
        }
        if let Some(timer) = self.status_check_delay_timer.take() {
            self.task_queue.cancel(timer);
        }

        let time_since_last_check = self.task_queue.now() - self.last_update_timestamp.get();
        if time_since_last_check > BACKGROUND_CONNECTION_ATTEMPT_THROTTLE_TIMEOUT {
            self.notify_request_background_connection_attempt();
        }
        if time_since_last_check > CONNECTION_STATUS_RESET_TIMEOUT
            && self.connection_status_for_ui.get() == ConnectionStatus::kConnectionStatusConnected
        {
            // Blocks the UI: the connection has been quiet for too long.
            self.connection_status_for_ui
                .set(ConnectionStatus::kConnectionStatusConnecting);
        }
        self.notify_connection_status_for_ui_changed(self.connection_status_for_ui.get());
    }

    /// `SetConnectionStatusForUi`.
    pub fn set_connection_status_for_ui(&self, connection_status: ConnectionStatus) {
        self.last_update_timestamp.set(self.task_queue.now());
        if self.connection_status_for_ui.get() == connection_status {
            return;
        }
        self.connection_status_for_ui.set(connection_status);
        self.notify_connection_status_for_ui_changed(connection_status);
    }

    /// `OnFeatureStatusChanged`. The handler of `EcheFeatureStatusProvider`.
    pub fn on_feature_status_changed(&self, feature_status: FeatureStatus) {
        self.feature_status.set(feature_status);
        match feature_status {
            FeatureStatus::Ineligible
            | FeatureStatus::Disabled
            | FeatureStatus::Disconnected
            | FeatureStatus::DependentFeature
            | FeatureStatus::DependentFeaturePending => self.reset_connection_status(),
            FeatureStatus::Connecting => {}
            FeatureStatus::Connected => {
                // A new timer replaces the old one, which stops it.
                if let Some(old_timer) = self.status_check_delay_timer.take() {
                    self.task_queue.cancel(old_timer);
                }
                let handler = self.self_weak.clone();
                let timer = self
                    .task_queue
                    .post_delayed(TimeDelta::from_secs(1), move || {
                        if let Some(handler) = handler.upgrade() {
                            handler.check_connection_status_for_ui();
                        }
                    });
                self.status_check_delay_timer.set(Some(timer));
            }
        }
    }

    /// `NotifyRequestCloseConnection`. Proxy to request that the webui shut down
    /// the connection.
    pub fn notify_request_close_connection(&self) {
        self.observer_list.notify(|observer| {
            observer.on_request_close_connection();
            observer.on_connection_closed();
        });
    }

    /// `NotifyConnectionClosed`.
    pub fn notify_connection_closed(&self) {
        self.observer_list
            .notify(|observer| observer.on_connection_closed());
    }

    /// `Bind`. Replaces the receiver that is bound, if any.
    pub fn bind(&self, receiver: PendingReceiver<dyn ConnectionStatusObserver>) {
        // The old receiver is dropped first, which closes its pipe.
        let old = self.connection_status_receiver.replace(None);
        drop(old);
        let target: Rc<dyn ConnectionStatusObserver> =
            Rc::new(ReceiverTarget(self.self_weak.clone()));
        let bound = receiver.bind(target);
        self.connection_status_receiver.replace(Some(bound));
    }

    /// `connection_status_for_ui()`.
    pub fn connection_status_for_ui(&self) -> ConnectionStatus {
        self.connection_status_for_ui.get()
    }

    /// `set_feature_status_for_test`.
    pub fn set_feature_status_for_test(&self, feature_status: FeatureStatus) {
        self.feature_status.set(feature_status);
    }

    /// `is_connecting_or_connected_for_test`.
    pub fn is_connecting_or_connected_for_test(&self) -> bool {
        self.is_connecting_or_connected.get()
    }

    fn notify_connection_status_changed(&self, connection_status: ConnectionStatus) {
        self.observer_list
            .notify(|observer| observer.on_connection_status_changed(connection_status));
    }

    fn notify_connection_status_for_ui_changed(&self, connection_status: ConnectionStatus) {
        self.observer_list
            .notify(|observer| observer.on_connection_status_for_ui_changed(connection_status));
    }

    fn notify_request_background_connection_attempt(&self) {
        self.observer_list
            .notify(|observer| observer.on_request_background_connection_attempt());
    }

    fn reset_connection_status(&self) {
        self.is_connecting_or_connected.set(false);
        self.last_update_timestamp.set(Time::default());
        self.connection_status_for_ui
            .set(ConnectionStatus::kConnectionStatusConnecting);
        self.notify_connection_status_for_ui_changed(self.connection_status_for_ui.get());
    }
}

impl ConnectionStatusObserver for EcheConnectionStatusHandler {
    /// `OnConnectionStatusChanged`. The mojo method of the connection.
    fn on_connection_status_changed(&self, connection_status: ConnectionStatus) {
        self.notify_connection_status_changed(connection_status);
        // Anytime we have a successful connection to the phone (app stream or
        // prewarm) we should make sure the UI is enabled. Failures triggered from
        // background connection attempts as app stream failures can happen for
        // other reasons, these are updated from EcheTray.
        match connection_status {
            ConnectionStatus::kConnectionStatusConnected => {
                self.set_connection_status_for_ui(connection_status);
                self.is_connecting_or_connected.set(true);
            }
            ConnectionStatus::kConnectionStatusConnecting => {
                self.is_connecting_or_connected.set(true);
            }
            ConnectionStatus::kConnectionStatusDisconnected
            | ConnectionStatus::kConnectionStatusFailed => {
                self.is_connecting_or_connected.set(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Counts the calls of each observer method, and keeps the last statuses.
    struct FakeObserver {
        num_connection_status_changed_calls: Cell<usize>,
        num_connection_status_for_ui_changed_calls: Cell<usize>,
        num_request_background_connection_attempt_calls: Cell<usize>,
        num_request_close_connection_calls: Cell<usize>,
        num_connection_closed_calls: Cell<usize>,
        last_connection_changed_status: Cell<ConnectionStatus>,
        last_connection_for_ui_changed_status: Cell<ConnectionStatus>,
    }

    impl Default for FakeObserver {
        fn default() -> Self {
            Self {
                num_connection_status_changed_calls: Cell::new(0),
                num_connection_status_for_ui_changed_calls: Cell::new(0),
                num_request_background_connection_attempt_calls: Cell::new(0),
                num_request_close_connection_calls: Cell::new(0),
                num_connection_closed_calls: Cell::new(0),
                last_connection_changed_status: Cell::new(
                    ConnectionStatus::kConnectionStatusDisconnected,
                ),
                last_connection_for_ui_changed_status: Cell::new(
                    ConnectionStatus::kConnectionStatusDisconnected,
                ),
            }
        }
    }

    impl Observer for FakeObserver {
        fn on_connection_status_changed(&self, connection_status: ConnectionStatus) {
            self.num_connection_status_changed_calls
                .set(self.num_connection_status_changed_calls.get() + 1);
            self.last_connection_changed_status.set(connection_status);
        }

        fn on_connection_status_for_ui_changed(&self, connection_status: ConnectionStatus) {
            self.num_connection_status_for_ui_changed_calls
                .set(self.num_connection_status_for_ui_changed_calls.get() + 1);
            self.last_connection_for_ui_changed_status
                .set(connection_status);
        }

        fn on_request_background_connection_attempt(&self) {
            self.num_request_background_connection_attempt_calls
                .set(self.num_request_background_connection_attempt_calls.get() + 1);
        }

        fn on_request_close_connection(&self) {
            self.num_request_close_connection_calls
                .set(self.num_request_close_connection_calls.get() + 1);
        }

        fn on_connection_closed(&self) {
            self.num_connection_closed_calls
                .set(self.num_connection_closed_calls.get() + 1);
        }
    }

    /// `EcheConnectionStatusHandlerTest`.
    struct Fixture {
        task_queue: TaskQueue,
        handler: Rc<EcheConnectionStatusHandler>,
        fake_observer: Rc<FakeObserver>,
        fake_observer_dyn: Rc<dyn Observer>,
    }

    impl Fixture {
        /// `SetUp`. The task queue runs on mock time.
        fn new() -> Self {
            let task_queue = TaskQueue::default();
            let handler = EcheConnectionStatusHandler::new(task_queue.clone());
            let fake_observer = Rc::new(FakeObserver::default());
            let fake_observer_dyn: Rc<dyn Observer> = fake_observer.clone();
            handler.add_observer(&fake_observer_dyn);
            Self {
                task_queue,
                handler,
                fake_observer,
                fake_observer_dyn,
            }
        }

        /// `TearDown`.
        fn tear_down(self) {
            self.handler.remove_observer(&self.fake_observer_dyn);
        }

        fn notify_connection_status_changed(&self, status: ConnectionStatus) {
            self.handler.on_connection_status_changed(status);
        }

        fn set_feature_status(&self, feature_status: FeatureStatus) {
            self.handler.set_feature_status_for_test(feature_status);
        }

        fn is_connecting_or_connected(&self) -> bool {
            self.handler.is_connecting_or_connected_for_test()
        }

        fn num_connection_status_changed_calls(&self) -> usize {
            self.fake_observer.num_connection_status_changed_calls.get()
        }

        fn num_connection_status_for_ui_changed_calls(&self) -> usize {
            self.fake_observer
                .num_connection_status_for_ui_changed_calls
                .get()
        }

        fn num_request_background_connection_attempt_calls(&self) -> usize {
            self.fake_observer
                .num_request_background_connection_attempt_calls
                .get()
        }

        fn last_connection_changed_status(&self) -> ConnectionStatus {
            self.fake_observer.last_connection_changed_status.get()
        }

        fn last_connection_for_ui_changed_status(&self) -> ConnectionStatus {
            self.fake_observer
                .last_connection_for_ui_changed_status
                .get()
        }

        fn connection_status_for_ui(&self) -> ConnectionStatus {
            self.handler.connection_status_for_ui()
        }
    }

    use ConnectionStatus::{
        kConnectionStatusConnected as Connected, kConnectionStatusConnecting as Connecting,
        kConnectionStatusDisconnected as Disconnected, kConnectionStatusFailed as Failed,
    };

    #[test]
    fn on_connection_status_changed() {
        let f = Fixture::new();
        assert_eq!(f.last_connection_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_changed_calls(), 0);
        assert!(!f.is_connecting_or_connected());

        f.notify_connection_status_changed(Connecting);
        assert_eq!(f.last_connection_changed_status(), Connecting);
        assert_eq!(f.num_connection_status_changed_calls(), 1);
        assert!(f.is_connecting_or_connected());

        f.notify_connection_status_changed(Connected);
        assert_eq!(f.last_connection_changed_status(), Connected);
        assert_eq!(f.num_connection_status_changed_calls(), 2);
        assert!(f.is_connecting_or_connected());

        f.notify_connection_status_changed(Failed);
        assert_eq!(f.last_connection_changed_status(), Failed);
        assert_eq!(f.num_connection_status_changed_calls(), 3);
        assert!(!f.is_connecting_or_connected());

        f.notify_connection_status_changed(Disconnected);
        assert_eq!(f.last_connection_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_changed_calls(), 4);
        assert!(!f.is_connecting_or_connected());
        f.tear_down();
    }

    #[test]
    fn check_connection_status_for_ui() {
        let f = Fixture::new();
        f.set_feature_status(FeatureStatus::Disconnected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 0);
        assert!(!f.is_connecting_or_connected());

        f.notify_connection_status_changed(Connecting);
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 0);
        assert_eq!(f.num_connection_status_changed_calls(), 1);
        assert!(f.is_connecting_or_connected());

        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 0);
        assert!(f.is_connecting_or_connected());

        f.notify_connection_status_changed(Connected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 1);
        assert!(f.is_connecting_or_connected());

        f.set_feature_status(FeatureStatus::Connected);
        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_changed_status(), Connected);
        assert_eq!(f.num_connection_status_changed_calls(), 2);
        assert!(f.is_connecting_or_connected());
        f.tear_down();
    }

    #[test]
    fn check_connection_status_for_ui_time_since_last_check_increases() {
        let f = Fixture::new();
        f.set_feature_status(FeatureStatus::Disconnected);
        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 0);
        assert_eq!(f.num_request_background_connection_attempt_calls(), 0);
        assert!(!f.is_connecting_or_connected());

        f.notify_connection_status_changed(Connected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 1);
        assert!(f.is_connecting_or_connected());

        // After more than 10 seconds pass, extra calls should happen when there is no
        // active stream.
        f.notify_connection_status_changed(Disconnected);
        f.set_feature_status(FeatureStatus::Connected);
        f.task_queue.fast_forward_by(TimeDelta::from_secs(11));
        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 2);
        assert_eq!(f.num_request_background_connection_attempt_calls(), 1);
        assert!(!f.is_connecting_or_connected());

        // After more than 10 seconds pass, no extra calls should happen if there's an
        // active stream.
        f.notify_connection_status_changed(Connected);
        f.task_queue.fast_forward_by(TimeDelta::from_secs(11));
        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 2); // no change
        assert_eq!(f.num_request_background_connection_attempt_calls(), 1); // no change
        assert!(f.is_connecting_or_connected()); // no change

        // Reset to Disconnected
        f.handler.set_connection_status_for_ui(Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 3);
        assert_eq!(f.num_request_background_connection_attempt_calls(), 1);
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert!(f.is_connecting_or_connected());

        // After more than 10 minutes pass, state should go back to Connecting.
        f.handler.set_connection_status_for_ui(Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 4);
        assert!(f.is_connecting_or_connected());

        f.notify_connection_status_changed(Disconnected);
        f.task_queue.fast_forward_by(TimeDelta::from_minutes(11));
        f.handler.check_connection_status_for_ui();
        assert_eq!(f.last_connection_for_ui_changed_status(), Connecting);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 5);
        assert_eq!(f.num_request_background_connection_attempt_calls(), 2);
        assert!(!f.is_connecting_or_connected());
        f.tear_down();
    }

    #[test]
    fn set_connection_status_for_ui() {
        let f = Fixture::new();
        f.handler.set_connection_status_for_ui(Disconnected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 0);
        assert!(!f.is_connecting_or_connected());

        f.handler.set_connection_status_for_ui(Connecting);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connecting);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 1);
        assert!(!f.is_connecting_or_connected());

        f.handler.set_connection_status_for_ui(Connected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 2);
        assert!(!f.is_connecting_or_connected());

        f.handler.set_connection_status_for_ui(Failed);
        assert_eq!(f.last_connection_for_ui_changed_status(), Failed);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 3);
        assert!(!f.is_connecting_or_connected());

        f.handler.set_connection_status_for_ui(Disconnected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Disconnected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 4);
        assert!(!f.is_connecting_or_connected());
        f.tear_down();
    }

    #[test]
    fn on_feature_status_changed() {
        let f = Fixture::new();
        f.handler
            .on_feature_status_changed(FeatureStatus::Disconnected);
        // always resets to "loading" on disconnections.
        assert_eq!(f.last_connection_for_ui_changed_status(), Connecting);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 1);
        assert!(!f.is_connecting_or_connected());

        f.handler.set_connection_status_for_ui(Connected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 2);
        assert!(!f.is_connecting_or_connected());

        f.handler
            .on_feature_status_changed(FeatureStatus::Connected);
        f.task_queue.fast_forward_by(TimeDelta::from_secs(2));
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 3);
        assert!(!f.is_connecting_or_connected());
        f.tear_down();
    }

    #[test]
    fn reentrant_observer_notification() {
        /// Calls back into the handler from its notifications.
        struct ReentrantObserver {
            handler: Weak<EcheConnectionStatusHandler>,
        }

        impl Observer for ReentrantObserver {
            fn on_connection_status_changed(&self, connection_status: ConnectionStatus) {
                let Some(handler) = self.handler.upgrade() else {
                    return;
                };
                if connection_status == Connected {
                    handler.set_connection_status_for_ui(connection_status);
                    handler.notify_request_close_connection();
                } else if connection_status == Disconnected {
                    handler.set_connection_status_for_ui(Failed);
                    handler.notify_connection_closed();
                }
            }
        }

        let f = Fixture::new();
        let reentrant: Rc<dyn Observer> = Rc::new(ReentrantObserver {
            handler: Rc::downgrade(&f.handler),
        });
        f.handler.add_observer(&reentrant);
        let trailing = Rc::new(FakeObserver::default());
        let trailing_dyn: Rc<dyn Observer> = trailing.clone();
        f.handler.add_observer(&trailing_dyn);

        f.notify_connection_status_changed(Connected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Connected);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 1);
        assert_eq!(f.fake_observer.num_request_close_connection_calls.get(), 1);
        assert_eq!(f.fake_observer.num_connection_closed_calls.get(), 1);
        assert_eq!(trailing.num_connection_status_changed_calls.get(), 1);
        assert_eq!(trailing.last_connection_changed_status.get(), Connected);
        assert_eq!(trailing.num_connection_status_for_ui_changed_calls.get(), 1);
        assert_eq!(trailing.num_request_close_connection_calls.get(), 1);
        assert_eq!(trailing.num_connection_closed_calls.get(), 1);

        f.notify_connection_status_changed(Disconnected);
        assert_eq!(f.last_connection_for_ui_changed_status(), Failed);
        assert_eq!(f.num_connection_status_for_ui_changed_calls(), 2);
        assert_eq!(f.fake_observer.num_request_close_connection_calls.get(), 1);
        assert_eq!(f.fake_observer.num_connection_closed_calls.get(), 2);
        assert_eq!(trailing.num_connection_status_changed_calls.get(), 2);
        assert_eq!(trailing.last_connection_changed_status.get(), Disconnected);
        assert_eq!(trailing.num_connection_status_for_ui_changed_calls.get(), 2);
        assert_eq!(trailing.num_request_close_connection_calls.get(), 1);
        assert_eq!(trailing.num_connection_closed_calls.get(), 2);
        assert_eq!(f.connection_status_for_ui(), Failed);
        f.handler.remove_observer(&trailing_dyn);
        f.tear_down();
    }
}
