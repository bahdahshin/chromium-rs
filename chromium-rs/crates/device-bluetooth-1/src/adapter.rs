// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The adapter state shared by all platforms: observers, power state and the
//! callbacks waiting for it. Discovery, pairing delegates and devices are in
//! their own modules, as `bluetooth_adapter.cc` keeps them in one class.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;

use crate::devices::BatteryType;
use crate::discovery::{DiscoveryState, SessionId, SessionRecord, StartOrStopDiscoveryCallback};
use crate::filter::DiscoveryFilter;
use crate::gatt::{GattCharacteristic, GattDescriptor, GattService, LocalGattService};
use crate::platform::{
    LowEnergyScanSessionHardwareOffloadingStatus, Observer, PermissionStatus, Platform,
};

/// A callback that runs once, with no arguments.
pub type Closure = Box<dyn FnOnce()>;

/// A shared adapter. The C++ `scoped_refptr<BluetoothAdapter>`.
pub type SharedAdapter<P> = Rc<RefCell<BluetoothAdapter<P>>>;

/// A weak pointer to a shared adapter. The C++ `base::WeakPtr<BluetoothAdapter>`.
pub type WeakAdapter<P> = Weak<RefCell<BluetoothAdapter<P>>>;

/// `BluetoothAdapter::ServiceOptions`: the settings of a listening service.
/// An unset option is `None`, as the C++ `std::optional` is unset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceOptions {
    pub channel: Option<i32>,
    pub psm: Option<i32>,
    pub name: Option<String>,
    /// Unset: the local device does not enforce bonding. False: bonding is
    /// prevented. True: bonding is enforced.
    pub require_authentication: Option<bool>,
}

/// `SetPoweredCallbacks`: a `SetPowered()` request that the platform has
/// accepted but not yet finished.
struct SetPoweredCallbacks {
    powered: bool,
    callback: Closure,
    error_callback: Closure,
}

/// `BluetoothAdapter`. The platform is held in `platform`, and the shared
/// state is held here.
///
/// Callbacks are not posted to another thread. This type is not `Send`, and
/// it is meant to be used from one task queue, as in Chromium.
pub struct BluetoothAdapter<P: Platform> {
    pub(crate) platform: P,
    /// Used for `ui_task_runner_->PostTask()` and for the device timeout.
    pub(crate) ui_task_runner: TaskQueue,
    pub(crate) clock: Rc<dyn Clock>,
    observers: Vec<Rc<dyn Observer<P::Device>>>,
    /// Devices, keyed by canonical address. The adapter owns them.
    pub(crate) devices: HashMap<String, P::Device>,
    /// Pairing delegates, highest priority first. Among equal priorities the
    /// first registered comes first.
    pub(crate) pairing_delegates:
        Vec<(P::PairingDelegate, crate::pairing::PairingDelegatePriority)>,
    /// Set while a `SetPowered()` request is waiting for the platform.
    set_powered_callbacks: Option<SetPoweredCallbacks>,
    /// `discovery_sessions_`: the sessions that have not been removed. A
    /// `BTreeMap` gives the same order every time. The C++ set is ordered by
    /// pointer value, which is not stable.
    pub(crate) sessions: BTreeMap<SessionId, SessionRecord<P::Filter>>,
    pub(crate) next_session_id: u64,
    /// `discovery_callback_queue_`: requests waiting for the platform.
    pub(crate) discovery_callback_queue: VecDeque<StartOrStopDiscoveryCallback>,
    /// `callbacks_awaiting_response_`: requests the platform is working on.
    pub(crate) callbacks_awaiting_response: VecDeque<StartOrStopDiscoveryCallback>,
    /// `current_discovery_filter_`.
    pub(crate) current_discovery_filter: P::Filter,
    /// `filter_being_set_`: becomes the current filter when the platform
    /// reports success.
    pub(crate) filter_being_set: P::Filter,
    /// `discovery_request_pending_`.
    pub(crate) discovery_request_pending: bool,
    pub(crate) internal_discovery_state: DiscoveryState,
}

impl<P: Platform> BluetoothAdapter<P> {
    /// `BluetoothAdapter::CreateAdapter` in `bluetooth_adapter_stub.cc`, for a
    /// build with no Bluetooth support. Callers assume that the adapter is never
    /// created there, so this stops at once.
    ///
    /// # Panics
    ///
    /// Always. The C++ `NOTREACHED()` crashes the same way.
    pub fn create_adapter() -> ! {
        panic!("BluetoothAdapter::CreateAdapter called on a platform without Bluetooth support");
    }

    /// Creates an adapter with no observers, devices or pending requests.
    /// `clock` gives the system time used for the device timeout.
    pub fn new(platform: P, clock: Rc<dyn Clock>, ui_task_runner: TaskQueue) -> Self {
        Self {
            platform,
            ui_task_runner,
            clock,
            observers: Vec::new(),
            devices: HashMap::new(),
            pairing_delegates: Vec::new(),
            set_powered_callbacks: None,
            sessions: BTreeMap::new(),
            next_session_id: 0,
            discovery_callback_queue: VecDeque::new(),
            callbacks_awaiting_response: VecDeque::new(),
            current_discovery_filter: P::Filter::new_default(),
            filter_being_set: P::Filter::new_default(),
            discovery_request_pending: false,
            internal_discovery_state: DiscoveryState::Idle,
        }
    }

    /// The platform that this adapter drives.
    pub fn platform(&self) -> &P {
        &self.platform
    }

    /// The platform that this adapter drives. Platform code and tests use this
    /// to change the platform state, for example the powered state.
    pub fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }

    /// `AddObserver()`. An observer that is already added is not added again.
    pub fn add_observer(&mut self, observer: Rc<dyn Observer<P::Device>>) {
        if !self.has_observer(&observer) {
            self.observers.push(observer);
        }
    }

    /// `RemoveObserver()`. Removes the observer with the same identity.
    pub fn remove_observer(&mut self, observer: &Rc<dyn Observer<P::Device>>) {
        self.observers.retain(|o| !Rc::ptr_eq(o, observer));
    }

    /// `HasObserver()`.
    pub fn has_observer(&self, observer: &Rc<dyn Observer<P::Device>>) -> bool {
        self.observers.iter().any(|o| Rc::ptr_eq(o, observer))
    }

    /// `CanPower()`: the adapter can be powered when it is present.
    pub fn can_power(&self) -> bool {
        self.platform.is_present()
    }

    /// `GetOsPermissionStatus()`.
    pub fn os_permission_status(&self) -> PermissionStatus {
        self.platform.os_permission_status()
    }

    /// `RequestSystemPermission()`. The callback runs later, on the task queue.
    /// The status is read when the request is made, as in C++.
    pub fn request_system_permission(&self, callback: Box<dyn FnOnce(PermissionStatus)>) {
        let status = self.platform.os_permission_status();
        self.ui_task_runner.post(move || callback(status));
    }

    /// `SetPowered()`.
    ///
    /// Only one request can be waiting at a time. A second request runs
    /// `error_callback`. A request for the current state runs `callback` on the
    /// task queue. A request the platform refuses runs `error_callback`.
    /// Otherwise the request waits until
    /// [`BluetoothAdapter::run_pending_power_callbacks`] is called.
    pub fn set_powered(&mut self, powered: bool, callback: Closure, error_callback: Closure) {
        if self.set_powered_callbacks.is_some() {
            // Only allow one pending callback at a time.
            self.ui_task_runner.post(error_callback);
            return;
        }

        if powered == self.platform.is_powered() {
            // Return early in case no change of power state is needed.
            self.ui_task_runner.post(callback);
            return;
        }

        if !self.platform.set_powered_impl(powered) {
            self.ui_task_runner.post(error_callback);
            return;
        }

        self.set_powered_callbacks = Some(SetPoweredCallbacks {
            powered,
            callback,
            error_callback,
        });
    }

    /// `RunPendingPowerCallbacks()`. Called by the platform when it has seen the
    /// power change, or when it failed. Runs the callback when the power state
    /// matches the request, and the error callback when it does not.
    pub fn run_pending_power_callbacks(&mut self) {
        if let Some(callbacks) = self.set_powered_callbacks.take() {
            // The pending request is taken out first. A callback may start a new
            // SetPowered() request.
            if callbacks.powered == self.platform.is_powered() {
                (callbacks.callback)();
            } else {
                (callbacks.error_callback)();
            }
        }
    }

    /// `BluetoothAdapter::Shutdown`. On Linux and ChromeOS the C++ only logs
    /// that it is not implemented, so there is nothing to do here.
    pub fn shutdown(&mut self) {}

    /// `BluetoothAdapter::GetSystemName`. The C++ only logs that it is not
    /// implemented and returns an empty string.
    pub fn get_system_name(&self) -> String {
        String::new()
    }

    /// `IsExtendedAdvertisementsAvailable()`.
    pub fn is_extended_advertisements_available(&self) -> bool {
        self.platform.is_extended_advertisements_available()
    }

    /// `IsPeripheralRoleSupported()`.
    pub fn is_peripheral_role_supported(&self) -> bool {
        self.platform.is_peripheral_role_supported()
    }

    pub fn notify_adapter_present_changed(&self, present: bool) {
        for observer in &self.observers {
            observer.adapter_present_changed(present);
        }
    }

    pub fn notify_adapter_powered_changed(&self, powered: bool) {
        for observer in &self.observers {
            observer.adapter_powered_changed(powered);
        }
    }

    pub fn notify_device_changed(&self, device: &P::Device) {
        for observer in &self.observers {
            observer.device_changed(device);
        }
    }

    pub(crate) fn notify_device_removed(&self, device: &P::Device) {
        for observer in &self.observers {
            observer.device_removed(device);
        }
    }

    pub fn notify_discovery_change_completed_for_testing(&self) {
        for observer in &self.observers {
            observer.discovery_change_completed_for_testing();
        }
    }

    /// `Initialize()`: starts the platform and runs `callback` once it is ready.
    pub fn initialize(&mut self, callback: Closure) {
        self.platform.initialize(callback);
    }

    /// `IsInitialized()`.
    pub fn is_initialized(&self) -> bool {
        self.platform.is_initialized()
    }

    /// `RetrieveGattConnectedDevicesWithDiscoveryFilter()`: the devices that
    /// are connected over GATT, with the UUIDs that match `discovery_filter`.
    pub fn retrieve_gatt_connected_devices_with_discovery_filter(
        &self,
        discovery_filter: &P::Filter,
    ) -> Vec<(&P::Device, BTreeSet<String>)> {
        self.platform
            .retrieve_gatt_connected_devices_with_discovery_filter(discovery_filter)
    }

    /// `CreateLocalGattService()`. The delegate of the C++ method is not passed;
    /// see [`Platform::create_local_gatt_service`].
    pub fn create_local_gatt_service(
        &self,
        uuid: &str,
        is_primary: bool,
    ) -> Option<Rc<dyn LocalGattService>> {
        self.platform.create_local_gatt_service(uuid, is_primary)
    }

    /// `GetWeakPtr()`. The C++ adapter is reference counted and hands out weak
    /// pointers. Here the adapter is shared as a [`SharedAdapter`], so the
    /// weak pointer is made from that handle. A method on `&self` cannot make
    /// one.
    pub fn get_weak_ptr(this: &SharedAdapter<P>) -> WeakAdapter<P> {
        Rc::downgrade(this)
    }

    /// `GetWeakPtrForTesting()`. Same as [`BluetoothAdapter::get_weak_ptr`].
    pub fn get_weak_ptr_for_testing(this: &SharedAdapter<P>) -> WeakAdapter<P> {
        Self::get_weak_ptr(this)
    }

    /// `NotifyDevicePairedChanged()`.
    pub fn notify_device_paired_changed(&self, device: &P::Device, new_paired_status: bool) {
        for observer in &self.observers {
            observer.device_paired_changed(device, new_paired_status);
        }
    }

    /// `NotifyDeviceConnectedStateChanged()`.
    pub fn notify_device_connected_state_changed(&self, device: &P::Device, is_connected: bool) {
        for observer in &self.observers {
            observer.device_connected_state_changed(device, is_connected);
        }
    }

    /// `NotifyDeviceBatteryChanged()`.
    pub fn notify_device_battery_changed(&self, device: &P::Device, battery_type: BatteryType) {
        for observer in &self.observers {
            observer.device_battery_changed(device, battery_type);
        }
    }

    /// `NotifyDeviceBondedChanged()`.
    pub fn notify_device_bonded_changed(&self, device: &P::Device, new_bonded_status: bool) {
        for observer in &self.observers {
            observer.device_bonded_changed(device, new_bonded_status);
        }
    }

    /// `NotifyDeviceIsBlockedByPolicyChanged()`.
    pub fn notify_device_is_blocked_by_policy_changed(
        &self,
        device: &P::Device,
        new_blocked_status: bool,
    ) {
        for observer in &self.observers {
            observer.device_blocked_by_policy_changed(device, new_blocked_status);
        }
    }

    /// `NotifyGattNeedsDiscovery()`.
    pub fn notify_gatt_needs_discovery(&self, device: &P::Device) {
        for observer in &self.observers {
            observer.gatt_needs_discovery(device);
        }
    }

    /// `NotifyDeviceMTUChanged()`.
    pub fn notify_device_mtu_changed(&self, device: &P::Device, mtu: u16) {
        for observer in &self.observers {
            observer.device_mtu_changed(device, mtu);
        }
    }

    /// `NotifyGattServiceAdded()`. The device is the one the service belongs to.
    pub fn notify_gatt_service_added(&self, service: &dyn GattService<P::Device>) {
        for observer in &self.observers {
            observer.gatt_service_added(service.device(), service);
        }
    }

    /// `NotifyGattServiceRemoved()`.
    pub fn notify_gatt_service_removed(&self, service: &dyn GattService<P::Device>) {
        for observer in &self.observers {
            observer.gatt_service_removed(service.device(), service);
        }
    }

    /// `NotifyGattServiceChanged()`.
    pub fn notify_gatt_service_changed(&self, service: &dyn GattService<P::Device>) {
        for observer in &self.observers {
            observer.gatt_service_changed(service);
        }
    }

    /// `NotifyGattServicesDiscovered()`.
    pub fn notify_gatt_services_discovered(&self, device: &P::Device) {
        for observer in &self.observers {
            observer.gatt_services_discovered(device);
        }
    }

    /// `NotifyGattDiscoveryComplete()`.
    pub fn notify_gatt_discovery_complete(&self, service: &dyn GattService<P::Device>) {
        for observer in &self.observers {
            observer.gatt_discovery_complete_for_service(service);
        }
    }

    /// `NotifyGattCharacteristicAdded()`.
    pub fn notify_gatt_characteristic_added(
        &self,
        characteristic: &dyn GattCharacteristic<P::Device>,
    ) {
        for observer in &self.observers {
            observer.gatt_characteristic_added(characteristic);
        }
    }

    /// `NotifyGattCharacteristicRemoved()`.
    pub fn notify_gatt_characteristic_removed(
        &self,
        characteristic: &dyn GattCharacteristic<P::Device>,
    ) {
        for observer in &self.observers {
            observer.gatt_characteristic_removed(characteristic);
        }
    }

    /// `NotifyGattDescriptorAdded()`.
    pub fn notify_gatt_descriptor_added(&self, descriptor: &dyn GattDescriptor<P::Device>) {
        for observer in &self.observers {
            observer.gatt_descriptor_added(descriptor);
        }
    }

    /// `NotifyGattDescriptorRemoved()`.
    pub fn notify_gatt_descriptor_removed(&self, descriptor: &dyn GattDescriptor<P::Device>) {
        for observer in &self.observers {
            observer.gatt_descriptor_removed(descriptor);
        }
    }

    /// `NotifyGattCharacteristicValueChanged()`. C++ also stops the loop when
    /// an observer destroys the characteristic. Here the characteristic is
    /// borrowed for the whole loop, so it cannot be destroyed in the loop.
    pub fn notify_gatt_characteristic_value_changed(
        &self,
        characteristic: &dyn GattCharacteristic<P::Device>,
        value: &[u8],
    ) {
        for observer in &self.observers {
            observer.gatt_characteristic_value_changed(characteristic, value);
        }
    }

    /// `NotifyGattDescriptorValueChanged()`.
    pub fn notify_gatt_descriptor_value_changed(
        &self,
        descriptor: &dyn GattDescriptor<P::Device>,
        value: &[u8],
    ) {
        for observer in &self.observers {
            observer.gatt_descriptor_value_changed(descriptor, value);
        }
    }

    /// `NotifyLowEnergyScanSessionHardwareOffloadingStatusChanged()`.
    pub fn notify_low_energy_scan_session_hardware_offloading_status_changed(
        &self,
        status: LowEnergyScanSessionHardwareOffloadingStatus,
    ) {
        for observer in &self.observers {
            observer.low_energy_scan_session_hardware_offloading_status_changed(status);
        }
    }
}

impl<P: Platform> Drop for BluetoothAdapter<P> {
    /// A pending `SetPowered()` request fails when the adapter is destroyed.
    fn drop(&mut self) {
        if let Some(callbacks) = self.set_powered_callbacks.take() {
            (callbacks.error_callback)();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::time::Time;

    use super::*;
    use crate::devices::BatteryType;
    use crate::filter::DiscoveryFilter;
    use crate::platform::{DiscoverySessionOutcome, Observer};
    use crate::testing::{
        counter, harness, registered_gatt_service_ids, FakeDevice, FakeFilter,
        FakeGattCharacteristic, FakeGattDescriptor, FakeGattService, FakeLowEnergyDelegate,
        FakeObserver, LocalGattServices, LowEnergyScanStart,
    };
    use chromium_base::time::TimeDelta;
    use device_bluetooth_s1::bluetooth_low_energy_scan_session::Delegate as LowEnergyScanSessionDelegate;
    use device_bluetooth_s2::bluetooth_low_energy_scan_filter::{
        AdvertisementDataType, BluetoothLowEnergyScanFilter, Pattern,
    };

    fn no_op() -> Closure {
        Box::new(|| {})
    }

    #[test]
    fn set_powered_to_current_state_posts_the_callback() {
        // SetPowered() with the current state succeeds on the task queue, and the
        // platform is not asked.
        let mut h = harness();
        h.adapter.platform_mut().powered = true;
        let (count, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(true, ok, err);
        assert_eq!(count.get(), 0);
        h.ui.run_until_idle();
        assert_eq!(count.get(), 1);
        assert_eq!(errors.get(), 0);
        assert!(h
            .adapter
            .platform()
            .set_powered_requests
            .borrow()
            .is_empty());
    }

    #[test]
    fn set_powered_waits_for_the_platform() {
        // A request the platform accepts waits until RunPendingPowerCallbacks().
        let mut h = harness();
        let (count, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(true, ok, err);
        assert_eq!(
            *h.adapter.platform().set_powered_requests.borrow(),
            vec![true]
        );
        h.ui.run_until_idle();
        assert_eq!(count.get(), 0);

        h.adapter.platform_mut().powered = true;
        h.adapter.run_pending_power_callbacks();
        assert_eq!(count.get(), 1);
        assert_eq!(errors.get(), 0);
        // The pending request is gone, so a second run does nothing.
        h.adapter.run_pending_power_callbacks();
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn toggle_power_fake_adapter() {
        // TogglePowerFakeAdapter. A powered adapter is turned off and then on
        // again. Each request completes once the platform reports the new state,
        // and the observer sees each change once.
        let mut h = harness();
        let observer = Rc::new(FakeObserver::default());
        h.adapter.add_observer(observer.clone());
        h.adapter.platform_mut().powered = true;
        assert!(h.adapter.platform().present);
        assert!(h.adapter.platform().powered);
        assert!(observer.events.borrow().is_empty());

        // Check if power can be turned off.
        let (done, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(false, ok, err);
        h.adapter.platform_mut().powered = false;
        h.adapter.notify_adapter_powered_changed(false);
        h.adapter.run_pending_power_callbacks();
        h.ui.run_until_idle();
        assert!(!h.adapter.platform().powered);
        assert_eq!(*observer.events.borrow(), vec!["powered:false".to_string()]);
        assert_eq!(done.get(), 1);
        assert_eq!(errors.get(), 0);

        // Check if power can be turned on again.
        let (done, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(true, ok, err);
        h.adapter.platform_mut().powered = true;
        h.adapter.notify_adapter_powered_changed(true);
        h.adapter.run_pending_power_callbacks();
        h.ui.run_until_idle();
        assert!(h.adapter.platform().powered);
        assert_eq!(
            *observer.events.borrow(),
            vec!["powered:false".to_string(), "powered:true".to_string()]
        );
        assert_eq!(done.get(), 1);
        assert_eq!(errors.get(), 0);
    }

    #[test]
    fn set_powered_with_the_wrong_state_fails() {
        // The platform reports a different state than was asked for, so the error
        // callback runs.
        let mut h = harness();
        let (count, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(true, ok, err);
        h.adapter.run_pending_power_callbacks();
        h.ui.run_until_idle();
        assert_eq!(count.get(), 0);
        assert_eq!(errors.get(), 1);
    }

    #[test]
    fn a_second_set_powered_while_pending_fails() {
        // Only one SetPowered() can wait at a time.
        let mut h = harness();
        let (_, ok) = counter();
        let (_, err) = counter();
        h.adapter.set_powered(true, ok, err);
        let (second_count, second_ok) = counter();
        let (second_errors, second_err) = counter();
        h.adapter.set_powered(false, second_ok, second_err);
        h.ui.run_until_idle();
        assert_eq!(second_count.get(), 0);
        assert_eq!(second_errors.get(), 1);
        // The platform was asked only once.
        assert_eq!(
            *h.adapter.platform().set_powered_requests.borrow(),
            vec![true]
        );
    }

    #[test]
    fn a_refused_set_powered_fails() {
        let mut h = harness();
        h.adapter.platform_mut().set_powered_accepts = false;
        let (count, ok) = counter();
        let (errors, err) = counter();
        h.adapter.set_powered(true, ok, err);
        h.ui.run_until_idle();
        assert_eq!(count.get(), 0);
        assert_eq!(errors.get(), 1);
    }

    #[test]
    fn destroying_the_adapter_fails_a_pending_set_powered() {
        // ~BluetoothAdapter runs the pending error callback.
        let mut h = harness();
        let (errors, err) = counter();
        h.adapter.set_powered(true, no_op(), err);
        drop(h.adapter);
        assert_eq!(errors.get(), 1);
    }

    #[test]
    fn request_system_permission_reports_the_status_at_request_time() {
        let h = harness();
        let seen = Rc::new(Cell::new(None));
        let s = seen.clone();
        h.adapter
            .request_system_permission(Box::new(move |status| s.set(Some(status))));
        assert_eq!(seen.get(), None);
        h.ui.run_until_idle();
        assert_eq!(seen.get(), Some(PermissionStatus::Allowed));
    }

    #[test]
    fn can_power_follows_presence() {
        let mut h = harness();
        assert!(h.adapter.can_power());
        h.adapter.platform_mut().present = false;
        assert!(!h.adapter.can_power());
    }

    #[test]
    fn observers_are_added_once_and_removed() {
        let mut h = harness();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn Observer<FakeDevice>> = observer.clone();
        h.adapter.add_observer(dyn_observer.clone());
        h.adapter.add_observer(dyn_observer.clone());
        assert!(h.adapter.has_observer(&dyn_observer));

        h.adapter.notify_adapter_present_changed(false);
        h.adapter.notify_adapter_powered_changed(true);
        h.adapter.notify_discovery_change_completed_for_testing();
        assert_eq!(
            *observer.events.borrow(),
            vec!["present:false".to_string(), "powered:true".to_string()]
        );
        assert_eq!(observer.discovery_completed.get(), 1);

        h.adapter.remove_observer(&dyn_observer);
        assert!(!h.adapter.has_observer(&dyn_observer));
        h.adapter.notify_adapter_present_changed(true);
        assert_eq!(observer.events.borrow().len(), 2);
    }

    #[test]
    fn completion_ignores_the_outcome_on_success() {
        // On success the outcome is not used, so any value is accepted.
        let mut h = harness();
        h.adapter
            .on_discovery_change_complete(false, DiscoverySessionOutcome::Unknown);
        assert_eq!(h.adapter.num_discovery_sessions(), 0);
    }

    #[test]
    fn device_notifications_reach_the_observers() {
        // The device notifications pass the device and the new value on, in the
        // order the adapter makes them.
        let mut h = harness();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn Observer<FakeDevice>> = observer.clone();
        h.adapter.add_observer(dyn_observer);
        let device = FakeDevice::new("AA:BB:CC:DD:EE:FF", Time::UNIX_EPOCH);

        h.adapter.notify_device_paired_changed(&device, true);
        h.adapter
            .notify_device_connected_state_changed(&device, false);
        h.adapter
            .notify_device_battery_changed(&device, BatteryType::LeftBudTrueWireless);
        h.adapter.notify_device_mtu_changed(&device, 517);
        assert_eq!(
            *observer.events.borrow(),
            vec![
                "paired:AA:BB:CC:DD:EE:FF:true".to_string(),
                "connected:AA:BB:CC:DD:EE:FF:false".to_string(),
                "battery:AA:BB:CC:DD:EE:FF:LeftBudTrueWireless".to_string(),
                "mtu:AA:BB:CC:DD:EE:FF:517".to_string(),
            ]
        );
    }

    #[test]
    fn notifications_that_the_observer_does_not_override_do_nothing() {
        // FakeObserver overrides neither the bonded nor the blocked notification,
        // so the default of the C++ Observer, which does nothing, applies.
        let mut h = harness();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn Observer<FakeDevice>> = observer.clone();
        h.adapter.add_observer(dyn_observer);
        let device = FakeDevice::new("AA:BB:CC:DD:EE:FF", Time::UNIX_EPOCH);

        h.adapter.notify_device_bonded_changed(&device, true);
        h.adapter
            .notify_device_is_blocked_by_policy_changed(&device, true);
        h.adapter.notify_gatt_needs_discovery(&device);
        assert!(observer.events.borrow().is_empty());
    }

    #[test]
    fn gatt_notifications_reach_the_observers_with_their_device() {
        let mut h = harness();
        let observer = Rc::new(FakeObserver::default());
        let dyn_observer: Rc<dyn Observer<FakeDevice>> = observer.clone();
        h.adapter.add_observer(dyn_observer);
        let device = FakeDevice::new("AA:BB:CC:DD:EE:FF", Time::UNIX_EPOCH);
        let service = FakeGattService {
            device: device.clone(),
        };
        let characteristic = FakeGattCharacteristic {
            service: service.clone(),
        };
        let descriptor = FakeGattDescriptor {
            characteristic: characteristic.clone(),
        };

        h.adapter.notify_gatt_services_discovered(&device);
        h.adapter.notify_gatt_service_added(&service);
        h.adapter
            .notify_gatt_characteristic_value_changed(&characteristic, &[1, 2]);
        h.adapter
            .notify_gatt_descriptor_value_changed(&descriptor, &[3]);
        assert_eq!(
            *observer.events.borrow(),
            vec![
                "services_discovered:AA:BB:CC:DD:EE:FF".to_string(),
                "service_added:AA:BB:CC:DD:EE:FF".to_string(),
                "characteristic_value:AA:BB:CC:DD:EE:FF:[1, 2]".to_string(),
                "descriptor_value:AA:BB:CC:DD:EE:FF:[3]".to_string(),
            ]
        );
    }

    #[test]
    fn initialize_of_the_default_platform_runs_the_callback_at_once() {
        // The default Platform is initialized, and Initialize() runs its callback.
        let mut h = harness();
        assert!(h.adapter.is_initialized());
        let (count, callback) = counter();
        h.adapter.initialize(callback);
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn base_class_gatt_queries_return_nothing() {
        // The base class has no GATT connections, and creates no local service.
        let h = harness();
        let filter = FakeFilter::new_default();
        assert!(h
            .adapter
            .retrieve_gatt_connected_devices_with_discovery_filter(&filter)
            .is_empty());
        assert!(h
            .adapter
            .create_local_gatt_service("0000180d-0000-1000-8000-00805f9b34fb", true)
            .is_none());
    }

    #[test]
    fn start_low_energy_scan_session_gives_the_filter_and_a_weak_delegate_to_the_platform() {
        // StartLowEnergyScanSession(). The C++ fixture returns nullptr, so the
        // port is checked here: the platform gets the filter, and the delegate
        // as a weak pointer that is still alive while the client keeps it.
        let mut h = harness();
        let scans = h.adapter.platform().low_energy_scans.clone();
        let make_filter = |found: i16| {
            let Some(filter) = BluetoothLowEnergyScanFilter::create_with_rssi_thresholds(
                found,
                -70,
                TimeDelta::from_secs(1),
                TimeDelta::from_secs(2),
                &[Pattern::new(0, AdvertisementDataType::ServiceData, &[0x0f])],
                None,
            ) else {
                panic!("the filter parameters are valid");
            };
            filter
        };

        let delegate = Rc::new(RefCell::new(FakeLowEnergyDelegate::default()));
        let concrete: Weak<RefCell<FakeLowEnergyDelegate>> = Rc::downgrade(&delegate);
        let weak: Weak<RefCell<dyn LowEnergyScanSessionDelegate>> = concrete;
        let session = h
            .adapter
            .platform_mut()
            .start_low_energy_scan_session(make_filter(-40), weak.clone());
        assert_eq!(
            *scans.borrow(),
            vec![LowEnergyScanStart {
                device_found_rssi_threshold: -40,
                delegate_alive: true,
            }]
        );
        assert_eq!(delegate.borrow().events, 0);

        // Once the client drops its delegate, the platform sees it as gone.
        drop(delegate);
        let second = h
            .adapter
            .platform_mut()
            .start_low_energy_scan_session(make_filter(-50), weak);
        assert_eq!(scans.borrow().last().map(|s| s.delegate_alive), Some(false));
        drop(session);
        drop(second);
    }

    #[test]
    fn weak_pointers_expire_with_the_adapter() {
        // GetWeakPtr() is valid while the shared adapter is alive.
        let h = harness();
        let shared = Rc::new(RefCell::new(h.adapter));
        let weak = BluetoothAdapter::get_weak_ptr(&shared);
        let weak_for_testing = BluetoothAdapter::get_weak_ptr_for_testing(&shared);
        assert!(weak.upgrade().is_some());
        assert!(weak_for_testing.upgrade().is_some());
        drop(shared);
        assert!(weak.upgrade().is_none());
        assert!(weak_for_testing.upgrade().is_none());
    }

    /// `kTestUUIDGenericAttribute` of `BluetoothTestBase`.
    const TEST_UUID_GENERIC_ATTRIBUTE: &str = "00001801-0000-1000-8000-00805f9b34fb";

    /// A harness whose platform has a GATT server, and the list of its services.
    fn gatt_harness() -> (crate::testing::Harness, LocalGattServices) {
        let mut h = harness();
        let services: LocalGattServices = Rc::new(RefCell::new(Vec::new()));
        h.adapter.platform_mut().local_gatt_services = Some(services.clone());
        (h, services)
    }

    /// `adapter_->CreateLocalGattService(uuid, true, nullptr)`.
    fn create_primary_service(h: &crate::testing::Harness) -> Rc<dyn LocalGattService> {
        h.adapter
            .create_local_gatt_service(TEST_UUID_GENERIC_ATTRIBUTE, true)
            .expect("the platform has a GATT server")
    }

    /// Runs one request with a success and an error callback. Returns true if
    /// the success callback ran, and false if the error callback ran. Each
    /// callback must run at most once, and exactly one must run.
    fn call_once(request: impl FnOnce(Box<dyn FnOnce()>, Box<dyn FnOnce()>)) -> bool {
        let (success, on_success) = counter();
        let (error, on_error) = counter();
        request(on_success, on_error);
        match (success.get(), error.get()) {
            (1, 0) => true,
            (0, 1) => false,
            other => panic!("expected one callback, got {other:?}"),
        }
    }

    fn ids(values: &[usize]) -> BTreeSet<usize> {
        values.iter().copied().collect()
    }

    #[test]
    fn register_local_gatt_services() {
        // RegisterLocalGattServices. A service registers once: a second Register
        // fails, and so does a second Unregister. The C++ test also creates a
        // characteristic and a descriptor on the service and checks nothing
        // about them. The LocalGattService trait has no characteristic
        // methods, so they are not created here.
        let (h, _services) = gatt_harness();
        let service = create_primary_service(&h);
        assert!(call_once(|ok, err| service.register(ok, err)));
        assert!(!call_once(|ok, err| service.register(ok, err)));
        assert!(call_once(|ok, err| service.unregister(ok, err)));
        assert!(!call_once(|ok, err| service.unregister(ok, err)));
    }

    #[test]
    fn register_multiple_services() {
        // RegisterMultipleServices. The services are numbered 0, 1 and 2 in
        // creation order, and the registered set changes as in the C++ test.
        let (h, services) = gatt_harness();
        let service2 = create_primary_service(&h);
        let service3 = create_primary_service(&h);
        let service4 = create_primary_service(&h);

        assert!(call_once(|ok, err| service2.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[0]));

        assert!(call_once(|ok, err| service3.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[0, 1]));

        assert!(call_once(|ok, err| service2.unregister(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[1]));

        assert!(call_once(|ok, err| service4.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[1, 2]));

        // Service 3 is already registered, so its second Register fails.
        assert!(!call_once(|ok, err| service3.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[1, 2]));

        assert!(call_once(|ok, err| service3.unregister(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[2]));

        assert!(call_once(|ok, err| service4.unregister(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[]));
    }

    #[test]
    fn delete_services() {
        // DeleteServices. Delete removes a service from the registered set,
        // whether or not it is registered, and a new service can then register.
        let (h, services) = gatt_harness();
        let service2 = create_primary_service(&h);
        let service3 = create_primary_service(&h);

        assert!(call_once(|ok, err| service2.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[0]));

        assert!(call_once(|ok, err| service3.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[0, 1]));

        assert!(call_once(|ok, err| service2.unregister(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[1]));

        service2.delete();
        assert_eq!(registered_gatt_service_ids(&services), ids(&[1]));

        service3.delete();
        assert_eq!(registered_gatt_service_ids(&services), ids(&[]));

        // Create a service, register it and then delete it.
        let service4 = create_primary_service(&h);
        assert!(call_once(|ok, err| service4.register(ok, err)));
        assert_eq!(registered_gatt_service_ids(&services), ids(&[2]));
        service4.delete();
        assert_eq!(registered_gatt_service_ids(&services), ids(&[]));
    }
}
