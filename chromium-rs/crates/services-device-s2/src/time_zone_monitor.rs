// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/device/time_zone_monitor/time_zone_monitor.h` and
//! `time_zone_monitor.cc`.
//!
//! The monitor keeps the last time zone sent to clients, and notifies them
//! when the host time zone changes. ICU is not in any crate, so its calls are
//! the traits [`IcuTimeZone`] (an `icu::TimeZone` value) and [`IcuRuntime`]
//! (the process default zone, which `createDefault()`, `adoptDefault()` and
//! `detectHostTimeZone()` act on).
//!
//! The factory `TimeZoneMonitor::Create()` is declared in the header, but is
//! defined in the platform files, which are not in this slice. See lib.rs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, Remote};
use chromium_mojom::services::device::public::mojom::time_zone_monitor::{
    TimeZoneMonitor as TimeZoneMonitorInterface, TimeZoneMonitorClient,
};

/// `icu::TimeZone`, as the monitor uses it.
pub trait IcuTimeZone {
    /// `getID()`, converted to UTF-8.
    fn id(&self) -> String;
    /// `clone()`.
    fn clone_zone(&self) -> Box<dyn IcuTimeZone>;
    /// `operator==`.
    fn same_zone(&self, other: &dyn IcuTimeZone) -> bool;
}

/// The process-wide ICU time zone calls.
pub trait IcuRuntime {
    /// `icu::TimeZone::createDefault()`.
    fn create_default(&self) -> Box<dyn IcuTimeZone>;
    /// `icu::TimeZone::detectHostTimeZone()`.
    fn detect_host_time_zone(&self) -> Box<dyn IcuTimeZone>;
    /// `icu::TimeZone::adoptDefault()`. Replaces the process default zone.
    fn adopt_default(&self, zone: Box<dyn IcuTimeZone>);
}

/// The state of the monitor, shared with the mojo target.
struct MonitorState {
    runtime: Rc<dyn IcuRuntime>,
    /// The last time zone used to notify clients.
    timezone: Box<dyn IcuTimeZone>,
    /// The clients, by element id, in the order they were added.
    clients: BTreeMap<u64, Remote<dyn TimeZoneMonitorClient>>,
    next_id: u64,
}

/// `TimeZoneMonitor::DetectHostTimeZoneFromIcu()`.
pub fn detect_host_time_zone_from_icu(runtime: &dyn IcuRuntime) -> Box<dyn IcuTimeZone> {
    runtime.detect_host_time_zone()
}

/// `TimeZoneMonitor::GetTimeZoneId()`.
pub fn get_time_zone_id(zone: &dyn IcuTimeZone) -> String {
    zone.id()
}

/// `TimeZoneMonitor::NotifyClients()`: sends `zone_id_str` to every client.
fn notify_clients(state: &MonitorState, zone_id_str: &str) {
    for client in state.clients.values() {
        let zone_id = zone_id_str.to_string();
        client.call(move |client| client.on_time_zone_change(zone_id));
    }
}

/// `TimeZoneMonitor::UpdateIcuAndNotifyClients()`.
fn update_icu_and_notify_clients(
    state: &Rc<RefCell<MonitorState>>,
    new_zone: Box<dyn IcuTimeZone>,
) {
    let runtime = {
        let mut state = state.borrow_mut();
        // Do not notify clients if the timezone didn't change.
        if state.timezone.same_zone(&*new_zone) {
            return;
        }
        // Keep track of the last timezone sent to clients.
        state.timezone = new_zone.clone_zone();
        state.runtime.clone()
    };
    let zone_id_str = get_time_zone_id(&*new_zone);
    runtime.adopt_default(new_zone);
    notify_clients(&state.borrow(), &zone_id_str);
}

/// `TimeZoneMonitor::AddClient()`. The new client is sent the last zone.
fn add_client(state: &Rc<RefCell<MonitorState>>, client: PendingRemote<dyn TimeZoneMonitorClient>) {
    let (id, zone_id) = {
        let mut state = state.borrow_mut();
        let id = state.next_id;
        state.next_id += 1;
        state.clients.insert(id, client.bind());
        (id, get_time_zone_id(&*state.timezone))
    };
    let state = state.borrow();
    if let Some(remote) = state.clients.get(&id) {
        remote.call(move |client| client.on_time_zone_change(zone_id));
    }
}

/// The `TimeZoneMonitor` interface that is bound to receivers. It holds the
/// state weakly, so that the receivers do not keep the monitor alive.
struct MonitorTarget {
    state: Weak<RefCell<MonitorState>>,
}

impl TimeZoneMonitorInterface for MonitorTarget {
    fn add_client(&self, client: PendingRemote<dyn TimeZoneMonitorClient>) {
        if let Some(state) = self.state.upgrade() {
            add_client(&state, client);
        }
    }
}

/// `TimeZoneMonitor`.
pub struct TimeZoneMonitor {
    state: Rc<RefCell<MonitorState>>,
    receivers: ReceiverSet<dyn TimeZoneMonitorInterface>,
}

impl TimeZoneMonitor {
    /// The constructor: the last zone is the process default zone.
    pub fn new(runtime: Rc<dyn IcuRuntime>) -> Self {
        let timezone = runtime.create_default();
        Self {
            state: Rc::new(RefCell::new(MonitorState {
                runtime,
                timezone,
                clients: BTreeMap::new(),
                next_id: 1,
            })),
            receivers: ReceiverSet::default(),
        }
    }

    /// `Bind()`: serves `TimeZoneMonitor` calls on `receiver`.
    pub fn bind(&self, receiver: PendingReceiver<dyn TimeZoneMonitorInterface>) {
        let target: Rc<dyn TimeZoneMonitorInterface> = Rc::new(MonitorTarget {
            state: Rc::downgrade(&self.state),
        });
        self.receivers.add(target, receiver);
    }

    /// Notifies the clients that the system time zone is now `new_zone`, after
    /// setting ICU's default zone. Does nothing if the zone did not change.
    pub fn update_icu_and_notify_clients(&self, new_zone: Box<dyn IcuTimeZone>) {
        update_icu_and_notify_clients(&self.state, new_zone);
    }

    /// The number of clients that are connected.
    pub fn client_count(&self) -> usize {
        self.state.borrow().clients.len()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use chromium_mojom::services::device::public::mojom::time_zone_monitor::TimeZoneMonitorClient;

    use super::*;

    #[derive(Clone, Debug)]
    struct FakeZone(String);

    impl IcuTimeZone for FakeZone {
        fn id(&self) -> String {
            self.0.clone()
        }

        fn clone_zone(&self) -> Box<dyn IcuTimeZone> {
            Box::new(self.clone())
        }

        fn same_zone(&self, other: &dyn IcuTimeZone) -> bool {
            self.0 == other.id()
        }
    }

    struct FakeRuntime {
        default_zone: String,
        host_zone: String,
        adopted: RefCell<Vec<String>>,
    }

    impl IcuRuntime for FakeRuntime {
        fn create_default(&self) -> Box<dyn IcuTimeZone> {
            Box::new(FakeZone(self.default_zone.clone()))
        }

        fn detect_host_time_zone(&self) -> Box<dyn IcuTimeZone> {
            Box::new(FakeZone(self.host_zone.clone()))
        }

        fn adopt_default(&self, zone: Box<dyn IcuTimeZone>) {
            self.adopted.borrow_mut().push(zone.id());
        }
    }

    #[derive(Default)]
    struct MockClient {
        zones: RefCell<Vec<String>>,
    }

    impl TimeZoneMonitorClient for MockClient {
        fn on_time_zone_change(&self, tz_info: String) {
            self.zones.borrow_mut().push(tz_info);
        }
    }

    fn runtime(default_zone: &str) -> Rc<FakeRuntime> {
        Rc::new(FakeRuntime {
            default_zone: default_zone.to_string(),
            host_zone: "Europe/Paris".to_string(),
            adopted: RefCell::new(Vec::new()),
        })
    }

    /// Connects a client through a pipe. The receiver is kept by the caller.
    fn connect(
        tasks: &TaskQueue,
        monitor: &TimeZoneMonitor,
    ) -> (Rc<MockClient>, Receiver<dyn TimeZoneMonitorClient>) {
        let client = Rc::new(MockClient::default());
        let (remote, receiver) = pipe::<dyn TimeZoneMonitorClient>(tasks);
        let bound = receiver.bind(client.clone());
        add_client(&monitor.state, remote);
        (client, bound)
    }

    #[test]
    fn a_new_client_is_sent_the_default_zone() {
        let tasks = TaskQueue::default();
        let monitor = TimeZoneMonitor::new(runtime("America/Denver"));
        let (client, _receiver) = connect(&tasks, &monitor);
        tasks.run_until_idle();
        assert_eq!(*client.zones.borrow(), vec!["America/Denver".to_string()]);
        assert_eq!(monitor.client_count(), 1);
    }

    #[test]
    fn a_changed_zone_is_adopted_and_sent_to_every_client() {
        let tasks = TaskQueue::default();
        let fake = runtime("America/Denver");
        let monitor = TimeZoneMonitor::new(fake.clone());
        let (first, _r1) = connect(&tasks, &monitor);
        let (second, _r2) = connect(&tasks, &monitor);
        tasks.run_until_idle();

        monitor.update_icu_and_notify_clients(Box::new(FakeZone("Asia/Tokyo".to_string())));
        tasks.run_until_idle();
        assert_eq!(*fake.adopted.borrow(), vec!["Asia/Tokyo".to_string()]);
        assert_eq!(
            *first.zones.borrow().last().unwrap_or(&String::new()),
            "Asia/Tokyo"
        );
        assert_eq!(
            *second.zones.borrow().last().unwrap_or(&String::new()),
            "Asia/Tokyo"
        );
    }

    #[test]
    fn the_same_zone_does_not_notify() {
        let tasks = TaskQueue::default();
        let fake = runtime("America/Denver");
        let monitor = TimeZoneMonitor::new(fake.clone());
        let (client, _receiver) = connect(&tasks, &monitor);
        tasks.run_until_idle();

        monitor.update_icu_and_notify_clients(Box::new(FakeZone("America/Denver".to_string())));
        tasks.run_until_idle();
        assert!(fake.adopted.borrow().is_empty());
        // Only the zone that was sent when the client connected.
        assert_eq!(client.zones.borrow().len(), 1);
    }

    #[test]
    fn detect_host_time_zone_uses_the_runtime() {
        let fake = runtime("UTC");
        assert_eq!(detect_host_time_zone_from_icu(&*fake).id(), "Europe/Paris");
        assert_eq!(get_time_zone_id(&FakeZone("UTC".to_string())), "UTC");
    }
}
