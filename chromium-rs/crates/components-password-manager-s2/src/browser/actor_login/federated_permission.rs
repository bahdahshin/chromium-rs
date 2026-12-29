// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/actor_login/federated_permission.h`
//! and `.cc`: a permission to log in with a federated account on a site.

use super::actor_login_types::{Credential, CredentialType};
use url_s3::origin::Origin;

/// `actor_login::FederatedPermission`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FederatedPermission {
    /// The IdP origin that identifies the identity provider, for example
    /// "https://accounts.google.com".
    pub idp_origin: Origin,
    /// The origin of the main frame of the website where actor login was
    /// initiated.
    pub rp_embedder_origin: Origin,
    /// The origin of the iframe that initiated the FedCM flow.
    pub rp_requester_origin: Origin,
    /// The account ID of the account used for actor login.
    pub chosen_account_id: String,
    /// The email of the account used for actor login.
    pub chosen_account_email: String,
    /// Output only. The origins that are affiliated with the requester origin.
    pub affiliated_requester_origins: Vec<String>,
}

impl FederatedPermission {
    /// `MatchesFederatedCredential(credential)`: whether `credential` is the
    /// federated credential of this permission.
    ///
    /// # Panics
    ///
    /// Panics if `credential` is not a federated credential, as the C++ `CHECK`
    /// does.
    pub fn matches_federated_credential(&self, credential: &Credential) -> bool {
        assert!(
            credential.credential_type == CredentialType::Federated,
            "MatchesFederatedCredential needs a federated credential"
        );
        // The C++ dereferences `federation_detail` here. It is set for every
        // federated credential, and a credential without it matches nothing.
        let Some(detail) = credential.federation_detail.as_ref() else {
            return false;
        };
        detail.account_id == self.chosen_account_id
            && credential.request_origin == self.rp_embedder_origin
    }
}
