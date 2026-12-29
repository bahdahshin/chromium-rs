// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/use_case/real_psm_client_manager.{h,cc}`.
//!
//! [`RealPsmClientManagerDelegate`] is the delegate of the PSM client manager that
//! uses the real Private Membership RLWE client. That client is a library that is
//! not ported, so its calls are the trait [`PrivateMembershipRlweLibrary`], which
//! the caller supplies.

use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfRequest, PrivateMembershipRlweOprfResponse,
    PrivateMembershipRlweQueryRequest, PrivateMembershipRlweQueryResponse, RlweMembershipResponses,
    RlwePlaintextId, RlweUseCase,
};

/// The calls of the `private_membership::rlwe::PrivateMembershipRlweClient` library
/// that [`RealPsmClientManagerDelegate`] makes. The client is `L::Client`.
pub trait PrivateMembershipRlweLibrary: PsmClientLibrary {
    /// `PrivateMembershipRlweClient::Create`.
    fn create(
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<Self::Client>, Self::Error>;

    /// `PrivateMembershipRlweClient::CreateForTesting`. The key and the seed are
    /// binary.
    fn create_for_testing(
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<Self::Client>, Self::Error>;

    /// `PrivateMembershipRlweClient::CreateOprfRequest`.
    fn create_oprf_request(
        client: &Self::Client,
    ) -> Result<PrivateMembershipRlweOprfRequest, Self::Error>;

    /// `PrivateMembershipRlweClient::CreateQueryRequest`.
    fn create_query_request(
        client: &Self::Client,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, Self::Error>;

    /// `PrivateMembershipRlweClient::ProcessQueryResponse`.
    fn process_query_response(
        client: &Self::Client,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, Self::Error>;

    /// The error of a request that is made before the client is set. The C++ only
    /// checks that the client is set with a DCHECK, so this is the value that the
    /// Rust returns in that state.
    fn no_client_error() -> Self::Error;
}

/// `RealPsmClientManagerDelegate`: the delegate that makes the PSM RLWE client
/// with the library `L`.
pub struct RealPsmClientManagerDelegate<L: PrivateMembershipRlweLibrary> {
    // Used to generate the request body of Oprf and Query requests.
    psm_rlwe_client: Option<Box<L::Client>>,
}

impl<L: PrivateMembershipRlweLibrary> RealPsmClientManagerDelegate<L> {
    /// `RealPsmClientManagerDelegate()`. No client is set yet.
    pub fn new() -> Self {
        Self {
            psm_rlwe_client: None,
        }
    }
}

impl<L: PrivateMembershipRlweLibrary> Default for RealPsmClientManagerDelegate<L> {
    fn default() -> Self {
        Self::new()
    }
}

impl<L: PrivateMembershipRlweLibrary> Delegate<L> for RealPsmClientManagerDelegate<L> {
    /// `SetPsmRlweClient`. The current client is kept when the new one cannot be
    /// created.
    fn set_psm_rlwe_client(&mut self, use_case: RlweUseCase, plaintext_ids: &[RlwePlaintextId]) {
        debug_assert!(!plaintext_ids.is_empty());
        // LOG(ERROR): "Failed to initialize PSM RLWE client." The old client is kept.
        if let Ok(client) = L::create(use_case, plaintext_ids) {
            self.psm_rlwe_client = Some(client);
        }
    }

    /// `GetPsmRlweClient`. `None` when no client is set.
    fn get_psm_rlwe_client(&self) -> Option<&L::Client> {
        self.psm_rlwe_client.as_deref()
    }

    /// `Create`.
    fn create(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<L::Client>, L::Error> {
        L::create(use_case, plaintext_ids)
    }

    /// `CreateForTesting`.
    fn create_for_testing(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<L::Client>, L::Error> {
        L::create_for_testing(use_case, plaintext_ids, ec_cipher_key, seed)
    }

    /// `CreateOprfRequest`.
    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error> {
        match self.psm_rlwe_client.as_deref() {
            Some(client) => L::create_oprf_request(client),
            None => Err(L::no_client_error()),
        }
    }

    /// `CreateQueryRequest`.
    fn create_query_request(
        &mut self,
        oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error> {
        match self.psm_rlwe_client.as_deref() {
            Some(client) => L::create_query_request(client, oprf_response),
            None => Err(L::no_client_error()),
        }
    }

    /// `ProcessQueryResponse`.
    fn process_query_response(
        &mut self,
        query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error> {
        match self.psm_rlwe_client.as_deref() {
            Some(client) => L::process_query_response(client, query_response),
            None => Err(L::no_client_error()),
        }
    }
}
