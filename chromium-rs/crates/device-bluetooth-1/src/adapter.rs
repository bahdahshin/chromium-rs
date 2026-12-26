// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The adapter state shared by all platforms: observers, power state and the
//! callbacks waiting for it. Discovery, pairing delegates and devices are in
//! their own modules, as `bluetooth_adapter.cc` keeps them in one class.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;

use crate::discovery::{DiscoveryState, SessionId, SessionRecord, StartOrStopDiscoveryCallback};
use crate::filter::DiscoveryFilter;
use crate::platform::{Observer, PermissionStatus, Platform};

/// A callback that runs once, with no arguments.
pub type Closure = Box<dyn FnOnce()>;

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
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::platform::{DiscoverySessionOutcome, Observer};
    use crate::testing::{counter, harness, FakeDevice, FakeObserver};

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
}
