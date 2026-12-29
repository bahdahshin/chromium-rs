// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/feature_status_provider.{h,cc}`.

use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRefList;
use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
use chromium_base::observers::ObserverList;

/// `FeatureStatusProvider::Observer`.
pub trait FeatureStatusObserver {
    /// Called when the status has changed; use `get_status` for the new status.
    fn on_feature_status_changed(&self);

    /// Called when there are eligible Phone Hub Hosts.
    fn on_eligible_phone_hub_host_found(&self, _device: &RemoteDeviceRefList) {}
}

/// The observers that every `FeatureStatusProvider` has.
#[derive(Default)]
pub struct FeatureStatusProviderBase {
    observer_list: ObserverList<dyn FeatureStatusObserver>,
}

/// `FeatureStatusProvider`. The C++ base class has one pure virtual method,
/// `GetStatus`, so the base is a trait with the observer list in
/// [`FeatureStatusProviderBase`].
pub trait FeatureStatusProvider {
    /// The observers that the implementation keeps.
    fn base(&self) -> &FeatureStatusProviderBase;

    /// The current status.
    fn get_status(&self) -> FeatureStatus;

    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn FeatureStatusObserver>) {
        self.base().observer_list.add(observer);
    }

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn FeatureStatusObserver>) {
        self.base().observer_list.remove(observer);
    }

    /// `NotifyStatusChanged`. Observers may add or remove observers while
    /// they are notified.
    fn notify_status_changed(&self) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_feature_status_changed());
    }

    /// `NotifyEligibleDevicesFound`.
    fn notify_eligible_devices_found(&self, devices: &RemoteDeviceRefList) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_eligible_phone_hub_host_found(devices));
    }
}
