// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/device_sync_base.{h,cc}`.
//!
//! The C++ class implements only `AddObserver` of `mojom::DeviceSync`, and its
//! derived classes implement the rest. In Rust, the receivers are bound to a
//! target that holds only a `Weak` reference to the derived object, as the C++
//! holds `this` without owning it. The `Shutdown()` hook is a closure given to
//! [`DeviceSyncBase::new`].
//!
//! The disconnect handler holds only a `Weak` reference to the receiver set, so
//! the set does not keep itself alive.

use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, PendingRemote, ReceiverSet, RemoteSet};
use chromium_mojom::chromeos::ash::components::multidevice::mojom::multidevice_types::{
    RemoteDevice, SoftwareFeature,
};
use chromium_mojom::chromeos::ash::services::device_sync::public::mojom::device_sync::{
    BetterTogetherMetadataStatus, CryptAuthService, DebugInfo, DeviceActivityStatus, DeviceSync,
    DeviceSyncObserver, FeatureStatusChange, FindEligibleDevicesResponse, GroupPrivateKeyStatus,
    NetworkRequestResult,
};

/// Base DeviceSync implementation.
pub struct DeviceSyncBase {
    observers: RemoteSet<dyn DeviceSyncObserver>,
    receivers: Rc<ReceiverSet<dyn DeviceSync>>,
}

impl DeviceSyncBase {
    /// `DeviceSyncBase()`, with `shutdown` as the derived class's `Shutdown()`.
    /// It runs each time the last receiver disconnects.
    pub fn new(shutdown: Rc<dyn Fn()>) -> Self {
        let receivers: Rc<ReceiverSet<dyn DeviceSync>> = Rc::new(ReceiverSet::default());
        let weak_receivers: Weak<ReceiverSet<dyn DeviceSync>> = Rc::downgrade(&receivers);
        receivers.set_disconnect_handler(move |_id| {
            Self::on_disconnection(&weak_receivers, &shutdown);
        });
        Self {
            observers: RemoteSet::default(),
            receivers,
        }
    }

    /// `DeviceSyncBase::AddObserver()`: adds the observer, then runs the
    /// callback.
    pub fn add_observer(
        &self,
        observer: PendingRemote<dyn DeviceSyncObserver>,
        callback: Box<dyn FnOnce()>,
    ) {
        self.observers.add(observer);
        callback();
    }

    /// `DeviceSyncBase::BindReceiver()`. `target` is the derived object that
    /// implements the interface, as `this` is in the C++. It is held weakly:
    /// the receiver set is owned by this object, so a strong reference would
    /// make a cycle.
    pub fn bind_receiver(
        &self,
        target: Weak<dyn DeviceSync>,
        receiver: PendingReceiver<dyn DeviceSync>,
    ) {
        let target: Rc<dyn DeviceSync> = Rc::new(ReceiverTarget(target));
        self.receivers.add(target, receiver);
    }

    /// `DeviceSyncBase::CloseAllReceivers()`.
    pub fn close_all_receivers(&self) {
        self.receivers.clear();
    }

    /// `DeviceSyncBase::NotifyOnEnrollmentFinished()`.
    pub fn notify_on_enrollment_finished(&self) {
        self.observers
            .call_all(|observer| observer.on_enrollment_finished());
    }

    /// `DeviceSyncBase::NotifyOnNewDevicesSynced()`.
    pub fn notify_on_new_devices_synced(&self) {
        self.observers
            .call_all(|observer| observer.on_new_devices_synced());
    }

    /// `DeviceSyncBase::OnDisconnection()`: shuts down when no client is left.
    fn on_disconnection(receivers: &Weak<ReceiverSet<dyn DeviceSync>>, shutdown: &Rc<dyn Fn()>) {
        let no_receivers_left = receivers
            .upgrade()
            .is_none_or(|receivers| receivers.is_empty());
        if no_receivers_left {
            shutdown();
        }
    }
}

/// The target of the receivers. It passes each call on to the derived object,
/// and does not keep it. A call that arrives after the derived object is gone
/// is dropped, with its callback.
struct ReceiverTarget(Weak<dyn DeviceSync>);

impl DeviceSync for ReceiverTarget {
    fn add_observer(
        &self,
        observer: PendingRemote<dyn DeviceSyncObserver>,
        callback: Box<dyn FnOnce()>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.add_observer(observer, callback);
        }
    }

    fn force_enrollment_now(&self, callback: Box<dyn FnOnce(bool)>) {
        if let Some(target) = self.0.upgrade() {
            target.force_enrollment_now(callback);
        }
    }

    fn force_sync_now(&self, callback: Box<dyn FnOnce(bool)>) {
        if let Some(target) = self.0.upgrade() {
            target.force_sync_now(callback);
        }
    }

    fn get_group_private_key_status(&self, callback: Box<dyn FnOnce(GroupPrivateKeyStatus)>) {
        if let Some(target) = self.0.upgrade() {
            target.get_group_private_key_status(callback);
        }
    }

    fn get_better_together_metadata_status(
        &self,
        callback: Box<dyn FnOnce(BetterTogetherMetadataStatus)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.get_better_together_metadata_status(callback);
        }
    }

    fn get_synced_devices(&self, callback: Box<dyn FnOnce(Option<Vec<RemoteDevice>>)>) {
        if let Some(target) = self.0.upgrade() {
            target.get_synced_devices(callback);
        }
    }

    fn get_local_device_metadata(&self, callback: Box<dyn FnOnce(Option<RemoteDevice>)>) {
        if let Some(target) = self.0.upgrade() {
            target.get_local_device_metadata(callback);
        }
    }

    fn set_software_feature_state(
        &self,
        device_public_key: String,
        software_feature: SoftwareFeature,
        enabled: bool,
        is_exclusive: bool,
        callback: Box<dyn FnOnce(NetworkRequestResult)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.set_software_feature_state(
                device_public_key,
                software_feature,
                enabled,
                is_exclusive,
                callback,
            );
        }
    }

    fn set_feature_status(
        &self,
        device_instance_id: String,
        feature: SoftwareFeature,
        status_change: FeatureStatusChange,
        callback: Box<dyn FnOnce(NetworkRequestResult)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.set_feature_status(device_instance_id, feature, status_change, callback);
        }
    }

    fn find_eligible_devices(
        &self,
        software_feature: SoftwareFeature,
        callback: Box<dyn FnOnce(NetworkRequestResult, Option<FindEligibleDevicesResponse>)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.find_eligible_devices(software_feature, callback);
        }
    }

    fn notify_devices(
        &self,
        device_instance_ids: Vec<String>,
        cryptauth_service: CryptAuthService,
        feature: SoftwareFeature,
        callback: Box<dyn FnOnce(NetworkRequestResult)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.notify_devices(device_instance_ids, cryptauth_service, feature, callback);
        }
    }

    fn get_devices_activity_status(
        &self,
        callback: Box<dyn FnOnce(NetworkRequestResult, Option<Vec<DeviceActivityStatus>>)>,
    ) {
        if let Some(target) = self.0.upgrade() {
            target.get_devices_activity_status(callback);
        }
    }

    fn get_debug_info(&self, callback: Box<dyn FnOnce(Option<DebugInfo>)>) {
        if let Some(target) = self.0.upgrade() {
            target.get_debug_info(callback);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn last_disconnection_shuts_down() {
        let shutdowns = Rc::new(Cell::new(0));
        let shutdowns_for_hook = Rc::clone(&shutdowns);
        let shutdown: Rc<dyn Fn()> = Rc::new(move || {
            shutdowns_for_hook.set(shutdowns_for_hook.get() + 1);
        });
        let receivers: Rc<ReceiverSet<dyn DeviceSync>> = Rc::new(ReceiverSet::default());
        let weak_receivers = Rc::downgrade(&receivers);
        DeviceSyncBase::on_disconnection(&weak_receivers, &shutdown);
        assert_eq!(shutdowns.get(), 1);
        drop(receivers);
        DeviceSyncBase::on_disconnection(&weak_receivers, &shutdown);
        assert_eq!(shutdowns.get(), 2);
    }

    struct Target;

    impl DeviceSync for Target {
        fn add_observer(
            &self,
            _: PendingRemote<dyn DeviceSyncObserver>,
            callback: Box<dyn FnOnce()>,
        ) {
            callback();
        }
        fn force_enrollment_now(&self, _: Box<dyn FnOnce(bool)>) {}
        fn force_sync_now(&self, _: Box<dyn FnOnce(bool)>) {}
        fn get_group_private_key_status(&self, _: Box<dyn FnOnce(GroupPrivateKeyStatus)>) {}
        fn get_better_together_metadata_status(
            &self,
            _: Box<dyn FnOnce(BetterTogetherMetadataStatus)>,
        ) {
        }
        fn get_synced_devices(&self, _: Box<dyn FnOnce(Option<Vec<RemoteDevice>>)>) {}
        fn get_local_device_metadata(&self, _: Box<dyn FnOnce(Option<RemoteDevice>)>) {}
        fn set_software_feature_state(
            &self,
            _: String,
            _: SoftwareFeature,
            _: bool,
            _: bool,
            _: Box<dyn FnOnce(NetworkRequestResult)>,
        ) {
        }
        fn set_feature_status(
            &self,
            _: String,
            _: SoftwareFeature,
            _: FeatureStatusChange,
            _: Box<dyn FnOnce(NetworkRequestResult)>,
        ) {
        }
        fn find_eligible_devices(
            &self,
            _: SoftwareFeature,
            _: Box<dyn FnOnce(NetworkRequestResult, Option<FindEligibleDevicesResponse>)>,
        ) {
        }
        fn notify_devices(
            &self,
            _: Vec<String>,
            _: CryptAuthService,
            _: SoftwareFeature,
            _: Box<dyn FnOnce(NetworkRequestResult)>,
        ) {
        }
        fn get_devices_activity_status(
            &self,
            _: Box<dyn FnOnce(NetworkRequestResult, Option<Vec<DeviceActivityStatus>>)>,
        ) {
        }
        fn get_debug_info(&self, callback: Box<dyn FnOnce(Option<DebugInfo>)>) {
            callback(None);
        }
    }

    #[test]
    fn target_does_not_keep_the_derived_object_alive() {
        let target: Rc<dyn DeviceSync> = Rc::new(Target);
        let weak: Weak<dyn DeviceSync> = Rc::downgrade(&target);
        let forwarder = ReceiverTarget(weak);
        let ran = Rc::new(Cell::new(false));
        let ran_for_callback = Rc::clone(&ran);
        forwarder.get_debug_info(Box::new(move |_| ran_for_callback.set(true)));
        assert!(ran.get());
        drop(target);
        let ran_after = Rc::new(Cell::new(false));
        let ran_after_for_callback = Rc::clone(&ran_after);
        forwarder.get_debug_info(Box::new(move |_| ran_after_for_callback.set(true)));
        assert!(!ran_after.get());
    }
}
