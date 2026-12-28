// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/device_metrics/use_case/stub_psm_client_manager.{h,cc}`.
//!
//! The C++ delegate calls the Private Membership RLWE library to create its
//! clients. That library is not in this crate, so the client creation is the
//! [`RlweClientFactory`] trait, which the caller supplies. The stored results
//! that the C++ setters and getters keep are kept the same way.

use chromeos_ash_s5::report::device_metrics::use_case::psm_client_manager::{
    Delegate, PsmClientLibrary,
};
use chromium_proto::third_party::private_membership::src::private_membership_rlwe::{
    PrivateMembershipRlweOprfRequest, PrivateMembershipRlweOprfResponse,
    PrivateMembershipRlweQueryRequest, PrivateMembershipRlweQueryResponse, RlweMembershipResponses,
    RlwePlaintextId, RlweUseCase,
};

/// The default `ec_cipher_key` of the stub.
pub const EC_CIPHER_KEY_DEFAULT: &[u8] = b"XYZ";

/// The default `seed` of the stub.
pub const SEED_DEFAULT: &[u8] = b"XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";

/// Creates the clients of the Private Membership RLWE library. It stands for the
/// library functions `PrivateMembershipRlweClient::Create` and
/// `PrivateMembershipRlweClient::CreateForTesting`.
pub trait RlweClientFactory<L: PsmClientLibrary> {
    /// `PrivateMembershipRlweClient::Create`.
    fn create(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<L::Client>, L::Error>;

    /// `PrivateMembershipRlweClient::CreateForTesting`.
    fn create_for_testing(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<L::Client>, L::Error>;
}

/// `StubPsmClientManagerDelegate`: the delegate of the PSM client manager for the
/// unit tests. The requests and responses are the ones that the test sets. The
/// client that it sets is made with [`RlweClientFactory::create_for_testing`].
pub struct StubPsmClientManagerDelegate<L: PsmClientLibrary, F: RlweClientFactory<L>> {
    factory: F,
    /// The parameters of the client, which the test can update.
    ec_cipher_key: Vec<u8>,
    seed: Vec<u8>,
    /// The results that the manager methods return.
    oprf_request: Result<PrivateMembershipRlweOprfRequest, L::Error>,
    query_request: Result<PrivateMembershipRlweQueryRequest, L::Error>,
    membership_responses: Result<RlweMembershipResponses, L::Error>,
    /// The client used to make the OPRF and query requests.
    psm_rlwe_client: Option<Box<L::Client>>,
}

impl<L: PsmClientLibrary, F: RlweClientFactory<L>> StubPsmClientManagerDelegate<L, F>
where
    L::Error: Clone,
{
    /// `unset_error` is the result of a manager method that the test has not set.
    /// The C++ default is an unset `StatusOr`.
    pub fn new(factory: F, unset_error: L::Error) -> Self {
        Self {
            factory,
            ec_cipher_key: EC_CIPHER_KEY_DEFAULT.to_vec(),
            seed: SEED_DEFAULT.to_vec(),
            oprf_request: Err(unset_error.clone()),
            query_request: Err(unset_error.clone()),
            membership_responses: Err(unset_error),
            psm_rlwe_client: None,
        }
    }

    /// `set_ec_cipher_key`.
    pub fn set_ec_cipher_key(&mut self, ec_cipher_key: &[u8]) {
        self.ec_cipher_key = ec_cipher_key.to_vec();
    }

    /// `set_seed`.
    pub fn set_seed(&mut self, seed: &[u8]) {
        self.seed = seed.to_vec();
    }

    /// `set_oprf_request`.
    pub fn set_oprf_request(
        &mut self,
        oprf_request: Result<PrivateMembershipRlweOprfRequest, L::Error>,
    ) {
        self.oprf_request = oprf_request;
    }

    /// `set_query_request`.
    pub fn set_query_request(
        &mut self,
        query_request: Result<PrivateMembershipRlweQueryRequest, L::Error>,
    ) {
        self.query_request = query_request;
    }

    /// `set_membership_responses`.
    pub fn set_membership_responses(
        &mut self,
        membership_responses: Result<RlweMembershipResponses, L::Error>,
    ) {
        self.membership_responses = membership_responses;
    }
}

impl<L: PsmClientLibrary, F: RlweClientFactory<L>> Delegate<L>
    for StubPsmClientManagerDelegate<L, F>
where
    L::Error: Clone,
{
    /// `SetPsmRlweClient`: creates the test client. A failure is logged, and the
    /// client is left as it was.
    fn set_psm_rlwe_client(&mut self, use_case: RlweUseCase, plaintext_ids: &[RlwePlaintextId]) {
        debug_assert!(!plaintext_ids.is_empty());
        match self.factory.create_for_testing(
            use_case,
            plaintext_ids,
            &self.ec_cipher_key,
            &self.seed,
        ) {
            Ok(client) => self.psm_rlwe_client = Some(client),
            Err(_) => {
                // LOG(ERROR): failed to initialize the PSM RLWE client.
            }
        }
    }

    /// `GetPsmRlweClient`. The C++ code checks that the client is set. Here the
    /// caller gets `None` instead.
    fn get_psm_rlwe_client(&self) -> Option<&L::Client> {
        self.psm_rlwe_client.as_deref()
    }

    fn create(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
    ) -> Result<Box<L::Client>, L::Error> {
        self.factory.create(use_case, plaintext_ids)
    }

    fn create_for_testing(
        &mut self,
        use_case: RlweUseCase,
        plaintext_ids: &[RlwePlaintextId],
        ec_cipher_key: &[u8],
        seed: &[u8],
    ) -> Result<Box<L::Client>, L::Error> {
        self.factory
            .create_for_testing(use_case, plaintext_ids, ec_cipher_key, seed)
    }

    fn create_oprf_request(&mut self) -> Result<PrivateMembershipRlweOprfRequest, L::Error> {
        self.oprf_request.clone()
    }

    fn create_query_request(
        &mut self,
        _oprf_response: &PrivateMembershipRlweOprfResponse,
    ) -> Result<PrivateMembershipRlweQueryRequest, L::Error> {
        self.query_request.clone()
    }

    fn process_query_response(
        &mut self,
        _query_response: &PrivateMembershipRlweQueryResponse,
    ) -> Result<RlweMembershipResponses, L::Error> {
        self.membership_responses.clone()
    }
}
