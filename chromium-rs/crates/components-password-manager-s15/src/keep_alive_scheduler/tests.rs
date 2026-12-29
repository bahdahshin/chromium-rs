// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/keep_alive_scheduler_unittest.cc`.
//!
//! The C++ fixture uses `FakeActiveHost`, `FakeHostScanCache` and the
//! `KeepAliveOperation` factory of the test. Here the fakes are small types in
//! this module. The fake operation does not run the real `Initialize`: the C++
//! test does not check what it does, and the test only observes the operations
//! that the scheduler creates, finishes and deletes.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use chromeos_ash_s31::keep_alive_operation::KeepAliveObserver;
use chromeos_ash_s4::remote_device::RemoteDevice;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromeos_ash_s5::tether::device_id_tether_network_guid_map::DeviceIdTetherNetworkGuidMap;
use chromeos_ash_s9::tether::active_host::{
    ActiveHostChangeInfo, ActiveHostStatus, Observer as ActiveHostObserver,
};
use chromeos_ash_s9::tether::host_scan_cache::{HostScanCache, Observer as HostScanCacheObserver};
use chromeos_ash_s9::tether::host_scan_cache_entry::HostScanCacheEntry;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_proto::chromeos::ash::components::tether::proto::tether::DeviceStatus;

use super::{
    ActiveHostSource, KeepAliveScheduler, QueueRepeatingTimer, RepeatingTimer, TickleOperation,
    TickleOperationFactory, KEEP_ALIVE_INTERVAL_MINUTES,
};

const TETHER_NETWORK_GUID: &str = "tetherNetworkGuid";
const WIFI_NETWORK_GUID: &str = "wifiNetworkGuid";
const REMOTE_DEVICE_PUBLIC_KEY: &[u8] = b"remoteDevicePublicKey";
const TEST_CELL_PROVIDER: &str = "cellProvider";

fn test_remote_device() -> RemoteDeviceRef {
    RemoteDeviceRef::new(std::sync::Arc::new(RemoteDevice {
        public_key: REMOTE_DEVICE_PUBLIC_KEY.to_vec(),
        ..Default::default()
    }))
}

/// `FakeActiveHost`: an active host that the test sets. Each change notifies the
/// observers with the change, as the `ActiveHost` base class does.
#[derive(Default)]
struct FakeActiveHost {
    state: RefCell<ActiveHostState>,
    observers: ObserverList<dyn ActiveHostObserver>,
}

#[derive(Default)]
struct ActiveHostState {
    status: ActiveHostStatus,
    device: Option<RemoteDeviceRef>,
    tether_network_guid: String,
    wifi_network_guid: String,
}

impl FakeActiveHost {
    fn set_active_host_disconnected(&self) {
        self.set_active_host(ActiveHostStatus::Disconnected, None, "", "");
    }

    fn set_active_host_connecting(&self, device: &RemoteDeviceRef, tether_network_guid: &str) {
        self.set_active_host(
            ActiveHostStatus::Connecting,
            Some(device.clone()),
            tether_network_guid,
            "",
        );
    }

    fn set_active_host_connected(
        &self,
        device: &RemoteDeviceRef,
        tether_network_guid: &str,
        wifi_network_guid: &str,
    ) {
        self.set_active_host(
            ActiveHostStatus::Connected,
            Some(device.clone()),
            tether_network_guid,
            wifi_network_guid,
        );
    }

    /// `SetActiveHost()`: returns early if nothing changed.
    fn set_active_host(
        &self,
        status: ActiveHostStatus,
        device: Option<RemoteDeviceRef>,
        tether_network_guid: &str,
        wifi_network_guid: &str,
    ) {
        let old = {
            let state = self.state.borrow();
            ActiveHostState {
                status: state.status,
                device: state.device.clone(),
                tether_network_guid: state.tether_network_guid.clone(),
                wifi_network_guid: state.wifi_network_guid.clone(),
            }
        };
        if old.status == status
            && old.device == device
            && old.tether_network_guid == tether_network_guid
            && old.wifi_network_guid == wifi_network_guid
        {
            return;
        }

        {
            let mut state = self.state.borrow_mut();
            state.status = status;
            state.device = device.clone();
            state.tether_network_guid = tether_network_guid.to_owned();
            state.wifi_network_guid = wifi_network_guid.to_owned();
        }

        let change_info = ActiveHostChangeInfo {
            new_status: status,
            old_status: old.status,
            new_active_host: device.clone(),
            old_active_host_id: old
                .device
                .as_ref()
                .map(RemoteDeviceRef::get_device_id)
                .unwrap_or_default(),
            new_tether_network_guid: tether_network_guid.to_owned(),
            old_tether_network_guid: old.tether_network_guid,
            new_wifi_network_guid: wifi_network_guid.to_owned(),
            old_wifi_network_guid: old.wifi_network_guid,
        };
        self.observers
            .notify(|observer| observer.on_active_host_changed(&change_info));
    }
}

impl ActiveHostSource for FakeActiveHost {
    fn add_observer(&self, observer: &Rc<dyn ActiveHostObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn ActiveHostObserver>) {
        self.observers.remove(observer);
    }
}

/// `FakeHostScanCache`: keeps the entries in a map.
#[derive(Default)]
struct FakeHostScanCache {
    entries: RefCell<HashMap<String, HostScanCacheEntry>>,
    observers: ObserverList<dyn HostScanCacheObserver>,
}

impl FakeHostScanCache {
    /// `GetCacheEntry()`.
    fn get_cache_entry(&self, tether_network_guid: &str) -> Option<HostScanCacheEntry> {
        self.entries.borrow().get(tether_network_guid).cloned()
    }
}

impl HostScanCache for FakeHostScanCache {
    fn observers(&self) -> &ObserverList<dyn HostScanCacheObserver> {
        &self.observers
    }

    fn set_host_scan_result(&self, entry: &HostScanCacheEntry) {
        self.entries
            .borrow_mut()
            .insert(entry.tether_network_guid.clone(), entry.clone());
    }

    fn exists_in_cache(&self, tether_network_guid: &str) -> bool {
        self.entries.borrow().contains_key(tether_network_guid)
    }

    fn get_tether_guids_in_cache(&self) -> HashSet<String> {
        self.entries.borrow().keys().cloned().collect()
    }

    fn does_host_require_setup(&self, tether_network_guid: &str) -> bool {
        self.entries
            .borrow()
            .get(tether_network_guid)
            .is_some_and(|entry| entry.setup_required)
    }

    fn remove_host_scan_result_impl(&self, tether_network_guid: &str) -> bool {
        self.entries
            .borrow_mut()
            .remove(tether_network_guid)
            .is_some()
    }
}

/// `FakeKeepAliveOperation`. Deleting it counts as a deletion of the test's
/// operation, as in C++.
struct FakeTickleOperation {
    tether_device: RemoteDeviceRef,
    observers: ObserverList<dyn KeepAliveObserver>,
    num_deleted: Rc<Cell<u32>>,
}

impl FakeTickleOperation {
    /// `SendOperationFinishedEvent()`: the observers are told the result.
    fn send_operation_finished_event(&self, device_status: Option<DeviceStatus>) {
        self.observers
            .notify(|observer| observer.on_operation_finished(device_status.clone()));
    }
}

impl Drop for FakeTickleOperation {
    fn drop(&mut self) {
        self.num_deleted.set(self.num_deleted.get() + 1);
    }
}

impl TickleOperation for FakeTickleOperation {
    fn add_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn KeepAliveObserver>) {
        self.observers.remove(observer);
    }

    /// The test does not observe what `Initialize()` does.
    fn initialize(&self) {}
}

/// `FakeKeepAliveOperationFactory`.
#[derive(Default)]
struct FakeOperationFactory {
    num_created: Cell<u32>,
    num_deleted: Rc<Cell<u32>>,
    last_created: RefCell<Option<Weak<FakeTickleOperation>>>,
}

impl FakeOperationFactory {
    fn num_created(&self) -> u32 {
        self.num_created.get()
    }

    fn num_deleted(&self) -> u32 {
        self.num_deleted.get()
    }

    /// The last operation that is still alive, if any.
    fn last_created(&self) -> Option<Rc<FakeTickleOperation>> {
        self.last_created.borrow().as_ref().and_then(Weak::upgrade)
    }
}

impl TickleOperationFactory for FakeOperationFactory {
    fn create(&self, device: RemoteDeviceRef) -> Rc<dyn TickleOperation> {
        self.num_created.set(self.num_created.get() + 1);
        let operation = Rc::new(FakeTickleOperation {
            tether_device: device,
            observers: ObserverList::default(),
            num_deleted: self.num_deleted.clone(),
        });
        *self.last_created.borrow_mut() = Some(Rc::downgrade(&operation));
        operation
    }
}

/// `base::MockRepeatingTimer`. The clones share the state, so the test can fire
/// the timer that the scheduler owns.
#[derive(Clone, Default)]
struct MockRepeatingTimer(Rc<RefCell<MockTimerState>>);

#[derive(Default)]
struct MockTimerState {
    delay: TimeDelta,
    task: Option<Rc<dyn Fn()>>,
}

impl MockRepeatingTimer {
    /// `Fire()`: runs the task. The timer keeps running, as a repeating timer does.
    fn fire(&self) {
        let task = self.0.borrow().task.clone();
        let Some(task) = task else {
            panic!("the timer is not running");
        };
        task();
    }
}

impl RepeatingTimer for MockRepeatingTimer {
    fn start(&self, delay: TimeDelta, task: Rc<dyn Fn()>) {
        let mut state = self.0.borrow_mut();
        state.delay = delay;
        state.task = Some(task);
    }

    fn stop(&self) {
        self.0.borrow_mut().task = None;
    }

    fn is_running(&self) -> bool {
        self.0.borrow().task.is_some()
    }

    fn current_delay(&self) -> TimeDelta {
        self.0.borrow().delay
    }
}

/// The fixture of `KeepAliveSchedulerTest`.
struct Fixture {
    test_remote_device: RemoteDeviceRef,
    device_id_tether_network_guid_map: Rc<DeviceIdTetherNetworkGuidMap>,
    fake_active_host: Rc<FakeActiveHost>,
    fake_host_scan_cache: Rc<FakeHostScanCache>,
    fake_operation_factory: Rc<FakeOperationFactory>,
    timer: MockRepeatingTimer,
    // Kept alive for the test: the scheduler observes the fake active host.
    _scheduler: Rc<KeepAliveScheduler>,
}

impl Fixture {
    fn new() -> Self {
        let test_remote_device = test_remote_device();
        let device_id_tether_network_guid_map = Rc::new(DeviceIdTetherNetworkGuidMap::new());
        let fake_active_host = Rc::new(FakeActiveHost::default());
        let fake_host_scan_cache = Rc::new(FakeHostScanCache::default());
        let fake_operation_factory = Rc::new(FakeOperationFactory::default());
        let timer = MockRepeatingTimer::default();
        let scheduler = KeepAliveScheduler::new_with_timer(
            fake_operation_factory.clone(),
            fake_active_host.clone(),
            fake_host_scan_cache.clone(),
            device_id_tether_network_guid_map.clone(),
            Histograms::default(),
            Box::new(timer.clone()),
        );
        Self {
            test_remote_device,
            device_id_tether_network_guid_map,
            fake_active_host,
            fake_host_scan_cache,
            fake_operation_factory,
            timer,
            _scheduler: scheduler,
        }
    }

    /// `VerifyTimerRunning()`.
    fn verify_timer_running(&self, is_running: bool) {
        assert_eq!(is_running, self.timer.is_running());
        if is_running {
            assert_eq!(
                TimeDelta::from_minutes(KEEP_ALIVE_INTERVAL_MINUTES),
                self.timer.current_delay()
            );
        }
    }

    /// `SendOperationFinishedEventFromLastCreatedOperation()`.
    fn send_operation_finished_event_from_last_created_operation(
        &self,
        cell_provider: &str,
        battery_percentage: i32,
        connection_strength: i32,
    ) {
        let Some(operation) = self.fake_operation_factory.last_created() else {
            panic!("no operation was created");
        };
        operation.send_operation_finished_event(Some(DeviceStatus {
            cell_provider: Some(cell_provider.to_owned()),
            battery_percentage: Some(battery_percentage),
            connection_strength: Some(connection_strength),
            ..Default::default()
        }));
    }

    /// `VerifyCacheUpdated()`.
    fn verify_cache_updated(&self, carrier: &str, battery_percentage: i32, signal_strength: i32) {
        let guid = self
            .device_id_tether_network_guid_map
            .get_tether_network_guid_for_device_id(&self.test_remote_device.get_device_id());
        let Some(entry) = self.fake_host_scan_cache.get_cache_entry(&guid) else {
            panic!("the cache has no entry for the device");
        };
        assert_eq!(carrier, entry.carrier);
        assert_eq!(battery_percentage, entry.battery_percentage);
        assert_eq!(signal_strength, entry.signal_strength);
    }

    /// The operation that the last tickle went to, with the device it was for.
    fn last_created_device(&self) -> RemoteDeviceRef {
        let Some(operation) = self.fake_operation_factory.last_created() else {
            panic!("no operation was created");
        };
        operation.tether_device.clone()
    }
}

#[test]
fn test_send_tickle_one_active_host() {
    let fixture = Fixture::new();
    let device = fixture.test_remote_device.clone();
    let factory = &fixture.fake_operation_factory;

    assert_eq!(0, factory.num_created());
    assert_eq!(0, factory.num_deleted());
    fixture.verify_timer_running(false);

    // Start connecting to a device. No operation should be started.
    fixture
        .fake_active_host
        .set_active_host_connecting(&device, TETHER_NETWORK_GUID);
    assert_eq!(0, factory.num_created());
    assert_eq!(0, factory.num_deleted());
    fixture.verify_timer_running(false);

    // Connect to the device; the operation should be started.
    fixture.fake_active_host.set_active_host_connected(
        &device,
        TETHER_NETWORK_GUID,
        WIFI_NETWORK_GUID,
    );
    assert_eq!(1, factory.num_created());
    assert_eq!(device, fixture.last_created_device());
    assert_eq!(0, factory.num_deleted());
    fixture.verify_timer_running(true);

    // Ensure that once the operation is finished, it is deleted.
    fixture.send_operation_finished_event_from_last_created_operation(TEST_CELL_PROVIDER, 50, 2);
    assert_eq!(1, factory.num_created());
    assert_eq!(1, factory.num_deleted());
    fixture.verify_timer_running(true);
    fixture.verify_cache_updated(TEST_CELL_PROVIDER, 50, 50);

    // Fire the timer; this should result in tickle #2 being sent.
    fixture.timer.fire();
    assert_eq!(2, factory.num_created());
    assert_eq!(device, fixture.last_created_device());
    assert_eq!(1, factory.num_deleted());
    fixture.verify_timer_running(true);

    // Finish tickle operation #2.
    fixture.send_operation_finished_event_from_last_created_operation(TEST_CELL_PROVIDER, 40, 3);
    assert_eq!(2, factory.num_created());
    assert_eq!(2, factory.num_deleted());
    fixture.verify_timer_running(true);
    fixture.verify_cache_updated(TEST_CELL_PROVIDER, 40, 75);

    // Fire the timer; this should result in tickle #3 being sent.
    fixture.timer.fire();
    assert_eq!(3, factory.num_created());
    assert_eq!(device, fixture.last_created_device());
    assert_eq!(2, factory.num_deleted());
    fixture.verify_timer_running(true);

    // Finish tickler operation #3. This time, simulate a failure to receive a
    // DeviceStatus back.
    let Some(operation) = factory.last_created() else {
        panic!("no operation was created");
    };
    operation.send_operation_finished_event(None);
    drop(operation);
    assert_eq!(3, factory.num_created());
    assert_eq!(3, factory.num_deleted());
    fixture.verify_timer_running(true);

    // The same data returned by tickle #2 should be present.
    fixture.verify_cache_updated(TEST_CELL_PROVIDER, 40, 75);

    // Disconnect that device.
    fixture.fake_active_host.set_active_host_disconnected();
    assert_eq!(3, factory.num_created());
    assert_eq!(3, factory.num_deleted());
    fixture.verify_timer_running(false);
}

#[test]
fn disconnect_while_operation_is_running_deletes_it() {
    let fixture = Fixture::new();
    let device = fixture.test_remote_device.clone();
    let factory = &fixture.fake_operation_factory;

    fixture.fake_active_host.set_active_host_connected(
        &device,
        TETHER_NETWORK_GUID,
        WIFI_NETWORK_GUID,
    );
    assert_eq!(1, factory.num_created());
    assert_eq!(0, factory.num_deleted());

    // The operation is dropped without a result, and the cache is not changed.
    fixture.fake_active_host.set_active_host_disconnected();
    assert_eq!(1, factory.num_created());
    assert_eq!(1, factory.num_deleted());
    fixture.verify_timer_running(false);
    let guid = fixture
        .device_id_tether_network_guid_map
        .get_tether_network_guid_for_device_id(&device.get_device_id());
    assert!(!fixture.fake_host_scan_cache.exists_in_cache(&guid));
}

#[test]
fn queue_timer_repeats_until_stopped() {
    let queue = TaskQueue::default();
    let timer = QueueRepeatingTimer::new(queue.clone());
    let runs = Rc::new(Cell::new(0));
    let counter = runs.clone();
    timer.start(
        TimeDelta::from_minutes(KEEP_ALIVE_INTERVAL_MINUTES),
        Rc::new(move || counter.set(counter.get() + 1)),
    );
    assert!(timer.is_running());
    assert_eq!(
        TimeDelta::from_minutes(KEEP_ALIVE_INTERVAL_MINUTES),
        timer.current_delay()
    );

    queue.fast_forward_by(TimeDelta::from_secs(179));
    assert_eq!(0, runs.get());
    queue.fast_forward_by(TimeDelta::from_secs(1));
    assert_eq!(1, runs.get());
    assert!(timer.is_running());

    queue.fast_forward_by(TimeDelta::from_minutes(3));
    assert_eq!(2, runs.get());

    timer.stop();
    assert!(!timer.is_running());
    queue.fast_forward_by(TimeDelta::from_minutes(10));
    assert_eq!(2, runs.get());
}
