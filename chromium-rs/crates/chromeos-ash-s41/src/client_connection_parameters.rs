// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/client_connection_parameters.h`
//! and `.cc`.
//!
//! The C++ class is a base class: its subclass implements the protected pure
//! virtual methods. Here they are the trait [`ClientConnectionImpl`], which the
//! caller passes to each method that calls them. The pending mojo handles of
//! those methods are associated types of the trait.

use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::nearby_connector::{
    NearbyConnectionStep, NearbyConnectionStepResult,
};
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::{
    ConnectionAttemptFailureReason, DiscoveryErrorCode, DiscoveryResult, SecureChannelState,
};

/// `ClientConnectionParameters::Observer`.
pub trait ClientConnectionObserver {
    /// `OnConnectionRequestCanceled`.
    fn on_connection_request_canceled(&self);
}

/// The protected pure virtual methods of `ClientConnectionParameters`, which a
/// subclass implements.
pub trait ClientConnectionImpl {
    /// `mojom::Channel` as a pending remote.
    type PendingChannel;
    /// `mojom::MessageReceiver` as a pending receiver.
    type PendingMessageReceiver;
    /// `mojom::NearbyConnectionStateListener` as a pending receiver.
    type PendingNearbyConnectionStateListener;

    /// `HasClientCanceledRequest`.
    fn has_client_canceled_request(&self) -> bool;

    /// `PerformSetConnectionAttemptFailed`.
    fn perform_set_connection_attempt_failed(&mut self, reason: ConnectionAttemptFailureReason);

    /// `PerformSetConnectionSucceeded`.
    fn perform_set_connection_succeeded(
        &mut self,
        channel: Self::PendingChannel,
        message_receiver_receiver: Self::PendingMessageReceiver,
        nearby_connection_state_listener_receiver: Self::PendingNearbyConnectionStateListener,
    );

    /// `UpdateBleDiscoveryState`.
    fn update_ble_discovery_state(
        &mut self,
        discovery_result: DiscoveryResult,
        potential_error_code: Option<DiscoveryErrorCode>,
    );

    /// `UpdateNearbyConnectionState`.
    fn update_nearby_connection_state(
        &mut self,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    );

    /// `UpdateSecureChannelAuthenticationState`.
    fn update_secure_channel_authentication_state(&mut self, state: SecureChannelState);
}

/// `secure_channel::ClientConnectionParameters`: the parameters of a client
/// request. They are tightly coupled to the communication channel.
pub struct ClientConnectionParameters {
    feature: String,
    id: UnguessableToken,
    observer_list: ObserverList<dyn ClientConnectionObserver>,
    has_invoked_delegate_function: bool,
}

impl ClientConnectionParameters {
    /// The constructor. `feature` must not be empty (a `DCHECK` in C++).
    pub fn new(feature: &str) -> Self {
        debug_assert!(!feature.is_empty());
        Self {
            feature: feature.to_string(),
            id: UnguessableToken::create(&SystemRandom),
            observer_list: ObserverList::default(),
            has_invoked_delegate_function: false,
        }
    }

    /// `id()`.
    pub fn id(&self) -> UnguessableToken {
        self.id
    }

    /// `feature()`.
    pub fn feature(&self) -> &str {
        &self.feature
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn ClientConnectionObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn ClientConnectionObserver>) {
        self.observer_list.remove(observer);
    }

    /// `IsClientWaitingForResponse`: the client has neither canceled the
    /// request nor had one of its delegate callbacks invoked.
    pub fn is_client_waiting_for_response<I: ClientConnectionImpl>(&self, imp: &I) -> bool {
        !self.has_invoked_delegate_function && !imp.has_client_canceled_request()
    }

    /// `SetConnectionAttemptFailed`.
    ///
    /// # Panics
    ///
    /// Panics if a delegate function was already invoked or the client has
    /// canceled the request, as `NOTREACHED` does in C++.
    pub fn set_connection_attempt_failed<I: ClientConnectionImpl>(
        &mut self,
        imp: &mut I,
        reason: ConnectionAttemptFailureReason,
    ) {
        self.verify_delegate_waiting_for_response("SetConnectionAttemptFailed", imp);
        self.has_invoked_delegate_function = true;
        imp.perform_set_connection_attempt_failed(reason);
    }

    /// `SetConnectionSucceeded`.
    ///
    /// # Panics
    ///
    /// As [`Self::set_connection_attempt_failed`].
    pub fn set_connection_succeeded<I: ClientConnectionImpl>(
        &mut self,
        imp: &mut I,
        channel: I::PendingChannel,
        message_receiver_receiver: I::PendingMessageReceiver,
        nearby_connection_state_listener_receiver: I::PendingNearbyConnectionStateListener,
    ) {
        self.verify_delegate_waiting_for_response("SetConnectionSucceeded", imp);
        self.has_invoked_delegate_function = true;
        imp.perform_set_connection_succeeded(
            channel,
            message_receiver_receiver,
            nearby_connection_state_listener_receiver,
        );
    }

    /// `SetBleDiscoveryState`.
    pub fn set_ble_discovery_state<I: ClientConnectionImpl>(
        &self,
        imp: &mut I,
        discovery_result: DiscoveryResult,
        potential_error_code: Option<DiscoveryErrorCode>,
    ) {
        imp.update_ble_discovery_state(discovery_result, potential_error_code);
    }

    /// `SetNearbyConnectionState`.
    pub fn set_nearby_connection_state<I: ClientConnectionImpl>(
        &self,
        imp: &mut I,
        step: NearbyConnectionStep,
        result: NearbyConnectionStepResult,
    ) {
        imp.update_nearby_connection_state(step, result);
    }

    /// `SetSecureChannelAuthenticationState`.
    pub fn set_secure_channel_authentication_state<I: ClientConnectionImpl>(
        &self,
        imp: &mut I,
        secure_channel_state: SecureChannelState,
    ) {
        imp.update_secure_channel_authentication_state(secure_channel_state);
    }

    /// `NotifyConnectionRequestCanceled`: calls each observer in turn.
    pub fn notify_connection_request_canceled(&self) {
        self.observer_list
            .notify(|observer| observer.on_connection_request_canceled());
    }

    /// `VerifyDelegateWaitingForResponse`.
    ///
    /// # Panics
    ///
    /// Panics if the check fails, as `NOTREACHED` does in C++.
    fn verify_delegate_waiting_for_response<I: ClientConnectionImpl>(
        &self,
        function_name: &str,
        imp: &I,
    ) {
        assert!(
            !self.has_invoked_delegate_function,
            "ClientConnectionParameters::{function_name}(): Attempted to notify \
             ConnectionDelegate when a delegate function had already been invoked. \
             Cannot proceed."
        );
        assert!(
            !imp.has_client_canceled_request(),
            "ClientConnectionParameters::{function_name}(): Attempted to notify \
             ConnectionDelegate when the client had already canceled the connection. \
             Cannot proceed."
        );
    }
}

impl PartialEq for ClientConnectionParameters {
    /// `operator==`: the same id.
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl PartialOrd for ClientConnectionParameters {
    /// `operator<`: orders by id.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.id().partial_cmp(&other.id())
    }
}

impl fmt::Display for ClientConnectionParameters {
    /// `operator<<`: `{feature: "...", id: "..."}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{feature: \"{}\", id: \"{}\"}}",
            self.feature,
            self.id()
        )
    }
}
