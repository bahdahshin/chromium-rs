// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/pending_connection_request.h`.
//!
//! The C++ class is a template over the failure type, with virtual methods
//! that the derived requests override. Here it is the trait
//! [`PendingConnectionRequest`], whose [`PendingConnectionRequest::base`]
//! gives the state that the requests share.
//!
//! Differences from the C++: the C++ `ExtractClientConnectionParameters` returns
//! a `ClientConnectionParameters` pointer, which is the base of
//! [`ClientConnectionParametersImpl`]. Here the concrete type is returned.

use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s44::client_connection_parameters_impl::ClientConnectionParametersImpl;
use chromium_base::token::UnguessableToken;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    DiscoveryErrorCode, DiscoveryResult, SecureChannelState,
};

use crate::pending_connection_request_base::PendingConnectionRequestBase;

/// `PendingConnectionRequest<FailureDetailType>`.
pub trait PendingConnectionRequest<F> {
    /// The state that the requests share: the priority, the ID, and the
    /// client parameters.
    fn base(&self) -> &PendingConnectionRequestBase;

    /// Handles a failed connection attempt. Derived requests may choose to stop
    /// trying to connect after some number of failures.
    fn handle_connection_failure(&mut self, failure_detail: F);

    /// Handles a change of the BLE discovery state. Does nothing by default.
    fn handle_ble_discovery_state_change(
        &mut self,
        _discovery_result: DiscoveryResult,
        _potential_error_code: Option<DiscoveryErrorCode>,
    ) {
    }

    /// Handles a change of the Nearby connection. Does nothing by default.
    fn handle_nearby_connection_change(
        &mut self,
        _step: NearbyConnectionStep,
        _result: NearbyConnectionStepResult,
    ) {
    }

    /// Handles a change of the Secure Channel state. Does nothing by default.
    fn handle_secure_channel_changed(&mut self, _secure_channel_state: SecureChannelState) {}

    /// `connection_priority()`.
    fn connection_priority(&self) -> ConnectionPriority {
        self.base().connection_priority()
    }

    /// `GetRequestId()`.
    fn get_request_id(&self) -> UnguessableToken {
        self.base().request_id()
    }

    /// `ExtractClientConnectionParameters()`, the protected virtual method.
    fn extract_client_connection_parameters(
        &mut self,
    ) -> Option<Box<ClientConnectionParametersImpl>> {
        self.base().extract_client_connection_parameters()
    }
}

/// `PendingConnectionRequest::ExtractClientConnectionParameters(request)`:
/// extracts the parameters and deletes the request, so that it is not used
/// after the extraction.
pub fn extract_client_connection_parameters<F>(
    mut request: Box<dyn PendingConnectionRequest<F>>,
) -> Option<Box<ClientConnectionParametersImpl>> {
    request.extract_client_connection_parameters()
}
