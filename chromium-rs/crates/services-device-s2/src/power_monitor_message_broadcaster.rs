// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/power_monitor/power_monitor_message_broadcaster.h`
//! and `power_monitor_message_broadcaster.cc`.
//!
//! The broadcaster observes the process-wide power monitor, and sends its
//! changes to every client that connected through `PowerMonitor::AddClient()`.
//!
//! `base::PowerMonitor` is not in any crate. Its calls are the trait
//! [`PowerMonitorSource`], which the caller supplies, along with the two
//! observer traits [`PowerStateObserver`] and [`PowerSuspendObserver`].
//!
//! The C++ `RemoteSet` has no way to address one element, but `AddClient()`
//! sends to the client it has just added. So the clients are kept in a
//! `BTreeMap` by element id, in the order they were added.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::mojo::public::mojom::base::battery_power_status::BatteryPowerStatus;
use chromium_mojom::services::device::public::mojom::power_monitor::{
    PowerMonitor, PowerMonitorClient,
};

/// `base::PowerStateObserver`.
pub trait PowerStateObserver {
    /// `OnBatteryPowerStatusChange()`.
    fn on_battery_power_status_change(&self, battery_power_status: BatteryPowerStatus);
}

/// `base::PowerSuspendObserver`.
pub trait PowerSuspendObserver {
    /// `OnSuspend()`.
    fn on_suspend(&self);
    /// `OnResume()`.
    fn on_resume(&self);
}

/// `base::PowerMonitor::GetInstance()`: the observers and the state.
pub trait PowerMonitorSource {
    /// `IsInitialized()`.
    fn is_initialized(&self) -> bool;
    /// `GetBatteryPowerStatus()`.
    fn battery_power_status(&self) -> BatteryPowerStatus;
    /// `AddPowerStateObserver()`.
    fn add_power_state_observer(&self, observer: Rc<dyn PowerStateObserver>);
    /// `RemovePowerStateObserver()`, by identity.
    fn remove_power_state_observer(&self, observer: &Rc<dyn PowerStateObserver>);
    /// `AddPowerSuspendObserver()`.
    fn add_power_suspend_observer(&self, observer: Rc<dyn PowerSuspendObserver>);
    /// `RemovePowerSuspendObserver()`, by identity.
    fn remove_power_suspend_observer(&self, observer: &Rc<dyn PowerSuspendObserver>);
}

/// The state that the observers and the mojo target share. Held weakly by
/// them, as the C++ objects are owned by the broadcaster.
struct BroadcasterState {
    source: Rc<dyn PowerMonitorSource>,
    clients: BTreeMap<u64, Remote<dyn PowerMonitorClient>>,
    next_id: u64,
    battery_power_status: BatteryPowerStatus,
}

/// Calls made to the clients are posted, so no borrow of the state is held
/// while a client runs.
fn on_battery_power_status_change(
    state: &RefCell<BroadcasterState>,
    battery_power_status: BatteryPowerStatus,
) {
    let mut state = state.borrow_mut();
    state.battery_power_status = battery_power_status;
    for client in state.clients.values() {
        client.call(move |client| client.power_state_change(battery_power_status));
    }
}

/// `AddClient()`.
fn add_client(
    state_rc: &Rc<RefCell<BroadcasterState>>,
    power_monitor_client: PendingRemote<dyn PowerMonitorClient>,
) {
    let element_id = {
        let mut state = state_rc.borrow_mut();
        let element_id = state.next_id;
        state.next_id += 1;
        let remote = power_monitor_client.bind();
        let weak = Rc::downgrade(state_rc);
        // A client that disconnects is removed, as a RemoteSet does.
        remote.set_disconnect_handler(move || {
            if let Some(state) = weak.upgrade() {
                let removed = state.borrow_mut().clients.remove(&element_id);
                drop(removed);
            }
        });
        state.clients.insert(element_id, remote);
        element_id
    };

    let source = state_rc.borrow().source.clone();
    if !source.is_initialized() {
        return;
    }
    let battery_power_status = source.battery_power_status();

    // If the state has changed since we last checked, update all clients.
    let current = state_rc.borrow().battery_power_status;
    if battery_power_status != current {
        on_battery_power_status_change(state_rc, battery_power_status);
        return;
    }

    // New clients default to kUnknown. Only update this new client if the
    // battery power status isn't unknown.
    if current != BatteryPowerStatus::kUnknown {
        let state = state_rc.borrow();
        if let Some(client) = state.clients.get(&element_id) {
            client.call(move |client| client.power_state_change(current));
        }
    }
}

/// The observer of the power monitor. It holds the state weakly, as the
/// broadcaster owns the state and removes the observer when it is dropped.
struct Observer {
    state: Weak<RefCell<BroadcasterState>>,
}

impl PowerStateObserver for Observer {
    fn on_battery_power_status_change(&self, battery_power_status: BatteryPowerStatus) {
        if let Some(state) = self.state.upgrade() {
            on_battery_power_status_change(&state, battery_power_status);
        }
    }
}

impl PowerSuspendObserver for Observer {
    fn on_suspend(&self) {
        if let Some(state) = self.state.upgrade() {
            for client in state.borrow().clients.values() {
                client.call(|client| client.suspend());
            }
        }
    }

    fn on_resume(&self) {
        if let Some(state) = self.state.upgrade() {
            for client in state.borrow().clients.values() {
                client.call(|client| client.resume());
            }
        }
    }
}

/// The `PowerMonitor` interface that is bound to receivers. It holds the state
/// weakly, so that the receivers do not keep the broadcaster alive.
struct MonitorTarget {
    state: Weak<RefCell<BroadcasterState>>,
}

impl PowerMonitor for MonitorTarget {
    fn add_client(&self, power_monitor_client: PendingRemote<dyn PowerMonitorClient>) {
        if let Some(state) = self.state.upgrade() {
            add_client(&state, power_monitor_client);
        }
    }
}

/// `PowerMonitorMessageBroadcaster`.
pub struct PowerMonitorMessageBroadcaster {
    state: Rc<RefCell<BroadcasterState>>,
    receivers: ReceiverSet<dyn PowerMonitor>,
    state_observer: Rc<dyn PowerStateObserver>,
    suspend_observer: Rc<dyn PowerSuspendObserver>,
}

impl PowerMonitorMessageBroadcaster {
    /// The constructor: observes `source`, in the order of the C++ code.
    pub fn new(source: Rc<dyn PowerMonitorSource>) -> Self {
        let state = Rc::new(RefCell::new(BroadcasterState {
            source: source.clone(),
            clients: BTreeMap::new(),
            next_id: 1,
            battery_power_status: BatteryPowerStatus::kUnknown,
        }));
        let observer = Rc::new(Observer {
            state: Rc::downgrade(&state),
        });
        let state_observer: Rc<dyn PowerStateObserver> = observer.clone();
        let suspend_observer: Rc<dyn PowerSuspendObserver> = observer;
        source.add_power_suspend_observer(suspend_observer.clone());
        source.add_power_state_observer(state_observer.clone());
        Self {
            state,
            receivers: ReceiverSet::default(),
            state_observer,
            suspend_observer,
        }
    }

    /// `Bind()`: serves `PowerMonitor` calls on `receiver`.
    pub fn bind(&self, receiver: PendingReceiver<dyn PowerMonitor>) {
        let target: Rc<dyn PowerMonitor> = Rc::new(MonitorTarget {
            state: Rc::downgrade(&self.state),
        });
        self.receivers.add(target, receiver);
    }

    /// The number of receivers that are bound.
    pub fn receiver_count(&self) -> usize {
        self.receivers.len()
    }

    /// The number of clients that are connected.
    pub fn client_count(&self) -> usize {
        self.state.borrow().clients.len()
    }
}

impl Drop for PowerMonitorMessageBroadcaster {
    fn drop(&mut self) {
        let source = self.state.borrow().source.clone();
        source.remove_power_suspend_observer(&self.suspend_observer);
        source.remove_power_state_observer(&self.state_observer);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};

    use super::*;

    #[derive(Debug, PartialEq)]
    enum Event {
        PowerState(BatteryPowerStatus),
        Suspend,
        Resume,
    }

    /// A client that records what it is sent.
    #[derive(Default)]
    struct MockClient {
        events: RefCell<Vec<Event>>,
    }

    impl PowerMonitorClient for MockClient {
        fn power_state_change(&self, battery_power_status: BatteryPowerStatus) {
            self.events
                .borrow_mut()
                .push(Event::PowerState(battery_power_status));
        }

        fn suspend(&self) {
            self.events.borrow_mut().push(Event::Suspend);
        }

        fn resume(&self) {
            self.events.borrow_mut().push(Event::Resume);
        }
    }

    /// A fake `base::PowerMonitor`. Its events are generated by the test.
    struct FakeSource {
        initialized: Cell<bool>,
        status: Cell<BatteryPowerStatus>,
        state_observers: RefCell<Vec<Rc<dyn PowerStateObserver>>>,
        suspend_observers: RefCell<Vec<Rc<dyn PowerSuspendObserver>>>,
    }

    impl FakeSource {
        fn new() -> Self {
            Self {
                initialized: Cell::new(true),
                status: Cell::new(BatteryPowerStatus::kUnknown),
                state_observers: RefCell::new(Vec::new()),
                suspend_observers: RefCell::new(Vec::new()),
            }
        }

        fn generate_suspend(&self) {
            let observers = self.suspend_observers.borrow().clone();
            for observer in observers {
                observer.on_suspend();
            }
        }

        fn generate_resume(&self) {
            let observers = self.suspend_observers.borrow().clone();
            for observer in observers {
                observer.on_resume();
            }
        }

        fn generate_power_state(&self, status: BatteryPowerStatus) {
            self.status.set(status);
            let observers = self.state_observers.borrow().clone();
            for observer in observers {
                observer.on_battery_power_status_change(status);
            }
        }
    }

    impl PowerMonitorSource for FakeSource {
        fn is_initialized(&self) -> bool {
            self.initialized.get()
        }

        fn battery_power_status(&self) -> BatteryPowerStatus {
            self.status.get()
        }

        fn add_power_state_observer(&self, observer: Rc<dyn PowerStateObserver>) {
            self.state_observers.borrow_mut().push(observer);
        }

        fn remove_power_state_observer(&self, observer: &Rc<dyn PowerStateObserver>) {
            self.state_observers
                .borrow_mut()
                .retain(|o| !Rc::ptr_eq(o, observer));
        }

        fn add_power_suspend_observer(&self, observer: Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers.borrow_mut().push(observer);
        }

        fn remove_power_suspend_observer(&self, observer: &Rc<dyn PowerSuspendObserver>) {
            self.suspend_observers
                .borrow_mut()
                .retain(|o| !Rc::ptr_eq(o, observer));
        }
    }

    /// A client connected through a pipe, which the test keeps alive.
    struct Connected {
        client: Rc<MockClient>,
        _receiver: Receiver<dyn PowerMonitorClient>,
    }

    fn connect(tasks: &TaskQueue, broadcaster: &PowerMonitorMessageBroadcaster) -> Connected {
        let client = Rc::new(MockClient::default());
        let (pending_remote, pending_receiver) = pipe::<dyn PowerMonitorClient>(tasks);
        let receiver = pending_receiver.bind(client.clone());
        // The client is added the way the mojo target calls AddClient().
        add_client(&broadcaster.state, pending_remote);
        Connected {
            client,
            _receiver: receiver,
        }
    }

    fn run(tasks: &TaskQueue) {
        tasks.run_until_idle();
    }

    #[test]
    fn create_and_drop_removes_the_observers() {
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        assert_eq!(source.state_observers.borrow().len(), 1);
        assert_eq!(source.suspend_observers.borrow().len(), 1);
        drop(broadcaster);
        assert!(source.state_observers.borrow().is_empty());
        assert!(source.suspend_observers.borrow().is_empty());
    }

    #[test]
    fn suspend_and_resume_reach_every_client() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let first = connect(&tasks, &broadcaster);
        let second = connect(&tasks, &broadcaster);
        run(&tasks);
        assert_eq!(broadcaster.client_count(), 2);

        source.generate_suspend();
        source.generate_resume();
        run(&tasks);
        assert_eq!(
            *first.client.events.borrow(),
            vec![Event::Suspend, Event::Resume]
        );
        assert_eq!(
            *second.client.events.borrow(),
            vec![Event::Suspend, Event::Resume]
        );
    }

    #[test]
    fn battery_changes_are_broadcast_and_remembered() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let client = connect(&tasks, &broadcaster);
        run(&tasks);
        // The source is unknown, so the client gets nothing when it connects.
        assert!(client.client.events.borrow().is_empty());

        source.generate_power_state(BatteryPowerStatus::kBatteryPower);
        run(&tasks);
        assert_eq!(
            *client.client.events.borrow(),
            vec![Event::PowerState(BatteryPowerStatus::kBatteryPower)]
        );
    }

    #[test]
    fn a_new_client_is_updated_when_the_status_changed_since_last_check() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let first = connect(&tasks, &broadcaster);
        source.generate_power_state(BatteryPowerStatus::kExternalPower);
        run(&tasks);

        // The source says external power. The broadcaster has not seen it
        // yet, so every client is updated, including the new one.
        source.status.set(BatteryPowerStatus::kBatteryPower);
        let second = connect(&tasks, &broadcaster);
        run(&tasks);
        assert_eq!(
            *second.client.events.borrow(),
            vec![Event::PowerState(BatteryPowerStatus::kBatteryPower)]
        );
        assert_eq!(
            first.client.events.borrow().last(),
            Some(&Event::PowerState(BatteryPowerStatus::kBatteryPower))
        );
    }

    #[test]
    fn a_new_client_gets_the_known_status_when_nothing_changed() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let first = connect(&tasks, &broadcaster);
        source.generate_power_state(BatteryPowerStatus::kBatteryPower);
        run(&tasks);

        let second = connect(&tasks, &broadcaster);
        run(&tasks);
        assert_eq!(
            *second.client.events.borrow(),
            vec![Event::PowerState(BatteryPowerStatus::kBatteryPower)]
        );
        // The first client is not sent the status again.
        assert_eq!(first.client.events.borrow().len(), 1);
    }

    #[test]
    fn nothing_is_sent_when_the_monitor_is_not_initialized() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        source.initialized.set(false);
        source.status.set(BatteryPowerStatus::kBatteryPower);
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let client = connect(&tasks, &broadcaster);
        run(&tasks);
        assert!(client.client.events.borrow().is_empty());
        assert_eq!(broadcaster.client_count(), 1);
    }

    #[test]
    fn power_client_update_when_on_battery() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        source.status.set(BatteryPowerStatus::kBatteryPower);
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let client = connect(&tasks, &broadcaster);
        run(&tasks);
        // The status differs from the last one the broadcaster saw, so the
        // new client gets exactly one power state change.
        assert_eq!(
            *client.client.events.borrow(),
            vec![Event::PowerState(BatteryPowerStatus::kBatteryPower)]
        );
    }

    #[test]
    fn a_disconnected_client_is_removed() {
        let tasks = TaskQueue::default();
        let source = Rc::new(FakeSource::new());
        let broadcaster = PowerMonitorMessageBroadcaster::new(source.clone());
        let client = connect(&tasks, &broadcaster);
        run(&tasks);
        assert_eq!(broadcaster.client_count(), 1);
        // Dropping the receiver closes the pipe. The disconnect is reported
        // as a task.
        drop(client);
        run(&tasks);
        assert_eq!(broadcaster.client_count(), 0);
    }
}
