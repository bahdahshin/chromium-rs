// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/secure_channel/nearby_endpoint_finder.{h,cc}`: the
//! base of the finders that look for the Nearby Connections endpoint of a
//! device. A finder is started once with a Bluetooth address and an EID; it
//! reports the endpoint it finds, or the status of a failure.
//!
//! The C++ class is abstract with one virtual method, `PerformFindEndpoint`.
//! Here it is a trait, and the state of the C++ base class is
//! [`NearbyEndpointFinderState`].
//!
//! ## Differences from the C++
//! - `CHECK(remote_device_bluetooth_address_.empty(), NotFatalUntil::M160)` in
//!   `find_endpoint` is an `assert!`: see its `# Panics` note.
//! - The endpoint info is an `Option`, as the C++ `DiscoveredEndpointInfoPtr`
//!   is a nullable pointer.

use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::{
    DiscoveredEndpointInfo, Status,
};

/// `NearbyEndpointFinder::EndpointCallback`: the endpoint ID and its info.
pub type EndpointCallback = Box<dyn FnOnce(&str, Option<DiscoveredEndpointInfo>)>;

/// `NearbyEndpointFinder::FailureCallback`: the status of the failure.
pub type FailureCallback = Box<dyn FnOnce(Status)>;

/// The state of the C++ `NearbyEndpointFinder` base class.
#[derive(Default)]
pub struct NearbyEndpointFinderState {
    /// The 6-byte MAC address of the device over Bluetooth.
    remote_device_bluetooth_address: Vec<u8>,
    /// The EID of the device.
    eid: Vec<u8>,
    /// Called with the endpoint that is found.
    success_callback: Option<EndpointCallback>,
    /// Called with the status of a failure.
    failure_callback: Option<FailureCallback>,
}

impl NearbyEndpointFinderState {
    /// `remote_device_bluetooth_address()`.
    pub fn remote_device_bluetooth_address(&self) -> &[u8] {
        &self.remote_device_bluetooth_address
    }

    /// `eid()`.
    pub fn eid(&self) -> &[u8] {
        &self.eid
    }
}

/// `NearbyEndpointFinder`: the trait of a finder.
pub trait NearbyEndpointFinder {
    /// The base state of the finder.
    fn state(&self) -> &NearbyEndpointFinderState;

    /// The base state of the finder, for changes.
    fn state_mut(&mut self) -> &mut NearbyEndpointFinderState;

    /// `PerformFindEndpoint()`: starts the search. The result is reported with
    /// [`NearbyEndpointFinder::notify_endpoint_found`] or
    /// [`NearbyEndpointFinder::notify_endpoint_discovery_failure`].
    fn perform_find_endpoint(&mut self);

    /// `FindEndpoint()`: attempts to find the endpoint of the device with the
    /// given Bluetooth address, a 6-byte MAC address.
    ///
    /// # Panics
    ///
    /// Panics if the finder was already started, as the C++ `CHECK` says
    /// (`NotFatalUntil::M160`): it is only intended to be called once.
    fn find_endpoint(
        &mut self,
        remote_device_bluetooth_address: Vec<u8>,
        eid: Vec<u8>,
        success_callback: EndpointCallback,
        failure_callback: FailureCallback,
    ) {
        assert!(
            self.state().remote_device_bluetooth_address.is_empty(),
            "FindEndpoint is only intended to be called once"
        );
        let state = self.state_mut();
        state.remote_device_bluetooth_address = remote_device_bluetooth_address;
        state.eid = eid;
        state.success_callback = Some(success_callback);
        state.failure_callback = Some(failure_callback);
        self.perform_find_endpoint();
    }

    /// `NotifyEndpointFound()`: runs the success callback once.
    fn notify_endpoint_found(&mut self, endpoint_id: &str, info: Option<DiscoveredEndpointInfo>) {
        if let Some(callback) = self.state_mut().success_callback.take() {
            callback(endpoint_id, info);
        }
    }

    /// `NotifyEndpointDiscoveryFailure()`: runs the failure callback once.
    fn notify_endpoint_discovery_failure(&mut self, status: Status) {
        if let Some(callback) = self.state_mut().failure_callback.take() {
            callback(status);
        }
    }
}
