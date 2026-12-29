// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/public/cpp/multidevice_setup_client.{h,cc}`.
//!
//! The C++ class is abstract. Here the subclass implements the methods of
//! [`MultiDeviceSetupClient`] and returns its [`MultiDeviceSetupClientBase`]
//! from `base`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromeos_ash_s4::remote_device_ref::{RemoteDeviceRef, RemoteDeviceRefList};
use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    EventTypeForDebugging, Feature, FeatureState, HostStatus,
};

/// `MultiDeviceSetupClient::HostStatusWithDevice`. The device is `None` when
/// the status is `kNoEligibleHosts` or `kEligibleHostExistsButNoHostSet`.
pub type HostStatusWithDevice = (HostStatus, Option<RemoteDeviceRef>);

/// `MultiDeviceSetupClient::FeatureStatesMap`, sorted by feature.
pub type FeatureStatesMap = BTreeMap<Feature, FeatureState>;

/// `MultiDeviceSetupClient::Observer`.
pub trait MultiDeviceSetupClientObserver {
    /// Called whenever the host status changes.
    fn on_host_status_changed(&self, _host_device_with_status: &HostStatusWithDevice) {}
    /// Called whenever the state of any feature has changed.
    fn on_feature_states_changed(&self, _feature_states_map: &FeatureStatesMap) {}
}

/// The observers that every `MultiDeviceSetupClient` has.
#[derive(Default)]
pub struct MultiDeviceSetupClientBase {
    observer_list: ObserverList<dyn MultiDeviceSetupClientObserver>,
}

/// Provides clients access to the MultiDeviceSetup API.
pub trait MultiDeviceSetupClient {
    /// The observers that the subclass keeps, as the C++ base class does.
    fn base(&self) -> &MultiDeviceSetupClientBase;

    /// Gives the eligible host devices to `callback`.
    fn get_eligible_host_devices(&self, callback: Box<dyn FnOnce(&RemoteDeviceRefList)>);

    /// Sets the host device. `callback` gets whether it succeeded.
    fn set_host_device(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        auth_token: &str,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// Removes the host device.
    fn remove_host_device(&self);

    /// The current host status.
    fn get_host_status(&self) -> &HostStatusWithDevice;

    /// Sets whether `feature` is enabled. `callback` gets whether it succeeded.
    fn set_feature_enabled_state(
        &self,
        feature: Feature,
        enabled: bool,
        auth_token: Option<&str>,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// The states of all the features.
    fn get_feature_states(&self) -> &FeatureStatesMap;

    /// Retries the most recent `set_host_device` call now. `callback` gets
    /// whether it succeeded.
    fn retry_set_host_now(&self, callback: Box<dyn FnOnce(bool)>);

    /// Triggers an event for debugging. `callback` gets whether it succeeded.
    fn trigger_event_for_debugging(
        &self,
        event_type: EventTypeForDebugging,
        callback: Box<dyn FnOnce(bool)>,
    );

    /// Sets the phone instance ID of Quick Start.
    fn set_quick_start_phone_instance_id(&self, qs_phone_instance_id: &str);

    /// Adds `observer`. Adding it again has no effect.
    fn add_observer(&self, observer: &Rc<dyn MultiDeviceSetupClientObserver>) {
        self.base().observer_list.add(observer);
    }

    /// Removes `observer`.
    fn remove_observer(&self, observer: &Rc<dyn MultiDeviceSetupClientObserver>) {
        self.base().observer_list.remove(observer);
    }

    /// The state of `feature`.
    ///
    /// # Panics
    ///
    /// Panics when the map has no entry for `feature`. The C++ dereferences
    /// the end iterator in that case.
    fn get_feature_state(&self, feature: Feature) -> FeatureState {
        match self.get_feature_states().get(&feature) {
            Some(state) => *state,
            None => panic!("no state for feature {feature:?}"),
        }
    }

    /// Tells the observers about a change of the host status.
    fn notify_host_status_changed(&self, host_status_with_device: &HostStatusWithDevice) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_host_status_changed(host_status_with_device));
    }

    /// Tells the observers about a change of the feature states.
    fn notify_feature_state_changed(&self, feature_states_map: &FeatureStatesMap) {
        self.base()
            .observer_list
            .notify(|observer| observer.on_feature_states_changed(feature_states_map));
    }
}

/// The host status that is used before there is any: no eligible hosts.
/// `MultiDeviceSetupClient::GenerateDefaultHostStatusWithDevice`.
pub fn generate_default_host_status_with_device() -> HostStatusWithDevice {
    (HostStatus::kNoEligibleHosts, None)
}

/// The default feature states. `default_value` is either
/// `kProhibitedByPolicy` or `kUnavailableNoVerifiedHost_ClientNotReady`.
///
/// # Panics
///
/// Debug builds check `default_value` and the size of the map, as the C++
/// `DCHECK`s do.
pub fn generate_default_feature_states_map(default_value: FeatureState) -> FeatureStatesMap {
    debug_assert!(
        default_value == FeatureState::kUnavailableNoVerifiedHost_ClientNotReady
            || default_value == FeatureState::kProhibitedByPolicy
    );
    let map: FeatureStatesMap = [
        Feature::kBetterTogetherSuite,
        Feature::kInstantTethering,
        Feature::kSmartLock,
        Feature::kPhoneHub,
        Feature::kPhoneHubNotifications,
        Feature::kPhoneHubTaskContinuation,
        Feature::kWifiSync,
        Feature::kEche,
        Feature::kPhoneHubCameraRoll,
    ]
    .into_iter()
    .map(|feature| (feature, default_value))
    .collect();
    debug_assert_eq!(map.len(), Feature::kMaxValue as usize);
    map
}

fn host_status_to_string(status: HostStatus) -> &'static str {
    match status {
        HostStatus::kNoEligibleHosts => "[kNoEligibleHosts]",
        HostStatus::kEligibleHostExistsButNoHostSet => "[kEligibleHostExistsButNoHostSet]",
        HostStatus::kHostSetLocallyButWaitingForBackendConfirmation => {
            "[kHostSetLocallyButWaitingForBackendConfirmation]"
        }
        HostStatus::kHostSetButNotYetVerified => "[kHostSetButNotYetVerified]",
        HostStatus::kHostVerified => "[kHostVerified]",
    }
}

/// `FeatureStatesMapToString`. Each feature and state is written with its
/// `Debug` name, which is the mojom enum name.
pub fn feature_states_map_to_string(map: &FeatureStatesMap) -> String {
    let mut text = String::from("{\n");
    for (feature, state) in map {
        text.push_str(&format!("  {feature:?}: {state:?},\n"));
    }
    text.push('}');
    text
}

/// `HostStatusWithDeviceToString`. The device is written with its PII-free
/// name, or as ` no device`.
pub fn host_status_with_device_to_string(host_status_with_device: &HostStatusWithDevice) -> String {
    let device_name = match &host_status_with_device.1 {
        Some(device) => device.pii_free_name(),
        None => " no device",
    };
    format!(
        "{{\n  {}: {}\n}}",
        host_status_to_string(host_status_with_device.0),
        device_name
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_host_status_has_no_device() {
        let status = generate_default_host_status_with_device();
        assert_eq!(status.0, HostStatus::kNoEligibleHosts);
        assert!(status.1.is_none());
        assert_eq!(
            host_status_with_device_to_string(&status),
            "{\n  [kNoEligibleHosts]:  no device\n}"
        );
    }

    #[test]
    fn default_feature_states_cover_every_feature() {
        let map = generate_default_feature_states_map(FeatureState::kProhibitedByPolicy);
        assert_eq!(map.len(), 9);
        assert!(map
            .values()
            .all(|state| *state == FeatureState::kProhibitedByPolicy));
    }
}
