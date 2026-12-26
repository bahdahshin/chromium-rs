// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_params.h`.

use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::{
    UnexportableAttestationKeyId, UnexportableSigningKeyId,
};
use url_s2::gurl::GURL;

/// `AttestationMode`: whether an attestation key is required during session
/// registration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttestationMode {
    /// No attestation is requested. Only a standard session binding key is
    /// generated.
    #[default]
    None,
    /// Attestation is required. The client must generate an attestation key
    /// and provide a cryptographic proof (attestation) of the session binding
    /// key.
    Required,
}

/// `SessionParams`: the parameters from the session instructions JSON. They are
/// sent on session creation and on session refresh.
#[derive(Clone, Debug, Default)]
pub struct SessionParams {
    pub session_id: String,
    /// The registration or refresh endpoint that was called and returned the
    /// session instructions.
    pub fetcher_url: GURL,
    pub refresh_url: String,
    pub scope: Scope,
    pub credentials: Vec<Credential>,
    /// The session binding key. If it is `None`, the session is created without
    /// a key (`ServiceError::kKeyNotReady`), and the caller has to supply it.
    pub key_id: Option<UnexportableSigningKeyId>,
    /// Only present for sessions that require attestation keys.
    pub attestation_key_id: Option<UnexportableAttestationKeyId>,
    pub allowed_refresh_initiators: Vec<String>,
}

/// `SessionParams::Scope`: the scope section of the session instructions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// Defaults to false if not in the params.
    pub include_site: bool,
    pub specifications: Vec<Specification>,
    pub origin: String,
}

/// `SessionParams::Scope::Specification`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Specification {
    /// The C++ field is `type`.
    pub kind: SpecificationType,
    pub domain: String,
    pub path: String,
}

/// `SessionParams::Scope::Specification::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpecificationType {
    Exclude,
    #[default]
    Include,
}

/// `SessionParams::Credential`: the credential section of the session
/// instructions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credential {
    pub name: String,
    pub attributes: String,
}

/// `WellKnownParams`: the parameters from the `.well-known` JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WellKnownParams {
    pub registering_origins: Option<Vec<String>>,
    pub relying_origins: Option<Vec<String>>,
    pub provider_origin: Option<String>,
}
