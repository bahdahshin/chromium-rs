// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/pending_connection_request_base.h`.
//!
//! The C++ class is a template over the failure type, and it is a
//! `PendingConnectionRequest` that also observes the client parameters. Here
//! [`PendingConnectionRequestBase`] is the part that does not depend on the
//! failure type. A concrete request holds it and implements
//! [`PendingConnectionRequest`], whose [`PendingConnectionRequest::base`]
//! gives this part.
//!
//! Differences from the C++:
//!
//! - The client parameters are a [`ClientConnectionParametersImpl`], the
//!   concrete class of `chromeos/ash/services/secure_channel/client_connection_parameters_impl`.
//!   The C++ holds a `ClientConnectionParameters` pointer to it.
//! - The delegate is a `Weak` reference, as the C++ delegate is a raw pointer
//!   that its owner keeps alive. If the delegate is gone, the notification is
//!   not made.
//! - The readable request type is used only in logs, which are not ported.
//! - The request ID is read when the request is made. The C++ reads it from
//!   the parameters, which are no longer there after extraction.

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s41::client_connection_parameters::ClientConnectionObserver;
use chromeos_ash_s43::connection_priority::ConnectionPriority;
use chromeos_ash_s43::pending_connection_request_delegate::{
    FailedConnectionReason, PendingConnectionRequestDelegate,
};
use chromeos_ash_s44::client_connection_parameters_impl::ClientConnectionParametersImpl;
use chromium_base::token::UnguessableToken;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    ConnectionAttemptFailureReason, DiscoveryErrorCode, DiscoveryResult, SecureChannelState,
};

/// The state of a request that its observer of the client parameters also
/// reaches. The observer holds a `Weak` reference to it.
pub(crate) struct Shared {
    request_id: UnguessableToken,
    delegate: Weak<dyn PendingConnectionRequestDelegate>,
    /// `client_connection_parameters_`. `None` once they are extracted.
    parameters: RefCell<Option<Box<ClientConnectionParametersImpl>>>,
    /// The observer that is added to `parameters`, kept so that it can be
    /// removed again.
    parameters_observer: Rc<dyn ClientConnectionObserver>,
    has_finished_without_connection: Cell<bool>,
}

impl Shared {
    /// `StopRequestDueToConnectionFailures`.
    pub(crate) fn stop_request_due_to_connection_failures(
        &self,
        failure_reason: ConnectionAttemptFailureReason,
    ) {
        // The C++ logs a warning here and returns.
        if self.has_finished_without_connection.get() {
            return;
        }
        if let Some(parameters) = self.parameters.borrow_mut().as_mut() {
            parameters.set_connection_attempt_failed(failure_reason);
        }
        self.on_finished_without_connection(FailedConnectionReason::RequestFailed);
    }

    /// `OnFinishedWithoutConnection`: notifies the delegate, once.
    fn on_finished_without_connection(&self, reason: FailedConnectionReason) {
        debug_assert!(!self.has_finished_without_connection.get());
        self.has_finished_without_connection.set(true);
        // The delegate may delete this request, so no borrow of this state is
        // held during the call.
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_request_finished_without_connection(&self.request_id, reason);
        }
    }
}

/// The observer of the client parameters. It holds a `Weak` reference to the
/// request, so the parameters do not keep the request alive.
struct ParametersObserver {
    shared: Weak<Shared>,
}

impl ClientConnectionObserver for ParametersObserver {
    /// `OnConnectionRequestCanceled`.
    fn on_connection_request_canceled(&self) {
        if let Some(shared) = self.shared.upgrade() {
            shared.on_finished_without_connection(FailedConnectionReason::RequestCanceledByClient);
        }
    }
}

/// `PendingConnectionRequestBase`, without the failure type.
pub struct PendingConnectionRequestBase {
    shared: Rc<Shared>,
    connection_priority: ConnectionPriority,
}

impl PendingConnectionRequestBase {
    /// The constructor. It observes `client_connection_parameters`.
    pub fn new(
        client_connection_parameters: Box<ClientConnectionParametersImpl>,
        connection_priority: ConnectionPriority,
        delegate: Weak<dyn PendingConnectionRequestDelegate>,
    ) -> Self {
        let request_id = client_connection_parameters.id();
        let shared = Rc::new_cyclic(|weak: &Weak<Shared>| {
            let parameters_observer: Rc<dyn ClientConnectionObserver> =
                Rc::new(ParametersObserver {
                    shared: weak.clone(),
                });
            Shared {
                request_id,
                delegate,
                parameters: RefCell::new(Some(client_connection_parameters)),
                parameters_observer,
                has_finished_without_connection: Cell::new(false),
            }
        });
        if let Some(parameters) = shared.parameters.borrow().as_ref() {
            parameters.add_observer(&shared.parameters_observer);
        }
        Self {
            shared,
            connection_priority,
        }
    }

    /// `connection_priority()`.
    pub fn connection_priority(&self) -> ConnectionPriority {
        self.connection_priority
    }

    /// `GetRequestId()`.
    pub fn request_id(&self) -> UnguessableToken {
        self.shared.request_id
    }

    /// The state that the observers of the request reach.
    pub(crate) fn shared(&self) -> &Rc<Shared> {
        &self.shared
    }

    /// `StopRequestDueToConnectionFailures`. Derived requests call this to give
    /// up on the request after connection failures.
    pub fn stop_request_due_to_connection_failures(
        &self,
        failure_reason: ConnectionAttemptFailureReason,
    ) {
        self.shared
            .stop_request_due_to_connection_failures(failure_reason);
    }

    /// `UpdateBleDiscoveryState`.
    pub fn update_ble_discovery_state(
        &self,
        discovery_result: DiscoveryResult,
        potential_error_code: Option<DiscoveryErrorCode>,
    ) {
        if let Some(parameters) = self.shared.parameters.borrow_mut().as_mut() {
            parameters.set_ble_discovery_state(discovery_result, potential_error_code);
        }
    }

    /// `UpdateNearbyConnectionChange`.
    pub fn update_nearby_connection_change(
        &self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        if let Some(parameters) = self.shared.parameters.borrow_mut().as_mut() {
            parameters.set_nearby_connection_state(step, result);
        }
    }

    /// `UpdateSecureChannelChange`.
    pub fn update_secure_channel_change(&self, secure_channel_state: SecureChannelState) {
        if let Some(parameters) = self.shared.parameters.borrow_mut().as_mut() {
            parameters.set_secure_channel_authentication_state(secure_channel_state);
        }
    }

    /// `ExtractClientConnectionParameters`: stops observing the parameters and
    /// gives them out. `None` if they were already extracted.
    pub fn extract_client_connection_parameters(
        &self,
    ) -> Option<Box<ClientConnectionParametersImpl>> {
        let parameters = self.shared.parameters.borrow_mut().take()?;
        parameters.remove_observer(&self.shared.parameters_observer);
        Some(parameters)
    }
}
