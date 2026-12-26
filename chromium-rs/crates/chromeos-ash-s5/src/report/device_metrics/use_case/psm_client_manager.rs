// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/use_case/psm_client_manager.h`
//! and `.cc`.

use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfRequest, PrivateMembershipRlweOprfResponse,
    PrivateMembershipRlweQueryRequest, PrivateMembershipRlweQueryResponse, RlweMembershipResponses,
    RlwePlaintextId, RlweUseCase,
};

/// The types of the Private Membership RLWE client library
/// (`private_membership_rlwe_client.h`). That library is not ported, so its
/// client and status types are associated types, which the caller supplies. The
/// request, response and plaintext id types are protos, and they are in
/// `chromium-proto`.
pub trait PsmClientLibrary {
    /// `private_membership::rlwe::PrivateMembershipRlweClient`.
    type Client;

    /// The error of `rlwe::StatusOr`, which is `rlwe::Status`.
    type Error;
}

/// The delegate performs the work for the [`PsmClientManager`]. It lets tests
/// stub the Private Membership client.
pub trait Delegate<L: PsmClientLibrary> {
    /// Asks to set the PSM RLWE client.
    fn set_psm_rlwe_client(&mut self, use_case: RlweUseCase, plaintext_ids: &[RlwePlaintextId]);

    /// Asks for the PSM RLWE client. `None` if it is not set.
    fn get_psm_rlwe_client(&self) -> Option<&L::Client>;

    /// Asks to create a client for the Private Membership RLWE protocol.
    fn create(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<L::Client>, L::Error>;

    /// Asks to create a client for testing the Private Membership RLWE protocol.
    /// The key and the seed are binary, so they are bytes.
    fn create_for_testing(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<L::Client>, L::Error>;

    /// Asks to create a request proto for the first phase of the protocol.
    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error>;

    /// Asks to create a request proto for the second phase of the protocol.
    fn create_query_request(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error>;

    /// Asks to process the query response from the server and return the
    /// membership response map.
    fn process_query_response(
        &mut self,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error>;
}

/// Manages the PSM RLWE client, which makes the OPRF and query request bodies.
pub struct PsmClientManager<L: PsmClientLibrary> {
    delegate: Box<dyn Delegate<L>>,
}

impl<L: PsmClientLibrary> PsmClientManager<L> {
    pub fn new(delegate: Box<dyn Delegate<L>>) -> Self {
        Self { delegate }
    }

    /// Generates the PSM RLWE client used to create the OPRF and query requests.
    pub fn set_psm_rlwe_client(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) {
        debug_assert!(!plaintext_ids.is_empty());
        self.delegate.set_psm_rlwe_client(use_case, plaintext_ids);
    }

    /// Returns the PSM RLWE client, or `None` if it is not set.
    pub fn get_psm_rlwe_client(&self) -> Option<&L::Client> {
        self.delegate.get_psm_rlwe_client()
    }

    /// Creates a client for the Private Membership RLWE protocol.
    pub fn create(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<L::Client>, L::Error> {
        debug_assert!(!plaintext_ids.is_empty());
        self.delegate.create(use_case, plaintext_ids)
    }

    /// Creates a client for testing the Private Membership RLWE protocol.
    pub fn create_for_testing(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<L::Client>, L::Error> {
        self.delegate
            .create_for_testing(use_case, plaintext_ids, ec_cipher_key, seed)
    }

    /// Creates a request proto for the first phase of the protocol.
    pub fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error> {
        self.delegate.create_oprf_request()
    }

    /// Creates a request proto for the second phase of the protocol.
    pub fn create_query_request(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error> {
        self.delegate.create_query_request(oprf_response)
    }

    /// Processes the query response from the server and returns the membership
    /// response map.
    pub fn process_query_response(
        &mut self,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error> {
        self.delegate.process_query_response(query_response)
    }
}
