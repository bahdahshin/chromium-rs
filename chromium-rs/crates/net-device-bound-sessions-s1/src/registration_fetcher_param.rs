// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/registration_fetcher_param.h`.
//!
//! The constructors and `CreateIfValid` are defined in
//! `registration_fetcher_param.cc`, which is not in this crate. The class is
//! made here from its fields, with `from_fields`, and the accessors are ported.

use third_party_api::crypto::SignatureKind;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::session_key::Id;
use crate::session_params::AttestationMode;

/// `ProviderRegistrationParams`: the federated provider of a registration.
#[derive(Clone, Debug, Default)]
pub struct ProviderRegistrationParams {
    pub provider_key: String,
    /// Only set for federated session registrations. DBSC-SSO registrations
    /// leave it empty.
    pub provider_url: GURL,
    /// Only set during federated session registrations, when an RP reuses the
    /// same key as the IdP. It is empty for DBSC-SSO flows.
    pub provider_session_id: Option<Id>,
}

/// `RegistrationFetcherParam`: the parameters from a `Secure-Session-Registration`
/// header. It is move-only, as the C++ class is.
#[derive(Debug)]
pub struct RegistrationFetcherParam {
    registration_endpoint: GURL,
    referring_origin: Origin,
    supported_algos: Vec<SignatureKind>,
    challenge: Option<String>,
    authorization: Option<String>,
    provider_params: Option<ProviderRegistrationParams>,
    attestation_mode: AttestationMode,
}

impl RegistrationFetcherParam {
    /// Makes the parameters from their fields. The C++ private constructor is in
    /// `registration_fetcher_param.cc`, which is not in this crate.
    pub fn from_fields(
        registration_endpoint: GURL,
        referring_origin: Origin,
        supported_algos: Vec<SignatureKind>,
        challenge: Option<String>,
        authorization: Option<String>,
        provider_params: Option<ProviderRegistrationParams>,
        attestation_mode: AttestationMode,
    ) -> Self {
        Self {
            registration_endpoint,
            referring_origin,
            supported_algos,
            challenge,
            authorization,
            provider_params,
            attestation_mode,
        }
    }

    /// `registration_endpoint()`.
    pub fn registration_endpoint(&self) -> &GURL {
        &self.registration_endpoint
    }

    /// `referring_origin()`: the origin of the response that supplied the
    /// header. It may differ from the origin of `registration_endpoint()`, within
    /// the same site.
    pub fn referring_origin(&self) -> &Origin {
        &self.referring_origin
    }

    /// `supported_algos()`.
    pub fn supported_algos(&self) -> &[SignatureKind] {
        &self.supported_algos
    }

    /// `challenge()`.
    pub fn challenge(&self) -> &Option<String> {
        &self.challenge
    }

    /// `authorization()`.
    pub fn authorization(&self) -> &Option<String> {
        &self.authorization
    }

    /// `provider_params()`.
    pub fn provider_params(&self) -> &Option<ProviderRegistrationParams> {
        &self.provider_params
    }

    /// `attestation_mode()`.
    pub fn attestation_mode(&self) -> AttestationMode {
        self.attestation_mode
    }

    /// `TakeRegistrationEndpoint()`: moves the endpoint out. The field is left
    /// empty, as with a moved-from `GURL`.
    pub fn take_registration_endpoint(&mut self) -> GURL {
        std::mem::take(&mut self.registration_endpoint)
    }

    /// `TakeReferringOrigin()`: moves the origin out. The field is left as an
    /// opaque origin.
    pub fn take_referring_origin(&mut self) -> Origin {
        std::mem::replace(&mut self.referring_origin, Origin::new())
    }

    /// `TakeChallenge()`.
    pub fn take_challenge(&mut self) -> Option<String> {
        self.challenge.take()
    }

    /// `TakeAuthorization()`.
    pub fn take_authorization(&mut self) -> Option<String> {
        self.authorization.take()
    }
}
